//! Short ways to write projects in tests.

use crate::compile::{Action, Catalog, ModuleBlock};

/// One saved block, from the insides of its `fields` and `inputs`.
pub fn block(kind: &str, id: &str, fields: &str, inputs: &str) -> String {
    format!(r#"{{"type":"{kind}","id":"{id}","fields":{{{fields}}},"inputs":{{{inputs}}}}}"#)
}

/// A slot holding a number.
pub fn number(slot: &str, number: f64) -> String {
    format!(
        r#""{slot}":{{"shadow":{{"type":"zonk_number","id":"n","fields":{{"NUM":{number}}}}}}}"#
    )
}

/// A block with others below it.
pub fn with_next(top: &str, below: &[String]) -> String {
    match below.split_first() {
        Some((next, rest)) => {
            let open = top.strip_suffix('}').unwrap();
            format!(r#"{open},"next":{{"block":{}}}}}"#, with_next(next, rest))
        }
        None => top.to_owned(),
    }
}

/// A saved project with these stacks.
pub fn project(stacks: &[String]) -> String {
    format!(r#"{{"blocks":{{"blocks":[{}]}}}}"#, stacks.join(","))
}

/// The first three modules.
pub fn catalog() -> Catalog {
    let blocks = [
        (
            "led_button",
            "LED button",
            "light",
            "set_light",
            Action::Set,
        ),
        (
            "led_button",
            "LED button",
            "light",
            "flash_morse",
            Action::FlashMorse,
        ),
        (
            "led_button",
            "LED button",
            "button",
            "is_pressed",
            Action::IsOn,
        ),
        (
            "led_button",
            "LED button",
            "button",
            "when_pressed",
            Action::TurnedOn,
        ),
        ("buzzer", "buzzer", "sound", "play_note", Action::PlayNote),
        ("buzzer", "buzzer", "sound", "start", Action::StartTone),
        ("buzzer", "buzzer", "sound", "stop", Action::StopTone),
        ("buzzer", "buzzer", "sound", "play_tune", Action::PlayTune),
        ("buzzer", "buzzer", "sound", "play_morse", Action::PlayMorse),
        (
            "ranger",
            "distance sensor",
            "echo",
            "distance",
            Action::Distance,
        ),
        (
            "ranger",
            "distance sensor",
            "echo",
            "when_closer",
            Action::CloserThan,
        ),
    ];
    blocks
        .into_iter()
        .map(|(module, name, signal, id, action)| {
            let block = ModuleBlock {
                module: module.into(),
                name: name.into(),
                signal: signal.into(),
                action,
                sockets: ["D5", "D16", "D18", "D22"].map(String::from).to_vec(),
            };
            (format!("mod:{module}:{id}"), block)
        })
        .collect()
}
