//! A request the server can't read is answered with Zonk's own error, as every other mistake is.

use axum::http::{Method, StatusCode};

use crate::bench::{Reply, bench, light};

/// Checks a refusal is Zonk's JSON error, with a short name and a message a page can show.
fn is_zonk_error(reply: &Reply, status: StatusCode, code: &str) {
    assert_eq!(reply.status, status, "{}", reply.text);
    assert_eq!(reply.code(), code, "{}", reply.text);
    let message = reply.json()["message"].as_str().map(String::from);
    assert_eq!(
        message.as_deref(),
        Some("I didn't understand this page. Refresh it."),
        "{}",
        reply.text
    );
}

#[tokio::test]
async fn a_run_number_that_is_not_a_number_is_refused_with_zonk_s_error() {
    let bench = bench().await;
    let reply = bench
        .ask(Method::POST, "/api/runs/abc/stop", String::new())
        .await;
    is_zonk_error(&reply, StatusCode::BAD_REQUEST, "bad_request");
}

#[tokio::test]
async fn a_run_number_too_big_to_be_a_run_is_refused_the_same_way() {
    let bench = bench().await;
    let too_big = format!("/api/runs/{}0/stop", u64::MAX);
    let reply = bench.ask(Method::POST, &too_big, String::new()).await;
    is_zonk_error(&reply, StatusCode::BAD_REQUEST, "bad_request");
    let negative = bench
        .ask(Method::POST, "/api/runs/-1/stop", String::new())
        .await;
    is_zonk_error(&negative, StatusCode::BAD_REQUEST, "bad_request");
}

#[tokio::test]
async fn a_checkpoint_number_that_is_not_a_number_is_refused_with_zonk_s_error() {
    let bench = bench().await;
    let id = bench.project("Lamp", &light()).await;
    let path = format!("/api/projects/{id}/checkpoints/x/go-back");
    let reply = bench.ask(Method::POST, &path, String::new()).await;
    is_zonk_error(&reply, StatusCode::BAD_REQUEST, "bad_request");
}

#[tokio::test]
async fn the_live_view_without_its_page_is_refused_with_zonk_s_error() {
    let bench = bench().await;
    let reply = bench.get("/api/live").await;
    is_zonk_error(&reply, StatusCode::BAD_REQUEST, "bad_request");
}

#[tokio::test]
async fn a_log_asked_for_in_a_way_that_is_not_yes_or_no_is_refused_with_zonk_s_error() {
    let bench = bench().await;
    let id = bench.project("Lamp", &light()).await;
    let reply = bench
        .get(&format!("/api/projects/{id}/log?file=maybe"))
        .await;
    is_zonk_error(&reply, StatusCode::BAD_REQUEST, "bad_request");
    // A good question still gets the log.
    let good = bench
        .get(&format!("/api/projects/{id}/log?file=false"))
        .await;
    assert_eq!(good.status, StatusCode::OK, "{}", good.text);
}

#[tokio::test]
async fn the_wrong_method_keeps_its_status_and_says_so_with_zonk_s_error() {
    let bench = bench().await;
    for (method, path) in [
        (Method::POST, "/api/hello"),
        (Method::GET, "/api/stop-everything"),
        (Method::PATCH, "/api/projects"),
    ] {
        let reply = bench.ask(method.clone(), path, "{}".into()).await;
        assert_eq!(
            reply.status,
            StatusCode::METHOD_NOT_ALLOWED,
            "{method} {path}"
        );
        is_zonk_error(&reply, StatusCode::METHOD_NOT_ALLOWED, "bad_request");
    }
}

#[tokio::test]
async fn an_address_that_is_not_there_is_refused_as_before() {
    let bench = bench().await;
    let reply = bench.get("/api/nothing-here").await;
    is_zonk_error(&reply, StatusCode::BAD_REQUEST, "bad_request");
}
