//! The names the page's scripts give the slots and fields of built-in blocks. The scripts have no
//! build step, so they write each name as text. Saved projects hold these names, so each one has
//! to be a name the blocks the editor is sent have.

use std::collections::BTreeSet;

use serde_json::Value as Json;
use zonk_engine::names;

use crate::bench::bench;

/// The scripts that draw built-in blocks with their own names.
const SCRIPTS: [&str; 2] = ["/editor/functions.js", "/editor/lists.js"];

/// Names the scripts give parts of a block that are never saved: rows of words, labels and the
/// pieces a function block shows, and the key of the functions drawer. `PIECE_` starts the name
/// of a piece and `LABEL_` that of the words before a call's input, followed by the input's ID.
const NEVER_SAVED: [&str; 8] = [
    "TOP",
    "NAME",
    "WORDS",
    "GIVES",
    "GIVES_PIECE",
    "PIECE_",
    "LABEL_",
    "ZONK_FUNCTIONS",
];

/// The names of the blocks of functions. The page fills the functions drawer itself, so these
/// blocks aren't among those it is sent.
const FUNCTION_NAMES: [&str; 3] = [names::FUNCTION, names::INPUT, names::CALL_INPUT];

/// A name the scripts use, and whether only its start is written, such as `ITEM` in `ITEM${n}`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Used {
    name: String,
    starts: bool,
}

/// Every name in capitals a script writes in double quotes, and every one that starts a template
/// string, such as `` `ITEM${number}` ``. A template that starts with one capital, such as `M` in
/// the path of a shape, isn't a name. The scripts write no such string over more than one line,
/// so each line is read on its own, and a stray quote in a comment can only upset its own line.
fn used_in(script: &str) -> BTreeSet<Used> {
    let is_name = |text: &str| {
        text.starts_with(|c: char| c.is_ascii_uppercase())
            && text
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
    };
    let mut used = BTreeSet::new();
    for line in script.lines() {
        // Every second piece is between quotes.
        for inside in line.split('"').skip(1).step_by(2) {
            if is_name(inside) {
                used.insert(Used {
                    name: inside.to_owned(),
                    starts: false,
                });
            }
        }
        for template in line.split('`').skip(1).step_by(2) {
            if let Some((start, _)) = template.split_once("${")
                && start.len() > 1
                && is_name(start)
            {
                used.insert(Used {
                    name: start.to_owned(),
                    starts: true,
                });
            }
        }
    }
    used
}

/// Every slot and field name of the built-in blocks the editor is sent: in their definitions, in
/// the rows of the blocks that grow, and in how each block starts out in its drawer.
fn sent_names(blocks: &Json) -> BTreeSet<String> {
    let mut sent = BTreeSet::new();
    let module = |block: &Json| {
        block["type"]
            .as_str()
            .is_some_and(|kind| kind.starts_with("mod:"))
    };
    let definitions = blocks["blocks"].as_array().unwrap().iter();
    for definition in definitions.filter(|definition| !module(definition)) {
        let args = definition["args0"].as_array().into_iter().flatten();
        sent.extend(
            args.filter_map(|arg| arg["name"].as_str())
                .map(String::from),
        );
    }
    for grows in blocks["grows"].as_array().unwrap() {
        for rows in ["first", "part", "end"] {
            for row in grows[rows].as_array().unwrap() {
                for name in ["name", "field"] {
                    sent.extend(row[name].as_str().map(String::from));
                }
            }
        }
    }
    let mut starts = vec![&blocks["toolbox"]];
    while let Some(json) = starts.pop() {
        match json {
            Json::Array(items) => starts.extend(items),
            Json::Object(object) if !module(json) => {
                for named in ["inputs", "fields"] {
                    if let Some(Json::Object(found)) = object.get(named) {
                        sent.extend(found.keys().cloned());
                    }
                }
                starts.extend(object.values());
            }
            _ => {}
        }
    }
    sent
}

#[tokio::test]
async fn every_name_the_pages_give_a_built_in_block_is_one_the_blocks_have() {
    let bench = bench().await;
    let sent = sent_names(&bench.get("/api/blocks").await.json());
    // A list block starts out with one item, so its numbered slots are among those sent. Only
    // module blocks have a socket.
    assert!(
        sent.contains("ITEM0") && sent.contains(names::LIST),
        "{sent:?}"
    );
    assert!(!sent.contains(names::SOCKET), "{sent:?}");
    let mut seen = BTreeSet::new();
    for script in SCRIPTS {
        let text = bench.get(script).await.text;
        assert!(text.contains("Blockly"), "{script}");
        for used in used_in(&text) {
            let name = used.name.as_str();
            seen.insert(name.to_owned());
            if NEVER_SAVED.contains(&name) || FUNCTION_NAMES.contains(&name) {
                continue;
            }
            let numbered = |sent: &String| {
                sent.strip_prefix(name)
                    .is_some_and(|number| number.parse::<usize>().is_ok())
            };
            let known = if used.starts {
                sent.iter().any(numbered)
            } else {
                sent.contains(name)
            };
            assert!(known, "{script} names a slot {name}, which no block has");
        }
    }
    for name in NEVER_SAVED {
        assert!(seen.contains(name), "the pages no longer use {name}");
        assert!(!sent.contains(name), "{name} is a block's real slot");
    }
    for name in FUNCTION_NAMES {
        assert!(seen.contains(name), "the pages don't use {name}");
    }
}

#[test]
fn names_are_found_in_quotes_and_at_the_start_of_templates() {
    let script = r#"block.getInput("LIST"); this.appendValueInput("ITEM"); // it's 'NOT'
        const item = (number) => `ITEM${number}`; label("list of"); `plain`; `M${x} 0`; "Lower"; "A1_B"
        "#;
    let used = |name: &str, starts| Used {
        name: name.to_owned(),
        starts,
    };
    let found: Vec<Used> = used_in(script).into_iter().collect();
    assert_eq!(
        found,
        [
            used("A1_B", false),
            used("ITEM", false),
            used("ITEM", true),
            used("LIST", false),
        ]
    );
    assert!(used_in("").is_empty());
}
