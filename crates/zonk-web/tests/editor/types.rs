//! Types: every value is a number, a string, a boolean or a list of those, with its own shape.

use serde_json::{Value as Json, json};
use zonk_web::Access;

use crate::{browser::Browser, started};

fn text(id: &str, words: &str) -> Json {
    json!({ "type": "zonk_text", "id": id, "fields": { "TEXT": words } })
}

fn variable(id: &str, var: &str) -> Json {
    json!({ "type": "variables_get", "id": id, "fields": { "VAR": { "id": var } } })
}

/// Picks up a loose block inside its shape, moves it so its left end lands on a space in another
/// block, and lets go.
pub(crate) fn drop_into(browser: &Browser, block: &str, parent: &str, input: &str) {
    let spots = browser.run(&format!(
        "const ws = Blockly.getMainWorkspace();
         const screen = (connection) =>
            Blockly.utils.svgMath.wsToScreenCoordinates(ws, new Blockly.utils.Coordinate(connection.x, connection.y));
         const moving = ws.getBlockById({block});
         const box = moving.pathObject.svgPath.getBoundingClientRect();
         const grab = [box.left + box.height / 2, box.top + box.height / 2];
         const end = screen(moving.outputConnection);
         const slot = screen(ws.getBlockById({parent}).getInput({input}).connection);
         return [grab.map(Math.round),
                 [Math.round(slot.x + grab[0] - end.x), Math.round(slot.y + grab[1] - end.y)]];",
        block = json!(block),
        parent = json!(parent),
        input = json!(input),
    ));
    let spot = |at: &Json| (at[0].as_i64().unwrap(), at[1].as_i64().unwrap());
    browser.drag(spot(&spots[0]), spot(&spots[1]));
}

/// Types over what a text box holds.
fn retype(browser: &Browser, selector: &str, text: &str) {
    browser.run(&format!(
        "document.querySelector({}).value = ''",
        json!(selector)
    ));
    browser.type_in(selector, text);
}

fn parent_of(browser: &Browser, block: &str) -> Json {
    browser.run(&format!(
        "return Blockly.getMainWorkspace().getBlockById({}).getParent()?.id ?? null",
        json!(block)
    ))
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn goes_above_and_goes_below_become_one_block_with_a_choice() {
    let browser = Browser::open(Access::Open, false);
    browser.wait_for_words("Pick a project");
    let found = browser.run(
        r#"const { upgrade } = await import('/editor/upgrade.js');
           const { blocks } = await (await fetch('/api/blocks')).json();
           const event = (id, type, y) => ({ type, id, x: 10, y,
             fields: { SOCKET: 'A2', LIMIT: 30 },
             next: { block: { type: 'zonk_log', id: id + 'log', inputs: {} } } });
           const old = { blocks: { languageVersion: 0, blocks: [
             event('up', 'mod:light_sensor:when_above', 0),
             event('down', 'mod:moisture_sensor:when_below', 200),
             event('loud', 'mod:sound_sensor:when_above', 400),
             event('gone', 'mod:camera:when_above', 600),
           ] } };
           const { project } = upgrade(old, blocks);
           const again = upgrade(project, blocks).project;
           return {
             tops: project.blocks.blocks.map((b) => [b.type, b.fields.COMPARE ?? null, b.fields.LIMIT, b.fields.SOCKET]),
             kept: project.blocks.blocks[0].next.block.id,
             same: JSON.stringify(again) === JSON.stringify(project),
             old: old.blocks.blocks[0].type,
           };"#,
    );
    assert_eq!(
        found["tops"],
        json!([
            ["mod:light_sensor:when_level", "above", 30, "A2"],
            ["mod:moisture_sensor:when_level", "below", 30, "A2"],
            ["mod:sound_sensor:when_level", "above", 30, "A2"],
            ["mod:camera:when_above", null, 30, "A2"],
        ])
    );
    assert_eq!(found["kept"], "uplog", "the blocks under it stay");
    assert_eq!(
        found["same"], true,
        "an upgraded project needs nothing more"
    );
    assert_eq!(found["old"], "mod:light_sensor:when_above");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn old_projects_are_upgraded_before_blockly_sees_them() {
    let browser = Browser::open(Access::Open, false);
    browser.wait_for_words("Pick a project");
    let found = browser.run(
        r#"const { upgrade, noteFor } = await import('/editor/upgrade.js');
           const { blocks } = await (await fetch('/api/blocks')).json();
           const text = (id, words) => ({ type: 'zonk_text', id, fields: { TEXT: words } });
           const num = (id, value) => ({ type: 'zonk_number', id, fields: { NUM: value } });
           const pressed = (id) => ({ type: 'mod:led_button:is_pressed', id, fields: { SOCKET: 'D16' } });
           const compare = (id, op, a, b) => ({ type: 'zonk_compare', id, fields: { OP: op }, inputs: { A: a, B: b } });
           const old = {
             variables: [{ name: 'score', id: 'v' }, { name: 'go', id: 'm', type: 'message' }],
             blocks: { languageVersion: 0, blocks: [
               { type: 'zonk_when_started', id: 'top', x: 10, y: 20, next: { block:
                 { type: 'zonk_wait', id: 'w', inputs: { SECONDS: { block: text('t', '5'), shadow: num('ws', 1) } },
                   next: { block: { type: 'variables_set', id: 's', fields: { VAR: { id: 'v' } },
                     inputs: { VALUE: { block: text('cat', 'cat'), shadow: num('ss', 0) } },
                     next: { block: { type: 'zonk_log', id: 'l', inputs: { TEXT: { block:
                       { type: 'zonk_math', id: 'sum', fields: { OP: 'plus' },
                         inputs: { A: { block: pressed('p') }, B: { shadow: num('b', 2) } } } } } } } } } } } },
               { type: 'zonk_log', id: 'l2', x: 10, y: 400, inputs: { TEXT: { block:
                 compare('same', 'equal', { block: text('ta', 'yes') }, { shadow: num('nb', 0) }) } } },
               { type: 'zonk_log', id: 'l3', x: 10, y: 500, inputs: { TEXT: { block:
                 compare('mixed', 'equal', { block: num('na', 1) }, { block: text('tb', 'one') }) } } },
               { type: 'zonk_log', id: 'l4', x: 10, y: 600, inputs: { TEXT: { block:
                 compare('order', 'less', { block: pressed('p2') }, { shadow: num('nc', 0) }) } } },
               { type: 'zonk_log', id: 'l7', x: 10, y: 900, inputs: { TEXT: { block:
                 compare('at_least', 'more_or_equal', { shadow: num('nd', 0) }, { block: pressed('p3') }) } } },
               { type: 'zonk_log', id: 'l5', x: 10, y: 700, inputs: { TEXT: { block:
                 { type: 'mod:camera:snap', id: 'gone' } } } },
               { type: 'zonk_log', id: 'l6', x: 10, y: 800, fields: {}, inputs: { TEXT: { block:
                 { type: 'variables_get', id: 'g', fields: { VAR: { id: 'x', name: 'x', type: '' } } } } } },
             ] },
           };
           const { project, moved } = upgrade(old, blocks);
           const tops = project.blocks.blocks;
           const top = (id) => tops.find((block) => block.id === id);
           const typed = upgrade(project, blocks);
           return {
             variables: project.variables.map((v) => v.type),
             copied: tops.find((b) => b.id === 'l6').inputs.TEXT.block.fields.VAR.type,
             moved,
             wait: project.blocks.blocks[0].next.block.inputs.SECONDS ?? null,
             spot: [top('t').x, top('t').y, top('cat').x, top('cat').y],
             notes: ['t', 'p', 'tb', 'p2', 'p3'].map((id) => top(id).icons.comment.text),
             pinned: top('t').icons.comment.pinned,
             shadow: tops.find((b) => b.id === 'l2').inputs.TEXT.block.inputs.B,
             kept: tops.find((b) => b.id === 'l5').inputs.TEXT.block.type,
             again: typed.moved.length,
             same: JSON.stringify(typed.project) === JSON.stringify(project),
             untouched: old.variables[0].type ?? null,
             wording: [noteFor(['Number'], 'String'), noteFor(null, 'String'), noteFor(['Number', 'String'], 'Boolean')],
           };"#,
    );
    assert_eq!(found["variables"], json!(["Number", "message"]));
    assert_eq!(found["copied"], "Number");
    let mut moved: Vec<String> = found["moved"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| {
            format!(
                "{} from {}",
                one["id"].as_str().unwrap(),
                one["from"].as_str().unwrap()
            )
        })
        .collect();
    moved.sort();
    assert_eq!(
        moved,
        [
            "cat from s",
            "p from sum",
            "p2 from order",
            "p3 from at_least",
            "t from w",
            "tb from mixed"
        ]
    );
    assert_eq!(found["wait"], Json::Null, "the space is left empty");
    let spot = found["spot"].as_array().unwrap();
    assert_eq!((spot[0].clone(), spot[2].clone()), (json!(410), json!(410)));
    assert_ne!(
        spot[1], spot[3],
        "blocks from one stack don't land on each other"
    );
    let notes = found["notes"].as_array().unwrap();
    assert!(
        notes[0]
            .as_str()
            .unwrap()
            .contains("gives a string, and that space needs a number")
    );
    assert!(
        notes[1]
            .as_str()
            .unwrap()
            .contains("gives a boolean, and that space needs a number")
    );
    assert!(
        notes[2]
            .as_str()
            .unwrap()
            .contains("other side of that comparison")
    );
    assert!(
        notes[3]
            .as_str()
            .unwrap()
            .contains("needs a number or a string")
    );
    assert_eq!(notes[4], notes[3]);
    assert_eq!(found["pinned"], true);
    assert_eq!(
        found["shadow"],
        json!({ "shadow": { "type": "zonk_text", "fields": { "TEXT": "" } } })
    );
    assert_eq!(found["kept"], "mod:camera:snap");
    assert_eq!(found["again"], 0, "an upgraded project needs nothing more");
    assert_eq!(found["same"], true);
    assert_eq!(
        found["untouched"],
        Json::Null,
        "the saved project itself isn't changed"
    );
    assert_eq!(
        found["wording"][0],
        "I moved this block here because it gives a string, and that space needs a number. \
         Put a block of the right type in that space, then delete this note."
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn new_variables_start_with_a_name_for_their_type() {
    let browser = Browser::open(Access::Open, false);
    browser.wait_for_words("Pick a project");
    let found = browser.run(
        "const { suggestName } = await import('/editor/types.js');
         return [suggestName('Number', []), suggestName('String', ['num']),
                 suggestName('Boolean', ['bool', 'BOOL2', 'bool4']), suggestName('Number', ['num', 'num2'])];",
    );
    assert_eq!(found, json!(["num", "str", "bool3", "num3"]));
}

fn press_new_variable(browser: &Browser) {
    if browser.run("return Blockly.getMainWorkspace().getFlyout().isVisible()") != true {
        browser.open_drawer("Variables");
    }
    let button = browser.run(
        "const box = document.querySelector('.blocklyFlyoutButton').getBoundingClientRect();
         return [Math.round(box.left + 20), Math.round(box.top + 20)];",
    );
    let button = (button[0].as_i64().unwrap(), button[1].as_i64().unwrap());
    browser.drag(button, button);
    browser.wait_for("return !!document.querySelector('#variable-name')");
}

/// The headings in the open drawer, from the top.
fn headings(browser: &Browser) -> Json {
    browser.run(
        "return [...document.querySelectorAll('.blocklyFlyout .blocklyFlyoutLabelText')]
            .map((label) => label.textContent);",
    )
}

/// What the Variables drawer offers: each block's type, its variable, and the type it takes or gives.
fn drawer(browser: &Browser) -> Json {
    browser.run(
        "const flyout = Blockly.getMainWorkspace().getFlyout().getWorkspace();
         return flyout.getTopBlocks(true).map((block) => {
            const variable = block.getField('VAR')?.getVariable();
            const check = block.outputConnection?.getCheck() ?? block.getInput('VALUE')?.connection.getCheck();
            const shadow = block.getInputTargetBlock('VALUE')?.type ?? null;
            return [block.type, variable?.getName() ?? null, check?.[0] ?? null, shadow];
         });",
    )
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_new_variable_gets_a_type_and_the_drawer_shows_its_shape() {
    for dark in [false, true] {
        let browser = Browser::logged_in_with(dark);
        let id = browser.open_project("Greeter", &json!({}));
        browser.open_drawer("Variables");
        assert_eq!(
            drawer(&browser),
            json!([
                ["zonk_print", null, null, null],
                ["zonk_log", null, null, null]
            ])
        );
        assert_eq!(headings(&browser), json!(["Print and log"]));
        press_new_variable(&browser);
        assert_eq!(
            browser.run("return document.querySelector('#variable-name').value"),
            "num"
        );
        assert_eq!(
            browser.run("return document.querySelector('input[value=Number]').checked"),
            true
        );
        browser.click("input[value=String]");
        browser.wait_for("return document.querySelector('#variable-name').value === 'str'");
        browser.wait_for_words("letters, digits, spaces and symbols");
        browser.take_picture(if dark {
            "new-variable-dark"
        } else {
            "new-variable"
        });
        retype(&browser, "#variable-name", "greeting\u{e007}");
        browser.until("the string variable is saved", || {
            let saved = browser.saved(&id);
            saved["variables"][0]["name"] == "greeting" && saved["variables"][0]["type"] == "String"
        });
        browser.wait_for("return Blockly.getMainWorkspace().getFlyout().getWorkspace().getTopBlocks().length === 4");
        assert_eq!(
            drawer(&browser),
            json!([
                ["zonk_print", null, null, null],
                ["zonk_log", null, null, null],
                ["variables_get", "greeting", "String", null],
                ["variables_set", "greeting", "String", "zonk_text"],
            ])
        );
        assert_eq!(
            headings(&browser),
            json!(["Print and log", "Your variables"])
        );
        if !dark {
            press_new_variable(&browser);
            browser.keys("\u{e007}");
            press_new_variable(&browser);
            assert_eq!(
                browser.run("return document.querySelector('#variable-name').value"),
                "num2"
            );
            retype(&browser, "#variable-name", "GREETING\u{e007}");
            browser
                .wait_for_words("You already have a variable called GREETING. Try another name.");
            browser.press("Cancel");
            browser.wait_for("return Blockly.getMainWorkspace().getFlyout().getWorkspace().getTopBlocks().length === 6");
            let offered = drawer(&browser);
            assert_eq!(offered[0], json!(["zonk_print", null, null, null]));
            assert_eq!(offered[1], json!(["zonk_log", null, null, null]));
            assert_eq!(
                offered[2],
                json!(["variables_get", "greeting", "String", null])
            );
            assert_eq!(offered[3], json!(["variables_get", "num", "Number", null]));
            assert_eq!(offered[5], json!(["math_change", "num", null, null]));
            browser.take_picture("variables-drawer");
        }
    }
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn each_type_has_its_own_shape() {
    let join = json!({ "type": "zonk_join", "id": "join", "x": 300, "y": 40, "inputs": {
        "A": { "shadow": text("ja", "ice") }, "B": { "block": variable("got", "s") } } });
    let blocks = [
        json!({ "type": "zonk_number", "id": "n", "x": 40, "y": 160, "fields": { "NUM": 7 } }),
        json!({ "type": "zonk_text", "id": "t", "x": 40, "y": 220, "fields": { "TEXT": "hi" } }),
        json!({ "type": "zonk_boolean", "id": "b", "x": 40, "y": 280, "fields": { "BOOL": "true" } }),
        json!({ "type": "zonk_length", "id": "len", "x": 40, "y": 340 }),
        join,
    ];
    let mut whole = started(&[]);
    whole["blocks"]["blocks"]
        .as_array_mut()
        .unwrap()
        .extend(blocks);
    whole["variables"] = json!([{ "name": "words", "id": "s", "type": "String" }]);
    for dark in [false, true] {
        let browser = Browser::logged_in_with(dark);
        browser.open_project("Shapes", &whole);
        let shapes = browser.run(
            "const ws = Blockly.getMainWorkspace();
             const constants = ws.getRenderer().getConstants();
             const names = { [constants.SHAPES.HEXAGONAL]: 'six-sided', [constants.SHAPES.ROUND]: 'round', [constants.SHAPES.SQUARE]: 'square' };
             const shape = (connection) => names[constants.shapeFor(connection).type];
             const block = (id) => ws.getBlockById(id);
             return {
                number: shape(block('n').outputConnection),
                string: shape(block('t').outputConnection),
                boolean: shape(block('b').outputConnection),
                length: [shape(block('len').outputConnection), shape(block('len').getInput('TEXT').connection)],
                variable: shape(block('got').outputConnection),
                renderer: ws.getRenderer().name,
             };",
        );
        assert_eq!(
            shapes,
            json!({
                "number": "round", "string": "square", "boolean": "six-sided",
                "length": ["round", "square"], "variable": "square", "renderer": "zonk",
            })
        );
        browser.take_picture(if dark { "shapes-dark" } else { "shapes" });
    }
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_list_variable_of_each_type_is_made_and_kept() {
    let lists = [
        ("ListOfNumber", "nums", "Numbers in order"),
        ("ListOfString", "strs", "Strings in order"),
        ("ListOfBoolean", "bools", "Trues and falses in order"),
    ];
    for dark in [false, true] {
        let browser = Browser::logged_in_with(dark);
        let id = browser.open_project("Lists", &json!({}));
        for (place, (kind, name, example)) in lists.into_iter().enumerate() {
            press_new_variable(&browser);
            // "list" is one choice after the three types. What it holds is asked once it is
            // picked, in a row that isn't there before, with numbers picked.
            let rows = "const words = (name) => [...document.querySelectorAll(`input[name=${name}]`)]
                    .map((choice) => choice.closest('label').textContent);
                 const items = document.querySelector('#list-items');
                 return [words('variable-type'), words('list-item'), items.getClientRects().length > 0,
                         document.querySelector('input[name=list-item]:checked').value,
                         document.querySelector('#variable-name').value];";
            let choices = json!(["number", "string", "boolean", "list"]);
            let holds = json!(["numbers", "strings", "booleans"]);
            if place == 0 {
                assert_eq!(
                    browser.run(rows),
                    json!([choices, holds, false, "ListOfNumber", "num"])
                );
            }
            browser.click("input[name=variable-type][value=List]");
            if place == 0 {
                assert_eq!(
                    browser.run(rows),
                    json!([choices, holds, true, "ListOfNumber", "nums"])
                );
                let tall = browser.run(
                    "return [...document.querySelectorAll('#list-items .type-choice')]
                        .every((choice) => choice.getBoundingClientRect().height >= 44);",
                );
                assert_eq!(tall, json!(true), "each choice is a big enough target");
                // Going back to a type that isn't a list puts the row away, and the choice in it
                // is kept for next time.
                browser.click("input[name=list-item][value=ListOfString]");
                browser.click("input[name=variable-type][value=Boolean]");
                assert_eq!(
                    browser.run(rows),
                    json!([choices, holds, false, "ListOfString", "bool"])
                );
                browser.click("input[name=variable-type][value=List]");
                assert_eq!(
                    browser.run(rows),
                    json!([choices, holds, true, "ListOfString", "strs"])
                );
            }
            browser.click(&format!("input[name=list-item][value={kind}]"));
            browser.wait_for(&format!(
                "return document.querySelector('#variable-name').value === {}",
                json!(name)
            ));
            browser.wait_for_words(example);
            if place == 0 {
                browser.take_picture(if dark {
                    "new-list-variable-dark"
                } else {
                    "new-list-variable"
                });
            }
            browser.press("Make it");
            browser.until("the list variable is saved", || {
                let saved = browser.saved(&id);
                let made = saved["variables"].as_array().cloned().unwrap_or_default();
                made.iter()
                    .any(|made| made["name"] == name && made["type"] == kind)
            });
        }
        browser.wait_for("return Blockly.getMainWorkspace().getFlyout().getWorkspace().getTopBlocks().length === 6");
        // Each has its own block, "set" starts with an empty space, and "change by" isn't there.
        assert_eq!(
            drawer(&browser),
            json!([
                ["zonk_print", null, null, null],
                ["zonk_log", null, null, null],
                ["variables_get", "bools", "ListOfBoolean", null],
                ["variables_get", "nums", "ListOfNumber", null],
                ["variables_get", "strs", "ListOfString", null],
                ["variables_set", "bools", "ListOfBoolean", null],
            ])
        );
        let found = browser.run(
            "const flyout = Blockly.getMainWorkspace().getFlyout().getWorkspace();
             const constants = flyout.getRenderer().getConstants();
             const blocks = flyout.getTopBlocks(true).filter((block) => block.getField('VAR'));
             const tip = (block) => Blockly.Tooltip.getTooltipOfObject(block);
             return {
                shapes: blocks.map((block) => constants.shapeFor(block.outputConnection ?? block.getInput('VALUE').connection).type === constants.SHAPES.LIST),
                tips: blocks.map(tip),
             };",
        );
        assert_eq!(found["shapes"], json!([true, true, true, true]));
        assert_eq!(
            found["tips"],
            json!([
                "bools is a list of booleans variable.",
                "nums is a list of numbers variable.",
                "strs is a list of strings variable.",
                "bools is a list of booleans variable. Put a list of booleans in it.",
            ])
        );
        browser.take_picture(if dark {
            "list-variables-drawer-dark"
        } else {
            "list-variables-drawer"
        });
        // Opened again, each is still a list of its type, and nothing is called damaged.
        browser.reopen(&id);
        let kept = browser.run(
            "return Blockly.getMainWorkspace().getVariableMap().getAllVariables()
                .map((variable) => [variable.getName(), variable.getType()]).sort();",
        );
        assert_eq!(
            kept,
            json!([
                ["bools", "ListOfBoolean"],
                ["nums", "ListOfNumber"],
                ["strs", "ListOfString"]
            ])
        );
        assert_eq!(
            browser
                .run("return document.body.innerText.includes('Part of this project is damaged');"),
            json!(false)
        );
    }
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn picking_a_list_variable_in_set_empties_its_space() {
    let browser = Browser::logged_in();
    let mut whole = started(&[json!({
        "type": "variables_set", "id": "set", "fields": { "VAR": { "id": "n" } },
        "inputs": { "VALUE": { "shadow": { "type": "zonk_number", "id": "box", "fields": { "NUM": 0 } } } },
    })]);
    whole["variables"] = json!([
        { "name": "count", "id": "n", "type": "Number" },
        { "name": "nums", "id": "ln", "type": "ListOfNumber" },
    ]);
    browser.open_project("Pick a list", &whole);
    assert_eq!(set_space(&browser, "set")[0], "zonk_number");
    browser.run("Blockly.getMainWorkspace().getBlockById('set').getField('VAR').setValue('ln');");
    assert_eq!(
        set_space(&browser, "set"),
        json!([null, null, null, ["ListOfNumber"]])
    );
    // Back to a number, the typing box comes back.
    browser.run("Blockly.getMainWorkspace().getBlockById('set').getField('VAR').setValue('n');");
    assert_eq!(set_space(&browser, "set")[0], "zonk_number");
}

/// A project with a list variable of each item type, and these loose blocks.
fn with_lists(loose: &[Json]) -> Json {
    let mut whole = started(&[
        json!({ "type": "variables_set", "id": "set", "fields": { "VAR": { "id": "ln" } } }),
    ]);
    whole["blocks"]["blocks"]
        .as_array_mut()
        .unwrap()
        .extend(loose.iter().cloned());
    whole["variables"] = json!([
        { "name": "nums", "id": "ln", "type": "ListOfNumber" },
        { "name": "strs", "id": "ls", "type": "ListOfString" },
        { "name": "bools", "id": "lb", "type": "ListOfBoolean" },
    ]);
    whole
}

/// A loose block at a place of its own.
fn placed(mut block: Json, x: i64, y: i64) -> Json {
    block["x"] = json!(x);
    block["y"] = json!(y);
    block
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_list_has_a_shape_of_its_own_whatever_its_items_are() {
    let join = json!({ "type": "zonk_join", "id": "join", "inputs": {
        "A": { "shadow": text("ja", "ice") }, "B": { "shadow": text("jb", "cream") } } });
    let whole = with_lists(&[
        placed(variable("nums", "ln"), 400, 40),
        placed(variable("strs", "ls"), 400, 100),
        placed(variable("bools", "lb"), 400, 160),
        placed(
            json!({ "type": "zonk_number", "id": "n", "fields": { "NUM": 7 } }),
            400,
            220,
        ),
        placed(
            json!({ "type": "zonk_boolean", "id": "b", "fields": { "BOOL": "true" } }),
            400,
            280,
        ),
        placed(join, 400, 340),
    ]);
    for dark in [false, true] {
        let browser = Browser::logged_in_with(dark);
        browser.open_project("List shapes", &whole);
        let found = browser.run(
            "const ws = Blockly.getMainWorkspace();
             const constants = ws.getRenderer().getConstants();
             const names = { [constants.SHAPES.HEXAGONAL]: 'six-sided', [constants.SHAPES.ROUND]: 'round',
                             [constants.SHAPES.SQUARE]: 'square', [constants.SHAPES.LIST]: 'cut corners' };
             const shape = (connection) => names[constants.shapeFor(connection).type];
             const block = (id) => ws.getBlockById(id);
             const outline = (id) => block(id).pathObject.svgPath.getAttribute('d');
             const box = (id) => block(id).pathObject.svgPath.getBoundingClientRect();
             return {
                lists: ['nums', 'strs', 'bools'].map((id) => shape(block(id).outputConnection)),
                space: shape(block('set').getInput('VALUE').connection),
                others: ['n', 'b', 'join'].map((id) => shape(block(id).outputConnection)),
                kinds: new Set(Object.values(constants.SHAPES)).size === Object.values(constants.SHAPES).length,
                // A list's outline is all straight lines. The others' have curves or points.
                curved: ['nums', 'n', 'join'].map((id) => /[aAcCsS]/.test(outline(id))),
                same: outline('nums') === outline('strs'),
                differs: [outline('n'), outline('b'), outline('join')].every((other) => other !== outline('nums')),
                sizes: ['nums', 'set'].map((id) => [box(id).width, box(id).height].every(Number.isFinite)),
             };",
        );
        assert_eq!(
            found,
            json!({
                "lists": ["cut corners", "cut corners", "cut corners"],
                "space": "cut corners",
                "others": ["round", "six-sided", "square"],
                "kinds": true,
                "curved": [false, true, true],
                "same": false,
                "differs": true,
                "sizes": [true, true],
            })
        );
        browser.take_picture(if dark {
            "list-shapes-dark"
        } else {
            "list-shapes"
        });
    }
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_list_of_other_items_does_not_fit_and_says_why() {
    let browser = Browser::logged_in();
    let whole = with_lists(&[
        placed(variable("strs", "ls"), 400, 160),
        placed(
            json!({ "type": "zonk_number", "id": "n", "fields": { "NUM": 7 } }),
            400,
            240,
        ),
        placed(variable("nums", "ln"), 400, 320),
    ]);
    browser.open_project("Wrong list", &whole);
    drop_into(&browser, "strs", "set", "VALUE");
    browser.wait_for_words(
        "That space needs a list of numbers, and this block gives a list of strings.",
    );
    browser.take_picture("list-refused");
    assert_eq!(parent_of(&browser, "strs"), Json::Null);
    drop_into(&browser, "n", "set", "VALUE");
    browser.wait_for_words("That space needs a list of numbers, and this block gives a number.");
    assert_eq!(parent_of(&browser, "n"), Json::Null);
    drop_into(&browser, "nums", "set", "VALUE");
    browser.wait_for(
        "return Blockly.getMainWorkspace().getBlockById('nums').getParent()?.id === 'set'",
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_block_of_the_wrong_type_does_not_fit_and_says_why() {
    let browser = Browser::logged_in();
    let mut whole = started(&[crate::wait("w", 1.0)]);
    let loose = [
        json!({ "type": "zonk_text", "id": "loose", "x": 400, "y": 240, "fields": { "TEXT": "5" } }),
        json!({ "type": "zonk_length", "id": "len", "x": 400, "y": 320, "inputs": {
            "TEXT": { "shadow": text("lt", "hello") } } }),
    ];
    whole["blocks"]["blocks"]
        .as_array_mut()
        .unwrap()
        .extend(loose);
    let id = browser.open_project("Wrong", &whole);
    drop_into(&browser, "loose", "w", "SECONDS");
    browser.wait_for_words("That space needs a number, and this block gives a string.");
    browser.take_picture("refused");
    assert_eq!(parent_of(&browser, "loose"), Json::Null);
    drop_into(&browser, "len", "w", "SECONDS");
    browser
        .wait_for("return Blockly.getMainWorkspace().getBlockById('len').getParent()?.id === 'w'");
    browser.until("the fitting block is saved in its space", || {
        browser.saved(&id)["blocks"]["blocks"][0]["next"]["block"]["inputs"]["SECONDS"]["block"]["id"]
            == "len"
    });
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn both_sides_of_a_comparison_have_the_same_type() {
    let browser = Browser::logged_in();
    let number =
        |id: &str| json!({ "shadow": { "type": "zonk_number", "id": id, "fields": { "NUM": 0 } } });
    let compare = |id: &str, op: &str| {
        json!({ "type": "zonk_compare", "id": id,
        "fields": { "OP": op }, "inputs": { "A": number(&format!("{id}a")), "B": number(&format!("{id}b")) } })
    };
    let log = |id: &str, inside: Json| json!({ "type": "zonk_log", "id": id, "inputs": { "TEXT": { "block": inside } } });
    let mut whole = started(&[log("l1", compare("same", "equal"))]);
    // On its own, so the nearest space that would take a boolean is the comparison's own.
    let mut order = compare("order", "less_or_equal");
    order["x"] = json!(400);
    order["y"] = json!(300);
    let loose = [
        order,
        json!({ "type": "variables_get", "id": "answer", "x": 700, "y": 100, "fields": { "VAR": { "id": "s" } } }),
        json!({ "type": "zonk_number", "id": "seven", "x": 700, "y": 180, "fields": { "NUM": 7 } }),
        json!({ "type": "zonk_boolean", "id": "yes", "x": 700, "y": 260, "fields": { "BOOL": "true" } }),
    ];
    whole["blocks"]["blocks"]
        .as_array_mut()
        .unwrap()
        .extend(loose);
    whole["variables"] = json!([{ "name": "answer", "id": "s", "type": "String" }]);
    let id = browser.open_project("Compare", &whole);
    drop_into(&browser, "answer", "same", "A");
    browser.wait_for(
        "return Blockly.getMainWorkspace().getBlockById('answer').getParent()?.id === 'same'",
    );
    browser.wait_for(
        "return Blockly.getMainWorkspace().getBlockById('same').getInputTargetBlock('B').type === 'zonk_text'",
    );
    drop_into(&browser, "seven", "same", "B");
    browser.wait_for_words(
        "Both sides need the same type. The other side is a string, and this block gives a number.",
    );
    assert_eq!(parent_of(&browser, "seven"), Json::Null);
    drop_into(&browser, "yes", "order", "A");
    browser.wait_for_words(
        "<, ≤, ≥ and > only put numbers or strings in order. Use = or ≠ to compare booleans.",
    );
    assert_eq!(parent_of(&browser, "yes"), Json::Null);
    browser.until("the string's typing box is saved", || {
        let saved = browser.saved(&id);
        let same = &saved["blocks"]["blocks"][0]["next"]["block"]["inputs"]["TEXT"]["block"];
        same["inputs"]["B"]["shadow"]["type"] == "zonk_text"
    });
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn an_old_project_opens_with_misfits_moved_out_beside_their_place() {
    let browser = Browser::logged_in();
    let wait = json!({ "type": "zonk_wait", "id": "w", "inputs": {
        "SECONDS": { "block": text("five", "5"),
                     "shadow": { "type": "zonk_number", "id": "ws", "fields": { "NUM": 1 } } } } });
    let set = json!({ "type": "variables_set", "id": "s", "fields": { "VAR": { "id": "v" } },
        "inputs": { "VALUE": { "shadow": { "type": "zonk_number", "id": "vs", "fields": { "NUM": 3 } } } } });
    let mut old = started(&[wait, set]);
    old["variables"] = json!([{ "name": "score", "id": "v", "type": "" }]);
    let id = browser.open_project("Old", &old);
    browser.wait_for_words("Zonk checks types now");
    assert!(
        !browser
            .run("return document.body.innerText")
            .as_str()
            .unwrap()
            .contains("damaged")
    );
    let placed = browser.run(
        "const ws = Blockly.getMainWorkspace();
         const moved = ws.getBlockById('five');
         const wait = ws.getBlockById('w');
         const [m, w] = [moved.getRelativeToSurfaceXY(), wait.getRelativeToSurfaceXY()];
         return {
            loose: moved.getParent() === null,
            beside: m.x > w.x + wait.getHeightWidth().width && Math.abs(m.y - w.y) < 5,
            note: moved.getCommentText(),
            noteBelow: (() => {
               const bubble = moved.getIcon(Blockly.icons.IconType.COMMENT).getBubbleLocation();
               return bubble.y > m.y + moved.getHeightWidth().height && Math.abs(bubble.x - m.x) < 5;
            })(),
            empty: wait.getInputTargetBlock('SECONDS'),
            type: ws.getVariableMap().getVariableById('v').getType(),
         };",
    );
    assert_eq!(placed["loose"], true);
    assert_eq!(placed["beside"], true, "{placed}");
    assert_eq!(placed["noteBelow"], true, "{placed}");
    assert!(
        placed["note"]
            .as_str()
            .unwrap()
            .starts_with("I moved this block here")
    );
    assert_eq!(placed["empty"], Json::Null);
    assert_eq!(placed["type"], "Number");
    browser.take_picture("upgraded");
    browser.run("Blockly.getMainWorkspace().getBlockById('five').moveBy(10, 10)");
    browser.until("the upgraded project is saved after a change", || {
        let saved = browser.saved(&id);
        saved["variables"][0]["type"] == "Number"
            && saved["blocks"]["blocks"][0]["next"]["block"]["inputs"]["SECONDS"].is_null()
    });
    browser.press("ZONK!");
    browser.wait_for_words("This block has an empty space. Fill it in, then try again.");
    let fitting = browser.open_project("New", &started(&[crate::wait("w", 1.0)]));
    browser.wait_for_words("New");
    assert!(
        !browser
            .run("return document.body.innerText")
            .as_str()
            .unwrap()
            .contains("checks types")
    );
    assert!(!fitting.as_str().is_empty());
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn what_goes_with_each_type_needs_no_blockly() {
    let browser = Browser::open(Access::Open, false);
    browser.go("/status");
    browser.wait_for_words("Nothing is running.");
    let found = browser.run(
        r#"const { LISTS, SHADOWS, TYPES, inOrder, isList, itemOf, listOf, nameOf, namesOf } = await import('/editor/type-list.js');
           const { noteFor } = await import('/editor/upgrade.js');
           return {
             blockly: typeof globalThis.Blockly,
             types: TYPES.map(({ type }) => [type, nameOf(type), SHADOWS[type].type]),
             order: ['equal', 'not_equal', 'less'].map(inOrder),
             note: noteFor(['String'], 'Boolean'),
             lists: LISTS.map(({ type }) => [type, nameOf(type), itemOf(type), listOf(itemOf(type)) === type, isList(type), type in SHADOWS]),
             notLists: [isList('Number'), itemOf('String'), listOf('ListOfNumber')],
             names: [namesOf(['Number']), namesOf(['Number', 'String']), namesOf(LISTS.map(({ type }) => type)),
                     namesOf(['ListOfString']), namesOf(['ListOfNumber', 'ListOfString'])],
             listNote: noteFor(['ListOfNumber'], 'ListOfString'),
           };"#,
    );
    assert_eq!(found["blockly"], "undefined");
    assert_eq!(
        found["types"],
        json!([
            ["Number", "number", "zonk_number"],
            ["String", "string", "zonk_text"],
            ["Boolean", "boolean", "zonk_boolean"],
        ])
    );
    assert_eq!(found["order"], json!([false, false, true]));
    assert_eq!(
        found["lists"],
        json!([
            [
                "ListOfNumber",
                "list of numbers",
                "Number",
                true,
                true,
                false
            ],
            [
                "ListOfString",
                "list of strings",
                "String",
                true,
                true,
                false
            ],
            [
                "ListOfBoolean",
                "list of booleans",
                "Boolean",
                true,
                true,
                false
            ],
        ])
    );
    assert_eq!(found["notLists"], json!([false, null, null]));
    assert_eq!(
        found["names"],
        json!([
            "a number",
            "a number or a string",
            "a list",
            "a list of strings",
            "a list of numbers or a list of strings",
        ])
    );
    let list_note = found["listNote"].as_str().unwrap();
    assert!(
        list_note.contains("gives a list of strings")
            && list_note.contains("needs a list of numbers"),
        "{list_note}"
    );
    let note = found["note"].as_str().unwrap();
    assert!(
        note.contains("gives a boolean") && note.contains("a string"),
        "{note}"
    );
}

/// What a "set" block's space holds: the kind of typing box, its value, the choices it offers,
/// and what the space takes.
fn set_space(browser: &Browser, block: &str) -> Json {
    browser.run(&format!(
        "const block = Blockly.getMainWorkspace().getBlockById({});
         const space = block.getInput('VALUE');
         const inside = space.connection.targetBlock();
         const field = inside?.inputList.flatMap((input) => input.fieldRow).find((field) => field.name);
         return [inside?.type ?? null, field?.getValue() ?? null,
                 field?.getOptions?.(false).map(([words]) => words) ?? null, space.connection.getCheck()];",
        json!(block)
    ))
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn picking_a_boolean_variable_in_set_offers_true_or_false() {
    let browser = Browser::logged_in();
    let set = json!({ "type": "variables_set", "id": "set", "fields": { "VAR": { "id": "n" } },
        "inputs": { "VALUE": { "shadow": { "type": "zonk_number", "id": "ns", "fields": { "NUM": 3 } } } } });
    let mut project = started(&[set]);
    project["variables"] = json!([
        { "name": "count", "id": "n", "type": "Number" },
        { "name": "ready", "id": "b", "type": "Boolean" },
        { "name": "word", "id": "s", "type": "String" },
    ]);
    browser.open_project("Flags", &project);
    assert_eq!(
        set_space(&browser, "set"),
        json!(["zonk_number", 3, null, ["Number"]])
    );
    browser.run("Blockly.getMainWorkspace().getBlockById('set').getField('VAR').setValue('b')");
    assert_eq!(
        set_space(&browser, "set"),
        json!(["zonk_boolean", "true", ["true", "false"], ["Boolean"]])
    );
    // Every change of type works, not only to a boolean, and the editor keeps working.
    browser.run("Blockly.getMainWorkspace().getBlockById('set').getField('VAR').setValue('s')");
    assert_eq!(
        set_space(&browser, "set"),
        json!(["zonk_text", "", null, ["String"]])
    );
    browser.run("Blockly.getMainWorkspace().getBlockById('set').getField('VAR').setValue('n')");
    assert_eq!(
        set_space(&browser, "set"),
        json!(["zonk_number", 0, null, ["Number"]])
    );
    // A block put in the space stays, if it fits the new type.
    browser.run(
        "const ws = Blockly.getMainWorkspace();
         const yes = ws.newBlock('zonk_boolean'); yes.initSvg(); yes.render();
         ws.getBlockById('set').getField('VAR').setValue('b');
         ws.getBlockById('set').getInput('VALUE').connection.connect(yes.outputConnection);
         ws.getBlockById('set').getField('VAR').setValue('n');",
    );
    assert_eq!(
        set_space(&browser, "set"),
        json!(["zonk_number", 0, null, ["Number"]])
    );
    assert_eq!(
        browser.run("return Blockly.getMainWorkspace().getBlocksByType('zonk_boolean', false).filter((block) => !block.isShadow()).map((block) => block.getParent()?.id ?? null)"),
        json!([null]),
        "a boolean that doesn't fit a number variable is put beside the block"
    );
}
