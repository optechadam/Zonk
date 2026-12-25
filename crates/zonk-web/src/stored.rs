//! Stored copies of every built-in block and every built-in module block: how the editor
//! defines it, and for a module's block, what it does when it runs. Changing how blocks and
//! parts are described inside Zonk must leave both alone, because saved projects depend on the
//! first and students on the second.
//!
//! To change a copy on purpose, run `just store` and check the difference with `git diff`
//! before committing it.

use std::{fmt::Write as _, path::PathBuf, time::Duration};

use serde_json::{Map, Value as Json, json};
use zonk_board::{Air, Board, MemoryBoard};
use zonk_engine::{Next, Program, Report, Run};
use zonk_modules::Modules;
use zonk_runner::Connected;

use crate::blocks::editor_blocks;

/// When the sensors change from their first readings to their second, so event blocks fire.
const CHANGE: Duration = Duration::from_millis(1_000);
/// How long each block runs.
const LONGEST: Duration = Duration::from_millis(3_000);
const TICK: Duration = Duration::from_millis(10);
/// The tune a "play tune" block plays.
const TUNE: &str = "C4:1 R:0.5 E4:0.5";

/// Where a copy is kept.
fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("stored")
        .join(name)
}

/// Checks `now` against the stored copy, or stores it if `ZONK_STORE` is set.
fn check(name: &str, now: &str) {
    let path = path(name);
    if std::env::var_os("ZONK_STORE").is_some() {
        std::fs::write(&path, now).unwrap();
        return;
    }
    let stored = std::fs::read_to_string(&path).unwrap_or_default();
    if let Some(why) = difference(&path.display().to_string(), &stored, now) {
        panic!("{why}");
    }
}

/// Where `now` first differs from the stored copy, and how to store it again if that's meant.
fn difference(name: &str, stored: &str, now: &str) -> Option<String> {
    if stored == now {
        return None;
    }
    let first = stored
        .lines()
        .zip(now.lines())
        .position(|(was, is)| was != is)
        .unwrap_or_else(|| stored.lines().count().min(now.lines().count()));
    let line = |text: &str| text.lines().nth(first).unwrap_or("(nothing)").to_owned();
    Some(format!(
        "{name} changed, first at line {}:\n  stored: {}\n  now:    {}\n\
         If the change is meant, run `just store` and check `git diff`.",
        first + 1,
        line(stored),
        line(now),
    ))
}

fn built_in() -> (MemoryBoard, Modules, Json) {
    let board = MemoryBoard::new();
    let sockets = board.sockets();
    let modules = Modules::read(&[], &sockets);
    assert!(modules.problems().is_empty(), "{:?}", modules.problems());
    let blocks = editor_blocks(&modules, &sockets);
    (board, modules, blocks)
}

fn is_module_block(block: &Json) -> bool {
    block["type"]
        .as_str()
        .is_some_and(|kind| kind.starts_with("mod:"))
}

/// Each module block's definition, and the block the drawer starts it as.
fn module_blocks(blocks: &Json) -> (Vec<Json>, Vec<Json>) {
    let definitions = blocks["blocks"].as_array().unwrap();
    let definitions: Vec<Json> = definitions
        .iter()
        .filter(|block| is_module_block(block))
        .cloned()
        .collect();
    let drawers = blocks["toolbox"]["contents"].as_array().unwrap();
    let starts = drawers
        .iter()
        .flat_map(|drawer| drawer["contents"].as_array().unwrap())
        .filter(|start| is_module_block(start))
        .cloned()
        .collect();
    (definitions, starts)
}

#[test]
fn every_module_block_is_defined_as_the_stored_copy_says() {
    let (_, modules, blocks) = built_in();
    let (definitions, starts) = module_blocks(&blocks);
    let count: usize = modules
        .modules()
        .iter()
        .map(|module| module.blocks().len())
        .sum();
    assert_eq!(definitions.len(), count, "each module block is defined");
    assert_eq!(starts.len(), count, "each module block is in a drawer");
    let copy = json!({ "definitions": definitions, "starts": starts });
    let mut text = serde_json::to_string_pretty(&copy).unwrap();
    text.push('\n');
    check("module_blocks.json", &text);
}

/// Each built-in block's definition, and what each drawer holds that isn't a module's block:
/// its buttons, its headings and each built-in block as it starts, in order.
fn built_in_blocks(blocks: &Json) -> (Vec<Json>, Vec<Json>) {
    let definitions = blocks["blocks"].as_array().unwrap();
    let definitions: Vec<Json> = definitions
        .iter()
        .filter(|block| !is_module_block(block))
        .cloned()
        .collect();
    let drawers = blocks["toolbox"]["contents"].as_array().unwrap();
    let drawers = drawers.iter().map(|drawer| {
        let inside = drawer["contents"].as_array().unwrap().iter();
        let inside: Vec<&Json> = inside.filter(|start| !is_module_block(start)).collect();
        json!({ "drawer": drawer["toolboxitemid"], "contents": inside })
    });
    (definitions, drawers.collect())
}

#[test]
fn every_built_in_block_is_defined_as_the_stored_copy_says() {
    let (_, _, blocks) = built_in();
    let (definitions, drawers) = built_in_blocks(&blocks);
    assert!(definitions.len() > 60, "{}", definitions.len());
    let copy = json!({ "definitions": definitions, "drawers": drawers });
    let mut text = serde_json::to_string_pretty(&copy).unwrap();
    text.push('\n');
    check("built_in_blocks.json", &text);
}

/// A saved block from the drawer's start, with every field filled as Blockly would fill it,
/// and then with these fields chosen.
fn saved_block(start: &Json, definition: &Json, chosen: &[(&str, &str)]) -> Json {
    let mut fields = start["fields"].as_object().cloned().unwrap_or_default();
    for arg in definition["args0"].as_array().unwrap() {
        let name = arg["name"].as_str().unwrap_or_default();
        let first = match arg["type"].as_str().unwrap_or_default() {
            "field_dropdown" => arg["options"][0][1].clone(),
            "field_number" => arg["value"].clone(),
            "field_zonk_morse" => arg["text"].clone(),
            "field_zonk_tune" => json!("tune"),
            _ => continue,
        };
        fields.entry(name).or_insert(first);
    }
    for (name, choice) in chosen {
        fields.insert((*name).into(), json!(choice));
    }
    let mut block = Map::new();
    block.insert("id".into(), json!("block"));
    block.insert("type".into(), start["type"].clone());
    block.insert("fields".into(), Json::Object(fields));
    if let Some(inputs) = start.get("inputs") {
        block.insert("inputs".into(), inputs.clone());
    }
    Json::Object(block)
}

/// The block as the drawer starts it, then once for each other choice of each of its lists. The
/// socket and the note are left as they start, as they don't change what kind of thing it does.
fn choices_to_try(definition: &Json) -> Vec<Vec<(&str, &str)>> {
    let mut tries = vec![Vec::new()];
    for arg in definition["args0"].as_array().unwrap() {
        let name = arg["name"].as_str().unwrap_or_default();
        if arg["type"] != "field_dropdown" || ["SOCKET", "NOTE"].contains(&name) {
            continue;
        }
        let options = arg["options"].as_array().unwrap();
        let others = options
            .iter()
            .skip(1)
            .filter_map(|option| option[1].as_str());
        tries.extend(others.map(|choice| vec![(name, choice)]));
    }
    tries
}

fn print(id: &str, what: Json) -> Json {
    json!({ "id": id, "type": "zonk_print", "inputs": { "TEXT": what } })
}

/// A project that uses this block once: an event block prints when it fires, a block that
/// gives a value prints it, and any other block runs when the project starts.
fn project_using(block: Json, definition: &Json) -> Json {
    let top = if definition.get("output").is_some() {
        let print = print("print", json!({ "block": block }));
        json!({ "id": "start", "type": "zonk_when_started", "next": { "block": print } })
    } else if definition.get("previousStatement").is_some() {
        json!({ "id": "start", "type": "zonk_when_started", "next": { "block": block } })
    } else {
        let text = json!({ "shadow": { "type": "zonk_text", "fields": { "TEXT": "fired" } } });
        let mut block = block;
        block["next"] = json!({ "block": print("print", text) });
        block
    };
    let mut top = top;
    with_ids(&mut top, &mut 0);
    json!({
        "blocks": { "blocks": [top] },
        "zonk_tunes": [{ "id": "tune", "name": "tune", "notes": TUNE }],
    })
}

/// Gives every block without an ID one, as Blockly does, shadows included.
fn with_ids(json: &mut Json, made: &mut u32) {
    match json {
        Json::Object(object) => {
            if object.contains_key("type") && !object.contains_key("id") {
                *made += 1;
                object.insert("id".into(), json!(format!("shadow{made}")));
            }
            object
                .values_mut()
                .for_each(|inside| with_ids(inside, made));
        }
        Json::Array(list) => list.iter_mut().for_each(|inside| with_ids(inside, made)),
        _ => {}
    }
}

/// Sets every sensor on the socket. `later` gives the second readings, after [`CHANGE`].
fn set_sensors(board: &MemoryBoard, socket: &str, later: bool) {
    let (on, distance, level, celsius, humidity) = if later {
        (true, 5.0, 90.0, 30.0, 80.0)
    } else {
        (false, 300.0, 10.0, 21.5, 40.0)
    };
    board.press(socket, on);
    board.set_distance(socket, Ok(Some(distance)));
    board.set_level(socket, Ok(Some(level)));
    board.set_air(socket, Ok(Some(Air { celsius, humidity })));
}

/// Runs the project for [`LONGEST`], then stops it, and says what it printed and what the
/// board was told.
fn what_it_does(modules: &Modules, socket: &str, project: &Json) -> String {
    let board = MemoryBoard::new();
    let catalog = modules.catalog(&board.sockets());
    let program = Program::read(&project.to_string(), &catalog)
        .unwrap_or_else(|problem| panic!("{problem:?}\n{project:#}"));
    let mut connected = Connected::new(&program.devices, modules, &board).unwrap();
    set_sensors(&board, socket, false);
    let mut run = Run::new(program, 1);
    let mut said = String::new();
    let mut now = Duration::ZERO;
    let mut changed = false;
    let mut seen = 0;
    while now <= LONGEST {
        if !changed && now >= CHANGE {
            set_sensors(&board, socket, true);
            changed = true;
        }
        let next = run.advance(now, &mut connected);
        let told = board.told();
        for told in told.get(seen..).unwrap_or_default() {
            writeln!(said, "  {} ms board: {told}", now.as_millis()).unwrap();
        }
        seen = told.len();
        for report in run.reports() {
            let report = match report {
                Report::Problem(problem) => format!("problem: {}", problem.error.message()),
                other => format!("{other:?}"),
            };
            writeln!(said, "  {} ms {report}", now.as_millis()).unwrap();
        }
        if next == Next::Finished {
            break;
        }
        now += TICK;
    }
    let end = now.min(LONGEST).as_millis();
    run.stop(&mut connected).unwrap();
    for told in board.told().get(seen..).unwrap_or_default() {
        writeln!(said, "  stopped at {end} ms, board: {told}").unwrap();
    }
    said
}

#[test]
fn every_module_block_does_what_the_stored_copy_says() {
    let (_, modules, blocks) = built_in();
    let (definitions, starts) = module_blocks(&blocks);
    let mut text = String::new();
    for start in &starts {
        let kind = start["type"].as_str().unwrap();
        let definition = definitions
            .iter()
            .find(|definition| definition["type"] == kind)
            .unwrap();
        let socket = start["fields"]["SOCKET"].as_str().unwrap();
        for chosen in choices_to_try(definition) {
            let project = project_using(saved_block(start, definition, &chosen), definition);
            write!(text, "{kind} on {socket}").unwrap();
            for (name, choice) in &chosen {
                write!(text, " with {name} {choice}").unwrap();
            }
            text.push('\n');
            text.push_str(&what_it_does(&modules, socket, &project));
        }
    }
    check("module_runs.txt", &text);
}

#[test]
fn a_copy_that_does_not_match_says_where_and_how_to_store_it_again() {
    assert_eq!(difference("copy", "one\ntwo\n", "one\ntwo\n"), None);
    let changed = difference("copy", "one\ntwo\n", "one\nthree\n").unwrap();
    assert!(
        changed.starts_with("copy changed, first at line 2:"),
        "{changed}"
    );
    assert!(
        changed.contains("stored: two\n  now:    three"),
        "{changed}"
    );
    assert!(changed.contains("run `just store`"), "{changed}");
    let longer = difference("copy", "one\n", "one\ntwo\n").unwrap();
    assert!(
        longer.contains("line 2:\n  stored: (nothing)\n  now:    two"),
        "{longer}"
    );
    let missing = difference("copy", "", "one\n").unwrap();
    assert!(
        missing.contains("line 1:\n  stored: (nothing)\n  now:    one"),
        "{missing}"
    );
}
