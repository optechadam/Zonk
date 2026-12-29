//! The names a saved project keeps for the slots and fields of built-in blocks, and for the
//! fields every module block of a kind has. Each is written once, here: the list of built-in
//! blocks, the compiler and the editor all take it from this module, so a name can't be spelled
//! one way where a block is declared and another where it is read.
//!
//! None of these may change, because saved projects hold them. The page's scripts write some of
//! them too, and a test checks those against the blocks the editor is sent.

// Slots.

/// The first of two values, such as the numbers of a sum or the lists a block joins.
pub const A: &str = "A";
/// The second of two values.
pub const B: &str = "B";
/// A number to round, or to write as a string or with some decimal places.
pub const NUMBER: &str = "NUMBER";
/// How many decimal places a number is written with.
pub const PLACES: &str = "PLACES";
/// A string, or a value to show in the console or write in the log. Also the field of the block
/// a string is typed in.
pub const TEXT: &str = "TEXT";
/// A part to look for in a string.
pub const PART: &str = "PART";
/// What a string is split at, and how far apart the numbers of "numbers from" are once "+ by" is
/// pressed.
pub const BY: &str = "BY";
/// The string put between a list's items when they are joined.
pub const WITH: &str = "WITH";
/// How long to wait, or how long a Morse dot lasts. Also the slot of every module block that
/// does something for a time.
pub const SECONDS: &str = "SECONDS";
/// The question asked in the console.
pub const QUESTION: &str = "QUESTION";
/// A value to put in a variable or an input, to give back, to check in a switch or to write as a
/// string.
pub const VALUE: &str = "VALUE";
/// How much to add to a number variable or input.
pub const DELTA: &str = "DELTA";
/// What is checked, by an "if", a wait or a loop. Each "else if" adds one with its number after
/// it, counting from 1.
pub const CONDITION: &str = "CONDITION";
/// How many times a loop runs, or a string is written.
pub const TIMES: &str = "TIMES";
/// The blocks a loop or an "if" runs. Each "else if" and each case of a switch adds one with its
/// number after it.
pub const DO: &str = "DO";
/// The blocks an "if" runs when nothing is true.
pub const ELSE: &str = "ELSE";
/// The blocks a switch runs when no case matches.
pub const DEFAULT: &str = "DEFAULT";
/// How fast tunes play.
pub const TEMPO: &str = "TEMPO";
/// A list.
pub const LIST: &str = "LIST";
/// An item of a list. A list block has one for each item, with its number after it, counting
/// from 0.
pub const ITEM: &str = "ITEM";
/// A position in a list or a string.
pub const INDEX: &str = "INDEX";
/// Where to start, for a random number or "numbers from".
pub const FROM: &str = "FROM";
/// Where to stop.
pub const TO: &str = "TO";
/// The start of the name of a call's slot for each of the function's inputs, followed by the
/// input's ID.
pub const CALL_INPUT: &str = "IN_";

// Fields.

/// The number typed in a number block.
pub const NUM: &str = "NUM";
/// The variable a block names. Blockly looks for this name when it renames or deletes one. It is
/// also the slot of a "for" loop that takes its variable's block.
pub const VAR: &str = "VAR";
/// The message a block broadcasts or waits for.
pub const MESSAGE: &str = "MESSAGE";
/// The function a block defines or calls.
pub const FUNCTION: &str = "FUNCTION";
/// The input of a function a block uses.
pub const INPUT: &str = "INPUT";
/// The type of a list block's items.
pub const TYPE: &str = "TYPE";
/// The start of the name of a switch's field for each case's value, followed by the case's
/// number, counting from 0.
pub const CASE: &str = "CASE";
/// Whether a loop goes on while something is true, or until it is.
pub const MODE: &str = "MODE";
/// What a "stop" block stops.
pub const WHAT: &str = "WHAT";
/// The sign of a sum, or how two values are compared.
pub const OP: &str = "OP";
/// The value of a "true or false" block.
pub const BOOL: &str = "BOOL";
/// Which way a list is sorted.
pub const ORDER: &str = "ORDER";

// The fields of module blocks.

/// Which socket a module is in.
pub const SOCKET: &str = "SOCKET";
/// Morse code to send.
pub const CODE: &str = "CODE";
/// A note to play.
pub const NOTE: &str = "NOTE";
/// A tune to play.
pub const TUNE: &str = "TUNE";
/// The number a reading must go past to start a stack.
pub const LIMIT: &str = "LIMIT";
/// Whether a reading must go above its limit or below it.
pub const COMPARE: &str = "COMPARE";
