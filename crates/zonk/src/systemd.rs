//! Tells systemd how Zonk is doing. If it stops hearing that all is well, it starts Zonk again.

use std::{
    env,
    ffi::OsString,
    os::{
        linux::net::SocketAddrExt,
        unix::{
            ffi::OsStrExt,
            net::{SocketAddr, UnixDatagram},
        },
    },
    time::Duration,
};

/// How many times to say that all is well in the time systemd allows between two.
const SPARE: u32 = 4;
/// The shortest time between two, so a tiny watchdog time can't keep Zonk saying it nonstop.
const SHORTEST: Duration = Duration::from_millis(1);

/// The way to systemd. Does nothing if something else started Zonk.
#[derive(Debug, Default)]
pub struct Systemd {
    to: Option<(UnixDatagram, SocketAddr)>,
    /// How often to say that all is well.
    every: Option<Duration>,
}

impl Systemd {
    /// Finds systemd, if it started this program.
    pub fn find() -> Self {
        Self::at(env::var_os("NOTIFY_SOCKET"), env::var("WATCHDOG_USEC").ok())
    }

    /// The way to a socket, for a watchdog that waits this many microseconds.
    pub(crate) fn at(socket: Option<OsString>, watchdog: Option<String>) -> Self {
        let Some(socket) = socket else {
            return Self::default();
        };
        // A name that starts with @ isn't a file.
        let address = match socket.as_bytes() {
            [b'@', name @ ..] => SocketAddr::from_abstract_name(name),
            _ => SocketAddr::from_pathname(&socket),
        };
        let to = address.and_then(|address| Ok((UnixDatagram::unbound()?, address)));
        // systemd says 0 means no watchdog.
        let microseconds = watchdog
            .and_then(|time| time.parse().ok())
            .filter(|&time| time > 0);
        Self {
            to: to
                .inspect_err(|error| tracing::warn!(%error, "systemd can't be told anything"))
                .ok(),
            every: microseconds.map(|time| (Duration::from_micros(time) / SPARE).max(SHORTEST)),
        }
    }

    /// Says that the editor can be opened and the projects have started.
    pub fn ready(&self) {
        self.say("READY=1");
    }

    /// Says again and again that all is well, for as long as it is. Never ends.
    pub async fn keep_telling(&self, is_well: impl Fn() -> bool) {
        let Some(every) = self.every else {
            return std::future::pending().await;
        };
        loop {
            if is_well() {
                self.say("WATCHDOG=1");
            } else {
                tracing::error!("something inside Zonk is stuck, so systemd will start it again");
            }
            tokio::time::sleep(every).await;
        }
    }

    fn say(&self, words: &str) {
        if let Some((socket, address)) = &self.to
            && let Err(error) = socket.send_to_addr(words.as_bytes(), address)
        {
            tracing::warn!(%error, words, "systemd didn't hear this");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, io::ErrorKind};

    use super::*;

    fn heard(listener: &UnixDatagram) -> Option<String> {
        let mut text = [0; 64];
        match listener.recv(&mut text) {
            Ok(length) => Some(String::from_utf8_lossy(&text[..length]).into_owned()),
            Err(error) => {
                assert_eq!(error.kind(), ErrorKind::WouldBlock);
                None
            }
        }
    }

    #[tokio::test]
    async fn systemd_hears_that_all_is_well_only_while_it_is() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("notify");
        let listener = UnixDatagram::bind(&path).unwrap();
        listener.set_nonblocking(true).unwrap();
        let systemd = Systemd::at(Some(path.into()), Some("4000".into()));
        systemd.ready();
        assert_eq!(heard(&listener).as_deref(), Some("READY=1"));
        let asked = Cell::new(0);
        let telling = systemd.keep_telling(|| {
            asked.set(asked.get() + 1);
            asked.get() <= 2
        });
        // A busy computer can pause this for a while, so it waits for the asking, not a time.
        let asked_enough = async {
            while asked.get() <= 3 {
                tokio::time::sleep(SHORTEST).await;
            }
        };
        let raced = tokio::time::timeout(Duration::from_secs(10), async {
            tokio::select! {
                () = telling => "it ended",
                () = asked_enough => "asked enough",
            }
        });
        assert_eq!(raced.await, Ok("asked enough"));
        assert_eq!(heard(&listener).as_deref(), Some("WATCHDOG=1"));
        assert_eq!(heard(&listener).as_deref(), Some("WATCHDOG=1"));
        assert_eq!(heard(&listener), None);
        // Nobody listening any more doesn't matter.
        drop(listener);
        systemd.ready();
    }

    #[test]
    fn a_socket_that_is_not_a_file_works_too() {
        let name = format!("zonk-test-{}", std::process::id());
        let address = SocketAddr::from_abstract_name(&name).unwrap();
        let listener = UnixDatagram::bind_addr(&address).unwrap();
        Systemd::at(Some(format!("@{name}").into()), None).ready();
        assert_eq!(heard(&listener).as_deref(), Some("READY=1"));
    }

    #[test]
    fn a_tiny_watchdog_time_still_leaves_time_between_pings() {
        let at = |time: &str| Systemd::at(Some("/run/zonk-test".into()), Some(time.into())).every;
        assert_eq!(at("4000"), Some(Duration::from_millis(1)));
        assert_eq!(at("20000000"), Some(Duration::from_secs(5)));
        assert_eq!(at("3"), Some(Duration::from_millis(1)));
        assert_eq!(at("1"), Some(Duration::from_millis(1)));
        // systemd says 0 means no watchdog.
        assert_eq!(at("0"), None);
        assert_eq!(at("soon"), None);
    }

    #[tokio::test]
    async fn without_systemd_nothing_is_said() {
        let systemd = Systemd::at(None, Some("4000".into()));
        systemd.ready();
        let telling = systemd.keep_telling(|| panic!("nobody wants to know"));
        let ended = tokio::time::timeout(Duration::from_millis(20), telling).await;
        assert!(ended.is_err());
        let too_long = "x".repeat(500);
        assert!(Systemd::at(Some(too_long.into()), None).to.is_none());
    }
}
