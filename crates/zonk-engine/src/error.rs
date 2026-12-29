//! What can be wrong with the blocks, found when a project is read or while it runs.

use std::borrow::Cow;

use thiserror::Error;
use zonk_errors::Kind;

use crate::{Item, Type};

/// What a block asked a list for, that an empty list doesn't have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    /// Its last item.
    Last,
    /// One of its items, picked at random.
    Random,
    /// The average of its numbers.
    Average,
    /// Its smallest number.
    Smallest,
    /// Its largest number.
    Largest,
}

impl Wanted {
    /// Every one.
    pub const ALL: [Self; 5] = [
        Self::Last,
        Self::Random,
        Self::Average,
        Self::Smallest,
        Self::Largest,
    ];

    /// What a message calls it.
    #[must_use]
    pub const fn words(self) -> &'static str {
        match self {
            Self::Last => "last item",
            Self::Random => "random item",
            Self::Average => "average",
            Self::Smallest => "smallest item",
            Self::Largest => "largest item",
        }
    }
}

/// A mistake in the blocks, or something a block can't do with the values it was given.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BlockError {
    /// One stack has too many blocks.
    #[error("stack_too_long most={most}")]
    StackTooLong {
        /// The most blocks a stack can have.
        most: usize,
    },
    /// No stack can start.
    #[error("nothing_to_start")]
    NothingToStart,
    /// A block is missing something.
    #[error("empty_slot")]
    EmptySlot,
    /// No module has this block.
    #[error("unknown_block kind={kind:?}")]
    UnknownBlock {
        /// The type of block.
        kind: String,
    },
    /// A block has a choice that isn't on its list.
    #[error("unknown_choice choice={choice:?}")]
    UnknownChoice {
        /// What was chosen.
        choice: String,
    },
    /// A module doesn't fit the socket picked on its block.
    #[error("wrong_socket module={module:?} socket={socket}")]
    WrongSocket {
        /// The module's name.
        module: String,
        /// The socket that was picked.
        socket: String,
    },
    /// Two modules are set to the same socket.
    #[error("socket_shared socket={socket} first={first:?} second={second:?}")]
    SocketShared {
        /// The socket they share.
        socket: String,
        /// The module that was there first.
        first: String,
        /// The other module.
        second: String,
    },
    /// A block plays a tune that was deleted.
    #[error("missing_tune")]
    MissingTune,
    /// A tune can't be read.
    #[error("bad_tune name={name:?} detail={detail:?}")]
    BadTune {
        /// The tune's name.
        name: String,
        /// The part that was wrong.
        detail: String,
    },
    /// Morse code has something else in it.
    #[error("bad_morse found={found:?}")]
    BadMorse {
        /// What was found.
        found: String,
    },
    /// A text block holds more letters than a string may start with.
    #[error("text_too_long most={most}")]
    TextTooLong {
        /// The most letters.
        most: usize,
    },
    /// A block divided by zero.
    #[error("divided_by_zero")]
    DividedByZero,
    /// A block asked for the last value sent to a part, such as a servo's angle, before the
    /// project sent one. Its driver gives the words.
    #[error("not_sent_yet sent_by={sent_by}")]
    NotSentYet {
        /// The command that sends the value, by its name.
        sent_by: Cow<'static, str>,
        /// What happened and what to try, from the part's driver.
        says: Cow<'static, str>,
    },
    /// A block in a space for another type.
    #[error("wrong_type needs={needs} found={found}")]
    WrongType {
        /// The type the space needs.
        needs: Type,
        /// The type of the block in it.
        found: Type,
    },
    /// Booleans put in order with <, ≤, ≥ or >.
    #[error("cannot_order")]
    CannotOrder,
    /// Lists put in order with <, ≤, ≥ or >.
    #[error("cannot_order_lists")]
    CannotOrderLists,
    /// A variable that isn't a number, changed by an amount.
    #[error("change_not_number variable={variable:?} kind={kind}")]
    ChangeNotNumber {
        /// The variable's name.
        variable: String,
        /// Its type.
        kind: Type,
    },
    /// A string that isn't a number, turned into one.
    #[error("not_a_number text={text:?}")]
    NotANumber {
        /// The start of the string.
        text: String,
    },
    /// An answer typed for "ask for a number" that isn't one. It asks again.
    #[error("answer_not_a_number text={text:?}")]
    AnswerNotANumber {
        /// The start of the answer.
        text: String,
    },
    /// A string longer than Zonk can hold.
    #[error("string_too_long most={most}")]
    StringTooLong {
        /// The most letters a string can have.
        most: usize,
    },
    /// A block uses a function that the project doesn't have.
    #[error("unknown_function")]
    UnknownFunction,
    /// A function is used, but nothing is built under its function block.
    #[error("function_has_no_blocks function={function:?}")]
    FunctionHasNoBlocks {
        /// The function's name.
        function: String,
    },
    /// Two function blocks make the same function.
    #[error("function_twice function={function:?}")]
    FunctionTwice {
        /// The function's name.
        function: String,
    },
    /// A function that gives nothing back, used in a space.
    #[error("gives_nothing function={function:?}")]
    GivesNothing {
        /// The function's name.
        function: String,
    },
    /// An input's block outside its own function.
    #[error("input_outside input={input:?} function={function:?}")]
    InputOutside {
        /// The input's name.
        input: String,
        /// The function it belongs to.
        function: String,
    },
    /// A return block that isn't inside a function.
    #[error("return_outside")]
    ReturnOutside,
    /// A "stop this loop" block that isn't inside a loop.
    #[error("stop_loop_outside")]
    StopLoopOutside,
    /// A function that should give something back can reach its end without a return.
    #[error("missing_return function={function:?} kind={kind}")]
    MissingReturn {
        /// The function's name.
        function: String,
        /// The type it gives back.
        kind: Type,
    },
    /// A return without a value, in a function that gives one back.
    #[error("return_needs_value function={function:?} kind={kind}")]
    ReturnNeedsValue {
        /// The function's name.
        function: String,
        /// The type it gives back.
        kind: Type,
    },
    /// A return with a value, in a function that gives nothing back.
    #[error("return_has_value function={function:?}")]
    ReturnHasValue {
        /// The function's name.
        function: String,
    },
    /// A switch on a boolean, which an "if" does better.
    #[error("switch_on_boolean")]
    SwitchOnBoolean,
    /// A switch on a list, which has no single value to match.
    #[error("switch_on_list")]
    SwitchOnList,
    /// A case of a different type from the value its switch checks.
    #[error("case_wrong_type needs={needs} found={found}")]
    CaseWrongType {
        /// The type of the value the switch checks.
        needs: Type,
        /// The type of the case.
        found: Type,
    },
    /// Two cases of one switch with the same value.
    #[error("case_twice case={case:?}")]
    CaseTwice {
        /// The value, or the start of it.
        case: String,
    },
    /// A list has no item at a position.
    #[error("no_such_item list={list:?} length={length} position={position}")]
    NoSuchItem {
        /// The list's name, or words for a list with no name.
        list: String,
        /// How many items it has.
        length: usize,
        /// The position that was asked for, as it is written.
        position: String,
    },
    /// A position that isn't a whole number from 0.
    #[error("bad_position position={position}")]
    BadPosition {
        /// The position that was asked for, as it is written.
        position: String,
    },
    /// A string has no letter at a position.
    #[error("no_such_letter length={length} position={position}")]
    NoSuchLetter {
        /// How many letters the string has.
        length: usize,
        /// The position that was asked for, as it is written.
        position: String,
    },
    /// A letter's position that isn't a whole number from 0.
    #[error("bad_letter_position position={position}")]
    BadLetterPosition {
        /// The position that was asked for, as it is written.
        position: String,
    },
    /// A new item can't go at a position, because the list is shorter than that.
    #[error("no_such_gap list={list:?} length={length} position={position}")]
    NoSuchGap {
        /// The list's name, or words for a list with no name.
        list: String,
        /// How many items it has.
        length: usize,
        /// The position that was asked for, as it is written.
        position: String,
    },
    /// A value was looked for in a list that doesn't have it.
    #[error("not_in_list list={list:?} item={item}")]
    NotInList {
        /// The list's name, or words for a list with no name.
        list: String,
        /// The value that was looked for, as it is written.
        item: String,
    },
    /// A block asked an empty list for one of its items.
    #[error("empty_list list={list:?} wanted={wanted:?}")]
    EmptyList {
        /// The list's name, or words for a list with no name.
        list: String,
        /// What the block asked for.
        wanted: Wanted,
    },
    /// A list of booleans, where a list to sort goes.
    #[error("cannot_sort_booleans")]
    CannotSortBooleans,
    /// A list was given more items than Zonk allows.
    #[error("list_full list={list:?} most={most}")]
    ListFull {
        /// The list's name, or words for a list with no name.
        list: String,
        /// The most items a list can have.
        most: usize,
    },
    /// A value of another type than a list's items, where an item goes.
    #[error("list_cant_hold list={list:?} item={} found={found:?}", item.kind())]
    ListCantHold {
        /// The list's name, or words for a list with no name.
        list: String,
        /// The type of the list's items.
        item: Item,
        /// What was put there: a value as it is written, or words for a block of some type.
        found: String,
    },
    /// A block that doesn't give a list, where a list goes.
    #[error("not_a_list found={found}")]
    NotAList {
        /// The type of the block in the space.
        found: Type,
    },
    /// A block that changes a list, with a variable picked that isn't a list.
    #[error("not_a_list_variable variable={variable:?} kind={kind}")]
    NotAListVariable {
        /// The variable's name.
        variable: String,
        /// Its type.
        kind: Type,
    },
    /// Counting by 0, which never gets anywhere.
    #[error("count_by_zero")]
    CountByZero,
    /// Counting by a number that points away from the end, with all three numbers typed in.
    #[error("count_wrong_way from={from} to={to} by={by}")]
    CountWrongWay {
        /// Where the count starts, as it is written.
        from: String,
        /// Where it should end.
        to: String,
        /// How far apart the numbers are.
        by: String,
    },
    /// A "for" loop whose variable can't hold the items of its list.
    #[error("for_wrong_variable variable={variable:?} kind={kind} item={}", item.kind())]
    ForWrongVariable {
        /// The variable's name.
        variable: String,
        /// Its type.
        kind: Type,
        /// The type of the list's items.
        item: Item,
    },
    /// A "for" loop with no variable block in its first space.
    #[error("for_needs_variable")]
    ForNeedsVariable,
    /// A "for" loop with nothing in its space for a list.
    #[error("for_needs_list")]
    ForNeedsList,
    /// Functions running inside each other, deeper than Zonk allows.
    #[error("too_deep most={most}")]
    TooDeep {
        /// The most functions that can run inside each other.
        most: usize,
    },
}

impl zonk_errors::Problem for BlockError {
    fn code(&self) -> &'static str {
        match self {
            Self::StackTooLong { .. } => "stack_too_long",
            Self::NothingToStart => "nothing_to_start",
            Self::EmptySlot => "empty_slot",
            Self::UnknownBlock { .. } => "unknown_block",
            Self::UnknownChoice { .. } => "unknown_choice",
            Self::WrongSocket { .. } => "wrong_socket",
            Self::SocketShared { .. } => "socket_shared",
            Self::MissingTune => "missing_tune",
            Self::BadTune { .. } => "bad_tune",
            Self::BadMorse { .. } => "bad_morse",
            Self::TextTooLong { .. } => "text_too_long",
            Self::DividedByZero => "divided_by_zero",
            Self::NotSentYet { .. } => "not_sent_yet",
            Self::WrongType { .. } => "wrong_type",
            Self::CannotOrder => "cannot_order",
            Self::CannotOrderLists => "cannot_order_lists",
            Self::ChangeNotNumber { .. } => "change_not_number",
            Self::NotANumber { .. } => "not_a_number",
            Self::AnswerNotANumber { .. } => "answer_not_a_number",
            Self::StringTooLong { .. } => "string_too_long",
            Self::UnknownFunction => "unknown_function",
            Self::FunctionHasNoBlocks { .. } => "function_has_no_blocks",
            Self::FunctionTwice { .. } => "function_twice",
            Self::GivesNothing { .. } => "gives_nothing",
            Self::InputOutside { .. } => "input_outside",
            Self::ReturnOutside => "return_outside",
            Self::StopLoopOutside => "stop_loop_outside",
            Self::MissingReturn { .. } => "missing_return",
            Self::ReturnNeedsValue { .. } => "return_needs_value",
            Self::ReturnHasValue { .. } => "return_has_value",
            Self::SwitchOnBoolean => "switch_on_boolean",
            Self::SwitchOnList => "switch_on_list",
            Self::CaseWrongType { .. } => "case_wrong_type",
            Self::CaseTwice { .. } => "case_twice",
            Self::NoSuchItem { .. } => "no_such_item",
            Self::BadPosition { .. } => "bad_position",
            Self::NoSuchLetter { .. } => "no_such_letter",
            Self::BadLetterPosition { .. } => "bad_letter_position",
            Self::NoSuchGap { .. } => "no_such_gap",
            Self::NotInList { .. } => "not_in_list",
            Self::EmptyList { .. } => "empty_list",
            Self::CannotSortBooleans => "cannot_sort_booleans",
            Self::ListFull { .. } => "list_full",
            Self::ListCantHold { .. } => "list_cant_hold",
            Self::NotAList { .. } => "not_a_list",
            Self::NotAListVariable { .. } => "not_a_list_variable",
            Self::CountByZero => "count_by_zero",
            Self::CountWrongWay { .. } => "count_wrong_way",
            Self::ForWrongVariable { .. } => "for_wrong_variable",
            Self::ForNeedsVariable => "for_needs_variable",
            Self::ForNeedsList => "for_needs_list",
            Self::TooDeep { .. } => "too_deep",
        }
    }

    fn message(&self) -> String {
        match self {
            Self::StackTooLong { most } => format!(
                "One stack has more than {most} blocks. Split it, and use a message to join the parts."
            ),
            Self::NothingToStart => "Add a \"when started\" block so I know where to begin.".into(),
            Self::EmptySlot => "This block has an empty space. Fill it in, then try again.".into(),
            Self::UnknownBlock { .. } => {
                "I don't know this block. Its module may be missing. Ask your teacher.".into()
            }
            Self::UnknownChoice { choice } => {
                format!("I don't know what {choice} means on this block. Pick again from the list.")
            }
            Self::WrongSocket { module, socket } => {
                format!("The {module} can't use {socket}. Pick another socket on this block.")
            }
            Self::SocketShared {
                socket,
                first,
                second,
            } => format!(
                "The {first} and the {second} are both on {socket}. Move one to another socket."
            ),
            Self::MissingTune => "I can't find this tune. Pick another one on the block.".into(),
            Self::BadTune { name, .. } => {
                format!("I can't play the tune {name}. Open it and check its notes.")
            }
            Self::BadMorse { found } => {
                format!("{found} isn't Morse code. Use dots, dashes, spaces and slashes.")
            }
            Self::TextTooLong { most } => format!(
                "This text has more than {most} letters. Make it shorter, or join two strings."
            ),
            Self::DividedByZero => "I can't divide by zero. Check the number after the ÷.".into(),
            Self::NotSentYet { says, .. } => says.to_string(),
            Self::WrongType { needs, found } => format!(
                "This space needs a {needs}, but that block gives a {found}. Swap in a block that gives a {needs}."
            ),
            Self::CannotOrder => {
                "<, ≤, ≥ and > only put numbers or strings in order. Use = or ≠ to compare booleans."
                    .into()
            }
            Self::CannotOrderLists => {
                "<, ≤, ≥ and > only put numbers or strings in order. Use = or ≠ to compare lists."
                    .into()
            }
            Self::ChangeNotNumber { variable, kind } => format!(
                "{variable} is a {kind}, so it can't change by an amount. Use a set block instead."
            ),
            Self::NotANumber { text } => format!(
                "I can't turn \"{text}\" into a number. Use \"is it a number?\" to check first."
            ),
            Self::AnswerNotANumber { text } => format!(
                "\"{text}\" isn't a number. Type a number, such as 7, then press Enter."
            ),
            Self::StringTooLong { most } => format!(
                "That string would be longer than {most} letters, which is too long for me. Make it shorter."
            ),
            Self::UnknownFunction => {
                "This block uses a function this project doesn't have. Delete the block, or make the function again."
                    .into()
            }
            Self::FunctionHasNoBlocks { function } => format!(
                "{function} has no function block. Drag it out of the Functions drawer and build under it."
            ),
            Self::FunctionTwice { function } => {
                format!("There are two function blocks for {function}. Delete one of them.")
            }
            Self::GivesNothing { function } => {
                format!("{function} gives nothing back, so it can't go in a space. Put it in a stack.")
            }
            Self::InputOutside { input, function } => format!(
                "{input} is an input of {function}, so it only works inside {function}'s blocks."
            ),
            Self::ReturnOutside => {
                "The return block only works inside a function. Move it under a function block."
                    .into()
            }
            Self::StopLoopOutside => {
                "\"Stop this loop\" only works inside a loop. Move it inside a repeat or forever, \
                 or pick another choice."
                    .into()
            }
            Self::MissingReturn { function, kind } => format!(
                "{function} can reach its end without a return. Put a return with a {kind} at its end."
            ),
            Self::ReturnNeedsValue { function, kind } => format!(
                "{function} gives back a {kind}. Use the return block that has a space for it."
            ),
            Self::ReturnHasValue { function } => format!(
                "{function} gives nothing back. Use the return block without a space."
            ),
            Self::SwitchOnBoolean => {
                "A switch checks a number or a string. To choose between true and false, use an if block."
                    .into()
            }
            Self::SwitchOnList => {
                "A switch checks a number or a string, not a whole list. Check one of its items instead."
                    .into()
            }
            Self::CaseWrongType { needs, found } => format!(
                "This switch checks a {needs}, but one of its cases is a {found}. Type a {needs} in that case."
            ),
            Self::CaseTwice { case } => {
                format!("Two cases in this switch both check {case}. Change one of them.")
            }
            Self::NoSuchItem {
                list,
                length,
                position,
            } => match length.checked_sub(1) {
                None => format!(
                    "{list} is empty, so there's no item {position}. Add something to it first."
                ),
                Some(0) => format!("{list} has 1 item (0), so there's no item {position}."),
                Some(last) => format!(
                    "{list} has {length} items (0–{last}), so there's no item {position}."
                ),
            },
            Self::BadPosition { position } => format!(
                "There's no item {position}. Positions are whole numbers: 0, 1, 2 and so on."
            ),
            Self::NoSuchLetter { length, position } => match length.checked_sub(1) {
                None => format!(
                    "The string is empty, so there's no letter {position}. Check its length first."
                ),
                Some(0) => {
                    format!("The string has 1 letter (0), so there's no letter {position}.")
                }
                Some(last) => format!(
                    "The string has {length} letters (0–{last}), so there's no letter {position}."
                ),
            },
            Self::BadLetterPosition { position } => format!(
                "There's no letter {position}. Positions are whole numbers: 0, 1, 2 and so on."
            ),
            Self::NoSuchGap {
                list,
                length,
                position,
            } => match length {
                0 => format!(
                    "{list} is empty, so a new item can only go at 0, not at {position}."
                ),
                1 => format!("{list} has 1 item, so a new one can go at 0 or 1, not at {position}."),
                _ => format!(
                    "{list} has {length} items, so a new one can go at 0 to {length}, not at {position}."
                ),
            },
            Self::NotInList { list, item } => {
                format!("{list} doesn't contain {item}. Check with contains first.")
            }
            Self::EmptyList { list, wanted } => format!(
                "{list} is empty, so there's no {}. Check with \"is empty?\" first.",
                wanted.words()
            ),
            Self::CannotSortBooleans => {
                "A list of booleans has no order, so it can't be sorted. Sort a list of numbers or strings."
                    .into()
            }
            Self::ListFull { list, most } => format!(
                "{list} can hold {} items at most, so I stopped this stack. Check for a loop that keeps adding to it.",
                with_commas(*most)
            ),
            Self::ListCantHold { list, item, found } => format!(
                "{list} is a {}, so it can't hold {found}. Put a {} there instead.",
                Type::List(*item),
                item.kind()
            ),
            Self::NotAList { found } => format!(
                "This space needs a list, but that block gives a {found}. Swap in a list."
            ),
            Self::NotAListVariable { variable, kind } => format!(
                "{variable} is a {kind}, not a list. Pick a list variable on this block."
            ),
            Self::CountByZero => {
                "Counting by 0 never gets anywhere. Use a number that isn't 0.".into()
            }
            Self::CountWrongWay { from, to, by } => {
                let way = if by.starts_with('-') { "above" } else { "below" };
                format!(
                    "Counting from {from} to {to} by {by} never gets there. Use a number {way} 0, or take \"by\" off."
                )
            }
            Self::ForWrongVariable {
                variable,
                kind,
                item,
            } => format!(
                "{variable} is a {kind}, and this is a {}. Use a {} variable in this loop.",
                Type::List(*item),
                item.kind()
            ),
            Self::ForNeedsVariable => {
                "This for loop has no variable. Drop a variable block into its first space.".into()
            }
            Self::ForNeedsList => {
                "This for loop has no list. Drop a list, or \"numbers from\", into its second space."
                    .into()
            }
            Self::TooDeep { most } => format!(
                "Functions went more than {most} deep, so I stopped this stack. Check each one has a way to stop."
            ),
        }
    }

    fn kind(&self) -> Kind {
        // Each one is something to change in the blocks, or in the values they were given.
        Kind::Mistake
    }
}

/// A count written with a comma before each three digits, such as 1,000.
fn with_commas(count: usize) -> String {
    let digits = count.to_string();
    let mut written = String::new();
    for (place, digit) in digits.chars().enumerate() {
        if place > 0 && digits.len().saturating_sub(place).is_multiple_of(3) {
            written.push(',');
        }
        written.push(digit);
    }
    written
}

/// Every error of this area, one of each, for the tests that check them all.
#[cfg(any(test, feature = "test-fixtures"))]
#[must_use]
pub fn every_error() -> Vec<BlockError> {
    let function = || "blink the light slowly".to_owned();
    zonk_errors::every![BlockError:
        StackTooLong { most: 500 },
        NothingToStart,
        EmptySlot,
        UnknownBlock {
            kind: "mod:x:y".into(),
        },
        UnknownChoice {
            choice: "H9".into(),
        },
        WrongSocket {
            module: "distance sensor".into(),
            socket: "A0".into(),
        },
        SocketShared {
            socket: "D5".into(),
            first: "distance sensor".into(),
            second: "buzzer".into(),
        },
        MissingTune,
        BadTune {
            name: "chorus".into(),
            detail: "ERRNO 5".into(),
        },
        BadMorse { found: "S".into() },
        TextTooLong { most: 200 },
        DividedByZero,
        NotSentYet {
            sent_by: "turn".into(),
            says: "I don't know that yet. Send the part a value first, then ask.".into(),
        },
        WrongType {
            needs: Type::Boolean,
            found: Type::Number,
        },
        CannotOrder,
        CannotOrderLists,
        ChangeNotNumber {
            variable: "my greeting".into(),
            kind: Type::String,
        },
        NotANumber {
            text: "twenty letters long…".into(),
        },
        AnswerNotANumber {
            text: "twenty letters long…".into(),
        },
        StringTooLong { most: 10_000 },
        UnknownFunction,
        FunctionHasNoBlocks {
            function: function(),
        },
        FunctionTwice {
            function: function(),
        },
        GivesNothing {
            function: function(),
        },
        InputOutside {
            input: "times".into(),
            function: "blink the light".into(),
        },
        ReturnOutside,
        StopLoopOutside,
        MissingReturn {
            function: "average of two numbers".into(),
            kind: Type::Boolean,
        },
        ReturnNeedsValue {
            function: "average of two numbers".into(),
            kind: Type::Boolean,
        },
        ReturnHasValue {
            function: function(),
        },
        SwitchOnBoolean,
        SwitchOnList,
        CaseWrongType {
            needs: Type::String,
            found: Type::Number,
        },
        CaseTwice {
            case: "\"twenty letters long…\"".into(),
        },
        NoSuchItem {
            list: "scores".into(),
            length: 5,
            position: "7".into(),
        },
        BadPosition {
            position: "1.5".into(),
        },
        NoSuchLetter {
            length: 5,
            position: "7".into(),
        },
        BadLetterPosition {
            position: "1.5".into(),
        },
        NoSuchGap {
            list: "scores".into(),
            length: 5,
            position: "7".into(),
        },
        NotInList {
            list: "scores".into(),
            item: "9".into(),
        },
        EmptyList {
            list: "scores".into(),
            wanted: Wanted::Last,
        },
        CannotSortBooleans,
        ListFull {
            list: "scores".into(),
            most: 1_000,
        },
        ListCantHold {
            list: "scores".into(),
            item: Item::Number,
            found: "\"hello\"".into(),
        },
        NotAList {
            found: Type::Number,
        },
        NotAListVariable {
            variable: "scores".into(),
            kind: Type::Number,
        },
        CountByZero,
        CountWrongWay {
            from: "0".into(),
            to: "10".into(),
            by: "-1".into(),
        },
        ForWrongVariable {
            variable: "scores".into(),
            kind: Type::Number,
            item: Item::String,
        },
        ForNeedsVariable,
        ForNeedsList,
        TooDeep { most: 100 },
    ]
}

/// Names a kid or teacher chose, which can start a message as they wrote them.
#[cfg(any(test, feature = "test-fixtures"))]
pub const CHOSEN_NAMES: [&str; 6] = [
    "average of two numbers",
    "blink the light",
    "chorus",
    "my greeting",
    "scores",
    "times",
];

#[cfg(test)]
mod tests {
    use zonk_errors::{Problem as _, ZonkError, testing::check_every};

    use super::*;

    #[test]
    fn every_error_has_its_own_code_and_a_short_plain_message() {
        let errors: Vec<ZonkError> = every_error().into_iter().map(ZonkError::from).collect();
        check_every(&errors, &CHOSEN_NAMES);
    }

    #[test]
    fn each_error_is_something_to_change_in_the_blocks() {
        for error in every_error() {
            assert_eq!(error.kind(), Kind::Mistake, "{error}");
        }
    }

    #[test]
    fn a_list_s_mistakes_say_what_the_design_says() {
        let no_item = |length, position: &str| BlockError::NoSuchItem {
            list: "scores".into(),
            length,
            position: position.into(),
        };
        assert_eq!(
            no_item(5, "7").message(),
            "scores has 5 items (0–4), so there's no item 7."
        );
        assert_eq!(
            no_item(1, "1").message(),
            "scores has 1 item (0), so there's no item 1."
        );
        assert_eq!(
            no_item(0, "0").message(),
            "scores is empty, so there's no item 0. Add something to it first."
        );
        let cant_hold = BlockError::ListCantHold {
            list: "scores".into(),
            item: Item::Number,
            found: "\"hello\"".into(),
        };
        assert_eq!(
            cant_hold.message(),
            "scores is a list of numbers, so it can't hold \"hello\". Put a number there instead."
        );
        assert_eq!(
            cant_hold.to_string(),
            "list_cant_hold list=\"scores\" item=number found=\"\\\"hello\\\"\""
        );
        let letter = |length| BlockError::NoSuchLetter {
            length,
            position: "7".into(),
        };
        assert_eq!(
            letter(0).message(),
            "The string is empty, so there's no letter 7. Check its length first."
        );
        assert_eq!(
            letter(1).message(),
            "The string has 1 letter (0), so there's no letter 7."
        );
        assert_eq!(
            letter(5).message(),
            "The string has 5 letters (0–4), so there's no letter 7."
        );
        let odd = BlockError::BadLetterPosition {
            position: "1.5".into(),
        };
        assert_eq!(
            odd.message(),
            "There's no letter 1.5. Positions are whole numbers: 0, 1, 2 and so on."
        );
        let gap = |length| BlockError::NoSuchGap {
            list: "scores".into(),
            length,
            position: "7".into(),
        };
        assert_eq!(
            gap(0).message(),
            "scores is empty, so a new item can only go at 0, not at 7."
        );
        assert_eq!(
            gap(1).message(),
            "scores has 1 item, so a new one can go at 0 or 1, not at 7."
        );
        assert_eq!(
            gap(5).message(),
            "scores has 5 items, so a new one can go at 0 to 5, not at 7."
        );
        let missing = BlockError::NotInList {
            list: "scores".into(),
            item: "9".into(),
        };
        assert_eq!(
            missing.message(),
            "scores doesn't contain 9. Check with contains first."
        );
        for wanted in Wanted::ALL {
            let list = "The list".into();
            assert_eq!(
                BlockError::EmptyList { list, wanted }.message(),
                format!(
                    "The list is empty, so there's no {}. Check with \"is empty?\" first.",
                    wanted.words()
                )
            );
        }
        assert_eq!(Wanted::Last.words(), "last item");
        assert_eq!(Wanted::Random.words(), "random item");
        assert_eq!(Wanted::Average.words(), "average");
        assert_eq!(Wanted::Smallest.words(), "smallest item");
        assert_eq!(Wanted::Largest.words(), "largest item");
        assert_eq!(
            BlockError::CannotSortBooleans.message(),
            "A list of booleans has no order, so it can't be sorted. Sort a list of numbers or strings."
        );
        let full = BlockError::ListFull {
            list: "scores".into(),
            most: 1_000,
        };
        assert!(
            full.message()
                .starts_with("scores can hold 1,000 items at most")
        );
        for (count, written) in [
            (0, "0"),
            (999, "999"),
            (1_000, "1,000"),
            (1_234_567, "1,234,567"),
        ] {
            assert_eq!(with_commas(count), written);
        }
    }

    #[test]
    fn counting_the_wrong_way_says_which_way_to_go() {
        let wrong = |from: &str, to: &str, by: &str| BlockError::CountWrongWay {
            from: from.into(),
            to: to.into(),
            by: by.into(),
        };
        assert_eq!(
            wrong("0", "10", "-1").message(),
            "Counting from 0 to 10 by -1 never gets there. Use a number above 0, or take \"by\" off."
        );
        assert_eq!(
            wrong("10", "0", "2.5").message(),
            "Counting from 10 to 0 by 2.5 never gets there. Use a number below 0, or take \"by\" off."
        );
    }

    #[test]
    fn a_for_loop_s_variable_must_fit_the_items() {
        let wrong = BlockError::ForWrongVariable {
            variable: "scores".into(),
            kind: Type::Number,
            item: Item::String,
        };
        assert_eq!(
            wrong.message(),
            "scores is a number, and this is a list of strings. Use a string variable in this loop."
        );
        assert_eq!(
            wrong.to_string(),
            "for_wrong_variable variable=\"scores\" kind=number item=string"
        );
    }

    #[test]
    fn a_list_type_reads_well_in_a_message() {
        let wrong = BlockError::WrongType {
            needs: Type::List(crate::Item::Number),
            found: Type::String,
        };
        assert_eq!(
            wrong.message(),
            "This space needs a list of numbers, but that block gives a string. Swap in a block that gives a list of numbers."
        );
        let change = BlockError::ChangeNotNumber {
            variable: "scores".into(),
            kind: Type::List(crate::Item::Number),
        };
        assert_eq!(
            change.message(),
            "scores is a list of numbers, so it can't change by an amount. Use a set block instead."
        );
    }

    #[test]
    fn types_are_named_as_students_see_them() {
        let wrong = BlockError::WrongType {
            needs: Type::Boolean,
            found: Type::String,
        };
        assert_eq!(wrong.to_string(), "wrong_type needs=boolean found=string");
        assert_eq!(
            wrong.message(),
            "This space needs a boolean, but that block gives a string. Swap in a block that gives a boolean."
        );
        let change = BlockError::ChangeNotNumber {
            variable: "my greeting".into(),
            kind: Type::String,
        };
        assert_eq!(
            change.to_string(),
            r#"change_not_number variable="my greeting" kind=string"#
        );
        let missing = BlockError::MissingReturn {
            function: "average".into(),
            kind: Type::Number,
        };
        assert_eq!(
            missing.message(),
            "average can reach its end without a return. Put a return with a number at its end."
        );
    }
}
