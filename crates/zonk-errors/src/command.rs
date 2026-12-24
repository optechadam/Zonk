//! What can go wrong in a program typed in a terminal, `zonk` or `zonk-lessons`.

use thiserror::Error;

use crate::{Kind, Problem};

/// Why a typed command couldn't do what it was asked.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CommandError {
    /// A typed command wasn't understood.
    #[error("bad_command hint={hint:?}")]
    BadCommand {
        /// What to type instead, shown as it is. Never what the system said.
        hint: String,
    },
    /// Text couldn't be shown.
    #[error("print_failed detail={detail:?}")]
    PrintFailed {
        /// What the system reported.
        detail: String,
    },
    /// Checking a pathway found problems, which were shown already.
    #[error("pathway_problems count={count}")]
    PathwayProblems {
        /// How many.
        count: usize,
    },
}

impl Problem for CommandError {
    fn code(&self) -> &'static str {
        match self {
            Self::BadCommand { .. } => "bad_command",
            Self::PrintFailed { .. } => "print_failed",
            Self::PathwayProblems { .. } => "pathway_problems",
        }
    }

    fn message(&self) -> String {
        match self {
            Self::BadCommand { hint } => format!("I don't understand that. {hint}"),
            Self::PrintFailed { .. } => "I couldn't write in the terminal. Try again.".into(),
            Self::PathwayProblems { count } => {
                let problems = if *count == 1 {
                    "1 problem".to_owned()
                } else {
                    format!("{count} problems")
                };
                format!("I found {problems} in the pathway. Fix them, then check it again.")
            }
        }
    }

    fn kind(&self) -> Kind {
        match self {
            Self::BadCommand { .. } | Self::PathwayProblems { .. } => Kind::Mistake,
            Self::PrintFailed { .. } => Kind::PiFailed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_typed_wrong_or_a_pathway_to_fix_is_a_mistake() {
        let hint = CommandError::BadCommand {
            hint: "Try: zonk help".into(),
        };
        assert_eq!(hint.message(), "I don't understand that. Try: zonk help");
        assert_eq!(hint.kind(), Kind::Mistake);
        let one = CommandError::PathwayProblems { count: 1 };
        assert_eq!(
            one.message(),
            "I found 1 problem in the pathway. Fix them, then check it again."
        );
        assert_eq!(one.kind(), Kind::Mistake);
        let print = CommandError::PrintFailed {
            detail: "closed".into(),
        };
        assert_eq!(print.kind(), Kind::PiFailed);
    }
}
