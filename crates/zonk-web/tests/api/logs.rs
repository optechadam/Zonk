//! Each project's saved log.

use std::time::{Duration, Instant};

use serde_json::json;
use zonk_store::EntryKind;
use zonk_web::testing::{runner, seen};

use crate::bench::{bench, wait_until};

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
        let seen = seen(&bench.app, "a", Some(&id)).unwrap();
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
    runner(&bench.app)
        .stop_project(
            &zonk_runner::RunOf::Project(id.parse().unwrap()),
            zonk_runner::StoppedBy::Stop,
            &zonk_runner::Caller::Unnamed,
        )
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

/// A request from a page that names itself in the header the editor sends.
async fn ask_as(bench: &crate::bench::Bench, page: &str, path: &str) -> crate::bench::Reply {
    let mut request = crate::bench::request(axum::http::Method::POST, path, "{}".into());
    let headers = request.headers_mut();
    headers.insert("x-zonk-page", page.parse().unwrap());
    headers.insert("cookie", bench.cookie.parse().unwrap());
    bench.send(request).await
}

#[tokio::test]
async fn the_log_names_the_page_that_started_a_run_and_the_one_that_stopped_it() {
    let bench = bench().await;
    let waits = json!({ "blocks": { "blocks": [{
        "type": "zonk_when_started", "id": "top", "next": { "block": {
            "type": "zonk_wait", "id": "wait", "inputs": { "SECONDS": {
                "shadow": { "type": "zonk_number", "id": "n", "fields": { "NUM": 600 } },
            } },
        } },
    }] } });
    let id = bench.project("Waiter", &waits.to_string()).await;
    let ran = ask_as(&bench, "tab-1", &format!("/api/projects/{id}/run")).await;
    assert_eq!(ran.code(), "ok", "{}", ran.json());
    let run = ran.json()["run"].clone();
    let stopped = ask_as(&bench, "tab-2", &format!("/api/runs/{run}/stop")).await;
    assert_eq!(stopped.code(), "ok", "{}", stopped.json());
    bench.wait_for_log(&id, EntryKind::Stopped).await;
    let text = bench
        .get(&format!("/api/projects/{id}/log?file=true"))
        .await;
    assert!(
        text.text.contains("[started by page tab-1]"),
        "{}",
        text.text
    );
    assert!(
        text.text.contains("[stopped by page tab-2]"),
        "{}",
        text.text
    );
    // Started again with no page named, and stopped with everything else.
    bench
        .post(&format!("/api/projects/{id}/run"), json!({}))
        .await;
    let all = ask_as(&bench, "tab-3", "/api/stop-everything").await;
    assert_eq!(all.code(), "ok", "{}", all.json());
    wait_until("the second run to stop", async || {
        let text = bench
            .get(&format!("/api/projects/{id}/log?file=true"))
            .await;
        text.text.contains("[stopped by page tab-3]")
    })
    .await;
    let text = bench
        .get(&format!("/api/projects/{id}/log?file=true"))
        .await;
    assert!(
        text.text
            .contains("[started by a request that named no page]"),
        "{}",
        text.text
    );
}

#[tokio::test]
async fn a_name_that_is_not_a_pages_is_refused_wherever_a_page_names_itself() {
    let bench = bench().await;
    let id = bench.project("Named", "{}").await;
    let too_long = "a".repeat(65);
    for name in ["two words", "a/b", "", too_long.as_str()] {
        let opened = bench
            .post(&format!("/api/projects/{id}/open"), json!({ "page": name }))
            .await;
        assert_eq!(opened.code(), "bad_request", "{name:?} {}", opened.json());
        let saved = bench.save(&id, name, 1, "{}").await;
        assert_eq!(saved.code(), "bad_request", "{name:?} {}", saved.json());
    }
    // In the header, a name with odd letters is refused too. No header at all is fine.
    for name in ["two words", "a/b", too_long.as_str()] {
        let ran = ask_as(&bench, name, &format!("/api/projects/{id}/run")).await;
        assert_eq!(ran.code(), "bad_request", "{name:?} {}", ran.json());
        let all = ask_as(&bench, name, "/api/stop-everything").await;
        assert_eq!(all.code(), "bad_request", "{name:?} {}", all.json());
    }
    let longest = "a".repeat(64);
    let opened = bench
        .post(
            &format!("/api/projects/{id}/open"),
            json!({ "page": longest }),
        )
        .await;
    assert_eq!(opened.code(), "ok", "{}", opened.json());
}
