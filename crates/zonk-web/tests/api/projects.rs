//! Making, saving, renaming and deleting projects, one page editing at a time, and checkpoints.

use axum::http::{Method, StatusCode};
use serde_json::json;
use zonk_web::testing::lose_page;

use crate::bench::{bench, project};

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
    lose_page(&bench.app, &project(&id));
    assert_eq!(editor("a", false).await, "you");
    bench
        .post(&format!("/api/projects/{id}/close"), json!({ "page": "a" }))
        .await;
    assert_eq!(editor("b", false).await, "you");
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
