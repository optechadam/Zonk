//! Building with blocks, and keeping every change.

use serde_json::{Value as Json, json};

use crate::{browser::Browser, light, started, wait};

const CTRL: char = '\u{e009}';

fn kinds(workspace: &Json) -> Vec<String> {
    let mut found = Vec::new();
    let mut waiting: Vec<Json> = workspace["blocks"]["blocks"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    while let Some(block) = waiting.pop() {
        found.push(block["type"].as_str().unwrap().to_owned());
        if !block["next"].is_null() {
            waiting.push(block["next"]["block"].clone());
        }
    }
    found
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn blocks_are_dragged_out_of_drawers_and_snap_together() {
    let browser = Browser::logged_in();
    let id = browser.open_project("Doorbell", &json!({}));
    browser.open_drawer("Events");
    browser.drag_out("zonk_when_started", (800, 300));
    browser.wait_for("return Blockly.getMainWorkspace().getAllBlocks().length === 1");
    let top = browser.run("return Blockly.getMainWorkspace().getTopBlocks()[0].id");
    let (x, y) = browser.spot(top.as_str().unwrap());
    browser.open_drawer("Lights");
    browser.drag_out("mod:led_button:set_light", (x + 8, y + 60));
    browser.take_picture("snapped");
    let wanted = ["zonk_when_started", "mod:led_button:set_light"];
    browser.until("both are saved together", || {
        kinds(&browser.saved(&id)) == wanted
    });
    browser.wait_for("return document.querySelector('#saved').textContent === 'Saved'");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_change_can_be_undone_and_done_again() {
    let browser = Browser::logged_in();
    browser.open_project("Undo", &started(&[light("light", "on")]));
    let state = "return Blockly.getMainWorkspace().getBlockById('light')?.getFieldValue('STATE')";
    // Opening a project isn't a change, so there is nothing to undo.
    browser.press("Undo");
    assert_eq!(browser.run(state), "on");
    browser.run("Blockly.getMainWorkspace().getBlockById('light').setFieldValue('off', 'STATE')");
    browser.run("await new Promise((done) => setTimeout(done, 100))");
    browser.press("Undo");
    browser.wait_for(&format!("{state} === 'on'"));
    browser.press("Redo");
    browser.wait_for(&format!("{state} === 'off'"));
    browser.choose("light");
    browser.keys(&format!("{CTRL}z"));
    browser.wait_for(&format!("{state} === 'on'"));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_copied_stack_can_be_pasted_in_another_project() {
    let browser = Browser::logged_in();
    let mut tune = json!({
        "type": "mod:buzzer:play_tune", "id": "tune", "fields": { "TUNE": "t1", "SOCKET": "D5" },
    });
    tune["next"] = json!({ "block": light("light", "on") });
    let mut made = started(&[wait("wait", 1.0), tune]);
    made["zonk_tunes"] = json!([{ "id": "t1", "name": "chorus", "notes": "E4:1" }]);
    browser.open_project("First", &made);
    browser.choose("wait");
    browser.keys(&format!("{CTRL}c"));
    let other = browser.open_project("Second", &json!({}));
    browser.run("Blockly.getFocusManager().focusTree(Blockly.getMainWorkspace())");
    browser.keys(&format!("{CTRL}v"));
    let wanted = [
        "zonk_wait",
        "mod:buzzer:play_tune",
        "mod:led_button:set_light",
    ];
    browser.until("the whole stack came", || {
        kinds(&browser.saved(&other)) == wanted
    });
    // Its tune came along.
    assert_eq!(browser.saved(&other)["zonk_tunes"][0]["name"], "chorus");
    browser.press("Undo");
    browser.wait_for("return Blockly.getMainWorkspace().getAllBlocks().length === 0");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn cut_and_duplicate_take_everything_below() {
    let browser = Browser::logged_in();
    let blocks = [light("one", "on"), wait("two", 1.0), light("three", "off")];
    let id = browser.open_project("Cut", &started(&blocks));
    browser.choose("two");
    browser.keys("d");
    browser.until("there are two stacks", || {
        browser.saved(&id)["blocks"]["blocks"]
            .as_array()
            .is_some_and(|tops| tops.len() == 2)
    });
    browser.choose("one");
    browser.keys(&format!("{CTRL}x"));
    browser.until("only the top and the copy are left", || {
        let mut kinds = kinds(&browser.saved(&id));
        kinds.sort();
        kinds == ["mod:led_button:set_light", "zonk_wait", "zonk_when_started"]
    });
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn changes_survive_losing_the_pi_and_closing_the_page() {
    let browser = Browser::logged_in();
    let id = browser.open_project("Offline", &started(&[light("light", "on")]));
    browser.cut_off();
    browser.run("Blockly.getMainWorkspace().getBlockById('light').setFieldValue('off', 'STATE')");
    browser.wait_for_words("I can't reach the Pi, so I'll keep trying");
    browser.take_picture("offline");
    assert!(browser.saved(&id).to_string().contains("\"on\""));
    browser.reopen(&id);
    browser.until("the change arrives", || {
        browser.saved(&id).to_string().contains("\"off\"")
    });
    assert_eq!(
        browser
            .run("return Blockly.getMainWorkspace().getBlockById('light').getFieldValue('STATE')"),
        "off"
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn variables_and_messages_get_names() {
    let browser = Browser::logged_in();
    let id = browser.open_project("Names", &json!({}));
    browser.open_drawer("Variables");
    browser.take_picture("variables");
    let button = browser.run(
        "const box = document.querySelector('.blocklyFlyoutButton').getBoundingClientRect();
         return [Math.round(box.left + 20), Math.round(box.top + 20)];",
    );
    let button = (button[0].as_i64().unwrap(), button[1].as_i64().unwrap());
    browser.drag(button, button);
    browser.wait_for("return document.querySelector('#variable-name')?.value === 'num'");
    browser.run("document.querySelector('#variable-name').value = ''");
    browser.type_in("#variable-name", "points\u{e007}");
    browser.until("the variable is saved", || {
        let saved = browser.saved(&id);
        saved["variables"][0]["name"] == "points" && saved["variables"][0]["type"] == "Number"
    });
    browser.open_drawer("Events");
    browser.drag_out("zonk_broadcast", (800, 300));
    browser.wait_for("return Blockly.getMainWorkspace().getAllBlocks().length === 1");
    browser.run("Blockly.getMainWorkspace().getTopBlocks()[0].getField('MESSAGE').showEditor()");
    browser.take_picture("message-menu");
    browser.press("New message…");
    browser.type_in("#answer", "lights off\u{e007}");
    browser.wait_for(
        "return Blockly.getMainWorkspace().getTopBlocks()[0].getField('MESSAGE').getText() === 'lights off'",
    );
    browser.until("the message is saved", || {
        let saved = browser.saved(&id);
        let names = saved["variables"].as_array().cloned().unwrap_or_default();
        names
            .iter()
            .any(|one| one["name"] == "lights off" && one["type"] == "message")
    });
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn morse_code_has_buttons_and_shows_what_it_spells() {
    let browser = Browser::logged_in();
    let morse = json!({
        "type": "mod:led_button:flash_morse", "id": "morse",
        "fields": { "CODE": "... --- ...", "SOCKET": "D16" },
    });
    let id = browser.open_project("Morse", &started(&[morse]));
    let text = "return Blockly.getMainWorkspace().getBlockById('morse').getField('CODE').getText()";
    assert_eq!(browser.run(text), "... --- ... = SOS");
    browser.run("Blockly.getMainWorkspace().getBlockById('morse').getField('CODE').showEditor()");
    browser.wait_for_words("Spells: SOS");
    browser.take_picture("morse");
    browser.press("Next word");
    browser.press("Dash");
    browser.press("Dot");
    browser.wait_for_words("Spells: SOS N");
    browser.keys("\u{e007}");
    browser.until("the code is saved", || {
        browser.saved(&id).to_string().contains("... --- .../-.")
    });
    browser.wait_for(&format!("{text} === '... --- .../-. = SOS N'"));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_drawer_can_be_kept_open() {
    const OPEN: &str = "return Blockly.getMainWorkspace().getFlyout().isVisible()";
    const COVERED: &str = "
        const drawer = document.querySelector('.blocklyToolboxFlyout').getBoundingClientRect();
        const top = Blockly.getMainWorkspace().getTopBlocks()[0].getSvgRoot().getBoundingClientRect();
        return top.left < drawer.right;";
    let browser = Browser::logged_in();
    let id = browser.open_project("Drawer", &started(&[wait("wait", 1.0)]));
    // By itself, the drawer closes after each block.
    browser.open_drawer("Lights");
    browser.drag_out("mod:led_button:set_light", (900, 500));
    browser.wait_for("return !Blockly.getMainWorkspace().getFlyout().isVisible()");

    browser.press("Keep open");
    browser.wait_for(OPEN);
    assert_eq!(browser.run(COVERED), false);
    browser.take_picture("kept-open");
    browser.open_drawer("Sound");
    browser.drag_out("mod:buzzer:play_note", (900, 350));
    browser.wait_for("return Blockly.getMainWorkspace().getTopBlocks().length === 3");
    assert_eq!(browser.run(OPEN), true);
    // Neither an empty spot nor the open drawer's own name closes it.
    browser.drag((1100, 650), (1100, 650));
    browser.click("[data-drawer]");
    assert_eq!(browser.run(OPEN), true);

    browser.until("the blocks are saved", || {
        browser.saved(&id)["blocks"]["blocks"]
            .as_array()
            .unwrap()
            .len()
            == 3
    });
    browser.reopen(&id);
    assert_eq!(browser.run(OPEN), true);
    browser.press("Keep open");
    browser.wait_for("return !Blockly.getMainWorkspace().getFlyout().isVisible()");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_size_is_remembered_and_the_drawer_keeps_its_own() {
    const SIZES: &str = "
        const workspace = Blockly.getMainWorkspace();
        return [workspace.getScale(), workspace.getFlyout().getWorkspace().getScale()]";
    let browser = Browser::logged_in();
    let id = browser.open_project("Size", &started(&[wait("wait", 1.0)]));
    browser.open_drawer("Lights");
    assert_eq!(browser.run(SIZES), json!([1, 1]));
    browser.run("Blockly.getMainWorkspace().setScale(1.5)");
    browser.wait_for("return localStorage.getItem('zonk:size') === '1.5'");
    browser.open_drawer("Lights");
    assert_eq!(browser.run(SIZES), json!([1.5, 1]));
    // A block goes where it is dropped, though it changes size on the way.
    browser.drag_out("mod:led_button:set_light", (900, 500));
    browser.wait_for("return Blockly.getMainWorkspace().getTopBlocks().length === 2");
    let light = browser.run(
        "const block = Blockly.getMainWorkspace().getTopBlocks().find((top) => top.type.startsWith('mod:'));
         const box = block.pathObject.svgPath.getBoundingClientRect();
         return box.left < 910 && box.right > 890 && box.top < 510 && box.bottom > 490;",
    );
    assert_eq!(light, true);
    browser.reopen(&id);
    browser.open_drawer("Lights");
    assert_eq!(browser.run(SIZES), json!([1.5, 1]));
}
