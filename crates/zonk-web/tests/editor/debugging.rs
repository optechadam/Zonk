//! The debugger on the right of the blocks: breakpoints from a block's menu, Pause, Step and
//! Continue, and what the variables hold.

use serde_json::{Value as Json, json};

use crate::{browser::Browser, light, number, started, wait};

/// A project whose variable "count" starts the stack: set it, then these blocks.
fn with_count(set_to: f64, below: &[Json]) -> Json {
    let set = json!({
        "type": "variables_set", "id": "set", "fields": { "VAR": { "id": "c" } },
        "inputs": { "VALUE": number("set-value", set_to) },
    });
    let mut project = started(&[[set].as_slice(), below].concat());
    project["variables"] = json!([{ "id": "c", "name": "count", "type": "Number" }]);
    project
}

/// Waits until the block the project does next is marked.
fn paused_on(browser: &Browser, id: &str) {
    browser.wait_for(&format!(
        "return document.querySelector('.zonk-paused')?.dataset.id === {};",
        json!(id)
    ));
}

fn panel_says(browser: &Browser, words: &str) {
    browser.wait_for(&format!(
        "const panel = document.querySelector('#debugger-panel');
         return !panel.hidden && panel.textContent.includes({});",
        json!(words)
    ));
}

/// Opens a block's menu, as a right-click does.
fn right_click(browser: &Browser, id: &str) {
    browser.run(&format!(
        "const block = Blockly.getMainWorkspace().getBlockById({});
         const box = block.pathObject.svgPath.getBoundingClientRect();
         block.showContextMenu(new PointerEvent('contextmenu',
             {{ bubbles: true, clientX: box.left + 10, clientY: box.top + 20, button: 2 }}));",
        json!(id)
    ));
}

/// Whether a block's menu has "Add breakpoint". Closes the menu.
fn offers_breakpoint(browser: &Browser, id: &str) -> bool {
    right_click(browser, id);
    browser.wait_for("return !!document.querySelector('.blocklyMenu');");
    let offered = browser.run(
        "return [...document.querySelectorAll('.blocklyMenuItem')].some((item) => item.checkVisibility() && item.textContent.trim() === 'Add breakpoint');",
    );
    browser.keys("\u{e00c}");
    browser.wait_for("return !document.querySelector('.blocklyMenu')?.checkVisibility();");
    offered.as_bool().unwrap()
}

fn signs(browser: &Browser) -> i64 {
    browser
        .run("return document.querySelectorAll('.zonk-breakpoint-sign').length;")
        .as_i64()
        .unwrap()
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_breakpoint_from_the_block_menu_pauses_the_project_and_opens_the_debugger() {
    let browser = Browser::logged_in();
    let id = browser.open_project(
        "Lights",
        &with_count(7.0, &[light("first", "on"), light("second", "off")]),
    );
    right_click(&browser, "first");
    browser.press("Add breakpoint");
    assert_eq!(signs(&browser), 1);
    // Breakpoints stay in this browser. The project doesn't change.
    assert!(!browser.saved_text(&id).contains("breakpoint"));
    browser.click("#run");
    panel_says(&browser, "Stopped at a breakpoint. Paused before: ");
    paused_on(&browser, "first");
    panel_says(&browser, "count number7");
    assert!(
        browser.board.told().is_empty(),
        "it paused before the light"
    );
    browser.wait_for("return !!document.querySelector('.zonk-paused');");
    browser.wait_for_words("Paused");
    browser.take_picture("debugger-light");
    browser.press("Step");
    browser.until("the light is on", || browser.board.told() == ["D16 on"]);
    paused_on(&browser, "second");
    browser.press("Continue");
    panel_says(&browser, "Not running.");
    browser.wait_for("return !document.querySelector('.zonk-paused');");
    // The sign on the block takes the breakpoint away too.
    browser.press("Remove");
    assert_eq!(signs(&browser), 0);
    panel_says(&browser, "None. Right-click a block");
    // It comes back when the project opens again.
    right_click(&browser, "second");
    browser.press("Add breakpoint");
    browser.reopen(&id);
    browser.wait_for("return document.querySelectorAll('.zonk-breakpoint-sign').length === 1;");
    panel_says(&browser, "turn button light D16 off");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn step_starts_a_project_paused_and_pause_stops_a_running_one() {
    let browser = Browser::logged_in_with(true);
    let forever = json!({
        "type": "zonk_forever", "id": "loop", "inputs": { "DO": { "block": {
            "type": "math_change", "id": "change", "fields": { "VAR": { "id": "c" } },
            "inputs": { "DELTA": number("by", 1.0) },
            "next": { "block": wait("wait", 0.1) },
        } } },
    });
    browser.open_project("Counter", &with_count(0.0, &[forever]));
    browser.click("#debugger");
    panel_says(&browser, "Not running. Press Step");
    browser.press("Step");
    paused_on(&browser, "set");
    browser.press("Step");
    paused_on(&browser, "loop");
    browser.press("Step");
    paused_on(&browser, "change");
    browser.press("Continue");
    panel_says(&browser, "Running.");
    browser.wait_for(
        "return [...document.querySelectorAll('.debug-variables dd')].some((value) => Number(value.textContent) >= 3);",
    );
    browser.press("Pause");
    panel_says(&browser, "Paused before");
    // A loop is described by its own words, not by everything inside it.
    browser.press("Continue");
    right_click(&browser, "loop");
    browser.press("Add breakpoint");
    panel_says(&browser, "Stopped at a breakpoint. Paused before: forever");
    assert_eq!(
        browser.run("return document.querySelector('.debug-state').textContent;"),
        json!("Stopped at a breakpoint. Paused before: forever")
    );
    browser.take_picture("debugger-dark");
    // Closing the debugger doesn't stop the project, and Stop works while it is paused.
    browser.click("#debugger");
    browser.wait_for("return document.querySelector('#debugger-panel').hidden;");
    browser.click("#stop");
    browser.wait_for_words("Stopped.");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn an_event_block_or_a_value_block_can_be_a_breakpoint() {
    let browser = Browser::logged_in();
    let sum = json!({
        "type": "zonk_math", "id": "sum", "fields": { "OP": "plus" },
        "inputs": { "A": number("two", 2.0), "B": number("three", 3.0) },
    });
    let set = json!({
        "type": "variables_set", "id": "set", "fields": { "VAR": { "id": "c" } },
        "inputs": { "VALUE": { "block": sum } },
    });
    let mut project = started(&[set, light("first", "off")]);
    project["variables"] = json!([{ "id": "c", "name": "count", "type": "Number" }]);
    browser.open_project("Sum", &project);
    assert!(offers_breakpoint(&browser, "top"));
    right_click(&browser, "top");
    browser.press("Add breakpoint");
    // The number that fills a slot isn't a block of its own. Right-clicking it opens the menu of
    // the block it is in, so the breakpoint goes there.
    let two = browser.run(
        "const box = Blockly.getMainWorkspace().getBlockById('two').pathObject.svgPath.getBoundingClientRect();
         return [Math.round(box.left + box.width / 2), Math.round(box.top + box.height / 2)];",
    );
    browser.right_click_at((two[0].as_i64().unwrap(), two[1].as_i64().unwrap()));
    browser.press("Add breakpoint");
    assert_eq!(signs(&browser), 2);
    let marked = browser.run(
        "return ['top', 'sum', 'two'].filter((id) =>
            Blockly.getMainWorkspace().getBlockById(id).getIcon('zonk_breakpoint'));",
    );
    assert_eq!(marked, json!(["top", "sum"]));
    browser.take_picture("breakpoints-event-and-value");
    browser.click("#run");
    // The event block holds its stack before anything under it runs.
    panel_says(
        &browser,
        "Stopped at a breakpoint. Paused before: when started",
    );
    paused_on(&browser, "top");
    browser.press("Continue");
    // The value block holds it before it is worked out, so count hasn't changed yet.
    paused_on(&browser, "sum");
    panel_says(&browser, "Stopped at a breakpoint. Paused before: ");
    panel_says(&browser, "count number0");
    browser.press("Continue");
    browser.until("the light is off", || {
        browser
            .board
            .told()
            .first()
            .is_some_and(|first| first == "D16 off")
    });
    panel_says(&browser, "Not running.");
}
