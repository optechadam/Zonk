//! The user guide as lessons, for the editor and its own page. Each `##` section of
//! `docs/user-guide.md` is one lesson, so the guide stays the only copy. The guide is read into the
//! program when it is built, so the Pi always has the lessons for the Zonk it runs, without the
//! internet.

use std::sync::LazyLock;

use pulldown_cmark::{CowStr, Event, Options, Parser, Tag, html};
use serde::Serialize;

const GUIDE: &str = include_str!("../../../docs/user-guide.md");
/// Where links to the other documents go. They need the internet.
const DOCUMENTS: &str = "https://github.com/optechadam/Zonk/blob/main/docs/";

/// The user guide, cut into lessons.
#[derive(Debug, Serialize)]
pub(crate) struct Lessons {
    /// What comes before the first lesson.
    pub(crate) intro: String,
    pub(crate) lessons: Vec<Lesson>,
    /// What comes after the last lesson, such as the license.
    pub(crate) footer: String,
}

/// One section of the guide.
#[derive(Debug, Serialize)]
pub(crate) struct Lesson {
    /// Its name in links, made from its title.
    pub(crate) slug: String,
    pub(crate) title: String,
    pub(crate) html: String,
}

static LESSONS: LazyLock<String> =
    LazyLock::new(|| serde_json::to_string(&read(GUIDE)).unwrap_or_default());

/// The lessons, as `/api/lessons` gives them.
pub(crate) fn lessons_json() -> String {
    LESSONS.clone()
}

/// Cuts a guide into lessons. Lines in a code block are never headings.
fn read(markdown: &str) -> Lessons {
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
        intro: to_html(&intro),
        lessons: sections
            .into_iter()
            .map(|(title, body)| Lesson {
                slug: slug(&title),
                html: to_html(&body),
                title,
            })
            .collect(),
        footer: to_html(&footer),
    }
}

/// A title as a link name: small letters and digits, with a dash between words.
fn slug(title: &str) -> String {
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
/// documents go to them on GitHub.
fn to_html(markdown: &str) -> String {
    let events = Parser::new_ext(markdown, Options::ENABLE_TABLES).map(|event| match event {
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
    });
    let mut out = String::new();
    html::push_html(&mut out, events);
    out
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
    use super::*;

    #[test]
    fn each_section_of_the_guide_is_a_lesson_in_order() {
        let lessons = read(GUIDE);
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
            ("get-started", "Get started")
        );
        assert!(first.html.contains("<table>"), "{}", first.html);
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
        let lessons = read("## One\n\n<script>alert(1)</script>\n\nA <b>bold</b> try.\n");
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
        let lessons = read(GUIDE);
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
        let json: serde_json::Value = serde_json::from_str(&lessons_json()).unwrap();
        assert_eq!(json["lessons"][0]["slug"], "get-started");
        assert!(json["intro"].is_string() && json["footer"].is_string());
    }
}
