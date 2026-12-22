//! The files of the editor, the lessons, the status page, and a port that is taken.

use std::net::{IpAddr, Ipv4Addr};

use axum::http::{Method, StatusCode};
use zonk_web::{Access, serve};

use crate::bench::{app, bench, request};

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
async fn the_lessons_are_the_user_guide() {
    let bench = bench().await;
    let reply = bench.get("/api/lessons").await;
    assert_eq!(reply.code(), "ok");
    assert_eq!(reply.headers["content-type"], "application/json");
    let lessons = reply.json();
    assert_eq!(lessons["lessons"][0]["title"], "Hello Zonk");
    assert!(
        lessons["lessons"][0]["html"]
            .as_str()
            .unwrap()
            .contains("hello Zonk")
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
async fn a_port_in_use_is_explained() {
    let (_folder, _board, app, _recorder) = app(Access::Open);
    let here = IpAddr::V4(Ipv4Addr::LOCALHOST);
    let taken = std::net::TcpListener::bind((here, 0)).unwrap();
    let port = taken.local_addr().unwrap().port();
    let served = serve(app, here, port, |_| {}, std::future::pending()).await;
    assert!(served.unwrap_err().message().contains(&port.to_string()));
}
