//! The thread of one running project.

use std::{
    collections::BTreeSet,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::mpsc::{Receiver, RecvTimeoutError},
    time::{Duration, Instant, SystemTime},
};

use zonk_engine::{Device, DeviceId, Devices, Next, Report, Run};
use zonk_errors::{ZonkError, words};
use zonk_wire::{Live, LiveProblem, Phase, ReadingNow};

use crate::{
    error::{Broke, RunError, panic_words},
    event::{Ask, Caller, Event, EventKind, StoppedBy},
    live::{inside_now, shown},
    run_of::RunOf,
};

/// How often pages can see something new.
const SHOW_EVERY: Duration = Duration::from_millis(100);
/// How often a paused project looks at its sensors.
const LOOK_EVERY: Duration = Duration::from_millis(10);

/// A project's own time, which stands still while it is paused.
struct Clock {
    /// What had passed when it last started or stopped.
    passed: Duration,
    since: Option<Instant>,
}

impl Clock {
    fn start() -> Self {
        Self {
            passed: Duration::ZERO,
            since: Some(Instant::now()),
        }
    }

    fn now(&self) -> Duration {
        let more = self.since.map_or(Duration::ZERO, |since| since.elapsed());
        self.passed.saturating_add(more)
    }

    fn pause(&mut self) {
        self.passed = self.now();
        self.since = None;
    }

    fn go_on(&mut self) {
        self.since.get_or_insert_with(Instant::now);
    }
}

/// One project, ready to run.
pub(crate) struct Job<D> {
    /// What it is a run of.
    pub(crate) of: RunOf,
    pub(crate) run: Run,
    pub(crate) parts: Vec<Device>,
    /// The name of each part's module.
    pub(crate) names: Vec<String>,
    pub(crate) devices: D,
    pub(crate) asked: Receiver<Ask>,
}

/// Where a running project tells what happens.
pub(crate) trait Audience {
    /// Changes what pages see. The change says whether it changed anything, so nobody has to
    /// compare what there was with what there is.
    fn show(&self, change: &mut dyn FnMut(&mut Live) -> bool);
    /// Adds to the log.
    fn tell(&self, event: Event);
    /// Says that an output may still be on, once the run has told how it ended. It doesn't go
    /// through the log, which may be behind or waiting for the card.
    fn not_safe(&self);
}

impl<D: Devices> Job<D> {
    /// Runs the project to its end, then makes its outputs safe. Returns how it ended.
    pub(crate) fn work(&mut self, audience: &dyn Audience) -> Phase {
        let began = Instant::now();
        let ended = catch_unwind(AssertUnwindSafe(|| self.drive(began, audience)));
        let safe = catch_unwind(AssertUnwindSafe(|| self.run.stop(&mut self.devices)));
        let mut stopped_by = None;
        let (phase, kind, words) = match ended {
            Ok(None) => (Phase::Finished, EventKind::Finished, words::FINISHED),
            Ok(Some((by, caller))) => {
                stopped_by = Some(caller);
                (Phase::Stopped, EventKind::Stopped, by.words())
            }
            Err(panic) => {
                let why = Broke::Panicked(panic_words(&*panic));
                self.problem(
                    began,
                    audience,
                    EventKind::Problem,
                    &RunError::RunBroke { why }.into(),
                    None,
                );
                (Phase::Stopped, EventKind::Stopped, words::STOPPED)
            }
        };
        let safe = safe.unwrap_or_else(|panic| {
            let why = Broke::Panicked(panic_words(&*panic));
            Err(RunError::RunBroke { why }.into())
        });
        // The line that says how it ended comes last, so whoever watches knows it is over.
        let stuck = safe.is_err();
        if let Err(error) = safe {
            self.problem(began, audience, EventKind::NotSafe, &error, None);
        }
        let mut ended = self.event(began, kind, words.into());
        ended.detail = stopped_by.map(|caller| format!("stopped by {caller}"));
        audience.tell(ended);
        audience.show(&mut |live| {
            live.phase = phase;
            live.ended = Some(words.to_owned());
            live.inside = None;
            live.blocks.clear();
            live.readings.clear();
            true
        });
        if stuck {
            audience.not_safe();
        }
        phase
    }

    /// Runs until the project finishes, which is `None`, or someone stops it.
    fn drive(&mut self, began: Instant, audience: &dyn Audience) -> Option<(StoppedBy, Caller)> {
        let mut shown = Duration::ZERO;
        let mut before = BTreeSet::new();
        let mut clock = Clock::start();
        let mut was = None;
        let mut keeping_on = false;
        loop {
            let next = self.run.advance(clock.now(), &mut self.devices);
            // For troubleshooting: when the run pauses, goes on, waits or ends. Waits for another
            // time count as the same.
            let kind = std::mem::discriminant(&next);
            if was != Some(kind) {
                was = Some(kind);
                tracing::debug!(project = %self.of, at = ?began.elapsed(), ?next, "a run goes on");
            }
            for report in self.run.reports() {
                self.pass_on(began, audience, report);
            }
            let (due, phase) = match next {
                Next::At(at) => {
                    clock.go_on();
                    let wait = at.saturating_sub(clock.now());
                    (Some(began.elapsed().saturating_add(wait)), Phase::Running)
                }
                Next::Paused => {
                    clock.pause();
                    let look = began.elapsed().saturating_add(LOOK_EVERY);
                    (Some(look), Phase::Running)
                }
                // Time goes on while it waits for an answer, and the answer wakes it.
                Next::Asking => {
                    clock.go_on();
                    (None, Phase::Running)
                }
                Next::KeepingOn => (None, Phase::KeepingOn),
                Next::Finished => return None,
            };
            // Said once each time it starts keeping things on, after the lines that came before.
            let now_keeping_on = phase == Phase::KeepingOn;
            if now_keeping_on && !keeping_on {
                let text = words::STILL_ON_IN_THE_TERMINAL.into();
                audience.tell(self.event(began, EventKind::KeepingOn, text));
            }
            keeping_on = now_keeping_on;
            // Waits until the project needs to run again, and shows what it does meanwhile.
            loop {
                let now = began.elapsed();
                if now >= shown {
                    shown = now.saturating_add(SHOW_EVERY);
                    before = self.show(audience, phase, before);
                }
                let wake = due.map_or(shown, |due| due.min(shown));
                match self.asked.recv_timeout(wake.saturating_sub(now)) {
                    Ok(Ask::Stop(by, caller)) => return Some((by, caller)),
                    Ok(ask) => {
                        tracing::debug!(project = %self.of, at = ?began.elapsed(), ?ask, "a run was asked");
                        match ask {
                            Ask::Pause => self.run.pause(),
                            Ask::Step => self.run.step(),
                            Ask::StepOver => self.run.step_over(),
                            Ask::StepOut => self.run.step_out(),
                            Ask::KeepGoing => self.run.keep_going(),
                            Ask::Breakpoints(blocks) => self.run.set_breakpoints(blocks),
                            Ask::Slow(gap) => self.run.set_slow(gap),
                            Ask::Answer(text) => self.run.answer(&text),
                            Ask::Stop(..) => {}
                        }
                        // Pages see what changed at once.
                        shown = Duration::ZERO;
                        break;
                    }
                    Err(RecvTimeoutError::Disconnected) => {
                        return Some((StoppedBy::Shutdown, Caller::Pi));
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                }
                if due.is_some_and(|due| began.elapsed() >= due) {
                    break;
                }
            }
        }
    }

    /// Shows busy blocks and readings. A block stays on show twice, so a page that looks at
    /// another moment doesn't miss it.
    fn show(
        &mut self,
        audience: &dyn Audience,
        phase: Phase,
        before: BTreeSet<String>,
    ) -> BTreeSet<String> {
        let busy = self.run.busy_blocks();
        let mut blocks = before;
        blocks.extend(busy.iter().cloned());
        let readings = self.readings();
        let inside = Some(inside_now(self.run.inside()));
        audience.show(&mut |live| {
            let same = live.phase == phase
                && live.inside == inside
                && live.blocks == blocks
                && live.readings == readings;
            if same {
                return false;
            }
            live.phase = phase;
            live.inside.clone_from(&inside);
            live.blocks = std::mem::take(&mut blocks);
            live.readings.clone_from(&readings);
            true
        });
        busy
    }

    fn readings(&mut self) -> Vec<ReadingNow> {
        let parts = self.parts.iter().zip(&self.names).enumerate();
        let parts = parts.map(|(place, part)| (DeviceId::new(place), part));
        let sensors = parts.filter(|(device, _)| self.devices.is_sensor(*device));
        let sensors: Vec<_> = sensors
            .map(|(device, (part, name))| (device, part.socket.clone(), name.clone()))
            .collect();
        sensors
            .into_iter()
            .map(|(device, socket, module)| ReadingNow {
                socket,
                module,
                shown: self
                    .devices
                    .read(device)
                    .map(|reading| shown(&reading, self.devices.fields(device)))
                    .unwrap_or_default(),
            })
            .collect()
    }

    fn pass_on(&self, began: Instant, audience: &dyn Audience, report: Report) {
        match report {
            Report::Problem(problem) => {
                let kind = EventKind::Problem;
                self.problem(began, audience, kind, &problem.error, problem.block);
            }
            Report::Wrote(line) => {
                audience.show(&mut |live| {
                    live.add_line(line.clone());
                    true
                });
                audience.tell(self.event(began, EventKind::Wrote, line));
            }
            Report::LinesSkipped => {
                audience.tell(self.event(
                    began,
                    EventKind::LinesSkipped,
                    words::LINES_LEFT_OUT.into(),
                ));
            }
            // What was typed is shown already, in the console of the page or terminal it came from.
            Report::Answered(line) => audience.show(&mut |live| {
                live.add_printed(line.clone());
                true
            }),
            // The console never goes in the log, but a terminal shows it too.
            Report::Printed(line) => {
                audience.show(&mut |live| {
                    live.add_printed(line.clone());
                    true
                });
                audience.tell(self.event(began, EventKind::Printed, line));
            }
            Report::PrintsSkipped => {
                audience.show(&mut |live| {
                    live.add_printed(words::LINES_LEFT_OUT.into());
                    true
                });
                audience.tell(self.event(began, EventKind::Printed, words::LINES_LEFT_OUT.into()));
            }
            Report::SensorBack(device) => {
                let text = words::answers_again(&self.part(device));
                audience.tell(self.event(began, EventKind::SensorBack, text));
            }
        }
    }

    fn problem(
        &self,
        began: Instant,
        audience: &dyn Audience,
        kind: EventKind,
        error: &ZonkError,
        block: Option<String>,
    ) {
        let message = error.message();
        audience.show(&mut |live| {
            live.add_problem(LiveProblem {
                block: block.clone(),
                message: message.clone(),
            });
            true
        });
        let mut event = self.event(began, kind, message);
        event.detail = Some(error.to_string());
        event.block = block;
        audience.tell(event);
    }

    fn event(&self, began: Instant, kind: EventKind, text: String) -> Event {
        Event {
            of: self.of.clone(),
            seconds: (began.elapsed().as_secs_f64() * 100.0).round() / 100.0,
            when: SystemTime::now(),
            kind,
            text,
            detail: None,
            block: None,
        }
    }

    fn part(&self, device: DeviceId) -> String {
        let place = device.index();
        let part = self.parts.get(place).zip(self.names.get(place));
        part.map_or_else(
            || "sensor".into(),
            |(part, name)| format!("{name} on {}", part.socket),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Mutex, mpsc::channel};

    use zonk_engine::{Act, Catalog, Program, Reading};

    use super::*;
    use zonk_wire::{DoingNow, QuestionNow, RunId};

    /// Breaks in a way that only a bug could.
    struct Buggy;

    impl Devices for Buggy {
        fn act(&mut self, _: DeviceId, _: Act) -> Result<(), ZonkError> {
            Ok(())
        }

        fn read(&mut self, _: DeviceId) -> Result<Reading, ZonkError> {
            Ok(Reading::NotReady)
        }

        fn is_sensor(&self, _: DeviceId) -> bool {
            panic!("a bug")
        }

        fn all_safe(&mut self) -> Result<(), ZonkError> {
            Ok(())
        }
    }

    /// What a job showed, the kind of each line it told the log, and each line's detail.
    struct Listener(Mutex<(Live, Vec<EventKind>, Vec<Option<String>>)>);

    impl Audience for Listener {
        fn show(&self, change: &mut dyn FnMut(&mut Live) -> bool) {
            let _changed: bool = change(&mut self.0.lock().unwrap().0);
        }

        fn tell(&self, event: Event) {
            let mut heard = self.0.lock().unwrap();
            heard.1.push(event.kind);
            heard.2.push(event.detail);
        }

        fn not_safe(&self) {
            panic!("no test here leaves an output on");
        }
    }

    fn job(buggy: bool) -> Job<Buggy> {
        let text = r#"{"blocks":{"blocks":[{"type":"zonk_when_started","id":"top","next":{"block":
            {"type":"zonk_forever","id":"loop"}}}]}}"#;
        let parts = if buggy { 1 } else { 0 };
        Job {
            of: RunOf::Terminal,
            run: Run::new(Program::read(text, &Catalog::new()).unwrap(), 1),
            parts: vec![
                Device {
                    module: "m".into(),
                    signal: "s".into(),
                    socket: "D5".into(),
                };
                parts
            ],
            names: vec!["thing".into(); parts],
            devices: Buggy,
            asked: channel().1,
        }
    }

    #[test]
    fn time_stands_still_while_paused() {
        let mut clock = Clock::start();
        clock.pause();
        let paused = clock.now();
        std::thread::sleep(Duration::from_millis(5));
        assert_eq!(clock.now(), paused);
        clock.pause();
        assert_eq!(clock.now(), paused);
        clock.go_on();
        std::thread::sleep(Duration::from_millis(5));
        clock.go_on();
        assert!(clock.now() >= paused + Duration::from_millis(5));
    }

    #[test]
    fn a_bug_ends_only_that_project_and_is_reported() {
        let listener = Listener(Mutex::new((
            Live::new(RunId::new(1)),
            Vec::new(),
            Vec::new(),
        )));
        assert_eq!(job(true).work(&listener), Phase::Stopped);
        let heard = listener.0.into_inner().unwrap();
        assert_eq!(heard.1, [EventKind::Problem, EventKind::Stopped]);
        let broke = RunError::RunBroke {
            why: Broke::Panicked("a bug".into()),
        };
        assert_eq!(
            heard.0.problems[0].message,
            ZonkError::from(broke).message()
        );
        // The log says why.
        assert_eq!(
            heard.2[0].as_deref(),
            Some("run_broke why=[the project's thread panicked: a bug]")
        );
    }

    #[test]
    fn printing_goes_to_the_console_and_is_told_as_printed() {
        let text = r#"{"blocks":{"blocks":[{"type":"zonk_when_started","id":"top","next":{"block":
            {"type":"zonk_print","id":"p","inputs":{"TEXT":{"shadow":
                {"type":"zonk_text","id":"t","fields":{"TEXT":"hello"}}}},
            "next":{"block":{"type":"zonk_repeat","id":"r","inputs":{
                "TIMES":{"shadow":{"type":"zonk_number","id":"n","fields":{"NUM":60}}},
                "DO":{"block":{"type":"zonk_print","id":"q","inputs":{"TEXT":{"shadow":
                    {"type":"zonk_text","id":"u","fields":{"TEXT":"more"}}}}}}}}}}}}]}}"#;
        let mut job = job(false);
        job.run = Run::new(Program::read(text, &Catalog::new()).unwrap(), 1);
        let listener = Listener(Mutex::new((
            Live::new(RunId::new(1)),
            Vec::new(),
            Vec::new(),
        )));
        let (keep, stop) = channel();
        job.asked = stop;
        assert_eq!(job.work(&listener), Phase::Finished);
        drop(keep);
        let (live, events, _) = listener.0.into_inner().unwrap();
        assert_eq!(live.console[0], "hello");
        assert_eq!(live.printed, 51, "50 in the first second, then a note");
        assert_eq!(
            live.console.back().map(String::as_str),
            Some("I left out some lines, because there were too many.")
        );
        // Each printed line is told too, for a terminal. The recorder keeps them out of the log.
        let mut wanted = vec![EventKind::Printed; 51];
        wanted.push(EventKind::Finished);
        assert_eq!(events, wanted);
    }

    #[test]
    fn pages_see_the_question_and_an_answer_goes_in() {
        let text = r#"{"blocks":{"blocks":[{"type":"zonk_when_started","id":"top","next":{"block":
            {"type":"zonk_print","id":"p","inputs":{"TEXT":{"block":
                {"type":"zonk_ask_number","id":"ask","inputs":{"QUESTION":{"shadow":
                    {"type":"zonk_text","id":"t","fields":{"TEXT":"How many?"}}}}}}}}}}]}}"#;
        let mut job = job(false);
        job.run = Run::new(Program::read(text, &Catalog::new()).unwrap(), 1);
        let listener = Listener(Mutex::new((
            Live::new(RunId::new(1)),
            Vec::new(),
            Vec::new(),
        )));
        let (answer, asked) = channel();
        job.asked = asked;
        let phase = std::thread::scope(|scope| {
            let working = scope.spawn(|| job.work(&listener));
            let asking = loop {
                let inside = listener.0.lock().unwrap().0.inside.clone();
                if let Some(inside) = inside.filter(|inside| inside.asking.is_some()) {
                    break inside;
                }
                std::thread::sleep(Duration::from_millis(5));
            };
            assert_eq!(
                asking.asking,
                Some(QuestionNow {
                    text: "How many?".into(),
                    number: true
                })
            );
            assert_eq!(asking.stacks[0].doing, DoingNow::Asking);
            assert_eq!(listener.0.lock().unwrap().0.phase, Phase::Running);
            answer.send(Ask::Answer("3".into())).unwrap();
            working.join().unwrap()
        });
        assert_eq!(phase, Phase::Finished);
        let (live, _, _) = listener.0.into_inner().unwrap();
        assert_eq!(live.console, ["How many?", "3", "3"]);
    }

    #[test]
    fn with_nobody_left_to_stop_it_a_project_stops() {
        let listener = Listener(Mutex::new((
            Live::new(RunId::new(1)),
            Vec::new(),
            Vec::new(),
        )));
        assert_eq!(job(false).work(&listener), Phase::Stopped);
        assert_eq!(listener.0.into_inner().unwrap().1, [EventKind::Stopped]);
    }
}
