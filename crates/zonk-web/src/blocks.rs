//! The blocks the editor offers, in the form Blockly reads. Module blocks come from their files.

use serde_json::{Map, Value as Json, json};
use zonk_engine::Action;
use zonk_modules::{BlockText, Module, Modules};

/// The drawers, in order: the name in the theme, and the name people see.
const DRAWERS: [(&str, &str); 8] = [
    ("events", "Events"),
    ("control", "Control"),
    ("lights", "Lights"),
    ("sound", "Sound"),
    ("sensors", "Sensors"),
    ("motion", "Motion"),
    ("math", "Math"),
    ("variables", "Variables"),
];
const NOTES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];
const FURTHEST_CM: u32 = 350;

/// How a block fits with others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// Starts a stack.
    Event,
    /// Goes in a stack.
    Step,
    /// Goes at the end of a stack.
    Last,
    /// Gives a number or text.
    Value,
    /// Gives true or false.
    Truth,
}

/// One block: how it looks, and how it starts out in its drawer.
#[derive(Debug, Clone, PartialEq)]
struct Offer {
    definition: Json,
    drawer: &'static str,
    start: Json,
}

/// Everything the editor needs to know about blocks.
pub fn editor_blocks(modules: &Modules, sockets: &[String]) -> Json {
    let mut offers = built_in();
    for module in &modules.modules {
        offers.extend(
            module
                .blocks
                .iter()
                .map(|block| module_block(module, block, sockets)),
        );
    }
    let new_variable = json!({
        "kind": "button", "text": "New variable", "callbackkey": "zonk_new_variable",
    });
    let drawers = DRAWERS.iter().filter_map(|(drawer, name)| {
        let new = (*drawer == "variables").then_some(&new_variable);
        let blocks = offers.iter().filter(|offer| offer.drawer == *drawer);
        let blocks = blocks.map(|offer| &offer.start);
        let inside: Vec<&Json> = new.into_iter().chain(blocks).collect();
        (!inside.is_empty()).then(|| {
            json!({
                "kind": "category",
                "name": name,
                "categorystyle": format!("{drawer}_category"),
                "contents": inside,
            })
        })
    });
    let drawers: Vec<Json> = drawers.collect();
    let mut definitions: Vec<&Json> = offers.iter().map(|offer| &offer.definition).collect();
    // A block with several signs is offered once for each, and defined once.
    definitions.dedup();
    json!({
        "blocks": definitions,
        "toolbox": { "kind": "categoryToolbox", "contents": drawers },
        "modules": modules.modules.iter().map(|module| json!({
            "id": module.id,
            "name": module.name,
            "tested": module.tested,
        })).collect::<Vec<_>>(),
    })
}

fn built_in() -> Vec<Offer> {
    let mut offers = events();
    offers.extend(control());
    offers.extend(math());
    offers.extend(variables());
    offers.push(offer(
        "zonk_timer",
        "sensors",
        Shape::Value,
        "timer",
        vec![],
        "Seconds since the project started or the timer was reset.",
    ));
    offers.push(offer(
        "zonk_reset_timer",
        "sensors",
        Shape::Step,
        "reset timer",
        vec![],
        "Sets the timer back to 0.",
    ));
    offers.push(with_numbers(
        offer(
            "zonk_set_tempo",
            "sound",
            Shape::Step,
            "set tempo to %1 beats per minute",
            vec![value("TEMPO")],
            "How fast tunes play. It doesn't change \"play note\".",
        ),
        &[("TEMPO", 120.0)],
    ));
    offers.push(with_numbers(
        offer(
            "zonk_set_morse_dot",
            "sound",
            Shape::Step,
            "set Morse dot to %1 seconds",
            vec![value("SECONDS")],
            "How long a Morse code dot lasts. A dash is three times as long.",
        ),
        &[("SECONDS", 0.15)],
    ));
    // These are only used inside other blocks, so they have no drawer.
    for (kind, message, field) in [
        (
            "zonk_number",
            "%1",
            json!({ "type": "field_number", "name": "NUM", "value": 0 }),
        ),
        (
            "zonk_text",
            "%1",
            json!({ "type": "field_input", "name": "TEXT", "text": "" }),
        ),
    ] {
        let mut made = offer(kind, "", Shape::Value, message, vec![field], "");
        set(&mut made.definition, "style", "math_blocks".into());
        offers.push(made);
    }
    offers
}

fn events() -> Vec<Offer> {
    vec![
        offer(
            "zonk_when_started",
            "events",
            Shape::Event,
            "when started",
            vec![],
            "Runs the blocks below when you press ZONK!, or when the Pi turns on.",
        ),
        offer(
            "zonk_when_received",
            "events",
            Shape::Event,
            "when I receive %1",
            vec![message()],
            "Runs the blocks below when another stack broadcasts this message.",
        ),
        offer(
            "zonk_broadcast",
            "events",
            Shape::Step,
            "broadcast %1",
            vec![message()],
            "Starts every \"when I receive\" stack with this message.",
        ),
        offer(
            "zonk_broadcast_wait",
            "events",
            Shape::Step,
            "broadcast %1 and wait",
            vec![message()],
            "Starts every stack with this message, and waits until they are done.",
        ),
    ]
}

fn control() -> Vec<Offer> {
    let step = |kind, words, slots, tip| offer(kind, "control", Shape::Step, words, slots, tip);
    vec![
        with_numbers(
            step(
                "zonk_wait",
                "wait %1 seconds",
                vec![value("SECONDS")],
                "Waits before going on. Other stacks keep going.",
            ),
            &[("SECONDS", 1.0)],
        ),
        with_numbers(
            step(
                "zonk_repeat",
                "repeat %1 %2 %3",
                vec![value("TIMES"), new_line(), inside("DO")],
                "Runs the blocks inside this many times.",
            ),
            &[("TIMES", 10.0)],
        ),
        offer(
            "zonk_forever",
            "control",
            Shape::Last,
            "forever %1 %2",
            vec![new_line(), inside("DO")],
            "Runs the blocks inside again and again until the project stops.",
        ),
        step(
            "zonk_if",
            "if %1 then %2 %3",
            vec![truth("CONDITION"), new_line(), inside("DO")],
            "Runs the blocks inside only if this is true.",
        ),
        step(
            "zonk_if_else",
            "if %1 then %2 %3 else %4 %5",
            vec![
                truth("CONDITION"),
                new_line(),
                inside("DO"),
                new_line(),
                inside("ELSE"),
            ],
            "Runs the first blocks if this is true, and the others if it isn't.",
        ),
        step(
            "zonk_wait_until",
            "wait until %1",
            vec![truth("CONDITION")],
            "Waits until this is true.",
        ),
        step(
            "zonk_repeat_until",
            "repeat until %1 %2 %3",
            vec![truth("CONDITION"), new_line(), inside("DO")],
            "Runs the blocks inside again and again until this is true.",
        ),
        step(
            "zonk_stop",
            "stop %1",
            vec![choices(
                "WHAT",
                &[
                    ("this stack", "this"),
                    ("other stacks", "others"),
                    ("everything", "all"),
                ],
            )],
            "Stops this stack, the other stacks, or the whole project.",
        ),
    ]
}

fn math() -> Vec<Offer> {
    let two = |kind, shape, words, middle: Option<Json>, tip| {
        let mut slots = vec![value("A")];
        slots.extend(middle);
        slots.push(value("B"));
        offer(kind, "math", shape, words, slots, tip)
    };
    let pair = [("A", 0.0), ("B", 0.0)];
    let both = |kind, words, tip| {
        let slots = vec![truth("A"), truth("B")];
        offer(kind, "math", Shape::Truth, words, slots, tip)
    };
    let mut offers = Vec::new();
    let sums = choices(
        "OP",
        &[
            ("+", "plus"),
            ("−", "minus"),
            ("×", "times"),
            ("÷", "divide"),
        ],
    );
    let sum = two(
        "zonk_math",
        Shape::Value,
        "%1 %2 %3",
        Some(sums),
        "Does a sum. Pick the sign from the list.",
    );
    offers.extend(one_for_each(
        &with_numbers(sum, &pair),
        &["plus", "minus", "times", "divide"],
    ));
    offers.push(with_numbers(
        two(
            "zonk_remainder",
            Shape::Value,
            "remainder of %1 ÷ %2",
            None,
            "What is left over after dividing. 7 ÷ 3 leaves 1.",
        ),
        &pair,
    ));
    offers.push(with_numbers(
        offer(
            "zonk_round",
            "math",
            Shape::Value,
            "round %1",
            vec![value("NUMBER")],
            "The nearest whole number.",
        ),
        &[("NUMBER", 0.0)],
    ));
    offers.push(with_numbers(
        offer(
            "zonk_random",
            "math",
            Shape::Value,
            "random number from %1 to %2",
            vec![value("FROM"), value("TO")],
            "A surprise number. Both ends are included.",
        ),
        &[("FROM", 1.0), ("TO", 10.0)],
    ));
    let signs = choices("OP", &[("<", "less"), ("=", "equal"), (">", "more")]);
    let compare = two(
        "zonk_compare",
        Shape::Truth,
        "%1 %2 %3",
        Some(signs),
        "True if this is so. Pick the sign from the list.",
    );
    offers.extend(one_for_each(
        &with_numbers(compare, &pair),
        &["less", "equal", "more"],
    ));
    offers.push(both(
        "zonk_and",
        "%1 and %2",
        "True if both of these are true.",
    ));
    offers.push(both(
        "zonk_or",
        "%1 or %2",
        "True if at least one of these is true.",
    ));
    offers.push(offer(
        "zonk_not",
        "math",
        Shape::Truth,
        "not %1",
        vec![truth("A")],
        "True if this is false.",
    ));
    offers
}

/// Blockly looks for these names when it renames or deletes a variable.
fn variables() -> Vec<Offer> {
    let variable = || {
        // Messages are kept as variables too, so this list names the type it wants.
        json!({
            "type": "field_variable", "name": "VAR", "variable": "score",
            "variableTypes": [""], "defaultType": "",
        })
    };
    vec![
        offer(
            "variables_get",
            "variables",
            Shape::Value,
            "%1",
            vec![variable()],
            "The number or words in this variable.",
        ),
        with_numbers(
            offer(
                "variables_set",
                "variables",
                Shape::Step,
                "set %1 to %2",
                vec![variable(), value("VALUE")],
                "Puts something in this variable.",
            ),
            &[("VALUE", 0.0)],
        ),
        with_numbers(
            offer(
                "math_change",
                "variables",
                Shape::Step,
                "change %1 by %2",
                vec![variable(), value("DELTA")],
                "Adds to this variable. Use a minus number to take away.",
            ),
            &[("DELTA", 1.0)],
        ),
        with_shadow(
            offer(
                "zonk_log",
                "variables",
                Shape::Step,
                "write %1 in the log",
                vec![value("TEXT")],
                "Writes this in your project's log.",
            ),
            "TEXT",
            &json!({ "type": "zonk_text", "fields": { "TEXT": "hello" } }),
        ),
    ]
}

/// A module's block, from the words in its file.
fn module_block(module: &Module, block: &BlockText, sockets: &[String]) -> Offer {
    let shape = match block.action {
        Action::TurnedOn | Action::CloserThan => Shape::Event,
        Action::IsOn => Shape::Truth,
        Action::Distance => Shape::Value,
        Action::Set
        | Action::FlashMorse
        | Action::PlayNote
        | Action::StartTone
        | Action::StopTone
        | Action::PlayTune
        | Action::PlayMorse => Shape::Step,
    };
    let mut words = String::new();
    let mut slots = Vec::new();
    let mut numbers = Vec::new();
    let mut fields = Map::new();
    for (place, part) in block.text.split('{').enumerate() {
        let Some((slot, after)) = part.split_once('}').filter(|_| place > 0) else {
            words.push_str(&escape(part));
            continue;
        };
        slots.push(match slot {
            "socket" => {
                fields.insert("SOCKET".into(), json!(module.default_socket));
                socket(sockets)
            }
            "on_off" => choices("STATE", &[("on", "on"), ("off", "off")]),
            "unit" => choices("UNIT", &[("cm", "cm"), ("inches", "in")]),
            "note" => {
                fields.insert("NOTE".into(), json!("C4"));
                notes()
            }
            "tune" => json!({ "type": "field_zonk_tune", "name": "TUNE" }),
            "code" => json!({ "type": "field_zonk_morse", "name": "CODE", "text": "... --- ..." }),
            "limit" => json!({
                "type": "field_number", "name": "LIMIT",
                "value": 20, "min": 0, "max": FURTHEST_CM,
            }),
            "seconds" => {
                numbers.push(("SECONDS", 0.25));
                value("SECONDS")
            }
            "hz" => {
                numbers.push(("HZ", 440.0));
                value("HZ")
            }
            // Module files with any other slot are refused when they are read.
            _ => continue,
        });
        words.push_str(&format!("%{}", slots.len()));
        words.push_str(&escape(after));
    }
    let drawer = DRAWERS.iter().find(|(drawer, _)| *drawer == block.category);
    let drawer = drawer.map_or("", |(drawer, _)| *drawer);
    let tip = format!("For the {}.", module.name);
    let mut made = offer(&block.kind, drawer, shape, &words, slots, &tip);
    set(&mut made.start, "fields", Json::Object(fields));
    with_numbers(made, &numbers)
}

/// A percent sign has a meaning to Blockly, so a real one is written twice.
fn escape(words: &str) -> String {
    words.replace('%', "%%")
}

fn offer(
    kind: &str,
    drawer: &'static str,
    shape: Shape,
    words: &str,
    slots: Vec<Json>,
    tip: &str,
) -> Offer {
    let mut definition = json!({
        "type": kind,
        "message0": words,
        "args0": slots,
        "tooltip": tip,
        "inputsInline": true,
        "style": if shape == Shape::Event { "hat_blocks".into() } else { format!("{drawer}_blocks") },
    });
    let ends: &[(&str, Json)] = match shape {
        Shape::Event => &[("nextStatement", Json::Null)],
        Shape::Step => &[
            ("previousStatement", Json::Null),
            ("nextStatement", Json::Null),
        ],
        Shape::Last => &[("previousStatement", Json::Null)],
        Shape::Value => &[("output", json!("Value"))],
        Shape::Truth => &[("output", json!("Boolean"))],
    };
    for (end, joins) in ends {
        set(&mut definition, end, joins.clone());
    }
    Offer {
        definition,
        drawer,
        start: json!({ "kind": "block", "type": kind }),
    }
}

fn set(json: &mut Json, key: &str, value: Json) {
    if let Some(object) = json.as_object_mut() {
        object.insert(key.to_owned(), value);
    }
}

/// Fills slots with numbers that can be typed over.
fn with_numbers(offer: Offer, numbers: &[(&str, f64)]) -> Offer {
    numbers.iter().fold(offer, |offer, (slot, number)| {
        let shadow = json!({ "type": "zonk_number", "fields": { "NUM": number } });
        with_shadow(offer, slot, &shadow)
    })
}

fn with_shadow(mut offer: Offer, slot: &str, shadow: &Json) -> Offer {
    if let Some(start) = offer.start.as_object_mut() {
        let inputs = start
            .entry("inputs")
            .or_insert_with(|| Json::Object(Map::new()));
        set(inputs, slot, json!({ "shadow": shadow }));
    }
    offer
}

/// The same block once for each sign, so each sign can be seen in the drawer.
fn one_for_each(offer: &Offer, signs: &[&str]) -> Vec<Offer> {
    let copies = signs.iter().map(|sign| {
        let mut copy = offer.clone();
        set(&mut copy.start, "fields", json!({ "OP": sign }));
        copy
    });
    copies.collect()
}

fn value(name: &str) -> Json {
    json!({ "type": "input_value", "name": name })
}

fn truth(name: &str) -> Json {
    json!({ "type": "input_value", "name": name, "check": "Boolean" })
}

fn inside(name: &str) -> Json {
    json!({ "type": "input_statement", "name": name })
}

fn new_line() -> Json {
    json!({ "type": "input_end_row" })
}

fn message() -> Json {
    json!({ "type": "field_zonk_message", "name": "MESSAGE" })
}

fn choices(name: &str, options: &[(&str, &str)]) -> Json {
    json!({ "type": "field_dropdown", "name": name, "options": options })
}

fn socket(sockets: &[String]) -> Json {
    let options: Vec<[&String; 2]> = sockets.iter().map(|socket| [socket, socket]).collect();
    json!({ "type": "field_zonk_socket", "name": "SOCKET", "options": options })
}

/// Every note from C3 to C7.
fn notes() -> Json {
    let named = (3..=6).flat_map(|octave| NOTES.map(|note| format!("{note}{octave}")));
    let options: Vec<[String; 2]> = named
        .chain(std::iter::once("C7".to_owned()))
        .map(|note| [note.replace('#', "♯"), note])
        .collect();
    json!({ "type": "field_dropdown", "name": "NOTE", "options": options })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use zonk_engine::Program;

    use super::*;

    fn sockets() -> Vec<String> {
        ["D5", "D16", "D22"].map(String::from).to_vec()
    }

    fn everything() -> (Modules, Json) {
        let modules = Modules::read(&[], &sockets());
        let blocks = editor_blocks(&modules, &sockets());
        (modules, blocks)
    }

    fn array<'a>(json: &'a Json, key: &str) -> &'a Vec<Json> {
        json[key].as_array().unwrap()
    }

    /// Each block as it would be saved right after it is dragged out of its drawer.
    fn dragged_out(blocks: &Json) -> Vec<(Json, &Json)> {
        let drawers = array(&blocks["toolbox"], "contents").iter();
        drawers
            .flat_map(|drawer| array(drawer, "contents"))
            .filter(|start| start["kind"] == "block")
            .enumerate()
            .map(|(number, start)| {
                let mut definitions = array(blocks, "blocks").iter();
                let definition = definitions.find(|found| found["type"] == start["type"]);
                let definition = definition.unwrap();
                let mut saved = start.clone();
                saved["id"] = json!(format!("b{number}"));
                for field in array(definition, "args0") {
                    let name = field["name"].as_str().unwrap_or_default();
                    let first = match field["type"].as_str().unwrap() {
                        "field_dropdown" | "field_zonk_socket" => field["options"][0][1].clone(),
                        "field_number" => field["value"].clone(),
                        "field_zonk_morse" => field["text"].clone(),
                        "field_zonk_tune" => json!("tune"),
                        "field_variable" | "field_zonk_message" => json!({ "id": "v" }),
                        _ => continue,
                    };
                    if saved["fields"][name].is_null() {
                        saved["fields"][name] = first;
                    }
                }
                let inputs = saved.get_mut("inputs").and_then(Json::as_object_mut);
                let inputs = inputs.into_iter().flatten();
                for (_, input) in inputs {
                    input["shadow"]["id"] = json!("shadow");
                }
                (saved, definition)
            })
            .collect()
    }

    #[test]
    fn the_engine_can_run_every_block_just_as_it_comes_out_of_its_drawer() {
        let (modules, blocks) = everything();
        let catalog = modules.catalog(&sockets());
        let all = dragged_out(&blocks);
        assert!(all.len() > 40, "only {}", all.len());
        for (block, definition) in all {
            let mut tops = vec![json!({ "type": "zonk_when_started", "id": "start" })];
            if definition.get("output").is_some() {
                let log = json!({
                    "type": "zonk_log", "id": "log", "inputs": { "TEXT": { "block": block } }
                });
                tops[0]["next"] = json!({ "block": log });
            } else if definition.get("previousStatement").is_some() {
                tops[0]["next"] = json!({ "block": block });
            } else {
                tops.push(block.clone());
            }
            let project = json!({
                "blocks": { "blocks": tops },
                "zonk_tunes": [{ "id": "tune", "name": "tune", "notes": "C4:1" }],
            });
            let read = Program::read(&project.to_string(), &catalog);
            assert!(read.is_ok(), "{block}: {read:?}");
        }
    }

    #[test]
    fn every_block_has_its_own_definition_and_explains_itself() {
        let (_, blocks) = everything();
        let mut kinds = BTreeSet::new();
        for definition in array(&blocks, "blocks") {
            let kind = definition["type"].as_str().unwrap();
            assert!(kinds.insert(kind), "{kind} is there twice");
            let inner = ["zonk_number", "zonk_text"].contains(&kind);
            let tip = definition["tooltip"].as_str().unwrap();
            assert_eq!(tip.is_empty(), inner, "{kind}");
            let words = definition["message0"].as_str().unwrap();
            let slots = array(definition, "args0").len();
            for slot in 1..=slots {
                assert!(words.contains(&format!("%{slot}")), "{kind}: {words}");
            }
        }
    }

    #[test]
    fn drawers_without_blocks_are_left_out() {
        let (_, blocks) = everything();
        let drawers = array(&blocks["toolbox"], "contents").iter();
        let names: Vec<&str> = drawers
            .map(|drawer| drawer["name"].as_str().unwrap())
            .collect();
        let expected = [
            "Events",
            "Control",
            "Lights",
            "Sound",
            "Sensors",
            "Math",
            "Variables",
        ];
        assert_eq!(names, expected);
    }

    #[test]
    fn a_module_block_starts_on_its_own_socket_and_keeps_its_words() {
        let (_, blocks) = everything();
        let all = dragged_out(&blocks);
        let find = |kind: &str| all.iter().find(|(block, _)| block["type"] == kind).unwrap();
        let (note, definition) = find("mod:buzzer:play_note");
        assert_eq!(definition["message0"], "play note %1 for %2 seconds on %3");
        assert_eq!(note["fields"]["SOCKET"], "D5");
        assert_eq!(note["fields"]["NOTE"], "C4");
        assert_eq!(find("mod:distance:distance").0["fields"]["SOCKET"], "D22");
        let extra = r#"schema = 1
            id = "lamp"
            name = "lamp"
            sockets = "digital"
            default_socket = "D5"
            works_at = ["3.3V"]
            [signals]
            light = { type = "digital_out", pin = 1 }
            [[blocks]]
            id = "set"
            category = "motion"
            text = "100% lamp {socket} {on_off}"
            use = "light.set""#;
        let modules = Modules::read(&[("lamp.toml".into(), extra.into())], &sockets());
        let blocks = editor_blocks(&modules, &sockets());
        let lamp = array(&blocks, "blocks").iter().rev();
        let lamp = lamp
            .into_iter()
            .find(|found| found["type"] == "mod:lamp:set");
        assert_eq!(lamp.unwrap()["message0"], "100%% lamp %1 %2");
        assert_eq!(array(&blocks["toolbox"], "contents")[5]["name"], "Motion");
    }
}
