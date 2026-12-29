//! Whether the page can be read and used by everyone.

use serde_json::{Value as Json, json};

use crate::{browser::Browser, light, number, started};

const DRAWERS: [&str; 11] = [
    "Events",
    "Control",
    "Lights",
    "Sound",
    "Sensors",
    "Motion",
    "Screen",
    "Operators",
    "Logic",
    "Variables",
    "Lists",
];

/// Works out how well one color shows on another. 3 is the least for big, heavy letters.
pub const CONTRAST: &str = r#"
    const shine = (color) => {
        const parts = color.match(/[\d.]+/g).slice(0, 3).map((part) => {
            const share = part / 255;
            return share <= 0.03928 ? share / 12.92 : ((share + 0.055) / 1.055) ** 2.4;
        });
        return 0.2126 * parts[0] + 0.7152 * parts[1] + 0.0722 * parts[2];
    };
    const contrast = (one, other) => {
        const [low, high] = [shine(one), shine(other)].sort((a, b) => a - b);
        return (high + 0.05) / (low + 0.05);
    };"#;

/// Gives every word in the open drawer that is hard to read on what is behind it.
const IN_THE_DRAWER: &str = r#"
    const bad = [];
    const check = (words, color, behind) => {
        if (!words.trim() || contrast(color, behind) < 3) bad.push(`"${words}" ${color} on ${behind}`);
    };
    const chosen = document.querySelector('.blocklyToolboxSelected');
    check(chosen.textContent, getComputedStyle(chosen.querySelector('.blocklyToolboxCategoryLabel')).color,
        getComputedStyle(chosen).backgroundColor);
    const drawer = Blockly.getMainWorkspace().getFlyout().getWorkspace();
    for (const block of drawer.getAllBlocks()) {
        for (const field of block.getFields()) {
            const text = field.getSvgRoot()?.querySelector('text');
            if (!text) continue;
            const box = field.getSvgRoot().querySelector('rect');
            const own = box && getComputedStyle(box).fill;
            const clear = !own || own === 'none' || own === 'rgba(0, 0, 0, 0)';
            const behind = clear ? block.pathObject.svgPath : box;
            check(text.textContent, getComputedStyle(text).fill, getComputedStyle(behind).fill);
        }
    }
    return bad;"#;

/// The same, for the open menu.
const IN_THE_MENU: &str = r#"
    const menu = [...document.querySelectorAll('.blocklyMenu')].find((menu) => menu.checkVisibility());
    const solid = (element) => {
        const color = getComputedStyle(element).backgroundColor;
        return color === 'rgba(0, 0, 0, 0)' ? solid(element.parentElement) : color;
    };
    return [...menu.querySelectorAll('.blocklyMenuItem')]
        .filter((item) => !item.classList.contains('blocklyMenuItemDisabled'))
        .map((item) => [item.textContent, getComputedStyle(item.querySelector('.blocklyMenuItemContent')).color, solid(item)])
        .filter(([, color, behind]) => contrast(color, behind) < 4.5)
        .map((bad) => bad.join(' '))
        .concat([...menu.querySelectorAll('.blocklyMenuItem')]
            .filter((item) => item.getBoundingClientRect().height < 43.5)
            .map((item) => `${item.textContent} is too small`));"#;

fn words_can_be_read(dark: bool) {
    let browser = Browser::logged_in_with(dark);
    let note = json!({
        "type": "mod:buzzer:play_note", "id": "note", "fields": { "NOTE": "C4", "SOCKET": "D5" },
        "inputs": { "SECONDS": number("seconds", 0.5) },
    });
    let send = json!({
        "type": "zonk_broadcast", "id": "send", "fields": { "MESSAGE": { "id": "m" } },
    });
    let set = json!({
        "type": "variables_set", "id": "set", "fields": { "VAR": { "id": "v" } },
        "inputs": { "VALUE": number("value", 1.0) },
    });
    let mut made = started(&[light("light", "on"), note, send, set]);
    made["variables"] = json!([
        { "name": "go", "id": "m", "type": "message" },
        { "name": "score", "id": "v", "type": "Number" },
        { "name": "greeting", "id": "g", "type": "String" },
        { "name": "done", "id": "d", "type": "Boolean" },
    ]);
    browser.open_project("Looks", &made);
    for drawer in DRAWERS {
        browser.open_drawer(drawer);
        browser.take_picture(&format!("{drawer}-{}", if dark { "dark" } else { "light" }));
        let bad = browser.run(&format!("{CONTRAST}{IN_THE_DRAWER}"));
        assert_eq!(bad, json!([]), "{drawer}");
    }
    let menu = |name: &str, open: &str| {
        browser.run(open);
        browser.wait_for("return !!document.querySelector('.blocklyMenu')?.checkVisibility()");
        // Menus fade in.
        browser.run("await new Promise((done) => setTimeout(done, 400))");
        browser.take_picture(&format!(
            "menu-{name}-{}",
            if dark { "dark" } else { "light" }
        ));
        let bad = browser.run(&format!("{CONTRAST}{IN_THE_MENU}"));
        assert_eq!(bad, json!([]), "{name}");
        // Sentence case: no word after the first starts with a capital, except names of keys.
        let shouting = browser.run(
            "return [...document.querySelectorAll('.blocklyMenuItemContent')]
                .filter((item) => item.checkVisibility())
                .map((item) => {
                    const copy = item.cloneNode(true);
                    copy.querySelector('.blocklyShortcut')?.remove();
                    return copy.textContent.trim();
                })
                .filter((words) => / [A-Z]/.test(words));",
        );
        assert_eq!(shouting, json!([]), "{name}");
        browser.run("Blockly.hideChaff()");
    };
    let field = |block: &str, field: &str| {
        format!(
            "Blockly.getMainWorkspace().getBlockById('{block}').getField('{field}').showEditor()"
        )
    };
    menu("socket", &field("light", "SOCKET"));
    menu("state", &field("light", "STATE"));
    menu("note", &field("note", "NOTE"));
    menu("message", &field("send", "MESSAGE"));
    menu("variable", &field("set", "VAR"));
    menu(
        "block",
        "
        const block = Blockly.getMainWorkspace().getBlockById('light');
        const box = block.pathObject.svgPath.getBoundingClientRect();
        block.showContextMenu(new PointerEvent('contextmenu',
            { bubbles: true, clientX: box.left + 10, clientY: box.top + 20, button: 2 }));",
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn words_can_be_read_in_every_drawer() {
    words_can_be_read(false);
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn words_can_be_read_in_dark_mode() {
    words_can_be_read(true);
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_keep_open_switch_never_covers_a_drawer() {
    // The drawers' list, the switch, and the list scrolled to its end.
    const PLACES: &str = "
        const list = document.querySelector('.blocklyToolbox');
        const switchTop = document.querySelector('#keep-open').getBoundingClientRect().top;
        list.scrollTop = list.scrollHeight;
        const last = [...list.querySelectorAll('.blocklyToolboxCategory')].at(-1);
        return {
            list: list.getBoundingClientRect().bottom - switchTop,
            last: last.getBoundingClientRect().bottom - switchTop,
            scrolls: list.scrollHeight > list.clientHeight,
        };";
    for dark in [false, true] {
        let browser = Browser::logged_in_with(dark);
        let id = browser.open_project("Short", &started(&[light("light", "on")]));
        // A tall console leaves little room for the blocks, as on a small laptop screen.
        browser.run(
            "localStorage.setItem('zonk:console-open', 'true');
             localStorage.setItem('zonk:console-size', '400');",
        );
        browser.reopen(&id);
        browser.wait_for(
            "return !document.querySelector('#console-panel').classList.contains('is-closed')",
        );
        let places = browser.run(PLACES);
        browser.take_picture(&format!(
            "short-drawers-{}",
            if dark { "dark" } else { "light" }
        ));
        assert_eq!(places["scrolls"], json!(true), "{places}");
        assert!(places["list"].as_f64().unwrap() <= 0.5, "{places}");
        assert!(places["last"].as_f64().unwrap() <= 0.5, "{places}");
    }
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn everything_is_big_enough_to_tap() {
    const TOO_SMALL: &str = "
        return [...document.querySelectorAll('button, a.z-btn, input, summary, .blocklyToolboxCategory')]
            .filter((part) => part.checkVisibility())
            .map((part) => [part.textContent.trim() || part.id, part.getBoundingClientRect()])
            .filter(([, box]) => box.height < 43.5 || box.width < 43.5)
            .map(([words, box]) => `${words}: ${box.width} by ${box.height}`);";
    let browser = Browser::logged_in();
    browser.open_project("Looks", &started(&[light("light", "on")]));
    assert_eq!(browser.run(TOO_SMALL), json!([]));
    for button in ["Looks", "Checkpoints", "Log", "Start order"] {
        browser.press(button);
        browser.wait_for("return !!document.querySelector('dialog')");
        browser.take_picture(&format!("dialog-{button}"));
        assert_eq!(browser.run(TOO_SMALL), json!([]), "{button}");
        browser.run("document.querySelector('dialog').close()");
    }
    assert_eq!(browser.run(TOO_SMALL), json!([]), "closed console");
    browser.press("Console");
    browser.wait_for(
        "return !document.querySelector('#console-panel').classList.contains('is-closed')",
    );
    browser.take_picture("console-open");
    assert_eq!(browser.run(TOO_SMALL), json!([]), "console");
    browser.press("Console");
    browser.wait_for(
        "return document.querySelector('#console-panel').classList.contains('is-closed')",
    );
    browser.open_drawer("Variables");
    let button = browser.run(
        "const box = document.querySelector('.blocklyFlyoutButton').getBoundingClientRect();
         return [Math.round(box.left + 20), Math.round(box.top + 20)];",
    );
    let button = (button[0].as_i64().unwrap(), button[1].as_i64().unwrap());
    browser.drag(button, button);
    browser.wait_for("return !!document.querySelector('#variable-name')");
    browser.take_picture("dialog-new-variable");
    assert_eq!(browser.run(TOO_SMALL), json!([]), "new variable");
    browser.run("document.querySelector('dialog').close()");
    browser.go("/status");
    browser.wait_for_words("Nothing is running.");
    browser.take_picture("status");
    assert_eq!(browser.run(TOO_SMALL), json!([]));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn buttons_on_the_edges_have_round_ends() {
    const SQUARE: &str = "
        return [...document.querySelectorAll('header button, footer button, footer a.z-btn, #side-strip button')]
            .filter((part) => part.checkVisibility() && !part.classList.contains('switch'))
            .map((part) => [part.textContent.trim() || part.id, part.getBoundingClientRect(),
                parseFloat(getComputedStyle(part).borderTopLeftRadius)])
            .filter(([, box, round]) => round < Math.min(box.width, box.height) / 2 - 0.5)
            .map(([words, box, round]) => `${words}: ${round}px on ${box.width} by ${box.height}`);";
    let browser = Browser::logged_in();
    browser.open_project("Round", &started(&[light("light", "on")]));
    browser.take_picture("round-buttons");
    assert_eq!(browser.run(SQUARE), json!([]));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn undo_and_redo_are_bendy_arrows_that_still_say_their_names() {
    for dark in [false, true] {
        let browser = Browser::logged_in_with(dark);
        browser.open_project("Arrows", &started(&[light("light", "on")]));
        // Each shows an arrow. Its words are still there for screen readers, but take no room.
        let buttons = browser.run(
            "return ['undo', 'redo'].map((id) => {
                 const button = document.querySelector('#' + id);
                 const box = button.querySelector('.z-unseen')?.getBoundingClientRect();
                 return [button.textContent.trim(), button.title, !!button.querySelector('svg'),
                         !!box && box.width <= 1 && box.height <= 1];
             });",
        );
        assert_eq!(
            buttons,
            json!([["Undo", "Undo", true, true], ["Redo", "Redo", true, true]])
        );
        browser.take_picture(&format!(
            "undo-redo-{}",
            if dark { "dark" } else { "light" }
        ));
    }
}

/// Each thing in the top bar that can be seen, with its left edge, width and middle.
const TOP_BAR: &str = "return [...document.querySelectorAll('header.top > *, header.top .go > *')]
         .filter((part) => part.checkVisibility({ visibilityProperty: true }) || part.id === 'running')
         .map((part) => { const box = part.getBoundingClientRect();
             return [part.id || part.className, Math.round(box.left), Math.round(box.width), Math.round(box.top + box.height / 2)]; });";

/// Whether every part of the top bar is on one row: their middles are all within a few pixels.
fn on_one_row(browser: &Browser, when: &str) {
    let parts = browser.run(TOP_BAR);
    let middles: Vec<i64> = parts
        .as_array()
        .unwrap()
        .iter()
        .map(|part| part[3].as_i64().unwrap())
        .collect();
    let (least, most) = (middles.iter().min().unwrap(), middles.iter().max().unwrap());
    assert!(
        most - least < 20,
        "{when}, the top bar has two rows: {parts}"
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_top_bar_fits_on_one_row_at_1280_wide_with_a_long_name() {
    let browser = Browser::logged_in();
    assert_eq!(browser.run("return innerWidth"), 1280);
    browser.wait_for_words("Pick a project");
    on_one_row(&browser, "On the welcome screen");
    // The longest name a project can have, in wide letters.
    browser.open_project(&"W".repeat(40), &started(&[light("light", "on")]));
    browser.wait_for("return document.querySelector('#run').disabled === false");
    on_one_row(&browser, "With a long name");
    // It's cut short on the button, and whole in its tip.
    let name = browser.run(
        "const name = document.querySelector('#name');
         return [name.scrollWidth > name.clientWidth, document.querySelector('#projects').title];",
    );
    assert_eq!(name, json!([true, "W".repeat(40)]));
    browser.click("#run");
    browser.wait_for("return document.querySelector('#running').dataset.state === 'keeping_on'");
    on_one_row(&browser, "While it runs");
}

/// The colors of a socket badge and of a list's words on a bright block, and of each part of
/// Rev beside ZONK!, as the page draws them.
const DRAWN_COLORS: &str = "
    const block = Blockly.getMainWorkspace().getBlockById('light');
    const socket = block.getField('SOCKET').getSvgRoot();
    const look = (element) => getComputedStyle(element);
    const rev = [...document.querySelectorAll('#runner svg *')]
        .filter((part) => part.tagName !== 'g')
        .map((part) => [part.tagName, look(part).fill, look(part).stroke]);
    return {
        badge: [look(socket.querySelector('rect')).fill, look(socket.querySelector('rect')).stroke],
        socket_words: look(socket.querySelector('text')).fill,
        state_words: look(block.getField('STATE').getSvgRoot().querySelector('text')).fill,
        rev,
    };";

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn colors_from_the_brand_are_drawn_the_same_in_light_and_dark() {
    for dark in [false, true] {
        let browser = Browser::logged_in_with(dark);
        browser.open_project("Colors", &started(&[light("light", "on")]));
        browser.wait_for("return document.querySelector('#runner').classList.contains('is-shown')");
        let (night, white, none) = ("rgb(20, 22, 31)", "rgb(255, 255, 255)", "none");
        let (teal, blaze, yellow) = ("rgb(46, 196, 182)", "rgb(255, 77, 26)", "rgb(255, 204, 0)");
        let limb = json!(["path", none, night]);
        let shoe = json!(["path", teal, none]);
        // Each frame has two arms, two legs and two shoes, then the body, eyes and mouth.
        let frame = [&limb, &limb, &limb, &limb, &shoe, &shoe];
        let mut rev: Vec<&Json> = frame.iter().chain(frame.iter()).copied().collect();
        let face = [
            json!(["path", blaze, none]),
            json!(["ellipse", white, none]),
            json!(["ellipse", white, none]),
            json!(["circle", night, none]),
            json!(["circle", night, none]),
            json!(["path", night, none]),
            json!(["path", yellow, none]),
        ];
        rev.extend(&face);
        assert_eq!(
            browser.run(DRAWN_COLORS),
            json!({
                "badge": [white, night],
                "socket_words": night,
                "state_words": night,
                "rev": rev,
            }),
            "dark: {dark}"
        );
        browser.take_picture(&format!(
            "brand-colors-{}",
            if dark { "dark" } else { "light" }
        ));
    }
}

/// For each block style, the light block drawn in it: its own words, the words of its list, and
/// the filter on its picture.
const EVERY_STYLE: &str = "
    const workspace = Blockly.getMainWorkspace();
    const block = workspace.getBlockById('light');
    const group = block.getSvgRoot();
    const look = (element) => element ? getComputedStyle(element) : null;
    const drawn = Object.keys(workspace.getTheme().blockStyles).map((style) => {
        block.setStyle(style);
        const words = group.querySelector(':scope > g > text.blocklyText:not(.blocklyDropdownText)');
        const list = block.getField('STATE').getSvgRoot().querySelector('text');
        // The socket's badge is white on every block, so its arrow is always turned dark.
        const picture = group.querySelector(':scope > g:not(.zonk-socket) > image');
        return [style, look(words)?.fill, look(list).fill, look(picture)?.filter ?? null];
    });
    block.setStyle('lights_blocks');
    return drawn;";

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_words_of_a_list_and_the_pictures_on_a_block_go_with_the_block_s_own_words() {
    for dark in [false, true] {
        let browser = Browser::logged_in_with(dark);
        browser.open_project("Colors", &started(&[light("light", "on")]));
        let (night, white) = ("rgb(20, 22, 31)", "rgb(255, 255, 255)");
        let drawn = browser.run(EVERY_STYLE);
        let drawn = drawn.as_array().unwrap();
        let mut seen = Vec::new();
        for style in drawn {
            let [name, words, list, picture] = style.as_array().unwrap().as_slice() else {
                panic!("{style}");
            };
            // Bright blocks have night words, and deep ones white, the list's words with them.
            assert!(words == night || words == white, "{style}");
            assert_eq!(list, words, "dark: {dark}, {name}: the list's words");
            // A picture is drawn white, so it is turned dark where the words are.
            if !picture.is_null() {
                let turned = if words == night { "invert(1)" } else { "none" };
                assert_eq!(picture, turned, "dark: {dark}, {name}: the picture");
            }
            seen.push(words.clone());
        }
        assert!(
            seen.contains(&json!(night)) && seen.contains(&json!(white)),
            "{drawn:?}"
        );
        assert!(
            drawn.iter().any(|style| !style[3].is_null()),
            "a block with a picture"
        );
    }
}
