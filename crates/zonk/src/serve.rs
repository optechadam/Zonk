//! `zonk serve`: puts the editor on the network and runs projects until it is told to stop.

use std::{
    net::{IpAddr, SocketAddr},
    path::Path,
    process,
    sync::Arc,
    time::Duration,
};

use tokio::sync::oneshot;
use zonk_board::{Board, Sockets};
use zonk_errors::{ZonkError, words};
use zonk_hat::Hat;
use zonk_modules::Modules;
use zonk_runner::{NotSafeLogged, Recorder, Runner, record};
use zonk_store::Store;
use zonk_web::{Access, Code, Setup, Site, WebError};

use crate::{
    error::ProgramError,
    logging::{self, Notes},
    options::{Options, ask_password},
    pathways::pathway_files,
    say,
    settings::{Machine, Teacher, module_files},
    starts::{Moment, Start},
    systemd::Systemd,
};

/// The web server's threads. Pages ask for little, and each running project has a thread of its
/// own, so two leave the Pi 4's other cores to the projects.
const WEB_THREADS: usize = 2;
/// How long Zonk waits for the log to have a line that says an output may still be on. It ends
/// after this either way, so that the output is turned off.
const LOG_LIMIT: Duration = Duration::from_secs(2);

/// Serves the editor with the machine's settings, changed by the options. Ctrl+C or systemd stops
/// it.
pub fn run(options: Options, mut machine: Machine) -> Result<(), ZonkError> {
    logging::set_up(Notes::All);
    machine.address = options.address.unwrap_or(machine.address);
    machine.port = options.port.unwrap_or(machine.port);
    let password = options
        .password
        .then(|| ask_password(|question| rpassword::prompt_password(question)))
        .transpose()?;
    let (stop, stopped) = oneshot::channel();
    let mut stop = Some(stop);
    ctrlc::set_handler(move || {
        if let Some(stop) = stop.take() {
            // Nobody waiting means it is stopping already.
            stop.send(()).unwrap_or_default();
        }
    })
    .map_err(|error| {
        ZonkError::from(ProgramError::CtrlCUnavailable {
            detail: error.to_string(),
        })
    })?;
    // Without its board the editor still opens, so it can say what is wrong.
    let board = Hat::open()
        .map(|hat| Arc::new(hat) as Arc<dyn Board>)
        .map_err(ZonkError::from);
    let sockets = Hat::all_sockets();
    let systemd = Systemd::find();
    serve(
        &machine,
        password,
        board,
        sockets,
        &systemd,
        stopped,
        |address| {
            // The system's log has it too, so it doesn't matter if this can't be shown.
            tracing::info!(%address, "the editor is ready");
            drop(say(&format!(
                "{}\n{}",
                words::editor_ready(address.port()),
                who_can_reach(address.ip()),
            )));
        },
    )
}

/// Says who can open the editor, because by default other computers can't.
const fn who_can_reach(address: IpAddr) -> &'static str {
    if address.is_loopback() {
        words::EDITOR_ONLY_HERE
    } else {
        words::EDITOR_ON_THE_NETWORK
    }
}

/// Serves the editor for one board until `stopped`, and starts the projects that start with the
/// Pi. A password takes the place of the class code in the teacher's settings.
fn serve(
    machine: &Machine,
    password: Option<String>,
    board: Result<Arc<dyn Board>, ZonkError>,
    sockets: Sockets,
    systemd: &Systemd,
    stopped: oneshot::Receiver<()>,
    ready: impl FnOnce(SocketAddr),
) -> Result<(), ZonkError> {
    let store = Arc::new(Store::open(&machine.data_folder)?);
    let (app, recorder) = app(machine, password, board, sockets, store)?;
    let start = Start::begin(&machine.data_folder, &Moment::now());
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(WEB_THREADS)
        .enable_all()
        .build()
        .map_err(|error| WebError::WebUnavailable {
            port: machine.port,
            detail: error.to_string(),
        })?;
    let served = runtime.block_on(zonk_web::serve(
        Arc::clone(&app),
        machine.address,
        machine.port,
        |address| {
            ready(address);
            // Not sooner, because without the editor nobody could stop them.
            if start.may_start_projects() {
                app.app().start_projects();
            } else {
                app.app().skip_projects();
            }
            systemd.ready();
        },
        async {
            tokio::select! {
                told = stopped => told.unwrap_or_default(),
                () = systemd.keep_telling(|| app.app().is_well() && recorder.is_well()) => {}
            }
        },
    ));
    let safe = app.app().shut_down();
    if safe.is_ok() {
        start.ended_well();
    }
    // The log writer ends once nothing is left that could tell it something.
    drop(runtime);
    drop(app);
    recorder.finish();
    served.and(safe)
}

fn app(
    machine: &Machine,
    password: Option<String>,
    board: Result<Arc<dyn Board>, ZonkError>,
    sockets: Sockets,
    store: Arc<Store>,
) -> Result<(Arc<Site>, Recorder), ZonkError> {
    let (teacher, access, settings_problem) = Teacher::read(machine);
    let password = password.as_deref().map(Code::new);
    let access = password.map_or(access, Access::Code);
    let (files, unreadable) = module_files(machine);
    let mut problems: Vec<ZonkError> = unreadable.into_iter().map(ZonkError::from).collect();
    problems.extend(settings_problem);
    let (pathways, unreadable) = pathway_files(machine);
    problems.extend(unreadable);
    let on_network = !machine.address.is_loopback();
    if on_network && matches!(access, Access::Open) {
        tracing::warn!("anyone on the network can use the editor, because there is no class code");
    }
    for problem in &problems {
        tracing::warn!(%problem, "found while starting");
    }
    let logged = NotSafeLogged::default();
    let not_safe = when_not_safe(logged.clone(), LOG_LIMIT, || process::exit(1));
    let runner = Runner::new(board, Modules::read(&files, &sockets), &sockets, not_safe);
    let recorder = record(runner.listen(), Arc::clone(&store), logged)?;
    let setup = Setup {
        name: teacher.name(),
        names: machine.names.clone(),
        access,
        on_network,
        runner,
        sockets,
        store,
        problems,
        pathways,
    };
    let folder: &Path = &machine.data_folder;
    Ok((Arc::new(Site::new(setup, folder)?), recorder))
}

/// What to do when an output may still be on: give the log up to `limit` to have the line that
/// says so, then `end` Zonk, so that systemd turns the output off. A log that is behind or a card
/// that is slow can't keep the output on for longer.
fn when_not_safe(
    logged: NotSafeLogged,
    limit: Duration,
    end: impl Fn() + Send + Sync + 'static,
) -> impl Fn() + Send + Sync + 'static {
    move || {
        if !logged.wait(limit) {
            tracing::error!("the log didn't take the line that an output may still be on in time");
        }
        tracing::error!("an output may still be on, so Zonk is ending to turn it off");
        end();
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        os::unix::net::UnixDatagram,
        sync::mpsc,
        thread,
        time::{Instant, SystemTime},
    };

    use zonk_board::{HardwareError, MemoryBoard};
    use zonk_runner::{Event, EventKind, RunOf};
    use zonk_store::{EntryKind, StoreError};

    use super::*;

    /// Opens the editor with a class code in the settings, and tries two codes.
    fn try_codes(password: Option<&str>, right: &str, wrong: &str) {
        let folder = tempfile::tempdir().unwrap();
        let card = folder.path().join("card");
        fs::create_dir(&card).unwrap();
        fs::write(card.join("settings.toml"), "class_code = \"rocket\"").unwrap();
        let machine = Machine {
            port: 0,
            address: IpAddr::from([127, 0, 0, 1]),
            names: vec!["zonk-07.lan".into()],
            data_folder: folder.path().join("data"),
            teacher_folder: card,
        };
        let board = MemoryBoard::new();
        let sockets = board.sockets();
        let (stop, stopped) = oneshot::channel();
        let (ready, address) = mpsc::channel();
        let password = password.map(String::from);
        let server = thread::spawn(move || {
            let board = Ok(Arc::new(board) as Arc<dyn Board>);
            let systemd = Systemd::default();
            serve(
                &machine,
                password,
                board,
                sockets,
                &systemd,
                stopped,
                |address| {
                    ready.send(address).unwrap();
                },
            )
        });
        let stop = StopsWhenDropped(Some(stop));
        let address = address.recv().unwrap();
        let hello = ureq::get(format!("http://{address}/api/hello"))
            .call()
            .unwrap();
        let hello = hello.into_body().read_to_string().unwrap();
        assert!(hello.contains("\"logged_in\":false"), "{hello}");
        // Another name from the settings lets a page in, and a name that isn't there doesn't.
        let at = |host: &str| {
            let asked = ureq::get(format!("http://{address}/api/hello")).header("host", host);
            asked.call().map(|reply| reply.status().as_u16())
        };
        assert_eq!(at("zonk-07.lan").ok(), Some(200));
        assert!(at("zonk-08.lan").is_err());
        let log_in = |code: &str| {
            ureq::post(format!("http://{address}/api/login"))
                .header("origin", format!("http://{address}"))
                .send(format!("{{\"code\":\"{code}\"}}"))
                .is_ok()
        };
        assert!(!log_in(wrong) && log_in(right));
        drop(stop);
        assert_eq!(server.join().unwrap(), Ok(()));
        assert!(folder.path().join("data/projects").is_dir());
    }

    #[test]
    fn the_editor_opens_and_stops_when_told() {
        try_codes(None, "rocket", "comet");
    }

    #[test]
    fn a_typed_password_takes_the_place_of_the_class_code() {
        try_codes(Some("comet"), "comet", "rocket");
    }

    /// Tells Zonk to stop when it goes away, so a check that fails while Zonk is serving ends
    /// the test. Without it the test would wait for a server that nobody told to stop.
    struct StopsWhenDropped(Option<oneshot::Sender<()>>);

    impl Drop for StopsWhenDropped {
        fn drop(&mut self) {
            if let Some(stop) = self.0.take() {
                // Nobody waiting means it has stopped already.
                stop.send(()).unwrap_or_default();
            }
        }
    }

    /// Starts Zonk with one project that starts with the Pi, runs `check` with what systemd
    /// hears while it serves, ends it, and gives what the board was told.
    fn while_serving(machine: &Machine, check: impl FnOnce(&UnixDatagram)) -> Vec<String> {
        let board = MemoryBoard::new();
        let (sockets, told) = (board.sockets(), board.clone());
        let (stop, stopped) = oneshot::channel();
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("notify");
        let systemd = UnixDatagram::bind(&path).unwrap();
        systemd
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        thread::scope(|scope| {
            let server = scope.spawn(|| {
                let board = Ok(Arc::new(board) as Arc<dyn Board>);
                let to = Systemd::at(Some(path.into()), Some("1000000".into()));
                serve(machine, None, board, sockets, &to, stopped, |_| {})
            });
            let stop = StopsWhenDropped(Some(stop));
            check(&systemd);
            drop(stop);
            assert_eq!(server.join().unwrap(), Ok(()));
        });
        told.told()
    }

    /// Starts Zonk with one project that starts with the Pi, gives what it ran, and ends it.
    fn serve_once(machine: &Machine) -> Vec<String> {
        while_serving(machine, |systemd| {
            // By the time systemd hears that Zonk is ready, every project has started.
            let mut words = [0; 64];
            let heard = [(); 2].map(|()| {
                let length = systemd.recv(&mut words).unwrap();
                String::from_utf8_lossy(&words[..length]).into_owned()
            });
            assert!(heard.contains(&"READY=1".to_owned()), "{heard:?}");
            assert!(heard.contains(&"WATCHDOG=1".to_owned()), "{heard:?}");
        })
    }

    #[test]
    #[should_panic(expected = "this check fails")]
    fn a_check_that_fails_while_zonk_serves_ends_the_test() {
        let folder = tempfile::tempdir().unwrap();
        let machine = Machine {
            port: 0,
            data_folder: folder.path().join("data"),
            teacher_folder: folder.path().join("card"),
            ..Machine::default()
        };
        while_serving(&machine, |_| panic!("this check fails"));
    }

    #[test]
    fn projects_start_with_zonk_unless_it_keeps_ending_badly() {
        let folder = tempfile::tempdir().unwrap();
        let machine = Machine {
            port: 0,
            data_folder: folder.path().join("data"),
            teacher_folder: folder.path().join("card"),
            ..Machine::default()
        };
        let store = Store::open(&machine.data_folder).unwrap();
        let light = r#"{"blocks":{"blocks":[{"type":"zonk_when_started","id":"top","next":{"block":
            {"type":"mod:led_button:set_light","id":"light",
             "fields":{"SOCKET":"D16","STATE":"on"}}}}]}}"#;
        let project = store.create("Night light", light).unwrap();
        store.mark_run(&project).unwrap();
        store.set_start_with_pi(&project.id, true).unwrap();
        for _good_end in 0..3 {
            assert!(!serve_once(&machine).is_empty());
        }
        // As if it was killed twice.
        for _bad_end in 0..3 {
            Start::begin(&machine.data_folder, &Moment::now());
        }
        assert!(serve_once(&machine).is_empty());
        let log = store.newest_lines(&project.id, 1).unwrap();
        assert!(log[0].text.contains("Night light"), "{log:?}");
    }

    #[test]
    fn an_output_left_on_ends_zonk_after_a_short_wait_for_the_log() {
        let logged = NotSafeLogged::default();
        let (ended, was_ended) = mpsc::channel();
        let limit = Duration::from_millis(100);
        let not_safe = when_not_safe(logged, limit, move || ended.send(Instant::now()).unwrap());
        // The log never has the line, as when it is behind or the card hangs.
        let began = Instant::now();
        not_safe();
        assert!(was_ended.try_recv().unwrap() >= began + limit);
    }

    #[test]
    fn an_output_left_on_ends_zonk_as_soon_as_the_log_has_it() {
        let folder = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(folder.path()).unwrap());
        let id = store.create("Night light", "{}").unwrap().id;
        let logged = NotSafeLogged::default();
        let (events, heard) = mpsc::channel();
        let recorder = record(heard, Arc::clone(&store), logged.clone()).unwrap();
        events
            .send(Event {
                of: RunOf::Project(id.clone()),
                seconds: 1.0,
                when: SystemTime::now(),
                kind: EventKind::NotSafe,
                text: "The light may still be on.".into(),
                detail: None,
                block: None,
            })
            .unwrap();
        let (ended, was_ended) = mpsc::channel();
        // Only a hang would take this long.
        let limit = Duration::from_secs(600);
        let not_safe = when_not_safe(logged, limit, move || ended.send(()).unwrap());
        not_safe();
        was_ended.try_recv().unwrap();
        // Another store on the same folder holds no lines, so it sees only what is in the file.
        let on_card = Store::open(folder.path()).unwrap();
        let log = on_card.newest_lines(&id, 1).unwrap();
        assert_eq!(log[0].kind, EntryKind::NotSafe);
        drop(events);
        recorder.finish();
    }

    #[test]
    fn it_says_who_can_open_the_editor() {
        let only_here = who_can_reach(IpAddr::from([127, 0, 0, 1]));
        assert!(only_here.starts_with("Only this computer"));
        let network = who_can_reach(IpAddr::from([0, 0, 0, 0]));
        assert!(network.starts_with("Other computers"));
    }

    #[test]
    fn a_data_folder_that_cannot_be_used_is_explained() {
        let machine = Machine {
            data_folder: "/proc/zonk".into(),
            ..Machine::default()
        };
        let (_stop, stopped) = oneshot::channel();
        let missing = ZonkError::from(HardwareError::GpioUnavailable {
            detail: "none".into(),
        });
        let systemd = Systemd::default();
        let served = serve(
            &machine,
            None,
            Err(missing),
            Sockets::default(),
            &systemd,
            stopped,
            |_| {},
        );
        assert!(
            matches!(
                served.as_ref().map_err(ZonkError::downcast_ref),
                Err(Some(StoreError::StorageFailed { .. }))
            ),
            "{served:?}"
        );
    }
}
