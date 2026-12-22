//! "ask" and "ask for a number": a line to type an answer in, under the console's lines.

use serde_json::{Value as Json, json};

use crate::{browser::Browser, number, started};

fn words(id: &str, text: &str) -> Json {
    json!({ "shadow": { "type": "zonk_text", "id": id, "fields": { "TEXT": text } } })
}

fn ask(kind: &str, id: &str, question: &str) -> Json {
    json!({ "block": {
        "type": kind, "id": id, "inputs": { "QUESTION": words(&format!("{id}-q"), question) },
    } })
}

/// Asks for a name and says hello, then asks for an age and prints the next one.
fn hello() -> Json {
    let hi = json!({
        "type": "zonk_print", "id": "hi", "inputs": { "TEXT": { "block": {
            "type": "zonk_join", "id": "join",
            "inputs": { "A": words("hi-a", "Hi "), "B": ask("zonk_ask", "name", "What's your name?") },
        } } },
    });
    let older = json!({
        "type": "zonk_print", "id": "older", "inputs": { "TEXT": { "block": {
            "type": "zonk_math", "id": "plus", "fields": { "OP": "plus" },
            "inputs": {
                "A": ask("zonk_ask_number", "age", "How old are you?"),
                "B": number("one", 1.0),
            },
        } } },
    });
    started(&[hi, older])
}

/// The console's lines.
fn lines(browser: &Browser) -> Json {
    browser.run("return [...document.querySelectorAll('#console-lines li')].map((line) => line.textContent)")
}

fn wait_for_line(browser: &Browser, line: &str) {
    browser.wait_for(&format!(
        "return [...document.querySelectorAll('#console-lines li')].some((line) => line.textContent === {})",
        json!(line)
    ));
}

/// Whether the line to answer in can be seen, and the question it is for.
fn answer_line(browser: &Browser) -> Json {
    browser.run(
        "const line = document.querySelector('#console-answer');
         const typed = document.querySelector('#console-answer-text');
         return [line.checkVisibility(), typed.getAttribute('aria-label'), typed.inputMode];",
    )
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn an_answer_typed_under_the_console_goes_to_the_question() {
    for dark in [false, true] {
        let browser = Browser::logged_in_with(dark);
        browser.open_project("Hello", &hello());
        // Closed on purpose: a question opens it anyway.
        browser.click("#console");
        browser.click("#console");
        assert_eq!(
            browser.run("return localStorage.getItem('zonk-console-open')"),
            "false"
        );
        browser.click("#debugger");
        browser.click("#run");
        browser.wait_for("return document.querySelector('#console-answer').checkVisibility()");
        assert_eq!(
            answer_line(&browser),
            json!([true, "What's your name?", "text"])
        );
        // ZONK! was just pressed, so typing goes straight to the answer, and the line pops.
        assert_eq!(
            browser.run(
                "return [document.activeElement.id,
                         document.querySelector('#console-answer').classList.contains('is-new')]"
            ),
            json!(["console-answer-text", true])
        );
        browser.wait_for(
            "return document.querySelector('#debugger-panel').textContent
                 .includes('Waiting for an answer in the console')",
        );
        browser.take_picture(&format!("asking-{}", if dark { "dark" } else { "light" }));

        browser.type_in("#console-answer-text", "Sam\u{e007}");
        wait_for_line(&browser, "Hi Sam");
        browser.wait_for(
            "return document.querySelector('#console-answer-text').getAttribute('aria-label') === 'How old are you?'",
        );
        assert_eq!(
            answer_line(&browser),
            json!([true, "How old are you?", "decimal"])
        );
        assert_eq!(
            browser.run("return document.querySelector('#console-answer-text').value"),
            ""
        );

        // Not a number: it says so, and asks again.
        browser.type_in("#console-answer-text", "ten\u{e007}");
        wait_for_line(
            &browser,
            "\"ten\" isn't a number. Type a number, such as 7, then press Enter.",
        );
        assert_eq!(answer_line(&browser)[0], true);
        browser.type_in("#console-answer-text", "11\u{e007}");
        wait_for_line(&browser, "12");
        browser.wait_for("return document.querySelector('#console-answer').hidden");
        assert_eq!(
            lines(&browser),
            json!([
                "What's your name?",
                "Sam",
                "Hi Sam",
                "How old are you?",
                "ten",
                "\"ten\" isn't a number. Type a number, such as 7, then press Enter.",
                "11",
                "12",
            ])
        );
    }
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_page_that_is_only_looking_cant_answer_and_stop_ends_the_question() {
    let browser = Browser::logged_in();
    let id = browser.open_project("Hello", &hello());
    browser.click("#run");
    browser.wait_for("return document.querySelector('#console-answer').checkVisibility()");
    browser.another_page();
    browser.reopen(&id);
    browser.wait_for_words("open somewhere else");
    browser.click("#console");
    wait_for_line(&browser, "What's your name?");
    assert_eq!(answer_line(&browser)[0], false);
    browser.press("Take over");
    browser.wait_for("return document.querySelector('#console-answer').checkVisibility()");
    browser.click("#run");
    browser.wait_for("return document.querySelector('#console-answer').hidden");
}
