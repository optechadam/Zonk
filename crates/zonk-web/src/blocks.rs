//! The blocks the editor offers, in the form Blockly reads. Module blocks come from their files.

use serde_json::{Map, Value as Json, json};
use zonk_board::Sockets;
use zonk_engine::{
    self as engine, BooleanChoice, BuiltIn, CompareChoice, Drawer, InputKind, Item, LoopChoice,
    MathChoice, Pattern, Pick, Slot, SortChoice, StartBlock, StepBlock, StopChoice, Takes, Type,
    ValueBlock, Watch, When,
};
use zonk_modules::{BlockText, Module, Modules, Piece};

/// The drawers that start with a button, and its words and what it does in the editor.
const BUTTONS: [(Drawer, &str, &str); 2] = [
    (Drawer::Variables, "New variable", "zonk_new_variable"),
    (Drawer::Functions, "Make a function", "zonk_new_function"),
];
const NOTES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

/// How a block fits with others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// Starts a stack.
    Event,
    /// Goes in a stack.
    Step,
    /// Gives a value of this type.
    Gives(Kind),
}

/// The type of a value, as Blockly names it in checks. Zonk's renderer gives each its own shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Number,
    String,
    Boolean,
    /// A list, of one of the three item types.
    List(Item),
    /// Any type: a variable's block takes the type of its variable, and the log writes anything.
    Any,
}

impl From<Type> for Kind {
    fn from(kind: Type) -> Self {
        match kind {
            Type::Number => Self::Number,
            Type::String => Self::String,
            Type::Boolean => Self::Boolean,
            Type::List(item) => Self::List(item),
        }
    }
}

impl From<engine::Shape> for Shape {
    fn from(shape: engine::Shape) -> Self {
        match shape {
            engine::Shape::Event => Self::Event,
            engine::Shape::Step => Self::Step,
            engine::Shape::Gives(kind) => Self::Gives(Kind::from(kind)),
            engine::Shape::GivesNamed => Self::Gives(Kind::Any),
        }
    }
}

impl Kind {
    fn check(self) -> Json {
        match self {
            Self::Number => json!("Number"),
            Self::String => json!("String"),
            Self::Boolean => json!("Boolean"),
            Self::List(item) => json!(Type::List(item).check()),
            Self::Any => Json::Null,
        }
    }
}

/// One block: how it looks, and how it starts out in its drawer.
#[derive(Debug, Clone, PartialEq)]
struct Offer {
    definition: Json,
    drawer: Option<Drawer>,
    start: Json,
}

/// Where a heading goes in a drawer: before the first block of this type.
const LABELS: [(&str, &str); 4] = [
    ("zonk_join", "Strings"),
    ("zonk_list_join", "More with lists"),
    ("zonk_split", "Strings and lists"),
    ("zonk_list_sum", "Number lists and order"),
];

/// Everything the editor needs to know about blocks.
pub fn editor_blocks(modules: &Modules, sockets: &Sockets) -> Json {
    let mut offers = built_in();
    for module in modules.modules() {
        offers.extend(
            module
                .blocks()
                .iter()
                .map(|block| module_block(module, block, module.sockets().names(sockets))),
        );
    }
    let drawers = Drawer::ALL.into_iter().filter_map(|drawer| {
        let (name, id) = (drawer.title(), drawer.id());
        let new = BUTTONS
            .iter()
            .find(|(with, _, _)| *with == drawer)
            .map(|(_, text, key)| json!({ "kind": "button", "text": text, "callbackkey": key }));
        let blocks = offers.iter().filter(|offer| offer.drawer == Some(drawer));
        let blocks = blocks.flat_map(|offer| {
            let kind = offer.start.get("type");
            let label = LABELS
                .iter()
                .find(|(label_kind, _)| kind == Some(&json!(label_kind)));
            let label = label.map(|(_, text)| json!({ "kind": "label", "text": text }));
            label.into_iter().chain([offer.start.clone()])
        });
        let inside: Vec<Json> = new.into_iter().chain(blocks).collect();
        (!inside.is_empty()).then(|| {
            json!({
                "kind": "category",
                "name": name,
                // The page finds a drawer by this, not by its title.
                "toolboxitemid": format!("drawer-{id}"),
                "categorystyle": format!("{id}_category"),
                "cssconfig": {
                    "icon": format!("blocklyToolboxCategoryIcon zonk-drawer-icon zonk-icon-{id}"),
                },
                "contents": inside,
            })
        })
    });
    let drawers: Vec<Json> = drawers.collect();
    let mut definitions: Vec<&Json> = offers
        .iter()
        .map(|offer| &offer.definition)
        .filter(|definition| !definition.is_null())
        .collect();
    // A block with several signs is offered once for each, and defined once.
    definitions.dedup();
    json!({
        "blocks": definitions,
        "toolbox": { "kind": "categoryToolbox", "contents": drawers },
        "notes": note_names(),
        "modules": modules.modules().iter().map(|module| json!({
            "id": module.id(),
            "name": module.name(),
            "tested": module.tested(),
        })).collect::<Vec<_>>(),
    })
}

fn built_in() -> Vec<Offer> {
    let mut offers = events();
    offers.extend(control());
    offers.extend(math());
    offers.extend(strings());
    offers.extend(logic());
    offers.extend(variables());
    offers.extend(lists());
    offers.push(listed(
        ValueBlock::Timer,
        Some(Drawer::Sensors),
        "timer",
        vec![],
        "Seconds since the project started or the timer was reset.",
    ));
    offers.push(listed(
        StepBlock::ResetTimer,
        Some(Drawer::Sensors),
        "reset timer",
        vec![],
        "Sets the timer back to 0.",
    ));
    offers.push(with_numbers(
        listed(
            StepBlock::SetTempo,
            Some(Drawer::Sound),
            "set tempo to %1 beats per minute",
            vec![value("TEMPO")],
            "How fast tunes play. It doesn't change \"play note\".",
        ),
        &[("TEMPO", 120.0)],
    ));
    offers.push(with_numbers(
        listed(
            StepBlock::SetMorseDot,
            Some(Drawer::Sound),
            "set Morse dot to %1 seconds",
            vec![value("SECONDS")],
            "How long a Morse code dot lasts. A dash is three times as long.",
        ),
        &[("SECONDS", 0.15)],
    ));
    // These are only used inside other blocks, so they have no drawer.
    for (kind, field) in [
        (
            ValueBlock::Number,
            json!({ "type": "field_number", "name": "NUM", "value": 0 }),
        ),
        (
            ValueBlock::Text,
            json!({ "type": "field_input", "name": "TEXT", "text": "" }),
        ),
    ] {
        let mut made = listed(kind, None, "%1", vec![field], "");
        set(&mut made.definition, "style", "math_blocks".into());
        offers.push(made);
    }
    offers
}

fn events() -> Vec<Offer> {
    vec![
        listed(
            StartBlock::WhenStarted,
            Some(Drawer::Events),
            "when started",
            vec![],
            "Runs the blocks below when you press ZONK!, or when the Pi turns on.",
        ),
        listed(
            StartBlock::WhenReceived,
            Some(Drawer::Events),
            "when I receive %1",
            vec![message()],
            "Runs the blocks below when another stack broadcasts this message.",
        ),
        listed(
            StepBlock::Broadcast,
            Some(Drawer::Events),
            "broadcast %1",
            vec![message()],
            "Starts every \"when I receive\" stack with this message.",
        ),
        listed(
            StepBlock::BroadcastWait,
            Some(Drawer::Events),
            "broadcast %1 and wait",
            vec![message()],
            "Starts every stack with this message, and waits until they are done.",
        ),
    ]
}

fn control() -> Vec<Offer> {
    let step = |kind, words, slots, tip| listed(kind, Some(Drawer::Control), words, slots, tip);
    let repeat_while_until = step(
        StepBlock::RepeatWhileUntil,
        "repeat %1 %2 %3 %4",
        vec![
            picks(|mode| match mode {
                LoopChoice::While => "while",
                LoopChoice::Until => "until",
            }),
            value("CONDITION"),
            new_line(),
            inside("DO"),
        ],
        "Runs the blocks inside again and again, while this is true or until it is. \
         It checks before each time.",
    );
    let mut offers = vec![
        with_numbers(
            step(
                StepBlock::Wait,
                "wait %1 seconds",
                vec![value("SECONDS")],
                "Waits before going on. Other stacks keep going.",
            ),
            &[("SECONDS", 1.0)],
        ),
        with_numbers(
            step(
                StepBlock::Repeat,
                "repeat %1 %2 %3",
                vec![value("TIMES"), new_line(), inside("DO")],
                "Runs the blocks inside this many times.",
            ),
            &[("TIMES", 10.0)],
        ),
        with_extension(
            step(
                StepBlock::For,
                "for %1 in %2 %3 %4",
                vec![value("VAR"), value("LIST"), new_line(), inside("DO")],
                "Runs the blocks inside once for each item of the list, in order, with the \
                 variable set to that item. Drop a variable in the first space and a list in \
                 the second. The variable has the type of the list's items.",
            ),
            "zonk_for",
        ),
        step(
            StepBlock::Forever,
            "forever %1 %2",
            vec![new_line(), inside("DO")],
            "Runs the blocks inside again and again, until the project stops or a \
             \"stop this loop\" inside it.",
        ),
        // One "if": "+" adds an else if, and "+ else" adds the else.
        drawn_by_page(StepBlock::If, Drawer::Control, json!({})),
        drawn_by_page(
            StepBlock::Switch,
            Drawer::Control,
            json!({
                "extraState": { "cases": 1, "default": false, "type": "Number" },
                "inputs": { "VALUE": { "shadow": { "type": "zonk_number", "fields": { "NUM": 1 } } } },
            }),
        ),
        step(
            StepBlock::WaitUntil,
            "wait until %1",
            vec![value("CONDITION")],
            "Waits until this is true.",
        ),
    ];
    offers.extend(one_for_each(&repeat_while_until, "MODE"));
    offers.push(step(
        StepBlock::Stop,
        "stop %1",
        vec![picks(|what| match what {
            StopChoice::This => "this stack",
            StopChoice::Loop => "this loop",
            StopChoice::Others => "other stacks",
            StopChoice::All => "everything",
        })],
        "Stops this stack, the loop it is in, the other stacks, or the whole project. \
         This loop means the closest loop around it.",
    ));
    offers
}

fn math() -> Vec<Offer> {
    let gives = |kind, words, slots, tip| listed(kind, Some(Drawer::Operators), words, slots, tip);
    let pair = [("A", 0.0), ("B", 0.0)];
    let mut offers = Vec::new();
    let sums = picks(|sign| match sign {
        MathChoice::Plus => "+",
        MathChoice::Minus => "−",
        MathChoice::Times => "×",
        MathChoice::Divide => "÷",
    });
    let sum = gives(
        ValueBlock::Math,
        "%1 %2 %3",
        vec![value("A"), sums, value("B")],
        "Does a sum with two numbers. Pick the sign from the list.",
    );
    // One of it, at +: the dropdown picks the sign, as with compare in the Logic drawer.
    offers.push(with_numbers(sum, &pair));
    offers.push(with_numbers(
        gives(
            ValueBlock::Remainder,
            "remainder of %1 ÷ %2",
            vec![value("A"), value("B")],
            "What is left over after dividing. 7 ÷ 3 leaves 1.",
        ),
        &pair,
    ));
    offers.push(with_numbers(
        gives(
            ValueBlock::WholePart,
            "whole part of %1 ÷ %2",
            vec![value("A"), value("B")],
            "How many whole times the second number fits in the first, rounded down. 7 ÷ 2 gives 3, \
             and the remainder block gives the 1 left over.",
        ),
        &pair,
    ));
    offers.push(with_numbers(
        gives(
            ValueBlock::Round,
            "round %1",
            vec![value("NUMBER")],
            "The nearest whole number.",
        ),
        &[("NUMBER", 0.0)],
    ));
    offers.push(with_numbers(
        gives(
            ValueBlock::Random,
            "random number from %1 to %2",
            vec![value("FROM"), value("TO")],
            "A surprise number. Both ends are included.",
        ),
        &[("FROM", 1.0), ("TO", 10.0)],
    ));
    let string = |kind, words, slots, tip| listed(kind, Some(Drawer::Operators), words, slots, tip);
    offers.push(with_numbers(
        string(
            ValueBlock::NumberAsString,
            "%1 as a string",
            vec![value("NUMBER")],
            "Writes this number as a string, such as \"2.5\".",
        ),
        &[("NUMBER", 0.0)],
    ));
    offers.push(with_numbers(
        string(
            ValueBlock::Format,
            "format %1 with %2 decimal places",
            vec![value("NUMBER"), value("PLACES")],
            "Writes this number as a string, rounded to this many places after the point.",
        ),
        &[("NUMBER", 2.675), ("PLACES", 2.0)],
    ));
    offers
}

/// The string blocks that work like math. They go in the Operators drawer, under their own
/// heading. The ones that give true or false are in [`logic`].
fn strings() -> Vec<Offer> {
    let gives = |kind, words, slots, tip| listed(kind, Some(Drawer::Operators), words, slots, tip);
    vec![
        with_strings(
            gives(
                ValueBlock::Join,
                "%1 + %2",
                vec![value("A"), value("B")],
                "Joins two strings into one: \"ice\" + \"cream\" is \"icecream\".",
            ),
            &[("A", "ice"), ("B", "cream")],
        ),
        with_numbers(
            with_strings(
                gives(
                    ValueBlock::StringTimes,
                    "%1 × %2",
                    vec![value("TEXT"), value("TIMES")],
                    "This string, this many times in a row: \"ha\" × 3 is \"hahaha\".",
                ),
                &[("TEXT", "ha")],
            ),
            &[("TIMES", 3.0)],
        ),
        with_strings(
            gives(
                ValueBlock::Length,
                "length of %1",
                vec![value("TEXT")],
                "How many letters, digits, spaces and symbols this string has.",
            ),
            &[("TEXT", "hello")],
        ),
        with_strings(
            with_numbers(
                gives(
                    ValueBlock::Letter,
                    "letter %1 of %2",
                    vec![value("INDEX"), value("TEXT")],
                    "The letter at this position. Positions count from 0, so the first letter \
                     is letter 0.",
                ),
                &[("INDEX", 0.0)],
            ),
            &[("TEXT", "hello")],
        ),
        with_strings(
            gives(
                ValueBlock::Lowercase,
                "%1 in lowercase",
                vec![value("TEXT")],
                "This string with no capitals. Use it to compare without capitals.",
            ),
            &[("TEXT", "Hello")],
        ),
        with_strings(
            gives(
                ValueBlock::AsNumber,
                "%1 as a number",
                vec![value("TEXT")],
                "The number written in this string. Stops if it isn't a number.",
            ),
            &[("TEXT", "42")],
        ),
    ]
}

fn logic() -> Vec<Offer> {
    let gives = |kind, words, slots, tip| listed(kind, Some(Drawer::Logic), words, slots, tip);
    // One of each: the dropdown picks true or false, and the sign.
    let mut offers = vec![gives(
        ValueBlock::Boolean,
        "%1",
        vec![picks(|value| match value {
            BooleanChoice::True => "true",
            BooleanChoice::False => "false",
        })],
        "True or false.",
    )];
    let signs = picks(|sign| match sign {
        CompareChoice::Less => "<",
        CompareChoice::LessOrEqual => "≤",
        CompareChoice::Equal => "=",
        CompareChoice::NotEqual => "≠",
        CompareChoice::MoreOrEqual => "≥",
        CompareChoice::More => ">",
    });
    let mut compare = gives(
        ValueBlock::Compare,
        "%1 %2 %3",
        vec![value("A"), signs, value("B")],
        "Compares two values of the same type. Strings go in dictionary order, and capitals count.",
    );
    set(
        &mut compare.definition,
        "extensions",
        json!(["zonk_same_type"]),
    );
    offers.push(with_numbers(compare, &[("A", 0.0), ("B", 0.0)]));
    offers.push(gives(
        ValueBlock::And,
        "%1 and %2",
        vec![value("A"), value("B")],
        "True if both of these are true.",
    ));
    offers.push(gives(
        ValueBlock::Or,
        "%1 or %2",
        vec![value("A"), value("B")],
        "True if at least one of these is true.",
    ));
    offers.push(gives(
        ValueBlock::Not,
        "not %1",
        vec![value("A")],
        "True if this is false.",
    ));
    offers.push(with_strings(
        gives(
            ValueBlock::Contains,
            "%1 contains %2",
            vec![value("TEXT"), value("PART")],
            "True if the second string is inside the first. Capitals count.",
        ),
        &[("TEXT", "butterfly"), ("PART", "fly")],
    ));
    offers.push(with_strings(
        gives(
            ValueBlock::IsNumber,
            "is %1 a number?",
            vec![value("TEXT")],
            "True if this string is a number that \"as a number\" can read.",
        ),
        &[("TEXT", "42")],
    ));
    offers.push(with_shadow(
        listed(
            ValueBlock::BooleanAsString,
            Some(Drawer::Logic),
            "%1 as a string",
            vec![value("VALUE")],
            "Writes this boolean as a string: \"true\" or \"false\".",
        ),
        "VALUE",
        &json!({ "type": "zonk_boolean", "fields": { "BOOL": "true" } }),
    ));
    offers
}

/// The types that aren't lists, as Blockly's checks name them.
const SIMPLE_TYPES: [&str; 3] = ["Number", "String", "Boolean"];

/// The three list types, as Blockly's checks name them.
fn list_types() -> [&'static str; 3] {
    Item::ALL.map(|item| Type::List(item).check())
}

/// A menu of the variables of these types. Messages are kept as variables too, so the list
/// names the types it wants. The editor shows the variables that exist.
fn variable(types: &[&str], first: &str) -> Json {
    json!({
        "type": "field_zonk_variable", "name": "VAR",
        "variableTypes": types, "defaultType": first,
    })
}

/// A menu of the list variables.
fn list_variable() -> Json {
    let types = list_types();
    variable(&types, types[0])
}

/// A block the page's script finishes, with this extension of Blockly's.
fn with_extension(mut offer: Offer, extension: &str) -> Offer {
    set(&mut offer.definition, "extensions", json!([extension]));
    offer
}

/// A "numbers from … to …" block as it starts in a drawer.
fn counting(from: f64, to: f64) -> Json {
    let number =
        |value: f64| json!({ "shadow": { "type": "zonk_number", "fields": { "NUM": value } } });
    json!({ "type": ValueBlock::Numbers.kind(), "inputs": { "FROM": number(from), "TO": number(to) } })
}

impl Offer {
    /// Starts with a real block in one of its spaces, which a student can take out. A space
    /// for a list has no typing box, so this is how a block that reads a list comes out of
    /// its drawer ready to run.
    fn starting_with(mut self, slot: &str, block: &Json) -> Self {
        if let Some(start) = self.start.as_object_mut() {
            let inputs = start
                .entry("inputs")
                .or_insert_with(|| Json::Object(Map::new()));
            set(inputs, slot, json!({ "block": block }));
        }
        self
    }
}

/// A list of numbers, with a typing box for each of these. The block's menu changes what it
/// holds.
fn number_list(values: &[f64]) -> Offer {
    let inputs: Map<String, Json> = values
        .iter()
        .enumerate()
        .map(|(place, value)| {
            let typed = json!({ "type": "zonk_number", "fields": { "NUM": value } });
            (format!("ITEM{place}"), json!({ "shadow": typed }))
        })
        .collect();
    let settings = json!({
        "fields": { "TYPE": Item::Number.kind().check() },
        "extraState": { "items": values.len() },
        "inputs": inputs,
    });
    drawn_by_page(ValueBlock::List, Drawer::Lists, settings)
}

/// The Lists drawer. The page's script gives each item's space the type of the list beside it.
fn lists() -> Vec<Offer> {
    fn block(kind: impl Into<BuiltIn>, words: &str, slots: Vec<Json>, tip: &str) -> Offer {
        let offer = listed(kind, Some(Drawer::Lists), words, slots, tip);
        with_extension(offer, "zonk_list_items")
    }
    let first = [("INDEX", 0.0)];
    // An item's space starts as a number. The page changes it to fit the list.
    let item = [("ITEM", 0.0)];
    let both = [first, item].concat();
    // The list block comes with one space. "+" adds more, and its menu picks what it holds.
    let mut offers = vec![number_list(&[0.0])];
    // A block that reads a list starts with this one. The page puts a list variable there
    // instead, once there is one.
    let mut example = number_list(&[1.0, 2.0, 3.0]).start;
    if let Some(block) = example.as_object_mut() {
        block.remove("kind");
    }
    let reads = |offer: Offer| offer.starting_with("LIST", &example);
    offers.extend([
        with_numbers(
            block(
                StepBlock::ListAdd,
                "add %1 to %2",
                vec![value("ITEM"), list_variable()],
                "Adds this to the end of the list. A list holds 1,000 items at most.",
            ),
            &item,
        ),
        reads(with_numbers(
            block(
                ValueBlock::ListItem,
                "item %1 of %2",
                vec![value("INDEX"), value("LIST")],
                "The item at this position. Positions count from 0, so the first item is item 0.",
            ),
            &first,
        )),
        with_numbers(
            block(
                StepBlock::ListReplace,
                "replace item %1 of %2 with %3",
                vec![value("INDEX"), list_variable(), value("ITEM")],
                "Puts this in the list in place of the item at this position. Positions count \
                 from 0.",
            ),
            &both,
        ),
        with_numbers(
            block(
                StepBlock::ListDelete,
                "delete item %1 of %2",
                vec![value("INDEX"), list_variable()],
                "Takes the item at this position out of the list. The items after it move up \
                 one. Positions count from 0.",
            ),
            &first,
        ),
        block(
            StepBlock::ListClear,
            "delete all of %1",
            vec![list_variable()],
            "Takes every item out of the list, so it is empty.",
        ),
        reads(block(
            ValueBlock::ListLength,
            "length of %1",
            vec![value("LIST")],
            "How many items the list has.",
        )),
        reads(block(
            ValueBlock::ListIsEmpty,
            "%1 is empty?",
            vec![value("LIST")],
            "True if the list has no items.",
        )),
        reads(with_numbers(
            block(
                ValueBlock::ListContains,
                "%1 contains %2?",
                vec![value("LIST"), value("ITEM")],
                "True if this is one of the list's items.",
            ),
            &item,
        )),
    ]);
    // "numbers from" stays with the blocks every list project uses, above the headings.
    let mut numbers = counting(0.0, 9.0);
    if let Some(numbers) = numbers.as_object_mut() {
        numbers.remove("type");
    }
    offers.push(drawn_by_page(ValueBlock::Numbers, Drawer::Lists, numbers));
    let plain = |kind, words, slots, tip| listed(kind, Some(Drawer::Lists), words, slots, tip);
    offers.extend([
        with_extension(
            plain(
                ValueBlock::ListJoin,
                "%1 + %2",
                vec![value("A"), value("B")],
                "A new list with the items of the first list, then the items of the second. \
                 Both lists must hold the same type.",
            ),
            "zonk_list_join",
        ),
        with_numbers(
            block(
                StepBlock::ListRemove,
                "remove %1 from %2",
                vec![value("ITEM"), list_variable()],
                "Takes every item equal to this out of the list. If there is none, nothing \
                 changes.",
            ),
            &item,
        ),
        with_numbers(
            block(
                StepBlock::ListInsert,
                "insert %1 at %2 of %3",
                vec![value("ITEM"), value("INDEX"), list_variable()],
                "Puts this in the list at this position, and moves the items from there on up \
                 one. Positions count from 0.",
            ),
            &both,
        ),
        reads(with_numbers(
            block(
                ValueBlock::ListPosition,
                "position of %1 in %2",
                vec![value("ITEM"), value("LIST")],
                "Where this comes first in the list, counting from 0. Check with contains \
                 first, because looking for something that isn't there stops the stack.",
            ),
            &item,
        )),
        reads(block(
            ValueBlock::ListLast,
            "last item of %1",
            vec![value("LIST")],
            "The item at the end of the list. The list can't be empty.",
        )),
        reads(block(
            ValueBlock::ListRandom,
            "random item of %1",
            vec![value("LIST")],
            "One item of the list, picked by chance. The list can't be empty.",
        )),
        with_strings(
            plain(
                ValueBlock::Split,
                "split %1 by %2",
                vec![value("TEXT"), value("BY")],
                "Cuts the string at each place the second string comes, and gives the pieces \
                 as a list of strings.",
            ),
            &[("TEXT", "red,green,blue"), ("BY", ",")],
        ),
        with_strings(
            reads(plain(
                ValueBlock::ListToString,
                "join %1 with %2",
                vec![value("LIST"), value("WITH")],
                "One string with every item of the list, and the second string between each \
                 two.",
            )),
            &[("WITH", ", ")],
        ),
        with_strings(
            plain(
                ValueBlock::Letters,
                "letters of %1",
                vec![value("TEXT")],
                "Each letter of the string, as a list of strings.",
            ),
            &[("TEXT", "hello")],
        ),
    ]);
    let tool = |kind, words, tip| reads(plain(kind, words, vec![value("LIST")], tip));
    offers.extend([
        tool(
            ValueBlock::ListSum,
            "sum of %1",
            "All the numbers in the list added up. An empty list gives 0.",
        ),
        tool(
            ValueBlock::ListAverage,
            "average of %1",
            "The sum of the list's numbers divided by how many there are. The list can't be \
             empty.",
        ),
        tool(
            ValueBlock::ListSmallest,
            "smallest of %1",
            "The smallest number in the list. The list can't be empty.",
        ),
        tool(
            ValueBlock::ListLargest,
            "largest of %1",
            "The largest number in the list. The list can't be empty.",
        ),
        with_extension(
            reads(plain(
                ValueBlock::ListSort,
                "sort %1 %2",
                vec![
                    value("LIST"),
                    picks(|order| match order {
                        SortChoice::Up => "up",
                        SortChoice::Down => "down",
                    }),
                ],
                "A new list with the items in order. Up puts the smallest first, and down the \
                 largest. Strings go in dictionary order, with capitals first. The list you \
                 give it stays as it was.",
            )),
            "zonk_list_sort",
        ),
        with_extension(
            reads(plain(
                ValueBlock::ListReverse,
                "reverse %1",
                vec![value("LIST")],
                "A new list with the items from last to first. The list you give it stays as \
                 it was.",
            )),
            "zonk_list_same",
        ),
    ]);
    offers
}

/// Blockly looks for these names when it renames or deletes a variable.
fn variables() -> Vec<Offer> {
    let variable = |types: &[&str]| variable(types, "Number");
    // A variable holds a value of any type, lists included.
    let typed = [SIMPLE_TYPES, list_types()].concat();
    let mut get = listed(
        ValueBlock::GetVariable,
        Some(Drawer::Variables),
        "%1",
        vec![variable(&typed)],
        "What is in this variable. Its shape shows its type.",
    );
    let mut put = listed(
        StepBlock::SetVariable,
        Some(Drawer::Variables),
        "set %1 to %2",
        vec![variable(&typed), value("VALUE")],
        "Puts a value of the variable's type in it.",
    );
    for made in [&mut get, &mut put] {
        set(
            &mut made.definition,
            "extensions",
            json!(["zonk_typed_variable"]),
        );
    }
    vec![
        get,
        with_numbers(put, &[("VALUE", 0.0)]),
        with_numbers(
            listed(
                StepBlock::ChangeVariable,
                Some(Drawer::Variables),
                "change %1 by %2",
                vec![variable(&["Number"]), value("DELTA")],
                "Adds to a number variable. Use a minus number to take away.",
            ),
            &[("DELTA", 1.0)],
        ),
        with_strings(
            listed(
                StepBlock::Print,
                Some(Drawer::Variables),
                "print %1",
                vec![value("TEXT")],
                "Shows this in the console while your project runs. It isn't saved. Any type fits.",
            ),
            &[("TEXT", "hello")],
        ),
        with_strings(
            listed(
                ValueBlock::Ask,
                Some(Drawer::Variables),
                "ask %1",
                vec![value("QUESTION")],
                "Prints this question in the console and waits for an answer typed there. Gives the answer as a string. The other stacks keep going.",
            ),
            &[("QUESTION", "What's your name?")],
        ),
        with_strings(
            listed(
                ValueBlock::AskNumber,
                Some(Drawer::Variables),
                "ask for a number %1",
                vec![value("QUESTION")],
                "Prints this question in the console and waits for a number typed there. Asks again if the answer isn't a number.",
            ),
            &[("QUESTION", "How many?")],
        ),
        with_strings(
            listed(
                StepBlock::Log,
                Some(Drawer::Variables),
                "log %1",
                vec![value("TEXT")],
                "Writes this in your project's log on the Pi, with the time, so you can look later. Any type fits.",
            ),
            &[("TEXT", "hello")],
        ),
    ]
}

/// A "when" block's number for its reading to pass, kept inside the range the reading's driver
/// declares.
fn limit(block: &BlockText) -> Json {
    let (start, range) = match block.pattern {
        Pattern::When(When {
            field,
            watch: Watch::Passes { start, .. },
        }) => (
            start,
            block.readings.get(field).and_then(|found| found.range),
        ),
        // The driver check lets only such a block have a limit.
        _ => (0, None),
    };
    let mut limit = Map::new();
    limit.insert("type".into(), json!("field_number"));
    limit.insert("name".into(), json!("LIMIT"));
    limit.insert("value".into(), json!(start));
    if let Some(range) = range {
        limit.insert("min".into(), json!(range.least));
        limit.insert("max".into(), json!(range.most));
    }
    Json::Object(limit)
}

/// A module's block, from the words in its file.
fn module_block(module: &Module, block: &BlockText, sockets: &[String]) -> Offer {
    let shape = Shape::from(block.pattern.shape());
    let mut words = String::new();
    let mut slots = Vec::new();
    let mut numbers = Vec::new();
    let mut strings = Vec::new();
    let mut fields = Map::new();
    for part in &block.parts {
        let slot = match part {
            Piece::Words(text) => {
                words.push_str(&escape(text));
                continue;
            }
            Piece::Slot(slot) => *slot,
        };
        slots.push(match slot {
            Slot::Socket => {
                fields.insert("SOCKET".into(), json!(module.default_socket()));
                socket(sockets)
            }
            // The units a reading can be given in, as its part's driver declares them.
            Slot::Units(units) => {
                let options: Vec<(&str, &str)> = units
                    .units
                    .iter()
                    .map(|unit| (unit.shown, unit.id))
                    .collect();
                choices(units.field, &options)
            }
            Slot::Note => {
                fields.insert("NOTE".into(), json!("C4"));
                notes()
            }
            Slot::Tune => json!({ "type": "field_zonk_tune", "name": "TUNE" }),
            Slot::Code => {
                json!({ "type": "field_zonk_morse", "name": "CODE", "text": "... --- ..." })
            }
            Slot::Limit => limit(block),
            Slot::Seconds => {
                numbers.push(("SECONDS", 0.25));
                number("SECONDS")
            }
            Slot::Compare => choices("COMPARE", &[(">", "above"), ("<", "below")]),
            Slot::Input(input) => match input.kind {
                InputKind::Number { start } => {
                    numbers.push((input.field, start));
                    number(input.field)
                }
                InputKind::Text { start } => {
                    strings.push((input.field, start));
                    any(input.field)
                }
                InputKind::Choice(list) => {
                    let options: Vec<(&str, &str)> = list
                        .iter()
                        .map(|choice| (choice.shown, choice.id))
                        .collect();
                    choices(input.field, &options)
                }
            },
        });
        words.push_str(&format!("%{}", slots.len()));
    }
    let drawer = block.drawer;
    let tip = format!("For the {}.", module.name());
    let mut made = offer(&block.kind, Some(drawer), shape, &words, slots, &tip);
    // The page draws it before the words, in their color.
    let icon = module.icon().as_ref().map_or_else(
        || format!("/brand/icons/drawers/{}.svg", drawer.id()),
        |icon| format!("/brand/icons/parts/{icon}.svg"),
    );
    set(&mut made.definition, "zonk_icon", json!(icon));
    set(&mut made.start, "fields", Json::Object(fields));
    with_strings(with_numbers(made, &numbers), &strings)
}

/// A percent sign has a meaning to Blockly, so a real one is written twice.
fn escape(words: &str) -> String {
    words.replace('%', "%%")
}

fn offer(
    kind: &str,
    drawer: Option<Drawer>,
    shape: Shape,
    words: &str,
    slots: Vec<Json>,
    tip: &str,
) -> Offer {
    let mut definition = json!({
        "type": kind,
        "message0": words,
        "args0": slots,
        "tooltip": tip,
        "inputsInline": true,
        "style": if shape == Shape::Event {
            "hat_blocks".into()
        } else {
            format!("{}_blocks", drawer.map_or("", Drawer::id))
        },
    });
    let ends: &[(&str, Json)] = match shape {
        Shape::Event => &[("nextStatement", Json::Null)],
        Shape::Step => &[
            ("previousStatement", Json::Null),
            ("nextStatement", Json::Null),
        ],
        Shape::Gives(_) => &[],
    };
    for (end, joins) in ends {
        set(&mut definition, end, joins.clone());
    }
    if let Shape::Gives(kind) = shape {
        set(&mut definition, "output", kind.check());
    }
    Offer {
        definition,
        drawer,
        start: json!({ "kind": "block", "type": kind }),
    }
}

/// A built-in block the page's script draws, so it has no definition here, offered in a drawer
/// with these settings.
fn drawn_by_page(built_in: impl Into<BuiltIn>, drawer: Drawer, settings: Json) -> Offer {
    let built_in = built_in.into();
    let mut start = json!({ "kind": "block", "type": built_in.kind() });
    if let (Some(start), Json::Object(settings)) = (start.as_object_mut(), settings) {
        start.extend(settings);
    }
    Offer {
        definition: Json::Null,
        drawer: Some(drawer),
        start,
    }
}

/// A built-in block, with its shape and the types of its slots from the engine's list.
fn listed(
    built_in: impl Into<BuiltIn>,
    drawer: Option<Drawer>,
    words: &str,
    mut slots: Vec<Json>,
    tip: &str,
) -> Offer {
    let built_in = built_in.into();
    for slot in &mut slots {
        let name = slot["name"].as_str().unwrap_or_default();
        let takes = built_in.slots().iter().find(|(listed, _)| *listed == name);
        match takes.map(|&(_, takes)| takes) {
            Some(Takes::Value(kind)) => set(slot, "check", Kind::from(kind).check()),
            Some(Takes::Condition) => set(slot, "check", Kind::Boolean.check()),
            Some(Takes::List) => set(slot, "check", any_list()),
            // The page's script lets only a variable's block in, of the type of the list's items.
            Some(Takes::Variable) => set(slot, "check", json!(SIMPLE_TYPES)),
            // The page's script gives an item's space the type of the list beside it.
            Some(Takes::AnyValue | Takes::Stack | Takes::Item) | None => {}
        }
    }
    let shape = Shape::from(built_in.shape());
    offer(built_in.kind(), drawer, shape, words, slots, tip)
}

/// The check of a slot that takes a list of any item type.
fn any_list() -> Json {
    Json::from(Item::ALL.map(|item| Kind::List(item).check()).to_vec())
}

/// What each choice of a block's list is saved as.
fn choice_ids(definition: &Json, field: &str) -> Vec<String> {
    let args = definition["args0"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    let list = args
        .iter()
        .find(|arg| arg["name"] == field && arg["type"] == "field_dropdown");
    let options = list.and_then(|list| list["options"].as_array());
    options
        .into_iter()
        .flatten()
        .filter_map(|option| option[1].as_str().map(str::to_owned))
        .collect()
}

fn set(json: &mut Json, key: &str, value: Json) {
    if let Some(object) = json.as_object_mut() {
        object.insert(key.to_owned(), value);
    }
}

/// Fills slots with numbers that can be typed over.
fn with_numbers(offer: Offer, numbers: &[(&str, f64)]) -> Offer {
    numbers.iter().fold(offer, |offer, (slot, number)| {
        let shadow = json!({ "type": "zonk_number", "fields": { "NUM": number } });
        with_shadow(offer, slot, &shadow)
    })
}

/// Fills slots with strings that can be typed over.
fn with_strings(offer: Offer, strings: &[(&str, &str)]) -> Offer {
    strings.iter().fold(offer, |offer, (slot, text)| {
        let shadow = json!({ "type": "zonk_text", "fields": { "TEXT": text } });
        with_shadow(offer, slot, &shadow)
    })
}

fn with_shadow(mut offer: Offer, slot: &str, shadow: &Json) -> Offer {
    if let Some(start) = offer.start.as_object_mut() {
        let inputs = start
            .entry("inputs")
            .or_insert_with(|| Json::Object(Map::new()));
        set(inputs, slot, json!({ "shadow": shadow }));
    }
    offer
}

/// The same block once for each choice of one of its lists, so each choice can be seen in the
/// drawer.
fn one_for_each(offer: &Offer, field: &str) -> Vec<Offer> {
    let choices = choice_ids(&offer.definition, field);
    let copies = choices.iter().map(|choice| {
        let mut copy = offer.clone();
        set(&mut copy.start, "fields", json!({ field: choice }));
        copy
    });
    copies.collect()
}

fn slot(name: &str, kind: Kind) -> Json {
    let mut slot = json!({ "type": "input_value", "name": name });
    if kind != Kind::Any {
        set(&mut slot, "check", kind.check());
    }
    slot
}

fn number(name: &str) -> Json {
    slot(name, Kind::Number)
}

/// A slot of a built-in block. Its type comes from the engine's list.
fn value(name: &str) -> Json {
    json!({ "type": "input_value", "name": name })
}

fn any(name: &str) -> Json {
    slot(name, Kind::Any)
}

fn inside(name: &str) -> Json {
    json!({ "type": "input_statement", "name": name })
}

fn new_line() -> Json {
    json!({ "type": "input_end_row" })
}

fn message() -> Json {
    json!({ "type": "field_zonk_message", "name": "MESSAGE" })
}

/// A list on a built-in block. The engine names its field and each choice, and `words` gives
/// what each choice says, so a new choice doesn't build until it has words.
fn picks<C: Pick>(words: impl Fn(C) -> &'static str) -> Json {
    let options = C::ALL.iter().map(|&choice| (words(choice), choice.name()));
    choices(C::FIELD, &options.collect::<Vec<_>>())
}

fn choices(name: &str, options: &[(&str, &str)]) -> Json {
    json!({ "type": "field_dropdown", "name": name, "options": options })
}

fn socket(sockets: &[String]) -> Json {
    let options: Vec<[&String; 2]> = sockets.iter().map(|socket| [socket, socket]).collect();
    json!({ "type": "field_zonk_socket", "name": "SOCKET", "options": options })
}

/// Every note from C3 up to C7, the ones a block can play and a tune can have. The tune grid
/// takes them from here too.
fn note_names() -> Vec<String> {
    let named = (3..=6).flat_map(|octave| NOTES.map(|note| format!("{note}{octave}")));
    named.chain(std::iter::once("C7".to_owned())).collect()
}

/// A choice of every note.
fn notes() -> Json {
    let options: Vec<[String; 2]> = note_names()
        .into_iter()
        .map(|note| [note.replace('#', "♯"), note])
        .collect();
    json!({ "type": "field_dropdown", "name": "NOTE", "options": options })
}

#[cfg(test)]
mod tests {
    use std::{
        collections::{BTreeMap, BTreeSet},
        sync::LazyLock,
    };

    use zonk_engine::Program;

    use super::*;

    fn sockets() -> Sockets {
        use zonk_board::Board;
        zonk_board::MemoryBoard::new().sockets()
    }

    fn everything() -> (Modules, Json) {
        let modules = Modules::read(&[], &sockets());
        let blocks = editor_blocks(&modules, &sockets());
        (modules, blocks)
    }

    fn array<'a>(json: &'a Json, key: &str) -> &'a Vec<Json> {
        json[key].as_array().unwrap()
    }

    /// What the tests need to know of a step the page draws: its ends, and that it has no fields
    /// until the page gives it some.
    static PAGE_STEP: LazyLock<Json> =
        LazyLock::new(|| json!({ "previousStatement": null, "nextStatement": null, "args0": [] }));

    /// Gives an id to each block and typing box inside a block, as Blockly does.
    fn name_inside(block: &mut Json) {
        let inputs = block.get_mut("inputs").and_then(Json::as_object_mut);
        for (_, input) in inputs.into_iter().flatten() {
            for part in ["shadow", "block"] {
                if let Some(inside) = input.get_mut(part) {
                    inside["id"] = json!(part);
                    name_inside(inside);
                }
            }
        }
    }

    /// The same for a block the page draws that gives a value.
    static PAGE_VALUE: LazyLock<Json> = LazyLock::new(|| json!({ "output": null, "args0": [] }));

    /// Each block as it would be saved right after it is dragged out of its drawer. The page
    /// picks a variable of a type the block's menu takes: here `v`, or `l` for a list.
    fn dragged_out(blocks: &Json) -> Vec<(Json, &Json)> {
        let drawers = array(&blocks["toolbox"], "contents").iter();
        drawers
            .flat_map(|drawer| array(drawer, "contents"))
            .filter(|start| start["kind"] == "block")
            .enumerate()
            .map(|(number, start)| {
                let mut definitions = array(blocks, "blocks").iter();
                let definition = definitions.find(|found| found["type"] == start["type"]);
                let definition = definition.unwrap_or_else(|| {
                    let kind = start["type"].as_str().unwrap();
                    let built_in = BuiltIn::from_kind(kind).unwrap();
                    assert!(built_in.about().drawn_by_page, "{kind} has no definition");
                    match Shape::from(built_in.shape()) {
                        Shape::Step => &PAGE_STEP,
                        Shape::Gives(_) => &PAGE_VALUE,
                        Shape::Event => panic!("{kind} starts a stack"),
                    }
                });
                let mut saved = start.clone();
                saved["id"] = json!(format!("b{number}"));
                for field in array(definition, "args0") {
                    let name = field["name"].as_str().unwrap_or_default();
                    let first = match field["type"].as_str().unwrap() {
                        "field_dropdown" | "field_zonk_socket" => field["options"][0][1].clone(),
                        "field_number" => field["value"].clone(),
                        "field_zonk_morse" => field["text"].clone(),
                        "field_zonk_tune" => json!("tune"),
                        "field_zonk_variable" if field["defaultType"] == "ListOfNumber" => {
                            json!({ "id": "l" })
                        }
                        "field_zonk_variable" | "field_zonk_message" => json!({ "id": "v" }),
                        _ => continue,
                    };
                    if saved["fields"][name].is_null() {
                        saved["fields"][name] = first;
                    }
                }
                name_inside(&mut saved);
                (saved, definition)
            })
            .collect()
    }

    #[test]
    fn each_engine_type_has_its_own_check() {
        let lists = Item::ALL.map(Type::List);
        let checks: BTreeSet<String> = [Type::Number, Type::String, Type::Boolean]
            .into_iter()
            .chain(lists)
            .map(|kind| Kind::from(kind).check().to_string())
            .collect();
        assert_eq!(checks.len(), 6, "{checks:?}");
        assert_eq!(Kind::List(Item::String).check(), json!("ListOfString"));
        assert!(!checks.contains(&Kind::Any.check().to_string()));
    }

    #[test]
    fn the_engine_can_run_every_block_just_as_it_comes_out_of_its_drawer() {
        let (modules, blocks) = everything();
        let catalog = modules.catalog(&sockets());
        let all = dragged_out(&blocks);
        assert!(all.len() > 40, "only {}", all.len());
        for (block, definition) in all {
            let mut tops = vec![json!({ "type": "zonk_when_started", "id": "start" })];
            if definition.get("output").is_some() {
                let log = json!({
                    "type": "zonk_log", "id": "log", "inputs": { "TEXT": { "block": block } }
                });
                tops[0]["next"] = json!({ "block": log });
            } else if definition.get("previousStatement").is_some() {
                tops[0]["next"] = json!({ "block": block });
            } else {
                tops.push(block.clone());
            }
            let project = json!({
                "blocks": { "blocks": tops },
                "zonk_tunes": [{ "id": "tune", "name": "tune", "notes": "C4:1" }],
                "variables": [
                    { "id": "v", "name": "v", "type": "Number" },
                    { "id": "l", "name": "l", "type": "ListOfNumber" },
                ],
            });
            let read = Program::read(&project.to_string(), &catalog);
            // "for" comes with two empty spaces, for a variable and a list to be dropped in. Run
            // like that, it says what to drop where.
            if block["type"] == "zonk_for" {
                let said = read.map(|_| ()).map_err(|problem| problem.error.message());
                let needs =
                    "This for loop has no variable. Drop a variable block into its first space.";
                assert_eq!(said, Err(needs.to_owned()));
                continue;
            }
            // "list + list" comes with two empty spaces too, so the block stays short.
            if block["type"] == "zonk_list_join" {
                let said = read.map(|_| ()).map_err(|problem| problem.error.message());
                let needs = "This block has an empty space. Fill it in, then try again.";
                assert_eq!(said, Err(needs.to_owned()));
                continue;
            }
            assert!(read.is_ok(), "{block}: {read:?}");
        }
    }

    #[test]
    fn every_block_has_its_own_definition_and_explains_itself() {
        let (_, blocks) = everything();
        let mut kinds = BTreeSet::new();
        for definition in array(&blocks, "blocks") {
            let kind = definition["type"].as_str().unwrap();
            assert!(kinds.insert(kind), "{kind} is there twice");
            let inner = ["zonk_number", "zonk_text"].contains(&kind);
            let tip = definition["tooltip"].as_str().unwrap();
            assert_eq!(tip.is_empty(), inner, "{kind}");
            let words = definition["message0"].as_str().unwrap();
            let slots = array(definition, "args0").len();
            for slot in 1..=slots {
                assert!(words.contains(&format!("%{slot}")), "{kind}: {words}");
            }
        }
    }

    #[test]
    fn drawers_without_blocks_are_left_out() {
        let names = |blocks: &Json| -> Vec<String> {
            let drawers = array(&blocks["toolbox"], "contents").iter();
            drawers
                .map(|drawer| drawer["name"].as_str().unwrap().to_owned())
                .collect()
        };
        let (mut modules, blocks) = everything();
        let all = [
            "Events",
            "Control",
            "Lights",
            "Sound",
            "Sensors",
            "Motion",
            "Screen",
            "Operators",
            "Logic",
            "Variables",
            "Lists",
            "Functions",
        ];
        assert_eq!(names(&blocks), all);
        // The editor fills the Functions drawer with the functions a project has.
        let drawers = array(&blocks["toolbox"], "contents");
        let functions = drawers.iter().find(|drawer| drawer["name"] == "Functions");
        assert_eq!(
            functions.unwrap()["contents"],
            json!([{ "kind": "button", "text": "Make a function", "callbackkey": "zonk_new_function" }])
        );
        assert_eq!(functions.unwrap()["categorystyle"], "functions_category");
        // The page finds each drawer by an ID made from its own, never by its title.
        let ids: Vec<&str> = drawers
            .iter()
            .map(|drawer| drawer["toolboxitemid"].as_str().unwrap())
            .collect();
        let wanted: Vec<String> = Drawer::ALL
            .iter()
            .map(|drawer| format!("drawer-{}", drawer.id()))
            .collect();
        assert_eq!(ids, wanted);
        // Each drawer shows its own icon, beside Blockly's own class for it.
        for drawer in Drawer::ALL {
            let found = drawers
                .iter()
                .find(|found| found["name"] == drawer.title())
                .unwrap();
            assert_eq!(
                found["cssconfig"]["icon"],
                format!(
                    "blocklyToolboxCategoryIcon zonk-drawer-icon zonk-icon-{}",
                    drawer.id()
                )
            );
        }
        // The relay and the servo are the only parts in Motion so far.
        modules.retain(|module| module.id() != "relay" && module.id() != "servo");
        let without = names(&editor_blocks(&modules, &sockets()));
        let expected: Vec<&str> = all.into_iter().filter(|name| *name != "Motion").collect();
        assert_eq!(without, expected);
    }

    fn definition<'a>(blocks: &'a Json, kind: &str) -> &'a Json {
        let mut definitions = array(blocks, "blocks").iter();
        definitions.find(|found| found["type"] == kind).unwrap()
    }

    /// The type each slot takes, by name. `null` takes any type.
    fn slots(definition: &Json) -> Vec<(String, Json)> {
        let slots = array(definition, "args0").iter();
        let slots = slots.filter(|slot| slot["type"] == "input_value");
        slots
            .map(|slot| {
                (
                    slot["name"].as_str().unwrap().to_owned(),
                    slot["check"].clone(),
                )
            })
            .collect()
    }

    #[test]
    fn every_built_in_block_is_drawn_just_as_the_engine_lists_it() {
        let (modules, blocks) = everything();
        let definitions = array(&blocks, "blocks");
        for built_in in BuiltIn::ALL {
            let kind = built_in.kind();
            let found: Vec<_> = definitions
                .iter()
                .filter(|definition| definition["type"] == kind)
                .collect();
            if built_in.about().drawn_by_page {
                assert!(found.is_empty(), "the page draws {kind}");
                continue;
            }
            let [definition] = found.as_slice() else {
                panic!("{kind} is drawn {} times", found.len());
            };
            let joins = |end: &str| definition.get(end).is_some();
            match Shape::from(built_in.shape()) {
                Shape::Event => assert!(joins("nextStatement") && !joins("previousStatement")),
                Shape::Step => assert!(joins("nextStatement") && joins("previousStatement")),
                Shape::Gives(gives) => assert_eq!(definition["output"], gives.check(), "{kind}"),
            }
            let args = array(definition, "args0");
            let inputs: Vec<(&str, &Json)> = args
                .iter()
                .filter(|arg| arg["type"] == "input_value" || arg["type"] == "input_statement")
                .map(|arg| (arg["name"].as_str().unwrap(), arg))
                .collect();
            let listed: Vec<(&str, Json)> = built_in
                .slots()
                .iter()
                .map(|&(name, takes)| {
                    let (shape, check) = match takes {
                        Takes::Value(kind) => ("input_value", Kind::from(kind).check()),
                        Takes::Condition => ("input_value", Kind::Boolean.check()),
                        Takes::List => ("input_value", any_list()),
                        Takes::Variable => ("input_value", json!(SIMPLE_TYPES)),
                        Takes::AnyValue | Takes::Item => ("input_value", Json::Null),
                        Takes::Stack => ("input_statement", Json::Null),
                    };
                    (name, json!({ "type": shape, "check": check }))
                })
                .collect();
            let drawn: Vec<(&str, Json)> = inputs
                .iter()
                .map(|&(name, arg)| {
                    let check = arg.get("check").cloned().unwrap_or(Json::Null);
                    (name, json!({ "type": arg["type"], "check": check }))
                })
                .collect();
            let sorted = |slots: Vec<(&str, Json)>| -> BTreeMap<String, Json> {
                slots
                    .into_iter()
                    .map(|(name, slot)| (name.to_owned(), slot))
                    .collect()
            };
            assert_eq!(sorted(drawn), sorted(listed), "{kind}");
            let lists: Vec<&Json> = args
                .iter()
                .filter(|arg| arg["type"] == "field_dropdown")
                .collect();
            assert_eq!(lists.len(), built_in.about().choices.len(), "{kind}");
            for list in lists {
                let field = list["name"].as_str().unwrap();
                let ids = choice_ids(definition, field);
                assert_eq!(ids, built_in.choices(field), "{kind} {field}");
                // Each choice says something: a choice with no words would be an empty line.
                let options = list["options"].as_array().unwrap();
                assert_eq!(options.len(), ids.len(), "{kind} {field}");
                for option in options {
                    let words = option[0].as_str().unwrap();
                    assert!(!words.trim().is_empty(), "{kind} {field} {option}");
                }
            }
        }
        let from_modules: BTreeSet<&str> = modules
            .modules()
            .iter()
            .flat_map(|module| module.blocks().iter().map(|block| block.kind.as_str()))
            .collect();
        for definition in definitions {
            let kind = definition["type"].as_str().unwrap();
            assert!(
                from_modules.contains(kind) || BuiltIn::from_kind(kind).is_some(),
                "{kind} isn't in the engine's list"
            );
        }
    }

    /// The page's scripts that draw blocks.
    const PAGE_SCRIPTS: [&str; 4] = ["functions.js", "switch.js", "if.js", "lists.js"];

    /// Each block a script draws, with the part of the script from where it starts drawing it
    /// to where the next one starts. A block is drawn as `Blockly.Blocks.kind = ` or as
    /// `Blockly.Blocks[NAME] = `, where the script says `export const NAME = "kind"`.
    fn drawn_in(script: &str) -> Vec<(String, &str)> {
        let mut drawn = Vec::new();
        for rest in script.split("Blockly.Blocks").skip(1) {
            let kind = if let Some(after) = rest.strip_prefix('.') {
                after.split_once(" =").map(|(kind, _)| kind.to_owned())
            } else if let Some(after) = rest.strip_prefix('[') {
                after.split_once("] =").and_then(|(name, _)| {
                    let constant = format!("export const {name} = \"");
                    let (_, value) = script.split_once(&constant)?;
                    value.split_once('"').map(|(kind, _)| kind.to_owned())
                })
            } else {
                None
            };
            if let Some(kind) = kind {
                drawn.push((kind, rest));
            }
        }
        drawn
    }

    #[test]
    fn the_page_draws_the_blocks_the_engine_lists_for_it_with_their_slots() {
        let scripts: Vec<String> = PAGE_SCRIPTS
            .iter()
            .map(|name| {
                let path = format!("{}/../../web/editor/{name}", env!("CARGO_MANIFEST_DIR"));
                std::fs::read_to_string(path).unwrap()
            })
            .collect();
        let drawn: BTreeMap<String, &str> =
            scripts.iter().flat_map(|script| drawn_in(script)).collect();
        let listed: BTreeSet<&str> = BuiltIn::ALL
            .into_iter()
            .filter(|built_in| built_in.about().drawn_by_page)
            .map(BuiltIn::kind)
            .collect();
        assert_eq!(
            drawn.keys().map(String::as_str).collect::<BTreeSet<_>>(),
            listed
        );
        for built_in in BuiltIn::ALL {
            let about = built_in.about();
            if !about.drawn_by_page {
                continue;
            }
            let own = drawn[about.kind];
            for &(name, takes) in about.slots {
                let shape = if takes == Takes::Stack {
                    "statement"
                } else {
                    "value"
                };
                assert!(
                    own.contains(&format!("[\"{name}\", \"{shape}\"]")),
                    "{} {name}",
                    about.kind
                );
                if let Takes::Value(kind) = takes {
                    let check = Kind::from(kind).check();
                    let typed = format!("appendValueInput(\"{name}\").setCheck({check})");
                    assert!(own.contains(&typed), "{} {name}", about.kind);
                }
            }
        }
    }

    #[test]
    fn every_value_block_gives_its_type_and_every_slot_takes_one() {
        let (_, blocks) = everything();
        let (n, s, b) = (json!("Number"), json!("String"), json!("Boolean"));
        let slot = |name: &str, check: &Json| (name.to_owned(), check.clone());
        for (kind, gives, takes) in [
            ("zonk_number", &n, vec![]),
            ("zonk_text", &s, vec![]),
            ("zonk_boolean", &b, vec![]),
            ("zonk_timer", &n, vec![]),
            ("zonk_math", &n, vec![slot("A", &n), slot("B", &n)]),
            ("zonk_whole_part", &n, vec![slot("A", &n), slot("B", &n)]),
            ("zonk_round", &n, vec![slot("NUMBER", &n)]),
            ("zonk_number_as_string", &s, vec![slot("NUMBER", &n)]),
            (
                "zonk_format",
                &s,
                vec![slot("NUMBER", &n), slot("PLACES", &n)],
            ),
            ("zonk_join", &s, vec![slot("A", &s), slot("B", &s)]),
            (
                "zonk_string_times",
                &s,
                vec![slot("TEXT", &s), slot("TIMES", &n)],
            ),
            (
                "zonk_contains",
                &b,
                vec![slot("TEXT", &s), slot("PART", &s)],
            ),
            ("zonk_length", &n, vec![slot("TEXT", &s)]),
            ("zonk_lowercase", &s, vec![slot("TEXT", &s)]),
            ("zonk_as_number", &n, vec![slot("TEXT", &s)]),
            ("zonk_is_number", &b, vec![slot("TEXT", &s)]),
            (
                "zonk_compare",
                &b,
                vec![slot("A", &Json::Null), slot("B", &Json::Null)],
            ),
            ("zonk_and", &b, vec![slot("A", &b), slot("B", &b)]),
            ("zonk_not", &b, vec![slot("A", &b)]),
            ("zonk_boolean_as_string", &s, vec![slot("VALUE", &b)]),
            ("zonk_ask", &s, vec![slot("QUESTION", &s)]),
            ("zonk_ask_number", &n, vec![slot("QUESTION", &s)]),
            ("variables_get", &Json::Null, vec![]),
            ("mod:led_button:is_pressed", &b, vec![]),
            ("mod:distance:distance", &n, vec![]),
        ] {
            let found = definition(&blocks, kind);
            assert_eq!(&found["output"], gives, "{kind}");
            assert!(found.get("output").is_some(), "{kind}");
            assert_eq!(slots(found), takes, "{kind}");
        }
        for (kind, takes) in [
            ("zonk_wait", vec![slot("SECONDS", &n)]),
            ("zonk_repeat", vec![slot("TIMES", &n)]),
            ("zonk_repeat_while_until", vec![slot("CONDITION", &b)]),
            ("zonk_forever", vec![]),
            ("variables_set", vec![slot("VALUE", &Json::Null)]),
            ("math_change", vec![slot("DELTA", &n)]),
            ("zonk_log", vec![slot("TEXT", &Json::Null)]),
            ("zonk_print", vec![slot("TEXT", &Json::Null)]),
            ("mod:buzzer:play_note", vec![slot("SECONDS", &n)]),
            ("mod:buzzer:start_tone", vec![slot("HZ", &n)]),
        ] {
            let found = definition(&blocks, kind);
            assert!(found.get("output").is_none(), "{kind}");
            assert!(
                found.get("nextStatement").is_some(),
                "{kind} has a place below"
            );
            assert_eq!(slots(found), takes, "{kind}");
        }
    }

    #[test]
    fn variables_take_the_type_of_the_variable_and_only_numbers_change() {
        let (_, blocks) = everything();
        // A variable of any type, lists included.
        let typed = json!([
            "Number",
            "String",
            "Boolean",
            "ListOfNumber",
            "ListOfString",
            "ListOfBoolean"
        ]);
        for kind in ["variables_get", "variables_set"] {
            let found = definition(&blocks, kind);
            assert_eq!(found["args0"][0]["variableTypes"], typed, "{kind}");
            assert_eq!(found["extensions"], json!(["zonk_typed_variable"]));
        }
        assert_eq!(definition(&blocks, "zonk_print")["message0"], "print %1");
        assert_eq!(definition(&blocks, "zonk_log")["message0"], "log %1");
        let change = definition(&blocks, "math_change");
        assert_eq!(change["args0"][0]["variableTypes"], json!(["Number"]));
        assert_eq!(
            definition(&blocks, "zonk_compare")["extensions"],
            json!(["zonk_same_type"])
        );
    }

    #[test]
    fn operators_has_a_heading_for_strings_and_logic_has_the_true_or_false_blocks() {
        let (_, blocks) = everything();
        let drawers = array(&blocks["toolbox"], "contents");
        let drawer = |name: &str| {
            let found = drawers
                .iter()
                .find(|drawer| drawer["name"] == name)
                .unwrap();
            let contents = array(found, "contents").iter();
            contents
                .map(|item| match item["kind"].as_str().unwrap() {
                    "label" => format!("label {}", item["text"].as_str().unwrap()),
                    _ => item["type"].as_str().unwrap_or_default().to_owned(),
                })
                .collect::<Vec<_>>()
        };
        let math = drawer("Operators");
        let label = math
            .iter()
            .position(|item| item == "label Strings")
            .unwrap();
        assert_eq!(math[label + 1], "zonk_join");
        assert!(math[..label].iter().all(|item| !item.starts_with("label")));
        assert_eq!(
            math.iter().filter(|item| item.starts_with("label")).count(),
            1
        );
        assert!(math[..label].contains(&"zonk_format".to_owned()));
        // The whole part and the remainder of a division sit together.
        let remainder = math
            .iter()
            .position(|item| item == "zonk_remainder")
            .unwrap();
        assert_eq!(math[remainder + 1], "zonk_whole_part");
        assert!(math[label..].contains(&"zonk_as_number".to_owned()));
        let length = math.iter().position(|item| item == "zonk_length").unwrap();
        assert_eq!(math[length + 1], "zonk_letter");
        // The Lists drawer has the blocks every list project uses, then two headings.
        let lists = drawer("Lists");
        let heading = |text: &str| {
            let found = lists
                .iter()
                .position(|item| item == &format!("label {text}"));
            found.unwrap()
        };
        let (more, strings) = (heading("More with lists"), heading("Strings and lists"));
        assert!(lists[..more].iter().all(|item| !item.starts_with("label")));
        assert_eq!(lists[more - 1], "zonk_numbers");
        assert_eq!(
            lists[more + 1..strings],
            [
                "zonk_list_join",
                "zonk_list_remove",
                "zonk_list_insert",
                "zonk_list_position",
                "zonk_list_last",
                "zonk_list_random"
            ]
        );
        let tools = heading("Number lists and order");
        assert_eq!(
            lists[strings + 1..tools],
            ["zonk_split", "zonk_list_to_string", "zonk_letters"]
        );
        assert_eq!(
            lists[tools + 1..],
            [
                "zonk_list_sum",
                "zonk_list_average",
                "zonk_list_smallest",
                "zonk_list_largest",
                "zonk_list_sort",
                "zonk_list_reverse"
            ]
        );
        for moved in ["zonk_contains", "zonk_is_number"] {
            assert!(!math.contains(&moved.to_owned()), "{moved}");
        }
        // One sum block, at +, and the dropdown picks the sign.
        assert_eq!(math.iter().filter(|item| *item == "zonk_math").count(), 1);
        let operators = drawers
            .iter()
            .find(|drawer| drawer["name"] == "Operators")
            .unwrap();
        let sum = array(operators, "contents")
            .iter()
            .find(|item| item["type"] == "zonk_math")
            .unwrap();
        assert_eq!(sum.get("fields"), None);
        let sums = &definition(&blocks, "zonk_math")["args0"][1]["options"];
        assert_eq!(
            sums,
            &json!([
                ["+", "plus"],
                ["−", "minus"],
                ["×", "times"],
                ["÷", "divide"]
            ])
        );
        let logic = drawer("Logic");
        assert_eq!(
            logic,
            [
                "zonk_boolean",
                "zonk_compare",
                "zonk_and",
                "zonk_or",
                "zonk_not",
                "zonk_contains",
                "zonk_is_number",
                "zonk_boolean_as_string"
            ]
        );
        let found = drawers
            .iter()
            .find(|drawer| drawer["name"] == "Logic")
            .unwrap();
        assert_eq!(found["categorystyle"], "logic_category");
        let signs = &definition(&blocks, "zonk_compare")["args0"][1]["options"];
        assert_eq!(
            signs,
            &json!([
                ["<", "less"],
                ["≤", "less_or_equal"],
                ["=", "equal"],
                ["≠", "not_equal"],
                ["≥", "more_or_equal"],
                [">", "more"]
            ])
        );
        // One of each, at the dropdown's first choice: < and true.
        for kind in ["zonk_compare", "zonk_boolean"] {
            let shown: Vec<&Json> = array(found, "contents")
                .iter()
                .filter(|item| item["type"] == kind)
                .collect();
            assert_eq!(shown.len(), 1, "{kind}");
            assert_eq!(shown[0].get("fields"), None, "{kind}");
        }
        let values = &definition(&blocks, "zonk_boolean")["args0"][0]["options"];
        assert_eq!(values, &json!([["true", "true"], ["false", "false"]]));
        assert_eq!(definition(&blocks, "zonk_and")["style"], "logic_blocks");
    }

    #[test]
    fn the_notes_go_from_c3_to_c7_and_the_engine_plays_every_one() {
        let (modules, blocks) = everything();
        let notes: Vec<&str> = array(&blocks, "notes")
            .iter()
            .map(|note| note.as_str().unwrap())
            .collect();
        assert_eq!(notes.len(), 49);
        assert_eq!((notes[0], notes[1], notes[48]), ("C3", "C#3", "C7"));
        // The note block offers the same ones, with a sharp sign to read.
        let choices = notes_choice();
        assert_eq!(choices.len(), notes.len());
        assert_eq!(choices[1], ["C♯3", "C#3"]);
        // A tune with every one of them can be played.
        let tune: Vec<String> = notes.iter().map(|note| format!("{note}:1")).collect();
        let play = json!({
            "type": "mod:buzzer:play_tune", "id": "play",
            "fields": { "SOCKET": "D5", "TUNE": "tune" },
        });
        let start =
            json!({ "type": "zonk_when_started", "id": "start", "next": { "block": play } });
        let project = json!({
            "blocks": { "blocks": [start] },
            "zonk_tunes": [{ "id": "tune", "name": "every note", "notes": tune.join(" ") }],
        });
        let catalog = modules.catalog(&sockets());
        let read = Program::read(&project.to_string(), &catalog);
        assert!(read.is_ok(), "{read:?}");
    }

    fn notes_choice() -> Vec<[String; 2]> {
        serde_json::from_value(notes()["options"].clone()).unwrap()
    }

    #[test]
    fn a_module_block_starts_on_the_first_socket_of_its_kind_and_keeps_its_words() {
        let (_, blocks) = everything();
        let all = dragged_out(&blocks);
        let find = |kind: &str| all.iter().find(|(block, _)| block["type"] == kind).unwrap();
        let (note, definition) = find("mod:buzzer:play_note");
        assert_eq!(definition["message0"], "play note %1 for %2 seconds on %3");
        assert_eq!(note["fields"]["SOCKET"], "D5");
        assert_eq!(note["fields"]["NOTE"], "C4");
        assert_eq!(find("mod:distance:distance").0["fields"]["SOCKET"], "D5");
        assert_eq!(find("mod:light_sensor:level").0["fields"]["SOCKET"], "A0");
        let (angle, angle_definition) = find("mod:servo:angle");
        assert_eq!(angle_definition["message0"], "servo %1 angle");
        assert_eq!(angle_definition["output"], "Number");
        assert_eq!(angle["fields"]["SOCKET"], "PWM");
        let extra = r#"schema = 1
            id = "lamp"
            name = "lamp"
            sockets = "digital"
            works_at = ["3.3V"]
            [signals]
            light = { type = "digital_out", pin = 1 }
            [[blocks]]
            id = "set"
            category = "motion"
            text = "100% lamp {socket} {on_off}"
            use = "light.set""#;
        let modules = Modules::read(&[("lamp.toml".into(), extra.into())], &sockets());
        let blocks = editor_blocks(&modules, &sockets());
        let lamp = array(&blocks, "blocks").iter().rev();
        let lamp = lamp
            .into_iter()
            .find(|found| found["type"] == "mod:lamp:set");
        assert_eq!(lamp.unwrap()["message0"], "100%% lamp %1 %2");
        assert_eq!(array(&blocks["toolbox"], "contents")[5]["name"], "Motion");
    }

    #[test]
    fn a_module_block_shows_its_parts_icon_or_else_its_drawers() {
        let (modules, blocks) = everything();
        for module in modules.modules() {
            let icon = module.icon().unwrap();
            for block in module.blocks() {
                assert_eq!(
                    definition(&blocks, &block.kind)["zonk_icon"],
                    format!("/brand/icons/parts/{icon}.svg"),
                    "{}",
                    block.kind
                );
            }
        }
        let mut modules = modules;
        modules.forget_icons();
        let blocks = editor_blocks(&modules, &sockets());
        for (kind, drawer) in [
            ("mod:relay:set_relay", "motion"),
            ("mod:led_button:when_pressed", "events"),
            ("mod:led_button:is_pressed", "sensors"),
        ] {
            assert_eq!(
                definition(&blocks, kind)["zonk_icon"],
                format!("/brand/icons/drawers/{drawer}.svg"),
                "{kind}"
            );
        }
        // Blocks that aren't a part's have no icon.
        for found in array(&blocks, "blocks") {
            let kind = found["type"].as_str().unwrap();
            assert_eq!(
                found["zonk_icon"].is_null(),
                !kind.starts_with("mod:"),
                "{kind}"
            );
        }
    }

    #[test]
    fn led_strip_blocks_take_an_led_number_from_0_and_three_color_numbers() {
        let (_, blocks) = everything();
        let all = dragged_out(&blocks);
        let find = |kind: &str| all.iter().find(|(block, _)| block["type"] == kind).unwrap();
        let (led, definition) = find("mod:led_strip:set_led");
        assert_eq!(
            definition["message0"],
            "set LED strip %1 LED %2 to red %3 green %4 blue %5"
        );
        assert_eq!(definition["style"], "lights_blocks");
        assert_eq!(led["fields"]["SOCKET"], "PWM");
        let shade = |slot: &str| led["inputs"][slot]["shadow"]["fields"]["NUM"].clone();
        assert_eq!(
            [shade("LED"), shade("RED"), shade("GREEN"), shade("BLUE")],
            [json!(0.0), json!(0.0), json!(128.0), json!(255.0)]
        );
        let (_, all_of) = find("mod:led_strip:set_all");
        assert_eq!(
            all_of["message0"],
            "set all of LED strip %1 to red %2 green %3 blue %4"
        );
        let (_, off) = find("mod:led_strip:off");
        assert_eq!(off["message0"], "turn LED strip %1 off");
        assert_eq!(off["zonk_icon"], "/brand/icons/parts/strip.svg");
    }

    #[test]
    fn screen_blocks_take_any_value_a_line_and_three_color_numbers() {
        let (_, blocks) = everything();
        let all = dragged_out(&blocks);
        let find = |kind: &str| all.iter().find(|(block, _)| block["type"] == kind).unwrap();
        let (show, definition) = find("mod:lcd:show");
        assert_eq!(definition["message0"], "show %1 on screen %2 line %3");
        assert_eq!(definition["style"], "screen_blocks");
        assert_eq!(definition["args0"][0]["check"], Json::Null, "any type fits");
        assert_eq!(
            definition["args0"][2]["options"],
            json!([["1", "1"], ["2", "2"]])
        );
        assert_eq!(show["fields"]["SOCKET"], "I2C");
        assert_eq!(show["inputs"]["TEXT"]["shadow"]["fields"]["TEXT"], "hello");
        let (color, definition) = find("mod:lcd_rgb:color");
        assert_eq!(
            definition["message0"],
            "set color screen %1 light to red %2 green %3 blue %4"
        );
        let shade = |slot: &str| color["inputs"][slot]["shadow"]["fields"]["NUM"].clone();
        assert_eq!(
            [shade("RED"), shade("GREEN"), shade("BLUE")],
            [json!(0.0), json!(128.0), json!(255.0)]
        );
        assert!(
            all.iter()
                .all(|(block, _)| block["type"] != "mod:lcd:color")
        );
    }

    #[test]
    fn analog_blocks_offer_only_analog_sockets_and_limits_up_to_100() {
        let (_, blocks) = everything();
        let all = dragged_out(&blocks);
        let find = |kind: &str| all.iter().find(|(block, _)| block["type"] == kind).unwrap();
        let (level, definition) = find("mod:light_sensor:level");
        assert_eq!(level["fields"]["SOCKET"], "A0");
        assert_eq!(definition["message0"], "light level %1");
        assert_eq!(definition["output"], "Number");
        let options = &definition["args0"][0]["options"];
        assert_eq!(
            options,
            &json!([["A0", "A0"], ["A2", "A2"], ["A4", "A4"], ["A6", "A6"]])
        );
        let (level_event, passes) = find("mod:light_sensor:when_level");
        assert_eq!(passes["message0"], "when light level %1 %2 %3");
        assert_eq!(passes["style"], "hat_blocks");
        assert_eq!(
            passes["args0"][1]["options"],
            json!([[">", "above"], ["<", "below"]])
        );
        assert_eq!(passes["args0"][2]["max"], 100);
        assert_eq!(passes["args0"][2]["value"], 50);
        assert_eq!(level_event["fields"]["SOCKET"], "A0");
        let (_, closer) = find("mod:distance:when_closer");
        assert_eq!(
            closer["args0"][1]["max"], 350,
            "distance keeps its own limit"
        );
        let (_, button) = find("mod:led_button:is_pressed");
        let digital = button["args0"][0]["options"].as_array().unwrap();
        assert!(digital.iter().all(|option| option[0] != "A0"));
    }

    #[test]
    fn a_limit_starts_where_its_block_says_inside_the_range_of_its_reading() {
        use zonk_engine::{Compare, Field, Span};

        const READINGS: &[Field] = &[Field {
            name: "lux",
            kind: Type::Number,
            shown: &[],
            range: Some(Span {
                least: -10,
                most: 900,
                rearm: 5,
            }),
        }];
        let text = |action| BlockText {
            kind: "mod:meter:when_bright".into(),
            drawer: Drawer::Events,
            parts: Vec::new(),
            signal: "lux".into(),
            pattern: action,
            readings: READINGS,
            commands: &[],
            slots: &[Slot::Socket, Slot::Limit],
        };
        let bright = When {
            field: 0,
            watch: Watch::Passes {
                compare: Some(Compare::Above),
                start: 400,
            },
        };
        assert_eq!(
            limit(&text(Pattern::When(bright))),
            json!({ "type": "field_number", "name": "LIMIT", "value": 400, "min": -10, "max": 900 })
        );
        let elsewhere = When { field: 1, ..bright };
        assert_eq!(
            limit(&text(Pattern::When(elsewhere))),
            json!({ "type": "field_number", "name": "LIMIT", "value": 400 }),
            "a reading it hasn't has no range to keep inside"
        );
        assert_eq!(
            limit(&text(Pattern::Do(zonk_engine::Do { command: "set" }))),
            json!({ "type": "field_number", "name": "LIMIT", "value": 0 })
        );
    }

    #[test]
    fn a_block_draws_the_inputs_its_driver_declares_even_ones_no_built_in_driver_has() {
        use zonk_engine::{Choice, Input, Value};

        const TURNS: Slot = Slot::Input(Input {
            name: "turns",
            field: "TURNS",
            kind: InputKind::Number { start: 3.0 },
        });
        const WAY: Slot = Slot::Input(Input {
            name: "way",
            field: "WAY",
            kind: InputKind::Choice(&[
                Choice {
                    shown: "clockwise",
                    id: "right",
                    value: Value::Boolean(true),
                },
                Choice {
                    shown: "back",
                    id: "left",
                    value: Value::Boolean(false),
                },
            ]),
        });
        const NAME: Slot = Slot::Input(Input {
            name: "name",
            field: "NAME",
            kind: InputKind::Text { start: "Ada" },
        });
        let (modules, _) = everything();
        let module = modules.modules().first().unwrap();
        let words = |text: &str| Piece::Words(text.into());
        let spin = BlockText {
            kind: "mod:fan:spin".into(),
            drawer: Drawer::Sound,
            parts: vec![
                words("spin "),
                Piece::Slot(TURNS),
                words(" times "),
                Piece::Slot(WAY),
                words(" for "),
                Piece::Slot(NAME),
                words(" on "),
                Piece::Slot(Slot::Socket),
            ],
            signal: "fan".into(),
            pattern: Pattern::Do(zonk_engine::Do { command: "spin" }),
            readings: &[],
            commands: &[],
            slots: &[Slot::Socket, TURNS, WAY, NAME],
        };
        let drawn = module_block(module, &spin, &["D5".into()]);
        let definition = &drawn.definition;
        assert_eq!(definition["message0"], "spin %1 times %2 for %3 on %4");
        assert_eq!(
            definition["args0"][0],
            json!({ "type": "input_value", "name": "TURNS", "check": "Number" })
        );
        assert_eq!(
            definition["args0"][1],
            json!({ "type": "field_dropdown", "name": "WAY", "options": [["clockwise", "right"], ["back", "left"]] })
        );
        assert_eq!(
            definition["args0"][2],
            json!({ "type": "input_value", "name": "NAME" })
        );
        let start = &drawn.start;
        assert_eq!(start["inputs"]["TURNS"]["shadow"]["fields"]["NUM"], 3.0);
        assert_eq!(start["inputs"]["NAME"]["shadow"]["fields"]["TEXT"], "Ada");
        assert_eq!(
            start["fields"]["WAY"],
            Json::Null,
            "a list starts on its first choice"
        );
    }

    #[test]
    fn temperature_offers_both_scales_and_humidity_gives_a_number() {
        let (_, blocks) = everything();
        let all = dragged_out(&blocks);
        let find = |kind: &str| all.iter().find(|(block, _)| block["type"] == kind).unwrap();
        let (temperature, definition) = find("mod:temp_humidity:temperature");
        assert_eq!(temperature["fields"]["SOCKET"], "D5");
        assert_eq!(definition["message0"], "temperature %1 in %2");
        assert_eq!(definition["output"], "Number");
        assert_eq!(definition["style"], "sensors_blocks");
        assert_eq!(
            definition["args0"][1],
            json!({ "type": "field_dropdown", "name": "SCALE", "options": [["°C", "C"], ["°F", "F"]] })
        );
        let (_, humidity) = find("mod:temp_humidity:humidity");
        assert_eq!(humidity["message0"], "humidity %1");
        assert_eq!(humidity["output"], "Number");
    }
}
