//! What a run showed in the live view, and whether that is what a check wants. Nothing here
//! talks to a Pi.

use std::collections::BTreeMap;

use zonk_wire::{Live, Phase, ValueNow};

use crate::{
    check::{Expect, Wanted},
    words,
};

/// Everything one run showed, gathered from each look at the live view.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Watched {
    /// What the run was doing when it was last seen. `None` until it is seen at all.
    pub phase: Option<Phase>,
    /// Each line it printed in the console, in order.
    pub printed: Vec<String>,
    /// How many lines it printed that went by between two looks, so they aren't in `printed`.
    pub missed: u64,
    /// Each variable, as it was last seen while the run was going. Zonk shows none once a run
    /// has ended.
    pub variables: BTreeMap<String, ValueNow>,
    /// The message of each problem it had.
    pub problems: Vec<String>,
    /// How it ended, in Zonk's words.
    pub ended: Option<String>,
    /// How many printed lines have been counted.
    counted: u64,
}

impl Watched {
    /// Takes in one look at the run.
    pub fn see(&mut self, live: &Live) {
        self.phase = Some(live.phase);
        let new = live.printed.saturating_sub(self.counted);
        self.counted = live.printed;
        let new = usize::try_from(new).unwrap_or(usize::MAX);
        let shown = new.min(live.console.len());
        let missed = u64::try_from(new.saturating_sub(shown)).unwrap_or(u64::MAX);
        self.missed = self.missed.saturating_add(missed);
        let skipped = live.console.len().saturating_sub(shown);
        self.printed
            .extend(live.console.iter().skip(skipped).cloned());
        if let Some(inside) = &live.inside {
            for variable in &inside.variables {
                self.variables
                    .insert(variable.name.clone(), variable.value.clone());
            }
        }
        for problem in &live.problems {
            if !self.problems.contains(&problem.message) {
                self.problems.push(problem.message.clone());
            }
        }
        self.ended.clone_from(&live.ended);
    }

    /// Whether the run's stacks have nothing left to do. A light it left on may still be on.
    #[must_use]
    pub fn is_over(&self) -> bool {
        self.phase.is_some_and(|phase| phase != Phase::Running)
    }

    /// Whether the run still has its sockets, as far as was seen.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.phase.is_none_or(Phase::active)
    }
}

/// How following a run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// Its stacks came to their end, or something stopped it.
    Over,
    /// It showed everything the check wants, and the check doesn't need it to end.
    SawEverything,
    /// The check's time limit passed.
    TimeLimit,
    /// The connection to the Pi went away.
    Lost,
}

/// Whether two numbers are the same, as closely as a number written in a check can say.
fn same_number(wanted: f64, held: f64) -> bool {
    let size = wanted.abs().max(held.abs()).max(1.0);
    (wanted - held).abs() <= size * 1e-9
}

fn same_numbers(wanted: &[f64], held: &[f64]) -> bool {
    let pairs = wanted.iter().zip(held);
    wanted.len() == held.len() && pairs.into_iter().all(|(a, b)| same_number(*a, *b))
}

/// Whether a variable holds what is wanted. An empty list is the same whatever it is a list of.
fn holds(wanted: &Wanted, held: &ValueNow) -> bool {
    match (wanted, held) {
        (Wanted::Boolean(wanted), ValueNow::Boolean(held)) => wanted == held,
        (Wanted::Number(wanted), ValueNow::Number(held)) => same_number(*wanted, *held),
        (Wanted::String(wanted), ValueNow::String(held)) => wanted == held,
        (Wanted::Booleans(wanted), ValueNow::ListOfBooleans(held)) => wanted == held,
        (Wanted::Numbers(wanted), ValueNow::ListOfNumbers(held)) => same_numbers(wanted, held),
        (Wanted::Strings(wanted), ValueNow::ListOfStrings(held)) => wanted == held,
        _ => is_empty_list(wanted) && is_empty_held(held),
    }
}

fn is_empty_list(wanted: &Wanted) -> bool {
    match wanted {
        Wanted::Booleans(list) => list.is_empty(),
        Wanted::Numbers(list) => list.is_empty(),
        Wanted::Strings(list) => list.is_empty(),
        Wanted::Boolean(_) | Wanted::Number(_) | Wanted::String(_) => false,
    }
}

fn is_empty_held(held: &ValueNow) -> bool {
    match held {
        ValueNow::ListOfBooleans(list) => list.is_empty(),
        ValueNow::ListOfNumbers(list) => list.is_empty(),
        ValueNow::ListOfStrings(list) => list.is_empty(),
        ValueNow::Boolean(_) | ValueNow::Number(_) | ValueNow::String(_) => false,
    }
}

/// A list as it is written in a check.
fn list<T>(items: &[T], show: impl Fn(&T) -> String) -> String {
    let items: Vec<String> = items.iter().map(show).collect();
    format!("[{}]", items.join(", "))
}

fn quoted(text: &String) -> String {
    format!("\"{text}\"")
}

/// A wanted value, as it is written in a check.
fn show_wanted(wanted: &Wanted) -> String {
    match wanted {
        Wanted::Boolean(value) => value.to_string(),
        Wanted::Number(value) => value.to_string(),
        Wanted::String(value) => quoted(value),
        Wanted::Booleans(values) => list(values, bool::to_string),
        Wanted::Numbers(values) => list(values, f64::to_string),
        Wanted::Strings(values) => list(values, quoted),
    }
}

/// What a variable held, written the same way.
fn show_held(held: &ValueNow) -> String {
    match held {
        ValueNow::Boolean(value) => value.to_string(),
        ValueNow::Number(value) => value.to_string(),
        ValueNow::String(value) => quoted(value),
        ValueNow::ListOfBooleans(values) => list(values, bool::to_string),
        ValueNow::ListOfNumbers(values) => list(values, f64::to_string),
        ValueNow::ListOfStrings(values) => list(values, quoted),
    }
}

/// The first printed line that isn't the one wanted, if any.
fn wrong_line(wanted: &[String], watched: &Watched) -> Option<String> {
    if watched.missed > 0 {
        return Some(words::lines_missed(watched.missed));
    }
    let mut printed = watched.printed.iter();
    for (place, wanted) in wanted.iter().enumerate() {
        let line = place.saturating_add(1);
        match printed.next() {
            Some(printed) if printed == wanted => {}
            Some(printed) => return Some(words::wrong_line(line, wanted, printed)),
            None => return Some(words::missing_line(line, wanted)),
        }
    }
    let line = wanted.len().saturating_add(1);
    printed.next().map(|extra| words::extra_line(line, extra))
}

/// What the run showed that the check doesn't want, or didn't show that it does, a sentence for
/// each. Whether the run ended in time isn't looked at here.
#[must_use]
pub fn unmet(expect: &Expect, watched: &Watched) -> Vec<String> {
    let mut wrong = Vec::new();
    if let Some(wanted) = &expect.printed {
        wrong.extend(wrong_line(wanted, watched));
    }
    for (name, wanted) in &expect.variables {
        match watched.variables.get(name) {
            Some(held) if holds(wanted, held) => {}
            Some(held) => wrong.push(words::wrong_variable(
                name,
                &show_wanted(wanted),
                &show_held(held),
            )),
            None => wrong.push(words::no_variable(name)),
        }
    }
    if let Some(wanted) = &expect.problem
        && !watched.problems.contains(wanted)
    {
        wrong.push(words::never_said(wanted));
    }
    let surprises = watched.problems.iter();
    let surprises = surprises.filter(|problem| expect.problem.as_ref() != Some(problem));
    wrong.extend(surprises.map(|problem| words::unwanted_problem(problem)));
    wrong
}

/// Everything wrong with a run that was followed until `end`, a sentence for each. None means
/// the run did what the check wants, as far as a program can tell.
#[must_use]
pub fn judge(expect: &Expect, watched: &Watched, end: End, seconds: f64) -> Vec<String> {
    let mut wrong = Vec::new();
    match end {
        End::Lost => wrong.push(words::LOST_THE_PI.to_owned()),
        End::TimeLimit if expect.ends => wrong.push(words::still_running(seconds)),
        End::TimeLimit => wrong.push(words::ran_out(seconds)),
        End::Over if watched.phase == Some(Phase::Stopped) => {
            wrong.push(words::STOPPED_BY_SOMETHING_ELSE.to_owned());
        }
        End::Over | End::SawEverything => {}
    }
    wrong.extend(unmet(expect, watched));
    wrong
}

#[cfg(test)]
mod tests {
    use zonk_wire::{InsideNow, LiveProblem, RunId, VariableNow};

    use super::*;

    fn live() -> Live {
        Live::new(RunId::new(1))
    }

    fn variable(name: &str, value: ValueNow) -> VariableNow {
        VariableNow {
            name: name.into(),
            value,
            touched: None,
        }
    }

    fn inside(variables: Vec<VariableNow>) -> Option<InsideNow> {
        Some(InsideNow {
            paused: false,
            next_block: None,
            variables,
            stacks: Vec::new(),
            timer: 0.0,
            slow: None,
            can_step_out: false,
            asking: None,
        })
    }

    fn lines(lines: &[&str]) -> Vec<String> {
        lines.iter().map(|line| (*line).to_owned()).collect()
    }

    /// A run that printed these lines and was seen once.
    fn printed(printed: &[&str]) -> Watched {
        let mut live = live();
        for line in printed {
            live.add_printed((*line).to_owned());
        }
        let mut watched = Watched::default();
        watched.see(&live);
        watched
    }

    fn wants(printed: &[&str]) -> Expect {
        Expect {
            printed: Some(lines(printed)),
            ..Expect::default()
        }
    }

    #[test]
    fn printed_lines_are_gathered_once_each_over_many_looks() {
        let mut watched = Watched::default();
        assert!(!watched.is_over());
        assert!(watched.is_active());
        let mut live = live();
        watched.see(&live);
        assert_eq!(watched.phase, Some(Phase::Running));
        live.add_printed("a".into());
        watched.see(&live);
        watched.see(&live);
        live.add_printed("b".into());
        live.add_printed("c".into());
        watched.see(&live);
        assert_eq!(watched.printed, lines(&["a", "b", "c"]));
        assert_eq!(watched.missed, 0);
        assert!(!watched.is_over());
        live.phase = Phase::KeepingOn;
        watched.see(&live);
        assert!(watched.is_over());
        assert!(watched.is_active());
        live.phase = Phase::Finished;
        live.ended = Some("Finished.".into());
        watched.see(&live);
        assert!(watched.is_over());
        assert!(!watched.is_active());
        assert_eq!(watched.ended.as_deref(), Some("Finished."));
        assert_eq!(watched.printed, lines(&["a", "b", "c"]));
    }

    #[test]
    fn lines_that_went_by_between_two_looks_are_counted_as_missed() {
        let mut watched = Watched::default();
        let mut live = live();
        for line in 0..130 {
            live.add_printed(line.to_string());
        }
        watched.see(&live);
        assert_eq!(watched.missed, 30);
        assert_eq!(watched.printed.len(), 100);
        assert_eq!(watched.printed.first().map(String::as_str), Some("30"));
        assert_eq!(
            unmet(&wants(&["0"]), &watched),
            ["Zonk printed 30 lines faster than I could read, so I can't compare them."]
        );
        // Without lines to compare, missing some is nothing wrong.
        assert_eq!(unmet(&Expect::default(), &watched), [] as [&str; 0]);
    }

    #[test]
    fn variables_keep_what_they_held_when_last_seen_and_problems_are_kept_once() {
        let mut watched = Watched::default();
        let mut live = live();
        live.inside = inside(vec![
            variable("count", ValueNow::Number(1.0)),
            variable("word", ValueNow::String("hi".into())),
        ]);
        let problem = LiveProblem {
            block: None,
            message: "I can't divide by zero.".into(),
        };
        live.add_problem(problem);
        watched.see(&live);
        live.inside = inside(vec![variable("count", ValueNow::Number(3.0))]);
        watched.see(&live);
        live.inside = None;
        live.phase = Phase::Finished;
        watched.see(&live);
        assert_eq!(watched.variables.get("count"), Some(&ValueNow::Number(3.0)));
        assert_eq!(
            watched.variables.get("word"),
            Some(&ValueNow::String("hi".into()))
        );
        assert_eq!(watched.problems, ["I can't divide by zero."]);
    }

    #[test]
    fn the_first_line_that_differs_is_named() {
        let watched = printed(&["on", "off"]);
        assert_eq!(unmet(&wants(&["on", "off"]), &watched), [] as [&str; 0]);
        assert_eq!(
            unmet(&wants(&["on", "on", "x"]), &watched),
            ["Line 2 should be \"on\", but Zonk printed \"off\"."]
        );
        assert_eq!(
            unmet(&wants(&["on", "off", "on"]), &watched),
            ["Line 3 should be \"on\", but Zonk printed nothing more."]
        );
        assert_eq!(
            unmet(&wants(&["on"]), &watched),
            ["Zonk should have stopped printing before line 2: \"off\"."]
        );
        assert_eq!(
            unmet(&wants(&[]), &watched),
            ["Zonk should have stopped printing before line 1: \"on\"."]
        );
        assert_eq!(unmet(&wants(&[]), &printed(&[])), [] as [&str; 0]);
    }

    #[test]
    fn each_kind_of_variable_is_compared_with_its_own_kind() {
        let pairs = [
            (Wanted::Boolean(true), ValueNow::Boolean(true), "true"),
            (Wanted::Number(0.3), ValueNow::Number(0.1 + 0.2), "0.3"),
            (
                Wanted::String("hi".into()),
                ValueNow::String("hi".into()),
                "\"hi\"",
            ),
            (
                Wanted::Booleans(vec![true, false]),
                ValueNow::ListOfBooleans(vec![true, false]),
                "[true, false]",
            ),
            (
                Wanted::Numbers(vec![1.0, 2.5]),
                ValueNow::ListOfNumbers(vec![1.0, 2.5]),
                "[1, 2.5]",
            ),
            (
                Wanted::Strings(vec!["a".into(), "b".into()]),
                ValueNow::ListOfStrings(vec!["a".into(), "b".into()]),
                "[\"a\", \"b\"]",
            ),
        ];
        for (wanted, held, shown) in &pairs {
            assert!(holds(wanted, held), "{wanted:?}");
            assert_eq!(show_wanted(wanted), *shown);
            if !matches!(held, ValueNow::Number(_)) {
                assert_eq!(show_held(held), *shown);
            }
        }
        // Nothing holds a value of another kind, or another value of its own.
        for (place, (wanted, _, _)) in pairs.iter().enumerate() {
            for (other, (_, held, _)) in pairs.iter().enumerate() {
                assert_eq!(holds(wanted, held), place == other, "{wanted:?} {held:?}");
            }
        }
        assert!(!holds(&Wanted::Number(3.0), &ValueNow::Number(3.1)));
        assert!(!holds(
            &Wanted::Numbers(vec![1.0]),
            &ValueNow::ListOfNumbers(vec![1.0, 2.0])
        ));
        assert!(!holds(
            &Wanted::Numbers(vec![1.0, 3.0]),
            &ValueNow::ListOfNumbers(vec![1.0, 2.0])
        ));
        // An empty list in a check doesn't say what it is a list of.
        for wanted in [
            Wanted::Booleans(vec![]),
            Wanted::Numbers(vec![]),
            Wanted::Strings(vec![]),
        ] {
            for held in [
                ValueNow::ListOfBooleans(vec![]),
                ValueNow::ListOfNumbers(vec![]),
                ValueNow::ListOfStrings(vec![]),
            ] {
                assert!(holds(&wanted, &held));
            }
            assert!(!holds(&wanted, &ValueNow::ListOfNumbers(vec![1.0])));
            assert!(!holds(&wanted, &ValueNow::Number(1.0)));
        }
        assert!(!holds(
            &Wanted::Number(1.0),
            &ValueNow::ListOfStrings(vec![])
        ));
    }

    #[test]
    fn a_wrong_or_unseen_variable_and_a_problem_are_each_said() {
        let mut watched = Watched::default();
        watched
            .variables
            .insert("count".into(), ValueNow::Number(2.0));
        watched.problems.push("I can't hear the sensor.".into());
        let mut expect = Expect {
            problem: Some("I can't divide by zero.".into()),
            ..Expect::default()
        };
        expect.variables.insert("count".into(), Wanted::Number(3.0));
        expect
            .variables
            .insert("word".into(), Wanted::String("hi".into()));
        assert_eq!(
            unmet(&expect, &watched),
            [
                "The variable count should be 3, but it was 2.",
                "I never saw a variable called word while the project ran.",
                "Zonk should have said \"I can't divide by zero.\", but it didn't.",
                "The check doesn't want this problem: I can't hear the sensor.",
            ]
        );
        watched.problems = vec!["I can't divide by zero.".into()];
        watched
            .variables
            .insert("count".into(), ValueNow::Number(3.0));
        watched
            .variables
            .insert("word".into(), ValueNow::String("hi".into()));
        assert_eq!(unmet(&expect, &watched), [] as [&str; 0]);
    }

    #[test]
    fn how_following_ended_is_judged_with_what_was_seen() {
        let mut watched = printed(&["on"]);
        let must_end = wants(&["on"]);
        let neednt_end = Expect {
            ends: false,
            ..wants(&["on", "off"])
        };
        let none: [&str; 0] = [];
        assert_eq!(judge(&must_end, &watched, End::Over, 2.0), none);
        assert_eq!(judge(&must_end, &watched, End::SawEverything, 2.0), none);
        assert_eq!(
            judge(&must_end, &watched, End::TimeLimit, 2.0),
            ["It was still running after 2 seconds, so I stopped it."]
        );
        assert_eq!(
            judge(&neednt_end, &watched, End::TimeLimit, 2.0),
            [
                "After 2 seconds it still hadn't shown everything I wanted.",
                "Line 2 should be \"off\", but Zonk printed nothing more.",
            ]
        );
        assert_eq!(
            judge(&must_end, &watched, End::Lost, 2.0),
            ["I lost the Pi while the project ran. Is it still on?"]
        );
        watched.phase = Some(Phase::Stopped);
        assert_eq!(
            judge(&must_end, &watched, End::Over, 2.0),
            ["Something else stopped it before it came to its end."]
        );
    }
}
