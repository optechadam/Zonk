//! The one walk that turns a lesson's markdown into HTML, for the guide that comes with Zonk and
//! for the pathways teachers write. The rules both must keep are here, once: HTML written in a
//! note is shown as text, never used, so a note can't put its own script in the page; and a block
//! sample is shown as its blocks when this Pi's blocks can show it, and as text when not. What
//! differs between them, where links and pictures go, each asks for through [`Page`].

use pulldown_cmark::{CodeBlockKind, CowStr, Event, LinkType, Options, Parser, Tag, TagEnd, html};

use zonk_blocks::{Samples, Unreadable};

/// A code block with this language is a block sample.
const SAMPLE: &str = "zonk";

/// What a page does with the links and pictures in its markdown, and what it says when a block
/// sample can't be blocks.
pub(crate) trait Page {
    /// Whether `[[name]]` is a link, as Obsidian writes one.
    const WIKI_LINKS: bool;

    /// A picture the page shows itself, from the words that describe it.
    type Picture;

    /// Where a link on `line` goes: its type and address, or `None` to show only its words.
    fn link<'e>(
        &mut self,
        link_type: LinkType,
        dest: CowStr<'e>,
        line: usize,
    ) -> Option<(LinkType, CowStr<'e>)>;

    /// What becomes of a picture on `line`.
    fn picture(&mut self, link_type: LinkType, dest: &str, line: usize) -> Picture<Self::Picture>;

    /// A picture as HTML, with all the words that describe it, gathered into plain text.
    fn show(&self, picture: Self::Picture, words: &str) -> String;

    /// A block sample that starts on `line` stays text, because of `why`.
    fn unreadable(&mut self, text: &str, why: &Unreadable, line: usize);
}

/// What becomes of a picture in markdown.
pub(crate) enum Picture<P> {
    /// It stays as markdown makes it.
    Kept,
    /// Only its words are shown.
    Dropped,
    /// The page shows it, once its words are gathered.
    Shown(P),
}

/// What became of the start of a link or picture, so its end does the same.
enum Open {
    Kept,
    Dropped,
}

/// A picture the page shows, while its words are gathered.
struct Gathering<P> {
    picture: P,
    words: String,
    /// How many pictures inside its words have started and not yet ended, so their ends aren't
    /// taken for its own.
    inside: usize,
}

/// Markdown, from a note whose words start on `first_line`, as the events of its HTML. HTML in it
/// is text, and each block sample is its blocks, or stays text and the page is told why.
pub(crate) fn walk<'e, P: Page>(
    markdown: &'e str,
    first_line: usize,
    samples: &Samples,
    page: &mut P,
) -> Vec<Event<'e>> {
    let mut options = Options::ENABLE_TABLES;
    if P::WIKI_LINKS {
        options |= Options::ENABLE_WIKILINKS;
    }
    let mut events = Vec::new();
    // A sample's events and its line, kept until its end shows whether it can be blocks.
    let mut sample: Option<(Vec<Event<'e>>, usize)> = None;
    let mut open: Vec<Open> = Vec::new();
    let mut shown: Option<Gathering<P::Picture>> = None;
    // Where each newline is, so an event's line is a search and not a count from the top.
    // Events don't always come in the order of their places, so a running count won't do.
    let newlines: Vec<usize> = markdown.match_indices('\n').map(|(at, _)| at).collect();
    for (event, place) in Parser::new_ext(markdown, options).into_offset_iter() {
        let line = first_line + newlines.partition_point(|&at| at < place.start);
        if let Some((kept, _)) = sample.as_mut() {
            let ended = matches!(event, Event::End(TagEnd::CodeBlock));
            kept.push(event);
            if ended && let Some((kept, line)) = sample.take() {
                events.extend(as_blocks(kept, line, samples, page));
            }
            continue;
        }
        if let Some(gathering) = shown.as_mut() {
            match event {
                Event::Text(text) | Event::Code(text) => gathering.words.push_str(&text),
                Event::Start(Tag::Image { .. }) => gathering.inside += 1,
                Event::End(TagEnd::Image) if gathering.inside > 0 => gathering.inside -= 1,
                Event::End(TagEnd::Image) => {
                    if let Some(done) = shown.take() {
                        events.push(Event::Html(page.show(done.picture, &done.words).into()));
                    }
                }
                _ => {}
            }
            continue;
        }
        match event {
            event if starts_sample(&event) => sample = Some((vec![event], line)),
            Event::Html(text) | Event::InlineHtml(text) => events.push(Event::Text(text)),
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                id,
            }) => match page.link(link_type, dest_url, line) {
                Some((link_type, dest_url)) => {
                    events.push(Event::Start(Tag::Link {
                        link_type,
                        dest_url,
                        title,
                        id,
                    }));
                    open.push(Open::Kept);
                }
                None => open.push(Open::Dropped),
            },
            Event::Start(Tag::Image {
                link_type,
                dest_url,
                title,
                id,
            }) => match page.picture(link_type, &dest_url, line) {
                Picture::Kept => {
                    events.push(Event::Start(Tag::Image {
                        link_type,
                        dest_url,
                        title,
                        id,
                    }));
                    open.push(Open::Kept);
                }
                Picture::Dropped => open.push(Open::Dropped),
                Picture::Shown(picture) => {
                    shown = Some(Gathering {
                        picture,
                        words: String::new(),
                        inside: 0,
                    });
                }
            },
            event @ Event::End(TagEnd::Link | TagEnd::Image) => {
                if let Some(Open::Kept) = open.pop() {
                    events.push(event);
                }
            }
            other => events.push(other),
        }
    }
    // The parser ends every code block, so this is only in case it ever doesn't.
    events.extend(sample.into_iter().flat_map(|(kept, _)| kept));
    events
}

/// The events of a page as its HTML.
pub(crate) fn html_of<'e>(events: impl IntoIterator<Item = Event<'e>>) -> String {
    let mut out = String::new();
    html::push_html(&mut out, events.into_iter());
    out
}

fn starts_sample(event: &Event<'_>) -> bool {
    matches!(event, Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(language))) if language.as_ref() == SAMPLE)
}

/// A sample's code block, as a figure with its blocks and its text, which the page shows in
/// place of the blocks to screen readers. One that can't be blocks stays as it was, and the page
/// is told why.
fn as_blocks<'e, P: Page>(
    kept: Vec<Event<'e>>,
    line: usize,
    samples: &Samples,
    page: &mut P,
) -> Vec<Event<'e>> {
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
            page.unreadable(&text, &why, line);
            kept
        }
    }
}

/// A sample's text as a figure with its blocks and its text, or why this Pi's blocks can't show
/// it.
fn sample_figure(text: &str, samples: &Samples) -> Result<String, Unreadable> {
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

#[cfg(test)]
mod tests {
    use serde_json::Value as Json;
    use zonk_blocks::editor_blocks;
    use zonk_board::{Board, MemoryBoard};
    use zonk_modules::Modules;

    use super::*;

    /// The blocks of the editor, with every module.
    fn samples() -> Samples {
        let sockets = MemoryBoard::new().sockets();
        let blocks: Json = editor_blocks(&Modules::read(&[], &sockets), &sockets);
        Samples::new(blocks["blocks"].as_array().unwrap())
    }

    /// A page that writes down what the walk asks it. A link to `drop...` is only its words and
    /// one to `move...` goes to `/moved`; a picture of `keep...` stays, one of `drop...` is only
    /// its words, and any other is shown.
    #[derive(Debug, Default)]
    struct Record<const WIKI: bool> {
        links: Vec<(String, usize)>,
        pictures: Vec<(String, usize)>,
        unreadable: Vec<(String, usize)>,
    }

    impl<const WIKI: bool> Page for Record<WIKI> {
        const WIKI_LINKS: bool = WIKI;

        type Picture = String;

        fn link<'e>(
            &mut self,
            link_type: LinkType,
            dest: CowStr<'e>,
            line: usize,
        ) -> Option<(LinkType, CowStr<'e>)> {
            self.links.push((dest.to_string(), line));
            if dest.starts_with("drop") {
                None
            } else if dest.starts_with("move") {
                Some((LinkType::Inline, CowStr::from("/moved")))
            } else {
                Some((link_type, dest))
            }
        }

        fn picture(&mut self, _link_type: LinkType, dest: &str, line: usize) -> Picture<String> {
            self.pictures.push((dest.to_owned(), line));
            if dest.starts_with("keep") {
                Picture::Kept
            } else if dest.starts_with("drop") {
                Picture::Dropped
            } else {
                Picture::Shown(dest.to_owned())
            }
        }

        fn show(&self, picture: String, words: &str) -> String {
            format!("<img src=\"{picture}\" alt=\"{words}\">")
        }

        fn unreadable(&mut self, text: &str, _why: &Unreadable, line: usize) {
            self.unreadable.push((text.to_owned(), line));
        }
    }

    fn html<const WIKI: bool>(markdown: &str, page: &mut Record<WIKI>) -> String {
        html_of(walk(markdown, 1, &samples(), page))
    }

    #[test]
    fn html_is_text_whatever_the_page_does_with_links() {
        let markdown = "<script>alert(1)</script>\n\nA <b>bold</b> [<i>kept</i>](https://example.org) and [<i>gone</i>](drop.md).\n\n| <u>a</u> |\n|---|\n| <br> |\n";
        let shown = html(markdown, &mut Record::<false>::default());
        assert_eq!(
            shown,
            "&lt;script&gt;alert(1)&lt;/script&gt;\n\
             <p>A &lt;b&gt;bold&lt;/b&gt; <a href=\"https://example.org\">&lt;i&gt;kept&lt;/i&gt;</a> and &lt;i&gt;gone&lt;/i&gt;.</p>\n\
             <table><thead><tr><th>&lt;u&gt;a&lt;/u&gt;</th></tr></thead><tbody>\n<tr><td>&lt;br&gt;</td></tr>\n</tbody></table>\n"
        );
        let with_wiki = html(markdown, &mut Record::<true>::default());
        assert_eq!(with_wiki, shown);
    }

    #[test]
    fn the_page_says_where_each_link_goes_and_on_which_line() {
        let mut page = Record::<false>::default();
        let shown = html(
            "Words.\n\n[one](here.md \"Its title\") [two](drop.md)\n[three](move.md) [[four]]\n",
            &mut page,
        );
        assert_eq!(
            shown,
            "<p>Words.</p>\n<p><a href=\"here.md\" title=\"Its title\">one</a> two\n<a href=\"/moved\">three</a> [[four]]</p>\n"
        );
        let asked = [("here.md", 3), ("drop.md", 3), ("move.md", 4)];
        assert_eq!(
            page.links,
            asked.map(|(link, line)| (link.to_owned(), line))
        );
    }

    #[test]
    fn wiki_links_are_links_only_when_the_page_wants_them() {
        let mut page = Record::<true>::default();
        let shown = html("[[four]] and [[drop|five]]\n", &mut page);
        assert_eq!(shown, "<p><a href=\"four\">four</a> and five</p>\n");
        assert_eq!(page.links, [("four".to_owned(), 1), ("drop".to_owned(), 1)]);
    }

    #[test]
    fn a_picture_stays_is_only_its_words_or_is_shown_from_all_its_words() {
        let mut page = Record::<false>::default();
        let shown = html(
            "![a <b>b</b>](keep.png) ![lost *words*](drop.png)\n\n![a ![b](inner.png) `c` *d*](big.png) after\n\n[![in a link](big.png)](https://example.org)\n",
            &mut page,
        );
        assert_eq!(
            shown,
            "<p><img src=\"keep.png\" alt=\"a &lt;b&gt;b&lt;/b&gt;\" /> lost <em>words</em></p>\n\
             <p><img src=\"big.png\" alt=\"a b c d\"> after</p>\n\
             <p><a href=\"https://example.org\"><img src=\"big.png\" alt=\"in a link\"></a></p>\n"
        );
        // A picture inside a shown picture's words is only words, so the page isn't asked.
        let asked = [
            ("keep.png", 1),
            ("drop.png", 1),
            ("big.png", 3),
            ("big.png", 5),
        ];
        assert_eq!(
            page.pictures,
            asked.map(|(link, line)| (link.to_owned(), line))
        );
    }

    #[test]
    fn a_sample_is_its_blocks_or_stays_text_and_the_page_hears_why() {
        let mut page = Record::<false>::default();
        let events = walk(
            "Words.\n\n```zonk\nwhen started\n  print [\"a < b\"]\n```\n\n```zonk\nfly to the moon\n```\n\n```text\nwhen started\n```\n",
            10,
            &samples(),
            &mut page,
        );
        let shown = html_of(events);
        assert!(
            shown.starts_with("<p>Words.</p>\n<figure class=\"lesson-blocks\" data-blocks=\"{"),
            "{shown}"
        );
        assert!(
            shown.contains(
                "<pre><code>when started\n  print [&quot;a &lt; b&quot;]\n</code></pre></figure>\n\
                 <pre><code class=\"language-zonk\">fly to the moon\n</code></pre>\n\
                 <pre><code class=\"language-text\">when started\n</code></pre>\n"
            ),
            "{shown}"
        );
        // The line is where the sample's code block starts, counted from the note's first line.
        assert_eq!(page.unreadable, [("fly to the moon\n".to_owned(), 17)]);
    }

    #[test]
    fn a_sample_left_open_at_the_end_is_ended_and_read() {
        let mut page = Record::<false>::default();
        let shown = html("```zonk\nfly to the moon\n", &mut page);
        assert_eq!(
            shown,
            "<pre><code class=\"language-zonk\">fly to the moon\n</code></pre>\n"
        );
        assert_eq!(page.unreadable, [("fly to the moon\n".to_owned(), 1)]);
    }

    #[test]
    fn without_blocks_every_sample_stays_text() {
        let mut page = Record::<false>::default();
        let shown = html_of(walk(
            "```zonk\nwhen started\n```\n",
            1,
            &Samples::new(&[]),
            &mut page,
        ));
        assert_eq!(
            shown,
            "<pre><code class=\"language-zonk\">when started\n</code></pre>\n"
        );
        assert_eq!(page.unreadable.len(), 1);
    }

    #[test]
    fn escaped_text_is_safe_in_an_element_or_an_attribute() {
        assert_eq!(
            escape("<a href=\"x\">&amp;</a>"),
            "&lt;a href=&quot;x&quot;&gt;&amp;amp;&lt;/a&gt;"
        );
        assert_eq!(escape("plain 'words'"), "plain 'words'");
    }
}
