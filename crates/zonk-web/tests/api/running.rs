//! ZONK! and Stop, what stops a run, tunes, mistakes, and answers typed in the console.

use serde_json::{Value as Json, json};
use zonk_store::EntryKind;
use zonk_web::testing::{runner, seen};

use crate::bench::{bench, light, wait_until};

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
    runner(&bench.app)
        .stop_project(
            &zonk_runner::RunOf::Project(id.parse().unwrap()),
            zonk_runner::StoppedBy::Stop,
            &zonk_runner::Caller::Unnamed,
        )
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
    runner(&bench.app)
        .stop_project(
            &zonk_runner::RunOf::Project(id.parse().unwrap()),
            zonk_runner::StoppedBy::Stop,
            &zonk_runner::Caller::Unnamed,
        )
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
    bench.app.app().shut_down().unwrap();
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
    let seen = || seen(&bench.app, "a", Some(&id)).unwrap()["project"].take();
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
    bench.app.app().shut_down().unwrap();
}

#[tokio::test]
async fn going_back_to_blocks_that_do_something_else_stops_the_run() {
    let bench = bench().await;
    let moved = light().replacen(r#""id":"top""#, r#""id":"top","x":50,"y":20"#, 1);
    let off = light().replace(r#""STATE":"on""#, r#""STATE":"off""#);
    let id = bench.project("Alarm", &off).await;
    let path = format!("/api/projects/{id}");
    let checkpoint = async || {
        let made = bench
            .post(&format!("{path}/checkpoints"), json!({ "name": "kept" }))
            .await;
        made.json()["number"].clone()
    };
    let turned_off = checkpoint().await;
    assert_eq!(bench.save(&id, "a", 1, &moved).await.json()["revision"], 2);
    let only_moved = checkpoint().await;
    assert_eq!(
        bench.save(&id, "a", 2, &light()).await.json()["revision"],
        3
    );
    bench
        .post(&format!("{path}/open"), json!({ "page": "a" }))
        .await;
    let run = bench.post(&format!("{path}/run"), json!({})).await.json()["run"].clone();
    let seen = || seen(&bench.app, "a", Some(&id)).unwrap()["project"].take();
    let wait_for = async |ready: &dyn Fn(&Json) -> bool| {
        bench.wait_for_seen(&id, ready).await;
    };
    wait_for(&|project| project["live"]["phase"] == "keeping_on").await;
    let go_back = async |number: &Json| {
        let back = format!("{path}/checkpoints/{number}/go-back");
        bench.post(&back, json!({ "page": "a" })).await.code()
    };
    // Blocks that were only moved still do what runs, so it goes on as the newest version.
    assert_eq!(go_back(&only_moved).await, "ok");
    let project = seen();
    assert_eq!(project["live"]["run"], run);
    assert_eq!(project["live"]["phase"], "keeping_on");
    assert_eq!(project["ran_revision"], 4);
    // The old blocks turn the light off, so the Pi no longer runs what the blocks say.
    assert_eq!(go_back(&turned_off).await, "ok");
    wait_for(&|project| project["live"]["phase"] == "stopped").await;
    let project = seen();
    assert_eq!(
        project["live"]["ended"],
        "Stopped, because the blocks changed."
    );
    assert_eq!(project["ran_revision"], 4, "the version that ran");
    assert_eq!(bench.board.told(), ["D16 on", "D16 off"]);
    bench.app.app().shut_down().unwrap();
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
    bench.app.app().shut_down().unwrap();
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
