//! Lists and the "for" loop: the list block that grows, the blocks that read and change a list,
//! "numbers from", and "for".

use serde_json::{Value as Json, json};

use crate::{
    browser::Browser,
    debugging::{panel_says, paused_on, right_click},
    started,
    types::drop_into,
};

pub(crate) fn number(value: f64) -> Json {
    json!({ "shadow": { "type": "zonk_number", "fields": { "NUM": value } } })
}

pub(crate) fn text(words: &str) -> Json {
    json!({ "shadow": { "type": "zonk_text", "fields": { "TEXT": words } } })
}

pub(crate) fn block(inside: &Json) -> Json {
    json!({ "block": inside })
}

pub(crate) fn variable(var: &str) -> Json {
    json!({ "type": "variables_get", "fields": { "VAR": { "id": var } } })
}

pub(crate) fn print(id: &str, inside: &Json) -> Json {
    json!({ "type": "zonk_print", "id": id, "inputs": { "TEXT": block(inside) } })
}

pub(crate) fn set(var: &str, inside: &Json) -> Json {
    json!({ "type": "variables_set", "fields": { "VAR": { "id": var } }, "inputs": { "VALUE": block(inside) } })
}

/// A list block of this item type, with these typing boxes.
pub(crate) fn list(id: &str, kind: &str, items: &[Json]) -> Json {
    let inputs: serde_json::Map<String, Json> = items
        .iter()
        .enumerate()
        .map(|(place, item)| (format!("ITEM{place}"), item.clone()))
        .collect();
    json!({
        "type": "zonk_list", "id": id, "fields": { "TYPE": kind },
        "extraState": { "items": items.len() }, "inputs": inputs,
    })
}

/// A block that changes the list variable `var`, with these spaces filled.
pub(crate) fn change(kind: &str, id: &str, var: &str, inputs: &Json) -> Json {
    json!({ "type": kind, "id": id, "fields": { "VAR": { "id": var } }, "inputs": inputs })
}

/// A block that reads the list variable `var`, in its `LIST` space, with these other spaces.
pub(crate) fn read(kind: &str, var: &str, mut inputs: Json) -> Json {
    inputs["LIST"] = block(&variable(var));
    json!({ "type": kind, "inputs": inputs })
}

pub(crate) fn numbers(id: &str, from: f64, to: f64, by: Option<f64>) -> Json {
    let mut made = json!({
        "type": "zonk_numbers", "id": id,
        "inputs": { "FROM": number(from), "TO": number(to) },
    });
    if let Some(by) = by {
        made["extraState"] = json!({ "by": true });
        made["inputs"]["BY"] = number(by);
    }
    made
}

pub(crate) fn for_each(id: &str, var: &str, list: &Json, inside: &Json) -> Json {
    json!({
        "type": "zonk_for", "id": id,
        "inputs": { "VAR": block(&variable(var)), "LIST": block(list), "DO": block(inside) },
    })
}

/// Gives an id to each block and typing box that has none, as Blockly does, so a project opens
/// as it was saved and the Pi can read it.
fn name_all(block: &mut Json, next: &mut usize) {
    if block.get("type").is_some() && block.get("id").is_none() {
        block["id"] = json!(format!("made{next}"));
        *next += 1;
    }
    if let Some(inputs) = block.get_mut("inputs").and_then(Json::as_object_mut) {
        for (_, input) in inputs {
            for part in ["block", "shadow"] {
                if let Some(inside) = input.get_mut(part) {
                    name_all(inside, next);
                }
            }
        }
    }
    if let Some(below) = block.get_mut("next").and_then(|next| next.get_mut("block")) {
        name_all(below, next);
    }
}

/// The variables these tests use: two lists, a number, a string and a boolean.
pub(crate) fn with_variables(mut project: Json) -> Json {
    let mut next = 0;
    for top in project["blocks"]["blocks"].as_array_mut().unwrap() {
        name_all(top, &mut next);
    }
    project["variables"] = json!([
        { "name": "nums", "id": "ln", "type": "ListOfNumber" },
        { "name": "strs", "id": "ls", "type": "ListOfString" },
        { "name": "i", "id": "n", "type": "Number" },
        { "name": "word", "id": "s", "type": "String" },
        { "name": "flag", "id": "b", "type": "Boolean" },
    ]);
    project
}

/// Every block that reads or changes a list, in one stack that prints as it goes.
fn every_list_block() -> Json {
    let nums = "ln";
    with_variables(started(&[
        set(
            nums,
            &list("made", "Number", &[number(3.0), number(1.0), number(4.0)]),
        ),
        change(
            "zonk_list_add",
            "add",
            nums,
            &json!({ "ITEM": number(5.0) }),
        ),
        change(
            "zonk_list_replace",
            "replace",
            nums,
            &json!({ "INDEX": number(0.0), "ITEM": number(9.0) }),
        ),
        change(
            "zonk_list_delete",
            "delete",
            nums,
            &json!({ "INDEX": number(1.0) }),
        ),
        print("p1", &variable(nums)),
        print(
            "p2",
            &read("zonk_list_item", nums, json!({ "INDEX": number(2.0) })),
        ),
        print("p3", &read("zonk_list_length", nums, json!({}))),
        print(
            "p4",
            &read("zonk_list_contains", nums, json!({ "ITEM": number(4.0) })),
        ),
        print("p5", &read("zonk_list_is_empty", nums, json!({}))),
        change("zonk_list_clear", "clear", nums, &json!({})),
        print("p6", &read("zonk_list_is_empty", nums, json!({}))),
        print("p7", &list("none", "String", &[])),
    ]))
}

/// What the console shows, a line at a time.
fn console(browser: &Browser) -> Json {
    browser.run(
        "return [...document.querySelectorAll('#console-panel .console li')].map((line) => line.textContent);",
    )
}

fn runs_and_prints(browser: &Browser, lines: &[&str]) {
    browser.click("#run");
    browser.until("the console has every line", || {
        console(browser).as_array().unwrap().len() >= lines.len()
    });
    assert_eq!(console(browser), json!(lines));
}

fn is_damaged(browser: &Browser) -> Json {
    browser.run("return document.body.innerText.includes('Part of this project is damaged');")
}

/// What the open drawer holds, from the top: each block's type, or the words of a label or button.
fn drawer(browser: &Browser) -> Json {
    browser.run(
        "const flyout = Blockly.getMainWorkspace().getFlyout();
         return flyout.getContents().map((item) => {
            const element = item.getElement();
            if (element.type) return element.type;
            return element.getButtonText?.() ?? element.text ?? null;
         }).filter(Boolean);",
    )
}

/// Clicks a button on a block, where it is on the screen.
fn press(browser: &Browser, block: &str, button: &str) {
    let spot = browser.run(&format!(
        "await Blockly.renderManagement.finishQueuedRenders();
         const field = Blockly.getMainWorkspace().getBlockById({}).getField({});
         const box = field.getSvgRoot().getBoundingClientRect();
         return [Math.round(box.left + box.width / 2), Math.round(box.top + box.height / 2)];",
        json!(block),
        json!(button)
    ));
    browser.click_at((spot[0].as_i64().unwrap(), spot[1].as_i64().unwrap()));
}

/// A block's words as a screen reader says them, without the names of its buttons.
const WORDS: &str = "const words = (block) => ['Take off the last item', 'Add an item', 'Add by, to count in steps', 'Take off by']
    .reduce((said, button) => said.replaceAll(button, ''), block.toString()).replace(/\\s+/g, ' ').trim();";

/// The words of the block this script finds.
fn words(browser: &Browser, find: &str) -> Json {
    browser.run(&format!("{WORDS}\n return words({find});"))
}

/// Finds the "for" block in the open drawer.
const FOR_IN_DRAWER: &str = "Blockly.getMainWorkspace().getFlyout().getWorkspace().getTopBlocks(true).find((block) => block.type === 'zonk_for')";

/// A block's words, its spaces, and which of "−", "+" and "+ by" can be seen.
fn shape(browser: &Browser, block: &str) -> Json {
    browser.run(&format!(
        "{WORDS}
         const block = Blockly.getMainWorkspace().getBlockById({});
         const spaces = block.inputList.filter((input) => input.connection).map((input) => input.name);
         const seen = ['ZONK_TAKE_OFF', 'ZONK_ADD', 'ZONK_ADD_END', 'ZONK_TAKE_OFF_END']
            .filter((name) => block.getField(name)?.isVisible());
         return [words(block), spaces, seen];",
        json!(block)
    ))
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_lists_drawer_offers_its_blocks_in_order() {
    let builders = ["zonk_list"];
    for dark in [false, true] {
        let look = if dark { "dark" } else { "light" };
        let browser = Browser::logged_in_with(dark);
        // With no list variable, the blocks that change one wait for it.
        browser.open_project("No lists", &started(&[]));
        browser.open_drawer("Lists");
        let mut without = builders.to_vec();
        without.extend([
            "To change a list, make a list variable first.",
            "New variable",
            "zonk_list_item",
            "zonk_list_length",
            "zonk_list_is_empty",
            "zonk_list_contains",
            "zonk_numbers",
            "More with lists",
            "zonk_list_join",
            "zonk_list_position",
            "zonk_list_last",
            "zonk_list_random",
            "Strings and lists",
            "zonk_split",
            "zonk_list_to_string",
            "zonk_letters",
            "Number lists and order",
            "zonk_list_sum",
            "zonk_list_average",
            "zonk_list_smallest",
            "zonk_list_largest",
            "zonk_list_sort",
            "zonk_list_reverse",
        ]);
        assert_eq!(drawer(&browser), json!(without));
        browser.take_picture(&format!("lists-drawer-empty-{look}"));
        browser.open_project("Lists", &with_variables(started(&[])));
        browser.open_drawer("Lists");
        let mut with = builders.to_vec();
        with.extend([
            "zonk_list_add",
            "zonk_list_item",
            "zonk_list_replace",
            "zonk_list_delete",
            "zonk_list_clear",
            "zonk_list_length",
            "zonk_list_is_empty",
            "zonk_list_contains",
            "zonk_numbers",
            "More with lists",
            "zonk_list_join",
            "zonk_list_remove",
            "zonk_list_insert",
            "zonk_list_position",
            "zonk_list_last",
            "zonk_list_random",
            "Strings and lists",
            "zonk_split",
            "zonk_list_to_string",
            "zonk_letters",
            "Number lists and order",
            "zonk_list_sum",
            "zonk_list_average",
            "zonk_list_smallest",
            "zonk_list_largest",
            "zonk_list_sort",
            "zonk_list_reverse",
        ]);
        assert_eq!(drawer(&browser), json!(with));
        let found = browser.run(&format!(
            "{WORDS}
             const flyout = Blockly.getMainWorkspace().getFlyout().getWorkspace();
             const blocks = flyout.getTopBlocks(true);
             const constants = flyout.getRenderer().getConstants();
             const list = (connection) => constants.shapeFor(connection).type === constants.SHAPES.LIST;
             return {{
                words: blocks.map(words),
                style: blocks.every((block) => block.getStyleName() === 'lists_blocks'),
                builders: blocks.slice(0, 1).map((block) => [block.outputConnection.getCheck(), list(block.outputConnection)]),
                add: blocks[1].getInput('ITEM').connection.getCheck(),
                tips: blocks.filter((block) => block.getInput('INDEX')).map((block) => Blockly.Tooltip.getTooltipOfObject(block).includes('count from 0')),
             }};"
        ));
        assert_eq!(
            found,
            json!({
                "words": [
                    "list of numbers 0",
                    "add 0 to nums",
                    "item 0 of nums",
                    "replace item 0 of nums with 0",
                    "delete item 0 of nums",
                    "delete all of nums",
                    "length of nums",
                    "nums is empty?",
                    "nums contains 0 ?",
                    "numbers from 0 to 9",
                    "? + ?",
                    "remove 0 from nums",
                    "insert 0 at 0 of nums",
                    "position of 0 in nums",
                    "last item of nums",
                    "random item of nums",
                    "split red,green,blue by ,",
                    "join nums with ,",
                    "letters of hello",
                    "sum of nums",
                    "average of nums",
                    "smallest of nums",
                    "largest of nums",
                    "sort nums up",
                    "reverse nums",
                ],
                "style": true,
                "builders": [[["ListOfNumber"], true]],
                "add": ["Number"],
                "tips": [true, true, true, true],
            })
        );
        browser.take_picture(&format!("lists-drawer-{look}"));
    }
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_list_block_grows_and_shrinks_and_undo_takes_a_plus_back() {
    for dark in [false, true] {
        let browser = Browser::logged_in_with(dark);
        let mut made = list("made", "String", &[text("red")]);
        made["x"] = json!(200);
        made["y"] = json!(80);
        let id = browser.open_project(
            "Grow",
            &json!({ "blocks": { "languageVersion": 0, "blocks": [made] } }),
        );
        assert_eq!(
            shape(&browser, "made"),
            json!([
                "list of strings red",
                ["ITEM0"],
                ["ZONK_TAKE_OFF", "ZONK_ADD"]
            ])
        );
        press(&browser, "made", "ZONK_ADD");
        press(&browser, "made", "ZONK_ADD");
        // A new space takes strings, and has a box to type one in.
        assert_eq!(
            shape(&browser, "made")[1],
            json!(["ITEM0", "ITEM1", "ITEM2"])
        );
        assert_eq!(
            browser.run(
                "const space = Blockly.getMainWorkspace().getBlockById('made').getInput('ITEM2').connection;
                 return [space.getCheck(), space.targetBlock()?.type, space.targetBlock()?.isShadow()];"
            ),
            json!([["String"], "zonk_text", true])
        );
        browser.until("three items are saved", || {
            browser.saved(&id)["blocks"]["blocks"][0]["extraState"]["items"] == 3
        });
        browser.take_picture(if dark {
            "list-grown-dark"
        } else {
            "list-grown"
        });
        browser.undo(false);
        assert_eq!(shape(&browser, "made")[1], json!(["ITEM0", "ITEM1"]));
        browser.undo(true);
        assert_eq!(
            shape(&browser, "made")[1],
            json!(["ITEM0", "ITEM1", "ITEM2"])
        );
        for _ in 0..3 {
            press(&browser, "made", "ZONK_TAKE_OFF");
        }
        // With no spaces it is the empty list, and says so. Only "+" is left.
        assert_eq!(
            shape(&browser, "made"),
            json!(["empty list of strings", [], ["ZONK_ADD"]])
        );
        browser.until("the empty list is saved", || {
            browser.saved(&id)["blocks"]["blocks"][0]["extraState"]["items"] == 0
        });
        browser.take_picture(if dark {
            "list-empty-dark"
        } else {
            "list-empty"
        });
    }
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_menu_on_a_list_block_picks_what_it_holds() {
    let browser = Browser::logged_in();
    // A list of numbers in "set nums to", with a typed number and a number variable in it.
    let mut made = list("made", "Number", &[number(7.0)]);
    made["extraState"] = json!({ "items": 2 });
    made["inputs"]["ITEM1"] = block(&json!({
        "type": "variables_get", "id": "count", "fields": { "VAR": { "id": "n" } } }));
    let mut keep = set("ln", &made);
    keep["id"] = json!("keep");
    let id = browser.open_project("Menu", &with_variables(started(&[keep])));
    assert_eq!(is_damaged(&browser), json!(false));
    let now = "await new Promise((done) => setTimeout(done, 50));
         const ws = Blockly.getMainWorkspace();
         const made = ws.getBlockById('made');
         const space = (name) => made.getInput(name).connection;
         const inside = (name) => space(name).targetBlock();
         return {
            menu: made.getField('TYPE').getOptions(false).map(([words]) => words),
            holds: made.getFieldValue('TYPE'),
            gives: made.outputConnection.getCheck(),
            spaces: ['ITEM0', 'ITEM1'].map((name) => [space(name).getCheck(), inside(name)?.type ?? null, inside(name)?.isShadow() ?? null]),
            parent: made.getParent()?.id ?? null,
            count: ws.getBlockById('count').getParent()?.id ?? null,
         };";
    assert_eq!(
        browser.run(now),
        json!({
            "menu": ["numbers", "strings", "booleans"],
            "holds": "Number",
            "gives": ["ListOfNumber"],
            "spaces": [[["Number"], "zonk_number", true], [["Number"], "variables_get", false]],
            "parent": "keep",
            "count": "made",
        })
    );
    assert_eq!(
        words(&browser, "Blockly.getMainWorkspace().getBlockById('made')"),
        "list of numbers 7 i"
    );
    // Picking strings on the block itself: each space takes strings, the typed number gives
    // way to a box for a string, and the number variable is moved out with the reason.
    press(&browser, "made", "TYPE");
    browser.press("strings");
    // The list no longer fits "set nums to", so it is moved out too. One message says both.
    browser.wait_for_words(
        "This is now a list of strings, so I moved it out of a space that needs a list of numbers. \
         I also moved out what was in it that isn't a string.",
    );
    browser.take_picture("list-menu");
    let strings = json!({
        "menu": ["numbers", "strings", "booleans"],
        "holds": "String",
        "gives": ["ListOfString"],
        "spaces": [[["String"], "zonk_text", true], [["String"], "zonk_text", true]],
        "parent": null,
        "count": null,
    });
    assert_eq!(browser.run(now), strings);
    browser.until("the list of strings is saved", || {
        let saved = browser.saved(&id).to_string();
        saved.contains(r#""TYPE":"String""#)
    });
    // One undo takes all of it back.
    browser.undo(false);
    assert_eq!(browser.run(now)["holds"], "Number");
    assert_eq!(browser.run(now)["count"], "made");
    assert_eq!(browser.run(now)["parent"], "keep");
    assert_eq!(
        words(&browser, "Blockly.getMainWorkspace().getBlockById('made')"),
        "list of numbers 7 i"
    );
    browser.undo(true);
    assert_eq!(browser.run(now), strings);
    // A list on its own only has the block inside it to move.
    browser.run(
        "const ws = Blockly.getMainWorkspace();
         ws.getBlockById('made').getInput('ITEM1').connection.connect(
            ws.getBlockById(ws.getAllBlocks(false).find((block) => block.type === 'zonk_text' && !block.isShadow())?.id ?? 'none')?.outputConnection ?? ws.newBlock('zonk_text').outputConnection);",
    );
    press(&browser, "made", "TYPE");
    browser.press("booleans");
    browser
        .wait_for_words("That space now needs a boolean, so I moved the string block out of it.");
    assert_eq!(
        words(&browser, "Blockly.getMainWorkspace().getBlockById('made')"),
        "list of booleans true true"
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn numbers_from_grows_a_by_and_takes_it_off() {
    let browser = Browser::logged_in();
    let mut count = numbers("count", 0.0, 9.0, None);
    count["x"] = json!(200);
    count["y"] = json!(80);
    let id = browser.open_project(
        "Count",
        &json!({ "blocks": { "languageVersion": 0, "blocks": [count] } }),
    );
    assert_eq!(
        shape(&browser, "count"),
        json!(["numbers from 0 to 9", ["FROM", "TO"], ["ZONK_ADD_END"]])
    );
    press(&browser, "count", "ZONK_ADD_END");
    assert_eq!(
        shape(&browser, "count"),
        json!([
            "numbers from 0 to 9 by 1",
            ["FROM", "TO", "BY"],
            ["ZONK_TAKE_OFF_END"]
        ])
    );
    browser.until("by is saved", || {
        let saved = browser.saved(&id)["blocks"]["blocks"][0].clone();
        saved["extraState"]["by"] == true && saved["inputs"]["BY"]["shadow"]["fields"]["NUM"] == 1
    });
    browser.take_picture("numbers-by");
    browser.undo(false);
    assert_eq!(shape(&browser, "count")[1], json!(["FROM", "TO"]));
    browser.undo(true);
    press(&browser, "count", "ZONK_TAKE_OFF_END");
    assert_eq!(
        shape(&browser, "count"),
        json!(["numbers from 0 to 9", ["FROM", "TO"], ["ZONK_ADD_END"]])
    );
    browser.until("by is taken off the saved block", || {
        browser.saved(&id)["blocks"]["blocks"][0]["extraState"]["by"] == false
    });
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn every_list_block_runs_and_opens_again_as_it_was() {
    let browser = Browser::logged_in();
    let id = browser.open_project("Every list block", &every_list_block());
    assert_eq!(is_damaged(&browser), json!(false));
    // Each item's space has the type of the list's items, and "item of" gives it.
    let types = browser.run(
        "const ws = Blockly.getMainWorkspace();
         const check = (id, name) => ws.getBlockById(id).getInput(name).connection.getCheck();
         const item = ws.getAllBlocks(false).find((block) => block.type === 'zonk_list_item');
         const contains = ws.getAllBlocks(false).find((block) => block.type === 'zonk_list_contains');
         await new Promise((done) => setTimeout(done, 50));
         return [check('add', 'ITEM'), check('replace', 'ITEM'), item.outputConnection.getCheck(),
                 contains.getInput('ITEM').connection.getCheck()];",
    );
    assert_eq!(
        types,
        json!([["Number"], ["Number"], ["Number"], ["Number"]])
    );
    assert_eq!(
        words(&browser, "Blockly.getMainWorkspace().getBlockById('none')"),
        "empty list of strings"
    );
    runs_and_prints(
        &browser,
        &["[9, 4, 5]", "5", "3", "true", "false", "true", "[]"],
    );
    let count = "return Blockly.getMainWorkspace().getAllBlocks(false).length;";
    let before = browser.run(count);
    let saved = browser.saved(&id);
    browser.reopen(&id);
    assert_eq!(is_damaged(&browser), json!(false));
    assert_eq!(browser.run(count), before);
    assert_eq!(browser.saved(&id), saved, "opening it changes nothing");
}

/// A block with typing boxes or blocks in its spaces.
fn value(kind: &str, id: &str, inputs: &Json) -> Json {
    json!({ "type": kind, "id": id, "inputs": inputs })
}

/// The blocks that work with lists and that go between strings and lists, in one stack that
/// prints as it goes.
fn every_block_that_works_with_lists() -> Json {
    let (nums, strs) = ("ln", "ls");
    let more = list("more", "Number", &[number(7.0)]);
    let joined = value(
        "zonk_list_join",
        "join",
        &json!({ "A": block(&variable(nums)), "B": block(&more) }),
    );
    let split = value(
        "zonk_split",
        "split",
        &json!({ "TEXT": text("red,green,blue"), "BY": text(",") }),
    );
    with_variables(started(&[
        set(
            nums,
            &list("made", "Number", &[number(3.0), number(1.0), number(3.0)]),
        ),
        set(nums, &joined),
        print("p1", &variable(nums)),
        change(
            "zonk_list_remove",
            "remove",
            nums,
            &json!({ "ITEM": number(3.0) }),
        ),
        change(
            "zonk_list_insert",
            "insert",
            nums,
            &json!({ "ITEM": number(5.0), "INDEX": number(1.0) }),
        ),
        print("p2", &variable(nums)),
        print(
            "p3",
            &read("zonk_list_position", nums, json!({ "ITEM": number(7.0) })),
        ),
        print("p4", &read("zonk_list_last", nums, json!({}))),
        set(strs, &split),
        print("p5", &variable(strs)),
        print(
            "p6",
            &read(
                "zonk_list_to_string",
                strs,
                json!({ "WITH": text(" and ") }),
            ),
        ),
        print(
            "p7",
            &value("zonk_letters", "letters", &json!({ "TEXT": text("hey") })),
        ),
        print(
            "p8",
            &value(
                "zonk_letter",
                "letter",
                &json!({ "INDEX": number(1.0), "TEXT": text("hey") }),
            ),
        ),
        print("p9", &read("zonk_list_random", nums, json!({}))),
    ]))
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn every_block_that_works_with_lists_runs_and_opens_again_as_it_was() {
    let browser = Browser::logged_in();
    let id = browser.open_project("Working with lists", &every_block_that_works_with_lists());
    assert_eq!(is_damaged(&browser), json!(false));
    // Each block takes and gives the type of its list's items, and joining gives a list.
    let types = browser.run(
        "const ws = Blockly.getMainWorkspace();
         await new Promise((done) => setTimeout(done, 50));
         const constants = ws.getRenderer().getConstants();
         const first = (type) => ws.getAllBlocks(false).find((block) => block.type === type);
         const gives = (type) => first(type).outputConnection.getCheck();
         const item = (type) => first(type).getInput('ITEM').connection.getCheck();
         const list = (type) => constants.shapeFor(first(type).outputConnection).type === constants.SHAPES.LIST;
         return {
            items: ['zonk_list_remove', 'zonk_list_insert', 'zonk_list_position'].map(item),
            gives: ['zonk_list_join', 'zonk_list_position', 'zonk_list_last', 'zonk_list_random',
                    'zonk_split', 'zonk_list_to_string', 'zonk_letters', 'zonk_letter'].map(gives),
            lists: ['zonk_list_join', 'zonk_split', 'zonk_letters'].map(list),
         };",
    );
    assert_eq!(
        types,
        json!({
            "items": [["Number"], ["Number"], ["Number"]],
            "gives": [["ListOfNumber"], ["Number"], ["Number"], ["Number"],
                      ["ListOfString"], ["String"], ["ListOfString"], ["String"]],
            "lists": [true, true, true],
        })
    );
    browser.click("#run");
    browser.until("the console has every line", || {
        console(&browser).as_array().unwrap().len() >= 9
    });
    let printed = console(&browser);
    assert_eq!(
        printed.as_array().unwrap()[..8],
        json!([
            "[3, 1, 3, 7]",
            "[1, 5, 7]",
            "2",
            "7",
            r#"["red", "green", "blue"]"#,
            "red and green and blue",
            r#"["h", "e", "y"]"#,
            "e"
        ])
        .as_array()
        .unwrap()[..]
    );
    let picked = printed[8].as_str().unwrap();
    assert!(["1", "5", "7"].contains(&picked), "a random item: {picked}");
    browser.take_picture("lists-working");
    let count = "return Blockly.getMainWorkspace().getAllBlocks(false).length;";
    let before = browser.run(count);
    let saved = browser.saved(&id);
    browser.reopen(&id);
    assert_eq!(is_damaged(&browser), json!(false));
    assert_eq!(browser.run(count), before);
    assert_eq!(browser.saved(&id), saved, "opening it changes nothing");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_number_list_tools_and_sort_and_reverse_run_and_open_again() {
    let browser = Browser::logged_in();
    let (nums, strs) = ("ln", "ls");
    let sort = |id: &str, var: &str, order: &str| {
        json!({ "type": "zonk_list_sort", "id": id, "fields": { "ORDER": order },
                "inputs": { "LIST": block(&variable(var)) } })
    };
    let project = with_variables(started(&[
        set(
            nums,
            &list("made", "Number", &[number(3.0), number(1.0), number(4.0)]),
        ),
        set(
            strs,
            &list("names", "String", &[text("pear"), text("apple")]),
        ),
        print("p1", &read("zonk_list_sum", nums, json!({}))),
        print("p2", &read("zonk_list_average", nums, json!({}))),
        print("p3", &read("zonk_list_smallest", nums, json!({}))),
        print("p4", &read("zonk_list_largest", nums, json!({}))),
        print("p5", &sort("up", nums, "up")),
        print("p6", &sort("down", strs, "down")),
        print("p7", &read("zonk_list_reverse", strs, json!({}))),
        print("p8", &variable(nums)),
    ]));
    let id = browser.open_project("Number lists", &project);
    assert_eq!(is_damaged(&browser), json!(false));
    let types = browser.run(
        "const ws = Blockly.getMainWorkspace();
         await new Promise((done) => setTimeout(done, 50));
         const first = (type) => ws.getAllBlocks(false).find((block) => block.type === type);
         const takes = (type) => first(type).getInput('LIST').connection.getCheck();
         return {
            takes: ['zonk_list_sum', 'zonk_list_average', 'zonk_list_smallest', 'zonk_list_largest',
                    'zonk_list_sort', 'zonk_list_reverse'].map(takes),
            gives: [ws.getBlockById('up'), ws.getBlockById('down'), first('zonk_list_reverse')]
                .map((block) => block.outputConnection.getCheck()),
         };",
    );
    let numbers = json!(["ListOfNumber"]);
    assert_eq!(
        types,
        json!({
            "takes": [numbers, numbers, numbers, numbers,
                      ["ListOfNumber", "ListOfString"],
                      ["ListOfNumber", "ListOfString", "ListOfBoolean"]],
            "gives": [["ListOfNumber"], ["ListOfString"], ["ListOfString"]],
        })
    );
    runs_and_prints(
        &browser,
        &[
            "8",
            "2.6666666666666665",
            "1",
            "4",
            "[1, 3, 4]",
            r#"["pear", "apple"]"#,
            r#"["apple", "pear"]"#,
            "[3, 1, 4]",
        ],
    );
    browser.take_picture("lists-number-tools");
    let count = "return Blockly.getMainWorkspace().getAllBlocks(false).length;";
    let before = browser.run(count);
    let saved = browser.saved(&id);
    browser.reopen(&id);
    assert_eq!(is_damaged(&browser), json!(false));
    assert_eq!(browser.run(count), before);
    assert_eq!(browser.saved(&id), saved, "opening it changes nothing");
    // A list of strings doesn't go in "sum of", and a list of booleans doesn't go in "sort".
    let fits = browser.run(
        "const ws = Blockly.getMainWorkspace();
         const first = (type) => ws.getAllBlocks(false).find((block) => block.type === type);
         const loose = (id) => {
            const block = ws.newBlock('variables_get');
            block.getField('VAR').setValue(id);
            block.initSvg();
            return block.outputConnection;
         };
         const can = (type, id) =>
            ws.connectionChecker.canConnect(first(type).getInput('LIST').connection, loose(id), false);
         ws.getVariableMap().createVariable('flags', 'ListOfBoolean', 'lb');
         return [can('zonk_list_sum', 'ls'), can('zonk_list_sum', 'ln'),
                 can('zonk_list_sort', 'lb'), can('zonk_list_sort', 'ls'), can('zonk_list_reverse', 'lb')];",
    );
    assert_eq!(fits, json!([false, true, false, true, true]));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_block_that_takes_only_some_lists_starts_with_a_variable_that_fits() {
    let browser = Browser::logged_in();
    // The only list variable holds strings, so the number tools keep their list of numbers.
    let mut project = with_variables(started(&[]));
    project["variables"] = json!([{ "name": "names", "id": "ls", "type": "ListOfString" }]);
    browser.open_project("Strings only", &project);
    browser.open_drawer("Lists");
    let starts = "const flyout = Blockly.getMainWorkspace().getFlyout().getWorkspace();
         return ['zonk_list_length', 'zonk_list_sum', 'zonk_list_largest', 'zonk_list_sort', 'zonk_list_reverse']
            .map((type) => flyout.getTopBlocks(true).find((block) => block.type === type))
            .map((block) => block.getInputTargetBlock('LIST').type);";
    assert_eq!(
        browser.run(starts),
        json!([
            "variables_get",
            "zonk_list",
            "zonk_list",
            "variables_get",
            "variables_get"
        ])
    );
    // The blocks that change a list name it, and start with a typing box for a string.
    let boxes = browser.run(
        "const flyout = Blockly.getMainWorkspace().getFlyout().getWorkspace();
         return ['zonk_list_add', 'zonk_list_replace', 'zonk_list_remove', 'zonk_list_insert',
                 'zonk_list_contains', 'zonk_list_position']
            .map((type) => flyout.getTopBlocks(true).find((block) => block.type === type))
            .map((block) => [block.getField('VAR')?.getText() ?? null, block.getInputTargetBlock('ITEM').type]);",
    );
    assert_eq!(
        boxes,
        json!([
            ["names", "zonk_text"],
            ["names", "zonk_text"],
            ["names", "zonk_text"],
            ["names", "zonk_text"],
            [null, "zonk_text"],
            [null, "zonk_text"]
        ])
    );
    browser.take_picture("lists-drawer-tools");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn joining_lists_takes_two_of_one_type_and_gives_that_type() {
    let browser = Browser::logged_in();
    let mut join = json!({ "type": "zonk_list_join", "id": "join", "x": 300, "y": 120 });
    join["inputs"] = json!({});
    let loose = |id: &str, var: &str, y: i64| json!({ "type": "variables_get", "id": id, "x": 300, "y": y, "fields": { "VAR": { "id": var } } });
    let mut project = with_variables(started(&[]));
    project["blocks"]["blocks"].as_array_mut().unwrap().extend([
        join,
        loose("numbers", "ln", 200),
        loose("strings", "ls", 260),
        loose("count", "n", 320),
    ]);
    browser.open_project("Join", &project);
    let checks = "const ws = Blockly.getMainWorkspace();
         await new Promise((done) => setTimeout(done, 50));
         const join = ws.getBlockById('join');
         const constants = ws.getRenderer().getConstants();
         return [join.getInput('A').connection.getCheck(), join.getInput('B').connection.getCheck(),
                 join.outputConnection.getCheck(),
                 constants.shapeFor(join.outputConnection).type === constants.SHAPES.LIST];";
    let any = json!(["ListOfNumber", "ListOfString", "ListOfBoolean"]);
    assert_eq!(browser.run(checks), json!([any, any, any, true]));
    // With a list of numbers in one space, the other takes only a list of numbers.
    let plug = |block: &str, space: &str| {
        browser.run(&format!(
            "const ws = Blockly.getMainWorkspace();
             const space = ws.getBlockById('join').getInput({}).connection;
             const output = ws.getBlockById({}).outputConnection;
             const fits = ws.connectionChecker.canConnect(space, output, false);
             if (fits) space.connect(output);
             return fits;",
            json!(space),
            json!(block)
        ))
    };
    assert_eq!(plug("count", "A"), json!(false), "a number is no list");
    assert_eq!(plug("numbers", "B"), json!(true));
    let numbers = json!(["ListOfNumber"]);
    assert_eq!(
        browser.run(checks),
        json!([numbers, numbers, numbers, true])
    );
    assert_eq!(
        plug("strings", "A"),
        json!(false),
        "two list types don't join"
    );
    browser.take_picture("list-join");
    // Taking the list out lets it take any list again.
    browser.run("Blockly.getMainWorkspace().getBlockById('numbers').unplug();");
    assert_eq!(browser.run(checks), json!([any, any, any, true]));
    assert_eq!(plug("strings", "A"), json!(true));
    let strings = json!(["ListOfString"]);
    assert_eq!(
        browser.run(checks),
        json!([strings, strings, strings, true])
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn changing_the_list_changes_the_type_of_its_item_space() {
    let browser = Browser::logged_in();
    let words = json!({ "type": "zonk_text", "id": "hi", "fields": { "TEXT": "hi" } });
    let add = change(
        "zonk_list_add",
        "add",
        "ls",
        &json!({ "ITEM": block(&words) }),
    );
    let mut has = json!({ "type": "zonk_list_contains", "id": "has", "x": 400, "y": 200 });
    has["inputs"] = json!({ "LIST": block(&json!({
        "type": "variables_get", "id": "which", "fields": { "VAR": { "id": "ls" } } })) });
    let mut item = json!({ "type": "zonk_list_item", "id": "item", "x": 400, "y": 300,
        "inputs": { "INDEX": number(0.0) } });
    item["inputs"]["LIST"] = block(&json!({
        "type": "variables_get", "id": "from", "fields": { "VAR": { "id": "ln" } } }));
    let mut project = with_variables(started(&[add]));
    project["blocks"]["blocks"]
        .as_array_mut()
        .unwrap()
        .extend([has, item]);
    browser.open_project("Swap", &project);
    let checks = "const ws = Blockly.getMainWorkspace();
         await new Promise((done) => setTimeout(done, 50));
         const space = (id) => ws.getBlockById(id).getInput('ITEM').connection;
         return [space('add').getCheck(), space('add').targetBlock()?.type ?? null,
                 space('has').getCheck(), space('has').targetBlock()?.type ?? null,
                 ws.getBlockById('item').outputConnection.getCheck()];";
    // "contains" gets a typing box for the list that is in it.
    assert_eq!(
        browser.run(checks),
        json!([["String"], "zonk_text", ["String"], "zonk_text", ["Number"]])
    );
    // The list in "add" becomes a list of numbers: the string block is pushed out, and a
    // typing box for a number takes its place.
    browser.run("Blockly.getMainWorkspace().getBlockById('add').getField('VAR').setValue('ln');");
    browser.wait_for_words("That space now needs a number, so I moved the string block out of it.");
    browser.take_picture("list-item-pushed-out");
    browser.run(
        "Blockly.getMainWorkspace().getBlockById('which').getField('VAR').setValue('ln');
                 Blockly.getMainWorkspace().getBlockById('from').getField('VAR').setValue('ls');",
    );
    assert_eq!(
        browser.run(checks),
        json!([
            ["Number"],
            "zonk_number",
            ["Number"],
            "zonk_number",
            ["String"]
        ])
    );
    assert_eq!(
        browser
            .run("return Blockly.getMainWorkspace().getBlockById('hi').getParent()?.id ?? null;"),
        Json::Null
    );
    // Taking the list out lets the space take anything again.
    browser.run("Blockly.getMainWorkspace().getBlockById('which').unplug();");
    assert_eq!(browser.run(checks)[2], Json::Null);
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn for_runs_over_a_list_and_over_numbers() {
    let browser = Browser::logged_in();
    let say = |id: &str, var: &str| print(id, &variable(var));
    let project = with_variables(started(&[
        for_each("up", "n", &numbers("to3", 1.0, 3.0, None), &say("say", "n")),
        for_each(
            "fives",
            "n",
            &numbers("by5", 0.0, 10.0, Some(5.0)),
            &say("say5", "n"),
        ),
        set("ls", &list("made", "String", &[text("a"), text("b")])),
        for_each("each", "s", &variable("ls"), &say("word", "s")),
    ]));
    browser.open_project("For", &project);
    assert_eq!(is_damaged(&browser), json!(false));
    // A loop that opens with its list in has its first space in the shape of the list's items.
    let spaces = browser.run(
        "await new Promise((done) => setTimeout(done, 50));
         const check = (id) => Blockly.getMainWorkspace().getBlockById(id).getInput('VAR').connection.getCheck();
         return [check('up'), check('each')];",
    );
    assert_eq!(spaces, json!([["Number"], ["String"]]));
    assert_eq!(
        words(&browser, "Blockly.getMainWorkspace().getBlockById('fives')"),
        "for i in numbers from 0 to 10 by 5 print i"
    );
    // Paused inside the loop, the debugger shows the variable as the loop set it.
    right_click(&browser, "say");
    browser.press("Add breakpoint");
    browser.click("#run");
    paused_on(&browser, "say");
    panel_says(&browser, "i number1");
    browser.press("Continue");
    panel_says(&browser, "i number2");
    browser.take_picture("for-paused");
    browser.press("Remove");
    browser.press("Continue");
    let lines = ["1", "2", "3", "0", "5", "10", "a", "b"];
    browser.until("the console has every line", || {
        console(&browser).as_array().unwrap().len() >= lines.len()
    });
    assert_eq!(console(&browser), json!(lines));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_for_takes_a_variable_of_the_type_of_its_list() {
    let browser = Browser::logged_in();
    let empty = json!({ "type": "zonk_for", "id": "loop" });
    let mut project = with_variables(started(&[empty]));
    let loose = [
        json!({ "type": "variables_get", "id": "num", "fields": { "VAR": { "id": "n" } } }),
        json!({ "type": "variables_get", "id": "str", "fields": { "VAR": { "id": "s" } } }),
        json!({ "type": "variables_get", "id": "nums", "fields": { "VAR": { "id": "ln" } } }),
        json!({ "type": "variables_get", "id": "strs", "fields": { "VAR": { "id": "ls" } } }),
        json!({ "type": "zonk_text", "id": "five", "fields": { "TEXT": "5" } }),
    ];
    let tops = project["blocks"]["blocks"].as_array_mut().unwrap();
    for (row, mut block) in (0_i64..).zip(loose) {
        block["x"] = json!(420);
        block["y"] = json!(40 + row * 70);
        tops.push(block);
    }
    browser.open_project("Spaces", &project);
    assert_eq!(is_damaged(&browser), json!(false));
    assert_eq!(
        words(&browser, "Blockly.getMainWorkspace().getBlockById('loop')"),
        "for ? in ? ?"
    );
    let fits = |block: &str, space: &str| {
        browser.run(&format!(
            "const ws = Blockly.getMainWorkspace();
             const space = ws.getBlockById('loop').getInput({}).connection;
             return ws.connectionChecker.canConnect(space, ws.getBlockById({}).outputConnection, false);",
            json!(space),
            json!(block)
        ))
    };
    let plug = |block: &str, space: &str| {
        browser.run(&format!(
            "const ws = Blockly.getMainWorkspace();
             ws.getBlockById('loop').getInput({}).connection.connect(ws.getBlockById({}).outputConnection);
             await new Promise((done) => setTimeout(done, 50));",
            json!(space),
            json!(block)
        ));
    };
    let check = || {
        browser.run(
            "await new Promise((done) => setTimeout(done, 50));
             const loop = Blockly.getMainWorkspace().getBlockById('loop');
             return [loop.getInput('VAR').connection.getCheck(),
                     loop.getInputTargetBlock('VAR')?.id ?? null];",
        )
    };
    let simple = json!(["Number", "String", "Boolean"]);
    // With no list yet, the first space takes any variable that isn't a list, and nothing else.
    assert_eq!(check(), json!([simple, null]));
    assert_eq!(fits("num", "VAR"), json!(true));
    assert_eq!(fits("str", "VAR"), json!(true));
    assert_eq!(fits("nums", "VAR"), json!(false), "a list holds no lists");
    assert_eq!(fits("five", "VAR"), json!(false), "a string is no variable");
    drop_into(&browser, "nums", "loop", "VAR");
    browser.wait_for_words(
        "That space needs a variable that isn't a list, and this one is a list of numbers.",
    );
    // Dropped on that space it stays out, and the reason is the one for that space, not for
    // the list's space beside it.
    drop_into(&browser, "five", "loop", "VAR");
    browser.wait_for_words(
        "That space takes a variable. Drop a variable's block in it, from the Variables drawer.",
    );
    assert_eq!(check(), json!([simple, null]));
    // Run as it is, each empty space is named in turn.
    browser.click("#run");
    browser.wait_for_words(
        "This for loop has no variable. Drop a variable block into its first space.",
    );
    plug("num", "VAR");
    browser.click("#run");
    browser.wait_for_words(
        "This for loop has no list. Drop a list, or \"numbers from\", into its second space.",
    );
    // A list of strings makes the first space a string variable's: the number variable is
    // moved out, and only a string variable goes in.
    plug("strs", "LIST");
    browser.wait_for_words("That space now needs a string, so I moved the number block out of it.");
    assert_eq!(check(), json!([["String"], null]));
    // The empty space now has the shape of a string variable's block, not a number's.
    let shaped_like = |block: &str| {
        browser.run(&format!(
            "const ws = Blockly.getMainWorkspace();
             const shape = (connection) => ws.getRenderer().getConstants().shapeFor(connection).type;
             return shape(ws.getBlockById('loop').getInput('VAR').connection) ===
                shape(ws.getBlockById({}).outputConnection);",
            json!(block)
        ))
    };
    assert_eq!(shaped_like("str"), json!(true));
    assert_eq!(shaped_like("num"), json!(false));
    browser.take_picture("for-space-shape");
    assert_eq!(fits("num", "VAR"), json!(false));
    assert_eq!(fits("str", "VAR"), json!(true));
    drop_into(&browser, "num", "loop", "VAR");
    browser.wait_for_words("That space needs a string variable, and this one is a number.");
    assert_eq!(check(), json!([["String"], null]));
    plug("str", "VAR");
    assert_eq!(
        words(&browser, "Blockly.getMainWorkspace().getBlockById('loop')"),
        "for word in strs ?"
    );
    browser.take_picture("for-spaces");
    // Taking the list out lets any variable in again, and the one in it stays.
    browser.run("Blockly.getMainWorkspace().getBlockById('strs').unplug();");
    assert_eq!(check(), json!([simple, "str"]));
    // One undo takes back both the list going in and the variable moving out.
    browser.run(
        "const ws = Blockly.getMainWorkspace();
         ws.getBlockById('str').unplug();
         ws.getBlockById('loop').getInput('VAR').connection.connect(ws.getBlockById('num').outputConnection);
         await new Promise((done) => setTimeout(done, 50));
         Blockly.Events.setGroup(true);
         ws.getBlockById('loop').getInput('LIST').connection.connect(ws.getBlockById('strs').outputConnection);
         Blockly.Events.setGroup(false);
         await new Promise((done) => setTimeout(done, 50));",
    );
    assert_eq!(check(), json!([["String"], null]));
    browser.run("Blockly.getMainWorkspace().undo(false);");
    assert_eq!(check(), json!([simple, "num"]));
    assert_eq!(
        words(&browser, "Blockly.getMainWorkspace().getBlockById('loop')"),
        "for i in ? ?"
    );
    // Redo puts the list back in and the variable out again.
    browser.run("Blockly.getMainWorkspace().undo(true);");
    assert_eq!(check(), json!([["String"], null]));
    assert_eq!(
        words(&browser, "Blockly.getMainWorkspace().getBlockById('loop')"),
        "for ? in strs ?"
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_saved_for_with_a_variable_of_the_wrong_type_says_so_when_it_runs() {
    let browser = Browser::logged_in();
    // The page never lets this be built. A project made another way can still hold it, and it
    // opens as it was saved.
    let wrong = for_each("words", "n", &variable("ls"), &print("say", &variable("n")));
    browser.open_project("Wrong", &with_variables(started(&[wrong])));
    assert_eq!(is_damaged(&browser), json!(false));
    assert_eq!(
        words(&browser, "Blockly.getMainWorkspace().getBlockById('words')"),
        "for i in strs print i"
    );
    browser.click("#run");
    browser.wait_for_words(
        "i is a number, and this is a list of strings. Use a string variable in this loop.",
    );
    browser.take_picture("for-wrong-variable");
    let space = "await new Promise((done) => setTimeout(done, 50));
         return Blockly.getMainWorkspace().getBlockById('words').getInput('VAR').connection.getCheck();";
    // While the wrong variable is in it, the space keeps the shape that goes with it.
    assert_eq!(browser.run(space), json!(["Number", "String", "Boolean"]));
    // Picking another list in the block that is in the loop is a change, so the loop checks.
    browser.run("Blockly.getMainWorkspace().getBlockById('words').getInputTargetBlock('LIST').getField('VAR').setValue('ln');");
    assert_eq!(is_in(&browser, "words", "VAR"), json!("variables_get"));
    browser.run("Blockly.getMainWorkspace().getBlockById('words').getInputTargetBlock('LIST').getField('VAR').setValue('ls');");
    browser.wait_for_words("That space now needs a string, so I moved the number block out of it.");
    assert_eq!(is_in(&browser, "words", "VAR"), Json::Null);
    assert_eq!(browser.run(space), json!(["String"]));
}

/// The type of the block in a block's space, or `null`.
fn is_in(browser: &Browser, block: &str, space: &str) -> Json {
    browser.run(&format!(
        "await new Promise((done) => setTimeout(done, 50));
         return Blockly.getMainWorkspace().getBlockById({}).getInputTargetBlock({})?.type ?? null;",
        json!(block),
        json!(space)
    ))
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_lists_drawer_offers_list_plus_list_with_two_empty_spaces() {
    const SPACES: &str = "
        const flyout = Blockly.getMainWorkspace().getFlyout().getWorkspace();
        const block = flyout.getAllBlocks(false).find((block) => block.type === 'zonk_list_join');
        return ['A', 'B'].map((name) => block.getInputTargetBlock(name)?.type ?? null);";
    let browser = Browser::logged_in();
    // With no list variable, and with some: the block is short either way.
    browser.open_project("No variables", &started(&[]));
    browser.open_drawer("Lists");
    assert_eq!(browser.run(SPACES), json!([null, null]));
    browser.open_project("Lists", &with_variables(started(&[])));
    browser.open_drawer("Lists");
    assert_eq!(browser.run(SPACES), json!([null, null]));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_control_drawer_offers_for_with_two_empty_spaces() {
    let browser = Browser::logged_in();
    // It is there before any variable is made.
    browser.open_project("No variables", &started(&[]));
    browser.open_drawer("Control");
    let offered = drawer(&browser);
    let offered: Vec<&str> = offered
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item.as_str().unwrap())
        .collect();
    let place = offered.iter().position(|item| *item == "zonk_for").unwrap();
    assert_eq!(offered[place - 1], "zonk_repeat", "for comes after repeat");
    assert_eq!(words(&browser, FOR_IN_DRAWER), "for ? in ? ?");
    let spaces = browser.run(&format!(
        "const block = {FOR_IN_DRAWER};
         return ['VAR', 'LIST'].map((name) => block.getInputTargetBlock(name)?.type ?? null);"
    ));
    assert_eq!(spaces, json!([null, null]));
    // With no list yet, the first space takes a variable of any type that isn't a list. It is
    // drawn round, and not with the six sides that mean a boolean.
    let shapes = browser.run(&format!(
        "const block = {FOR_IN_DRAWER};
         const constants = block.workspace.getRenderer().getConstants();
         const shape = constants.shapeFor(block.getInput('VAR').connection).type;
         return [shape === constants.SHAPES.ROUND, shape === constants.SHAPES.HEXAGONAL];"
    ));
    assert_eq!(shapes, json!([true, false]));
    browser.take_picture("control-drawer-for");
}
