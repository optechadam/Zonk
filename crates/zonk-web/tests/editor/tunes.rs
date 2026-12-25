//! The tune grid.

use serde_json::json;

use crate::{browser::Browser, started};

const SHIFT: char = '\u{e008}';
const RIGHT: &str = "\u{e014}";
const ENTER: &str = "\u{e007}";

fn open_grid(browser: &Browser) {
    let play = json!({
        "type": "mod:buzzer:play_tune", "id": "play", "fields": { "TUNE": "", "SOCKET": "D5" },
    });
    browser.open_project("Song", &started(&[play]));
    browser.run("Blockly.getMainWorkspace().getBlockById('play').getField('TUNE').showEditor()");
    browser.press("New tune…");
    browser.wait_for("return !!document.querySelector('.grid-surface')");
}

const TEXT: &str = "return document.querySelector('#tune-text').value";

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_tune_is_drawn_played_and_saved() {
    let browser = Browser::logged_in();
    open_grid(&browser);
    let id = browser.store.list()[0].id.clone();
    let corner = browser.run(
        "const grid = document.querySelector('.grid-scroller').getBoundingClientRect();
         return [Math.round(grid.left) + 64, Math.round(grid.top) + 32];",
    );
    let (x, y) = (corner[0].as_i64().unwrap(), corner[1].as_i64().unwrap());
    let square = |across: i64, down: i64| (x + across * 44 + 20, y + down * 44 + 20);
    // One tap, then one note that is dragged to two beats.
    browser.drag(square(0, 1), square(0, 1));
    browser.drag(square(2, 2), square(5, 2));
    browser.take_picture("grid");
    let text = browser.run(TEXT);
    let text = text.as_str().unwrap();
    let parts: Vec<&str> = text.split(' ').collect();
    assert_eq!(parts.len(), 3, "{text}");
    assert!(parts[0].ends_with(":0.5"), "{text}");
    assert_eq!(parts[1], "R:0.5");
    assert!(parts[2].ends_with(":2"), "{text}");
    browser.press("Play");
    browser.until("the buzzer plays", || !browser.board.told().is_empty());
    browser.press("Stop playing");
    browser.until("the buzzer stops", || browser.board.taken().is_empty());
    browser.run("document.querySelector('#tune-name').select()");
    browser.type_in("#tune-name", "chorus");
    browser.press("Save tune");
    browser.until("it is saved", || {
        browser.saved(&id)["zonk_tunes"][0]["notes"] == text
    });
    let saved = browser.saved(&id);
    let name = saved["zonk_tunes"][0]["name"].as_str().unwrap();
    assert!(name.contains("chorus"), "{name}");
    assert_eq!(
        saved["blocks"]["blocks"][0]["next"]["block"]["fields"]["TUNE"],
        saved["zonk_tunes"][0]["id"]
    );
    browser.take_picture("tune-on-block");
    // Undo takes the tune and the choice away together.
    browser.press("Undo");
    browser.until("the tune is gone", || {
        browser.saved(&id)["zonk_tunes"].is_null()
    });
    // Redo brings both back.
    browser.press("Redo");
    browser.until("the tune is back", || {
        let saved = browser.saved(&id);
        saved["zonk_tunes"][0]["notes"] == text
            && saved["blocks"]["blocks"][0]["next"]["block"]["fields"]["TUNE"]
                == saved["zonk_tunes"][0]["id"]
    });
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_tune_can_be_made_with_the_keyboard_or_as_text() {
    let browser = Browser::logged_in();
    open_grid(&browser);
    browser.run("document.querySelector('.grid-surface').focus()");
    browser.keys(ENTER);
    browser.keys(&format!("{SHIFT}{RIGHT}"));
    assert_eq!(browser.run(TEXT), "C4:1");
    browser.wait_for_words("a note for 1 beat");
    browser.keys(ENTER);
    assert_eq!(browser.run(TEXT), "");
    browser.click("summary");
    browser.type_in("#tune-text", "E4:1 R:1 c5:2");
    assert_eq!(
        browser.run("return document.querySelectorAll('.grid-note').length"),
        2
    );
    browser.type_in("#tune-text", " H9:1");
    browser.wait_for_words("I can't read these notes");
    browser.press("Save tune");
    // It stays open until the notes make sense.
    assert_eq!(
        browser.run("return !!document.querySelector('.grid-surface')"),
        true
    );
}
