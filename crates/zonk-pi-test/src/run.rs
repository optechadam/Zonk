//! Runs each check on a Pi: makes its project, runs it, follows it, asks the person, and always
//! takes the project off the Pi again.

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use zonk_errors::ZonkError;
use zonk_wire::RunId;

use crate::{
    PiTestError,
    check::Check,
    person::Person,
    pi::{LiveView, Pi},
    report::{Checked, Report},
    watch::{End, Watched, judge, unmet},
    words,
};

/// How long one look at the live connection waits for news, and so how soon Ctrl+C is noticed.
const LOOK: Duration = Duration::from_millis(100);
/// How long a stopped run gets to let go of its sockets before its project is removed anyway.
const STOP_WITHIN: Duration = Duration::from_secs(5);

/// The name of the project made for a check.
fn project_name(check: &Check) -> String {
    format!("Pi test: {}", check.name)
}

/// A project this program made on the Pi, and its run. Only what is named here is ever stopped
/// or removed. If it is dropped before it was cleaned up, it cleans up then.
struct Ours<'a> {
    pi: &'a Pi,
    project: String,
    run: Option<RunId>,
    /// Whether the run may still have its sockets.
    active: bool,
    removed: bool,
}

impl Ours<'_> {
    /// Stops the run and removes the project for good.
    fn clean_up(&mut self) -> Result<(), ZonkError> {
        if self.removed {
            return Ok(());
        }
        if let Some(run) = self.run.filter(|_| self.active) {
            // Removing the project stops it too, so a stop that didn't work isn't the end.
            if self.pi.stop(run).is_ok()
                && self.pi.wait_until_ended(&self.project, run, STOP_WITHIN)
            {
                self.active = false;
            }
        }
        self.pi.remove(&self.project)?;
        self.removed = true;
        Ok(())
    }
}

impl Drop for Ours<'_> {
    fn drop(&mut self) {
        // Nothing more can be done about a failure here, and nobody is left to tell.
        drop(self.clean_up());
    }
}

/// Follows a run until it is over, it has shown everything a check that needn't end wants, or
/// the check's time limit passes. `None` if `stop` was set first.
fn follow(
    live: &mut LiveView,
    run: RunId,
    check: &Check,
    stop: &AtomicBool,
) -> (Watched, Option<End>) {
    let began = Instant::now();
    let mut watched = Watched::default();
    loop {
        if stop.load(Ordering::Relaxed) {
            return (watched, None);
        }
        match live.next(LOOK) {
            Ok(Some(seen)) => {
                let live = seen.project.and_then(|project| project.live);
                if let Some(live) = live.filter(|live| live.run == run) {
                    watched.see(&live);
                }
            }
            Ok(None) => {}
            Err(_) => return (watched, Some(End::Lost)),
        }
        if watched.is_over() {
            return (watched, Some(End::Over));
        }
        let seen_at_all = watched.phase.is_some();
        if !check.expect.ends && seen_at_all && unmet(&check.expect, &watched).is_empty() {
            return (watched, Some(End::SawEverything));
        }
        if began.elapsed() >= check.limit {
            return (watched, Some(End::TimeLimit));
        }
    }
}

/// Runs a project that was made, follows it and asks the person. Whatever happens here, the
/// caller cleans up afterwards.
fn try_check(
    check: &Check,
    ours: &mut Ours<'_>,
    person: &mut dyn Person,
    stop: &AtomicBool,
    checked: &mut Checked,
) -> Result<(), ZonkError> {
    let watching = ours.pi.watch(&ours.project);
    let started = watching.and_then(|live| Ok((live, ours.pi.run(&ours.project)?)));
    let (mut live, started) = match started {
        Ok(started) => started,
        Err(error) => {
            checked.wrong.push(error.message());
            return Ok(());
        }
    };
    ours.run = Some(started.run);
    ours.active = true;
    person.started()?;
    let (watched, end) = follow(&mut live, started.run, check, stop);
    drop(live);
    ours.active = watched.is_active();
    checked.printed.clone_from(&watched.printed);
    checked.problems.clone_from(&watched.problems);
    checked.ended.clone_from(&watched.ended);
    let Some(end) = end else {
        checked.left_out = Some(words::CUT_SHORT.to_owned());
        return Ok(());
    };
    checked.wrong = judge(&check.expect, &watched, end, check.limit.as_secs_f64());
    // A light the project left on stays on while the person is asked about it.
    if let Some(asks) = &check.person
        && end != End::Lost
    {
        let answer = person.ask(&asks.question)?;
        checked.asked = Some((asks.question.clone(), answer));
    }
    Ok(())
}

/// Does one check, from making its project to removing it.
fn run_check(
    pi: &Pi,
    check: &Check,
    person: &mut dyn Person,
    stop: &AtomicBool,
) -> Result<Checked, ZonkError> {
    let mut checked = Checked::new(&check.name);
    if !person.ready(check)? {
        checked.left_out = Some(words::SKIPPED_BEFORE_START.to_owned());
        return Ok(checked);
    }
    let name = project_name(check);
    let project = match pi.make(&name, &check.workspace) {
        Ok(project) => project,
        Err(error) => {
            checked.wrong.push(error.message());
            return Ok(checked);
        }
    };
    let mut ours = Ours {
        pi,
        project,
        run: None,
        active: false,
        removed: false,
    };
    let tried = try_check(check, &mut ours, person, stop, &mut checked);
    if ours.clean_up().is_err() {
        checked.wrong.push(words::left_behind(&name));
    }
    tried?;
    Ok(checked)
}

/// Runs every check on the Pi at `address`, and gives the report.
///
/// `class_code` is asked for the class code only if the Pi wants one. With `questions` false,
/// a check that needs a person is left out. Once `stop` is set, the check that is running is
/// stopped and removed, and the ones after it don't run.
///
/// # Errors
///
/// If the Pi can't be reached, is locked or doesn't take the class code, and if the person
/// can't be told or asked. A check that doesn't pass is in the report, not an error.
pub fn run_checks(
    address: &str,
    checks: &[Check],
    questions: bool,
    class_code: impl FnOnce() -> Result<String, ZonkError>,
    person: &mut dyn Person,
    stop: &AtomicBool,
) -> Result<Report, ZonkError> {
    let (mut pi, hello) = Pi::reach(address)?;
    if !hello.logged_in {
        if hello.locked {
            return Err(PiTestError::PiLocked.into());
        }
        pi.log_in(&class_code()?)?;
    }
    let status = pi.status()?;
    let mut report = Report {
        pi: status.name,
        version: status.version,
        checks: Vec::new(),
        cut_short: false,
    };
    for check in checks {
        if stop.load(Ordering::Relaxed) {
            report.cut_short = true;
            break;
        }
        if check.person.is_some() && !questions {
            let mut checked = Checked::new(&check.name);
            checked.left_out = Some(words::NEEDS_A_PERSON.to_owned());
            report.checks.push(checked);
            continue;
        }
        report.checks.push(run_check(&pi, check, person, stop)?);
    }
    // Ctrl+C during the last check cuts it short too.
    report.cut_short |= stop.load(Ordering::Relaxed);
    Ok(report)
}
