//! Who gets in: the class code, a locked Pi, the Pi's own pages, and requests from elsewhere.

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use serde_json::json;
use tower::ServiceExt;
use zonk_web::{Access, router};

use crate::bench::{Bench, HOST, app, bench, request};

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
        folder,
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
