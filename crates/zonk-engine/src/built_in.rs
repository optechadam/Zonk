//! The blocks built into Zonk, as opposed to the ones module files describe: each one's name, its
//! shape, its slots and their types, and its choices. The compiler reads them from here, and the
//! editor draws them from here, so the two can't disagree.

use crate::{catalog::Shape, list::Item, names, value::Type};

/// What goes in one of a block's slots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Takes {
    /// A value of this type.
    Value(Type),
    /// A boolean. Left empty, it counts as false.
    Condition,
    /// A value of any type, or of the type of what the block names, such as its variable.
    AnyValue,
    /// A list, of any item type.
    List,
    /// A value of the item type of the block's list.
    Item,
    /// A variable's block, which names the variable the block sets. It is never read.
    Variable,
    /// Blocks inside it, such as a loop's.
    Stack,
}

/// A list to pick from, as a block shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Menu {
    /// The field of the block that keeps what was picked.
    pub field: &'static str,
    /// The name a saved project keeps for each choice.
    pub names: &'static [&'static str],
    /// What each choice says, in the same order.
    pub words: &'static [&'static str],
}

/// One list to pick from on a built-in block. Each choice has the name a saved project keeps, and
/// it is written once, here: the listing of the block, the compiler and the editor all take it
/// from the list's type.
pub trait Pick: Copy + Sized + 'static {
    /// The field of the block that keeps what was picked.
    const FIELD: &'static str;
    /// Every choice, in the order the list shows them.
    const ALL: &'static [Self];
    /// The name of each choice, in the same order.
    const NAMES: &'static [&'static str];
    /// What each choice says on the block, in the same order.
    const WORDS: &'static [&'static str];
    /// The list as a block shows it.
    const MENU: Menu = Menu {
        field: Self::FIELD,
        names: Self::NAMES,
        words: Self::WORDS,
    };

    /// The name a saved project keeps for it.
    fn name(self) -> &'static str;

    /// The choice a saved project kept under this name.
    #[must_use]
    fn named(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|choice| choice.name() == name)
    }
}

/// Makes the type of each list, with the name of each choice and what it says on the block.
macro_rules! choices {
    ($($(#[$about:meta])* $list:ident in $field:path {
        $($(#[$about_choice:meta])* $choice:ident = $name:literal => $words:literal,)*
    })*) => {$(
        $(#[$about])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum $list {
            $($(#[$about_choice])* $choice,)*
        }

        impl Pick for $list {
            const FIELD: &'static str = $field;
            const ALL: &'static [Self] = &[$(Self::$choice,)*];
            const NAMES: &'static [&'static str] = &[$($name,)*];
            const WORDS: &'static [&'static str] = &[$($words,)*];

            fn name(self) -> &'static str {
                match self {
                    $(Self::$choice => $name,)*
                }
            }
        }
    )*};
}

choices! {
    /// Whether a loop goes on while something is true, or until it is.
    LoopChoice in names::MODE {
        /// It goes on while it is true.
        While = "while" => "while",
        /// It goes on until it is true.
        Until = "until" => "until",
    }

    /// What a "stop" block stops.
    StopChoice in names::WHAT {
        /// The stack it is in.
        This = "this" => "this stack",
        /// The closest loop around it.
        Loop = "loop" => "this loop",
        /// Every other stack.
        Others = "others" => "other stacks",
        /// The whole project.
        All = "all" => "everything",
    }

    /// The sign of a sum.
    MathChoice in names::OP {
        /// Adds.
        Plus = "plus" => "+",
        /// Takes away.
        Minus = "minus" => "−",
        /// Multiplies.
        Times = "times" => "×",
        /// Divides.
        Divide = "divide" => "÷",
    }

    /// The value of a "true or false" block.
    BooleanChoice in names::BOOL {
        /// True.
        True = "true" => "true",
        /// False.
        False = "false" => "false",
    }

    /// How two values are compared.
    CompareChoice in names::OP {
        /// The first is less.
        Less = "less" => "<",
        /// The first is less, or they are equal.
        LessOrEqual = "less_or_equal" => "≤",
        /// They are equal.
        Equal = "equal" => "=",
        /// They aren't equal.
        NotEqual = "not_equal" => "≠",
        /// The first is more, or they are equal.
        MoreOrEqual = "more_or_equal" => "≥",
        /// The first is more.
        More = "more" => ">",
    }

    /// Which way a list is sorted.
    SortChoice in names::ORDER {
        /// The smallest first.
        Up = "up" => "up",
        /// The largest first.
        Down = "down" => "down",
    }
}

/// One built-in block, as [`BuiltIn::about`] describes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct About {
    /// The type of block, as Blockly saves it.
    pub kind: &'static str,
    /// Where it goes.
    pub shape: Shape,
    /// Its slots, by name, in the order they are worked out when it runs.
    pub slots: &'static [(&'static str, Takes)],
    /// Its fields with a list to pick from, and what each choice is saved as.
    pub choices: &'static [(&'static str, &'static [&'static str])],
    /// Built by the page's own script, because it changes to fit a function or grows. The rest
    /// are drawn from this list. The ones that grow by parts are described in `GROWS`.
    pub drawn_by_page: bool,
}

/// A block built into Zonk, by where it goes. The compiler reads each shape in its own place, so
/// it never meets a block of another shape there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltIn {
    /// It starts a stack, or holds a function's blocks.
    Starts(StartBlock),
    /// It goes in a stack and does something.
    Step(StepBlock),
    /// It goes in a slot and gives a value.
    Value(ValueBlock),
}

/// A built-in block that starts a stack, or holds a function's blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartBlock {
    /// Starts a stack when the project starts.
    WhenStarted,
    /// Starts a stack when its message is broadcast.
    WhenReceived,
    /// The blocks of a function go under it.
    Function,
}

/// A built-in block that goes in a stack and does something.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepBlock {
    /// Broadcasts a message.
    Broadcast,
    /// Broadcasts a message and waits for the stacks it starts.
    BroadcastWait,
    /// Waits some seconds.
    Wait,
    /// Waits until something is true.
    WaitUntil,
    /// Runs its blocks a number of times.
    Repeat,
    /// Runs its blocks while something is true, or until it is.
    RepeatWhileUntil,
    /// Runs its blocks again and again.
    Forever,
    /// Runs its blocks if something is true. It can hold a chain: each "else if" adds a slot
    /// `CONDITIONn` and `DOn`, counting from 1, and an `ELSE` slot runs when nothing is true.
    If,
    /// Runs the blocks of the case that matches a value, or of the default.
    Switch,
    /// Stops a stack, a loop, the other stacks or everything.
    Stop,
    /// Puts a value in a variable.
    SetVariable,
    /// Adds to a number variable.
    ChangeVariable,
    /// Shows a value in the console.
    Print,
    /// Writes a value in the project's log.
    Log,
    /// Sets the timer back to 0.
    ResetTimer,
    /// How fast tunes play.
    SetTempo,
    /// How long a Morse dot lasts.
    SetMorseDot,
    /// Runs a function.
    Call,
    /// Puts a value in one of a function's inputs.
    SetInput,
    /// Adds to a function's number input.
    ChangeInput,
    /// Leaves a function.
    Return,
    /// Leaves a function, giving back a value.
    ReturnValue,
    /// Adds a value at the end of a list variable.
    ListAdd,
    /// Puts a value in place of an item of a list variable.
    ListReplace,
    /// Takes an item out of a list variable.
    ListDelete,
    /// Takes every item out of a list variable.
    ListClear,
    /// Takes every item equal to a value out of a list variable.
    ListRemove,
    /// Puts a value in a list variable at a position, and moves the rest up.
    ListInsert,
    /// Runs its blocks once for each item of a list, with a variable set to the item.
    For,
}

/// A built-in block that goes in a slot and gives a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueBlock {
    /// Adds, takes away, multiplies or divides.
    Math,
    /// What is left after dividing.
    Remainder,
    /// How many whole times one number goes into another, rounded down.
    WholePart,
    /// The nearest whole number.
    Round,
    /// A random number.
    Random,
    /// A number written as a string.
    NumberAsString,
    /// A number written with some decimal places.
    Format,
    /// Two strings joined.
    Join,
    /// A string again and again.
    StringTimes,
    /// How long a string is.
    Length,
    /// A string with no capitals.
    Lowercase,
    /// The number a string holds.
    AsNumber,
    /// True or false.
    Boolean,
    /// Compares two values.
    Compare,
    /// Whether both are true.
    And,
    /// Whether either is true.
    Or,
    /// The opposite.
    Not,
    /// Whether a string is inside another.
    Contains,
    /// Whether a string holds a number.
    IsNumber,
    /// A boolean written as a string.
    BooleanAsString,
    /// What is in a variable.
    GetVariable,
    /// Asks a question in the console.
    Ask,
    /// Asks for a number in the console.
    AskNumber,
    /// Seconds since the start or the reset.
    Timer,
    /// A number typed in a slot.
    Number,
    /// A string typed in a slot.
    Text,
    /// Runs a function and gives back its answer.
    CallValue,
    /// One of a function's inputs.
    Input,
    /// A list of the values in its slots `ITEM0`, `ITEM1` and so on, of the item type its field
    /// `TYPE` names. With no slots, the empty list.
    List,
    /// The item at a position in a list.
    ListItem,
    /// How many items a list has.
    ListLength,
    /// Whether a list has no items.
    ListIsEmpty,
    /// Whether a value is one of a list's items.
    ListContains,
    /// Two lists of one type, as one new list.
    ListJoin,
    /// Where a value comes first in a list.
    ListPosition,
    /// The last item of a list.
    ListLast,
    /// An item of a list, picked at random.
    ListRandom,
    /// The parts of a string between each place a separator comes, as a list of strings.
    Split,
    /// A list's items written one after the other as a string, with a string between them.
    ListToString,
    /// Each letter of a string, as a list of strings.
    Letters,
    /// The letter at a position in a string.
    Letter,
    /// The numbers of a list added up.
    ListSum,
    /// The average of a list's numbers.
    ListAverage,
    /// The smallest number in a list.
    ListSmallest,
    /// The largest number in a list.
    ListLargest,
    /// A list's numbers or strings in order, as a new list.
    ListSort,
    /// A list's items from last to first, as a new list.
    ListReverse,
    /// The numbers from one number to another, as a list. A slot `BY` is how far apart they are.
    Numbers,
}

const NUMBERS: [&str; 2] = [names::A, names::B];

const fn two(names: [&'static str; 2], kind: Type) -> [(&'static str, Takes); 2] {
    [
        (names[0], Takes::Value(kind)),
        (names[1], Takes::Value(kind)),
    ]
}

const NUMBER_PAIR: [(&str, Takes); 2] = two(NUMBERS, Type::Number);
const STRING_PAIR: [(&str, Takes); 2] = two(NUMBERS, Type::String);
const ONE_NUMBER: [(&str, Takes); 1] = [(names::NUMBER, Takes::Value(Type::Number))];
const ONE_STRING: [(&str, Takes); 1] = [(names::TEXT, Takes::Value(Type::String))];
const SECONDS: [(&str, Takes); 1] = [(names::SECONDS, Takes::Value(Type::Number))];
const QUESTION: [(&str, Takes); 1] = [(names::QUESTION, Takes::Value(Type::String))];
const ANY_TEXT: [(&str, Takes); 1] = [(names::TEXT, Takes::AnyValue)];
const ANY_VALUE: [(&str, Takes); 1] = [(names::VALUE, Takes::AnyValue)];
const DELTA: [(&str, Takes); 1] = [(names::DELTA, Takes::Value(Type::Number))];
const CONDITION: [(&str, Takes); 1] = [(names::CONDITION, Takes::Condition)];
const ONE_LIST: [(&str, Takes); 1] = [(names::LIST, Takes::List)];
const NUMBER_LIST: [(&str, Takes); 1] = [(names::LIST, Takes::Value(Type::List(Item::Number)))];

impl BuiltIn {
    /// Every built-in block.
    pub const ALL: [Self; 80] = [
        Self::Starts(StartBlock::WhenStarted),
        Self::Starts(StartBlock::WhenReceived),
        Self::Step(StepBlock::Broadcast),
        Self::Step(StepBlock::BroadcastWait),
        Self::Step(StepBlock::Wait),
        Self::Step(StepBlock::WaitUntil),
        Self::Step(StepBlock::Repeat),
        Self::Step(StepBlock::RepeatWhileUntil),
        Self::Step(StepBlock::Forever),
        Self::Step(StepBlock::If),
        Self::Step(StepBlock::Switch),
        Self::Step(StepBlock::Stop),
        Self::Value(ValueBlock::Math),
        Self::Value(ValueBlock::Remainder),
        Self::Value(ValueBlock::WholePart),
        Self::Value(ValueBlock::Round),
        Self::Value(ValueBlock::Random),
        Self::Value(ValueBlock::NumberAsString),
        Self::Value(ValueBlock::Format),
        Self::Value(ValueBlock::Join),
        Self::Value(ValueBlock::StringTimes),
        Self::Value(ValueBlock::Length),
        Self::Value(ValueBlock::Lowercase),
        Self::Value(ValueBlock::AsNumber),
        Self::Value(ValueBlock::Boolean),
        Self::Value(ValueBlock::Compare),
        Self::Value(ValueBlock::And),
        Self::Value(ValueBlock::Or),
        Self::Value(ValueBlock::Not),
        Self::Value(ValueBlock::Contains),
        Self::Value(ValueBlock::IsNumber),
        Self::Value(ValueBlock::BooleanAsString),
        Self::Value(ValueBlock::GetVariable),
        Self::Step(StepBlock::SetVariable),
        Self::Step(StepBlock::ChangeVariable),
        Self::Step(StepBlock::Print),
        Self::Step(StepBlock::Log),
        Self::Value(ValueBlock::Ask),
        Self::Value(ValueBlock::AskNumber),
        Self::Value(ValueBlock::Timer),
        Self::Step(StepBlock::ResetTimer),
        Self::Step(StepBlock::SetTempo),
        Self::Step(StepBlock::SetMorseDot),
        Self::Value(ValueBlock::Number),
        Self::Value(ValueBlock::Text),
        Self::Starts(StartBlock::Function),
        Self::Step(StepBlock::Call),
        Self::Value(ValueBlock::CallValue),
        Self::Value(ValueBlock::Input),
        Self::Step(StepBlock::SetInput),
        Self::Step(StepBlock::ChangeInput),
        Self::Step(StepBlock::Return),
        Self::Step(StepBlock::ReturnValue),
        Self::Value(ValueBlock::List),
        Self::Step(StepBlock::ListAdd),
        Self::Value(ValueBlock::ListItem),
        Self::Step(StepBlock::ListReplace),
        Self::Step(StepBlock::ListDelete),
        Self::Step(StepBlock::ListClear),
        Self::Value(ValueBlock::ListLength),
        Self::Value(ValueBlock::ListIsEmpty),
        Self::Value(ValueBlock::ListContains),
        Self::Value(ValueBlock::ListJoin),
        Self::Step(StepBlock::ListRemove),
        Self::Step(StepBlock::ListInsert),
        Self::Value(ValueBlock::ListPosition),
        Self::Value(ValueBlock::ListLast),
        Self::Value(ValueBlock::ListRandom),
        Self::Value(ValueBlock::Split),
        Self::Value(ValueBlock::ListToString),
        Self::Value(ValueBlock::Letters),
        Self::Value(ValueBlock::Letter),
        Self::Value(ValueBlock::ListSum),
        Self::Value(ValueBlock::ListAverage),
        Self::Value(ValueBlock::ListSmallest),
        Self::Value(ValueBlock::ListLargest),
        Self::Value(ValueBlock::ListSort),
        Self::Value(ValueBlock::ListReverse),
        Self::Value(ValueBlock::Numbers),
        Self::Step(StepBlock::For),
    ];

    /// Everything about the block.
    #[must_use]
    pub const fn about(self) -> About {
        match self {
            Self::Starts(block) => block.about(),
            Self::Step(block) => block.about(),
            Self::Value(block) => block.about(),
        }
    }

    /// The type of block, as Blockly saves it.
    #[must_use]
    pub const fn kind(self) -> &'static str {
        self.about().kind
    }

    /// Where it goes.
    #[must_use]
    pub const fn shape(self) -> Shape {
        self.about().shape
    }

    /// Its slots, by name, in the order they are worked out.
    #[must_use]
    pub const fn slots(self) -> &'static [(&'static str, Takes)] {
        self.about().slots
    }

    /// What each choice of one of its fields is saved as. Empty if it has no such field.
    #[must_use]
    pub fn choices(self, field: &str) -> &'static [&'static str] {
        self.about()
            .choices
            .iter()
            .find(|(name, _)| *name == field)
            .map_or(&[], |(_, choices)| choices)
    }

    /// The block of this type, if it is built in.
    #[must_use]
    pub fn from_kind(kind: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|built_in| built_in.kind() == kind)
    }
}

impl StartBlock {
    /// The type of block, as Blockly saves it.
    #[must_use]
    pub const fn kind(self) -> &'static str {
        self.about().kind
    }

    /// Everything about the block.
    #[must_use]
    pub const fn about(self) -> About {
        use Shape::Event;
        match self {
            Self::WhenStarted => about("zonk_when_started", Event, &[], &[]),
            Self::WhenReceived => about("zonk_when_received", Event, &[], &[]),
            Self::Function => by_page("zonk_function", Event, &[]),
        }
    }
}

impl StepBlock {
    /// The type of block, as Blockly saves it.
    #[must_use]
    pub const fn kind(self) -> &'static str {
        self.about().kind
    }

    /// Everything about the block.
    #[must_use]
    pub const fn about(self) -> About {
        use Shape::Step;
        use Type::Number;
        match self {
            Self::Broadcast => about("zonk_broadcast", Step, &[], &[]),
            Self::BroadcastWait => about("zonk_broadcast_wait", Step, &[], &[]),
            Self::Wait => about("zonk_wait", Step, &SECONDS, &[]),
            Self::WaitUntil => about("zonk_wait_until", Step, &CONDITION, &[]),
            Self::Repeat => about(
                "zonk_repeat",
                Step,
                &[
                    (names::TIMES, Takes::Value(Number)),
                    (names::DO, Takes::Stack),
                ],
                &[],
            ),
            Self::RepeatWhileUntil => about(
                "zonk_repeat_while_until",
                Step,
                &[
                    (names::CONDITION, Takes::Condition),
                    (names::DO, Takes::Stack),
                ],
                &[(LoopChoice::FIELD, LoopChoice::NAMES)],
            ),
            Self::Forever => about("zonk_forever", Step, &[(names::DO, Takes::Stack)], &[]),
            // Each "else if" adds a slot `CONDITIONn` and `DOn`, counting from 1.
            Self::If => by_page(
                "zonk_if",
                Step,
                &[
                    (names::CONDITION, Takes::Condition),
                    (names::DO, Takes::Stack),
                    (names::ELSE, Takes::Stack),
                ],
            ),
            // Each case adds a field `CASEn` with its value and a slot `DOn` for its blocks.
            Self::Switch => by_page(
                "zonk_switch",
                Step,
                &[
                    (names::VALUE, Takes::AnyValue),
                    (names::DEFAULT, Takes::Stack),
                ],
            ),
            Self::Stop => about(
                "zonk_stop",
                Step,
                &[],
                &[(StopChoice::FIELD, StopChoice::NAMES)],
            ),
            Self::SetVariable => about("variables_set", Step, &ANY_VALUE, &[]),
            Self::ChangeVariable => about("math_change", Step, &DELTA, &[]),
            Self::Print => about("zonk_print", Step, &ANY_TEXT, &[]),
            Self::Log => about("zonk_log", Step, &ANY_TEXT, &[]),
            Self::ResetTimer => about("zonk_reset_timer", Step, &[], &[]),
            Self::SetTempo => about(
                "zonk_set_tempo",
                Step,
                &[(names::TEMPO, Takes::Value(Number))],
                &[],
            ),
            Self::SetMorseDot => about("zonk_set_morse_dot", Step, &SECONDS, &[]),
            Self::Call => by_page("zonk_call", Step, &[]),
            Self::SetInput => by_page("zonk_set_input", Step, &ANY_VALUE),
            Self::ChangeInput => by_page("zonk_change_input", Step, &DELTA),
            Self::Return => by_page("zonk_return", Step, &[]),
            Self::ReturnValue => by_page("zonk_return_value", Step, &ANY_VALUE),
            Self::ListAdd => about("zonk_list_add", Step, &[(names::ITEM, Takes::Item)], &[]),
            Self::ListReplace => about(
                "zonk_list_replace",
                Step,
                &[
                    (names::INDEX, Takes::Value(Number)),
                    (names::ITEM, Takes::Item),
                ],
                &[],
            ),
            Self::ListDelete => about(
                "zonk_list_delete",
                Step,
                &[(names::INDEX, Takes::Value(Number))],
                &[],
            ),
            Self::ListClear => about("zonk_list_clear", Step, &[], &[]),
            Self::ListRemove => about("zonk_list_remove", Step, &[(names::ITEM, Takes::Item)], &[]),
            Self::ListInsert => about(
                "zonk_list_insert",
                Step,
                &[
                    (names::ITEM, Takes::Item),
                    (names::INDEX, Takes::Value(Number)),
                ],
                &[],
            ),
            Self::For => about(
                "zonk_for",
                Step,
                &[
                    (names::VAR, Takes::Variable),
                    (names::LIST, Takes::List),
                    (names::DO, Takes::Stack),
                ],
                &[],
            ),
        }
    }
}

impl ValueBlock {
    /// The type of block, as Blockly saves it.
    #[must_use]
    pub const fn kind(self) -> &'static str {
        self.about().kind
    }

    /// Everything about the block.
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "one table, a line or two for each block"
    )]
    pub const fn about(self) -> About {
        use Shape::{Gives, GivesNamed};
        use Type::{Boolean, Number, String};
        match self {
            Self::Math => about(
                "zonk_math",
                Gives(Number),
                &NUMBER_PAIR,
                &[(MathChoice::FIELD, MathChoice::NAMES)],
            ),
            Self::Remainder => about("zonk_remainder", Gives(Number), &NUMBER_PAIR, &[]),
            Self::WholePart => about("zonk_whole_part", Gives(Number), &NUMBER_PAIR, &[]),
            Self::Round => about("zonk_round", Gives(Number), &ONE_NUMBER, &[]),
            Self::Random => about(
                "zonk_random",
                Gives(Number),
                &[
                    (names::FROM, Takes::Value(Number)),
                    (names::TO, Takes::Value(Number)),
                ],
                &[],
            ),
            Self::NumberAsString => about("zonk_number_as_string", Gives(String), &ONE_NUMBER, &[]),
            Self::Format => about(
                "zonk_format",
                Gives(String),
                &[
                    (names::NUMBER, Takes::Value(Number)),
                    (names::PLACES, Takes::Value(Number)),
                ],
                &[],
            ),
            Self::Join => about("zonk_join", Gives(String), &STRING_PAIR, &[]),
            Self::StringTimes => about(
                "zonk_string_times",
                Gives(String),
                &[
                    (names::TEXT, Takes::Value(String)),
                    (names::TIMES, Takes::Value(Number)),
                ],
                &[],
            ),
            Self::Length => about("zonk_length", Gives(Number), &ONE_STRING, &[]),
            Self::Lowercase => about("zonk_lowercase", Gives(String), &ONE_STRING, &[]),
            Self::AsNumber => about("zonk_as_number", Gives(Number), &ONE_STRING, &[]),
            Self::Boolean => about(
                "zonk_boolean",
                Gives(Boolean),
                &[],
                &[(BooleanChoice::FIELD, BooleanChoice::NAMES)],
            ),
            Self::Compare => about(
                "zonk_compare",
                Gives(Boolean),
                &[(names::A, Takes::AnyValue), (names::B, Takes::AnyValue)],
                &[(CompareChoice::FIELD, CompareChoice::NAMES)],
            ),
            Self::And => about(
                "zonk_and",
                Gives(Boolean),
                &[(names::A, Takes::Condition), (names::B, Takes::Condition)],
                &[],
            ),
            Self::Or => about(
                "zonk_or",
                Gives(Boolean),
                &[(names::A, Takes::Condition), (names::B, Takes::Condition)],
                &[],
            ),
            Self::Not => about(
                "zonk_not",
                Gives(Boolean),
                &[(names::A, Takes::Condition)],
                &[],
            ),
            Self::Contains => about(
                "zonk_contains",
                Gives(Boolean),
                &[
                    (names::TEXT, Takes::Value(String)),
                    (names::PART, Takes::Value(String)),
                ],
                &[],
            ),
            Self::IsNumber => about("zonk_is_number", Gives(Boolean), &ONE_STRING, &[]),
            Self::BooleanAsString => about(
                "zonk_boolean_as_string",
                Gives(String),
                &[(names::VALUE, Takes::Value(Boolean))],
                &[],
            ),
            Self::GetVariable => about("variables_get", GivesNamed, &[], &[]),
            Self::Ask => about("zonk_ask", Gives(String), &QUESTION, &[]),
            Self::AskNumber => about("zonk_ask_number", Gives(Number), &QUESTION, &[]),
            Self::Timer => about("zonk_timer", Gives(Number), &[], &[]),
            Self::Number => about("zonk_number", Gives(Number), &[], &[]),
            Self::Text => about("zonk_text", Gives(String), &[], &[]),
            Self::CallValue => by_page("zonk_call_value", GivesNamed, &[]),
            Self::Input => by_page("zonk_input", GivesNamed, &[]),
            // Each item adds a slot `ITEMn`, counting from 0.
            Self::List => by_page("zonk_list", GivesNamed, &[]),
            Self::ListItem => about(
                "zonk_list_item",
                GivesNamed,
                &[
                    (names::INDEX, Takes::Value(Number)),
                    (names::LIST, Takes::List),
                ],
                &[],
            ),
            Self::ListLength => about("zonk_list_length", Gives(Number), &ONE_LIST, &[]),
            Self::ListIsEmpty => about("zonk_list_is_empty", Gives(Boolean), &ONE_LIST, &[]),
            Self::ListContains => about(
                "zonk_list_contains",
                Gives(Boolean),
                &[(names::LIST, Takes::List), (names::ITEM, Takes::Item)],
                &[],
            ),
            Self::ListJoin => about(
                "zonk_list_join",
                GivesNamed,
                &[(names::A, Takes::List), (names::B, Takes::List)],
                &[],
            ),
            Self::ListPosition => about(
                "zonk_list_position",
                Gives(Number),
                &[(names::ITEM, Takes::Item), (names::LIST, Takes::List)],
                &[],
            ),
            Self::ListLast => about("zonk_list_last", GivesNamed, &ONE_LIST, &[]),
            Self::ListRandom => about("zonk_list_random", GivesNamed, &ONE_LIST, &[]),
            Self::Split => about(
                "zonk_split",
                Gives(Type::List(Item::String)),
                &[
                    (names::TEXT, Takes::Value(String)),
                    (names::BY, Takes::Value(String)),
                ],
                &[],
            ),
            Self::ListToString => about(
                "zonk_list_to_string",
                Gives(String),
                &[
                    (names::LIST, Takes::List),
                    (names::WITH, Takes::Value(String)),
                ],
                &[],
            ),
            Self::Letters => about(
                "zonk_letters",
                Gives(Type::List(Item::String)),
                &ONE_STRING,
                &[],
            ),
            Self::Letter => about(
                "zonk_letter",
                Gives(String),
                &[
                    (names::INDEX, Takes::Value(Number)),
                    (names::TEXT, Takes::Value(String)),
                ],
                &[],
            ),
            Self::ListSum => about("zonk_list_sum", Gives(Number), &NUMBER_LIST, &[]),
            Self::ListAverage => about("zonk_list_average", Gives(Number), &NUMBER_LIST, &[]),
            Self::ListSmallest => about("zonk_list_smallest", Gives(Number), &NUMBER_LIST, &[]),
            Self::ListLargest => about("zonk_list_largest", Gives(Number), &NUMBER_LIST, &[]),
            Self::ListSort => about(
                "zonk_list_sort",
                GivesNamed,
                &ONE_LIST,
                &[(SortChoice::FIELD, SortChoice::NAMES)],
            ),
            Self::ListReverse => about("zonk_list_reverse", GivesNamed, &ONE_LIST, &[]),
            // The "+ by" button adds a slot `BY`.
            Self::Numbers => by_page(
                "zonk_numbers",
                Gives(Type::List(Item::Number)),
                &[
                    (names::FROM, Takes::Value(Number)),
                    (names::TO, Takes::Value(Number)),
                ],
            ),
        }
    }
}

impl ValueBlock {
    /// The type of value it gives, if that is always the same. `None` if it gives the type of
    /// what it names: a variable, a function or one of its inputs.
    #[must_use]
    pub const fn gives(self) -> Option<Type> {
        match self.about().shape {
            Shape::Gives(kind) => Some(kind),
            // Only the first of these is the shape of a block that gives a value, which a test
            // checks for every block.
            Shape::GivesNamed | Shape::Event | Shape::Step => None,
        }
    }
}

impl From<StartBlock> for BuiltIn {
    fn from(block: StartBlock) -> Self {
        Self::Starts(block)
    }
}

impl From<StepBlock> for BuiltIn {
    fn from(block: StepBlock) -> Self {
        Self::Step(block)
    }
}

impl From<ValueBlock> for BuiltIn {
    fn from(block: ValueBlock) -> Self {
        Self::Value(block)
    }
}

/// A block drawn from this list.
const fn about(
    kind: &'static str,
    shape: Shape,
    slots: &'static [(&'static str, Takes)],
    choices: &'static [(&'static str, &'static [&'static str])],
) -> About {
    About {
        kind,
        shape,
        slots,
        choices,
        drawn_by_page: false,
    }
}

/// A block the page's script draws: a function's blocks, whose slots follow the function, and
/// blocks that grow, whose slots follow what the student added.
const fn by_page(
    kind: &'static str,
    shape: Shape,
    slots: &'static [(&'static str, Takes)],
) -> About {
    About {
        kind,
        shape,
        slots,
        choices: &[],
        drawn_by_page: true,
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, collections::BTreeSet};

    use super::*;
    use crate::{
        BlockError,
        program::{Problem, Program},
        testing::{block, block_error, catalog, number, project, slot, when_started, with_next},
    };

    /// The ID of the block being tried, and of a block in one of its slots.
    const IT: &str = "it";
    const INNER: &str = "inner";

    /// A block that fits a slot.
    fn fitting(takes: Takes) -> Option<String> {
        Some(match takes {
            // The list in these examples is always a list of numbers.
            Takes::Value(Type::Number) | Takes::AnyValue | Takes::Item => {
                block("zonk_number", INNER, r#""NUM":1"#, "")
            }
            Takes::List => return fitting(Takes::Value(Type::List(Item::Number))),
            Takes::Value(Type::String) => block("zonk_text", INNER, r#""TEXT":"hi""#, ""),
            Takes::Value(Type::Boolean) | Takes::Condition => {
                block("zonk_boolean", INNER, r#""BOOL":"true""#, "")
            }
            Takes::Value(Type::List(item)) => {
                let fields = format!(r#""VAR":{{"id":"{}"}}"#, Type::List(item).check());
                block("variables_get", INNER, &fields, "")
            }
            // The number variable of these examples, which fits their list of numbers.
            Takes::Variable => block("variables_get", INNER, r#""VAR":{"id":"n"}"#, ""),
            Takes::Stack => block("zonk_log", INNER, "", &number("TEXT", 1.0)),
        })
    }

    /// A block of the wrong type for a slot, if the slot has one type.
    fn wrong(takes: Takes) -> Option<String> {
        match takes {
            Takes::Value(Type::Number) => fitting(Takes::Value(Type::String)),
            Takes::Value(Type::String | Type::Boolean | Type::List(_)) | Takes::Condition => {
                fitting(Takes::Value(Type::Number))
            }
            // A list or an item of the wrong type has messages of its own, tried in the compiler.
            // So has a "for" loop's first space with anything but a variable's block in it.
            Takes::AnyValue | Takes::Stack | Takes::List | Takes::Item | Takes::Variable => None,
        }
    }

    /// A block made from its listing, with its list on `pick` or its first choice, and each slot
    /// filled by `fill`.
    fn example(
        built_in: BuiltIn,
        pick: Option<&str>,
        fill: impl Fn(&str, Takes) -> Option<String>,
    ) -> String {
        let changes_list = matches!(
            built_in,
            BuiltIn::Step(StepBlock::ListAdd)
                | BuiltIn::Step(StepBlock::ListReplace)
                | BuiltIn::Step(StepBlock::ListDelete)
                | BuiltIn::Step(StepBlock::ListClear)
                | BuiltIn::Step(StepBlock::ListRemove)
                | BuiltIn::Step(StepBlock::ListInsert)
        );
        let variable = if changes_list { "ListOfNumber" } else { "n" };
        let mut fields = vec![
            format!(r#""VAR":{{"id":"{variable}"}}"#),
            r#""TYPE":"Number""#.to_owned(),
            r#""MESSAGE":{"id":"go"}"#.to_owned(),
            r#""FUNCTION":"f""#.to_owned(),
            r#""INPUT":"x""#.to_owned(),
            r#""NUM":1"#.to_owned(),
            r#""TEXT":"hi""#.to_owned(),
        ];
        for (field, choices) in built_in.about().choices {
            let picked = pick.or_else(|| choices.first().copied()).unwrap();
            fields.push(format!(r#""{field}":"{picked}""#));
        }
        let mut slots = vec![number("IN_x", 1.0)];
        for &(name, takes) in built_in.slots() {
            slots.extend(fill(name, takes).map(|inside| slot(name, &inside)));
        }
        block(built_in.kind(), IT, &fields.join(","), &slots.join(","))
    }

    /// Reads a project with the block in a place it fits. Steps and values go in a loop in the
    /// function `f`, which takes the number `x` and gives a number back; a plain return goes in
    /// `g`, which gives nothing back. Events start their own stacks.
    fn compiled(built_in: BuiltIn, it: &str) -> Result<Program, Problem> {
        let mut stacks = vec![when_started(&[
            block(
                "zonk_call",
                "call_f",
                r#""FUNCTION":"f""#,
                &number("IN_x", 1.0),
            ),
            block("zonk_call", "call_g", r#""FUNCTION":"g""#, ""),
        ])];
        let define = |function: &str, below: &[String]| {
            let fields = format!(r#""FUNCTION":"{function}""#);
            with_next(&block("zonk_function", function, &fields, ""), below)
        };
        let in_f = match built_in.shape() {
            Shape::Step => Some(it.to_owned()),
            Shape::Gives(_) | Shape::GivesNamed => {
                Some(block("zonk_log", "log", "", &slot("TEXT", it)))
            }
            Shape::Event => None,
        };
        let (in_f, in_g) = match (built_in, in_f) {
            (BuiltIn::Step(StepBlock::Return), Some(it)) => (vec![], vec![it]),
            (_, in_f) => (in_f.into_iter().collect(), vec![]),
        };
        let repeat = block(
            "zonk_repeat",
            "loop",
            "",
            &[number("TIMES", 2.0), slot("DO", &with_next_all(&in_f))].join(","),
        );
        let give = block("zonk_return_value", "give", "", &number("VALUE", 1.0));
        stacks.push(define("f", &[repeat, give]));
        stacks.push(define("g", &in_g));
        if built_in.shape() == Shape::Event && built_in != BuiltIn::Starts(StartBlock::Function) {
            stacks.push(with_next(
                it,
                &[block("zonk_log", "below", "", &number("TEXT", 1.0))],
            ));
        }
        Program::read(&with_functions(&stacks), &catalog())
    }

    /// A project of these stacks, with the functions `f` and `g` and the variables of these
    /// examples.
    fn with_functions(stacks: &[String]) -> String {
        project(stacks).replacen(
            '{',
            r#"{"zonk_functions":[
                {"id":"f","name":"f","inputs":[{"id":"x","name":"x","type":"Number"}],"gives":"Number"},
                {"id":"g","name":"g","inputs":[],"gives":null}
            ],"variables":[{"id":"n","name":"n","type":"Number"},
                {"id":"ListOfNumber","name":"nums","type":"ListOfNumber"},
                {"id":"ListOfString","name":"strs","type":"ListOfString"},
                {"id":"ListOfBoolean","name":"bools","type":"ListOfBoolean"}],"#,
            1,
        )
    }

    /// Blocks one under the other, or an empty `wait` if there are none.
    fn with_next_all(blocks: &[String]) -> String {
        match blocks.split_first() {
            Some((top, below)) => with_next(top, below),
            None => block("zonk_wait", "rest", "", &number("SECONDS", 0.0)),
        }
    }

    fn problem(built_in: BuiltIn, it: &str) -> (BlockError, Option<String>) {
        let problem = compiled(built_in, it).unwrap_err();
        (block_error(&problem.error), problem.block)
    }

    /// Each choice of the block's list, or no choice if it has none.
    fn picks(built_in: BuiltIn) -> Vec<Option<&'static str>> {
        match built_in.about().choices {
            [] => vec![None],
            [(_, choices)] => choices.iter().copied().map(Some).collect(),
            more => panic!("{} has {} lists", built_in.kind(), more.len()),
        }
    }

    #[test]
    fn every_built_in_block_is_listed_once_by_its_own_type() {
        for built_in in BuiltIn::ALL {
            assert_eq!(BuiltIn::from_kind(built_in.kind()), Some(built_in));
        }
        let kinds: BTreeSet<_> = BuiltIn::ALL
            .iter()
            .map(|built_in| built_in.kind())
            .collect();
        assert_eq!(kinds.len(), BuiltIn::ALL.len());
        assert_eq!(BuiltIn::from_kind("zonk_dance"), None);
        assert_eq!(BuiltIn::Value(ValueBlock::Math).choices("OP").len(), 4);
        assert!(BuiltIn::Value(ValueBlock::Math).choices("WHAT").is_empty());
    }

    #[test]
    fn every_block_is_of_the_shape_its_listing_gives() {
        let mut counted = (0, 0, 0);
        for built_in in BuiltIn::ALL {
            let kind = built_in.kind();
            match built_in {
                BuiltIn::Starts(_) => {
                    assert_eq!(built_in.shape(), Shape::Event, "{kind}");
                    counted.0 += 1;
                }
                BuiltIn::Step(_) => {
                    assert_eq!(built_in.shape(), Shape::Step, "{kind}");
                    counted.1 += 1;
                }
                BuiltIn::Value(value) => {
                    match built_in.shape() {
                        Shape::Gives(gives) => assert_eq!(value.gives(), Some(gives), "{kind}"),
                        Shape::GivesNamed => assert_eq!(value.gives(), None, "{kind}"),
                        Shape::Event | Shape::Step => panic!("{kind} doesn't give a value"),
                    }
                    counted.2 += 1;
                }
            }
        }
        assert_eq!(counted, (3, 29, 48));
        for built_in in BuiltIn::ALL {
            let (kind, again) = match built_in {
                BuiltIn::Starts(block) => (block.kind(), BuiltIn::from(block)),
                BuiltIn::Step(block) => (block.kind(), BuiltIn::from(block)),
                BuiltIn::Value(block) => (block.kind(), BuiltIn::from(block)),
            };
            assert_eq!((kind, again), (built_in.kind(), built_in));
        }
        assert_eq!(ValueBlock::Timer.gives(), Some(Type::Number));
        assert_eq!(ValueBlock::GetVariable.gives(), None);
    }

    /// Checks one list: its names are its choices', in order, each can be read back, and a
    /// name it doesn't have is nothing.
    fn check_list<C: Pick + PartialEq + std::fmt::Debug>(field: &str, names: &[&str]) {
        assert_eq!((C::FIELD, C::NAMES), (field, names));
        assert_eq!(C::ALL.len(), names.len(), "{field}");
        for (&choice, &name) in C::ALL.iter().zip(names) {
            assert_eq!((choice.name(), C::named(name)), (name, Some(choice)));
        }
        assert_eq!(C::named("odd"), None);
    }

    #[test]
    fn each_list_keeps_the_names_saved_projects_have() {
        check_list::<LoopChoice>("MODE", &["while", "until"]);
        check_list::<StopChoice>("WHAT", &["this", "loop", "others", "all"]);
        check_list::<MathChoice>("OP", &["plus", "minus", "times", "divide"]);
        check_list::<BooleanChoice>("BOOL", &["true", "false"]);
        let compare = [
            "less",
            "less_or_equal",
            "equal",
            "not_equal",
            "more_or_equal",
            "more",
        ];
        check_list::<CompareChoice>("OP", &compare);
        check_list::<SortChoice>("ORDER", &["up", "down"]);
        let with_lists = BuiltIn::ALL.into_iter();
        let lists: usize = with_lists
            .map(|built_in| built_in.about().choices.len())
            .sum();
        assert_eq!(lists, 6, "a new list needs a type and a line here");
    }

    #[test]
    fn every_built_in_block_runs_just_as_it_is_listed() {
        for built_in in BuiltIn::ALL {
            for pick in picks(built_in) {
                let it = example(built_in, pick, |_, takes| fitting(takes));
                if let Err(problem) = compiled(built_in, &it) {
                    panic!("{} {pick:?}: {problem:?}", built_in.kind());
                }
            }
        }
    }

    /// Reads a project whose function `f`, which gives a number back, has only these blocks.
    /// `Ok` if it always returns, or the problem found if not.
    fn only_in_f(blocks: &str) -> Result<(), (BlockError, Option<String>)> {
        let call = block(
            "zonk_call",
            "call_f",
            r#""FUNCTION":"f""#,
            &number("IN_x", 1.0),
        );
        let define = with_next(
            &block("zonk_function", "f", r#""FUNCTION":"f""#, ""),
            &[blocks.to_owned()],
        );
        let stacks = [when_started(&[call]), define];
        Program::read(&with_functions(&stacks), &catalog())
            .map(|_| ())
            .map_err(|problem| (block_error(&problem.error), problem.block))
    }

    /// The step blocks with a space for blocks inside them.
    fn holding_blocks() -> Vec<StepBlock> {
        let holds = |built_in: BuiltIn| built_in.slots().iter().any(|&(_, t)| t == Takes::Stack);
        BuiltIn::ALL
            .into_iter()
            .filter(|&built_in| holds(built_in))
            .map(|built_in| match built_in {
                BuiltIn::Step(step) => step,
                BuiltIn::Starts(_) | BuiltIn::Value(_) => {
                    panic!("{} holds blocks but isn't a step", built_in.kind())
                }
            })
            .collect()
    }

    /// The block, with `inside` in the spaces for blocks `which` picks and its other slots
    /// filled to fit.
    fn holding(step: StepBlock, inside: &str, which: impl Fn(usize) -> bool) -> String {
        let spaces = Cell::new(0);
        example(step.into(), None, |_, takes| {
            if takes != Takes::Stack {
                return fitting(takes);
            }
            let space = spaces.replace(spaces.get() + 1);
            if which(space) {
                Some(inside.to_owned())
            } else {
                fitting(takes)
            }
        })
    }

    #[test]
    fn a_return_or_stop_inside_each_block_that_holds_blocks_counts_as_the_design_says() {
        // For each block that holds blocks: whether a function whose only return is inside it
        // always returns, with a return in each of its spaces for blocks and with one in only
        // the first; and whether a "stop this loop" in each of its spaces leaves a forever
        // around it. A loop can run its blocks no times, and a stop inside a loop stops that
        // loop. An "if" returns only when its else does too. A switch with no cases always
        // runs its default.
        let design = [
            (StepBlock::Repeat, false, false, false),
            (StepBlock::RepeatWhileUntil, false, false, false),
            (StepBlock::Forever, true, true, false),
            (StepBlock::If, true, false, true),
            (StepBlock::Switch, true, true, true),
            (StepBlock::For, false, false, false),
        ];
        assert_eq!(
            holding_blocks(),
            design.map(|(step, ..)| step),
            "a new block that holds blocks needs a line here"
        );
        let missing = Err((
            BlockError::MissingReturn {
                function: "f".into(),
                kind: Type::Number,
            },
            Some("f".to_owned()),
        ));
        let read = |returns: bool| if returns { Ok(()) } else { missing.clone() };
        let give = block("zonk_return_value", "give", "", &number("VALUE", 1.0));
        let stop_loop = block("zonk_stop", "stop", r#""WHAT":"loop""#, "");
        for (step, every, first, leaves) in design {
            let kind = step.kind();
            let it = holding(step, &give, |_| true);
            assert_eq!(
                only_in_f(&it),
                read(every),
                "{kind} with a return in each space"
            );
            let it = holding(step, &give, |space| space == 0);
            assert_eq!(
                only_in_f(&it),
                read(first),
                "{kind} with one in the first space"
            );
            let it = holding(step, &stop_loop, |_| true);
            let forever = block("zonk_forever", "forever", "", &slot("DO", &it));
            assert_eq!(
                only_in_f(&forever),
                read(!leaves),
                "{kind} with a stop in each space, in a forever"
            );
        }
    }

    #[test]
    fn a_choice_that_isnt_listed_is_named() {
        let with_lists = BuiltIn::ALL
            .into_iter()
            .filter(|built_in| !built_in.about().choices.is_empty());
        for built_in in with_lists {
            let it = example(built_in, Some("odd"), |_, takes| fitting(takes));
            let odd = BlockError::UnknownChoice {
                choice: "odd".into(),
            };
            assert_eq!(
                problem(built_in, &it),
                (odd, Some(IT.into())),
                "{}",
                built_in.kind()
            );
        }
    }

    #[test]
    fn every_listed_slot_is_read_and_a_typed_one_checks_its_type() {
        let mut checked = 0;
        for built_in in BuiltIn::ALL {
            for &(name, takes) in built_in.slots() {
                let without = |left_out: Option<String>| {
                    example(built_in, None, move |slot, takes| {
                        if slot == name {
                            left_out.clone()
                        } else {
                            fitting(takes)
                        }
                    })
                };
                let kind = built_in.kind();
                let empty = compiled(built_in, &without(None));
                match takes {
                    // An empty condition is false, and an empty stack does nothing.
                    Takes::Condition | Takes::Stack => assert!(empty.is_ok(), "{kind} {name}"),
                    // A "for" loop says which of its two spaces is empty.
                    Takes::Variable => assert_eq!(
                        problem(built_in, &without(None)),
                        (BlockError::ForNeedsVariable, Some(IT.into())),
                        "{kind} {name}"
                    ),
                    Takes::List if built_in == BuiltIn::Step(StepBlock::For) => assert_eq!(
                        problem(built_in, &without(None)),
                        (BlockError::ForNeedsList, Some(IT.into())),
                        "{kind} {name}"
                    ),
                    Takes::Value(_) | Takes::AnyValue | Takes::List | Takes::Item => assert_eq!(
                        problem(built_in, &without(None)),
                        (BlockError::EmptySlot, Some(IT.into())),
                        "{kind} {name}"
                    ),
                }
                if let Some(wrong) = wrong(takes) {
                    let (error, at) = problem(built_in, &without(Some(wrong)));
                    assert!(
                        matches!(error, BlockError::WrongType { .. }),
                        "{kind} {name}: {error:?}"
                    );
                    assert_eq!(at.as_deref(), Some(INNER), "{kind} {name}");
                }
                checked += 1;
            }
        }
        assert!(checked > 40, "{checked}");
    }

    #[test]
    fn a_block_in_the_wrong_place_is_unknown_there() {
        let as_value = example(BuiltIn::Step(StepBlock::Wait), None, |_, takes| {
            fitting(takes)
        });
        let in_log = block("zonk_log", "log", "", &slot("TEXT", &as_value));
        let wait = BlockError::UnknownBlock {
            kind: "zonk_wait".into(),
        };
        assert_eq!(
            problem(BuiltIn::Step(StepBlock::Wait), &in_log),
            (wait, Some(IT.into()))
        );
        let timer = BlockError::UnknownBlock {
            kind: "zonk_timer".into(),
        };
        let as_step = example(BuiltIn::Value(ValueBlock::Timer), None, |_, takes| {
            fitting(takes)
        });
        assert_eq!(
            problem(BuiltIn::Step(StepBlock::Wait), &as_step),
            (timer, Some(IT.into()))
        );
    }
}
