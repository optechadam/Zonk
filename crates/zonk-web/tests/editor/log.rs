//! The log panel under the blocks: it stays open while you work, and new lines arrive by
//! themselves.

use serde_json::{Value as Json, json};

use crate::{browser::Browser, number, started, wait};

const ARROW_UP: &str = "\u{e013}";
const ARROW_DOWN: &str = "\u{e015}";
const HOME: &str = "\u{e011}";
const END: &str = "\u{e010}";

fn write(id: &str, words: &str) -> Json {
    json!({ "type": "zonk_log", "id": id, "inputs": { "TEXT": {
        "shadow": { "type": "zonk_text", "id": format!("{id}-words"), "fields": { "TEXT": words } },
    } } })
}

fn forever(id: &str, inside: &Json) -> Json {
    json!({ "type": "zonk_forever", "id": id, "inputs": { "DO": { "block": inside } } })
}

/// The words of each line in the panel, without their times.
fn lines(browser: &Browser) -> Json {
    browser.run(
        "return [...document.querySelectorAll('#log-panel .log li span')].map((line) => line.textContent);",
    )
}

fn height(browser: &Browser, selector: &str) -> f64 {
    browser
        .run(&format!(
            "return document.querySelector({}).getBoundingClientRect().height",
            json!(selector)
        ))
        .as_f64()
        .unwrap()
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_log_stays_open_under_the_blocks_and_new_lines_arrive_by_themselves() {
    for dark in [false, true] {
        let browser = Browser::logged_in_with(dark);
        let blocks = started(&[
            write("first", "hello"),
            wait("pause", 0.5),
            write("second", "again"),
            wait("long", 600.0),
        ]);
        browser.open_project("Greeter", &blocks);
        let full = height(&browser, "#blocks");
        browser.press("Log");
        browser.wait_for("return !document.querySelector('#log-panel').hidden");
        assert_eq!(
            browser.run("return document.querySelector('#log').getAttribute('aria-expanded')"),
            "true"
        );
        assert_eq!(
            browser.run("return !!document.querySelector('dialog')"),
            false
        );
        browser.wait_for_words("Nothing yet. Press ZONK! to run your project.");
        let beside = height(&browser, "#blocks");
        assert!(
            beside > 150.0 && beside < full,
            "the blocks are still there: {beside} of {full}"
        );
        // The rest of the page still works while the log is open.
        browser.click("#run");
        browser.wait_for(
            "return [...document.querySelectorAll('#log-panel .log li span')].some((line) => line.textContent === 'again')",
        );
        let shown = lines(&browser);
        assert_eq!(
            shown,
            json!(["Started with ZONK!", "hello", "again"]),
            "no Refresh needed"
        );
        browser.take_picture(if dark { "log-panel-dark" } else { "log-panel" });
        browser.click("#stop");
        browser.wait_for(
            "return [...document.querySelectorAll('#log-panel .log li')].some((line) => line.classList.contains('is-stopped'))",
        );
        browser.press("Log");
        browser.wait_for("return document.querySelector('#log-panel').hidden");
        assert_eq!(
            browser.run("return document.querySelector('#log').getAttribute('aria-expanded')"),
            "false"
        );
        assert!(height(&browser, "#blocks") > beside);
        browser.press("Log");
        browser.wait_for("return !document.querySelector('#log-panel').hidden");
        browser.press("Close");
        browser.wait_for("return document.querySelector('#log-panel').hidden");
    }
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_log_keeps_to_the_newest_line_unless_scrolled_up() {
    let browser = Browser::logged_in();
    let blocks = started(&[forever(
        "loop",
        &json!({ "type": "zonk_log", "id": "tick", "inputs": { "TEXT": { "block":
            { "type": "zonk_timer", "id": "time" } } },
            "next": { "block": wait("pause", 0.05) } }),
    )]);
    browser.open_project("Ticker", &blocks);
    browser.press("Log");
    browser.click("#run");
    let at_bottom = "const list = document.querySelector('#log-panel .log');
        return list.scrollHeight > list.clientHeight * 2
            && list.scrollHeight - list.scrollTop - list.clientHeight < 4;";
    browser.wait_for(at_bottom);
    browser.run("document.querySelector('#log-panel .log').scrollTop = 0");
    let count = lines(&browser).as_array().unwrap().len();
    browser.until("more lines arrive", || {
        lines(&browser).as_array().unwrap().len() > count + 5
    });
    assert_eq!(
        browser.run("return document.querySelector('#log-panel .log').scrollTop"),
        0,
        "reading older lines isn't interrupted"
    );
    browser.run(
        "const list = document.querySelector('#log-panel .log'); list.scrollTop = list.scrollHeight;",
    );
    browser.wait_for(at_bottom);
    browser.click("#stop");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_very_fast_project_doesnt_slow_the_page() {
    let browser = Browser::logged_in();
    browser.open_project(
        "Chatter",
        &started(&[forever("loop", &write("say", "fast"))]),
    );
    browser.press("Log");
    browser.click("#run");
    // "write in the log" is limited to 10 lines a second, so this is a few seconds of writing.
    browser.wait_for("return document.querySelectorAll('#log-panel .log li').length > 40");
    // The page still answers at once, and the list never grows past what the Pi sends.
    browser.press("Log");
    browser.wait_for("return document.querySelector('#log-panel').hidden");
    browser.press("Log");
    browser.wait_for("return !document.querySelector('#log-panel').hidden");
    browser.click("#stop");
    browser.wait_for("return !document.body.classList.contains('is-running')");
    let shown = lines(&browser).as_array().unwrap().len();
    assert!(shown <= 1_000, "{shown}");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_log_can_be_made_bigger_or_smaller_and_keeps_its_size() {
    let browser = Browser::logged_in();
    let id = browser.open_project("Sizes", &started(&[write("say", "hi")]));
    browser.press("Log");
    browser.wait_for("return !document.querySelector('#log-panel').hidden");
    let edge = "#log-edge";
    assert!(height(&browser, edge) >= 44.0, "the edge is easy to grab");
    let start = height(&browser, "#log-panel");
    browser.run("document.querySelector('#log-edge').focus()");
    browser.keys(ARROW_UP);
    let bigger = height(&browser, "#log-panel");
    assert!(bigger > start, "{bigger} after {start}");
    browser.keys(ARROW_DOWN);
    browser.keys(ARROW_DOWN);
    assert!(height(&browser, "#log-panel") < bigger);
    browser.keys(END);
    let tallest = height(&browser, "#log-panel");
    assert!(
        tallest >= height(&browser, ".middle") - 2.0,
        "full height: {tallest}"
    );
    browser.keys(HOME);
    let smallest = height(&browser, "#log-panel");
    assert!(smallest < start, "{smallest}");
    assert_eq!(
        browser.run("return document.querySelector('#log-edge').getAttribute('aria-valuenow')"),
        json!(smallest.round().to_string())
    );
    // Dragging the edge up makes it bigger.
    let grab = browser.run(
        "const box = document.querySelector('#log-edge').getBoundingClientRect();
         return [Math.round(box.left + box.width / 2), Math.round(box.top + box.height / 2)];",
    );
    let grab = (grab[0].as_i64().unwrap(), grab[1].as_i64().unwrap());
    browser.drag(grab, (grab.0, grab.1 - 150));
    let dragged = height(&browser, "#log-panel");
    assert!(
        (dragged - smallest - 150.0).abs() < 10.0,
        "{dragged} after {smallest}"
    );
    // The size and whether it's open are kept in this browser.
    browser.reopen(&id);
    browser.wait_for("return !document.querySelector('#log-panel').hidden");
    assert!((height(&browser, "#log-panel") - dragged).abs() < 2.0);
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn show_the_block_leaves_the_log_open() {
    let browser = Browser::logged_in();
    let mut blocks = started(&[]);
    // Far away, so it has to be brought into view.
    blocks["blocks"]["blocks"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "type": "zonk_when_started", "id": "far", "x": 3000, "y": 2000,
            "next": { "block": { "type": "zonk_log", "id": "write", "inputs": { "TEXT": { "block": {
                "type": "zonk_math", "id": "sum", "fields": { "OP": "divide" },
                "inputs": { "A": number("a", 1.0), "B": number("b", 0.0) },
            } } } } },
        }));
    browser.open_project("Divide", &blocks);
    browser.press("Log");
    browser.click("#run");
    browser.wait_for("return !!document.querySelector('#log-panel .is-problem button')");
    browser.click("#log-panel .is-problem button");
    browser.wait_for(
        "const block = Blockly.getMainWorkspace().getBlockById('sum').getSvgRoot().getBoundingClientRect();
         const area = document.querySelector('#blocks').getBoundingClientRect();
         return block.top >= area.top && block.bottom <= area.bottom && block.left >= area.left && block.right <= area.right;",
    );
    assert_eq!(
        browser.run("return document.querySelector('#log-panel').hidden"),
        false
    );
}
