//! The run console under the blocks, and the log window. The console shows what a project prints
//! and stays open while you work; the log is what was saved on the Pi.

use serde_json::{Value as Json, json};

use crate::{browser::Browser, started, wait};

const ARROW_UP: &str = "\u{e013}";
const ARROW_DOWN: &str = "\u{e015}";
const HOME: &str = "\u{e011}";
const END: &str = "\u{e010}";

fn words(kind: &str, id: &str, text: &str) -> Json {
    json!({ "type": kind, "id": id, "inputs": { "TEXT": {
        "shadow": { "type": "zonk_text", "id": format!("{id}-words"), "fields": { "TEXT": text } },
    } } })
}

fn print(id: &str, text: &str) -> Json {
    words("zonk_print", id, text)
}

fn log(id: &str, text: &str) -> Json {
    words("zonk_log", id, text)
}

fn forever(id: &str, inside: &Json) -> Json {
    json!({ "type": "zonk_forever", "id": id, "inputs": { "DO": { "block": inside } } })
}

/// The lines in the console.
fn printed(browser: &Browser) -> Json {
    browser.run(
        "return [...document.querySelectorAll('#console-panel .console li:not(.is-empty)')].map((line) => line.textContent);",
    )
}

fn count(browser: &Browser) -> usize {
    printed(browser).as_array().unwrap().len()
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

const SHOWN: &str = "const panel = document.querySelector('#console-panel');
    return !panel.hidden && !panel.classList.contains('is-closed');";
/// Closed, it is a bar under the blocks with its title.
const HIDDEN: &str = "const panel = document.querySelector('#console-panel');
    return !panel.hidden && panel.classList.contains('is-closed');";

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_console_shows_what_a_run_prints_and_stays_open_under_the_blocks() {
    for dark in [false, true] {
        let browser = Browser::logged_in_with(dark);
        let blocks = started(&[
            print("first", "hello"),
            log("note", "only in the log"),
            wait("pause", 1.5),
            print("second", "again"),
            wait("long", 600.0),
        ]);
        // With no project open there is no console, and the bottom bar has no button for it.
        assert_eq!(
            browser.run("return document.querySelector('#console-panel').hidden"),
            true
        );
        assert_eq!(
            browser.run("return [...document.querySelectorAll('footer button')].map((button) => button.textContent.trim())"),
            json!(["Run when the Pi turns on", "Start order"])
        );
        browser.open_project("Greeter", &blocks);
        // It starts closed: a bar with its title under the blocks.
        browser.wait_for(HIDDEN);
        let bar = browser.run(
            "const bar = document.querySelector('#console-panel').getBoundingClientRect();
             const title = document.querySelector('#console').getBoundingClientRect();
             return [bar.height < 60, title.height >= 44, document.querySelector('#console').getAttribute('aria-expanded')];",
        );
        assert_eq!(bar, json!([true, true, "false"]));
        browser.take_picture(if dark {
            "console-closed-dark"
        } else {
            "console-closed"
        });
        let full = height(&browser, "#blocks");
        // Until someone chooses, it opens by itself when something is printed.
        browser.click("#run");
        browser.wait_for(SHOWN);
        browser.wait_for(
            "return [...document.querySelectorAll('#console-panel .console li')].some((line) => line.textContent === 'again')",
        );
        assert_eq!(printed(&browser), json!(["hello", "again"]));
        assert_eq!(
            browser.run("return document.querySelector('#console').getAttribute('aria-expanded')"),
            "true"
        );
        let beside = height(&browser, "#blocks");
        assert!(
            beside > 150.0 && beside < full,
            "the blocks are still there: {beside} of {full}"
        );
        browser.take_picture(if dark { "console-dark" } else { "console" });
        // Each run starts with an empty console. While it runs ZONK! is Stop, so it is stopped
        // first.
        browser.press("Stop");
        browser.wait_for("return !document.body.classList.contains('is-running')");
        browser.click("#run");
        browser.wait_for(
            "const lines = [...document.querySelectorAll('#console-panel .console li')].map((line) => line.textContent);
             return lines.length === 1 && lines[0] === 'hello';",
        );
        browser.wait_for(
            "const lines = [...document.querySelectorAll('#console-panel .console li')].map((line) => line.textContent);
             return lines.length === 2 && lines[1] === 'again';",
        );
        assert_eq!(printed(&browser), json!(["hello", "again"]));
        browser.press("Stop");
        browser.wait_for("return !document.body.classList.contains('is-running')");
        // Its title closes it again, and the blocks get the room back.
        browser.press("Console");
        browser.wait_for(HIDDEN);
        assert_eq!(
            browser.run("return document.querySelector('#console').getAttribute('aria-expanded')"),
            "false"
        );
        assert!(height(&browser, "#blocks") > beside);
        // Once closed, it stays closed until it is opened again.
        browser.click("#run");
        browser.wait_for("return document.body.classList.contains('is-running')");
        browser.press("Console");
        browser.wait_for(SHOWN);
        browser.press("Console");
        browser.wait_for(HIDDEN);
        browser.press("Stop");
    }
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_console_keeps_to_the_newest_line_unless_scrolled_up() {
    let browser = Browser::logged_in();
    let blocks = started(&[forever(
        "loop",
        &json!({ "type": "zonk_print", "id": "tick", "inputs": { "TEXT": { "block":
            { "type": "zonk_timer", "id": "time" } } },
            "next": { "block": wait("pause", 0.05) } }),
    )]);
    browser.open_project("Ticker", &blocks);
    browser.press("Console");
    browser.click("#run");
    let at_bottom = "const list = document.querySelector('#console-panel .console');
        return list.scrollHeight > list.clientHeight * 2
            && list.scrollHeight - list.scrollTop - list.clientHeight < 4;";
    browser.wait_for(at_bottom);
    browser.run("document.querySelector('#console-panel .console').scrollTop = 0");
    let before = count(&browser);
    browser.until("more lines arrive", || count(&browser) > before + 5);
    assert_eq!(
        browser.run("return document.querySelector('#console-panel .console').scrollTop"),
        0,
        "reading older lines isn't interrupted"
    );
    browser.run(
        "const list = document.querySelector('#console-panel .console'); list.scrollTop = list.scrollHeight;",
    );
    browser.wait_for(at_bottom);
    browser.press("Stop");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_project_that_prints_very_fast_doesnt_slow_the_page() {
    let browser = Browser::logged_in();
    browser.open_project(
        "Chatter",
        &started(&[forever("loop", &print("say", "fast"))]),
    );
    browser.press("Console");
    browser.click("#run");
    // Printing is limited to 50 lines a second.
    browser.wait_for("return document.querySelectorAll('#console-panel .console li').length > 150");
    assert!(printed(&browser).as_array().unwrap().contains(&json!(
        "I left out some lines, because there were too many."
    )));
    // The page still answers at once.
    browser.press("Console");
    browser.wait_for(HIDDEN);
    browser.press("Console");
    browser.wait_for(SHOWN);
    browser.press("Stop");
    browser.wait_for("return !document.body.classList.contains('is-running')");
    assert!(count(&browser) <= 1_000);
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_console_can_be_made_bigger_or_smaller_and_keeps_its_size() {
    let browser = Browser::logged_in();
    let id = browser.open_project("Sizes", &started(&[print("say", "hi")]));
    browser.press("Console");
    browser.wait_for(SHOWN);
    browser.wait_for_words("Nothing printed yet. Use a print block, then press ZONK!");
    assert!(
        height(&browser, "#console-edge") >= 44.0,
        "the edge is easy to grab"
    );
    let start = height(&browser, "#console-panel");
    browser.run("document.querySelector('#console-edge').focus()");
    browser.keys(ARROW_UP);
    let bigger = height(&browser, "#console-panel");
    assert!(bigger > start, "{bigger} after {start}");
    browser.keys(ARROW_DOWN);
    browser.keys(ARROW_DOWN);
    assert!(height(&browser, "#console-panel") < bigger);
    browser.keys(END);
    let tallest = height(&browser, "#console-panel");
    assert!(
        tallest >= height(&browser, ".middle") - 2.0,
        "full height: {tallest}"
    );
    browser.keys(HOME);
    let smallest = height(&browser, "#console-panel");
    assert!(smallest < start, "{smallest}");
    assert_eq!(
        browser.run("return document.querySelector('#console-edge').getAttribute('aria-valuenow')"),
        json!(smallest.round().to_string())
    );
    // Dragging the edge up makes it bigger.
    let grab = browser.run(
        "const box = document.querySelector('#console-edge').getBoundingClientRect();
         return [Math.round(box.left + box.width / 2), Math.round(box.top + box.height / 2)];",
    );
    let grab = (grab[0].as_i64().unwrap(), grab[1].as_i64().unwrap());
    browser.drag(grab, (grab.0, grab.1 - 150));
    let dragged = height(&browser, "#console-panel");
    assert!(
        (dragged - smallest - 150.0).abs() < 10.0,
        "{dragged} after {smallest}"
    );
    // The title row shares the strip, so it takes no room of its own, and the words beside the
    // title can be grabbed too.
    let title = browser.run(
        "const title = document.querySelector('#console-title').getBoundingClientRect();
         const words = document.querySelector('.console-head p').getBoundingClientRect();
         const edge = document.querySelector('#console-edge').getBoundingClientRect();
         return [title.top >= edge.top && title.bottom <= edge.bottom,
                 Math.round(words.left + words.width / 2), Math.round(words.top + words.height / 2)];",
    );
    assert_eq!(title[0], json!(true), "the title is in the strip");
    let grab = (title[1].as_i64().unwrap(), title[2].as_i64().unwrap());
    browser.drag(grab, (grab.0, grab.1 + 100));
    let dragged = height(&browser, "#console-panel");
    assert!(
        (dragged - smallest - 50.0).abs() < 10.0,
        "{dragged} after {smallest}"
    );
    // The size and whether it's open are kept in this browser.
    browser.reopen(&id);
    browser.wait_for(SHOWN);
    assert!((height(&browser, "#console-panel") - dragged).abs() < 2.0);
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_console_and_a_side_panel_fit_a_smaller_window_and_grow_back() {
    let browser = Browser::logged_in();
    browser.open_project("Room", &started(&[print("say", "hi")]));
    browser.press("Console");
    browser.wait_for(SHOWN);
    browser.click("#debugger");
    browser.wait_for("return !document.querySelector('#debugger-panel').hidden;");
    for edge in ["#console-edge", "#debugger-edge"] {
        browser.run(&format!("document.querySelector('{edge}').focus();"));
        browser.keys(END);
    }
    // Each is as big as the room lets it be, and says so.
    let fits = "const room = (panel, size, share) => Math.max(share === 1 ? 150 : 260,
                    Math.round(document.querySelector(panel).parentElement[size] * share));
         const fit = (panel, edge, size, room) =>
             Math.abs(document.querySelector(panel).getBoundingClientRect()[size] - room) < 1
             && document.querySelector(edge).getAttribute('aria-valuemax') === String(room);
         return fit('#console-panel', '#console-edge', 'height', room('#console-panel', 'clientHeight', 1))
             && fit('#debugger-panel', '#debugger-edge', 'width', room('#debugger-panel', 'clientWidth', 0.7));";
    browser.wait_for(fits);
    let sizes = "return [document.querySelector('#console-panel').getBoundingClientRect().height,
                         document.querySelector('#debugger-panel').getBoundingClientRect().width];";
    let big = browser.run(sizes);
    browser.window(900, 600);
    browser.wait_for(&format!(
        "return innerWidth < 1000 && (() => {{ {fits} }})();"
    ));
    let small = browser.run(sizes);
    for (big, small) in big
        .as_array()
        .unwrap()
        .iter()
        .zip(small.as_array().unwrap())
    {
        assert!(small.as_f64() < big.as_f64(), "{small} after {big}");
    }
    // The size that was chosen is kept, so they grow back when there is room again.
    browser.window(1280, 800);
    browser.wait_for(&format!(
        "const [height, width] = (() => {{ {sizes} }})();
         return Math.abs(height - {}) < 1 && Math.abs(width - {}) < 1;",
        big[0], big[1]
    ));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_log_window_shows_new_lines_by_itself() {
    let browser = Browser::logged_in();
    let blocks = started(&[
        log("first", "one"),
        wait("pause", 2.0),
        log("second", "two"),
        print("shown", "only in the console"),
        wait("long", 600.0),
    ]);
    browser.open_project("Diary", &blocks);
    browser.click("#run");
    browser.press("Log");
    browser.wait_for("return [...document.querySelectorAll('dialog .is-wrote')].some((line) => line.textContent.includes('one'))");
    // The project is still running and the lines aren't saved to the SD card yet, but they show.
    browser.wait_for("return [...document.querySelectorAll('dialog .is-wrote')].some((line) => line.textContent.includes('two'))");
    let all = browser.run("return document.querySelector('dialog .log').textContent");
    assert!(
        !all.as_str().unwrap().contains("only in the console"),
        "{all}"
    );
    browser.take_picture("log-window");
    browser.press("Close");
    browser.wait_for("return !document.querySelector('dialog')");
    browser.press("Stop");
}
