//! Pop-up boxes close with a press outside them, the same as with Escape.

use crate::{browser::Browser, light, started};

/// How many boxes are open.
const OPEN: &str = "return document.querySelectorAll('dialog[open]').length";

/// A spot in the dark area around a box: the window's top left corner.
const OUTSIDE: (i64, i64) = (5, 5);

/// Just inside the newest box's top right corner, on no button or field.
fn inside_edge(browser: &Browser) -> (i64, i64) {
    let spot = browser.run(
        "const box = [...document.querySelectorAll('dialog[open]')].at(-1).getBoundingClientRect();
         return [Math.round(box.right - 6), Math.round(box.top + 6)];",
    );
    (spot[0].as_i64().unwrap(), spot[1].as_i64().unwrap())
}

fn wait_for_boxes(browser: &Browser, count: usize) {
    browser.wait_for(&format!(
        "return document.querySelectorAll('dialog[open]').length === {count}"
    ));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_press_outside_closes_each_kind_of_box_and_a_press_inside_doesnt() {
    let browser = Browser::logged_in();
    browser.open_project("Doorbell", &started(&[light("light", "on")]));

    for opener in ["#projects", "#checkpoints", "#log", "#starts"] {
        browser.click(opener);
        wait_for_boxes(&browser, 1);
        browser.click_at(inside_edge(&browser));
        assert_eq!(
            browser.run(OPEN),
            1,
            "a press inside {opener}'s box closed it"
        );
        browser.click_at(OUTSIDE);
        wait_for_boxes(&browser, 0);
    }

    // A box asking for words, on top of the project list: only the top one closes, and the
    // name stays as it was, as with Cancel.
    browser.click("#projects");
    browser.press("Rename");
    wait_for_boxes(&browser, 2);
    browser.click_at(OUTSIDE);
    wait_for_boxes(&browser, 1);
    assert_eq!(browser.store.list()[0].name, "Doorbell");

    // A yes or no question counts as no.
    browser.press("Delete");
    wait_for_boxes(&browser, 2);
    browser.click_at(OUTSIDE);
    wait_for_boxes(&browser, 1);
    browser.click_at(OUTSIDE);
    wait_for_boxes(&browser, 0);
    assert_eq!(browser.store.list().len(), 1, "the project was deleted");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn dragging_out_of_a_box_or_into_one_doesnt_close_it() {
    let browser = Browser::logged_in();
    browser.open_project("Doorbell", &started(&[light("light", "on")]));
    browser.click("#projects");
    browser.press("Rename");
    wait_for_boxes(&browser, 2);
    let field = browser.run(
        "const field = document.querySelector('#answer').getBoundingClientRect();
         return [Math.round(field.left + 5), Math.round(field.top + field.height / 2)];",
    );
    let field = (field[0].as_i64().unwrap(), field[1].as_i64().unwrap());
    // Picking the name and letting go past the box's edge, as when selecting text.
    browser.drag(field, OUTSIDE);
    assert_eq!(browser.run(OPEN), 2, "dragging out of the box closed it");
    // Pressing outside and letting go inside.
    browser.drag(OUTSIDE, field);
    assert_eq!(browser.run(OPEN), 2, "dragging into the box closed it");
}
