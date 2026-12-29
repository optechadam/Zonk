//! The helper: lights one strip, for one project at a time.

use std::{
    fmt, fs,
    io::{self, ErrorKind},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use zonk_board::Rgb;
use zonk_util::sync::lock;

use super::message;

/// How long a project waits for the strip before it's told another has it. A project that stops
/// and starts again connects before its old connection is closed, so it waits a moment.
const WAIT_FOR_STRIP: Duration = Duration::from_secs(1);

/// What lights the LEDs.
pub trait Lights: Send {
    /// Shows these colors, the first on the first LED, and takes the hardware first if it isn't
    /// taken. It has happened when this returns. If not, a sentence for the log says why.
    fn show(&mut self, colors: &[Rgb]) -> Result<(), String>;
    /// Darkens the LEDs and gives the hardware back, so a servo can use the PWM again. Does
    /// nothing if it isn't taken.
    fn let_go(&mut self);
}

/// The helper. Its clones share one strip.
#[derive(Clone)]
pub struct Helper {
    lights: Arc<Mutex<Box<dyn Lights>>>,
    /// Whether a project has the strip.
    taken: Arc<AtomicBool>,
    wait: Duration,
}

impl fmt::Debug for Helper {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Helper")
            .field("taken", &self.taken)
            .finish_non_exhaustive()
    }
}

impl Helper {
    /// A helper that lights the strip with these.
    pub fn new(lights: impl Lights + 'static) -> Self {
        Self::waiting(lights, WAIT_FOR_STRIP)
    }

    fn waiting(lights: impl Lights + 'static, wait: Duration) -> Self {
        Self {
            lights: Arc::new(Mutex::new(Box::new(lights))),
            taken: Arc::default(),
            wait,
        }
    }

    /// Listens at this path, which this program's user and group can reach and nobody else. A
    /// socket left there by a helper that stopped is replaced.
    pub fn listen(path: &Path) -> io::Result<UnixListener> {
        match fs::remove_file(path) {
            Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        let listener = UnixListener::bind(path)?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o660))?;
        Ok(listener)
    }

    /// Serves each project that connects, each on its own thread. Returns only if listening
    /// fails.
    pub fn run(&self, listener: &UnixListener) -> io::Error {
        loop {
            match listener.accept() {
                Ok((stream, _)) => {
                    let helper = self.clone();
                    thread::spawn(move || helper.serve(stream));
                }
                // The project hung up before it was answered.
                Err(error) if error.kind() == ErrorKind::ConnectionAborted => {}
                Err(error) => return error,
            }
        }
    }

    /// Darkens the strip and lets go of it, for when the helper is told to stop.
    pub fn stop(&self) {
        lock(&self.lights).let_go();
    }

    /// Lights the colors one project sends, until it hangs up. Then darkens them and lets go.
    fn serve(&self, mut stream: UnixStream) {
        if !self.take() {
            // Read what it sent, so it reads this answer and not a closed connection.
            drop(message::read_colors(&mut stream));
            drop(message::send_answer(
                &mut stream,
                Err("another project has the strip"),
            ));
            return;
        }
        loop {
            let colors = match message::read_colors(&mut stream) {
                Ok(Some(colors)) => colors,
                Ok(None) => break,
                Err(error) => {
                    tracing::warn!(%error, "a project's colors stopped short");
                    break;
                }
            };
            let shown = lock(&self.lights).show(&colors);
            if let Err(detail) = &shown {
                tracing::warn!(detail, "the LEDs couldn't be lit");
            }
            let answer = shown.as_ref().copied().map_err(String::as_str);
            if let Err(error) = message::send_answer(&mut stream, answer) {
                tracing::warn!(%error, "a project couldn't be answered");
                break;
            }
        }
        lock(&self.lights).let_go();
        self.taken.store(false, Ordering::SeqCst);
    }

    /// Takes the strip, waiting a moment if another project has it. False if it still does.
    fn take(&self) -> bool {
        let started = Instant::now();
        while self.taken.swap(true, Ordering::SeqCst) {
            if started.elapsed() > self.wait {
                return false;
            }
            thread::sleep(Duration::from_millis(10));
        }
        true
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::PathBuf;

    use tempfile::TempDir;

    use super::*;

    /// Lights that tell what they were asked to do.
    #[derive(Debug, Clone, Default)]
    pub(crate) struct Told {
        pub(crate) said: Arc<Mutex<Vec<String>>>,
        /// Whether showing fails, and with what sentence.
        pub(crate) failing: Option<&'static str>,
    }

    impl Told {
        pub(crate) fn said(&self) -> Vec<String> {
            lock(&self.said).clone()
        }

        /// Waits for the helper to say something, as it runs on its own thread.
        pub(crate) fn wait_for(&self, what: &str) {
            let started = Instant::now();
            while !self.said().iter().any(|said| said == what) {
                assert!(
                    started.elapsed() < Duration::from_secs(5),
                    "never {what}: {:?}",
                    self.said()
                );
                thread::sleep(Duration::from_millis(5));
            }
        }
    }

    impl Lights for Told {
        fn show(&mut self, colors: &[Rgb]) -> Result<(), String> {
            let colors: Vec<String> = colors
                .iter()
                .map(|color| format!("{} {} {}", color.red, color.green, color.blue))
                .collect();
            lock(&self.said).push(format!("show [{}]", colors.join(", ")));
            self.failing.map_or(Ok(()), |sentence| Err(sentence.into()))
        }

        fn let_go(&mut self) {
            lock(&self.said).push("let go".into());
        }
    }

    /// A helper listening in a folder of its own.
    pub(crate) fn helper(lights: Told, wait: Duration) -> (TempDir, PathBuf, Helper) {
        let folder = TempDir::new().unwrap();
        let path = folder.path().join("socket");
        let helper = Helper::waiting(lights, wait);
        let listener = Helper::listen(&path).unwrap();
        let running = helper.clone();
        thread::spawn(move || running.run(&listener));
        (folder, path, helper)
    }

    /// A helper that serves the first project to connect and listens for no more, and stops as if
    /// it had crashed when dropped: the project's connection is closed and nothing listens at the
    /// path, until another helper does.
    pub(crate) struct OneProject {
        project: Arc<Mutex<Option<UnixStream>>>,
        serving: Option<thread::JoinHandle<()>>,
    }

    impl Drop for OneProject {
        fn drop(&mut self) {
            if let Some(project) = lock(&self.project).take() {
                project.shutdown(std::net::Shutdown::Both).unwrap();
                if let Some(serving) = self.serving.take() {
                    serving.join().unwrap();
                }
            }
        }
    }

    /// A [`OneProject`] helper listening at this path, in place of any helper there before.
    pub(crate) fn one_project(lights: Told, path: &Path) -> OneProject {
        let listener = Helper::listen(path).unwrap();
        let helper = Helper::waiting(lights, WAIT_FOR_STRIP);
        let project = Arc::default();
        let kept = Arc::clone(&project);
        let serving = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            drop(listener);
            *lock(&kept) = Some(stream.try_clone().unwrap());
            helper.serve(stream);
        });
        OneProject {
            project,
            serving: Some(serving),
        }
    }

    fn send(stream: &mut UnixStream, colors: &[Rgb]) -> Result<(), String> {
        message::send_colors(stream, colors).unwrap();
        message::read_answer(stream).unwrap()
    }

    #[test]
    fn only_its_own_user_and_group_can_reach_it_and_an_old_socket_is_replaced() {
        let folder = TempDir::new().unwrap();
        let path = folder.path().join("socket");
        fs::write(&path, "left behind").unwrap();
        let _listener = Helper::listen(&path).unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o660);
        UnixStream::connect(&path).unwrap();
    }

    #[test]
    fn it_cant_listen_where_there_is_no_folder() {
        let folder = TempDir::new().unwrap();
        let error = Helper::listen(&folder.path().join("missing/socket")).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::NotFound);
    }

    #[test]
    fn a_project_s_colors_are_lit_and_the_strip_goes_dark_when_it_hangs_up() {
        let lights = Told::default();
        let (_folder, path, _helper) = helper(lights.clone(), WAIT_FOR_STRIP);
        let mut stream = UnixStream::connect(&path).unwrap();
        assert_eq!(send(&mut stream, &[Rgb::new(0, 128, 255)]), Ok(()));
        assert_eq!(send(&mut stream, &[Rgb::OFF, Rgb::new(9, 8, 7)]), Ok(()));
        drop(stream);
        lights.wait_for("let go");
        assert_eq!(
            lights.said(),
            ["show [0 128 255]", "show [0 0 0, 9 8 7]", "let go"]
        );
    }

    #[test]
    fn when_the_leds_cant_be_lit_the_project_is_told_why() {
        let lights = Told {
            failing: Some("the DMA is busy"),
            ..Told::default()
        };
        let (_folder, path, _helper) = helper(lights, WAIT_FOR_STRIP);
        let mut stream = UnixStream::connect(&path).unwrap();
        assert_eq!(
            send(&mut stream, &[Rgb::OFF]),
            Err("the DMA is busy".into())
        );
    }

    #[test]
    fn a_second_project_is_told_the_strip_is_taken_and_gets_it_once_the_first_lets_go() {
        let lights = Told::default();
        let (_folder, path, _helper) = helper(lights.clone(), Duration::from_millis(50));
        let mut first = UnixStream::connect(&path).unwrap();
        assert_eq!(send(&mut first, &[Rgb::OFF]), Ok(()));
        let mut second = UnixStream::connect(&path).unwrap();
        assert_eq!(
            send(&mut second, &[Rgb::new(1, 1, 1)]),
            Err("another project has the strip".into())
        );
        drop(first);
        lights.wait_for("let go");
        let mut third = UnixStream::connect(&path).unwrap();
        assert_eq!(send(&mut third, &[Rgb::new(2, 2, 2)]), Ok(()));
        assert_eq!(lights.said(), ["show [0 0 0]", "let go", "show [2 2 2]"]);
    }

    #[test]
    fn a_project_that_starts_again_at_once_waits_for_its_old_connection_to_close() {
        let lights = Told::default();
        let (_folder, path, _helper) = helper(lights.clone(), WAIT_FOR_STRIP);
        let mut old = UnixStream::connect(&path).unwrap();
        assert_eq!(send(&mut old, &[Rgb::OFF]), Ok(()));
        let mut new = UnixStream::connect(&path).unwrap();
        message::send_colors(&mut new, &[Rgb::new(3, 3, 3)]).unwrap();
        drop(old);
        assert_eq!(message::read_answer(&mut new).unwrap(), Ok(()));
        assert_eq!(lights.said(), ["show [0 0 0]", "let go", "show [3 3 3]"]);
    }

    #[test]
    fn colors_that_stop_short_end_the_project_s_turn_and_darken_the_strip() {
        let lights = Told::default();
        let (_folder, path, _helper) = helper(lights.clone(), WAIT_FOR_STRIP);
        let mut stream = UnixStream::connect(&path).unwrap();
        io::Write::write_all(&mut stream, &[3, 255, 0]).unwrap();
        drop(stream);
        lights.wait_for("let go");
        assert_eq!(lights.said(), ["let go"]);
    }

    #[test]
    fn a_project_that_hangs_up_before_its_answer_still_lets_the_strip_go() {
        let lights = Told::default();
        let (_folder, path, _helper) = helper(lights.clone(), WAIT_FOR_STRIP);
        let mut stream = UnixStream::connect(&path).unwrap();
        message::send_colors(&mut stream, &[Rgb::OFF]).unwrap();
        drop(stream);
        lights.wait_for("let go");
    }

    #[test]
    fn stopping_the_helper_darkens_the_strip() {
        let lights = Told::default();
        let helper = Helper::new(lights.clone());
        helper.stop();
        assert_eq!(lights.said(), ["let go"]);
        assert!(format!("{helper:?}").starts_with("Helper { taken: false"));
    }
}
