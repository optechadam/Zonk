//! The strip at the right of the blocks, which opens the debugger or the lessons, and the
//! lessons: the user guide, one section at a time, in a panel or on a page of their own.

use serde_json::{Value as Json, json};
use zonk_web::Access;

use crate::{browser::Browser, debugging::right_click, light, started};

/// How many lessons the guide has: one for each of its `## ` sections.
fn how_many() -> usize {
    let guide = include_str!("../../../../docs/user-guide.md");
    guide.lines().filter(|line| line.starts_with("## ")).count()
}

/// Which panels are open, the debugger's first, and what their buttons say about it.
fn open_panels(browser: &Browser) -> Json {
    browser.run(
        "return ['debugger', 'lessons'].map((name) => [
             !document.querySelector(`#${name}-panel`).hidden,
             document.querySelector(`#${name}`).getAttribute('aria-expanded')]);",
    )
}

fn lesson_says(browser: &Browser, words: &str) {
    browser.wait_for(&format!(
        "return document.querySelector('.lesson-body')?.textContent.includes({});",
        json!(words)
    ));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_strip_opens_the_debugger_or_the_lessons_never_both() {
    for dark in [false, true] {
        let browser = Browser::logged_in_with(dark);
        // Before a project is open, only the lessons can open.
        let before = browser.run(
            "return [document.querySelector('#debugger').disabled, document.querySelector('#lessons').disabled];",
        );
        assert_eq!(before, json!([true, false]));
        // The lessons open beside the welcome, which takes the rest of the room.
        browser.click("#lessons");
        lesson_says(&browser, "Get started");
        let beside = browser.run(
            "const welcome = document.querySelector('#notices').getBoundingClientRect();
             const panel = document.querySelector('#lessons-panel').getBoundingClientRect();
             return [welcome.width > 300, Math.round(welcome.right) === Math.round(panel.left)];",
        );
        assert_eq!(beside, json!([true, true]));
        browser.take_picture(&format!(
            "lessons-welcome-{}",
            if dark { "dark" } else { "light" }
        ));
        browser.click("#lessons");
        browser.open_project("Strip", &started(&[light("first", "on")]));
        assert_eq!(
            open_panels(&browser),
            json!([[false, "false"], [false, "false"]])
        );
        // Each button is tall and thin: its sign above its sideways words, and easy to tap.
        let looks = browser.run(
            "return ['#debugger', '#lessons'].map((id) => {
                 const button = document.querySelector(id).getBoundingClientRect();
                 const sign = document.querySelector(`${id} svg`).getBoundingClientRect();
                 const words = document.querySelector(`${id} span`);
                 return [button.width >= 44, button.height > button.width,
                         sign.bottom <= words.getBoundingClientRect().top,
                         getComputedStyle(words).writingMode];
             });",
        );
        assert_eq!(
            looks,
            json!([
                [true, true, true, "vertical-rl"],
                [true, true, true, "vertical-rl"]
            ])
        );
        browser.take_picture(&format!(
            "side-strip-{}",
            if dark { "dark" } else { "light" }
        ));
        browser.click("#lessons");
        lesson_says(&browser, "Get started");
        assert_eq!(
            open_panels(&browser),
            json!([[false, "false"], [true, "true"]])
        );
        browser.take_picture(&format!("lessons-{}", if dark { "dark" } else { "light" }));
        // Opening the debugger closes the lessons, and the other way round.
        browser.click("#debugger");
        assert_eq!(
            open_panels(&browser),
            json!([[true, "true"], [false, "false"]])
        );
        browser.click("#lessons");
        assert_eq!(
            open_panels(&browser),
            json!([[false, "false"], [true, "true"]])
        );
        // Its own button closes it again, and the blocks get the room.
        browser.click("#lessons");
        assert_eq!(
            open_panels(&browser),
            json!([[false, "false"], [false, "false"]])
        );
    }
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_lesson_turns_to_the_next_and_back_and_its_place_is_kept() {
    let count = how_many();
    let browser = Browser::logged_in();
    browser.click("#lessons");
    // The list has every section of the guide, in order, between its first words and its last.
    let list = browser.wait_for(
        "const picks = [...document.querySelectorAll('.lesson-list .lesson-pick')];
         return picks.length > 0 && picks.map((pick) => pick.textContent);",
    );
    assert_eq!(list.as_array().unwrap().len(), count);
    assert_eq!(list[0], "Get started");
    lesson_says(&browser, "snapping blocks together");
    lesson_says(&browser, "CC BY-SA 4.0");
    browser.press("Get started");
    lesson_says(&browser, &format!("Lesson 1 of {count}"));
    assert_eq!(
        browser.run("return document.activeElement.textContent;"),
        json!("Get started")
    );
    // There is nothing before the first lesson.
    assert_eq!(
        browser.run(
            "return [...document.querySelectorAll('.lesson-turn button')].map((go) => go.textContent);"
        ),
        json!(["Next: Make your first project"])
    );
    browser.press("Next: Make your first project");
    lesson_says(&browser, &format!("Lesson 2 of {count}"));
    browser.press("Back: Get started");
    lesson_says(&browser, &format!("Lesson 1 of {count}"));
    browser.press("All lessons");
    browser.wait_for("return !!document.querySelector('.lesson-list');");
    // A link to another lesson opens it here.
    browser.press("When something isn't right");
    browser.click(".lesson-text a[href='#find-bugs-with-the-debugger']");
    lesson_says(&browser, "Find bugs with the debugger");
    browser.wait_for(
        "return document.querySelector('.lesson-title').textContent === 'Find bugs with the debugger';",
    );
    let last = browser.run("return document.querySelector('.lesson-count').textContent;");
    // Tables fit in the panel: a wide one scrolls on its own.
    let table = browser.run(
        "const table = document.querySelector('.lesson-text table');
         return getComputedStyle(table).overflowX;",
    );
    assert_eq!(table, json!("auto"));
    // The lesson is still open after the page loads again.
    browser.go("/");
    browser.wait_for("return document.querySelector('#projects')?.disabled === false");
    browser.click("#lessons");
    browser.wait_for(&format!(
        "return document.querySelector('.lesson-count')?.textContent === {last};"
    ));
    // The last lesson has no next one, and a link to the web opens a tab of its own.
    browser.press("All lessons");
    browser.press("Words to know");
    let turn = browser.wait_for(
        "const goes = [...document.querySelectorAll('.lesson-turn button')];
         return goes.length > 0 && goes.map((go) => go.textContent);",
    );
    assert_eq!(turn, json!(["Back: Find bugs with the debugger"]));
    browser.press("All lessons");
    let web = browser.wait_for(
        "const link = document.querySelector('.lesson-footer a');
         return link && [link.target, link.rel, link.title];",
    );
    assert_eq!(
        web,
        json!(["_blank", "noopener noreferrer", "Needs the internet"])
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_lessons_pop_out_to_a_page_of_their_own() {
    let count = how_many();
    let browser = Browser::logged_in();
    browser.click("#lessons");
    browser.press("Make music");
    lesson_says(&browser, "Lesson");
    let blocks = browser.pages();
    browser.click("#lessons-out");
    // The panel closes, so the blocks get the room, and the lesson opens in a tab.
    browser.wait_for("return document.querySelector('#lessons-panel').hidden;");
    browser.until("the lessons open", || browser.pages().len() == 2);
    let lessons = browser
        .pages()
        .into_iter()
        .find(|page| !blocks.contains(page))
        .unwrap();
    browser.use_page(&lessons);
    browser.wait_for(
        "return location.pathname === '/lessons' && location.hash === '#make-music'
             && document.querySelector('.lesson-title')?.textContent === 'Make music';",
    );
    assert_eq!(
        browser.run("return document.title;"),
        json!("Make music - Zonk lessons")
    );
    browser.take_picture("lessons-page");
    // Turning a page changes the address, and the browser's Back goes back.
    browser.press("Next: Send Morse code");
    browser.wait_for("return location.hash === '#send-morse-code';");
    browser.run("history.back();");
    browser
        .wait_for("return document.querySelector('.lesson-title')?.textContent === 'Make music';");
    browser.press("All lessons");
    browser.wait_for("return location.hash === '' && document.title === 'Lessons - Zonk';");
    let picks = browser.run("return document.querySelectorAll('.lesson-pick').length;");
    assert_eq!(picks, json!(count));
    // An address with a lesson that isn't there shows the list.
    browser.go("/lessons#no-such-lesson");
    browser.wait_for("return document.querySelectorAll('.lesson-pick').length > 0;");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_lessons_page_asks_for_the_class_code_first() {
    let browser = Browser::open(Access::Code("rocket".into()), false);
    browser.go("/lessons");
    browser.wait_for_words("Open Zonk and type the class code first.");
    assert_eq!(
        browser.run("return document.querySelectorAll('.lesson-pick').length;"),
        json!(0)
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_breakpoint_opens_the_debugger_in_place_of_the_lessons() {
    let browser = Browser::logged_in();
    let id = browser.open_project("Lessons", &started(&[light("first", "on")]));
    right_click(&browser, "first");
    browser.press("Add breakpoint");
    browser.click("#lessons");
    lesson_says(&browser, "Get started");
    // Opening the project again keeps the lessons open.
    browser.reopen(&id);
    browser.wait_for("return !document.querySelector('#lessons-panel').hidden;");
    browser.click("#run");
    browser.wait_for("return !document.querySelector('#debugger-panel').hidden;");
    assert_eq!(
        open_panels(&browser),
        json!([[true, "true"], [false, "false"]])
    );
    browser.press("Continue");
    // The lessons are where they were.
    browser.click("#lessons");
    lesson_says(&browser, "Get started");
}
