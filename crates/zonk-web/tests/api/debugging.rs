//! Pause, the steps, Continue and Stop, breakpoints, and slow motion.

use serde_json::{Value as Json, json};
use zonk_web::testing::seen;

use crate::bench::{bench, light, wait_for, wait_until};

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
async fn a_project_can_be_stepped_through() {
    let bench = bench().await;
    let id = bench.project("Alarm", &light()).await;
    let path = format!("/api/projects/{id}/run");
    let wrong = bench.post(&path, json!({ "steps": true })).await;
    assert_eq!(wrong.code(), "bad_request");
    let ran = bench.post(&path, json!({ "step": true })).await;
    let run = ran.json()["run"].clone();
    let live = || seen(&bench.app, "a", Some(&id)).unwrap()["project"].take();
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
    bench.app.app().shut_down().unwrap();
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
    bench.app.app().shut_down().unwrap();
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
    let live = || seen(&bench.app, "a", Some(&id)).unwrap()["project"].take();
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
    bench.app.app().shut_down().unwrap();
}
