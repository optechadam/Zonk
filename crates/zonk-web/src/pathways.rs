//! The teachers' pathways as the pages get them, read once when the server starts. Reading a
//! pathway is `zonk-pathways`'s work; this keeps what each request answers.

use std::collections::BTreeMap;

use axum::body::Bytes;
use serde_json::{Value as Json, json};
use zonk_modules::Modules;
use zonk_pathways::{
    PathwayError, PathwayFiles, Tab, picture_type, read_with_samples, samples_of, sort_pathways,
    starter_blocks,
};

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
    ) -> (Self, Vec<PathwayError>) {
        sort_pathways(&mut all);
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
            let (pathway, notes) = match read_with_samples(&files, &samples) {
                Ok(read) => read,
                Err(fault) => {
                    problems.push(PathwayError::Unreadable {
                        pathway: files.id.clone(),
                        fault,
                    });
                    continue;
                }
            };
            if let Some(other) = slugs.get(&pathway.slug) {
                problems.push(PathwayError::SameName {
                    pathway: pathway.id,
                    other: other.clone(),
                });
                continue;
            }
            slugs.insert(pathway.slug.clone(), pathway.id.clone());
            problems.extend(notes.into_iter().map(|note| PathwayError::Note {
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

#[cfg(test)]
mod tests {
    use zonk_blocks::editor_blocks;
    use zonk_board::{Board, MemoryBoard};
    use zonk_pathways::testing::with_starters;

    use super::*;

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
}
