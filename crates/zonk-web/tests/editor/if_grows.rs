//! The one "if" block, and its "+" and "−" buttons: "+" adds the else, then an "else if" above it,
//! and "−" takes off the last "else if", or the else once there are none.

use serde_json::{Value as Json, json};

use crate::{browser::Browser, started};

fn print(id: &str, text: &str) -> Json {
    json!({ "type": "zonk_print", "id": id, "inputs": { "TEXT": {
        "shadow": { "type": "zonk_text", "id": format!("{id}-words"), "fields": { "TEXT": text } },
    } } })
}

fn truth(id: &str, value: bool) -> Json {
    json!({ "type": "zonk_boolean", "id": id, "fields": { "BOOL": value.to_string() } })
}

/// An "if" alone on the workspace, as it comes out of the drawer.
fn fresh_if(dark: bool) -> Browser {
    let browser = Browser::logged_in_with(dark);
    let block = json!({ "type": "zonk_if", "id": "if", "x": 160, "y": 60 });
    browser.open_project(
        "If",
        &json!({ "blocks": { "languageVersion": 0, "blocks": [block] } }),
    );
    browser
}

/// The names of the block's inputs, and whether "−" and "+" can be seen.
fn shape(browser: &Browser) -> Json {
    browser.run(
        "const block = Blockly.getMainWorkspace().getBlockById('if');
         return [block.inputList.map((input) => input.name),
                 block.getField('ZONK_TAKE_OFF').isVisible(), block.getField('ZONK_ADD').isVisible()];",
    )
}

/// Clicks "+" or "−" on the block, where it is on the screen. The block grows taller than the
/// view, so it is scrolled into view first.
fn press(browser: &Browser, button: &str) {
    let spot = browser.run(&format!(
        "await Blockly.renderManagement.finishQueuedRenders();
         const ws = Blockly.getMainWorkspace();
         ws.scrollBoundsIntoView(ws.getBlockById('if').getBoundingRectangle());
         await new Promise((done) => requestAnimationFrame(done));
         const field = ws.getBlockById('if').getField({});
         const box = field.getSvgRoot().getBoundingClientRect();
         return [Math.round(box.left + box.width / 2), Math.round(box.top + box.height / 2)];",
        json!(button)
    ));
    browser.click_at((spot[0].as_i64().unwrap(), spot[1].as_i64().unwrap()));
}

fn add(browser: &Browser) {
    press(browser, "ZONK_ADD");
}

fn take_off(browser: &Browser) {
    press(browser, "ZONK_TAKE_OFF");
}

const IF_ALONE: [&str; 4] = ["CONDITION", "THEN", "DO", "ZONK_GROW"];
const IF_ELSE: [&str; 6] = ["CONDITION", "THEN", "DO", "ELSE_ROW", "ELSE", "ZONK_GROW"];
const ONE_ELSE_IF: [&str; 9] = [
    "CONDITION",
    "THEN",
    "DO",
    "CONDITION1",
    "THEN1",
    "DO1",
    "ELSE_ROW",
    "ELSE",
    "ZONK_GROW",
];
const TWO_ELSE_IFS: [&str; 12] = [
    "CONDITION",
    "THEN",
    "DO",
    "CONDITION1",
    "THEN1",
    "DO1",
    "CONDITION2",
    "THEN2",
    "DO2",
    "ELSE_ROW",
    "ELSE",
    "ZONK_GROW",
];

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn plus_adds_the_else_then_else_ifs_and_minus_takes_off_the_last() {
    let browser = fresh_if(false);
    // Alone, there is nothing to take off.
    assert_eq!(shape(&browser), json!([IF_ALONE, false, true]));
    add(&browser);
    assert_eq!(shape(&browser), json!([IF_ELSE, true, true]));
    add(&browser);
    assert_eq!(shape(&browser), json!([ONE_ELSE_IF, true, true]));
    add(&browser);
    assert_eq!(shape(&browser), json!([TWO_ELSE_IFS, true, true]));
    take_off(&browser);
    assert_eq!(shape(&browser), json!([ONE_ELSE_IF, true, true]));
    take_off(&browser);
    assert_eq!(shape(&browser), json!([IF_ELSE, true, true]));
    take_off(&browser);
    assert_eq!(shape(&browser), json!([IF_ALONE, false, true]));
    // Undo takes back each press.
    browser.run("Blockly.getMainWorkspace().undo(false);");
    assert_eq!(shape(&browser), json!([IF_ELSE, true, true]));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn each_else_if_takes_only_a_boolean() {
    let browser = fresh_if(false);
    add(&browser);
    add(&browser);
    let checks = browser.run(
        "const block = Blockly.getMainWorkspace().getBlockById('if');
         return ['CONDITION', 'CONDITION1'].map((name) => block.getInput(name).connection.getCheck());",
    );
    assert_eq!(checks, json!([["Boolean"], ["Boolean"]]));
}

/// When started: "if" false, "else if" false, "else if" true, else; each part printing its name.
fn chain() -> Json {
    json!({
        "type": "zonk_if", "id": "if",
        "extraState": { "elseIfs": 2, "else": true },
        "inputs": {
            "CONDITION": { "block": truth("c0", false) },
            "DO": { "block": print("p0", "first") },
            "CONDITION1": { "block": truth("c1", false) },
            "DO1": { "block": print("p1", "second") },
            "CONDITION2": { "block": truth("c2", true) },
            "DO2": { "block": print("p2", "third") },
            "ELSE": { "block": print("p3", "else") },
        },
    })
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_first_true_part_runs_and_the_if_opens_again_as_it_was_saved() {
    let browser = Browser::logged_in();
    let id = browser.open_project("Choices", &started(&[chain(), print("after", "after")]));
    browser.click("#run");
    browser.wait_for(
        "return [...document.querySelectorAll('#console-panel .console li')].some((line) => line.textContent === 'after')",
    );
    let printed = browser.run(
        "return [...document.querySelectorAll('#console-panel .console li:not(.is-empty)')].map((line) => line.textContent);",
    );
    assert_eq!(printed, json!(["third", "after"]));
    browser.reopen(&id);
    assert_eq!(shape(&browser)[0], json!(TWO_ELSE_IFS));
    let saved = browser.saved(&id);
    let block = &saved["blocks"]["blocks"][0]["next"]["block"];
    assert_eq!(block["extraState"], json!({ "elseIfs": 2, "else": true }));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn an_older_if_else_opens_as_the_if_with_an_else_and_the_same_blocks() {
    let browser = Browser::logged_in();
    let older = json!({
        "type": "zonk_if_else", "id": "if",
        "inputs": {
            "CONDITION": { "block": truth("c0", false) },
            "DO": { "block": print("p0", "yes") },
            "ELSE": { "block": print("p1", "no") },
        },
    });
    browser.open_project("Older", &started(&[older]));
    assert_eq!(shape(&browser), json!([IF_ELSE, true, true]));
    let inside = browser.run(
        "const block = Blockly.getMainWorkspace().getBlockById('if');
         return [block.type, ...['CONDITION', 'DO', 'ELSE'].map((name) => block.getInputTargetBlock(name)?.id)];",
    );
    assert_eq!(inside, json!(["zonk_if", "c0", "p0", "p1"]));
    browser.click("#run");
    browser.wait_for(
        "return [...document.querySelectorAll('#console-panel .console li')].some((line) => line.textContent === 'no')",
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_control_drawer_offers_one_if() {
    let browser = Browser::logged_in();
    browser.open_project("Drawer", &json!({}));
    browser.open_drawer("Control");
    let offered = browser.run(
        "return Blockly.getMainWorkspace().getFlyout().getWorkspace().getTopBlocks()
           .map((block) => block.type).filter((type) => type.startsWith('zonk_if'));",
    );
    assert_eq!(offered, json!(["zonk_if"]));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_buttons_take_the_color_of_the_words_in_light_and_dark() {
    for dark in [false, true] {
        let browser = fresh_if(dark);
        add(&browser);
        add(&browser);
        let colors = browser.run(
            "const block = Blockly.getMainWorkspace().getBlockById('if');
             const sign = block.getField('ZONK_ADD').getSvgRoot().querySelector('.zonk-grow-sign');
             const words = block.getInput('CONDITION').fieldRow[0].getSvgRoot().querySelector('text');
             return [getComputedStyle(sign).stroke, getComputedStyle(words).fill];",
        );
        assert_eq!(colors[0], colors[1], "dark {dark}");
        browser.take_picture(if dark { "if-dark" } else { "if-light" });
    }
}
