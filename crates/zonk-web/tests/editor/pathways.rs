//! Teachers' pathways in the Lessons panel: a picker for the Zonk guide or a pathway, and the
//! chosen pathway's tabs of lessons.

use serde_json::{Value as Json, json};
use zonk_web::PathwayFiles;

use crate::{browser::Browser, light, started};

/// A pathway with these notes, by path and text.
fn pathway(id: &str, notes: &[(&str, &str)]) -> PathwayFiles {
    PathwayFiles {
        id: id.into(),
        notes: notes
            .iter()
            .map(|(path, text)| ((*path).to_owned(), (*text).to_owned()))
            .collect(),
        pictures: Vec::new(),
        projects: Vec::new(),
    }
}

/// A pathway with two tabs, which needs a module this Pi hasn't got.
fn club_week() -> PathwayFiles {
    pathway(
        "Club week",
        &[
            (
                "Pathway.md",
                "---\ntitle: Our club week\nmodules: [buzzer, rocket_engine]\n---\nFive days of Zonk.\n",
            ),
            ("1 Day one/Day one.md", "Lights and buttons today.\n"),
            (
                "1 Day one/1 Lights.md",
                "Open the drawer and press **Keep open**.\n\n1. Press **Keep open**.\n2. Press **ZONK!**\n\nThen go on to [[Loops]].\n",
            ),
            ("1 Day one/2 Buttons.md", "Press a button.\n"),
            ("2 Day two/1 Loops.md", "Loops go round and round.\n"),
        ],
    )
}

fn taster() -> PathwayFiles {
    pathway(
        "Taster",
        &[
            ("Pathway.md", "---\ntitle: A taster\n---\n"),
            ("Try it/Blink.md", "Blink a light.\n"),
        ],
    )
}

fn lesson_says(browser: &Browser, words: &str) {
    browser.wait_for(&format!(
        "return document.querySelector('.lesson-body')?.textContent.includes({});",
        json!(words)
    ));
}

/// What the top of the panel shows: the picker's choices and the chosen one, the tabs and the
/// chosen one, and the lessons listed.
fn shown(browser: &Browser) -> Json {
    browser.run(
        "const picker = document.querySelector('.lesson-picker');
         const words = (selector) => [...document.querySelectorAll(selector)].map((found) => found.textContent);
         return [picker && [...picker.options].map((option) => option.textContent),
                 picker && picker.selectedOptions[0].textContent,
                 words('.lesson-tab'), words('.lesson-tab[aria-current]'), words('.lesson-pick')];",
    )
}

/// Picks one of the picker's choices, by its words, as a student would.
fn pick(browser: &Browser, title: &str) {
    browser.run(&format!(
        "const picker = document.querySelector('.lesson-picker');
         picker.value = [...picker.options].find((option) => option.textContent === {}).value;
         picker.dispatchEvent(new Event('change'));",
        json!(title)
    ));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn without_pathways_the_panel_has_no_picker() {
    let browser = Browser::logged_in();
    browser.click("#lessons");
    lesson_says(&browser, "Hello Zonk");
    assert_eq!(
        browser.run("return document.querySelectorAll('.lesson-picker, .lesson-head').length;"),
        json!(0)
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_pathway_and_a_tab_choose_the_lessons_and_the_choice_comes_back() {
    for dark in [false, true] {
        let look = if dark { "dark" } else { "light" };
        let browser = Browser::logged_in_with_pathways(vec![club_week(), taster()], dark);
        browser.click("#lessons");
        lesson_says(&browser, "Hello Zonk");
        let guide = shown(&browser);
        assert_eq!(guide[0], json!(["Zonk guide", "Our club week", "A taster"]));
        assert_eq!(guide[1], "Zonk guide");
        assert_eq!(guide[2], json!([]));
        // Picking a pathway opens its first tab, with the pathway's words and the tab's.
        pick(&browser, "Our club week");
        lesson_says(&browser, "Five days of Zonk.");
        lesson_says(&browser, "Lights and buttons today.");
        lesson_says(
            &browser,
            "This pathway needs modules this Pi hasn't got: rocket_engine.",
        );
        assert_eq!(
            shown(&browser),
            json!([
                ["Zonk guide", "Our club week", "A taster"],
                "Our club week",
                ["Day one", "Day two"],
                ["Day one"],
                ["Lights", "Buttons"]
            ])
        );
        browser.take_picture(&format!("pathway-tab-{look}"));
        // The picker and the tabs are big enough to tap, and the chosen tab is marked by more
        // than its color.
        let sizes = browser.run(
            "return [...document.querySelectorAll('.lesson-picker, .lesson-tab')]
                 .map((part) => part.getBoundingClientRect().height >= 44);",
        );
        assert_eq!(sizes, json!([true, true, true]));
        // A tab lists its own lessons, and a lesson counts within its tab.
        browser.press("Day two");
        browser.wait_for("return document.querySelector('.lesson-tab[aria-current]')?.textContent === 'Day two';");
        assert_eq!(shown(&browser)[4], json!(["Loops"]));
        assert!(
            !browser
                .run("return document.querySelector('.lesson-body').textContent;")
                .as_str()
                .unwrap()
                .contains("Five days of Zonk.")
        );
        browser.press("Day one");
        browser.press("Lights");
        lesson_says(&browser, "Lesson 1 of 2");
        browser.press("Next: Buttons");
        lesson_says(&browser, "Lesson 2 of 2");
        browser.press("Back: Lights");
        // A link to a lesson in another tab opens it, with its tab chosen.
        browser.click(".lesson-text a[href='#club-week/day-two/loops']");
        lesson_says(&browser, "Loops go round and round.");
        browser.wait_for("return document.querySelector('.lesson-tab[aria-current]')?.textContent === 'Day two';");
        lesson_says(&browser, "Lesson 1 of 1");
        browser.take_picture(&format!("pathway-lesson-{look}"));
        // The pathway, tab and lesson come back when the page loads again.
        browser.go("/");
        browser.wait_for("return document.querySelector('#projects')?.disabled === false");
        browser.click("#lessons");
        lesson_says(&browser, "Loops go round and round.");
        assert_eq!(shown(&browser)[1], "Our club week");
        // All lessons goes back to the tab's list, and the Zonk guide is a pick away.
        browser.press("All lessons");
        browser.wait_for("return document.querySelectorAll('.lesson-pick').length === 1;");
        pick(&browser, "Zonk guide");
        lesson_says(&browser, "Hello Zonk");
        assert_eq!(shown(&browser)[2], json!([]));
        // A pathway with one tab shows no tabs.
        pick(&browser, "A taster");
        lesson_says(&browser, "Blink");
        assert_eq!(shown(&browser)[2], json!([]));
        assert_eq!(shown(&browser)[4], json!(["Blink"]));
    }
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_pathway_that_has_gone_falls_back_to_the_zonk_guide() {
    let mut browser = Browser::logged_in_with_pathways(vec![club_week(), taster()], false);
    browser.click("#lessons");
    lesson_says(&browser, "Hello Zonk");
    pick(&browser, "Our club week");
    browser.press("Lights");
    lesson_says(&browser, "Lesson 1 of 2");
    // The teacher takes the pathway off the card, and the Pi starts again.
    browser.set_pathways(vec![taster()]);
    browser.restart_zonk();
    browser.go("/");
    browser.wait_for("return document.querySelector('#projects')?.disabled === false");
    browser.click("#lessons");
    lesson_says(&browser, "Hello Zonk");
    let guide = shown(&browser);
    assert_eq!(guide[0], json!(["Zonk guide", "A taster"]));
    assert_eq!(guide[1], "Zonk guide");
    // With no pathways left, the picker goes too.
    browser.set_pathways(Vec::new());
    browser.restart_zonk();
    browser.go("/");
    browser.wait_for("return document.querySelector('#projects')?.disabled === false");
    browser.click("#lessons");
    lesson_says(&browser, "Hello Zonk");
    assert_eq!(
        browser.run("return document.querySelectorAll('.lesson-picker').length;"),
        json!(0)
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_pathway_lesson_rings_parts_and_goes_step_by_step() {
    let browser = Browser::logged_in_with_pathways(vec![club_week()], false);
    browser.open_project("Rings", &started(&[light("light", "on")]));
    browser.click("#lessons");
    lesson_says(&browser, "Hello Zonk");
    pick(&browser, "Our club week");
    browser.press("Lights");
    lesson_says(&browser, "Open the drawer");
    browser.run(
        "[...document.querySelectorAll('.lesson-part')].find((part) => part.textContent === 'Keep open').click();",
    );
    browser.wait_for("return !!document.querySelector('.pointer-ring');");
    lesson_says(&browser, "Keep open has a ring around it.");
    browser.press("Show me step by step");
    lesson_says(&browser, "Step 1 of 2");
    browser.press("Next");
    lesson_says(&browser, "Step 2 of 2");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn popping_out_keeps_the_pathway_tab_and_lesson_and_back_goes_back() {
    let browser = Browser::logged_in_with_pathways(vec![club_week(), taster()], false);
    browser.click("#lessons");
    lesson_says(&browser, "Hello Zonk");
    pick(&browser, "Our club week");
    browser.press("Lights");
    lesson_says(&browser, "Lesson 1 of 2");
    let blocks = browser.pages();
    browser.click("#lessons-out");
    browser.until("the lessons open", || browser.pages().len() == 2);
    let lessons = browser
        .pages()
        .into_iter()
        .find(|page| !blocks.contains(page))
        .unwrap();
    browser.use_page(&lessons);
    browser.wait_for(
        "return location.pathname === '/lessons' && location.hash === '#club-week/day-one/lights'
             && document.querySelector('.lesson-title')?.textContent === 'Lights';",
    );
    assert_eq!(
        browser.run("return document.title;"),
        json!("Lights - Zonk lessons")
    );
    assert_eq!(shown(&browser)[3], json!(["Day one"]));
    // Each lesson, tab and pathway picked is a step that Back goes back through.
    browser.press("Next: Buttons");
    browser.wait_for("return location.hash === '#club-week/day-one/buttons';");
    browser.press("Day two");
    browser.wait_for("return location.hash === '#club-week/day-two';");
    pick(&browser, "A taster");
    browser.wait_for("return location.hash === '#taster/try-it';");
    browser.run("history.back();");
    browser.wait_for(
        "return document.querySelector('.lesson-tab[aria-current]')?.textContent === 'Day two';",
    );
    browser.run("history.back();");
    browser.wait_for("return document.querySelector('.lesson-title')?.textContent === 'Buttons';");
    browser.run("history.forward();");
    browser.wait_for("return location.hash === '#club-week/day-two' && !document.querySelector('.lesson-title');");
    // Picking the Zonk guide goes back to its list, at the page's plain address.
    pick(&browser, "Zonk guide");
    browser.wait_for("return location.hash === '' && document.title === 'Lessons - Zonk';");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn an_address_opens_a_pathway_lesson_and_old_guide_addresses_still_work() {
    for dark in [false, true] {
        let look = if dark { "dark" } else { "light" };
        let browser = Browser::logged_in_with_pathways(vec![club_week()], dark);
        browser.go("/lessons#club-week/day-two/loops");
        lesson_says(&browser, "Loops go round and round.");
        assert_eq!(shown(&browser)[1], "Our club week");
        assert_eq!(shown(&browser)[3], json!(["Day two"]));
        browser.take_picture(&format!("pathway-page-{look}"));
        browser.go("/lessons#make-music");
        browser.wait_for(
            "return document.querySelector('.lesson-title')?.textContent === 'Make music';",
        );
        assert_eq!(shown(&browser)[1], "Zonk guide");
        // A pathway address that has gone shows the Zonk guide's list.
        browser.go("/lessons#gone-week/day-one/lights");
        browser.wait_for("return document.querySelectorAll('.lesson-pick').length > 5;");
        assert_eq!(shown(&browser)[1], "Zonk guide");
    }
}

/// A picture far wider than any lesson.
const WIDE: &str = "<svg xmlns='http://www.w3.org/2000/svg' width='2000' height='400' viewBox='0 0 2000 400'><rect width='2000' height='400' fill='#808080'/></svg>";

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_pathway_picture_shows_in_its_lesson_no_wider_than_the_lesson() {
    let mut week = club_week();
    week.notes.push((
        "1 Day one/3 Wiring.md".into(),
        "How it plugs in:\n\n![[wiring.svg|The wiring]]\n".into(),
    ));
    week.pictures = vec![("attachments/wiring.svg".into(), WIDE.as_bytes().to_vec())];
    let browser = Browser::logged_in_with_pathways(vec![week], false);
    for (place, panel) in [("/", true), ("/lessons#club-week/day-one/wiring", false)] {
        browser.go(place);
        if panel {
            browser.wait_for("return document.querySelector('#projects')?.disabled === false");
            browser.click("#lessons");
            lesson_says(&browser, "Hello Zonk");
            pick(&browser, "Our club week");
            browser.press("Wiring");
        }
        lesson_says(&browser, "How it plugs in:");
        let picture = browser.wait_for(
            "const picture = document.querySelector('.lesson-picture');
             if (!picture?.complete || picture.naturalWidth === 0) return false;
             const text = picture.closest('.lesson-text').getBoundingClientRect();
             const box = picture.getBoundingClientRect();
             return [picture.alt, picture.naturalWidth, box.width > 100, box.width <= text.width + 0.5];",
        );
        assert_eq!(picture, json!(["The wiring", 2000, true, true]), "{place}");
        browser.take_picture(&format!(
            "pathway-picture-{}",
            if panel { "panel" } else { "page" }
        ));
    }
}

/// A pathway whose first lesson brings a project to start from, and whose second doesn't.
fn with_starter() -> PathwayFiles {
    let mut files = pathway(
        "Taster",
        &[
            ("Pathway.md", "---\ntitle: A taster\n---\n"),
            (
                "Try it/1 Blink.md",
                "---\nstarter: Blink.json\n---\nBlink a light.\n",
            ),
            ("Try it/2 Plain.md", "Only words.\n"),
        ],
    );
    let blocks = started(&[light("light", "on")]);
    files.projects = vec![("starters/Blink.json".into(), blocks.to_string())];
    files
}

/// A lesson title longer than a project's name can be.
const LONG_TITLE: &str = "Make a light blink on and off again and again";

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_lesson_with_a_long_title_makes_a_project_with_a_name_the_pi_takes() {
    let mut files = with_starter();
    files.notes.push((
        format!("Try it/3 {LONG_TITLE}.md"),
        "---\nstarter: Blink.json\n---\nBlink for a long time.\n".into(),
    ));
    let browser = Browser::logged_in_with_pathways(vec![files], false);
    browser.open_project("Mine", &started(&[]));
    browser.click("#lessons");
    lesson_says(&browser, "Hello Zonk");
    pick(&browser, "A taster");
    browser.press(LONG_TITLE);
    lesson_says(&browser, "Blink for a long time.");
    browser.press("Start from this project");
    let cut: String = LONG_TITLE.chars().take(zonk_store::LONGEST_NAME).collect();
    let wanted = cut.trim_end().to_owned();
    assert!(LONG_TITLE.chars().count() > zonk_store::LONGEST_NAME);
    lesson_says(
        &browser,
        &format!("I made a new project called {wanted}. It's open now."),
    );
    assert_eq!(project_names(&browser), [wanted.as_str(), "Mine"]);
}

/// The names of the projects on the Pi, in order.
fn project_names(browser: &Browser) -> Vec<String> {
    let mut names: Vec<String> = browser
        .store
        .list()
        .into_iter()
        .map(|found| found.name)
        .collect();
    names.sort();
    names
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_lesson_s_button_makes_a_new_project_from_its_blocks_and_opens_it() {
    let browser = Browser::logged_in_with_pathways(vec![with_starter()], false);
    let mine = browser.open_project("Mine", &started(&[]));
    let before = browser.saved_text(&mine);
    browser.click("#lessons");
    lesson_says(&browser, "Hello Zonk");
    pick(&browser, "A taster");
    // A lesson with no project to start from has no button.
    browser.press("Plain");
    lesson_says(&browser, "Only words.");
    assert_eq!(
        browser.run("return document.querySelectorAll('.lesson-start').length;"),
        json!(0)
    );
    browser.press("Back: Blink");
    lesson_says(&browser, "Blink a light.");
    let tall = browser.run(
        "return document.querySelector('.lesson-start button').getBoundingClientRect().height;",
    );
    assert!(tall.as_f64().unwrap() >= 44.0, "{tall}");
    browser.take_picture("lesson-starter");
    browser.press("Start from this project");
    // The new project is named after the lesson, is open, and has the lesson's blocks.
    browser.wait_for("return document.querySelector('#name').textContent === 'Blink';");
    lesson_says(
        &browser,
        "I made a new project called Blink. It's open now.",
    );
    assert_eq!(project_names(&browser), ["Blink", "Mine"]);
    browser.wait_for(
        "return Blockly.getMainWorkspace().getAllBlocks().some((block) => block.type.startsWith('mod:'));",
    );
    let made = browser
        .store
        .list()
        .into_iter()
        .find(|found| found.name == "Blink")
        .unwrap();
    let saved = browser.saved_text(&made.id);
    assert!(saved.contains("mod:led_button:set_light"), "{saved}");
    // The project that was open is as it was.
    assert_eq!(browser.saved_text(&mine), before);
    // Pressing again makes another, and never writes over the first.
    browser.press("Start from this project");
    browser.wait_for("return document.querySelector('#name').textContent === 'Blink 2';");
    assert_eq!(project_names(&browser), ["Blink", "Blink 2", "Mine"]);
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn on_the_lessons_page_the_button_makes_the_project_and_says_where_it_is() {
    let browser = Browser::logged_in_with_pathways(vec![with_starter()], false);
    browser.go("/lessons#taster/try-it/blink");
    browser.wait_for("return document.querySelector('.lesson-start button') !== null;");
    browser.press("Start from this project");
    browser.wait_for(
        "return document.body.textContent.includes('I made a new project called Blink. Look for it in');",
    );
    assert_eq!(project_names(&browser), ["Blink"]);
}
