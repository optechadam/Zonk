//! Block samples in the user guide. The guide writes each one as text, so it reads well anywhere,
//! and the lessons show it as real blocks. The text is read with the blocks' own words, so a
//! sample that stops matching its blocks is found by a test, not by a kid.
//!
//! Each line is one block. Blocks under an event, or inside a block such as "forever", are
//! indented two spaces more. A block with a second space for blocks, such as "if then else", has
//! its second line ("else") at its own indent. A slot is written in square brackets or round
//! ones, such as `[D16]` or `(presses as a string)`, and a string in quotes. A block in a slot
//! can go without brackets, as long as there is only one way to read it.
//!
//! A function is written with each input and its type in brackets, such as
//! `function average (a: number, b: number) gives number`, with its blocks under it. Its inputs
//! are used by name, and it is called with `call average a [2] b [4]`.
//!
//! A list is written with its items after its words, such as `list of numbers [3] [1] [4]`, or
//! `empty list of strings` for one with none. A function's input or answer can be a list, such
//! as `(readings: list of numbers)`.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;

use serde_json::{Map, Value as Json, json};
use zonk_engine::{StepBlock, ValueBlock};

/// How much further in a line goes for the blocks inside the one above it.
const INDENT: usize = 2;

/// Why a sample can't be shown as blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Unreadable {
    /// The line of the sample, counted from 1.
    pub(crate) line: usize,
    pub(crate) problem: Problem,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Problem {
    /// A bracket or a quote isn't closed, or is closed without being opened.
    Unclosed,
    /// The line isn't indented by a whole step, or more than one step past the line above.
    Indent,
    /// No block has these words.
    NoBlock,
    /// The text could be read as blocks in more than one way.
    TwoWays,
    /// A variable is used as more than one type.
    TwoTypes,
}

impl fmt::Display for Unreadable {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "line {}: {}", self.line, self.problem)
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(match self {
            Self::Unclosed => "a bracket or a quote isn't closed",
            Self::Indent => "it is indented wrongly",
            Self::NoBlock => "no block has these words",
            Self::TwoWays => "it can be read as blocks in more than one way",
            Self::TwoTypes => "a variable is used as more than one type",
        })
    }
}

/// The type of a value, as blocks name it in their checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Type {
    Number,
    String,
    Boolean,
    ListOfNumber,
    ListOfString,
    ListOfBoolean,
}

impl Type {
    /// The types that aren't lists, each with the type of a list of it.
    const ITEMS: [(Self, Self); 3] = [
        (Self::Number, Self::ListOfNumber),
        (Self::String, Self::ListOfString),
        (Self::Boolean, Self::ListOfBoolean),
    ];

    fn named(name: &str) -> Option<Self> {
        let all = Self::ITEMS
            .into_iter()
            .flat_map(|(item, list)| [item, list]);
        all.into_iter().find(|kind| kind.name() == name)
    }

    /// The type a function's line names, as its block shows it.
    fn word(word: &str) -> Option<Self> {
        let all = Self::ITEMS
            .into_iter()
            .flat_map(|(item, list)| [item, list]);
        all.into_iter().find(|kind| kind.words() == word)
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Number => "Number",
            Self::String => "String",
            Self::Boolean => "Boolean",
            Self::ListOfNumber => "ListOfNumber",
            Self::ListOfString => "ListOfString",
            Self::ListOfBoolean => "ListOfBoolean",
        }
    }

    /// The type as people read it.
    const fn words(self) -> &'static str {
        match self {
            Self::Number => "number",
            Self::String => "string",
            Self::Boolean => "boolean",
            Self::ListOfNumber => "list of numbers",
            Self::ListOfString => "list of strings",
            Self::ListOfBoolean => "list of booleans",
        }
    }

    /// The type of a list of these, or nothing for a list: lists don't hold lists.
    fn list(self) -> Option<Self> {
        let found = Self::ITEMS.into_iter().find(|(item, _)| *item == self);
        found.map(|(_, list)| list)
    }

    /// The type of this list's items, or nothing for a type that isn't a list.
    fn item(self) -> Option<Self> {
        let found = Self::ITEMS.into_iter().find(|(_, list)| *list == self);
        found.map(|(item, _)| item)
    }
}

/// A value of type `gives` fits a slot that wants `wanted`. `None` is any type.
fn fits(wanted: Option<Type>, gives: Option<Type>) -> bool {
    wanted.is_none() || gives.is_none() || wanted == gives
}

/// One piece of a line of text.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Token {
    Word(String),
    /// What is between a pair of brackets, without them.
    Group(String),
    /// What is between a pair of quotes, without them.
    Quote(String),
}

impl Token {
    /// The words a slot for a choice or a name gets: a word, or one in brackets.
    fn text(&self) -> Option<&str> {
        match self {
            Self::Word(text) | Self::Group(text) => Some(text),
            Self::Quote(_) => None,
        }
    }
}

/// Cuts a line into words, groups in brackets and strings in quotes.
fn tokens(line: &str) -> Option<Vec<Token>> {
    let mut found = Vec::new();
    let mut rest = line.trim_start();
    while let Some(first) = rest.chars().next() {
        let (token, after) = match first {
            '[' | '(' => {
                let end = closing(rest)?;
                let inside = rest.get(1..end)?.trim().to_owned();
                (Token::Group(inside), rest.get(end + 1..)?)
            }
            '"' => {
                let end = rest.get(1..)?.find('"')? + 1;
                (
                    Token::Quote(rest.get(1..end)?.to_owned()),
                    rest.get(end + 1..)?,
                )
            }
            ']' | ')' => return None,
            _ => {
                let end = rest
                    .find(|letter: char| letter.is_whitespace() || "[]()\"".contains(letter))
                    .unwrap_or(rest.len());
                (Token::Word(rest.get(..end)?.to_owned()), rest.get(end..)?)
            }
        };
        found.push(token);
        rest = after.trim_start();
    }
    Some(found)
}

/// Where the bracket that `text` starts with is closed. Brackets in quotes don't count.
fn closing(text: &str) -> Option<usize> {
    let mut open = Vec::new();
    let mut quoted = false;
    for (at, letter) in text.char_indices() {
        match letter {
            '"' => quoted = !quoted,
            _ if quoted => {}
            '[' => open.push(']'),
            '(' => open.push(')'),
            ']' | ')' => {
                if open.pop()? != letter {
                    return None;
                }
                if open.is_empty() {
                    return Some(at);
                }
            }
            _ => {}
        }
    }
    None
}

/// What fills a slot of a block.
#[derive(Debug, Clone, PartialEq)]
enum Slot {
    /// A block that gives a value of this type, or of any type.
    Value(Option<Type>),
    /// A block that gives a list, whatever its items are.
    AnyList,
    /// One choice from a list, by the words people see or the value that is saved.
    Choice(Vec<(String, String)>),
    Number,
    /// A string in quotes.
    Text,
    /// A variable, of one of these types, or any for none.
    Variable(Vec<Type>),
    Message,
    Tune,
    /// Morse code.
    Code,
}

impl Slot {
    fn from_definition(kind: &str, arg: &Json) -> Option<Self> {
        Some(match kind {
            "input_value" => match arg.get("check") {
                // A slot for a list of any item type lists all three.
                Some(Json::Array(checks)) if all_lists(checks) => Self::AnyList,
                check => Self::Value(check.and_then(Json::as_str).and_then(Type::named)),
            },
            "field_dropdown" | "field_zonk_socket" => {
                let options = arg.get("options")?.as_array()?.iter().map(|option| {
                    let words = option.get(0)?.as_str()?;
                    Some((words.to_owned(), option.get(1)?.as_str()?.to_owned()))
                });
                Self::Choice(options.collect::<Option<_>>()?)
            }
            "field_number" => Self::Number,
            "field_input" => Self::Text,
            "field_zonk_variable" => {
                let types = arg.get("variableTypes").and_then(Json::as_array);
                let types = types.into_iter().flatten().filter_map(Json::as_str);
                Self::Variable(types.filter_map(Type::named).collect())
            }
            "field_zonk_message" => Self::Message,
            "field_zonk_tune" => Self::Tune,
            "field_zonk_morse" => Self::Code,
            _ => return None,
        })
    }
}

impl Slot {
    /// Whether a block that gives this type goes in the slot, if it is one for a block. A block
    /// whose type isn't known yet goes anywhere.
    fn takes(&self, gives: Option<Type>) -> bool {
        match self {
            Self::Value(wanted) => fits(*wanted, gives),
            Self::AnyList => gives.is_none_or(|kind| kind.item().is_some()),
            _ => false,
        }
    }
}

/// Whether a slot's checks are the list types, and nothing else.
fn all_lists(checks: &[Json]) -> bool {
    let is_list = |check: &Json| {
        let kind = check.as_str().and_then(Type::named);
        kind.is_some_and(|kind| kind.item().is_some())
    };
    !checks.is_empty() && checks.iter().all(is_list)
}

/// A word of a block, or a slot in it.
#[derive(Debug, Clone, PartialEq)]
enum Part {
    Word(String),
    Slot { name: String, slot: Slot },
}

/// One line of a block, and the space for blocks under it, if it has one.
#[derive(Debug, Clone, PartialEq)]
struct Row {
    parts: Vec<Part>,
    inside: Option<String>,
}

/// How a block fits with others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// Starts a stack.
    Event,
    /// Goes in a stack.
    Step,
    /// Gives a value of this type, or of any type.
    Gives(Option<Type>),
}

/// A block, as the text writes it.
#[derive(Debug, Clone, PartialEq)]
struct Template {
    kind: String,
    shape: Shape,
    rows: Vec<Row>,
    /// Its variable has the type of the value it gives or is set to.
    typed_variable: bool,
    /// How the types of its list and of its other slots go together.
    lists: Option<Lists>,
    /// What a block that grows saves about its shape.
    extra: Option<Json>,
    /// What it always has in a field that the text doesn't write.
    fields: Vec<(&'static str, Json)>,
}

/// A block with a list, and something that has the type of the list's items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lists {
    /// Its slot `ITEM` takes an item of its list, and "item of" gives one.
    Items,
    /// Its variable is set to each item of its list in turn.
    For,
    /// It joins two lists of one type, and gives that type.
    Join,
    /// It gives a new list of the type of the list in it.
    Same,
}

/// The slot of a block's list, and of one item of it.
const LIST_SLOT: &str = "LIST";
const ITEM_SLOT: &str = "ITEM";
/// The slot of a "for" loop that takes its variable's block, and the type of that block.
const LOOP_VARIABLE_SLOT: &str = "VAR";
const VARIABLE_BLOCK: &str = "variables_get";
/// The blocks that give an item of their list.
const ITEM_OF: [&str; 3] = ["zonk_list_item", "zonk_list_last", "zonk_list_random"];
/// The slots of the two lists a block joins.
const JOINED: [&str; 2] = ["A", "B"];

impl Template {
    /// Reads a block's definition. A block with a slot that can't be written as text has none.
    fn from_definition(definition: &Json) -> Option<Self> {
        let kind = definition.get("type")?.as_str()?.to_owned();
        let args = definition.get("args0").and_then(Json::as_array);
        let args = args.map(Vec::as_slice).unwrap_or_default();
        let mut rows = Vec::new();
        let mut parts = Vec::new();
        for word in definition.get("message0")?.as_str()?.split_whitespace() {
            // A slot can have a sign right after it, such as the "?" of "contains %2?".
            let place = word.strip_prefix('%').and_then(|rest| {
                let digits = rest.find(|letter: char| !letter.is_ascii_digit());
                let (place, sign) = rest.split_at(digits.unwrap_or(rest.len()));
                Some((place.parse::<usize>().ok()?, sign))
            });
            let Some((place, sign)) = place else {
                // A real percent sign is written twice.
                parts.push(Part::Word(word.replace("%%", "%")));
                continue;
            };
            let arg = args.get(place.checked_sub(1)?)?;
            let name = arg
                .get("name")
                .and_then(Json::as_str)
                .unwrap_or_default()
                .to_owned();
            match arg.get("type")?.as_str()? {
                "input_end_row" => {}
                "input_statement" => rows.push(Row {
                    parts: std::mem::take(&mut parts),
                    inside: Some(name),
                }),
                other => parts.push(Part::Slot {
                    slot: Slot::from_definition(other, arg)?,
                    name,
                }),
            }
            if !sign.is_empty() {
                parts.push(Part::Word(sign.to_owned()));
            }
        }
        if !parts.is_empty() || rows.is_empty() {
            rows.push(Row {
                parts,
                inside: None,
            });
        }
        let shape = if let Some(output) = definition.get("output") {
            Shape::Gives(output.as_str().and_then(Type::named))
        } else if definition.get("previousStatement").is_none() {
            Shape::Event
        } else {
            Shape::Step
        };
        let extensions = definition.get("extensions").and_then(Json::as_array);
        let extended = |extension: &str| {
            extensions.is_some_and(|all| all.iter().any(|name| name == extension))
        };
        let lists = if extended("zonk_list_items") {
            Some(Lists::Items)
        } else if extended("zonk_for") {
            Some(Lists::For)
        } else if extended("zonk_list_join") {
            Some(Lists::Join)
        } else if extended("zonk_list_same") || extended("zonk_list_sort") {
            Some(Lists::Same)
        } else {
            None
        };
        Some(Self {
            kind,
            shape,
            rows,
            typed_variable: extended("zonk_typed_variable"),
            lists,
            extra: None,
            fields: Vec::new(),
        })
    }

    /// The only line of a block that gives a value.
    fn value_row(&self) -> Option<&Row> {
        match (self.shape, self.rows.as_slice()) {
            (Shape::Gives(_), [row]) => Some(row),
            _ => None,
        }
    }

    /// Blocks that look the same in a slot when they are filled in, and can be typed over.
    fn shadow(&self) -> bool {
        matches!(self.kind.as_str(), "zonk_number" | "zonk_text")
    }
}

/// Something a block names, which the project lists apart from its blocks.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Named {
    Variable(String),
    Message(String),
    Tune(String),
}

/// A block read from text, and what it names, with what's inside it.
#[derive(Debug, Clone, PartialEq)]
struct Built {
    block: Json,
    names: BTreeSet<Named>,
}

/// A block that gives a value.
#[derive(Debug, Clone, PartialEq)]
struct Value {
    built: Built,
    gives: Option<Type>,
    shadow: bool,
}

/// What one slot gets.
#[derive(Debug, Clone, PartialEq)]
enum Filled {
    Field(Json, Option<Named>),
    Input(Value),
    /// The blocks in a space for blocks.
    Inside(Option<Built>),
}

/// The slots of a block, by name, in order.
type Fills = Vec<(String, Filled)>;

/// One line of a sample.
#[derive(Debug, Clone, PartialEq)]
struct Line {
    /// Counted from 1.
    number: usize,
    indent: usize,
    tokens: Vec<Token>,
}

/// Reads samples with the blocks of this Pi.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Samples {
    templates: Vec<Template>,
}

impl Samples {
    /// Learns the words of every block in the editor's list. Blocks that need something text
    /// can't say are left out.
    pub(crate) fn new(definitions: &[Json]) -> Self {
        let mut templates: Vec<Template> = definitions
            .iter()
            .filter_map(Template::from_definition)
            .collect();
        templates.extend(switches());
        templates.extend(if_chains());
        templates.extend(list_builders());
        templates.extend(counts());
        Self { templates }
    }

    /// A sample as a project that the editor can show: its blocks, variables, messages and tunes.
    pub(crate) fn read(&self, text: &str) -> Result<Json, Unreadable> {
        let mut lines = lines(text)?;
        let functions = functions(&mut lines)?;
        let mut templates = self.templates.clone();
        if !functions.is_empty() {
            templates.extend(returns());
        }
        templates.extend(functions.iter().flat_map(Function::templates));
        let inputs: BTreeSet<&str> = functions
            .iter()
            .flat_map(|function| function.inputs.iter().map(|(name, _)| name.as_str()))
            .collect();
        // A variable's type comes from the blocks that use it, so they are read to learn it, with
        // each variable that isn't known yet fitting anywhere, then once more with the types.
        // One variable's type can come from another's, as a loop's does from its list's, so the
        // learning goes on until nothing new is found.
        let mut types = BTreeMap::new();
        for _ in 0..MOST_READINGS {
            let learning = Reader::new(&templates, &types, true, &inputs);
            // Nothing is kept from these readings but the types, so whether they work doesn't
            // matter here: the last one says.
            drop(learning.sample(&lines));
            let found = learning.types()?;
            if found == types {
                break;
            }
            types = found;
        }
        let stacks = Reader::new(&templates, &types, false, &inputs).sample(&lines)?;
        let names: BTreeSet<&Named> = stacks.iter().flat_map(|stack| &stack.names).collect();
        let mut blocks: Vec<Json> = stacks.iter().map(|stack| stack.block.clone()).collect();
        let mut count = 0;
        for block in &mut blocks {
            number_blocks(block, &mut count);
        }
        let mut variables = Vec::new();
        let mut tunes = Vec::new();
        for named in names {
            match named {
                Named::Variable(name) => {
                    let kind = types.get(name).copied().unwrap_or(Type::Number);
                    variables.push(
                        json!({ "name": name, "id": variable_id(name), "type": kind.name() }),
                    );
                }
                Named::Message(name) => {
                    variables
                        .push(json!({ "name": name, "id": message_id(name), "type": "message" }));
                }
                Named::Tune(name) => tunes.push(json!({ "id": name, "name": name, "notes": "" })),
            }
        }
        let mut project = json!({
            "blocks": { "languageVersion": 0, "blocks": blocks },
            "variables": variables,
        });
        if !tunes.is_empty() {
            put(&mut project, "zonk_tunes", Json::Array(tunes));
        }
        if !functions.is_empty() {
            let saved = functions.iter().map(Function::saved).collect();
            put(&mut project, "zonk_functions", Json::Array(saved));
        }
        Ok(project)
    }
}

/// The most times a sample is read to learn its variables' types. Each reading but the last
/// learns at least one, and no sample chains more than a few.
const MOST_READINGS: usize = 6;

/// A function a sample makes, from its line.
#[derive(Debug, Clone, PartialEq)]
struct Function {
    name: String,
    inputs: Vec<(String, Type)>,
    gives: Option<Type>,
}

impl Function {
    /// Reads a function's line, such as `function average (a: number, b: number) gives number`.
    fn read(tokens: &[Token]) -> Option<Self> {
        let [
            Token::Word(function),
            Token::Word(name),
            Token::Group(inputs),
            rest @ ..,
        ] = tokens
        else {
            return None;
        };
        if function != "function" || !variable_name(name) {
            return None;
        }
        let inputs = inputs
            .split(',')
            .map(str::trim)
            .filter(|input| !input.is_empty())
            .map(|input| {
                let (name, kind) = input.split_once(':')?;
                let name = name.trim();
                variable_name(name).then_some((name.to_owned(), Type::word(kind.trim())?))
            })
            .collect::<Option<Vec<_>>>()?;
        // What it gives back can be more than one word, such as "list of numbers".
        let gives = match rest {
            [] => None,
            [Token::Word(gives), kind @ ..] if gives == "gives" => {
                let words: Option<Vec<&str>> = kind
                    .iter()
                    .map(|token| match token {
                        Token::Word(word) => Some(word.as_str()),
                        Token::Group(_) | Token::Quote(_) => None,
                    })
                    .collect();
                Some(Type::word(&words?.join(" "))?)
            }
            _ => return None,
        };
        Some(Self {
            name: name.clone(),
            inputs,
            gives,
        })
    }

    fn id(&self) -> String {
        format!("function:{}", self.name)
    }

    fn input_id(&self, input: &str) -> String {
        format!("input:{}:{input}", self.name)
    }

    /// The slot that names this function.
    fn named(&self) -> Part {
        Part::Slot {
            name: "FUNCTION".to_owned(),
            slot: Slot::Choice(vec![(self.name.clone(), self.id())]),
        }
    }

    /// The slot that names one of its inputs.
    fn input(&self, input: &str) -> Part {
        Part::Slot {
            name: "INPUT".to_owned(),
            slot: Slot::Choice(vec![(input.to_owned(), self.input_id(input))]),
        }
    }

    /// The function block, the blocks that call it, and the ones that use its inputs.
    fn templates(&self) -> Vec<Template> {
        let template = |kind: &str, shape, parts| Template {
            kind: kind.to_owned(),
            shape,
            rows: vec![Row {
                parts,
                inside: None,
            }],
            typed_variable: false,
            lists: None,
            extra: None,
            fields: Vec::new(),
        };
        let mut call = vec![Part::Word("call".to_owned()), self.named()];
        for (input, kind) in &self.inputs {
            call.push(Part::Word(input.clone()));
            call.push(Part::Slot {
                name: format!("IN_{}", self.input_id(input)),
                slot: Slot::Value(Some(*kind)),
            });
        }
        let word = |word: &str| Part::Word(word.to_owned());
        let mut templates = vec![
            template(
                "zonk_function",
                Shape::Event,
                vec![word("function"), self.named()],
            ),
            template("zonk_call", Shape::Step, call.clone()),
        ];
        if let Some(gives) = self.gives {
            templates.push(template("zonk_call_value", Shape::Gives(Some(gives)), call));
        }
        for (input, kind) in &self.inputs {
            let value = |name: &str| Part::Slot {
                name: name.to_owned(),
                slot: Slot::Value(Some(*kind)),
            };
            templates.push(template(
                "zonk_input",
                Shape::Gives(Some(*kind)),
                vec![self.input(input)],
            ));
            templates.push(template(
                "zonk_set_input",
                Shape::Step,
                vec![word("set"), self.input(input), word("to"), value("VALUE")],
            ));
            if *kind == Type::Number {
                templates.push(template(
                    "zonk_change_input",
                    Shape::Step,
                    vec![
                        word("change"),
                        self.input(input),
                        word("by"),
                        value("DELTA"),
                    ],
                ));
            }
        }
        templates
    }

    /// The function as the project lists it.
    fn saved(&self) -> Json {
        let inputs: Vec<Json> = self
            .inputs
            .iter()
            .map(|(input, kind)| {
                json!({ "id": self.input_id(input), "name": input, "type": kind.name() })
            })
            .collect();
        json!({
            "id": self.id(),
            "name": self.name,
            "inputs": inputs,
            "gives": self.gives.map(Type::name),
        })
    }
}

/// The functions a sample makes. Each one's line is left with only the words its block starts
/// with, `function` and its name, so it reads like any other block.
fn functions(lines: &mut [Line]) -> Result<Vec<Function>, Unreadable> {
    let mut found = Vec::new();
    for line in lines.iter_mut() {
        if line.indent > 0 || line.tokens.first() != Some(&Token::Word("function".to_owned())) {
            continue;
        }
        let function = Function::read(&line.tokens).ok_or(Unreadable {
            line: line.number,
            problem: Problem::NoBlock,
        })?;
        line.tokens.truncate(2);
        found.push(function);
    }
    Ok(found)
}

/// The blocks that end a function: one that gives back a value, and one that doesn't.
fn returns() -> [Template; 2] {
    let template = |kind: &str, parts| Template {
        kind: kind.to_owned(),
        shape: Shape::Step,
        rows: vec![Row {
            parts,
            inside: None,
        }],
        typed_variable: false,
        lists: None,
        extra: None,
        fields: Vec::new(),
    };
    let word = || Part::Word("return".to_owned());
    [
        template(
            "zonk_return_value",
            vec![
                word(),
                Part::Slot {
                    name: "VALUE".to_owned(),
                    slot: Slot::Value(None),
                },
            ],
        ),
        template("zonk_return", vec![word()]),
    ]
}

/// The most cases a switch in a sample can have.
const MOST_SAMPLE_CASES: usize = 8;

/// The switch, which the page draws: once for each number of cases, with a default or not, and
/// checking a number or a string. Its first line is `switch [value]`, then each case is
/// `case [1]` or `case "go"` with its blocks under it, then `default` with its blocks.
fn switches() -> Vec<Template> {
    let word = |word: &str| Part::Word(word.to_owned());
    let mut templates = Vec::new();
    for (kind, case) in [(Type::Number, Slot::Number), (Type::String, Slot::Text)] {
        for cases in 1..=MOST_SAMPLE_CASES {
            for default in [false, true] {
                let value = Part::Slot {
                    name: "VALUE".to_owned(),
                    slot: Slot::Value(Some(kind)),
                };
                let mut rows = vec![Row {
                    parts: vec![word("switch"), value],
                    inside: None,
                }];
                rows.extend((0..cases).map(|number| Row {
                    parts: vec![
                        word("case"),
                        Part::Slot {
                            name: format!("CASE{number}"),
                            slot: case.clone(),
                        },
                    ],
                    inside: Some(format!("DO{number}")),
                }));
                if default {
                    rows.push(Row {
                        parts: vec![word("default")],
                        inside: Some("DEFAULT".to_owned()),
                    });
                }
                templates.push(Template {
                    kind: StepBlock::Switch.kind().to_owned(),
                    shape: Shape::Step,
                    rows,
                    typed_variable: false,
                    lists: None,
                    extra: Some(json!({ "cases": cases, "default": default, "type": kind.name() })),
                    fields: Vec::new(),
                });
            }
        }
    }
    templates
}

/// The most "else if" parts an "if" in a sample can have.
const MOST_SAMPLE_ELSE_IFS: usize = 8;

/// The "if", which the page draws: once for each number of "else if" parts, with an "else" or
/// not. Its first line is `if [condition] then` with its blocks under it, then each
/// `else if [condition] then` with its blocks, then `else` with its blocks.
fn if_chains() -> Vec<Template> {
    let word = |word: &str| Part::Word(word.to_owned());
    let condition = |name: String| Part::Slot {
        name,
        slot: Slot::Value(Some(Type::Boolean)),
    };
    let mut templates = Vec::new();
    for else_ifs in 0..=MOST_SAMPLE_ELSE_IFS {
        for otherwise in [false, true] {
            let mut rows = vec![Row {
                parts: vec![word("if"), condition("CONDITION".to_owned()), word("then")],
                inside: Some("DO".to_owned()),
            }];
            rows.extend((1..=else_ifs).map(|number| Row {
                parts: vec![
                    word("else"),
                    word("if"),
                    condition(format!("CONDITION{number}")),
                    word("then"),
                ],
                inside: Some(format!("DO{number}")),
            }));
            if otherwise {
                rows.push(Row {
                    parts: vec![word("else")],
                    inside: Some("ELSE".to_owned()),
                });
            }
            templates.push(Template {
                kind: StepBlock::If.kind().to_owned(),
                shape: Shape::Step,
                rows,
                typed_variable: false,
                lists: None,
                extra: Some(json!({ "elseIfs": else_ifs, "else": otherwise })),
                fields: Vec::new(),
            });
        }
    }
    templates
}

/// The most items a list block in a sample can have.
const MOST_SAMPLE_ITEMS: usize = 12;

/// The list block, which the page draws: once for each type of item and each number of items.
/// It is written `list of numbers [3] [1] [4]`, and `empty list of numbers` with no items.
fn list_builders() -> Vec<Template> {
    let mut templates = Vec::new();
    for (item, list) in Type::ITEMS {
        for items in 0..=MOST_SAMPLE_ITEMS {
            let words = list.words().split(' ');
            let empty = (items == 0).then_some("empty");
            let mut parts: Vec<Part> = empty
                .into_iter()
                .chain(words)
                .map(|word| Part::Word(word.to_owned()))
                .collect();
            parts.extend((0..items).map(|number| Part::Slot {
                name: format!("{ITEM_SLOT}{number}"),
                slot: Slot::Value(Some(item)),
            }));
            templates.push(Template {
                kind: ValueBlock::List.kind().to_owned(),
                shape: Shape::Gives(Some(list)),
                rows: vec![Row {
                    parts,
                    inside: None,
                }],
                typed_variable: false,
                lists: None,
                extra: Some(json!({ "items": items })),
                fields: vec![("TYPE", json!(item.name()))],
            });
        }
    }
    templates
}

/// "numbers from … to …", which the page draws: with its `by` and without.
fn counts() -> [Template; 2] {
    let word = |word: &str| Part::Word(word.to_owned());
    let number = |name: &str| Part::Slot {
        name: name.to_owned(),
        slot: Slot::Value(Some(Type::Number)),
    };
    [false, true].map(|by| {
        let mut parts = vec![
            word("numbers"),
            word("from"),
            number("FROM"),
            word("to"),
            number("TO"),
        ];
        if by {
            parts.extend([word("by"), number("BY")]);
        }
        Template {
            kind: ValueBlock::Numbers.kind().to_owned(),
            shape: Shape::Gives(Some(Type::ListOfNumber)),
            rows: vec![Row {
                parts,
                inside: None,
            }],
            typed_variable: false,
            lists: None,
            extra: Some(json!({ "by": by })),
            fields: Vec::new(),
        }
    })
}

fn variable_id(name: &str) -> String {
    format!("variable:{name}")
}

fn message_id(name: &str) -> String {
    format!("message:{name}")
}

/// Gives every block its own ID, in order.
fn number_blocks(json: &mut Json, count: &mut usize) {
    match json {
        Json::Object(object) => {
            if object.contains_key("type") {
                *count += 1;
                object.insert("id".to_owned(), json!(format!("b{count}")));
            }
            // What a block keeps about itself isn't blocks, even where it has a "type".
            let blocks = object
                .iter_mut()
                .filter(|(key, _)| !matches!(key.as_str(), "extraState" | "fields"));
            for (_, inside) in blocks {
                number_blocks(inside, count);
            }
        }
        Json::Array(all) => all
            .iter_mut()
            .for_each(|inside| number_blocks(inside, count)),
        _ => {}
    }
}

/// The lines of a sample with blocks on them, with how far in each one is.
fn lines(text: &str) -> Result<Vec<Line>, Unreadable> {
    let lines = text
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty());
    let mut found: Vec<Line> = Vec::new();
    for (at, line) in lines {
        let number = at + 1;
        let fail = |problem| Unreadable {
            line: number,
            problem,
        };
        let indent = line.len() - line.trim_start_matches(' ').len();
        let deepest = found.last().map_or(0, |above| above.indent + INDENT);
        if indent % INDENT != 0 || indent > deepest {
            return Err(fail(Problem::Indent));
        }
        let tokens = tokens(line).ok_or_else(|| fail(Problem::Unclosed))?;
        found.push(Line {
            number,
            indent,
            tokens,
        });
    }
    Ok(found)
}

/// A variable name: a letter, then letters, digits or underscores. Never true or false.
fn variable_name(text: &str) -> bool {
    let mut letters = text.chars();
    let starts = letters.next().is_some_and(char::is_alphabetic);
    starts
        && letters.all(|letter| letter.is_alphanumeric() || letter == '_')
        && !matches!(text, "true" | "false")
}

/// A number as JSON: whole numbers without a point, as the editor saves them.
fn number(text: &str) -> Option<Json> {
    if let Ok(whole) = text.parse::<i64>() {
        return Some(json!(whole));
    }
    let number = text
        .parse::<f64>()
        .ok()
        .filter(|number| number.is_finite())?;
    serde_json::Number::from_f64(number).map(Json::Number)
}

/// Reads blocks from text, one way of typing variables at a time.
struct Reader<'a> {
    templates: &'a [Template],
    /// The type of each variable that is known.
    types: &'a BTreeMap<String, Type>,
    /// While learning, a variable whose type isn't known fits anywhere, and what the blocks
    /// need is noted. After that, it is a number.
    learning: bool,
    /// The types that blocks need their variables to have.
    needs: RefCell<BTreeSet<(String, Type)>>,
    /// The furthest line where no block fit, to point at when nothing does.
    stuck: RefCell<usize>,
    /// The values that tokens were found to be, because the same ones are tried again and again.
    known: RefCell<HashMap<Vec<Token>, Vec<Value>>>,
    /// The names of the sample's functions' inputs, which aren't variables.
    inputs: &'a BTreeSet<&'a str>,
}

impl<'a> Reader<'a> {
    fn new(
        templates: &'a [Template],
        types: &'a BTreeMap<String, Type>,
        learning: bool,
        inputs: &'a BTreeSet<&'a str>,
    ) -> Self {
        Self {
            templates,
            types,
            learning,
            needs: RefCell::default(),
            stuck: RefCell::default(),
            known: RefCell::default(),
            inputs,
        }
    }

    /// Each variable's type: those known before, and what the blocks need. One that needs two
    /// types is a mistake.
    fn types(&self) -> Result<BTreeMap<String, Type>, Unreadable> {
        let mut types = self.types.clone();
        for (name, kind) in self.needs.borrow().iter() {
            let before = types.insert(name.clone(), *kind);
            if before.is_some_and(|before| before != *kind) {
                return Err(Unreadable {
                    line: 1,
                    problem: Problem::TwoTypes,
                });
            }
        }
        Ok(types)
    }

    fn variable_type(&self, name: &str) -> Option<Type> {
        let known = self.types.get(name).copied();
        known.or((!self.learning).then_some(Type::Number))
    }

    /// Notes the type a block needs a variable to have, while learning.
    fn need(&self, name: &str, kind: Type) {
        if self.learning {
            self.needs.borrow_mut().insert((name.to_owned(), kind));
        }
    }

    /// Every stack of the sample. A stack starts at each event, and at a block that isn't under
    /// one.
    fn sample(&self, lines: &[Line]) -> Result<Vec<Built>, Unreadable> {
        let mut stacks = Vec::new();
        let mut rest = lines;
        while let Some(first) = rest.first() {
            let event = self.starts_stack(first);
            // An event's stack is everything under it. Blocks with no event go on until the next.
            let end = rest
                .iter()
                .skip(1)
                .position(|line| line.indent == 0 && (event || self.starts_stack(line)))
                .map_or(rest.len(), |at| at + 1);
            let (chunk, after) = rest.split_at(end);
            let ways = if event {
                self.event_stack(chunk)
            } else {
                self.stack(chunk, 0, 0)
                    .into_iter()
                    .filter_map(|(stack, end)| stack.filter(|_| end == chunk.len()))
                    .collect()
            };
            match self.only_way(ways, first) {
                Ok(stack) => stacks.push(stack),
                // A stack that can't be read yet may be clear once a later one has taught the
                // types of its variables, so learning goes on to the rest.
                Err(_) if self.learning => {}
                Err(unreadable) => return Err(unreadable),
            }
            rest = after;
        }
        Ok(stacks)
    }

    /// Whether a line at the left edge is an event.
    fn starts_stack(&self, line: &Line) -> bool {
        line.indent == 0
            && self.templates.iter().any(|template| {
                template.shape == Shape::Event
                    && template
                        .rows
                        .first()
                        .is_some_and(|row| !self.fill(&row.parts, &line.tokens).is_empty())
            })
    }

    /// The one way a stack reads, or why there isn't one.
    fn only_way(&self, ways: Vec<Built>, first: &Line) -> Result<Built, Unreadable> {
        let mut different: Vec<Built> = Vec::new();
        for way in ways {
            if !different.contains(&way) {
                different.push(way);
            }
        }
        match different.len() {
            1 => Ok(different.remove(0)),
            0 => Err(Unreadable {
                line: (*self.stuck.borrow()).max(first.number),
                problem: Problem::NoBlock,
            }),
            _ => Err(Unreadable {
                line: first.number,
                problem: Problem::TwoWays,
            }),
        }
    }

    /// An event, with the blocks under it.
    fn event_stack(&self, chunk: &[Line]) -> Vec<Built> {
        let events = self
            .templates
            .iter()
            .filter(|template| template.shape == Shape::Event);
        let mut ways = Vec::new();
        for template in events {
            for (fills, after) in self.rows(&template.rows, chunk, 0, 0) {
                for (next, end) in self.stack(chunk, after, INDENT) {
                    if end == chunk.len() {
                        let mut built = self.build(template, fills.clone());
                        attach(&mut built, next);
                        ways.push(built);
                    }
                }
            }
        }
        ways
    }

    /// Each way to read the blocks from line `at` on, at `indent`, as one stack: its first block,
    /// if any, and the line after it.
    fn stack(&self, lines: &[Line], at: usize, indent: usize) -> Vec<(Option<Built>, usize)> {
        let Some(line) = lines.get(at).filter(|line| line.indent >= indent) else {
            return vec![(None, at)];
        };
        if line.indent > indent {
            self.stuck_at(line);
            return Vec::new();
        }
        let steps = self
            .templates
            .iter()
            .filter(|template| template.shape == Shape::Step);
        let mut ways = Vec::new();
        for template in steps {
            let readings = self.rows(&template.rows, lines, at, indent).into_iter();
            for (fills, after) in readings.filter(|(fills, _)| self.types_fit(template, fills)) {
                let built = self.build(template, fills);
                for (next, end) in self.stack(lines, after, indent) {
                    let mut built = built.clone();
                    attach(&mut built, next);
                    ways.push((Some(built), end));
                }
            }
        }
        if ways.is_empty() {
            self.stuck_at(line);
        }
        ways
    }

    /// Notes that no block fits here.
    fn stuck_at(&self, line: &Line) {
        let mut stuck = self.stuck.borrow_mut();
        *stuck = (*stuck).max(line.number);
    }

    /// Each way the lines from `at` on are these rows of a block, with the blocks inside it, and
    /// the line after them.
    fn rows(&self, rows: &[Row], lines: &[Line], at: usize, indent: usize) -> Vec<(Fills, usize)> {
        let Some((row, more)) = rows.split_first() else {
            return vec![(Vec::new(), at)];
        };
        let Some(line) = lines.get(at).filter(|line| line.indent == indent) else {
            return Vec::new();
        };
        let mut ways = Vec::new();
        for fills in self.fill(&row.parts, &line.tokens) {
            let insides = match &row.inside {
                Some(name) => self
                    .stack(lines, at + 1, indent + INDENT)
                    .into_iter()
                    .map(|(inside, after)| (vec![(name.clone(), Filled::Inside(inside))], after))
                    .collect(),
                None => vec![(Vec::new(), at + 1)],
            };
            for (inside, after) in insides {
                for (rest, end) in self.rows(more, lines, after, indent) {
                    let all = fills.iter().cloned().chain(inside.clone()).chain(rest);
                    ways.push((all.collect(), end));
                }
            }
        }
        ways
    }

    /// Each way these words of a block fill its slots with these tokens, using all of them.
    fn fill(&self, parts: &[Part], tokens: &[Token]) -> Vec<Fills> {
        let Some((part, more)) = parts.split_first() else {
            return if tokens.is_empty() {
                vec![Vec::new()]
            } else {
                Vec::new()
            };
        };
        match part {
            Part::Word(word) => match tokens.split_first() {
                Some((Token::Word(found), rest)) if found == word => self.fill(more, rest),
                _ => Vec::new(),
            },
            Part::Slot {
                name,
                slot: slot @ (Slot::Value(_) | Slot::AnyList),
            } => {
                let mut ways = Vec::new();
                for end in 1..=tokens.len() {
                    let (span, rest) = tokens.split_at(end);
                    // The block's next word ends the slot, so only spans before it can fill it.
                    let ends = match more.first() {
                        Some(Part::Word(next)) => rest.first() == Some(&Token::Word(next.clone())),
                        Some(Part::Slot { .. }) => true,
                        None => rest.is_empty(),
                    };
                    if !ends {
                        continue;
                    }
                    let tails = self.fill(more, rest);
                    if tails.is_empty() {
                        continue;
                    }
                    let values = self.values(span);
                    for value in values.into_iter().filter(|value| slot.takes(value.gives)) {
                        for tail in &tails {
                            let mut way = vec![(name.clone(), Filled::Input(value.clone()))];
                            way.extend(tail.iter().cloned());
                            ways.push(way);
                        }
                    }
                }
                ways
            }
            Part::Slot { name, slot } => {
                let Some((token, rest)) = tokens.split_first() else {
                    return Vec::new();
                };
                let Some(filled) = self.field(slot, token) else {
                    return Vec::new();
                };
                let tails = self.fill(more, rest).into_iter();
                tails
                    .map(|tail| {
                        let mut way = vec![(name.clone(), filled.clone())];
                        way.extend(tail);
                        way
                    })
                    .collect()
            }
        }
    }

    /// What a slot that isn't for a block gets from one token.
    fn field(&self, slot: &Slot, token: &Token) -> Option<Filled> {
        let plain = |value: Json| Some(Filled::Field(value, None));
        match slot {
            Slot::Value(_) | Slot::AnyList => None,
            Slot::Text => match token {
                Token::Quote(text) => plain(json!(text)),
                Token::Word(_) | Token::Group(_) => None,
            },
            Slot::Choice(options) => {
                let text = token.text()?;
                let found = options
                    .iter()
                    .find(|(words, value)| words == text || value == text);
                plain(json!(found?.1))
            }
            Slot::Number => plain(number(token.text()?)?),
            Slot::Code => plain(json!(token.text()?)),
            Slot::Variable(types) => {
                let name = token
                    .text()
                    .filter(|name| variable_name(name) && !self.inputs.contains(name))?;
                if let Some(kind) = self.variable_type(name) {
                    if !types.is_empty() && !types.contains(&kind) {
                        return None;
                    }
                } else if let [only] = types.as_slice() {
                    self.need(name, *only);
                }
                let id = json!({ "id": variable_id(name) });
                Some(Filled::Field(id, Some(Named::Variable(name.to_owned()))))
            }
            Slot::Message => {
                let name = token.text()?;
                let id = json!({ "id": message_id(name) });
                Some(Filled::Field(id, Some(Named::Message(name.to_owned()))))
            }
            Slot::Tune => {
                let name = token.text()?;
                Some(Filled::Field(
                    json!(name),
                    Some(Named::Tune(name.to_owned())),
                ))
            }
        }
    }

    /// Each block that gives a value that these tokens can be. Brackets around one change
    /// nothing.
    fn values(&self, span: &[Token]) -> Vec<Value> {
        if let Some(known) = self.known.borrow().get(span) {
            return known.clone();
        }
        let found = if let [Token::Group(inside)] = span {
            tokens(inside)
                .map(|inside| self.values(&inside))
                .unwrap_or_default()
        } else {
            let mut found = Vec::new();
            for template in self.templates {
                let Some(row) = template.value_row() else {
                    continue;
                };
                let readings = self.fill(&row.parts, span).into_iter();
                for fills in readings.filter(|fills| self.types_fit(template, fills)) {
                    found.extend(self.value(template, fills));
                }
            }
            found
        };
        self.known.borrow_mut().insert(span.to_vec(), found.clone());
        found
    }

    /// A block that gives a value, with its type.
    fn value(&self, template: &Template, fills: Fills) -> Option<Value> {
        let Shape::Gives(mut gives) = template.shape else {
            return None;
        };
        let variable = self.typed_variable(template, &fills);
        if let Some(name) = &variable {
            gives = self.variable_type(name);
        }
        if ITEM_OF.contains(&template.kind.as_str()) {
            gives = self.list_of(&fills).and_then(Type::item);
        }
        if template.lists == Some(Lists::Join) {
            gives = JOINED.iter().find_map(|slot| Self::given(&fills, slot));
        }
        if template.lists == Some(Lists::Same) {
            gives = Self::given(&fills, LIST_SLOT);
        }
        if self.learning && Self::guessed(template, &fills) {
            gives = None;
        }
        Some(Value {
            shadow: template.shadow(),
            gives,
            built: self.build(template, fills),
        })
    }

    /// Whether a block was read by guessing: a slot of it that takes one type holds a block whose
    /// type isn't known yet. The same words can be two blocks, as `(a) + (b)` adds numbers and
    /// joins lists, so what a guessed block gives teaches nothing until its own slots are known.
    fn guessed(template: &Template, fills: &Fills) -> bool {
        let typed = |name: &str| {
            let mut parts = template.rows.iter().flat_map(|row| &row.parts);
            parts.any(|part| match part {
                Part::Slot { name: found, slot } => {
                    found == name && matches!(slot, Slot::Value(Some(_)) | Slot::AnyList)
                }
                Part::Word(_) => false,
            })
        };
        fills.iter().any(|(name, filled)| match filled {
            Filled::Input(value) => value.gives.is_none() && typed(name),
            Filled::Field(..) | Filled::Inside(_) => false,
        })
    }

    /// Whether the types in a block go together: see `variable_fits` and `lists_fit`.
    fn types_fit(&self, template: &Template, fills: &Fills) -> bool {
        self.variable_fits(template, fills) && self.lists_fit(template, fills)
    }

    /// The variable a block names in its menu, if it has one.
    fn variable_of(fills: &Fills) -> Option<&str> {
        fills.iter().find_map(|(_, filled)| match filled {
            Filled::Field(_, Some(Named::Variable(name))) => Some(name.as_str()),
            _ => None,
        })
    }

    /// The variable whose block fills a block's slot, if that is what is in it.
    fn variable_in<'fills>(fills: &'fills Fills, slot: &str) -> Option<&'fills str> {
        let value = fills.iter().find_map(|(name, filled)| match filled {
            Filled::Input(value) if name == slot => Some(value),
            _ => None,
        })?;
        let kind = value.built.block.get("type").and_then(Json::as_str);
        if kind != Some(VARIABLE_BLOCK) {
            return None;
        }
        value.built.names.iter().find_map(|named| match named {
            Named::Variable(name) => Some(name.as_str()),
            Named::Message(_) | Named::Tune(_) => None,
        })
    }

    /// The type a block's slot for a block was filled with, if it is known.
    fn given(fills: &Fills, slot: &str) -> Option<Type> {
        fills.iter().find_map(|(name, filled)| match filled {
            Filled::Input(value) if name == slot => value.gives,
            _ => None,
        })
    }

    /// The type of the list in a block: of the block in its list slot, or else of its list
    /// variable.
    fn list_of(&self, fills: &Fills) -> Option<Type> {
        let in_slot = fills.iter().any(|(name, _)| name == LIST_SLOT);
        if in_slot {
            return Self::given(fills, LIST_SLOT);
        }
        Self::variable_of(fills).and_then(|name| self.variable_type(name))
    }

    /// Whether a block's list and what has the type of its items go together: the item of
    /// "add", or the variable of "for". While learning, what one says about the other is noted.
    fn lists_fit(&self, template: &Template, fills: &Fills) -> bool {
        match template.lists {
            None => true,
            Some(Lists::Items) => {
                let item = Self::given(fills, ITEM_SLOT);
                let list = self.list_of(fills);
                let named = fills.iter().all(|(name, _)| name != LIST_SLOT);
                if let (true, None, Some(item), Some(variable)) =
                    (named, list, item, Self::variable_of(fills))
                {
                    // "add [5] to scores" makes scores a list of numbers.
                    if let Some(list) = item.list() {
                        self.need(variable, list);
                    }
                }
                match (list.and_then(Type::item), item) {
                    (Some(wanted), Some(item)) => wanted == item,
                    _ => true,
                }
            }
            Some(Lists::Same) => true,
            Some(Lists::Join) => {
                let [first, second] = JOINED.map(|slot| Self::given(fills, slot));
                first.is_none() || second.is_none() || first == second
            }
            Some(Lists::For) => {
                // Its first space takes a variable's block and nothing else.
                let item = Self::given(fills, LIST_SLOT).and_then(Type::item);
                let Some(variable) = Self::variable_in(fills, LOOP_VARIABLE_SLOT) else {
                    return false;
                };
                match (item, self.variable_type(variable)) {
                    (Some(item), Some(kind)) => item == kind,
                    (Some(item), None) => {
                        self.need(variable, item);
                        true
                    }
                    (None, _) => true,
                }
            }
        }
    }

    /// Whether the value a block sets its variable to has the variable's type, once types are
    /// known. Blocks that don't set a variable always fit.
    fn variable_fits(&self, template: &Template, fills: &Fills) -> bool {
        let Some(kind) = self
            .typed_variable(template, fills)
            .and_then(|name| self.variable_type(&name))
        else {
            return true;
        };
        fills.iter().all(|(_, filled)| match filled {
            Filled::Input(value) => fits(Some(kind), value.gives),
            Filled::Field(..) | Filled::Inside(_) => true,
        })
    }

    /// The variable of a block whose variable has the type of its value or of what it is set
    /// to.
    fn typed_variable(&self, template: &Template, fills: &Fills) -> Option<String> {
        if !template.typed_variable {
            return None;
        }
        fills.iter().find_map(|(_, filled)| match filled {
            Filled::Field(_, Some(Named::Variable(name))) => Some(name.clone()),
            _ => None,
        })
    }

    /// Puts a block together from what fills its slots.
    fn build(&self, template: &Template, fills: Fills) -> Built {
        let mut fields = Map::new();
        let mut inputs = Map::new();
        let mut names = BTreeSet::new();
        let variable = self.typed_variable(template, &fills);
        for (slot, filled) in fills {
            match filled {
                Filled::Field(value, named) => {
                    fields.insert(slot, value);
                    names.extend(named);
                }
                Filled::Input(value) => {
                    if let (Some(name), Some(kind)) = (&variable, value.gives) {
                        // "set" gives its variable the type of the value.
                        self.need(name, kind);
                    }
                    names.extend(value.built.names);
                    let place = if value.shadow { "shadow" } else { "block" };
                    inputs.insert(slot, json!({ place: value.built.block }));
                }
                Filled::Inside(Some(inside)) => {
                    names.extend(inside.names);
                    inputs.insert(slot, json!({ "block": inside.block }));
                }
                Filled::Inside(None) => {}
            }
        }
        for (name, value) in &template.fields {
            fields.insert((*name).to_owned(), value.clone());
        }
        let mut block = json!({ "type": template.kind });
        if let Some(extra) = &template.extra {
            put(&mut block, "extraState", extra.clone());
        }
        if !fields.is_empty() {
            put(&mut block, "fields", Json::Object(fields));
        }
        if !inputs.is_empty() {
            put(&mut block, "inputs", Json::Object(inputs));
        }
        Built { block, names }
    }
}

/// Puts a value in a JSON object.
fn put(json: &mut Json, key: &str, value: Json) {
    if let Some(object) = json.as_object_mut() {
        object.insert(key.to_owned(), value);
    }
}

/// Puts `next` under `built`.
fn attach(built: &mut Built, next: Option<Built>) {
    if let Some(next) = next {
        built.names.extend(next.names);
        put(&mut built.block, "next", json!({ "block": next.block }));
    }
}

#[cfg(test)]
mod tests {
    use zonk_board::{Board, MemoryBoard};
    use zonk_engine::{Program, Reading, Report, testing::Bench};
    use zonk_modules::Modules;

    use std::path::Path;

    use super::*;
    use crate::{
        blocks::editor_blocks,
        pathways::{PathwayFiles, Tab, picture_type, read_pathway},
    };

    const GUIDE: &str = include_str!("../../../docs/user-guide.md");

    fn everything() -> (Modules, Samples) {
        let sockets = MemoryBoard::new().sockets();
        let modules = Modules::read(&[], &sockets);
        let blocks = editor_blocks(&modules, &sockets);
        let samples = Samples::new(blocks["blocks"].as_array().unwrap());
        (modules, samples)
    }

    /// The text of each sample in the guide.
    fn guide_samples() -> Vec<String> {
        samples_in(GUIDE)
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

    #[test]
    fn every_sample_in_the_guide_is_blocks_the_engine_can_run() {
        let all = guide_samples();
        assert!(all.len() >= 8, "only {}", all.len());
        each_runs(&all);
    }

    /// Checks that each sample is blocks the engine can run.
    fn each_runs(all: &[String]) {
        let (modules, samples) = everything();
        let catalog = modules.catalog(&MemoryBoard::new().sockets());
        for text in all {
            let project = samples.read(text);
            let project = project.unwrap_or_else(|why| panic!("{why}\n{text}"));
            let read = Program::read(&project.to_string(), &catalog);
            assert!(read.is_ok(), "{read:?}\n{text}\n{project:#}");
        }
    }

    /// The example pathway in `pathways/example`, read as the SD card's reader reads a folder.
    fn example() -> PathwayFiles {
        let top = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../pathways/example");
        let mut files = PathwayFiles {
            id: "example".into(),
            notes: Vec::new(),
            pictures: Vec::new(),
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
        let (modules, _) = everything();
        let read = read_pathway(&files, &modules, &MemoryBoard::new().sockets());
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
        each_runs(&all);
    }

    /// The sample in the guide that has this line.
    fn sample_with(line: &str) -> String {
        guide_samples()
            .into_iter()
            .find(|text| text.contains(line))
            .unwrap_or_else(|| panic!("no sample has {line}"))
    }

    /// A sample that needs no parts, ready to run.
    fn bench(text: &str) -> Bench {
        let bench = bench_with_parts(text);
        assert_eq!(bench.devices.sockets, Vec::<String>::new(), "{text}");
        bench
    }

    /// A sample ready to run, with pretend parts in the sockets it uses.
    fn bench_with_parts(text: &str) -> Bench {
        let (modules, samples) = everything();
        let catalog = modules.catalog(&MemoryBoard::new().sockets());
        let project = samples.read(text).unwrap();
        let program = Program::read(&project.to_string(), &catalog).unwrap();
        Bench::from_program(program)
    }

    /// Runs a sample that needs no parts for ten seconds, and gives what it printed.
    fn printed(text: &str) -> Vec<String> {
        let mut bench = bench(text);
        bench.until(10_000);
        bench.printed().into_iter().map(String::from).collect()
    }

    #[test]
    fn the_switch_sample_prints_what_the_lesson_says() {
        let sample = sample_with("switch count");
        assert_eq!(printed(&sample), ["one", "two", "lots", "lots"]);
        let (_, samples) = everything();
        let project = samples.read(&sample).unwrap();
        let switch = &project["blocks"]["blocks"][0]["next"]["block"]["inputs"]["DO"]["block"]["next"]
            ["block"];
        assert_eq!(switch["type"], "zonk_switch");
        assert_eq!(
            switch["extraState"],
            json!({ "cases": 2, "default": true, "type": "Number" })
        );
        assert_eq!(switch["fields"], json!({ "CASE0": 1, "CASE1": 2 }));
    }

    #[test]
    fn the_else_if_sample_prints_what_the_lesson_says() {
        let sample = sample_with("else if count");
        assert_eq!(
            printed(&sample),
            ["small", "medium", "medium", "big", "big"]
        );
        let (_, samples) = everything();
        let project = samples.read(&sample).unwrap();
        let chain = &project["blocks"]["blocks"][0]["next"]["block"]["inputs"]["DO"]["block"]["next"]
            ["block"];
        assert_eq!(chain["type"], "zonk_if");
        assert_eq!(chain["extraState"], json!({ "elseIfs": 1, "else": true }));
    }

    #[test]
    fn an_else_if_after_the_else_or_with_no_if_is_not_a_block() {
        let (_, samples) = everything();
        for wrong in [
            "when started\n  if [true] then\n  else\n  else if [true] then\n",
            "when started\n  else if [true] then\n",
        ] {
            assert!(samples.read(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_switch_is_read_with_any_number_of_cases_a_default_or_not_and_strings() {
        let (_, samples) = everything();
        let read = |text: &str| {
            samples
                .read(text)
                .map(|project| project["blocks"]["blocks"][0]["next"]["block"].clone())
        };
        let words =
            "when started\n  switch [\"hi\"]\n  case \"hi\"\n    print [\"yes\"]\n  case \"bye\"\n";
        let switch = read(words).unwrap();
        assert_eq!(
            switch["extraState"],
            json!({ "cases": 2, "default": false, "type": "String" })
        );
        assert_eq!(switch["fields"], json!({ "CASE0": "hi", "CASE1": "bye" }));
        let one = read("when started\n  switch [3]\n  case [3]\n").unwrap();
        assert_eq!(
            one["extraState"],
            json!({ "cases": 1, "default": false, "type": "Number" })
        );
        // A string case in a number switch, a default with no case before it, or more cases
        // than a sample can have, aren't blocks.
        for wrong in [
            "when started\n  switch [3]\n  case \"3\"\n",
            "when started\n  switch [3]\n  default\n",
        ] {
            assert_eq!(
                read(wrong).map_err(|why| why.problem),
                Err(Problem::NoBlock),
                "{wrong}"
            );
        }
        let mut many = "when started\n  switch [3]\n".to_owned();
        for number in 0..=MOST_SAMPLE_CASES {
            many.push_str(&format!("  case [{number}]\n"));
        }
        assert_eq!(
            read(&many).map_err(|why| why.problem),
            Err(Problem::NoBlock)
        );
    }

    #[test]
    fn the_samples_for_doing_things_in_order_print_what_the_lesson_says() {
        assert_eq!(
            printed(&sample_with(r#"print ["Steady"]"#)),
            ["Ready", "Steady", "Go"]
        );
        assert_eq!(
            printed(&sample_with(r#"print ["tock"]"#)),
            ["tick", "tock", "tick", "tock"]
        );
        let knock = sample_with("broadcast [who] and wait");
        assert_eq!(printed(&knock), ["Knock knock", "Who's there?", "Zonk"]);
        // Without waiting, the first stack goes straight on.
        let plain = knock.replace("broadcast [who] and wait", "broadcast [who]");
        assert_eq!(printed(&plain), ["Knock knock", "Zonk", "Who's there?"]);
    }

    #[test]
    fn the_samples_for_loops_and_choices_print_what_the_lesson_says() {
        assert_eq!(
            printed(&sample_with("Hip hip hooray")),
            ["Hip hip hooray"; 3]
        );
        assert_eq!(
            printed(&sample_with("repeat [while] count < [6]")),
            ["1", "2", "3", "4", "5"]
        );
        assert_eq!(
            printed(&sample_with(r#"print ["Done"]"#)),
            ["1", "2", "3", "Done"]
        );
        assert_eq!(
            printed(&sample_with(r#"print ["three"]"#)),
            ["1", "2", "three", "4", "5"]
        );
        assert_eq!(printed(&sample_with("and (count")), ["3", "4"]);
    }

    #[test]
    fn the_planted_bug_in_the_debugger_lesson_prints_45_until_it_is_fixed() {
        let buggy = sample_with("change [total] by [count]");
        assert_eq!(printed(&buggy), ["45"]);
        let fixed = buggy.replace("set [count] to [0]", "set [count] to [1]");
        assert_ne!(fixed, buggy);
        assert_eq!(printed(&fixed), ["55"]);
        // Try this: 1 to 100.
        assert_eq!(
            printed(&fixed.replace("repeat [10]", "repeat [100]")),
            ["5050"]
        );
    }

    #[test]
    fn a_digital_pin_reads_true_or_false_whichever_block_reads_it() {
        for line in ["print [read digital [D24]]", "touched?"] {
            let mut bench = bench_with_parts(&sample_with(line));
            assert_eq!(bench.devices.sockets, ["D24"]);
            bench.set("D24", Ok(Reading::truth(false)));
            bench.until(400);
            bench.set("D24", Ok(Reading::truth(true)));
            bench.until(900);
            bench.set("D24", Ok(Reading::truth(false)));
            bench.until(1400);
            assert_eq!(bench.printed(), ["false", "true", "false"], "{line}");
        }
    }

    #[test]
    fn the_led_turns_on_for_a_second_then_blinks_in_a_loop() {
        let mut once = bench_with_parts(&sample_with("  turn LED [D18] [on]\n  wait [1]"));
        once.until(5_000);
        assert_eq!(once.devices.told[..2], ["0 D18 on", "1000 D18 off"]);
        let mut blink = bench_with_parts(&sample_with("    turn LED [D18] [on]\n    wait [0.5]"));
        blink.until(1_900);
        assert_eq!(
            blink.devices.told,
            ["0 D18 on", "500 D18 off", "1000 D18 on", "1500 D18 off"]
        );
    }

    #[test]
    fn the_doorbell_plays_two_notes_and_a_press_while_it_plays_is_ignored() {
        let mut bell = bench_with_parts(&sample_with("when button [D16] pressed"));
        let press = |bell: &mut Bench, at: u64| {
            bell.set("D16", Ok(Reading::truth(true)));
            bell.until(at);
            bell.set("D16", Ok(Reading::truth(false)));
            bell.until(at + 50);
        };
        bell.set("D16", Ok(Reading::truth(false)));
        bell.until(50);
        press(&mut bell, 100);
        // Pressed again while the notes play.
        press(&mut bell, 400);
        bell.until(2_000);
        let tones = |bell: &Bench| -> Vec<String> {
            bell.devices
                .told
                .iter()
                .filter_map(|told| told.split_once(" D5 ").map(|(_, what)| what.to_owned()))
                .collect()
        };
        assert_eq!(tones(&bell), ["659", "quiet", "523", "quiet"]);
        press(&mut bell, 2_100);
        bell.until(4_000);
        assert_eq!(tones(&bell)[4..], ["659", "quiet", "523", "quiet"]);
    }

    #[test]
    fn an_analog_pin_reads_a_number_whichever_block_reads_it() {
        for line in ["print [read analog [A0]]", "print [light level [A0]]"] {
            let mut bench = bench_with_parts(&sample_with(line));
            assert_eq!(bench.devices.sockets, ["A0"]);
            bench.set("A0", Ok(Reading::number(62.0)));
            bench.until(400);
            bench.set("A0", Ok(Reading::number(8.0)));
            bench.until(900);
            assert_eq!(bench.printed(), ["62", "8"], "{line}");
        }
    }

    /// The LED's turns in a night light sample, as the light level goes through these.
    fn night_light(line: &str, levels: &[f64]) -> Vec<String> {
        let mut bench = bench_with_parts(&sample_with(line));
        let mut now = 0;
        for &level in levels {
            bench.set("A0", Ok(Reading::number(level)));
            now += 200;
            bench.until(now);
        }
        bench
            .devices
            .told
            .iter()
            .filter_map(|told| told.split_once(" D18 ").map(|(_, what)| what.to_owned()))
            .collect()
    }

    #[test]
    fn the_ring_sample_lights_its_leds_one_at_a_time_and_keeps_them_lit() {
        let mut bench = bench_with_parts(&sample_with("set LED strip [PWM] LED [n]"));
        assert_eq!(bench.devices.sockets, ["PWM"]);
        bench.until(5_000);
        let lit: Vec<&str> = bench
            .devices
            .told
            .iter()
            .filter_map(|told| told.split_once(" PWM ").map(|(_, what)| what))
            .collect();
        let expected: Vec<String> = (0..20).map(|led| format!("led {led} 0 128 255")).collect();
        assert_eq!(lit, expected);
        let times: Vec<u64> = bench
            .devices
            .told
            .iter()
            .filter_map(|told| told.split_once(' ')?.0.parse().ok())
            .collect();
        assert_eq!(times[..3], [0, 100, 200], "a tenth of a second apart");
    }

    /// What a strip on `PWM` was told, without the times.
    fn strip(bench: &Bench) -> Vec<&str> {
        let told = bench.devices.told.iter();
        told.filter_map(|told| told.split_once(" PWM ").map(|(_, what)| what))
            .collect()
    }

    /// What each problem said to the student.
    fn said(bench: &Bench) -> Vec<String> {
        let reports = bench.reports.iter();
        reports
            .filter_map(|(_, report)| match report {
                Report::Problem(problem) => Some(problem.error.message()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_for_lesson_counts_up_down_and_in_steps() {
        let prints = |line: &str| printed(&sample_with(line));
        assert_eq!(
            prints("for [i] in [numbers from [1] to [5]]"),
            ["1", "2", "3", "4", "5"]
        );
        assert_eq!(
            prints("print [numbers from [0] to [5]]"),
            ["[0, 1, 2, 3, 4, 5]"]
        );
        assert_eq!(
            prints("for [i] in [numbers from [0] to [20] by [5]]"),
            ["0", "5", "10", "15", "20"]
        );
        // The variable keeps the last number after the loop.
        assert_eq!(
            prints("for [i] in [numbers from [1] to [3]]"),
            ["1", "2", "3", "3"]
        );
        // The countdown prints a number a second, then lifts off.
        let countdown = sample_with("for [i] in [numbers from [10] to [1]]");
        let mut bench = bench(&countdown);
        bench.until(4_500);
        assert_eq!(bench.printed(), ["10", "9", "8", "7", "6"]);
        bench.until(20_000);
        assert_eq!(
            bench.printed(),
            [
                "10", "9", "8", "7", "6", "5", "4", "3", "2", "1", "Lift off"
            ]
        );
    }

    #[test]
    fn the_for_lesson_chases_around_the_ring_and_lights_every_second_led() {
        let mut chase = bench_with_parts(&sample_with("for [i] in [numbers from [0] to [19]]"));
        assert_eq!(chase.devices.sockets, ["PWM"]);
        chase.until(450);
        assert_eq!(strip(&chase).len(), 5, "one LED each tenth of a second");
        chase.until(5_000);
        let all: Vec<String> = (0..20).map(|led| format!("led {led} 0 128 255")).collect();
        assert_eq!(strip(&chase), all);

        let mut second =
            bench_with_parts(&sample_with("for [i] in [numbers from [0] to [19] by [2]]"));
        second.until(1_000);
        let even: Vec<String> = (0..10)
            .map(|led| format!("led {} 255 0 0", led * 2))
            .collect();
        assert_eq!(strip(&second), even);
    }

    #[test]
    fn the_list_lesson_makes_reads_and_changes_a_list() {
        let prints = |line: &str| printed(&sample_with(line));
        assert_eq!(prints("print [length of [scores]]"), ["[7, 3, 9]", "3"]);
        assert_eq!(prints("print [item [2] of [scores]]"), ["7", "9"]);
        assert_eq!(prints("replace item [1] of [scores] with [5]"), ["[5, 9]"]);
        assert_eq!(prints("for [score] in [scores]"), ["19"]);
        assert_eq!(
            prints("if [length of [scores]] > [3] then"),
            ["There is no item 3"]
        );
        // A copy changes alone.
        assert_eq!(
            prints("set [backup] to [scores]"),
            ["[7, 3, 9]", "[7, 3, 9, 100]"]
        );
    }

    #[test]
    fn the_list_lesson_shows_the_message_for_an_item_that_isnt_there() {
        let sample = guide_samples()
            .into_iter()
            .find(|text| text.contains("print [item [3] of [scores]]") && !text.contains("if "))
            .unwrap();
        let mut bench = bench(&sample);
        bench.until(1_000);
        assert_eq!(bench.printed(), Vec::<&str>::new());
        let message = "scores has 3 items (0–2), so there's no item 3.";
        assert_eq!(said(&bench), [message]);
        assert!(
            GUIDE.contains(&format!("\"{message}\"")),
            "the guide quotes it"
        );
    }

    #[test]
    fn the_steady_distance_project_averages_the_last_ten_readings() {
        let mut bench =
            bench_with_parts(&sample_with("add [distance [D22] in [cm]] to [readings]"));
        assert_eq!(bench.devices.sockets, ["D22"]);
        // Ten readings of 30 cm, then readings of 10 cm push them out one at a time.
        bench.set("D22", Ok(Reading::number(30.0)));
        bench.until(4_900);
        assert_eq!(bench.printed(), ["30"; 10]);
        bench.set("D22", Ok(Reading::number(10.0)));
        bench.until(5_400);
        assert_eq!(bench.printed().last(), Some(&"28"));
        bench.until(9_900);
        assert_eq!(bench.printed().last(), Some(&"10"));
        assert_eq!(said(&bench), Vec::<String>::new());
        let readings = bench.run.inside();
        let kept = readings
            .variables
            .iter()
            .find(|(name, _)| name == "readings");
        assert_eq!(
            kept.and_then(|(_, value)| value.as_list().map(zonk_engine::List::len)),
            Some(10),
            "the list never grows past ten"
        );
    }

    #[test]
    fn the_night_light_turns_on_in_the_dark_and_off_in_the_light() {
        let events = "when light level [A0] [<] [30]";
        // Light at the start: the "off" stack starts straight away.
        assert_eq!(
            night_light(events, &[80.0, 10.0, 80.0, 10.0]),
            ["off", "on", "off", "on"]
        );
        // A flicker around 30 doesn't switch it again.
        assert_eq!(
            night_light(events, &[80.0, 29.0, 31.0, 29.0]),
            ["off", "on"]
        );
        // Dark from the start: the LED comes on straight away, and only once.
        assert_eq!(night_light(events, &[10.0, 10.0]), ["on"]);
        assert_eq!(
            night_light(events, &[10.0, 80.0, 10.0]),
            ["on", "off", "on"]
        );
        // The forever loop follows the level from the start.
        let looped = "    if light level [A0] < [30] then";
        let told = night_light(looped, &[10.0, 80.0]);
        assert_eq!(told.first().map(String::as_str), Some("on"));
        assert_eq!(told.last().map(String::as_str), Some("off"));
    }

    #[test]
    fn a_reading_is_turned_into_a_string_to_print_it_with_words() {
        let mut bench = bench_with_parts(&sample_with(r#""Light is ""#));
        bench.set("A0", Ok(Reading::number(42.0)));
        bench.until(500);
        bench.set("A0", Ok(Reading::number(7.0)));
        bench.until(1_500);
        assert_eq!(bench.printed(), ["Light is 42", "Light is 7"]);
    }

    #[test]
    fn the_doorbell_counts_its_presses() {
        let mut bell = bench_with_parts(&sample_with(r#"" times""#));
        bell.set("D16", Ok(Reading::truth(false)));
        bell.until(50);
        for at in [100, 300, 500] {
            bell.set("D16", Ok(Reading::truth(true)));
            bell.until(at);
            bell.set("D16", Ok(Reading::truth(false)));
            bell.until(at + 50);
        }
        assert_eq!(
            bell.printed(),
            ["Pressed 1 times", "Pressed 2 times", "Pressed 3 times"]
        );
    }

    /// What the LED on D18 was told when the button is pressed, then the touch sensor touched.
    fn blinks(text: &str) -> Vec<String> {
        let mut bench = bench_with_parts(text);
        for socket in ["D16", "D24"] {
            bench.set(socket, Ok(Reading::truth(false)));
        }
        bench.until(50);
        for (socket, at) in [("D16", 100), ("D24", 2_000)] {
            bench.set(socket, Ok(Reading::truth(true)));
            bench.until(at);
            bench.set(socket, Ok(Reading::truth(false)));
            bench.until(at + 50);
        }
        bench.until(4_000);
        bench.devices.told.clone()
    }

    #[test]
    fn the_blink_function_does_what_the_blocks_built_twice_did() {
        let twice = blinks(&sample_with(
            "when touch sensor [D24] touched\n  repeat [1]",
        ));
        let function = blinks(&sample_with("function blink (times: number)"));
        assert_eq!(twice, function);
        let ons = |told: &[String]| told.iter().filter(|told| told.ends_with("D18 on")).count();
        assert_eq!(
            ons(&function),
            4,
            "three for the button and one for the touch"
        );
    }

    #[test]
    fn an_input_is_a_copy_and_a_function_can_give_back_a_value() {
        assert_eq!(
            printed(&sample_with("function countdown (from: number)")),
            ["3", "2", "1", "3"]
        );
        assert_eq!(
            printed(&sample_with(
                "function average (a: number, b: number) gives number"
            )),
            ["3"]
        );
    }

    #[test]
    fn the_guessing_game_is_won_in_seven_guesses_or_fewer() {
        let mut game = bench(&sample_with("Guess my number"));
        let (mut lowest, mut highest) = (1, 100);
        let mut now = 0;
        for guesses in 1..=7 {
            assert_eq!(game.until(now), zonk_engine::Next::Asking);
            let guess = u32::midpoint(lowest, highest);
            let seen = game.printed().len();
            now += 100;
            game.answer_at(now, &guess.to_string());
            game.until(now);
            let said = game.printed()[seen..].to_vec();
            match said.first().copied() {
                Some("Higher") => lowest = guess + 1,
                Some("Lower") => highest = guess - 1,
                Some("You got it") => {
                    assert!(guesses <= 7);
                    assert_eq!(game.until(now + 100), zonk_engine::Next::Finished);
                    return;
                }
                other => panic!("after {guess} it said {other:?}: {said:?}"),
            }
        }
        panic!("not found in 7 guesses, between {lowest} and {highest}");
    }

    fn read(text: &str) -> Result<Json, Unreadable> {
        everything().1.read(text)
    }

    fn fail(text: &str) -> (usize, Problem) {
        let why = read(text).unwrap_err();
        (why.line, why.problem)
    }

    /// The type of each block, as the text puts them, in order.
    fn kinds(project: &Json) -> Vec<String> {
        let mut found = Vec::new();
        fn walk(json: &Json, found: &mut Vec<String>) {
            match json {
                Json::Object(object) => {
                    if let Some(Json::String(kind)) = object.get("type") {
                        found.push(kind.clone());
                    }
                    object.values().for_each(|inside| walk(inside, found));
                }
                Json::Array(all) => all.iter().for_each(|inside| walk(inside, found)),
                _ => {}
            }
        }
        walk(&project["blocks"], &mut found);
        found
    }

    #[test]
    fn lines_are_cut_into_words_groups_and_strings() {
        let word = |text: &str| Token::Word(text.to_owned());
        assert_eq!(
            tokens("play note [E5] for (1 + [2]) seconds").unwrap(),
            [
                word("play"),
                word("note"),
                Token::Group("E5".into()),
                word("for"),
                Token::Group("1 + [2]".into()),
                word("seconds"),
            ]
        );
        assert_eq!(
            tokens(r#"print ["a ] (" + "b"]"#).unwrap(),
            [word("print"), Token::Group(r#""a ] (" + "b""#.into())],
            "brackets in quotes don't count"
        );
        assert_eq!(tokens(r#""""#).unwrap(), [Token::Quote(String::new())]);
        assert_eq!(tokens("is [x] a number?").unwrap()[3], word("number?"));
        for broken in ["print [x", "print x]", "print [x)", r#"print "x"#, "(]"] {
            assert_eq!(tokens(broken), None, "{broken}");
        }
    }

    #[test]
    fn if_then_else_has_its_else_on_a_line_of_its_own() {
        let project = read(
            "when started\n  if [true] then\n    print [1]\n  else\n    print [2]\n  print [3]\n",
        )
        .unwrap();
        let first = &project["blocks"]["blocks"][0]["next"]["block"];
        assert_eq!(first["type"], "zonk_if");
        assert_eq!(first["extraState"], json!({ "elseIfs": 0, "else": true }));
        assert_eq!(first["inputs"]["DO"]["block"]["type"], "zonk_print");
        assert_eq!(first["inputs"]["ELSE"]["block"]["type"], "zonk_print");
        assert_eq!(first["next"]["block"]["type"], "zonk_print", "after the if");
        let lone = read("when started\n  if [true] then\n    print [1]\n").unwrap();
        assert_eq!(kinds(&lone)[1], "zonk_if");
        let lone = &lone["blocks"]["blocks"][0]["next"]["block"];
        assert_eq!(lone["extraState"], json!({ "elseIfs": 0, "else": false }));
    }

    #[test]
    fn each_else_if_is_a_numbered_part_of_the_one_if() {
        let text = "when started\n  if [false] then\n    print [\"1\"]\n  else if [false] then\n    \
                    print [\"2\"]\n  else if [true] then\n    print [\"3\"]\n  else\n    print [\"4\"]\n";
        let project = read(text).unwrap();
        let first = &project["blocks"]["blocks"][0]["next"]["block"];
        assert_eq!(first["type"], "zonk_if");
        assert_eq!(first["extraState"], json!({ "elseIfs": 2, "else": true }));
        for slot in ["CONDITION", "CONDITION1", "CONDITION2"] {
            assert_eq!(
                first["inputs"][slot]["block"]["type"], "zonk_boolean",
                "{slot}"
            );
        }
        for (slot, printed) in [("DO", "1"), ("DO1", "2"), ("DO2", "3"), ("ELSE", "4")] {
            let print = &first["inputs"][slot]["block"];
            assert_eq!(
                print["inputs"]["TEXT"]["shadow"]["fields"]["TEXT"], printed,
                "{slot}"
            );
        }
        // Without an else, and with as many else if parts as a sample can have.
        let most = (1..=MOST_SAMPLE_ELSE_IFS)
            .map(|_| "  else if [true] then\n    print [x]\n")
            .collect::<String>();
        let project = read(&format!(
            "when started\n  if [true] then\n    print [x]\n{most}"
        ))
        .unwrap();
        let first = &project["blocks"]["blocks"][0]["next"]["block"];
        assert_eq!(
            first["extraState"],
            json!({ "elseIfs": MOST_SAMPLE_ELSE_IFS, "else": false })
        );
    }

    #[test]
    fn a_block_can_have_nothing_inside_it() {
        let project = read("when started\n  forever\n").unwrap();
        let forever = &project["blocks"]["blocks"][0]["next"]["block"];
        assert_eq!(forever["type"], "zonk_forever");
        assert!(forever.get("inputs").is_none(), "{forever}");
    }

    #[test]
    fn blocks_go_under_forever_as_a_loop_can_be_stopped() {
        let project = read(
            "when started\n  forever\n    stop [this loop]\n  repeat [until] [true]\n    \
             wait [1] seconds\n",
        )
        .unwrap();
        let forever = &project["blocks"]["blocks"][0]["next"]["block"];
        assert_eq!(forever["type"], "zonk_forever");
        let stop = &forever["inputs"]["DO"]["block"];
        assert_eq!(stop["fields"]["WHAT"], "loop");
        let after = &forever["next"]["block"];
        assert_eq!(after["type"], "zonk_repeat_while_until");
        assert_eq!(after["fields"]["MODE"], "until");
    }

    #[test]
    fn words_that_no_block_has_point_at_their_line() {
        assert_eq!(
            fail("when started\n  wait [1] seconds\n  wait for [1] seconds\n"),
            (3, Problem::NoBlock)
        );
        assert_eq!(
            fail("when started\n  print\n"),
            (2, Problem::NoBlock),
            "an empty slot"
        );
        assert_eq!(fail("dance\n"), (1, Problem::NoBlock));
    }

    #[test]
    fn a_socket_that_this_pi_doesnt_have_is_not_a_block() {
        assert_eq!(fail("when button [D99] pressed\n"), (1, Problem::NoBlock));
    }

    #[test]
    fn lines_go_in_by_whole_steps_one_at_a_time() {
        assert_eq!(
            fail("when started\n   wait [1] seconds\n"),
            (2, Problem::Indent)
        );
        assert_eq!(
            fail("when started\n  forever\n      wait [1] seconds\n"),
            (3, Problem::Indent)
        );
        assert_eq!(fail("  when started\n"), (1, Problem::Indent));
        assert_eq!(
            fail("when started\n  wait [1] seconds\n    wait [1] seconds\n"),
            (3, Problem::NoBlock),
            "only some blocks have room inside"
        );
    }

    #[test]
    fn an_unclosed_bracket_or_quote_is_found() {
        assert_eq!(
            fail("when started\n  print [\"hi]\n"),
            (2, Problem::Unclosed)
        );
    }

    #[test]
    fn a_function_is_written_as_its_block_shows_it() {
        let text = "function twice (n: number, words: string) gives string
  change n by [1]
  set words to [words + words]
  return [words + (n as a string)]
when started
  print [call twice n [2] words [\"ab\"]]
  call twice n [0] words [\"x\"]
";
        let project = read(text).unwrap();
        assert_eq!(
            project["zonk_functions"],
            json!([{
                "id": "function:twice",
                "name": "twice",
                "inputs": [
                    { "id": "input:twice:n", "name": "n", "type": "Number" },
                    { "id": "input:twice:words", "name": "words", "type": "String" },
                ],
                "gives": "String",
            }])
        );
        // Inputs aren't variables.
        assert_eq!(project["variables"], json!([]));
        let kinds = kinds(&project);
        for kind in [
            "zonk_function",
            "zonk_change_input",
            "zonk_set_input",
            "zonk_input",
            "zonk_return_value",
            "zonk_call_value",
            "zonk_call",
        ] {
            assert!(kinds.contains(&kind.to_owned()), "{kind} in {kinds:?}");
        }
        assert_eq!(printed(text), ["abab3"]);
    }

    #[test]
    fn a_function_that_gives_nothing_back_can_end_early() {
        let text = "function hello ()
  print [\"hi\"]
  return
  print [\"never\"]
when started
  call hello
  call hello
";
        assert_eq!(
            read(text).unwrap()["zonk_functions"][0]["gives"],
            Json::Null
        );
        assert_eq!(printed(text), ["hi", "hi"]);
    }

    #[test]
    fn a_function_line_that_cant_be_read_points_at_itself() {
        for line in [
            "function",
            "function blink",
            "function blink times",
            "function blink (times)",
            "function blink (times: colour)",
            "function blink (2: number)",
            "function blink () gives",
            "function blink () gives colour",
            "function blink () gives number too",
            "function (times: number)",
        ] {
            let text = format!("when started\n  print [\"a\"]\n{line}\n  print [\"b\"]\n");
            assert_eq!(fail(&text), (3, Problem::NoBlock), "{line}");
        }
        // Calling a function the sample doesn't make is no block.
        assert_eq!(fail("when started\n  call blink\n"), (2, Problem::NoBlock));
    }

    #[test]
    fn an_input_s_name_is_not_a_variable_even_outside_its_function() {
        // Only inside its function does an input work, so the engine finds this one, not the
        // reader: here it is the input block, not a variable.
        let project =
            read("function show (n: number)\n  print [n]\nwhen started\n  print [n]\n").unwrap();
        assert_eq!(project["variables"], json!([]));
        assert_eq!(
            kinds(&project)
                .iter()
                .filter(|kind| *kind == "zonk_input")
                .count(),
            2
        );
    }

    #[test]
    fn the_type_of_a_value_picks_the_block() {
        let number = read("when started\n  print [(5) as a string]\n").unwrap();
        assert!(kinds(&number).contains(&"zonk_number_as_string".to_owned()));
        let boolean = read("when started\n  print [(true) as a string]\n").unwrap();
        assert!(kinds(&boolean).contains(&"zonk_boolean_as_string".to_owned()));
        let joined = read("when started\n  print [\"a\" + \"b\"]\n").unwrap();
        assert!(kinds(&joined).contains(&"zonk_join".to_owned()));
        let sum = read("when started\n  print [1 + 2]\n").unwrap();
        assert!(kinds(&sum).contains(&"zonk_math".to_owned()));
        assert_eq!(
            fail("when started\n  wait [\"long\"] seconds\n"),
            (2, Problem::NoBlock),
            "a string doesn't fit a number's slot"
        );
    }

    #[test]
    fn a_reading_that_could_be_two_blocks_is_refused() {
        // Without brackets, 1 + 2 + 3 could add either pair first.
        assert_eq!(
            fail("when started\n  print [1 + 2 + 3]\n"),
            (1, Problem::TwoWays)
        );
        assert!(read("when started\n  print [(1 + 2) + 3]\n").is_ok());
    }

    #[test]
    fn variables_get_their_type_from_the_blocks_that_use_them() {
        let project =
            read("when started\n  set [name] to [\"Sam\"]\n  print [(name) + \"!\"]\n  change [score] by [1]\n")
                .unwrap();
        assert_eq!(
            project["variables"],
            json!([
                { "name": "name", "id": "variable:name", "type": "String" },
                { "name": "score", "id": "variable:score", "type": "Number" },
            ])
        );
        assert_eq!(
            fail("when started\n  set [x] to [\"a\"]\n  change [x] by [1]\n"),
            (1, Problem::TwoTypes)
        );
        let unknown = read("when started\n  print [x]\n").unwrap();
        assert_eq!(
            unknown["variables"][0]["type"], "Number",
            "numbers unless a block says"
        );
        assert_eq!(
            fail("when started\n  set [x] to [\"a\"]\n  print [x + 1]\n"),
            (3, Problem::NoBlock),
            "a string variable isn't a number"
        );
    }

    #[test]
    fn every_core_list_block_is_read_and_runs() {
        let sample = "when started
  set [scores] to [list of numbers [3] [1] [4]]
  add [5] to [scores]
  replace item [0] of [scores] with [9]
  delete item [1] of [scores]
  print (scores)
  print (item [2] of (scores))
  print (length of (scores))
  print ((scores) contains [4]?)
  print ((scores) is empty?)
  delete all of [scores]
  print ((scores) is empty?)
  print (empty list of strings)
";
        assert_eq!(
            printed(sample),
            ["[9, 4, 5]", "5", "3", "true", "false", "true", "[]"]
        );
        let project = read(sample).unwrap();
        assert_eq!(
            project["variables"],
            json!([{ "name": "scores", "id": "variable:scores", "type": "ListOfNumber" }])
        );
        let made = &project["blocks"]["blocks"][0]["next"]["block"]["inputs"]["VALUE"]["block"];
        assert_eq!(made["type"], "zonk_list");
        assert_eq!(made["fields"], json!({ "TYPE": "Number" }));
        assert_eq!(made["extraState"], json!({ "items": 3 }));
        assert_eq!(made["inputs"]["ITEM2"]["shadow"]["fields"]["NUM"], 4);
        let all = kinds(&project);
        for kind in [
            "zonk_list_add",
            "zonk_list_replace",
            "zonk_list_delete",
            "zonk_list_item",
            "zonk_list_length",
            "zonk_list_contains",
            "zonk_list_is_empty",
            "zonk_list_clear",
        ] {
            assert!(all.iter().any(|found| found == kind), "{kind}: {all:?}");
        }
    }

    #[test]
    fn every_block_that_works_with_lists_is_read_and_runs() {
        let sample = "when started
  set [scores] to [list of numbers [3] [1] [3]]
  set [more] to [list of numbers [7]]
  set [all] to ((scores) + (more))
  print (all)
  remove [3] from [all]
  print (all)
  insert [5] at [1] of [all]
  print (all)
  print (position of [7] in (all))
  print (last item of (all))
  print (random item of (more))
  print (scores)
";
        assert_eq!(
            printed(sample),
            [
                "[3, 1, 3, 7]",
                "[1, 7]",
                "[1, 5, 7]",
                "2",
                "7",
                "7",
                "[3, 1, 3]"
            ]
        );
        let project = read(sample).unwrap();
        let listed = |name: &str| json!({ "name": name, "id": format!("variable:{name}"), "type": "ListOfNumber" });
        assert_eq!(
            project["variables"],
            json!([listed("all"), listed("more"), listed("scores")])
        );
        let all = kinds(&project);
        for kind in [
            "zonk_list_join",
            "zonk_list_remove",
            "zonk_list_insert",
            "zonk_list_position",
            "zonk_list_last",
            "zonk_list_random",
        ] {
            assert!(all.iter().any(|found| found == kind), "{kind}: {all:?}");
        }
    }

    #[test]
    fn the_blocks_between_strings_and_lists_are_read_and_run() {
        let sample = "when started
  set [colors] to (split [\"red,green,blue\"] by [\",\"])
  print (colors)
  print (join (colors) with [\" and \"])
  print (letters of [\"hey\"])
  print (letter [1] of [\"hey\"])
  print (last item of (colors))
  print (join (numbers from [1] to [3]) with [\"-\"])
  print (length of (item [0] of (colors)))
";
        assert_eq!(
            printed(sample),
            [
                r#"["red", "green", "blue"]"#,
                "red and green and blue",
                r#"["h", "e", "y"]"#,
                "e",
                "blue",
                "1-2-3",
                "3"
            ]
        );
        let project = read(sample).unwrap();
        assert_eq!(
            project["variables"],
            json!([{ "name": "colors", "id": "variable:colors", "type": "ListOfString" }])
        );
        let all = kinds(&project);
        for kind in [
            "zonk_split",
            "zonk_list_to_string",
            "zonk_letters",
            "zonk_letter",
        ] {
            assert!(all.iter().any(|found| found == kind), "{kind}: {all:?}");
        }
    }

    #[test]
    fn the_number_list_tools_and_sort_and_reverse_are_read_and_run() {
        let sample = "when started
  set [scores] to [list of numbers [3] [1] [4]]
  print (sum of (scores))
  print (average of (scores))
  print (smallest of (scores))
  print (largest of (scores))
  print (sort (scores) [up])
  print (sort (scores) [down])
  print (reverse (scores))
  set [ordered] to (sort (scores) [up])
  print (item [0] of (ordered))
  set [names] to [list of strings [\"pear\"] [\"apple\"]]
  print (reverse (sort (names) [up]))
  print (scores)
";
        assert_eq!(
            printed(sample),
            [
                "8",
                "2.6666666666666665",
                "1",
                "4",
                "[1, 3, 4]",
                "[4, 3, 1]",
                "[4, 1, 3]",
                "1",
                r#"["pear", "apple"]"#,
                "[3, 1, 4]"
            ]
        );
        let project = read(sample).unwrap();
        let listed = |name: &str, kind: &str| json!({ "name": name, "id": format!("variable:{name}"), "type": kind });
        assert_eq!(
            project["variables"],
            json!([
                listed("names", "ListOfString"),
                listed("ordered", "ListOfNumber"),
                listed("scores", "ListOfNumber")
            ])
        );
        let all = kinds(&project);
        for kind in [
            "zonk_list_sum",
            "zonk_list_average",
            "zonk_list_smallest",
            "zonk_list_largest",
            "zonk_list_sort",
            "zonk_list_reverse",
        ] {
            assert!(all.iter().any(|found| found == kind), "{kind}: {all:?}");
        }
        // A list of strings has no sum.
        let strings =
            "when started\n  set [names] to [list of strings [\"a\"]]\n  print (sum of (names))\n";
        assert!(read(strings).is_err());
    }

    #[test]
    fn a_plus_between_two_variables_adds_numbers_or_joins_strings_or_lists() {
        // The words are the same, so the variables' types say which block it is, and a
        // variable set from the answer gets its type from that block.
        let sample = "when started
  set [total] to ((a) + (b))
  set [both] to ((first) + (second))
  set [greeting] to ((word) + (word))
  print (total)
  print (both)
  print (greeting)

when started
  set [a] to [1]
  set [b] to [2]
  set [word] to [\"ho\"]
  add [\"x\"] to [first]
  add [\"y\"] to [second]
";
        let project = read(sample).unwrap();
        let kind = |name: &str| {
            let variables = project["variables"].as_array().unwrap();
            let found = variables.iter().find(|variable| variable["name"] == name);
            found.unwrap()["type"].as_str().unwrap().to_owned()
        };
        assert_eq!(kind("total"), "Number");
        assert_eq!(kind("both"), "ListOfString");
        assert_eq!(kind("greeting"), "String");
        let all = kinds(&project);
        for kind in ["zonk_math", "zonk_join", "zonk_list_join"] {
            assert!(all.iter().any(|found| found == kind), "{kind}: {all:?}");
        }
    }

    #[test]
    fn lists_of_two_types_dont_join_and_a_wrong_item_isnt_removed() {
        for sample in [
            "when started\n  set [a] to [list of numbers [1]]\n  set [b] to [list of strings [\"x\"]]\n  print ((a) + (b))\n",
            "when started\n  set [a] to [list of numbers [1]]\n  remove [\"x\"] from [a]\n",
            "when started\n  set [a] to [list of numbers [1]]\n  insert [\"x\"] at [0] of [a]\n",
            "when started\n  set [a] to [list of numbers [1]]\n  print (position of [\"x\"] in (a))\n",
            "when started\n  set [a] to [list of numbers [1]]\n  set [n] to [0]\n  set [n] to (last item of (split [\"a\"] by [\",\"]))\n",
        ] {
            assert!(read(sample).is_err(), "{sample}");
        }
    }

    #[test]
    fn for_goes_through_a_list_and_through_numbers_with_a_step_or_without() {
        let sample = "when started
  for [i] in (numbers from [1] to [3])
    print (i)
  for [i] in (numbers from [0] to [10] by [5])
    print (i)
  set [words] to [list of strings [\"a\"] [\"b\"]]
  for [word] in (words)
    print (word)
";
        assert_eq!(printed(sample), ["1", "2", "3", "0", "5", "10", "a", "b"]);
        let project = read(sample).unwrap();
        // The loop's variable has the type of the list's items.
        assert_eq!(
            project["variables"],
            json!([
                { "name": "i", "id": "variable:i", "type": "Number" },
                { "name": "word", "id": "variable:word", "type": "String" },
                { "name": "words", "id": "variable:words", "type": "ListOfString" },
            ])
        );
        let first = &project["blocks"]["blocks"][0]["next"]["block"];
        assert_eq!(first["type"], "zonk_for");
        // The variable is a block in the loop's first space.
        let named = &first["inputs"]["VAR"]["block"];
        assert_eq!(named["type"], "variables_get");
        assert_eq!(named["fields"]["VAR"], json!({ "id": "variable:i" }));
        assert!(first.get("fields").is_none(), "{first}");
        let count = &first["inputs"]["LIST"]["block"];
        assert_eq!(count["type"], "zonk_numbers");
        assert_eq!(count["extraState"], json!({ "by": false }));
        assert!(count["inputs"].get("BY").is_none());
        let second = &first["next"]["block"]["inputs"]["LIST"]["block"];
        assert_eq!(second["extraState"], json!({ "by": true }));
        assert_eq!(second["inputs"]["BY"]["shadow"]["fields"]["NUM"], 5);
    }

    #[test]
    fn a_for_takes_only_a_variable_in_its_first_space() {
        // Written as the block it is, or as a name: both mean the variable.
        let round = "when started\n  for (i) in (numbers from [1] to [2])\n    print (i)\n";
        assert_eq!(printed(round), ["1", "2"]);
        for wrong in ["[3]", "((i) + [1])", "[\"i\"]"] {
            let sample = format!(
                "when started\n  set [i] to [0]\n  for {wrong} in (numbers from [1] to [2])\n    print (i)\n"
            );
            assert!(read(&sample).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_list_variable_gets_its_type_from_what_is_added_to_it() {
        let sample = "when started\n  add [\"hi\"] to [names]\n  add [\"yo\"] to [names]\n  print (length of (names))\n  print (item [1] of (names))\n";
        assert_eq!(printed(sample), ["2", "yo"]);
        assert_eq!(
            read(sample).unwrap()["variables"],
            json!([{ "name": "names", "id": "variable:names", "type": "ListOfString" }])
        );
        // What is added can be a variable, whose type is learned first.
        let chained = "when started\n  set [level] to [7]\n  add (level) to [levels]\n  for [each] in (levels)\n    print (each)\n";
        assert_eq!(printed(chained), ["7"]);
        assert_eq!(
            read(chained).unwrap()["variables"],
            json!([
                { "name": "each", "id": "variable:each", "type": "Number" },
                { "name": "level", "id": "variable:level", "type": "Number" },
                { "name": "levels", "id": "variable:levels", "type": "ListOfNumber" },
            ])
        );
    }

    #[test]
    fn a_function_takes_a_list_and_gives_one_back() {
        let sample = "function total (readings: list of numbers) gives number
  set [sum] to [0]
  for [reading] in (readings)
    change [sum] by (reading)
  return (sum)
function twice (a: number) gives list of numbers
  return (list of numbers (a) (a))
when started
  print (call total readings [list of numbers [1] [2] [3]])
  print (call twice a [7])
";
        assert_eq!(printed(sample), ["6", "[7, 7]"]);
        let project = read(sample).unwrap();
        assert_eq!(
            project["zonk_functions"],
            json!([
                { "id": "function:total", "name": "total", "gives": "Number", "inputs": [
                    { "id": "input:total:readings", "name": "readings", "type": "ListOfNumber" },
                ] },
                { "id": "function:twice", "name": "twice", "gives": "ListOfNumber", "inputs": [
                    { "id": "input:twice:a", "name": "a", "type": "Number" },
                ] },
            ])
        );
        // A type that isn't one, or words after "gives" that aren't a type, aren't a function.
        for wrong in [
            "function f (a: list of lists)\n",
            "function f (a: number) gives list of\n",
            "function f (a: number) gives list of [numbers]\n",
        ] {
            assert_eq!(fail(wrong), (1, Problem::NoBlock), "{wrong}");
        }
    }

    #[test]
    fn a_list_with_the_wrong_items_or_used_as_two_types_is_refused() {
        // An item of another type.
        assert_eq!(
            fail("when started\n  set [x] to [list of numbers [1] [\"a\"]]\n"),
            (2, Problem::NoBlock)
        );
        assert_eq!(
            fail("when started\n  set [x] to [list of numbers [1]]\n  add [\"a\"] to [x]\n"),
            (1, Problem::TwoTypes),
            "what is added says the list is of strings, and what it is set to, of numbers"
        );
        assert_eq!(
            fail("when started\n  print ((list of strings [\"a\"]) contains [1]?)\n"),
            (2, Problem::NoBlock)
        );
        // One list used as two types.
        assert_eq!(
            fail("when started\n  add [1] to [x]\n  add [\"a\"] to [x]\n"),
            (1, Problem::TwoTypes)
        );
        // A loop's variable that is something else too.
        assert_eq!(
            fail(
                "when started\n  set [n] to [1]\n  for [n] in (list of strings [\"a\"])\n    print (n)\n"
            ),
            (1, Problem::TwoTypes)
        );
        // Something that isn't a list where one goes.
        assert_eq!(
            fail("when started\n  print (length of [5])\n"),
            (2, Problem::NoBlock)
        );
        assert_eq!(
            fail("when started\n  for [i] in [5]\n    print (i)\n"),
            (2, Problem::NoBlock)
        );
        // More items than a sample's list can have.
        let mut long = "when started\n  print (list of numbers".to_owned();
        for number in 0..=MOST_SAMPLE_ITEMS {
            long.push_str(&format!(" [{number}]"));
        }
        long.push_str(")\n");
        assert_eq!(fail(&long), (2, Problem::NoBlock));
        let most = long.replacen(" [0]", "", 1);
        assert!(read(&most).is_ok());
    }

    #[test]
    fn a_sign_right_after_a_slot_is_a_word_of_the_block() {
        let definition = json!({
            "type": "has", "message0": "%1 contains %2?", "output": "Boolean",
            "args0": [
                { "type": "input_value", "name": "LIST", "check": ["ListOfNumber", "ListOfString", "ListOfBoolean"] },
                { "type": "input_value", "name": "ITEM" },
            ],
        });
        let template = Template::from_definition(&definition).unwrap();
        let slot = |name: &str, slot: Slot| Part::Slot {
            name: name.to_owned(),
            slot,
        };
        assert_eq!(
            template.rows[0].parts,
            [
                slot("LIST", Slot::AnyList),
                Part::Word("contains".to_owned()),
                slot("ITEM", Slot::Value(None)),
                Part::Word("?".to_owned()),
            ]
        );
        // A slot that takes a list and something else too takes anything.
        let mixed = json!({
            "type": "mixed", "message0": "%1", "output": "Number",
            "args0": [{ "type": "input_value", "name": "A", "check": ["ListOfNumber", "Number"] }],
        });
        let template = Template::from_definition(&mixed).unwrap();
        assert_eq!(template.rows[0].parts, [slot("A", Slot::Value(None))]);
    }

    #[test]
    fn each_type_has_its_words_and_a_list_has_items() {
        assert_eq!(Type::word("list of strings"), Some(Type::ListOfString));
        assert_eq!(Type::named("ListOfBoolean"), Some(Type::ListOfBoolean));
        assert_eq!(Type::word("list"), None);
        assert_eq!(Type::Number.list(), Some(Type::ListOfNumber));
        assert_eq!(Type::ListOfNumber.list(), None, "no lists of lists");
        assert_eq!(Type::ListOfString.item(), Some(Type::String));
        assert_eq!(Type::String.item(), None);
        assert!(Slot::AnyList.takes(None) && Slot::AnyList.takes(Some(Type::ListOfBoolean)));
        assert!(!Slot::AnyList.takes(Some(Type::Boolean)));
        assert!(
            !Slot::Number.takes(Some(Type::Number)),
            "not a slot for a block"
        );
    }

    #[test]
    fn messages_and_tunes_are_listed_with_the_project() {
        let project = read(
            "when started\n  broadcast [game over]\nwhen I receive [game over]\n  play tune [intro] on [D5]\n",
        )
        .unwrap();
        assert_eq!(project["blocks"]["blocks"].as_array().unwrap().len(), 2);
        assert_eq!(
            project["variables"],
            json!([{ "name": "game over", "id": "message:game over", "type": "message" }])
        );
        assert_eq!(
            project["zonk_tunes"],
            json!([{ "id": "intro", "name": "intro", "notes": "" }])
        );
        assert!(
            read("when started\n  print [1]\n")
                .unwrap()
                .get("zonk_tunes")
                .is_none()
        );
    }

    #[test]
    fn blocks_without_an_event_are_a_stack_of_their_own() {
        let project =
            read("wait [1] seconds\nwait [2] seconds\nwhen started\n  wait [3] seconds\n").unwrap();
        let stacks = project["blocks"]["blocks"].as_array().unwrap();
        assert_eq!(stacks.len(), 2);
        assert_eq!(stacks[0]["type"], "zonk_wait");
        assert_eq!(stacks[0]["next"]["block"]["type"], "zonk_wait");
        assert_eq!(stacks[1]["type"], "zonk_when_started");
    }

    #[test]
    fn every_block_has_its_own_id() {
        let project = read("when started\n  wait [1] seconds\n  print [1 + 2]\n").unwrap();
        let text = project.to_string();
        for id in ["b1", "b2", "b3", "b4", "b5", "b6", "b7"] {
            assert_eq!(
                text.matches(&format!(r#""id":"{id}""#)).count(),
                1,
                "{id} in {text}"
            );
        }
        assert!(!text.contains(r#""id":"b8""#), "{text}");
    }

    #[test]
    fn choices_are_written_as_people_see_them_or_as_they_are_saved() {
        let shown = read("when started\n  play note [C♯5] for [1] seconds on [D5]\n").unwrap();
        let saved = read("when started\n  play note [C#5] for [1] seconds on [D5]\n").unwrap();
        assert_eq!(shown, saved);
        assert_eq!(
            shown["blocks"]["blocks"][0]["next"]["block"]["fields"]["NOTE"],
            "C#5"
        );
    }

    #[test]
    fn a_problem_says_its_line() {
        let why = Unreadable {
            line: 3,
            problem: Problem::TwoWays,
        };
        assert_eq!(
            why.to_string(),
            "line 3: it can be read as blocks in more than one way"
        );
        for problem in [
            Problem::Unclosed,
            Problem::Indent,
            Problem::NoBlock,
            Problem::TwoWays,
            Problem::TwoTypes,
        ] {
            let words = Unreadable { line: 1, problem }.to_string();
            assert!(words.starts_with("line 1: ") && words.len() > 12, "{words}");
        }
    }

    #[test]
    fn numbers_are_saved_as_the_editor_saves_them() {
        assert_eq!(number("2"), Some(json!(2)));
        assert_eq!(number("-0.5"), Some(json!(-0.5)));
        assert_eq!(number("ten"), None);
        assert_eq!(number("inf"), None);
    }

    #[test]
    fn a_block_whose_slot_text_cant_write_is_left_out() {
        let odd = json!({ "type": "odd", "message0": "odd %1", "args0": [{ "type": "field_colour", "name": "C" }] });
        assert_eq!(Template::from_definition(&odd), None);
        let samples = Samples::new(&[odd]);
        assert!(
            samples
                .templates
                .iter()
                .all(|template| template.kind != "odd")
        );
    }
}
