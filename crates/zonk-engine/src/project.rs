//! Reads the JSON that Blockly saves into a flat list of blocks.

use std::{any::Any, collections::BTreeMap, thread};

use serde::{Deserialize, de::Error as _};
use serde_json::{Deserializer, Map, Value as Json};
use zonk_errors::{MOST_PROJECT_BYTES, ProjectError, ZonkError};

use crate::{BlockError, value::Type};

const MOST_LEVELS: usize = 2_000;
const MOST_BLOCKS: usize = 1_000;
const LONGEST_STACK: usize = 500;
/// Each block sits inside the one above it, so reading a long stack needs a lot of memory.
const READER_STACK_BYTES: usize = 64 * 1_024 * 1_024;

/// A project's blocks. Blocks that are switched off are already gone.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Project {
    /// Every block. Other fields name a block by its place in this list.
    pub blocks: Vec<Block>,
    /// The first block of each separate stack.
    pub tops: Vec<usize>,
    /// The variables the project has.
    pub variables: Vec<Variable>,
    /// The tunes the project has.
    pub tunes: Vec<Tune>,
    /// The functions the project has.
    pub functions: Vec<Function>,
}

/// One block.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    /// Blockly's ID, for showing where something happened.
    pub id: String,
    /// The type of block.
    pub kind: String,
    /// What was picked or typed on the block itself.
    pub fields: BTreeMap<String, Field>,
    /// The first block in each of its slots.
    pub inputs: BTreeMap<String, usize>,
    /// The block below.
    pub next: Option<usize>,
}

/// Something picked or typed on a block.
#[derive(Debug, Clone, PartialEq)]
pub enum Field {
    /// A number.
    Number(f64),
    /// Text, or a choice from a list.
    Text(String),
    /// A tick box.
    Truth(bool),
    /// A variable, by its ID.
    Variable(String),
    /// Left empty.
    Empty,
}

/// A variable's name, its type, and the ID that stays the same when it is renamed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variable {
    /// The ID that blocks use.
    pub id: String,
    /// The name the kid chose.
    pub name: String,
    /// What it holds. Variables saved before types are numbers.
    pub kind: Type,
}

/// A function: its name, its inputs, and what it gives back.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Function {
    /// The ID that blocks use.
    pub id: String,
    /// The name the kid chose.
    pub name: String,
    /// Its inputs, in the order they go in.
    #[serde(default)]
    pub inputs: Vec<Input>,
    /// The type it gives back, or `None` for nothing.
    #[serde(default, deserialize_with = "gives")]
    pub gives: Option<Type>,
}

/// One of a function's inputs.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Input {
    /// The ID that blocks use.
    pub id: String,
    /// The name the kid chose.
    pub name: String,
    /// Its type.
    #[serde(rename = "type", deserialize_with = "value_type")]
    pub kind: Type,
}

fn value_type<'de, D: serde::Deserializer<'de>>(saved: D) -> Result<Type, D::Error> {
    let name = String::deserialize(saved)?;
    Type::checked(&name).ok_or_else(|| D::Error::custom(format!("input type {name:?}")))
}

fn gives<'de, D: serde::Deserializer<'de>>(saved: D) -> Result<Option<Type>, D::Error> {
    Option::<String>::deserialize(saved)?
        .map(|name| {
            Type::checked(&name).ok_or_else(|| D::Error::custom(format!("function type {name:?}")))
        })
        .transpose()
}

/// What Blockly keeps in its list of variables. Broadcast messages are kept there too.
#[derive(Deserialize)]
struct SavedVariable {
    id: String,
    name: String,
    #[serde(rename = "type", default, deserialize_with = "variable_type")]
    holds: Holds,
}

#[derive(Default)]
enum Holds {
    /// Variables saved before types are numbers.
    #[default]
    Number,
    Value(Type),
    Message,
}

/// The type Blockly saves for a broadcast message.
const MESSAGE: &str = "message";

fn variable_type<'de, D: serde::Deserializer<'de>>(saved: D) -> Result<Holds, D::Error> {
    let name = String::deserialize(saved)?;
    if name == MESSAGE {
        return Ok(Holds::Message);
    }
    Type::of_variable(&name)
        .map(Holds::Value)
        .ok_or_else(|| D::Error::custom(format!("variable type {name:?}")))
}

impl SavedVariable {
    /// The variable, or nothing for a message.
    fn variable(self) -> Option<Variable> {
        let kind = match self.holds {
            Holds::Number => Type::Number,
            Holds::Value(kind) => kind,
            Holds::Message => return None,
        };
        Some(Variable {
            id: self.id,
            name: self.name,
            kind,
        })
    }
}

/// A tune, written as notes such as `E4:1 R:0.5`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Tune {
    /// The ID that blocks use.
    pub id: String,
    /// The name the kid chose.
    pub name: String,
    /// The notes, with their beats.
    pub notes: String,
}

impl Project {
    /// Reads the JSON that Blockly saved. `ProjectUnreadable` if it is damaged, or `ProjectTooBig`
    /// or `StackTooLong` if it is over a limit.
    pub fn read(text: &str) -> Result<Self, ZonkError> {
        check_size(text)?;
        with_room(|| read_blocks(text))?
    }
}

/// Does some work on a thread with enough memory for deeply nested blocks. If the thread can't
/// start, or the work panics, that is Zonk's fault, not the project's: a
/// [`ProjectError::ReaderBroke`], never the error for a damaged file.
pub(crate) fn with_room<T: Send>(work: impl FnOnce() -> T + Send) -> Result<T, ZonkError> {
    thread::scope(|scope| {
        thread::Builder::new()
            .name("project-reader".into())
            .stack_size(READER_STACK_BYTES)
            .spawn_scoped(scope, work)
            .map_err(|error| reader_failed(format!("the reader couldn't start: {error}")))?
            .join()
            .map_err(|panic| reader_failed(format!("the reader crashed: {}", panic_words(&*panic))))
    })
}

fn reader_failed(detail: String) -> ZonkError {
    ProjectError::ReaderBroke { detail }.into()
}

/// What a panic said, if it said it in words.
fn panic_words(panic: &(dyn Any + Send)) -> &str {
    panic
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| panic.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("no words")
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct SavedWorkspace {
    blocks: SavedBlocks,
    variables: Vec<SavedVariable>,
    #[serde(rename = "zonk_tunes")]
    tunes: Vec<Tune>,
    #[serde(rename = "zonk_functions")]
    functions: Vec<Function>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct SavedBlocks {
    blocks: Vec<SavedBlock>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedBlock {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    fields: Map<String, Json>,
    #[serde(default)]
    inputs: BTreeMap<String, SavedSlot>,
    next: Option<Box<SavedSlot>>,
    #[serde(default = "yes")]
    enabled: bool,
    #[serde(default)]
    disabled_reasons: Vec<String>,
}

/// A slot holds a real block, a placeholder called a shadow, or both. The real block wins.
#[derive(Deserialize)]
struct SavedSlot {
    block: Option<Box<SavedBlock>>,
    shadow: Option<Box<SavedBlock>>,
}

const fn yes() -> bool {
    true
}

fn unreadable(detail: &impl ToString) -> ZonkError {
    ProjectError::Unreadable {
        detail: detail.to_string(),
    }
    .into()
}

fn too_big(detail: String) -> ZonkError {
    ProjectError::TooBig { detail }.into()
}

/// Checks length and nesting without nesting anything itself, so no project can exhaust it.
fn check_size(text: &str) -> Result<(), ZonkError> {
    if text.len() > MOST_PROJECT_BYTES {
        return Err(too_big(format!("{} bytes", text.len())));
    }
    let (mut levels, mut in_text, mut escaped) = (0_usize, false, false);
    for byte in text.bytes() {
        match byte {
            _ if escaped => escaped = false,
            b'\\' if in_text => escaped = true,
            b'"' => in_text = !in_text,
            b'{' | b'[' if !in_text => levels = levels.saturating_add(1),
            b'}' | b']' if !in_text => levels = levels.saturating_sub(1),
            _ => {}
        }
        if levels > MOST_LEVELS {
            return Err(too_big(format!("more than {MOST_LEVELS} levels")));
        }
    }
    Ok(())
}

fn read_blocks(text: &str) -> Result<Project, ZonkError> {
    let mut json = Deserializer::from_str(text);
    json.disable_recursion_limit();
    let saved = SavedWorkspace::deserialize(&mut json).map_err(|error| unreadable(&error))?;
    json.end().map_err(|error| unreadable(&error))?;
    let mut project = Project {
        variables: saved
            .variables
            .into_iter()
            .filter_map(SavedVariable::variable)
            .collect(),
        tunes: saved.tunes,
        functions: saved.functions,
        ..Project::default()
    };
    let mut real_blocks = 0;
    for block in saved.blocks.blocks {
        if let Some(top) = add(&mut project.blocks, &mut real_blocks, block, false, 1)? {
            project.tops.push(top);
        }
    }
    Ok(project)
}

/// Adds a block and everything attached to it. Returns its place, or the place of the block below
/// it if this one is switched off.
fn add(
    blocks: &mut Vec<Block>,
    real_blocks: &mut usize,
    saved: SavedBlock,
    shadow: bool,
    place_in_stack: usize,
) -> Result<Option<usize>, ZonkError> {
    if place_in_stack > LONGEST_STACK {
        return Err(BlockError::StackTooLong {
            most: LONGEST_STACK,
        }
        .into());
    }
    *real_blocks = real_blocks.saturating_add(usize::from(!shadow));
    if *real_blocks > MOST_BLOCKS {
        return Err(too_big(format!("more than {MOST_BLOCKS} blocks")));
    }
    let below = match saved.next.and_then(|slot| slot.block) {
        Some(block) => {
            let place = place_in_stack.saturating_add(1);
            add(blocks, real_blocks, *block, false, place)?
        }
        None => None,
    };
    if !saved.enabled || !saved.disabled_reasons.is_empty() {
        return Ok(below);
    }
    let mut inputs = BTreeMap::new();
    for (name, slot) in saved.inputs {
        let filled = match (slot.block, slot.shadow) {
            (Some(block), _) => add(blocks, real_blocks, *block, false, 1)?,
            (None, Some(shadow)) => add(blocks, real_blocks, *shadow, true, 1)?,
            (None, None) => None,
        };
        if let Some(block) = filled {
            inputs.insert(name, block);
        }
    }
    let fields = saved
        .fields
        .into_iter()
        .map(|(name, value)| Ok((name, field(value)?)))
        .collect::<Result<_, ZonkError>>()?;
    blocks.push(Block {
        id: saved.id,
        kind: saved.kind,
        fields,
        inputs,
        next: below,
    });
    Ok(blocks.len().checked_sub(1))
}

fn field(value: Json) -> Result<Field, ZonkError> {
    match value {
        Json::Null => Ok(Field::Empty),
        Json::Bool(truth) => Ok(Field::Truth(truth)),
        Json::String(text) => Ok(Field::Text(text)),
        Json::Number(number) => number
            .as_f64()
            .map(Field::Number)
            .ok_or_else(|| unreadable(&"a number doesn't fit")),
        Json::Object(parts) => match parts.get("id") {
            Some(Json::String(id)) => Ok(Field::Variable(id.clone())),
            _ => Err(unreadable(&"a field has no variable ID")),
        },
        Json::Array(_) => Err(unreadable(&"a field is a list")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_stacks(stacks: &str) -> Result<Project, ZonkError> {
        Project::read(&format!(
            r#"{{"blocks":{{"languageVersion":0,"blocks":[{stacks}]}}}}"#
        ))
    }

    /// `count` blocks in one stack.
    fn stack(count: usize) -> String {
        let open = r#"{"type":"wait","id":"w","next":{"block":"#.repeat(count - 1);
        format!(
            r#"{open}{{"type":"wait","id":"w"}}{}"#,
            "}}".repeat(count - 1)
        )
    }

    fn unreadable_detail(text: &str) -> String {
        let error = Project::read(text).unwrap_err();
        match error.downcast_ref() {
            Some(ProjectError::Unreadable { detail }) => detail.clone(),
            _ => panic!("{error:?}"),
        }
    }

    #[test]
    fn a_stack_keeps_its_order_slots_and_fields() {
        let project = Project::read(
            r#"{"blocks":{"languageVersion":0,"blocks":[
                {"type":"started","id":"a","x":10,"y":20,"next":{"block":
                    {"type":"set","id":"b","fields":{"VAR":{"id":"v1"},"NOTE":"C4","ON":true,"N":null},
                     "inputs":{"VALUE":{"shadow":{"type":"number","id":"s","fields":{"NUM":1}},
                                        "block":{"type":"number","id":"c","fields":{"NUM":2.5}}}}}}}]},
                "variables":[{"name":"score","id":"v1"}]}"#,
        )
        .unwrap();
        assert_eq!(project.tops.len(), 1);
        let top = &project.blocks[project.tops[0]];
        assert_eq!((top.id.as_str(), top.kind.as_str()), ("a", "started"));
        let set = &project.blocks[top.next.unwrap()];
        assert_eq!(set.id, "b");
        assert_eq!(set.next, None);
        assert_eq!(set.fields["VAR"], Field::Variable("v1".into()));
        assert_eq!(set.fields["NOTE"], Field::Text("C4".into()));
        assert_eq!(set.fields["ON"], Field::Truth(true));
        assert_eq!(set.fields["N"], Field::Empty);
        let value = &project.blocks[set.inputs["VALUE"]];
        assert_eq!(value.fields["NUM"], Field::Number(2.5));
        assert_eq!(project.variables[0].name, "score");
        assert_eq!(project.blocks.len(), 3, "the covered shadow is left out");
    }

    #[test]
    fn functions_keep_their_inputs_and_what_they_give_back() {
        let project = Project::read(
            r#"{"zonk_functions":[
                {"id":"f1","name":"average","inputs":[{"id":"a","name":"first","type":"Number"},
                    {"id":"b","name":"second","type":"String"}],"gives":"Boolean"},
                {"id":"f2","name":"blink","gives":null},
                {"id":"f3","name":"beep"}]}"#,
        )
        .unwrap();
        assert_eq!(
            project.functions[0],
            Function {
                id: "f1".into(),
                name: "average".into(),
                inputs: vec![
                    Input {
                        id: "a".into(),
                        name: "first".into(),
                        kind: Type::Number
                    },
                    Input {
                        id: "b".into(),
                        name: "second".into(),
                        kind: Type::String
                    },
                ],
                gives: Some(Type::Boolean),
            }
        );
        for nothing in &project.functions[1..] {
            assert_eq!((nothing.inputs.len(), nothing.gives), (0, None));
        }
        let detail = unreadable_detail(
            r#"{"zonk_functions":[{"id":"f","name":"x","inputs":[{"id":"a","name":"a","type":"List"}]}]}"#,
        );
        assert!(detail.contains("input type \"List\""), "{detail}");
        let detail = unreadable_detail(
            r#"{"zonk_functions":[{"id":"f","name":"x","inputs":[{"id":"a","name":"a","type":""}]}]}"#,
        );
        assert!(detail.contains("input type \"\""), "{detail}");
        let detail =
            unreadable_detail(r#"{"zonk_functions":[{"id":"f","name":"x","gives":"message"}]}"#);
        assert!(detail.contains("function type \"message\""), "{detail}");
    }

    #[test]
    fn a_variable_an_input_and_an_answer_can_each_be_a_list() {
        use crate::Item;

        let project = Project::read(
            r#"{"variables":[{"name":"scores","id":"v","type":"ListOfNumber"},
                    {"name":"names","id":"w","type":"ListOfString"},
                    {"name":"flags","id":"x","type":"ListOfBoolean"}],
                "zonk_functions":[{"id":"f","name":"longest","inputs":[
                    {"id":"a","name":"words","type":"ListOfString"}],"gives":"ListOfBoolean"}]}"#,
        )
        .unwrap();
        let kinds: Vec<Type> = project.variables.iter().map(|saved| saved.kind).collect();
        assert_eq!(kinds, Item::ALL.map(Type::List));
        let function = &project.functions[0];
        assert_eq!(function.inputs[0].kind, Type::List(Item::String));
        assert_eq!(function.gives, Some(Type::List(Item::Boolean)));
        for odd in ["ListOfList", "ListOfListOfNumber", "List"] {
            let detail = unreadable_detail(&format!(
                r#"{{"variables":[{{"name":"scores","id":"v","type":"{odd}"}}]}}"#
            ));
            assert!(
                detail.contains(&format!("variable type \"{odd}\"")),
                "{detail}"
            );
        }
    }

    #[test]
    fn messages_kept_with_the_variables_are_not_variables() {
        // Blockly keeps broadcast messages in the same list, with the type "message".
        let project = Project::read(
            r#"{"variables":[{"name":"go","id":"m","type":"message"},
                {"name":"score","id":"v","type":"Number"}]}"#,
        )
        .unwrap();
        assert_eq!(
            project.variables,
            [Variable {
                id: "v".into(),
                name: "score".into(),
                kind: Type::Number
            }]
        );
    }

    #[test]
    fn each_variable_has_a_type_and_old_ones_are_numbers() {
        let project = Project::read(
            r#"{"variables":[{"name":"old","id":"a"},{"name":"blank","id":"b","type":""},
                {"name":"num","id":"c","type":"Number"},{"name":"str","id":"d","type":"String"},
                {"name":"bool","id":"e","type":"Boolean"}]}"#,
        )
        .unwrap();
        let kinds: Vec<_> = project
            .variables
            .iter()
            .map(|variable| variable.kind)
            .collect();
        assert_eq!(
            kinds,
            [
                Type::Number,
                Type::Number,
                Type::Number,
                Type::String,
                Type::Boolean
            ]
        );
        let detail = unreadable_detail(r#"{"variables":[{"name":"x","id":"a","type":"List"}]}"#);
        assert!(detail.contains("variable type \"List\""), "{detail}");
        let detail = unreadable_detail(r#"{"variables":[{"name":"x","id":"a","type":"Message"}]}"#);
        assert!(detail.contains("variable type \"Message\""), "{detail}");
        let detail = unreadable_detail(r#"{"variables":[{"name":"x","id":"a","type":7}]}"#);
        assert!(detail.contains("integer"), "{detail}");
    }

    #[test]
    fn a_shadow_fills_an_empty_slot() {
        let project = read_stacks(
            r#"{"type":"wait","id":"a","inputs":{"SECONDS":{"shadow":{"type":"number","id":"s"}}}}"#,
        )
        .unwrap();
        let wait = &project.blocks[project.tops[0]];
        assert_eq!(project.blocks[wait.inputs["SECONDS"]].id, "s");
    }

    #[test]
    fn an_empty_workspace_is_an_empty_project() {
        assert_eq!(Project::read("{}"), Ok(Project::default()));
        assert_eq!(read_stacks(""), Ok(Project::default()));
    }

    #[test]
    fn a_switched_off_block_is_skipped_but_not_the_ones_below() {
        for off in [
            r#""enabled":false"#,
            r#""disabledReasons":["MANUALLY_DISABLED"]"#,
        ] {
            let project = read_stacks(&format!(
                r#"{{"type":"started","id":"a","next":{{"block":{{"type":"wait","id":"b",{off},
                    "next":{{"block":{{"type":"stop","id":"c"}}}}}}}}}}"#
            ))
            .unwrap();
            let top = &project.blocks[project.tops[0]];
            assert_eq!(project.blocks[top.next.unwrap()].id, "c");
            assert_eq!(project.blocks.len(), 2);
        }
    }

    #[test]
    fn damaged_projects_are_unreadable() {
        for text in [
            "",
            "{",
            "[]x",
            r#"{"blocks":{"blocks":[{"type":"wait"}]}}"#,
            r#"{"blocks":{"blocks":[{"id":"a"}]}}"#,
            r#"{} {}"#,
        ] {
            assert!(!unreadable_detail(text).is_empty(), "{text}");
        }
        for value in ["[1]", "{}", r#"{"id":5}"#] {
            let block = format!(r#"{{"type":"t","id":"a","fields":{{"F":{value}}}}}"#);
            let text = format!(r#"{{"blocks":{{"blocks":[{block}]}}}}"#);
            assert!(unreadable_detail(&text).starts_with("a field"), "{value}");
        }
    }

    /// The detail of a crash in the reader, after checking its words are about reading, not
    /// about a block or ZONK!.
    fn reader_detail(result: Result<u8, ZonkError>) -> String {
        let error = result.unwrap_err();
        assert_eq!(error.code(), "project_reader_broke", "{error:?}");
        let words = error.message();
        assert!(words.contains("reading this project"), "{words}");
        assert!(!words.contains("block"), "{words}");
        assert!(!words.contains("ZONK!"), "{words}");
        match error.downcast_ref() {
            Some(ProjectError::ReaderBroke { detail }) => detail.clone(),
            _ => panic!("{error:?}"),
        }
    }

    #[test]
    fn a_reader_that_crashes_is_its_own_error_with_its_words_in_the_log() {
        let detail = reader_detail(with_room(|| -> u8 { panic!("a slot was empty") }));
        assert!(detail.contains("a slot was empty"), "{detail}");
        let detail = reader_detail(with_room(|| -> u8 { panic!("block {} broke", 7) }));
        assert!(detail.contains("block 7 broke"), "{detail}");
    }

    #[test]
    fn a_reader_that_crashes_without_words_is_still_its_own_error() {
        let detail = reader_detail(with_room(|| -> u8 { std::panic::panic_any(5_u8) }));
        assert_eq!(detail, "the reader crashed: no words");
    }

    #[test]
    fn work_that_finishes_comes_back() {
        assert_eq!(with_room(|| 5_u8), Ok(5));
    }

    #[test]
    fn the_longest_stack_is_read_and_one_more_is_refused() {
        let project = read_stacks(&stack(LONGEST_STACK)).unwrap();
        assert_eq!(project.blocks.len(), LONGEST_STACK);
        assert_eq!(
            read_stacks(&stack(LONGEST_STACK + 1)),
            Err(BlockError::StackTooLong { most: 500 }.into())
        );
    }

    #[test]
    fn the_most_blocks_are_read_and_one_more_is_refused() {
        let full = vec![stack(100); 10].join(",");
        assert_eq!(read_stacks(&full).unwrap().blocks.len(), MOST_BLOCKS);
        let over = format!("{full},{}", stack(1));
        assert!(matches!(
            read_stacks(&over)
                .as_ref()
                .map_err(ZonkError::downcast_ref::<ProjectError>),
            Err(Some(ProjectError::TooBig { .. }))
        ));
    }

    #[test]
    fn the_deepest_nesting_is_read_and_one_more_is_refused() {
        // The workspace, its "blocks" and the list are 3 levels. Each loop adds 3, the last one 1.
        let nested = |loops: usize| {
            let open = r#"{"type":"forever","id":"f","inputs":{"DO":{"block":"#.repeat(loops);
            format!(r#"{open}{{"type":"wait","id":"w"}}{}"#, "}}}".repeat(loops))
        };
        let levels = |loops: usize| 3 + loops * 3 + 1;
        assert!(levels(665) <= MOST_LEVELS && levels(666) > MOST_LEVELS);
        assert_eq!(read_stacks(&nested(665)).unwrap().blocks.len(), 666);
        assert!(matches!(
            read_stacks(&nested(666))
                .as_ref()
                .map_err(ZonkError::downcast_ref::<ProjectError>),
            Err(Some(ProjectError::TooBig { .. }))
        ));
    }

    #[test]
    fn brackets_inside_text_are_not_nesting() {
        let text = r#"\"[{"#.repeat(MOST_LEVELS);
        let block = format!(r#"{{"type":"log","id":"a","fields":{{"TEXT":"{text}"}}}}"#);
        assert_eq!(read_stacks(&block).unwrap().blocks.len(), 1);
    }

    #[test]
    fn a_project_as_big_as_the_limit_is_read_and_one_byte_more_is_refused() {
        let empty = r#"{"blocks":{"blocks":[]}}"#;
        let padded = |bytes: usize| format!("{empty}{}", " ".repeat(bytes - empty.len()));
        let at_the_limit = padded(MOST_PROJECT_BYTES);
        assert_eq!(Project::read(&at_the_limit).map(|_| ()), Ok(()));
        let over = padded(MOST_PROJECT_BYTES + 1);
        assert_eq!(
            Project::read(&over)
                .map(|_| ())
                .map_err(|error| error.code()),
            Err("project_too_big")
        );
    }

    #[test]
    fn a_huge_file_is_refused_before_it_is_read() {
        let text = " ".repeat(MOST_PROJECT_BYTES + 1);
        assert!(matches!(
            Project::read(&text)
                .as_ref()
                .map_err(ZonkError::downcast_ref::<ProjectError>),
            Err(Some(ProjectError::TooBig { .. }))
        ));
    }
}
