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
