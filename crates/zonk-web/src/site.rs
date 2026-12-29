//! Everything the web server works with: the app, which does what pages ask of projects, and
//! what only the editor's pages need, such as the class code, the blocks and the lessons.

use std::{net::IpAddr, path::Path, sync::Arc};

use axum::body::Bytes;
use zonk_app::App;
use zonk_blocks::editor_blocks;
use zonk_board::Sockets;
use zonk_errors::ZonkError;
use zonk_pathways::PathwayFiles;
use zonk_runner::Runner;
use zonk_store::Store;
#[cfg(not(any(test, feature = "test-fixtures")))]
use zonk_wire::messages::LIVE_VERSION;

use crate::{
    WebError,
    class_code::{Access, ClassCode, read_secret},
    lessons::lessons_json,
    pathways::Served,
};

/// What the web server needs to start.
pub struct Setup {
    /// This Pi's name on the network.
    pub name: String,
    /// Other names the network gives this Pi, such as `zonk-07.lan`. Each lets the Pi in only as
    /// it is written, without the name's number or `.local` added.
    pub names: Vec<String>,
    /// Who may use the editor.
    pub access: Access,
    /// Whether other computers can reach it, for the status page.
    pub on_network: bool,
    /// The sockets on the board.
    pub sockets: Sockets,
    /// Where projects are kept.
    pub store: Arc<Store>,
    /// What runs them.
    pub runner: Runner,
    /// Problems found while starting, for the status page.
    pub problems: Vec<ZonkError>,
    /// Teachers' pathways, as their files.
    pub pathways: Vec<PathwayFiles>,
}

/// The app and what the editor's pages need besides.
pub struct Site {
    app: App,
    name: String,
    /// The other names, in lowercase and without a dot at the end.
    names: Vec<String>,
    class_code: ClassCode,
    on_network: bool,
    /// The blocks the editor offers, as JSON.
    blocks: String,
    /// The lessons, as JSON.
    lessons: String,
    pathways: Served,
    /// The version of the live messages that pages are told, which a test can change.
    #[cfg(any(test, feature = "test-fixtures"))]
    pub(crate) live_version: std::sync::atomic::AtomicU32,
}

impl Site {
    /// Puts the parts together. The folder is for this Pi's own secret.
    ///
    /// # Errors
    ///
    /// What reading or making the secret gives, if the folder can't be used.
    pub fn new(setup: Setup, folder: &Path) -> Result<Self, ZonkError> {
        let modules = setup.runner.modules();
        let blocks = editor_blocks(modules, &setup.sockets);
        let (pathways, troubles) = Served::read(setup.pathways, &blocks, modules);
        let app = App::new(zonk_app::Setup {
            store: setup.store,
            runner: setup.runner,
            problems: setup.problems,
        });
        app.note_problems(troubles.into_iter().map(ZonkError::from));
        Ok(Self {
            app,
            name: setup.name,
            names: setup.names.iter().map(|name| plain_host(name)).collect(),
            class_code: ClassCode::new(setup.access, read_secret(folder)?),
            on_network: setup.on_network,
            lessons: lessons_json(&blocks),
            pathways,
            blocks: blocks.to_string(),
            #[cfg(any(test, feature = "test-fixtures"))]
            live_version: std::sync::atomic::AtomicU32::new(zonk_wire::messages::LIVE_VERSION),
        })
    }

    /// What does what is asked of projects.
    #[must_use]
    pub fn app(&self) -> &App {
        &self.app
    }

    /// This Pi's name on the network.
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    /// Whether other computers can reach the editor.
    pub(crate) fn on_network(&self) -> bool {
        self.on_network
    }

    /// Whether nobody may use the editor, because its settings couldn't be read.
    pub(crate) fn is_locked(&self) -> bool {
        self.class_code.access().is_locked()
    }

    /// Whether the editor asks for a class code.
    pub(crate) fn asks_for_code(&self) -> bool {
        matches!(self.class_code.access(), Access::Code(_))
    }

    /// Checks a class code typed at this address. Returns the cookie that lets its browser in.
    pub(crate) fn log_in(&self, from: IpAddr, code: &str) -> Result<String, WebError> {
        self.class_code.log_in(from, code)
    }

    /// Whether a request with these cookies may use the editor.
    pub(crate) fn allows(&self, cookies: &str) -> bool {
        self.class_code.allows(cookies)
    }

    /// The blocks the editor offers, as JSON.
    pub(crate) fn blocks(&self) -> &str {
        &self.blocks
    }

    /// The lessons, as JSON.
    pub(crate) fn lessons(&self) -> &str {
        &self.lessons
    }

    /// The list of pathways, as JSON.
    pub(crate) fn pathways(&self) -> &str {
        &self.pathways.list
    }

    /// One pathway, as JSON.
    pub(crate) fn pathway(&self, id: &str) -> Result<&str, WebError> {
        let found = self.pathways.get(id);
        found.ok_or_else(|| WebError::NoPathway { id: id.to_owned() })
    }

    /// One of a pathway's pictures: what kind of file it is, and the file.
    pub(crate) fn picture(&self, id: &str, path: &str) -> Result<(&'static str, Bytes), WebError> {
        let found = self.pathways.picture(id, path);
        found.ok_or_else(|| WebError::NoPicture {
            pathway: id.to_owned(),
            picture: path.to_owned(),
        })
    }

    /// The blocks of one of a pathway's starter projects.
    pub(crate) fn starter(&self, id: &str, path: &str) -> Result<&str, WebError> {
        let found = self.pathways.starter(id, path);
        found.ok_or_else(|| WebError::NoStarter {
            pathway: id.to_owned(),
            project: path.to_owned(),
        })
    }

    /// The version of the live messages, which the first message of a connection carries.
    pub(crate) fn live_version(&self) -> u32 {
        #[cfg(any(test, feature = "test-fixtures"))]
        return self.live_version.load(std::sync::atomic::Ordering::Relaxed);
        #[cfg(not(any(test, feature = "test-fixtures")))]
        LIVE_VERSION
    }

    /// Whether a `Host` header names this Pi. Anything else means a page from somewhere else is
    /// trying to reach it under another name.
    pub(crate) fn is_called(&self, host: &str) -> bool {
        let host = host.rsplit_once(':').map_or(host, |(name, port)| {
            let port_only = port.chars().all(|digit| digit.is_ascii_digit());
            if port_only { name } else { host }
        });
        let address = host.trim_start_matches('[').trim_end_matches(']');
        if address.parse::<IpAddr>().is_ok() {
            return true;
        }
        let host = plain_host(host);
        // Names from the settings count only as they are written. Any ending at all would let a
        // website reach the Pi under a name that website controls, such as `zonk-07.evil.example`.
        if self.names.contains(&host) {
            return true;
        }
        let host = host.strip_suffix(".local").unwrap_or(&host);
        if host == "localhost" {
            return true;
        }
        // If two Pis have the same name, the network calls the second one `name-2`.
        let rest = host.strip_prefix(&self.name.to_lowercase());
        rest.is_some_and(|rest| {
            let number = rest.strip_prefix('-').unwrap_or("x");
            rest.is_empty()
                || (!number.is_empty() && number.chars().all(|digit| digit.is_ascii_digit()))
        })
    }
}

/// A host name as `Site::is_called` compares it: in lowercase and without a dot at the end.
fn plain_host(name: &str) -> String {
    name.trim_end_matches('.').to_lowercase()
}

#[cfg(test)]
mod tests {
    use zonk_board::MemoryBoard;
    use zonk_runner::Recorder;

    use super::*;
    use crate::testing::app_on;

    /// A site with no projects, and what keeps it going until the test ends.
    fn app() -> (Arc<Site>, Recorder, tempfile::TempDir) {
        let folder = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(folder.path()).unwrap());
        let board = MemoryBoard::new();
        let (app, recorder) = app_on(&board, &store, folder.path(), Access::Open, &[]).unwrap();
        (app, recorder, folder)
    }

    #[test]
    fn a_pathway_or_picture_that_is_not_there_is_named_in_the_error() {
        let (app, _recorder, _folder) = app();
        assert!(app.pathways().starts_with('['), "{}", app.pathways());
        assert_eq!(
            app.pathway("nowhere"),
            Err(WebError::NoPathway {
                id: "nowhere".into()
            })
        );
        assert_eq!(
            app.starter("nowhere", "Blink.json"),
            Err(WebError::NoStarter {
                pathway: "nowhere".into(),
                project: "Blink.json".into()
            })
        );
        assert_eq!(
            app.picture("nowhere", "cat.png"),
            Err(WebError::NoPicture {
                pathway: "nowhere".into(),
                picture: "cat.png".into()
            })
        );
    }

    #[test]
    fn an_open_editor_on_this_pi_only_says_so() {
        let (app, _recorder, _folder) = app();
        assert_eq!(app.name(), crate::testing::NAME);
        assert!(!app.on_network());
        assert!(!app.is_locked());
        assert!(!app.asks_for_code());
        assert!(app.allows(""), "an open editor lets everyone in");
        assert!(app.blocks().contains("zonk_when_started"));
        assert!(app.lessons().starts_with('{') || app.lessons().starts_with('['));
    }
}
