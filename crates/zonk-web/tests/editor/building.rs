//! Building with blocks, and keeping every change.

use serde_json::{Value as Json, json};

use crate::{browser::Browser, debugging::right_click, light, number, started, wait};

const CTRL: char = '\u{e009}';
const SHIFT: char = '\u{e008}';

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
fn a_save_the_pi_refuses_says_why_until_a_save_works() {
    let browser = Browser::logged_in();
    let id = browser.open_project("Huge", &started(&[light("light", "on")]));
    let note = "Blockly.getMainWorkspace().getBlockById('light').setCommentText";
    browser.run(&format!("{note}('x'.repeat(1_200_000))"));
    browser.wait_for_words("This project is too big for me. Try splitting it into two projects.");
    browser.wait_for("return document.querySelector('#saved').textContent === 'Not saved yet.'");
    browser.take_picture("too-big");
    assert!(!browser.saved_text(&id).contains("xxx"));
    browser.run(&format!("{note}(null)"));
    browser.wait_for("return document.querySelector('#saved').textContent === 'Saved'");
    assert_eq!(
        browser.run("return document.querySelector('#notices [data-key=\"not-saved\"]')"),
        Json::Null
    );
    assert!(browser.saved(&id).to_string().contains("\"on\""));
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
fn a_when_block_s_limit_stays_inside_the_range_of_the_unit_picked() {
    let browser = Browser::logged_in();
    let closer = |unit: &str, y: u32| {
        json!({
            "type": "mod:distance:when_closer", "id": unit, "x": 40, "y": y,
            "fields": { "SOCKET": "D22", "LIMIT": 300, "UNIT": unit },
        })
    };
    let workspace = json!({ "blocks": { "languageVersion": 0, "blocks": [
        closer("cm", 40),
        closer("in", 200),
    ] } });
    let id = browser.open_project("Parking", &workspace);
    let limit = |id: &str| {
        browser.run(&format!(
            "return Blockly.getMainWorkspace().getBlockById('{id}').getField('LIMIT').getValue()"
        ))
    };
    assert_eq!(limit("cm"), 300, "300 cm is inside the range");
    assert_eq!(limit("in"), 137.8, "a saved block shows what will run");
    assert_eq!(
        browser.run("return document.body.innerText.includes('damaged')"),
        false,
        "moving a saved number inside doesn't make the project look damaged"
    );
    browser.run("Blockly.getMainWorkspace().getBlockById('cm').getField('UNIT').showEditor()");
    browser.press("inches");
    browser.wait_for(
        "return Blockly.getMainWorkspace().getBlockById('cm').getField('UNIT').getValue() === 'in'",
    );
    assert_eq!(limit("cm"), 137.8, "350 cm is about 137.8 inches");
    browser.run("Blockly.getMainWorkspace().getBlockById('cm').getField('LIMIT').setValue(300)");
    assert_eq!(
        limit("cm"),
        137.8,
        "a number past the end in inches moves to it"
    );
    browser.run("Blockly.getMainWorkspace().getBlockById('cm').getField('UNIT').showEditor()");
    browser.press("cm");
    browser.wait_for(
        "return Blockly.getMainWorkspace().getBlockById('cm').getField('UNIT').getValue() === 'cm'",
    );
    assert_eq!(
        limit("cm"),
        137.8,
        "a number inside the range stays as it is"
    );
    browser.run("Blockly.getMainWorkspace().getBlockById('cm').getField('LIMIT').setValue(300)");
    assert_eq!(limit("cm"), 300, "300 fits in cm again");
    browser.run("Blockly.getMainWorkspace().getBlockById('cm').getField('LIMIT').setValue(400)");
    assert_eq!(limit("cm"), 350, "the sensor reads only to 350 cm");
    browser.until("the limits are saved", || {
        let saved = browser.saved(&id);
        let blocks = saved["blocks"]["blocks"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let fields = |id: &str| {
            blocks
                .iter()
                .find(|block| block["id"] == id)
                .map(|block| block["fields"].clone())
        };
        fields("cm") == Some(json!({ "SOCKET": "D22", "LIMIT": 350, "UNIT": "cm" }))
            && fields("in").is_some_and(|fields| fields["LIMIT"] == 137.8)
    });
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

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_size_changed_just_before_a_scroll_is_remembered_too() {
    let browser = Browser::logged_in();
    let id = browser.open_project("Size", &started(&[wait("wait", 1.0)]));
    // Blockly tells the page about a zoom and a scroll right after it together, as one change
    // that starts and ends at the new size, as a quick pinch and then a swipe make.
    browser.run(
        "const workspace = Blockly.getMainWorkspace();
         workspace.addChangeListener((event) => {
             if (event.type === Blockly.Events.VIEWPORT_CHANGE) window.toldOfZoom = true;
         });
         workspace.setScale(1.5);
         workspace.scroll(workspace.scrollX, workspace.scrollY - 40);",
    );
    browser.wait_for("return window.toldOfZoom === true");
    assert_eq!(
        browser.run("return localStorage.getItem('zonk:size')"),
        "1.5"
    );
    browser.reopen(&id);
    assert_eq!(
        browser.run("return Blockly.getMainWorkspace().getScale()"),
        1.5
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_center_button_fits_every_block_on_the_screen() {
    // Whether every block is wholly inside the part of the page that shows the blocks.
    const ALL_IN_VIEW: &str = "
        const workspace = Blockly.getMainWorkspace();
        const view = workspace.getParentSvg().getBoundingClientRect();
        const left = view.left + workspace.getToolbox().getWidth();
        return workspace.getAllBlocks(false).every((block) => {
            const box = block.pathObject.svgPath.getBoundingClientRect();
            return box.left >= left && box.right <= view.right && box.top >= view.top && box.bottom <= view.bottom;
        });";
    const SCALE: &str = "return Blockly.getMainWorkspace().getScale();";
    let button = |browser: &Browser| {
        let middle = browser.run(
            // The button's group is as big as the whole picture its icon is cut from, so its
            // outline is measured, which is the size of what a person sees.
            "const box = document.querySelector('.blocklyZoomReset .blocklyFocusRing').getBoundingClientRect();
             return [Math.round(box.left + box.width / 2), Math.round(box.top + box.height / 2)];",
        );
        (middle[0].as_i64().unwrap(), middle[1].as_i64().unwrap())
    };
    let browser = Browser::logged_in_calm();
    // Sixteen blocks in one stack are taller than the screen.
    let many: Vec<Json> = (0..16).map(|at| wait(&format!("wait{at}"), 1.0)).collect();
    browser.open_project("Tall", &started(&many));
    assert_eq!(browser.run(SCALE), 1);
    assert_eq!(
        browser.run(ALL_IN_VIEW),
        false,
        "the stack starts too tall to see"
    );
    browser.click_at(button(&browser));
    browser.wait_for(ALL_IN_VIEW);
    let small = browser.run(SCALE).as_f64().unwrap();
    assert!(
        (0.5..1.0).contains(&small),
        "the blocks shrank to fit: {small}"
    );

    // Blocks that were made bigger, and moved out of sight, come back, and the keyboard works too.
    browser.run(
        "const workspace = Blockly.getMainWorkspace();
         workspace.setScale(2);
         workspace.scroll(-3000, -3000);",
    );
    assert_eq!(browser.run(ALL_IN_VIEW), false);
    browser.run("document.querySelector('.blocklyZoomReset').focus();");
    browser.keys("\u{e007}");
    browser.wait_for(ALL_IN_VIEW);
    assert_eq!(browser.run(SCALE).as_f64().unwrap(), small);

    // A few blocks fit as they are, so they go back to the size they start at, and no bigger.
    browser.open_project("Short", &started(&[wait("wait", 1.0)]));
    browser.run("Blockly.getMainWorkspace().setScale(0.5); Blockly.getMainWorkspace().scroll(-3000, -3000);");
    assert_eq!(browser.run(ALL_IN_VIEW), false);
    browser.click_at(button(&browser));
    browser.wait_for(ALL_IN_VIEW);
    assert_eq!(browser.run(SCALE), 1);
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn ctrl_and_the_wheel_zoom_the_blocks_around_the_pointer_and_not_the_page() {
    const NOW: &str = "
        const workspace = Blockly.getMainWorkspace();
        return {
            blocks: workspace.getScale(),
            drawer: workspace.getFlyout().getWorkspace().getScale(),
            page: window.devicePixelRatio,
            scroll: [Math.round(workspace.scrollX), Math.round(workspace.scrollY)],
        };";
    let browser = Browser::logged_in();
    let id = browser.open_project("Zoom", &started(&[wait("wait", 1.0)]));
    browser.open_drawer("Control");
    let before = browser.run(NOW);
    assert_eq!(before["blocks"], 1);
    let at = browser.spot("wait");
    let under = browser.run(&format!(
        "return !document.elementFromPoint({}, {}).closest('.blocklyFlyout');",
        at.0, at.1
    ));
    assert_eq!(under, true, "the open drawer doesn't cover the block");
    let place = |browser: &Browser| {
        browser.run(
            "const box = Blockly.getMainWorkspace().getBlockById('wait').pathObject.svgPath.getBoundingClientRect();
             return [box.left, box.top, box.width];",
        )
    };
    let was = place(&browser);
    // Ctrl and the wheel turned away zoom in, around the pointer: the spot under it stays put.
    browser.wheel(at, -100, Some(CTRL));
    browser.wait_for("return Blockly.getMainWorkspace().getScale() > 1");
    let after = browser.run(NOW);
    let bigger = after["blocks"].as_f64().unwrap();
    assert!(
        (bigger - 1.2).abs() < 1e-9,
        "one turn is one step, as the + button takes: {bigger}"
    );
    assert_eq!(
        after["page"], before["page"],
        "the page itself doesn't zoom"
    );
    assert_eq!(after["drawer"], 1, "the drawer keeps its own size");
    let now = place(&browser);
    let grew = now[2].as_f64().unwrap() / was[2].as_f64().unwrap();
    assert!(
        (grew - bigger).abs() < 0.05,
        "the block grew with the zoom: {grew}"
    );
    for side in 0..2 {
        let pointer = [at.0, at.1][side] as f64;
        let (old, new) = (was[side].as_f64().unwrap(), now[side].as_f64().unwrap());
        assert!(
            ((pointer - new) - (pointer - old) * bigger).abs() < 3.0,
            "the block moved away from the pointer as much as it grew: {old} to {new}"
        );
    }
    browser.wait_for(&format!(
        "return localStorage.getItem('zonk:size') === '{bigger}'"
    ));
    // Turned toward the person, they zoom out again. A small move, as a pinch makes, zooms a
    // little.
    browser.wheel(at, 100, Some(CTRL));
    browser.wait_for("return Math.abs(Blockly.getMainWorkspace().getScale() - 1) < 1e-9");
    browser.wheel(at, -10, Some(CTRL));
    browser.wait_for("return Blockly.getMainWorkspace().getScale() > 1");
    let little = browser.run(NOW)["blocks"].as_f64().unwrap();
    assert!(little < 1.05, "a small move zooms a little: {little}");
    assert_eq!(browser.run(NOW)["page"], before["page"]);
    // The wheel alone still scrolls, and doesn't zoom.
    let still = browser.run(NOW);
    browser.wheel(at, 100, None);
    browser.wait_for(&format!(
        "return Math.round(Blockly.getMainWorkspace().scrollY) !== {};",
        still["scroll"][1]
    ));
    assert_eq!(browser.run(NOW)["blocks"], still["blocks"]);
    // With Shift, it scrolls left and right.
    let upright = browser.run(NOW);
    browser.wheel(at, 100, Some(SHIFT));
    browser.wait_for(&format!(
        "return Math.round(Blockly.getMainWorkspace().scrollX) !== {};",
        upright["scroll"][0]
    ));
    let sideways = browser.run(NOW);
    assert_eq!(
        sideways["scroll"][1], upright["scroll"][1],
        "it doesn't scroll up or down too"
    );
    assert_eq!(sideways["blocks"], upright["blocks"]);
    // Over the drawer, Ctrl and the wheel change nothing's size.
    browser.open_drawer("Lights");
    let drawer = browser.run(
        "const box = Blockly.getMainWorkspace().getFlyout().svgGroup_.getBoundingClientRect();
         return [Math.round(box.left + box.width / 2), Math.round(box.top + 150)];",
    );
    let over = (drawer[0].as_i64().unwrap(), drawer[1].as_i64().unwrap());
    browser.wheel(over, -100, Some(CTRL));
    let then = browser.run(NOW);
    assert_eq!(then["blocks"], still["blocks"]);
    assert_eq!(then["drawer"], 1);
    assert_eq!(then["page"], before["page"]);
    // The size is kept for the next time.
    browser.wait_for(&format!(
        "return localStorage.getItem('zonk:size') === '{}'",
        still["blocks"]
    ));
    browser.reopen(&id);
    assert_eq!(browser.run(NOW)["blocks"], still["blocks"]);
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn every_drawer_shows_its_icon_on_its_own_color() {
    for dark in [false, true] {
        let browser = Browser::logged_in_with(dark);
        browser.open_project("Icons", &started(&[wait("wait", 1.0)]));
        browser.open_drawer("Sound");
        let rows = browser.run(
            "const resolve = (value) => {
                 const probe = document.createElement('span');
                 probe.style.color = value;
                 document.body.append(probe);
                 const color = getComputedStyle(probe).color;
                 probe.remove();
                 return color;
             };
             return [...document.querySelectorAll('.blocklyToolboxCategory')].map((row) => {
                 const icon = row.querySelector('.zonk-drawer-icon');
                 const drawer = [...icon.classList].find((name) => name.startsWith('zonk-icon-')).slice(10);
                 const style = getComputedStyle(icon);
                 const mark = getComputedStyle(icon, '::before');
                 const box = icon.getBoundingClientRect();
                 const bright = !!row.closest('.is-bright');
                 const picked = !!row.closest('.blocklyToolboxSelected');
                 return {
                     drawer,
                     seen: icon.checkVisibility({ visibilityProperty: true, opacityProperty: true }),
                     size: [Math.round(box.width), Math.round(box.height)],
                     edge: Math.round(box.left - row.closest('.blocklyToolbox').getBoundingClientRect().left),
                     color: style.backgroundColor === resolve(`var(--cat-${drawer})`),
                     words: style.color === resolve(bright ? 'var(--on-bright)' : 'var(--on-deep)'),
                     mask: mark.maskImage.includes(`/brand/icons/drawers/${drawer}.svg`),
                     glyph: [mark.display, mark.width, mark.height],
                     middle: [mark.marginLeft, mark.marginRight].every((gap) => parseFloat(gap) === (icon.clientWidth - parseFloat(mark.width)) / 2)
                         && parseFloat(mark.marginTop) === (icon.clientHeight - parseFloat(mark.height)) / 2,
                     stripe: getComputedStyle(row).borderLeftWidth,
                     ring: picked ? style.borderTopColor === style.color : style.borderTopColor === 'rgba(0, 0, 0, 0)',
                 };
             });",
        );
        let rows = rows.as_array().unwrap();
        assert_eq!(rows.len(), 12);
        for row in rows {
            assert_eq!(
                row,
                &json!({
                    "drawer": row["drawer"], "seen": true, "size": [28, 28], "edge": 8, "color": true, "words": true,
                    "mask": true, "glyph": ["block", "20px", "20px"], "middle": true,
                    "stripe": "0px", "ring": true,
                }),
                "the badge sits a little way in from the edge, has the drawer's color, the words' color for it, its icon drawn in its middle, no stripe beside it, and a ring when picked"
            );
        }
        // Every icon is there to be shown.
        let loaded = browser.run(
            "const drawers = [...document.querySelectorAll('.zonk-drawer-icon')]
                 .map((icon) => [...icon.classList].find((name) => name.startsWith('zonk-icon-')).slice(10));
             const answers = await Promise.all(drawers.map((drawer) => fetch(`/brand/icons/drawers/${drawer}.svg`)));
             return answers.every((answer) => answer.ok && answer.headers.get('content-type').startsWith('image/svg+xml'));",
        );
        assert_eq!(loaded, true);
        browser.take_picture(if dark {
            "drawer-icons-dark"
        } else {
            "drawer-icons"
        });
    }
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn every_part_block_shows_its_icon_in_the_color_of_its_words() {
    for dark in [false, true] {
        let browser = Browser::logged_in_with(dark);
        browser.open_project("Parts", &started(&[wait("wait", 1.0)]));
        let blocks = browser.run(
            "const { blocks } = await (await fetch('/api/blocks')).json();
             const workspace = Blockly.getMainWorkspace();
             const parts = blocks.filter((definition) => definition.zonk_icon);
             const height = (type) => {
                 const block = workspace.newBlock(type);
                 block.initSvg();
                 block.render();
                 const tall = Math.round(block.getHeightWidth().height);
                 return [block, tall];
             };
             const found = [];
             for (const definition of parts) {
                 const { zonk_icon, ...plain } = definition;
                 Blockly.defineBlocksWithJsonArray([{ ...plain, type: `${definition.type}_plain` }]);
                 const [block, tall] = height(definition.type);
                 const [without, plainTall] = height(`${definition.type}_plain`);
                 const root = block.getSvgRoot();
                 const part = root.querySelector(':scope > g.zonk-part');
                 const words = root.querySelector(':scope > g > text.blocklyText');
                 const icon = part?.querySelector('.zonk-part-icon');
                 const line = part?.querySelector('.zonk-part-line');
                 const mask = part?.querySelector('mask');
                 const image = mask?.querySelector('image');
                 const answer = await fetch(image?.getAttribute('href'));
                 const left = (field) => field.getSvgRoot().transform.baseVal.consolidate().matrix.e;
                 found.push({
                     type: definition.type,
                     first: block.inputList[0].fieldRow[0].constructor.name,
                     before: !!part && part.getBBox && part.getBoundingClientRect().right <= words.getBoundingClientRect().left,
                     icon: image?.getAttribute('href') === zonk_icon && answer.ok,
                     alpha: !!mask && getComputedStyle(mask).maskType === 'alpha',
                     masked: icon?.getAttribute('mask') === `url(#${mask?.id})`,
                     color: !!icon && getComputedStyle(icon).fill === getComputedStyle(words).fill,
                     line: !!line && getComputedStyle(line).fill === getComputedStyle(words).fill,
                     taller: tall - plainTall,
                     start: left(block.inputList[0].fieldRow[0]) === left(without.inputList[0].fieldRow[0]),
                     read: block.inputList[0].fieldRow[0].getText(),
                     saved: Object.keys(Blockly.serialization.blocks.save(block).fields ?? {})
                         .every((name) => without.getField(name)),
                 });
                 block.dispose();
                 without.dispose();
             }
             return found;",
        );
        let blocks = blocks.as_array().unwrap();
        assert_eq!(blocks.len(), 44, "every part's block");
        for block in blocks {
            assert_eq!(
                block,
                &json!({
                    "type": block["type"], "first": "FieldPart", "before": true, "icon": true,
                    "alpha": true, "masked": true, "color": true, "line": true, "taller": 0, "start": true,
                    "read": "", "saved": true,
                }),
                "the icon comes first, where the words would start, in their color, with a line \
                 before them, and changes nothing else"
            );
        }
        for drawer in ["Events", "Sensors", "Sound"] {
            browser.open_drawer(drawer);
            // Different ids, so each block's icon is its own.
            let ids = browser.run(
                "const ids = [...document.querySelectorAll('.zonk-part mask')].map((mask) => mask.id);
                 return ids.length > 1 && new Set(ids).size === ids.length;",
            );
            assert_eq!(ids, true);
            browser.take_picture(&format!(
                "part-icons-{}{}",
                drawer.to_lowercase(),
                if dark { "-dark" } else { "" }
            ));
        }
    }
}

/// The words on the open menu's delete item, without its shortcut key. Closes the menu.
fn delete_words(browser: &Browser) -> String {
    browser.wait_for("return !!document.querySelector('.blocklyMenu');");
    let words = browser.run(
        "return [...document.querySelectorAll('.blocklyMenuItem')]
             .map((item) => (item.querySelector('.blocklyShortcutContainer > span:first-child') ?? item)
                 .textContent.trim())
             .find((words) => words.startsWith('Delete'));",
    );
    browser.keys("\u{e00c}");
    browser.wait_for("return !document.querySelector('.blocklyMenu')?.checkVisibility();");
    words.as_str().unwrap().to_owned()
}

/// The blocks a kid can see in the workspace: not the numbers in spaces, which are part of
/// the block they sit in.
fn blocks_seen(browser: &Browser) -> Vec<String> {
    let ids = browser.run(
        "return Blockly.getMainWorkspace().getAllBlocks(true)
             .filter((block) => !block.isShadow()).map((block) => block.id).sort();",
    );
    serde_json::from_value(ids).unwrap()
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn delete_counts_the_blocks_it_takes_away() {
    let browser = Browser::logged_in();
    let sum = json!({
        "type": "zonk_math", "id": "sum", "fields": { "OP": "plus" },
        "inputs": { "A": number("two", 2.0), "B": number("three", 3.0) },
    });
    let set = json!({
        "type": "variables_set", "id": "set", "fields": { "VAR": { "id": "c" } },
        "inputs": { "VALUE": { "block": sum } },
    });
    let mut inside = light("one", "on");
    inside["next"] = json!({ "block": wait("pause", 1.0) });
    let repeat = json!({
        "type": "zonk_repeat", "id": "again",
        "inputs": { "TIMES": number("times", 3.0), "DO": { "block": inside } },
    });
    let mut project = started(&[set, repeat, light("last", "off")]);
    project["variables"] = json!([{ "id": "c", "name": "count", "type": "Number" }]);
    browser.open_project("Delete", &project);
    // A block takes away itself and the blocks in its spaces, and the stack under it closes
    // up. An event block has nothing to close up onto, so its whole stack goes with it.
    for (block, words) in [
        ("top", "Delete 7 blocks"),
        ("set", "Delete 2 blocks"),
        ("sum", "Delete block"),
        ("again", "Delete 3 blocks"),
        ("one", "Delete block"),
        ("pause", "Delete block"),
        ("last", "Delete block"),
    ] {
        right_click(&browser, block);
        assert_eq!(delete_words(&browser), words, "{block}");
    }
    // The workspace's own menu counts every block.
    workspace_menu(&browser);
    assert_eq!(delete_words(&browser), "Delete 7 blocks");
    // What goes is what the menu said.
    right_click(&browser, "again");
    browser.press("Delete 3 blocks");
    browser.until("the loop is gone", || blocks_seen(&browser).len() == 4);
    assert_eq!(blocks_seen(&browser), ["last", "set", "sum", "top"]);
    assert_eq!(
        browser.run("return Blockly.getMainWorkspace().getBlockById('set').getNextBlock().id;"),
        json!("last")
    );
    // Deleting everything asks first, with the same count, and comes back in one undo.
    workspace_menu(&browser);
    browser.press("Delete 4 blocks");
    browser.wait_for("return document.querySelector('dialog[open]')?.textContent.includes('Delete all 4 blocks?');");
    browser.press("Yes");
    browser.until("the workspace is empty", || {
        blocks_seen(&browser).is_empty()
    });
    browser.press("Undo");
    browser.until("everything is back", || blocks_seen(&browser).len() == 4);
    right_click(&browser, "top");
    browser.press("Delete 4 blocks");
    browser.until("the stack is gone", || blocks_seen(&browser).is_empty());
}

/// Opens the workspace's own menu, away from the blocks.
fn workspace_menu(browser: &Browser) {
    browser.run(
        "const box = document.querySelector('.blocklySvg').getBoundingClientRect();
         Blockly.getMainWorkspace().showContextMenu(new PointerEvent('contextmenu',
             { bubbles: true, clientX: box.right - 200, clientY: box.bottom - 200, button: 2 }));",
    );
    browser.wait_for("return !!document.querySelector('.blocklyMenu');");
}

/// Makes a second block area on the page, with a stack of its own, and keeps it as
/// `window.second`. The first is the project's own.
const SECOND_AREA: &str = r"
    const Blocks = document.querySelector('#blocks').zonkBlocks.constructor;
    const list = await fetch('/api/blocks').then((reply) => reply.json());
    const box = document.createElement('div');
    box.id = 'second-area';
    box.style.cssText = 'position:fixed;right:0;bottom:0;width:520px;height:420px;z-index:50';
    document.body.append(box);
    const second = new Blocks(box, list, { changed() {}, openTune() {}, refused() {} });
    const areas = Blockly.Workspace.getAll().filter((area) => area.rendered && !area.isFlyout);
    window.first = areas.find((area) => !box.contains(area.getInjectionDiv()));
    window.secondArea = areas.find((area) => box.contains(area.getInjectionDiv()));
    Blockly.serialization.workspaces.load({ blocks: { blocks: [{
        type: 'zonk_when_started', id: 'top2', x: 20, y: 20,
        next: { block: { type: 'zonk_wait', id: 'wait2', inputs: { SECONDS: { shadow:
            { type: 'zonk_number', id: 'n2', fields: { NUM: 2 } } } } } },
    }] } }, window.secondArea);
    window.second = second;
    window.signs = () => {
        const all = [...document.querySelectorAll('.zonk-breakpoint-sign')];
        const inSecond = all.filter((sign) => box.contains(sign)).length;
        return [all.length - inSecond, inSecond];
    };
    window.kindsIn = (area) => area.getAllBlocks(false).filter((block) => !block.isShadow())
        .map((block) => block.type).sort();
    window.shortcut = (name, area) => {
        const found = Blockly.ShortcutRegistry.registry.getRegistry()[name];
        return found.callback(area, new KeyboardEvent('keydown'), found);
    };
";

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn with_two_block_areas_a_breakpoint_a_copy_and_a_paste_each_act_on_the_right_one() {
    let browser = Browser::logged_in();
    browser.open_project("Two", &started(&[light("light", "on")]));
    browser.run(SECOND_AREA);
    assert_eq!(browser.run("return signs()"), json!([0, 0]));

    // A breakpoint goes on the block it was asked for, in that block's own area.
    let breakpoint = "const item = Blockly.ContextMenuRegistry.registry.getItem('zonkBreakpoint');";
    let shown = browser.run(&format!(
        "{breakpoint} const block = secondArea.getBlockById('wait2');
         const shown = [item.preconditionFn({{ block }}), item.displayText({{ block }})];
         item.callback({{ block }});
         return [...shown, item.displayText({{ block }})];"
    ));
    assert_eq!(
        shown,
        json!(["enabled", "Add breakpoint", "Remove breakpoint"])
    );
    browser.wait_for("return signs().join() === '0,1'");
    assert_eq!(
        browser.run("return [...second.breakpoints]"),
        json!(["wait2"])
    );
    browser.run(&format!(
        "{breakpoint} item.callback({{ block: first.getBlockById('light') }});"
    ));
    browser.wait_for("return signs().join() === '1,1'");
    assert_eq!(
        browser.run("return [...second.breakpoints]"),
        json!(["wait2"])
    );

    // A copy is taken from the area it was made in, and a paste lands in the area it was made in.
    let copied = browser.run(
        "Blockly.common.setSelected(secondArea.getBlockById('wait2'));
         return shortcut('copy', secondArea);",
    );
    assert_eq!(copied, true);
    assert_eq!(browser.run("return shortcut('paste', secondArea)"), true);
    let light = "mod:led_button:set_light";
    let both = "return [kindsIn(first), kindsIn(secondArea)]";
    assert_eq!(
        browser.run(both),
        json!([
            [light, "zonk_when_started"],
            ["zonk_wait", "zonk_wait", "zonk_when_started"]
        ])
    );
    assert_eq!(browser.run("return shortcut('paste', first)"), true);
    assert_eq!(
        browser.run(both),
        json!([
            [light, "zonk_wait", "zonk_when_started"],
            ["zonk_wait", "zonk_wait", "zonk_when_started"]
        ])
    );
    // A copy asked for in one area doesn't take the block that is chosen in the other.
    let other = browser.run(
        "Blockly.common.setSelected(first.getBlockById('light'));
         const taken = shortcut('copy', first);
         shortcut('paste', secondArea);
         return taken;",
    );
    assert_eq!(other, true);
    assert_eq!(
        browser.run(both),
        json!([
            [light, "zonk_wait", "zonk_when_started"],
            [light, "zonk_wait", "zonk_wait", "zonk_when_started"]
        ])
    );
}
