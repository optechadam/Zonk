//! Functions: making one, using it, changing it, deleting it, and stepping through it.

use serde_json::{Value as Json, json};

use crate::{browser::Browser, debugging::right_click, number, started};

const CTRL: &str = "\u{e009}";

/// A project's list with one function: its inputs as `(id, name, type)`, and what it gives back.
fn function(id: &str, name: &str, inputs: &[(&str, &str, &str)], gives: Option<&str>) -> Json {
    let inputs: Vec<Json> = inputs
        .iter()
        .map(|(id, name, kind)| json!({ "id": id, "name": name, "type": kind }))
        .collect();
    json!({ "id": id, "name": name, "inputs": inputs, "gives": gives })
}

/// A function block with these blocks under it.
fn define(function: &str, below: &[Json]) -> Json {
    let mut stack = started(below)["blocks"]["blocks"][0].clone();
    stack["type"] = json!("zonk_function");
    stack["id"] = json!(format!("def-{function}"));
    stack["fields"] = json!({ "FUNCTION": function });
    stack["x"] = json!(40);
    stack["y"] = json!(400);
    stack
}

fn print(id: &str, inside: Json) -> Json {
    json!({ "type": "zonk_print", "id": id, "inputs": { "TEXT": { "block": inside } } })
}

fn input(id: &str, input: &str) -> Json {
    json!({ "type": "zonk_input", "id": id, "fields": { "INPUT": input } })
}

fn text(id: &str, words: &str) -> Json {
    json!({ "type": "zonk_text", "id": id, "fields": { "TEXT": words } })
}

/// A project with these stacks and functions.
fn project(mut stacks: Json, functions: &[Json], more: &[Json]) -> Json {
    let list = stacks["blocks"]["blocks"].as_array_mut().unwrap();
    list.extend(more.iter().cloned());
    stacks["zonk_functions"] = json!(functions);
    stacks
}

fn functions(browser: &Browser, id: &zonk_store::ProjectId) -> Json {
    browser.saved(id)["zonk_functions"].clone()
}

fn count(browser: &Browser, kind: &str) -> i64 {
    browser
        .run(&format!(
            "return Blockly.getMainWorkspace().getAllBlocks(false).filter((block) => block.type === {}).length;",
            json!(kind)
        ))
        .as_i64()
        .unwrap()
}

/// What a block says, as the debugger and screen readers would read it.
fn words(browser: &Browser, id: &str) -> String {
    browser
        .run(&format!(
            "return Blockly.getMainWorkspace().getBlockById({}).toString();",
            json!(id)
        ))
        .as_str()
        .unwrap()
        .to_owned()
}

/// The pieces on a function block, in order: each input's name and type, then `["gives", type]`
/// for what it gives back. A piece without the shape of its type's blocks, the block's color and
/// outline, or the block's word color, or with words outside its outline, is named instead.
fn pieces(browser: &Browser, id: &str) -> Json {
    browser.run(&format!(
        "const block = Blockly.getMainWorkspace().getBlockById({});
         const constants = block.workspace.getRenderer().getConstants();
         Blockly.Events.disable();
         const shapes = {{}};
         for (const [type, kind] of [['Number', 'zonk_number'], ['String', 'zonk_text'], ['Boolean', 'zonk_boolean']]) {{
             const probe = block.workspace.newBlock(kind);
             shapes[type] = constants.shapeFor(probe.outputConnection).type;
             probe.dispose();
         }}
         Blockly.Events.enable();
         const wordColor = getComputedStyle(block.getField('FUNCTION').getSvgRoot().querySelector('text')).fill;
         const top = block.getInput('TOP').fieldRow;
         return top.filter((field) => field.zonkType).map((field) => {{
             const outline = field.getSvgRoot().querySelector('.zonk-piece');
             const words = field.getSvgRoot().querySelector('text');
             const [around, inside] = [outline.getBoundingClientRect(), words.getBoundingClientRect()];
             const name = field.name === 'GIVES_PIECE' ? 'gives' : field.getText();
             if (name === 'gives' && top[top.indexOf(field) - 1]?.getText() !== 'gives') return 'no gives before it';
             if (field.zonkShape().type !== shapes[field.zonkType]) return `${{name}} has the wrong shape`;
             if (outline.getAttribute('fill') !== block.style.colourPrimary) return `${{name}} has the wrong color`;
             if (outline.getAttribute('stroke') !== block.style.colourTertiary) return `${{name}} has the wrong outline`;
             if (getComputedStyle(words).fill !== wordColor) return `${{name}} has the wrong word color`;
             if (inside.left < around.left || inside.right > around.right || inside.top < around.top
                 || inside.bottom > around.bottom) return `${{name}}'s words stick out`;
             return [name, {{ Number: 'number', String: 'string', Boolean: 'boolean' }}[field.zonkType]];
         }});",
        json!(id)
    ))
}

fn set_value(browser: &Browser, selector: &str, value: &str) {
    browser.run(&format!(
        "const box = document.querySelector({}); box.value = {}; box.dispatchEvent(new Event('input'));",
        json!(selector),
        json!(value)
    ));
}

/// Presses the drawer's "Make a function" button.
fn make_a_function(browser: &Browser) {
    let button = browser.run(
        "const box = document.querySelector('.blocklyFlyoutButton').getBoundingClientRect();
         return [Math.round(box.left + 20), Math.round(box.top + 20)];",
    );
    let button = (button[0].as_i64().unwrap(), button[1].as_i64().unwrap());
    browser.drag(button, button);
    browser.wait_for("return !!document.querySelector('#function-name')");
}

fn undo(browser: &Browser) {
    browser.undo(false);
}

fn redo(browser: &Browser) {
    browser.undo(true);
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn make_a_function_puts_its_block_out_and_its_blocks_in_the_drawer() {
    for dark in [false, true] {
        let browser = Browser::logged_in_with(dark);
        let id = browser.open_project("Blinker", &started(&[]));
        browser.open_drawer("Functions");
        make_a_function(&browser);
        // A name is needed, and inputs need names that differ.
        browser.press("Make it");
        browser.wait_for_words("Type a name for the function first.");
        browser.type_in("#function-name", "average");
        for _ in 0..2 {
            browser.press("Add an input");
        }
        assert_eq!(
            browser.run("return [...document.querySelectorAll('.function-input > input')].map((box) => box.value);"),
            json!(["num", "num2"]),
            "each input starts with a name for its type"
        );
        set_value(&browser, "#input-name-2", "Num");
        browser.press("Make it");
        browser.wait_for_words("Two inputs are called Num. Give each one its own name.");
        set_value(&browser, "#input-name-1", "a");
        set_value(&browser, "#input-name-2", "b");
        browser.click("input[name=function-gives][value=Number]");
        browser.take_picture(if dark {
            "function-dialog-dark"
        } else {
            "function-dialog"
        });
        browser.press("Make it");
        browser.until("the function is saved", || {
            functions(&browser, &id)[0]["name"] == "average"
        });
        let made = functions(&browser, &id)[0].clone();
        assert_eq!(made["gives"], "Number");
        let inputs: Vec<_> = made["inputs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|input| (input["name"].clone(), input["type"].clone()))
            .collect();
        assert_eq!(
            inputs,
            [(json!("a"), json!("Number")), (json!("b"), json!("Number"))]
        );
        // Its function block is in view beside the drawer, and the drawer has the block that
        // uses it.
        assert_eq!(count(&browser, "zonk_function"), 1);
        let beside = browser.run(
            "const block = Blockly.getMainWorkspace().getAllBlocks(false).find((block) => block.type === 'zonk_function');
             const drawer = document.querySelector('.blocklyFlyout').getBoundingClientRect();
             const box = block.pathObject.svgPath.getBoundingClientRect();
             const area = document.querySelector('#blocks').getBoundingClientRect();
             return [box.left >= drawer.right, box.right <= area.right, box.top >= area.top];",
        );
        assert_eq!(beside, json!([true, true, true]), "left, right and top");
        let define = browser.run("return Blockly.getMainWorkspace().getAllBlocks(false).find((block) => block.type === 'zonk_function').id;");
        assert_eq!(
            pieces(&browser, define.as_str().unwrap()),
            json!([["a", "number"], ["b", "number"], ["gives", "number"]])
        );
        let drawer = browser.wait_for(
            "const flyout = Blockly.getMainWorkspace().getFlyout();
             return flyout.isVisible() && flyout.getWorkspace().getTopBlocks(true).map((block) => block.type);",
        );
        assert_eq!(
            drawer,
            json!([
                "zonk_call_value",
                "zonk_call",
                "zonk_input",
                "zonk_input",
                "zonk_set_input",
                "zonk_change_input",
                "zonk_return_value"
            ])
        );
        // The blocks that use it say "call", so they don't look like the label above them. One
        // is in a stack and ignores the answer.
        let call = browser.run(
            "return Blockly.getMainWorkspace().getFlyout().getWorkspace().getTopBlocks(true)[0].toString();",
        );
        assert_eq!(call, json!("call average a 0 b 0"));
        browser.take_picture(if dark {
            "function-drawer-dark"
        } else {
            "function-drawer"
        });
        // A second function can't have the same name.
        make_a_function(&browser);
        browser.type_in("#function-name", "Average");
        browser.press("Make it");
        browser.wait_for_words("You already have a function called Average. Try another name.");
        browser.press("Cancel");
        // One Undo takes the function and its block away.
        undo(&browser);
        browser.until("the function is gone", || {
            functions(&browser, &id).is_null()
        });
        assert_eq!(count(&browser, "zonk_function"), 0);
        redo(&browser);
        browser.until("the function is back", || {
            functions(&browser, &id)[0]["name"] == "average"
        });
        assert_eq!(count(&browser, "zonk_function"), 1);
    }
}

/// `average` gives back (a + b) ÷ 2, and the started stack prints `average a (3) b (4)`.
fn averaging() -> Json {
    let half = json!({
        "type": "zonk_math", "id": "half", "fields": { "OP": "divide" },
        "inputs": {
            "A": { "block": {
                "type": "zonk_math", "id": "sum", "fields": { "OP": "plus" },
                "inputs": { "A": { "block": input("in-a", "a") }, "B": { "block": input("in-b", "b") } },
            } },
            "B": number("two", 2.0),
        },
    });
    let give = json!({ "type": "zonk_return_value", "id": "give", "inputs": { "VALUE": { "block": half } } });
    let call = json!({
        "type": "zonk_call_value", "id": "call", "fields": { "FUNCTION": "avg" },
        "inputs": { "IN_a": number("three", 3.0), "IN_b": number("four", 4.0) },
    });
    // The same function in a stack, where its answer is ignored.
    let ignored = json!({
        "type": "zonk_call", "id": "ignored", "fields": { "FUNCTION": "avg" },
        "inputs": { "IN_a": number("one", 1.0), "IN_b": number("five", 5.0) },
    });
    project(
        started(&[ignored, print("print", call)]),
        &[function(
            "avg",
            "average",
            &[("a", "a", "Number"), ("b", "b", "Number")],
            Some("Number"),
        )],
        &[define("avg", &[give])],
    )
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_function_block_shows_each_input_and_its_answer_in_the_shape_of_its_type() {
    for dark in [false, true] {
        let look = if dark { "dark" } else { "light" };
        let browser = Browser::logged_in_with(dark);
        let inputs = [
            ("n", "count", "Number"),
            ("s", "word", "String"),
            ("b", "ready", "Boolean"),
        ];
        let mut main = define("main", &[]);
        main["y"] = json!(240);
        browser.open_project(
            "Pieces",
            &project(
                started(&[]),
                &[
                    function("check", "check", &inputs, Some("Boolean")),
                    function("main", "main", &[], None),
                ],
                &[define("check", &[]), main],
            ),
        );
        assert_eq!(
            pieces(&browser, "def-check"),
            json!([
                ["count", "number"],
                ["word", "string"],
                ["ready", "boolean"],
                ["gives", "boolean"]
            ])
        );
        // A function with no inputs that gives nothing back is only its name.
        assert_eq!(pieces(&browser, "def-main"), json!([]));
        assert_eq!(words(&browser, "def-main"), "function main");
        // The pieces fit on the block's one row.
        assert_eq!(
            browser.run(
                "const height = (id) => Blockly.getMainWorkspace().getBlockById(id).getHeightWidth().height;
                 return height('def-check') === height('def-main');"
            ),
            json!(true)
        );
        browser.take_picture(&format!("function-pieces-{look}"));
    }
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_function_runs_and_gives_back_its_answer() {
    let browser = Browser::logged_in();
    let id = browser.open_project("Average", &averaging());
    // It opens as it was saved: nothing is added or called damaged.
    assert_eq!(words(&browser, "call"), "call average a 3 b 4");
    assert_eq!(words(&browser, "ignored"), "call average a 1 b 5");
    assert_eq!(
        browser.run(
            "const block = Blockly.getMainWorkspace().getBlockById('ignored'); return [!!block.outputConnection, !!block.previousConnection];"
        ),
        json!([false, true]),
        "a call in a stack has no output, even for a function that gives one"
    );
    assert_eq!(
        words(&browser, "def-avg"),
        "function average a b gives number"
    );
    assert_eq!(
        browser.run(
            "return Blockly.getMainWorkspace().getBlockById('call').outputConnection.getCheck();"
        ),
        json!(["Number"])
    );
    assert_eq!(
        browser.run("return Blockly.getMainWorkspace().getBlockById('give').getInput('VALUE').connection.getCheck();"),
        json!(["Number"])
    );
    let damaged =
        browser.run("return document.body.innerText.includes('Part of this project is damaged');");
    assert_eq!(damaged, json!(false));
    assert_eq!(functions(&browser, &id)[0]["name"], "average");
    browser.click("#run");
    browser.wait_for(
        "return [...document.querySelectorAll('#console-panel .console li')].some((line) => line.textContent === '3.5')",
    );
    // A block that doesn't fit is refused with the reason.
    assert_eq!(
        browser.run(
            "const workspace = Blockly.getMainWorkspace();
             const call = workspace.getBlockById('call');
             const words = Blockly.serialization.blocks.append({ type: 'zonk_text', fields: { TEXT: 'x' } }, workspace);
             return workspace.connectionChecker.canConnect(call.getInput('IN_a').connection, words.outputConnection, false);"
        ),
        json!(false)
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_function_takes_a_list_and_gives_one_back() {
    for dark in [false, true] {
        let browser = Browser::logged_in_with(dark);
        let id = browser.open_project("Lists in", &started(&[]));
        browser.open_drawer("Functions");
        make_a_function(&browser);
        browser.type_in("#function-name", "same");
        browser.press("Add an input");
        // "list" is one choice. Picking it opens a second row, with numbers picked.
        const SHOWN: &str = "return [...document.querySelectorAll('.list-items')].map((row) => row.getClientRects().length > 0);";
        let offered = browser.run(
            "const words = (name) => [...document.querySelectorAll(`input[name=${name}]`)].map((choice) => choice.closest('label').textContent);
             return [words('input-type-1'), words('function-gives')];",
        );
        assert_eq!(
            offered,
            json!([
                ["number", "string", "boolean", "list"],
                ["nothing", "number", "string", "boolean", "list"]
            ])
        );
        assert_eq!(browser.run(SHOWN), json!([false, false]));
        browser.click("input[name=input-type-1][value=List]");
        assert_eq!(browser.run(SHOWN), json!([true, false]));
        browser.wait_for("return document.querySelector('#input-name-1').value === 'nums'");
        browser.click("input[name=input-list-item-1][value=ListOfString]");
        browser.wait_for("return document.querySelector('#input-name-1').value === 'strs'");
        // Another type closes the row, and "list" opens it again with what was picked.
        browser.click("input[name=input-type-1][value=Boolean]");
        assert_eq!(browser.run(SHOWN), json!([false, false]));
        browser.click("input[name=input-type-1][value=List]");
        browser.wait_for("return document.querySelector('#input-name-1').value === 'strs'");
        browser.click("input[name=function-gives][value=List]");
        assert_eq!(browser.run(SHOWN), json!([true, true]));
        browser.click("input[name=function-gives-item][value=ListOfString]");
        browser.take_picture(if dark {
            "list-function-dialog-dark"
        } else {
            "list-function-dialog"
        });
        browser.press("Make it");
        browser.until("the function is saved", || {
            functions(&browser, &id)[0]["name"] == "same"
        });
        let made = functions(&browser, &id)[0].clone();
        assert_eq!(made["gives"], "ListOfString");
        assert_eq!(made["inputs"][0]["type"], "ListOfString");
        assert_eq!(made["inputs"][0]["name"], "strs");
        let found = browser.run(
            "const workspace = Blockly.getMainWorkspace();
             const define = workspace.getAllBlocks(false).find((block) => block.type === 'zonk_function');
             const constants = workspace.getRenderer().getConstants();
             const pieces = define.getInput('TOP').fieldRow.filter((field) => field.zonkType);
             return {
                words: define.toString(),
                pieces: pieces.map((field) => [field.zonkType, field.zonkShape().type === constants.SHAPES.LIST]),
             };",
        );
        assert_eq!(
            found,
            json!({
                "words": "function same strs gives list of strings",
                "pieces": [["ListOfString", true], ["ListOfString", true]],
            })
        );
        // The drawer's blocks for it: the calls take a list in an empty space, and so does
        // "give back".
        let offered = browser.wait_for(
            "const flyout = Blockly.getMainWorkspace().getFlyout().getWorkspace();
             const blocks = flyout.getTopBlocks(true);
             if (!blocks.some((block) => block.type === 'zonk_return_value')) return null;
             const space = (block) => block.inputList.find((input) => input.connection?.type === Blockly.ConnectionType.INPUT_VALUE);
             return blocks.map((block) => [block.type, block.outputConnection?.getCheck() ?? null,
                space(block)?.connection.getCheck() ?? null, space(block)?.connection.targetBlock()?.type ?? null]);",
        );
        let list = json!(["ListOfString"]);
        assert_eq!(
            offered,
            json!([
                ["zonk_call_value", list, list, null],
                ["zonk_call", null, list, null],
                ["zonk_input", list, null, null],
                ["zonk_set_input", null, list, null],
                // In the drawer, "give back" isn't in a function yet, so it takes anything.
                ["zonk_return_value", null, null, null],
            ])
        );
        browser.take_picture(if dark {
            "list-function-dark"
        } else {
            "list-function"
        });
    }
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_function_called_with_a_list_runs() {
    let browser = Browser::logged_in();
    let give = json!({ "type": "zonk_return_value", "id": "give", "inputs": { "VALUE": { "block": input("in", "l") } } });
    let words =
        json!({ "type": "variables_get", "id": "words", "fields": { "VAR": { "id": "ls" } } });
    let call = json!({
        "type": "zonk_call_value", "id": "call", "fields": { "FUNCTION": "same" },
        "inputs": { "IN_l": { "block": words } },
    });
    let mut whole = project(
        started(&[print("print", call)]),
        &[function(
            "same",
            "same",
            &[("l", "strs", "ListOfString")],
            Some("ListOfString"),
        )],
        &[define("same", &[give])],
    );
    whole["variables"] = json!([{ "name": "words", "id": "ls", "type": "ListOfString" }]);
    browser.open_project("Same", &whole);
    assert_eq!(words_of(&browser), "call same strs words");
    assert_eq!(
        browser.run("return document.body.innerText.includes('Part of this project is damaged');"),
        json!(false)
    );
    browser.click("#run");
    // A list variable starts empty, and the function gives the same list back.
    browser.wait_for(
        "return [...document.querySelectorAll('#console-panel .console li')].some((line) => line.textContent === '[]')",
    );
}

/// What the call block says.
fn words_of(browser: &Browser) -> String {
    words(browser, "call")
}

/// `say` prints its input, and the started stack uses it with the words "hi".
fn saying() -> Json {
    let call = json!({
        "type": "zonk_call", "id": "call", "fields": { "FUNCTION": "say" },
        "inputs": { "IN_what": { "block": text("hi", "hi") } },
    });
    project(
        started(&[call]),
        &[function("say", "say", &[("what", "what", "String")], None)],
        &[define("say", &[print("print", input("in-what", "what"))])],
    )
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn changing_a_function_changes_every_block_that_uses_it() {
    let browser = Browser::logged_in();
    let id = browser.open_project("Say", &saying());
    right_click(&browser, "def-say");
    browser.press("Change name or inputs");
    browser.wait_for("return document.querySelector('#function-name')?.value === 'say'");
    // An input that exists keeps its type, and so does what the function gives back.
    assert_eq!(
        browser.run("return [...document.querySelectorAll('input[name=input-type-1]')].map((choice) => [choice.value, choice.disabled]);"),
        json!([["String", true]])
    );
    browser.wait_for_words("say gives back nothing. That can't change.");
    set_value(&browser, "#function-name", "shout");
    set_value(&browser, "#input-name-1", "words");
    browser.press("Add an input");
    set_value(&browser, "#input-name-2", "times");
    browser.press("Save");
    browser.until("the function changed", || {
        functions(&browser, &id)[0]["name"] == "shout"
    });
    assert_eq!(words(&browser, "call"), "call shout words hi times 0");
    assert_eq!(
        pieces(&browser, "def-say"),
        json!([["words", "string"], ["times", "number"]])
    );
    assert_eq!(words(&browser, "in-what"), "words");
    // Removing an input that blocks inside the function use asks first. Those blocks go, and a
    // block put in its space is kept beside the block that used the function.
    right_click(&browser, "def-say");
    browser.press("Change name or inputs");
    browser.wait_for("return !!document.querySelector('#input-name-1')");
    browser.run("document.querySelector('.function-input button').click()");
    browser.press("Save");
    browser.wait_for_words(
        "words is used by 1 block inside shout. Removing it takes those blocks away too.",
    );
    browser.press("Remove");
    browser.until("the input is gone", || {
        functions(&browser, &id)[0]["inputs"]
            .as_array()
            .unwrap()
            .len()
            == 1
    });
    assert_eq!(count(&browser, "zonk_input"), 0);
    assert_eq!(words(&browser, "call"), "call shout times 0");
    assert_eq!(
        browser.run("const hi = Blockly.getMainWorkspace().getBlockById('hi'); return [!!hi, hi?.getParent()?.id ?? null];"),
        json!([true, null])
    );
    // One Undo puts it all back.
    undo(&browser);
    browser.until("the input is back", || {
        functions(&browser, &id)[0]["inputs"]
            .as_array()
            .unwrap()
            .len()
            == 2
    });
    browser.wait_for(
        "return Blockly.getMainWorkspace().getBlockById('hi')?.getParent()?.id === 'call'",
    );
    assert_eq!(count(&browser, "zonk_input"), 1);
    browser.take_picture("function-changed");
}

/// Each input row in the function dialog, from the top: what its name box and its types are read
/// out as, and the types checked in it.
fn dialog_rows(browser: &Browser) -> Json {
    browser.run(
        "return [...document.querySelectorAll('.function-input')].map((row) => {
             const types = row.querySelector('fieldset.types');
             return [
                 row.querySelector('input:not([type=radio])').getAttribute('aria-label'),
                 types.querySelector('legend').textContent,
                 [...types.querySelectorAll('input:checked')].map((choice) => choice.value),
             ];
         });",
    )
}

/// The ids that more than one element in the function dialog has.
fn shared_ids(browser: &Browser) -> Json {
    browser.run(
        "const ids = [...document.querySelector('#function-name').form.querySelectorAll('[id]')].map((found) => found.id);
         return ids.filter((id, at) => ids.indexOf(id) !== at);",
    )
}

/// Presses the Remove button of the input row at `at`, counted from 0 at the top.
fn remove_input(browser: &Browser, at: usize) {
    browser.run(&format!(
        "document.querySelectorAll('.function-input')[{at}].querySelector('button').click();"
    ));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn each_input_row_in_the_function_dialog_keeps_its_own_type_and_number() {
    let browser = Browser::logged_in();
    let id = browser.open_project("Rows", &started(&[]));
    browser.open_drawer("Functions");
    make_a_function(&browser);
    browser.type_in("#function-name", "mix");
    for _ in 0..3 {
        browser.press("Add an input");
    }
    remove_input(&browser, 0);
    // The keyboard goes on to the next row's name box.
    assert_eq!(
        browser.run(
            "return document.activeElement === document.querySelectorAll('.function-input > input')[0];"
        ),
        json!(true)
    );
    browser.press("Add an input");
    browser.click(".function-input:last-child input[type=radio][value=String]");
    assert_eq!(
        dialog_rows(&browser),
        json!([
            ["Name of input 1", "Type of input 1", ["Number"]],
            ["Name of input 2", "Type of input 2", ["Number"]],
            ["Name of input 3", "Type of input 3", ["String"]],
        ]),
        "every row shows its one type, read out from the top"
    );
    assert_eq!(shared_ids(&browser), json!([]));
    // Removing the last row puts the keyboard on "Add an input".
    remove_input(&browser, 2);
    assert_eq!(
        browser.run("return document.activeElement.textContent;"),
        json!("Add an input")
    );
    browser.press("Add an input");
    browser.click(".function-input:last-child input[type=radio][value=Boolean]");
    assert_eq!(
        dialog_rows(&browser),
        json!([
            ["Name of input 1", "Type of input 1", ["Number"]],
            ["Name of input 2", "Type of input 2", ["Number"]],
            ["Name of input 3", "Type of input 3", ["Boolean"]],
        ])
    );
    assert_eq!(shared_ids(&browser), json!([]));
    browser.press("Make it");
    browser.until("the function is saved", || {
        functions(&browser, &id)[0]["name"] == "mix"
    });
    let types: Vec<_> = functions(&browser, &id)[0]["inputs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|input| input["type"].clone())
        .collect();
    assert_eq!(types, [json!("Number"), json!("Number"), json!("Boolean")]);
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn changing_a_function_keeps_its_inputs_types_shown_after_one_goes_and_one_comes() {
    let browser = Browser::logged_in();
    let call = json!({ "type": "zonk_call", "id": "call", "fields": { "FUNCTION": "pair" } });
    browser.open_project(
        "Pair",
        &project(
            started(&[call]),
            &[function(
                "pair",
                "pair",
                &[("a", "a", "String"), ("b", "b", "Boolean")],
                None,
            )],
            &[define("pair", &[])],
        ),
    );
    right_click(&browser, "def-pair");
    browser.press("Change name or inputs");
    browser.wait_for("return !!document.querySelector('#input-name-1')");
    remove_input(&browser, 0);
    browser.press("Add an input");
    assert_eq!(
        dialog_rows(&browser),
        json!([
            ["Name of input 1", "Type of input 1", ["Boolean"]],
            ["Name of input 2", "Type of input 2", ["Number"]],
        ])
    );
    assert_eq!(shared_ids(&browser), json!([]));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_used_function_is_deleted_with_its_uses_only_after_asking() {
    let browser = Browser::logged_in();
    let id = browser.open_project("Say", &saying());
    let deletable = "return Blockly.getMainWorkspace().getBlockById('def-say').isDeletable()";
    assert_eq!(browser.run(deletable), json!(false));
    // It can't be copied, so a function has one function block.
    browser.choose("def-say");
    browser.keys(&format!("{CTRL}c"));
    browser.keys(&format!("{CTRL}v"));
    assert_eq!(count(&browser, "zonk_function"), 1);
    right_click(&browser, "def-say");
    browser.press("Delete function");
    browser.wait_for_words("say is used by 1 block. Deleting it deletes those blocks too.");
    browser.press("Delete all of it");
    browser.until("the function is gone", || {
        functions(&browser, &id).is_null()
    });
    assert_eq!(
        count(&browser, "zonk_call") + count(&browser, "zonk_function"),
        0
    );
    undo(&browser);
    browser.until("the function is back", || {
        functions(&browser, &id)[0]["name"] == "say"
    });
    assert_eq!(
        count(&browser, "zonk_call") + count(&browser, "zonk_function"),
        2
    );
    // Once nothing uses it, its block goes like any block, and the function goes with it.
    // Moving the last use into the function's own blocks counts too: it goes with the function.
    browser.run(
        "const area = Blockly.getMainWorkspace();
         const call = area.getBlockById('call');
         call.unplug(true);
         area.getBlockById('def-say').nextConnection.connect(call.previousConnection);",
    );
    browser.wait_for(deletable);
    // Moved back out, it is a use again.
    browser.run(
        "const area = Blockly.getMainWorkspace();
         const call = area.getBlockById('call');
         call.unplug(true);
         area.getBlockById('top').nextConnection.connect(call.previousConnection);",
    );
    browser.wait_for(&deletable.replace("isDeletable()", "isDeletable() === false"));
    browser.run("Blockly.getMainWorkspace().getBlockById('call').dispose(true, true)");
    browser.wait_for(deletable);
    browser.choose("def-say");
    browser.keys("\u{e017}");
    browser.until("the function is gone", || {
        functions(&browser, &id).is_null()
    });
    undo(&browser);
    browser.until("the function is back", || {
        functions(&browser, &id)[0]["name"] == "say"
    });
    assert_eq!(count(&browser, "zonk_function"), 1);
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_copied_use_of_a_function_takes_the_function_along() {
    let browser = Browser::logged_in();
    browser.open_project("Say", &saying());
    browser.choose("call");
    browser.keys(&format!("{CTRL}c"));
    let other = browser.open_project("Other", &started(&[]));
    browser.run("Blockly.getFocusManager().focusTree(Blockly.getMainWorkspace())");
    browser.keys(&format!("{CTRL}v"));
    browser.until("the function came along", || {
        functions(&browser, &other)[0]["name"] == "say"
    });
    // Its function block isn't in this project, so the drawer offers it.
    browser.open_drawer("Functions");
    let drawer = browser.wait_for(
        "return Blockly.getMainWorkspace().getFlyout().getWorkspace().getTopBlocks(true).map((block) => block.type);",
    );
    assert_eq!(drawer[0], "zonk_function");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_debugger_steps_into_over_and_out_of_a_function_and_shows_the_call_stack() {
    let browser = Browser::logged_in();
    let call = |id: &str, words: &str| {
        json!({
            "type": "zonk_call", "id": id, "fields": { "FUNCTION": "say" },
            "inputs": { "IN_what": { "block": text(&format!("{id}-words"), words) } },
        })
    };
    let wait = json!({ "type": "zonk_wait", "id": "pause", "inputs": { "SECONDS": number("pause-seconds", 0.0) } });
    let made = project(
        started(&[call("first", "one"), call("second", "two")]),
        &[function("say", "say", &[("what", "what", "String")], None)],
        &[define(
            "say",
            &[wait, print("print", input("in-what", "what"))],
        )],
    );
    browser.open_project("Say", &made);
    browser.click("#debugger");
    let paused_on = |id: &str| {
        browser.wait_for(&format!(
            "return document.querySelector('.zonk-paused')?.dataset.id === {};",
            json!(id)
        ));
    };
    let can_press = |words: &str| {
        browser
            .run(&format!(
                "return [...document.querySelectorAll('#debugger-panel button')].find((button) => button.textContent === {})?.disabled === false;",
                json!(words)
            ))
            .as_bool()
            .unwrap()
    };
    browser.press("Step");
    paused_on("first");
    assert!(!can_press("Step out"), "it isn't in a function yet");
    // Step goes into the function, and the call stack shows its input.
    browser.press("Step");
    paused_on("pause");
    browser.wait_for(
        "const calls = document.querySelector('#debugger-panel .debug-calls');
         return calls?.textContent.includes('In say') && calls.textContent.includes('what = \"one\"');",
    );
    assert!(can_press("Step out"));
    browser.run(
        "document.querySelector('#debugger-panel .debug-calls').scrollIntoView({ block: 'end' })",
    );
    browser.take_picture("debugger-call-stack");
    // Step out runs the rest of it, and Step over runs the next one whole.
    browser.press("Step out");
    paused_on("second");
    browser.wait_for("return !document.querySelector('#debugger-panel .debug-calls')");
    browser.press("Step over");
    browser.wait_for_words("Not running.");
    let printed = browser.run(
        "return [...document.querySelectorAll('#console-panel .console li:not(.is-empty)')].map((line) => line.textContent);",
    );
    assert_eq!(printed, json!(["one", "two"]));
}

/// What the open drawer offers: the type of each block, and the words on it.
fn offered(browser: &Browser) -> Vec<String> {
    let found = browser.run(
        "const flyout = Blockly.getMainWorkspace().getFlyout().getWorkspace();
         return flyout.getTopBlocks(true).map((block) => `${block.type} ${block.toString()}`);",
    );
    let found = found.as_array().unwrap().iter();
    found.map(|one| one.as_str().unwrap().to_owned()).collect()
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_new_variable_and_a_new_function_each_show_in_their_open_drawer_at_once() {
    let browser = Browser::logged_in();
    browser.open_project("Drawers", &started(&[]));
    // The page finds both drawers by the IDs the server gives them, whatever their titles say.
    let found = browser.run(
        "const toolbox = Blockly.getMainWorkspace().getToolbox();
         return ['drawer-variables', 'drawer-functions'].map((id) => toolbox.getToolboxItemById(id)?.getName());",
    );
    assert_eq!(found, json!(["Variables", "Functions"]));

    browser.open_drawer("Variables");
    assert!(
        !offered(&browser)
            .iter()
            .any(|block| block.contains("speed"))
    );
    let button = browser.run(
        "const box = document.querySelector('.blocklyFlyoutButton').getBoundingClientRect();
         return [Math.round(box.left + 20), Math.round(box.top + 20)];",
    );
    let button = (button[0].as_i64().unwrap(), button[1].as_i64().unwrap());
    browser.drag(button, button);
    browser.wait_for("return !!document.querySelector('#variable-name')");
    set_value(&browser, "#variable-name", "speed");
    browser.keys("\u{e007}");
    browser.until("the Variables drawer shows the new variable", || {
        offered(&browser)
            .iter()
            .any(|block| block.contains("speed"))
    });
    let open = "return Blockly.getMainWorkspace().getToolbox().getSelectedItem()?.getId()";
    assert_eq!(browser.run(open), "drawer-variables");

    browser.open_drawer("Functions");
    assert!(
        !offered(&browser)
            .iter()
            .any(|block| block.contains("blink"))
    );
    make_a_function(&browser);
    browser.type_in("#function-name", "blink");
    browser.press("Make it");
    browser.until("the Functions drawer shows the new function", || {
        offered(&browser)
            .iter()
            .any(|block| block.contains("blink"))
    });
    assert_eq!(browser.run(open), "drawer-functions");
}
