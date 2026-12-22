//! The one error type used by every part of Zonk.
//!
//! [`ZonkError::message`] is for the kid. The `Display` text is for the log.
//!
//! Errors are moving out of [`ZonkError`]'s own list into one type for each area, in the crate
//! that owns it. Each implements [`Problem`] and travels inside [`ZonkError::Area`].

use std::{fmt, sync::Arc};

use thiserror::Error;

#[cfg(any(test, feature = "test-fixtures"))]
pub mod testing;

/// What kind of failure an error is. The web server gives each kind its own status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Something to fix in the blocks, a name, a setting or what was asked for.
    Mistake,
    /// What was asked for isn't there.
    Missing,
    /// Something else got there first, such as another page or a running project.
    Clash,
    /// The class code is needed first.
    LoginNeeded,
    /// The Pi is locked, because its settings couldn't be read.
    Locked,
    /// Too many wrong tries, for now.
    TooManyTries,
    /// Something on the Pi itself failed.
    PiFailed,
}

/// What every error says, whichever area it comes from. Its `Display` text is the log text,
/// which starts with its code, and its `source` is the cause.
pub trait Problem: std::error::Error + Send + Sync + 'static {
    /// The short name for this kind of error, such as `sensor_no_echo`. Pages and the log use
    /// it, so it never changes.
    fn code(&self) -> &'static str;
    /// What happened and what to try, in words a 10 year old can read.
    fn message(&self) -> String;
    /// What kind of failure it is.
    fn kind(&self) -> Kind;
}

/// An error from one area, shared cheaply between the threads and pages that see it.
#[derive(Clone)]
pub struct AreaError(Arc<dyn Problem>);

impl fmt::Debug for AreaError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&*self.0, formatter)
    }
}

impl fmt::Display for AreaError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&*self.0, formatter)
    }
}

impl std::error::Error for AreaError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.0.source()
    }
}

/// Two errors are the same when their codes and log text are, whatever caused them.
impl PartialEq for AreaError {
    fn eq(&self, other: &Self) -> bool {
        self.0.code() == other.0.code() && self.0.to_string() == other.0.to_string()
    }
}

impl Eq for AreaError {}

/// Everything that can go wrong in Zonk.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ZonkError {
    /// A saved project is damaged.
    #[error("project_unreadable detail={detail:?}")]
    ProjectUnreadable {
        /// What was wrong with it.
        detail: String,
    },
    /// A project is over a size limit.
    #[error("project_too_big detail={detail:?}")]
    ProjectTooBig {
        /// The limit it passed.
        detail: String,
    },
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
    /// A block divided by zero.
    #[error("divided_by_zero")]
    DividedByZero,
    /// A block asked for a servo's angle before the project turned it.
    #[error("servo_angle_unknown")]
    ServoAngleUnknown,
    /// A block in a space for another type.
    #[error("wrong_type needs={needs} found={found}")]
    WrongType {
        /// The type the space needs: number, string or boolean.
        needs: String,
        /// The type of the block in it.
        found: String,
    },
    /// Booleans put in order with <, ≤, ≥ or >.
    #[error("cannot_order")]
    CannotOrder,
    /// A variable that isn't a number, changed by an amount.
    #[error("change_not_number variable={variable:?} kind={kind}")]
    ChangeNotNumber {
        /// The variable's name.
        variable: String,
        /// Its type.
        kind: String,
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
        kind: String,
    },
    /// A return without a value, in a function that gives one back.
    #[error("return_needs_value function={function:?} kind={kind}")]
    ReturnNeedsValue {
        /// The function's name.
        function: String,
        /// The type it gives back.
        kind: String,
    },
    /// A return with a value, in a function that gives nothing back.
    #[error("return_has_value function={function:?}")]
    ReturnHasValue {
        /// The function's name.
        function: String,
    },
    /// Functions running inside each other, deeper than Zonk allows.
    #[error("too_deep most={most}")]
    TooDeep {
        /// The most functions that can run inside each other.
        most: usize,
    },
    /// Zonk found itself in a state its own code should never reach, such as a sensor giving the
    /// wrong kind of reading. A bug in Zonk, never the project's fault.
    #[error("internal detail={detail:?}")]
    Internal {
        /// What went wrong, for whoever fixes Zonk.
        detail: String,
    },
    /// An error from one area, with its own type.
    #[error(transparent)]
    Area(AreaError),
}

/// Any area's error becomes a `ZonkError` with `?`.
impl<P: Problem> From<P> for ZonkError {
    fn from(problem: P) -> Self {
        Self::Area(AreaError(Arc::new(problem)))
    }
}

impl ZonkError {
    /// The short name for this kind of error, such as `sensor_no_echo`. Pages and the log use
    /// it, so it never changes. It is also the first word of the `Display` text.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Area(area) => area.0.code(),
            Self::ProjectUnreadable { .. } => "project_unreadable",
            Self::ProjectTooBig { .. } => "project_too_big",
            Self::StackTooLong { .. } => "stack_too_long",
            Self::NothingToStart => "nothing_to_start",
            Self::EmptySlot => "empty_slot",
            Self::UnknownBlock { .. } => "unknown_block",
            Self::UnknownChoice { .. } => "unknown_choice",
            Self::SocketShared { .. } => "socket_shared",
            Self::MissingTune => "missing_tune",
            Self::BadTune { .. } => "bad_tune",
            Self::BadMorse { .. } => "bad_morse",
            Self::DividedByZero => "divided_by_zero",
            Self::ServoAngleUnknown => "servo_angle_unknown",
            Self::WrongType { .. } => "wrong_type",
            Self::CannotOrder => "cannot_order",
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
            Self::TooDeep { .. } => "too_deep",
            Self::Internal { .. } => "internal",
        }
    }

    /// What kind of failure it is.
    #[must_use]
    pub fn kind(&self) -> Kind {
        match self {
            Self::Area(area) => area.0.kind(),
            // Nothing a page sends can cause this: Zonk itself failed.
            Self::Internal { .. } => Kind::PiFailed,
            // What a page sends can cause these: the blocks, a name or the request needs
            // changing. Listed one by one, so a new error must be given a kind.
            Self::ProjectUnreadable { .. }
            | Self::ProjectTooBig { .. }
            | Self::StackTooLong { .. }
            | Self::NothingToStart
            | Self::EmptySlot
            | Self::UnknownBlock { .. }
            | Self::UnknownChoice { .. }
            | Self::SocketShared { .. }
            | Self::MissingTune
            | Self::BadTune { .. }
            | Self::BadMorse { .. }
            | Self::DividedByZero
            | Self::ServoAngleUnknown
            | Self::WrongType { .. }
            | Self::CannotOrder
            | Self::ChangeNotNumber { .. }
            | Self::NotANumber { .. }
            | Self::AnswerNotANumber { .. }
            | Self::StringTooLong { .. }
            | Self::UnknownFunction
            | Self::FunctionHasNoBlocks { .. }
            | Self::FunctionTwice { .. }
            | Self::GivesNothing { .. }
            | Self::InputOutside { .. }
            | Self::ReturnOutside
            | Self::StopLoopOutside
            | Self::MissingReturn { .. }
            | Self::ReturnNeedsValue { .. }
            | Self::ReturnHasValue { .. }
            | Self::TooDeep { .. } => Kind::Mistake,
        }
    }

    /// The area's error inside, if it is one of type `P`.
    #[must_use]
    pub fn downcast_ref<P: Problem>(&self) -> Option<&P> {
        let Self::Area(area) = self else {
            return None;
        };
        let inside: &(dyn std::error::Error + 'static) = &*area.0;
        inside.downcast_ref()
    }

    /// What happened and what to try, in words a 10 year old can read.
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::Area(area) => area.0.message(),
            Self::ProjectUnreadable { .. } => {
                "I can't read this project. Try going back to an earlier copy.".into()
            }
            Self::ProjectTooBig { .. } => {
                "This project is too big for me. Try splitting it into two projects.".into()
            }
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
            Self::DividedByZero => "I can't divide by zero. Check the number after the ÷.".into(),
            Self::ServoAngleUnknown => {
                "I don't know which way the servo points yet. Turn it to an angle first, then ask."
                    .into()
            }
            Self::WrongType { needs, found } => format!(
                "This space needs a {needs}, but that block gives a {found}. Swap in a block that gives a {needs}."
            ),
            Self::CannotOrder => {
                "<, ≤, ≥ and > only put numbers or strings in order. Use = or ≠ to compare booleans."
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
            Self::TooDeep { most } => format!(
                "Functions went more than {most} deep, so I stopped this stack. Check each one has a way to stop."
            ),
            Self::Internal { .. } => {
                "Something inside me went wrong with this block. Press ZONK! to try again.".into()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every_error() -> Vec<ZonkError> {
        let (socket, detail) = (|| "D5".to_owned(), || "ERRNO 5".to_owned());
        crate::every![ZonkError:
            Internal { detail: detail() },
            ProjectUnreadable { detail: detail() },
            ProjectTooBig { detail: detail() },
            StackTooLong { most: 500 },
            ServoAngleUnknown,
            NothingToStart,
            EmptySlot,
            UnknownBlock {
                kind: "mod:x:y".into(),
            },
            UnknownChoice {
                choice: "H9".into(),
            },
            SocketShared {
                socket: socket(),
                first: "distance sensor".into(),
                second: "buzzer".into(),
            },
            MissingTune,
            BadTune {
                name: "chorus".into(),
                detail: detail(),
            },
            BadMorse { found: "S".into() },
            DividedByZero,
            WrongType {
                needs: "boolean".into(),
                found: "number".into(),
            },
            CannotOrder,
            ChangeNotNumber {
                variable: "my greeting".into(),
                kind: "string".into(),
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
                function: "blink the light slowly".into(),
            },
            FunctionTwice {
                function: "blink the light slowly".into(),
            },
            GivesNothing {
                function: "blink the light slowly".into(),
            },
            InputOutside {
                input: "times".into(),
                function: "blink the light".into(),
            },
            ReturnOutside,
            StopLoopOutside,
            MissingReturn {
                function: "average of two numbers".into(),
                kind: "boolean".into(),
            },
            ReturnNeedsValue {
                function: "average of two numbers".into(),
                kind: "boolean".into(),
            },
            ReturnHasValue {
                function: "blink the light slowly".into(),
            },
            TooDeep { most: 100 },
            // A tuple variant, written with its field's number.
            Area {
                0: AreaError(Arc::new(sample("the card said no")))
            },
        ]
    }

    /// An area's error, as one in another crate would be.
    #[derive(Debug, Error)]
    #[error("sample_failed detail={detail:?}")]
    struct SampleFailed {
        detail: String,
        #[source]
        cause: std::io::Error,
    }

    impl Problem for SampleFailed {
        fn code(&self) -> &'static str {
            "sample_failed"
        }

        fn message(&self) -> String {
            "I couldn't keep that. Try again in a moment.".into()
        }

        fn kind(&self) -> Kind {
            Kind::PiFailed
        }
    }

    fn sample(detail: &str) -> SampleFailed {
        SampleFailed {
            detail: detail.into(),
            cause: std::io::Error::other("no space left"),
        }
    }

    /// Another area's error, to look for the wrong type.
    #[derive(Debug, Error)]
    #[error("other_failed")]
    struct OtherFailed;

    impl Problem for OtherFailed {
        fn code(&self) -> &'static str {
            "other_failed"
        }

        fn message(&self) -> String {
            "Something else went wrong.".into()
        }

        fn kind(&self) -> Kind {
            Kind::Mistake
        }
    }

    /// Passes an area's error on with `?`, as a caller in another area would.
    fn passed_on() -> Result<(), ZonkError> {
        Ok(Err::<(), _>(sample("the card said no"))?)
    }

    #[test]
    fn an_areas_error_says_what_it_says_inside_a_zonk_error() {
        let error = passed_on().unwrap_err();
        assert_eq!(error.code(), "sample_failed");
        assert_eq!(
            error.message(),
            "I couldn't keep that. Try again in a moment."
        );
        assert_eq!(error.kind(), Kind::PiFailed);
        assert_eq!(
            error.to_string(),
            r#"sample_failed detail="the card said no""#
        );
        let cause = std::error::Error::source(&error).map(ToString::to_string);
        assert_eq!(cause.as_deref(), Some("no space left"));
        assert_eq!(
            error
                .downcast_ref::<SampleFailed>()
                .map(|found| found.detail.as_str()),
            Some("the card said no")
        );
        assert!(error.downcast_ref::<OtherFailed>().is_none());
        let other = ZonkError::from(OtherFailed);
        assert_eq!(
            (other.code(), other.message(), other.to_string()),
            (
                "other_failed",
                "Something else went wrong.".into(),
                "other_failed".into()
            )
        );
        assert!(
            ZonkError::EmptySlot
                .downcast_ref::<SampleFailed>()
                .is_none()
        );
    }

    #[test]
    fn area_errors_are_the_same_when_their_code_and_log_text_are() {
        let error = ZonkError::from(sample("full"));
        assert_eq!(error.clone(), error);
        assert_eq!(error, ZonkError::from(sample("full")));
        assert_ne!(error, ZonkError::from(sample("gone")));
        assert_ne!(error, ZonkError::from(OtherFailed));
        assert_ne!(error, ZonkError::EmptySlot);
        assert!(format!("{error:?}").contains("SampleFailed"));
    }

    #[test]
    fn each_error_has_a_kind() {
        for (error, kind) in [
            (
                ZonkError::Internal {
                    detail: "bug".into(),
                },
                Kind::PiFailed,
            ),
            (ZonkError::EmptySlot, Kind::Mistake),
            (ZonkError::from(OtherFailed), Kind::Mistake),
        ] {
            assert_eq!(error.kind(), kind, "{error}");
        }
    }

    /// Names a kid or teacher chose, which can start a message as they wrote them.
    const CHOSEN_NAMES: [&str; 5] = [
        "average of two numbers",
        "blink the light",
        "chorus",
        "my greeting",
        "times",
    ];

    #[test]
    fn every_error_has_its_own_code_and_a_short_plain_message() {
        testing::check_every(&every_error(), &CHOSEN_NAMES);
    }

    #[test]
    fn log_text_keeps_the_detail() {
        let error = ZonkError::UnknownChoice {
            choice: "H9".into(),
        };
        assert_eq!(error.to_string(), r#"unknown_choice choice="H9""#);
        assert_eq!(error.code(), "unknown_choice");
    }
}
