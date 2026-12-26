//! Runs checks against the real server, as the program does against a Pi. Only the board is
//! pretend.
#![expect(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic,
    reason = "these are test helpers, and a test that can't go on should stop"
)]

use std::{
    collections::VecDeque,
    io::{Read, Write},
    net::{IpAddr, Ipv4Addr, TcpListener},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use serde_json::{Value as Json, json};
use zonk_board::MemoryBoard;
use zonk_errors::ZonkError;
use zonk_pi_test::{
    PiTestError,
    check::{Check, Expect, Part, Person as Asked, Wanted},
    command,
    person::{Answer, Person, Terminal},
    pi::Pi,
    report::{Checked, Report, Verdict},
    run::run_checks,
};
use zonk_runner::Recorder;
use zonk_store::Store;
use zonk_web::{
    Access, Site, serve,
    testing::{app_on, seen, store},
};

/// The class code of the Pi in these tests.
const CODE: &str = "rocket";

/// A server on a board in memory, on a port of this computer.
struct Bench {
    _folder: tempfile::TempDir,
    app: Arc<Site>,
    address: String,
    runtime: Option<tokio::runtime::Runtime>,
    _recorder: Recorder,
}

impl Bench {
    fn new(access: Access) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let board = MemoryBoard::new();
        let projects = Arc::new(Store::open(folder.path()).unwrap());
        let (app, recorder) = app_on(&board, &projects, folder.path(), access, &[]).unwrap();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let (ready, address) = mpsc::channel();
        runtime.spawn(serve(
            Arc::clone(&app),
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            0,
            move |address| ready.send(address).unwrap(),
            std::future::pending(),
        ));
        let address = address.recv().unwrap().to_string();
        Self {
            _folder: folder,
            app,
            address,
            runtime: Some(runtime),
            _recorder: recorder,
        }
    }

    /// A Pi that asks for [`CODE`].
    fn with_code() -> Self {
        Self::new(Access::Code(CODE.into()))
    }

    /// Turns the Pi off.
    fn turn_off(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_timeout(Duration::from_secs(5));
        }
    }

    /// Someone else at this Pi, with a page of their own.
    fn someone_else(&self) -> Pi {
        let (mut pi, _) = Pi::reach(&self.address).unwrap();
        pi.log_in(CODE).unwrap();
        pi
    }

    /// The names of the projects in the list, and of those in the trash.
    fn projects(&self) -> (Vec<String>, Vec<String>) {
        let projects = store(&self.app);
        let names = |all: Vec<zonk_store::Summary>| {
            let mut names: Vec<String> = all.into_iter().map(|project| project.name).collect();
            names.sort();
            names
        };
        (names(projects.list()), names(projects.deleted().unwrap()))
    }

    /// The names of the projects that are running.
    fn running(&self) -> Vec<String> {
        let seen = seen(&self.app, "looking", None).unwrap();
        let running = seen["running"].as_array().unwrap().iter();
        running
            .map(|run| run["name"].as_str().unwrap().to_owned())
            .collect()
    }

    /// Runs these checks with these lines typed, and gives the report and what was shown.
    fn check(&self, checks: &[Check], typed: &[&str]) -> (Report, String) {
        let mut out = Vec::new();
        let mut person = Terminal::new(typing(typed), &mut out);
        let stop = AtomicBool::new(false);
        let code = || Ok(CODE.to_owned());
        let report = run_checks(&self.address, checks, true, code, &mut person, &stop);
        (report.unwrap(), String::from_utf8(out).unwrap())
    }
}

/// Gives these lines as if they were typed, then nothing more.
fn typing(lines: &[&str]) -> impl FnMut() -> Option<String> + use<> {
    let mut lines: VecDeque<String> = lines.iter().map(|line| (*line).to_owned()).collect();
    move || lines.pop_front()
}

fn number(id: &str, number: f64) -> Json {
    json!({ "shadow": { "type": "zonk_number", "id": id, "fields": { "NUM": number } } })
}

fn print(id: &str, text: &str) -> Json {
    json!({ "type": "zonk_print", "id": id, "inputs": { "TEXT": { "shadow": {
        "type": "zonk_text", "id": format!("{id}-text"), "fields": { "TEXT": text },
    } } } })
}

fn wait(seconds: f64) -> Json {
    json!({ "type": "zonk_wait", "id": "wait", "inputs": { "SECONDS": number("s", seconds) } })
}

fn light() -> Json {
    json!({ "type": "mod:led:set_led", "id": "light",
        "fields": { "SOCKET": "D16", "STATE": "on" } })
}

fn forever(inside: Json) -> Json {
    json!({ "type": "zonk_forever", "id": "loop", "inputs": { "DO": { "block": inside } } })
}

/// A saved project with one "when started" stack of these blocks.
fn started(blocks: &[Json]) -> String {
    let mut below = Json::Null;
    for block in blocks.iter().rev() {
        let mut block = block.clone();
        if !below.is_null() {
            block["next"] = json!({ "block": below });
        }
        below = block;
    }
    let top = json!({ "type": "zonk_when_started", "id": "top", "next": { "block": below } });
    json!({
        "blocks": { "blocks": [top] },
        "variables": [{ "name": "count", "id": "count", "type": "Number" }],
    })
    .to_string()
}

/// A check of this project that needs no person and must end by itself. Its time limit is
/// long, so a busy computer doesn't fail a test.
fn check(name: &str, project: &str) -> Check {
    Check {
        folder: format!("checks/{name}"),
        name: name.to_owned(),
        limit: Duration::from_secs(30),
        parts: Vec::new(),
        person: None,
        expect: Expect::default(),
        workspace: serde_json::from_str(project).unwrap(),
    }
}

fn asks(question: &str) -> Option<Asked> {
    Some(Asked {
        to_do: None,
        question: question.to_owned(),
    })
}

fn lines(lines: &[&str]) -> Option<Vec<String>> {
    Some(lines.iter().map(|line| (*line).to_owned()).collect())
}

/// The only check in a report.
fn only(report: &Report) -> &Checked {
    assert_eq!(report.checks.len(), 1, "{report:?}");
    report.checks.first().unwrap()
}

fn pi_test_error(error: &ZonkError) -> &PiTestError {
    error
        .downcast_ref()
        .unwrap_or_else(|| panic!("another kind of error: {error}"))
}

#[test]
fn a_check_that_does_what_it_should_passes_and_leaves_nothing_behind() {
    let bench = Bench::with_code();
    let mut blinks = check(
        "Blinks",
        &started(&[light(), print("a", "on"), print("b", "off")]),
    );
    blinks.parts = vec![Part {
        part: "LED".into(),
        socket: "D16".into(),
    }];
    blinks.person = asks("Did the light come on?");
    blinks.expect.printed = lines(&["on", "off"]);
    let (report, shown) = bench.check(&[blinks], &["", "yes"]);
    assert_eq!(report.pi, "zonk-07");
    assert_eq!(report.version, env!("CARGO_PKG_VERSION"));
    assert!(!report.cut_short);
    let checked = only(&report);
    assert_eq!(checked.verdict(), Verdict::Passed, "{checked:?}");
    assert_eq!(checked.printed, ["on", "off"]);
    assert_eq!(checked.wrong, [] as [&str; 0]);
    assert_eq!(
        checked.asked,
        Some(("Did the light come on?".into(), Answer::Yes))
    );
    assert_eq!(
        shown,
        "\nCheck: Blinks\nPlug in: LED in D16\nPress Enter to start, or type skip.\n\
         It is running now.\nDid the light come on?\nType yes, no or skip.\n"
    );
    assert_eq!(bench.projects(), (vec![], vec![]));
    assert_eq!(bench.running(), [] as [&str; 0]);
}

#[test]
fn a_person_who_says_no_or_skips_is_recorded_and_one_who_skips_first_runs_nothing() {
    let bench = Bench::with_code();
    let mut lit = check("Lit", &started(&[print("a", "on")]));
    lit.person = asks("Did the light come on?");
    let checks = [lit.clone(), lit.clone(), lit];
    let (report, _) = bench.check(&checks, &["", "what?", "no", "y", "skip", "skip"]);
    let verdicts: Vec<Verdict> = report.checks.iter().map(Checked::verdict).collect();
    assert_eq!(
        verdicts,
        [Verdict::DidNotPass, Verdict::Skipped, Verdict::Skipped]
    );
    let answers = report.checks.iter();
    let answers: Vec<Option<Answer>> = answers
        .map(|check| check.asked.as_ref().map(|(_, answer)| *answer))
        .collect();
    assert_eq!(answers, [Some(Answer::No), Some(Answer::Skipped), None]);
    let skipped = report.checks.last().unwrap();
    assert_eq!(
        skipped.left_out.as_deref(),
        Some("You skipped it before it started.")
    );
    assert_eq!(skipped.printed, [] as [&str; 0]);
    assert_eq!(bench.projects(), (vec![], vec![]));
}

#[test]
fn a_check_whose_output_is_wrong_does_not_pass() {
    let bench = Bench::with_code();
    let mut wrong = check("Counts", &started(&[print("a", "1"), print("b", "3")]));
    wrong.expect.printed = lines(&["1", "2"]);
    let (report, _) = bench.check(&[wrong], &[]);
    let checked = only(&report);
    assert_eq!(checked.verdict(), Verdict::DidNotPass);
    assert_eq!(checked.printed, ["1", "3"]);
    assert_eq!(checked.ended.as_deref(), Some("Finished."));
    assert_eq!(
        checked.wrong,
        ["Line 2 should be \"2\", but Zonk printed \"3\"."]
    );
    assert_eq!(bench.projects(), (vec![], vec![]));
}

#[test]
fn a_check_that_runs_too_long_is_stopped_at_its_time_limit() {
    let bench = Bench::with_code();
    let mut endless = check("Endless", &started(&[light(), forever(wait(0.05))]));
    endless.limit = Duration::from_millis(600);
    endless.person = asks("Is the light on?");
    let (report, _) = bench.check(&[endless], &["", "yes"]);
    let checked = only(&report);
    assert_eq!(checked.verdict(), Verdict::DidNotPass);
    assert_eq!(
        checked.wrong,
        ["It was still running after 0.6 seconds, so I stopped it."]
    );
    // The person is still asked, and their answer kept.
    assert_eq!(
        checked.asked.as_ref().map(|(_, answer)| *answer),
        Some(Answer::Yes)
    );
    assert_eq!(bench.running(), [] as [&str; 0]);
    assert_eq!(bench.projects(), (vec![], vec![]));
}

#[test]
fn a_check_that_neednt_end_is_stopped_once_it_showed_everything() {
    let bench = Bench::with_code();
    let set = json!({ "type": "variables_set", "id": "set",
        "fields": { "VAR": { "id": "count" } }, "inputs": { "VALUE": number("three", 3.0) } });
    let project = started(&[set, print("a", "ready"), forever(wait(0.05))]);
    let mut waits = check("Waits", &project);
    waits.limit = Duration::from_secs(20);
    waits.expect.ends = false;
    waits.expect.printed = lines(&["ready"]);
    waits
        .expect
        .variables
        .insert("count".into(), Wanted::Number(3.0));
    let mut never = waits.clone();
    never.name = "Never".into();
    never.limit = Duration::from_millis(1_500);
    never
        .expect
        .variables
        .insert("count".into(), Wanted::Number(4.0));
    let (report, _) = bench.check(&[waits, never], &[]);
    let verdicts: Vec<Verdict> = report.checks.iter().map(Checked::verdict).collect();
    assert_eq!(verdicts, [Verdict::Passed, Verdict::DidNotPass]);
    assert_eq!(
        report.checks.last().unwrap().wrong,
        [
            "After 1.5 seconds it still hadn't shown everything I wanted.",
            "The variable count should be 4, but it was 3.",
        ]
    );
    assert_eq!(bench.running(), [] as [&str; 0]);
    assert_eq!(bench.projects(), (vec![], vec![]));
}

#[test]
fn a_problem_zonk_shows_passes_only_if_the_check_wants_it() {
    let bench = Bench::with_code();
    let divide = json!({ "type": "zonk_log", "id": "log", "inputs": { "TEXT": { "block": {
        "type": "zonk_math", "id": "sum", "fields": { "OP": "divide" }, "inputs": {
            "A": number("n", 1.0), "B": number("m", 0.0),
        },
    } } } });
    let surprised = check("Surprised", &started(&[divide]));
    let mut wanted = surprised.clone();
    wanted.name = "Wanted".into();
    wanted.expect.problem = Some("I can't divide by zero. Check the number after the ÷.".into());
    let (report, _) = bench.check(&[surprised, wanted], &[]);
    let verdicts: Vec<Verdict> = report.checks.iter().map(Checked::verdict).collect();
    assert_eq!(
        verdicts,
        [Verdict::DidNotPass, Verdict::Passed],
        "{report:?}"
    );
    let surprised = report.checks.first().unwrap();
    assert_eq!(
        surprised.problems,
        ["I can't divide by zero. Check the number after the ÷."]
    );
    assert_eq!(
        surprised.wrong,
        [
            "The check doesn't want this problem: I can't divide by zero. Check the number after the ÷."
        ]
    );
}

#[test]
fn a_check_the_pi_refuses_says_why_and_other_projects_are_left_alone() {
    let bench = Bench::with_code();
    // Someone else has three projects: one running with the LED, one idle and one in the trash.
    let other = bench.someone_else();
    let workspace = |project: &str| -> Box<serde_json::value::RawValue> {
        serde_json::from_str(project).unwrap()
    };
    let alarm = other
        .make("Alarm", &workspace(&started(&[light()])))
        .unwrap();
    other.run(&alarm).unwrap();
    other
        .make("Idle", &workspace(&started(&[wait(0.1)])))
        .unwrap();
    let old = store(&bench.app).create("Old", "{}").unwrap();
    store(&bench.app).delete(&old.id).unwrap();
    let before = (
        vec!["Alarm".to_owned(), "Idle".to_owned()],
        vec!["Old".to_owned()],
    );
    assert_eq!(bench.projects(), before);

    let mut clash = check("Clash", &started(&[light()]));
    clash.person = asks("Did the light come on?");
    let fine = check("Fine", &started(&[print("a", "hi")]));
    let (report, shown) = bench.check(&[clash, fine], &["", "yes"]);
    let verdicts: Vec<Verdict> = report.checks.iter().map(Checked::verdict).collect();
    assert_eq!(verdicts, [Verdict::DidNotPass, Verdict::Passed]);
    let refused = report.checks.first().unwrap();
    assert_eq!(
        refused.wrong,
        ["Alarm is using the LED on D16. Stop it first, or use another socket."]
    );
    // Nothing ran, so there is nothing to ask about.
    assert_eq!(refused.asked, None);
    assert!(!shown.contains("Did the light come on?"), "{shown}");
    // Its own projects are gone for good, and nobody else's was touched.
    assert_eq!(bench.projects(), before);
    assert_eq!(bench.running(), ["Alarm"]);
}

#[test]
fn two_checks_in_a_row_can_use_the_same_socket() {
    let bench = Bench::with_code();
    let first = check("First", &started(&[light()]));
    let mut second = first.clone();
    second.name = "Second".into();
    let (report, _) = bench.check(&[first, second], &[]);
    let verdicts: Vec<Verdict> = report.checks.iter().map(Checked::verdict).collect();
    assert_eq!(verdicts, [Verdict::Passed, Verdict::Passed], "{report:?}");
    assert_eq!(bench.running(), [] as [&str; 0]);
}

/// Runs one check that needs nobody, and gives the error. The class code is `code`.
fn refused(address: &str, code: &str) -> ZonkError {
    let checks = [check("Prints", &started(&[print("a", "hi")]))];
    let mut person = Terminal::new(typing(&[]), Vec::new());
    let stop = AtomicBool::new(false);
    let code = || Ok(code.to_owned());
    run_checks(address, &checks, true, code, &mut person, &stop).unwrap_err()
}

#[test]
fn a_wrong_class_code_ends_everything_with_zonks_own_words() {
    let bench = Bench::with_code();
    let error = refused(&bench.address, "comet");
    let PiTestError::Refused { asked, code, .. } = pi_test_error(&error) else {
        panic!("{error}")
    };
    assert_eq!(
        (asked.as_str(), code.as_str()),
        ("POST /api/login", "wrong_code")
    );
    assert!(!error.message().is_empty());
    // Neither the code that was tried nor the right one is in what gets shown.
    for text in [error.to_string(), error.message(), format!("{error:?}")] {
        assert!(!text.contains("comet") && !text.contains(CODE), "{text}");
    }
    assert_eq!(bench.projects(), (vec![], vec![]));
}

#[test]
fn a_class_code_that_cant_be_asked_for_ends_everything() {
    let bench = Bench::with_code();
    let checks = [check("Prints", &started(&[print("a", "hi")]))];
    let mut person = Terminal::new(typing(&[]), Vec::new());
    let stop = AtomicBool::new(false);
    let no_code = || command::class_code(None, |_| Err(std::io::Error::other("no terminal")));
    let error = run_checks(&bench.address, &checks, true, no_code, &mut person, &stop);
    assert_eq!(error.unwrap_err().code(), "no_class_code");
}

#[test]
fn a_pi_that_cant_be_reached_says_so() {
    // A port that nothing listens on: one that was just given back.
    let free = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = free.local_addr().unwrap().to_string();
    drop(free);
    let error = refused(&address, CODE);
    let PiTestError::PiUnreachable { address: tried, .. } = pi_test_error(&error) else {
        panic!("{error}")
    };
    assert_eq!(tried, &address);
    assert_eq!(
        error.message(),
        format!(
            "I can't reach the Pi at {address}. Is it on, and is this computer on the same network?"
        )
    );
    assert_eq!(refused("zonk.local/editor", CODE).code(), "bad_command");
}

#[test]
fn something_that_isnt_zonk_is_told_apart() {
    let other = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = other.local_addr().unwrap().to_string();
    let answering = thread::spawn(move || {
        let (mut asked, _) = other.accept().unwrap();
        let mut request = [0; 1024];
        let _read = asked.read(&mut request).unwrap();
        let page = "HTTP/1.1 200 OK\r\ncontent-length: 5\r\nconnection: close\r\n\r\nhello";
        asked.write_all(page.as_bytes()).unwrap();
    });
    let error = refused(&address, CODE);
    answering.join().unwrap();
    assert_eq!(error.code(), "pi_odd_answer");
}

#[test]
fn a_locked_pi_is_refused_and_an_open_one_asks_for_no_code() {
    let locked = Bench::new(Access::Locked);
    let never = || panic!("a locked Pi has no class code to ask for");
    let checks = [check("Prints", &started(&[print("a", "hi")]))];
    let stop = AtomicBool::new(false);
    let mut person = Terminal::new(typing(&[]), Vec::new());
    let error = run_checks(&locked.address, &checks, true, never, &mut person, &stop);
    assert_eq!(pi_test_error(&error.unwrap_err()), &PiTestError::PiLocked);

    let open = Bench::new(Access::Open);
    let never = || panic!("this Pi has no class code");
    let report = run_checks(&open.address, &checks, true, never, &mut person, &stop).unwrap();
    assert_eq!(only(&report).verdict(), Verdict::Passed);
    assert_eq!(open.projects(), (vec![], vec![]));
}

#[test]
fn without_questions_only_the_checks_that_need_nobody_run() {
    let bench = Bench::with_code();
    let mut lit = check("Lit", &started(&[light()]));
    lit.person = asks("Did the light come on?");
    let prints = check("Prints", &started(&[print("a", "hi")]));
    let mut out = Vec::new();
    let never = || panic!("nobody is asked anything");
    let mut person = Terminal::new(never, &mut out);
    let stop = AtomicBool::new(false);
    let code = || Ok(CODE.to_owned());
    let report = run_checks(
        &bench.address,
        &[lit, prints],
        false,
        code,
        &mut person,
        &stop,
    );
    let report = report.unwrap();
    let verdicts: Vec<Verdict> = report.checks.iter().map(Checked::verdict).collect();
    assert_eq!(verdicts, [Verdict::Skipped, Verdict::Passed]);
    let left_out = report.checks.first().unwrap();
    assert_eq!(
        left_out.left_out.as_deref(),
        Some("It needs a person, so I left it out.")
    );
    assert_eq!(left_out.asked, None);
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "\nCheck: Prints\nIt is running now.\n"
    );
    assert_eq!(bench.projects(), (vec![], vec![]));
}

#[test]
fn ctrl_c_stops_and_removes_the_check_that_is_running_and_runs_no_more() {
    let bench = Bench::with_code();
    let mut endless = check("Endless", &started(&[light(), forever(wait(0.05))]));
    endless.limit = Duration::from_secs(60);
    let after = check("After", &started(&[print("a", "hi")]));
    let stop = Arc::new(AtomicBool::new(false));
    let pressed = Arc::clone(&stop);
    let (started, running) = mpsc::channel();
    let ctrl_c = thread::spawn(move || {
        // Once it is running, as someone who watched it start would.
        running.recv().unwrap();
        pressed.store(true, Ordering::Relaxed);
    });
    let mut person = Watcher(started);
    let code = || Ok(CODE.to_owned());
    let report = run_checks(
        &bench.address,
        &[endless, after],
        true,
        code,
        &mut person,
        &stop,
    );
    ctrl_c.join().unwrap();
    let report = report.unwrap();
    assert!(report.cut_short);
    let checked = only(&report);
    assert_eq!(checked.verdict(), Verdict::Skipped);
    assert_eq!(
        checked.left_out.as_deref(),
        Some("Ctrl+C was pressed, so I stopped it.")
    );
    assert!(
        report
            .lines()
            .contains(&"I stopped early, so the checks after these didn't run.".to_owned())
    );
    assert_eq!(bench.running(), [] as [&str; 0]);
    assert_eq!(bench.projects(), (vec![], vec![]));
}

/// A person who does something to the Pi when they are asked.
struct Meddler<F>(F);

impl<F: FnMut()> Person for Meddler<F> {
    fn ready(&mut self, _check: &Check) -> Result<bool, ZonkError> {
        Ok(true)
    }

    fn started(&mut self) -> Result<(), ZonkError> {
        Ok(())
    }

    fn ask(&mut self, _question: &str) -> Result<Answer, ZonkError> {
        (self.0)();
        Ok(Answer::Yes)
    }
}

/// A person who says so, to the test, each time a project has started.
struct Watcher(mpsc::Sender<()>);

impl Person for Watcher {
    fn ready(&mut self, _check: &Check) -> Result<bool, ZonkError> {
        Ok(true)
    }

    fn started(&mut self) -> Result<(), ZonkError> {
        self.0.send(()).unwrap();
        Ok(())
    }

    fn ask(&mut self, _question: &str) -> Result<Answer, ZonkError> {
        Ok(Answer::Yes)
    }
}

#[test]
fn the_person_is_asked_while_a_light_the_project_left_on_is_still_on() {
    let bench = Bench::with_code();
    let mut lit = check("Lit", &started(&[light()]));
    lit.person = asks("Is the light on?");
    let mut was_running = Vec::new();
    let mut person = Meddler(|| was_running = bench.running());
    let stop = AtomicBool::new(false);
    let code = || Ok(CODE.to_owned());
    let report = run_checks(&bench.address, &[lit], true, code, &mut person, &stop).unwrap();
    assert_eq!(only(&report).verdict(), Verdict::Passed);
    assert_eq!(was_running, ["Pi test: Lit"]);
    assert_eq!(bench.running(), [] as [&str; 0]);
}

#[test]
fn a_project_that_cant_be_removed_is_named_in_the_report() {
    let bench = Bench::with_code();
    let mut lit = check("Lit", &started(&[print("a", "hi")]));
    lit.person = asks("Did it print?");
    // Someone removes the project in the editor before this program does.
    let projects = store(&bench.app);
    let mut person = Meddler(|| {
        for project in projects.list() {
            projects.delete(&project.id).unwrap();
            projects.remove_deleted(&project.id).unwrap();
        }
    });
    let stop = AtomicBool::new(false);
    let code = || Ok(CODE.to_owned());
    let report = run_checks(&bench.address, &[lit], true, code, &mut person, &stop).unwrap();
    let checked = only(&report);
    assert_eq!(checked.verdict(), Verdict::DidNotPass);
    assert_eq!(
        checked.wrong,
        ["I couldn't take my project Pi test: Lit off the Pi. Delete it in the editor."]
    );
}

#[test]
fn a_pi_that_goes_away_while_a_project_runs_is_reported() {
    let mut bench = Bench::with_code();
    let mut endless = check("Endless", &started(&[forever(wait(0.05))]));
    endless.limit = Duration::from_secs(60);
    let after = check("After", &started(&[print("a", "hi")]));
    let address = bench.address.clone();
    let (started, running) = mpsc::channel();
    let report = thread::scope(|scope| {
        let checking = scope.spawn(|| {
            let mut person = Watcher(started);
            let stop = AtomicBool::new(false);
            let code = || Ok(CODE.to_owned());
            run_checks(&address, &[endless, after], true, code, &mut person, &stop)
        });
        // Once the program has heard that the project started, and so follows it.
        running.recv().unwrap();
        bench.turn_off();
        checking.join().unwrap()
    });
    let report = report.unwrap();
    let unreachable = format!(
        "I can't reach the Pi at {address}. Is it on, and is this computer on the same network?"
    );
    let wrong: Vec<&[String]> = report.checks.iter().map(|check| &check.wrong[..]).collect();
    assert_eq!(
        wrong,
        [
            &[
                "I lost the Pi while the project ran. Is it still on?".to_owned(),
                "I couldn't take my project Pi test: Endless off the Pi. Delete it in the editor."
                    .to_owned(),
            ][..],
            &[unreachable][..],
        ]
    );
}

/// Runs the whole program with these words and lines typed. Gives what it showed and how it
/// ended.
fn program(words: &[&str], typed: &[&str]) -> (String, Result<(), ZonkError>) {
    let mut out = Vec::new();
    let stop = AtomicBool::new(false);
    let code = || Ok(CODE.to_owned());
    let ended = command::run(words, &mut out, typing(typed), code, &stop);
    (String::from_utf8(out).unwrap(), ended)
}

/// The example checks at the top of the repository.
fn examples() -> String {
    concat!(env!("CARGO_MANIFEST_DIR"), "/../../checks").to_owned()
}

#[test]
fn the_example_checks_pass_and_the_report_is_printed() {
    let bench = Bench::with_code();
    let (shown, ended) = program(&[&bench.address, &examples()], &["", "yes"]);
    assert_eq!(ended, Ok(()), "{shown}");
    let version = env!("CARGO_PKG_VERSION");
    assert_eq!(
        shown,
        format!(
            "
Check: Prints two lines
It is running now.

Check: Counts to three
It is running now.

Check: LED blinks
Plug in: LED in D16
Watch the LED.
Press Enter to start, or type skip.
It is running now.
Did the LED blink three times?
Type yes, no or skip.

Report for zonk-07, Zonk {version}

Prints two lines: passed
  Zonk printed: Hello from Zonk
  Zonk printed: Goodbye
  Zonk said: Finished.

Counts to three: passed
  Zonk said: Finished.

LED blinks: passed
  Zonk printed: on
  Zonk printed: off
  Zonk printed: on
  Zonk printed: off
  Zonk printed: on
  Zonk printed: off
  Zonk said: Finished.
  Did the LED blink three times? yes

3 checks: 3 passed, 0 did not pass, 0 skipped.
"
        )
    );
    assert_eq!(bench.projects(), (vec![], vec![]));
}

#[test]
fn the_program_ends_badly_when_a_check_does_not_pass_or_the_checks_cant_be_read() {
    let bench = Bench::with_code();
    let (shown, ended) = program(&[&bench.address, &examples()], &["", "no"]);
    assert_eq!(
        ended,
        Err(PiTestError::ChecksNotPassed { count: 1 }.into()),
        "{shown}"
    );
    assert!(shown.contains("LED blinks: did not pass\n"), "{shown}");
    assert!(shown.ends_with("3 checks: 2 passed, 1 did not pass, 0 skipped.\n"));
    // Without questions the LED check is left out, and that is no failure.
    let typed = [&bench.address, "--no-questions", &examples()];
    let (shown, ended) = program(&typed, &[]);
    assert_eq!(ended, Ok(()), "{shown}");
    assert!(shown.ends_with("3 checks: 2 passed, 0 did not pass, 1 skipped.\n"));
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("check.toml"), "name = 3\n").unwrap();
    let (shown, ended) = program(&[&bench.address, folder.path().to_str().unwrap()], &[]);
    assert_eq!(ended.unwrap_err().code(), "check_unreadable");
    assert_eq!(shown, "");
    let (_, ended) = program(&["dance"], &[]);
    assert_eq!(ended.unwrap_err().code(), "bad_command");
}

#[test]
fn ctrl_c_before_the_first_check_ends_the_program_with_an_empty_report() {
    let bench = Bench::with_code();
    let mut out = Vec::new();
    let stop = AtomicBool::new(true);
    let code = || Ok(CODE.to_owned());
    let words = [bench.address.as_str(), &examples()];
    let ended = command::run(&words, &mut out, typing(&[]), code, &stop);
    assert_eq!(ended, Err(PiTestError::CutShort.into()));
    let shown = String::from_utf8(out).unwrap();
    assert!(
        shown.ends_with(
            "I stopped early, so the checks after these didn't run.\n\
             0 checks: 0 passed, 0 did not pass, 0 skipped.\n"
        ),
        "{shown}"
    );
    assert!(Path::new(&examples()).join("1-prints/check.toml").is_file());
}
