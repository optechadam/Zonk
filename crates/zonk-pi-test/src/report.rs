//! What the checks found, as a value first and as lines to print second.

use crate::{person::Answer, words};

/// How one check went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Zonk showed what the check wants, and the person said yes if they were asked.
    Passed,
    /// Zonk showed something else, or the person said no.
    DidNotPass,
    /// It didn't run, or the person didn't say what happened, and nothing was seen to be wrong.
    Skipped,
}

/// One check, what Zonk said and what the person answered.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Checked {
    /// The check's name.
    pub name: String,
    /// Each line the project printed in the console.
    pub printed: Vec<String>,
    /// The message of each problem the project had.
    pub problems: Vec<String>,
    /// How the run ended, in Zonk's words, if it ended while it was watched.
    pub ended: Option<String>,
    /// Everything that isn't what the check wants, a sentence for each. This is also where
    /// Zonk's words go when it refuses to make or run the project.
    pub wrong: Vec<String>,
    /// The question the person was asked, and their answer.
    pub asked: Option<(String, Answer)>,
    /// Why the check didn't run, or didn't run to its end, when that is nobody's mistake.
    pub left_out: Option<String>,
}

impl Checked {
    /// A check with this name, about which nothing is known yet.
    #[must_use]
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            ..Self::default()
        }
    }

    /// How it went.
    #[must_use]
    pub fn verdict(&self) -> Verdict {
        let answer = self.asked.as_ref().map(|(_, answer)| *answer);
        if !self.wrong.is_empty() || answer == Some(Answer::No) {
            Verdict::DidNotPass
        } else if self.left_out.is_some() || answer == Some(Answer::Skipped) {
            Verdict::Skipped
        } else {
            Verdict::Passed
        }
    }
}

/// Everything the checks found on one Pi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// The Pi's name.
    pub pi: String,
    /// Its version of Zonk.
    pub version: String,
    /// Each check, in the order they ran.
    pub checks: Vec<Checked>,
    /// Whether Ctrl+C ended the checks before the last one.
    pub cut_short: bool,
}

impl Report {
    /// How many checks went this way.
    #[must_use]
    pub fn count(&self, verdict: Verdict) -> usize {
        let checks = self.checks.iter();
        checks.filter(|check| check.verdict() == verdict).count()
    }

    /// The report, a line at a time: each check, what Zonk said, and the person's answer.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        let mut lines = vec![words::report_for(&self.pi, &self.version)];
        for check in &self.checks {
            let went = match check.verdict() {
                Verdict::Passed => words::PASSED,
                Verdict::DidNotPass => words::DID_NOT_PASS,
                Verdict::Skipped => words::SKIPPED,
            };
            lines.push(String::new());
            lines.push(words::check_went(&check.name, went));
            let mut under: Vec<String> = Vec::new();
            under.extend(check.printed.iter().map(|line| words::zonk_printed(line)));
            under.extend(check.problems.iter().map(|said| words::zonk_said(said)));
            under.extend(check.ended.iter().map(|said| words::zonk_said(said)));
            under.extend(check.wrong.iter().cloned());
            under.extend(check.asked.iter().map(|(question, answer)| {
                let answer = match answer {
                    Answer::Yes => words::YES,
                    Answer::No => words::NO,
                    Answer::Skipped => words::SKIPPED,
                };
                words::answered(question, answer)
            }));
            under.extend(check.left_out.iter().cloned());
            lines.extend(under.iter().map(|line| format!("  {line}")));
        }
        lines.push(String::new());
        if self.cut_short {
            lines.push(words::STOPPED_EARLY.to_owned());
        }
        lines.push(words::totals(
            self.count(Verdict::Passed),
            self.count(Verdict::DidNotPass),
            self.count(Verdict::Skipped),
        ));
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(answer: Answer) -> Option<(String, Answer)> {
        Some(("Did the light blink three times?".into(), answer))
    }

    #[test]
    fn a_check_passes_only_when_nothing_is_wrong_and_nobody_said_no() {
        let mut check = Checked::new("LED blinks");
        assert_eq!(check.verdict(), Verdict::Passed);
        check.asked = asked(Answer::Yes);
        assert_eq!(check.verdict(), Verdict::Passed);
        check.asked = asked(Answer::Skipped);
        assert_eq!(check.verdict(), Verdict::Skipped);
        check.asked = asked(Answer::No);
        assert_eq!(check.verdict(), Verdict::DidNotPass);
        check.asked = None;
        check.left_out = Some(words::NEEDS_A_PERSON.into());
        assert_eq!(check.verdict(), Verdict::Skipped);
        // What Zonk got wrong counts, whatever the person says or doesn't.
        check.wrong.push(words::still_running(2.0));
        assert_eq!(check.verdict(), Verdict::DidNotPass);
        check.left_out = None;
        for answer in [Answer::Yes, Answer::No, Answer::Skipped] {
            check.asked = asked(answer);
            assert_eq!(check.verdict(), Verdict::DidNotPass);
        }
    }

    #[test]
    fn the_report_says_each_check_what_zonk_said_and_the_answer() {
        let passed = Checked {
            printed: vec!["on".into(), "off".into()],
            ended: Some("Finished.".into()),
            asked: asked(Answer::Yes),
            ..Checked::new("LED blinks")
        };
        let wrong = Checked {
            printed: vec!["1".into()],
            problems: vec!["I can't divide by zero.".into()],
            ended: Some("Finished.".into()),
            wrong: vec![
                words::wrong_line(1, "2", "1"),
                words::unwanted_problem("I can't divide by zero."),
            ],
            asked: asked(Answer::No),
            ..Checked::new("Counts")
        };
        let unsure = Checked {
            asked: asked(Answer::Skipped),
            ..Checked::new("Buzzer")
        };
        let left_out = Checked {
            left_out: Some(words::NEEDS_A_PERSON.into()),
            ..Checked::new("Button")
        };
        let mut report = Report {
            pi: "zonk-07".into(),
            version: "0.4.0".into(),
            checks: vec![passed, wrong, unsure, left_out],
            cut_short: false,
        };
        assert_eq!(report.count(Verdict::Passed), 1);
        assert_eq!(report.count(Verdict::DidNotPass), 1);
        assert_eq!(report.count(Verdict::Skipped), 2);
        assert_eq!(
            report.lines().join("\n"),
            "Report for zonk-07, Zonk 0.4.0

LED blinks: passed
  Zonk printed: on
  Zonk printed: off
  Zonk said: Finished.
  Did the light blink three times? yes

Counts: did not pass
  Zonk printed: 1
  Zonk said: I can't divide by zero.
  Zonk said: Finished.
  Line 1 should be \"2\", but Zonk printed \"1\".
  The check doesn't want this problem: I can't divide by zero.
  Did the light blink three times? no

Buzzer: skipped
  Did the light blink three times? skipped

Button: skipped
  It needs a person, so I left it out.

4 checks: 1 passed, 1 did not pass, 2 skipped."
        );
        report.cut_short = true;
        report.checks.truncate(1);
        assert_eq!(
            report.lines().join("\n"),
            "Report for zonk-07, Zonk 0.4.0

LED blinks: passed
  Zonk printed: on
  Zonk printed: off
  Zonk said: Finished.
  Did the light blink three times? yes

I stopped early, so the checks after these didn't run.
1 check: 1 passed, 0 did not pass, 0 skipped."
        );
    }
}
