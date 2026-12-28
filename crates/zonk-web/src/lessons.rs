//! The user guide as lessons, for the editor and its own page. Each `##` section of
//! `docs/user-guide.md` is one lesson, so the guide stays the only copy. The guide is read into the
//! program when it is built, so the Pi always has the lessons for the Zonk it runs, without the
//! internet. Its block samples, written as text, are shown as blocks: see [`crate::samples`].

use pulldown_cmark::{CodeBlockKind, CowStr, Event, Options, Parser, Tag, TagEnd, html};
use serde_json::{Value as Json, json};

use zonk_blocks::{Samples, Unreadable};

const GUIDE: &str = include_str!("../../../docs/user-guide.md");
/// Where links to the other documents go. They need the internet.
const DOCUMENTS: &str = "https://github.com/optechadam/Zonk/blob/main/docs/";
/// A code block in the guide with this language is a block sample.
const SAMPLE: &str = "zonk";

/// The user guide, cut into lessons.
#[derive(Debug)]
pub(crate) struct Lessons {
    /// What comes before the first lesson.
    pub(crate) intro: String,
    pub(crate) lessons: Vec<Lesson>,
    /// What comes after the last lesson, such as the license.
    pub(crate) footer: String,
}

/// One section of the guide, or one note of a pathway.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lesson {
    /// Its name in links, made from its title.
    pub slug: String,
    /// Its title, as the list shows it.
    pub title: String,
    /// What it says, as HTML.
    pub html: String,
    /// The address of the project it starts from, if a pathway's lesson names one. The guide's
    /// lessons have none.
    pub starter: Option<String>,
}

/// The lessons, as `/api/lessons` gives them, with samples shown as the blocks in `blocks`, the
/// editor's list. A sample that this Pi's blocks can't show stays text.
pub(crate) fn lessons_json(blocks: &Json) -> String {
    read(GUIDE, &samples_of(blocks)).to_json().to_string()
}

/// The words of the blocks in `blocks`, the editor's list, for reading samples.
pub(crate) fn samples_of(blocks: &Json) -> Samples {
    let definitions = blocks.get("blocks").and_then(Json::as_array);
    Samples::new(definitions.map(Vec::as_slice).unwrap_or_default())
}

impl Lesson {
    /// The lesson as `/api/lessons` gives it.
    pub(crate) fn to_json(&self) -> Json {
        let mut lesson = json!({"slug": self.slug, "title": self.title, "html": self.html});
        if let (Some(starter), Some(lesson)) = (&self.starter, lesson.as_object_mut()) {
            lesson.insert("starter".into(), json!(starter));
        }
        lesson
    }
}

impl Lessons {
    /// Built by hand, as turning plain text into JSON can't fail, so there is no error to lose.
    fn to_json(&self) -> Json {
        let lessons: Vec<Json> = self.lessons.iter().map(Lesson::to_json).collect();
        json!({"intro": self.intro, "lessons": lessons, "footer": self.footer})
    }
}

/// Cuts a guide into lessons. Lines in a code block are never headings.
fn read(markdown: &str, samples: &Samples) -> Lessons {
    let mut intro = String::new();
    let mut footer = String::new();
    let mut sections: Vec<(String, String)> = Vec::new();
    let mut in_code = false;
    let mut after_end = false;
    for line in markdown.lines() {
        if line.trim_start().starts_with("```") {
            in_code = !in_code;
        }
        let heading = (!in_code).then(|| line.strip_prefix("## ")).flatten();
        if let Some(title) = heading {
            sections.push((title.trim().to_owned(), String::new()));
            continue;
        }
        if !in_code && line.trim() == "---" && !sections.is_empty() {
            after_end = true;
            continue;
        }
        if !in_code && sections.is_empty() && line.starts_with("# ") {
            // The guide's own title. The page has its own.
            continue;
        }
        let into = if after_end {
            &mut footer
        } else if let Some((_, body)) = sections.last_mut() {
            body
        } else {
            &mut intro
        };
        into.push_str(line);
        into.push('\n');
    }
    Lessons {
        intro: to_html(&intro, samples),
        lessons: sections
            .into_iter()
            .map(|(title, body)| Lesson {
                slug: slug(&title),
                html: to_html(&body, samples),
                title,
                starter: None,
            })
            .collect(),
        footer: to_html(&footer, samples),
    }
}

/// A title as a link name: small letters and digits, with a dash between words.
pub(crate) fn slug(title: &str) -> String {
    // The way GitHub names a heading, so a link in the guide works there and here.
    title
        .trim()
        .chars()
        .filter(|letter| letter.is_alphanumeric() || matches!(letter, ' ' | '-' | '_'))
        .flat_map(char::to_lowercase)
        .map(|letter| if letter == ' ' { '-' } else { letter })
        .collect()
}

/// Markdown as HTML. HTML written in the guide is shown as text, never used, and links to other
/// documents go to them on GitHub. Block samples carry their blocks.
fn to_html(markdown: &str, samples: &Samples) -> String {
    let mut events = Vec::new();
    // A sample's events, kept until its end shows whether it can be blocks.
    let mut sample: Option<Vec<Event<'_>>> = None;
    for event in Parser::new_ext(markdown, Options::ENABLE_TABLES).map(own_event) {
        match (sample.as_mut(), event) {
            (None, event @ Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(_))))
                if starts_sample(&event) =>
            {
                sample = Some(vec![event]);
            }
            (Some(kept), event @ Event::End(TagEnd::CodeBlock)) => {
                kept.push(event);
                events.extend(as_blocks(kept, samples));
                sample = None;
            }
            (Some(kept), event) => kept.push(event),
            (None, event) => events.push(event),
        }
    }
    events.extend(sample.into_iter().flatten());
    let mut out = String::new();
    html::push_html(&mut out, events.into_iter());
    out
}

/// Shows HTML in the guide as text, and sends links to other documents to GitHub.
fn own_event(event: Event<'_>) -> Event<'_> {
    match event {
        Event::Html(text) | Event::InlineHtml(text) => Event::Text(text),
        Event::Start(Tag::Link {
            link_type,
            dest_url,
            title,
            id,
        }) => Event::Start(Tag::Link {
            link_type,
            dest_url: elsewhere(dest_url),
            title,
            id,
        }),
        other => other,
    }
}

pub(crate) fn starts_sample(event: &Event<'_>) -> bool {
    matches!(event, Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(language))) if language.as_ref() == SAMPLE)
}

/// A sample's code block, as a figure with its blocks and its text, which the page shows in
/// place of the blocks to screen readers. One that can't be blocks stays as it was.
fn as_blocks<'a>(kept: &mut Vec<Event<'a>>, samples: &Samples) -> Vec<Event<'a>> {
    let text: String = kept
        .iter()
        .filter_map(|event| match event {
            Event::Text(text) => Some(text.as_ref()),
            _ => None,
        })
        .collect();
    match sample_figure(&text, samples) {
        Ok(figure) => vec![Event::Html(figure.into())],
        Err(why) => {
            tracing::warn!("a block sample in the lessons stays text, {why}: {text}");
            std::mem::take(kept)
        }
    }
}

/// A sample's text as a figure with its blocks and its text, or why this Pi's blocks can't show
/// it.
pub(crate) fn sample_figure(text: &str, samples: &Samples) -> Result<String, Unreadable> {
    let project = samples.read(text)?;
    Ok(format!(
        "<figure class=\"lesson-blocks\" data-blocks=\"{}\"><pre><code>{}</code></pre></figure>\n",
        escape(&project.to_string()),
        escape(text),
    ))
}

/// Text that is safe in HTML, in an element or an attribute in double quotes.
pub(crate) fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A link to another document in `docs/`, such as `teacher-guide.md`, goes to it on GitHub.
fn elsewhere(link: CowStr<'_>) -> CowStr<'_> {
    let local = !link.contains(':') && !link.starts_with('#') && link.ends_with(".md");
    if local {
        CowStr::from(format!("{DOCUMENTS}{}", link.trim_start_matches("./")))
    } else {
        link
    }
}

#[cfg(test)]
mod tests {
    use zonk_board::{Board, MemoryBoard};
    use zonk_modules::Modules;

    use super::*;
    use zonk_blocks::editor_blocks;

    /// The blocks of the editor, with every module.
    fn editor() -> Json {
        let sockets = MemoryBoard::new().sockets();
        editor_blocks(&Modules::read(&[], &sockets), &sockets)
    }

    fn samples() -> Samples {
        Samples::new(editor()["blocks"].as_array().unwrap())
    }

    /// No blocks, so every sample stays text.
    fn no_samples() -> Samples {
        Samples::new(&[])
    }

    /// The lessons a student goes through, in order: the language with nothing plugged in, then
    /// finding bugs, then "for" and lists, then the parts and PWM, then types and functions. Then the sections to look things
    /// up in.
    const LESSONS: [&str; 21] = [
        "Hello Zonk",
        "Do things in order",
        "Loops and choices",
        "Find bugs with the debugger",
        "Count with for",
        "Keep a list",
        "Digital pins",
        "Analog pins",
        "PWM",
        "More parts",
        "Measure distance",
        "Make music",
        "Send Morse code",
        "Types",
        "Make your own blocks with functions",
        "Set up your building space",
        "Your work is saved for you",
        "Copy, rename and delete",
        "Keep it running",
        "When something isn't right",
        "Words to know",
    ];

    #[test]
    fn the_lessons_go_from_the_language_to_the_parts_to_types_and_functions() {
        let lessons = read(GUIDE, &no_samples());
        let found: Vec<&str> = lessons
            .lessons
            .iter()
            .map(|lesson| lesson.title.as_str())
            .collect();
        assert_eq!(found, LESSONS);
    }

    #[test]
    fn each_section_of_the_guide_is_a_lesson_in_order() {
        let lessons = read(GUIDE, &no_samples());
        let titles: Vec<&str> = GUIDE
            .lines()
            .filter_map(|line| line.strip_prefix("## "))
            .collect();
        let found: Vec<&str> = lessons
            .lessons
            .iter()
            .map(|lesson| lesson.title.as_str())
            .collect();
        assert_eq!(found, titles);
        assert!(lessons.lessons.len() > 10);
        let mut slugs: Vec<&str> = lessons
            .lessons
            .iter()
            .map(|lesson| lesson.slug.as_str())
            .collect();
        assert!(slugs.iter().all(|slug| !slug.is_empty()));
        slugs.sort_unstable();
        slugs.dedup();
        assert_eq!(slugs.len(), lessons.lessons.len(), "each has its own name");
        let first = &lessons.lessons[0];
        assert_eq!(
            (first.slug.as_str(), first.title.as_str()),
            ("hello-zonk", "Hello Zonk")
        );
        assert!(first.html.contains("<ol>"), "{}", first.html);
        assert!(first.html.contains("hello Zonk"), "{}", first.html);
        let doorbell = &lessons.lessons[1].html;
        assert!(doorbell.contains("<table>"), "{doorbell}");
        assert!(
            !lessons.intro.contains("<h1>"),
            "the page has its own title"
        );
        assert!(lessons.intro.contains("snapping blocks together"));
        assert!(lessons.footer.contains("CC BY-SA 4.0"));
        assert!(
            lessons
                .lessons
                .iter()
                .all(|lesson| !lesson.html.contains("CC BY-SA"))
        );
    }

    #[test]
    fn a_heading_in_a_code_block_is_not_a_lesson() {
        let lessons = read(
            "# Guide\n\nHello.\n\n## One\n\n```text\n## not a heading\n---\n```\n\n### Part\n\n## Two\n\nBye.\n\n---\n\nLicense.\n",
            &no_samples(),
        );
        let titles: Vec<&str> = lessons
            .lessons
            .iter()
            .map(|lesson| lesson.title.as_str())
            .collect();
        assert_eq!(titles, ["One", "Two"]);
        assert!(lessons.lessons[0].html.contains("## not a heading\n---"));
        assert!(lessons.lessons[0].html.contains("<h3>Part</h3>"));
        assert_eq!(lessons.intro, "<p>Hello.</p>\n");
        assert_eq!(lessons.footer, "<p>License.</p>\n");
    }

    #[test]
    fn html_in_the_guide_is_shown_as_text() {
        let lessons = read(
            "## One\n\n<script>alert(1)</script>\n\nA <b>bold</b> try.\n",
            &no_samples(),
        );
        let html = &lessons.lessons[0].html;
        assert!(!html.contains("<script") && !html.contains("<b>"), "{html}");
        assert!(
            html.contains("&lt;script&gt;") && html.contains("&lt;b&gt;"),
            "{html}"
        );
    }

    #[test]
    fn links_to_other_documents_go_to_github_and_others_stay() {
        let lessons = read(
            "## One\n\n[teachers](teacher-guide.md), [types](./types.md), [web](https://example.com/a.md), [here](#two)\n",
            &no_samples(),
        );
        let html = &lessons.lessons[0].html;
        assert!(
            html.contains(
                r#"href="https://github.com/optechadam/Zonk/blob/main/docs/teacher-guide.md""#
            ),
            "{html}"
        );
        assert!(
            html.contains(r#"href="https://github.com/optechadam/Zonk/blob/main/docs/types.md""#),
            "{html}"
        );
        assert!(
            html.contains(r#"href="https://example.com/a.md""#),
            "{html}"
        );
        assert!(html.contains(r##"href="#two""##), "{html}");
    }

    #[test]
    fn every_link_in_the_guide_goes_to_a_lesson_or_the_web() {
        let lessons = read(GUIDE, &no_samples());
        let slugs: Vec<&str> = lessons
            .lessons
            .iter()
            .map(|lesson| lesson.slug.as_str())
            .collect();
        let pages = lessons.lessons.iter().map(|lesson| lesson.html.as_str());
        for html in pages.chain([lessons.intro.as_str(), lessons.footer.as_str()]) {
            for link in html.split("href=\"").skip(1) {
                let link = link.split('"').next().unwrap_or_default();
                let fine = link.starts_with("https://")
                    || link
                        .strip_prefix('#')
                        .is_some_and(|slug| slugs.contains(&slug));
                assert!(fine, "{link}");
            }
        }
    }

    #[test]
    fn slugs_are_made_as_github_makes_them() {
        assert_eq!(
            slug("When something isn't right"),
            "when-something-isnt-right"
        );
        assert_eq!(slug("Copy, rename and delete"), "copy-rename-and-delete");
        assert_eq!(slug("  2 parts  "), "2-parts");
        assert_eq!(slug("Speed - up"), "speed---up");
    }

    #[test]
    fn the_lessons_are_ready_as_json() {
        let json: serde_json::Value = serde_json::from_str(&lessons_json(&editor())).unwrap();
        let lessons = read(GUIDE, &samples());
        assert_eq!(json["intro"], lessons.intro);
        assert_eq!(json["footer"], lessons.footer);
        assert_eq!(
            json["lessons"].as_array().unwrap().len(),
            lessons.lessons.len()
        );
        let first = lessons.lessons.first().unwrap();
        assert_eq!(
            json["lessons"][0],
            json!({"slug": "hello-zonk", "title": first.title, "html": first.html})
        );
    }

    #[test]
    fn a_sample_carries_its_blocks_and_keeps_its_text() {
        let lessons = read(
            "## One\n\n```zonk\nwhen started\n  print [\"a < b & c\"]\n```\n",
            &samples(),
        );
        let html = &lessons.lessons[0].html;
        assert!(
            html.starts_with(r#"<figure class="lesson-blocks" data-blocks="{"#),
            "{html}"
        );
        let data = html
            .split("data-blocks=\"")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap();
        let data = data
            .replace("&quot;", "\"")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&");
        let project: Json = serde_json::from_str(&data).unwrap();
        assert_eq!(project["blocks"]["blocks"][0]["type"], "zonk_when_started");
        assert!(
            html.contains("<pre><code>when started\n  print [&quot;a &lt; b &amp; c&quot;]\n</code></pre></figure>"),
            "{html}"
        );
    }

    #[test]
    fn a_sample_that_cant_be_blocks_stays_text() {
        let lessons = read(
            "## One\n\n```zonk\nwhen started\n  dance\n```\n\n```json\n{}\n```\n",
            &samples(),
        );
        let html = &lessons.lessons[0].html;
        assert!(!html.contains("figure"), "{html}");
        assert!(
            html.contains(
                "<pre><code class=\"language-zonk\">when started\n  dance\n</code></pre>"
            ),
            "{html}"
        );
        assert!(html.contains("<code class=\"language-json\">{}"), "{html}");
    }

    #[test]
    fn a_text_block_is_an_ordinary_code_block_even_when_it_reads_as_blocks() {
        let lessons = read("## One\n\n```text\nwhen started\n```\n", &samples());
        assert_eq!(
            lessons.lessons[0].html,
            "<pre><code class=\"language-text\">when started\n</code></pre>\n"
        );
    }

    #[test]
    fn an_unfinished_sample_at_the_end_stays_text() {
        let lessons = read("## One\n\n```zonk\nwhen started\n", &samples());
        assert!(
            lessons.lessons[0].html.contains("when started"),
            "{}",
            lessons.lessons[0].html
        );
    }

    #[test]
    fn every_sample_in_the_guide_is_shown_as_blocks() {
        let lessons = read(GUIDE, &samples());
        let samples = GUIDE
            .lines()
            .filter(|line| line.trim() == "```zonk")
            .count();
        let figures: usize = lessons
            .lessons
            .iter()
            .map(|lesson| {
                lesson
                    .html
                    .matches("<figure class=\"lesson-blocks\"")
                    .count()
            })
            .sum();
        assert_eq!(figures, samples);
        assert!(samples >= 52, "{samples}");
    }

    #[test]
    fn without_the_blocks_samples_are_text() {
        let json: Json = serde_json::from_str(&lessons_json(&serde_json::json!({}))).unwrap();
        let first = json["lessons"][0]["html"].as_str().unwrap();
        assert!(
            first.contains("<code class=\"language-zonk\">when started"),
            "{first}"
        );
    }
}
