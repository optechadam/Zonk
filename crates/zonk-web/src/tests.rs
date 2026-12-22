//! Asks the real server for things, as a page would. Only the board is pretend.

use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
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

use crate::{Access, App, router, serve, testing::app_on};

const HOST: &str = "zonk-07.local";

/// How long a test waits for something before it fails. Long, so a busy computer doesn't fail a
/// test, but a test that would hang still ends.
const PATIENCE: Duration = Duration::from_secs(10);
/// How often a waiting test looks again.
const LOOK_AGAIN: Duration = Duration::from_millis(10);

/// Asks `ready` again and again until it gives something, and gives that. `None` after
/// [`PATIENCE`]. It sleeps the async way, so the server keeps working on the same runtime.
async fn wait_for<T>(ready: impl AsyncFnMut() -> Option<T>) -> Option<T> {
    wait_for_within(PATIENCE, ready).await
}

/// [`wait_for`], giving up after `patience`.
async fn wait_for_within<T>(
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
async fn wait_until(what: &str, ready: impl AsyncFnMut() -> bool) {
    wait_until_within(PATIENCE, what, ready).await;
}

/// [`wait_until`], failing after `patience`.
async fn wait_until_within(patience: Duration, what: &str, mut ready: impl AsyncFnMut() -> bool) {
    let done = wait_for_within(patience, async || ready().await.then_some(())).await;
    assert!(done.is_some(), "waited {patience:?} for {what}");
}

struct Bench {
    _folder: tempfile::TempDir,
    board: MemoryBoard,
    app: Arc<App>,
    router: Router,
    cookie: String,
    _recorder: Recorder,
}

struct Reply {
    status: StatusCode,
    headers: HeaderMap,
    text: String,
}

impl Reply {
    fn json(&self) -> Json {
        serde_json::from_str(&self.text).unwrap_or_else(|_| panic!("not JSON: {}", self.text))
    }

    /// The short name of the error, or `ok`.
    fn code(&self) -> String {
        let code = self.json()["code"].as_str().map(String::from);
        assert_eq!(code.is_none(), self.status.is_success(), "{}", self.text);
        code.unwrap_or_else(|| "ok".into())
    }
}

fn app(access: Access) -> (tempfile::TempDir, MemoryBoard, Arc<App>, Recorder) {
    let folder = tempfile::tempdir().unwrap();
    let board = MemoryBoard::new();
    let store = Arc::new(Store::open(folder.path()).unwrap());
    let bad = ("bad.toml".to_owned(), "schema = 9".to_owned());
    let (app, recorder) = app_on(&board, &store, folder.path(), access, &[bad]).unwrap();
    (folder, board, app, recorder)
}

async fn bench() -> Bench {
    let (folder, board, app, recorder) = app(Access::Code("rocket".into()));
    let mut bench = Bench {
        _folder: folder,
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

fn request(method: Method, path: &str, body: String) -> Request<Body> {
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
    async fn send(&self, request: Request<Body>) -> Reply {
        let response = self.router.clone().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        let bytes = to_bytes(body, usize::MAX).await.unwrap();
        Reply {
            status: parts.status,
            headers: parts.headers,
            text: String::from_utf8_lossy(&bytes).into_owned(),
        }
    }

    async fn ask(&self, method: Method, path: &str, body: String) -> Reply {
        let mut request = request(method, path, body);
        let cookie = self.cookie.parse().unwrap();
        request.headers_mut().insert("cookie", cookie);
        self.send(request).await
    }

    async fn get(&self, path: &str) -> Reply {
        self.ask(Method::GET, path, String::new()).await
    }

    async fn post(&self, path: &str, body: Json) -> Reply {
        self.ask(Method::POST, path, body.to_string()).await
    }

    async fn project(&self, name: &str, workspace: &str) -> String {
        let body = format!(r#"{{"name":"{name}","workspace":{workspace}}}"#);
        let made = self.ask(Method::POST, "/api/projects", body).await;
        made.json()["id"].as_str().unwrap().to_owned()
    }

    async fn save(&self, id: &str, page: &str, revision: u64, workspace: &str) -> Reply {
        let body = format!(r#"{{"page":"{page}","revision":{revision},"workspace":{workspace}}}"#);
        let path = format!("/api/projects/{id}");
        self.ask(Method::PUT, &path, body).await
    }

    /// Switches "Run when the Pi turns on" on. Gives the warning.
    async fn switch_on(&self, id: &str) -> Json {
        let path = format!("/api/projects/{id}/start-with-pi");
        let reply = self.post(&path, json!({ "on": true })).await;
        assert_eq!(reply.code(), "ok");
        reply.json()["warning"].clone()
    }

    async fn wait_for_log(&self, id: &str, kind: EntryKind) {
        let log = self.app.store.log(&project(id)).unwrap();
        let has_it = async || {
            log.newest(100)
                .unwrap()
                .iter()
                .any(|line| line.kind == kind)
        };
        wait_until(&format!("a {} line in the log", kind.name()), has_it).await;
    }

    /// What page `a` sees of a project.
    fn seen(&self, id: &str) -> Json {
        serde_json::to_value(self.app.seen("a", Some(id))).unwrap()["project"].take()
    }

    /// Waits until page `a` sees the project as `ready` wants, and gives what it sees. Fails with
    /// what it saw last.
    async fn wait_for_seen(&self, id: &str, ready: impl Fn(&Json) -> bool) -> Json {
        let found = wait_for(async || Some(self.seen(id)).filter(|seen| ready(seen))).await;
        found.unwrap_or_else(|| panic!("waited {PATIENCE:?}, and the page sees {}", self.seen(id)))
    }
}

fn light() -> String {
    json!({ "blocks": { "blocks": [{
        "type": "zonk_when_started", "id": "top", "next": { "block": {
            "type": "mod:led_button:set_light", "id": "light",
            "fields": { "SOCKET": "D16", "STATE": "on" },
        } },
    }] } })
    .to_string()
}

#[tokio::test]
async fn only_someone_with_the_class_code_gets_in() {
    let mut bench = bench().await;
    assert_eq!(bench.get("/api/projects").await.code(), "ok");
    assert_eq!(bench.get("/api/hello").await.json()["logged_in"], true);
    let wrong = bench.post("/api/login", json!({ "code": "x" })).await;
    assert_eq!(
        (wrong.status, wrong.code().as_str()),
        (StatusCode::UNAUTHORIZED, "wrong_code")
    );
    assert!(!wrong.headers.contains_key("set-cookie"));
    bench.cookie = "zonk=12".into();
    for path in [
        "/api/projects",
        "/api/blocks",
        "/api/lessons",
        "/api/status",
        "/api/live",
        "/api/nothing",
    ] {
        assert_eq!(bench.get(path).await.code(), "not_logged_in", "{path}");
    }
    let hello = bench.get("/api/hello").await.json();
    assert_eq!(hello["logged_in"], false);
    assert_eq!(hello["name"], "zonk-07");
    assert_eq!(bench.get("/").await.status, StatusCode::OK);
}

#[tokio::test]
async fn a_locked_pi_only_explains() {
    let (_folder, _board, app, _recorder) = app(Access::Locked);
    let router = router(app);
    for (path, status) in [("/", 200), ("/api/hello", 200), ("/api/projects", 403)] {
        let asked = request(Method::GET, path, String::new());
        let reply = router.clone().oneshot(asked).await.unwrap();
        assert_eq!(reply.status().as_u16(), status, "{path}");
    }
}

#[tokio::test]
async fn without_a_class_code_only_this_pis_own_pages_get_in() {
    let (folder, board, app, recorder) = app(Access::Open);
    let bench = Bench {
        _folder: folder,
        board,
        router: router(Arc::clone(&app)),
        app,
        cookie: String::new(),
        _recorder: recorder,
    };
    assert_eq!(bench.get("/api/hello").await.json()["logged_in"], true);
    assert_eq!(bench.get("/api/projects").await.code(), "ok");
    let status = bench.get("/api/status").await.json();
    assert_eq!(
        (&status["on_network"], &status["class_code"]),
        (&json!(false), &json!(false))
    );
    // A page from another website, open in the same browser, still can't do anything.
    let mut asked = request(Method::POST, "/api/stop-everything", "{}".into());
    let evil = "http://evil.example".parse().unwrap();
    asked.headers_mut().insert("origin", evil);
    assert_eq!(bench.send(asked).await.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn pages_from_other_places_are_refused() {
    let bench = bench().await;
    let try_host = async |host: &str, origin: Option<&str>, method| {
        let mut asked = request(method, "/api/hello", String::new());
        asked.headers_mut().insert("host", host.parse().unwrap());
        asked.headers_mut().remove("origin");
        if let Some(origin) = origin {
            asked
                .headers_mut()
                .insert("origin", origin.parse().unwrap());
        }
        bench.send(asked).await.status.as_u16()
    };
    let hosts = [
        "zonk-07",
        "ZONK-07.local",
        "zonk-07-2.local",
        "zonk-07.local:8080",
        "localhost:8080",
        "127.0.0.1",
        "[::1]:80",
        "[::1]",
    ];
    for host in hosts {
        assert_eq!(try_host(host, None, Method::GET).await, 200, "{host}");
    }
    for host in [
        "evil.example",
        "zonk-08.local",
        "zonk-07x.local",
        "zonk-07-.local",
        "",
    ] {
        assert_eq!(try_host(host, None, Method::GET).await, 400, "{host}");
    }
    // The right place, but the wrong method for it, is as far as a good origin gets here.
    assert_eq!(
        try_host(HOST, Some("http://zonk-07.local"), Method::POST).await,
        405
    );
    for origin in [
        None,
        Some("null"),
        Some("http://evil.example"),
        Some("http://zonk-07.local:1"),
    ] {
        assert_eq!(
            try_host(HOST, origin, Method::POST).await,
            400,
            "{origin:?}"
        );
    }
}

#[tokio::test]
async fn files_are_sent_once_and_everything_has_safe_headers() {
    let bench = bench().await;
    let page = bench.get("/editor/editor.css").await;
    assert_eq!(page.headers["content-type"], "text/css; charset=utf-8");
    let policy = page.headers["content-security-policy"].to_str().unwrap();
    assert!(policy.starts_with("default-src 'none'"));
    let mut again = request(Method::GET, "/editor/editor.css", String::new());
    let tag = page.headers["etag"].clone();
    again.headers_mut().insert("if-none-match", tag);
    let again = bench.send(again).await;
    assert_eq!(
        (again.status, again.text.as_str()),
        (StatusCode::NOT_MODIFIED, "")
    );
    let api = bench.get("/api/projects").await;
    assert_eq!(api.headers["cache-control"], "no-store");
    assert_eq!(bench.get("/nothing").await.code(), "bad_request");
}

#[tokio::test]
async fn a_project_is_made_saved_renamed_and_deleted() {
    let bench = bench().await;
    let id = bench.project("Alarm", "{}").await;
    let path = format!("/api/projects/{id}");
    let opened = bench
        .post(&format!("{path}/open"), json!({ "page": "a" }))
        .await
        .json();
    assert_eq!(opened["editor"], "you");
    assert_eq!(opened["project"]["name"], "Alarm");
    let saved = bench.save(&id, "a", 1, r#"{"v": 2}"#).await;
    assert_eq!(saved.json()["revision"], 2);
    let opened = bench
        .post(&format!("{path}/open"), json!({ "page": "a" }))
        .await;
    assert!(
        opened.text.contains(r#""workspace":{"v": 2}"#),
        "kept exactly"
    );
    let rename = json!({ "page": "a", "name": "Door" });
    assert_eq!(
        bench.post(&format!("{path}/name"), rename).await.code(),
        "ok"
    );
    let on = json!({ "on": true });
    assert_eq!(
        bench
            .post(&format!("{path}/start-with-pi"), on)
            .await
            .code(),
        "ok"
    );
    let list = bench.get("/api/projects").await.json();
    assert_eq!(
        (&list[0]["name"], &list[0]["start_with_pi"]),
        (&json!("Door"), &json!(true))
    );
    let page = json!({ "page": "a" }).to_string();
    assert_eq!(bench.ask(Method::DELETE, &path, page).await.code(), "ok");
    assert_eq!(bench.get("/api/projects").await.json(), json!([]));
    assert_eq!(bench.get("/api/trash").await.json()[0]["name"], "Door");
    let back = bench
        .post(&format!("/api/trash/{id}/restore"), json!({}))
        .await;
    assert_eq!(back.json()["name"], "Door");
    assert_eq!(
        bench
            .post("/api/projects/x/open", json!({ "page": "a" }))
            .await
            .status,
        404
    );
}

#[tokio::test]
async fn blocks_nested_as_deep_as_allowed_survive() {
    let bench = bench().await;
    let deep = format!("{}1{}", "{\"a\":".repeat(5_000), "}".repeat(5_000));
    let id = bench.project("Deep", "{}").await;
    assert_eq!(bench.save(&id, "a", 1, &deep).await.code(), "ok");
    let opened = bench
        .post(&format!("/api/projects/{id}/open"), json!({ "page": "a" }))
        .await;
    assert!(opened.text.contains(&deep));
}

#[tokio::test]
async fn nonsense_and_huge_requests_are_refused() {
    let bench = bench().await;
    let huge = format!(r#"{{"name":"{}"}}"#, "x".repeat(1_200_000));
    let huge = bench.ask(Method::POST, "/api/projects", huge).await;
    assert_eq!(huge.code(), "project_too_big");
    for body in ["", "{", "[]", r#"{"nam":1}"#] {
        let reply = bench.ask(Method::POST, "/api/projects", body.into()).await;
        assert_eq!(reply.code(), "bad_request", "{body}");
        assert!(
            reply.json().get("detail").is_none(),
            "the detail stays here"
        );
    }
}

#[tokio::test]
async fn only_one_page_edits_until_another_takes_over() {
    let bench = bench().await;
    let id = bench.project("Alarm", "{}").await;
    let open = format!("/api/projects/{id}/open");
    let editor = async |page: &str, take_over: bool| {
        let asked = json!({ "page": page, "take_over": take_over });
        bench.post(&open, asked).await.json()["editor"].clone()
    };
    assert_eq!(editor("a", false).await, "you");
    assert_eq!(editor("b", false).await, "someone_else");
    let refused = bench.save(&id, "b", 1, r#"{"b":1}"#).await;
    assert_eq!(refused.code(), "open_elsewhere");
    let rename = json!({ "page": "b", "name": "B" });
    let rename = bench
        .post(&format!("/api/projects/{id}/name"), rename)
        .await;
    assert_eq!(rename.code(), "open_elsewhere");
    assert_eq!(editor("b", true).await, "you");
    // The first page didn't know yet. Its last change is kept as a checkpoint.
    assert_eq!(
        bench.save(&id, "a", 1, r#"{"a":1}"#).await.code(),
        "open_elsewhere"
    );
    let kept = bench
        .get(&format!("/api/projects/{id}/checkpoints"))
        .await
        .json();
    let kinds: Vec<&str> = kept
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["other_page", "before", "other_page"]);
    // A page that is gone doesn't hold on to the project.
    bench.app.lose_page(&project(&id));
    assert_eq!(editor("a", false).await, "you");
    bench
        .post(&format!("/api/projects/{id}/close"), json!({ "page": "a" }))
        .await;
    assert_eq!(editor("b", false).await, "you");
}

#[tokio::test]
async fn a_project_with_a_message_runs() {
    let bench = bench().await;
    // Blockly keeps broadcast messages in the list of variables.
    let mut saved: Json = serde_json::from_str(&light()).unwrap();
    saved["variables"] = json!([
        { "name": "go", "id": "m", "type": "message" },
        { "name": "num", "id": "n", "type": "Number" },
    ]);
    let id = bench.project("Doorbell", &saved.to_string()).await;
    let ran = bench
        .post(&format!("/api/projects/{id}/run"), json!({}))
        .await;
    assert_eq!(ran.code(), "ok", "{}", ran.json());
    bench
        .app
        .runner
        .stop_project(&id, zonk_runner::StoppedBy::Stop)
        .unwrap();
    assert_eq!(bench.board.told(), ["D16 on", "D16 off"]);
}

#[tokio::test]
async fn zonk_runs_the_saved_blocks_and_stop_stops_them() {
    let bench = bench().await;
    let id = bench.project("Alarm", &light()).await;
    let ran = bench
        .post(&format!("/api/projects/{id}/run"), json!({}))
        .await;
    let run = ran.json()["run"].clone();
    let other = bench.project("Other", &light()).await;
    let clash = bench
        .post(&format!("/api/projects/{other}/run"), json!({}))
        .await;
    assert_eq!(clash.code(), "socket_leased");
    assert_eq!(clash.json()["holder"], run);
    assert!(
        clash.json()["message"]
            .as_str()
            .unwrap()
            .starts_with("Alarm is using")
    );
    let path = format!("/api/runs/{run}/stop");
    assert_eq!(bench.post(&path, json!({})).await.code(), "ok");
    bench
        .app
        .runner
        .stop_project(&id, zonk_runner::StoppedBy::Stop)
        .unwrap();
    assert_eq!(bench.board.told(), ["D16 on", "D16 off"]);
    let checkpoints = bench
        .get(&format!("/api/projects/{id}/checkpoints"))
        .await
        .json();
    assert_eq!(checkpoints[0]["kind"], "run");
    let not_run = bench
        .get(&format!("/api/projects/{other}/checkpoints"))
        .await;
    assert_eq!(not_run.json(), json!([]));
    assert_eq!(
        bench.post("/api/runs/99/stop", json!({})).await.code(),
        "ok"
    );
    assert_eq!(
        bench.post("/api/stop-everything", json!({})).await.code(),
        "ok"
    );
    bench.app.shut_down().unwrap();
}

#[tokio::test]
async fn the_lessons_are_the_user_guide() {
    let bench = bench().await;
    let reply = bench.get("/api/lessons").await;
    assert_eq!(reply.code(), "ok");
    assert_eq!(reply.headers["content-type"], "application/json");
    let lessons = reply.json();
    assert_eq!(lessons["lessons"][0]["title"], "Get started");
    assert!(
        lessons["lessons"][1]["html"]
            .as_str()
            .unwrap()
            .contains("doorbell")
    );
}

#[tokio::test]
async fn changing_a_running_projects_blocks_stops_it_but_moving_them_doesnt() {
    let bench = bench().await;
    let id = bench.project("Alarm", &light()).await;
    let path = format!("/api/projects/{id}");
    bench
        .post(&format!("{path}/open"), json!({ "page": "a" }))
        .await;
    let run = bench.post(&format!("{path}/run"), json!({})).await.json()["run"].clone();
    let seen = || serde_json::to_value(bench.app.seen("a", Some(&id))).unwrap()["project"].take();
    let wait_for = async |ready: &dyn Fn(&Json) -> bool| {
        bench.wait_for_seen(&id, ready).await;
    };
    wait_for(&|project| project["live"]["phase"] == "keeping_on").await;
    // Moved, the blocks still do what runs, so it goes on and is the version that runs.
    let moved = light().replacen(r#""id":"top""#, r#""id":"top","x":50,"y":20"#, 1);
    assert_eq!(bench.save(&id, "a", 1, &moved).await.json()["revision"], 2);
    let project = seen();
    assert_eq!(project["live"]["run"], run);
    assert_eq!(project["live"]["phase"], "keeping_on");
    assert_eq!(project["ran_revision"], 2);
    // The light turned off in the blocks does something else, so the run stops.
    let off = moved.replace(r#""STATE":"on""#, r#""STATE":"off""#);
    assert_eq!(bench.save(&id, "a", 2, &off).await.json()["revision"], 3);
    wait_for(&|project| project["live"]["phase"] == "stopped").await;
    let project = seen();
    assert_eq!(
        project["live"]["ended"],
        "Stopped, because the blocks changed."
    );
    assert_eq!(project["ran_revision"], 2, "the version that ran");
    assert_eq!(bench.board.told(), ["D16 on", "D16 off"]);
    bench.wait_for_log(&id, EntryKind::Stopped).await;
    // Saving again with nothing running changes nothing that runs.
    assert_eq!(bench.save(&id, "a", 3, &light()).await.code(), "ok");
    assert_eq!(seen()["ran_revision"], 2);
    bench.app.shut_down().unwrap();
}

#[tokio::test]
async fn projects_start_with_the_pi_as_they_last_ran() {
    let bench = bench().await;
    let alarm = bench.project("Alarm", &light()).await;
    let same = bench.project("Same", &light().replace("D16", "D5")).await;
    for id in [&alarm, &same] {
        let path = format!("/api/projects/{id}/run");
        assert_eq!(bench.post(&path, json!({})).await.code(), "ok");
        bench.switch_on(id).await;
    }
    bench.app.shut_down().unwrap();
    bench
        .save(&alarm, "a", 1, &light().replace(r#""on""#, r#""off""#))
        .await;
    let before = bench.board.told().len();
    bench.app.start_projects();
    let running = bench.app.runner.running();
    let names: Vec<&str> = running.iter().map(|run| run.name.as_str()).collect();
    assert_eq!(names, ["Alarm", "Same"]);
    // The page can tell that one of them runs an older version.
    let seen = |id: &str| serde_json::to_value(bench.app.seen("a", Some(id))).unwrap();
    assert_eq!(seen(&alarm)["project"]["ran_revision"], 1);
    assert_eq!(seen(&alarm)["project"]["revision"], 2);
    assert_eq!(seen(&same)["project"]["ran_revision"], 1);
    bench.app.shut_down().unwrap();
    let told = bench.board.told().split_off(before);
    assert!(told.contains(&"D16 on".to_owned()), "{told:?}");
    assert!(told.contains(&"D5 on".to_owned()), "{told:?}");
    let started = || {
        let log = bench
            .app
            .store
            .log(&project(&same))
            .unwrap()
            .newest(100)
            .unwrap();
        let mut lines = log.iter();
        lines.any(|line| line.text == "Started because the Pi turned on.")
    };
    wait_until("the start in the log", async || started()).await;
}

#[tokio::test]
async fn a_project_that_cannot_start_with_the_pi_says_why() {
    let bench = bench().await;
    let never = bench.project("Never", &light()).await;
    let warning = bench.switch_on(&never).await;
    assert!(warning.as_str().unwrap().starts_with("Press ZONK!"));
    let mut ids = Vec::new();
    for name in ["First", "Second"] {
        let id = bench.project(name, &light()).await;
        let path = format!("/api/projects/{id}/run");
        assert_eq!(bench.post(&path, json!({})).await.code(), "ok");
        bench.app.shut_down().unwrap();
        ids.push(id);
    }
    assert_eq!(bench.switch_on(&ids[0]).await, Json::Null);
    let warning = bench.switch_on(&ids[1]).await;
    let first = "First starts first and uses the LED button on D16.";
    assert!(warning.as_str().unwrap().starts_with(first), "{warning}");
    // The one that comes first starts, and hears which one it keeps from starting.
    let blocked =
        "Second also starts with the Pi and needs the LED button on D16, so it won't start.";
    assert_eq!(bench.switch_on(&ids[0]).await, blocked);
    bench.app.start_projects();
    assert_eq!(bench.app.runner.running().len(), 1);
    let problems = bench.get("/api/status").await.json()["problems"].to_string();
    assert!(problems.contains("I couldn't start Never. Press ZONK!"));
    assert!(problems.contains("I couldn't start Second. First is using"));
    let log = bench.app.store.log(&project(&ids[1])).unwrap();
    let last = log.newest(1).unwrap();
    assert!(last[0].text.starts_with("I couldn't start Second."));
    let off = json!({ "on": false });
    let path = format!("/api/projects/{}/start-with-pi", ids[1]);
    assert_eq!(bench.post(&path, off).await.json()["warning"], Json::Null);
    bench.app.shut_down().unwrap();
}

/// Makes projects that each ran once, from these blocks. Gives their IDs.
/// A project's ID, from a page's answer.
fn project(id: &str) -> ProjectId {
    id.parse().unwrap()
}

async fn ran_once(bench: &Bench, projects: &[(&str, &str)]) -> Vec<String> {
    let mut ids = Vec::new();
    for (name, workspace) in projects {
        let id = bench.project(name, workspace).await;
        let path = format!("/api/projects/{id}/run");
        assert_eq!(bench.post(&path, json!({})).await.code(), "ok");
        bench.app.shut_down().unwrap();
        ids.push(id);
    }
    ids
}

#[tokio::test]
async fn the_start_order_says_which_projects_get_their_sockets() {
    let bench = bench().await;
    let elsewhere = light().replace("D16", "D5");
    let projects = [("A", light()), ("B", light()), ("C", elsewhere)];
    let named: Vec<(&str, &str)> = projects
        .iter()
        .map(|(name, blocks)| (*name, blocks.as_str()))
        .collect();
    let ids = ran_once(&bench, &named).await;
    assert_eq!(bench.get("/api/starts").await.json(), json!([]));
    for id in &ids {
        bench.switch_on(id).await;
    }
    let problems = |starts: &Json| -> Vec<(String, Json)> {
        let list = starts.as_array().unwrap().iter();
        list.map(|start| {
            (
                start["name"].as_str().unwrap().to_owned(),
                start["problem"].clone(),
            )
        })
        .collect()
    };
    let starts = bench.get("/api/starts").await.json();
    let first = "A starts first and uses the LED button on D16. Only one of them can have it.";
    assert_eq!(
        problems(&starts),
        [
            ("A".into(), Json::Null),
            ("B".into(), first.into()),
            ("C".into(), Json::Null)
        ]
    );
    assert_eq!(starts[0]["id"], ids[0].as_str());
    let order = json!({ "ids": [ids[1], ids[0], ids[2]] });
    let reordered = bench.post("/api/starts", order).await.json();
    let now_first = "B starts first and uses the LED button on D16. Only one of them can have it.";
    assert_eq!(
        problems(&reordered),
        [
            ("B".into(), Json::Null),
            ("A".into(), now_first.into()),
            ("C".into(), Json::Null)
        ]
    );
    assert_eq!(bench.get("/api/starts").await.json(), reordered);
    bench.app.start_projects();
    let running: Vec<String> = bench
        .app
        .runner
        .running()
        .into_iter()
        .map(|run| run.project)
        .collect();
    assert_eq!(running.len(), 2);
    assert!(
        running.contains(&ids[1]) && running.contains(&ids[2]),
        "{running:?}"
    );
    bench.app.shut_down().unwrap();
}

#[tokio::test]
async fn a_run_is_asked_to_do_each_thing_by_name() {
    let bench = bench().await;
    for action in [
        "stop",
        "pause",
        "step",
        "step-over",
        "step-out",
        "keep-going",
    ] {
        let reply = bench
            .post(&format!("/api/runs/99/{action}"), json!({}))
            .await;
        assert_eq!(reply.code(), "ok", "{action}");
    }
    let nowhere = bench.post("/api/nowhere", json!({})).await;
    let unknown = bench.post("/api/runs/99/dance", json!({})).await;
    assert_eq!(
        (unknown.status, unknown.code()),
        (nowhere.status, nowhere.code())
    );
    assert_eq!(unknown.code(), "bad_request");
}

#[tokio::test]
async fn every_project_route_says_an_id_that_isnt_one_is_missing() {
    let bench = bench().await;
    let page = json!({ "page": "a" });
    for id in [
        "x",
        "..%2F..%2Fsettings",
        "0123456789ABCDEF0123456789ABCDEF",
    ] {
        let project = format!("/api/projects/{id}");
        let replies = [
            bench.post(&format!("{project}/open"), page.clone()).await,
            bench.post(&format!("{project}/close"), page.clone()).await,
            bench
                .ask(
                    Method::PUT,
                    &project,
                    json!({ "page": "a", "revision": 1, "workspace": {} }).to_string(),
                )
                .await,
            bench.ask(Method::DELETE, &project, page.to_string()).await,
            bench
                .post(
                    &format!("{project}/name"),
                    json!({ "page": "a", "name": "B" }),
                )
                .await,
            bench
                .post(&format!("{project}/start-with-pi"), json!({ "on": true }))
                .await,
            bench.post(&format!("{project}/run"), json!({})).await,
            bench.get(&format!("{project}/log")).await,
            bench.get(&format!("{project}/checkpoints")).await,
            bench
                .post(&format!("{project}/checkpoints"), json!({}))
                .await,
            bench
                .post(&format!("{project}/checkpoints/1/go-back"), page.clone())
                .await,
            bench
                .post(&format!("/api/trash/{id}/restore"), json!({}))
                .await,
        ];
        for reply in replies {
            assert_eq!(
                (reply.code().as_str(), reply.status),
                ("project_missing", StatusCode::NOT_FOUND),
                "{id}"
            );
        }
    }
}

#[tokio::test]
async fn a_start_order_from_an_old_list_changes_nothing() {
    let bench = bench().await;
    let ids = ran_once(&bench, &[("A", &light()), ("B", &light())]).await;
    for id in &ids {
        bench.switch_on(id).await;
    }
    let before = bench.get("/api/starts").await.json();
    for order in [
        json!([ids[1]]),
        json!([ids[1], ids[0], "x"]),
        json!([ids[0], ids[0]]),
    ] {
        let reply = bench.post("/api/starts", json!({ "ids": order })).await;
        assert_eq!(
            (reply.code().as_str(), reply.status),
            ("starts_changed", StatusCode::CONFLICT)
        );
        assert!(
            reply.json()["message"]
                .as_str()
                .unwrap()
                .contains("another page")
        );
    }
    assert_eq!(bench.get("/api/starts").await.json(), before);
    let broken = bench.post("/api/starts", json!({ "order": [] })).await;
    assert_eq!(broken.code(), "bad_request");
}

#[tokio::test]
async fn pressing_zonk_says_if_a_start_with_the_pi_would_clash() {
    let bench = bench().await;
    let ids = ran_once(&bench, &[("Doorbell", &light()), ("Alarm", &light())]).await;
    let run = |id: &str| format!("/api/projects/{id}/run");
    // Not set to start with the Pi, so nothing to say.
    let reply = bench.post(&run(&ids[1]), json!({})).await.json();
    assert_eq!(
        (&reply["warning"], &reply["clash"]),
        (&Json::Null, &json!(false))
    );
    assert!(reply["run"].is_number());
    bench.app.shut_down().unwrap();
    for id in &ids {
        bench.switch_on(id).await;
    }
    let reply = bench.post(&run(&ids[1]), json!({})).await.json();
    let first =
        "Doorbell starts first and uses the LED button on D16. Only one of them can have it.";
    assert_eq!(
        (&reply["warning"], &reply["clash"]),
        (&json!(first), &json!(true))
    );
    bench.app.shut_down().unwrap();
    let reply = bench.post(&run(&ids[0]), json!({})).await.json();
    let blocked =
        "Alarm also starts with the Pi and needs the LED button on D16, so it won't start.";
    assert_eq!(
        (&reply["warning"], &reply["clash"]),
        (&json!(blocked), &json!(true))
    );
    bench.app.shut_down().unwrap();
    // Once the alarm uses another socket, both can start.
    let alarm = bench.app.store.get(&project(&ids[1])).unwrap();
    let moved = light().replace("D16", "D5");
    assert_eq!(
        bench
            .save(&ids[1], "page", alarm.revision, &moved)
            .await
            .code(),
        "ok"
    );
    let reply = bench.post(&run(&ids[1]), json!({})).await.json();
    assert_eq!(
        (&reply["warning"], &reply["clash"]),
        (&Json::Null, &json!(false))
    );
    bench.app.shut_down().unwrap();
    let never = bench.project("Never", &light()).await;
    let switched = bench
        .post(
            &format!("/api/projects/{never}/start-with-pi"),
            json!({ "on": true }),
        )
        .await;
    assert_eq!(switched.json()["clash"], false);
    assert!(
        switched.json()["warning"]
            .as_str()
            .unwrap()
            .starts_with("Press ZONK!")
    );
}

#[tokio::test]
async fn a_start_with_a_broken_project_says_why() {
    let bench = bench().await;
    let ids = ran_once(&bench, &[("Broken", &light())]).await;
    bench.switch_on(&ids[0]).await;
    // The version that ran is changed by hand to name a socket this board doesn't have.
    let mut folders = vec![bench._folder.path().to_owned()];
    let mut changed = 0;
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path
                .parent()
                .is_some_and(|parent| parent.ends_with("checkpoints"))
            {
                let text = std::fs::read_to_string(&path).unwrap();
                std::fs::write(&path, text.replace("D16", "D99")).unwrap();
                changed += 1;
            }
        }
    }
    assert_eq!(changed, 1);
    let starts = bench.get("/api/starts").await.json();
    assert!(
        starts[0]["problem"].as_str().unwrap().contains("D99"),
        "{starts}"
    );
}

#[tokio::test]
async fn projects_that_were_not_started_on_purpose_are_named() {
    let bench = bench().await;
    let problems = async || bench.get("/api/status").await.json()["problems"].to_string();
    bench.app.skip_projects();
    assert!(!problems().await.contains("by surprise"));
    for name in ["A", "B", "C"] {
        let id = bench.project(name, "{}").await;
        bench.switch_on(&id).await;
        bench.app.skip_projects();
    }
    let problems = problems().await;
    for names in ["start A.", "start A and B.", "start A, B and C."] {
        assert!(problems.contains(names), "{names} in {problems}");
    }
    assert!(bench.app.runner.running().is_empty() && bench.app.is_well());
}

#[tokio::test]
async fn a_project_can_be_stepped_through() {
    let bench = bench().await;
    let id = bench.project("Alarm", &light()).await;
    let path = format!("/api/projects/{id}/run");
    let wrong = bench.post(&path, json!({ "steps": true })).await;
    assert_eq!(wrong.code(), "bad_request");
    let ran = bench.post(&path, json!({ "step": true })).await;
    let run = ran.json()["run"].clone();
    let live = || serde_json::to_value(bench.app.seen("a", Some(&id))).unwrap()["project"].take();
    let wait_for = async |ready: &dyn Fn(&Json) -> bool| {
        bench
            .wait_for_seen(&id, |project| ready(&project["live"]))
            .await;
    };
    wait_for(&|live| live["inside"]["next_block"] == "light").await;
    assert!(bench.board.told().is_empty());
    // Only ZONK! decides which version the Pi starts with.
    let checkpoints = format!("/api/projects/{id}/checkpoints");
    assert_eq!(bench.get(&checkpoints).await.json(), json!([]));
    assert_eq!(live()["ran_revision"], live()["revision"]);
    let step = format!("/api/runs/{run}/step");
    assert_eq!(bench.post(&step, json!({})).await.code(), "ok");
    wait_for(&|live| live["phase"] == "keeping_on").await;
    assert_eq!(bench.board.told(), ["D16 on"]);
    assert_eq!(live()["live"]["inside"]["paused"], true);
    let keep_going = format!("/api/runs/{run}/keep-going");
    assert_eq!(bench.post(&keep_going, json!({})).await.code(), "ok");
    wait_for(&|live| live["inside"]["paused"] == false).await;
    let pause = format!("/api/runs/{run}/pause");
    assert_eq!(bench.post(&pause, json!({})).await.code(), "ok");
    wait_for(&|live| live["inside"]["paused"] == true).await;
    for also in ["step-over", "step-out"] {
        let path = format!("/api/runs/{run}/{also}");
        assert_eq!(bench.post(&path, json!({})).await.code(), "ok", "{also}");
    }
    assert_eq!(live()["live"]["inside"]["can_step_out"], false);
    assert_eq!(live()["live"]["inside"]["stacks"][0]["calls"], json!([]));
    let breakpoints = format!("/api/runs/{run}/breakpoints");
    let set = bench
        .post(&breakpoints, json!({ "blocks": ["light"] }))
        .await;
    assert_eq!(set.code(), "ok");
    let wrong = bench.post(&breakpoints, json!({ "block": "light" })).await;
    assert_eq!(wrong.code(), "bad_request");
    bench.app.shut_down().unwrap();
}

#[tokio::test]
async fn zonk_with_breakpoints_pauses_before_them_and_shows_the_variables() {
    let bench = bench().await;
    let id = bench.project("Alarm", &light()).await;
    let path = format!("/api/projects/{id}/run");
    let ran = bench.post(&path, json!({ "breakpoints": ["light"] })).await;
    assert_eq!(ran.code(), "ok");
    let mut seen = bench
        .wait_for_seen(&id, |project| {
            project["live"]["inside"]["next_block"] == "light"
        })
        .await;
    let inside = seen["live"]["inside"].take();
    assert_eq!(inside["paused"], true, "{inside}");
    assert_eq!(inside["variables"], json!([]));
    assert_eq!(inside["stacks"][0]["doing"], "paused");
    assert!(bench.board.told().is_empty());
    // ZONK! with breakpoints is still ZONK!, so the Pi starts with this version.
    let checkpoints = format!("/api/projects/{id}/checkpoints");
    assert_ne!(bench.get(&checkpoints).await.json(), json!([]));
    bench.app.shut_down().unwrap();
}

#[tokio::test]
async fn zonk_in_slow_motion_waits_before_each_block_and_can_change_while_it_runs() {
    let bench = bench().await;
    let id = bench.project("Alarm", &light()).await;
    let path = format!("/api/projects/{id}/run");
    for wrong in [
        json!({ "slow": -1 }),
        json!({ "slow": 1e30 }),
        json!({ "slow": "fast" }),
    ] {
        let reply = bench.post(&path, wrong.clone()).await;
        assert_eq!(reply.code(), "bad_request", "{wrong}");
    }
    let ran = bench.post(&path, json!({ "slow": 1.5 })).await;
    assert_eq!(ran.code(), "ok");
    let run = ran.json()["run"].clone();
    let live = || serde_json::to_value(bench.app.seen("a", Some(&id))).unwrap()["project"].take();
    // The board is read first: if the stack still waits before the light after that, the board
    // was read before the light could come on, however busy the computer is.
    let (told, inside) = wait_for(async || {
        let told = bench.board.told();
        let inside = live()["live"]["inside"].take();
        (inside["slow"] == 1.5).then_some((told, inside))
    })
    .await
    .unwrap_or_else(|| panic!("never in slow motion: {}", live()));
    assert_eq!(inside["stacks"][0]["block"], "light");
    assert!(told.is_empty(), "it waits before the light");
    let slow = format!("/api/runs/{run}/slow");
    assert_eq!(
        bench.post(&slow, json!({ "seconds": -2 })).await.code(),
        "bad_request"
    );
    assert_eq!(
        bench.post(&slow, json!({ "speed": 1 })).await.code(),
        "bad_request"
    );
    assert_eq!(
        bench.post(&slow, json!({ "seconds": null })).await.code(),
        "ok"
    );
    wait_until("the light", async || !bench.board.told().is_empty()).await;
    assert_eq!(bench.board.told(), ["D16 on"]);
    bench.app.shut_down().unwrap();
}

#[tokio::test]
async fn an_answer_typed_in_the_console_goes_to_the_question() {
    let bench = bench().await;
    let asks = json!({ "blocks": { "blocks": [{
        "type": "zonk_when_started", "id": "top", "next": { "block": {
            "type": "zonk_print", "id": "print", "inputs": { "TEXT": { "block": {
                "type": "zonk_ask", "id": "ask", "inputs": { "QUESTION": { "shadow": {
                    "type": "zonk_text", "id": "t", "fields": { "TEXT": "Name?" },
                } } },
            } } },
            "next": { "block": {
                "type": "mod:led_button:set_light", "id": "light",
                "fields": { "SOCKET": "D16", "STATE": "on" },
            } },
        } },
    }] } });
    let id = bench.project("Hello", &asks.to_string()).await;
    let ran = bench
        .post(&format!("/api/projects/{id}/run"), json!({}))
        .await;
    let run = ran.json()["run"].clone();
    let mut seen = bench
        .wait_for_seen(&id, |project| {
            !project["live"]["inside"]["asking"].is_null()
        })
        .await;
    let inside = seen["live"]["inside"].take();
    assert_eq!(
        inside["asking"],
        json!({ "text": "Name?", "number": false })
    );
    assert_eq!(inside["stacks"][0]["doing"], "asking");
    let path = format!("/api/runs/{run}/answer");
    for wrong in [json!({ "answer": "Sam" }), json!({ "text": 7 }), json!({})] {
        assert_eq!(
            bench.post(&path, wrong.clone()).await.code(),
            "bad_request",
            "{wrong}"
        );
    }
    assert!(bench.board.told().is_empty(), "it waits for the answer");
    assert_eq!(
        bench.post(&path, json!({ "text": "Sam" })).await.code(),
        "ok"
    );
    wait_until("the light", async || !bench.board.told().is_empty()).await;
    assert_eq!(bench.board.told(), ["D16 on"]);
    // The light coming on doesn't mean pages have seen the printed answer yet: they look about
    // ten times a second.
    let answered = json!(["Name?", "Sam", "Sam"]);
    bench
        .wait_for_seen(&id, |project| project["live"]["console"] == answered)
        .await;
    bench.app.shut_down().unwrap();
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

#[tokio::test]
async fn a_mistake_names_its_block_and_goes_in_no_log() {
    let bench = bench().await;
    let bad = light().replace("D16", "D99");
    let id = bench.project("Alarm", &bad).await;
    let reply = bench
        .post(&format!("/api/projects/{id}/run"), json!({}))
        .await;
    assert_eq!(
        (reply.code().as_str(), &reply.json()["block"]),
        ("wrong_socket", &json!("light"))
    );
    assert_eq!(
        bench.get(&format!("/api/projects/{id}/log")).await.json(),
        json!([])
    );
}

#[tokio::test]
async fn a_running_projects_lines_are_in_the_log_at_once_and_pages_hear_of_them() {
    let bench = bench().await;
    let writes = json!({ "blocks": { "blocks": [{
        "type": "zonk_when_started", "id": "top", "next": { "block": {
            "type": "zonk_log", "id": "log", "inputs": { "TEXT": {
                "shadow": { "type": "zonk_text", "id": "t", "fields": { "TEXT": "hello" } },
            } },
            "next": { "block": { "type": "zonk_wait", "id": "wait", "inputs": { "SECONDS": {
                "shadow": { "type": "zonk_number", "id": "n", "fields": { "NUM": 600 } },
            } } } },
        } },
    }] } });
    let id = bench.project("Greeter", &writes.to_string()).await;
    let heard = || {
        let seen = serde_json::to_value(bench.app.seen("a", Some(&id))).unwrap();
        seen["project"]["log_lines"].clone()
    };
    assert_eq!(heard(), 0);
    bench
        .post(&format!("/api/projects/{id}/run"), json!({}))
        .await;
    // Lines are saved every few seconds, but the log has them well before that.
    let began = Instant::now();
    let wrote = async || {
        let log = bench.get(&format!("/api/projects/{id}/log")).await.json();
        log.as_array()
            .unwrap()
            .iter()
            .any(|line| line["text"] == "hello")
    };
    wait_until("hello in the log", wrote).await;
    assert!(
        began.elapsed() < Duration::from_secs(2),
        "the log waited for the lines to be saved"
    );
    assert_eq!(heard(), 2, "started, then hello");
    bench
        .app
        .runner
        .stop_project(&id, zonk_runner::StoppedBy::Stop)
        .unwrap();
}

#[tokio::test]
async fn the_log_tells_what_happened_and_can_be_kept_as_a_file() {
    let bench = bench().await;
    let divide = json!({ "blocks": { "blocks": [{
        "type": "zonk_when_started", "id": "top", "next": { "block": {
            "type": "zonk_log", "id": "log", "inputs": { "TEXT": { "block": {
                "type": "zonk_math", "id": "sum", "fields": { "OP": "divide" }, "inputs": {
                    "A": { "shadow": { "type": "zonk_number", "id": "n", "fields": { "NUM": 1 } } },
                    "B": { "shadow": { "type": "zonk_number", "id": "m", "fields": { "NUM": 0 } } },
                },
            } } },
        } },
    }] } });
    let id = bench.project("Alarm", &divide.to_string()).await;
    bench
        .post(&format!("/api/projects/{id}/run"), json!({}))
        .await;
    bench.wait_for_log(&id, EntryKind::Finished).await;
    let log = bench.get(&format!("/api/projects/{id}/log")).await.json();
    assert_eq!(
        (&log[0]["kind"], &log[1]["kind"]),
        (&json!("started"), &json!("problem"))
    );
    assert_eq!(log[1]["block"], "sum");
    let file = bench
        .get(&format!("/api/projects/{id}/log?file=true"))
        .await;
    assert!(
        file.headers["content-disposition"]
            .to_str()
            .unwrap()
            .contains("zonk-log.txt")
    );
    assert!(file.text.contains("I can't divide by zero."));
    assert!(file.text.contains("[divided_by_zero]"));
}

#[tokio::test]
async fn going_back_puts_old_blocks_back() {
    let bench = bench().await;
    let id = bench.project("Alarm", r#"{"v":1}"#).await;
    let path = format!("/api/projects/{id}/checkpoints");
    let made = bench
        .post(&path, json!({ "name": "works great" }))
        .await
        .json();
    bench.save(&id, "a", 1, r#"{"v":2}"#).await;
    bench.post(&path, json!({ "name": " " })).await;
    let back = format!("{path}/{}/go-back", made["number"]);
    assert_eq!(bench.post(&back, json!({ "page": "a" })).await.code(), "ok");
    let opened = bench
        .post(&format!("/api/projects/{id}/open"), json!({ "page": "a" }))
        .await;
    assert_eq!(opened.json()["workspace"], json!({ "v": 1 }));
    let names = bench.get(&path).await.json();
    assert_eq!(
        (&names[0]["name"], &names[1]["name"]),
        (&json!("Saved by you"), &json!("works great"))
    );
    let gone = bench
        .post(&format!("{path}/99/go-back"), json!({ "page": "a" }))
        .await;
    assert_eq!(gone.code(), "checkpoint_missing");
}

#[tokio::test]
async fn a_tune_can_be_tried_and_stopped() {
    let bench = bench().await;
    let tune = |notes: &str| {
        json!({
            "page": "a", "block": "mod:buzzer:play_tune", "socket": "D5",
            "notes": notes, "tempo": 60,
        })
    };
    assert_eq!(
        bench.post("/api/tune/play", tune("A4:8")).await.code(),
        "ok"
    );
    assert_eq!(
        bench
            .post("/api/tune/stop", json!({ "page": "a" }))
            .await
            .code(),
        "ok"
    );
    assert_eq!(bench.board.told(), ["D5 440", "D5 stopped"]);
    assert_eq!(
        bench.post("/api/tune/play", tune("H9:1")).await.code(),
        "bad_tune"
    );
    assert_eq!(
        bench.get("/api/projects").await.json(),
        json!([]),
        "it isn't a project"
    );
}

#[tokio::test]
async fn the_status_page_shows_problems_with_their_detail() {
    let bench = bench().await;
    let status = bench.get("/api/status").await.json();
    assert_eq!(status["source"], "https://github.com/optechadam/Zonk");
    assert!(
        status["problems"][0]["message"]
            .as_str()
            .unwrap()
            .contains("bad.toml")
    );
    assert!(
        status["problems"][0]["detail"]
            .as_str()
            .unwrap()
            .contains("schema")
    );
    let blocks = bench.get("/api/blocks").await.json();
    assert!(blocks["toolbox"]["contents"].as_array().unwrap().len() > 5);
}

#[tokio::test]
async fn a_live_page_sees_the_project_run() {
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::{
        connect_async,
        tungstenite::{Message, client::IntoClientRequest},
    };

    let bench = bench().await;
    let id = bench.project("Alarm", &light()).await;
    bench
        .post(&format!("/api/projects/{id}/open"), json!({ "page": "a" }))
        .await;
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let (ready, address) = tokio::sync::oneshot::channel();
    let app = Arc::clone(&bench.app);
    let server = tokio::spawn(serve(
        app,
        IpAddr::V4(Ipv4Addr::LOCALHOST),
        0,
        |address| ready.send(address).unwrap(),
        async { drop(stopped.await) },
    ));
    let address = address.await.unwrap();
    let connect = async |origin: String| {
        let url = format!("ws://{address}/api/live?page=a");
        let mut request = url.into_client_request().unwrap();
        request
            .headers_mut()
            .insert("origin", origin.parse().unwrap());
        request
            .headers_mut()
            .insert("cookie", bench.cookie.parse().unwrap());
        connect_async(request).await
    };
    assert!(connect("http://evil.example".into()).await.is_err());
    let (mut page, _) = connect(format!("http://{address}")).await.unwrap();
    type Page = tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >;
    let wait_for = async |page: &mut Page, open: Option<&str>, wanted: &dyn Fn(&Json) -> bool| {
        let says = json!({ "project": open }).to_string();
        page.send(Message::Text(says.into())).await.unwrap();
        loop {
            let next = tokio::time::timeout(Duration::from_secs(5), page.next()).await;
            let text = next.unwrap().unwrap().unwrap().into_text().unwrap();
            let seen: Json = serde_json::from_str(&text).unwrap();
            if wanted(&seen) {
                return seen;
            }
        }
    };
    let first = wait_for(&mut page, None, &|_| true).await;
    assert_eq!(
        first,
        json!({ "running": [], "asked": null, "project": null })
    );
    let gone = wait_for(&mut page, Some("gone"), &|seen| seen["asked"] == "gone").await;
    assert_eq!(gone["project"], Json::Null);
    let before = wait_for(&mut page, Some(&id), &|seen| !seen["project"].is_null()).await;
    assert_eq!(before["asked"], json!(id));
    assert_eq!(before["project"]["editor"], "you");
    assert!(before["project"]["live"].is_null());
    // While nothing changes, nothing is looked at, and the page hears nothing until it is time
    // to say the Pi is there.
    let looks = || bench.app.looks.load(std::sync::atomic::Ordering::Relaxed);
    let looked = looks();
    let quiet = tokio::time::timeout(Duration::from_millis(1_500), page.next()).await;
    assert!(quiet.is_err(), "an idle page got {quiet:?}");
    assert_eq!(looks(), looked, "an idle page was looked at");
    // A change made elsewhere reaches it without it asking.
    bench
        .post(
            &format!("/api/projects/{id}/name"),
            json!({ "page": "a", "name": "Bell" }),
        )
        .await;
    let next = tokio::time::timeout(Duration::from_secs(1), page.next()).await;
    let text = next.unwrap().unwrap().unwrap().into_text().unwrap();
    let renamed: Json = serde_json::from_str(&text).unwrap();
    assert_eq!(renamed["project"]["name"], "Bell");
    bench
        .post(&format!("/api/projects/{id}/run"), json!({}))
        .await;
    let keeping = wait_for(&mut page, Some(&id), &|seen| {
        seen["project"]["live"]["phase"] == "keeping_on"
    });
    let keeping = keeping.await;
    assert_eq!(keeping["project"]["ran_revision"], 1);
    assert_eq!(keeping["running"][0]["name"], "Bell");
    assert_eq!(keeping["running"][0]["uses"][0]["socket"], "D16");
    bench.app.shut_down().unwrap();
    let after = wait_for(&mut page, Some(&id), &|seen| seen["running"] == json!([])).await;
    assert_eq!(after["project"]["live"]["phase"], "stopped");
    // Nonsense ends the connection.
    page.send(Message::Text("what?".into())).await.unwrap();
    let end = async { while let Some(Ok(_)) = page.next().await {} };
    tokio::time::timeout(Duration::from_secs(5), end)
        .await
        .unwrap();
    drop(stop);
    assert_eq!(server.await.unwrap(), Ok(()));
}

#[tokio::test]
async fn a_port_in_use_is_explained() {
    let (_folder, _board, app, _recorder) = app(Access::Open);
    let here = IpAddr::V4(Ipv4Addr::LOCALHOST);
    let taken = std::net::TcpListener::bind((here, 0)).unwrap();
    let port = taken.local_addr().unwrap().port();
    let served = serve(app, here, port, |_| {}, std::future::pending()).await;
    assert!(served.unwrap_err().message().contains(&port.to_string()));
}
