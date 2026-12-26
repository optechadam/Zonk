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

/// A project that switches the light this many times, on then off, one block after another. Its
/// blocks are called `light0`, `light1` and so on.
fn lights(count: usize) -> String {
    let mut next = Json::Null;
    for at in (0..count).rev() {
        let mut block = json!({
            "type": "mod:led_button:set_light", "id": format!("light{at}"),
            "fields": { "SOCKET": "D16", "STATE": if at % 2 == 0 { "on" } else { "off" } },
        });
        if !next.is_null() {
            block["next"] = json!({ "block": next });
        }
        next = block;
    }
    json!({ "blocks": { "blocks": [{
        "type": "zonk_when_started", "id": "top", "next": { "block": next },
    }] } })
    .to_string()
}

#[tokio::test]
async fn zonk_in_slow_motion_waits_before_each_block_and_can_change_while_it_runs() {
    /// The most seconds slow motion waits before a block.
    const SLOWEST: f64 = 2.0;
    /// Enough blocks that a busy computer, which may take seconds to look, still finds the
    /// stack partway down them.
    const BLOCKS: usize = 30;
    let bench = bench().await;
    let id = bench.project("Alarm", &lights(BLOCKS)).await;
    let path = format!("/api/projects/{id}/run");
    for wrong in [
        json!({ "slow": -1 }),
        json!({ "slow": 1e30 }),
        json!({ "slow": "fast" }),
    ] {
        let reply = bench.post(&path, wrong.clone()).await;
        assert_eq!(reply.code(), "bad_request", "{wrong}");
    }
    let ran = bench.post(&path, json!({ "slow": SLOWEST })).await;
    assert_eq!(ran.code(), "ok");
    let run = ran.json()["run"].clone();
    let live = || seen(&bench.app, "a", Some(&id)).unwrap()["project"].take();
    // The board is read first: if the stack still waits before a block after that, the board
    // was read before that block could switch the light, however busy the computer is.
    let (told, inside, waits_before) = wait_for(async || {
        let told = bench.board.told();
        let inside = live()["live"]["inside"].take();
        // Slow motion is shown a moment before the stack that waits in it is.
        let block = inside["stacks"][0]["block"].as_str()?;
        let waits_before: usize = block.strip_prefix("light")?.parse().ok()?;
        Some((told, inside, waits_before))
    })
    .await
    .unwrap_or_else(|| panic!("never waiting before a block: {}", live()));
    assert_eq!(inside["slow"], SLOWEST);
    assert!(
        told.len() <= waits_before,
        "the light was switched {} times before block {waits_before} ran",
        told.len()
    );
    assert!(waits_before < BLOCKS);
    let slow = format!("/api/runs/{run}/slow");
    assert_eq!(
        bench.post(&slow, json!({ "seconds": -2 })).await.code(),
        "bad_request"
    );
    assert_eq!(
        bench.post(&slow, json!({ "speed": 1 })).await.code(),
        "bad_request"
    );
    // Slow motion would take a minute for all the blocks. At full speed the rest are done long
    // before that.
    assert_eq!(
        bench.post(&slow, json!({ "seconds": null })).await.code(),
        "ok"
    );
    wait_until("every block", async || bench.board.told().len() >= BLOCKS).await;
    // Each block switched the light in turn. When the project ends, Zonk turns the light off once
    // more, which may be there by now.
    let told = bench.board.told();
    for (at, said) in told.iter().take(BLOCKS).enumerate() {
        let wanted = if at % 2 == 0 { "D16 on" } else { "D16 off" };
        assert_eq!(said, wanted, "block {at}");
    }
    bench.app.app().shut_down().unwrap();
}
