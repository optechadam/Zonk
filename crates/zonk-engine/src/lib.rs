//! Reads the projects that the block editor saves, and runs them.
//!
//! [`Program::read`] turns a project into steps. [`Run`] runs them on some [`Devices`].

mod block_words;
mod built_in;
mod catalog;
mod compile;
mod count;
mod error;
#[cfg(any(test, feature = "test-fixtures"))]
pub mod fixtures;
mod grows;
mod list;
mod music;
pub mod names;
mod program;
mod project;
mod random;
mod run;
mod script;
#[cfg(any(test, feature = "test-fixtures"))]
pub mod testing;
mod value;
mod view;
mod world;

pub use block_words::{BLOCK_WORDS, Holds, Shows, Start, Words};
pub use built_in::{
    About, BooleanChoice, BuiltIn, CompareChoice, LoopChoice, MathChoice, Menu, Pick, SortChoice,
    StartBlock, StepBlock, StopChoice, Takes, ValueBlock,
};
pub use catalog::{
    Catalog, Change, Choice, Command, Compare, Do, Drawer, Field, ForATime, Give, Input, InputKind,
    ModuleBlock, Morse, Param, Past, Pattern, Places, Range, Remembered, Shape, Shown, Slot, Span,
    Tune, Undo, Unit, Units, Watch, When,
};
#[cfg(any(test, feature = "test-fixtures"))]
pub use error::CHOSEN_NAMES;
#[cfg(any(test, feature = "test-fixtures"))]
pub use error::every_error;
pub use error::{BlockError, Wanted};
pub use grows::{Buttons, GROWS, Grows, MOST_PARTS, Row};
pub use list::{Full, Item, Items, List, MOST_ITEMS};
pub use program::{Device, DeviceId, Problem, Program};
pub use run::{Next, Run};
pub use value::{Type, Value};
pub use view::{Call, Doing, Inside, Listed, Question, Stack, Touched};
pub use world::{Act, Devices, Reading, Report};
