//! Loops: "repeat while" and "repeat until" are one block with a choice, and "stop this loop"
//! leaves the closest loop, so blocks can go under "forever".

use serde_json::{Value as Json, json};

use crate::{browser::Browser, started};

fn print(id: &str, text: &str) -> Json {
    json!({ "type": "zonk_print", "id": id, "inputs": { "TEXT": {
        "shadow": { "type": "zonk_text", "id": format!("{id}-words"), "fields": { "TEXT": text } },
    } } })
}

fn yes(id: &str) -> Json {
    json!({ "type": "zonk_boolean", "id": id, "fields": { "BOOL": "true" } })
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn an_older_repeat_until_opens_with_until_picked_and_forever_can_be_left() {
    let browser = Browser::logged_in();
    // A project saved before "repeat while": its "repeat until" has no choice yet.
    let until = json!({ "type": "zonk_repeat_until", "id": "until",
        "inputs": { "CONDITION": { "block": yes("yes") }, "DO": { "block": print("never", "never") } } });
    let mut stop = json!({ "type": "zonk_stop", "id": "stop", "fields": { "WHAT": "loop" } });
    stop["next"] = json!({ "block": print("skipped", "skipped") });
    let mut first = print("inside", "inside");
    first["next"] = json!({ "block": stop });
    let forever = json!({ "type": "zonk_forever", "id": "forever",
        "inputs": { "DO": { "block": first } } });
    let blocks = started(&[until, forever, print("after", "after")]);
    browser.open_project("Loops", &blocks);
    let found = browser.run(
        "const ws = Blockly.getMainWorkspace();
         const until = ws.getBlockById('until');
         return [until.type, until.getFieldValue('MODE'),
                 until.getInputTargetBlock('CONDITION')?.id, until.getInputTargetBlock('DO')?.id,
                 ws.getBlockById('forever').getNextBlock()?.id,
                 ws.getBlockById('stop').getFieldValue('WHAT')];",
    );
    assert_eq!(
        found,
        json!([
            "zonk_repeat_while_until",
            "until",
            "yes",
            "never",
            "after",
            "loop"
        ])
    );
    browser.click("#run");
    browser.wait_for(
        "return [...document.querySelectorAll('#console-panel .console li')].some((line) => line.textContent === 'after')",
    );
    let printed = browser.run(
        "return [...document.querySelectorAll('#console-panel .console li:not(.is-empty)')].map((line) => line.textContent);",
    );
    assert_eq!(printed, json!(["inside", "after"]));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_drawer_has_repeat_while_and_repeat_until_and_stop_offers_this_loop() {
    let browser = Browser::logged_in();
    browser.open_project("Drawer", &json!({}));
    let found = browser.run(
        "const { toolbox } = await (await fetch('/api/blocks')).json();
         const all = toolbox.contents.flatMap((drawer) => drawer.contents ?? []);
         const modes = all.filter((item) => item.type === 'zonk_repeat_while_until')
           .map((item) => item.fields?.MODE);
         const block = Blockly.getMainWorkspace().newBlock('zonk_stop');
         const choices = block.getField('WHAT').getOptions().map(([words]) => words);
         block.dispose();
         return [modes, choices, all.some((item) => item.type === 'zonk_repeat_until')];",
    );
    assert_eq!(
        found,
        json!([
            ["while", "until"],
            ["this stack", "this loop", "other stacks", "everything"],
            false
        ])
    );
}
