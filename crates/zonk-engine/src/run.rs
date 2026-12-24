//! Runs a project: gives its scripts turns, starts them on events, and stops them safely.

use std::{collections::BTreeSet, sync::Arc, time::Duration};

use zonk_board::{FURTHEST_CM, HIGHEST_LEVEL};
use zonk_errors::ZonkError;

use crate::{
    program::{DeviceId, Event, Problem, Program, Stop},
    script::{Ready, ScriptRun, TurnEnd},
    value::Value,
    view::{Doing, Inside, Question, Stack},
    world::{Devices, Reading, Report, World, wrong_reading},
};

/// What starting a script costs, so scripts that start each other can't use up all the time.
const START_COST: u32 = 10;
/// Scripts whose waits are over go first, but leave this many steps for the others.
const KEPT_FOR_OTHERS: u32 = 1_000;
/// Something must move this much further away before it can come closer again.
const REARM_CM: f64 = 2.0;
/// A level must go back this far past its line before its event can happen again.
const REARM_LEVEL: f64 = 2.0;

/// When a project needs to run next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// At this time since it started.
    At(Duration),
    /// Not until [`Run::step`] or [`Run::keep_going`]. Its time stands still meanwhile, but it has
    /// to be called again each tick with the same time, so it can notice what sensors say.
    Paused,
    /// Not until [`Run::answer`]: a stack waits for an answer and nothing else is due. Its time
    /// goes on meanwhile.
    Asking,
    /// Not until Stop: its scripts are done, but a light or tone is still on.
    KeepingOn,
    /// Never: it is finished.
    Finished,
}

/// A project that is running. It never waits or looks at a clock: the caller says what time it is.
#[derive(Debug)]
pub struct Run {
    program: Arc<Program>,
    scripts: Vec<ScriptRun>,
    sensors: Vec<SensorEvent>,
    world: World,
    /// The script whose turn is next.
    turn: usize,
    /// The script to look at first for the next block, when going step by step.
    step_turn: usize,
    began: bool,
    ended: bool,
}

/// An event that a sensor causes.
#[derive(Debug)]
struct SensorEvent {
    script: usize,
    device: DeviceId,
    /// What makes it happen.
    trigger: Trigger,
    /// Whether the event can happen now. `None` until the first reading.
    armed: Option<bool>,
    lost: bool,
}

impl Run {
    /// Gets a project ready. The seed decides its random numbers.
    #[must_use]
    pub fn new(program: Program, seed: u64) -> Self {
        let sensors = program.scripts.iter().enumerate();
        let sensors = sensors
            .filter_map(|(script, found)| {
                let (device, trigger) = match found.event {
                    Event::TurnedOn(device) => (device, Trigger::TurnsOn),
                    Event::CloserThan(device, limit) => (device, Trigger::CloserThan(limit)),
                    Event::Above(device, limit) => (device, Trigger::Above(limit)),
                    Event::Below(device, limit) => (device, Trigger::Below(limit)),
                    Event::Started | Event::Message(_) => return None,
                };
                Some(SensorEvent {
                    script,
                    device,
                    trigger,
                    armed: None,
                    lost: false,
                })
            })
            .collect();
        Self {
            scripts: program
                .scripts
                .iter()
                .map(|_| ScriptRun::default())
                .collect(),
            sensors,
            world: World::new(program.variables.clone(), program.steps.len(), seed),
            program: Arc::new(program),
            turn: 0,
            step_turn: 0,
            began: false,
            ended: false,
        }
    }

    /// Runs everything that is due at this time since the start. Returns when to call it again.
    pub fn advance(&mut self, now: Duration, devices: &mut dyn Devices) -> Next {
        let new_tick = self.world.set_time(now);
        if !self.began {
            self.began = true;
            self.ask_to_start(
                |event| event == Event::Started,
                Some(self.world.now()),
                devices,
            );
            self.look_at_sensors(devices);
        } else if (new_tick || self.world.is_stepping()) && !self.ended {
            self.look_at_sensors(devices);
        }
        let all_had_turns = self.give_turns(devices);
        self.next(all_had_turns)
    }

    /// Does one block, then pauses again. In a project that isn't going step by step yet, this
    /// pauses each script before its next block.
    pub fn step(&mut self) {
        if !self.world.is_stepping() {
            self.world.set_stepping(true);
            return;
        }
        self.world.renew_limits();
        if let Some(place) = self.next_to_step()
            && let Some(script) = self.scripts.get_mut(place)
        {
            script.go_on();
            self.step_turn = place;
        }
    }

    /// Does one block, running any function it uses whole, then pauses again. Like
    /// [`Run::step`] for a block that uses no function.
    pub fn step_over(&mut self) {
        self.go_over(false);
    }

    /// Runs to the end of the function the next block is in, and pauses after the block that
    /// used it. Like [`Run::step_over`] outside a function.
    pub fn step_out(&mut self) {
        self.go_over(true);
    }

    fn go_over(&mut self, out: bool) {
        if !self.world.is_stepping() {
            self.world.set_stepping(true);
            return;
        }
        self.world.renew_limits();
        if let Some(place) = self.next_to_step()
            && let Some(script) = self.scripts.get_mut(place)
        {
            script.go_over(out);
            self.step_turn = place;
        }
    }

    /// Pauses every stack before its next block. Does nothing if it is paused already.
    pub fn pause(&mut self) {
        self.world.set_stepping(true);
        for script in &mut self.scripts {
            script.stop_going_over();
        }
    }

    /// Stops going step by step. It pauses again at the next breakpoint.
    pub fn keep_going(&mut self) {
        self.world.set_stepping(false);
        for script in &mut self.scripts {
            script.stop_going_over();
            script.leave_pause();
        }
    }

    /// The blocks to pause before. An event block pauses its stack before the first block under
    /// it, and a value block pauses before it is worked out.
    pub fn set_breakpoints(&mut self, blocks: BTreeSet<String>) {
        self.world.set_breakpoints(blocks);
    }

    /// Runs in slow motion, waiting this long before each block in a stack, or at full speed.
    /// The wait is kept between a tenth of a second and two seconds. Waits and notes keep their
    /// own length. Turned off, a stack waiting before a block goes on at once.
    pub fn set_slow(&mut self, gap: Option<Duration>) {
        self.world.set_slow(gap);
        if self.world.slow().is_none() {
            for script in &mut self.scripts {
                script.end_slow_wait();
            }
        }
    }

    /// What the project holds and what each stack is doing, for a debugger.
    #[must_use]
    pub fn inside(&self) -> Inside {
        let variables = self.program.variable_names.iter().cloned();
        let variables = variables
            .zip(self.world.variables().iter().cloned())
            .collect();
        let stacks = self.program.scripts.iter().zip(&self.scripts);
        let stacks = stacks
            .map(|(script, run)| {
                let doing = run.doing(self.world.now());
                let block = if doing == Doing::Paused {
                    run.pause_at(&self.program).cloned()
                } else {
                    run.is_running().then(|| run.block(&self.program)).flatten()
                };
                let calls = if run.is_running() {
                    run.calls(&self.program)
                } else {
                    Vec::new()
                };
                Stack {
                    top: script.block.clone(),
                    doing,
                    block,
                    calls,
                }
            })
            .collect();
        let timer = self.world.timer();
        Inside {
            paused: self.world.is_stepping(),
            next_block: self.next_block(),
            variables,
            stacks,
            timer,
            slow: self.world.slow(),
            can_step_out: self.can_step_out(),
            asking: self.asker().map(|(_, question)| question),
        }
    }

    /// Gives an answer typed in the console to the oldest question. Does nothing if no stack is
    /// asking. Prints the answer, and if a number was wanted and this isn't one, says so and
    /// keeps asking.
    pub fn answer(&mut self, text: &str) {
        if let Some((place, _)) = self.asker()
            && let Some(script) = self.scripts.get_mut(place)
        {
            script.answer(text, &mut self.world);
        }
    }

    /// The stack that asked the oldest question still waiting, and the question.
    fn asker(&self) -> Option<(usize, Question)> {
        let scripts = self.scripts.iter().enumerate();
        let asking = scripts.filter_map(|(place, script)| {
            script
                .question()
                .map(|(order, question)| (order, place, question))
        });
        let (_, place, question) = asking.min_by_key(|(order, ..)| *order)?;
        Some((place, question))
    }

    /// Whether it goes step by step.
    #[must_use]
    pub const fn is_stepping(&self) -> bool {
        self.world.is_stepping()
    }

    /// The block that the next [`Run::step`] does. `None` if no script is paused.
    #[must_use]
    pub fn next_block(&self) -> Option<String> {
        let script = self.scripts.get(self.next_to_step()?)?;
        script.pause_at(&self.program).cloned()
    }

    /// Whether the stack that does the next block is inside a function, so Step out can leave it.
    #[must_use]
    pub fn can_step_out(&self) -> bool {
        self.next_to_step()
            .and_then(|place| self.scripts.get(place))
            .is_some_and(ScriptRun::in_function)
    }

    /// The script that does the next block. One script keeps its turn until it waits or ends a
    /// loop's pass, as it would without pausing.
    fn next_to_step(&self) -> Option<usize> {
        let paused = self.scripts.iter().enumerate();
        let mut paused = paused
            .filter(|(_, script)| script.is_paused())
            .map(|(place, _)| place);
        let first = paused.clone().next();
        paused.find(|place| *place >= self.step_turn).or(first)
    }

    /// Whether nothing can happen until the next block is done.
    fn is_paused(&self) -> bool {
        let mut running = self.scripts.iter().filter(|script| script.is_running());
        self.next_to_step().is_some() && running.all(ScriptRun::is_held)
    }

    /// Stops every script and turns every output off. `OutputNotSafe` if one may still be on.
    pub fn stop(&mut self, devices: &mut dyn Devices) -> Result<(), ZonkError> {
        self.ended = true;
        for script in &mut self.scripts {
            script.halt();
        }
        self.world.all_off();
        devices.all_safe()
    }

    /// What happened since the last call, oldest first.
    pub fn reports(&mut self) -> Vec<Report> {
        self.world.take_reports()
    }

    /// The blocks that ran since the last call, and those that scripts are waiting on now.
    pub fn busy_blocks(&mut self) -> BTreeSet<String> {
        let scripts = self.scripts.iter();
        let waiting = scripts.filter(|script| script.is_running() && !script.is_paused());
        let mut busy: BTreeSet<String> = waiting
            .filter_map(|script| script.block(&self.program))
            .collect();
        // A block that used a function is busy until the function ends.
        for script in self.scripts.iter().filter(|script| script.is_running()) {
            busy.extend(
                script
                    .calls(&self.program)
                    .into_iter()
                    .map(|call| call.block),
            );
        }
        let taken = self.world.steps_taken();
        for (step, taken) in self.program.steps.iter().zip(taken) {
            if taken && !busy.contains(&step.block) {
                busy.insert(step.block.clone());
            }
        }
        busy
    }

    /// Gives scripts turns until none can go on. Returns false if the tick's steps ran out first.
    fn give_turns(&mut self, devices: &mut dyn Devices) -> bool {
        let now = self.world.now();
        let due: Vec<usize> = self
            .scripts
            .iter()
            .enumerate()
            .filter(|(_, script)| script.is_due(now))
            .map(|(place, _)| place)
            .collect();
        for place in due {
            if self.world.steps_left() <= KEPT_FOR_OTHERS {
                break;
            }
            self.give_turn(place, devices);
        }
        loop {
            let mut moved = false;
            for _ in 0..self.scripts.len() {
                if self.ended {
                    return true;
                }
                if self.world.steps_left() == 0 {
                    return false;
                }
                let place = self.turn;
                self.turn = self.turn.saturating_add(1);
                if self.turn >= self.scripts.len() {
                    self.turn = 0;
                }
                moved |= self.give_turn(place, devices);
            }
            if !moved {
                self.turn = 0;
                return true;
            }
        }
    }

    /// Gives one script a turn, if it isn't waiting. Returns whether it had one.
    fn give_turn(&mut self, place: usize, devices: &mut dyn Devices) -> bool {
        let program = Arc::clone(&self.program);
        if self.ended {
            return false;
        }
        let running = |run: &Self| run.scripts.get(place).is_some_and(ScriptRun::is_running);
        let was_running = running(self);
        if !self.is_ready(place, &program, devices) {
            // A script that had to be stopped counts, because others may be waiting for it.
            return was_running && !running(self);
        }
        let Some(script) = self.scripts.get_mut(place) else {
            return false;
        };
        let end = script.turn(&program, &mut self.world, devices);
        if place == self.step_turn && !script.is_paused() {
            self.step_turn = place.saturating_add(1);
        }
        match end {
            TurnEnd::Paused => {}
            TurnEnd::Finished => {
                script.halt();
            }
            TurnEnd::Broadcast { message, wait } => self.broadcast(place, message, wait, devices),
            TurnEnd::Stop(Stop::This) => self.halt(place, devices),
            TurnEnd::Stop(Stop::Others) => {
                for other in (0..self.scripts.len()).filter(|other| *other != place) {
                    self.halt(other, devices);
                }
            }
            TurnEnd::Stop(Stop::All) => self.ended = true,
            TurnEnd::Failed(error) => {
                let block = script.block(&program);
                self.halt(place, devices);
                self.report(error, block);
            }
            TurnEnd::SensorLost(device, error) => {
                let block = script.block(&program);
                script.lose_sensor(device);
                self.report(error, block);
            }
        }
        true
    }

    /// Whether a script can have a turn. Starts it, or ends its note, if it is time for that.
    fn is_ready(&mut self, place: usize, program: &Program, devices: &mut dyn Devices) -> bool {
        let (now, tick) = (self.world.now(), self.world.tick());
        let Some(script) = self.scripts.get(place) else {
            return false;
        };
        let (ended, others_due) = match script.ready(now, tick) {
            Ready::No => return false,
            Ready::Now => return true,
            Ready::Begin => {
                let first_step = program
                    .scripts
                    .get(place)
                    .map_or(0, |found| found.first_step);
                if let Some(script) = self.scripts.get_mut(place) {
                    script.begin(first_step, tick);
                }
                self.world.spend(START_COST);
                return true;
            }
            Ready::WaitOver(used) => (used, None),
            Ready::Others(runs) => match self.runs_finished(runs) {
                Some(due) => (None, Some(due)),
                None => return false,
            },
        };
        if let Some(used) = ended
            && let Err(error) = self.world.end(devices, used)
        {
            let block = script.block(program);
            if let Some(script) = self.scripts.get_mut(place) {
                script.halt();
            }
            self.report(error, block);
            return false;
        }
        self.scripts
            .get_mut(place)
            .is_some_and(|script| script.end_wait(now, others_due))
    }

    /// If these runs have all ended, when the last of them was due. `None` if one is still going.
    fn runs_finished(&self, runs: &[(usize, u64)]) -> Option<Option<Duration>> {
        let mut due = None;
        for (place, number) in runs {
            if let Some(script) = self.scripts.get(*place) {
                due = due.max(script.has_ended(*number)?);
            }
        }
        Some(due)
    }

    fn broadcast(&mut self, from: usize, message: usize, wait: bool, devices: &mut dyn Devices) {
        let due = self.scripts.get(from).and_then(ScriptRun::due);
        let due = due.or(Some(self.world.now()));
        let started = self.ask_to_start(|event| event == Event::Message(message), due, devices);
        if let Some(script) = self.scripts.get_mut(from)
            && wait
        {
            script.wait_for(started);
        }
    }

    /// Starts every script with such an event from the top. Returns the runs that will begin.
    fn ask_to_start(
        &mut self,
        wanted: impl Fn(Event) -> bool,
        due: Option<Duration>,
        devices: &mut dyn Devices,
    ) -> Vec<(usize, u64)> {
        let program = Arc::clone(&self.program);
        let mut started = Vec::new();
        for (place, _) in program
            .scripts
            .iter()
            .enumerate()
            .filter(|(_, script)| wanted(script.event))
        {
            self.halt(place, devices);
            if let Some(script) = self.scripts.get_mut(place) {
                started.push((place, script.ask_start(due)));
            }
        }
        started
    }

    fn start(&mut self, place: usize) {
        let now = self.world.now();
        if let Some(script) = self.scripts.get_mut(place)
            && !script.is_running()
        {
            script.ask_start(Some(now));
        }
    }

    fn halt(&mut self, place: usize, devices: &mut dyn Devices) {
        if let Some(script) = self.scripts.get_mut(place)
            && let Some(used) = script.halt()
            && let Err(error) = self.world.end(devices, used)
        {
            let block = script.block(&self.program);
            self.report(error, block);
        }
    }

    fn report(&mut self, error: ZonkError, block: Option<String>) {
        self.world.problem(Problem { error, block });
    }

    /// Starts scripts whose sensor events happened, or whose lost sensor answers again.
    fn look_at_sensors(&mut self, devices: &mut dyn Devices) {
        let mut starting = Vec::new();
        for (place, script) in self.scripts.iter().enumerate() {
            if let Some(device) = script.lost_sensor()
                && matches!(devices.read(device), Ok(reading) if reading != Reading::NotReady)
            {
                self.world.sensor_back(device);
                starting.push(place);
            }
        }
        for sensor in &mut self.sensors {
            // A reading of the wrong kind counts as a sensor that isn't working, so it is
            // reported once, and only a good reading brings the sensor back.
            let read = devices.read(sensor.device).and_then(|reading| {
                let happened = sensor.happened(&reading)?;
                Ok((reading, happened))
            });
            match read {
                Ok((reading, happened)) => {
                    if reading != Reading::NotReady && sensor.lost {
                        sensor.lost = false;
                        self.world.sensor_back(sensor.device);
                    }
                    if happened {
                        starting.push(sensor.script);
                    }
                }
                Err(error) => {
                    sensor.armed = None;
                    if !sensor.lost {
                        sensor.lost = true;
                        let block = self.program.scripts.get(sensor.script);
                        let block = block.map(|script| script.block.clone());
                        self.world.problem(Problem { error, block });
                    }
                }
            }
        }
        for place in starting {
            self.start(place);
        }
    }

    fn next(&self, all_had_turns: bool) -> Next {
        if self.ended {
            return Next::Finished;
        }
        if all_had_turns && self.is_paused() {
            return Next::Paused;
        }
        let watching = !self.sensors.is_empty()
            || self
                .scripts
                .iter()
                .any(|script| script.lost_sensor().is_some())
            || !all_had_turns;
        let next_tick = self.world.next_tick();
        let mut next = watching.then_some(next_tick);
        for at in self
            .scripts
            .iter()
            .filter_map(|script| script.wakes_at(next_tick))
        {
            next = Some(next.map_or(at, |next| next.min(at)));
        }
        match next {
            Some(at) if self.world.steps_left() == 0 => Next::At(at.max(self.world.next_tick())),
            Some(at) => Next::At(at),
            None if self.asker().is_some() => Next::Asking,
            None if self.world.anything_on() => Next::KeepingOn,
            None => Next::Finished,
        }
    }
}

/// What makes a sensor's event happen.
#[derive(Debug, Clone, Copy)]
enum Trigger {
    /// It turns on, such as a button being pressed.
    TurnsOn,
    /// Something comes closer than this many centimeters.
    CloserThan(f64),
    /// A level goes above this.
    Above(f64),
    /// A level goes below this.
    Below(f64),
}

impl SensorEvent {
    /// Whether this reading makes the event happen. A level or distance already past its number
    /// at the first reading happens straight away, so a night light started in the dark comes on.
    /// A button must first be seen let go, so one held down at the start isn't a press.
    fn happened(&mut self, reading: &Reading) -> Result<bool, ZonkError> {
        if *reading == Reading::NotReady {
            return Ok(false);
        }
        // The first reading, until the drivers say which reading each event watches.
        let (is_so, can_rearm) = match (reading.get(0), self.trigger) {
            (Some(&Value::Boolean(on)), Trigger::TurnsOn) => (on, !on),
            (Some(&Value::Number(cm)), Trigger::CloserThan(limit)) => (
                cm < limit,
                cm >= (limit + REARM_CM).min(f64::from(FURTHEST_CM)),
            ),
            (Some(&Value::Number(level)), Trigger::Above(limit)) => {
                (level > limit, level <= (limit - REARM_LEVEL).max(0.0))
            }
            (Some(&Value::Number(level)), Trigger::Below(limit)) => (
                level < limit,
                level >= (limit + REARM_LEVEL).min(f64::from(HIGHEST_LEVEL)),
            ),
            (_, trigger) => return Err(wrong_reading(self.device, reading, &trigger)),
        };
        let armed = self
            .armed
            .unwrap_or(!matches!(self.trigger, Trigger::TurnsOn) || !is_so);
        self.armed = Some((armed && !is_so) || can_rearm);
        Ok(armed && is_so)
    }
}

#[cfg(test)]
mod tests {
    //! Only the tests that change a program by hand, as a bug in the compiler might. The rest run
    //! through the public API, in `tests/engine`.

    use super::*;
    use crate::{
        fixtures::{change, log, log_value, repeat, text, variable},
        program::Does,
        testing::{Bench, block, catalog, project, slot, when_started, with_next},
    };

    /// Runs a project after `change` edits its steps, as a bug in the compiler might, and gives
    /// what it wrote and its problems.
    fn broken(stack: &[String], change: impl Fn(usize, &Does) -> Option<Does>) -> Bench {
        let mut program = Program::read(&project(&[when_started(stack)]), &catalog()).unwrap();
        for (place, step) in program.steps.iter_mut().enumerate() {
            if let Some(does) = change(place, &step.does) {
                step.does = does;
            }
        }
        let mut bench = Bench::from_program(program);
        bench.until(1_000);
        bench
    }

    fn stopped_inside(bench: &Bench) {
        let problems = bench.problems();
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].ends_with(" internal"), "{problems:?}");
        assert!(bench.lines().is_empty(), "{:?}", bench.lines());
    }

    #[test]
    fn a_step_left_without_a_value_stops_rather_than_using_0() {
        // The number is never given: its step only goes on to the next one.
        let bench = broken(&[log_value(&text("t", "hi"))], |place, does| {
            matches!(does, Does::Give(_)).then(|| Does::Jump(place + 1))
        });
        stopped_inside(&bench);
    }

    #[test]
    fn a_variable_or_input_that_isnt_there_stops_rather_than_being_0() {
        let missing =
            |_, does: &Does| matches!(does, Does::Variable(_)).then_some(Does::Variable(99));
        stopped_inside(&broken(&[log_value(&variable("n"))], missing));
        // Outside any function there are no inputs.
        let input = |_, does: &Does| matches!(does, Does::Variable(_)).then_some(Does::Input(0));
        stopped_inside(&broken(&[log_value(&variable("n"))], input));
        for setting in [
            Does::SetVariable(99),
            Does::ChangeVariable(99),
            Does::SetInput(0),
            Does::ChangeInput(0),
        ] {
            let swap =
                |_, does: &Does| matches!(does, Does::ChangeVariable(_)).then(|| setting.clone());
            stopped_inside(&broken(&[change("n", 1.0), log("x")], swap));
        }
    }

    #[test]
    fn a_switch_that_lost_its_cases_stops_rather_than_going_on() {
        let inputs = slot("VALUE", &block("zonk_number", "n", r#""NUM":1"#, ""));
        let switch = block("zonk_switch", "sw", r#""CASE0":1"#, &inputs);
        let bench = broken(&[switch, log("after")], |_, does| {
            matches!(does, Does::Switch(_)).then_some(Does::Switch(99))
        });
        stopped_inside(&bench);
    }

    #[test]
    fn a_repeat_that_lost_its_count_stops_rather_than_ending() {
        // The repeat never counts, so going round again finds no count.
        let bench = broken(&[repeat(2.0, &[log("x")])], |place, does| {
            matches!(does, Does::Repeat(_)).then(|| Does::Jump(place + 1))
        });
        let problems = bench.problems();
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].ends_with(" internal"), "{problems:?}");
        assert_eq!(bench.lines(), ["x"]);
    }

    #[test]
    fn a_function_that_reaches_its_end_still_gives_back_a_value() {
        // A project edited by hand could skip the check. The answer is the type's starting value.
        let seven = r#"{"id":"seven","name":"seven","inputs":[],"gives":"Number"}"#;
        let function = r#""FUNCTION":"seven""#;
        let gives = block("zonk_number", "num", r#""NUM":7"#, "");
        let define = with_next(
            &block("zonk_function", "def_seven", function, ""),
            &[block("zonk_return_value", "r", "", &slot("VALUE", &gives))],
        );
        let uses = block("zonk_call_value", "c", function, "");
        let log = block("zonk_log", "l", "", &slot("TEXT", &uses));
        let text = project(&[when_started(&[log]), define]).replacen(
            '{',
            &format!(r#"{{"zonk_functions":[{seven}],"#),
            1,
        );
        let mut program = Program::read(&text, &catalog()).unwrap();
        // Leave out the return: the function's first step becomes its last.
        let last = program
            .steps
            .iter()
            .rposition(|step| step.does == Does::Return { value: false })
            .unwrap();
        program.functions[0].first_step = last;
        let mut bench = Bench::from_program(program);
        assert_eq!(bench.until(1_000), Next::Finished);
        assert_eq!(bench.lines(), ["0"]);
    }
}
