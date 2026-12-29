//! A teacher's pathway: an Obsidian vault of lessons in tabs, read with the same code as the
//! guide's lessons, so its lessons get block samples, rings and step-by-step steps too. The
//! format is in `docs/pathways.md`.
//!
//! `Pathway.md` at the top gives the pathway's properties. Each folder at the top that has notes
//! in it is a tab, and each note in it is a lesson, except a note with the folder's own name,
//! whose words go at the top of the tab. A number at the start of a name sets the order.

use std::{collections::BTreeMap, fmt};

use axum::body::Bytes;
use pulldown_cmark::{CowStr, Event, LinkType, Options, Parser, Tag, TagEnd, html};
use serde_json::{Value as Json, json};
use thiserror::Error;
use zonk_blocks::{Samples, editor_blocks};
use zonk_board::Sockets;
use zonk_errors::{MOST_PROJECT_BYTES, MOST_PROJECT_MEGABYTES};
use zonk_modules::Modules;

use crate::{
    WebError,
    lessons::{Lesson, escape, sample_figure, samples_of, slug, starts_sample},
};

/// The note at the top of a vault that says what the pathway is.
const ABOUT: &str = "Pathway.md";
/// The Zonk that reads the pathway.
const ZONK: &str = env!("CARGO_PKG_VERSION");

/// A pathway as the SD card or a zip gives it: its ID, the file or folder name, and its notes,
/// pictures and starter projects, by path inside the vault, with `/` between folders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathwayFiles {
    /// The file or folder name, without `.zip`.
    pub id: String,
    /// Each `.md` note, by path and text.
    pub notes: Vec<(String, String)>,
    /// Each picture, by path and contents. Only the kinds [`picture_type`] knows are used.
    pub pictures: Vec<(String, Vec<u8>)>,
    /// Each `.json` starter project, by path and text.
    pub projects: Vec<(String, String)>,
}

/// Whether a file is a starter project, by the end of its name: `.json`.
#[must_use]
pub fn is_project(path: &str) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, end)| end.eq_ignore_ascii_case("json"))
}

/// The blocks a starter project brings, as text, or why it can't be used. The file is a saved
/// project, with its blocks under `workspace`, or only the blocks.
fn starter_blocks(text: &str) -> Result<String, String> {
    if text.len() > MOST_PROJECT_BYTES {
        return Err(format!("it is bigger than {MOST_PROJECT_MEGABYTES} MB"));
    }
    let read: Json = serde_json::from_str(text)
        .map_err(|error| format!("it isn't a saved project ({error})"))?;
    let blocks = read.get("workspace").unwrap_or(&read);
    if blocks.is_object() {
        Ok(blocks.to_string())
    } else {
        Err("it isn't a saved project".into())
    }
}

/// The kind of picture a file is, by the end of its name, as a web address's content type:
/// PNG, JPEG or SVG. Nothing for any other file.
#[must_use]
pub fn picture_type(path: &str) -> Option<&'static str> {
    let end = path.rsplit_once('.')?.1.to_ascii_lowercase();
    match end.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "svg" => Some("image/svg+xml"),
        _ => None,
    }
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
    /// Each pathway's pictures, by ID, then by path.
    pictures: BTreeMap<String, BTreeMap<String, Bytes>>,
    /// The blocks of each pathway's starter projects, by ID, then by path. One that can't be
    /// used isn't here.
    starters: BTreeMap<String, BTreeMap<String, String>>,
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
        let mut pictures = BTreeMap::new();
        let mut starters = BTreeMap::new();
        for files in all {
            let (pathway, notes) = match read(&files, &samples, ZONK) {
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
            let shown = files
                .pictures
                .into_iter()
                .filter(|(path, _)| picture_type(path).is_some());
            let shown = shown.map(|(path, bytes)| (path, Bytes::from(bytes)));
            pictures.insert(pathway.id.clone(), shown.collect());
            let usable = files.projects.iter().filter_map(|(path, text)| {
                let blocks = starter_blocks(text).ok()?;
                Some((path.clone(), blocks))
            });
            starters.insert(pathway.id.clone(), usable.collect());
            each.insert(pathway.id, whole.to_string());
        }
        let list = Json::Array(list).to_string();
        (
            Self {
                list,
                each,
                pictures,
                starters,
            },
            problems,
        )
    }

    /// One of a pathway's pictures, with its content type.
    pub(crate) fn picture(&self, id: &str, path: &str) -> Option<(&'static str, Bytes)> {
        let bytes = self.pictures.get(id)?.get(path)?;
        Some((picture_type(path)?, bytes.clone()))
    }

    /// The blocks of one of a pathway's starter projects.
    pub(crate) fn starter(&self, id: &str, path: &str) -> Option<&str> {
        Some(self.starters.get(id)?.get(path)?.as_str())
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

/// The pictures of a pathway, to find the one a lesson shows, and the address they are served at.
/// Its starter projects are found the same way.
struct Pictures {
    /// Their paths in the vault, in order.
    paths: Vec<String>,
    /// The start of each one's address: the pathway's own.
    address: String,
}

impl Pictures {
    /// The starter projects of a pathway, found by name as its pictures are.
    fn starters(files: &PathwayFiles) -> Self {
        let mut paths: Vec<String> = files
            .projects
            .iter()
            .map(|(path, _)| path.clone())
            .filter(|path| is_project(path))
            .collect();
        paths.sort();
        let address = format!("/api/pathways/{}/projects/", encoded(&files.id));
        Self { paths, address }
    }

    fn new(files: &PathwayFiles) -> Self {
        let mut paths: Vec<String> = files
            .pictures
            .iter()
            .map(|(path, _)| path.clone())
            .filter(|path| picture_type(path).is_some())
            .collect();
        paths.sort();
        let address = format!("/api/pathways/{}/pictures/", encoded(&files.id));
        Self { paths, address }
    }

    /// The picture that `![[name]]` in a note in `folder` shows: by its name anywhere in the
    /// vault, or by its path, as Obsidian finds it. If two have that name, the one nearest the
    /// note wins.
    fn named(&self, name: &str, folder: &[&str]) -> Option<&str> {
        let name = name.trim().to_lowercase();
        let ending = format!("/{name}");
        self.paths
            .iter()
            .filter(|path| {
                let path = path.to_lowercase();
                path == name || path.ends_with(&ending)
            })
            .max_by_key(|path| {
                let parts: Vec<&str> = path.split('/').collect();
                let near = parts
                    .iter()
                    .zip(folder)
                    .take_while(|(one, other)| one == other)
                    .count();
                (
                    near,
                    std::cmp::Reverse(parts.len()),
                    std::cmp::Reverse(path.as_str()),
                )
            })
            .map(String::as_str)
    }

    /// The picture that `![words](path)` in a note in `folder` shows: a path from the note's
    /// folder, or else from the top of the vault.
    fn at(&self, path: &str, folder: &[&str]) -> Option<&str> {
        let path = decoded(path);
        let from = |start: &[&str]| -> Option<String> {
            let mut parts: Vec<&str> = start.to_vec();
            for part in path.split('/') {
                match part {
                    "" | "." => {}
                    ".." => {
                        parts.pop()?;
                    }
                    part => parts.push(part),
                }
            }
            Some(parts.join("/").to_lowercase())
        };
        let find = |wanted: String| {
            self.paths
                .iter()
                .find(|path| path.to_lowercase() == wanted)
                .map(String::as_str)
        };
        from(folder)
            .and_then(find)
            .or_else(|| from(&[]).and_then(find))
    }
}

/// Text for a web address, with each `/` kept and everything else but letters, digits and
/// `-._~` written as `%` and two hex digits.
fn encoded(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                char::from(byte).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

/// A path from a note, with each `%` and two hex digits turned back into what it stands for.
fn decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let hex = bytes
            .get(at + 1..at + 3)
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match hex {
            Some(value) if byte == b'%' => {
                out.push(value);
                at += 3;
            }
            _ => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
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
    let starters = Pictures::starters(files);
    // The address of the project each lesson starts from. One that is named and can't be used
    // is a problem with its note and line, and the lesson has no button.
    let mut starter_of = |lesson: &Pending<'_>| -> Option<String> {
        let (name, line) = lesson.parsed.properties.text("starter")?;
        let mut folder: Vec<&str> = lesson.file.split('/').collect();
        folder.pop();
        let found = starters
            .named(&name, &folder)
            .or_else(|| starters.named(&format!("{name}.json"), &folder));
        let text = found.and_then(|path| files.projects.iter().find(|(other, _)| other == path));
        let what = match text.map(|(path, text)| (path, starter_blocks(text))) {
            Some((path, Ok(_))) => return Some(format!("{}{}", starters.address, encoded(path))),
            Some((path, Err(why))) => format!("the starter project {path} can't be used: {why}"),
            None => format!("the starter project {name} isn't in the pathway"),
        };
        problems.push(Note {
            file: lesson.file.to_owned(),
            line,
            what,
        });
        None
    };
    let mut starts: Vec<Option<String>> = Vec::new();
    for folder in folders.values() {
        starts.extend(folder.lessons.iter().map(&mut starter_of));
    }
    let mut starts = starts.into_iter();
    let pictures = Pictures::new(files);
    let mut render = |file: &str, parsed: &Parsed<'_>| {
        Render {
            samples,
            links: &links,
            pictures: &pictures,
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
                starter: starts.next().flatten(),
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

/// Reads a version of one to three plain numbers, such as `0.5` or `1.0.0`, as three numbers.
fn version_numbers(version: &str) -> Option<[u64; 3]> {
    let mut numbers = [0; 3];
    let mut parts = version.split('.');
    for (slot, part) in numbers.iter_mut().zip(parts.by_ref()) {
        *slot = part.parse().ok()?;
    }
    parts.next().is_none().then_some(numbers)
}

/// Reads Zonk's own version as three numbers, leaving out anything from the first `-` or `+`,
/// so a release candidate such as `1.0.0-rc.1` counts as 1.0.0.
fn zonk_numbers(has: &str) -> Option<[u64; 3]> {
    let numbers = has.split(['-', '+']).next().unwrap_or(has);
    version_numbers(numbers)
}

/// Refuses a pathway that wants a newer Zonk than `has`.
fn check_version(wants: &str, line: usize, has: &str) -> Result<(), PathwayFault> {
    let wanted = version_numbers(wants).ok_or_else(|| PathwayFault::BadVersion {
        line,
        found: wants.to_owned(),
    })?;
    // Zonk's version comes from the build, and a test checks that it always reads.
    let here = zonk_numbers(has).unwrap_or_else(|| {
        tracing::warn!(
            version = has,
            "Zonk's own version isn't numbers; counting it as 0.0.0"
        );
        [0; 3]
    });
    if wanted > here {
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
    pictures: &'a Pictures,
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

/// A picture being read from a note: its address, and the words that describe it so far.
struct Shown {
    address: String,
    words: String,
    /// The name the picture was found by, which describes it when nothing else does.
    name: String,
    /// Whether the words are a size, as in `![[doorbell.png|300]]`, or the name itself.
    plain_name: bool,
    /// How many pictures inside its words have started and not yet ended, so their ends
    /// aren't taken for its own.
    inside: usize,
}

impl Shown {
    /// The picture, at most as wide as the lesson, and as wide as `|300` says if it says.
    fn html(&self) -> String {
        let words = self.words.trim();
        let (width, height) = words
            .split_once('x')
            .map_or((words, ""), |(width, height)| (width, height));
        let digits =
            |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
        let size = digits(width) && (height.is_empty() || digits(height));
        let words = if size || self.plain_name {
            let stem = self.name.rsplit('/').next().unwrap_or_default();
            stem.rsplit_once('.').map_or(stem, |(stem, _)| stem)
        } else {
            words
        };
        let width = if size {
            format!(" width=\"{width}\"")
        } else {
            String::new()
        };
        format!(
            "<img class=\"lesson-picture\" src=\"{}\" alt=\"{}\"{width}>",
            escape(&self.address),
            escape(words)
        )
    }
}

impl Render<'_, '_> {
    fn html(&mut self, markdown: &str) -> String {
        let options = Options::ENABLE_TABLES | Options::ENABLE_WIKILINKS;
        let mut events = Vec::new();
        let mut sample: Option<(Vec<Event<'_>>, usize)> = None;
        let mut open: Vec<Kept> = Vec::new();
        let mut shown: Option<Shown> = None;
        let folder: Vec<&str> = self.file.split('/').collect();
        let folder = folder.split_last().map_or(&[][..], |(_, folder)| folder);
        // Where each newline is, so an event's line is a search and not a count from the top.
        // Events don't always come in the order of their places, so a running count won't do.
        let newlines: Vec<usize> = markdown.match_indices('\n').map(|(at, _)| at).collect();
        for (event, place) in Parser::new_ext(markdown, options).into_offset_iter() {
            let line = self.first_line + newlines.partition_point(|&at| at < place.start);
            if let Some((kept, _)) = sample.as_mut() {
                let ended = matches!(event, Event::End(TagEnd::CodeBlock));
                kept.push(event);
                if ended && let Some((kept, line)) = sample.take() {
                    events.extend(self.sample(kept, line));
                }
                continue;
            }
            if let Some(picture) = shown.as_mut() {
                match event {
                    Event::Text(text) | Event::Code(text) => picture.words.push_str(&text),
                    Event::Start(Tag::Image { .. }) => picture.inside += 1,
                    Event::End(TagEnd::Image) if picture.inside > 0 => picture.inside -= 1,
                    Event::End(TagEnd::Image) => {
                        events.push(Event::Html(picture.html().into()));
                        shown = None;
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
                Event::Start(Tag::Image {
                    link_type,
                    dest_url,
                    ..
                }) => match self.picture(&dest_url, link_type, folder, line) {
                    Some(picture) => shown = Some(picture),
                    // One that can't be shown keeps its words.
                    None => open.push(Kept::Dropped),
                },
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

    /// The picture that a note's `![[name]]` or `![words](path)` shows, or nothing, with a note
    /// saying why. `![[Another note]]`, which Obsidian shows as that note, stays as its words.
    fn picture(
        &mut self,
        dest: &str,
        link_type: LinkType,
        folder: &[&str],
        line: usize,
    ) -> Option<Shown> {
        let wiki = matches!(link_type, LinkType::WikiLink { .. });
        let name = dest.split(['#', '|']).next().unwrap_or_default().trim();
        let file = name.rsplit('/').next().unwrap_or_default();
        let ending = file
            .rsplit_once('.')
            .map(|(_, end)| end.to_ascii_lowercase());
        if wiki && ending.as_ref().is_none_or(|end| end == "md") {
            return None;
        }
        if picture_type(name).is_none() {
            self.note(
                line,
                format!("{name} isn't a PNG, JPEG or SVG picture, so it can't be shown"),
            );
            return None;
        }
        let found = if wiki {
            self.pictures.named(name, folder)
        } else if name.contains(':') {
            None
        } else {
            self.pictures.at(name, folder)
        };
        let Some(path) = found else {
            self.note(line, format!("the picture {name} isn't in the pathway"));
            return None;
        };
        Some(Shown {
            address: format!("{}{}", self.pictures.address, encoded(path)),
            words: String::new(),
            name: path.to_owned(),
            plain_name: link_type == LinkType::WikiLink { has_pothole: false },
            inside: 0,
        })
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
    use std::path::Path;

    use zonk_board::{Board, MemoryBoard};
    use zonk_engine::Program;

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
            pictures: Vec::new(),
            projects: Vec::new(),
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

    /// A pathway whose lessons name projects to start from: two that are there, by name and by
    /// path, none, one that isn't there, and two that aren't saved projects.
    fn with_starters() -> PathwayFiles {
        let mut files = files(&[
            ("Pathway.md", ABOUT_NOTE),
            (
                "1 Day/1 Blink.md",
                "---\nstarter: Blink.json\n---\nWords.\n",
            ),
            (
                "1 Day/2 Bell.md",
                "---\ntitle: Bell\nstarter: starters/Door bell\n---\nWords.\n",
            ),
            ("1 Day/3 Plain.md", "Words.\n"),
            ("1 Day/4 Gone.md", "---\nstarter: Nowhere.json\n---\n"),
            (
                "1 Day/5 Broken.md",
                "---\ntitle: Broken\nstarter: Broken.json\n---\n",
            ),
            ("1 Day/6 List.md", "---\nstarter: \"[[List.json]]\"\n---\n"),
        ]);
        files.projects = [
            ("attachments/Blink.json", r#"{"blocks":{"blocks":[]}}"#),
            (
                "starters/Door bell.JSON",
                r#"{"format":2,"name":"Bell","workspace":{"variables":[]}}"#,
            ),
            ("attachments/Broken.json", "{\"blo"),
            ("attachments/List.json", "[1]"),
        ]
        .map(|(path, text)| (path.to_owned(), text.to_owned()))
        .to_vec();
        files
    }

    #[test]
    fn a_lesson_names_the_project_it_starts_from_by_name_or_by_path() {
        let (pathway, notes) = read_now(&with_starters()).unwrap();
        let starters: Vec<Option<&str>> = pathway.tabs[0]
            .lessons
            .iter()
            .map(|lesson| lesson.starter.as_deref())
            .collect();
        assert_eq!(
            starters,
            [
                Some("/api/pathways/Club%20week/projects/attachments/Blink.json"),
                Some("/api/pathways/Club%20week/projects/starters/Door%20bell.JSON"),
                None,
                None,
                None,
                None,
            ]
        );
        // Each one that can't be used is a problem with its note and the line that names it.
        let notes: Vec<String> = notes.iter().map(ToString::to_string).collect();
        let [gone, broken, list] = &notes[..] else {
            panic!("{notes:?}");
        };
        assert_eq!(
            gone,
            "1 Day/4 Gone.md, line 2: the starter project Nowhere.json isn't in the pathway"
        );
        let start = "1 Day/5 Broken.md, line 3: the starter project attachments/Broken.json \
                     can't be used: it isn't a saved project (";
        assert!(broken.starts_with(start), "{broken}");
        assert_eq!(
            list,
            "1 Day/6 List.md, line 2: the starter project [[List.json]] isn't in the pathway"
        );
        // A lesson says where its project is only when it has one.
        let lessons: Vec<Json> = pathway.tabs[0]
            .lessons
            .iter()
            .map(Lesson::to_json)
            .collect();
        assert_eq!(
            lessons[0]["starter"],
            "/api/pathways/Club%20week/projects/attachments/Blink.json"
        );
        assert!(lessons[2].get("starter").is_none(), "{}", lessons[2]);
    }

    #[test]
    fn a_starter_project_is_a_saved_project_or_only_its_blocks() {
        assert_eq!(
            starter_blocks(r#" {"blocks": {"blocks": []}} "#),
            Ok(r#"{"blocks":{"blocks":[]}}"#.into())
        );
        assert_eq!(
            starter_blocks(r#"{"format":2,"revision":7,"workspace":{"variables":[]}}"#),
            Ok(r#"{"variables":[]}"#.into())
        );
        assert_eq!(starter_blocks("{}"), Ok("{}".into()));
        for bad in ["[1]", "7", r#"{"workspace":[1]}"#, r#""words""#] {
            assert_eq!(
                starter_blocks(bad),
                Err("it isn't a saved project".into()),
                "{bad}"
            );
        }
        let cut_short = starter_blocks("{\"blo").unwrap_err();
        assert!(
            cut_short.starts_with("it isn't a saved project ("),
            "{cut_short}"
        );
        let at_the_limit = padded_to(r#"{"a":1}"#, MOST_PROJECT_BYTES);
        assert_eq!(starter_blocks(&at_the_limit), Ok(r#"{"a":1}"#.into()));
        let big = padded_to(r#"{"a":1}"#, MOST_PROJECT_BYTES + 1);
        assert_eq!(starter_blocks(&big), Err("it is bigger than 1 MB".into()));
        for (name, project) in [
            ("Blink.json", true),
            ("starters/Door bell.JSON", true),
            ("Blink.md", false),
            ("json", false),
            ("Blink.json.txt", false),
        ] {
            assert_eq!(is_project(name), project, "{name}");
        }
    }

    /// Some JSON with spaces after it, so it is this many bytes long.
    fn padded_to(json: &str, bytes: usize) -> String {
        format!("{json}{}", " ".repeat(bytes - json.len()))
    }

    #[test]
    fn only_the_starter_projects_that_can_be_used_are_served() {
        let sockets = MemoryBoard::new().sockets();
        let modules = Modules::read(&[], &sockets);
        let blocks: Json = editor_blocks(&modules, &sockets);
        let (served, problems) = Served::read(vec![with_starters()], &blocks, &modules);
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert_eq!(
            served.starter("Club week", "attachments/Blink.json"),
            Some(r#"{"blocks":{"blocks":[]}}"#)
        );
        assert_eq!(
            served.starter("Club week", "starters/Door bell.JSON"),
            Some(r#"{"variables":[]}"#)
        );
        for (id, path) in [
            ("Club week", "attachments/Broken.json"),
            ("Club week", "attachments/List.json"),
            ("Club week", "Blink.json"),
            ("Nowhere", "attachments/Blink.json"),
        ] {
            assert_eq!(served.starter(id, path), None, "{id} {path}");
        }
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
                "[[Second]], [[2 Second|the second]], [[Second#Part]], [[2 Two/2 Second]], [the second](2%20Second.md), [[Pathway]], [[One]], [[Nowhere]], [nowhere](Nowhere.md), [web](https://example.org) and [up](#top).\n\n![[Second]]\n",
            ),
            ("2 Two/2 Second.md", "Second.\n"),
            ("1 One/One.md", "The tab's words.\n"),
        ]);
        let (pathway, notes) = read_now(&notes).unwrap();
        let second = "<a href=\"#club-week/two/second\">";
        assert_eq!(
            pathway.tabs[0].lessons[0].html,
            format!(
                "<p>{second}Second</a>, {second}the second</a>, {second}Second#Part</a>, {second}2 Two/2 Second</a>, {second}the second</a>, Pathway, One, Nowhere, nowhere, <a href=\"https://example.org\">web</a> and <a href=\"#top\">up</a>.</p>\n<p>Second</p>\n"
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
    fn problems_after_a_table_and_a_nested_list_keep_their_lines() {
        let lesson = "| a | b |\n|---|---|\n| 1 | 2 |\n\n- one\n  - two\n    - three\n\n![[Gone.png]]\n\n[[Nowhere]]\n\n```zonk\nfly to the moon\n```\n\nLast words [[Also nowhere]]";
        let notes = files(&[
            ("Pathway.md", "---\ntitle: T\n---\n"),
            ("Day/Lesson.md", lesson),
        ]);
        let (_, notes) = read_now(&notes).unwrap();
        let lines: Vec<(&str, usize)> = notes
            .iter()
            .map(|note| (note.file.as_str(), note.line))
            .collect();
        assert_eq!(
            lines,
            [
                ("Day/Lesson.md", 9),
                ("Day/Lesson.md", 11),
                ("Day/Lesson.md", 14),
                ("Day/Lesson.md", 17),
            ],
            "{notes:?}"
        );
    }

    #[test]
    fn an_empty_note_and_one_with_no_newline_at_the_end_are_read() {
        let notes = files(&[
            ("Pathway.md", "---\ntitle: T\n---\n"),
            ("Day/Empty.md", ""),
            ("Day/Short.md", "No newline [[Nowhere]]"),
        ]);
        let (pathway, notes) = read_now(&notes).unwrap();
        assert_eq!(pathway.tabs[0].lessons.len(), 2);
        let lines: Vec<usize> = notes.iter().map(|note| note.line).collect();
        assert_eq!(lines, [1]);
    }

    #[test]
    fn a_note_of_many_lines_is_read_quickly() {
        let lesson: String = (0..20_000)
            .map(|line| format!("[[Nowhere {line}]]\n"))
            .collect();
        let notes = files(&[
            ("Pathway.md", "---\ntitle: T\n---\n"),
            ("Day/Long.md", &lesson),
        ]);
        let started = std::time::Instant::now();
        let (_, notes) = read_now(&notes).unwrap();
        let took = started.elapsed();
        assert_eq!(notes.len(), 20_000);
        assert_eq!(notes[19_999].line, 20_000);
        assert!(took < std::time::Duration::from_secs(3), "{took:?}");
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

    /// A pathway that wants Zonk `wants`, read on a Pi with Zonk `has`.
    fn read_on(has: &str, wants: &str) -> Result<(), PathwayFault> {
        let text = format!("---\ntitle: T\nzonk: {wants}\n---\n");
        let files = files(&[("Pathway.md", &text), ("Day/Lesson.md", "Words.\n")]);
        read(&files, &samples(), has).map(|_| ())
    }

    #[test]
    fn a_release_candidate_of_zonk_counts_as_its_numbers() {
        for (has, fine, newer) in [
            (
                "1.0.0-rc.1",
                &["0.5", "1", "1.0.0"][..],
                &["1.0.1", "1.1"][..],
            ),
            ("1.0.0+build.5", &["0.5", "1", "1.0.0"], &["1.0.1", "1.1"]),
            (
                "1.2.0-beta.2+x",
                &["0.5", "1", "1.2", "1.2.0"],
                &["1.2.1", "1.3", "2"],
            ),
        ] {
            for wants in fine {
                assert_eq!(read_on(has, wants), Ok(()), "{has} with {wants}");
            }
            for wants in newer {
                assert_eq!(
                    read_on(has, wants),
                    Err(PathwayFault::NewerZonk {
                        wants: (*wants).to_owned(),
                        has: has.to_owned(),
                    }),
                    "{has} with {wants}"
                );
            }
        }
    }

    #[test]
    fn a_pathway_that_names_a_release_candidate_is_refused() {
        for wants in ["1.0.0-rc.1", "1.0.0+build.5", "1.0-rc", "-1", "1.0.0-"] {
            assert_eq!(
                read_on("2.0.0", wants),
                Err(PathwayFault::BadVersion {
                    line: 3,
                    found: wants.to_owned(),
                }),
                "{wants}"
            );
        }
    }

    #[test]
    fn the_version_zonk_is_built_with_reads_as_numbers() {
        assert!(zonk_numbers(ZONK).is_some(), "{ZONK}");
        assert_eq!(zonk_numbers("1.0.0-rc.1"), Some([1, 0, 0]));
        assert_eq!(zonk_numbers("1.2.0-beta.2+x"), Some([1, 2, 0]));
        assert_eq!(zonk_numbers("0.4"), Some([0, 4, 0]));
        assert_eq!(zonk_numbers("soon"), None);
        assert_eq!(zonk_numbers("-rc.1"), None);
        // If it ever didn't read, it would count as 0.0.0, and the log would say so.
        assert_eq!(read_on("soon", "0"), Ok(()));
        assert_eq!(
            read_on("soon", "0.1"),
            Err(PathwayFault::NewerZonk {
                wants: "0.1".into(),
                has: "soon".into(),
            })
        );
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

    /// A pathway with pictures in it, and one lesson with these words.
    fn with_pictures(lesson: &str) -> (Pathway, Vec<Note>) {
        let mut vault = files(&[
            ("Pathway.md", "---\ntitle: T\n---\n"),
            ("1 Day/Lesson.md", lesson),
        ]);
        vault.pictures = [
            "attachments/doorbell.png",
            "1 Day/doorbell.png",
            "1 Day/pictures/Board photo.JPEG",
            "attachments/wiring.svg",
            "attachments/film.gif",
            "1 Day/big.png",
            "1 Day/small.png",
        ]
        .iter()
        .map(|path| ((*path).to_owned(), b"picture".to_vec()))
        .collect();
        read_now(&vault).unwrap()
    }

    const PICTURES: &str = "/api/pathways/Club%20week/pictures/";

    #[test]
    fn a_picture_is_found_by_its_name_nearest_the_note_or_by_its_path() {
        let lesson = "![[doorbell.png]]\n\n![[attachments/doorbell.png|The doorbell]]\n\n![[board photo.jpeg|300]]\n\n![[wiring.svg|200x100]]\n\n![The board](pictures/Board%20photo.JPEG)\n\n![](attachments/wiring.svg)\n\n![Up](../attachments/doorbell.png)\n";
        let (pathway, notes) = with_pictures(lesson);
        assert_eq!(notes, []);
        let img = |path: &str, alt: &str, width: &str| {
            format!("<img class=\"lesson-picture\" src=\"{PICTURES}{path}\" alt=\"{alt}\"{width}>")
        };
        let expected = [
            img("1%20Day/doorbell.png", "doorbell", ""),
            img("attachments/doorbell.png", "The doorbell", ""),
            img(
                "1%20Day/pictures/Board%20photo.JPEG",
                "Board photo",
                " width=\"300\"",
            ),
            img("attachments/wiring.svg", "wiring", " width=\"200\""),
            img("1%20Day/pictures/Board%20photo.JPEG", "The board", ""),
            img("attachments/wiring.svg", "", ""),
            img("attachments/doorbell.png", "Up", ""),
        ]
        .map(|picture| format!("<p>{picture}</p>\n"))
        .concat();
        assert_eq!(pathway.tabs[0].lessons[0].html, expected);
    }

    #[test]
    fn a_picture_that_cannot_be_shown_keeps_its_words_and_says_why() {
        let lesson = "![[nowhere.png]] ![A film](attachments/film.gif) ![[Lesson]] ![Web](https://example.org/a.png) ![Out](../../doorbell.png) ![[Clip.mp4]]\n";
        let (pathway, notes) = with_pictures(lesson);
        assert_eq!(
            pathway.tabs[0].lessons[0].html,
            "<p>nowhere.png A film Lesson Web Out Clip.mp4</p>\n"
        );
        let said: Vec<&str> = notes.iter().map(|note| note.what.as_str()).collect();
        assert_eq!(
            said,
            [
                "the picture nowhere.png isn't in the pathway",
                "attachments/film.gif isn't a PNG, JPEG or SVG picture, so it can't be shown",
                "the picture https://example.org/a.png isn't in the pathway",
                "the picture ../../doorbell.png isn't in the pathway",
                "Clip.mp4 isn't a PNG, JPEG or SVG picture, so it can't be shown",
            ]
        );
    }

    /// The only lesson's HTML, checking that its words read with no notes.
    fn picture_html(lesson: &str) -> String {
        let (pathway, notes) = with_pictures(lesson);
        assert_eq!(notes, []);
        pathway.tabs[0].lessons[0].html.clone()
    }

    #[test]
    fn a_picture_in_a_link_is_inside_the_closed_link() {
        assert_eq!(
            picture_html("[![doorbell](doorbell.png)](https://example.org) after\n"),
            format!(
                "<p><a href=\"https://example.org\"><img class=\"lesson-picture\" \
                 src=\"{PICTURES}1%20Day/doorbell.png\" alt=\"doorbell\"></a> after</p>\n"
            )
        );
    }

    #[test]
    fn a_picture_in_a_pictures_words_joins_its_words() {
        let big = format!(
            "<img class=\"lesson-picture\" src=\"{PICTURES}1%20Day/big.png\" alt=\"a b c\">"
        );
        assert_eq!(
            picture_html("![a ![b](small.png) c](big.png)\n"),
            format!("<p>{big}</p>\n")
        );
        assert_eq!(
            picture_html("![a ![b ![c](small.png) d](small.png) e](big.png) after\n"),
            format!(
                "<p><img class=\"lesson-picture\" src=\"{PICTURES}1%20Day/big.png\" \
                 alt=\"a b c d e\"> after</p>\n"
            )
        );
    }

    #[test]
    fn a_link_around_a_picture_in_a_pictures_words_is_closed_before_what_follows() {
        assert_eq!(
            picture_html("[![a ![b](small.png) c](big.png)](https://example.org) after\n"),
            format!(
                "<p><a href=\"https://example.org\"><img class=\"lesson-picture\" \
                 src=\"{PICTURES}1%20Day/big.png\" alt=\"a b c\"></a> after</p>\n"
            )
        );
    }

    #[test]
    fn a_link_in_a_pictures_words_joins_its_words() {
        assert_eq!(
            picture_html("![see [this](Other.md)](big.png) after\n"),
            format!(
                "<p><img class=\"lesson-picture\" src=\"{PICTURES}1%20Day/big.png\" \
                 alt=\"see this\"> after</p>\n"
            )
        );
    }

    #[test]
    fn a_missing_picture_in_a_link_keeps_its_words_in_the_closed_link() {
        let (pathway, notes) =
            with_pictures("[![The bell](nowhere.png)](https://example.org) after\n");
        assert_eq!(
            pathway.tabs[0].lessons[0].html,
            "<p><a href=\"https://example.org\">The bell</a> after</p>\n"
        );
        let said: Vec<&str> = notes.iter().map(|note| note.what.as_str()).collect();
        assert_eq!(said, ["the picture nowhere.png isn't in the pathway"]);
    }

    #[test]
    fn only_png_jpeg_and_svg_are_pictures() {
        assert_eq!(picture_type("a.png"), Some("image/png"));
        assert_eq!(picture_type("a.PNG"), Some("image/png"));
        assert_eq!(picture_type("a.jpg"), Some("image/jpeg"));
        assert_eq!(picture_type("a.jpeg"), Some("image/jpeg"));
        assert_eq!(picture_type("a.svg"), Some("image/svg+xml"));
        assert_eq!(picture_type("a.gif"), None);
        assert_eq!(picture_type("png"), None);
    }

    #[test]
    fn addresses_are_written_safely_and_read_back() {
        assert_eq!(
            encoded("1 Day/a&b \"c\".png"),
            "1%20Day/a%26b%20%22c%22.png"
        );
        assert_eq!(encoded("é"), "%C3%A9");
        assert_eq!(decoded("Board%20photo.png"), "Board photo.png");
        assert_eq!(decoded("%C3%A9"), "é");
        assert_eq!(decoded("100%"), "100%");
        assert_eq!(decoded("%zz"), "%zz");
    }

    /// The example pathway in `pathways/example`, read as the SD card's reader reads a folder.
    fn example() -> PathwayFiles {
        let top = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../pathways/example");
        let mut files = PathwayFiles {
            id: "example".into(),
            notes: Vec::new(),
            pictures: Vec::new(),
            projects: Vec::new(),
        };
        let mut folders = vec![top.clone()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                // Names in a vault use `/`, whatever the system uses.
                let parts = path.strip_prefix(&top).unwrap().components();
                let parts: Vec<_> = parts
                    .map(|part| part.as_os_str().to_string_lossy())
                    .collect();
                let name = parts.join("/");
                if path.is_dir() {
                    folders.push(path);
                } else if name.ends_with(".md") {
                    files
                        .notes
                        .push((name, std::fs::read_to_string(path).unwrap()));
                } else {
                    assert!(picture_type(&name).is_some(), "{name} isn't read");
                    files.pictures.push((name, std::fs::read(path).unwrap()));
                }
            }
        }
        files
    }

    #[test]
    fn the_example_pathway_reads_with_no_problems_and_every_sample_runs() {
        let files = example();
        let sockets = MemoryBoard::new().sockets();
        let modules = Modules::read(&[], &sockets);
        let read = read_pathway(&files, &modules, &sockets);
        let (pathway, notes) = read.unwrap();
        assert_eq!(notes, []);
        assert_eq!(pathway.title, "Club week");
        assert_eq!(pathway.license.as_deref(), Some("CC BY-SA 4.0"));
        let titles = |tab: &Tab| -> Vec<String> {
            tab.lessons
                .iter()
                .map(|lesson| lesson.title.clone())
                .collect()
        };
        let tabs: Vec<(&str, Vec<String>)> = pathway
            .tabs
            .iter()
            .map(|tab| (tab.title.as_str(), titles(tab)))
            .collect();
        let named =
            |names: &[&str]| -> Vec<String> { names.iter().map(|&name| name.into()).collect() };
        assert_eq!(
            tabs,
            [
                (
                    "Sound and buttons",
                    named(&["Say hello", "Play a note", "Doorbell project"])
                ),
                ("Loops", named(&["Repeat", "Forever", "Alarm project"])),
                (
                    "Variables",
                    named(&["Make a variable", "Count up", "Counter project"])
                ),
            ]
        );
        assert!(pathway.tabs.iter().all(|tab| !tab.intro.is_empty()));
        let all: Vec<String> = files
            .notes
            .iter()
            .flat_map(|(_, text)| samples_in(text))
            .collect();
        assert_eq!(all.len(), 9);
        let (samples, catalog) = (samples(), modules.catalog(&sockets));
        for text in &all {
            let project = samples.read(text);
            let project = project.unwrap_or_else(|why| panic!("{why}\n{text}"));
            let read = Program::read(&project.to_string(), &catalog);
            assert!(read.is_ok(), "{read:?}\n{text}\n{project:#}");
        }
    }

    /// The text of each sample in some Markdown.
    fn samples_in(markdown: &str) -> Vec<String> {
        let mut found = Vec::new();
        let mut sample: Option<String> = None;
        for line in markdown.lines() {
            match (&mut sample, line.trim()) {
                (None, "```zonk") => sample = Some(String::new()),
                (Some(_), "```") => found.extend(sample.take()),
                (Some(text), _) => {
                    text.push_str(line);
                    text.push('\n');
                }
                (None, _) => {}
            }
        }
        found
    }
}
