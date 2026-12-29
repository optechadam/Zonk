//! ZONK!, which is Stop while a project runs, and seeing what happens.

use std::{thread, time::Duration};

use serde_json::{Value as Json, json};

use crate::{browser::Browser, debugging, light, number, started, wait};

const RUNNING: &str = "return document.querySelector('#state').textContent.startsWith('Running')";

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn zonk_runs_the_newest_blocks_and_stop_stops_them() {
    let browser = Browser::logged_in();
    let id = browser.open_project(
        "Run",
        &started(&[light("light", "on"), wait("wait", 600.0)]),
    );
    browser.run("Blockly.getMainWorkspace().getBlockById('light').setFieldValue('off', 'STATE')");
    browser.click("#run");
    browser.wait_for(RUNNING);
    assert_eq!(browser.board.told(), ["D16 off"]);
    // The block that is waiting is outlined.
    browser.wait_for(
        "return Blockly.getMainWorkspace().getBlockById('wait').getSvgRoot().classList.contains('zonk-busy')",
    );
    browser.take_picture("running");
    // Closing the page doesn't stop it, and opening it again shows it.
    browser.reopen(&id);
    browser.wait_for(RUNNING);
    browser.press("Stop");
    browser.wait_for("return document.querySelector('#state').textContent === 'Stopped.'");
    browser.wait_for("return !document.querySelector('.zonk-busy')");
    assert!(browser.board.taken().is_empty());
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn changing_the_blocks_stops_the_run_at_once_but_moving_them_doesnt() {
    let browser = Browser::logged_in();
    let id = browser.open_project(
        "Change",
        &started(&[light("light", "on"), wait("wait", 600.0)]),
    );
    browser.click("#run");
    browser.wait_for(RUNNING);
    // Moved, the stack still does what runs.
    browser.run("Blockly.getMainWorkspace().getBlockById('top').moveBy(60, 40)");
    browser.until("the move is saved", || {
        browser.saved(&id)["blocks"]["blocks"][0]["x"] == 100
    });
    browser.wait_for(
        "return document.querySelector('#state').textContent === 'Running'
             && document.querySelector('#run').classList.contains('is-stop')",
    );
    assert_eq!(browser.board.told(), ["D16 on"]);
    // A block taken away stops it, much sooner than the blocks would be saved by themselves.
    let took = browser.run(
        "const began = performance.now();
         Blockly.getMainWorkspace().getBlockById('wait').dispose(true);
         while (document.querySelector('#state').textContent !== 'Stopped, because the blocks changed.') {
             if (performance.now() - began > 5000) return 'never';
             await new Promise((done) => setTimeout(done, 20));
         }
         return performance.now() - began;",
    );
    assert!(
        took.as_f64().is_some_and(|ms| ms < 1500.0),
        "stopped after {took}"
    );
    assert_eq!(browser.board.told(), ["D16 on", "D16 off"]);
    assert!(browser.board.taken().is_empty());
    let button = zonk_button(&browser);
    assert_eq!(
        (button["look"].as_str(), button["tag"].as_str()),
        (Some("ready"), Some(""))
    );
    // With nothing running, changes are only saved.
    browser.run("Blockly.getMainWorkspace().getBlockById('light').setFieldValue('off', 'STATE')");
    browser.until("the change is saved", || {
        browser.saved_text(&id).contains(r#""STATE":"off""#)
    });
    assert_eq!(browser.board.told(), ["D16 on", "D16 off"]);
}

/// What ZONK! and what is beside it show: the button's look, the icon on it that can be seen,
/// its words, the tag's words, and whether the runner is there and whether he runs. The tag's !
/// never moves, so only one thing does.
fn zonk_button(browser: &Browser) -> Json {
    browser.run(
        "const run = document.querySelector('#run');
         const tag = document.querySelector('#running');
         const seen = (element) => element.checkVisibility({ visibilityProperty: true });
         const icon = [...run.querySelectorAll('svg')].filter(seen).map((svg) => svg.dataset.icon);
         const animated = (selector) => getComputedStyle(document.querySelector(selector)).animationName !== 'none';
         if (animated('#running .bang-shut')) return 'the tag moves too';
         const runner = seen(document.querySelector('#runner'));
         const moving = animated('#runner .frame-one');
         return {
             look: run.classList.contains('is-starting') ? 'pressed' : run.classList.contains('is-stop') ? 'stop' : 'ready',
             icon: icon.join(),
             words: run.textContent.trim(),
             tag: seen(tag) ? [...tag.querySelectorAll('.words > span')].filter(seen).map((words) => words.textContent).join() : '',
             runner,
             moving,
         };",
    )
}

/// Where ZONK! and the tag beside it are, and their sizes.
const TAG_AND_ZONK: &str = "return ['#run', '#running'].flatMap((place) => {
         const box = document.querySelector(place).getBoundingClientRect();
         return [Math.round(box.left), Math.round(box.width), Math.round(box.height)];
     });";

/// Makes the Pi take a while to answer ZONK!, so the page shows what it does meanwhile.
fn slow_answer(browser: &Browser) {
    browser.run(
        "const real = window.fetch;
         window.fetch = async (path, options) => {
             if (String(path).endsWith('/run')) await new Promise((done) => setTimeout(done, 1500));
             return real(path, options);
         };",
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn zonk_shows_it_was_pressed_and_that_the_project_runs() {
    for dark in [false, true] {
        let browser = Browser::logged_in_with(dark);
        browser.open_project(
            "Busy",
            &started(&[light("light", "on"), wait("wait", 600.0)]),
        );
        assert_eq!(
            zonk_button(&browser),
            json!({ "look": "ready", "icon": "run", "words": "ZONK!", "tag": "", "runner": true, "moving": false })
        );
        // ZONK! and the tag keep their place and size, so nothing jumps as they change. The
        // tag is as wide as its longest words even when empty, and the runner's place is kept.
        let size = TAG_AND_ZONK;
        let ready = browser.run(size);
        // Pressed: it stays down, with the ! snapped shut, until the Pi answers.
        slow_answer(&browser);
        browser.click("#run");
        assert_eq!(
            zonk_button(&browser),
            json!({ "look": "pressed", "icon": "bang", "words": "ZONK!", "tag": "Starting", "runner": true, "moving": false })
        );
        assert_eq!(
            browser.run("return document.querySelector('#state').textContent"),
            "Starting"
        );
        // It isn't Stop until the page hears which run started: Stop would stop the one before.
        browser.click("#run");
        assert_eq!(zonk_button(&browser)["look"], "pressed");
        assert_eq!(
            browser.run("return document.querySelector('#stop')"),
            Json::Null,
            "there is no other Stop button"
        );
        assert_eq!(
            browser.run(size),
            ready,
            "pressed is in the same place, the same size"
        );
        if !dark {
            browser.take_picture("zonk-pressed");
        }
        // Running: ZONK! is Stop, the tag says so, and the runner beside it runs.
        browser.wait_for(RUNNING);
        assert_eq!(
            zonk_button(&browser),
            json!({ "look": "stop", "icon": "stop", "words": "Stop", "tag": "Running", "runner": true, "moving": true })
        );
        assert_eq!(
            browser.run("return document.querySelector('#running').getAttribute('aria-hidden')"),
            "true",
            "screen readers hear it from the status line, once"
        );
        assert_eq!(
            browser.run(size),
            ready,
            "running is in the same place, the same size"
        );
        // Paused by the debugger, it says so in the same space, and the runner stands still.
        browser.click("#debugger");
        browser.press("Pause");
        browser.wait_for("return document.querySelector('#running').dataset.state === 'paused'");
        assert_eq!(
            zonk_button(&browser),
            json!({ "look": "stop", "icon": "stop", "words": "Stop", "tag": "Paused", "runner": true, "moving": false })
        );
        assert_eq!(
            browser.run(size),
            ready,
            "paused is in the same place, the same size"
        );
        browser.press("Continue");
        browser.wait_for("return document.querySelector('#running').dataset.state === 'running'");
        browser.click("#debugger");
        // The runner is beside ZONK!, on its right, running ahead of it, and taller than it.
        let runner = browser.run(
            "const run = document.querySelector('#run').getBoundingClientRect();
             const runner = document.querySelector('#runner svg').getBoundingClientRect();
             return [runner.left >= run.right, runner.height > run.height, runner.right <= innerWidth];",
        );
        assert_eq!(
            runner,
            json!([true, true, true]),
            "right of ZONK!, bigger, on the page"
        );
        browser.take_picture(if dark {
            "zonk-running-dark"
        } else {
            "zonk-running"
        });
        // Changed blocks stop it, and ZONK! runs them.
        browser
            .run("Blockly.getMainWorkspace().getBlockById('light').setFieldValue('off', 'STATE')");
        browser.wait_for_words("Stopped, because the blocks changed.");
        browser.click("#run");
        assert_eq!(zonk_button(&browser)["look"], "pressed");
        browser.wait_for("return document.querySelector('#run').classList.contains('is-stop')");
        assert_eq!(
            browser.board.told().last().map(String::as_str),
            Some("D16 off")
        );
        // Stopped: back to ready.
        browser.press("Stop");
        browser.wait_for("return document.querySelector('#state').textContent === 'Stopped.'");
        assert_eq!(
            zonk_button(&browser),
            json!({ "look": "ready", "icon": "run", "words": "ZONK!", "tag": "", "runner": true, "moving": false })
        );
    }
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_project_that_keeps_things_on_or_has_a_problem_shows_it() {
    let browser = Browser::logged_in();
    browser.open_project("Alarm", &started(&[light("light", "on")]));
    let ready = browser.run(TAG_AND_ZONK);
    browser.click("#run");
    browser.wait_for_words("Keeping things on");
    assert_eq!(
        browser.run(TAG_AND_ZONK),
        ready,
        "the longest words fit the same space"
    );
    // Its blocks are done, so nothing moves, but it still says so.
    assert_eq!(
        zonk_button(&browser),
        json!({ "look": "stop", "icon": "stop", "words": "Stop", "tag": "Still on", "runner": true, "moving": false })
    );
    browser.press("Stop");
    browser.wait_for("return !document.querySelector('#run').classList.contains('is-stop')");
    // A project the Pi can't start isn't shown as pressed or running.
    let sum = json!({
        "type": "zonk_log", "id": "write", "inputs": { "TEXT": { "block": {
            "type": "zonk_math", "id": "sum", "fields": { "OP": "divide" },
            "inputs": { "A": number("a", 1.0), "B": number("b", 0.0) },
        } } },
    });
    browser.open_project("Divide", &started(&[sum]));
    browser.click("#run");
    browser.wait_for_words("I can't divide by zero.");
    // The problem can reach the page a moment before the news that the run has ended.
    browser.wait_for(
        "return !document.querySelector('#run').classList.contains('is-starting')
             && !document.body.classList.contains('is-running')",
    );
    assert_eq!(zonk_button(&browser)["look"], "ready");
    browser.open_project(
        "Empty",
        &json!({ "blocks": { "languageVersion": 0, "blocks": [] } }),
    );
    browser.click("#run");
    browser.wait_for_words("Add a");
    assert_eq!(
        zonk_button(&browser),
        json!({ "look": "ready", "icon": "run", "words": "ZONK!", "tag": "", "runner": true, "moving": false })
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_runner_stays_beside_zonk_when_the_top_bar_is_full() {
    let browser = Browser::logged_in();
    browser.open_project(
        "A very long project name, cut short here",
        &started(&[wait("wait", 600.0)]),
    );
    browser.click("#run");
    browser.wait_for(RUNNING);
    let together = browser.run(
        "const box = (place) => document.querySelector(place).getBoundingClientRect();
         const [tag, run, runner] = ['#running', '#run', '#runner'].map(box);
         const row = (one, other) => Math.abs((one.top + one.bottom) / 2 - (other.top + other.bottom) / 2) < 10;
         return [row(tag, run), row(run, runner), runner.left >= run.right, runner.right <= innerWidth];",
    );
    assert_eq!(together, json!([true, true, true, true]));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn zonk_doesnt_say_running_when_the_pi_cant_be_reached() {
    let mut browser = Browser::logged_in();
    browser.open_project(
        "Away",
        &started(&[light("light", "on"), wait("wait", 600.0)]),
    );
    browser.click("#run");
    browser.wait_for(RUNNING);
    browser.stop_zonk();
    browser.wait_for_words("I can't reach the Pi");
    assert_eq!(
        zonk_button(&browser),
        json!({ "look": "ready", "icon": "run", "words": "ZONK!", "tag": "", "runner": true, "moving": false })
    );
    assert_eq!(
        browser.run("return document.querySelector('#state').textContent"),
        ""
    );
    browser.start_zonk();
    browser.wait_for("return !document.querySelector('[data-key=offline]')");
}

/// A stack that reads the distance sensor on D22 again and again.
fn measuring() -> Json {
    json!({
        "type": "zonk_forever", "id": "forever", "inputs": { "DO": { "block": {
            "type": "zonk_log", "id": "write", "inputs": { "TEXT": { "block": {
                "type": "mod:distance:distance", "id": "distance",
                "fields": { "SOCKET": "D22", "UNIT": "cm" },
            } } },
            "next": { "block": wait("wait", 0.1) },
        } } },
    })
}

/// What the readings under the blocks say, and how many blocks have the running mark.
fn readings_and_marks(browser: &Browser) -> Json {
    browser.run(
        "return {
             readings: document.querySelector('#readings').textContent,
             running: document.querySelectorAll('.zonk-busy').length,
         };",
    )
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn readings_and_running_marks_go_when_the_pi_cant_be_reached() {
    let mut browser = Browser::logged_in();
    browser.board.set_distance("D22", Ok(Some(25.4)));
    browser.open_project("Parking", &started(&[measuring()]));
    browser.click("#run");
    browser.wait_for_words("25.4 cm, 10.0 inches");
    browser.wait_for("return !!document.querySelector('.zonk-busy')");
    browser.stop_zonk();
    browser.wait_for("return !!document.querySelector('[data-key=offline]')");
    assert_eq!(
        readings_and_marks(&browser),
        json!({ "readings": "", "running": 0 })
    );
}

/// Makes the page lose the Pi while the project goes on running there, checks that nothing on
/// the page says what the project is doing, then lets the page reach the Pi again.
fn lose_the_pi_for_a_while(browser: &Browser) {
    browser.lose_the_pi();
    browser.wait_for("return !!document.querySelector('[data-key=offline]')");
    assert_eq!(debugging::debugger_shows(browser), debugging::away());
    assert_eq!(
        readings_and_marks(browser),
        json!({ "readings": "", "running": 0 })
    );
    browser.reach_the_pi_again();
    browser.wait_for("return !document.querySelector('[data-key=offline]')");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_debugger_marks_and_readings_come_back_when_the_pi_is_reached_again() {
    let browser = Browser::logged_in();
    browser.board.set_distance("D22", Ok(Some(25.4)));
    browser.open_project("Parking", &started(&[measuring()]));
    browser.click("#debugger");
    browser.click("#run");
    debugging::panel_says(&browser, "Running.");
    browser.wait_for_words("25.4 cm, 10.0 inches");
    browser.wait_for("return !!document.querySelector('.zonk-busy')");
    lose_the_pi_for_a_while(&browser);
    debugging::panel_says(&browser, "Running.");
    browser.wait_for_words("25.4 cm, 10.0 inches");
    browser.wait_for("return !!document.querySelector('.zonk-busy')");
    // Paused at a breakpoint, the paused mark comes back too.
    debugging::right_click(&browser, "wait");
    browser.press("Add breakpoint");
    debugging::panel_says(&browser, "Stopped at a breakpoint. Paused before: ");
    debugging::paused_on(&browser, "wait");
    let mut debugger = debugging::debugger_shows(&browser);
    lose_the_pi_for_a_while(&browser);
    debugging::paused_on(&browser, "wait");
    // The timer may have gone on meanwhile.
    let mut again = debugging::debugger_shows(&browser);
    for shown in [&mut debugger, &mut again] {
        shown.as_object_mut().unwrap().remove("timer");
    }
    assert_eq!(again, debugger);
    browser.wait_for_words("25.4 cm, 10.0 inches");
    // Its buttons work again. After the wait, the loop goes round.
    browser.press("Step");
    debugging::paused_on(&browser, "forever");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn with_reduced_motion_the_running_tag_stays_still() {
    let browser = Browser::logged_in_calm();
    browser.open_project("Calm", &started(&[wait("wait", 600.0)]));
    browser.click("#run");
    browser.wait_for(RUNNING);
    assert_eq!(
        zonk_button(&browser),
        json!({ "look": "stop", "icon": "stop", "words": "Stop", "tag": "Running", "runner": true, "moving": false })
    );
    browser.take_picture("zonk-running-calm");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn an_open_project_stays_open_when_zonk_restarts() {
    let mut browser = Browser::logged_in();
    let id = browser.open_project("Restart", &started(&[light("light", "on")]));
    browser.click("#run");
    browser.wait_for_words("Keeping things on");
    browser.restart_zonk();
    browser.wait_for_words("I can't reach the Pi");
    browser.wait_for("return !document.querySelector('[data-key=offline]')");
    browser.run("await new Promise((done) => setTimeout(done, 500))");
    let name = "return document.querySelector('#name').textContent";
    assert_eq!(browser.run(name), "Restart");
    assert_eq!(
        browser.run("return document.querySelector('#notices').textContent"),
        ""
    );
    // Nothing runs by itself, and the page can still change and run the project.
    browser.wait_for("return !document.querySelector('#run').classList.contains('is-stop')");
    browser.run("Blockly.getMainWorkspace().getBlockById('light').setFieldValue('off', 'STATE')");
    browser.until("the change is saved", || {
        browser.saved_text(&id).contains("off")
    });
    browser.click("#run");
    browser.until("it runs", || {
        browser
            .board
            .told()
            .last()
            .is_some_and(|last| last == "D16 off")
    });
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_change_made_while_a_save_is_on_its_way_is_there_after_the_page_closes() {
    let browser = Browser::logged_in();
    let id = browser.open_project("Mid save", &started(&[light("light", "on")]));
    let light = "Blockly.getMainWorkspace().getBlockById('light')";
    // The Pi gets each save, and the page never hears so.
    browser.run(
        "const real = window.fetch;
         window.fetch = async (path, options) => {
            const reply = await real(path, options);
            return options?.method === 'PUT' ? new Promise(() => {}) : reply;
         };",
    );
    browser.run(&format!("{light}.setFieldValue('off', 'STATE')"));
    browser.until("the light is saved as off", || {
        browser.saved_text(&id).contains(r#""STATE":"off""#)
    });
    let before = browser.store.checkpoints(&id).unwrap().len();
    browser.run(&format!("{light}.setFieldValue('on', 'STATE')"));
    browser.reopen(&id);
    browser.until("the light is saved as on", || {
        browser.saved_text(&id).contains(r#""STATE":"on""#)
    });
    assert_eq!(
        browser.run(&format!("return {light}.getFieldValue('STATE')")),
        json!("on")
    );
    // Nothing was refused: no notice, and no checkpoint of blocks that couldn't be saved.
    assert_eq!(
        browser.run("return document.querySelector('#notices').textContent"),
        ""
    );
    assert_eq!(browser.store.checkpoints(&id).unwrap().len(), before);
    // A page that closes before it hears its only save arrived has nothing left to send.
    browser.wait_for("return document.querySelector('#saved').textContent === 'Saved'");
    browser.run(
        "const real = window.fetch;
         window.fetch = async (path, options) => {
            const reply = await real(path, options);
            return options?.method === 'PUT' ? new Promise(() => {}) : reply;
         };",
    );
    browser.run(&format!("{light}.setFieldValue('off', 'STATE')"));
    browser.until("the light is saved as off again", || {
        browser.saved_text(&id).contains(r#""STATE":"off""#)
    });
    let revision = browser.store.get(&id).unwrap().revision;
    browser.reopen(&id);
    assert_eq!(
        browser.run("return document.querySelector('#notices').textContent"),
        ""
    );
    assert_eq!(browser.store.get(&id).unwrap().revision, revision);
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn changes_in_a_row_are_kept_once_and_none_is_lost_when_the_page_closes() {
    let browser = Browser::logged_in();
    let id = browser.open_project("Busy", &started(&[light("light", "on")]));
    // Each time the blocks are reported as changed, they are kept in the browser.
    browser.run(
        "window.keeps = 0;
         const set = Storage.prototype.setItem;
         Storage.prototype.setItem = function (key, value) {
            if (key.includes('unsent')) window.keeps += 1;
            return set.call(this, key, value);
         };
         const light = Blockly.getMainWorkspace().getBlockById('light');
         // On a very busy machine a wait can run long enough to count as a pause between changes.
         window.pauses = 0;
         for (let change = 0; change < 12; change += 1) {
            light.setFieldValue(change % 2 === 0 ? 'off' : 'on', 'STATE');
            const before = performance.now();
            await new Promise((done) => setTimeout(done, 40));
            if (performance.now() - before > 200) window.pauses += 1;
         }
         light.setFieldValue('off', 'STATE');",
    );
    browser.until("the light is saved as off", || {
        browser.saved_text(&id).contains(r#""STATE":"off""#)
    });
    // Kept once for the whole row of changes, and once more for each pause there was in it.
    let kept = browser.run("return [window.keeps, window.pauses]");
    let (keeps, pauses) = (kept[0].as_i64().unwrap(), kept[1].as_i64().unwrap());
    assert!((1..=1 + pauses).contains(&keeps), "{kept}");
    // The page has heard that the Pi has them, so the next change is kept with the new revision.
    browser.wait_for("return document.querySelector('#saved').textContent === 'Saved'");
    // A change made just before the page closes is sent when the project opens again.
    browser.run("Blockly.getMainWorkspace().getBlockById('light').setFieldValue('on', 'STATE')");
    browser.reopen(&id);
    browser.until("the light is saved as on", || {
        browser.saved_text(&id).contains(r#""STATE":"on""#)
    });
    let shown = "return Blockly.getMainWorkspace().getBlockById('light').getFieldValue('STATE')";
    assert_eq!(browser.run(shown), json!("on"));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_change_made_just_before_zonk_runs_too() {
    let browser = Browser::logged_in();
    browser.open_project("Quick", &started(&[light("light", "on")]));
    browser.run(
        "Blockly.getMainWorkspace().getBlockById('light').setFieldValue('off', 'STATE');
         document.querySelector('#run').click();",
    );
    browser.until("the light is told", || !browser.board.told().is_empty());
    assert_eq!(browser.board.told()[0], "D16 off");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_problem_is_shown_on_its_block_and_in_the_log() {
    let browser = Browser::logged_in();
    let sum = json!({
        "type": "zonk_log", "id": "write", "inputs": { "TEXT": { "block": {
            "type": "zonk_math", "id": "sum", "fields": { "OP": "divide" },
            "inputs": { "A": number("a", 1.0), "B": number("b", 0.0) },
        } } },
    });
    browser.open_project("Divide", &started(&[sum]));
    browser.click("#run");
    browser.wait_for_words("I can't divide by zero.");
    browser.wait_for("return !!document.querySelector('.zonk-problem')");
    browser.take_picture("problem");
    browser.press("Show the block");
    browser.press("Log");
    browser.wait_for("return document.querySelector('dialog .is-problem')?.textContent.includes('divide by zero')");
    browser.take_picture("log");
    browser.run("document.querySelector('dialog').close()");
    // Running it again takes the mark away until it happens again.
    browser.run("Blockly.getMainWorkspace().getBlockById('b').setFieldValue(2, 'NUM')");
    browser.click("#run");
    browser.wait_for("return !document.querySelector('.zonk-problem')");
    browser.wait_for("return !document.querySelector('#notices').textContent.includes('divide')");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn what_a_project_writes_shows_in_the_log() {
    let browser = Browser::logged_in();
    let var = json!({ "VAR": { "id": "n" } });
    let blocks = [
        json!({ "type": "variables_set", "id": "set", "fields": var,
            "inputs": { "VALUE": number("zero", 0.0) } }),
        json!({ "type": "math_change", "id": "add", "fields": var,
            "inputs": { "DELTA": number("one", 1.0) } }),
        json!({ "type": "zonk_log", "id": "write", "inputs": { "TEXT": {
            "shadow": { "type": "zonk_text", "id": "hello", "fields": { "TEXT": "hello" } },
            "block": { "type": "zonk_format", "id": "format", "inputs": {
                "NUMBER": { "shadow": { "type": "zonk_number", "id": "f", "fields": { "NUM": 2.675 } },
                    "block": { "type": "variables_get", "id": "get", "fields": var } },
                "PLACES": number("places", 2.0),
            } },
        } } }),
    ];
    let mut whole = started(&blocks);
    whole["variables"] = json!([
        { "name": "go", "id": "m", "type": "message" },
        { "name": "num", "id": "n", "type": "Number" },
    ]);
    browser.open_project("Counter", &whole);
    browser.click("#run");
    browser.press("Log");
    browser.wait_for("return [...document.querySelectorAll('dialog .is-wrote')].some((line) => line.textContent.includes('1.00'))");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_clash_names_the_other_project_and_offers_to_stop_it() {
    let browser = Browser::logged_in();
    let blocks = started(&[light("light", "on"), wait("wait", 600.0)]);
    browser.open_project("Alarm", &blocks);
    browser.click("#run");
    browser.wait_for(RUNNING);
    browser.open_project("Doorbell", &blocks);
    browser.wait_for_words("1 other project is running");
    browser.click("#run");
    browser.wait_for_words("Alarm");
    browser.take_picture("clash");
    browser.press("Stop that project");
    browser.wait_for(RUNNING);
    browser.wait_for("return !document.querySelector('#notices').textContent.includes('Alarm')");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn temperature_and_humidity_are_shown_in_both_scales() {
    for dark in [false, true] {
        temperature_and_humidity_shown(dark);
    }
}

fn temperature_and_humidity_shown(dark: bool) {
    let browser = Browser::logged_in_with(dark);
    let air = zonk_board::Air {
        celsius: 22.5,
        humidity: 41.4,
    };
    browser.board.set_air("D5", Ok(Some(air)));
    let weather = json!({
        "type": "zonk_forever", "id": "forever", "inputs": { "DO": { "block": {
            "type": "zonk_log", "id": "write", "inputs": { "TEXT": { "block": {
                "type": "mod:temp_humidity:temperature", "id": "warm",
                "fields": { "SOCKET": "D5", "SCALE": "F" },
            } } },
            "next": { "block": wait("wait", 0.1) },
        } } },
    });
    browser.open_project("Weather", &started(&[weather]));
    browser.click("#run");
    browser.wait_for_words("22.5°C, 72.5°F, humidity 41%");
    browser.take_picture(if dark {
        "air-readings-dark"
    } else {
        "air-readings"
    });
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn sensors_are_shown_while_a_project_runs() {
    let browser = Browser::logged_in();
    browser.board.set_distance("D22", Ok(Some(25.4)));
    let near = json!({
        "type": "zonk_forever", "id": "forever", "inputs": { "DO": { "block": {
            "type": "zonk_log", "id": "write", "inputs": { "TEXT": { "block": {
                "type": "mod:distance:distance", "id": "distance",
                "fields": { "SOCKET": "D22", "UNIT": "cm" },
            } } },
            "next": { "block": wait("wait", 0.1) },
        } } },
    });
    browser.open_project("Parking", &started(&[near]));
    browser.click("#run");
    browser.wait_for_words("25.4 cm, 10.0 inches");
    browser.take_picture("readings");
    browser.board.set_distance(
        "D22",
        Err(zonk_board::HardwareError::SensorNoEcho {
            socket: "D22".into(),
            misses: 5,
        }),
    );
    browser.wait_for("return document.querySelector('#notices').textContent.includes('D22')");
    browser.take_picture("lost-sensor");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_checkpoint_brings_old_blocks_back() {
    let browser = Browser::logged_in();
    let id = browser.open_project("Back", &started(&[light("light", "on")]));
    browser.press("Checkpoints");
    browser.press("Save a checkpoint");
    browser.type_in("#answer", "before\u{e007}");
    browser.wait_for_words("before");
    browser.press("Close");
    browser.run("Blockly.getMainWorkspace().getBlockById('light').dispose()");
    browser.until("the light is gone", || {
        !browser.saved(&id).to_string().contains("set_light")
    });
    browser.press("Checkpoints");
    browser.take_picture("checkpoints");
    browser.press("Go back to this");
    browser.wait_for("return !!Blockly.getMainWorkspace().getBlockById('light')");
    assert!(browser.saved(&id).to_string().contains("set_light"));
    // What was there before going back can be had again too.
    assert_eq!(browser.store.checkpoints(&id).unwrap().len(), 2);
}

/// Lets the page hold back what the Pi says, from when `window.holding` is set until
/// `window.release()`. The live socket is found when the page next sends on it.
fn hold_live_messages(browser: &Browser) {
    browser.run(
        "const send = WebSocket.prototype.send;
         window.holding = false;
         WebSocket.prototype.send = function (data) {
             if (!window.release) {
                 const socket = this;
                 const hear = socket.onmessage;
                 const held = [];
                 socket.onmessage = (event) => (window.holding ? held.push(event) : hear.call(socket, event));
                 window.release = () => {
                     window.holding = false;
                     for (const event of held.splice(0)) hear.call(socket, event);
                 };
             }
             return send.call(this, data);
         };",
    );
    browser.wait_for("return !!window.release");
}

/// Saves a checkpoint of the blocks as they are, named `name`.
fn save_checkpoint(browser: &Browser, name: &str) {
    // While ZONK! is still pressed, the other buttons wait.
    browser.wait_for("return !document.querySelector('#run').classList.contains('is-starting')");
    browser.press("Checkpoints");
    browser.press("Save a checkpoint");
    browser.type_in("#answer", &format!("{name}\u{e007}"));
    browser.wait_for_words(name);
    browser.press("Close");
}

/// Goes back to the newest checkpoint, and waits until the page has opened the project again:
/// the block `marked` is drawn anew then.
fn go_back_to_it(browser: &Browser, marked: &str) {
    let block = format!("Blockly.getMainWorkspace().getBlockById({})", json!(marked));
    browser.run(&format!("{block}.markedBefore = true"));
    browser.press("Checkpoints");
    browser.press("Go back to this");
    browser.wait_for(&format!("return {block} && !{block}.markedBefore"));
    // The rest of opening it is done in the same turn, or a moment after.
    browser.run("await new Promise((done) => setTimeout(done, 300))");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn stop_stops_the_run_just_after_the_project_is_opened_again() {
    let browser = Browser::logged_in();
    browser.open_project(
        "Again",
        &started(&[light("light", "on"), wait("wait", 600.0)]),
    );
    hold_live_messages(&browser);
    browser.click("#run");
    browser.wait_for(RUNNING);
    save_checkpoint(&browser, "same");
    // The same blocks come back, so the run goes on, and the page opens the project again.
    browser.run("window.holding = true");
    go_back_to_it(&browser, "light");
    assert_eq!(zonk_button(&browser)["look"], "stop");
    // Pressed before the Pi says anything new about the project.
    browser.press("Stop");
    let went_wrong = || {
        browser
            .run("return document.body.innerText.includes('Something went wrong')")
            .as_bool()
            .unwrap_or_default()
    };
    browser.until(
        "the run stops, or the page says something went wrong",
        || browser.board.taken().is_empty() || went_wrong(),
    );
    assert!(!went_wrong(), "the page says something went wrong");
    browser.run("window.release()");
    browser.wait_for("return document.querySelector('#state').textContent === 'Stopped.'");
    assert!(!went_wrong());
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_problem_shows_again_after_the_project_is_opened_again() {
    let browser = Browser::logged_in();
    let sum = json!({
        "type": "zonk_log", "id": "write", "inputs": { "TEXT": { "block": {
            "type": "zonk_math", "id": "sum", "fields": { "OP": "divide" },
            "inputs": { "A": number("a", 1.0), "B": number("b", 0.0) },
        } } },
    });
    browser.open_project("Divide again", &started(&[sum]));
    browser.click("#run");
    browser.wait_for_words("I can't divide by zero.");
    browser.wait_for("return !!document.querySelector('.zonk-problem')");
    save_checkpoint(&browser, "same");
    go_back_to_it(&browser, "write");
    browser.wait_for_words("I can't divide by zero.");
    browser.wait_for("return !!document.querySelector('.zonk-problem')");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_status_page_stops_everything() {
    let browser = Browser::logged_in();
    browser.open_project("Alarm", &started(&[light("light", "on")]));
    browser.click("#run");
    browser.wait_for_words("Keeping things on");
    browser.go("/status");
    browser.wait_for_words("LED button on D16");
    browser.take_picture("status-running");
    browser.press("Stop everything");
    browser.wait_for_words("Nothing is running.");
    assert!(browser.board.taken().is_empty());
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_status_page_says_when_it_cant_load_and_tries_again() {
    let browser = Browser::logged_in();
    browser.open_cut_off("/status", "/api/status");
    browser.wait_for_words(
        "I can't reach the Pi. Is it on, and is this computer on the same network?",
    );
    browser.take_picture("status-cut-off");
    // The live connection still works, so the running list fills, and the message stays.
    browser.wait_for_words("Nothing is running.");
    assert_eq!(
        browser.run("return document.querySelector('#version').textContent"),
        ""
    );
    assert_eq!(
        browser.run("return document.querySelector('#pi').textContent"),
        "zonk-07"
    );
    browser.reach_again();
    browser.press("Try again");
    browser.wait_for_words("Only this computer can open Zonk");
    browser.wait_for("return document.querySelector('#lost').textContent === ''");
    assert_ne!(
        browser.run("return document.querySelector('#version').textContent"),
        ""
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_stop_the_pi_refuses_on_the_status_page_says_why() {
    let browser = Browser::logged_in();
    browser.open_project("Alarm", &started(&[light("light", "on")]));
    browser.click("#run");
    browser.wait_for_words("Keeping things on");
    browser.go("/status");
    browser.wait_for_words("LED button on D16");
    // The Pi says no to each stop, in its own words.
    browser.run(
        "const real = window.fetch;
         window.refusal = 'The Pi is busy. Try stopping it again.';
         window.fetch = (asked, ...rest) => String(asked).includes('stop')
             ? Promise.resolve(new Response(
                 JSON.stringify({ code: 'busy', message: window.refusal }), { status: 409 }))
             : real(asked, ...rest);",
    );
    browser.click("#running .z-stop");
    browser.wait_for_words("The Pi is busy. Try stopping it again.");
    browser.take_picture("status-stop-refused");
    browser.run("window.refusal = 'The Pi is still busy. Try stopping everything again.';");
    browser.press("Stop everything");
    browser.wait_for_words("The Pi is still busy. Try stopping everything again.");
    // The message stays while the Pi keeps saying what runs, at least every 3 seconds.
    thread::sleep(Duration::from_secs(4));
    browser.wait_for_words("The Pi is still busy. Try stopping everything again.");
    assert!(!browser.board.taken().is_empty());
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_project_can_be_set_to_start_with_the_pi() {
    const ON: &str =
        "return document.querySelector('#start-with-pi').getAttribute('aria-checked') === 'true'";
    let mut browser = Browser::logged_in();
    browser.wait_for("return document.querySelector('#start-with-pi').disabled");
    let blocks = started(&[light("light", "on"), wait("wait", 600.0)]);
    let id = browser.open_project("Night light", &blocks);
    browser.click("#start-with-pi");
    browser.wait_for_words("Press ZONK! on this project once");
    browser.wait_for(ON);
    browser.click("#run");
    browser.wait_for(RUNNING);
    browser.click("#start-with-pi");
    browser.until("it is off", || {
        !browser.store.summary(&id).unwrap().start_with_pi
    });
    browser.click("#start-with-pi");
    browser.wait_for_words("Night light will start when the Pi turns on.");
    browser.take_picture("start-with-pi");
    browser.click("#projects");
    browser.wait_for_words("Runs when the Pi turns on");
    browser.take_picture("start-with-pi-list");
    browser.run("document.querySelector('dialog').close()");
    // The page shows it running after the Pi was turned off and on.
    browser.restart_zonk();
    browser.wait_for(RUNNING);
    browser.wait_for(ON);
    // Another project that needs the same light finds out before the Pi is turned off.
    browser.press("Stop");
    browser.open_project("Doorbell", &blocks);
    browser.wait_for(
        "return document.querySelector('#start-with-pi').getAttribute('aria-checked') === 'false'",
    );
    browser.click("#run");
    browser.wait_for(RUNNING);
    browser.click("#start-with-pi");
    browser.wait_for_words("Night light starts first and uses the LED button on D16.");
    browser.take_picture("start-clash");
}

/// Presses a button in the row of a list that has these words.
fn press_in_row(browser: &Browser, row: &str, words: &str) {
    let found = browser.run(&format!(
        "const row = [...document.querySelectorAll('dialog li')].find((li) => li.textContent.includes({}));
         const found = [...(row?.querySelectorAll('button') ?? [])].find((button) => button.textContent === {});
         found?.click();
         return !!found;",
        json!(row),
        json!(words)
    ));
    assert_eq!(found, true, "{words} in {row}");
}

/** Picks the project in the start order with these words, then presses a button above the list. */
fn choose_and_press(browser: &Browser, row: &str, words: &str) {
    let found = browser.run(&format!(
        "const item = [...document.querySelectorAll('dialog .starts .item')].find((item) => item.textContent.includes({row}));
         item?.click();
         const found = [...document.querySelectorAll('dialog .starts-tools button')]
             .find((button) => button.textContent === {words} || button.getAttribute('aria-label') === {words});
         if (!item || !found || found.disabled) return false;
         found.click();
         return true;",
        row = json!(row),
        words = json!(words)
    ));
    assert_eq!(found, true, "{words} for {row}");
}

fn rows(browser: &Browser) -> Json {
    browser.run("return [...document.querySelectorAll('dialog .starts .item')].map((item) => item.innerText.replace(/\\s+/g, ' '))")
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_start_order_can_be_changed_in_its_own_list() {
    for dark in [false, true] {
        let theme = if dark { "dark" } else { "light" };
        let browser = Browser::logged_in_with(dark);
        let blocks = started(&[light("light", "on")]);
        for name in ["Quiet", "Night light", "Doorbell"] {
            browser.open_project(name, &blocks);
            browser.click("#run");
            browser.wait_for_words("Keeping things on");
            browser.press("Stop");
            browser.wait_for_words("Stopped.");
            if name != "Quiet" {
                browser.click("#start-with-pi");
            }
        }
        let names = || -> Vec<String> {
            browser
                .store
                .starting_with_pi()
                .into_iter()
                .map(|project| project.name)
                .collect()
        };
        assert_eq!(names(), ["Night light", "Doorbell"]);
        // Doorbell was switched on last, and hears why it won't start, with a way to fix it.
        browser.wait_for_words("Night light starts first and uses the LED button on D16.");
        browser.press("Start order");
        browser.wait_for("return !!document.querySelector('dialog .starts')");
        browser.wait_for("return document.querySelectorAll('dialog .starts .item').length === 2");
        assert_eq!(
            rows(&browser),
            json!([
                "1. Night light Starts with the version last run with ZONK!",
                "2. Doorbell Won't start. Night light starts first and uses the LED button on D16. Only one of them can have it.",
            ])
        );
        browser.wait_for_words("Other projects");
        browser.take_picture(&format!("start-order-{theme}"));
        // The first project is picked to begin with, so it can't go up.
        assert_eq!(
            browser
                .run("return document.querySelector('dialog [aria-label=\"Move up\"]').disabled"),
            true
        );
        choose_and_press(&browser, "2. Doorbell", "Move up");
        browser.until("the order changed", || {
            names() == ["Doorbell", "Night light"]
        });
        browser.wait_for("return document.querySelector('dialog .starts .item strong').textContent === '1. Doorbell'");
        assert!(
            rows(&browser)[1]
                .as_str()
                .unwrap()
                .contains("Won't start. Doorbell starts first")
        );
        // Dragging moves a project too: Night light goes back to the top.
        let handle = |at: usize| -> (i64, i64) {
            let spot = browser.run(&format!(
                "const box = document.querySelectorAll('dialog .starts .handle')[{at}].getBoundingClientRect();
                 return [Math.round(box.left + box.width / 2), Math.round(box.top + box.height / 2)];"
            ));
            (spot[0].as_i64().unwrap(), spot[1].as_i64().unwrap())
        };
        let (from, to) = (handle(1), handle(0));
        browser.drag(from, (to.0, to.1 - 20));
        browser.until("it was dragged", || names() == ["Night light", "Doorbell"]);
        browser.wait_for("return document.querySelector('dialog .starts .item strong').textContent === '1. Night light'");
        // Dragging only a little leaves it where it was.
        let (from, _) = (handle(0), ());
        browser.drag(from, (from.0, from.1 + 5));
        browser.run("await new Promise((done) => setTimeout(done, 500))");
        assert_eq!(names(), ["Night light", "Doorbell"]);
        // The handle also moves it with the arrow keys.
        browser.run("document.querySelectorAll('dialog .starts .handle')[1].focus()");
        browser.keys("\u{e013}");
        browser.until("it moved up with a key", || {
            names() == ["Doorbell", "Night light"]
        });
        browser.wait_for("return document.querySelector('dialog .starts .item strong').textContent === '1. Doorbell'");
        browser.take_picture(&format!("start-order-moved-{theme}"));
        // Doorbell is still picked after it moved, so the arrows keep moving it.
        assert_eq!(
            browser.run("return document.querySelector('dialog .starts .item[aria-pressed=\"true\"] strong').textContent"),
            "1. Doorbell"
        );
        choose_and_press(&browser, "1. Doorbell", "Don't start");
        browser.until("Doorbell is off", || names() == ["Night light"]);
        browser.wait_for("return document.querySelectorAll('dialog .starts .item').length === 1");
        press_in_row(&browser, "Doorbell", "Start it too");
        browser.until("Doorbell is at the end", || {
            names() == ["Night light", "Doorbell"]
        });
        browser.wait_for("return document.querySelectorAll('dialog .starts .item').length === 2");
        browser.press("Close");
        browser.wait_for("return !document.querySelector('dialog')");
    }
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_handle_keeps_the_focus_so_the_arrow_keys_move_a_project_again() {
    let browser = Browser::logged_in();
    browser.open_project("Night light", &started(&[light("light", "on")]));
    for name in ["Alarm", "Bell", "Counter"] {
        let id = browser.store.create(name, "{}").unwrap().id;
        browser.store.set_start_with_pi(&id, true).unwrap();
    }
    let names = || -> Vec<String> {
        browser
            .store
            .starting_with_pi()
            .into_iter()
            .map(|project| project.name)
            .collect()
    };
    browser.click("#starts");
    browser.wait_for("return document.querySelectorAll('dialog .starts .item').length === 3");
    browser.run("document.querySelectorAll('dialog .starts .handle')[0].focus()");
    browser.keys("\u{e015}");
    browser.until("Alarm moved down one", || {
        names() == ["Bell", "Alarm", "Counter"]
    });
    browser.wait_for(
        "return document.querySelectorAll('dialog .starts .item strong')[1].textContent === '2. Alarm'",
    );
    // The second press needs no Tab back to the handle: it still has the focus.
    browser.keys("\u{e015}");
    browser.until("Alarm moved down two", || {
        names() == ["Bell", "Counter", "Alarm"]
    });
    browser.wait_for(
        "return document.querySelectorAll('dialog .starts .item strong')[2].textContent === '3. Alarm'",
    );
    assert_eq!(
        browser.run(
            "const focused = document.activeElement;
             return [focused.classList.contains('handle'),
                     focused.closest('li')?.querySelector('.item strong').textContent];"
        ),
        json!([true, "3. Alarm"])
    );
    // At the bottom, a press down leaves it there, with the focus still on its handle.
    browser.keys("\u{e015}");
    browser.run("await new Promise((done) => setTimeout(done, 300))");
    assert_eq!(names(), ["Bell", "Counter", "Alarm"]);
    // Up works the same way.
    browser.keys("\u{e013}");
    browser.until("Alarm moved up one", || {
        names() == ["Bell", "Alarm", "Counter"]
    });
    browser.wait_for(
        "return document.activeElement.closest('li')?.querySelector('.item strong').textContent === '2. Alarm'
             && document.activeElement.classList.contains('handle')",
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn turning_off_the_last_start_leaves_the_focus_on_close() {
    let browser = Browser::logged_in();
    browser.open_project("Night light", &started(&[light("light", "on")]));
    let id = browser.store.create("Alarm", "{}").unwrap().id;
    browser.store.set_start_with_pi(&id, true).unwrap();
    browser.click("#starts");
    browser.wait_for("return document.querySelectorAll('dialog .starts .item').length === 1");
    // The keyboard gives "Don't start" the focus before it is pressed. With nothing left to turn
    // off, the button can't be pressed again, so the focus moves on to Close.
    browser.run(
        "document.querySelector('dialog .starts .item').click();
         const off = [...document.querySelectorAll('dialog .starts-tools button')]
             .find((button) => button.textContent === \"Don't start\");
         off.focus();
         off.click();",
    );
    browser.until("Alarm is off", || {
        !browser.store.summary(&id).unwrap().start_with_pi
    });
    browser.wait_for_words("No projects start with the Pi yet.");
    assert_eq!(
        browser.run(
            "const focused = document.activeElement;
             return [focused?.textContent, !!document.querySelector('dialog[open]')?.contains(focused)];"
        ),
        json!(["Close", true])
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn an_arrow_that_reaches_the_end_hands_the_focus_to_the_other_arrow() {
    let browser = Browser::logged_in();
    browser.open_project("Night light", &started(&[light("light", "on")]));
    for name in ["Alarm", "Bell", "Counter"] {
        let id = browser.store.create(name, "{}").unwrap().id;
        browser.store.set_start_with_pi(&id, true).unwrap();
    }
    let names = || -> Vec<String> {
        browser
            .store
            .starting_with_pi()
            .into_iter()
            .map(|project| project.name)
            .collect()
    };
    // Presses an arrow the way the keyboard does: it has the focus first.
    let press_arrow = |label: &str| {
        browser.run(&format!(
            "const arrow = document.querySelector('dialog .starts-tools [aria-label={}]');
             arrow.focus();
             arrow.click();",
            json!(label)
        ));
    };
    let focused = || {
        browser.run(
            "const focused = document.activeElement;
             return [focused?.getAttribute('aria-label'),
                     !!document.querySelector('dialog[open]')?.contains(focused)];",
        )
    };
    browser.click("#starts");
    browser.wait_for("return document.querySelectorAll('dialog .starts .item').length === 3");
    browser.run("document.querySelectorAll('dialog .starts .item')[1].click()");
    // Bell goes to the top, where Move up can't be pressed again, so Move down gets the focus.
    press_arrow("Move up");
    browser.until("Bell is at the top", || {
        names() == ["Bell", "Alarm", "Counter"]
    });
    browser.wait_for(
        "return document.querySelector('dialog .starts .item strong').textContent === '1. Bell'",
    );
    assert_eq!(focused(), json!(["Move down", true]));
    // Down to the bottom, where Move down can't be pressed again, so Move up gets the focus.
    press_arrow("Move down");
    browser.until("Bell is in the middle", || {
        names() == ["Alarm", "Bell", "Counter"]
    });
    browser.wait_for(
        "return document.querySelectorAll('dialog .starts .item strong')[1].textContent === '2. Bell'",
    );
    assert_eq!(focused(), json!(["Move down", true]));
    press_arrow("Move down");
    browser.until("Bell is at the bottom", || {
        names() == ["Alarm", "Counter", "Bell"]
    });
    browser.wait_for(
        "return document.querySelectorAll('dialog .starts .item strong')[2].textContent === '3. Bell'",
    );
    assert_eq!(focused(), json!(["Move up", true]));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_switch_follows_a_change_made_in_the_start_order() {
    let browser = Browser::logged_in();
    let id = browser.open_project("Night light", &started(&[light("light", "on")]));
    browser.click("#start-with-pi");
    browser.wait_for_words("Press ZONK! on this project once");
    // Without a clash there's nothing to fix in the order, so no button for it.
    assert_eq!(
        browser.run("return [...document.querySelectorAll('#notices button')].map((button) => button.textContent)"),
        json!(["Close"])
    );
    browser.click("#starts");
    browser.wait_for("return document.querySelectorAll('dialog .starts .item').length === 1");
    assert!(
        rows(&browser)[0]
            .as_str()
            .unwrap()
            .contains("Won't start. Press ZONK! on this project once")
    );
    choose_and_press(&browser, "Night light", "Don't start");
    browser.until("it is off", || {
        !browser.store.summary(&id).unwrap().start_with_pi
    });
    browser.wait_for_words("No projects start with the Pi yet.");
    browser.press("Close");
    browser.wait_for(
        "return document.querySelector('#start-with-pi').getAttribute('aria-checked') === 'false'",
    );
    // Moving a project that another page took off the list says so, and shows the list again.
    browser.click("#start-with-pi");
    browser.wait_for(
        "return document.querySelector('#start-with-pi').getAttribute('aria-checked') === 'true'",
    );
    let other = browser.store.create("Doorbell", "{}").unwrap();
    browser.store.set_start_with_pi(&other.id, true).unwrap();
    browser.click("#starts");
    browser.wait_for("return document.querySelectorAll('dialog .starts .item').length === 2");
    browser.store.set_start_with_pi(&other.id, false).unwrap();
    choose_and_press(&browser, "2. Doorbell", "Move up");
    browser.wait_for_words("changed on another page");
    browser.wait_for("return document.querySelectorAll('dialog .starts .item').length === 1");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_block_that_ran_keeps_a_fading_outline_for_a_moment() {
    let browser = Browser::logged_in();
    browser.open_project(
        "Trail",
        &started(&[wait("wait", 1.0), light("light", "on"), wait("long", 600.0)]),
    );
    let outline = "const path = Blockly.getMainWorkspace().getBlockById('wait').pathObject.svgPath;
         const look = getComputedStyle(path);
         return [path.parentNode.classList.contains('zonk-busy'), look.transitionDuration];";
    browser.click("#run");
    browser.wait_for(
        "return Blockly.getMainWorkspace().getBlockById('wait').getSvgRoot().classList.contains('zonk-busy')",
    );
    // While it runs, its outline is there at once.
    assert_eq!(browser.run(outline), json!([true, "0s"]));
    browser.until("the light is on", || !browser.board.told().is_empty());
    browser.wait_for(
        "return !Blockly.getMainWorkspace().getBlockById('wait').getSvgRoot().classList.contains('zonk-busy')",
    );
    // Once it is done, the outline fades over a second, so a fast project leaves a trail.
    assert_eq!(browser.run(outline), json!([false, "1s, 1s"]));
    let classes = browser
        .run("return [...Blockly.getMainWorkspace().getBlockById('wait').getSvgRoot().classList];");
    assert!(
        classes.as_array().unwrap().contains(&json!("zonk-fading")),
        "{classes}"
    );
    browser.press("Stop");
}
