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
        lesson_says(&browser, "Hello Zonk");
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
        lesson_says(&browser, "Hello Zonk");
        assert_eq!(
            open_panels(&browser),
            json!([[false, "false"], [true, "true"]])
        );
        browser.take_picture(&format!("lessons-{}", if dark { "dark" } else { "light" }));
        // The first lesson, with its steps and its blocks.
        browser.press("Hello Zonk");
        lesson_says(&browser, "Lesson 1 of");
        browser.wait_for("return !!document.querySelector('.lesson-blocks.is-drawn');");
        browser
            .run("document.querySelector('.lesson-blocks').scrollIntoView({ block: 'center' });");
        browser.take_picture(&format!(
            "lesson-hello-{}",
            if dark { "dark" } else { "light" }
        ));
        // The next one has two stacks side by side in one sample.
        browser.press("Next: Do things in order");
        lesson_says(&browser, "Lesson 2 of");
        browser.wait_for(
            "const all = [...document.querySelectorAll('.lesson-blocks')];
             return all.length === 3 && all.every((figure) => figure.classList.contains('is-drawn'));",
        );
        browser.run(
            "document.querySelectorAll('.lesson-blocks')[2].scrollIntoView({ block: 'center' });",
        );
        browser.take_picture(&format!(
            "lesson-order-{}",
            if dark { "dark" } else { "light" }
        ));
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
    assert_eq!(list[0], "Hello Zonk");
    lesson_says(&browser, "snapping blocks together");
    lesson_says(&browser, "CC BY-SA 4.0");
    browser.press("Hello Zonk");
    lesson_says(&browser, &format!("Lesson 1 of {count}"));
    assert_eq!(
        browser.run("return document.activeElement.textContent;"),
        json!("Hello Zonk")
    );
    // There is nothing before the first lesson.
    assert_eq!(
        browser.run(
            "return [...document.querySelectorAll('.lesson-turn button')].map((go) => go.textContent);"
        ),
        json!(["Next: Do things in order"])
    );
    browser.press("Next: Do things in order");
    lesson_says(&browser, &format!("Lesson 2 of {count}"));
    browser.press("Back: Hello Zonk");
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
    assert_eq!(turn, json!(["Back: When something isn't right"]));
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

/// What the samples in the open lesson show: whether each is drawn, its words, how wide and tall
/// it is, whether it can be reached, and whether its text is only for screen readers.
const SAMPLES: &str = "
    return [...document.querySelectorAll('.lesson-blocks')].map((figure) => {
        const drawn = figure.querySelector('.lesson-blocks-drawn');
        const box = drawn?.getBoundingClientRect();
        const words = [...(drawn?.querySelectorAll('.blocklyText') ?? [])].map((text) => text.textContent.replaceAll('\\u00a0', ' '));
        return [figure.classList.contains('is-drawn'), words.join(' '), Math.round(box?.width ?? 0),
                Math.round(box?.height ?? 0), drawn?.inert ?? false,
                figure.querySelector('pre').classList.contains('z-unseen')];
    });";

/// How many Blockly areas the page has.
const AREAS: &str = "return Blockly.Workspace.getAll().filter((area) => !area.isFlyout).length;";

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn samples_in_a_lesson_are_blocks_that_cant_be_moved() {
    for dark in [false, true] {
        let look = if dark { "dark" } else { "light" };
        let browser = Browser::logged_in_with(dark);
        browser.open_project("Samples", &started(&[light("light", "on")]));
        let areas = browser.run(AREAS);
        browser.click("#lessons");
        browser.press("Loops and choices");
        browser.wait_for(
            "const all = [...document.querySelectorAll('.lesson-blocks')];
             return all.length === 9 && all.every((figure) => figure.classList.contains('is-drawn'));",
        );
        let samples = browser.run(SAMPLES);
        let first = &samples[0];
        assert_eq!(first[0], json!(true));
        let words = first[1].as_str().unwrap();
        for part in ["when started", "repeat", "3", "print", "Hip hip hooray"] {
            assert!(words.contains(part), "{part} in {words}");
        }
        let (width, height) = (first[2].as_i64().unwrap(), first[3].as_i64().unwrap());
        assert!(width > 100 && height > 60, "{first}");
        assert_eq!(
            (&first[4], &first[5]),
            (&json!(true), &json!(true)),
            "{first}"
        );
        // The widest sample is wider than the panel, so it scrolls on its own.
        let widest = browser.run(
            "const all = [...document.querySelectorAll('.lesson-blocks')];
             const figure = all.reduce((wide, next) => next.scrollWidth > wide.scrollWidth ? next : wide);
             return [getComputedStyle(figure).overflowX, figure.scrollWidth > figure.clientWidth];",
        );
        assert_eq!(widest, json!(["auto", true]));
        // The editor keeps its keys: the blocks it acts on are still the project's.
        let main = browser
            .run("return !!Blockly.getMainWorkspace().getInjectionDiv().closest('#blocks');");
        assert_eq!(main, json!(true));
        assert_eq!(
            browser.run(AREAS).as_i64().unwrap(),
            areas.as_i64().unwrap() + 9
        );
        browser.take_picture(&format!("lesson-samples-{look}"));
        // The lesson ends in a game made of everything it taught.
        browser.run(
            "document.querySelectorAll('.lesson-blocks')[8].scrollIntoView({ block: 'center' });",
        );
        browser.take_picture(&format!("lesson-game-{look}"));
        // Another lesson puts the blocks away. The next one has only one sample.
        browser.press("Next: Find bugs with the debugger");
        lesson_says(&browser, "Find bugs with the debugger");
        browser.wait_for(&format!("{} === {areas} + 1;", AREAS.trim_end_matches(';')));
        assert_eq!(browser.run(SAMPLES).as_array().unwrap().len(), 1);
    }
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_lessons_page_draws_samples_as_blocks_too() {
    let browser = Browser::logged_in();
    browser.go("/lessons#make-music");
    browser.wait_for(
        "return document.querySelector('.lesson-blocks')?.classList.contains('is-drawn');",
    );
    let samples = browser.run(SAMPLES);
    let words = samples[0][1].as_str().unwrap();
    // The tunes it plays show their names.
    for part in ["set tempo to", "intro", "repeat", "verse", "chorus"] {
        assert!(words.contains(part), "{part} in {words}");
    }
    assert!(!words.contains("missing tune"), "{words}");
    // Socket names are dark on their white badge, on every color of block.
    let badges = browser.run(
        "return [...document.querySelectorAll('.lesson-blocks-drawn .zonk-socket text')]
             .map((text) => getComputedStyle(text).fill);",
    );
    let badges = badges.as_array().unwrap();
    assert!(badges.len() >= 3, "{badges:?}");
    assert!(
        badges.iter().all(|fill| fill == "rgb(20, 22, 31)"),
        "{badges:?}"
    );
    browser.take_picture("lessons-page-samples");
}

/// Whether the ring is around the first thing the selector finds: the ring is 7 pixels out on
/// every side, as far as the window goes.
fn ring_around(browser: &Browser, selector: &str) -> bool {
    ring_around_found(
        browser,
        &format!("document.querySelector({})", json!(selector)),
    )
}

/// The same, for the element a script finds.
fn ring_around_found(browser: &Browser, find: &str) -> bool {
    let found = browser.run(&format!(
        "const ring = document.querySelector('.pointer-ring')?.getBoundingClientRect();
         const part = ({find})?.getBoundingClientRect();
         // At the edge of the window, the ring stays inside it.
         const wanted = part && [Math.max(0, part.left - 7), Math.max(0, part.top - 7),
             Math.min(innerWidth, part.right + 7), Math.min(innerHeight, part.bottom + 7)];
         return !!ring && !!part && [ring.left, ring.top, ring.right, ring.bottom]
             .every((side, at) => Math.abs(side - wanted[at]) < 1.5);"
    ));
    found == json!(true)
}

fn no_ring(browser: &Browser) -> bool {
    browser.run("return !document.querySelector('.pointer-ring');") == json!(true)
}

/// Presses the button for a part that the open lesson names.
fn press_part(browser: &Browser, words: &str) {
    browser.run(&format!(
        "[...document.querySelectorAll('.lesson-part')].find((part) => part.textContent === {}).click();",
        json!(words)
    ));
}

/// What the step bar of the open lesson says, and which steps are on.
fn steps(browser: &Browser) -> Json {
    browser.run(
        "const bar = [...document.querySelectorAll('.lesson-steps')].find((bar) => !bar.hidden);
         if (!bar) return null;
         const list = bar.previousElementSibling;
         return [bar.querySelector('.lesson-steps-count').textContent,
                 bar.querySelector('[data-go=back]').disabled,
                 bar.querySelector('[data-go=next]').textContent,
                 [...list.children].map((item) => item.getAttribute('aria-current'))];",
    )
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_lesson_rings_the_parts_of_the_editor_it_names() {
    for dark in [false, true] {
        let look = if dark { "dark" } else { "light" };
        let browser = Browser::logged_in_with(dark);
        browser.open_project("Rings", &started(&[light("light", "on")]));
        browser.click("#lessons");
        browser.press("Set up your building space");
        lesson_says(&browser, "Keep the drawer open");
        // Only the names of parts are buttons: other bold words stay words.
        let parts = browser.run(
            "return [...document.querySelectorAll('.lesson-part')].map((part) => part.textContent);",
        );
        assert_eq!(parts, json!(["Keep open", "Lessons", "+", "−"]));
        press_part(&browser, "Keep open");
        browser.wait_for("return !!document.querySelector('.pointer-ring');");
        browser.until("the ring is around #keep-open", || {
            ring_around(&browser, "#keep-open")
        });
        let said = browser.run(
            "const said = document.querySelector('.lesson-said');
             return [said.textContent, said.classList.contains('z-unseen'), said.getAttribute('role')];",
        );
        assert_eq!(
            said,
            json!(["Keep open has a ring around it.", true, "status"])
        );
        browser.take_picture(&format!("lesson-ring-{look}"));
        // Pressing the part takes the ring away.
        browser.click("#keep-open");
        browser.wait_for("return !document.querySelector('.pointer-ring');");
        // The ring follows its part as the page moves.
        press_part(&browser, "+");
        browser.wait_for("return !!document.querySelector('.pointer-ring');");
        browser.until("the ring is around .blocklyZoomIn", || {
            ring_around(&browser, ".blocklyZoomIn")
        });
        browser.run("document.querySelector('#lessons-panel').style.width = '420px';");
        browser.until("the ring moves with the zoom button", || {
            ring_around(&browser, ".blocklyZoomIn")
        });
        // A part that isn't on the page now says so where it was pressed.
        browser.press("All lessons");
        browser.press("When something isn't right");
        press_part(&browser, "Show the block");
        let said = browser.wait_for(
            "const said = document.querySelector('.lesson-said');
             return said.textContent && [said.textContent, said.classList.contains('z-unseen'),
                 !!said.previousElementSibling.querySelector('.lesson-part')];",
        );
        assert_eq!(
            said,
            json!([
                "Show the block isn't on the page right now, so I can't show you where it is.",
                false,
                true
            ])
        );
        assert!(no_ring(&browser));
        // Closing the lessons takes the ring away.
        press_part(&browser, "ZONK!");
        browser.wait_for("return !!document.querySelector('.pointer-ring');");
        browser.until("the ring is around #run", || ring_around(&browser, "#run"));
        browser.click("#lessons");
        browser.wait_for("return !document.querySelector('.pointer-ring');");
    }
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn numbered_steps_go_one_at_a_time_and_ring_their_parts() {
    let browser = Browser::logged_in();
    browser.open_project("Steps", &started(&[light("light", "on")]));
    browser.click("#lessons");
    browser.press("Make your own blocks with functions");
    lesson_says(&browser, "Make a function");
    assert_eq!(steps(&browser), json!(null));
    browser.press("Show me step by step");
    let off = json!(null);
    let on = json!("step");
    assert_eq!(
        steps(&browser),
        json!(["Step 1 of 5", true, "Next", [&on, &off, &off, &off, &off]])
    );
    // The step names the Functions drawer, then its Make a function button. While the drawer is
    // closed, the ring is around the drawer, and stays as the drawer opens, to move to the button.
    browser.wait_for("return !!document.querySelector('.pointer-ring');");
    browser.take_picture("lesson-steps");
    browser.until("the ring is around the Functions drawer", || {
        ring_around_found(
            &browser,
            "[...document.querySelectorAll('.blocklyToolboxCategory')]
                 .find((drawer) => drawer.textContent.trim() === 'Functions')",
        )
    });
    browser.open_drawer("Functions");
    browser.until("the ring moves to Make a function", || {
        ring_around_found(
            &browser,
            "[...document.querySelectorAll('.blocklyFlyoutButton')]
                 .find((button) => button.textContent.trim() === 'Make a function')",
        )
    });
    // The steps are low in the lesson, and the drawer low in its list. Each scrolls into sight in
    // its own box, and the page around them stays still.
    assert_eq!(
        browser.run(
            "const body = document.querySelector('.lesson-body');
             const step = document.querySelector('ol.is-stepping > li.is-current').getBoundingClientRect();
             const box = body.getBoundingClientRect();
             return [document.scrollingElement.scrollTop, body.scrollTop > 0,
                     step.top >= box.top && step.bottom <= box.bottom];"
        ),
        json!([0, true, true])
    );
    // A step with no part has no ring.
    browser.click(".lesson-steps [data-go=next]");
    assert_eq!(
        steps(&browser),
        json!(["Step 2 of 5", false, "Next", [&off, &on, &off, &off, &off]])
    );
    assert!(no_ring(&browser));
    // Pressing a step goes straight to it, and the last one is Done.
    browser.run("document.querySelectorAll('ol.is-stepping > li')[4].click();");
    assert_eq!(
        steps(&browser),
        json!(["Step 5 of 5", false, "Done", [&off, &off, &off, &off, &on]])
    );
    browser.click(".lesson-steps [data-go=back]");
    assert_eq!(steps(&browser)[0], json!("Step 4 of 5"));
    browser.click(".lesson-steps [data-go=next]");
    browser.click(".lesson-steps [data-go=next]");
    assert_eq!(steps(&browser), json!(null));
    assert_eq!(
        browser.run("return document.activeElement.textContent;"),
        json!("Show me step by step")
    );
    // Another lesson stops the steps.
    browser.press("Show me step by step");
    browser.press("All lessons");
    assert_eq!(steps(&browser), json!(null));
    assert!(no_ring(&browser));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_lessons_page_rings_parts_in_the_editor_beside_it() {
    let browser = Browser::logged_in();
    browser.open_project("Beside", &started(&[light("light", "on")]));
    let editor = browser.pages();
    browser.click("#lessons");
    browser.press("Set up your building space");
    browser.click("#lessons-out");
    browser.until("the lessons open", || browser.pages().len() == 2);
    let lessons = browser
        .pages()
        .into_iter()
        .find(|page| !editor.contains(page))
        .unwrap();
    browser.use_page(&lessons);
    browser.wait_for("return !!document.querySelector('.lesson-part');");
    press_part(&browser, "Keep open");
    browser.use_page(&editor[0]);
    browser.wait_for("return !!document.querySelector('.pointer-ring');");
    browser.until("the ring is around #keep-open", || {
        ring_around(&browser, "#keep-open")
    });
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn every_part_a_lesson_can_ring_is_named_in_the_guide_and_can_be_found() {
    let guide = include_str!("../../../../docs/user-guide.md");
    let browser = Browser::logged_in();
    // With no project open, the welcome's button is the way to a new project.
    browser.wait_for_words("Pick a project");
    let found = browser.run(
        "const { findPart } = await import('/editor/pointer.js');
         return ['Pick a project', 'New project', 'My projects', 'Lessons']
             .map((words) => findPart(words)?.textContent.trim());",
    );
    assert_eq!(
        found,
        json!(["Pick a project", "Pick a project", "My projects", "Lessons"])
    );
    browser.open_project("Parts", &started(&[light("light", "on")]));
    let names = browser.run("return (await import('/editor/pointer.js')).PART_NAMES;");
    let names: Vec<&str> = names
        .as_array()
        .unwrap()
        .iter()
        .map(|name| name.as_str().unwrap())
        .collect();
    for name in &names {
        let named = [":", ".", ""]
            .iter()
            .any(|end| guide.contains(&format!("**{name}{end}**")));
        assert!(named, "**{name}** isn't in the guide");
    }
    browser.click("#debugger");
    browser.wait_for("return !document.querySelector('#debugger-panel').hidden;");
    // These show only at some times: while a run starts or stops, or after a problem.
    let sometimes = [
        "Stop",
        "Starting",
        "Running",
        "Paused",
        "Still on",
        "Show the block",
    ];
    let missing = browser.run(&format!(
        "const {{ findPart }} = await import('/editor/pointer.js');
         return {}.filter((words) => !{}.includes(words) && !findPart(words));",
        json!(names),
        json!(sometimes)
    ));
    assert_eq!(missing, json!([]));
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
fn the_lessons_page_says_when_it_cant_load_and_tries_again() {
    let browser = Browser::logged_in();
    browser.open_cut_off("/lessons#make-music", "/api/hello");
    browser.wait_for_words("I can't get the lessons. I can't reach the Pi.");
    browser.take_picture("lessons-page-cut-off");
    browser.reach_again();
    browser.press("Try again");
    browser
        .wait_for("return document.querySelector('.lesson-title')?.textContent === 'Make music';");
    assert_eq!(
        browser.run("return document.querySelectorAll('#lessons .problem').length;"),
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
    lesson_says(&browser, "Hello Zonk");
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
    lesson_says(&browser, "Hello Zonk");
}

/// The id of the block in the main area whose words start with these.
fn block_saying(browser: &Browser, words: &str) -> String {
    let id = browser.run(&format!(
        "const block = Blockly.getMainWorkspace().getAllBlocks(false)
             .find((block) => block.toString().startsWith({}));
         return block?.id ?? null;",
        json!(words)
    ));
    id.as_str()
        .unwrap_or_else(|| panic!("no block says {words}"))
        .to_owned()
}

/// Presses a button in the debugger. The lesson beside it has buttons with the same words, which
/// ring that part of the editor.
fn in_debugger(browser: &Browser, words: &str) {
    browser.run(&format!(
        "[...document.querySelectorAll('#debugger-panel button')]
             .find((button) => button.textContent === {}).click();",
        json!(words)
    ));
}

/// The lines in the console.
fn printed(browser: &Browser) -> Json {
    browser.run(
        "return [...document.querySelectorAll('#console-panel .console li:not(.is-empty)')].map((line) => line.textContent);",
    )
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_debugger_lesson_finds_its_planted_bug_with_a_breakpoint() {
    for dark in [false, true] {
        let look = if dark { "dark" } else { "light" };
        let browser = Browser::logged_in_with(dark);
        browser.click("#lessons");
        browser.press("Find bugs with the debugger");
        browser.wait_for("return !!document.querySelector('.lesson-blocks')?.dataset.blocks;");
        // The project is the lesson's own sample.
        let sample = browser
            .run("return JSON.parse(document.querySelector('.lesson-blocks').dataset.blocks);");
        browser.open_project("Add up", &sample);
        // Guess, then run: it prints 45, not 55.
        browser.click("#run");
        browser.until("it prints 45", || printed(&browser) == json!(["45"]));
        browser.wait_for("return document.querySelector('#state').textContent === 'Finished.';");
        // A breakpoint pauses before the first number is added, and count is 0.
        let add = block_saying(&browser, "change total by");
        right_click(&browser, &add);
        browser.press("Add breakpoint");
        browser.click("#run");
        browser.wait_for(&format!(
            "return document.querySelector('.zonk-paused')?.dataset.id === {};",
            json!(add)
        ));
        browser.wait_for(
            "const panel = document.querySelector('#debugger-panel');
             return !panel.hidden && panel.textContent.includes('count number0')
                 && panel.textContent.includes('total number0');",
        );
        browser.wait_for_words("Paused");
        // The picture shows the whole stack and the variables, with the console folded away.
        browser.click("#console");
        browser.wait_for(
            "return document.querySelector('#console').getAttribute('aria-expanded') === 'false';",
        );
        browser.run(
            "Blockly.getMainWorkspace().scrollCenter();
             [...document.querySelectorAll('#debugger-panel h3, #debugger-panel h2')]
                 .find((title) => title.textContent === 'Variables')?.scrollIntoView({ block: 'start' });",
        );
        browser.take_picture(&format!("lesson-debug-{look}"));
        // Continue runs round the loop to the breakpoint again.
        in_debugger(&browser, "Continue");
        browser.wait_for(
            "return document.querySelector('#debugger-panel').textContent.includes('count number1');",
        );
        // Fixed, it prints 55.
        let set = block_saying(&browser, "set count to");
        browser.run(&format!(
            "Blockly.getMainWorkspace().getBlockById({}).getInputTargetBlock('VALUE').setFieldValue(1, 'NUM');",
            json!(set)
        ));
        browser.wait_for_words("Stopped, because the blocks changed.");
        in_debugger(&browser, "Remove");
        browser.click("#run");
        browser.wait_for(
            "return [...document.querySelectorAll('#console-panel .console li')].some((line) => line.textContent === '55');",
        );
    }
}

/// Opens a lesson about parts and waits until its samples are drawn as blocks. Gives each one's
/// words.
fn parts_lesson(browser: &Browser, title: &str, count: usize) -> Vec<String> {
    browser.open_project("Parts", &started(&[light("light", "on")]));
    browser.click("#lessons");
    browser.press(title);
    browser.wait_for(&format!(
        "const all = [...document.querySelectorAll('.lesson-blocks')];
         return all.length === {count} && all.every((figure) => figure.classList.contains('is-drawn'));"
    ));
    let samples = browser.run(SAMPLES);
    samples
        .as_array()
        .unwrap()
        .iter()
        .map(|sample| sample[1].as_str().unwrap().to_owned())
        .collect()
}

/// Takes a picture with each of these samples in the middle of the lesson.
fn sample_pictures(browser: &Browser, look: &str, pictures: &[(usize, &str)]) {
    for (at, name) in pictures {
        browser.run(&format!(
            "document.querySelectorAll('.lesson-blocks')[{at}].scrollIntoView({{ block: 'center' }});
             document.scrollingElement.scrollTop = 0;"
        ));
        browser.take_picture(&format!("lesson-{name}-{look}"));
    }
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_digital_pins_lesson_draws_its_samples_as_blocks() {
    for dark in [false, true] {
        let look = if dark { "dark" } else { "light" };
        let browser = Browser::logged_in_with(dark);
        let words = parts_lesson(&browser, "Digital pins", 5);
        for (at, part) in [
            (0, "read digital"),
            (1, "touch sensor"),
            (2, "turn LED"),
            (3, "forever"),
            (4, "when button"),
        ] {
            assert!(words[at].contains(part), "{part} in {}", words[at]);
        }
        sample_pictures(&browser, look, &[(0, "digital"), (4, "doorbell")]);
    }
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_analog_pins_lesson_draws_its_samples_as_blocks() {
    for dark in [false, true] {
        let look = if dark { "dark" } else { "light" };
        let browser = Browser::logged_in_with(dark);
        let words = parts_lesson(&browser, "Analog pins", 4);
        for (at, part) in [
            (0, "read analog"),
            (1, "light level"),
            (2, "when light level"),
            (3, "else"),
        ] {
            assert!(words[at].contains(part), "{part} in {}", words[at]);
        }
        sample_pictures(&browser, look, &[(0, "analog"), (2, "night-light")]);
    }
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_types_lesson_draws_its_samples_as_blocks() {
    for dark in [false, true] {
        let look = if dark { "dark" } else { "light" };
        let browser = Browser::logged_in_with(dark);
        let words = parts_lesson(&browser, "Types", 2);
        for (at, part) in [(0, "Light is"), (0, "as a string"), (1, "Pressed")] {
            assert!(words[at].contains(part), "{part} in {}", words[at]);
        }
        sample_pictures(&browser, look, &[(0, "types")]);
    }
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn the_functions_lesson_draws_function_blocks_with_their_inputs() {
    for dark in [false, true] {
        let look = if dark { "dark" } else { "light" };
        let browser = Browser::logged_in_with(dark);
        let words = parts_lesson(&browser, "Make your own blocks with functions", 4);
        for (at, part) in [
            (1, "function blink times"),
            (1, "call blink times"),
            (2, "function countdown from"),
            (2, "change from by"),
            (3, "function average a b gives number"),
            (3, "return"),
            (3, "call average"),
        ] {
            assert!(words[at].contains(part), "{part} in {}", words[at]);
        }
        // Each sample has its own functions: the project's drawer has none.
        let functions = browser.run(
            "return Blockly.getMainWorkspace().getAllBlocks(false).some((block) => block.type.startsWith('zonk_function'));",
        );
        assert_eq!(functions, json!(false));
        sample_pictures(&browser, look, &[(1, "function"), (3, "average")]);
    }
}
