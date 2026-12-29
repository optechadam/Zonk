//! A server with a board in memory, and what tests ask it.

use std::{
    net::{Ipv4Addr, SocketAddr},
    sync::Arc,
    time::{Duration, Instant},
};

use axum::{
    Router,
    body::{Body, to_bytes},
    extract::ConnectInfo,
    http::{HeaderMap, Method, Request, StatusCode},
};
use serde_json::{Value as Json, json};
use tower::ServiceExt;
use zonk_board::MemoryBoard;
use zonk_runner::Recorder;
use zonk_store::{EntryKind, ProjectId, Store};
use zonk_web::{
    Access, Site, router,
    testing::{app_on, seen, store},
};

pub(crate) const HOST: &str = "zonk-07.local";

/// How long a test waits for something before it fails. Long, so a busy computer doesn't fail a
/// test, but a test that would hang still ends.
pub(crate) const PATIENCE: Duration = Duration::from_secs(10);

/// How often a waiting test looks again.
pub(crate) const LOOK_AGAIN: Duration = Duration::from_millis(10);

/// Asks `ready` again and again until it gives something, and gives that. `None` after
/// [`PATIENCE`]. It sleeps the async way, so the server keeps working on the same runtime.
pub(crate) async fn wait_for<T>(ready: impl AsyncFnMut() -> Option<T>) -> Option<T> {
    wait_for_within(PATIENCE, ready).await
}

/// [`wait_for`], giving up after `patience`.
pub(crate) async fn wait_for_within<T>(
    patience: Duration,
    mut ready: impl AsyncFnMut() -> Option<T>,
) -> Option<T> {
    let began = Instant::now();
    loop {
        if let Some(found) = ready().await {
            return Some(found);
        }
        if began.elapsed() > patience {
            return None;
        }
        tokio::time::sleep(LOOK_AGAIN).await;
    }
}

/// Waits until `ready` is true. Fails naming `what` after [`PATIENCE`].
pub(crate) async fn wait_until(what: &str, ready: impl AsyncFnMut() -> bool) {
    wait_until_within(PATIENCE, what, ready).await;
}

/// [`wait_until`], failing after `patience`.
pub(crate) async fn wait_until_within(
    patience: Duration,
    what: &str,
    mut ready: impl AsyncFnMut() -> bool,
) {
    let done = wait_for_within(patience, async || ready().await.then_some(())).await;
    assert!(done.is_some(), "waited {patience:?} for {what}");
}

pub(crate) struct Bench {
    pub(crate) folder: tempfile::TempDir,
    pub(crate) board: MemoryBoard,
    pub(crate) app: Arc<Site>,
    pub(crate) router: Router,
    pub(crate) cookie: String,
    pub(crate) _recorder: Recorder,
}

pub(crate) struct Reply {
    pub(crate) status: StatusCode,
    pub(crate) headers: HeaderMap,
    pub(crate) text: String,
}

impl Reply {
    pub(crate) fn json(&self) -> Json {
        serde_json::from_str(&self.text).unwrap_or_else(|_| panic!("not JSON: {}", self.text))
    }

    /// The short name of the error, or `ok`.
    pub(crate) fn code(&self) -> String {
        let code = self.json()["code"].as_str().map(String::from);
        assert_eq!(code.is_none(), self.status.is_success(), "{}", self.text);
        code.unwrap_or_else(|| "ok".into())
    }
}

pub(crate) fn app(access: Access) -> (tempfile::TempDir, MemoryBoard, Arc<Site>, Recorder) {
    let folder = tempfile::tempdir().unwrap();
    let board = MemoryBoard::new();
    let store = Arc::new(Store::open(folder.path()).unwrap());
    let bad = ("bad.toml".to_owned(), "schema = 9".to_owned());
    let (app, recorder) = app_on(&board, &store, folder.path(), access, &[bad]).unwrap();
    (folder, board, app, recorder)
}

pub(crate) async fn bench() -> Bench {
    let (folder, board, app, recorder) = app(Access::Code("rocket".into()));
    let mut bench = Bench {
        folder,
        board,
        router: router(Arc::clone(&app)),
        app,
        cookie: String::new(),
        _recorder: recorder,
    };
    let reply = bench.post("/api/login", json!({ "code": "Rocket" })).await;
    let cookie = reply.headers["set-cookie"].to_str().unwrap();
    bench.cookie = cookie.split(';').next().unwrap().to_owned();
    bench
}

pub(crate) fn request(method: Method, path: &str, body: String) -> Request<Body> {
    let from = SocketAddr::from((Ipv4Addr::LOCALHOST, 1));
    Request::builder()
        .method(method)
        .uri(path)
        .header("host", HOST)
        .header("origin", format!("http://{HOST}"))
        .extension(ConnectInfo(from))
        .body(Body::from(body))
        .unwrap()
}

impl Bench {
    pub(crate) async fn send(&self, request: Request<Body>) -> Reply {
        let response = self.router.clone().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        let bytes = to_bytes(body, usize::MAX).await.unwrap();
        Reply {
            status: parts.status,
            headers: parts.headers,
            text: String::from_utf8_lossy(&bytes).into_owned(),
        }
    }

    pub(crate) async fn ask(&self, method: Method, path: &str, body: String) -> Reply {
        let mut request = request(method, path, body);
        let cookie = self.cookie.parse().unwrap();
        request.headers_mut().insert("cookie", cookie);
        self.send(request).await
    }

    pub(crate) async fn get(&self, path: &str) -> Reply {
        self.ask(Method::GET, path, String::new()).await
    }

    pub(crate) async fn post(&self, path: &str, body: Json) -> Reply {
        self.ask(Method::POST, path, body.to_string()).await
    }

    pub(crate) async fn project(&self, name: &str, workspace: &str) -> String {
        let body = format!(r#"{{"name":"{name}","workspace":{workspace}}}"#);
        let made = self.ask(Method::POST, "/api/projects", body).await;
        made.json()["id"].as_str().unwrap().to_owned()
    }

    pub(crate) async fn save(&self, id: &str, page: &str, revision: u64, workspace: &str) -> Reply {
        let body = format!(r#"{{"page":"{page}","revision":{revision},"workspace":{workspace}}}"#);
        let path = format!("/api/projects/{id}");
        self.ask(Method::PUT, &path, body).await
    }

    /// Switches "Run when the Pi turns on" on. Gives the warning.
    pub(crate) async fn switch_on(&self, id: &str) -> Json {
        let path = format!("/api/projects/{id}/start-with-pi");
        let reply = self.post(&path, json!({ "page": "a", "on": true })).await;
        assert_eq!(reply.code(), "ok");
        reply.json()["warning"].clone()
    }

    pub(crate) async fn wait_for_log(&self, id: &str, kind: EntryKind) {
        let store = store(&self.app);
        let id = project(id);
        let has_it = async || {
            store
                .newest_lines(&id, 100)
                .unwrap()
                .iter()
                .any(|line| line.kind == kind)
        };
        wait_until(&format!("a {} line in the log", kind.name()), has_it).await;
    }

    /// What page `a` sees of a project.
    pub(crate) fn seen(&self, id: &str) -> Json {
        seen(&self.app, "a", Some(id)).unwrap()["project"].take()
    }

    /// Waits until page `a` sees the project as `ready` wants, and gives what it sees. Fails with
    /// what it saw last.
    pub(crate) async fn wait_for_seen(&self, id: &str, ready: impl Fn(&Json) -> bool) -> Json {
        let found = wait_for(async || Some(self.seen(id)).filter(|seen| ready(seen))).await;
        found.unwrap_or_else(|| panic!("waited {PATIENCE:?}, and the page sees {}", self.seen(id)))
    }
}

pub(crate) fn light() -> String {
    json!({ "blocks": { "blocks": [{
        "type": "zonk_when_started", "id": "top", "next": { "block": {
            "type": "mod:led_button:set_light", "id": "light",
            "fields": { "SOCKET": "D16", "STATE": "on" },
        } },
    }] } })
    .to_string()
}

/// Makes projects that each ran once, from these blocks. Gives their IDs.
/// A project's ID, from a page's answer.
pub(crate) fn project(id: &str) -> ProjectId {
    id.parse().unwrap()
}

#[tokio::test]
async fn waiting_gives_what_was_waited_for_or_gives_up() {
    let mut asked = 0;
    let third = wait_for(async || {
        asked += 1;
        (asked == 3).then_some("ready")
    })
    .await;
    assert_eq!((third, asked), (Some("ready"), 3));
    let began = Instant::now();
    let never = wait_for_within(Duration::from_millis(50), async || None::<()>).await;
    assert_eq!(never, None);
    assert!(began.elapsed() >= Duration::from_millis(50));
    wait_until("something true", async || true).await;
}

#[tokio::test]
#[should_panic(expected = "for the light")]
async fn waiting_too_long_names_what_it_waited_for() {
    wait_until_within(Duration::from_millis(50), "the light", async || false).await;
}
