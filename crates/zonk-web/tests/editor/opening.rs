//! Logging in, and opening projects without ever losing one.

use std::{fs, time::Instant};

use serde_json::{Value as Json, json};
use zonk_errors::MOST_PROJECT_BYTES;
use zonk_store::ProjectId;
use zonk_web::Access;

use crate::{browser::Browser, light, number, started, wait};

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_class_code_opens_the_editor() {
    let browser = Browser::open(Access::Code("rocket".into()), false);
    browser.wait_for_words("zonk-07");
    browser.type_in("#code", "banana\u{e007}");
    browser.wait_for_words("isn't the class code");
    browser.take_picture("wrong-code");
    browser.type_in("#code", "rocket\u{e007}");
    browser.wait_for_words("Pick a project");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn without_a_class_code_the_editor_just_opens() {
    let browser = Browser::open(Access::Open, false);
    browser.wait_for_words("Pick a project");
    // The welcome has the runner, so he isn't beside ZONK! too: one on a page.
    let beside =
        "return document.querySelector('#runner').checkVisibility({ visibilityProperty: true })";
    assert_eq!(browser.run(beside), false);
    browser.open_project("Open", &started(&[light("light", "on")]));
    browser.wait_for(beside);
    browser.click("#run");
    browser.until("the light is told", || !browser.board.told().is_empty());
    browser.go("/status");
    browser.wait_for_words("Only this computer can open Zonk.");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_locked_pi_says_what_to_fix() {
    let browser = Browser::open(Access::Locked, false);
    browser.wait_for_words("zonk/settings.toml");
    browser.take_picture("locked");
    assert_eq!(
        browser.run("return document.querySelectorAll('input').length"),
        0
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_project_is_made_renamed_deleted_and_brought_back() {
    let browser = Browser::logged_in();
    browser.take_picture("welcome");
    browser.press("Pick a project");
    browser.press("New project");
    browser.type_in("#answer", "Doorbell\u{e007}");
    browser.wait_for("return document.querySelector('#name').textContent === 'Doorbell'");
    browser.press("Doorbell");
    browser.press("Rename");
    browser.type_in("#answer", "Alarm\u{e007}");
    browser.wait_for("return document.querySelector('#name').textContent === 'Alarm'");
    // The list is drawn again after a rename. The live view can say so first, and a button in
    // the list that is being replaced would take no press.
    browser.wait_for(
        "return document.querySelector('dialog[open] .item strong')?.textContent === 'Alarm'",
    );
    browser.press("Delete");
    browser.press("Delete it");
    browser.wait_for("return document.querySelector('#run').disabled");
    assert!(browser.store.list().is_empty());
    // Deleted projects show once the list of them has loaded, which can take a moment, and the
    // list that was closed stays on the page for a moment too. Wait until only the new one is left.
    browser.wait_for(
        "const summary = document.querySelector('dialog[open] summary');
         return document.querySelectorAll('dialog').length === 1
             && !!summary?.checkVisibility() && summary.getBoundingClientRect().height > 0;",
    );
    browser.click("dialog[open] summary");
    browser.press("Get it back");
    browser.until("it is back", || browser.store.list().len() == 1);
    browser.wait_for("return !!document.querySelector('button.item')");
    browser.click("button.item");
    browser.press("Open");
    browser.wait_for("return document.querySelector('#run').disabled === false");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_list_shows_a_project_s_buttons_only_when_it_is_chosen() {
    for dark in [false, true] {
        let browser = Browser::logged_in_with(dark);
        let blocks = started(&[light("light", "on")]);
        let other = browser.store.create("Alarm", "{}").unwrap().id;
        browser.open_project("Doorbell", &blocks);
        browser.click("#projects");
        browser
            .wait_for("return document.querySelectorAll('dialog[open] li[data-id]').length === 2");
        // Each row's name, whether it is chosen, and the buttons that show under it.
        let rows =
            "return [...document.querySelectorAll('dialog[open] li[data-id]')].map((row) => [
                row.querySelector('strong').textContent,
                row.querySelector('.item').getAttribute('aria-expanded'),
                [...row.querySelectorAll('.actions > *')]
                    .filter((button) => button.checkVisibility())
                    .map((button) => button.textContent),
            ]).sort()";
        let all = json!(["Open", "Rename", "Duplicate", "Save to a file", "Delete"]);
        // The open project is chosen at first.
        assert_eq!(
            browser.run(rows),
            json!([["Alarm", "false", []], ["Doorbell", "true", all]])
        );
        let name = |name: &str| {
            format!(
                "[...document.querySelectorAll('dialog[open] .item')]
                    .find((item) => item.querySelector('strong').textContent === {})",
                json!(name)
            )
        };
        browser.run(&format!("{}.click()", name("Alarm")));
        assert_eq!(
            browser.run(rows),
            json!([["Alarm", "true", all], ["Doorbell", "false", []]])
        );
        // Each button that shows is big enough to tap.
        assert_eq!(
            browser.run(
                "return [...document.querySelectorAll('dialog[open] .actions > *')]
                    .filter((button) => button.checkVisibility())
                    .every((button) => button.getBoundingClientRect().height >= 44)"
            ),
            json!(true)
        );
        browser.take_picture(&format!(
            "project-list-{}",
            if dark { "dark" } else { "light" }
        ));
        // Choosing it again puts its buttons away.
        browser.run(&format!("{}.click()", name("Alarm")));
        assert_eq!(
            browser.run(rows),
            json!([["Alarm", "false", []], ["Doorbell", "false", []]])
        );
        // Open opens the chosen one.
        browser.run(&format!("{}.click()", name("Alarm")));
        browser.press("Open");
        browser.wait_for("return document.querySelector('#name').textContent === 'Alarm'");
        assert_eq!(
            browser.run("return location.hash.slice(1)"),
            json!(other.to_string())
        );
        // So does pressing a name twice quickly.
        browser.click("#projects");
        browser
            .wait_for("return document.querySelectorAll('dialog[open] li[data-id]').length === 2");
        browser.run(&format!(
            "{}.dispatchEvent(new MouseEvent('dblclick', {{ bubbles: true }}))",
            name("Doorbell")
        ));
        browser.wait_for("return document.querySelector('#name').textContent === 'Doorbell'");
    }
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_project_deleted_while_the_list_is_open_leaves_one_list() {
    let browser = Browser::logged_in();
    let id = browser.open_project("Doorbell", &started(&[light("light", "on")]));
    browser.click("#projects");
    browser.wait_for("return !!document.querySelector('dialog[open]')");
    // Deleted somewhere else, so the page hears of it before the list says anything.
    browser.store.delete(&id).unwrap();
    browser.wait_for_words("This project was deleted.");
    let lists = browser.run(
        "await new Promise((done) => setTimeout(done, 500));
         return document.querySelectorAll('dialog').length;",
    );
    assert_eq!(lists, 1);
    browser.press("New project");
    browser.type_in("#answer", "Alarm\u{e007}");
    browser.wait_for("return document.querySelector('#name').textContent === 'Alarm'");
    browser.wait_for("return document.querySelectorAll('dialog').length === 0");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_project_that_cant_be_opened_leaves_the_open_one_saving() {
    let browser = Browser::logged_in();
    let other = browser.store.create("Alarm", "{}").unwrap().id;
    let id = browser.open_project("Doorbell", &started(&[light("light", "on")]));
    // The Pi can't be reached for the other project, and for nothing else.
    browser.run(&format!(
        "const real = window.fetch;
         window.fetch = (address, ...rest) => String(address).includes({})
            ? Promise.reject(new Error('cut off')) : real(address, ...rest);",
        json!(format!("/{other}/open"))
    ));
    browser.click("#projects");
    browser.wait_for(
        "const rows = [...document.querySelectorAll('dialog[open] .item')];
         const row = rows.find((row) => row.querySelector('strong')?.textContent === 'Alarm');
         row?.click();
         return !!row;",
    );
    browser.press("Open");
    browser.wait_for_words("I can't reach the Pi.");
    // The page still shows the first project, so a change to it still goes to the Pi.
    assert_eq!(
        browser.run("return document.querySelector('#name').textContent"),
        "Doorbell"
    );
    browser.run("Blockly.getMainWorkspace().getBlockById('light').setFieldValue('off', 'STATE');");
    browser.until("the change is saved", || {
        browser.saved_text(&id).contains(r#""STATE":"off""#)
    });
    browser.wait_for("return document.querySelector('#saved').textContent === 'Saved'");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn blocks_this_pi_does_not_know_are_kept_exactly() {
    let browser = Browser::logged_in();
    let mystery = json!({
        "type": "mod:robot:wave", "id": "wave",
        "extraState": { "arms": 2 },
        "fields": { "SOCKET": "D18", "SPEED": 3, "WHO": { "id": "abc" } },
        "inputs": {
            "TIMES": { "block": {
                "type": "mod:robot:mood", "id": "mood", "fields": { "NAME": "happy" },
            } },
            "DO": { "block": light("inside", "on") },
        },
    });
    let mut unplugged = light("far", "on");
    unplugged["fields"]["SOCKET"] = "D99".into();
    let made = started(&[mystery, unplugged, light("last", "off")]);
    let id = browser.open_project("Robot", &made);
    browser.wait_for_words("This Pi doesn't know some of these blocks");
    browser.take_picture("missing");
    // Something else changes, and everything else stays as it was.
    browser.run("Blockly.getMainWorkspace().getBlockById('last').setFieldValue('on', 'STATE')");
    browser.until("it is saved", || browser.saved(&id) != made);
    let saved = browser.saved(&id);
    let first = &saved["blocks"]["blocks"][0]["next"]["block"];
    let was = &made["blocks"]["blocks"][0]["next"]["block"];
    for part in ["type", "id", "extraState", "fields"] {
        assert_eq!(first[part], was[part], "{part}");
    }
    assert_eq!(
        first["inputs"]["TIMES"]["block"]["fields"],
        json!({ "NAME": "happy" })
    );
    assert_eq!(first["inputs"]["DO"]["block"]["id"], "inside");
    assert_eq!(first["next"]["block"]["fields"]["SOCKET"], "D99");
    assert_eq!(
        first["next"]["block"]["next"]["block"]["fields"]["STATE"],
        "on"
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_damaged_project_can_be_seen_but_never_saved() {
    let browser = Browser::logged_in();
    let mut odd = light("odd", "on");
    odd["fields"]["COLOR"] = "red".into();
    let mut odd_number = wait("odd", 0.1);
    odd_number["inputs"]["SECONDS"]["shadow"]["fields"]["COLOR"] = "red".into();
    for (name, odd) in [("Damaged", odd), ("Damaged number", odd_number)] {
        let made = started(&[odd, light("last", "off")]);
        let id = browser.open_project(name, &made);
        browser.wait_for_words("Part of this project is damaged");
        browser.run("Blockly.getMainWorkspace().getBlockById('last').setFieldValue('on', 'STATE')");
        browser.run("await new Promise((done) => setTimeout(done, 2500))");
        assert_eq!(browser.saved(&id), made);
    }
}

/// Copying a block also copies the name of the number hidden under its value. When a value is
/// taken out of one copy, two numbers have that name, and Blockly gives one of them a new name.
#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn copied_numbers_with_the_same_name_are_not_damage() {
    let browser = Browser::logged_in();
    let mut covered = wait("second", 0.3);
    covered["inputs"]["SECONDS"] = number("twin", 0.3);
    covered["inputs"]["SECONDS"]["block"] = json!({
        "type": "zonk_math", "id": "sum", "fields": { "OP": "plus" },
        "inputs": { "A": number("twin", 1.0), "B": number("other", 2.0) },
    });
    let mut first = wait("first", 0.1);
    first["inputs"]["SECONDS"] = number("twin", 0.1);
    let made = started(&[first, covered, light("last", "off")]);
    let id = browser.open_project("Copies", &made);
    browser.wait_for("return !!Blockly.getMainWorkspace().getBlockById('last')");
    assert_eq!(
        browser.run("return document.body.innerText.includes('is damaged')"),
        false
    );
    browser.run("Blockly.getMainWorkspace().getBlockById('last').setFieldValue('on', 'STATE')");
    browser.until("it is saved", || browser.saved(&id) != made);
    let saved = browser.saved(&id);
    let first = &saved["blocks"]["blocks"][0]["next"]["block"];
    let second = &first["next"]["block"]["inputs"]["SECONDS"];
    assert_eq!(first["inputs"]["SECONDS"]["shadow"]["fields"]["NUM"], 0.1);
    assert_eq!(second["shadow"]["fields"]["NUM"], 0.3);
    let sum = &second["block"]["inputs"];
    assert_eq!(sum["A"]["shadow"]["fields"]["NUM"], 1.0);
    assert_eq!(sum["B"]["shadow"]["fields"]["NUM"], 2.0);
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_project_from_a_newer_zonk_can_only_be_looked_at() {
    let browser = Browser::logged_in();
    let project = browser
        .store
        .create("Future", &started(&[]).to_string())
        .unwrap();
    let mut changed = 0;
    let mut folders = vec![browser.folder.path().to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let text = fs::read_to_string(&path).unwrap_or_default();
            let Ok(mut file) = serde_json::from_str::<Json>(&text) else {
                continue;
            };
            if file["name"] == "Future" {
                file["format"] = 99.into();
                fs::write(path, file.to_string()).unwrap();
                changed += 1;
            }
        }
    }
    assert_eq!(changed, 1);
    browser.reopen(&project.id);
    browser.wait_for_words("made with a newer Zonk");
    assert_eq!(
        browser.run("return Blockly.getMainWorkspace().isReadOnly()"),
        true
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_very_long_stack_opens_and_saves() {
    let browser = Browser::logged_in();
    let mut blocks: Vec<Json> = (0..400).map(|at| wait(&format!("wait{at}"), 0.1)).collect();
    // Blockly measures the words in comments in another way.
    for block in blocks.iter_mut().step_by(10) {
        block["icons"] = json!({ "comment": { "text": "Why I did this", "pinned": false } });
    }
    let made = started(&blocks);
    let began = Instant::now();
    let id = browser.open_project("Long", &made);
    let took = began.elapsed();
    browser.wait_for_words("One stack is very long");
    println!("400 blocks opened in {took:?}");
    assert!(took.as_secs() < 15, "{took:?}");
    browser
        .run("Blockly.getMainWorkspace().getBlockById('wait399-seconds').setFieldValue(5, 'NUM')");
    browser.until("it is saved", || {
        browser.saved_text(&id).contains("\"NUM\":5")
    });
    let comments = browser.saved_text(&id).matches("Why I did this").count();
    assert_eq!(comments, 40);
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_second_page_can_look_or_take_over() {
    let browser = Browser::logged_in();
    let id = browser.open_project("Shared", &started(&[light("light", "on")]));
    let first = browser.another_page();
    browser.reopen(&id);
    browser.wait_for_words("open somewhere else");
    browser.take_picture("elsewhere");
    assert_eq!(
        browser.run("return Blockly.getMainWorkspace().isReadOnly()"),
        true
    );
    // The switch is the project's own, like its name, so a page that is only looking can't flip it.
    assert_eq!(browser.run(SWITCH_OFF_LIMITS), true);
    browser.press("Take over");
    browser.wait_for("return !Blockly.getMainWorkspace().isReadOnly()");
    browser.wait_for("return !document.querySelector('#start-with-pi').disabled");
    browser.click("#start-with-pi");
    browser.until("it starts with the Pi", || {
        browser.store.summary(&id).unwrap().start_with_pi
    });
    browser.run("Blockly.getMainWorkspace().getBlockById('light').setFieldValue('off', 'STATE')");
    browser.until("it is saved", || {
        browser.saved(&id).to_string().contains("off")
    });
    // The first page notices, and shows the new blocks.
    browser.use_page(&first);
    browser.wait_for_words("open somewhere else");
    browser.wait_for(
        "return Blockly.getMainWorkspace().getBlockById('light').getFieldValue('STATE') === 'off'",
    );
    browser.wait_for(SWITCH_OFF_LIMITS);
    browser.wait_for(
        "return document.querySelector('#start-with-pi').getAttribute('aria-checked') === 'true'",
    );
}

/// Keeps blocks in the browser as a page that closed before it could send them would.
fn leave_unsent(browser: &Browser, id: &ProjectId, workspace: &Json) {
    let revision = browser.store.get(id).unwrap().revision;
    let left = json!({ "revision": revision, "workspace": workspace }).to_string();
    browser.run(&format!(
        "localStorage.setItem({}, {});",
        json!(format!("zonk:unsent:{id}")),
        json!(left)
    ));
}

fn still_unsent(browser: &Browser, id: &ProjectId) -> bool {
    let key = json!(format!("zonk:unsent:{id}"));
    browser.run(&format!("return localStorage.getItem({key}) !== null")) == json!(true)
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn blocks_left_too_big_to_save_give_way_to_what_the_pi_has() {
    let browser = Browser::logged_in();
    let id = browser.open_project("Doorbell", &started(&[light("light", "on")]));
    browser.go("/status");
    let mut big = started(&[light("light", "off")]);
    big["room"] = json!("x".repeat(MOST_PROJECT_BYTES));
    leave_unsent(&browser, &id, &big);
    browser.reopen(&id);
    browser.wait_for_words("I couldn't save your last changes. This project is too big for me.");
    assert_eq!(
        browser
            .run("return Blockly.getMainWorkspace().getBlockById('light').getFieldValue('STATE')"),
        "on"
    );
    assert!(!still_unsent(&browser, &id));
    assert!(!browser.saved_text(&id).contains("xxxx"));
    // They are not sent again, so the next open says nothing about them.
    browser.reopen(&id);
    assert_eq!(
        browser.run("return document.querySelector('[data-key=\"not-saved\"]') === null"),
        true
    );
    assert_eq!(
        browser.run("return document.querySelector('#saved').textContent"),
        "Saved"
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn blocks_left_unsent_while_the_pi_is_out_of_reach_stop_the_open_and_are_kept() {
    let browser = Browser::logged_in();
    let id = browser.open_project("Doorbell", &started(&[light("light", "on")]));
    browser.go("/status");
    leave_unsent(&browser, &id, &started(&[light("light", "off")]));
    // The project opens, but the blocks left behind can't be sent.
    let before = browser.pages();
    browser.run(&format!(
        "const opened = window.open({}, '_blank');
         const real = opened.fetch.bind(opened);
         opened.fetch = (asked, options) => options?.method === 'PUT'
             ? Promise.reject(new TypeError('cut off'))
             : real(asked, options);",
        json!(format!("/#{id}"))
    ));
    browser.until("the page opens", || browser.pages().len() > before.len());
    let opened = browser
        .pages()
        .into_iter()
        .find(|page| !before.contains(page));
    browser.use_page(&opened.unwrap());
    browser.wait_for_words("I can't reach the Pi.");
    assert_eq!(
        browser.run("return document.querySelector('#run').disabled"),
        true
    );
    assert!(still_unsent(&browser, &id));
    assert!(browser.saved_text(&id).contains(r#""STATE":"on""#));
}

/// Whether "Run when the Pi turns on" can't be pressed.
const SWITCH_OFF_LIMITS: &str = "return document.querySelector('#start-with-pi').disabled";

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_page_older_than_its_pi_asks_to_be_refreshed() {
    let browser = Browser::logged_in();
    browser.open_project("Lights", &started(&[light("light", "on")]));
    let asks = "Zonk on the Pi has changed since this page opened. Refresh the page to keep going.";
    let says = format!("return document.body.innerText.includes({})", json!(asks));
    assert_eq!(browser.run(&says), false);
    // A newer Zonk says so in the first message of a connection, so the page connects again.
    browser.set_live_version(2);
    browser.go("/");
    browser.wait_for_words(asks);
    browser.take_picture("outdated");
    // Opening a project clears the other messages, and this one stays: it is still true.
    browser.open_project("Sounds", &started(&[light("other", "off")]));
    assert_eq!(browser.run(&says), true);
    // It doesn't say that the Pi can't be reached, and its button loads the page again.
    assert_eq!(
        browser.run("return document.body.innerText.includes(\"I can't reach the Pi\")"),
        false
    );
    browser.set_live_version(1);
    browser.press("Refresh");
    browser.wait_for(&format!("{says} === false"));
    browser.wait_for_words("Lights");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_project_is_duplicated_from_my_projects() {
    for dark in [false, true] {
        let browser = Browser::logged_in_with(dark);
        // What isn't on a block comes along too: a variable, a tune and a function.
        let mut blocks = started(&[light("light", "on")]);
        blocks["variables"] = json!([{ "id": "n", "name": "count", "type": "Number" }]);
        blocks["zonk_tunes"] = json!([{ "id": "t", "name": "Bell", "notes": [] }]);
        blocks["zonk_functions"] =
            json!([{ "id": "f", "name": "blink", "inputs": [], "gives": null }]);
        let id = browser.open_project("Lights", &blocks);
        let before = browser.saved_text(&id);
        browser.press("Lights");
        browser.press("Duplicate");
        // It offers the project's name with "copy" after it, ready to type over.
        assert_eq!(
            browser.run("return document.querySelector('#answer').value"),
            "Lights copy"
        );
        browser.take_picture(&format!(
            "duplicate-{}",
            if dark { "dark" } else { "light" }
        ));
        browser.type_in("#answer", "Lamps\u{e007}");
        let named = |name: &str| {
            format!(
                "[...document.querySelectorAll('dialog[open] .item')]
                    .find((item) => item.querySelector('strong')?.textContent === {})",
                json!(name)
            )
        };
        browser.wait_for(&format!("return Boolean({})", named("Lamps")));
        browser.take_picture(&format!(
            "my-projects-{}",
            if dark { "dark" } else { "light" }
        ));
        // Every button that shows in the list is big enough for a finger.
        assert_eq!(
            browser.run(
                "return [...document.querySelectorAll('dialog[open] .list button')]
                    .filter((button) => button.checkVisibility())
                    .every((button) => button.getBoundingClientRect().height >= 44
                        && button.getBoundingClientRect().width >= 44)"
            ),
            true
        );
        // The first project is still there and still open, just as it was.
        assert_eq!(
            browser.run(&format!("return Boolean({})", named("Lights"))),
            true
        );
        assert_eq!(browser.saved_text(&id), before);
        let copy = browser.store.list();
        let copy = copy.iter().find(|project| project.name == "Lamps").unwrap();
        assert_ne!(copy.id, id);
        // The copy opens with the same blocks and everything that came with them.
        browser.run(&format!("{}.click()", named("Lamps")));
        browser.press("Open");
        browser.wait_for("return document.querySelector('#name').textContent === 'Lamps'");
        let saved: Json = serde_json::from_str(&browser.saved_text(&copy.id)).unwrap();
        assert_eq!(saved["blocks"], blocks["blocks"]);
        assert_eq!(saved["variables"][0]["name"], "count");
        assert_eq!(saved["zonk_tunes"][0]["name"], "Bell");
        assert_eq!(saved["zonk_functions"][0]["name"], "blink");
        browser
            .wait_for("return document.querySelectorAll('#blocks .blocklyDraggable').length === 2");
    }
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_project_with_the_longest_name_is_duplicated_with_copy_on_the_end() {
    let browser = Browser::logged_in_with(false);
    let longest = "a".repeat(zonk_store::LONGEST_NAME);
    browser.open_project(&longest, &started(&[]));
    browser.press(&longest);
    browser.press("Duplicate");
    // The name is cut to leave room for " copy", so it is as long as a name can be.
    let end = " copy";
    let wanted = format!("{}{end}", "a".repeat(zonk_store::LONGEST_NAME - end.len()));
    assert_eq!(wanted.chars().count(), zonk_store::LONGEST_NAME);
    assert_eq!(
        browser.run("return document.querySelector('#answer').value"),
        json!(wanted)
    );
    browser.type_in("#answer", "\u{e007}");
    browser.until("the copy is saved", || {
        browser
            .store
            .list()
            .iter()
            .any(|project| project.name == wanted)
    });
}

/// The names under "Deleted projects" in the open list, from the top.
fn deleted_shown(browser: &Browser) -> Json {
    browser.run(
        "return [...document.querySelectorAll('dialog[open] details .item')]
             .map((item) => item.textContent);",
    )
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn deleted_projects_are_deleted_for_good_one_or_all_only_after_asking() {
    for dark in [false, true] {
        let look = if dark { "dark" } else { "light" };
        let browser = Browser::logged_in_with(dark);
        let ids = ["Alarm", "Bell", "Counter", "Kept"]
            .map(|name| browser.store.create(name, "{}").unwrap().id);
        for id in &ids[..3] {
            browser.store.delete(id).unwrap();
        }
        let deleted = || browser.store.deleted().unwrap().len();
        browser.click("#projects");
        browser.wait_for(
            "const summary = document.querySelector('dialog[open] summary');
             return !!summary?.checkVisibility() && summary.getBoundingClientRect().height > 0;",
        );
        browser.click("dialog[open] summary");
        assert_eq!(deleted_shown(&browser), json!(["Counter", "Bell", "Alarm"]));
        let tall = browser.run(
            "return [...document.querySelectorAll('dialog[open] details button')]
                 .every((button) => button.getBoundingClientRect().height >= 44);",
        );
        assert_eq!(tall, json!(true));
        browser.take_picture(&format!("deleted-projects-{look}"));
        // Zonk asks first, and Cancel is the choice that Enter takes.
        browser.press("Delete for good");
        browser.wait_for_words("Delete Alarm for good?");
        browser.wait_for_words("You can't undo this.");
        assert_eq!(
            browser.run("return document.activeElement.textContent;"),
            json!("Cancel")
        );
        browser.take_picture(&format!("delete-for-good-{look}"));
        browser.press("Cancel");
        assert_eq!(deleted(), 3);
        assert_eq!(deleted_shown(&browser), json!(["Counter", "Bell", "Alarm"]));
        // Saying yes removes that one and leaves the rest.
        browser.press("Delete for good");
        browser.wait_for_words("Delete Alarm for good?");
        browser.press("Delete for good");
        browser.until("one is gone for good", || deleted() == 2);
        browser.wait_for(
            "return document.querySelectorAll('dialog[open] details .item').length === 2;",
        );
        assert_eq!(deleted_shown(&browser), json!(["Counter", "Bell"]));
        // One that has gone already, from another page, says so.
        browser.store.remove_deleted(&ids[1]).unwrap();
        browser.press("Delete for good");
        browser.wait_for_words("Delete Bell for good?");
        browser.press("Delete for good");
        browser.wait_for_words("I can't find this project. It may have been deleted.");
        // Emptying asks too. No changes nothing, and yes leaves none and hides the part.
        browser.press("Empty deleted projects");
        browser.wait_for_words("Every deleted project will be gone from this Pi.");
        browser.press("Cancel");
        assert_eq!(deleted(), 1);
        browser.press("Empty deleted projects");
        browser.press("Empty them");
        browser.until("the trash is empty", || deleted() == 0);
        browser.wait_for("return document.querySelector('dialog[open] details').hidden;");
        // The project that was never deleted is still there.
        assert_eq!(browser.store.list().len(), 1);
        assert_eq!(
            browser.run("return document.querySelector('dialog[open] .item strong').textContent;"),
            json!("Kept")
        );
    }
}

/// Where the keyboard focus is: the name on its row in the open list, or `null` outside a row;
/// the button, as its words or `item` for the row's own button; and whether it is in the list.
fn focused(browser: &Browser) -> Json {
    browser.run(
        "const focused = document.activeElement ?? document.body;
         const row = focused.closest('dialog[open] li');
         const name = row ? (row.querySelector('strong') ?? row.querySelector('.item')).textContent : null;
         const button = focused.classList.contains('item') ? 'item' : focused.textContent.trim();
         return [name, button, !!document.querySelector('dialog[open]')?.contains(focused)];",
    )
}

/// The names in the open list of projects, from the top.
fn projects_shown(browser: &Browser) -> Vec<String> {
    let names = browser.run(
        "return [...document.querySelectorAll('dialog[open] li[data-id] strong')]
             .map((name) => name.textContent);",
    );
    serde_json::from_value(names).unwrap()
}

/// Presses a button in the row with this name the way a keyboard does: the button has the focus
/// first. `item` is the row's own button.
fn press_in_row(browser: &Browser, row: &str, words: &str) {
    let found = browser.run(&format!(
        "const row = [...document.querySelectorAll('dialog[open] li')]
             .find((li) => (li.querySelector('strong') ?? li.querySelector('.item'))?.textContent === {});
         const found = [...(row?.querySelectorAll('button') ?? [])]
             .find((button) => {} === 'item' ? button.classList.contains('item') : button.textContent === {});
         found?.focus();
         found?.click();
         return !!found;",
        json!(row),
        json!(words),
        json!(words)
    ));
    assert_eq!(found, true, "{words} in {row}");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn after_a_change_in_my_projects_the_focus_stays_on_its_row() {
    let browser = Browser::logged_in();
    for name in ["Alarm", "Bell", "Counter"] {
        browser.store.create(name, "{}").unwrap();
    }
    browser.press("Pick a project");
    browser.wait_for("return document.querySelectorAll('dialog[open] li[data-id]').length === 3");
    // A rename keeps the focus on the button that was pressed, on the renamed row.
    press_in_row(&browser, "Bell", "item");
    press_in_row(&browser, "Bell", "Rename");
    browser.type_in("#answer", "Buzzer\u{e007}");
    browser.wait_for("return document.querySelectorAll('dialog').length === 1");
    browser.wait_for("return [...document.querySelectorAll('dialog[open] li[data-id] strong')].some((name) => name.textContent === 'Buzzer')");
    assert_eq!(focused(&browser), json!(["Buzzer", "Rename", true]));
    // So does making a copy.
    press_in_row(&browser, "Buzzer", "Duplicate");
    browser.type_in("#answer", "\u{e007}");
    browser.wait_for("return document.querySelectorAll('dialog[open] li[data-id]').length === 4");
    assert_eq!(focused(&browser), json!(["Buzzer", "Duplicate", true]));
    // Deleting one moves the focus to the row that took its place.
    let shown = projects_shown(&browser);
    let place = shown.iter().position(|name| name == "Buzzer").unwrap();
    press_in_row(&browser, "Buzzer", "Delete");
    browser.press("Delete it");
    browser.wait_for("return document.querySelectorAll('dialog[open] li[data-id]').length === 3");
    let left = projects_shown(&browser);
    assert!(!left.contains(&"Buzzer".to_owned()));
    let next = &left[place.min(left.len() - 1)];
    assert_eq!(focused(&browser), json!([next, "item", true]));
    // Deleting the last row moves the focus up to the row above it.
    let last = left.last().unwrap().clone();
    press_in_row(&browser, &last, "item");
    press_in_row(&browser, &last, "Delete");
    browser.press("Delete it");
    browser.wait_for("return document.querySelectorAll('dialog[open] li[data-id]').length === 2");
    let left = projects_shown(&browser);
    assert_eq!(focused(&browser), json!([left[1], "item", true]));
    // Deleting the only one left moves it to New project.
    for count in [1, 0] {
        let first = projects_shown(&browser)[0].clone();
        press_in_row(&browser, &first, "item");
        press_in_row(&browser, &first, "Delete");
        browser.press("Delete it");
        browser.wait_for(&format!(
            "return document.querySelectorAll('dialog[open] li[data-id]').length === {count}"
        ));
    }
    browser.wait_for_words("No projects yet.");
    assert_eq!(focused(&browser), json!([null, "New project", true]));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn after_a_deleted_project_comes_back_or_goes_for_good_the_focus_stays_in_the_list() {
    let browser = Browser::logged_in();
    let ids = ["Alarm", "Bell", "Counter", "Kept"]
        .map(|name| browser.store.create(name, "{}").unwrap().id);
    for id in &ids[..3] {
        browser.store.delete(id).unwrap();
    }
    browser.press("Pick a project");
    browser.wait_for(
        "const summary = document.querySelector('dialog[open] summary');
         return !!summary?.checkVisibility() && summary.getBoundingClientRect().height > 0;",
    );
    browser.click("dialog[open] summary");
    assert_eq!(deleted_shown(&browser), json!(["Counter", "Bell", "Alarm"]));
    // The one that took its place gets the focus, on the same button.
    press_in_row(&browser, "Bell", "Get it back");
    browser.wait_for("return document.querySelectorAll('dialog[open] details .item').length === 2");
    assert_eq!(deleted_shown(&browser), json!(["Counter", "Alarm"]));
    assert_eq!(focused(&browser), json!(["Alarm", "Get it back", true]));
    press_in_row(&browser, "Counter", "Delete for good");
    browser.wait_for_words("Delete Counter for good?");
    browser.press("Delete for good");
    browser.wait_for("return document.querySelectorAll('dialog').length === 1");
    browser.wait_for("return document.querySelectorAll('dialog[open] details .item').length === 1");
    assert_eq!(focused(&browser), json!(["Alarm", "Delete for good", true]));
    // When none are left, the part is hidden and the focus stays in the dialog, not the page
    // behind it.
    press_in_row(&browser, "Alarm", "Get it back");
    browser.wait_for("return document.querySelector('dialog[open] details').hidden;");
    assert_eq!(focused(&browser), json!([null, "New project", true]));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn emptying_the_deleted_projects_leaves_the_focus_on_new_project() {
    let browser = Browser::logged_in();
    for name in ["Alarm", "Bell", "Kept"] {
        let id = browser.store.create(name, "{}").unwrap().id;
        if name != "Kept" {
            browser.store.delete(&id).unwrap();
        }
    }
    browser.press("Pick a project");
    browser.wait_for(
        "const summary = document.querySelector('dialog[open] summary');
         return !!summary?.checkVisibility() && summary.getBoundingClientRect().height > 0;",
    );
    browser.click("dialog[open] summary");
    assert_eq!(deleted_shown(&browser), json!(["Bell", "Alarm"]));
    // The keyboard gives the button the focus before it is pressed, and it hides itself with the
    // rest of the part once the deleted projects are gone.
    browser.run(
        "const empty = [...document.querySelectorAll('dialog[open] details button')]
             .find((button) => button.textContent === 'Empty deleted projects');
         empty.focus();
         empty.click();",
    );
    browser.wait_for_words("Every deleted project will be gone from this Pi.");
    browser.press("Empty them");
    browser.wait_for("return document.querySelectorAll('dialog').length === 1");
    browser.wait_for("return document.querySelector('dialog[open] details').hidden;");
    assert_eq!(focused(&browser), json!([null, "New project", true]));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_project_is_saved_to_a_file_from_the_list() {
    let browser = Browser::logged_in();
    let workspace = started(&[light("light", "on")]);
    let id = browser.open_project("Door: bell", &workspace);
    browser.click("#projects");
    let link = "[...document.querySelectorAll('dialog[open] a.z-btn')]
                    .find((link) => link.textContent === 'Save to a file')";
    browser.wait_for(&format!("return !!{link};"));
    // It is a link the browser downloads, named after the project, and big enough to tap.
    let about = browser.run(&format!(
        "const link = {link};
         return [link.getAttribute('href'), link.download, link.getBoundingClientRect().height >= 44];"
    ));
    assert_eq!(
        about,
        json!([format!("/api/projects/{id}/file"), "Door: bell.json", true])
    );
    browser.take_picture("save-to-a-file");
    // What it gives is the project's name and its blocks.
    browser.run(&format!(
        "fetch({link}.href).then((reply) => reply.json()).then((file) => {{ window.zonkFile = file; }});"
    ));
    let file = browser.wait_for("return window.zonkFile ?? null;");
    assert_eq!(file["name"], "Door: bell");
    assert_eq!(file["workspace"], browser.saved(&id));
    // Saving it changes nothing: the project is still open and still listed once.
    assert_eq!(browser.store.list().len(), 1);
}

/// Holds back the Pi's answers to requests whose address ends with `ending`, until
/// `let_answers_go`. The Pi has the request at once; only the page waits.
fn hold_answers(browser: &Browser, ending: &str) {
    browser.run(&format!(
        "const real = window.fetch;
         window.held = [];
         window.fetch = (address, ...rest) => {{
             const answer = real(address, ...rest);
             if (!String(address).endsWith({})) return answer;
             return answer.then((reply) => new Promise((done) => window.held.push(() => done(reply))));
         }};",
        json!(ending)
    ));
}

/// Lets the answers held back so far go on to the page.
fn let_answers_go(browser: &Browser) {
    browser.run("window.held.splice(0).forEach((go) => go());");
}

/// Picks a project in My projects and presses Open.
fn pick(browser: &Browser, name: &str) {
    browser.click("#projects");
    browser.wait_for(&format!(
        "const rows = [...document.querySelectorAll('dialog[open] .item')];
         const row = rows.find((row) => row.querySelector('strong')?.textContent === {});
         row?.click();
         return !!row;",
        json!(name)
    ));
    browser.press("Open");
}

/// The open project's name, and whether the block with this ID is on the page.
fn shown(browser: &Browser, block: &str) -> Json {
    browser.run(&format!(
        "return [document.querySelector('#name').textContent,
                 !!Blockly.getMainWorkspace().getBlockById({})];",
        json!(block)
    ))
}

/// A moment for the page to do anything it was going to do.
const A_MOMENT: &str = "await new Promise((done) => setTimeout(done, 500));";

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_project_picked_last_opens_when_the_pi_is_slow_to_open_the_first() {
    let browser = Browser::logged_in();
    let alarm = browser
        .store
        .create("Alarm", &started(&[light("alarm", "on")]).to_string());
    let alarm = alarm.unwrap().id;
    let clock = browser
        .store
        .create("Clock", &started(&[light("clock", "off")]).to_string());
    let clock = clock.unwrap().id;
    browser.open_project("Doorbell", &started(&[light("light", "on")]));
    hold_answers(&browser, &format!("/{alarm}/open"));
    pick(&browser, "Alarm");
    browser.wait_for("return window.held.length === 1");
    pick(&browser, "Clock");
    browser.run(A_MOMENT);
    // The page still shows the project before until the Pi has answered for Alarm.
    assert_eq!(shown(&browser, "light"), json!(["Doorbell", true]));
    let_answers_go(&browser);
    browser.wait_for("return document.querySelector('#name').textContent === 'Clock'");
    browser.run(A_MOMENT);
    assert_eq!(shown(&browser, "clock"), json!(["Clock", true]));
    assert_eq!(shown(&browser, "alarm")[1], false);
    assert_eq!(
        browser.run("return location.hash.slice(1)"),
        json!(clock.to_string())
    );
    browser.until("only Clock is open", || {
        browser.editor_of(&alarm) == "nobody" && browser.editor_of(&clock) == "someone_else"
    });
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_project_picked_while_zonk_is_starting_opens_once_it_has_started() {
    let browser = Browser::logged_in();
    browser
        .store
        .create("Alarm", &started(&[light("alarm", "off")]).to_string())
        .unwrap();
    let doorbell = started(&[light("light", "on"), wait("wait", 600.0)]);
    browser.open_project("Doorbell", &doorbell);
    hold_answers(&browser, "/run");
    // Pressed twice quickly, it still starts one run.
    browser.click("#run");
    browser.click("#run");
    browser.wait_for("return window.held.length === 1");
    pick(&browser, "Alarm");
    browser.run(A_MOMENT);
    assert_eq!(shown(&browser, "light"), json!(["Doorbell", true]));
    let_answers_go(&browser);
    browser.wait_for("return document.querySelector('#name').textContent === 'Alarm'");
    assert_eq!(shown(&browser, "alarm"), json!(["Alarm", true]));
    browser.run(A_MOMENT);
    assert_eq!(browser.board.told(), ["D16 on"], "one run started");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_project_a_lesson_made_while_another_opens_ends_up_open() {
    let browser = Browser::logged_in();
    let alarm = browser
        .store
        .create("Alarm", &started(&[light("alarm", "on")]).to_string());
    let alarm = alarm.unwrap().id;
    let made = browser
        .store
        .create("Lesson", &started(&[light("made", "off")]).to_string());
    let made = made.unwrap().id;
    let doorbell = browser.open_project("Doorbell", &started(&[light("light", "on")]));
    hold_answers(&browser, &format!("/{alarm}/open"));
    pick(&browser, "Alarm");
    browser.wait_for("return window.held.length === 1");
    // The lessons in a tab of their own made a project, and ask this page to open it. The page
    // hears it before this listener does, because its listener was there first.
    browser.run(&format!(
        "const ear = new BroadcastChannel('zonk-lessons');
         const heard = new Promise((done) => ear.addEventListener('message', done, {{ once: true }}));
         new BroadcastChannel('zonk-lessons').postMessage({{ open: {} }});
         await heard;
         ear.close();
         {A_MOMENT}",
        json!(made.to_string())
    ));
    let_answers_go(&browser);
    browser.wait_for("return document.querySelector('#name').textContent === 'Lesson'");
    browser.run(A_MOMENT);
    assert_eq!(shown(&browser, "made"), json!(["Lesson", true]));
    browser.until("only the lesson's project is open", || {
        browser.editor_of(&made) == "someone_else"
            && browser.editor_of(&alarm) == "nobody"
            && browser.editor_of(&doorbell) == "nobody"
    });
}
