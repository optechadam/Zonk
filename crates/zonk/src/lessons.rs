//! `zonk lessons check`: reads a teacher's pathway as the Pi would, with the same limits, and
//! says what is wrong with it, so it can be fixed before it goes on the SD card. It needs no Pi.

use std::io;

use zonk_errors::{ZonkError, command::wrong, words};
use zonk_hat::Hat;
use zonk_pathways::{CheckWords, check_typed};

use crate::options::Flag;

/// The options of `zonk lessons check`.
pub const FLAGS: [Flag; 1] = [Flag {
    short: "-m",
    long: "--modules",
    value: "<folder>",
    about: words::HELP_MODULES,
}];

/// What `zonk lessons check` says when it is typed wrong.
const SENTENCES: CheckWords = CheckWords {
    not_a_pathway: words::NOT_A_PATHWAY,
    unknown_option: words::unknown_option,
};

/// Checks the pathway named after `check`, and prints what is wrong with it.
pub fn run(typed: &[&str]) -> Result<(), ZonkError> {
    match typed {
        ["check", rest @ ..] => {
            check_typed(rest, &Hat::all_sockets(), &SENTENCES, &mut io::stdout())
        }
        _ => Err(wrong(words::TRY_HELP)),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use zonk_errors::CommandError;

    use super::*;

    #[test]
    fn a_good_pathway_passes_and_a_broken_one_fails_with_how_many() {
        let folder = tempfile::tempdir().unwrap();
        let week = folder.path().join("Week");
        fs::create_dir_all(week.join("Day")).unwrap();
        fs::write(week.join("Pathway.md"), "---\ntitle: Week\n---\n").unwrap();
        fs::write(week.join("Day/One.md"), "Words.\n").unwrap();
        assert_eq!(run(&["check", week.to_str().unwrap()]), Ok(()));
        fs::write(week.join("Day/One.md"), "See [[Nowhere]].").unwrap();
        assert_eq!(
            run(&["check", week.to_str().unwrap()]),
            Err(CommandError::PathwayProblems { count: 1 }.into())
        );
    }

    #[test]
    fn words_typed_wrong_say_what_to_type_in_zonk() {
        let hint = |hint: &str| Err(wrong(hint));
        assert_eq!(run(&["check"]), hint(words::NOT_A_PATHWAY));
        assert_eq!(
            run(&["check", "a.zip", "b.zip"]),
            hint(words::NOT_A_PATHWAY)
        );
        assert_eq!(
            run(&["check", "a.zip", "-m"]),
            hint(&words::type_after("-m"))
        );
        assert_eq!(run(&["check", "-x"]), hint(&words::unknown_option("-x")));
        assert_eq!(run(&["check", "/"]), hint(words::NOT_A_PATHWAY));
        assert_eq!(run(&["look"]), hint(words::TRY_HELP));
        assert_eq!(run(&[]), hint(words::TRY_HELP));
    }
}
