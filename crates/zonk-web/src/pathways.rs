//! A teacher's pathway: an Obsidian vault of lessons in tabs, read with the same code as the
//! guide's lessons, so its lessons get block samples, rings and step-by-step steps too. The
//! format is in `docs/pathways.md`.
//!
//! `Pathway.md` at the top gives the pathway's properties. Each folder at the top that has notes
//! in it is a tab, and each note in it is a lesson, except a note with the folder's own name,
//! whose words go at the top of the tab. A number at the start of a name sets the order.

use std::{collections::BTreeMap, fmt};

use pulldown_cmark::{CowStr, Event, LinkType, Options, Parser, Tag, TagEnd, html};
use serde_json::{Value as Json, json};
use thiserror::Error;
use zonk_board::Sockets;
use zonk_modules::Modules;

use crate::{
    WebError,
    blocks::editor_blocks,
    lessons::{Lesson, escape, sample_figure, samples_of, slug, starts_sample},
    samples::Samples,
};

/// The note at the top of a vault that says what the pathway is.
const ABOUT: &str = "Pathway.md";
/// The Zonk that reads the pathway.
const ZONK: &str = env!("CARGO_PKG_VERSION");

/// A pathway as the SD card or a zip gives it: its ID, the file or folder name, and its notes, by
/// path inside the vault, with `/` between folders, and text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathwayFiles {
    /// The file or folder name, without `.zip`.
    pub id: String,
    /// Each `.md` note, by path and text.
    pub notes: Vec<(String, String)>,
}

/// A pathway, read and ready to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pathway {
    /// The file or folder name it came from.
    pub id: String,
    /// Its name in lesson addresses, made from its ID.
    pub slug: String,
    /// What the list calls it.
    pub title: String,
    /// Who wrote it, if `Pathway.md` says.
    pub author: Option<String>,
    /// Its license, if `Pathway.md` says.
    pub license: Option<String>,
    /// The IDs of the modules it needs.
    pub modules: Vec<String>,
    /// The words of `Pathway.md`, as HTML, shown above the first tab.
    pub intro: String,
    /// Its tabs, in order.
    pub tabs: Vec<Tab>,
}

/// One tab of a pathway, such as one day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tab {
    /// Its name in lesson addresses.
    pub slug: String,
    /// Its folder's name, without the number at the start.
    pub title: String,
    /// The words of its folder note, as HTML, or nothing.
    pub intro: String,
    /// Its lessons, in order.
    pub lessons: Vec<Lesson>,
}

/// Something in a pathway that still reads, but not as it was meant to, such as a sample this
/// Pi's blocks can't show. The status page lists them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// The note's path in the vault.
    pub file: String,
    /// The line, counted from 1.
    pub line: usize,
    /// What happened, for the teacher.
    pub what: String,
}

impl fmt::Display for Note {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}, line {}: {}",
            self.file, self.line, self.what
        )
    }
}

/// Why a pathway can't be read at all. The words are for the teacher who wrote it.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PathwayFault {
    /// There is no `Pathway.md` at the top of the vault.
    #[error("there is no Pathway.md at the top of the pathway")]
    NoAbout,
    /// A note's properties aren't written as `name: value` or a list.
    #[error("{file}, line {line}: {what}")]
    Properties {
        /// The note.
        file: String,
        /// The line, counted from 1.
        line: usize,
        /// What is wrong.
        what: String,
    },
    /// `Pathway.md` has no `title`.
    #[error("Pathway.md needs a title property")]
    NoTitle,
    /// No folder at the top has notes in it.
    #[error("there are no tabs: put each tab's lessons in a folder at the top of the pathway")]
    NoTabs,
    /// A tab has only its folder note.
    #[error("the tab {tab} has no lessons")]
    EmptyTab {
        /// The tab's folder.
        tab: String,
    },
    /// The pathway needs a newer Zonk.
    #[error("the pathway needs Zonk {wants} or newer, and this Pi has Zonk {has}")]
    NewerZonk {
        /// The version it needs.
        wants: String,
        /// The version here.
        has: String,
    },
    /// `zonk` isn't a version.
    #[error("Pathway.md, line {line}: zonk must be a version such as \"0.5\", not \"{found}\"")]
    BadVersion {
        /// Its line.
        line: usize,
        /// What it says.
        found: String,
    },
    /// The zip file is too big.
    #[error("the zip is bigger than {megabytes} MB")]
    ZipTooBig {
        /// The most it can be.
        megabytes: u64,
    },
    /// What the zip or folder holds is too big.
    #[error("what it holds is bigger than {megabytes} MB")]
    TooMuch {
        /// The most it can be.
        megabytes: u64,
    },
    /// The zip or folder holds too many files.
    #[error("it holds more than {most} files")]
    TooManyFiles {
        /// The most it can hold.
        most: usize,
    },
    /// A name in the zip starts at the root or climbs out of the vault, such as `../x`.
    #[error("the name {name} leads out of the pathway")]
    ClimbsOut {
        /// The name.
        name: String,
    },
    /// A link to somewhere else, which a pathway can't have.
    #[error("{name} is a link, and a pathway can't have links in it")]
    Link {
        /// Its name in the vault.
        name: String,
    },
    /// The file ends in `.zip` but can't be opened as one.
    #[error("it isn't a zip that Zonk can open ({detail})")]
    NotZip {
        /// What the zip reader said.
        detail: String,
    },
    /// A file or folder of the pathway can't be read.
    #[error("{file} can't be read ({detail})")]
    Unreadable {
        /// Its name in the vault, or the pathway's own name.
        file: String,
        /// What the system said.
        detail: String,
    },
}

/// Reads a pathway, with its samples in the words of these modules' blocks. Gives the pathway and
/// what in it didn't read as meant.
///
/// # Errors
///
/// Why the pathway can't be read at all.
pub fn read_pathway(
    files: &PathwayFiles,
    modules: &Modules,
    sockets: &Sockets,
) -> Result<(Pathway, Vec<Note>), PathwayFault> {
    read(files, &samples_of(&editor_blocks(modules, sockets)), ZONK)
}

/// The pathways, read once at start, as the pages get them.
#[derive(Debug)]
pub(crate) struct Served {
    /// The answer to `/api/pathways`: the Zonk guide, then each pathway that could be read.
    pub(crate) list: String,
    /// The answer to `/api/pathways/{id}`, by ID.
    each: BTreeMap<String, String>,
}

impl Served {
    /// Reads every pathway, in the order of their IDs, with samples in the words of `blocks`,
    /// the editor's list. Gives what couldn't be read, and what was read but not as meant, for
    /// the status page.
    pub(crate) fn read(
        mut all: Vec<PathwayFiles>,
        blocks: &Json,
        modules: &Modules,
    ) -> (Self, Vec<WebError>) {
        all.sort_by_key(|files| order_key(&files.id));
        let samples = samples_of(blocks);
        let mut problems = Vec::new();
        let guide = json!({
            "id": null, "title": "Zonk guide", "author": null, "license": null,
            "modules": [], "missing": [], "tabs": [],
        });
        let mut list = vec![guide];
        let mut each = BTreeMap::new();
        let mut slugs: BTreeMap<String, String> = BTreeMap::new();
        for files in &all {
            let (pathway, notes) = match read(files, &samples, ZONK) {
                Ok(read) => read,
                Err(fault) => {
                    problems.push(WebError::PathwayUnreadable {
                        pathway: files.id.clone(),
                        fault,
                    });
                    continue;
                }
            };
            if let Some(other) = slugs.get(&pathway.slug) {
                problems.push(WebError::PathwaySameName {
                    pathway: pathway.id,
                    other: other.clone(),
                });
                continue;
            }
            slugs.insert(pathway.slug.clone(), pathway.id.clone());
            problems.extend(notes.into_iter().map(|note| WebError::PathwayNote {
                pathway: pathway.id.clone(),
                note,
            }));
            let missing: Vec<&String> = pathway
                .modules
                .iter()
                .filter(|wanted| {
                    !modules
                        .modules()
                        .iter()
                        .any(|module| module.id() == *wanted)
                })
                .collect();
            let tabs: Vec<&str> = pathway.tabs.iter().map(|tab| tab.title.as_str()).collect();
            let about = |more: Json| {
                let mut about = json!({
                    "id": pathway.id, "slug": pathway.slug, "title": pathway.title,
                    "author": pathway.author, "license": pathway.license,
                    "modules": pathway.modules, "missing": missing,
                });
                if let (Some(about), Json::Object(more)) = (about.as_object_mut(), more) {
                    about.extend(more);
                }
                about
            };
            let listed = about(json!({ "tabs": tabs }));
            let tabs: Vec<Json> = pathway.tabs.iter().map(Tab::to_json).collect();
            let whole = about(json!({ "intro": pathway.intro, "tabs": tabs }));
            list.push(listed);
            each.insert(pathway.id, whole.to_string());
        }
        let list = Json::Array(list).to_string();
        (Self { list, each }, problems)
    }

    /// One pathway, as `/api/pathways/{id}` gives it.
    pub(crate) fn get(&self, id: &str) -> Option<&str> {
        self.each.get(id).map(String::as_str)
    }
}

impl Tab {
    /// The tab, with each lesson as `/api/lessons` gives it.
    fn to_json(&self) -> Json {
        let lessons: Vec<Json> = self.lessons.iter().map(Lesson::to_json).collect();
        json!({"slug": self.slug, "title": self.title, "intro": self.intro, "lessons": lessons})
    }
}

/// A property of a note, as Obsidian writes them.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Property {
    Text(String),
    List(Vec<String>),
}

/// A note's properties, each with its line.
#[derive(Debug, Default)]
struct Properties(BTreeMap<String, (Property, usize)>);

impl Properties {
    /// A property that is some text.
    fn text(&self, name: &str) -> Option<(String, usize)> {
        match self.0.get(name)? {
            (Property::Text(text), line) if !text.is_empty() => Some((text.clone(), *line)),
            _ => None,
        }
    }

    /// A property that is a list, or one piece of text as a list of one.
    fn list(&self, name: &str) -> Vec<String> {
        match self.0.get(name) {
            Some((Property::List(items), _)) => items.clone(),
            Some((Property::Text(text), _)) if !text.is_empty() => vec![text.clone()],
            _ => Vec::new(),
        }
    }
}

/// A note split into its properties and its words, with the line its words start on.
struct Parsed<'a> {
    properties: Properties,
    body: &'a str,
    first_line: usize,
}

/// Reads a note's properties: the lines between a `---` on its first line and the next `---`.
/// Only what Obsidian writes is read: `name: value`, `name: [a, b]`, and `name:` with a `- item`
/// on each line after it.
fn parse<'a>(file: &str, text: &'a str) -> Result<Parsed<'a>, PathwayFault> {
    let fault = |line: usize, what: &str| PathwayFault::Properties {
        file: file.to_owned(),
        line,
        what: what.to_owned(),
    };
    let mut lines = text.split_inclusive('\n');
    if lines.next().map(str::trim_end) != Some("---") {
        return Ok(Parsed {
            properties: Properties::default(),
            body: text,
            first_line: 1,
        });
    }
    let mut properties = Properties::default();
    let mut used = lines_len(text, 1);
    let mut list: Option<String> = None;
    for (index, line) in lines.enumerate() {
        let number = index + 2;
        used += line.len();
        let trimmed = line.trim();
        if trimmed == "---" {
            return Ok(Parsed {
                properties,
                body: text.get(used..).unwrap_or_default(),
                first_line: number + 1,
            });
        }
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(item) = trimmed
            .strip_prefix('-')
            .filter(|_| line.starts_with([' ', '-']))
        {
            let name = list
                .as_ref()
                .ok_or_else(|| fault(number, "a - item needs a property name above it"))?;
            if let Some((Property::List(items), _)) = properties.0.get_mut(name) {
                items.push(unquote(item.trim()));
            }
            continue;
        }
        let (name, value) = trimmed
            .split_once(':')
            .ok_or_else(|| fault(number, "a property is written as name: value"))?;
        let (name, value) = (name.trim().to_owned(), value.trim());
        if name.is_empty() {
            return Err(fault(number, "a property is written as name: value"));
        }
        let property = if value.is_empty() {
            list = Some(name.clone());
            Property::List(Vec::new())
        } else if let Some(inside) = value.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
            list = None;
            let items = inside.split(',').map(|item| unquote(item.trim()));
            Property::List(items.filter(|item| !item.is_empty()).collect())
        } else {
            list = None;
            Property::Text(unquote(value))
        };
        properties.0.insert(name, (property, number));
    }
    Err(fault(1, "the properties have no --- line after them"))
}

/// How many bytes the first `count` lines of `text` take.
fn lines_len(text: &str, count: usize) -> usize {
    text.split_inclusive('\n').take(count).map(str::len).sum()
}

/// A value without the quotes around it.
fn unquote(value: &str) -> String {
    let quoted = |mark: char| value.len() >= 2 && value.starts_with(mark) && value.ends_with(mark);
    match value.get(1..value.len().saturating_sub(1)) {
        Some(inside) if quoted('"') || quoted('\'') => inside.to_owned(),
        _ => value.to_owned(),
    }
}

/// A file or folder name's number, which sets its order, and the name to show without it:
/// `2 Day two`, `02-Day two` and `2. Day two` are all the second, called "Day two". A number
/// with nothing between it and the name, as in `3D printing`, is part of the name.
fn ordered(name: &str) -> (Option<u64>, &str) {
    let rest = name.trim_start_matches(|letter: char| letter.is_ascii_digit());
    let digits = name.get(..name.len() - rest.len()).unwrap_or_default();
    let after = rest.strip_prefix(['.', '-', '_', ')']).unwrap_or(rest);
    let shown = after.trim_start();
    match digits.parse() {
        Ok(number) if shown.len() < rest.len() && !shown.is_empty() => (Some(number), shown),
        _ => (None, name),
    }
}

/// The order of names: numbered ones by their numbers, then the rest by name.
fn order_key(name: &str) -> (bool, u64, String, String) {
    let (number, shown) = ordered(name);
    (
        number.is_none(),
        number.unwrap_or(0),
        shown.to_lowercase(),
        name.to_owned(),
    )
}

/// A slug that no earlier one in `taken` has, as GitHub numbers headings that repeat.
fn unique(wanted: String, taken: &mut Vec<String>) -> String {
    let mut found = wanted.clone();
    let mut count = 0;
    while taken.contains(&found) {
        count += 1;
        found = format!("{wanted}-{count}");
    }
    taken.push(found.clone());
    found
}

/// What a link in a note can go to.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Target {
    /// A lesson, at this address.
    Lesson(String),
    /// A note that isn't a lesson, such as `Pathway.md`, so the link is shown as its words.
    Other,
}

/// Every note a link can name, by the ways a link can name it, in small letters.
#[derive(Debug, Default)]
struct Links(BTreeMap<String, Target>);

impl Links {
    /// Adds a note under its path and its name, and under its shown name and title for a lesson.
    /// A lesson wins over another note of the same name.
    fn add(&mut self, path: &str, names: &[&str], target: &Target) {
        let path = path.strip_suffix(".md").unwrap_or(path);
        for name in names.iter().copied().chain([path]) {
            let key = name.to_lowercase();
            if matches!(target, Target::Lesson(_)) || !self.0.contains_key(&key) {
                self.0.insert(key, target.clone());
            }
        }
    }

    /// Where a link goes: `Loops`, `Loops#Repeat`, `1 Day one/2 Loops` or `Loops.md`.
    fn find(&self, link: &str) -> Option<&Target> {
        let link = link.split(['#', '^']).next().unwrap_or_default().trim();
        let link = link.replace("%20", " ");
        let link = link.strip_suffix(".md").unwrap_or(&link).to_lowercase();
        let name = link.rsplit('/').next().unwrap_or_default();
        self.0.get(&link).or_else(|| self.0.get(name))
    }
}

/// A note waiting to be turned into a lesson.
struct Pending<'a> {
    file: &'a str,
    title: String,
    parsed: Parsed<'a>,
}

/// One tab, before its lessons are turned into HTML.
struct Folder<'a> {
    name: &'a str,
    intro: Option<(&'a str, Parsed<'a>)>,
    lessons: Vec<Pending<'a>>,
}

/// Reads a pathway, for a Zonk of version `has`.
pub(crate) fn read(
    files: &PathwayFiles,
    samples: &Samples,
    has: &str,
) -> Result<(Pathway, Vec<Note>), PathwayFault> {
    let mut notes: Vec<&(String, String)> = files
        .notes
        .iter()
        .filter(|(path, _)| path.to_lowercase().ends_with(".md"))
        .filter(|(path, _)| !path.split('/').any(|part| part.starts_with('.')))
        .collect();
    notes.sort_by_key(|(path, _)| path.split('/').map(order_key).collect::<Vec<_>>());
    let mut about = None;
    let mut folders: BTreeMap<_, Folder<'_>> = BTreeMap::new();
    let mut links = Links::default();
    for (path, text) in notes {
        let parts: Vec<&str> = path.split('/').collect();
        let stem = parts.last().copied().unwrap_or_default();
        let stem = stem.get(..stem.len().saturating_sub(3)).unwrap_or_default();
        let (_, shown) = ordered(stem);
        match parts.as_slice() {
            [file] if file.eq_ignore_ascii_case(ABOUT) => {
                about = Some((path.as_str(), parse(path, text)?));
                links.add(path, &[stem], &Target::Other);
            }
            [folder, _] => {
                let parsed = parse(path, text)?;
                let found = folders.entry(order_key(folder)).or_insert_with(|| Folder {
                    name: folder,
                    intro: None,
                    lessons: Vec::new(),
                });
                let (_, folder_shown) = ordered(folder);
                if shown.eq_ignore_ascii_case(folder_shown) || stem.eq_ignore_ascii_case(folder) {
                    found.intro = Some((path.as_str(), parsed));
                    links.add(path, &[stem, shown], &Target::Other);
                } else {
                    let title = parsed
                        .properties
                        .text("title")
                        .map_or_else(|| shown.to_owned(), |(title, _)| title);
                    found.lessons.push(Pending {
                        file: path,
                        title,
                        parsed,
                    });
                }
            }
            _ => links.add(path, &[stem, shown], &Target::Other),
        }
    }
    let (about_file, about) = about.ok_or(PathwayFault::NoAbout)?;
    let (title, _) = about
        .properties
        .text("title")
        .ok_or(PathwayFault::NoTitle)?;
    if let Some((wants, line)) = about.properties.text("zonk") {
        check_version(&wants, line, has)?;
    }
    if folders.is_empty() {
        return Err(PathwayFault::NoTabs);
    }
    if let Some(empty) = folders.values().find(|folder| folder.lessons.is_empty()) {
        return Err(PathwayFault::EmptyTab {
            tab: empty.name.to_owned(),
        });
    }
    let pathway_slug = slug(&files.id);
    let mut tab_slugs = Vec::new();
    let mut slugs: Vec<(String, Vec<String>)> = Vec::new();
    for folder in folders.values() {
        let (_, shown) = ordered(folder.name);
        let tab = unique(slug(shown), &mut tab_slugs);
        let mut taken = Vec::new();
        let mut lessons = Vec::new();
        for lesson in &folder.lessons {
            let lesson_slug = unique(slug(&lesson.title), &mut taken);
            let address = Target::Lesson(format!("#{pathway_slug}/{tab}/{lesson_slug}"));
            let stem = lesson.file.rsplit('/').next().unwrap_or_default();
            let stem = stem.strip_suffix(".md").unwrap_or(stem);
            let (_, shown) = ordered(stem);
            links.add(lesson.file, &[stem, shown, &lesson.title], &address);
            lessons.push(lesson_slug);
        }
        slugs.push((tab, lessons));
    }
    let mut problems = Vec::new();
    let mut render = |file: &str, parsed: &Parsed<'_>| {
        Render {
            samples,
            links: &links,
            file,
            first_line: parsed.first_line,
            notes: &mut problems,
        }
        .html(parsed.body)
    };
    let intro = render(about_file, &about);
    let mut tabs = Vec::new();
    for (folder, (tab, lesson_slugs)) in folders.values().zip(slugs) {
        let (_, shown) = ordered(folder.name);
        let intro = folder
            .intro
            .as_ref()
            .map(|(file, parsed)| render(file, parsed))
            .unwrap_or_default();
        let lessons = folder
            .lessons
            .iter()
            .zip(lesson_slugs)
            .map(|(lesson, lesson_slug)| Lesson {
                slug: lesson_slug,
                title: lesson.title.clone(),
                html: render(lesson.file, &lesson.parsed),
            })
            .collect();
        tabs.push(Tab {
            slug: tab,
            title: shown.to_owned(),
            intro,
            lessons,
        });
    }
    let pathway = Pathway {
        id: files.id.clone(),
        slug: pathway_slug,
        title,
        author: about.properties.text("author").map(|(author, _)| author),
        license: about.properties.text("license").map(|(license, _)| license),
        modules: about.properties.list("modules"),
        intro,
        tabs,
    };
    Ok((pathway, problems))
}

/// Refuses a pathway that wants a newer Zonk than `has`.
fn check_version(wants: &str, line: usize, has: &str) -> Result<(), PathwayFault> {
    let numbers = |version: &str| -> Option<Vec<u64>> {
        let parts: Vec<Option<u64>> = version.split('.').map(|part| part.parse().ok()).collect();
        let parts: Option<Vec<u64>> = parts.into_iter().collect();
        parts.filter(|parts| (1..=3).contains(&parts.len()))
    };
    let padded = |mut parts: Vec<u64>| {
        parts.resize(3, 0);
        parts
    };
    let wanted = numbers(wants).ok_or_else(|| PathwayFault::BadVersion {
        line,
        found: wants.to_owned(),
    })?;
    let here = numbers(has).unwrap_or_default();
    if padded(wanted) > padded(here) {
        return Err(PathwayFault::NewerZonk {
            wants: wants.to_owned(),
            has: has.to_owned(),
        });
    }
    Ok(())
}

/// Turns one note's words into HTML, noting what didn't read as meant.
struct Render<'a, 'n> {
    samples: &'a Samples,
    links: &'a Links,
    file: &'a str,
    /// The line of the vault file that the words start on.
    first_line: usize,
    notes: &'n mut Vec<Note>,
}

/// What became of the start of a link or picture, so its end does the same.
enum Kept {
    Kept,
    Dropped,
}

impl Render<'_, '_> {
    fn html(&mut self, markdown: &str) -> String {
        let options = Options::ENABLE_TABLES | Options::ENABLE_WIKILINKS;
        let mut events = Vec::new();
        let mut sample: Option<(Vec<Event<'_>>, usize)> = None;
        let mut open: Vec<Kept> = Vec::new();
        for (event, place) in Parser::new_ext(markdown, options).into_offset_iter() {
            let line = self.first_line
                + markdown
                    .get(..place.start)
                    .unwrap_or_default()
                    .matches('\n')
                    .count();
            if let Some((kept, _)) = sample.as_mut() {
                let ended = matches!(event, Event::End(TagEnd::CodeBlock));
                kept.push(event);
                if ended && let Some((kept, line)) = sample.take() {
                    events.extend(self.sample(kept, line));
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
                }) => {
                    let wiki = matches!(link_type, LinkType::WikiLink { .. });
                    let note = wiki
                        || (!dest_url.contains(':')
                            && !dest_url.starts_with('#')
                            && dest_url.to_lowercase().ends_with(".md"));
                    if !note {
                        events.push(Event::Start(Tag::Link {
                            link_type,
                            dest_url,
                            title,
                            id,
                        }));
                        open.push(Kept::Kept);
                        continue;
                    }
                    match self.links.find(&dest_url) {
                        Some(Target::Lesson(address)) => {
                            events.push(Event::Start(Tag::Link {
                                link_type: LinkType::Inline,
                                dest_url: CowStr::from(address.clone()),
                                title,
                                id,
                            }));
                            open.push(Kept::Kept);
                        }
                        found => {
                            if found.is_none() {
                                self.note(
                                    line,
                                    if wiki {
                                        format!("the link [[{dest_url}]] goes to no lesson")
                                    } else {
                                        format!("the link to {dest_url} goes to no lesson")
                                    },
                                );
                            }
                            open.push(Kept::Dropped);
                        }
                    }
                }
                // Pictures come with #314. Until then a picture shows its words or its name.
                Event::Start(Tag::Image { .. }) => open.push(Kept::Dropped),
                Event::End(TagEnd::Link | TagEnd::Image) => {
                    if let Some(Kept::Kept) = open.pop() {
                        events.push(event);
                    }
                }
                other => events.push(other),
            }
        }
        let mut out = String::new();
        html::push_html(&mut out, callouts(events).into_iter());
        out
    }

    /// A sample as blocks, or as it was with a note saying why.
    fn sample<'e>(&mut self, kept: Vec<Event<'e>>, line: usize) -> Vec<Event<'e>> {
        let text: String = kept
            .iter()
            .filter_map(|event| match event {
                Event::Text(text) => Some(text.as_ref()),
                _ => None,
            })
            .collect();
        match sample_figure(&text, self.samples) {
            Ok(figure) => vec![Event::Html(figure.into())],
            Err(why) => {
                let what = format!("the block sample stays text, because {}", why.problem);
                self.note(line + why.line, what);
                kept
            }
        }
    }

    fn note(&mut self, line: usize, what: String) {
        self.notes.push(Note {
            file: self.file.to_owned(),
            line,
            what,
        });
    }
}

/// An Obsidian callout, from the first line of a quote such as `> [!tip] Remember`.
#[derive(Debug, PartialEq, Eq)]
struct Callout {
    kind: String,
    title: String,
    /// `-` folds it closed, `+` folds it open, and nothing doesn't fold it.
    fold: Option<char>,
}

impl Callout {
    /// Reads `[!kind]`, an optional `-` or `+`, then the title.
    fn read(line: &str) -> Option<Self> {
        let rest = line.trim_start().strip_prefix("[!")?;
        let (kind, rest) = rest.split_once(']')?;
        let fine = !kind.is_empty()
            && kind
                .chars()
                .all(|letter| letter.is_ascii_alphanumeric() || letter == '-');
        if !fine {
            return None;
        }
        let kind = kind.to_ascii_lowercase();
        let fold = rest.chars().next().filter(|mark| matches!(mark, '-' | '+'));
        let title = rest
            .get(fold.map_or(0, char::len_utf8)..)
            .unwrap_or_default()
            .trim();
        let title = if title.is_empty() {
            let mut letters = kind.chars();
            letters.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(letters).collect()
            })
        } else {
            title.to_owned()
        };
        Some(Self { kind, title, fold })
    }

    fn open(&self) -> String {
        let class = format!("callout callout-{}", self.kind);
        let title = escape(&self.title);
        match self.fold {
            Some('+') => format!("<details class=\"{class}\" open><summary>{title}</summary>\n"),
            Some(_) => format!("<details class=\"{class}\"><summary>{title}</summary>\n"),
            None => format!("<aside class=\"{class}\"><p class=\"callout-title\">{title}</p>\n"),
        }
    }

    const fn close(&self) -> &'static str {
        if self.fold.is_some() {
            "</details>\n"
        } else {
            "</aside>\n"
        }
    }
}

/// Turns each quote that starts with a callout's line into the callout.
fn callouts(events: Vec<Event<'_>>) -> Vec<Event<'_>> {
    let mut out = Vec::with_capacity(events.len());
    let mut closes: Vec<Option<&'static str>> = Vec::new();
    let mut index = 0;
    while let Some(event) = events.get(index) {
        index += 1;
        match event {
            Event::Start(Tag::BlockQuote(_)) => {
                let rest = events.get(index..).unwrap_or_default();
                if let Some((callout, used, goes_on)) = callout_at(rest) {
                    out.push(Event::Html(callout.open().into()));
                    if goes_on {
                        out.push(Event::Start(Tag::Paragraph));
                    }
                    closes.push(Some(callout.close()));
                    index += used;
                } else {
                    out.push(event.clone());
                    closes.push(None);
                }
            }
            Event::End(TagEnd::BlockQuote(_)) => match closes.pop().flatten() {
                Some(close) => out.push(Event::Html(close.into())),
                None => out.push(event.clone()),
            },
            other => out.push(other.clone()),
        }
    }
    out
}

/// The callout that a quote's first line makes, if it makes one: how many events that line takes,
/// and whether its paragraph goes on after it.
fn callout_at(rest: &[Event<'_>]) -> Option<(Callout, usize, bool)> {
    if !matches!(rest.first(), Some(Event::Start(Tag::Paragraph))) {
        return None;
    }
    let mut line = String::new();
    for (index, event) in rest.iter().enumerate().skip(1) {
        match event {
            Event::Text(text) | Event::Code(text) => line.push_str(text),
            Event::SoftBreak | Event::HardBreak => {
                return Callout::read(&line).map(|callout| (callout, index + 1, true));
            }
            Event::End(TagEnd::Paragraph) => {
                return Callout::read(&line).map(|callout| (callout, index + 1, false));
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use serde_json::Value as Json;
    use zonk_board::{Board, MemoryBoard};

    use super::*;

    /// Each tab's slug and title, with each lesson's slug and title.
    type Outline<'a> = Vec<(&'a str, &'a str, Vec<(&'a str, &'a str)>)>;

    fn samples() -> Samples {
        let sockets = MemoryBoard::new().sockets();
        let blocks: Json = editor_blocks(&Modules::read(&[], &sockets), &sockets);
        Samples::new(blocks["blocks"].as_array().unwrap())
    }

    fn files(notes: &[(&str, &str)]) -> PathwayFiles {
        PathwayFiles {
            id: "Club week".into(),
            notes: notes
                .iter()
                .map(|(path, text)| ((*path).to_owned(), (*text).to_owned()))
                .collect(),
        }
    }

    const ABOUT_NOTE: &str = "---\ntitle: \"Our club week\"\nauthor: Ms Lee\nlicense: CC BY-SA 4.0\nzonk: \"0.4\"\nmodules:\n  - buzzer\n  - led_button\ntags: [zonk, club]\n---\nFive days of Zonk.\n";

    /// A pathway with two tabs, a folder note, numbered and unnumbered names, and notes that
    /// aren't lessons.
    fn week() -> PathwayFiles {
        files(&[
            ("Pathway.md", ABOUT_NOTE),
            ("2 Day two/1 Loops.md", "Loops go round.\n"),
            ("1 Day one/Day one.md", "Today: lights and buttons.\n"),
            (
                "1 Day one/2 Buttons.md",
                "---\ntitle: Press it\n---\nPress a button. See [[Loops]].\n",
            ),
            ("1 Day one/1 Lights.md", "Turn a light on.\n"),
            ("1 Day one/pictures/notes.md", "Not a lesson.\n"),
            (
                "1 Day one/Extra.md",
                "Unnumbered, so after the numbered ones.\n",
            ),
            (".obsidian/workspace.md", "Never read.\n"),
            ("attachments/readme.txt", "Not a note.\n"),
            ("Ideas.md", "A note at the top that isn't Pathway.md.\n"),
        ])
    }

    fn read_now(files: &PathwayFiles) -> Result<(Pathway, Vec<Note>), PathwayFault> {
        read(files, &samples(), "0.4.0")
    }

    #[test]
    fn a_pathway_has_its_properties_and_its_tabs_of_lessons_in_order() {
        let (pathway, notes) = read_now(&week()).unwrap();
        assert_eq!(notes, []);
        assert_eq!(pathway.id, "Club week");
        assert_eq!(pathway.slug, "club-week");
        assert_eq!(pathway.title, "Our club week");
        assert_eq!(pathway.author.as_deref(), Some("Ms Lee"));
        assert_eq!(pathway.license.as_deref(), Some("CC BY-SA 4.0"));
        assert_eq!(pathway.modules, ["buzzer", "led_button"]);
        assert_eq!(pathway.intro, "<p>Five days of Zonk.</p>\n");
        let tabs: Outline<'_> = pathway
            .tabs
            .iter()
            .map(|tab| {
                let lessons = tab
                    .lessons
                    .iter()
                    .map(|l| (l.slug.as_str(), l.title.as_str()));
                (tab.slug.as_str(), tab.title.as_str(), lessons.collect())
            })
            .collect();
        assert_eq!(
            tabs,
            [
                (
                    "day-one",
                    "Day one",
                    vec![
                        ("lights", "Lights"),
                        ("press-it", "Press it"),
                        ("extra", "Extra")
                    ]
                ),
                ("day-two", "Day two", vec![("loops", "Loops")]),
            ]
        );
        let day_one = &pathway.tabs[0];
        assert_eq!(day_one.intro, "<p>Today: lights and buttons.</p>\n");
        assert_eq!(pathway.tabs[1].intro, "");
        assert_eq!(
            day_one.lessons[1].html,
            "<p>Press a button. See <a href=\"#club-week/day-two/loops\">Loops</a>.</p>\n"
        );
    }

    #[test]
    fn a_number_at_the_start_of_a_name_sets_the_order_and_is_not_shown() {
        assert_eq!(ordered("2 Day two"), (Some(2), "Day two"));
        assert_eq!(ordered("02-Day two"), (Some(2), "Day two"));
        assert_eq!(ordered("2. Day two"), (Some(2), "Day two"));
        assert_eq!(ordered("10) Ten"), (Some(10), "Ten"));
        assert_eq!(ordered("3D printing"), (None, "3D printing"));
        assert_eq!(ordered("Lights"), (None, "Lights"));
        assert_eq!(ordered("7"), (None, "7"));
        assert_eq!(ordered("7 "), (None, "7 "));
        let mut names = ["Zebra", "10 Ten", "2 Two", "apple"];
        names.sort_by_key(|name| order_key(name));
        assert_eq!(names, ["2 Two", "10 Ten", "apple", "Zebra"]);
    }

    #[test]
    fn properties_are_read_as_obsidian_writes_them() {
        let note = "---\nname: one\nquoted: 'two'\nempty:\nlist: [a, \"b\", ]\nitems:\n- x\n  - y\n# a comment\n\n---\nWords\n";
        let parsed = parse("n.md", note).unwrap();
        assert_eq!(parsed.body, "Words\n");
        assert_eq!(parsed.first_line, 12);
        let props = &parsed.properties;
        assert_eq!(props.text("name"), Some(("one".into(), 2)));
        assert_eq!(props.text("quoted"), Some(("two".into(), 3)));
        assert_eq!(props.text("empty"), None);
        assert_eq!(props.list("empty"), Vec::<String>::new());
        assert_eq!(props.list("list"), ["a", "b"]);
        assert_eq!(props.list("items"), ["x", "y"]);
        assert_eq!(props.list("name"), ["one"]);
        assert_eq!(props.text("missing"), None);
        assert_eq!(props.list("missing"), Vec::<String>::new());
        let plain = parse("n.md", "No properties.\n").unwrap();
        assert_eq!((plain.body, plain.first_line), ("No properties.\n", 1));
        let fault = |line: usize, what: &str| {
            Err::<(), _>(PathwayFault::Properties {
                file: "n.md".into(),
                line,
                what: what.into(),
            })
        };
        let wrong = |note: &str| parse("n.md", note).map(|_| ());
        assert_eq!(
            wrong("---\njust words\n---\n"),
            fault(2, "a property is written as name: value")
        );
        assert_eq!(
            wrong("---\n: nothing\n---\n"),
            fault(2, "a property is written as name: value")
        );
        assert_eq!(
            wrong("---\n- lost\n---\n"),
            fault(2, "a - item needs a property name above it")
        );
        assert_eq!(
            wrong("---\ntitle: x\n"),
            fault(1, "the properties have no --- line after them")
        );
        assert_eq!(unquote("\""), "\"");
        assert_eq!(unquote("'mixed\""), "'mixed\"");
    }

    #[test]
    fn links_go_to_lessons_and_other_notes_are_words() {
        let notes = files(&[
            ("Pathway.md", "---\ntitle: T\n---\n"),
            (
                "1 One/1 First.md",
                "[[Second]], [[2 Second|the second]], [[Second#Part]], [[2 Two/2 Second]], [the second](2%20Second.md), [[Pathway]], [[One]], [[Nowhere]], [nowhere](Nowhere.md), [web](https://example.org) and [up](#top).\n\n![[picture.png]] ![a doorbell](attachments/door.png)\n",
            ),
            ("2 Two/2 Second.md", "Second.\n"),
            ("1 One/One.md", "The tab's words.\n"),
        ]);
        let (pathway, notes) = read_now(&notes).unwrap();
        let second = "<a href=\"#club-week/two/second\">";
        assert_eq!(
            pathway.tabs[0].lessons[0].html,
            format!(
                "<p>{second}Second</a>, {second}the second</a>, {second}Second#Part</a>, {second}2 Two/2 Second</a>, {second}the second</a>, Pathway, One, Nowhere, nowhere, <a href=\"https://example.org\">web</a> and <a href=\"#top\">up</a>.</p>\n<p>picture.png a doorbell</p>\n"
            )
        );
        assert_eq!(
            notes,
            [
                Note {
                    file: "1 One/1 First.md".into(),
                    line: 1,
                    what: "the link [[Nowhere]] goes to no lesson".into(),
                },
                Note {
                    file: "1 One/1 First.md".into(),
                    line: 1,
                    what: "the link to Nowhere.md goes to no lesson".into(),
                },
            ]
        );
    }

    #[test]
    fn callouts_become_boxes_and_folded_ones_become_hints() {
        let lesson = "> [!tip] Remember\n> Save **often**.\n\n> [!hint]- Stuck?\n> Try a loop.\n\n> [!note]+\n> Open.\n\n> [!warning]\n\n> Just a quote.\n\n> [!no such] x\n\n> - [!tip] in a list\n\n> [!tip] Remember *this*\n> Yes.\n";
        let notes = files(&[
            ("Pathway.md", "---\ntitle: T\n---\n"),
            ("Day/Lesson.md", lesson),
        ]);
        let (pathway, _) = read_now(&notes).unwrap();
        assert_eq!(
            pathway.tabs[0].lessons[0].html,
            "<aside class=\"callout callout-tip\"><p class=\"callout-title\">Remember</p>\n<p>Save <strong>often</strong>.</p>\n</aside>\n\
             <details class=\"callout callout-hint\"><summary>Stuck?</summary>\n<p>Try a loop.</p>\n</details>\n\
             <details class=\"callout callout-note\" open><summary>Note</summary>\n<p>Open.</p>\n</details>\n\
             <aside class=\"callout callout-warning\"><p class=\"callout-title\">Warning</p>\n</aside>\n\
             <blockquote>\n<p>Just a quote.</p>\n</blockquote>\n\
             <blockquote>\n<p>[!no such] x</p>\n</blockquote>\n\
             <blockquote>\n<ul>\n<li>[!tip] in a list</li>\n</ul>\n</blockquote>\n\
             <aside class=\"callout callout-tip\"><p class=\"callout-title\">Remember this</p>\n<p>Yes.</p>\n</aside>\n"
        );
        assert_eq!(Callout::read("[!]"), None);
        assert_eq!(Callout::read("[!tip"), None);
        assert_eq!(
            Callout::read("[!TIP]- <b>"),
            Some(Callout {
                kind: "tip".into(),
                title: "<b>".into(),
                fold: Some('-'),
            })
        );
        assert_eq!(
            Callout::read("[!tip]- <b>").unwrap().open(),
            "<details class=\"callout callout-tip\"><summary>&lt;b&gt;</summary>\n"
        );
    }

    #[test]
    fn samples_become_blocks_and_one_that_cannot_stays_text_with_its_line() {
        let lesson = "<b>HTML is text</b>\n\n```zonk\nwhen started\n  wait [1] seconds\n```\n\n```zonk\nfly to the moon\n```\n\n```text\nwhen started\n```\n\n```zonk\nnever ends\n";
        let notes = files(&[
            ("Pathway.md", "---\ntitle: T\n---\n"),
            ("Day/Lesson.md", lesson),
        ]);
        let (pathway, notes) = read_now(&notes).unwrap();
        let html = &pathway.tabs[0].lessons[0].html;
        assert!(
            html.starts_with(
                "<p>&lt;b&gt;HTML is text&lt;/b&gt;</p>\n<figure class=\"lesson-blocks\""
            ),
            "{html}"
        );
        assert!(
            html.contains("<pre><code class=\"language-zonk\">fly to the moon\n</code></pre>\n<pre><code class=\"language-text\">when started\n</code></pre>"),
            "{html}"
        );
        assert!(html.contains("never ends"), "{html}");
        let said: Vec<String> = notes.iter().map(Note::to_string).collect();
        assert_eq!(
            said,
            [
                "Day/Lesson.md, line 9: the block sample stays text, because no block has these words",
                "Day/Lesson.md, line 17: the block sample stays text, because no block has these words",
            ]
        );
        assert_eq!(
            Note {
                file: "a.md".into(),
                line: 3,
                what: "x".into()
            }
            .to_string(),
            "a.md, line 3: x"
        );
    }

    #[test]
    fn a_line_is_counted_in_the_file_after_its_properties() {
        let lesson = "---\ntitle: Lesson\n---\n\n[[Nowhere]]\n";
        let notes = files(&[
            ("Pathway.md", "---\ntitle: T\n---\n"),
            ("Day/Lesson.md", lesson),
        ]);
        let (_, notes) = read_now(&notes).unwrap();
        assert_eq!(notes[0].line, 5);
    }

    #[test]
    fn titles_that_repeat_get_their_own_addresses() {
        let notes = files(&[
            ("Pathway.md", "---\ntitle: T\n---\n"),
            ("1 Day/1 Same.md", ""),
            ("1 Day/2 Same.md", ""),
            ("2 Day/1 Same.md", ""),
        ]);
        let (pathway, _) = read_now(&notes).unwrap();
        let slugs: Vec<Vec<&str>> = pathway
            .tabs
            .iter()
            .map(|tab| {
                tab.lessons
                    .iter()
                    .map(|lesson| lesson.slug.as_str())
                    .collect()
            })
            .collect();
        assert_eq!(slugs, [vec!["same", "same-1"], vec!["same"]]);
        let tabs: Vec<&str> = pathway.tabs.iter().map(|tab| tab.slug.as_str()).collect();
        assert_eq!(tabs, ["day", "day-1"]);
    }

    #[test]
    fn a_pathway_that_cannot_be_read_says_what_to_fix() {
        let lesson = ("Day/Lesson.md", "Words.\n");
        let about = |text: &str| files(&[("Pathway.md", text), lesson]);
        let wrong = |files: PathwayFiles| read_now(&files).map(|_| ()).unwrap_err();
        assert_eq!(wrong(files(&[lesson])), PathwayFault::NoAbout);
        assert_eq!(wrong(about("No properties.\n")), PathwayFault::NoTitle);
        assert_eq!(
            wrong(about("---\ntitle T\n---\n")),
            PathwayFault::Properties {
                file: "Pathway.md".into(),
                line: 2,
                what: "a property is written as name: value".into(),
            }
        );
        assert_eq!(
            wrong(files(&[
                ("Pathway.md", "---\ntitle: T\n---\n"),
                ("Day/x.md", "---\n")
            ])),
            PathwayFault::Properties {
                file: "Day/x.md".into(),
                line: 1,
                what: "the properties have no --- line after them".into(),
            }
        );
        assert_eq!(
            wrong(files(&[("Pathway.md", "---\ntitle: T\n---\n")])),
            PathwayFault::NoTabs
        );
        assert_eq!(
            wrong(files(&[
                ("Pathway.md", "---\ntitle: T\n---\n"),
                ("1 Day/Day.md", "Intro.\n")
            ])),
            PathwayFault::EmptyTab {
                tab: "1 Day".into()
            }
        );
        assert_eq!(
            wrong(about("---\ntitle: T\nzonk: 0.5\n---\n")),
            PathwayFault::NewerZonk {
                wants: "0.5".into(),
                has: "0.4.0".into(),
            }
        );
        assert_eq!(
            wrong(about("---\ntitle: T\nzonk: soon\n---\n")),
            PathwayFault::BadVersion {
                line: 3,
                found: "soon".into(),
            }
        );
        assert_eq!(
            wrong(about("---\ntitle: T\nzonk: 1.2.3.4\n---\n")),
            PathwayFault::BadVersion {
                line: 3,
                found: "1.2.3.4".into(),
            }
        );
        for fine in ["0.4", "0.4.0", "0", "0.3.9"] {
            let text = format!("---\ntitle: T\nzonk: {fine}\n---\n");
            assert!(read_now(&about(&text)).is_ok(), "{fine}");
        }
    }

    #[test]
    fn each_fault_says_what_to_fix_in_the_teacher_s_words() {
        for (fault, text) in [
            (
                PathwayFault::NoAbout,
                "there is no Pathway.md at the top of the pathway",
            ),
            (PathwayFault::NoTitle, "Pathway.md needs a title property"),
            (
                PathwayFault::NoTabs,
                "there are no tabs: put each tab's lessons in a folder at the top of the pathway",
            ),
            (
                PathwayFault::EmptyTab {
                    tab: "1 Day".into(),
                },
                "the tab 1 Day has no lessons",
            ),
            (
                PathwayFault::NewerZonk {
                    wants: "0.5".into(),
                    has: "0.4.0".into(),
                },
                "the pathway needs Zonk 0.5 or newer, and this Pi has Zonk 0.4.0",
            ),
            (
                PathwayFault::BadVersion {
                    line: 3,
                    found: "soon".into(),
                },
                "Pathway.md, line 3: zonk must be a version such as \"0.5\", not \"soon\"",
            ),
            (
                PathwayFault::Properties {
                    file: "a.md".into(),
                    line: 2,
                    what: "x".into(),
                },
                "a.md, line 2: x",
            ),
            (
                PathwayFault::ZipTooBig { megabytes: 20 },
                "the zip is bigger than 20 MB",
            ),
            (
                PathwayFault::TooMuch { megabytes: 50 },
                "what it holds is bigger than 50 MB",
            ),
            (
                PathwayFault::TooManyFiles { most: 500 },
                "it holds more than 500 files",
            ),
            (
                PathwayFault::ClimbsOut {
                    name: "../settings.toml".into(),
                },
                "the name ../settings.toml leads out of the pathway",
            ),
            (
                PathwayFault::Link {
                    name: "Day/x.md".into(),
                },
                "Day/x.md is a link, and a pathway can't have links in it",
            ),
            (
                PathwayFault::NotZip {
                    detail: "no end".into(),
                },
                "it isn't a zip that Zonk can open (no end)",
            ),
            (
                PathwayFault::Unreadable {
                    file: "Day/x.md".into(),
                    detail: "denied".into(),
                },
                "Day/x.md can't be read (denied)",
            ),
        ] {
            assert_eq!(fault.to_string(), text);
        }
    }

    #[test]
    fn a_pathway_is_read_with_the_blocks_of_these_modules() {
        let sockets = MemoryBoard::new().sockets();
        let lesson =
            "```zonk\nwhen button [D16] pressed\n  play note [E5] for [0.3] seconds on [D5]\n```\n";
        let notes = files(&[
            ("Pathway.md", "---\ntitle: T\n---\n"),
            ("Day/Lesson.md", lesson),
        ]);
        let (pathway, notes) =
            read_pathway(&notes, &Modules::read(&[], &sockets), &sockets).unwrap();
        assert_eq!(notes, []);
        assert!(pathway.tabs[0].lessons[0].html.starts_with("<figure"));
    }
}
