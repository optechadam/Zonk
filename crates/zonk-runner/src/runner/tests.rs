#[cfg(target_os = "linux")]
use std::{fs, io::Read as _, process::Command};
use std::{
    path::{Path, PathBuf},
    sync::mpsc::Receiver,
    time::{Duration, Instant},
};

use zonk_board::{Board, HardwareError, MemoryBoard, Sockets};
use zonk_engine::fixtures::started;
use zonk_errors::Problem;
use zonk_store::{EntryKind, ProjectId, Store};

use super::*;
use crate::{NotSafeLogged, record};
use zonk_wire::{CallNow, DoingNow, LiveProblem, Phase, ReadingNow, Shown, ValueNow, VariableNow};

const FOREVER: &str = r#"{"type":"zonk_forever","id":"loop","inputs":{"DO":{"block":
    {"type":"zonk_wait","id":"wait","inputs":{"SECONDS":{"shadow":
    {"type":"zonk_number","id":"n","fields":{"NUM":0.01}}}}}}}}"#;

fn light(socket: &str) -> String {
    format!(
        r#"{{"type":"mod:led_button:set_light","id":"light-{socket}",
            "fields":{{"SOCKET":"{socket}","STATE":"on"}}}}"#
    )
}

fn log(value: &str) -> String {
    format!(r#"{{"type":"zonk_log","id":"log","inputs":{{"TEXT":{{"block":{value}}}}}}}"#)
}

const TEXT: &str = r#"{"type":"zonk_text","id":"t","fields":{"TEXT":"hi"}}"#;
const DISTANCE: &str =
    r#"{"type":"mod:distance:distance","id":"d","fields":{"SOCKET":"D22","UNIT":"cm"}}"#;

/// The run of a project that a test names by a short name, such as `a`. Each name of up to 16
/// letters has an ID of its own.
fn named(name: &str) -> RunOf {
    let digits: String = name.bytes().map(|byte| format!("{byte:02x}")).collect();
    RunOf::Project(format!("{digits:0>32}").parse().unwrap())
}

/// How long a test waits for something that only a hang would hold up for longer. A busy disk
/// can take seconds to write a log.
const PATIENCE: Duration = Duration::from_secs(60);

struct Bench {
    board: MemoryBoard,
    runner: Runner,
    events: Receiver<Event>,
    /// Hears each time the runner says an output may still be on.
    not_safe: Receiver<()>,
}

fn bench() -> Bench {
    bench_with(LISTENER_LIMIT, || {})
}

/// A bench whose listener may fall `limit` events behind. When an output may still be on, the
/// runner's callback does `first`, then lets the bench know.
fn bench_with(limit: usize, first: impl Fn() + Send + Sync + 'static) -> Bench {
    let board = MemoryBoard::new();
    let sockets = board.sockets();
    let modules = Modules::read(&[], &sockets);
    let (told, not_safe) = channel();
    let runner = Runner::new(Ok(Arc::new(board.clone())), modules, &sockets, move || {
        first();
        told.send(()).unwrap();
    });
    let events = runner.listen_behind(limit);
    Bench {
        board,
        runner,
        events,
        not_safe,
    }
}

impl Bench {
    fn start(&self, project: &str, workspace: &str) -> Result<RunId, Refused> {
        self.start_of(&named(project), &format!("Project {project}"), workspace)
    }

    fn start_of(&self, of: &RunOf, name: &str, workspace: &str) -> Result<RunId, Refused> {
        self.runner.start(Request {
            of,
            name,
            workspace,
            by: StartedBy::Zonk,
            caller: &Caller::Unnamed,
            seed: 1,
            breakpoints: &BTreeSet::new(),
            slow: None,
        })
    }

    /// Waits until a project is seen to be a certain way.
    fn start_stepping(&self, project: &str, workspace: &str) -> RunId {
        self.runner
            .start(Request {
                of: &named(project),
                name: "Project",
                workspace,
                by: StartedBy::Step,
                caller: &Caller::Unnamed,
                seed: 1,
                breakpoints: &BTreeSet::new(),
                slow: None,
            })
            .unwrap()
    }

    fn wait_for(&self, project: &str, wanted: impl Fn(&Live) -> bool) -> Live {
        self.wait_for_of(&named(project), wanted)
    }

    fn wait_for_of(&self, of: &RunOf, wanted: impl Fn(&Live) -> bool) -> Live {
        let began = Instant::now();
        loop {
            let live = self.runner.live(of).unwrap();
            if wanted(&live) {
                return live;
            }
            assert!(began.elapsed() < Duration::from_secs(5), "still {live:?}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn kinds(&self) -> Vec<(RunOf, EventKind)> {
        let events = self.events.try_iter();
        events.map(|event| (event.of, event.kind)).collect()
    }
}

/// Whether a change is heard of within this time. It waits without asking again and again.
fn heard(changes: &mut watch::Receiver<u64>, within: Duration) -> bool {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    runtime.block_on(async {
        tokio::time::timeout(within, changes.changed())
            .await
            .is_ok()
    })
}

#[test]
fn pages_hear_of_each_change_without_asking() {
    let bench = bench();
    let mut changes = bench.runner.changes();
    assert!(!heard(&mut changes, Duration::from_millis(50)));
    bench.start("a", &started(&log(TEXT))).unwrap();
    assert!(heard(&mut changes, Duration::from_secs(5)), "the start");
    bench.wait_for("a", |live| live.phase == Phase::Finished);
    // Its end may still be on its way, in more than one change on a busy machine.
    let mut late = 0;
    while heard(&mut changes, Duration::from_millis(200)) {
        late += 1;
        assert!(late < 20, "a finished project keeps sending changes");
    }
    // Nothing happens now, so nothing wakes whoever waits.
    assert!(!heard(&mut changes, Duration::from_millis(300)));
    bench.start("b", &started(FOREVER)).unwrap();
    assert!(
        heard(&mut changes, Duration::from_secs(5)),
        "the second start"
    );
    bench
        .runner
        .stop_everything(StoppedBy::StopEverything, &Caller::Unnamed);
    bench.wait_for("b", |live| live.phase == Phase::Stopped);
    assert!(heard(&mut changes, Duration::from_secs(5)), "the stop");
}

/// Prints a line a hundred times a second, forever.
const CHATTY: &str = r#"{"type":"zonk_forever","id":"loop","inputs":{"DO":{"block":
    {"type":"zonk_print","id":"print","inputs":{"TEXT":{"block":
        {"type":"zonk_text","id":"t","fields":{"TEXT":"hi"}}}},
     "next":{"block":{"type":"zonk_wait","id":"wait","inputs":{"SECONDS":{"shadow":
        {"type":"zonk_number","id":"n","fields":{"NUM":0.01}}}}}}}}}}"#;

/// Waits until nothing wakes whoever waits here for a while, as when a start is over.
fn settle(changes: &mut watch::Receiver<u64>) {
    let settled = (0..20).any(|_| !heard(changes, Duration::from_millis(300)));
    assert!(settled, "it kept waking whoever waits");
}

#[test]
fn what_one_project_prints_wakes_its_own_pages_only() {
    let bench = bench();
    let mut everyone = bench.runner.changes();
    let mut quiet = bench.runner.changes_of(&named("quiet"));
    let mut chatty = bench.runner.changes_of(&named("chatty"));
    bench.start_stepping("quiet", &started(FOREVER));
    bench.wait_for("quiet", is_paused);
    assert!(heard(&mut quiet, Duration::from_secs(5)), "its own start");
    settle(&mut quiet);
    let run = bench.start("chatty", &started(CHATTY)).unwrap();
    assert!(heard(&mut everyone, Duration::from_secs(5)), "a start");
    let printed = bench.wait_for("chatty", |live| live.printed > 3).printed;
    settle(&mut everyone);
    // It prints on and on. Its own pages hear of each line, and nobody else of any.
    assert!(heard(&mut chatty, Duration::from_secs(5)));
    assert!(!heard(&mut quiet, Duration::from_millis(500)));
    assert!(!heard(&mut everyone, Duration::from_millis(500)));
    let live = bench.runner.live(&named("chatty")).unwrap();
    assert!(live.printed > printed + 20, "it printed {}", live.printed);
    // Its end changes the list of runs, which every page shows, and nothing of the other run.
    bench.runner.stop(run, StoppedBy::Stop, &Caller::Unnamed);
    bench.wait_for("chatty", |live| live.phase == Phase::Stopped);
    assert!(heard(&mut everyone, Duration::from_secs(5)), "the end");
    assert!(heard(&mut chatty, Duration::from_secs(5)), "its own end");
    assert!(!heard(&mut quiet, Duration::from_millis(300)));
}

#[test]
fn whoever_stops_waiting_for_a_project_is_forgotten() {
    let bench = bench();
    let waiting = || lock(&bench.runner.shared.shows).len();
    let first = bench.runner.changes_of(&named("a"));
    let second = bench.runner.changes_of(&named("a"));
    let other = bench.runner.changes_of(&named("b"));
    assert_eq!(waiting(), 2);
    drop((first, other));
    let mut third = bench.runner.changes_of(&named("c"));
    assert_eq!(waiting(), 2, "a and c");
    drop(second);
    // A project nobody waits for runs without anyone being counted for it.
    bench.start("a", &started(&log(TEXT))).unwrap();
    bench.wait_for("a", |live| live.phase == Phase::Finished);
    assert!(!heard(&mut third, Duration::from_millis(100)));
    let again = bench.runner.changes_of(&named("c"));
    assert_eq!(waiting(), 1);
    drop((third, again));
}

#[test]
fn a_paused_project_wakes_nobody_until_something_changes() {
    let bench = bench();
    // A step shows other blocks, which only the project's own pages show.
    let mut changes = bench.runner.changes_of(&named("a"));
    let run = bench.start_stepping("a", &started(FOREVER));
    bench.wait_for("a", is_paused);
    // It still looks at itself ten times a second, but nothing it shows is new.
    // Changes from getting ready are done in a moment; a page that kept hearing of them never
    // would be.
    let settled = (0..10).any(|_| !heard(&mut changes, Duration::from_millis(300)));
    assert!(settled, "it kept waking whoever waits");
    bench.runner.step(run);
    assert!(heard(&mut changes, Duration::from_secs(5)), "the step");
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
fn a_run_that_has_ended_is_not_listed_as_running_while_its_thread_lets_go() {
    let bench = bench();
    let first = bench.start("a", &started(&light("D16"))).unwrap();
    let second = bench.start("b", &started(&light("D5"))).unwrap();
    bench.wait_for("a", |live| live.phase == Phase::KeepingOn);
    bench.wait_for("b", |live| live.phase == Phase::KeepingOn);
    // A run's thread says how it ended a moment before it is taken off the list. This holds it
    // at that moment, for each way of ending.
    for ended in [Phase::Stopped, Phase::Finished] {
        let mut state = bench.runner.shared.state();
        state.runs.get_mut(&first).unwrap().live.phase = ended;
        drop(state);
        assert_eq!(bench.runner.live(&named("a")).unwrap().phase, ended);
        let running = bench.runner.running();
        assert_eq!(running.len(), 1, "{ended:?}");
        assert_eq!(running[0].run, second);
    }
    bench.runner.shut_down().unwrap();
    assert!(bench.runner.running().is_empty());
}

#[test]
fn two_projects_run_at_once_and_each_is_stopped_alone() {
    let bench = bench();
    let first = bench.start("a", &started(&light("D16"))).unwrap();
    // Each run has its own thread, so the first light is on before the second project starts.
    // Otherwise either could come first in what the board was told.
    bench.wait_for("a", |live| live.phase == Phase::KeepingOn);
    let second = bench.start("b", &started(&light("D5"))).unwrap();
    bench.wait_for("b", |live| live.phase == Phase::KeepingOn);
    let running = bench.runner.running();
    assert_eq!(running.len(), 2);
    assert_eq!(running[0].uses[0].socket, "D16");
    assert_eq!(running[0].uses[0].module, "LED button");
    bench.runner.stop(first, StoppedBy::Stop, &Caller::Unnamed);
    bench.wait_for("a", |live| live.phase == Phase::Stopped);
    // An old page's Stop does nothing.
    bench.runner.stop(first, StoppedBy::Stop, &Caller::Unnamed);
    assert_eq!(bench.runner.running()[0].run, second);
    assert_eq!(bench.board.told(), ["D16 on", "D5 on", "D16 off"]);
    bench.runner.shut_down().unwrap();
    assert_eq!(bench.board.told().last().unwrap(), "D5 off");
    assert!(bench.board.taken().is_empty());
}

#[test]
fn a_part_that_panics_as_it_is_given_back_still_ends_its_run_and_lease() {
    let bench = bench();
    bench.board.panic_when_freed("D16");
    bench.start("a", &started(&light("D16"))).unwrap();
    bench.wait_for("a", |live| live.phase == Phase::KeepingOn);
    bench
        .runner
        .stop_project(&named("a"), StoppedBy::Stop, &Caller::Unnamed)
        .unwrap();
    assert!(bench.runner.running().is_empty());
    assert!(bench.start("b", &started(&light("D16"))).is_ok());
    bench.runner.shut_down().unwrap();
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
    assert!(bench.runner.live(&named("b")).is_none());
    bench
        .runner
        .stop_project(&named("a"), StoppedBy::Stop, &Caller::Unnamed)
        .unwrap();
    assert!(bench.start("b", &started(&light("D16"))).is_ok());
}

#[test]
fn a_clash_names_a_running_project_by_its_new_name() {
    let bench = bench();
    bench.start("a", &started(&light("D16"))).unwrap();
    bench.runner.renamed(&named("a"), "Doorbell");
    let refused = bench.start("b", &started(&light("D16"))).unwrap_err();
    assert_eq!(
        refused.problem.error.message(),
        "Doorbell is using the LED button on D16. Stop it first, or use another socket."
    );
}

#[test]
fn a_renamed_run_is_listed_by_its_new_name_and_wakes_every_page() {
    let bench = bench();
    bench.start("a", &started(&light("D16"))).unwrap();
    bench.wait_for("a", |live| live.phase == Phase::KeepingOn);
    let mut changes = bench.runner.changes();
    changes.mark_unchanged();
    bench.runner.renamed(&named("a"), "Doorbell");
    assert!(heard(&mut changes, Duration::from_secs(5)));
    let names: Vec<String> = bench
        .runner
        .running()
        .into_iter()
        .map(|run| run.name)
        .collect();
    assert_eq!(names, ["Doorbell"]);
}

#[test]
fn renaming_a_project_that_is_not_running_changes_nothing() {
    let bench = bench();
    bench.start("a", &started(&light("D16"))).unwrap();
    bench.wait_for("a", |live| live.phase == Phase::KeepingOn);
    let mut changes = bench.runner.changes();
    changes.mark_unchanged();
    bench.runner.renamed(&named("b"), "Doorbell");
    assert!(!heard(&mut changes, Duration::from_millis(50)));
    let names: Vec<String> = bench
        .runner
        .running()
        .into_iter()
        .map(|run| run.name)
        .collect();
    assert_eq!(names, ["Project a"]);
}

#[test]
fn zonk_again_replaces_the_run_and_keeps_its_sockets() {
    let bench = bench();
    // Each run is waited for until it keeps its light on, so the events come in one order.
    let first = bench.start("a", &started(&light("D16"))).unwrap();
    bench.wait_for("a", |live| live.phase == Phase::KeepingOn);
    let second = bench.start("a", &started(&light("D16"))).unwrap();
    bench.wait_for("a", |live| live.phase == Phase::KeepingOn);
    assert_ne!(first, second);
    assert_eq!(bench.runner.running().len(), 1);
    let kinds: Vec<EventKind> = bench.kinds().into_iter().map(|(_, kind)| kind).collect();
    assert_eq!(
        kinds,
        [
            EventKind::Started,
            EventKind::KeepingOn,
            EventKind::Stopped,
            EventKind::Started,
            EventKind::KeepingOn
        ]
    );
}

#[test]
fn a_mistake_leaves_the_running_version_alone() {
    let bench = bench();
    let run = bench.start("a", &started(&light("D16"))).unwrap();
    let refused = bench
        .start("a", &started(r#"{"type":"zonk_wait","id":"w"}"#))
        .unwrap_err();
    assert_eq!(
        refused.problem.error,
        zonk_engine::BlockError::EmptySlot.into()
    );
    assert_eq!(refused.problem.block.as_deref(), Some("w"));
    assert_eq!(bench.runner.running()[0].run, run);
}

#[test]
fn changing_what_a_running_project_does_stops_it() {
    let bench = bench();
    let blocks = started(FOREVER);
    let run = bench.start("a", &blocks).unwrap();
    // Moved, the same blocks do the same thing, so it keeps running.
    let moved = blocks.replacen(r#""id":"top","#, r#""id":"top","x":40,"y":80,"#, 1);
    assert_ne!(moved, blocks);
    assert_eq!(
        bench
            .runner
            .stop_if_changed(&named("a"), &moved, &Caller::Unnamed),
        Edited::Same
    );
    assert_eq!(
        bench
            .runner
            .stop_if_changed(&named("b"), &moved, &Caller::Unnamed),
        Edited::NotRunning
    );
    assert_eq!(bench.runner.running()[0].run, run);
    // A longer wait does something else.
    let longer = blocks.replace("0.01", "0.02");
    assert_eq!(
        bench
            .runner
            .stop_if_changed(&named("a"), &longer, &Caller::Unnamed),
        Edited::Stopped
    );
    let live = bench.wait_for("a", |live| live.phase == Phase::Stopped);
    assert_eq!(live.run, run);
    assert_eq!(
        live.ended.as_deref(),
        Some("Stopped, because the blocks changed.")
    );
    let words: Vec<String> = bench.events.try_iter().map(|event| event.text).collect();
    assert_eq!(
        words,
        ["Started with ZONK!", "Stopped, because the blocks changed."]
    );
    assert_eq!(
        bench
            .runner
            .stop_if_changed(&named("a"), &longer, &Caller::Unnamed),
        Edited::NotRunning
    );
}

#[test]
fn blocks_that_cant_run_stop_a_running_project_too() {
    let bench = bench();
    bench.start("a", &started(&light("D16"))).unwrap();
    bench.wait_for("a", |live| live.phase == Phase::KeepingOn);
    let broken = started(r#"{"type":"zonk_wait","id":"w"}"#);
    assert_eq!(
        bench
            .runner
            .stop_if_changed(&named("a"), &broken, &Caller::Unnamed),
        Edited::Stopped
    );
    bench.wait_for("a", |live| live.phase == Phase::Stopped);
    assert!(bench.board.taken().is_empty(), "the light is off and free");
}

#[test]
fn a_run_that_ended_says_how() {
    let bench = bench();
    bench.start("a", &started(&log(TEXT))).unwrap();
    let live = bench.wait_for("a", |live| live.phase == Phase::Finished);
    assert_eq!(live.ended.as_deref(), Some("Finished."));
    let run = bench.start("b", &started(FOREVER)).unwrap();
    assert_eq!(
        bench.runner.live(&named("b")).unwrap().ended,
        None,
        "not while it runs"
    );
    bench.runner.stop(run, StoppedBy::Stop, &Caller::Unnamed);
    let live = bench.wait_for("b", |live| live.phase == Phase::Stopped);
    assert_eq!(live.ended.as_deref(), Some("Stopped."));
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
            shown: vec![Shown::new("37".into(), "").labeled("level")],
        }]
    );
    assert_eq!(bench.board.taken(), ["A0"]);
    let refused = bench.start("b", &both).unwrap_err();
    assert!(format!("{refused:?}").contains("A0"), "{refused:?}");
}

#[test]
fn a_temperature_sensor_shows_temperature_in_both_scales_and_humidity() {
    let bench = bench();
    let air = zonk_board::Air {
        celsius: 22.5,
        humidity: 41.0,
    };
    bench.board.set_air("D5", Ok(Some(air)));
    let fahrenheit = r#"{"type":"mod:temp_humidity:temperature","id":"t",
        "fields":{"SOCKET":"D5","SCALE":"F"}}"#;
    let both = started(&log(fahrenheit).replacen(
        r#""id":"log","#,
        &format!(r#""id":"log","next":{{"block":{FOREVER}}},"#),
        1,
    ));
    bench.start("a", &both).unwrap();
    let live = bench.wait_for("a", |live| live.blocks.contains("wait"));
    assert_eq!(
        live.readings[0].shown,
        [
            Shown::new("22.5".into(), "°C"),
            Shown::new("72.5".into(), "°F"),
            Shown::new("41".into(), "%").labeled("humidity"),
        ]
    );
}

#[test]
fn a_distance_is_shown_in_centimeters_and_inches() {
    let bench = bench();
    bench.board.set_distance("D22", Ok(Some(25.4)));
    // Read in inches by the blocks, and shown in both units, as every distance is.
    let inches = DISTANCE.replace(r#""UNIT":"cm""#, r#""UNIT":"in""#);
    let both = started(&log(&inches).replacen(
        r#""id":"log","#,
        &format!(r#""id":"log","next":{{"block":{FOREVER}}},"#),
        1,
    ));
    bench.start("a", &both).unwrap();
    let live = bench.wait_for("a", |live| live.blocks.contains("wait"));
    assert_eq!(
        live.readings[0].shown,
        [
            Shown::new("25.4".into(), "cm"),
            Shown::new("10.0".into(), "inches")
        ]
    );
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
            shown: vec![
                Shown::new("42.0".into(), "cm"),
                Shown::new("16.5".into(), "inches")
            ],
        }]
    );
    let lost = HardwareError::SensorNoEcho {
        socket: "D22".into(),
        misses: 3,
    };
    bench.board.set_distance("D22", Err(lost.clone()));
    bench.wait_for("a", |live| live.readings[0].shown.is_empty());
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
    bench
        .runner
        .stop_everything(StoppedBy::StopEverything, &Caller::Unnamed);
    let live = bench.wait_for("a", |live| live.phase == Phase::Stopped);
    assert_eq!(live.problems.len(), 1);
    // The line that says how it ended comes last, after the output that stayed on.
    let kinds: Vec<EventKind> = bench.kinds().into_iter().map(|(_, kind)| kind).collect();
    assert_eq!(
        kinds[kinds.len() - 2..],
        [EventKind::NotSafe, EventKind::Stopped]
    );
    // Zonk is told too, once, so it can end and have the output turned off.
    bench.not_safe.recv_timeout(PATIENCE).unwrap();
    bench.runner.shut_down().unwrap();
    assert!(bench.not_safe.try_recv().is_err());
}

/// Starts a light on D16, then breaks it and stops the project, so the light may still be on.
fn leave_a_light_on(bench: &Bench, of: &RunOf) {
    bench
        .start_of(of, "Night light", &started(&light("D16")))
        .unwrap();
    bench.wait_for_of(of, |live| live.phase == Phase::KeepingOn);
    bench.board.break_socket("D16");
    bench
        .runner
        .stop_everything(StoppedBy::StopEverything, &Caller::Unnamed);
}

#[test]
fn an_output_left_on_is_told_even_when_every_listener_is_behind() {
    // A listener that may not fall behind at all, and is never read, misses every event.
    let bench = bench_with(0, || {});
    leave_a_light_on(&bench, &named("a"));
    bench.wait_for("a", |live| live.phase == Phase::Stopped);
    assert!(bench.events.try_recv().is_err(), "it heard something");
    bench.not_safe.recv_timeout(PATIENCE).unwrap();
}

#[test]
fn a_run_that_ends_safely_never_says_an_output_is_on() {
    let bench = bench();
    bench.start("light", &started(&light("D16"))).unwrap();
    bench.start("log", &started(&log(TEXT))).unwrap();
    bench.wait_for("light", |live| live.phase == Phase::KeepingOn);
    bench.wait_for("log", |live| live.phase == Phase::Finished);
    bench
        .runner
        .stop_everything(StoppedBy::StopEverything, &Caller::Unnamed);
    bench.wait_for("light", |live| live.phase == Phase::Stopped);
    bench.runner.shut_down().unwrap();
    assert!(bench.not_safe.try_recv().is_err());
}

/// A store with one project, and the place of that project's newest log file.
fn store_with_a_project(folder: &Path) -> (Arc<Store>, ProjectId, PathBuf) {
    let store = Arc::new(Store::open(folder).unwrap());
    let id = store.create("Night light", "{}").unwrap().id;
    let file = folder.join("projects").join(id.as_str()).join("log.jsonl");
    (store, id, file)
}

#[cfg(target_os = "linux")]
#[test]
fn an_output_left_on_is_told_while_the_log_waits_for_the_card() {
    let folder = tempfile::tempdir().unwrap();
    let (store, id, file) = store_with_a_project(folder.path());
    // Writing to a pipe waits until something reads it, as a slow card would.
    let made = Command::new("mkfifo").arg(&file).status();
    assert!(made.unwrap().success());
    let bench = bench();
    let logged = NotSafeLogged::default();
    let recorder = record(bench.runner.listen(), Arc::clone(&store), logged.clone()).unwrap();
    leave_a_light_on(&bench, &RunOf::Project(id.clone()));
    // Nothing has read the pipe, so the log can't have been written yet.
    bench.not_safe.recv_timeout(PATIENCE).unwrap();
    assert!(!logged.wait(Duration::ZERO));
    // Lets the write go on, and the writes after it go to a plain file.
    let mut pipe = fs::File::open(&file).unwrap();
    fs::remove_file(&file).unwrap();
    pipe.read_to_end(&mut Vec::new()).unwrap();
    bench.runner.shut_down().unwrap();
    drop(bench);
    recorder.finish();
}

#[test]
fn the_not_safe_line_is_in_the_log_by_the_time_zonk_has_waited_for_it() {
    let folder = tempfile::tempdir().unwrap();
    let (store, id, _file) = store_with_a_project(folder.path());
    let logged = NotSafeLogged::default();
    let waits = logged.clone();
    // As `zonk serve` does, before it ends.
    let bench = bench_with(LISTENER_LIMIT, move || {
        // The log is looked at below, so it doesn't matter here whether it has the line.
        let _logged: bool = waits.wait(PATIENCE);
    });
    let recorder = record(bench.runner.listen(), Arc::clone(&store), logged).unwrap();
    leave_a_light_on(&bench, &RunOf::Project(id.clone()));
    bench.not_safe.recv_timeout(PATIENCE).unwrap();
    // Another store on the same folder holds no lines, so it sees only what is in the file.
    let on_card = Store::open(folder.path()).unwrap();
    let log = on_card.newest_lines(&id, 10).unwrap();
    let kinds: Vec<EntryKind> = log.iter().map(|entry| entry.kind).collect();
    assert_eq!(kinds[..2], [EntryKind::Started, EntryKind::NotSafe]);
    bench.runner.shut_down().unwrap();
    drop(bench);
    recorder.finish();
}

#[test]
fn only_so_many_projects_run_at_once() {
    let bench = bench();
    for number in 0..MOST_RUNNING {
        bench.start(&number.to_string(), &started(FOREVER)).unwrap();
    }
    let refused = bench.start("one more", &started(FOREVER)).unwrap_err();
    let most = MOST_RUNNING;
    assert_eq!(
        refused.problem.error.downcast_ref(),
        Some(&RunError::TooManyRunning { most })
    );
    // One that is running already can start again.
    assert!(bench.start("0", &started(FOREVER)).is_ok());
    bench.runner.shut_down().unwrap();
    assert!(bench.runner.running().is_empty());
}

#[test]
fn without_a_board_starting_says_why() {
    let missing = ZonkError::from(HardwareError::GpioUnavailable {
        detail: "no pins".into(),
    });
    let sockets = Sockets {
        digital: vec!["D5".into(), "D16".into(), "D22".into()],
        analog: Vec::new(),
        i2c: Vec::new(),
        pwm: Vec::new(),
    };
    let modules = Modules::read(&[], &sockets);
    let runner = Runner::new(Err(missing.clone()), modules, &sockets, || {});
    let refused = runner.start(Request {
        of: &named("a"),
        name: "a",
        workspace: &started(&light("D16")),
        by: StartedBy::Pi,
        caller: &Caller::Unnamed,
        seed: 1,
        breakpoints: &BTreeSet::new(),
        slow: None,
    });
    assert_eq!(refused.unwrap_err().problem.error, missing);
    assert_eq!(runner.board_problem(), Some(&missing));
    assert!(
        runner
            .stop_project(&named("a"), StoppedBy::Deleted, &Caller::Unnamed)
            .is_ok()
    );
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

#[test]
fn a_project_goes_step_by_step_until_told_to_keep_going() {
    let bench = bench();
    let light = light("D16");
    let light = light.strip_suffix('}').unwrap();
    let blocks = started(&format!(r#"{light},"next":{{"block":{FOREVER}}}}}"#));
    let run = bench
        .runner
        .start(Request {
            of: &named("a"),
            name: "Project a",
            workspace: &blocks,
            by: StartedBy::Step,
            caller: &Caller::Unnamed,
            seed: 1,
            breakpoints: &BTreeSet::new(),
            slow: None,
        })
        .unwrap();
    let next = |block: &'static str| move |live: &Live| next_block(live) == Some(block);
    let live = bench.wait_for("a", next("light-D16"));
    assert!(is_paused(&live));
    assert_eq!(live.phase, Phase::Running);
    assert!(bench.board.told().is_empty());
    bench.runner.step(run);
    bench.wait_for("a", next("loop"));
    assert_eq!(bench.board.told(), ["D16 on"]);
    bench.runner.step(run);
    bench.wait_for("a", next("wait"));
    bench.runner.step(run);
    bench.wait_for("a", next("loop"));
    bench.runner.keep_going(run);
    let live = bench.wait_for("a", |live| !is_paused(live) && live.blocks.contains("wait"));
    assert_eq!(next_block(&live), None);
    // Pause pauses it again, and Stop works while it is paused.
    bench.runner.pause(run);
    bench.wait_for("a", |live| next_block(live).is_some());
    bench.runner.stop(run, StoppedBy::Stop, &Caller::Unnamed);
    let live = bench.wait_for("a", |live| live.phase == Phase::Stopped);
    assert_eq!(live.inside, None, "an ended run has nothing inside to show");
    assert_eq!(bench.board.told(), ["D16 on", "D16 off"]);
    // An old page can't do anything to a run that has ended.
    bench.runner.step(run);
    bench.runner.keep_going(run);
    bench.runner.pause(run);
    bench.runner.set_breakpoints(run, BTreeSet::new());
    let first = bench.events.try_iter().next().unwrap();
    assert_eq!(first.text, "Started, one step at a time.");
}

#[test]
fn step_over_and_step_out_run_functions_whole_and_pages_see_the_call_stack() {
    let bench = bench();
    // when started: blink times 2, then turn the light on. blink: wait, then log its input.
    let workspace = r#"{"zonk_functions":[{"id":"f","name":"blink",
            "inputs":[{"id":"t","name":"times","type":"Number"}],"gives":null}],
        "blocks":{"blocks":[
        {"type":"zonk_when_started","id":"top","next":{"block":
            {"type":"zonk_call","id":"call","fields":{"FUNCTION":"f"},"inputs":{"IN_t":{"shadow":
                {"type":"zonk_number","id":"n","fields":{"NUM":2}}}},"next":{"block":
            {"type":"mod:led_button:set_light","id":"light","fields":{"SOCKET":"D16","STATE":"on"}}}}}},
        {"type":"zonk_function","id":"def","fields":{"FUNCTION":"f"},"next":{"block":
            {"type":"zonk_wait","id":"wait","inputs":{"SECONDS":{"shadow":
                {"type":"zonk_number","id":"s","fields":{"NUM":0}}}},"next":{"block":
            {"type":"zonk_log","id":"log","inputs":{"TEXT":{"block":
                {"type":"zonk_input","id":"input","fields":{"INPUT":"t"}}}}}}}}}]}}"#;
    let run = bench
        .runner
        .start(Request {
            of: &named("a"),
            name: "Project a",
            workspace,
            by: StartedBy::Step,
            caller: &Caller::Unnamed,
            seed: 1,
            breakpoints: &BTreeSet::new(),
            slow: None,
        })
        .unwrap();
    let next = |block: &'static str| move |live: &Live| next_block(live) == Some(block);
    let live = bench.wait_for("a", next("call"));
    assert!(!live.inside.unwrap().can_step_out);
    // Step goes in, and the page sees the function and its input.
    bench.runner.step(run);
    let live = bench.wait_for("a", next("wait"));
    let inside = live.inside.unwrap();
    assert!(inside.can_step_out);
    assert_eq!(
        inside.stacks[0].calls,
        [CallNow {
            function: "blink".into(),
            block: "call".into(),
            inputs: vec![VariableNow {
                name: "times".into(),
                value: ValueNow::Number(2.0),
                touched: None,
            }],
        }]
    );
    // Step out runs the rest of it.
    bench.runner.step_out(run);
    let live = bench.wait_for("a", next("light"));
    assert!(live.inside.unwrap().stacks[0].calls.is_empty());
    bench.runner.stop(run, StoppedBy::Stop, &Caller::Unnamed);
    bench.wait_for("a", |live| live.phase == Phase::Stopped);
    // Step over runs it whole.
    let run = bench.start_stepping("a", workspace);
    bench.wait_for("a", next("call"));
    bench.runner.step_over(run);
    bench.wait_for("a", next("light"));
    assert!(!bench.board.told().contains(&"D16 on".to_owned()));
    bench.runner.stop(run, StoppedBy::Stop, &Caller::Unnamed);
    // An old page can't do anything to a run that has ended.
    bench.wait_for("a", |live| live.phase == Phase::Stopped);
    bench.runner.step_over(run);
    bench.runner.step_out(run);
}

fn next_block(live: &Live) -> Option<&str> {
    live.inside.as_ref()?.next_block.as_deref()
}

fn is_paused(live: &Live) -> bool {
    live.inside.as_ref().is_some_and(|inside| inside.paused)
}

#[test]
fn a_breakpoint_pauses_a_run_and_pages_see_its_variables_and_stacks() {
    let bench = bench();
    let workspace = r#"{"variables":[{"id":"c","name":"count","type":"Number"}],
        "blocks":{"blocks":[{"type":"zonk_when_started","id":"top","next":{"block":
        {"type":"zonk_forever","id":"loop","inputs":{"DO":{"block":
        {"type":"math_change","id":"change","fields":{"VAR":{"id":"c"}},
         "inputs":{"DELTA":{"shadow":{"type":"zonk_number","id":"n","fields":{"NUM":1}}}}}}}}}}]}}"#;
    let run = bench
        .runner
        .start(Request {
            of: &named("a"),
            name: "Project a",
            workspace,
            by: StartedBy::Zonk,
            caller: &Caller::Unnamed,
            seed: 1,
            breakpoints: &BTreeSet::from(["change".to_owned()]),
            slow: None,
        })
        .unwrap();
    let live = bench.wait_for("a", |live| next_block(live) == Some("change"));
    let inside = live.inside.unwrap();
    assert_eq!(
        inside.variables,
        [VariableNow {
            name: "count".into(),
            value: ValueNow::Number(0.0),
            touched: None,
        }]
    );
    assert_eq!(inside.stacks[0].top, "top");
    assert_eq!(inside.stacks[0].doing, DoingNow::Paused);
    bench.runner.keep_going(run);
    let counted = |live: &Live| {
        let inside = live.inside.as_ref();
        inside.is_some_and(|inside| inside.variables[0].value == ValueNow::Number(1.0))
    };
    let live = bench.wait_for("a", |live| counted(live) && is_paused(live));
    assert_eq!(
        next_block(&live),
        Some("change"),
        "it goes once round the loop"
    );
    bench.runner.set_breakpoints(run, BTreeSet::new());
    bench.runner.keep_going(run);
    let live = bench.wait_for("a", |live| !is_paused(live) && live.inside.is_some());
    assert_eq!(live.inside.unwrap().stacks[0].doing, DoingNow::Running);
    bench.runner.stop(run, StoppedBy::Stop, &Caller::Unnamed);
}

#[test]
fn one_step_from_a_breakpoint_does_one_block_and_stays_paused_before_the_next() {
    let bench = bench();
    let blocks = started(
        r#"{"type":"mod:led_button:set_light","id":"first",
            "fields":{"SOCKET":"D16","STATE":"on"},"next":{"block":
            {"type":"mod:led_button:set_light","id":"second",
             "fields":{"SOCKET":"D16","STATE":"off"}}}}"#,
    );
    let run = bench
        .runner
        .start(Request {
            of: &named("a"),
            name: "Project a",
            workspace: &blocks,
            by: StartedBy::Zonk,
            caller: &Caller::Unnamed,
            seed: 1,
            breakpoints: &BTreeSet::from(["first".to_owned()]),
            slow: None,
        })
        .unwrap();
    let paused_before =
        |block: &'static str| move |live: &Live| is_paused(live) && next_block(live) == Some(block);
    bench.wait_for("a", paused_before("first"));
    assert!(bench.board.told().is_empty());
    bench.runner.step(run);
    bench.wait_for("a", paused_before("second"));
    // A paused run looks again every few milliseconds, and no look goes on by itself.
    thread::sleep(Duration::from_millis(300));
    let live = bench.runner.live(&named("a")).unwrap();
    assert_eq!(live.phase, Phase::Running);
    assert!(paused_before("second")(&live), "{live:?}");
    assert_eq!(bench.board.told(), ["D16 on"]);
    bench.runner.keep_going(run);
    bench.wait_for("a", |live| live.phase == Phase::Finished);
    // The second block, then the end of the run, which makes every output safe.
    assert_eq!(bench.board.told(), ["D16 on", "D16 off", "D16 off"]);
}

#[test]
fn slow_motion_holds_each_block_and_can_be_turned_off_while_it_runs() {
    let bench = bench();
    let workspace = started(&light("D16"));
    let run = bench
        .runner
        .start(Request {
            of: &named("a"),
            name: "Project a",
            workspace: &workspace,
            by: StartedBy::Zonk,
            caller: &Caller::Unnamed,
            seed: 1,
            breakpoints: &BTreeSet::new(),
            slow: Some(Duration::from_secs(2)),
        })
        .unwrap();
    let live = bench.wait_for("a", |live| live.inside.is_some());
    let inside = live.inside.unwrap();
    assert_eq!(inside.slow, Some(2.0));
    assert_eq!(inside.stacks[0].doing, DoingNow::Running);
    assert_eq!(inside.stacks[0].block.as_deref(), Some("light-D16"));
    assert!(bench.board.told().is_empty(), "it waits before the light");
    bench.runner.set_slow(run, None);
    bench.wait_for("a", |_| !bench.board.told().is_empty());
    bench.runner.stop(run, StoppedBy::Stop, &Caller::Unnamed);
}

/// Starts this many projects at once on threads, each needing D16. Gives each project's result.
fn race(runner: &Runner, racers: usize, round: usize) -> Vec<(String, Result<RunId, Refused>)> {
    let ready = std::sync::Barrier::new(racers);
    let workspace = started(&light("D16"));
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..racers)
            .map(|racer| {
                let (ready, workspace) = (&ready, &workspace);
                scope.spawn(move || {
                    let project = format!("p{round}-{racer}");
                    let name = format!("Project {project}");
                    let breakpoints = BTreeSet::new();
                    ready.wait();
                    let result = runner.start(Request {
                        of: &named(&project),
                        name: &name,
                        workspace,
                        by: StartedBy::Zonk,
                        caller: &Caller::Unnamed,
                        seed: 1,
                        breakpoints: &breakpoints,
                        slow: None,
                    });
                    (project, result)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|racer| racer.join().unwrap())
            .collect()
    })
}

#[test]
fn of_several_starts_racing_for_one_socket_exactly_one_wins() {
    let bench = bench();
    // Each round can only show a missing lock by chance, so there are many. Without the lock
    // that makes starts take turns, this failed 9 runs in 10.
    for round in 0..150 {
        let results = race(&bench.runner, 12, round);
        let won: Vec<_> = results
            .iter()
            .filter(|(_, result)| result.is_ok())
            .collect();
        assert_eq!(won.len(), 1, "exactly one start gets the socket");
        let (winner, run) = (&won[0].0, *won[0].1.as_ref().unwrap());
        for (_, result) in results.iter().filter(|(_, result)| result.is_err()) {
            let refused = result.as_ref().unwrap_err();
            assert_eq!(refused.holder, Some(run));
            assert_eq!(
                refused.problem.error.message(),
                format!(
                    "Project {winner} is using the LED button on D16. Stop it first, or use \
                     another socket."
                )
            );
        }
        assert_eq!(bench.board.taken(), ["D16"]);
        bench
            .runner
            .stop_project(&named(winner), StoppedBy::Stop, &Caller::Unnamed)
            .unwrap();
    }
}

fn entries(events: &Receiver<Event>) -> Vec<(EventKind, String)> {
    let events = events.try_iter();
    events.map(|event| (event.kind, event.text)).collect()
}

#[test]
fn every_listener_hears_every_event_of_a_run_in_order() {
    let bench = bench();
    let second = bench.runner.listen();
    bench.start("a", &started(&log(TEXT))).unwrap();
    bench.wait_for("a", |live| live.phase == Phase::Finished);
    bench.runner.shut_down().unwrap();
    let first = entries(&bench.events);
    let kinds: Vec<EventKind> = first.iter().map(|(kind, _)| *kind).collect();
    assert_eq!(kinds.first(), Some(&EventKind::Started), "{first:?}");
    assert_eq!(kinds.last(), Some(&EventKind::Finished), "{first:?}");
    assert!(first.iter().any(|(_, text)| text == "hi"), "{first:?}");
    assert_eq!(entries(&second), first);
}

#[test]
fn a_listener_that_never_reads_does_not_hold_up_a_project() {
    let bench = bench();
    let deaf = bench.runner.listen_behind(1);
    let began = Instant::now();
    bench.start("a", &started(&log(TEXT))).unwrap();
    bench.wait_for("a", |live| live.phase == Phase::Finished);
    bench.runner.shut_down().unwrap();
    assert!(began.elapsed() < Duration::from_secs(5));
    let all = entries(&bench.events);
    assert!(all.len() >= 3, "{all:?}");
    // It has the one event it had room for, and missed the rest.
    assert_eq!(entries(&deaf), all[..1]);
}

#[test]
fn a_listener_that_went_away_is_forgotten() {
    let bench = bench();
    drop(bench.runner.listen());
    bench.start("a", &started(&log(TEXT))).unwrap();
    bench.wait_for("a", |live| live.phase == Phase::Finished);
    assert_eq!(lock(&bench.runner.shared.listeners).len(), 1);
    assert_eq!(bench.kinds().first().unwrap().1, EventKind::Started);
}

#[test]
fn what_a_listener_misses_is_counted_in_the_log() {
    let event = Event {
        of: named("a"),
        seconds: 0.0,
        when: SystemTime::now(),
        kind: EventKind::Started,
        text: "Started.".into(),
        detail: None,
        block: None,
    };
    let (events, heard) = sync_channel(1);
    let mut listener = Listener { events, missed: 0 };
    let ((), notes) = zonk_util::log::logged(|| {
        assert!(listener.hear(&event));
        assert!(listener.hear(&event), "full, but still listening");
        assert!(listener.hear(&event));
    });
    assert_eq!(listener.missed, 2);
    assert_eq!(notes.matches("too far behind").count(), 1, "{notes}");
    assert_eq!(heard.try_iter().count(), 1);
    let ((), notes) = zonk_util::log::logged(|| assert!(listener.hear(&event)));
    assert!(notes.contains("missed=2"), "{notes}");
    assert_eq!(listener.missed, 0);
    drop(heard);
    assert!(!listener.hear(&event), "nobody is there any more");
}

#[test]
fn two_projects_clash_over_the_first_socket_both_want() {
    let lease = |socket: &str, module: &str| Lease {
        socket: socket.into(),
        module: module.into(),
    };
    let taken = [
        lease("D5", "buzzer"),
        lease("D16", "light"),
        lease("A0", "knob"),
    ];
    assert_eq!(clash(&taken, &[]), None);
    assert_eq!(clash(&[], &taken), None);
    assert_eq!(clash(&taken, &[lease("D22", "light")]), None);
    // The socket decides, not the module in it, and the answer is what the first one has.
    let wanted = [lease("A0", "light sensor"), lease("D16", "light")];
    assert_eq!(clash(&taken, &wanted), Some(&taken[1]));
    assert_eq!(clash(&taken, &wanted[..1]), Some(&taken[2]));
}

#[test]
fn the_log_says_who_started_and_who_stopped_a_run() {
    let bench = bench();
    let page = Caller::Page("tab-1".parse().unwrap());
    let (workspace, none, a) = (started(FOREVER), BTreeSet::new(), named("a"));
    let request = |caller| Request {
        of: &a,
        name: "A",
        workspace: &workspace,
        by: StartedBy::Zonk,
        caller,
        seed: 1,
        breakpoints: &none,
        slow: None,
    };
    let run = bench.runner.start(request(&page)).unwrap();
    bench.runner.stop(run, StoppedBy::Stop, &Caller::Unnamed);
    bench.runner.wait_for_end(Some(run)).unwrap();
    // Started again by the Pi, and stopped by ZONK! pressed at a terminal.
    bench.runner.start(request(&Caller::Pi)).unwrap();
    let again = bench.runner.start(request(&Caller::Terminal)).unwrap();
    bench.runner.shut_down().unwrap();
    assert_eq!(bench.runner.run_of(&named("a")), None, "{again:?}");
    let events: Vec<Event> = bench.events.try_iter().collect();
    let said = |kind: EventKind| -> Vec<String> {
        let of_kind = events.iter().filter(|event| event.kind == kind);
        of_kind
            .map(|event| event.detail.clone().unwrap_or_default())
            .collect()
    };
    assert_eq!(
        said(EventKind::Started),
        [
            "started by page tab-1",
            "started by Zonk itself",
            "started by the terminal"
        ]
    );
    assert_eq!(
        said(EventKind::Stopped),
        [
            "stopped by a request that named no page",
            "stopped by the terminal",
            "stopped by Zonk itself"
        ]
    );
    // The words a student reads say how, not who.
    let words: Vec<&str> = events
        .iter()
        .filter(|event| event.kind == EventKind::Started)
        .map(|event| event.text.as_str())
        .collect();
    assert!(
        words.iter().all(|words| !words.contains("tab-1")),
        "{words:?}"
    );
}
