//! The blocks the editor offers, in the form Blockly reads. Module blocks come from their files.

use serde_json::{Map, Value as Json, json};
use zonk_board::Sockets;
use zonk_engine::{self as engine, Action, Drawer, Slot, Type};
use zonk_modules::{BlockText, Module, Modules, Part};

/// The drawers that start with a button, and its words and what it does in the editor.
const BUTTONS: [(Drawer, &str, &str); 2] = [
    (Drawer::Variables, "New variable", "zonk_new_variable"),
    (Drawer::Functions, "Make a function", "zonk_new_function"),
];
const NOTES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];
const FURTHEST_CM: u32 = 350;
const HIGHEST_LEVEL: u32 = 100;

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
    /// Any type: a variable's block takes the type of its variable, and the log writes anything.
    Any,
}

impl From<Type> for Kind {
    fn from(kind: Type) -> Self {
        match kind {
            Type::Number => Self::Number,
            Type::String => Self::String,
            Type::Boolean => Self::Boolean,
        }
    }
}

impl Kind {
    fn check(self) -> Json {
        match self {
            Self::Number => json!("Number"),
            Self::String => json!("String"),
            Self::Boolean => json!("Boolean"),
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
const LABELS: [(&str, &str); 1] = [("zonk_join", "Strings")];

/// Everything the editor needs to know about blocks.
pub fn editor_blocks(modules: &Modules, sockets: &Sockets) -> Json {
    let mut offers = built_in();
    for module in &modules.modules {
        offers.extend(
            module
                .blocks
                .iter()
                .map(|block| module_block(module, block, module.sockets.names(sockets))),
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
                "categorystyle": format!("{id}_category"),
                "cssconfig": {
                    "icon": format!("blocklyToolboxCategoryIcon zonk-drawer-icon zonk-icon-{id}"),
                },
                "contents": inside,
            })
        })
    });
    let drawers: Vec<Json> = drawers.collect();
    let mut definitions: Vec<&Json> = offers.iter().map(|offer| &offer.definition).collect();
    // A block with several signs is offered once for each, and defined once.
    definitions.dedup();
    json!({
        "blocks": definitions,
        "toolbox": { "kind": "categoryToolbox", "contents": drawers },
        "modules": modules.modules.iter().map(|module| json!({
            "id": module.id,
            "name": module.name,
            "tested": module.tested,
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
    offers.push(offer(
        "zonk_timer",
        Some(Drawer::Sensors),
        Shape::Gives(Kind::Number),
        "timer",
        vec![],
        "Seconds since the project started or the timer was reset.",
    ));
    offers.push(offer(
        "zonk_reset_timer",
        Some(Drawer::Sensors),
        Shape::Step,
        "reset timer",
        vec![],
        "Sets the timer back to 0.",
    ));
    offers.push(with_numbers(
        offer(
            "zonk_set_tempo",
            Some(Drawer::Sound),
            Shape::Step,
            "set tempo to %1 beats per minute",
            vec![number("TEMPO")],
            "How fast tunes play. It doesn't change \"play note\".",
        ),
        &[("TEMPO", 120.0)],
    ));
    offers.push(with_numbers(
        offer(
            "zonk_set_morse_dot",
            Some(Drawer::Sound),
            Shape::Step,
            "set Morse dot to %1 seconds",
            vec![number("SECONDS")],
            "How long a Morse code dot lasts. A dash is three times as long.",
        ),
        &[("SECONDS", 0.15)],
    ));
    // These are only used inside other blocks, so they have no drawer.
    for (kind, gives, field) in [
        (
            "zonk_number",
            Kind::Number,
            json!({ "type": "field_number", "name": "NUM", "value": 0 }),
        ),
        (
            "zonk_text",
            Kind::String,
            json!({ "type": "field_input", "name": "TEXT", "text": "" }),
        ),
    ] {
        let mut made = offer(kind, None, Shape::Gives(gives), "%1", vec![field], "");
        set(&mut made.definition, "style", "math_blocks".into());
        offers.push(made);
    }
    offers
}

fn events() -> Vec<Offer> {
    vec![
        offer(
            "zonk_when_started",
            Some(Drawer::Events),
            Shape::Event,
            "when started",
            vec![],
            "Runs the blocks below when you press ZONK!, or when the Pi turns on.",
        ),
        offer(
            "zonk_when_received",
            Some(Drawer::Events),
            Shape::Event,
            "when I receive %1",
            vec![message()],
            "Runs the blocks below when another stack broadcasts this message.",
        ),
        offer(
            "zonk_broadcast",
            Some(Drawer::Events),
            Shape::Step,
            "broadcast %1",
            vec![message()],
            "Starts every \"when I receive\" stack with this message.",
        ),
        offer(
            "zonk_broadcast_wait",
            Some(Drawer::Events),
            Shape::Step,
            "broadcast %1 and wait",
            vec![message()],
            "Starts every stack with this message, and waits until they are done.",
        ),
    ]
}

fn control() -> Vec<Offer> {
    let step = |kind, words, slots, tip| {
        offer(kind, Some(Drawer::Control), Shape::Step, words, slots, tip)
    };
    let repeat_while_until = step(
        "zonk_repeat_while_until",
        "repeat %1 %2 %3 %4",
        vec![
            choices("MODE", &[("while", "while"), ("until", "until")]),
            boolean("CONDITION"),
            new_line(),
            inside("DO"),
        ],
        "Runs the blocks inside again and again, while this is true or until it is. \
         It checks before each time.",
    );
    let mut offers = vec![
        with_numbers(
            step(
                "zonk_wait",
                "wait %1 seconds",
                vec![number("SECONDS")],
                "Waits before going on. Other stacks keep going.",
            ),
            &[("SECONDS", 1.0)],
        ),
        with_numbers(
            step(
                "zonk_repeat",
                "repeat %1 %2 %3",
                vec![number("TIMES"), new_line(), inside("DO")],
                "Runs the blocks inside this many times.",
            ),
            &[("TIMES", 10.0)],
        ),
        step(
            "zonk_forever",
            "forever %1 %2",
            vec![new_line(), inside("DO")],
            "Runs the blocks inside again and again, until the project stops or a \
             \"stop this loop\" inside it.",
        ),
        step(
            "zonk_if",
            "if %1 then %2 %3",
            vec![boolean("CONDITION"), new_line(), inside("DO")],
            "Runs the blocks inside only if this is true.",
        ),
        step(
            "zonk_if_else",
            "if %1 then %2 %3 else %4 %5",
            vec![
                boolean("CONDITION"),
                new_line(),
                inside("DO"),
                new_line(),
                inside("ELSE"),
            ],
            "Runs the first blocks if this is true, and the others if it isn't.",
        ),
        step(
            "zonk_wait_until",
            "wait until %1",
            vec![boolean("CONDITION")],
            "Waits until this is true.",
        ),
    ];
    offers.extend(one_for_each(
        &repeat_while_until,
        "MODE",
        &["while", "until"],
    ));
    offers.push(step(
        "zonk_stop",
        "stop %1",
        vec![choices(
            "WHAT",
            &[
                ("this stack", "this"),
                ("this loop", "loop"),
                ("other stacks", "others"),
                ("everything", "all"),
            ],
        )],
        "Stops this stack, the loop it is in, the other stacks, or the whole project. \
         This loop means the closest loop around it.",
    ));
    offers
}

fn math() -> Vec<Offer> {
    let gives = |kind, words, slots, tip| {
        offer(
            kind,
            Some(Drawer::Operators),
            Shape::Gives(Kind::Number),
            words,
            slots,
            tip,
        )
    };
    let pair = [("A", 0.0), ("B", 0.0)];
    let mut offers = Vec::new();
    let sums = choices(
        "OP",
        &[
            ("+", "plus"),
            ("−", "minus"),
            ("×", "times"),
            ("÷", "divide"),
        ],
    );
    let sum = gives(
        "zonk_math",
        "%1 %2 %3",
        vec![number("A"), sums, number("B")],
        "Does a sum with two numbers. Pick the sign from the list.",
    );
    offers.extend(one_for_each(
        &with_numbers(sum, &pair),
        "OP",
        &["plus", "minus", "times", "divide"],
    ));
    offers.push(with_numbers(
        gives(
            "zonk_remainder",
            "remainder of %1 ÷ %2",
            vec![number("A"), number("B")],
            "What is left over after dividing. 7 ÷ 3 leaves 1.",
        ),
        &pair,
    ));
    offers.push(with_numbers(
        gives(
            "zonk_round",
            "round %1",
            vec![number("NUMBER")],
            "The nearest whole number.",
        ),
        &[("NUMBER", 0.0)],
    ));
    offers.push(with_numbers(
        gives(
            "zonk_random",
            "random number from %1 to %2",
            vec![number("FROM"), number("TO")],
            "A surprise number. Both ends are included.",
        ),
        &[("FROM", 1.0), ("TO", 10.0)],
    ));
    let string = |kind, words, slots, tip| {
        offer(
            kind,
            Some(Drawer::Operators),
            Shape::Gives(Kind::String),
            words,
            slots,
            tip,
        )
    };
    offers.push(with_numbers(
        string(
            "zonk_number_as_string",
            "%1 as a string",
            vec![number("NUMBER")],
            "Writes this number as a string, such as \"2.5\".",
        ),
        &[("NUMBER", 0.0)],
    ));
    offers.push(with_numbers(
        string(
            "zonk_format",
            "format %1 with %2 decimal places",
            vec![number("NUMBER"), number("PLACES")],
            "Writes this number as a string, rounded to this many places after the point.",
        ),
        &[("NUMBER", 2.675), ("PLACES", 2.0)],
    ));
    offers
}

/// The string blocks that work like math. They go in the Operators drawer, under their own
/// heading. The ones that give true or false are in [`logic`].
fn strings() -> Vec<Offer> {
    let gives = |kind, gives, words, slots, tip| {
        offer(
            kind,
            Some(Drawer::Operators),
            Shape::Gives(gives),
            words,
            slots,
            tip,
        )
    };
    vec![
        with_strings(
            gives(
                "zonk_join",
                Kind::String,
                "%1 + %2",
                vec![string("A"), string("B")],
                "Joins two strings into one: \"ice\" + \"cream\" is \"icecream\".",
            ),
            &[("A", "ice"), ("B", "cream")],
        ),
        with_numbers(
            with_strings(
                gives(
                    "zonk_string_times",
                    Kind::String,
                    "%1 × %2",
                    vec![string("TEXT"), number("TIMES")],
                    "This string, this many times in a row: \"ha\" × 3 is \"hahaha\".",
                ),
                &[("TEXT", "ha")],
            ),
            &[("TIMES", 3.0)],
        ),
        with_strings(
            gives(
                "zonk_length",
                Kind::Number,
                "length of %1",
                vec![string("TEXT")],
                "How many letters, digits, spaces and symbols this string has.",
            ),
            &[("TEXT", "hello")],
        ),
        with_strings(
            gives(
                "zonk_lowercase",
                Kind::String,
                "%1 in lowercase",
                vec![string("TEXT")],
                "This string with no capitals. Use it to compare without capitals.",
            ),
            &[("TEXT", "Hello")],
        ),
        with_strings(
            gives(
                "zonk_as_number",
                Kind::Number,
                "%1 as a number",
                vec![string("TEXT")],
                "The number written in this string. Stops if it isn't a number.",
            ),
            &[("TEXT", "42")],
        ),
    ]
}

fn logic() -> Vec<Offer> {
    let gives = |kind, words, slots, tip| {
        offer(
            kind,
            Some(Drawer::Logic),
            Shape::Gives(Kind::Boolean),
            words,
            slots,
            tip,
        )
    };
    let mut offers = one_for_each(
        &gives(
            "zonk_boolean",
            "%1",
            vec![choices("BOOL", &[("true", "true"), ("false", "false")])],
            "True or false.",
        ),
        "BOOL",
        &["true", "false"],
    );
    let signs = choices(
        "OP",
        &[
            ("<", "less"),
            ("≤", "less_or_equal"),
            ("=", "equal"),
            ("≠", "not_equal"),
            ("≥", "more_or_equal"),
            (">", "more"),
        ],
    );
    let mut compare = gives(
        "zonk_compare",
        "%1 %2 %3",
        vec![any("A"), signs, any("B")],
        "Compares two values of the same type. Strings go in dictionary order, and capitals count.",
    );
    set(
        &mut compare.definition,
        "extensions",
        json!(["zonk_same_type"]),
    );
    offers.extend(one_for_each(
        &with_numbers(compare, &[("A", 0.0), ("B", 0.0)]),
        "OP",
        &[
            "less",
            "less_or_equal",
            "equal",
            "not_equal",
            "more_or_equal",
            "more",
        ],
    ));
    offers.push(gives(
        "zonk_and",
        "%1 and %2",
        vec![boolean("A"), boolean("B")],
        "True if both of these are true.",
    ));
    offers.push(gives(
        "zonk_or",
        "%1 or %2",
        vec![boolean("A"), boolean("B")],
        "True if at least one of these is true.",
    ));
    offers.push(gives(
        "zonk_not",
        "not %1",
        vec![boolean("A")],
        "True if this is false.",
    ));
    offers.push(with_strings(
        gives(
            "zonk_contains",
            "%1 contains %2",
            vec![string("TEXT"), string("PART")],
            "True if the second string is inside the first. Capitals count.",
        ),
        &[("TEXT", "butterfly"), ("PART", "fly")],
    ));
    offers.push(with_strings(
        gives(
            "zonk_is_number",
            "is %1 a number?",
            vec![string("TEXT")],
            "True if this string is a number that \"as a number\" can read.",
        ),
        &[("TEXT", "42")],
    ));
    offers.push(with_shadow(
        offer(
            "zonk_boolean_as_string",
            Some(Drawer::Logic),
            Shape::Gives(Kind::String),
            "%1 as a string",
            vec![boolean("VALUE")],
            "Writes this boolean as a string: \"true\" or \"false\".",
        ),
        "VALUE",
        &json!({ "type": "zonk_boolean", "fields": { "BOOL": "true" } }),
    ));
    offers
}

/// Blockly looks for these names when it renames or deletes a variable.
fn variables() -> Vec<Offer> {
    let variable = |types: &[&str]| {
        // Messages are kept as variables too, so this list names the types it wants. The editor
        // shows the variables that exist.
        json!({
            "type": "field_zonk_variable", "name": "VAR",
            "variableTypes": types, "defaultType": "Number",
        })
    };
    let typed = ["Number", "String", "Boolean"];
    let mut get = offer(
        "variables_get",
        Some(Drawer::Variables),
        Shape::Gives(Kind::Any),
        "%1",
        vec![variable(&typed)],
        "What is in this variable. Its shape shows its type.",
    );
    let mut put = offer(
        "variables_set",
        Some(Drawer::Variables),
        Shape::Step,
        "set %1 to %2",
        vec![variable(&typed), any("VALUE")],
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
            offer(
                "math_change",
                Some(Drawer::Variables),
                Shape::Step,
                "change %1 by %2",
                vec![variable(&["Number"]), number("DELTA")],
                "Adds to a number variable. Use a minus number to take away.",
            ),
            &[("DELTA", 1.0)],
        ),
        with_strings(
            offer(
                "zonk_print",
                Some(Drawer::Variables),
                Shape::Step,
                "print %1",
                vec![any("TEXT")],
                "Shows this in the console while your project runs. It isn't saved. Any type fits.",
            ),
            &[("TEXT", "hello")],
        ),
        with_strings(
            offer(
                "zonk_ask",
                Some(Drawer::Variables),
                Shape::Gives(Kind::String),
                "ask %1",
                vec![string("QUESTION")],
                "Prints this question in the console and waits for an answer typed there. Gives the answer as a string. The other stacks keep going.",
            ),
            &[("QUESTION", "What's your name?")],
        ),
        with_strings(
            offer(
                "zonk_ask_number",
                Some(Drawer::Variables),
                Shape::Gives(Kind::Number),
                "ask for a number %1",
                vec![string("QUESTION")],
                "Prints this question in the console and waits for a number typed there. Asks again if the answer isn't a number.",
            ),
            &[("QUESTION", "How many?")],
        ),
        with_strings(
            offer(
                "zonk_log",
                Some(Drawer::Variables),
                Shape::Step,
                "log %1",
                vec![any("TEXT")],
                "Writes this in your project's log on the Pi, with the time, so you can look later. Any type fits.",
            ),
            &[("TEXT", "hello")],
        ),
    ]
}

/// A module's block, from the words in its file.
fn module_block(module: &Module, block: &BlockText, sockets: &[String]) -> Offer {
    let shape = match block.action.shape() {
        engine::Shape::Event => Shape::Event,
        engine::Shape::Step => Shape::Step,
        engine::Shape::Gives(kind) => Shape::Gives(Kind::from(kind)),
    };
    let mut words = String::new();
    let mut slots = Vec::new();
    let mut numbers = Vec::new();
    let mut strings = Vec::new();
    let mut fields = Map::new();
    for part in &block.parts {
        let slot = match part {
            Part::Words(text) => {
                words.push_str(&escape(text));
                continue;
            }
            Part::Slot(slot) => *slot,
        };
        slots.push(match slot {
            Slot::Socket => {
                fields.insert("SOCKET".into(), json!(module.default_socket));
                socket(sockets)
            }
            Slot::OnOff => choices("STATE", &[("on", "on"), ("off", "off")]),
            Slot::Unit => choices("UNIT", &[("cm", "cm"), ("inches", "in")]),
            Slot::Scale => choices("SCALE", &[("°C", "C"), ("°F", "F")]),
            Slot::Note => {
                fields.insert("NOTE".into(), json!("C4"));
                notes()
            }
            Slot::Tune => json!({ "type": "field_zonk_tune", "name": "TUNE" }),
            Slot::Code => {
                json!({ "type": "field_zonk_morse", "name": "CODE", "text": "... --- ..." })
            }
            Slot::Limit if block.action == Action::CloserThan => json!({
                "type": "field_number", "name": "LIMIT",
                "value": 20, "min": 0, "max": FURTHEST_CM,
            }),
            // A level, from 0 to 100.
            Slot::Limit => json!({
                "type": "field_number", "name": "LIMIT",
                "value": 50, "min": 0, "max": HIGHEST_LEVEL,
            }),
            Slot::Seconds => {
                numbers.push(("SECONDS", 0.25));
                number("SECONDS")
            }
            Slot::Hz => {
                numbers.push(("HZ", 440.0));
                number("HZ")
            }
            // The middle, so the first try shows which way is which.
            Slot::Degrees => {
                numbers.push(("DEGREES", 90.0));
                number("DEGREES")
            }
            Slot::Text => {
                strings.push(("TEXT", "hello"));
                any("TEXT")
            }
            Slot::Line => choices("LINE", &[("1", "1"), ("2", "2")]),
            Slot::Compare => choices("COMPARE", &[(">", "above"), ("<", "below")]),
            // A blue, so the first try shows that the numbers mix.
            Slot::Red => {
                numbers.push(("RED", 0.0));
                number("RED")
            }
            Slot::Green => {
                numbers.push(("GREEN", 128.0));
                number("GREEN")
            }
            Slot::Blue => {
                numbers.push(("BLUE", 255.0));
                number("BLUE")
            }
        });
        words.push_str(&format!("%{}", slots.len()));
    }
    let drawer = block.drawer;
    let tip = format!("For the {}.", module.name);
    let mut made = offer(&block.kind, Some(drawer), shape, &words, slots, &tip);
    // The page draws it before the words, in their color.
    let icon = module.icon.as_ref().map_or_else(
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

/// The same block once for each choice, so each choice can be seen in the drawer.
fn one_for_each(offer: &Offer, field: &str, choices: &[&str]) -> Vec<Offer> {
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

fn string(name: &str) -> Json {
    slot(name, Kind::String)
}

fn boolean(name: &str) -> Json {
    slot(name, Kind::Boolean)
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

fn choices(name: &str, options: &[(&str, &str)]) -> Json {
    json!({ "type": "field_dropdown", "name": name, "options": options })
}

fn socket(sockets: &[String]) -> Json {
    let options: Vec<[&String; 2]> = sockets.iter().map(|socket| [socket, socket]).collect();
    json!({ "type": "field_zonk_socket", "name": "SOCKET", "options": options })
}

/// Every note from C3 to C7.
fn notes() -> Json {
    let named = (3..=6).flat_map(|octave| NOTES.map(|note| format!("{note}{octave}")));
    let options: Vec<[String; 2]> = named
        .chain(std::iter::once("C7".to_owned()))
        .map(|note| [note.replace('#', "♯"), note])
        .collect();
    json!({ "type": "field_dropdown", "name": "NOTE", "options": options })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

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

    /// Each block as it would be saved right after it is dragged out of its drawer.
    fn dragged_out(blocks: &Json) -> Vec<(Json, &Json)> {
        let drawers = array(&blocks["toolbox"], "contents").iter();
        drawers
            .flat_map(|drawer| array(drawer, "contents"))
            .filter(|start| start["kind"] == "block")
            .enumerate()
            .map(|(number, start)| {
                let mut definitions = array(blocks, "blocks").iter();
                let definition = definitions.find(|found| found["type"] == start["type"]);
                let definition = definition.unwrap();
                let mut saved = start.clone();
                saved["id"] = json!(format!("b{number}"));
                for field in array(definition, "args0") {
                    let name = field["name"].as_str().unwrap_or_default();
                    let first = match field["type"].as_str().unwrap() {
                        "field_dropdown" | "field_zonk_socket" => field["options"][0][1].clone(),
                        "field_number" => field["value"].clone(),
                        "field_zonk_morse" => field["text"].clone(),
                        "field_zonk_tune" => json!("tune"),
                        "field_zonk_variable" | "field_zonk_message" => json!({ "id": "v" }),
                        _ => continue,
                    };
                    if saved["fields"][name].is_null() {
                        saved["fields"][name] = first;
                    }
                }
                let inputs = saved.get_mut("inputs").and_then(Json::as_object_mut);
                let inputs = inputs.into_iter().flatten();
                for (_, input) in inputs {
                    input["shadow"]["id"] = json!("shadow");
                }
                (saved, definition)
            })
            .collect()
    }

    #[test]
    fn each_engine_type_has_its_own_check() {
        let checks: BTreeSet<String> = [Type::Number, Type::String, Type::Boolean]
            .map(|kind| Kind::from(kind).check().to_string())
            .into_iter()
            .collect();
        assert_eq!(checks.len(), 3, "{checks:?}");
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
            });
            let read = Program::read(&project.to_string(), &catalog);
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
        modules
            .modules
            .retain(|module| module.id != "relay" && module.id != "servo");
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
            ("zonk_if", vec![slot("CONDITION", &b)]),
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
        let typed = json!(["Number", "String", "Boolean"]);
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
        assert!(math[label..].contains(&"zonk_as_number".to_owned()));
        for moved in ["zonk_contains", "zonk_is_number"] {
            assert!(!math.contains(&moved.to_owned()), "{moved}");
        }
        let logic = drawer("Logic");
        assert_eq!(
            logic,
            [
                "zonk_boolean",
                "zonk_boolean",
                "zonk_compare",
                "zonk_compare",
                "zonk_compare",
                "zonk_compare",
                "zonk_compare",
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
        let shown: Vec<&Json> = array(found, "contents")
            .iter()
            .filter(|item| item["type"] == "zonk_compare")
            .map(|item| &item["fields"]["OP"])
            .collect();
        assert_eq!(
            shown,
            [
                "less",
                "less_or_equal",
                "equal",
                "not_equal",
                "more_or_equal",
                "more"
            ]
        );
        assert_eq!(definition(&blocks, "zonk_and")["style"], "logic_blocks");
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
        for module in &modules.modules {
            let icon = module.icon.as_deref().unwrap();
            for block in &module.blocks {
                assert_eq!(
                    definition(&blocks, &block.kind)["zonk_icon"],
                    format!("/brand/icons/parts/{icon}.svg"),
                    "{}",
                    block.kind
                );
            }
        }
        let mut modules = modules;
        for module in &mut modules.modules {
            module.icon = None;
        }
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
