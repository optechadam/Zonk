//! The debugger on the right of the blocks: breakpoints from a block's menu, Pause, Step and
//! Continue, and what the variables hold.

use serde_json::{Value as Json, json};

use crate::{browser::Browser, light, lists, number, started, wait};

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
pub(crate) fn paused_on(browser: &Browser, id: &str) {
    browser.wait_for(&format!(
        "return document.querySelector('.zonk-paused')?.dataset.id === {};",
        json!(id)
    ));
}

/// Notes each request the page sends about a run, with when and from where, in `zonkAsked`, and
/// each change of what the debugger and the run's state say, with when, in `zonkSaw`.
fn note_what_the_page_asks(browser: &Browser) {
    browser.run(
        "window.zonkAsked = [];
         const fetched = window.fetch;
         window.fetch = (path, options) => {
             if (String(path).includes('/run')) {
                 window.zonkAsked.push([Math.round(performance.now()), options?.method, String(path),
                                        options?.body, new Error().stack]);
             }
             return fetched(path, options);
         };
         window.zonkSaw = [];
         for (const shown of [document.querySelector('.debug-state'), document.querySelector('#state')]) {
             const note = () => window.zonkSaw.push([Math.round(performance.now()), shown.textContent]);
             note();
             new MutationObserver(note).observe(shown, { childList: true, characterData: true, subtree: true });
         }",
    );
}

/// Runs part of a test. If it fails, first prints what the page asked and saw, and what the
/// lights were told, so a failure that is rare shows why it happened.
fn telling_why(browser: &Browser, part: impl FnOnce()) {
    if let Err(failure) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(part)) {
        let asked = browser.run(
            "return JSON.stringify({ asked: window.zonkAsked, saw: window.zonkSaw }, null, 1)",
        );
        eprintln!(
            "What the page asked and saw: {}\nThe lights were told: {:?}",
            asked.as_str().unwrap_or_default(),
            browser.board.told()
        );
        std::panic::resume_unwind(failure);
    }
}

pub(crate) fn panel_says(browser: &Browser, words: &str) {
    browser.wait_for(&format!(
        "const panel = document.querySelector('#debugger-panel');
         return !panel.hidden && panel.textContent.includes({});",
        json!(words)
    ));
}

/// Opens a block's menu, as a right-click does.
pub(crate) fn right_click(browser: &Browser, id: &str) {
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

/// Checks that each entry of a list in the debugger has the list's width to itself for its words,
/// with its buttons under them, so long words don't wrap into a narrow column.
fn entries_are_stacked(browser: &Browser, list: &str, count: usize) {
    let marks = browser.run(&format!(
        "return [...document.querySelectorAll('#debugger-panel {list} li:not(.is-empty)')].map((mark) => {{
             const words = mark.querySelector('.item').getBoundingClientRect();
             const whole = mark.getBoundingClientRect();
             const under = [...mark.querySelectorAll('button')]
                 .every((button) => button.getBoundingClientRect().top >= words.bottom);
             return [mark.querySelector('.item').textContent, under, whole.width - words.width < 1];
         }});"
    ));
    let marks = marks.as_array().unwrap();
    assert_eq!(marks.len(), count, "{marks:?}");
    for mark in marks {
        assert_eq!((&mark[1], &mark[2]), (&json!(true), &json!(true)), "{mark}");
    }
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
    note_what_the_page_asks(&browser);
    // Issue 242: once in a while on CI, the run goes on and finishes by itself after one Step.
    telling_why(&browser, || {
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
        panel_says(&browser, "Paused before: turn button light D16 off");
        paused_on(&browser, "second");
        assert_eq!(browser.board.told(), ["D16 on"], "one step did one block");
        // Half a second later, it must still be paused after one Step.
        std::thread::sleep(std::time::Duration::from_millis(500));
        let asked = browser
            .run("return window.zonkAsked.filter(([, , path]) => path.endsWith('/step')).length");
        assert_eq!(
            (asked, browser.board.told()),
            (json!(1), vec!["D16 on".to_owned()]),
            "one Step, and one block done"
        );
        browser.press("Continue");
        panel_says(&browser, "Not running.");
    });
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
    right_click(&browser, "set");
    browser.press("Add breakpoint");
    panel_says(&browser, "set count to");
    entries_are_stacked(&browser, ".debug-marks", 2);
    browser.run("const body = document.querySelector('#debugger-panel .debug-body'); body.scrollTop = body.scrollHeight;");
    browser.take_picture("debugger-breakpoints");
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
    panel_says(&browser, "Blockswhen started");
    entries_are_stacked(&browser, ".debug-now", 1);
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
    browser.press("Stop");
    browser.wait_for_words("Stopped.");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn step_offers_to_stop_a_project_that_has_a_socket_it_needs() {
    let browser = Browser::logged_in();
    let blocks = started(&[light("light", "on"), wait("wait", 600.0)]);
    browser.open_project("Alarm", &blocks);
    browser.click("#run");
    browser.wait_for("return document.querySelector('#state').textContent.startsWith('Running')");
    browser.open_project("Doorbell", &blocks);
    browser.wait_for_words("1 other project is running");
    browser.click("#debugger");
    panel_says(&browser, "Not running. Press Step");
    browser.press("Step");
    browser.wait_for_words("Alarm");
    // The same help ZONK! gives: stop the other project, and this one starts paused.
    browser.press("Stop that project");
    paused_on(&browser, "light");
    panel_says(&browser, "Paused before: turn button light D16 on");
    browser.wait_for("return !document.querySelector('#notices').textContent.includes('Alarm')");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn step_pressed_twice_starts_one_run_and_zonk_waits_for_it() {
    let browser = Browser::logged_in();
    browser.open_project("Lights", &started(&[light("first", "on")]));
    browser.click("#debugger");
    panel_says(&browser, "Not running. Press Step");
    // Each start reaches the Pi a second late, so there is time to press again before it answers.
    browser.run(
        "window.zonkStarts = 0;
         const fetched = window.fetch;
         window.fetch = async (path, options) => {
             if (options?.method === 'POST' && String(path).endsWith('/run')) {
                 window.zonkStarts += 1;
                 await new Promise((done) => setTimeout(done, 1000));
             }
             return fetched(path, options);
         };
         const step = [...document.querySelectorAll('#debugger-panel button')]
             .find((button) => button.textContent.trim() === 'Step');
         step.click();
         step.click();",
    );
    // While Step starts the project, ZONK! looks pressed, and pressing it starts nothing more.
    browser.wait_for("return document.querySelector('#run').classList.contains('is-starting');");
    browser.wait_for("return document.querySelector('#state').textContent === 'Starting';");
    browser.run("document.querySelector('#run').click();");
    paused_on(&browser, "first");
    browser.wait_for("return !document.querySelector('#run').classList.contains('is-starting');");
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(browser.run("return window.zonkStarts;"), json!(1));
    assert!(
        browser.board.told().is_empty(),
        "it is paused before the light"
    );
}

/// What the debugger says, which of its buttons are on, and how many blocks have the paused mark.
pub(crate) fn debugger_shows(browser: &Browser) -> Json {
    browser.run(
        "const panel = document.querySelector('#debugger-panel');
         return {
             state: panel.querySelector('.debug-state').textContent,
             on: [...panel.querySelectorAll('.debug-body > .row button')]
                 .filter((button) => !button.disabled).map((button) => button.textContent),
             timer: panel.querySelector('.debug-timer').textContent,
             paused: document.querySelectorAll('.zonk-paused').length,
         };",
    )
}

/// What the debugger shows while the Pi can't be reached: nothing about the run, and no button on.
pub(crate) fn away() -> Json {
    json!({
        "state": "I can't reach the Pi, so I can't tell what your project is doing. I'll keep trying.",
        "on": [],
        "timer": "I can't tell right now.",
        "paused": 0,
    })
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_debugger_says_nothing_about_the_run_when_the_pi_cant_be_reached() {
    let mut browser = Browser::logged_in();
    browser.open_project(
        "Away",
        &with_count(7.0, &[light("first", "on"), wait("wait", 600.0)]),
    );
    right_click(&browser, "first");
    browser.press("Add breakpoint");
    browser.click("#run");
    panel_says(&browser, "Stopped at a breakpoint. Paused before: ");
    paused_on(&browser, "first");
    browser.stop_zonk();
    browser.wait_for("return !!document.querySelector('[data-key=offline]')");
    assert_eq!(debugger_shows(&browser), away());
}

/// A stack with a "wait" block and a light, each a breakpoint.
fn two_breakpoints(dark: bool) -> Browser {
    let browser = Browser::logged_in_with(dark);
    browser.open_project(
        "Signs",
        &started(&[wait("wait", 1.0), light("first", "on")]),
    );
    browser.run(
        "const blocks = document.querySelector('#blocks').zonkBlocks;
         blocks.toggleBreakpoint('wait');
         blocks.toggleBreakpoint('first');",
    );
    browser.wait_for("return document.querySelectorAll('.zonk-breakpoint-sign').length === 2;");
    browser.run("await Blockly.renderManagement.finishQueuedRenders();");
    browser
}

/// A block's breakpoint sign, in the window: the box that takes presses, the drawn sign's box
/// and the size the block gives it, each as left, top, width and height.
fn sign_boxes(browser: &Browser, id: &str) -> Json {
    browser.run(&format!(
        "const box = (element) => {{
             const {{ left, top, width, height }} = element.getBoundingClientRect();
             return [left, top, width, height].map(Math.round);
         }};
         const block = Blockly.getMainWorkspace().getBlockById({});
         const sign = block.getSvgRoot().querySelector(':scope > .zonk-breakpoint-sign');
         const icon = block.getIcons().find((icon) => icon.svgRoot === sign);
         return {{ presses: box(sign), drawn: box(sign.querySelector('.zonk-sign-back')),
                  size: [icon.getSize().width, icon.getSize().height] }};",
        json!(id)
    ))
}

/// A spot in the window, as a number from a box.
fn at(boxed: &Json, index: usize) -> i64 {
    boxed[index].as_i64().unwrap()
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_breakpoint_sign_is_a_big_enough_target_and_looks_the_same() {
    for dark in [false, true] {
        let browser = two_breakpoints(dark);
        browser.take_picture(if dark {
            "breakpoint-signs-dark"
        } else {
            "breakpoint-signs"
        });
        for id in ["wait", "first"] {
            let boxes = sign_boxes(&browser, id);
            let (presses, drawn) = (&boxes["presses"], &boxes["drawn"]);
            assert!(
                at(presses, 2) >= 44 && at(presses, 3) >= 44,
                "{id}: {boxes}"
            );
            // The sign is drawn as small as before, and the block doesn't get bigger.
            assert_eq!(
                (&drawn[2], &drawn[3], &boxes["size"]),
                (&json!(22), &json!(22), &json!([22, 22])),
                "{id}"
            );
            // The target stays clear of the block's words, so they are pressed as before.
            let words = browser.run(&format!(
                "const block = Blockly.getMainWorkspace().getBlockById({});
                 return Math.round(block.inputList[0].fieldRow[0].getSvgRoot().getBoundingClientRect().left);",
                json!(id)
            ));
            assert!(
                at(presses, 0) + at(presses, 2) <= words.as_i64().unwrap(),
                "{id}: {boxes}, words at {words}"
            );
        }
    }
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_press_just_outside_the_drawn_sign_removes_the_breakpoint() {
    let browser = two_breakpoints(false);
    // 15 pixels to the left of the sign, half way down it.
    let drawn = &sign_boxes(&browser, "wait")["drawn"];
    browser.click_at((at(drawn, 0) - 15, at(drawn, 1) + at(drawn, 3) / 2));
    browser.wait_for("return document.querySelectorAll('.zonk-breakpoint-sign').length === 1;");
    assert_eq!(
        browser.run("return [...document.querySelector('#blocks').zonkBlocks.breakpoints];"),
        json!(["first"])
    );
    // 9 pixels above the sign, half way across it.
    let drawn = &sign_boxes(&browser, "first")["drawn"];
    browser.click_at((at(drawn, 0) + at(drawn, 2) / 2, at(drawn, 1) - 9));
    browser.wait_for("return document.querySelectorAll('.zonk-breakpoint-sign').length === 0;");
    assert_eq!(
        browser.run("return [...document.querySelector('#blocks').zonkBlocks.breakpoints];"),
        json!([])
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_block_with_a_breakpoint_still_has_its_number_and_dropdown_pressed() {
    let browser = two_breakpoints(false);
    // The number in "wait", pressed at its left end, nearest the sign.
    let number = browser.run(
        "const box = Blockly.getMainWorkspace().getBlockById('wait-seconds').pathObject.svgPath
             .getBoundingClientRect();
         return [Math.round(box.left + 4), Math.round(box.top + box.height / 2)];",
    );
    browser.click_at((at(&number, 0), at(&number, 1)));
    browser.wait_for("return !!document.activeElement?.classList.contains('blocklyHtmlInput');");
    browser.keys("\u{e009}a");
    browser.keys("5");
    browser.keys("\u{e007}");
    browser.wait_for(
        "return Blockly.getMainWorkspace().getBlockById('wait-seconds').getFieldValue('NUM') === 5;",
    );
    // The light's first dropdown, the socket, pressed at its left end.
    let socket = browser.run(
        "const box = Blockly.getMainWorkspace().getBlockById('first').getField('SOCKET').getSvgRoot()
             .getBoundingClientRect();
         return [Math.round(box.left + 4), Math.round(box.top + box.height / 2)];",
    );
    browser.click_at((at(&socket, 0), at(&socket, 1)));
    browser.wait_for("return !!document.querySelector('.blocklyDropDownDiv .blocklyMenuItem')?.checkVisibility();");
    browser.keys("\u{e015}");
    browser.keys("\u{e007}");
    browser.wait_for(
        "return Blockly.getMainWorkspace().getBlockById('first').getFieldValue('SOCKET') !== 'D16';",
    );
    // Both breakpoints are still there.
    assert_eq!(signs(&browser), 2);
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

/// The fill of a block's own shape, as the page shows it.
fn fill(browser: &Browser, id: &str) -> String {
    browser
        .run(&format!(
            "return getComputedStyle(Blockly.getMainWorkspace().getBlockById({}).pathObject.svgPath).fill;",
            json!(id)
        ))
        .as_str()
        .unwrap()
        .to_owned()
}

const RESTING: &str = "rgb(138, 127, 99)";

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn slow_motion_grays_every_block_but_the_one_running() {
    for dark in [false, true] {
        let browser = Browser::logged_in_with(dark);
        let sum = json!({
            "type": "zonk_math", "id": "sum", "fields": { "OP": "plus" },
            "inputs": { "A": number("two", 0.2), "B": number("three", 0.3) },
        });
        let wait = json!({
            "type": "zonk_wait", "id": "wait", "inputs": { "SECONDS": { "block": sum } },
        });
        browser.open_project("Slow", &started(&[wait, light("first", "on")]));
        let colored = fill(&browser, "first");
        browser.click("#debugger");
        panel_says(&browser, "Slow motion");
        browser.click("#debugger-panel .slow-motion .switch");
        browser.run(
            "const speed = document.querySelector('#slow-speed');
             speed.value = '2';
             speed.dispatchEvent(new Event('input'));
             speed.dispatchEvent(new Event('change'));",
        );
        panel_says(&browser, "Wait before each block: 2.0 seconds");
        browser.click("#run");
        browser.wait_for(
            "return document.querySelector('.injectionDiv').classList.contains('zonk-slow');",
        );
        // The wait is next, so it and the sum inside it keep their colors. The rest are gray.
        browser.wait_for(
            "const lit = (id) => Blockly.getMainWorkspace().getBlockById(id).getSvgRoot().classList.contains('zonk-lit');
             return lit('wait') && lit('sum') && !lit('first') && !lit('top');",
        );
        assert_eq!(fill(&browser, "first"), RESTING);
        assert_eq!(fill(&browser, "top"), RESTING);
        assert_ne!(fill(&browser, "wait"), RESTING);
        assert_ne!(fill(&browser, "sum"), RESTING);
        assert!(
            browser.board.told().is_empty(),
            "it waits before each block"
        );
        // Words still read on gray: big, heavy words need 3 to 1.
        let hard = browser.run(&format!(
            "{}
             const gray = 'rgb(138, 127, 99)';
             return [...document.querySelectorAll('.blocklySvg .blocklyDraggable:not(.zonk-lit) > .blocklyText')]
                 .filter((words) => contrast(getComputedStyle(words).fill, gray) < 3)
                 .map((words) => words.textContent);",
            crate::looks::CONTRAST
        ));
        assert_eq!(hard, json!([]));
        browser.take_picture(&format!(
            "slow-motion-{}",
            if dark { "dark" } else { "light" }
        ));
        // Once the light is next, the wait leaves a trail: it fades back to gray, slowly.
        browser.wait_for(
            "const lit = (id) => Blockly.getMainWorkspace().getBlockById(id).getSvgRoot().classList.contains('zonk-lit');
             return lit('first') && !lit('wait');",
        );
        let trail = browser.run(
            "const wait = Blockly.getMainWorkspace().getBlockById('wait');
             return [wait.getSvgRoot().classList.contains('zonk-fading'),
                     getComputedStyle(wait.pathObject.svgPath).transitionDuration];",
        );
        // Three blocks' worth of waits, 2 seconds each, for the color and the outline.
        assert_eq!(trail, json!([true, "6s, 6s, 6s"]));
        assert!(browser.board.told().is_empty());
        // Going faster while it runs makes the trail fade faster too.
        browser.run(
            "const speed = document.querySelector('#slow-speed');
             speed.value = '0.5';
             speed.dispatchEvent(new Event('input'));
             speed.dispatchEvent(new Event('change'));",
        );
        browser.wait_for(
            "return getComputedStyle(Blockly.getMainWorkspace().getBlockById('wait').pathObject.svgPath)
                 .transitionDuration === '1.5s, 1.5s, 1.5s';",
        );
        // Closing the debugger goes back to full speed, and every block to its color.
        browser.click("#debugger");
        browser.wait_for(
            "return !document.querySelector('.injectionDiv').classList.contains('zonk-slow');",
        );
        browser.until("the light is on", || !browser.board.told().is_empty());
        browser.wait_for(&format!(
            "return getComputedStyle(Blockly.getMainWorkspace().getBlockById('first').pathObject.svgPath).fill === {};",
            json!(colored)
        ));
    }
}

/// Rev's stride and the second frame's start, and whether he runs, as the browser has them.
fn rev(browser: &Browser) -> Json {
    browser.run(
        "const frame = (which) => getComputedStyle(document.querySelector(`#runner .frame-${which}`));
         return [frame('one').animationDuration, frame('two').animationDelay,
                 frame('one').animationName !== 'none'];",
    )
}

/// Moves the slow-motion slider without letting go of it.
fn slide_to(browser: &Browser, seconds: &str) {
    browser.run(&format!(
        "const speed = document.querySelector('#slow-speed');
         speed.value = {};
         speed.dispatchEvent(new Event('input'));",
        json!(seconds)
    ));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn rev_runs_at_the_pace_of_slow_motion() {
    let browser = Browser::logged_in();
    browser.open_project("Pace", &started(&[wait("long", 60.0)]));
    browser.click("#run");
    let normal = json!(["0.36s", "-0.18s", true]);
    browser.wait_for("return document.querySelector('#runner').classList.contains('is-moving')");
    assert_eq!(rev(&browser), normal);

    // One stride for each block, and it follows the slider while it moves.
    browser.click("#debugger");
    panel_says(&browser, "Slow motion");
    browser.click("#debugger-panel .slow-motion .switch");
    slide_to(&browser, "2");
    assert_eq!(rev(&browser), json!(["2s", "-1s", true]));
    slide_to(&browser, "1.2");
    assert_eq!(rev(&browser), json!(["1.2s", "-0.6s", true]));
    // He never runs faster than in a normal run.
    slide_to(&browser, "0.1");
    assert_eq!(rev(&browser), normal);
    slide_to(&browser, "2");

    // Paused, he stands still.
    browser.press("Pause");
    browser.wait_for("return !document.querySelector('#runner').classList.contains('is-moving')");
    assert_eq!(rev(&browser)[2], false);
    browser.press("Continue");
    browser.wait_for("return document.querySelector('#runner').classList.contains('is-moving')");
    assert_eq!(rev(&browser), json!(["2s", "-1s", true]));

    // Slow motion off, by its switch or by closing the debugger, and he's back to his pace.
    browser.click("#debugger-panel .slow-motion .switch");
    assert_eq!(rev(&browser), normal);
    browser.click("#debugger-panel .slow-motion .switch");
    assert_eq!(rev(&browser)[0], "2s");
    browser.click("#debugger");
    browser.wait_for("return document.querySelector('#debugger-panel').hidden");
    assert_eq!(rev(&browser), normal);
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn with_reduced_motion_rev_stands_still_in_slow_motion_too() {
    let browser = Browser::logged_in_calm();
    browser.open_project("Pace", &started(&[wait("long", 60.0)]));
    browser.click("#debugger");
    panel_says(&browser, "Slow motion");
    browser.click("#debugger-panel .slow-motion .switch");
    slide_to(&browser, "2");
    browser.click("#run");
    browser.wait_for("return document.querySelector('#runner').classList.contains('is-moving')");
    assert_eq!(rev(&browser)[2], false);
}

fn panel_width(browser: &Browser) -> f64 {
    browser
        .run("return document.querySelector('#debugger-panel').getBoundingClientRect().width;")
        .as_f64()
        .unwrap()
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_debugger_can_be_made_wider_scrolled_and_closed() {
    const LEFT: &str = "\u{e012}";
    const HOME: &str = "\u{e011}";
    const END: &str = "\u{e010}";
    let browser = Browser::logged_in();
    let id = browser.open_project("Panel", &with_count(1.0, &[light("first", "on")]));
    browser.click("#debugger");
    panel_says(&browser, "Breakpoints");
    let edge = browser.run(
        "const edge = document.querySelector('#debugger-edge');
         return [edge.getAttribute('role'), edge.getAttribute('aria-orientation')];",
    );
    assert_eq!(edge, json!(["separator", "vertical"]));
    let started = panel_width(&browser);
    // The arrow keys make it wider or narrower, and Home and End go to the ends.
    browser.run("document.querySelector('#debugger-edge').focus();");
    browser.keys(LEFT);
    assert!((panel_width(&browser) - started - 40.0).abs() < 1.0);
    browser.keys(HOME);
    assert!((panel_width(&browser) - 260.0).abs() < 1.0);
    browser.keys(END);
    let room = browser
        .run("return document.querySelector('.building').clientWidth;")
        .as_f64()
        .unwrap();
    assert!((panel_width(&browser) - (room * 0.7).round()).abs() < 1.0);
    // Dragging its title sideways makes it wider or narrower too.
    browser.keys(HOME);
    let grip = browser.run(
        "const box = document.querySelector('#debugger-edge').getBoundingClientRect();
         return [Math.round(box.left + 6), Math.round(box.top + box.height / 2)];",
    );
    let grip = (grip[0].as_i64().unwrap(), grip[1].as_i64().unwrap());
    browser.drag(grip, (grip.0 - 100, grip.1));
    let dragged = panel_width(&browser);
    assert!((dragged - 360.0).abs() < 3.0, "{dragged}");
    // The blocks get the rest of the room.
    let blocks = browser
        .run("return document.querySelector('#blocks').getBoundingClientRect().right;")
        .as_f64()
        .unwrap();
    let panel = browser
        .run("return document.querySelector('#debugger-panel').getBoundingClientRect().left;")
        .as_f64()
        .unwrap();
    assert!((blocks - panel).abs() < 1.0);
    // What doesn't fit scrolls, under a title that stays put.
    let scrolled = browser.run(
        "const body = document.querySelector('#debugger-panel .debug-body');
         const title = document.querySelector('#debugger-title').getBoundingClientRect().top;
         body.scrollTop = body.scrollHeight;
         return [getComputedStyle(body).overflowY, body.scrollTop > 0,
                 document.querySelector('#debugger-title').getBoundingClientRect().top === title];",
    );
    assert_eq!(scrolled, json!(["auto", true, true]));
    // Closed, only the strip is left, with the button's sign pointing to open it again.
    browser.click("#debugger");
    browser.wait_for("return document.querySelector('#debugger-panel').hidden;");
    let strip = browser.run(
        "const strip = document.querySelector('#side-strip').getBoundingClientRect();
         const button = document.querySelector('#debugger');
         return [strip.width < 80, button.getAttribute('aria-expanded'),
                 document.querySelector('#blocks').getBoundingClientRect().right === strip.left];",
    );
    assert_eq!(strip, json!([true, "false", true]));
    browser.take_picture("debugger-closed");
    // It stays closed when the project opens again, and reaching a breakpoint opens it.
    right_click(&browser, "first");
    browser.press("Add breakpoint");
    browser.reopen(&id);
    browser.wait_for("return !!document.querySelector('#debugger:not(:disabled)');");
    assert_eq!(
        browser.run("return document.querySelector('#debugger-panel').hidden;"),
        json!(true)
    );
    browser.click("#run");
    paused_on(&browser, "first");
    browser.wait_for("return !document.querySelector('#debugger-panel').hidden;");
    assert!((panel_width(&browser) - dragged).abs() < 1.0);
    browser.click("#debugger");
    browser.click("#debugger");
    assert!((panel_width(&browser) - dragged).abs() < 1.0);
    browser.press("Continue");
}

/// The value of the variable "count", whether its row popped, and the animations its parts
/// played since the last look. The pop is shorter than a slow machine may take to look, so the
/// animations are noted as they start, as well as those still playing.
fn count_pops(browser: &Browser) -> Json {
    browser.run(
        "const isCount = (row) => row?.querySelector('dt').textContent.startsWith('count');
         if (!window.zonkPops) {
             window.zonkPops = [];
             document.querySelector('#debugger-panel').addEventListener('animationstart', (event) => {
                 const row = event.target.closest('.debug-variables > div');
                 if (isCount(row)) {
                     window.zonkPops.push([event.animationName, row.classList.contains('is-changed')]);
                 }
             });
         }
         const row = [...document.querySelectorAll('#debugger-panel .debug-variables > div')].find(isCount);
         const playing = row.getAnimations({ subtree: true }).map((played) => played.animationName);
         const started = window.zonkPops;
         window.zonkPops = [];
         return [row.querySelector('dd').textContent,
                 row.classList.contains('is-changed') || started.some(([, changed]) => changed),
                 [...new Set([...playing, ...started.map(([name]) => name)])].sort()];",
    )
}

/// Waits until no variable is popping, and forgets the animations that played meanwhile.
fn pops_ended(browser: &Browser) {
    browser.wait_for(
        "const ended = !document.querySelector('#debugger-panel .debug-variables > div.is-changed');
         if (ended) window.zonkPops = [];
         return ended;",
    );
}

fn a_changed_value_pops(browser: &Browser, animations: &[&str]) {
    browser.open_project(
        "Pop",
        &with_count(5.0, &[light("first", "on"), light("second", "off")]),
    );
    browser.click("#debugger");
    browser.press("Step");
    paused_on(browser, "set");
    // Every variable starts at 0, which isn't a change.
    assert_eq!(count_pops(browser), json!(["0", false, []]));
    browser.press("Step");
    paused_on(browser, "first");
    assert_eq!(count_pops(browser), json!(["5", true, animations]));
    browser.take_picture("debugger-variable-pops");
    pops_ended(browser);
    // A value that stays the same doesn't pop.
    browser.press("Step");
    paused_on(browser, "second");
    assert_eq!(count_pops(browser), json!(["5", false, []]));
    browser.press("Continue");
    panel_says(browser, "Not running.");
    // The next run starts again from 0, without a pop.
    browser.press("Step");
    paused_on(browser, "set");
    assert_eq!(count_pops(browser), json!(["0", false, []]));
    browser.press("Continue");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_variable_pops_in_the_debugger_when_its_value_changes() {
    a_changed_value_pops(
        &Browser::logged_in(),
        &["zonk-changed", "zonk-changed-words", "zonk-pop"],
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn with_reduced_motion_a_changed_value_flashes_without_growing() {
    a_changed_value_pops(
        &Browser::logged_in_calm(),
        &["zonk-changed", "zonk-changed-words"],
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn choices_kept_under_the_old_names_are_still_used() {
    let browser = Browser::logged_in();
    let id = browser.open_project("Old", &with_count(1.0, &[light("first", "on")]));
    // As a page from before kept them.
    browser.run(&format!(
        "localStorage.clear();
         for (const [key, value] of Object.entries({{
             'zonk-side': 'debugger', 'zonk-debugger-size': '420',
             'zonk-console-open': 'true', 'zonk-console-size': '300',
             'zonk-slow-on': 'true', 'zonk-slow-seconds': '1.5',
             'zonk-breakpoints:{id}': '[\"first\"]',
         }})) localStorage.setItem(key, value);"
    ));
    browser.reopen(&id);
    browser.wait_for("return !document.querySelector('#debugger-panel').hidden;");
    browser.wait_for("return document.querySelectorAll('.zonk-breakpoint-sign').length === 1;");
    let shown = browser.run(
        "const size = (selector) => Math.round(document.querySelector(selector).getBoundingClientRect()[
             selector === '#console-panel' ? 'height' : 'width']);
         return [size('#debugger-panel'), size('#console-panel'),
                 document.querySelector('#debugger-panel .slow-motion .switch').getAttribute('aria-checked'),
                 document.querySelector('#slow-speed').value];",
    );
    assert_eq!(shown, json!([420, 300, "true", "1.5"]));
    // They are kept under the new names now, and the old ones are gone.
    let names = browser
        .run("return Object.keys(localStorage).filter((key) => key.startsWith('zonk')).sort();");
    assert_eq!(
        names,
        json!([
            format!("zonk:breakpoints:{id}"),
            "zonk:console-open",
            "zonk:console-size",
            "zonk:debugger-size",
            "zonk:keep-open",
            "zonk:last",
            "zonk:side",
            "zonk:slow-on",
            "zonk:slow-seconds",
        ])
    );
}

/// A list in the debugger's variables, by its name: its type, each item as its position, its
/// value and whether it is marked "last used", the words of the line that folds the rest, and
/// whether that line is open.
fn list_shown(browser: &Browser, name: &str) -> Json {
    browser.run(&format!(
        "const rows = [...document.querySelectorAll('#debugger-panel .debug-variables > div')];
         const row = rows.find((row) => row.querySelector('dt').firstChild.textContent === {});
         if (!row) return null;
         return {{ ...({ITEMS_OF})(row), type: row.querySelector('dt small').textContent.trim() }};",
        json!(name)
    ))
}

/// Reads the items of the list drawn inside an element.
const ITEMS_OF: &str = "(inside) => ({
    items: [...inside.querySelectorAll('.debug-items li')].map((item) => [
        item.querySelector('.position').textContent, item.querySelector('.value').textContent,
        item.classList.contains('is-touched') ? item.querySelector('small').textContent : null]),
    more: inside.querySelector('summary')?.textContent ?? null,
    open: inside.querySelector('details')?.open ?? null,
    empty: inside.querySelector('.debug-items.is-empty')?.textContent ?? null,
})";

fn add_breakpoint(browser: &Browser, id: &str) {
    right_click(browser, id);
    browser.press("Add breakpoint");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_list_shows_its_items_with_their_positions_and_folds_after_twenty() {
    for dark in [false, true] {
        let browser = Browser::logged_in_with(dark);
        let three = lists::list(
            "three",
            "String",
            &[
                lists::text("red"),
                lists::text("green"),
                lists::text("blue"),
            ],
        );
        let grow = lists::change(
            "zonk_list_add",
            "add",
            "ln",
            &json!({ "ITEM": lists::block(&lists::variable("n")) }),
        );
        let project = lists::with_variables(started(&[
            lists::set("ls", &three),
            lists::for_each(
                "fill",
                "n",
                &lists::numbers("count", 1.0, 30.0, None),
                &grow,
            ),
            lists::print("end", &lists::variable("n")),
        ]));
        browser.open_project("Lists in the debugger", &project);
        add_breakpoint(&browser, "end");
        browser.click("#run");
        paused_on(&browser, "end");
        browser.until("the lists are shown", || {
            list_shown(&browser, "nums")["items"]
                .as_array()
                .is_some_and(|items| items.len() == 30)
        });
        assert_eq!(
            list_shown(&browser, "strs"),
            json!({
                "type": "list of strings",
                "items": [["0", "\"red\"", null], ["1", "\"green\"", null], ["2", "\"blue\"", null]],
                "more": null, "open": null, "empty": null,
            })
        );
        // Thirty items: twenty show, and a line opens the other ten.
        let nums = list_shown(&browser, "nums");
        assert_eq!(nums["type"], "list of numbers");
        assert_eq!(nums["more"], "and 10 more");
        assert_eq!(nums["open"], false);
        assert_eq!(nums["items"][0], json!(["0", "1", null]));
        assert_eq!(nums["items"][29], json!(["29", "30", null]));
        let folded = browser.run(
            "const more = document.querySelector('#debugger-panel .debug-more');
             more.scrollIntoView({ block: 'center' });
             const line = more.querySelector('summary').getBoundingClientRect();
             return [more.previousElementSibling.children.length, more.querySelectorAll('li').length, line.height >= 43.5];",
        );
        assert_eq!(folded, json!([20, 10, true]));
        browser.take_picture(&format!(
            "debugger-lists-{}",
            if dark { "dark" } else { "light" }
        ));
        browser.click("#debugger-panel .debug-more summary");
        browser.until("the rest are open", || {
            list_shown(&browser, "nums")["open"] == true
        });
        browser.run("document.querySelector('#debugger-panel .debug-more li:last-child').scrollIntoView({ block: 'center' });");
        browser.take_picture(&format!(
            "debugger-lists-open-{}",
            if dark { "dark" } else { "light" }
        ));
    }
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn an_empty_list_says_so_and_stepping_marks_the_item_a_block_used() {
    let browser = Browser::logged_in();
    let made = lists::list(
        "made",
        "Number",
        &[lists::number(3.0), lists::number(1.0), lists::number(4.0)],
    );
    let project = lists::with_variables(started(&[
        lists::set("ls", &lists::list("none", "String", &[])),
        lists::set("ln", &made),
        lists::change(
            "zonk_list_replace",
            "replace",
            "ln",
            &json!({ "INDEX": lists::number(1.0), "ITEM": lists::number(9.0) }),
        ),
        lists::print(
            "say",
            &lists::read(
                "zonk_list_item",
                "ln",
                json!({ "INDEX": lists::number(2.0) }),
            ),
        ),
        lists::print("end", &lists::variable("n")),
    ]));
    browser.open_project("Marked", &project);
    add_breakpoint(&browser, "replace");
    browser.click("#run");
    paused_on(&browser, "replace");
    let items = |browser: &Browser| list_shown(browser, "nums")["items"].clone();
    browser.until("the list is shown", || {
        items(&browser)[2] == json!(["2", "4", null])
    });
    assert_eq!(
        items(&browser),
        json!([["0", "3", null], ["1", "1", null], ["2", "4", null]])
    );
    // A list with nothing in it says so.
    assert_eq!(list_shown(&browser, "strs")["empty"], "empty");
    assert_eq!(list_shown(&browser, "strs")["items"], json!([]));
    browser.press("Step");
    paused_on(&browser, "say");
    browser.until("the replaced item is marked", || {
        items(&browser) == json!([["0", "3", null], ["1", "9", "last used"], ["2", "4", null]])
    });
    browser.take_picture("debugger-list-marked");
    browser.press("Step");
    paused_on(&browser, "end");
    browser.until("the item that was read is marked", || {
        items(&browser) == json!([["0", "3", null], ["1", "9", null], ["2", "4", "last used"]])
    });
    // The mark is an outline and words, not a color.
    let mark = browser.run(
        "const item = document.querySelector('#debugger-panel .debug-items li.is-touched');
         const style = getComputedStyle(item);
         return [style.borderTopWidth, style.borderTopStyle, item.querySelector('small').textContent];",
    );
    assert_eq!(mark, json!(["2px", "solid", "last used"]));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_list_input_shows_its_items_in_the_call_stack() {
    let browser = Browser::logged_in();
    let input = json!({ "type": "zonk_input", "id": "in", "fields": { "INPUT": "l" } });
    let first = json!({
        "type": "zonk_list_item", "id": "first",
        "inputs": { "INDEX": lists::number(0.0), "LIST": lists::block(&input) },
    });
    let mut define = started(&[
        lists::print("inside", &first),
        lists::print("after", &lists::variable("n")),
    ])["blocks"]["blocks"][0]
        .clone();
    define["type"] = json!("zonk_function");
    define["id"] = json!("def");
    define["fields"] = json!({ "FUNCTION": "show" });
    define["y"] = json!(300);
    let call = json!({
        "type": "zonk_call", "id": "call", "fields": { "FUNCTION": "show" },
        "inputs": { "IN_l": lists::block(&lists::variable("ls")) },
    });
    let words = lists::list("made", "String", &[lists::text("a"), lists::text("b")]);
    let mut project = started(&[lists::set("ls", &words), call]);
    project["blocks"]["blocks"]
        .as_array_mut()
        .unwrap()
        .push(define);
    let mut project = lists::with_variables(project);
    project["zonk_functions"] = json!([{
        "id": "show", "name": "show", "gives": null,
        "inputs": [{ "id": "l", "name": "words", "type": "ListOfString" }],
    }]);
    browser.open_project("List input", &project);
    add_breakpoint(&browser, "inside");
    browser.click("#run");
    paused_on(&browser, "inside");
    let input_shown = |browser: &Browser| {
        browser.run(&format!(
            "const input = document.querySelector('#debugger-panel .debug-calls .debug-input');
             return input ? {{ ...({ITEMS_OF})(input), words: input.firstChild.textContent }} : null;"
        ))
    };
    browser.until("the input is shown", || !input_shown(&browser).is_null());
    assert_eq!(
        input_shown(&browser),
        json!({
            "words": "words, a list of strings",
            "items": [["0", "\"a\"", null], ["1", "\"b\"", null]],
            "more": null, "open": null, "empty": null,
        })
    );
    panel_says(&browser, "In show");
    browser.press("Step");
    paused_on(&browser, "after");
    browser.until("the item the function read is marked", || {
        input_shown(&browser)["items"] == json!([["0", "\"a\"", "last used"], ["1", "\"b\"", null]])
    });
    browser.run(
        "document.querySelector('#debugger-panel .debug-calls').scrollIntoView({ block: 'end' })",
    );
    browser.take_picture("debugger-list-input");
}
