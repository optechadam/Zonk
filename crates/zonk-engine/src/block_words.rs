//! What each built-in block says: its words, its tip, the drawer it is in and what its slots
//! start with. There is no drawing here, so anything can list the blocks in words. The editor
//! draws them from this table.

use crate::{
    built_in::{
        BooleanChoice, BuiltIn, CompareChoice, LoopChoice, MathChoice, Menu, Pick, SortChoice,
        StartBlock, StepBlock, StopChoice, Takes, ValueBlock,
    },
    catalog::Drawer,
};

/// One thing a block shows among its words, where a `%1` or the next number stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shows {
    /// One of the block's slots, by its place in [`BuiltIn::slots`], which names it and says what
    /// it takes.
    Slot(usize),
    /// The rest goes on a new line.
    NewLine,
    /// A list of the project's messages.
    Message,
    /// A list of the project's variables that hold this.
    Variable(Holds),
    /// A list to pick from.
    Pick(Menu),
    /// A box to type a number in.
    TypedNumber,
    /// A box to type a string in.
    TypedText,
}

/// Which variables a block's list of variables offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holds {
    /// Every variable.
    Any,
    /// The ones that hold a number.
    Number,
    /// The ones that hold a list.
    List,
}

/// What a slot starts with when its block comes out of the drawer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Start {
    /// This number, which can be typed over.
    Number(f64),
    /// This string, which can be typed over.
    Text(&'static str),
    /// True, which can be changed to false.
    True,
    /// A list of these numbers, which can be taken out.
    Numbers(&'static [f64]),
}

/// What one built-in block says.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Words {
    /// The block.
    pub block: BuiltIn,
    /// The drawer it is in. None for a block that is only used inside others.
    pub drawer: Option<Drawer>,
    /// A heading that comes before it in its drawer.
    pub heading: Option<&'static str>,
    /// Its words, with `%1`, `%2` and so on where the things it shows go. Empty for a block the
    /// page's script draws, which has its words there.
    pub says: &'static str,
    /// What goes at each number of its words, in order.
    pub shows: &'static [Shows],
    /// What it does, in a sentence or two.
    pub tip: &'static str,
    /// What its slots start with, by their place in [`BuiltIn::slots`].
    pub starts: &'static [(usize, Start)],
    /// Whether its drawer has it once for each choice of its list.
    pub each_choice: bool,
}

impl Words {
    /// A block in this drawer that says nothing yet.
    const fn of(block: BuiltIn, drawer: Option<Drawer>) -> Self {
        Self {
            block,
            drawer,
            heading: None,
            says: "",
            shows: &[],
            tip: "",
            starts: &[],
            each_choice: false,
        }
    }

    /// The slot at this place of the block's listing: its name and what it takes.
    #[must_use]
    pub fn slot(&self, place: usize) -> Option<(&'static str, Takes)> {
        self.block.slots().get(place).copied()
    }

    /// The list the block has once for each choice of, if it has one.
    #[must_use]
    pub fn each(&self) -> Option<Menu> {
        let menus = self.shows.iter().filter_map(|shows| match shows {
            Shows::Pick(menu) => Some(*menu),
            _ => None,
        });
        menus.take(usize::from(self.each_choice)).next()
    }

    /// The words as someone reads them, with a name in brackets for each thing the block shows.
    #[must_use]
    pub fn read(&self) -> String {
        let mut read = self.says.to_owned();
        // The highest number first, so "%1" doesn't match the start of "%10".
        for (place, shows) in self.shows.iter().enumerate().rev() {
            let name = match *shows {
                Shows::Slot(slot) => self.slot(slot).map_or("", |(name, _)| name).to_lowercase(),
                Shows::NewLine => String::new(),
                Shows::Message => "message".to_owned(),
                Shows::Variable(_) => "variable".to_owned(),
                Shows::Pick(menu) => menu.words.join("/"),
                Shows::TypedNumber => "number".to_owned(),
                Shows::TypedText => "string".to_owned(),
            };
            let name = if name.is_empty() {
                name
            } else {
                format!("[{name}]")
            };
            read = read.replace(&format!("%{}", place + 1), &name);
        }
        read.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

/// Every built-in block a drawer offers or another block holds, in the order the drawers show
/// them. A function's blocks aren't here: the page makes them to fit each function.
pub static BLOCK_WORDS: [Words; 72] = [
    Words {
        says: "when started",
        tip: "Runs the blocks below when you press ZONK!, or when the Pi turns on.",
        ..Words::of(
            BuiltIn::Starts(StartBlock::WhenStarted),
            Some(Drawer::Events),
        )
    },
    Words {
        says: "when I receive %1",
        shows: &[Shows::Message],
        tip: "Runs the blocks below when another stack broadcasts this message.",
        ..Words::of(
            BuiltIn::Starts(StartBlock::WhenReceived),
            Some(Drawer::Events),
        )
    },
    Words {
        says: "broadcast %1",
        shows: &[Shows::Message],
        tip: "Starts every \"when I receive\" stack with this message.",
        ..Words::of(BuiltIn::Step(StepBlock::Broadcast), Some(Drawer::Events))
    },
    Words {
        says: "broadcast %1 and wait",
        shows: &[Shows::Message],
        tip: "Starts every stack with this message, and waits until they are done.",
        ..Words::of(
            BuiltIn::Step(StepBlock::BroadcastWait),
            Some(Drawer::Events),
        )
    },
    Words {
        says: "wait %1 seconds",
        shows: &[Shows::Slot(0)],
        tip: "Waits before going on. Other stacks keep going.",
        starts: &[(0, Start::Number(1.0))],
        ..Words::of(BuiltIn::Step(StepBlock::Wait), Some(Drawer::Control))
    },
    Words {
        says: "repeat %1 %2 %3",
        shows: &[Shows::Slot(0), Shows::NewLine, Shows::Slot(1)],
        tip: "Runs the blocks inside this many times.",
        starts: &[(0, Start::Number(10.0))],
        ..Words::of(BuiltIn::Step(StepBlock::Repeat), Some(Drawer::Control))
    },
    Words {
        says: "for %1 in %2 %3 %4",
        shows: &[
            Shows::Slot(0),
            Shows::Slot(1),
            Shows::NewLine,
            Shows::Slot(2),
        ],
        tip: "Runs the blocks inside once for each item of the list, in order, with the variable set to that item. Drop a variable in the first space and a list in the second. The variable has the type of the list's items.",
        ..Words::of(BuiltIn::Step(StepBlock::For), Some(Drawer::Control))
    },
    Words {
        says: "forever %1 %2",
        shows: &[Shows::NewLine, Shows::Slot(0)],
        tip: "Runs the blocks inside again and again, until the project stops or a \"stop this loop\" inside it.",
        ..Words::of(BuiltIn::Step(StepBlock::Forever), Some(Drawer::Control))
    },
    Words::of(BuiltIn::Step(StepBlock::If), Some(Drawer::Control)),
    Words {
        starts: &[(0, Start::Number(1.0))],
        ..Words::of(BuiltIn::Step(StepBlock::Switch), Some(Drawer::Control))
    },
    Words {
        says: "wait until %1",
        shows: &[Shows::Slot(0)],
        tip: "Waits until this is true.",
        ..Words::of(BuiltIn::Step(StepBlock::WaitUntil), Some(Drawer::Control))
    },
    Words {
        says: "repeat %1 %2 %3 %4",
        shows: &[
            Shows::Pick(LoopChoice::MENU),
            Shows::Slot(0),
            Shows::NewLine,
            Shows::Slot(1),
        ],
        tip: "Runs the blocks inside again and again, while this is true or until it is. It checks before each time.",
        each_choice: true,
        ..Words::of(
            BuiltIn::Step(StepBlock::RepeatWhileUntil),
            Some(Drawer::Control),
        )
    },
    Words {
        says: "stop %1",
        shows: &[Shows::Pick(StopChoice::MENU)],
        tip: "Stops this stack, the loop it is in, the other stacks, or the whole project. This loop means the closest loop around it.",
        ..Words::of(BuiltIn::Step(StepBlock::Stop), Some(Drawer::Control))
    },
    Words {
        says: "%1 %2 %3",
        shows: &[
            Shows::Slot(0),
            Shows::Pick(MathChoice::MENU),
            Shows::Slot(1),
        ],
        tip: "Does a sum with two numbers. Pick the sign from the list.",
        starts: &[(0, Start::Number(0.0)), (1, Start::Number(0.0))],
        ..Words::of(BuiltIn::Value(ValueBlock::Math), Some(Drawer::Operators))
    },
    Words {
        says: "remainder of %1 ÷ %2",
        shows: &[Shows::Slot(0), Shows::Slot(1)],
        tip: "What is left over after dividing. 7 ÷ 3 leaves 1.",
        starts: &[(0, Start::Number(0.0)), (1, Start::Number(0.0))],
        ..Words::of(
            BuiltIn::Value(ValueBlock::Remainder),
            Some(Drawer::Operators),
        )
    },
    Words {
        says: "whole part of %1 ÷ %2",
        shows: &[Shows::Slot(0), Shows::Slot(1)],
        tip: "How many whole times the second number fits in the first, rounded down. 7 ÷ 2 gives 3, and the remainder block gives the 1 left over.",
        starts: &[(0, Start::Number(0.0)), (1, Start::Number(0.0))],
        ..Words::of(
            BuiltIn::Value(ValueBlock::WholePart),
            Some(Drawer::Operators),
        )
    },
    Words {
        says: "round %1",
        shows: &[Shows::Slot(0)],
        tip: "The nearest whole number.",
        starts: &[(0, Start::Number(0.0))],
        ..Words::of(BuiltIn::Value(ValueBlock::Round), Some(Drawer::Operators))
    },
    Words {
        says: "random number from %1 to %2",
        shows: &[Shows::Slot(0), Shows::Slot(1)],
        tip: "A surprise number. Both ends are included.",
        starts: &[(0, Start::Number(1.0)), (1, Start::Number(10.0))],
        ..Words::of(BuiltIn::Value(ValueBlock::Random), Some(Drawer::Operators))
    },
    Words {
        says: "%1 as a string",
        shows: &[Shows::Slot(0)],
        tip: "Writes this number as a string, such as \"2.5\".",
        starts: &[(0, Start::Number(0.0))],
        ..Words::of(
            BuiltIn::Value(ValueBlock::NumberAsString),
            Some(Drawer::Operators),
        )
    },
    Words {
        says: "format %1 with %2 decimal places",
        shows: &[Shows::Slot(0), Shows::Slot(1)],
        tip: "Writes this number as a string, rounded to this many places after the point.",
        starts: &[(0, Start::Number(2.675)), (1, Start::Number(2.0))],
        ..Words::of(BuiltIn::Value(ValueBlock::Format), Some(Drawer::Operators))
    },
    Words {
        heading: Some("Strings"),
        says: "%1 + %2",
        shows: &[Shows::Slot(0), Shows::Slot(1)],
        tip: "Joins two strings into one: \"ice\" + \"cream\" is \"icecream\".",
        starts: &[(0, Start::Text("ice")), (1, Start::Text("cream"))],
        ..Words::of(BuiltIn::Value(ValueBlock::Join), Some(Drawer::Operators))
    },
    Words {
        says: "%1 × %2",
        shows: &[Shows::Slot(0), Shows::Slot(1)],
        tip: "This string, this many times in a row: \"ha\" × 3 is \"hahaha\".",
        starts: &[(0, Start::Text("ha")), (1, Start::Number(3.0))],
        ..Words::of(
            BuiltIn::Value(ValueBlock::StringTimes),
            Some(Drawer::Operators),
        )
    },
    Words {
        says: "length of %1",
        shows: &[Shows::Slot(0)],
        tip: "How many letters, digits, spaces and symbols this string has.",
        starts: &[(0, Start::Text("hello"))],
        ..Words::of(BuiltIn::Value(ValueBlock::Length), Some(Drawer::Operators))
    },
    Words {
        says: "letter %1 of %2",
        shows: &[Shows::Slot(0), Shows::Slot(1)],
        tip: "The letter at this position. Positions count from 0, so the first letter is letter 0.",
        starts: &[(0, Start::Number(0.0)), (1, Start::Text("hello"))],
        ..Words::of(BuiltIn::Value(ValueBlock::Letter), Some(Drawer::Operators))
    },
    Words {
        says: "%1 in lowercase",
        shows: &[Shows::Slot(0)],
        tip: "This string with no capitals. Use it to compare without capitals.",
        starts: &[(0, Start::Text("Hello"))],
        ..Words::of(
            BuiltIn::Value(ValueBlock::Lowercase),
            Some(Drawer::Operators),
        )
    },
    Words {
        says: "%1 as a number",
        shows: &[Shows::Slot(0)],
        tip: "The number written in this string. Stops if it isn't a number.",
        starts: &[(0, Start::Text("42"))],
        ..Words::of(
            BuiltIn::Value(ValueBlock::AsNumber),
            Some(Drawer::Operators),
        )
    },
    Words {
        says: "%1",
        shows: &[Shows::Pick(BooleanChoice::MENU)],
        tip: "True or false.",
        ..Words::of(BuiltIn::Value(ValueBlock::Boolean), Some(Drawer::Logic))
    },
    Words {
        says: "%1 %2 %3",
        shows: &[
            Shows::Slot(0),
            Shows::Pick(CompareChoice::MENU),
            Shows::Slot(1),
        ],
        tip: "Compares two values of the same type. Strings go in dictionary order, and capitals count.",
        starts: &[(0, Start::Number(0.0)), (1, Start::Number(0.0))],
        ..Words::of(BuiltIn::Value(ValueBlock::Compare), Some(Drawer::Logic))
    },
    Words {
        says: "%1 and %2",
        shows: &[Shows::Slot(0), Shows::Slot(1)],
        tip: "True if both of these are true.",
        ..Words::of(BuiltIn::Value(ValueBlock::And), Some(Drawer::Logic))
    },
    Words {
        says: "%1 or %2",
        shows: &[Shows::Slot(0), Shows::Slot(1)],
        tip: "True if at least one of these is true.",
        ..Words::of(BuiltIn::Value(ValueBlock::Or), Some(Drawer::Logic))
    },
    Words {
        says: "not %1",
        shows: &[Shows::Slot(0)],
        tip: "True if this is false.",
        ..Words::of(BuiltIn::Value(ValueBlock::Not), Some(Drawer::Logic))
    },
    Words {
        says: "%1 contains %2",
        shows: &[Shows::Slot(0), Shows::Slot(1)],
        tip: "True if the second string is inside the first. Capitals count.",
        starts: &[(0, Start::Text("butterfly")), (1, Start::Text("fly"))],
        ..Words::of(BuiltIn::Value(ValueBlock::Contains), Some(Drawer::Logic))
    },
    Words {
        says: "is %1 a number?",
        shows: &[Shows::Slot(0)],
        tip: "True if this string is a number that \"as a number\" can read.",
        starts: &[(0, Start::Text("42"))],
        ..Words::of(BuiltIn::Value(ValueBlock::IsNumber), Some(Drawer::Logic))
    },
    Words {
        says: "%1 as a string",
        shows: &[Shows::Slot(0)],
        tip: "Writes this boolean as a string: \"true\" or \"false\".",
        starts: &[(0, Start::True)],
        ..Words::of(
            BuiltIn::Value(ValueBlock::BooleanAsString),
            Some(Drawer::Logic),
        )
    },
    Words {
        says: "%1",
        shows: &[Shows::Variable(Holds::Any)],
        tip: "What is in this variable. Its shape shows its type.",
        ..Words::of(
            BuiltIn::Value(ValueBlock::GetVariable),
            Some(Drawer::Variables),
        )
    },
    Words {
        says: "set %1 to %2",
        shows: &[Shows::Variable(Holds::Any), Shows::Slot(0)],
        tip: "Puts a value of the variable's type in it.",
        starts: &[(0, Start::Number(0.0))],
        ..Words::of(
            BuiltIn::Step(StepBlock::SetVariable),
            Some(Drawer::Variables),
        )
    },
    Words {
        says: "change %1 by %2",
        shows: &[Shows::Variable(Holds::Number), Shows::Slot(0)],
        tip: "Adds to a number variable. Use a minus number to take away.",
        starts: &[(0, Start::Number(1.0))],
        ..Words::of(
            BuiltIn::Step(StepBlock::ChangeVariable),
            Some(Drawer::Variables),
        )
    },
    Words {
        says: "print %1",
        shows: &[Shows::Slot(0)],
        tip: "Shows this in the console while your project runs. It isn't saved. Any type fits.",
        starts: &[(0, Start::Text("hello"))],
        ..Words::of(BuiltIn::Step(StepBlock::Print), Some(Drawer::Variables))
    },
    Words {
        says: "ask %1",
        shows: &[Shows::Slot(0)],
        tip: "Prints this question in the console and waits for an answer typed there. Gives the answer as a string. The other stacks keep going.",
        starts: &[(0, Start::Text("What's your name?"))],
        ..Words::of(BuiltIn::Value(ValueBlock::Ask), Some(Drawer::Variables))
    },
    Words {
        says: "ask for a number %1",
        shows: &[Shows::Slot(0)],
        tip: "Prints this question in the console and waits for a number typed there. Asks again if the answer isn't a number.",
        starts: &[(0, Start::Text("How many?"))],
        ..Words::of(
            BuiltIn::Value(ValueBlock::AskNumber),
            Some(Drawer::Variables),
        )
    },
    Words {
        says: "log %1",
        shows: &[Shows::Slot(0)],
        tip: "Writes this in your project's log on the Pi, with the time, so you can look later. Any type fits.",
        starts: &[(0, Start::Text("hello"))],
        ..Words::of(BuiltIn::Step(StepBlock::Log), Some(Drawer::Variables))
    },
    Words::of(BuiltIn::Value(ValueBlock::List), Some(Drawer::Lists)),
    Words {
        says: "add %1 to %2",
        shows: &[Shows::Slot(0), Shows::Variable(Holds::List)],
        tip: "Adds this to the end of the list. A list holds 1,000 items at most.",
        starts: &[(0, Start::Number(0.0))],
        ..Words::of(BuiltIn::Step(StepBlock::ListAdd), Some(Drawer::Lists))
    },
    Words {
        says: "item %1 of %2",
        shows: &[Shows::Slot(0), Shows::Slot(1)],
        tip: "The item at this position. Positions count from 0, so the first item is item 0.",
        starts: &[
            (0, Start::Number(0.0)),
            (1, Start::Numbers(&[1.0, 2.0, 3.0])),
        ],
        ..Words::of(BuiltIn::Value(ValueBlock::ListItem), Some(Drawer::Lists))
    },
    Words {
        says: "replace item %1 of %2 with %3",
        shows: &[Shows::Slot(0), Shows::Variable(Holds::List), Shows::Slot(1)],
        tip: "Puts this in the list in place of the item at this position. Positions count from 0.",
        starts: &[(0, Start::Number(0.0)), (1, Start::Number(0.0))],
        ..Words::of(BuiltIn::Step(StepBlock::ListReplace), Some(Drawer::Lists))
    },
    Words {
        says: "delete item %1 of %2",
        shows: &[Shows::Slot(0), Shows::Variable(Holds::List)],
        tip: "Takes the item at this position out of the list. The items after it move up one. Positions count from 0.",
        starts: &[(0, Start::Number(0.0))],
        ..Words::of(BuiltIn::Step(StepBlock::ListDelete), Some(Drawer::Lists))
    },
    Words {
        says: "delete all of %1",
        shows: &[Shows::Variable(Holds::List)],
        tip: "Takes every item out of the list, so it is empty.",
        ..Words::of(BuiltIn::Step(StepBlock::ListClear), Some(Drawer::Lists))
    },
    Words {
        says: "length of %1",
        shows: &[Shows::Slot(0)],
        tip: "How many items the list has.",
        starts: &[(0, Start::Numbers(&[1.0, 2.0, 3.0]))],
        ..Words::of(BuiltIn::Value(ValueBlock::ListLength), Some(Drawer::Lists))
    },
    Words {
        says: "%1 is empty?",
        shows: &[Shows::Slot(0)],
        tip: "True if the list has no items.",
        starts: &[(0, Start::Numbers(&[1.0, 2.0, 3.0]))],
        ..Words::of(BuiltIn::Value(ValueBlock::ListIsEmpty), Some(Drawer::Lists))
    },
    Words {
        says: "%1 contains %2?",
        shows: &[Shows::Slot(0), Shows::Slot(1)],
        tip: "True if this is one of the list's items.",
        starts: &[
            (0, Start::Numbers(&[1.0, 2.0, 3.0])),
            (1, Start::Number(0.0)),
        ],
        ..Words::of(
            BuiltIn::Value(ValueBlock::ListContains),
            Some(Drawer::Lists),
        )
    },
    Words {
        starts: &[(0, Start::Number(0.0)), (1, Start::Number(9.0))],
        ..Words::of(BuiltIn::Value(ValueBlock::Numbers), Some(Drawer::Lists))
    },
    Words {
        heading: Some("More with lists"),
        says: "%1 + %2",
        shows: &[Shows::Slot(0), Shows::Slot(1)],
        tip: "A new list with the items of the first list, then the items of the second. Both lists must hold the same type.",
        ..Words::of(BuiltIn::Value(ValueBlock::ListJoin), Some(Drawer::Lists))
    },
    Words {
        says: "remove %1 from %2",
        shows: &[Shows::Slot(0), Shows::Variable(Holds::List)],
        tip: "Takes every item equal to this out of the list. If there is none, nothing changes.",
        starts: &[(0, Start::Number(0.0))],
        ..Words::of(BuiltIn::Step(StepBlock::ListRemove), Some(Drawer::Lists))
    },
    Words {
        says: "insert %1 at %2 of %3",
        shows: &[Shows::Slot(0), Shows::Slot(1), Shows::Variable(Holds::List)],
        tip: "Puts this in the list at this position, and moves the items from there on up one. Positions count from 0.",
        starts: &[(0, Start::Number(0.0)), (1, Start::Number(0.0))],
        ..Words::of(BuiltIn::Step(StepBlock::ListInsert), Some(Drawer::Lists))
    },
    Words {
        says: "position of %1 in %2",
        shows: &[Shows::Slot(0), Shows::Slot(1)],
        tip: "Where this comes first in the list, counting from 0. Check with contains first, because looking for something that isn't there stops the stack.",
        starts: &[
            (0, Start::Number(0.0)),
            (1, Start::Numbers(&[1.0, 2.0, 3.0])),
        ],
        ..Words::of(
            BuiltIn::Value(ValueBlock::ListPosition),
            Some(Drawer::Lists),
        )
    },
    Words {
        says: "last item of %1",
        shows: &[Shows::Slot(0)],
        tip: "The item at the end of the list. The list can't be empty.",
        starts: &[(0, Start::Numbers(&[1.0, 2.0, 3.0]))],
        ..Words::of(BuiltIn::Value(ValueBlock::ListLast), Some(Drawer::Lists))
    },
    Words {
        says: "random item of %1",
        shows: &[Shows::Slot(0)],
        tip: "One item of the list, picked by chance. The list can't be empty.",
        starts: &[(0, Start::Numbers(&[1.0, 2.0, 3.0]))],
        ..Words::of(BuiltIn::Value(ValueBlock::ListRandom), Some(Drawer::Lists))
    },
    Words {
        heading: Some("Strings and lists"),
        says: "split %1 by %2",
        shows: &[Shows::Slot(0), Shows::Slot(1)],
        tip: "Cuts the string at each place the second string comes, and gives the pieces as a list of strings.",
        starts: &[(0, Start::Text("red,green,blue")), (1, Start::Text(","))],
        ..Words::of(BuiltIn::Value(ValueBlock::Split), Some(Drawer::Lists))
    },
    Words {
        says: "join %1 with %2",
        shows: &[Shows::Slot(0), Shows::Slot(1)],
        tip: "One string with every item of the list, and the second string between each two.",
        starts: &[
            (0, Start::Numbers(&[1.0, 2.0, 3.0])),
            (1, Start::Text(", ")),
        ],
        ..Words::of(
            BuiltIn::Value(ValueBlock::ListToString),
            Some(Drawer::Lists),
        )
    },
    Words {
        says: "letters of %1",
        shows: &[Shows::Slot(0)],
        tip: "Each letter of the string, as a list of strings.",
        starts: &[(0, Start::Text("hello"))],
        ..Words::of(BuiltIn::Value(ValueBlock::Letters), Some(Drawer::Lists))
    },
    Words {
        heading: Some("Number lists and order"),
        says: "sum of %1",
        shows: &[Shows::Slot(0)],
        tip: "All the numbers in the list added up. An empty list gives 0.",
        starts: &[(0, Start::Numbers(&[1.0, 2.0, 3.0]))],
        ..Words::of(BuiltIn::Value(ValueBlock::ListSum), Some(Drawer::Lists))
    },
    Words {
        says: "average of %1",
        shows: &[Shows::Slot(0)],
        tip: "The sum of the list's numbers divided by how many there are. The list can't be empty.",
        starts: &[(0, Start::Numbers(&[1.0, 2.0, 3.0]))],
        ..Words::of(BuiltIn::Value(ValueBlock::ListAverage), Some(Drawer::Lists))
    },
    Words {
        says: "smallest of %1",
        shows: &[Shows::Slot(0)],
        tip: "The smallest number in the list. The list can't be empty.",
        starts: &[(0, Start::Numbers(&[1.0, 2.0, 3.0]))],
        ..Words::of(
            BuiltIn::Value(ValueBlock::ListSmallest),
            Some(Drawer::Lists),
        )
    },
    Words {
        says: "largest of %1",
        shows: &[Shows::Slot(0)],
        tip: "The largest number in the list. The list can't be empty.",
        starts: &[(0, Start::Numbers(&[1.0, 2.0, 3.0]))],
        ..Words::of(BuiltIn::Value(ValueBlock::ListLargest), Some(Drawer::Lists))
    },
    Words {
        says: "sort %1 %2",
        shows: &[Shows::Slot(0), Shows::Pick(SortChoice::MENU)],
        tip: "A new list with the items in order. Up puts the smallest first, and down the largest. Strings go in dictionary order, with capitals first. The list you give it stays as it was.",
        starts: &[(0, Start::Numbers(&[1.0, 2.0, 3.0]))],
        ..Words::of(BuiltIn::Value(ValueBlock::ListSort), Some(Drawer::Lists))
    },
    Words {
        says: "reverse %1",
        shows: &[Shows::Slot(0)],
        tip: "A new list with the items from last to first. The list you give it stays as it was.",
        starts: &[(0, Start::Numbers(&[1.0, 2.0, 3.0]))],
        ..Words::of(BuiltIn::Value(ValueBlock::ListReverse), Some(Drawer::Lists))
    },
    Words {
        says: "timer",
        tip: "Seconds since the project started or the timer was reset.",
        ..Words::of(BuiltIn::Value(ValueBlock::Timer), Some(Drawer::Sensors))
    },
    Words {
        says: "reset timer",
        tip: "Sets the timer back to 0.",
        ..Words::of(BuiltIn::Step(StepBlock::ResetTimer), Some(Drawer::Sensors))
    },
    Words {
        says: "set tempo to %1 beats per minute",
        shows: &[Shows::Slot(0)],
        tip: "How fast tunes play. It doesn't change \"play note\".",
        starts: &[(0, Start::Number(120.0))],
        ..Words::of(BuiltIn::Step(StepBlock::SetTempo), Some(Drawer::Sound))
    },
    Words {
        says: "set Morse dot to %1 seconds",
        shows: &[Shows::Slot(0)],
        tip: "How long a Morse code dot lasts. A dash is three times as long.",
        starts: &[(0, Start::Number(0.15))],
        ..Words::of(BuiltIn::Step(StepBlock::SetMorseDot), Some(Drawer::Sound))
    },
    Words {
        says: "%1",
        shows: &[Shows::TypedNumber],
        tip: "",
        ..Words::of(BuiltIn::Value(ValueBlock::Number), None)
    },
    Words {
        says: "%1",
        shows: &[Shows::TypedText],
        tip: "",
        ..Words::of(BuiltIn::Value(ValueBlock::Text), None)
    },
];

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::value::Type;

    fn words_of(block: impl Into<BuiltIn>) -> &'static Words {
        let block = block.into();
        let mut found = BLOCK_WORDS.iter().filter(|words| words.block == block);
        let words = found
            .next()
            .unwrap_or_else(|| panic!("{block:?} has no words"));
        assert!(found.next().is_none(), "{block:?} is in the table twice");
        words
    }

    #[test]
    fn every_block_drawn_from_the_list_has_its_words_once_and_a_tip() {
        for block in BuiltIn::ALL {
            if block.about().drawn_by_page {
                continue;
            }
            let words = words_of(block);
            assert!(!words.says.is_empty(), "{block:?} says nothing");
            // The boxes for a typed number and a typed string explain themselves.
            let typed = words.drawer.is_none();
            assert_eq!(words.tip.is_empty(), typed, "{block:?}: {:?}", words.tip);
        }
    }

    #[test]
    fn a_block_the_page_draws_has_no_words_here() {
        let by_page: Vec<&Words> = BLOCK_WORDS
            .iter()
            .filter(|words| words.block.about().drawn_by_page)
            .collect();
        let blocks: Vec<&str> = by_page.iter().map(|words| words.block.kind()).collect();
        assert_eq!(
            blocks,
            ["zonk_if", "zonk_switch", "zonk_list", "zonk_numbers"]
        );
        for words in by_page {
            // It may still say what its slots start with.
            let nothing = Words {
                starts: words.starts,
                ..Words::of(words.block, words.drawer)
            };
            assert_eq!(*words, nothing);
            assert!(words.drawer.is_some());
            assert_eq!(words.read(), "");
        }
    }

    #[test]
    fn the_words_have_one_number_for_each_thing_shown() {
        for words in &BLOCK_WORDS {
            let mut rest = words.says.to_owned();
            for place in (1..=words.shows.len()).rev() {
                let number = format!("%{place}");
                assert_eq!(rest.matches(&number).count(), 1, "{}: {number}", words.says);
                rest = rest.replace(&number, "");
            }
            assert!(!rest.contains('%'), "{} has a number too many", words.says);
        }
    }

    #[test]
    fn every_slot_of_a_block_is_shown_once() {
        for words in &BLOCK_WORDS {
            if words.block.about().drawn_by_page {
                continue;
            }
            let shown: Vec<usize> = words
                .shows
                .iter()
                .filter_map(|shows| match shows {
                    Shows::Slot(place) => Some(*place),
                    _ => None,
                })
                .collect();
            let once: BTreeSet<usize> = shown.iter().copied().collect();
            let all: BTreeSet<usize> = (0..words.block.slots().len()).collect();
            assert_eq!(
                shown.len(),
                once.len(),
                "{:?} shows a slot twice",
                words.block
            );
            assert_eq!(once, all, "{:?}", words.block);
        }
    }

    #[test]
    fn a_slot_starts_with_something_it_takes() {
        for words in &BLOCK_WORDS {
            let mut filled = BTreeSet::new();
            for &(place, start) in words.starts {
                assert!(filled.insert(place), "{:?} fills a slot twice", words.block);
                let (name, takes) = words.slot(place).expect("the slot is listed");
                // A slot that takes any value starts with a number or a string.
                let fits = matches!(
                    (start, takes),
                    (
                        Start::Number(_),
                        Takes::Value(Type::Number) | Takes::Item | Takes::AnyValue
                    ) | (Start::Text(_), Takes::Value(Type::String) | Takes::AnyValue)
                        | (Start::True, Takes::Value(Type::Boolean))
                        | (Start::Numbers(_), Takes::List | Takes::Value(Type::List(_)))
                );
                assert!(fits, "{:?}: {name} starts with {start:?}", words.block);
            }
        }
    }

    #[test]
    fn only_the_loop_is_offered_once_for_each_choice() {
        for words in &BLOCK_WORDS {
            let looped = words.block == BuiltIn::Step(StepBlock::RepeatWhileUntil);
            assert_eq!(words.each_choice, looped, "{:?}", words.block);
            assert_eq!(words.each(), looped.then_some(LoopChoice::MENU));
        }
        // A block with a list that is offered once shows the list and nothing more.
        assert_eq!(words_of(StepBlock::Stop).each(), None);
    }

    #[test]
    fn every_choice_of_a_list_says_something() {
        for words in &BLOCK_WORDS {
            for shows in words.shows {
                let Shows::Pick(menu) = shows else { continue };
                assert_eq!(menu.names.len(), menu.words.len(), "{}", menu.field);
                assert!(menu.words.iter().all(|says| !says.is_empty()));
                assert_eq!(words.block.choices(menu.field), menu.names);
            }
        }
        assert_eq!(
            StopChoice::WORDS,
            ["this stack", "this loop", "other stacks", "everything"]
        );
        assert_eq!(MathChoice::WORDS, ["+", "−", "×", "÷"]);
        assert_eq!(CompareChoice::WORDS, ["<", "≤", "=", "≠", "≥", ">"]);
        assert_eq!(BooleanChoice::WORDS, ["true", "false"]);
        assert_eq!(SortChoice::WORDS, ["up", "down"]);
    }

    #[test]
    fn the_blocks_can_be_listed_in_words_with_nothing_but_the_engine() {
        let read = |block: BuiltIn| words_of(block).read();
        assert_eq!(read(StartBlock::WhenStarted.into()), "when started");
        assert_eq!(
            read(StartBlock::WhenReceived.into()),
            "when I receive [message]"
        );
        assert_eq!(
            read(StepBlock::RepeatWhileUntil.into()),
            "repeat [while/until] [condition] [do]"
        );
        assert_eq!(read(ValueBlock::Math.into()), "[a] [+/−/×/÷] [b]");
        assert_eq!(
            read(StepBlock::ChangeVariable.into()),
            "change [variable] by [delta]"
        );
        assert_eq!(read(ValueBlock::Number.into()), "[number]");
        assert_eq!(read(ValueBlock::Text.into()), "[string]");
        let drawers: Vec<String> = BLOCK_WORDS
            .iter()
            .filter(|words| !words.says.is_empty())
            .map(|words| {
                format!(
                    "{}: {}",
                    words.drawer.map_or("", Drawer::title),
                    words.read()
                )
            })
            .collect();
        assert_eq!(drawers.len(), 68);
        let once: BTreeSet<&String> = drawers.iter().collect();
        assert_eq!(once.len(), 68, "two blocks of a drawer read the same");
        assert!(drawers.contains(&"Lists: sort [list] [up/down]".to_owned()));
    }

    #[test]
    fn headings_come_before_the_first_block_of_their_group() {
        let headings: Vec<(&str, &str)> = BLOCK_WORDS
            .iter()
            .filter_map(|words| Some((words.heading?, words.block.kind())))
            .collect();
        assert_eq!(
            headings,
            [
                ("Strings", "zonk_join"),
                ("More with lists", "zonk_list_join"),
                ("Strings and lists", "zonk_split"),
                ("Number lists and order", "zonk_list_sum"),
            ]
        );
    }
}
