//! The blocks the editor offers, in the form Blockly reads. Module blocks come from their files.

use serde_json::{Map, Value as Json, json};
use zonk_board::Sockets;
use zonk_engine::{
    self as engine, BLOCK_WORDS, BooleanChoice, BuiltIn, Drawer, GROWS, Grows, Holds, InputKind,
    Item, Menu, Pattern, Pick, Row, Shows, Slot, Start, StartBlock, StepBlock, Takes, Type,
    ValueBlock, Watch, When, Words, names,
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
    /// A heading that comes before it in its drawer.
    heading: Option<&'static str>,
    start: Json,
}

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
            let label = offer
                .heading
                .map(|text| json!({ "kind": "label", "text": text }));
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
        "grows": GROWS.iter().map(grows).collect::<Vec<_>>(),
        "toolbox": { "kind": "categoryToolbox", "contents": drawers },
        "notes": note_names(),
        "modules": modules.modules().iter().map(|module| json!({
            "id": module.id(),
            "name": module.name(),
            "tested": module.tested(),
        })).collect::<Vec<_>>(),
    })
}

/// A block that grows, as the page's `grow.js` builds it: its rows, what one more part adds and
/// what its end adds. A row of a part gets the part's number after each of its names.
fn grows(grows: &Grows) -> Json {
    let row = |row: &Row| match *row {
        Row::Value { name, says, takes } => {
            let checks: Vec<Json> = takes.iter().map(|&kind| Kind::from(kind).check()).collect();
            json!({ "kind": "value", "name": name, "says": says, "check": checks })
        }
        Row::Says { name, says } => json!({ "kind": "says", "name": name, "says": says }),
        Row::Typed { name, says, field } => {
            json!({ "kind": "says", "name": name, "says": says, "field": field })
        }
        Row::Stack { name } => json!({ "kind": "stack", "name": name }),
    };
    let rows = |rows: &[Row]| rows.iter().map(row).collect::<Vec<_>>();
    let drawer = BLOCK_WORDS
        .iter()
        .find(|words| words.block == grows.block)
        .and_then(|words| words.drawer);
    json!({
        "type": grows.block.kind(),
        "style": format!("{}_blocks", drawer.map_or("", Drawer::id)),
        "tooltip": grows.tip,
        "inputsInline": grows.one_line,
        "first": rows(grows.first),
        "part": rows(grows.part),
        "least": grows.least,
        "countsFrom": grows.counts_from,
        "end": rows(grows.end),
        "endSays": grows.end_says,
        "saved": { "middles": grows.parts_saved_as, "end": grows.end_saved_as },
        "words": {
            "add": grows.buttons.add,
            "takeOff": grows.buttons.take_off,
            "addEnd": grows.buttons.add_end,
            "takeOffEnd": grows.buttons.take_off_end,
        },
    })
}

/// The built-in blocks, drawn from the engine's table of what each one says.
fn built_in() -> Vec<Offer> {
    BLOCK_WORDS.iter().flat_map(drawn).collect()
}

/// One built-in block as its drawer offers it: once, or once for each choice of its list.
fn drawn(words: &Words) -> Vec<Offer> {
    let block = words.block;
    let mut offer = if block.about().drawn_by_page {
        drawn_by_page(block, words.drawer, starts_as(block))
    } else {
        defined(words)
    };
    for &(place, start) in words.starts {
        let Some((name, _)) = words.slot(place) else {
            continue;
        };
        offer = match start {
            Start::Number(number) => with_shadow(offer, name, &typed_number(number)),
            Start::Text(text) => with_shadow(offer, name, &typed_text(text)),
            Start::True => {
                let picked = json!({
                    "type": ValueBlock::Boolean.kind(),
                    "fields": { BooleanChoice::FIELD: BooleanChoice::True.name() },
                });
                with_shadow(offer, name, &picked)
            }
            // A space for a list has no typing box, so a block that reads a list comes out of
            // its drawer with a real block there, which a student can take out. The page puts a
            // list variable there instead, once there is one.
            Start::Numbers(numbers) => with_list(offer, name, numbers),
        };
    }
    match words.each() {
        Some(menu) => one_for_each(&offer, menu),
        None => vec![offer],
    }
}

/// A block defined here, from its words.
fn defined(words: &Words) -> Offer {
    let block = words.block;
    let args = words.shows.iter().filter_map(|shows| arg(words, *shows));
    let shape = Shape::from(block.shape());
    let mut offer = offer(
        block.kind(),
        words.drawer,
        shape,
        words.says,
        args.collect(),
        words.tip,
    );
    offer.heading = words.heading;
    if let Some(extension) = extension(block) {
        set(&mut offer.definition, "extensions", json!([extension]));
    }
    if words.drawer.is_none() {
        // These are only used inside other blocks, so they have no drawer to take a style from.
        set(&mut offer.definition, "style", "math_blocks".into());
    }
    offer
}

/// What one of the things a block shows is to Blockly.
fn arg(words: &Words, shows: Shows) -> Option<Json> {
    Some(match shows {
        Shows::Slot(place) => {
            let (name, takes) = words.slot(place)?;
            let mut slot = if takes == Takes::Stack {
                json!({ "type": "input_statement", "name": name })
            } else {
                json!({ "type": "input_value", "name": name })
            };
            match takes {
                Takes::Value(kind) => set(&mut slot, "check", Kind::from(kind).check()),
                Takes::Condition => set(&mut slot, "check", Kind::Boolean.check()),
                Takes::List => set(&mut slot, "check", any_list()),
                // The page's script lets only a variable's block in, of the type of the list's
                // items.
                Takes::Variable => set(&mut slot, "check", json!(SIMPLE_TYPES)),
                // The page's script gives an item's space the type of the list beside it.
                Takes::AnyValue | Takes::Stack | Takes::Item => {}
            }
            slot
        }
        Shows::NewLine => json!({ "type": "input_end_row" }),
        Shows::Message => json!({ "type": "field_zonk_message", "name": names::MESSAGE }),
        Shows::Variable(holds) => {
            let lists = list_types();
            match holds {
                // A variable holds a value of any type, lists included.
                Holds::Any => variable(&[SIMPLE_TYPES, lists].concat(), "Number"),
                Holds::Number => variable(&["Number"], "Number"),
                Holds::List => variable(&lists, lists[0]),
            }
        }
        Shows::Pick(menu) => {
            let options: Vec<[&str; 2]> = menu
                .words
                .iter()
                .zip(menu.names)
                .map(|(says, name)| [*says, *name])
                .collect();
            json!({ "type": "field_dropdown", "name": menu.field, "options": options })
        }
        Shows::TypedNumber => json!({ "type": "field_number", "name": names::NUM, "value": 0 }),
        Shows::TypedText => json!({ "type": "field_input", "name": names::TEXT, "text": "" }),
    })
}

/// The extension of Blockly's that the page's script finishes this block with, if it has one.
fn extension(block: BuiltIn) -> Option<&'static str> {
    match block {
        BuiltIn::Step(step) => match step {
            StepBlock::For => Some("zonk_for"),
            StepBlock::SetVariable => Some("zonk_typed_variable"),
            // Each item's space gets the type of the list beside it.
            StepBlock::ListAdd
            | StepBlock::ListReplace
            | StepBlock::ListDelete
            | StepBlock::ListClear
            | StepBlock::ListRemove
            | StepBlock::ListInsert => Some("zonk_list_items"),
            StepBlock::Broadcast
            | StepBlock::BroadcastWait
            | StepBlock::Wait
            | StepBlock::WaitUntil
            | StepBlock::Repeat
            | StepBlock::RepeatWhileUntil
            | StepBlock::Forever
            | StepBlock::If
            | StepBlock::Switch
            | StepBlock::Stop
            | StepBlock::ChangeVariable
            | StepBlock::Print
            | StepBlock::Log
            | StepBlock::ResetTimer
            | StepBlock::SetTempo
            | StepBlock::SetMorseDot
            | StepBlock::Call
            | StepBlock::SetInput
            | StepBlock::ChangeInput
            | StepBlock::Return
            | StepBlock::ReturnValue => None,
        },
        BuiltIn::Value(value) => match value {
            ValueBlock::Compare => Some("zonk_same_type"),
            ValueBlock::GetVariable => Some("zonk_typed_variable"),
            ValueBlock::ListJoin => Some("zonk_list_join"),
            ValueBlock::ListSort => Some("zonk_list_sort"),
            ValueBlock::ListReverse => Some("zonk_list_same"),
            ValueBlock::ListItem
            | ValueBlock::ListLength
            | ValueBlock::ListIsEmpty
            | ValueBlock::ListContains
            | ValueBlock::ListPosition
            | ValueBlock::ListLast
            | ValueBlock::ListRandom => Some("zonk_list_items"),
            ValueBlock::Math
            | ValueBlock::Remainder
            | ValueBlock::WholePart
            | ValueBlock::Round
            | ValueBlock::Random
            | ValueBlock::NumberAsString
            | ValueBlock::Format
            | ValueBlock::Join
            | ValueBlock::StringTimes
            | ValueBlock::Length
            | ValueBlock::Lowercase
            | ValueBlock::AsNumber
            | ValueBlock::Boolean
            | ValueBlock::And
            | ValueBlock::Or
            | ValueBlock::Not
            | ValueBlock::Contains
            | ValueBlock::IsNumber
            | ValueBlock::BooleanAsString
            | ValueBlock::Ask
            | ValueBlock::AskNumber
            | ValueBlock::Timer
            | ValueBlock::Number
            | ValueBlock::Text
            | ValueBlock::CallValue
            | ValueBlock::Input
            | ValueBlock::List
            | ValueBlock::Split
            | ValueBlock::ListToString
            | ValueBlock::Letters
            | ValueBlock::Letter
            | ValueBlock::ListSum
            | ValueBlock::ListAverage
            | ValueBlock::ListSmallest
            | ValueBlock::ListLargest
            | ValueBlock::Numbers => None,
        },
        BuiltIn::Starts(
            StartBlock::WhenStarted | StartBlock::WhenReceived | StartBlock::Function,
        ) => None,
    }
}

/// The settings a block the page draws starts with in its drawer, besides what is in its slots.
fn starts_as(block: BuiltIn) -> Json {
    match block {
        BuiltIn::Step(StepBlock::Switch) => {
            json!({ "extraState": { "cases": 1, "default": false, "type": "Number" } })
        }
        // The list block comes with one space. "+" adds more, and its menu picks what it holds.
        BuiltIn::Value(ValueBlock::List) => number_list(&[0.0]),
        // One "if": "+" adds an else if, and "+ else" adds the else.
        BuiltIn::Step(StepBlock::If) => json!({}),
        // The rest start as they are. Only the blocks the page draws are asked.
        BuiltIn::Starts(
            StartBlock::WhenStarted | StartBlock::WhenReceived | StartBlock::Function,
        )
        | BuiltIn::Step(
            StepBlock::Broadcast
            | StepBlock::BroadcastWait
            | StepBlock::Wait
            | StepBlock::WaitUntil
            | StepBlock::Repeat
            | StepBlock::RepeatWhileUntil
            | StepBlock::Forever
            | StepBlock::Stop
            | StepBlock::SetVariable
            | StepBlock::ChangeVariable
            | StepBlock::Print
            | StepBlock::Log
            | StepBlock::ResetTimer
            | StepBlock::SetTempo
            | StepBlock::SetMorseDot
            | StepBlock::Call
            | StepBlock::SetInput
            | StepBlock::ChangeInput
            | StepBlock::Return
            | StepBlock::ReturnValue
            | StepBlock::ListAdd
            | StepBlock::ListReplace
            | StepBlock::ListDelete
            | StepBlock::ListClear
            | StepBlock::ListRemove
            | StepBlock::ListInsert
            | StepBlock::For,
        )
        | BuiltIn::Value(
            ValueBlock::Math
            | ValueBlock::Remainder
            | ValueBlock::WholePart
            | ValueBlock::Round
            | ValueBlock::Random
            | ValueBlock::NumberAsString
            | ValueBlock::Format
            | ValueBlock::Join
            | ValueBlock::StringTimes
            | ValueBlock::Length
            | ValueBlock::Lowercase
            | ValueBlock::AsNumber
            | ValueBlock::Boolean
            | ValueBlock::Compare
            | ValueBlock::And
            | ValueBlock::Or
            | ValueBlock::Not
            | ValueBlock::Contains
            | ValueBlock::IsNumber
            | ValueBlock::BooleanAsString
            | ValueBlock::GetVariable
            | ValueBlock::Ask
            | ValueBlock::AskNumber
            | ValueBlock::Timer
            | ValueBlock::Number
            | ValueBlock::Text
            | ValueBlock::CallValue
            | ValueBlock::Input
            | ValueBlock::ListItem
            | ValueBlock::ListLength
            | ValueBlock::ListIsEmpty
            | ValueBlock::ListContains
            | ValueBlock::ListJoin
            | ValueBlock::ListPosition
            | ValueBlock::ListLast
            | ValueBlock::ListRandom
            | ValueBlock::Split
            | ValueBlock::ListToString
            | ValueBlock::Letters
            | ValueBlock::Letter
            | ValueBlock::ListSum
            | ValueBlock::ListAverage
            | ValueBlock::ListSmallest
            | ValueBlock::ListLargest
            | ValueBlock::ListSort
            | ValueBlock::ListReverse
            | ValueBlock::Numbers,
        ) => json!({}),
    }
}

/// The types that aren't lists, as Blockly's checks name them.
const SIMPLE_TYPES: [&str; 3] = ["Number", "String", "Boolean"];

/// The three list types, as Blockly's checks name them.
fn list_types() -> [&'static str; 3] {
    Item::ALL.map(|item| Type::List(item).check())
}

/// A menu of the variables of these types. Messages are kept as variables too, so the list
/// names the types it wants. The editor shows the variables that exist. Blockly looks for the
/// name `VAR` when it renames or deletes a variable.
fn variable(types: &[&str], first: &str) -> Json {
    json!({
        "type": "field_zonk_variable", "name": names::VAR,
        "variableTypes": types, "defaultType": first,
    })
}

/// A number that can be typed over.
fn typed_number(number: f64) -> Json {
    json!({ "type": "zonk_number", "fields": { names::NUM: number } })
}

/// The settings of a list of numbers, with a typing box for each of these. The block's menu
/// changes what it holds.
fn number_list(values: &[f64]) -> Json {
    let inputs: Map<String, Json> = values
        .iter()
        .enumerate()
        .map(|(place, value)| {
            (
                format!("{}{place}", names::ITEM),
                json!({ "shadow": typed_number(*value) }),
            )
        })
        .collect();
    json!({
        "fields": { names::TYPE: Item::Number.kind().check() },
        "extraState": { "items": values.len() },
        "inputs": inputs,
    })
}

/// Starts a slot with a real list of these numbers in it.
fn with_list(mut offer: Offer, slot: &str, numbers: &[f64]) -> Offer {
    let mut block = json!({ "type": ValueBlock::List.kind() });
    if let (Some(block), Json::Object(settings)) = (block.as_object_mut(), number_list(numbers)) {
        block.extend(settings);
    }
    if let Some(start) = offer.start.as_object_mut() {
        let inputs = start
            .entry("inputs")
            .or_insert_with(|| Json::Object(Map::new()));
        set(inputs, slot, json!({ "block": block }));
    }
    offer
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
        Pattern::When(When {
            watch: Watch::TurnsTrue,
            ..
        })
        | Pattern::ForATime(_)
        | Pattern::Tune(_)
        | Pattern::Morse(_)
        | Pattern::Do(_)
        | Pattern::Give(_)
        | Pattern::Remembered(_) => (0, None),
    };
    let mut limit = Map::new();
    limit.insert("type".into(), json!("field_number"));
    limit.insert("name".into(), json!(names::LIMIT));
    limit.insert("value".into(), json!(start));
    if let Some(range) = range {
        limit.insert("min".into(), json!(range.least));
        limit.insert("max".into(), json!(range.most));
    }
    Json::Object(limit)
}

/// A limit's range in each unit its block can pick, so the page keeps the number inside the
/// range of the unit picked: 350 cm is about 137.8 inches. Each end is rounded to the nearest
/// tenth, which is as close as a kid needs; the engine keeps the limit inside the range anyway.
/// `None` for a block with no limit, no unit to pick, or no range.
fn limits(block: &BlockText) -> Option<Json> {
    const TENTHS: f64 = 10.0;
    let Pattern::When(When {
        field,
        watch: Watch::Passes { .. },
    }) = block.pattern
    else {
        return None;
    };
    let range = block.readings.get(field).and_then(|found| found.range)?;
    if !block.slots.contains(&Slot::Limit) {
        return None;
    }
    let units = block.slots.iter().find_map(|slot| match slot {
        Slot::Units(units) => Some(units),
        // Picks the one slot of units out of all the block's slots.
        _ => None,
    })?;
    let ranges: Map<String, Json> = units
        .units
        .iter()
        .map(|unit| {
            let [least, most] = [range.least, range.most].map(|end| {
                let end = f64::from(end);
                let changed = unit.change.map_or(end, |change| change.of(end));
                (changed * TENTHS).round() / TENTHS
            });
            // A change can turn the numbers around.
            let (min, max) = (least.min(most), least.max(most));
            (unit.id.to_string(), json!({ "min": min, "max": max }))
        })
        .collect();
    Some(json!({ "field": units.field, "ranges": ranges }))
}

/// A module's block, from the words in its file.
fn module_block(module: &Module, block: &BlockText, sockets: &[String]) -> Offer {
    let shape = Shape::from(block.pattern.shape());
    let mut words = String::new();
    let mut slots = Vec::new();
    let mut numbers = Vec::new();
    let mut strings = Vec::new();
    let mut fields = Map::new();
    let mut after_slot = false;
    for part in &block.parts {
        let follows_slot = after_slot;
        after_slot = matches!(part, Piece::Slot(_));
        let slot = match part {
            Piece::Words(text) => {
                // Blockly reads every digit after a `%` as the slot's number, so digits straight
                // after a slot go in a label of their own: `{socket}2` is `%1%2`, not `%12`.
                let digits =
                    text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len();
                if digits > 0 && follows_slot {
                    let (label, rest) = text.split_at(digits);
                    slots.push(json!({ "type": "field_label", "text": label }));
                    words.push_str(&format!("%{}", slots.len()));
                    words.push_str(&escape(rest));
                } else {
                    words.push_str(&escape(text));
                }
                continue;
            }
            Piece::Slot(slot) => slot,
        };
        slots.push(match slot {
            Slot::Socket => {
                fields.insert(names::SOCKET.into(), json!(module.default_socket()));
                socket(sockets)
            }
            // The units a reading can be given in, as its part's driver declares them.
            Slot::Units(units) => {
                let options: Vec<(&str, &str)> = units
                    .units
                    .iter()
                    .map(|unit| (unit.shown.as_ref(), unit.id.as_ref()))
                    .collect();
                choices(&units.field, &options)
            }
            Slot::Note => {
                fields.insert(names::NOTE.into(), json!("C4"));
                notes()
            }
            Slot::Tune => json!({ "type": "field_zonk_tune", "name": names::TUNE }),
            Slot::Code => {
                json!({ "type": "field_zonk_morse", "name": names::CODE, "text": "... --- ..." })
            }
            Slot::Limit => limit(block),
            Slot::Seconds => {
                numbers.push((names::SECONDS, 0.25));
                number(names::SECONDS)
            }
            Slot::Compare => choices(names::COMPARE, &[(">", "above"), ("<", "below")]),
            Slot::Input(input) => match &input.kind {
                InputKind::Number { start } => {
                    numbers.push((input.field.as_ref(), *start));
                    number(&input.field)
                }
                InputKind::Text { start } => {
                    strings.push((input.field.as_ref(), start.as_ref()));
                    any(&input.field)
                }
                InputKind::Choice(list) => {
                    let options: Vec<(&str, &str)> = list
                        .iter()
                        .map(|choice| (choice.shown.as_ref(), choice.id.as_ref()))
                        .collect();
                    choices(&input.field, &options)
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
    if let Some(limits) = limits(block) {
        set(&mut made.definition, "zonk_limits", limits);
    }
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
        heading: None,
        start: json!({ "kind": "block", "type": kind }),
    }
}

/// A built-in block the page's script draws, so it has no definition here, offered in a drawer
/// with these settings.
fn drawn_by_page(built_in: BuiltIn, drawer: Option<Drawer>, settings: Json) -> Offer {
    let mut start = json!({ "kind": "block", "type": built_in.kind() });
    if let (Some(start), Json::Object(settings)) = (start.as_object_mut(), settings) {
        start.extend(settings);
    }
    Offer {
        definition: Json::Null,
        drawer,
        heading: None,
        start,
    }
}

/// The check of a slot that takes a list of any item type.
fn any_list() -> Json {
    Json::from(Item::ALL.map(|item| Kind::List(item).check()).to_vec())
}

fn set(json: &mut Json, key: &str, value: Json) {
    if let Some(object) = json.as_object_mut() {
        object.insert(key.to_owned(), value);
    }
}

/// Fills slots with numbers that can be typed over.
fn with_numbers(offer: Offer, numbers: &[(&str, f64)]) -> Offer {
    numbers.iter().fold(offer, |offer, (slot, number)| {
        with_shadow(offer, slot, &typed_number(*number))
    })
}

/// Fills slots with strings that can be typed over.
fn with_strings(offer: Offer, strings: &[(&str, &str)]) -> Offer {
    strings.iter().fold(offer, |offer, (slot, text)| {
        with_shadow(offer, slot, &typed_text(text))
    })
}

/// A string that can be typed over.
fn typed_text(text: &str) -> Json {
    json!({ "type": "zonk_text", "fields": { names::TEXT: text } })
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
fn one_for_each(offer: &Offer, menu: Menu) -> Vec<Offer> {
    let copies = menu.names.iter().map(|choice| {
        let mut copy = offer.clone();
        set(&mut copy.start, "fields", json!({ menu.field: choice }));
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

fn any(name: &str) -> Json {
    slot(name, Kind::Any)
}

fn choices(name: &str, options: &[(&str, &str)]) -> Json {
    json!({ "type": "field_dropdown", "name": name, "options": options })
}

fn socket(sockets: &[String]) -> Json {
    let options: Vec<[&String; 2]> = sockets.iter().map(|socket| [socket, socket]).collect();
    json!({ "type": "field_zonk_socket", "name": names::SOCKET, "options": options })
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
    json!({ "type": "field_dropdown", "name": names::NOTE, "options": options })
}

#[cfg(test)]
mod tests {
    use std::{
        collections::{BTreeMap, BTreeSet},
        sync::LazyLock,
    };

    use zonk_engine::Program;

    use super::*;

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
    const PAGE_SCRIPTS: [&str; 2] = ["functions.js", "lists.js"];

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
    fn the_page_and_the_engine_stop_at_the_same_number_of_parts() {
        let most = format!("export const MOST_PARTS = {};", engine::MOST_PARTS);
        assert!(script("grow.js").contains(&most), "grow.js lacks: {most}");
    }

    /// One of the page's scripts.
    fn script(name: &str) -> String {
        let path = format!("{}/../../web/editor/{name}", env!("CARGO_MANIFEST_DIR"));
        std::fs::read_to_string(path).unwrap()
    }

    /// The simple types, each with the name `type-list.js` gives it for the other scripts.
    const NAMED_BY_THE_PAGE: [(Type, &str); 3] = [
        (Type::Number, "NUMBER"),
        (Type::String, "STRING"),
        (Type::Boolean, "BOOLEAN"),
    ];

    /// How a script writes a type: by the name `type-list.js` gives it, never as a string.
    fn named_by_the_page(kind: Type) -> String {
        let simple = |kind: Type| {
            let found = NAMED_BY_THE_PAGE.iter().find(|(named, _)| *named == kind);
            found.map_or("", |(_, name)| name)
        };
        match kind {
            Type::List(item) => format!("listOf({})", simple(item.kind())),
            kind => simple(kind).to_owned(),
        }
    }

    #[test]
    fn the_pages_list_of_types_has_every_type_of_the_engine_under_its_names() {
        let list = script("type-list.js");
        for (kind, constant) in NAMED_BY_THE_PAGE {
            let (check, name) = (kind.check(), kind.name());
            let named = format!("export const {constant} = \"{check}\";");
            assert!(list.contains(&named), "{named}");
            let row = format!("{{ type: {constant}, name: \"{name}\", ");
            assert!(list.contains(&row), "{row}");
        }
        for item in Item::ALL {
            let list_type = Type::List(item);
            let (check, name) = (list_type.check(), list_type.name());
            let of = named_by_the_page(item.kind());
            let row = format!("{{ type: \"{check}\", item: {of}, name: \"{name}\", ");
            assert!(list.contains(&row), "{row}");
        }
        // And no type the engine doesn't have.
        assert_eq!(list.matches("{ type: ").count(), 3 + 2 * Item::ALL.len());
    }

    #[test]
    fn only_the_pages_list_of_types_writes_the_name_of_a_type() {
        let folder = format!("{}/../../web/editor", env!("CARGO_MANIFEST_DIR"));
        let mut read = 0;
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if !name.ends_with(".js") || name == "type-list.js" {
                continue;
            }
            read += 1;
            let text = std::fs::read_to_string(&path).unwrap();
            for kind in [Type::Number, Type::String, Type::Boolean]
                .into_iter()
                .chain(Item::ALL.map(Type::List))
            {
                for quote in ['"', '\'', '`'] {
                    let written = format!("{quote}{}{quote}", kind.check());
                    assert!(!text.contains(&written), "{name} writes {written}");
                }
            }
        }
        assert!(read > 10, "only {read} scripts were read");
    }

    #[test]
    fn the_page_draws_the_blocks_the_engine_lists_for_it_with_their_slots() {
        let scripts: Vec<String> = PAGE_SCRIPTS.iter().map(|name| script(name)).collect();
        let drawn: BTreeMap<String, &str> =
            scripts.iter().flat_map(|script| drawn_in(script)).collect();
        // The blocks that grow by parts are built from a description, not drawn by a script.
        let described = |built_in: &BuiltIn| GROWS.iter().any(|grows| grows.block == *built_in);
        let listed: BTreeSet<&str> = BuiltIn::ALL
            .into_iter()
            .filter(|built_in| built_in.about().drawn_by_page && !described(built_in))
            .map(BuiltIn::kind)
            .collect();
        assert_eq!(
            drawn.keys().map(String::as_str).collect::<BTreeSet<_>>(),
            listed
        );
        for built_in in BuiltIn::ALL {
            let about = built_in.about();
            if !about.drawn_by_page || described(&built_in) {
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
                    let check = named_by_the_page(kind);
                    let typed = format!("appendValueInput(\"{name}\").setCheck({check})");
                    assert!(own.contains(&typed), "{} {name}", about.kind);
                }
            }
        }
    }

    /// Every name the description of a block that grows sends: of a row, a space or a box.
    fn names_sent(grows: &Json) -> BTreeSet<String> {
        let rows = ["first", "part", "end"]
            .into_iter()
            .flat_map(|rows| array(grows, rows));
        rows.flat_map(|row| [&row["name"], &row["field"]])
            .filter_map(|name| name.as_str().map(str::to_owned))
            .collect()
    }

    #[test]
    fn a_block_that_grows_is_sent_as_its_description_says() {
        let (_, blocks) = everything();
        let sent = array(&blocks, "grows");
        assert_eq!(sent.len(), GROWS.len());
        let found = |kind: &str| sent.iter().find(|grows| grows["type"] == kind).unwrap();
        let when = found("zonk_if");
        assert_eq!(when["style"], "control_blocks");
        assert_eq!(when["inputsInline"], true);
        assert_eq!(
            when["first"],
            json!([
                { "kind": "value", "name": "CONDITION", "says": "if", "check": ["Boolean"] },
                { "kind": "says", "name": "THEN", "says": "then" },
                { "kind": "stack", "name": "DO" },
            ])
        );
        assert_eq!(when["part"][0]["says"], "else if");
        assert_eq!(
            (&when["least"], &when["countsFrom"]),
            (&json!(0), &json!(1))
        );
        assert_eq!(
            when["saved"],
            json!({ "middles": "elseIfs", "end": "else" })
        );
        assert_eq!(when["endSays"], "else");
        let switch = found("zonk_switch");
        assert_eq!(switch["first"][0]["check"], json!(["Number", "String"]));
        assert_eq!(
            switch["part"],
            json!([
                { "kind": "says", "name": "CASE_ROW", "says": "case", "field": "CASE" },
                { "kind": "stack", "name": "DO" },
            ])
        );
        assert_eq!(
            (&switch["least"], &switch["countsFrom"]),
            (&json!(1), &json!(0))
        );
        assert_eq!(
            switch["saved"],
            json!({ "middles": "cases", "end": "default" })
        );
        assert_eq!(switch["words"]["addEnd"], "Add the default");
        for grows in sent {
            assert!(!grows["tooltip"].as_str().unwrap().is_empty());
            // It has no definition of the other kind, so nothing draws it twice.
            let kind = &grows["type"];
            assert!(
                array(&blocks, "blocks")
                    .iter()
                    .all(|block| block["type"] != *kind)
            );
        }
    }

    #[test]
    fn the_scripts_that_build_a_block_that_grows_name_none_of_its_rows() {
        let (_, blocks) = everything();
        let names: BTreeSet<String> = array(&blocks, "grows")
            .iter()
            .flat_map(names_sent)
            .collect();
        assert!(
            names.contains("CONDITION") && names.contains("CASE_ROW"),
            "{names:?}"
        );
        for name in ["grow.js", "switch.js"] {
            let text = script(name);
            for sent in &names {
                for quote in ['"', '\'', '`'] {
                    let written = format!("{quote}{sent}");
                    assert!(!text.contains(&written), "{name} names {sent}");
                }
            }
        }
        // The "if" has no script of its own any more.
        let folder = format!("{}/../../web/editor", env!("CARGO_MANIFEST_DIR"));
        assert!(!std::path::Path::new(&folder).join("if.js").exists());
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

    /// The page's definition of a block of a module named `lamp` whose text is this.
    fn lamp_saying(text: &str) -> Json {
        let file = format!(
            r#"schema = 1
            id = "lamp"
            name = "lamp"
            sockets = "digital"
            works_at = ["3.3V"]
            [signals]
            light = {{ type = "digital_out", pin = 1 }}
            [[blocks]]
            id = "set"
            category = "motion"
            text = "{text}"
            use = "light.set""#
        );
        let modules = Modules::read(&[("lamp.toml".into(), file)], &sockets());
        assert!(modules.problems().is_empty(), "{:?}", modules.problems());
        let blocks = editor_blocks(&modules, &sockets());
        definition(&blocks, "mod:lamp:set").clone()
    }

    /// The slot numbers a block's words use, in order.
    fn slot_numbers(message: &str) -> Vec<usize> {
        let mut numbers = Vec::new();
        let mut rest = message.replace("%%", "");
        while let Some(at) = rest.find('%') {
            rest = rest.split_off(at + 1);
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            numbers.push(digits.parse().unwrap());
        }
        numbers
    }

    #[test]
    fn a_digit_straight_after_a_slot_is_words_and_not_part_of_its_number() {
        let lamp = lamp_saying("lamp {socket}2 {on_off}");
        let message = lamp["message0"].as_str().unwrap();
        assert_eq!(message, "lamp %1%2 %3");
        assert_eq!(slot_numbers(message), [1, 2, 3]);
        let args = array(&lamp, "args0");
        assert_eq!(args.len(), 3);
        assert_eq!(args[1], json!({ "type": "field_label", "text": "2" }));
        let longer = lamp_saying("{on_off}25 times on {socket}");
        assert_eq!(longer["message0"], "%1%2 times on %3");
        assert_eq!(array(&longer, "args0")[1]["text"], "25");
    }

    #[test]
    fn digits_apart_from_a_slot_stay_in_the_words() {
        assert_eq!(
            lamp_saying("lamp {socket} 2 {on_off}")["message0"],
            "lamp %1 2 %2"
        );
        assert_eq!(
            lamp_saying("2{socket} lamp {on_off}")["message0"],
            "2%1 lamp %2"
        );
        assert_eq!(
            lamp_saying("lamp {socket}% {on_off}")["message0"],
            "lamp %1%% %2"
        );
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
    fn a_limit_carries_its_range_in_each_unit_its_block_can_pick() {
        let (_, blocks) = everything();
        let all = dragged_out(&blocks);
        let find = |kind: &str| all.iter().find(|(_, made)| made["type"] == kind).unwrap();
        let (_, closer) = find("mod:distance:when_closer");
        let limits = &closer["zonk_limits"];
        assert_eq!(limits["field"], "UNIT");
        assert_eq!(limits["ranges"]["cm"], json!({ "min": 0.0, "max": 350.0 }));
        let inches = &limits["ranges"]["in"];
        assert_eq!(inches["min"], 0.0);
        let most = inches["max"].as_f64().unwrap();
        assert!(
            (most - 137.8).abs() < 1e-9,
            "350 cm is about 137.8 inches, not {most}"
        );
        assert_eq!(
            limits["ranges"].as_object().unwrap().len(),
            2,
            "one range for each unit"
        );
        assert_eq!(closer["args0"][1]["min"], 0, "a new block starts in cm");
        assert_eq!(closer["args0"][1]["max"], 350);
    }

    #[test]
    fn a_limit_with_no_unit_to_pick_keeps_its_range_alone() {
        let (_, blocks) = everything();
        let all = dragged_out(&blocks);
        let find = |kind: &str| all.iter().find(|(_, made)| made["type"] == kind).unwrap();
        let (_, level) = find("mod:light_sensor:when_level");
        assert_eq!(level["args0"][2]["min"], 0);
        assert_eq!(level["args0"][2]["max"], 100);
        assert_eq!(level["zonk_limits"], Json::Null, "it has no unit to follow");
        let (_, distance) = find("mod:distance:distance");
        assert_eq!(
            distance["zonk_limits"],
            Json::Null,
            "a unit with no limit has nothing to follow it"
        );
    }

    #[test]
    fn a_limit_starts_where_its_block_says_inside_the_range_of_its_reading() {
        use std::borrow::Cow::Borrowed;

        use zonk_engine::{Compare, Field, Span};

        const READINGS: &[Field] = &[Field {
            name: Borrowed("lux"),
            kind: Type::Number,
            shown: Borrowed(&[]),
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
            readings: Borrowed(READINGS),
            commands: Borrowed(&[]),
            slots: vec![Slot::Socket, Slot::Limit].into(),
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
            limit(&text(Pattern::Do(zonk_engine::Do {
                command: Borrowed("set")
            }))),
            json!({ "type": "field_number", "name": "LIMIT", "value": 0 })
        );
    }

    #[test]
    fn a_limit_s_range_follows_each_unit_s_change_even_one_that_turns_it_around() {
        use std::borrow::Cow::Borrowed;

        use zonk_engine::{Change, Compare, Field, Span, Unit, Units};

        const READINGS: &[Field] = &[Field {
            name: Borrowed("celsius"),
            kind: Type::Number,
            shown: Borrowed(&[]),
            range: Some(Span {
                least: 0,
                most: 50,
                rearm: 1,
            }),
        }];
        const UNITS: &[Unit] = &[
            Unit {
                id: Borrowed("c"),
                shown: Borrowed("°C"),
                change: None,
            },
            Unit {
                id: Borrowed("f"),
                shown: Borrowed("°F"),
                change: Some(Change {
                    times: 9.0,
                    over: 5.0,
                    plus: 32.0,
                }),
            },
            Unit {
                id: Borrowed("below"),
                shown: Borrowed("below 50"),
                change: Some(Change {
                    times: -1.0,
                    over: 1.0,
                    plus: 50.0,
                }),
            },
        ];
        let unit = Slot::Units(Units {
            name: Borrowed("unit"),
            field: Borrowed("UNIT"),
            units: Borrowed(UNITS),
        });
        let hot = When {
            field: 0,
            watch: Watch::Passes {
                compare: Some(Compare::Above),
                start: 30,
            },
        };
        let text = |pattern, slots: Vec<Slot>| BlockText {
            kind: "mod:thermometer:when_hot".into(),
            drawer: Drawer::Events,
            parts: Vec::new(),
            signal: "celsius".into(),
            pattern,
            readings: Borrowed(READINGS),
            commands: Borrowed(&[]),
            slots: slots.into(),
        };
        let slots = vec![Slot::Socket, Slot::Limit, unit.clone()];
        assert_eq!(
            limits(&text(Pattern::When(hot), slots.clone())),
            Some(json!({ "field": "UNIT", "ranges": {
                "c": { "min": 0.0, "max": 50.0 },
                "f": { "min": 32.0, "max": 122.0 },
                "below": { "min": 0.0, "max": 50.0 },
            } }))
        );
        let elsewhere = When { field: 1, ..hot };
        assert_eq!(
            limits(&text(Pattern::When(elsewhere), slots)),
            None,
            "a reading it hasn't has no range to follow"
        );
        assert_eq!(
            limits(&text(Pattern::When(hot), vec![Slot::Socket, unit])),
            None,
            "a block with no limit has nothing to keep in range"
        );
    }

    #[test]
    fn a_block_draws_the_inputs_its_driver_declares_even_ones_no_built_in_driver_has() {
        use std::borrow::Cow::Borrowed;

        use zonk_engine::{Choice, Input, Value};

        const TURNS: Slot = Slot::Input(Input {
            name: Borrowed("turns"),
            field: Borrowed("TURNS"),
            kind: InputKind::Number { start: 3.0 },
        });
        const WAY: Slot = Slot::Input(Input {
            name: Borrowed("way"),
            field: Borrowed("WAY"),
            kind: InputKind::Choice(Borrowed(&[
                Choice {
                    shown: Borrowed("clockwise"),
                    id: Borrowed("right"),
                    value: Value::Boolean(true),
                },
                Choice {
                    shown: Borrowed("back"),
                    id: Borrowed("left"),
                    value: Value::Boolean(false),
                },
            ])),
        });
        const NAME: Slot = Slot::Input(Input {
            name: Borrowed("name"),
            field: Borrowed("NAME"),
            kind: InputKind::Text {
                start: Borrowed("Ada"),
            },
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
            pattern: Pattern::Do(zonk_engine::Do {
                command: Borrowed("spin"),
            }),
            readings: Borrowed(&[]),
            commands: Borrowed(&[]),
            slots: vec![Slot::Socket, TURNS, WAY, NAME].into(),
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
