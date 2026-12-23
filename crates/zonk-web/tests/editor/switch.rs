//! The switch block, and the buttons that make it grow: "+" adds a case and "−" takes off the
//! last one, while "+ default" adds the default and the default's own "−" takes it off.

use serde_json::{Value as Json, json};

use crate::{browser::Browser, started, types::drop_into};

fn print(id: &str, text: &str) -> Json {
    json!({ "type": "zonk_print", "id": id, "inputs": { "TEXT": {
        "shadow": { "type": "zonk_text", "id": format!("{id}-words"), "fields": { "TEXT": text } },
    } } })
}

/// A switch on a number, with cases 1, 2 and 3 that print "one", "two" and "three", and a default
/// that prints "other".
fn one_two_three(value: f64) -> Json {
    json!({
        "type": "zonk_switch", "id": "sw",
        "extraState": { "cases": 3, "default": true, "type": "Number" },
        "fields": { "CASE0": 1, "CASE1": 2, "CASE2": 3 },
        "inputs": {
            "VALUE": { "shadow": { "type": "zonk_number", "id": "sw-value", "fields": { "NUM": value } } },
            "DO0": { "block": print("p1", "one") },
            "DO1": { "block": print("p2", "two") },
            "DO2": { "block": print("p3", "three") },
            "DEFAULT": { "block": print("p4", "other") },
        },
    })
}

/// A switch as it comes out of the drawer, alone on the workspace.
fn fresh_switch(dark: bool) -> Browser {
    let browser = Browser::logged_in_with(dark);
    let switch = json!({
        "type": "zonk_switch", "id": "sw", "x": 160, "y": 60,
        "extraState": { "cases": 1, "default": false, "type": "Number" },
        "fields": { "CASE0": 1 },
        "inputs": { "VALUE": { "shadow": { "type": "zonk_number", "id": "sw-value", "fields": { "NUM": 1 } } } },
    });
    browser.open_project(
        "Switch",
        &json!({ "blocks": { "languageVersion": 0, "blocks": [switch] } }),
    );
    browser
}

/// The names of the switch's inputs, and whether "−", "+" and "+ default" can be seen.
fn shape(browser: &Browser) -> Json {
    browser.run(
        "const block = Blockly.getMainWorkspace().getBlockById('sw');
         return [block.inputList.map((input) => input.name),
                 ...['ZONK_TAKE_OFF', 'ZONK_ADD', 'ZONK_ADD_END'].map((name) => block.getField(name).isVisible())];",
    )
}

/// Clicks a button on the switch, where it is on the screen. The switch grows taller than the view,
/// so it is scrolled into view first.
fn press(browser: &Browser, button: &str) {
    let spot = browser.run(&format!(
        "await Blockly.renderManagement.finishQueuedRenders();
         const ws = Blockly.getMainWorkspace();
         ws.scrollBoundsIntoView(ws.getBlockById('sw').getBoundingRectangle());
         await new Promise((done) => requestAnimationFrame(done));
         const field = ws.getBlockById('sw').getField({});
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

fn add_default(browser: &Browser) {
    press(browser, "ZONK_ADD_END");
}

fn take_off_default(browser: &Browser) {
    press(browser, "ZONK_TAKE_OFF_END");
}

/// Each case's value, as its field holds it.
fn cases(browser: &Browser) -> Json {
    browser.run(
        "const block = Blockly.getMainWorkspace().getBlockById('sw');
         return block.inputList.filter((input) => input.name.startsWith('CASE_ROW'))
           .map((input) => block.getFieldValue(input.name.replace('_ROW', '')));",
    )
}

const ONE_CASE: [&str; 4] = ["VALUE", "CASE_ROW0", "DO0", "ZONK_GROW"];
const TWO_CASES: [&str; 6] = ["VALUE", "CASE_ROW0", "DO0", "CASE_ROW1", "DO1", "ZONK_GROW"];
const ONE_CASE_AND_DEFAULT: [&str; 6] = [
    "VALUE",
    "CASE_ROW0",
    "DO0",
    "DEFAULT_ROW",
    "DEFAULT",
    "ZONK_GROW",
];
const TWO_CASES_AND_DEFAULT: [&str; 8] = [
    "VALUE",
    "CASE_ROW0",
    "DO0",
    "CASE_ROW1",
    "DO1",
    "DEFAULT_ROW",
    "DEFAULT",
    "ZONK_GROW",
];
const THREE_CASES_AND_DEFAULT: [&str; 10] = [
    "VALUE",
    "CASE_ROW0",
    "DO0",
    "CASE_ROW1",
    "DO1",
    "CASE_ROW2",
    "DO2",
    "DEFAULT_ROW",
    "DEFAULT",
    "ZONK_GROW",
];

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn plus_adds_a_case_without_a_default_and_minus_takes_off_the_last() {
    let browser = fresh_switch(false);
    assert_eq!(shape(&browser), json!([ONE_CASE, false, true, true]));
    // A new case comes with the next number, so it doesn't match the others.
    add(&browser);
    assert_eq!(shape(&browser), json!([TWO_CASES, true, true, true]));
    assert_eq!(cases(&browser), json!([1, 2]));
    add_default(&browser);
    assert_eq!(
        shape(&browser),
        json!([TWO_CASES_AND_DEFAULT, true, true, false])
    );
    // A case added after the default goes above it.
    add(&browser);
    assert_eq!(
        shape(&browser),
        json!([THREE_CASES_AND_DEFAULT, true, true, false])
    );
    assert_eq!(cases(&browser), json!([1, 2, 3]));
    take_off(&browser);
    take_off(&browser);
    // "−" never takes off the default, nor the last case.
    assert_eq!(
        shape(&browser),
        json!([ONE_CASE_AND_DEFAULT, false, true, false])
    );
    take_off_default(&browser);
    assert_eq!(shape(&browser), json!([ONE_CASE, false, true, true]));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_defaults_own_minus_takes_off_only_the_default_and_its_blocks_stay() {
    let browser = fresh_switch(false);
    add(&browser);
    add(&browser);
    add_default(&browser);
    browser.run(
        "const ws = Blockly.getMainWorkspace();
         const inside = ws.newBlock('zonk_reset_timer', 'inside');
         inside.initSvg();
         inside.render();
         ws.getBlockById('sw').getInput('DEFAULT').connection.connect(inside.previousConnection);",
    );
    take_off_default(&browser);
    assert_eq!(
        shape(&browser)[0],
        json!([
            "VALUE",
            "CASE_ROW0",
            "DO0",
            "CASE_ROW1",
            "DO1",
            "CASE_ROW2",
            "DO2",
            "ZONK_GROW"
        ])
    );
    let found = browser.run(
        "const inside = Blockly.getMainWorkspace().getBlockById('inside');
         return [!!inside && !inside.isDeadOrDying(), inside?.getParent()?.id ?? null];",
    );
    assert_eq!(found, json!([true, null]));
    browser.undo(false);
    let found = browser.run(
        "return Blockly.getMainWorkspace().getBlockById('sw').getInputTargetBlock('DEFAULT')?.id ?? null;",
    );
    assert_eq!(found, json!("inside"));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn undo_and_redo_take_back_each_press() {
    let browser = fresh_switch(false);
    add(&browser);
    add_default(&browser);
    add(&browser);
    take_off_default(&browser);
    let undo = |redo: bool| {
        browser.undo(redo);
        shape(&browser)[0].clone()
    };
    assert_eq!(undo(false), json!(THREE_CASES_AND_DEFAULT));
    assert_eq!(undo(false), json!(TWO_CASES_AND_DEFAULT));
    assert_eq!(undo(false), json!(TWO_CASES));
    assert_eq!(undo(true), json!(TWO_CASES_AND_DEFAULT));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn blocks_in_a_case_that_is_taken_off_stay_on_the_workspace_and_undo_puts_them_back() {
    let browser = fresh_switch(false);
    add(&browser);
    browser.run(
        "const ws = Blockly.getMainWorkspace();
         const inside = ws.newBlock('zonk_reset_timer', 'inside');
         inside.initSvg();
         inside.render();
         ws.getBlockById('sw').getInput('DO1').connection.connect(inside.previousConnection);",
    );
    take_off(&browser);
    let found = browser.run(
        "const inside = Blockly.getMainWorkspace().getBlockById('inside');
         return [!!inside && !inside.isDeadOrDying(), inside?.getParent()?.id ?? null];",
    );
    assert_eq!(found, json!([true, null]));
    browser.run("Blockly.getMainWorkspace().undo(false);");
    let found = browser.run(
        "return Blockly.getMainWorkspace().getBlockById('sw').getInputTargetBlock('DO1')?.id ?? null;",
    );
    assert_eq!(found, json!("inside"));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_saved_shape_that_is_odd_or_too_big_is_read_safely() {
    let browser = fresh_switch(false);
    let read = |state: &str| {
        browser.run(&format!(
            "const block = Blockly.getMainWorkspace().getBlockById('sw');
             block.loadExtraState({state});
             const saved = block.saveExtraState();
             return [saved.cases, saved.default, saved.type, block.inputList.length];"
        ))
    };
    // Each case is two inputs, the default two more, and the value and the buttons one each.
    assert_eq!(
        read("{ cases: 9999, default: true, type: 'String' }"),
        json!([50, true, "String", 104])
    );
    assert_eq!(
        read("{ cases: -3, default: 'yes', type: 'Boolean' }"),
        json!([1, false, "Number", 4])
    );
    assert_eq!(read("{ cases: 2.5 }"), json!([1, false, "Number", 4]));
    assert_eq!(read("null"), json!([1, false, "Number", 4]));
    // At the most cases, "+" can't add more.
    read("{ cases: 50, default: true }");
    assert_eq!(shape(&browser)[2], json!(false));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn each_button_is_a_big_enough_target_and_is_named_for_a_screen_reader() {
    let browser = fresh_switch(false);
    add(&browser);
    let buttons = |names: &str| {
        browser.run(&format!(
            "await Blockly.renderManagement.finishQueuedRenders();
             const block = Blockly.getMainWorkspace().getBlockById('sw');
             return {names}.map((name) => {{
               const field = block.getField(name);
               const box = field.getSvgRoot().getBoundingClientRect();
               // The row of buttons is shorter than the target, which reaches past it.
               return [Math.round(box.width) >= 44 && Math.round(box.height) >= 44 && field.getSize().height < 44,
                       field.isClickable(), field.getAriaValue()];
             }});"
        ))
    };
    assert_eq!(
        buttons("['ZONK_TAKE_OFF', 'ZONK_ADD', 'ZONK_ADD_END']"),
        json!([
            [true, true, "Take off the last case"],
            [true, true, "Add a case"],
            [true, true, "Add the default"]
        ])
    );
    add_default(&browser);
    assert_eq!(
        buttons("['ZONK_TAKE_OFF_END']"),
        json!([[true, true, "Take off the default"]])
    );
}

/// The words on "+ default" say "default", and sit inside its outline after the sign.
#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_default_button_says_default_inside_its_outline() {
    let browser = fresh_switch(false);
    let found = browser.run(
        "await Blockly.renderManagement.finishQueuedRenders();
         const root = Blockly.getMainWorkspace().getBlockById('sw').getField('ZONK_ADD_END').getSvgRoot();
         const words = root.querySelector('.zonk-grow-words');
         const outline = root.querySelector('.zonk-grow-ring').getBoundingClientRect();
         const sign = root.querySelector('.zonk-grow-sign').getBoundingClientRect();
         const box = words.getBoundingClientRect();
         // Across, the sign and the words are inside the outline; up and down, they are centered in it.
         const middle = (one) => (one.top + one.bottom) / 2;
         return [words.textContent,
                 box.left > sign.right && box.right < outline.right && sign.left > outline.left,
                 Math.abs(middle(box) - middle(outline)) <= 1.5 && Math.abs(middle(sign) - middle(outline)) <= 1];",
    );
    assert_eq!(found, json!(["default", true, true]));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_cases_change_type_with_the_value_and_keep_what_fits() {
    let browser = fresh_switch(false);
    add(&browser);
    add_default(&browser);
    browser.run(
        "const ws = Blockly.getMainWorkspace();
         const words = ws.newBlock('zonk_text', 'words');
         words.initSvg();
         words.render();
         words.moveBy(500, 300);
         const block = ws.getBlockById('sw');
         block.setFieldValue(7, 'CASE1');",
    );
    drop_into(&browser, "words", "sw", "VALUE");
    browser.wait_for(
        "return Blockly.getMainWorkspace().getBlockById('sw').saveExtraState().type === 'String'",
    );
    assert_eq!(cases(&browser), json!(["1", "7"]));
    // A string that isn't a number is kept, and comes back if the value is a string again.
    browser.run("Blockly.getMainWorkspace().getBlockById('sw').setFieldValue('go', 'CASE1');");
    browser.run(
        "Blockly.getMainWorkspace().getBlockById('words').unplug(); \
         Blockly.getMainWorkspace().getBlockById('words').moveBy(0, 200);",
    );
    browser.wait_for(
        "return Blockly.getMainWorkspace().getBlockById('sw').saveExtraState().type === 'Number'",
    );
    assert_eq!(cases(&browser), json!([1, 0]));
    drop_into(&browser, "words", "sw", "VALUE");
    browser.wait_for(
        "return Blockly.getMainWorkspace().getBlockById('sw').saveExtraState().type === 'String'",
    );
    assert_eq!(cases(&browser), json!(["1", "go"]));
    // Undo takes the change of type back too.
    browser.run("Blockly.getMainWorkspace().undo(false);");
    browser.wait_for(
        "return Blockly.getMainWorkspace().getBlockById('sw').saveExtraState().type === 'Number'",
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_boolean_does_not_fit_and_says_why() {
    let browser = fresh_switch(false);
    browser.run(
        "const ws = Blockly.getMainWorkspace();
         const truth = ws.newBlock('zonk_boolean', 'truth');
         truth.initSvg();
         truth.render();
         truth.moveBy(500, 300);",
    );
    drop_into(&browser, "truth", "sw", "VALUE");
    browser
        .wait_for_words("That space needs a number or a string, and this block gives a boolean.");
    let parent = browser
        .run("return Blockly.getMainWorkspace().getBlockById('truth').getParent()?.id ?? null;");
    assert_eq!(parent, Json::Null);
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_switch_runs_the_matching_case_and_opens_again_as_it_was_saved() {
    let browser = Browser::logged_in();
    let blocks = started(&[one_two_three(2.0), print("after", "after")]);
    let id = browser.open_project("Choices", &blocks);
    browser.click("#run");
    browser.wait_for(
        "return [...document.querySelectorAll('#console-panel .console li')].some((line) => line.textContent === 'after')",
    );
    let printed = browser.run(
        "return [...document.querySelectorAll('#console-panel .console li:not(.is-empty)')].map((line) => line.textContent);",
    );
    assert_eq!(printed, json!(["two", "after"]));
    browser.reopen(&id);
    assert_eq!(
        shape(&browser)[0],
        json!([
            "VALUE",
            "CASE_ROW0",
            "DO0",
            "CASE_ROW1",
            "DO1",
            "CASE_ROW2",
            "DO2",
            "DEFAULT_ROW",
            "DEFAULT",
            "ZONK_GROW"
        ])
    );
    assert_eq!(cases(&browser), json!([1, 2, 3]));
    let saved = browser.saved(&id);
    let switch = &saved["blocks"]["blocks"][0]["next"]["block"];
    assert_eq!(
        switch["extraState"],
        json!({ "cases": 3, "default": true, "type": "Number" })
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn two_equal_cases_are_marked_before_anything_runs() {
    let browser = Browser::logged_in();
    let mut switch = one_two_three(2.0);
    switch["fields"]["CASE2"] = json!(1);
    browser.open_project("Twice", &started(&[switch]));
    browser.click("#run");
    browser.wait_for_words("Two cases in this switch both check 1. Change one of them.");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_control_drawer_offers_a_switch_with_one_case() {
    let browser = Browser::logged_in();
    browser.open_project("Drawer", &json!({}));
    browser.open_drawer("Control");
    let found = browser.run(
        "const flyout = Blockly.getMainWorkspace().getFlyout().getWorkspace();
         const offered = flyout.getTopBlocks().find((found) => found.type === 'zonk_switch');
         const ws = Blockly.getMainWorkspace();
         const block = Blockly.serialization.blocks.append(
           Blockly.serialization.blocks.save(offered), ws);
         return [block.saveExtraState(), block.getFieldValue('CASE0'),
                 block.getInputTargetBlock('VALUE')?.type, block.getInputTargetBlock('VALUE')?.isShadow()];",
    );
    assert_eq!(
        found,
        json!([{ "cases": 1, "default": false, "type": "Number" }, 1, "zonk_number", true])
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_buttons_take_the_color_of_the_words_in_light_and_dark() {
    for dark in [false, true] {
        let browser = fresh_switch(dark);
        add(&browser);
        let colors = |button: &str| {
            browser.run(&format!(
                "await Blockly.renderManagement.finishQueuedRenders();
                 const block = Blockly.getMainWorkspace().getBlockById('sw');
                 const root = block.getField('{button}').getSvgRoot();
                 const words = block.getInput('VALUE').fieldRow[0].getSvgRoot().querySelector('text');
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
        browser.take_picture(if dark { "switch-dark" } else { "switch-light" });
        add_default(&browser);
        let found = colors("ZONK_TAKE_OFF_END");
        let word = &found[3];
        assert_eq!(
            found,
            json!([word, word, word, word]),
            "default's minus, dark {dark}"
        );
        browser.take_picture(if dark {
            "switch-default-dark"
        } else {
            "switch-default-light"
        });
    }
}

/// How round each case's box is: its corner radius over half its height, so 1 is fully round.
fn roundness(browser: &Browser) -> Json {
    browser.run(
        "await Blockly.renderManagement.finishQueuedRenders();
         const block = Blockly.getMainWorkspace().getBlockById('sw');
         return block.inputList.filter((input) => input.name.startsWith('CASE_ROW')).map((input) => {
           const box = block.getField(input.name.replace('_ROW', '')).getSvgRoot().querySelector('rect');
           return Number(box.getAttribute('rx')) / (Number(box.getAttribute('height')) / 2);
         });",
    )
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn number_cases_are_round_and_string_cases_square_like_their_blocks() {
    for dark in [false, true] {
        let browser = fresh_switch(dark);
        add(&browser);
        add_default(&browser);
        assert_eq!(roundness(&browser), json!([1, 1]), "dark {dark}");
        browser.take_picture(if dark {
            "switch-numbers-dark"
        } else {
            "switch-numbers-light"
        });
        browser.run(
            "const words = Blockly.getMainWorkspace().newBlock('zonk_text', 'words');
             words.initSvg();
             words.render();
             words.moveBy(500, 300);",
        );
        drop_into(&browser, "words", "sw", "VALUE");
        browser.wait_for(
            "return Blockly.getMainWorkspace().getBlockById('sw').saveExtraState().type === 'String'",
        );
        let square = roundness(&browser);
        for case in square.as_array().unwrap() {
            assert!(case.as_f64().unwrap() < 0.5, "dark {dark}: {square}");
        }
        browser.take_picture(if dark {
            "switch-strings-dark"
        } else {
            "switch-strings-light"
        });
    }
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_cases_follow_a_variable_and_change_when_it_is_changed_to_another_type() {
    let browser = Browser::logged_in();
    let switch = json!({
        "type": "zonk_switch", "id": "sw", "x": 160, "y": 60,
        "extraState": { "cases": 1, "default": false, "type": "Number" },
        "fields": { "CASE0": 1 },
        "inputs": { "VALUE": { "shadow": { "type": "zonk_number", "id": "sw-value", "fields": { "NUM": 1 } } } },
    });
    let getter = json!({ "type": "variables_get", "id": "getter", "x": 600, "y": 300,
                         "fields": { "VAR": { "id": "w" } } });
    browser.open_project(
        "Switch",
        &json!({
            "blocks": { "languageVersion": 0, "blocks": [switch, getter] },
            "variables": [
                { "name": "word", "id": "w", "type": "String" },
                { "name": "num", "id": "n", "type": "Number" },
            ],
        }),
    );
    let kind = |want: &str| {
        browser.wait_for(&format!(
            "return Blockly.getMainWorkspace().getBlockById('sw').saveExtraState().type === {}",
            json!(want)
        ));
    };
    drop_into(&browser, "getter", "sw", "VALUE");
    kind("String");
    assert_eq!(cases(&browser), json!(["1"]));
    // Picking another variable in the block that is already there changes the cases too.
    browser.run("Blockly.getMainWorkspace().getBlockById('getter').getField('VAR').setValue('n');");
    kind("Number");
    assert_eq!(cases(&browser), json!([1]));
    browser.run("Blockly.getMainWorkspace().getBlockById('getter').getField('VAR').setValue('w');");
    kind("String");
    // Undo takes back the variable and the cases' type together.
    browser.run("Blockly.getMainWorkspace().undo(false);");
    kind("Number");
    assert_eq!(
        browser.run(
            "return Blockly.getMainWorkspace().getBlockById('getter').getField('VAR').getValue();"
        ),
        json!("n")
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_number_case_is_a_pill_and_keeps_a_decimal_typed_in_it() {
    let browser = fresh_switch(false);
    add(&browser);
    add_default(&browser);
    let spot = browser.run(
        "await Blockly.renderManagement.finishQueuedRenders();
         const box = Blockly.getMainWorkspace().getBlockById('sw').getField('CASE1').getSvgRoot().getBoundingClientRect();
         return [Math.round(box.left + box.width / 2), Math.round(box.top + box.height / 2)];",
    );
    browser.click_at((spot[0].as_i64().unwrap(), spot[1].as_i64().unwrap()));
    browser.wait_for("return Blockly.WidgetDiv.isVisible();");
    browser.run(
        "const input = document.activeElement;
         input.value = '2.5';
         input.dispatchEvent(new Event('input', { bubbles: true }));",
    );
    browser.keys("\u{E007}");
    browser.wait_for("return !Blockly.WidgetDiv.isVisible();");
    assert_eq!(cases(&browser), json!([1, 2.5]));
    // A one-digit case is wider than it is tall, like a number block.
    let size = browser.run(
        "await Blockly.renderManagement.finishQueuedRenders();
         const size = Blockly.getMainWorkspace().getBlockById('sw').getField('CASE0').getSize();
         return [size.width, size.height];",
    );
    let (width, height) = (size[0].as_f64().unwrap(), size[1].as_f64().unwrap());
    assert!(width >= height * 1.3, "{size}");
}
