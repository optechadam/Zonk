//! The editor in a real browser. These need Firefox and geckodriver: `just test-editor`.
#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used,
    reason = "these are test helpers, and a test that can't go on should stop"
)]

mod asking;
mod browser;
mod building;
mod console;
mod debugging;
mod functions;
mod if_grows;
mod lessons;
mod lists;
mod looks;
mod loops;
mod opening;
mod pathways;
mod popups;
mod running;
mod scripts;
mod switch;
mod tunes;
mod types;

use serde_json::{Value as Json, json};

/// A project with one stack: "when started", then these blocks.
fn started(below: &[Json]) -> Json {
    let below = below.iter().rev().fold(Json::Null, |next, block| {
        let mut block = block.clone();
        if !next.is_null() {
            block["next"] = json!({ "block": next });
        }
        block
    });
    let mut top = json!({ "type": "zonk_when_started", "id": "top", "x": 40, "y": 40 });
    if !below.is_null() {
        top["next"] = json!({ "block": below });
    }
    json!({ "blocks": { "languageVersion": 0, "blocks": [top] } })
}

fn light(id: &str, state: &str) -> Json {
    json!({
        "type": "mod:led_button:set_light", "id": id,
        "fields": { "SOCKET": "D16", "STATE": state },
    })
}

fn number(id: &str, value: f64) -> Json {
    json!({ "shadow": { "type": "zonk_number", "id": id, "fields": { "NUM": value } } })
}

fn wait(id: &str, seconds: f64) -> Json {
    let inside = number(&format!("{id}-seconds"), seconds);
    json!({ "type": "zonk_wait", "id": id, "inputs": { "SECONDS": inside } })
}
