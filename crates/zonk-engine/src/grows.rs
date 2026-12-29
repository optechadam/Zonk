//! The blocks that grow by parts: the "if", with an "else if" for each part and an "else" at its
//! end, and the switch, with a case for each part and a default at its end. Each is described
//! here once, row by row. The compiler reads a saved block by these names and the editor builds
//! the block from them, so the two can't come to disagree.

use crate::{
    built_in::{BuiltIn, StepBlock},
    value::Type,
};

/// The slots of an "if" part: its condition and its blocks. An "else if" adds a number to each.
pub(crate) const IF_CONDITION: &str = "CONDITION";
pub(crate) const IF_STACK: &str = "DO";
/// The slot of the blocks an "if" runs when nothing is true.
pub(crate) const ELSE: &str = "ELSE";
/// The slot of the value a switch checks.
pub(crate) const SWITCH_VALUE: &str = "VALUE";
/// The start of the name of a switch's field for each case's value, and of its slot for each
/// case's blocks. The first case's are `CASE0` and `DO0`.
pub(crate) const CASE_VALUE: &str = "CASE";
pub(crate) const CASE_STACK: &str = "DO";
/// The slot of the blocks a switch runs when no case matches.
pub(crate) const DEFAULT: &str = "DEFAULT";

/// The most parts a block grows to. The page's `grow.js` stops at the same number, so a part past
/// it is one the page never shows.
pub const MOST_PARTS: usize = 50;

/// One row of a block that grows. A row of a part has the part's number after each of its names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    /// Words, then a space for a value of one of these types.
    Value {
        /// The name of the space.
        name: &'static str,
        /// The words before it.
        says: &'static str,
        /// The types it takes.
        takes: &'static [Type],
    },
    /// Words alone.
    Says {
        /// The name of the row. No block goes in it.
        name: &'static str,
        /// Its words.
        says: &'static str,
    },
    /// Words, then a box to type the part's value in, of the type the block checks.
    Typed {
        /// The name of the row. No block goes in it.
        name: &'static str,
        /// The words before the box.
        says: &'static str,
        /// The name of the box.
        field: &'static str,
    },
    /// A space for a stack of blocks.
    Stack {
        /// The name of the space.
        name: &'static str,
    },
}

impl Row {
    /// The space the row has for blocks, if it has one, and whether it takes a stack.
    #[must_use]
    pub const fn slot(self) -> Option<(&'static str, bool)> {
        match self {
            Self::Value { name, .. } => Some((name, false)),
            Self::Stack { name } => Some((name, true)),
            Self::Says { .. } | Self::Typed { .. } => None,
        }
    }

    /// The name of the row itself.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Value { name, .. }
            | Self::Says { name, .. }
            | Self::Typed { name, .. }
            | Self::Stack { name } => name,
        }
    }
}

/// What each button of a block that grows is called, for a screen reader.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Buttons {
    /// The "+" that adds a part.
    pub add: &'static str,
    /// The "−" that takes off the last part.
    pub take_off: &'static str,
    /// The button that adds the end.
    pub add_end: &'static str,
    /// The "−" that takes off the end.
    pub take_off_end: &'static str,
}

/// A block that grows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Grows {
    /// The block.
    pub block: BuiltIn,
    /// The rows it always has.
    pub first: &'static [Row],
    /// Whether a row's words and spaces share a line with the row before.
    pub one_line: bool,
    /// The rows of one part.
    pub part: &'static [Row],
    /// How many parts it has at least.
    pub least: usize,
    /// The number in the names of its first part.
    pub counts_from: usize,
    /// The name a saved block keeps its number of parts under.
    pub parts_saved_as: &'static str,
    /// The rows of its end.
    pub end: &'static [Row],
    /// What the button that adds its end says, after the "+".
    pub end_says: &'static str,
    /// The name a saved block keeps whether it has its end under.
    pub end_saved_as: &'static str,
    /// What its buttons are called.
    pub buttons: Buttons,
    /// What it does, in a sentence or two.
    pub tip: &'static str,
}

/// Every block that grows by parts.
pub static GROWS: [Grows; 2] = [
    Grows {
        block: BuiltIn::Step(StepBlock::If),
        first: &[
            Row::Value {
                name: IF_CONDITION,
                says: "if",
                takes: &[Type::Boolean],
            },
            Row::Says {
                name: "THEN",
                says: "then",
            },
            Row::Stack { name: IF_STACK },
        ],
        // "then" goes on the line of its condition, and each part's blocks start their own line.
        one_line: true,
        part: &[
            Row::Value {
                name: IF_CONDITION,
                says: "else if",
                takes: &[Type::Boolean],
            },
            Row::Says {
                name: "THEN",
                says: "then",
            },
            Row::Stack { name: IF_STACK },
        ],
        least: 0,
        // The "if" itself is part 0, with no number in its names.
        counts_from: 1,
        parts_saved_as: "elseIfs",
        end: &[
            Row::Says {
                name: "ELSE_ROW",
                says: "else",
            },
            Row::Stack { name: ELSE },
        ],
        end_says: "else",
        end_saved_as: "else",
        buttons: Buttons {
            add: "Add an else if",
            take_off: "Take off the last else if",
            add_end: "Add an else",
            take_off_end: "Take off the else",
        },
        tip: "Runs the blocks inside only if this is true. Press + to add an else if, which checks something else, and − to take the last one off. Press + else to add an else, which runs when nothing is true.",
    },
    Grows {
        block: BuiltIn::Step(StepBlock::Switch),
        first: &[Row::Value {
            name: SWITCH_VALUE,
            says: "switch",
            takes: &[Type::Number, Type::String],
        }],
        // Each case starts its own line, under the value it checks.
        one_line: false,
        part: &[
            Row::Typed {
                name: "CASE_ROW",
                says: "case",
                field: CASE_VALUE,
            },
            Row::Stack { name: CASE_STACK },
        ],
        least: 1,
        counts_from: 0,
        parts_saved_as: "cases",
        end: &[
            Row::Says {
                name: "DEFAULT_ROW",
                says: "default",
            },
            Row::Stack { name: DEFAULT },
        ],
        end_says: "default",
        end_saved_as: "default",
        buttons: Buttons {
            add: "Add a case",
            take_off: "Take off the last case",
            add_end: "Add the default",
            take_off_end: "Take off the default",
        },
        tip: "Checks this value once, then runs the blocks of the case that matches it. If no case matches, it runs the default's blocks. Press + to add a case and − to take the last one off. Press + default to add the default.",
    },
];

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::{
        built_in::Takes,
        program::Program,
        testing::{block, catalog, project, slot, when_started},
    };

    /// The slots a block that grows always has or can have at its end, as the list of built-in
    /// blocks names them.
    #[test]
    fn the_rows_that_are_not_parts_have_the_slots_the_block_lists() {
        for grows in &GROWS {
            let rows = grows.first.iter().chain(grows.end);
            let described: Vec<(&str, bool)> = rows.filter_map(|row| row.slot()).collect();
            let listed: Vec<(&str, bool)> = grows
                .block
                .slots()
                .iter()
                .map(|&(name, takes)| (name, takes == Takes::Stack))
                .collect();
            assert_eq!(described, listed, "{}", grows.block.kind());
            assert!(grows.block.about().drawn_by_page);
        }
    }

    #[test]
    fn a_space_for_a_value_takes_what_the_block_lists_for_it() {
        for grows in &GROWS {
            let rows = grows.first.iter().chain(grows.part).chain(grows.end);
            for row in rows {
                let Row::Value { name, takes, .. } = *row else {
                    continue;
                };
                assert!(!takes.is_empty(), "{name}");
                let listed = grows.block.slots().iter().find(|(slot, _)| *slot == name);
                match listed.map(|&(_, takes)| takes) {
                    Some(Takes::Condition) => assert_eq!(takes, [Type::Boolean], "{name}"),
                    Some(Takes::Value(kind)) => assert_eq!(takes, [kind], "{name}"),
                    Some(Takes::AnyValue) => {}
                    other => panic!("{name} is listed as {other:?}"),
                }
            }
        }
    }

    #[test]
    fn no_two_rows_of_a_block_share_a_name_and_every_button_has_words() {
        for grows in &GROWS {
            let mut names = BTreeSet::new();
            for row in grows.first.iter().chain(grows.end) {
                assert!(names.insert(row.name().to_owned()), "{}", row.name());
            }
            // A part's names end in its number, so they are checked for the first two parts.
            for number in grows.counts_from..grows.counts_from + 2 {
                for row in grows.part {
                    let name = format!("{}{number}", row.name());
                    assert!(names.insert(name.clone()), "{name}");
                }
            }
            assert_ne!(grows.parts_saved_as, grows.end_saved_as);
            let words = [
                grows.end_says,
                grows.tip,
                grows.buttons.add,
                grows.buttons.take_off,
                grows.buttons.add_end,
                grows.buttons.take_off_end,
            ];
            assert!(words.iter().all(|words| !words.is_empty()));
        }
    }

    /// A saved block with two more parts than it needs and its end, each stack holding one
    /// block, built only from the description. The stack at `broken`, counting each stack as
    /// it is made, holds a block Zonk doesn't have.
    fn grown(grows: &Grows, broken: Option<usize>) -> (String, usize) {
        let mut inputs = Vec::new();
        let mut fields = Vec::new();
        let mut made = 0;
        let mut stacks = 0;
        let mut fill = |row: &Row, number: &str, case: usize| match *row {
            Row::Value { name, takes, .. } => {
                made += 1;
                let inside = if takes.contains(&Type::Boolean) {
                    block("zonk_boolean", &format!("v{made}"), r#""BOOL":"true""#, "")
                } else {
                    block("zonk_number", &format!("v{made}"), r#""NUM":1"#, "")
                };
                inputs.push(slot(&format!("{name}{number}"), &inside));
            }
            Row::Stack { name } => {
                made += 1;
                let kind = if broken == Some(stacks) {
                    "zonk_no_such_block"
                } else {
                    "zonk_wait"
                };
                stacks += 1;
                let seconds = slot(
                    "SECONDS",
                    &block("zonk_number", &format!("n{made}"), r#""NUM":0"#, ""),
                );
                let inside = block(kind, &format!("w{made}"), "", &seconds);
                inputs.push(slot(&format!("{name}{number}"), &inside));
            }
            Row::Typed { field, .. } => fields.push(format!(r#""{field}{number}":{case}"#)),
            Row::Says { .. } => {}
        };
        for row in grows.first.iter().chain(grows.end) {
            fill(row, "", 0);
        }
        for part in 0..grows.least + 2 {
            let number = (part + grows.counts_from).to_string();
            for row in grows.part {
                fill(row, &number, part);
            }
        }
        let saved = block(
            grows.block.kind(),
            "grown",
            &fields.join(","),
            &inputs.join(","),
        );
        (project(&[when_started(&[saved])]), stacks)
    }

    #[test]
    fn the_compiler_reads_every_stack_of_a_block_built_from_its_description() {
        for grows in &GROWS {
            let (saved, stacks) = grown(grows, None);
            assert!(stacks >= 4, "{}", grows.block.kind());
            Program::read(&saved, &catalog()).unwrap();
            // A block Zonk doesn't have is only found in a stack the compiler reads.
            for broken in 0..stacks {
                let (saved, _) = grown(grows, Some(broken));
                assert!(
                    Program::read(&saved, &catalog()).is_err(),
                    "{} stack {broken}",
                    grows.block.kind()
                );
            }
        }
    }
}
