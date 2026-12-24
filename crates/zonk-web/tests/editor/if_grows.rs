//! The one "if" block, and its buttons: "+" adds an "else if" and "−" takes off the last one,
//! while "+ else" adds the else and the else's own "−" takes it off.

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

/// The names of the block's inputs, and whether "−", "+" and "+ else" can be seen.
fn shape(browser: &Browser) -> Json {
    browser.run(
        "const block = Blockly.getMainWorkspace().getBlockById('if');
         return [block.inputList.map((input) => input.name),
                 ...['ZONK_TAKE_OFF', 'ZONK_ADD', 'ZONK_ADD_END'].map((name) => block.getField(name).isVisible())];",
    )
}

/// Clicks a button on the block, where it is on the screen. The block grows taller than the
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

fn add_else(browser: &Browser) {
    press(browser, "ZONK_ADD_END");
}

fn take_off_else(browser: &Browser) {
    press(browser, "ZONK_TAKE_OFF_END");
}

const IF_ALONE: [&str; 4] = ["CONDITION", "THEN", "DO", "ZONK_GROW"];
const IF_ELSE: [&str; 6] = ["CONDITION", "THEN", "DO", "ELSE_ROW", "ELSE", "ZONK_GROW"];
const ONE_ELSE_IF_ALONE: [&str; 7] = [
    "CONDITION",
    "THEN",
    "DO",
    "CONDITION1",
    "THEN1",
    "DO1",
    "ZONK_GROW",
];
const TWO_ELSE_IFS_ALONE: [&str; 10] = [
    "CONDITION",
    "THEN",
    "DO",
    "CONDITION1",
    "THEN1",
    "DO1",
    "CONDITION2",
    "THEN2",
    "DO2",
    "ZONK_GROW",
];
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
fn plus_adds_an_else_if_without_an_else_and_minus_takes_off_the_last() {
    let browser = fresh_if(false);
    // Alone, there is nothing to take off.
    assert_eq!(shape(&browser), json!([IF_ALONE, false, true, true]));
    add(&browser);
    assert_eq!(
        shape(&browser),
        json!([ONE_ELSE_IF_ALONE, true, true, true])
    );
    add(&browser);
    assert_eq!(
        shape(&browser),
        json!([TWO_ELSE_IFS_ALONE, true, true, true])
    );
    take_off(&browser);
    assert_eq!(
        shape(&browser),
        json!([ONE_ELSE_IF_ALONE, true, true, true])
    );
    take_off(&browser);
    assert_eq!(shape(&browser), json!([IF_ALONE, false, true, true]));
    // Undo takes back each press.
    browser.undo(false);
    assert_eq!(
        shape(&browser),
        json!([ONE_ELSE_IF_ALONE, true, true, true])
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn plus_else_adds_the_else_below_the_else_ifs_and_its_own_minus_takes_off_only_the_else() {
    let browser = fresh_if(false);
    add_else(&browser);
    assert_eq!(shape(&browser), json!([IF_ELSE, false, true, false]));
    // An "else if" added after the else goes above it.
    add(&browser);
    assert_eq!(shape(&browser), json!([ONE_ELSE_IF, true, true, false]));
    add(&browser);
    assert_eq!(shape(&browser), json!([TWO_ELSE_IFS, true, true, false]));
    // "−" at the bottom never takes off the else.
    take_off(&browser);
    take_off(&browser);
    assert_eq!(shape(&browser), json!([IF_ELSE, false, true, false]));
    add(&browser);
    add(&browser);
    take_off_else(&browser);
    assert_eq!(
        shape(&browser),
        json!([TWO_ELSE_IFS_ALONE, true, true, true])
    );
    let undo = |redo: bool| {
        browser.undo(redo);
        shape(&browser)[0].clone()
    };
    assert_eq!(undo(false), json!(TWO_ELSE_IFS));
    assert_eq!(undo(true), json!(TWO_ELSE_IFS_ALONE));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn each_button_is_a_big_enough_target_and_is_named_for_a_screen_reader() {
    let browser = fresh_if(false);
    add(&browser);
    let buttons = |names: &str| {
        browser.run(&format!(
            "await Blockly.renderManagement.finishQueuedRenders();
             const block = Blockly.getMainWorkspace().getBlockById('if');
             return {names}.map((name) => {{
               const field = block.getField(name);
               const box = field.getSvgRoot().getBoundingClientRect();
               return [Math.round(box.width) >= 44 && Math.round(box.height) >= 44,
                       field.isClickable(), field.getAriaValue()];
             }});"
        ))
    };
    assert_eq!(
        buttons("['ZONK_TAKE_OFF', 'ZONK_ADD', 'ZONK_ADD_END']"),
        json!([
            [true, true, "Take off the last else if"],
            [true, true, "Add an else if"],
            [true, true, "Add an else"]
        ])
    );
    add_else(&browser);
    assert_eq!(
        buttons("['ZONK_TAKE_OFF_END']"),
        json!([[true, true, "Take off the else"]])
    );
    let words = browser.run(
        "return Blockly.getMainWorkspace().getBlockById('if').getField('ZONK_ADD_END')
           .getSvgRoot().querySelector('.zonk-grow-words').textContent;",
    );
    assert_eq!(words, json!("else"));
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
    assert_eq!(shape(&browser), json!([IF_ELSE, false, true, false]));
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
        let colors = |button: &str| {
            browser.run(&format!(
                "await Blockly.renderManagement.finishQueuedRenders();
                 const block = Blockly.getMainWorkspace().getBlockById('if');
                 const root = block.getField('{button}').getSvgRoot();
                 const words = block.getInput('CONDITION').fieldRow[0].getSvgRoot().querySelector('text');
                 const own = root.querySelector('.zonk-grow-words');
                 return [getComputedStyle(root.querySelector('.zonk-grow-sign')).stroke,
                         getComputedStyle(root.querySelector('.zonk-grow-ring')).stroke,
                         own ? getComputedStyle(own).fill : getComputedStyle(words).fill,
                         getComputedStyle(words).fill];"
            ))
        };
        for button in ["ZONK_ADD", "ZONK_ADD_END"] {
            let found = colors(button);
            let word = &found[3];
            assert_eq!(
                found,
                json!([word, word, word, word]),
                "{button}, dark {dark}"
            );
        }
        browser.take_picture(if dark { "if-dark" } else { "if-light" });
        add_else(&browser);
        let found = colors("ZONK_TAKE_OFF_END");
        let word = &found[3];
        assert_eq!(
            found,
            json!([word, word, word, word]),
            "else's minus, dark {dark}"
        );
        browser.take_picture(if dark {
            "if-else-dark"
        } else {
            "if-else-light"
        });
    }
}
