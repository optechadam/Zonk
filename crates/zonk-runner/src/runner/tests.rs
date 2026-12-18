use std::{
    sync::mpsc::Receiver,
    time::{Duration, Instant},
};

use zonk_board::{Board, MemoryBoard, Sockets};

use super::*;
use crate::live::{LiveProblem, Measured, ReadingNow};

const FOREVER: &str = r#"{"type":"zonk_forever","id":"loop","inputs":{"DO":{"block":
    {"type":"zonk_wait","id":"wait","inputs":{"SECONDS":{"shadow":
    {"type":"zonk_number","id":"n","fields":{"NUM":0.01}}}}}}}}"#;

fn light(socket: &str) -> String {
    format!(
        r#"{{"type":"mod:led_button:set_light","id":"light-{socket}",
            "fields":{{"SOCKET":"{socket}","STATE":"on"}}}}"#
    )
}

fn started(below: &str) -> String {
    format!(
        r#"{{"blocks":{{"blocks":[{{"type":"zonk_when_started","id":"top",
            "next":{{"block":{below}}}}}]}}}}"#
    )
}

fn log(value: &str) -> String {
    format!(r#"{{"type":"zonk_log","id":"log","inputs":{{"TEXT":{{"block":{value}}}}}}}"#)
}

const TEXT: &str = r#"{"type":"zonk_text","id":"t","fields":{"TEXT":"hi"}}"#;
const DISTANCE: &str =
    r#"{"type":"mod:distance:distance","id":"d","fields":{"SOCKET":"D22","UNIT":"cm"}}"#;

struct Bench {
    board: MemoryBoard,
    runner: Runner,
    events: Receiver<Event>,
}

fn bench() -> Bench {
    let board = MemoryBoard::new();
    let sockets = board.sockets();
    let (sender, events) = channel();
    let modules = Modules::read(&[], &sockets);
    let runner = Runner::new(Ok(Arc::new(board.clone())), modules, &sockets, sender);
    Bench {
        board,
        runner,
        events,
    }
}

impl Bench {
    fn start(&self, project: &str, workspace: &str) -> Result<RunId, Refused> {
        self.runner.start(Request {
            project,
            name: &format!("Project {project}"),
            workspace,
            by: StartedBy::Zonk,
            seed: 1,
        })
    }

    /// Waits until a project is seen to be a certain way.
    fn wait_for(&self, project: &str, wanted: impl Fn(&Live) -> bool) -> Live {
        let began = Instant::now();
        loop {
            let live = self.runner.live(project).unwrap();
            if wanted(&live) {
                return live;
            }
            assert!(began.elapsed() < Duration::from_secs(5), "still {live:?}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn kinds(&self) -> Vec<(String, EventKind)> {
        let events = self.events.try_iter();
        events.map(|event| (event.project, event.kind)).collect()
    }
}

#[test]
fn a_project_runs_to_its_end_and_frees_everything() {
    let bench = bench();
    let run = bench.start("a", &started(&log(TEXT))).unwrap();
    let live = bench.wait_for("a", |live| live.phase == Phase::Finished);
    assert_eq!((live.run, live.lines.len()), (run, 1));
    assert!(bench.runner.running().is_empty());
    let events: Vec<Event> = bench.events.try_iter().collect();
    let words: Vec<&str> = events.iter().map(|event| event.text.as_str()).collect();
    assert_eq!(words, ["Started with ZONK!", "hi", "Finished."]);
}

#[test]
fn two_projects_run_at_once_and_each_is_stopped_alone() {
    let bench = bench();
    let first = bench.start("a", &started(&light("D16"))).unwrap();
    let second = bench.start("b", &started(&light("D5"))).unwrap();
    bench.wait_for("a", |live| live.phase == Phase::KeepingOn);
    bench.wait_for("b", |live| live.phase == Phase::KeepingOn);
    let running = bench.runner.running();
    assert_eq!(running.len(), 2);
    assert_eq!(running[0].uses[0].socket, "D16");
    assert_eq!(running[0].uses[0].module, "LED button");
    bench.runner.stop(first, StoppedBy::Stop);
    bench.wait_for("a", |live| live.phase == Phase::Stopped);
    // An old page's Stop does nothing.
    bench.runner.stop(first, StoppedBy::Stop);
    assert_eq!(bench.runner.running()[0].run, second);
    assert_eq!(bench.board.told(), ["D16 on", "D5 on", "D16 off"]);
    bench.runner.shut_down().unwrap();
    assert_eq!(bench.board.told().last().unwrap(), "D5 off");
    assert!(bench.board.taken().is_empty());
}

#[test]
fn a_clash_names_the_project_that_has_the_socket() {
    let bench = bench();
    let first = bench.start("a", &started(&light("D16"))).unwrap();
    let refused = bench.start("b", &started(&light("D16"))).unwrap_err();
    assert_eq!(refused.holder, Some(first));
    assert_eq!(
        refused.problem.error.message(),
        "Project a is using the LED button on D16. Stop it first, or use another socket."
    );
    assert!(bench.runner.live("b").is_none());
    bench.runner.stop_project("a", StoppedBy::Stop).unwrap();
    assert!(bench.start("b", &started(&light("D16"))).is_ok());
}

#[test]
fn zonk_again_replaces_the_run_and_keeps_its_sockets() {
    let bench = bench();
    let first = bench.start("a", &started(&light("D16"))).unwrap();
    let second = bench.start("a", &started(&light("D16"))).unwrap();
    assert_ne!(first, second);
    assert_eq!(bench.runner.running().len(), 1);
    let kinds: Vec<EventKind> = bench.kinds().into_iter().map(|(_, kind)| kind).collect();
    assert_eq!(
        kinds,
        [EventKind::Started, EventKind::Stopped, EventKind::Started]
    );
}

#[test]
fn a_mistake_leaves_the_running_version_alone() {
    let bench = bench();
    let run = bench.start("a", &started(&light("D16"))).unwrap();
    let refused = bench
        .start("a", &started(r#"{"type":"zonk_wait","id":"w"}"#))
        .unwrap_err();
    assert_eq!(refused.problem.error, ZonkError::EmptySlot);
    assert_eq!(refused.problem.block.as_deref(), Some("w"));
    assert_eq!(bench.runner.running()[0].run, run);
}

#[test]
fn a_light_sensor_shows_its_level_and_is_leased_like_any_part() {
    let bench = bench();
    bench.board.set_level("A0", Ok(Some(37.4)));
    let level = r#"{"type":"mod:light_sensor:level","id":"d","fields":{"SOCKET":"A0"}}"#;
    let both = started(&log(level).replacen(
        r#""id":"log","#,
        &format!(r#""id":"log","next":{{"block":{FOREVER}}},"#),
        1,
    ));
    bench.start("a", &both).unwrap();
    let live = bench.wait_for("a", |live| live.blocks.contains("wait"));
    assert_eq!(
        live.readings,
        [ReadingNow {
            socket: "A0".into(),
            module: "light sensor".into(),
            value: Some(Measured::Level(37.4)),
        }]
    );
    assert_eq!(bench.board.taken(), ["A0"]);
    let refused = bench.start("b", &both).unwrap_err();
    assert!(format!("{refused:?}").contains("A0"), "{refused:?}");
}

#[test]
fn a_temperature_sensor_shows_temperature_and_humidity() {
    let bench = bench();
    let air = zonk_board::Air {
        celsius: 22.5,
        humidity: 41.0,
    };
    bench.board.set_air("D5", Ok(Some(air)));
    let humidity = r#"{"type":"mod:temp_humidity:humidity","id":"h","fields":{"SOCKET":"D5"}}"#;
    let both = started(&log(humidity).replacen(
        r#""id":"log","#,
        &format!(r#""id":"log","next":{{"block":{FOREVER}}},"#),
        1,
    ));
    bench.start("a", &both).unwrap();
    let live = bench.wait_for("a", |live| live.blocks.contains("wait"));
    let measured = Measured::Air {
        celsius: 22.5,
        humidity: 41.0,
    };
    assert_eq!(live.readings[0].value, Some(measured));
}

#[test]
fn pages_see_busy_blocks_readings_and_problems() {
    let bench = bench();
    bench.board.set_distance("D22", Ok(Some(42.0)));
    let both = started(&log(DISTANCE).replacen(
        r#""id":"log","#,
        &format!(r#""id":"log","next":{{"block":{FOREVER}}},"#),
        1,
    ));
    bench.start("a", &both).unwrap();
    let live = bench.wait_for("a", |live| live.blocks.contains("wait"));
    assert_eq!(
        live.readings,
        [ReadingNow {
            socket: "D22".into(),
            module: "distance sensor".into(),
            value: Some(Measured::Centimeters(42.0)),
        }]
    );
    let lost = ZonkError::SensorNoEcho {
        socket: "D22".into(),
        misses: 3,
    };
    bench.board.set_distance("D22", Err(lost.clone()));
    bench.wait_for("a", |live| live.readings[0].value.is_none());
    bench.start("a", &both).unwrap();
    let live = bench.wait_for("a", |live| !live.problems.is_empty());
    assert_eq!(
        live.problems[0],
        LiveProblem {
            block: Some("d".into()),
            message: lost.message(),
        }
    );
    bench.board.set_distance("D22", Ok(Some(10.0)));
    bench.wait_for("a", |live| live.lines.contains(&"10".to_owned()));
    let events: Vec<Event> = bench.events.try_iter().collect();
    let problem = events.iter().find(|event| event.kind == EventKind::Problem);
    assert_eq!(problem.unwrap().detail, Some(lost.to_string()));
    let back = events
        .iter()
        .find(|event| event.kind == EventKind::SensorBack);
    assert_eq!(
        back.unwrap().text,
        "The distance sensor on D22 answers again."
    );
}

#[test]
fn an_output_that_stays_on_is_reported_as_not_safe() {
    let bench = bench();
    bench.start("a", &started(&light("D16"))).unwrap();
    bench.wait_for("a", |live| live.phase == Phase::KeepingOn);
    bench.board.break_socket("D16");
    bench.runner.stop_everything(StoppedBy::StopEverything);
    let live = bench.wait_for("a", |live| live.phase == Phase::Stopped);
    assert_eq!(live.problems.len(), 1);
    let kinds = bench.kinds();
    assert_eq!(kinds.last().unwrap().1, EventKind::NotSafe);
}

#[test]
fn only_so_many_projects_run_at_once() {
    let bench = bench();
    for number in 0..MOST_RUNNING {
        bench.start(&number.to_string(), &started(FOREVER)).unwrap();
    }
    let refused = bench.start("one more", &started(FOREVER)).unwrap_err();
    let most = MOST_RUNNING;
    assert_eq!(refused.problem.error, ZonkError::TooManyRunning { most });
    // One that is running already can start again.
    assert!(bench.start("0", &started(FOREVER)).is_ok());
    bench.runner.shut_down().unwrap();
    assert!(bench.runner.running().is_empty());
}

#[test]
fn without_a_board_starting_says_why() {
    let (sender, _events) = channel();
    let missing = ZonkError::GpioUnavailable {
        detail: "no pins".into(),
    };
    let sockets = Sockets {
        digital: vec!["D5".into(), "D16".into(), "D22".into()],
        analog: Vec::new(),
        i2c: Vec::new(),
    };
    let modules = Modules::read(&[], &sockets);
    let runner = Runner::new(Err(missing.clone()), modules, &sockets, sender);
    let refused = runner.start(Request {
        project: "a",
        name: "a",
        workspace: &started(&light("D16")),
        by: StartedBy::Pi,
        seed: 1,
    });
    assert_eq!(refused.unwrap_err().problem.error, missing);
    assert_eq!(runner.board_problem(), Some(&missing));
    assert!(runner.stop_project("a", StoppedBy::Deleted).is_ok());
}

#[test]
fn what_a_project_uses_is_known_without_running_it() {
    let bench = bench();
    let uses = bench.runner.uses(&started(&light("D16"))).unwrap();
    assert_eq!(uses.len(), 1);
    assert_eq!(
        (uses[0].socket.as_str(), uses[0].module.as_str()),
        ("D16", "LED button")
    );
    assert!(bench.runner.uses("{").is_err());
    assert!(bench.runner.running().is_empty() && bench.board.taken().is_empty());
}

#[test]
fn a_project_that_goes_silent_is_noticed() {
    let bench = bench();
    let later = || Instant::now() + SILENT_LIMIT;
    assert!(bench.runner.is_well_at(later()));
    bench.start("a", &started(FOREVER)).unwrap();
    assert!(bench.runner.is_well());
    assert!(!bench.runner.is_well_at(later()));
    let first = bench
        .runner
        .shared
        .state()
        .runs
        .values()
        .next()
        .unwrap()
        .heard;
    let began = Instant::now();
    while bench
        .runner
        .shared
        .state()
        .runs
        .values()
        .next()
        .unwrap()
        .heard
        == first
    {
        assert!(
            began.elapsed() < Duration::from_secs(5),
            "never heard again"
        );
        thread::sleep(Duration::from_millis(5));
    }
    bench.runner.shut_down().unwrap();
}
