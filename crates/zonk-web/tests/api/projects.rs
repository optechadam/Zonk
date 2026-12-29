//! Making, saving, renaming and deleting projects, one page editing at a time, and checkpoints.

use axum::http::{Method, StatusCode};
use serde_json::json;
use zonk_errors::MOST_PROJECT_BYTES;
use zonk_web::testing::lose_page;

use crate::bench::{Reply, bench, project};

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
    let on = json!({ "page": "a", "on": true });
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

/// Blocks this many bytes long, filled out by a string in them.
fn blocks_of(bytes: usize) -> String {
    let (start, end) = (r#"{"pad":""#, r#""}"#);
    format!(
        "{start}{}{end}",
        "x".repeat(bytes - start.len() - end.len())
    )
}

#[tokio::test]
async fn a_project_as_big_as_the_limit_fits_in_one_save_and_one_byte_more_is_too_big() {
    let bench = bench().await;
    let id = bench.project("Alarm", "{}").await;
    let path = format!("/api/projects/{id}");
    let opened = bench
        .post(&format!("{path}/open"), json!({ "page": "a" }))
        .await;
    assert_eq!(opened.code(), "ok");
    let fits = bench
        .save(&id, "a", 1, &blocks_of(MOST_PROJECT_BYTES))
        .await;
    assert_eq!(fits.code(), "ok");
    assert_eq!(fits.json()["revision"], 2);
    let over = bench
        .save(&id, "a", 2, &blocks_of(MOST_PROJECT_BYTES + 1))
        .await;
    assert_eq!(over.code(), "project_too_big");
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
async fn the_switch_is_refused_just_like_a_rename_without_a_page_or_from_a_page_only_looking() {
    let bench = bench().await;
    let id = bench.project("Alarm", "{}").await;
    let name = format!("/api/projects/{id}/name");
    let switch = format!("/api/projects/{id}/start-with-pi");
    let same = |rename: &Reply, switched: &Reply| {
        let said = |reply: &Reply| (reply.status, reply.code(), reply.json()["message"].clone());
        assert_eq!(said(switched), said(rename), "{}", switched.text);
    };
    let rename = bench.post(&name, json!({ "name": "B" })).await;
    let switched = bench.post(&switch, json!({ "on": true })).await;
    assert_eq!(rename.code(), "bad_request");
    same(&rename, &switched);

    let open = format!("/api/projects/{id}/open");
    bench.post(&open, json!({ "page": "a" })).await;
    let rename = bench.post(&name, json!({ "page": "b", "name": "B" })).await;
    let switched = bench
        .post(&switch, json!({ "page": "b", "on": true }))
        .await;
    assert_eq!(rename.code(), "open_elsewhere");
    same(&rename, &switched);
    let list = bench.get("/api/projects").await.json();
    assert_eq!(list[0]["start_with_pi"], false);
    // The page that edits may.
    let switched = bench
        .post(&switch, json!({ "page": "a", "on": true }))
        .await;
    assert_eq!(switched.code(), "ok");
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
                .post(
                    &format!("{project}/start-with-pi"),
                    json!({ "page": "a", "on": true }),
                )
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

#[tokio::test]
async fn a_project_is_duplicated_whoever_has_it_open() {
    let bench = bench().await;
    let blocks = r#"{"blocks": [1], "zonk_functions": []}"#;
    let id = bench.project("Alarm", blocks).await;
    let path = format!("/api/projects/{id}");
    // Another page is changing it. A copy changes nothing of it, so anyone can ask for one.
    bench
        .post(&format!("{path}/open"), json!({ "page": "a" }))
        .await;
    let copy = bench
        .post(
            &format!("{path}/duplicate"),
            json!({ "name": "Alarm copy" }),
        )
        .await;
    assert_eq!(copy.code(), "ok");
    let copy = copy.json();
    assert_eq!(copy["name"], "Alarm copy");
    assert_eq!(copy["start_with_pi"], false);
    let copy_id = copy["id"].as_str().unwrap();
    assert_ne!(copy_id, id);
    let opened = bench
        .post(
            &format!("/api/projects/{copy_id}/open"),
            json!({ "page": "b" }),
        )
        .await;
    assert!(
        opened
            .text
            .contains(r#""workspace":{"blocks": [1], "zonk_functions": []}"#)
    );
    assert_eq!(opened.json()["editor"], "you");
    // A taken name gets a number, as a new project's does.
    let again = bench
        .post(
            &format!("{path}/duplicate"),
            json!({ "name": "alarm copy" }),
        )
        .await;
    assert_eq!(again.json()["name"], "alarm copy 2");
    let empty = bench
        .post(&format!("{path}/duplicate"), json!({ "name": " " }))
        .await;
    assert_eq!(empty.code(), "bad_name");
    let missing = bench
        .post(
            &format!("/api/projects/{}/duplicate", "0".repeat(32)),
            json!({ "name": "Copy" }),
        )
        .await;
    assert_eq!(missing.code(), "project_missing");
    let listed = bench.get("/api/projects").await.json();
    assert_eq!(listed.as_array().unwrap().len(), 3);
}

#[tokio::test]
async fn deleted_projects_are_removed_for_good_one_or_all() {
    let mut bench = bench().await;
    let mut ids = Vec::new();
    for name in ["Door", "Bell", "Fan", "Kept"] {
        ids.push(bench.project(name, "{}").await);
    }
    let page = || json!({ "page": "a" }).to_string();
    for id in &ids[..3] {
        let path = format!("/api/projects/{id}");
        assert_eq!(bench.ask(Method::DELETE, &path, page()).await.code(), "ok");
    }
    let names = |list: serde_json::Value| -> Vec<String> {
        let list = list.as_array().unwrap().iter();
        list.map(|found| found["name"].as_str().unwrap().to_owned())
            .collect()
    };
    // One is removed for good, and the answer is empty.
    let one = format!("/api/trash/{}", ids[1]);
    let removed = bench.ask(Method::DELETE, &one, String::new()).await;
    assert_eq!(
        (removed.status, removed.json()),
        (StatusCode::OK, json!({}))
    );
    assert_eq!(names(bench.get("/api/trash").await.json()), ["Fan", "Door"]);
    // It can't come back, and removing it again is a missing project, as is a project that
    // isn't in the trash, which stays where it is.
    let back = bench
        .post(&format!("/api/trash/{}/restore", ids[1]), json!({}))
        .await;
    assert_eq!(
        (back.status, back.code().as_str()),
        (StatusCode::NOT_FOUND, "project_missing")
    );
    for not_there in [&one, &format!("/api/trash/{}", ids[3]), "/api/trash/x"] {
        let reply = bench.ask(Method::DELETE, not_there, String::new()).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{not_there}");
    }
    assert_eq!(names(bench.get("/api/projects").await.json()), ["Kept"]);
    // Without the class code, nothing is removed.
    let cookie = std::mem::replace(&mut bench.cookie, "zonk=12".into());
    for path in ["/api/trash", &format!("/api/trash/{}", ids[0])] {
        let refused = bench.ask(Method::DELETE, path, String::new()).await;
        assert_eq!(refused.code(), "not_logged_in", "{path}");
    }
    bench.cookie = cookie;
    assert_eq!(names(bench.get("/api/trash").await.json()), ["Fan", "Door"]);
    // The rest are removed at once, and an empty trash can be emptied again.
    for _ in 0..2 {
        let emptied = bench.ask(Method::DELETE, "/api/trash", String::new()).await;
        assert_eq!(
            (emptied.status, emptied.json()),
            (StatusCode::OK, json!({}))
        );
        assert_eq!(bench.get("/api/trash").await.json(), json!([]));
    }
    assert_eq!(names(bench.get("/api/projects").await.json()), ["Kept"]);
}

#[tokio::test]
async fn a_project_is_given_as_a_file_named_after_it() {
    let mut bench = bench().await;
    let blocks = r#"{"blocks":{"blocks":[{"type":"zonk_when_started","id":"top"}]}}"#;
    let id = bench.project("Door: bell", blocks).await;
    let file = bench.get(&format!("/api/projects/{id}/file")).await;
    assert_eq!(file.status, StatusCode::OK);
    assert_eq!(file.headers["content-type"], "application/json");
    assert_eq!(
        file.headers["content-disposition"],
        "attachment; filename=\"Door_ bell.json\""
    );
    // The blocks are exactly as they were saved.
    assert_eq!(
        file.text,
        format!("{{\"name\":\"Door: bell\",\"workspace\":{blocks}}}\n")
    );
    // A project that isn't there, an ID that isn't one, and no class code.
    let nowhere = format!("/api/projects/{}/file", "0".repeat(32));
    for missing in [nowhere.as_str(), "/api/projects/x/file"] {
        let reply = bench.get(missing).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{missing}");
        assert_eq!(reply.code(), "project_missing", "{missing}");
    }
    bench.cookie = "zonk=12".into();
    let refused = bench.get(&format!("/api/projects/{id}/file")).await;
    assert_eq!(refused.code(), "not_logged_in");
}
