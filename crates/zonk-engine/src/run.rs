//! Runs a project: gives its scripts turns, starts them on events, and stops them safely.

use std::{collections::BTreeSet, sync::Arc, time::Duration};

use zonk_board::{FURTHEST_CM, HIGHEST_LEVEL};
use zonk_errors::ZonkError;

use crate::{
    program::{DeviceId, Event, Problem, Program, Stop},
    script::{ScriptRun, TurnEnd, Waiting},
    value::Value,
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
/// The shortest and longest wait before each block in slow motion.
const SLOW_LEAST: Duration = Duration::from_millis(100);
const SLOW_MOST: Duration = Duration::from_secs(2);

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

/// What a project holds and what each stack is doing, for a debugger.
#[derive(Debug, Clone, PartialEq)]
pub struct Inside {
    /// Whether it is paused, going one block at a time.
    pub paused: bool,
    /// The block the next step does.
    pub next_block: Option<String>,
    /// Each variable's name and value.
    pub variables: Vec<(String, Value)>,
    /// Each stack, in the order they were read.
    pub stacks: Vec<Stack>,
    /// The time the timer block would give.
    pub timer: Duration,
    /// In slow motion, how long each stack waits before each block.
    pub slow: Option<Duration>,
    /// Whether the stack that does the next block is inside a function.
    pub can_step_out: bool,
    /// The question that the next answer typed in the console is for.
    pub asking: Option<Question>,
}

/// A question that "ask" or "ask for a number" printed, waiting for an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    /// The question, as it was printed.
    pub text: String,
    /// Whether the answer must be a number.
    pub number: bool,
}

/// One stack, as a debugger shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Stack {
    /// Its event block.
    pub top: String,
    /// What it is doing.
    pub doing: Doing,
    /// The block it is on, if it is running.
    pub block: Option<String>,
    /// The functions it is in, the innermost first: its call stack.
    pub calls: Vec<Call>,
}

/// A function that a stack is in, as a debugger shows it: one frame of the call stack.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    /// The function's name.
    pub function: String,
    /// The block that used it.
    pub block: String,
    /// Each input's name, and the value of the function's own copy.
    pub inputs: Vec<(String, Value)>,
}

/// What a stack is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doing {
    /// It isn't running, because its event hasn't happened or it finished.
    NotRunning,
    /// It is doing its blocks.
    Running,
    /// It is paused before its block.
    Paused,
    /// It is in a wait block, with this much left.
    Waiting(Duration),
    /// It is playing a note or flashing, with this much left.
    Sound(Duration),
    /// It sent a message and waits for the stacks that got it.
    WaitingForStacks,
    /// It asked a question and waits for an answer.
    Asking,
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
                Some(self.world.now),
                devices,
            );
            self.look_at_sensors(devices);
        } else if (new_tick || self.world.stepping) && !self.ended {
            self.look_at_sensors(devices);
        }
        let all_had_turns = self.give_turns(devices);
        self.next(all_had_turns)
    }

    /// Does one block, then pauses again. In a project that isn't going step by step yet, this
    /// pauses each script before its next block.
    pub fn step(&mut self) {
        if !self.world.stepping {
            self.world.stepping = true;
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
        if !self.world.stepping {
            self.world.stepping = true;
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
        self.world.stepping = true;
        for script in &mut self.scripts {
            script.stop_going_over();
        }
    }

    /// Stops going step by step. It pauses again at the next breakpoint.
    pub fn keep_going(&mut self) {
        self.world.stepping = false;
        for script in &mut self.scripts {
            script.stop_going_over();
            if script.waiting == Waiting::Step {
                // Not the breakpoint it is paused at, but the next one.
                script.go_on();
            }
        }
    }

    /// The blocks to pause before. An event block pauses its stack before the first block under
    /// it, and a value block pauses before it is worked out.
    pub fn set_breakpoints(&mut self, blocks: BTreeSet<String>) {
        self.world.breakpoints = blocks;
    }

    /// Runs in slow motion, waiting this long before each block in a stack, or at full speed.
    /// The wait is kept between a tenth of a second and two seconds. Waits and notes keep their
    /// own length. Turned off, a stack waiting before a block goes on at once.
    pub fn set_slow(&mut self, gap: Option<Duration>) {
        self.world.slow = gap.map(|gap| gap.clamp(SLOW_LEAST, SLOW_MOST));
        if self.world.slow.is_none() {
            for script in &mut self.scripts {
                if matches!(script.waiting, Waiting::Slow(_)) {
                    script.waiting = Waiting::No;
                }
            }
        }
    }

    /// What the project holds and what each stack is doing, for a debugger.
    #[must_use]
    pub fn inside(&self) -> Inside {
        let variables = self.program.variable_names.iter().cloned();
        let variables = variables
            .zip(self.world.variables.iter().cloned())
            .collect();
        let stacks = self.program.scripts.iter().zip(&self.scripts);
        let stacks = stacks
            .map(|(script, run)| {
                let doing = if !run.running {
                    Doing::NotRunning
                } else {
                    match run.waiting {
                        Waiting::No | Waiting::Tick(_) | Waiting::Slow(_) => Doing::Running,
                        Waiting::Step => Doing::Paused,
                        Waiting::Until(due) => Doing::Waiting(due.saturating_sub(self.world.now)),
                        Waiting::Sound { due, .. } => {
                            Doing::Sound(due.saturating_sub(self.world.now))
                        }
                        Waiting::Scripts(_) => Doing::WaitingForStacks,
                        Waiting::Answer { .. } => Doing::Asking,
                    }
                };
                let block = if doing == Doing::Paused {
                    run.pause_at(&self.program).cloned()
                } else {
                    run.running.then(|| run.block(&self.program)).flatten()
                };
                let calls = if run.running {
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
        let timer = self.world.now.saturating_sub(self.world.timer_start);
        Inside {
            paused: self.world.stepping,
            next_block: self.next_block(),
            variables,
            stacks,
            timer,
            slow: self.world.slow,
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
        let asking = scripts.filter_map(|(place, script)| match &script.waiting {
            Waiting::Answer {
                order,
                question,
                number,
            } if script.running => Some((*order, place, question, *number)),
            Waiting::Answer { .. }
            | Waiting::No
            | Waiting::Tick(_)
            | Waiting::Until(_)
            | Waiting::Sound { .. }
            | Waiting::Scripts(_)
            | Waiting::Step
            | Waiting::Slow(_) => None,
        });
        let (_, place, text, number) = asking.min_by_key(|(order, ..)| *order)?;
        let question = Question {
            text: text.clone(),
            number,
        };
        Some((place, question))
    }

    /// Whether it goes step by step.
    #[must_use]
    pub const fn is_stepping(&self) -> bool {
        self.world.stepping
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
            .filter(|(_, script)| script.running && script.waiting == Waiting::Step)
            .map(|(place, _)| place);
        let first = paused.clone().next();
        paused.find(|place| *place >= self.step_turn).or(first)
    }

    /// Whether nothing can happen until the next block is done.
    fn is_paused(&self) -> bool {
        let mut running = self.scripts.iter().filter(|script| script.running);
        self.next_to_step().is_some()
            && running.all(|script| {
                !script.start_asked
                    && matches!(
                        script.waiting,
                        Waiting::Step | Waiting::Scripts(_) | Waiting::Answer { .. }
                    )
            })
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
        std::mem::take(&mut self.world.reports)
    }

    /// The blocks that ran since the last call, and those that scripts are waiting on now.
    pub fn busy_blocks(&mut self) -> BTreeSet<String> {
        let scripts = self.scripts.iter();
        let waiting = scripts.filter(|script| script.running && script.waiting != Waiting::Step);
        let mut busy: BTreeSet<String> = waiting
            .filter_map(|script| script.block(&self.program))
            .collect();
        // A block that used a function is busy until the function ends.
        for script in self.scripts.iter().filter(|script| script.running) {
            busy.extend(
                script
                    .calls(&self.program)
                    .into_iter()
                    .map(|call| call.block),
            );
        }
        for (step, taken) in self.program.steps.iter().zip(&mut self.world.taken) {
            if std::mem::take(taken) && !busy.contains(&step.block) {
                busy.insert(step.block.clone());
            }
        }
        busy
    }

    /// Gives scripts turns until none can go on. Returns false if the tick's steps ran out first.
    fn give_turns(&mut self, devices: &mut dyn Devices) -> bool {
        let now = self.world.now;
        let due: Vec<usize> = self
            .scripts
            .iter()
            .enumerate()
            .filter(|(_, script)| match script.waiting {
                Waiting::Until(due) | Waiting::Slow(due) | Waiting::Sound { due, .. } => due <= now,
                Waiting::No
                | Waiting::Tick(_)
                | Waiting::Scripts(_)
                | Waiting::Step
                | Waiting::Answer { .. } => false,
            })
            .map(|(place, _)| place)
            .collect();
        for place in due {
            if self.world.steps_left <= KEPT_FOR_OTHERS {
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
                if self.world.steps_left == 0 {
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
        let running = |run: &Self| run.scripts.get(place).is_some_and(|script| script.running);
        let was_running = running(self);
        if !self.is_ready(place, &program, devices) {
            // A script that had to be stopped counts, because others may be waiting for it.
            return was_running && !running(self);
        }
        let Some(script) = self.scripts.get_mut(place) else {
            return false;
        };
        let end = script.turn(&program, &mut self.world, devices);
        if place == self.step_turn && script.waiting != Waiting::Step {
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
                script.halt();
                script.lost = Some(device);
                self.report(error, block);
            }
        }
        true
    }

    /// Whether a script can have a turn. Starts it, or ends its note, if it is time for that.
    fn is_ready(&mut self, place: usize, program: &Program, devices: &mut dyn Devices) -> bool {
        let (now, tick) = (self.world.now, self.world.tick);
        let Some(script) = self.scripts.get(place) else {
            return false;
        };
        if !script.running {
            return false;
        }
        let mut ended = None;
        let mut others_due = None;
        if !script.start_asked {
            match &script.waiting {
                Waiting::No => return true,
                Waiting::Tick(before) if tick > *before => {}
                Waiting::Until(due) | Waiting::Slow(due) if *due <= now => {}
                Waiting::Sound { used, quiet, .. } if *quiet <= now => ended = *used,
                Waiting::Scripts(runs) => match self.runs_finished(runs) {
                    Some(due) => others_due = Some(due),
                    None => return false,
                },
                Waiting::Tick(_)
                | Waiting::Until(_)
                | Waiting::Slow(_)
                | Waiting::Sound { .. }
                | Waiting::Step
                | Waiting::Answer { .. } => return false,
            }
        } else if script.started_tick == Some(tick) {
            return false;
        }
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
        let Some(script) = self.scripts.get_mut(place) else {
            return false;
        };
        if script.start_asked {
            let first_step = program
                .scripts
                .get(place)
                .map_or(0, |found| found.first_step);
            script.begin(first_step, tick);
            self.world.spend(START_COST);
            return true;
        }
        if let Waiting::Sound { used, due, .. } = &mut script.waiting {
            *used = None;
            if *due > now {
                return false;
            }
        }
        if let Some(due) = others_due {
            script.due = due.or(script.due);
        }
        script.waiting = Waiting::No;
        true
    }

    /// If these runs have all ended, when the last of them was due. `None` if one is still going.
    fn runs_finished(&self, runs: &[(usize, u64)]) -> Option<Option<Duration>> {
        let mut due = None;
        for (place, number) in runs {
            if let Some(script) = self.scripts.get(*place)
                && script.run_number == *number
            {
                if script.running {
                    return None;
                }
                due = due.max(script.due);
            }
        }
        Some(due)
    }

    fn broadcast(&mut self, from: usize, message: usize, wait: bool, devices: &mut dyn Devices) {
        let due = self.scripts.get(from).and_then(|script| script.due);
        let due = due.or(Some(self.world.now));
        let started = self.ask_to_start(|event| event == Event::Message(message), due, devices);
        if let Some(script) = self.scripts.get_mut(from)
            && wait
            && !script.start_asked
        {
            script.waiting = Waiting::Scripts(started);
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
                script.running = true;
                script.start_asked = true;
                script.run_number = script.run_number.saturating_add(1);
                script.due = due;
                started.push((place, script.run_number));
            }
        }
        started
    }

    fn start(&mut self, place: usize) {
        let now = self.world.now;
        if let Some(script) = self.scripts.get_mut(place)
            && !script.running
        {
            script.running = true;
            script.start_asked = true;
            script.lost = None;
            script.run_number = script.run_number.saturating_add(1);
            script.due = Some(now);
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
            if let Some(device) = script.lost
                && matches!(devices.read(device), Ok(reading) if reading != Reading::NotReady)
            {
                self.world.sensor_back(device);
                starting.push(place);
            }
        }
        for sensor in &mut self.sensors {
            // A reading of the wrong kind counts as a sensor that isn't working, so it is
            // reported once, and only a good reading brings the sensor back.
            let read = devices
                .read(sensor.device)
                .and_then(|reading| Ok((reading, sensor.happened(reading)?)));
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
            || self.scripts.iter().any(|script| script.lost.is_some())
            || !all_had_turns;
        let mut next = watching.then(|| self.world.next_tick());
        for script in self.scripts.iter().filter(|script| script.running) {
            let at = match script.waiting {
                _ if script.start_asked => self.world.next_tick(),
                Waiting::No | Waiting::Tick(_) => self.world.next_tick(),
                Waiting::Until(due)
                | Waiting::Slow(due)
                | Waiting::Sound {
                    used: None, due, ..
                } => due,
                Waiting::Sound { quiet, .. } => quiet,
                Waiting::Scripts(_) | Waiting::Step | Waiting::Answer { .. } => continue,
            };
            next = Some(next.map_or(at, |next| next.min(at)));
        }
        match next {
            Some(at) if self.world.steps_left == 0 => Next::At(at.max(self.world.next_tick())),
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
    /// Whether this reading makes the event happen. It must first be seen not to be the case.
    fn happened(&mut self, reading: Reading) -> Result<bool, ZonkError> {
        let (is_so, can_rearm) = match (reading, self.trigger) {
            (Reading::NotReady, _) => return Ok(false),
            (Reading::On(on), Trigger::TurnsOn) => (on, !on),
            (Reading::Distance(cm), Trigger::CloserThan(limit)) => (
                cm < limit,
                cm >= (limit + REARM_CM).min(f64::from(FURTHEST_CM)),
            ),
            (Reading::Level(level), Trigger::Above(limit)) => {
                (level > limit, level <= (limit - REARM_LEVEL).max(0.0))
            }
            (Reading::Level(level), Trigger::Below(limit)) => (
                level < limit,
                level >= (limit + REARM_LEVEL).min(f64::from(HIGHEST_LEVEL)),
            ),
            (reading, trigger) => return Err(wrong_reading(self.device, reading, &trigger)),
        };
        let armed = self.armed.unwrap_or(!is_so);
        self.armed = Some((armed && !is_so) || can_rearm);
        Ok(armed && is_so)
    }
}

#[cfg(test)]
mod tests {
    use zonk_board::HardwareError;

    use super::*;
    use crate::{
        program::Does,
        testing::{Bench, block, catalog, number, project, slot, when_started, with_next},
    };

    fn when_received(message: &str, blocks: &[String]) -> String {
        let fields = format!(r#""MESSAGE":{{"id":"{message}"}}"#);
        with_next(
            &block("zonk_when_received", "received", &fields, ""),
            blocks,
        )
    }

    fn when_pressed(blocks: &[String]) -> String {
        let fields = r#""SOCKET":"D16""#;
        with_next(
            &block("mod:led_button:when_pressed", "pressed", fields, ""),
            blocks,
        )
    }

    fn when_closer(limit: f64, blocks: &[String]) -> String {
        let fields = format!(r#""SOCKET":"D22","LIMIT":{limit},"UNIT":"cm""#);
        with_next(
            &block("mod:ranger:when_closer", "closer", &fields, ""),
            blocks,
        )
    }

    fn when_light(above: bool, limit: f64, blocks: &[String]) -> String {
        let compare = if above { "above" } else { "below" };
        let fields = format!(r#""SOCKET":"A0","COMPARE":"{compare}","LIMIT":{limit}"#);
        with_next(&block("mod:light:when_level", compare, &fields, ""), blocks)
    }

    fn show(line: u8, value: &str) -> String {
        let fields = format!(r#""SOCKET":"I2C","LINE":"{line}""#);
        block("mod:screen:show", "show", &fields, &slot("TEXT", value))
    }

    fn clear_screen() -> String {
        block("mod:screen:clear", "clear", r#""SOCKET":"I2C""#, "")
    }

    fn screen_color(red: f64, green: f64, blue: f64) -> String {
        let inputs = format!(
            "{},{},{}",
            number("RED", red),
            number("GREEN", green),
            number("BLUE", blue)
        );
        block("mod:screen:color", "color", r#""SOCKET":"I2C""#, &inputs)
    }

    fn turn_servo(degrees: &str) -> String {
        block(
            "mod:servo:turn",
            "servo",
            r#""SOCKET":"PWM""#,
            &slot("DEGREES", degrees),
        )
    }

    fn light_level() -> String {
        block("mod:light:level", "level", r#""SOCKET":"A0""#, "")
    }

    fn broadcast(message: &str) -> String {
        block(
            "zonk_broadcast",
            "send",
            &format!(r#""MESSAGE":{{"id":"{message}"}}"#),
            "",
        )
    }

    fn broadcast_wait(message: &str) -> String {
        block(
            "zonk_broadcast_wait",
            "send",
            &format!(r#""MESSAGE":{{"id":"{message}"}}"#),
            "",
        )
    }

    fn wait(seconds: f64) -> String {
        block("zonk_wait", "wait", "", &number("SECONDS", seconds))
    }

    fn log(text: &str) -> String {
        let shadow = block("zonk_text", "t", &format!(r#""TEXT":"{text}""#), "");
        block("zonk_log", "log", "", &slot("TEXT", &shadow))
    }

    fn print(text: &str) -> String {
        let shadow = block("zonk_text", "t", &format!(r#""TEXT":"{text}""#), "");
        block("zonk_print", "print", "", &slot("TEXT", &shadow))
    }

    fn log_value(value: &str) -> String {
        block("zonk_log", "log", "", &slot("TEXT", value))
    }

    fn light(state: &str) -> String {
        let fields = format!(r#""SOCKET":"D16","STATE":"{state}""#);
        block("mod:led_button:set_light", "light", &fields, "")
    }

    fn note(name: &str, seconds: f64) -> String {
        let fields = format!(r#""SOCKET":"D5","NOTE":"{name}""#);
        block(
            "mod:buzzer:play_note",
            "note",
            &fields,
            &number("SECONDS", seconds),
        )
    }

    fn buzzer(kind: &str, fields: &str) -> String {
        block(
            &format!("mod:buzzer:{kind}"),
            "buzzer",
            &format!(r#""SOCKET":"D5"{fields}"#),
            "",
        )
    }

    fn stop(what: &str) -> String {
        block("zonk_stop", "stop", &format!(r#""WHAT":"{what}""#), "")
    }

    fn around(kind: &str, blocks: &[String]) -> String {
        let (first, rest) = blocks.split_first().unwrap();
        block(kind, kind, "", &slot("DO", &with_next(first, rest)))
    }

    fn repeat(times: f64, blocks: &[String]) -> String {
        let (first, rest) = blocks.split_first().unwrap();
        let inputs = format!(
            "{},{}",
            number("TIMES", times),
            slot("DO", &with_next(first, rest))
        );
        block("zonk_repeat", "repeat", "", &inputs)
    }

    fn two(kind: &str, op: &str, left: f64, right: f64) -> String {
        let inputs = format!("{},{}", number("A", left), number("B", right));
        block(kind, "two", &format!(r#""OP":"{op}""#), &inputs)
    }

    fn variable(name: &str) -> String {
        block(
            "variables_get",
            "get",
            &format!(r#""VAR":{{"id":"{name}"}}"#),
            "",
        )
    }

    fn change(name: &str, by: f64) -> String {
        let fields = format!(r#""VAR":{{"id":"{name}"}}"#);
        block("math_change", "change", &fields, &number("DELTA", by))
    }

    fn set(name: &str, value: &str) -> String {
        let fields = format!(r#""VAR":{{"id":"{name}"}}"#);
        block("variables_set", "set", &fields, &slot("VALUE", value))
    }

    fn distance(unit: &str) -> String {
        let fields = format!(r#""SOCKET":"D22","UNIT":"{unit}""#);
        block("mod:ranger:distance", "distance", &fields, "")
    }

    fn no_echo() -> ZonkError {
        let socket = "D22".into();
        HardwareError::SensorNoEcho { socket, misses: 3 }.into()
    }

    /// Runs a started stack for a minute and returns what it wrote.
    fn written(blocks: &[String]) -> Vec<String> {
        let mut bench = Bench::new(&[when_started(blocks)]);
        assert_eq!(bench.until(60_000), Next::Finished);
        assert_eq!(bench.problems(), Vec::<String>::new());
        bench.lines().into_iter().map(String::from).collect()
    }

    #[test]
    fn a_light_stays_on_until_stop() {
        let mut bench = Bench::new(&[when_started(&[light("on")])]);
        assert_eq!(bench.until(1_000), Next::KeepingOn);
        bench.run.stop(&mut bench.devices).unwrap();
        assert_eq!(bench.devices.told, ["0 D16 on", "0 all safe"]);
        assert_eq!(
            bench
                .run
                .advance(Duration::from_secs(2), &mut bench.devices),
            Next::Finished
        );
    }

    #[test]
    fn a_project_with_everything_off_is_finished() {
        let mut bench = Bench::new(&[when_started(&[light("on"), wait(0.5), light("off")])]);
        assert_eq!(bench.until(1_000), Next::Finished);
        assert_eq!(bench.devices.told, ["0 D16 on", "500 D16 off"]);
    }

    #[test]
    fn waits_follow_each_other_exactly_even_when_the_pi_is_late() {
        let mut bench = Bench::new(&[when_started(&[repeat(3.0, &[light("on"), wait(0.1)])])]);
        for now in [0, 130, 245, 300] {
            bench.devices.now = Duration::from_millis(now);
            bench.run.advance(bench.devices.now, &mut bench.devices);
        }
        // Due at 100 and 200. The second was 45 ms late, so the last is still due at 300.
        assert_eq!(bench.devices.told, ["0 D16 on", "130 D16 on", "245 D16 on"]);
        assert_eq!(
            bench
                .run
                .advance(Duration::from_millis(300), &mut bench.devices),
            Next::KeepingOn
        );
    }

    #[test]
    fn a_script_that_is_very_late_counts_from_now() {
        let mut bench = Bench::new(&[when_started(&[wait(0.1), wait(0.1), light("on")])]);
        let mut at = |now| {
            bench
                .run
                .advance(Duration::from_millis(now), &mut bench.devices)
        };
        assert_eq!(at(0), Next::At(Duration::from_millis(100)));
        assert_eq!(at(151), Next::At(Duration::from_millis(251)));
    }

    #[test]
    fn busy_blocks_are_the_ones_that_ran_and_the_ones_being_waited_on() {
        let quick = block("zonk_reset_timer", "quick", "", "");
        let later = block("zonk_reset_timer", "later", "", "");
        let mut bench = Bench::new(&[when_started(&[quick, wait(0.1), later])]);
        assert!(bench.run.busy_blocks().is_empty());
        bench.until(0);
        let busy = bench.run.busy_blocks();
        assert!(busy.contains("quick") && busy.contains("wait") && !busy.contains("later"));
        bench.until(50);
        assert_eq!(Vec::from_iter(bench.run.busy_blocks()), ["wait"]);
        bench.until(200);
        assert!(bench.run.busy_blocks().contains("later"));
        assert!(bench.run.busy_blocks().is_empty());
    }

    #[test]
    fn a_negative_wait_is_no_wait() {
        let mut bench = Bench::new(&[when_started(&[wait(-5.0), light("on")])]);
        bench.until(0);
        assert_eq!(bench.devices.told, ["0 D16 on"]);
    }

    #[test]
    fn scripts_take_turns_and_share_variables() {
        let count = |name: &str| {
            repeat(
                3.0,
                &[change("n", 1.0), log_value(&variable("n")), log(name)],
            )
        };
        let mut bench = Bench::new(&[when_started(&[count("a")]), when_started(&[count("b")])]);
        bench.until(0);
        assert_eq!(
            bench.lines(),
            ["1", "a", "2", "b", "3", "a", "4", "b", "5", "a"]
        );
    }

    #[test]
    fn repeat_rounds_and_nests() {
        assert_eq!(written(&[repeat(2.5, &[log("x")])]).len(), 3);
        assert_eq!(written(&[repeat(0.4, &[log("x")])]).len(), 0);
        assert_eq!(written(&[repeat(-3.0, &[log("x")])]).len(), 0);
        assert_eq!(
            written(&[repeat(3.0, &[repeat(2.0, &[log("x")])])]).len(),
            6
        );
    }

    #[test]
    fn if_else_picks_one_side() {
        let choose = |op: &str| {
            let inputs = [
                slot("CONDITION", &two("zonk_compare", op, 1.0, 2.0)),
                slot("DO", &log("yes")),
                slot("ELSE", &log("no")),
            ];
            block("zonk_if_else", "if", "", &inputs.join(","))
        };
        assert_eq!(
            written(&[choose("less"), choose("more"), choose("equal")]),
            ["yes", "no", "no"]
        );
    }

    #[test]
    fn every_comparison_gives_the_right_answer_for_numbers_and_strings() {
        let ops = [
            "less",
            "less_or_equal",
            "equal",
            "not_equal",
            "more_or_equal",
            "more",
        ];
        let strings = |op: &str, left: &str, right: &str| {
            log_value(&with(
                "zonk_compare",
                "c",
                &format!(r#""OP":"{op}""#),
                &[("A", &text("a", left)), ("B", &text("b", right))],
            ))
        };
        for (left, right, answers) in [
            (
                1.0,
                2.0,
                ["true", "true", "false", "true", "false", "false"],
            ),
            (
                2.0,
                2.0,
                ["false", "true", "true", "false", "true", "false"],
            ),
            (
                3.0,
                2.0,
                ["false", "false", "false", "true", "true", "true"],
            ),
        ] {
            let blocks: Vec<String> = ops
                .iter()
                .map(|op| log_value(&two("zonk_compare", op, left, right)))
                .collect();
            assert_eq!(written(&blocks), answers, "{left} and {right}");
        }
        for (left, right, answers) in [
            (
                "apple",
                "banana",
                ["true", "true", "false", "true", "false", "false"],
            ),
            (
                "fly",
                "fly",
                ["false", "true", "true", "false", "true", "false"],
            ),
            (
                "apple",
                "Zebra",
                ["false", "false", "false", "true", "true", "true"],
            ),
        ] {
            let blocks: Vec<String> = ops.iter().map(|op| strings(op, left, right)).collect();
            assert_eq!(written(&blocks), answers, "{left} and {right}");
        }
    }

    #[test]
    fn sums_give_the_right_answers() {
        for (op, answer) in [
            ("plus", "9"),
            ("minus", "5"),
            ("times", "14"),
            ("divide", "3.5"),
        ] {
            assert_eq!(
                written(&[log_value(&two("zonk_math", op, 7.0, 2.0))]),
                [answer]
            );
        }
        assert_eq!(
            written(&[log_value(&two("zonk_remainder", "", -7.0, 3.0))]),
            ["2"]
        );
        let round = block("zonk_round", "r", "", &number("NUMBER", 2.5));
        assert_eq!(written(&[log_value(&round)]), ["3"]);
        let inputs = format!("{},{}", number("FROM", 4.0), number("TO", 4.0));
        assert_eq!(
            written(&[log_value(&block("zonk_random", "r", "", &inputs))]),
            ["4"]
        );
    }

    #[test]
    fn and_or_and_not_work() {
        let yes = two("zonk_compare", "equal", 1.0, 1.0);
        let both = |kind: &str| block(kind, "b", "", &slot("A", &yes));
        assert_eq!(
            written(&[
                log_value(&both("zonk_and")),
                log_value(&both("zonk_or")),
                log_value(&both("zonk_not")),
                log_value(&block("zonk_not", "n", "", "")),
            ]),
            ["false", "true", "false", "true"]
        );
    }

    #[test]
    fn variables_start_at_zero_and_keep_their_value_when_a_script_restarts() {
        let mut bench = Bench::new(&[
            when_started(&[broadcast("go"), wait(0.1), broadcast("go")]),
            when_received("go", &[change("n", 1.0), log_value(&variable("n"))]),
        ]);
        bench.until(1_000);
        assert_eq!(bench.lines(), ["1", "2"]);
    }

    #[test]
    fn a_project_with_messages_in_its_variable_list_runs() {
        // As Blockly saves it: the message "go" is kept beside the variable.
        let stacks = project(&[
            when_started(&[broadcast("go")]),
            when_received("go", &[change("n", 1.0), log_value(&variable("n"))]),
        ]);
        let text = stacks.replacen(
            '{',
            r#"{"variables":[{"name":"go","id":"go","type":"message"},{"name":"num","id":"n","type":"Number"}],"#,
            1,
        );
        let mut bench = Bench::from_text(&text);
        bench.until(1_000);
        assert_eq!(bench.lines(), ["1"]);
        assert_eq!(bench.problems(), Vec::<String>::new());
    }

    /// A string block.
    fn text(id: &str, words: &str) -> String {
        block("zonk_text", id, &format!(r#""TEXT":"{words}""#), "")
    }

    /// A block with its slots filled by other blocks.
    fn with(kind: &str, id: &str, fields: &str, slots: &[(&str, &str)]) -> String {
        let slots: Vec<_> = slots
            .iter()
            .map(|(name, inside)| slot(name, inside))
            .collect();
        block(kind, id, fields, &slots.join(","))
    }

    /// A number block.
    fn num(value: f64) -> String {
        block("zonk_number", "n", &format!(r#""NUM":{value}"#), "")
    }

    /// A started stack in a project with these variables and their types.
    fn with_variables(variables: &[(&str, &str)], blocks: &[String]) -> Bench {
        let variables: Vec<_> = variables
            .iter()
            .map(|(id, kind)| format!(r#"{{"id":"{id}","name":"{id}","type":"{kind}"}}"#))
            .collect();
        let text = project(&[when_started(blocks)]).replacen(
            '{',
            &format!(r#"{{"variables":[{}],"#, variables.join(",")),
            1,
        );
        Bench::from_text(&text)
    }

    #[test]
    fn each_variable_starts_with_the_value_of_its_type() {
        let mut bench = with_variables(
            &[
                ("n", "Number"),
                ("s", "String"),
                ("b", "Boolean"),
                ("old", ""),
            ],
            &[
                log_value(&variable("n")),
                log_value(&variable("s")),
                log_value(&variable("b")),
                log_value(&variable("old")),
            ],
        );
        assert_eq!(bench.until(1_000), Next::Finished);
        assert_eq!(bench.lines(), ["0", "", "false", "0"]);
    }

    #[test]
    fn a_variable_keeps_what_is_put_in_it() {
        let mut bench = with_variables(
            &[("n", "Number"), ("s", "String")],
            &[
                set("s", &text("t", "cat")),
                log_value(&variable("s")),
                change("n", 2.0),
                change("n", 0.5),
                log_value(&variable("n")),
            ],
        );
        assert_eq!(bench.until(1_000), Next::Finished);
        assert_eq!(bench.problems(), Vec::<String>::new());
        assert_eq!(bench.lines(), ["cat", "2.5"]);
    }

    #[test]
    fn strings_join_repeat_and_compare_exactly() {
        let same = |left: &str, right: &str| {
            with(
                "zonk_compare",
                "c",
                r#""OP":"equal""#,
                &[("A", left), ("B", right)],
            )
        };
        let lowercase = with("zonk_lowercase", "l", "", &[("TEXT", &text("t", "Yes"))]);
        assert_eq!(
            written(&[
                log_value(&with(
                    "zonk_join",
                    "j",
                    "",
                    &[("A", &text("a", "ice")), ("B", &text("b", "cream"))]
                )),
                log_value(&with(
                    "zonk_string_times",
                    "x",
                    "",
                    &[("TEXT", &text("t", "ha")), ("TIMES", &num(3.0))]
                )),
                log_value(&same(&text("a", "Yes"), &text("b", "yes"))),
                log_value(&same(&lowercase, &text("b", "yes"))),
                log_value(&with(
                    "zonk_contains",
                    "c",
                    "",
                    &[
                        ("TEXT", &text("t", "butterfly")),
                        ("PART", &text("p", "fly"))
                    ]
                )),
                log_value(&with(
                    "zonk_length",
                    "l",
                    "",
                    &[("TEXT", &text("t", "héllo"))]
                )),
                log_value(&two("zonk_compare", "not_equal", 1.0, 2.0)),
                log_value(&with(
                    "zonk_compare",
                    "c",
                    r#""OP":"less""#,
                    &[("A", &text("a", "apple")), ("B", &text("b", "banana"))]
                )),
            ]),
            [
                "icecream", "hahaha", "false", "true", "true", "5", "true", "true"
            ]
        );
    }

    #[test]
    fn blocks_turn_one_type_into_another() {
        let sum = with(
            "zonk_math",
            "s",
            r#""OP":"plus""#,
            &[("A", &num(0.1)), ("B", &num(0.2))],
        );
        let as_number = with("zonk_as_number", "a", "", &[("TEXT", &text("t", " 42 "))]);
        let yes = block("zonk_boolean", "y", r#""BOOL":"true""#, "");
        assert_eq!(
            written(&[
                log_value(&with(
                    "zonk_math",
                    "m",
                    r#""OP":"plus""#,
                    &[("A", &as_number), ("B", &num(1.0))]
                )),
                log_value(&with(
                    "zonk_is_number",
                    "i",
                    "",
                    &[("TEXT", &text("t", "4x"))]
                )),
                log_value(&with("zonk_number_as_string", "w", "", &[("NUMBER", &sum)])),
                log_value(&with(
                    "zonk_format",
                    "f",
                    "",
                    &[("NUMBER", &num(2.675)), ("PLACES", &num(2.0))]
                )),
                log_value(&with("zonk_boolean_as_string", "b", "", &[("VALUE", &yes)])),
            ]),
            ["43", "false", "0.30000000000000004", "2.68", "true"]
        );
    }

    #[test]
    fn a_string_that_isnt_a_number_stops_only_that_script() {
        let as_number = with("zonk_as_number", "a", "", &[("TEXT", &text("t", "4x"))]);
        let mut bench = Bench::new(&[
            when_started(&[log_value(&as_number), log("never")]),
            when_started(&[wait(0.1), log("still going")]),
        ]);
        assert_eq!(bench.until(1_000), Next::Finished);
        assert_eq!(bench.problems(), ["0 a not_a_number"]);
        assert_eq!(bench.lines(), ["still going"]);
    }

    #[test]
    fn a_string_too_long_to_hold_stops_the_script() {
        let huge = with(
            "zonk_string_times",
            "x",
            "",
            &[("TEXT", &text("t", "ha")), ("TIMES", &num(1e9))],
        );
        let mut bench = Bench::new(&[when_started(&[log_value(&huge), log("never")])]);
        assert_eq!(bench.until(1_000), Next::Finished);
        assert_eq!(bench.problems(), ["0 x string_too_long"]);
        assert_eq!(bench.lines(), Vec::<&str>::new());
    }

    #[test]
    fn the_timer_counts_seconds_and_resets() {
        let timer = log_value(&block("zonk_timer", "t", "", ""));
        let reset = block("zonk_reset_timer", "r", "", "");
        assert_eq!(
            written(&[wait(1.5), timer.clone(), reset, wait(0.2512), timer]),
            ["1.5", "0.25"]
        );
    }

    #[test]
    fn dividing_by_zero_stops_only_that_script() {
        let divide = log_value(&two("zonk_math", "divide", 1.0, 0.0));
        let mut bench = Bench::new(&[
            when_started(&[divide, log("never")]),
            when_started(&[wait(0.1), log("still going")]),
        ]);
        assert_eq!(bench.until(1_000), Next::Finished);
        assert_eq!(bench.problems(), ["0 two divided_by_zero"]);
        assert_eq!(bench.lines(), ["still going"]);
    }

    #[test]
    fn a_message_restarts_a_script_that_is_running() {
        let mut bench = Bench::new(&[
            when_started(&[broadcast("go"), wait(0.2), broadcast("go")]),
            when_received("go", &[log("top"), wait(0.3), log("end")]),
        ]);
        bench.until(2_000);
        assert_eq!(bench.lines(), ["top", "top", "end"]);
        assert_eq!(bench.reports.last().unwrap().0, 500);
    }

    #[test]
    fn broadcast_and_wait_waits_for_every_script() {
        let mut bench = Bench::new(&[
            when_started(&[broadcast_wait("go"), log("done")]),
            when_received("go", &[wait(0.1)]),
            when_received("go", &[wait(0.3)]),
        ]);
        assert_eq!(bench.until(1_000), Next::Finished);
        assert_eq!(bench.reports, [(300, Report::Wrote("done".into()))]);
    }

    #[test]
    fn broadcast_and_wait_ends_if_the_script_is_restarted_or_missing() {
        let mut bench = Bench::new(&[
            when_started(&[broadcast_wait("go"), log("let go")]),
            when_started(&[wait(0.1), broadcast("go")]),
            when_received("go", &[wait(5.0)]),
            when_started(&[broadcast_wait("nobody"), log("no one")]),
        ]);
        bench.until(1_000);
        assert_eq!(bench.lines(), ["no one", "let go"]);
        assert_eq!(bench.reports[1].0, 100);
    }

    #[test]
    fn songs_stay_in_time_across_broadcast_and_wait() {
        let mut bench = Bench::new(&[
            when_started(&[broadcast_wait("verse"), note("C5", 0.5)]),
            when_received("verse", &[note("A4", 0.5)]),
        ]);
        for now in [0, 475, 520, 1_000] {
            bench.devices.now = Duration::from_millis(now);
            bench.run.advance(bench.devices.now, &mut bench.devices);
        }
        // The second note began 20 ms late but still ends on the beat, after its short silence.
        assert_eq!(
            bench.devices.told,
            ["0 D5 440", "475 D5 quiet", "520 D5 523", "1000 D5 quiet"]
        );
    }

    #[test]
    fn a_script_that_messages_itself_starts_once_each_tick() {
        for send in [broadcast("go"), broadcast_wait("go")] {
            let mut bench = Bench::new(&[
                when_started(&[broadcast("go")]),
                when_received("go", &[change("n", 1.0), send, log("never")]),
                when_started(&[wait(1.0), log_value(&variable("n"))]),
            ]);
            bench.until(1_000);
            assert_eq!(bench.lines(), ["100"]);
        }
    }

    #[test]
    fn stop_this_others_and_all() {
        let mut bench = Bench::new(&[when_started(&[log("a"), stop("this"), log("never")])]);
        assert_eq!(bench.until(1_000), Next::Finished);
        assert_eq!(bench.lines(), ["a"]);

        let mut bench = Bench::new(&[
            when_started(&[wait(0.1), stop("others"), log("me")]),
            when_started(&[note("A4", 5.0), log("never")]),
        ]);
        assert_eq!(bench.until(10_000), Next::Finished);
        assert_eq!(bench.devices.told, ["0 D5 440", "100 D5 quiet"]);
        assert_eq!(bench.lines(), ["me"]);

        let mut bench = Bench::new(&[
            when_started(&[light("on"), wait(0.1), stop("all"), log("never")]),
            when_started(&[around("zonk_forever", &[wait(1.0)])]),
        ]);
        assert_eq!(bench.until(10_000), Next::Finished);
        assert_eq!(bench.lines(), Vec::<&str>::new());
    }

    #[test]
    fn a_press_starts_a_script_once() {
        let mut bench = Bench::new(&[when_pressed(&[log("pressed")])]);
        bench.set("D16", Ok(Reading::On(false)));
        bench.until(50);
        bench.set("D16", Ok(Reading::On(true)));
        bench.until(500);
        assert_eq!(bench.lines(), ["pressed"]);
        bench.set("D16", Ok(Reading::On(false)));
        bench.until(600);
        bench.set("D16", Ok(Reading::On(true)));
        assert!(
            matches!(bench.until(700), Next::At(_)),
            "it waits for more presses"
        );
        assert_eq!(bench.lines(), ["pressed", "pressed"]);
    }

    #[test]
    fn a_button_held_at_the_start_must_be_let_go_first() {
        let mut bench = Bench::new(&[when_pressed(&[log("pressed")])]);
        bench.set("D16", Ok(Reading::On(true)));
        bench.until(100);
        assert_eq!(bench.lines(), Vec::<&str>::new());
        bench.set("D16", Ok(Reading::On(false)));
        bench.until(200);
        bench.set("D16", Ok(Reading::On(true)));
        bench.until(300);
        assert_eq!(bench.lines(), ["pressed"]);
    }

    #[test]
    fn a_press_while_its_script_runs_is_ignored() {
        let mut bench = Bench::new(&[when_pressed(&[log("top"), wait(0.5), log("end")])]);
        for (now, on) in [
            (50, false),
            (100, true),
            (200, false),
            (300, true),
            (2_000, false),
        ] {
            bench.set("D16", Ok(Reading::On(on)));
            bench.until(now);
        }
        assert_eq!(bench.lines(), ["top", "end"]);
    }

    #[test]
    fn coming_closer_happens_once_until_it_moves_away_again() {
        let mut bench = Bench::new(&[when_closer(
            20.0,
            &[change("n", 1.0), log_value(&variable("n"))],
        )]);
        let mut now = 0;
        for (cm, count) in [
            (30.0, 0),
            (20.0, 0),
            (19.9, 1),
            (21.9, 1),
            (19.0, 1),
            (22.0, 1),
            (19.0, 2),
        ] {
            bench.set("D22", Ok(Reading::Distance(cm)));
            now += 100;
            bench.until(now);
            assert_eq!(bench.lines().len(), count, "at {cm} cm");
        }
    }

    #[test]
    fn a_level_reads_as_a_whole_number_once_the_sensor_is_ready() {
        let mut bench = Bench::new(&[when_started(&[log_value(&light_level())])]);
        bench.until(100);
        assert!(bench.lines().is_empty(), "it waits for the first reading");
        bench.set("A0", Ok(Reading::Level(41.6)));
        assert_eq!(bench.until(200), Next::Finished);
        assert_eq!(bench.lines(), ["42"]);
    }

    fn air(kind: &str, fields: &str) -> String {
        let fields = format!(r#""SOCKET":"D5"{fields}"#);
        block(&format!("mod:air:{kind}"), kind, &fields, "")
    }

    #[test]
    fn temperature_has_one_decimal_in_either_scale_and_humidity_is_whole() {
        let mut bench = Bench::new(&[when_started(&[
            log_value(&air("temperature", r#","SCALE":"C""#)),
            log_value(&air("temperature", r#","SCALE":"F""#)),
            log_value(&air("humidity", "")),
        ])]);
        bench.until(100);
        assert!(bench.lines().is_empty(), "it waits for the first reading");
        let reading = Reading::Air {
            celsius: 21.44,
            humidity: 45.6,
        };
        bench.set("D5", Ok(reading));
        assert_eq!(bench.until(200), Next::Finished);
        assert_eq!(bench.lines(), ["21.4", "70.6", "46"]);
    }

    #[test]
    fn a_lost_temperature_sensor_stops_its_script_and_brings_it_back() {
        let mut bench = Bench::new(&[when_started(&[log_value(&air("humidity", ""))])]);
        let lost = ZonkError::from(HardwareError::ClimateNoAnswer {
            socket: "D5".into(),
            misses: 5,
        });
        bench.set("D5", Err(lost));
        bench.until(300);
        assert_eq!(bench.problems(), ["0 humidity climate_no_answer"]);
        let reading = Reading::Air {
            celsius: -3.0,
            humidity: 80.0,
        };
        bench.set("D5", Ok(reading));
        assert_eq!(bench.until(600), Next::Finished);
        assert_eq!(bench.lines(), ["80"]);
        assert!(
            bench
                .reports
                .iter()
                .any(|(_, report)| *report == Report::SensorBack(DeviceId::new(0)))
        );
    }

    #[test]
    fn a_screen_shows_any_type_and_keeps_the_project_running_until_stopped() {
        let text = block("zonk_text", "t", r#""TEXT":"Hi""#, "");
        let truth = block("zonk_boolean", "y", r#""BOOL":"true""#, "");
        let mut bench = Bench::new(&[when_started(&[
            show(1, &text),
            show(2, &block("zonk_number", "n", r#""NUM":2.5"#, "")),
            show(2, &truth),
        ])]);
        assert!(matches!(bench.until(100), Next::KeepingOn));
        assert_eq!(
            bench.devices.told,
            ["0 I2C line 1 Hi", "0 I2C line 2 2.5", "0 I2C line 2 true"]
        );
    }

    #[test]
    fn clearing_the_screen_lets_the_project_end() {
        let text = block("zonk_text", "t", r#""TEXT":"Bye""#, "");
        let mut bench = Bench::new(&[when_started(&[show(1, &text), clear_screen()])]);
        assert_eq!(bench.until(100), Next::Finished);
        assert_eq!(bench.devices.told, ["0 I2C line 1 Bye", "0 I2C clear"]);
    }

    #[test]
    fn screen_colors_are_whole_numbers_from_0_to_255() {
        let mut bench = Bench::new(&[when_started(&[
            screen_color(0.0, 127.6, 255.0),
            screen_color(-20.0, 300.0, 12.4),
        ])]);
        assert!(matches!(bench.until(100), Next::KeepingOn));
        assert_eq!(
            bench.devices.told,
            ["0 I2C color 0 128 255", "0 I2C color 0 255 12"]
        );
    }

    #[test]
    fn a_servo_turns_from_0_to_180_degrees_and_keeps_the_project_running() {
        let angle = |degrees: f64| block("zonk_number", "n", &format!(r#""NUM":{degrees}"#), "");
        let mut bench = Bench::new(&[when_started(&[
            turn_servo(&angle(90.0)),
            turn_servo(&angle(-30.0)),
            turn_servo(&angle(400.0)),
            turn_servo(&angle(12.5)),
        ])]);
        assert!(matches!(bench.until(100), Next::KeepingOn));
        assert_eq!(
            bench.devices.told,
            [
                "0 PWM 90.0 degrees",
                "0 PWM 0.0 degrees",
                "0 PWM 180.0 degrees",
                "0 PWM 12.5 degrees"
            ]
        );
    }

    #[test]
    fn a_servos_angle_is_the_one_it_was_last_told_and_unknown_before_that() {
        let angle = block("mod:servo:angle", "where", r#""SOCKET":"PWM""#, "");
        let number = |degrees: f64| block("zonk_number", "n", &format!(r#""NUM":{degrees}"#), "");
        let mut bench = Bench::new(&[when_started(&[
            turn_servo(&number(30.0)),
            log_value(&angle),
            turn_servo(&number(500.0)),
            log_value(&angle),
            turn_servo(&number(12.34)),
            log_value(&angle),
        ])]);
        assert!(matches!(bench.until(100), Next::KeepingOn));
        assert_eq!(bench.lines(), ["30", "180", "12.3"]);

        let mut early = Bench::new(&[when_started(&[log_value(&angle), log("never")])]);
        assert_eq!(early.until(100), Next::Finished);
        assert_eq!(early.problems(), ["0 where servo_angle_unknown"]);
        assert_eq!(early.lines(), Vec::<&str>::new());
    }

    #[test]
    fn a_servo_angle_past_an_end_says_where_it_went_once_for_each_block() {
        let number = |degrees: f64| block("zonk_number", "n", &format!(r#""NUM":{degrees}"#), "");
        let mut bench = Bench::new(&[when_started(&[
            turn_servo(&number(90.0)),
            turn_servo(&number(180.0)),
            turn_servo(&number(0.0)),
            repeat(3.0, &[turn_servo(&number(270.0))]),
            turn_servo(&number(-45.5)),
            turn_servo(&number(-45.5)),
        ])]);
        assert!(matches!(bench.until(100), Next::KeepingOn));
        assert_eq!(
            bench.printed(),
            [
                "The servo turns from 0 to 180 degrees, so it went to 180 instead of 270.",
                "The servo turns from 0 to 180 degrees, so it went to 0 instead of -45.5.",
                "The servo turns from 0 to 180 degrees, so it went to 0 instead of -45.5.",
            ]
        );
        assert!(bench.problems().is_empty());
    }

    #[test]
    fn going_above_happens_once_until_the_level_drops_back() {
        let mut bench = Bench::new(&[when_light(true, 50.0, &[log("bright")])]);
        let mut now = 0;
        for (level, count) in [
            (40.0, 0),
            (50.0, 0),
            (50.5, 1),
            (48.5, 1),
            (60.0, 1),
            (48.0, 1),
            (51.0, 2),
        ] {
            bench.set("A0", Ok(Reading::Level(level)));
            now += 100;
            bench.until(now);
            assert_eq!(bench.lines().len(), count, "at {level}");
        }
    }

    #[test]
    fn going_below_happens_once_until_the_level_rises_back() {
        let mut bench = Bench::new(&[when_light(false, 30.0, &[log("dark")])]);
        let mut now = 0;
        for (level, count) in [
            (20.0, 0),
            (35.0, 0),
            (29.5, 1),
            (31.5, 1),
            (10.0, 1),
            (32.0, 1),
            (29.0, 2),
        ] {
            bench.set("A0", Ok(Reading::Level(level)));
            now += 100;
            bench.until(now);
            assert_eq!(bench.lines().len(), count, "at {level}");
        }
    }

    #[test]
    fn a_level_event_at_the_ends_can_still_happen_again() {
        let mut bench = Bench::new(&[
            when_light(true, 0.0, &[log("above")]),
            when_light(false, 100.0, &[log("below")]),
        ]);
        for (now, level) in [(100, 0.0), (200, 100.0), (300, 0.0), (400, 100.0)] {
            bench.set("A0", Ok(Reading::Level(level)));
            bench.until(now);
        }
        assert_eq!(bench.lines(), ["above", "below", "above"]);
    }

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
    fn a_reading_of_the_wrong_kind_stops_the_script_rather_than_being_converted() {
        let mut bench = Bench::new(&[when_started(&[log_value(&light_level()), log("after")])]);
        bench.set("A0", Ok(Reading::On(true)));
        bench.until(200);
        assert!(bench.lines().is_empty(), "{:?}", bench.lines());
        let problems = bench.problems();
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].ends_with(" internal"), "{problems:?}");
    }

    #[test]
    fn an_event_given_the_wrong_kind_of_reading_says_so_once_and_waits_for_a_good_one() {
        let mut bench = Bench::new(&[when_light(true, 50.0, &[log("bright")])]);
        for now in [100, 200, 300] {
            bench.set("A0", Ok(Reading::On(true)));
            bench.until(now);
        }
        let problems = bench.problems();
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].ends_with(" internal"), "{problems:?}");
        assert!(bench.lines().is_empty());
        for (now, level) in [(400, 10.0), (500, 90.0)] {
            bench.set("A0", Ok(Reading::Level(level)));
            bench.until(now);
        }
        assert_eq!(bench.lines(), ["bright"]);
    }

    #[test]
    fn a_lost_level_sensor_is_reported_and_its_event_works_again() {
        let mut bench = Bench::new(&[when_light(true, 50.0, &[log("bright")])]);
        let lost = ZonkError::from(HardwareError::BusUnavailable {
            detail: "the analog chip doesn't answer".into(),
        });
        bench.set("A0", Err(lost));
        bench.until(300);
        assert_eq!(bench.problems().len(), 1, "{:?}", bench.problems());
        for (now, level) in [(400, 10.0), (500, 90.0)] {
            bench.set("A0", Ok(Reading::Level(level)));
            bench.until(now);
        }
        assert_eq!(bench.lines(), ["bright"]);
        assert!(
            bench
                .reports
                .iter()
                .any(|(_, report)| *report == Report::SensorBack(DeviceId::new(0)))
        );
    }

    #[test]
    fn something_already_close_at_the_start_must_move_away_first() {
        let mut bench = Bench::new(&[when_closer(20.0, &[log("close")])]);
        for (now, cm, count) in [(100, 10.0, 0), (200, 25.0, 0), (300, 10.0, 1)] {
            bench.set("D22", Ok(Reading::Distance(cm)));
            bench.until(now);
            assert_eq!(bench.lines().len(), count);
        }
    }

    #[test]
    fn the_furthest_limit_can_happen_again() {
        let mut bench = Bench::new(&[when_closer(350.0, &[log("close")])]);
        for (now, cm) in [(100, 350.0), (200, 340.0), (300, 350.0), (400, 340.0)] {
            bench.set("D22", Ok(Reading::Distance(cm)));
            bench.until(now);
        }
        assert_eq!(bench.lines(), ["close", "close"]);
    }

    #[test]
    fn distance_reads_in_either_unit_and_waits_for_the_first_reading() {
        let mut bench = Bench::new(&[when_started(&[
            log_value(&distance("cm")),
            log_value(&distance("in")),
        ])]);
        bench.until(100);
        assert!(bench.lines().is_empty());
        bench.set("D22", Ok(Reading::Distance(204.127_224)));
        assert_eq!(bench.until(200), Next::Finished);
        assert_eq!(bench.lines(), ["204.1", "80.4"]);
    }

    #[test]
    fn a_lost_sensor_stops_its_script_and_brings_it_back() {
        let mut bench = Bench::new(&[
            when_started(&[log("top"), log_value(&distance("cm")), log("end")]),
            when_started(&[wait(0.2), log("other")]),
        ]);
        bench.set("D22", Err(no_echo()));
        assert!(matches!(bench.until(500), Next::At(_)));
        assert_eq!(bench.problems(), ["0 distance sensor_no_echo"]);
        assert_eq!(bench.lines(), ["top", "other"]);
        bench.set("D22", Ok(Reading::Distance(5.0)));
        assert_eq!(bench.until(1_000), Next::Finished);
        assert_eq!(bench.lines(), ["top", "other", "top", "5", "end"]);
        assert!(
            bench
                .reports
                .contains(&(510, Report::SensorBack(DeviceId::new(0))))
        );
    }

    #[test]
    fn a_lost_sensor_event_is_reported_once_and_works_again() {
        let mut bench = Bench::new(&[when_closer(20.0, &[log("close")])]);
        for (now, reading) in [
            (100, Ok(Reading::Distance(30.0))),
            (200, Err(no_echo())),
            (300, Ok(Reading::NotReady)),
            (400, Ok(Reading::Distance(10.0))),
            (500, Ok(Reading::Distance(30.0))),
            (600, Ok(Reading::Distance(10.0))),
        ] {
            bench.set("D22", reading);
            bench.until(now);
        }
        assert_eq!(bench.problems(), ["110 closer sensor_no_echo"]);
        assert_eq!(
            bench.lines(),
            ["close"],
            "not for being close when it came back"
        );
        let back = bench
            .reports
            .iter()
            .filter(|(_, report)| *report == Report::SensorBack(DeviceId::new(0)));
        assert_eq!(back.count(), 1);
    }

    #[test]
    fn wait_until_looks_again_each_tick() {
        let pressed = block("mod:led_button:is_pressed", "is", r#""SOCKET":"D16""#, "");
        let until = block("zonk_wait_until", "until", "", &slot("CONDITION", &pressed));
        let mut bench = Bench::new(&[when_started(&[until, log("go")])]);
        bench.set("D16", Ok(Reading::On(false)));
        bench.until(1_000);
        assert!((100..=102).contains(&bench.turns), "{} turns", bench.turns);
        bench.set("D16", Ok(Reading::On(true)));
        assert_eq!(bench.until(1_100), Next::Finished);
        assert_eq!(bench.reports[0].0, 1_010);
    }

    #[test]
    fn repeat_until_stops_when_it_is_true() {
        let inputs = format!("{},{}", slot("A", &variable("n")), number("B", 3.0));
        let enough = block("zonk_compare", "c", r#""OP":"equal""#, &inputs);
        let inputs = format!(
            "{},{}",
            slot("CONDITION", &enough),
            slot("DO", &change("n", 1.0))
        );
        let until = block("zonk_repeat_until", "u", "", &inputs);
        assert_eq!(written(&[until, log_value(&variable("n"))]), ["3"]);
    }

    #[test]
    fn repeat_while_goes_on_while_it_is_true_and_checks_first() {
        let below = |limit: f64| {
            let inputs = format!("{},{}", slot("A", &variable("n")), number("B", limit));
            block("zonk_compare", "c", r#""OP":"less""#, &inputs)
        };
        let repeat = |limit: f64| {
            let inputs = format!(
                "{},{}",
                slot("CONDITION", &below(limit)),
                slot("DO", &with_next(&change("n", 1.0), &[log("pass")])),
            );
            block("zonk_repeat_while_until", "w", r#""MODE":"while""#, &inputs)
        };
        assert_eq!(
            written(&[repeat(3.0), log_value(&variable("n"))]),
            ["pass", "pass", "pass", "3"]
        );
        // False from the start, it never runs what is inside.
        assert_eq!(written(&[repeat(0.0), log_value(&variable("n"))]), ["0"]);
    }

    #[test]
    fn stop_this_loop_leaves_only_the_closest_loop() {
        let stop = block("zonk_stop", "stop", r#""WHAT":"loop""#, "");
        // The inner repeat ends at once each time; the outer one still counts its own passes.
        let inner = repeat(5.0, &[log("in"), stop.clone(), log("never")]);
        let outer = repeat(2.0, &[inner, log("out")]);
        assert_eq!(
            written(&[outer, log("done")]),
            ["in", "out", "in", "out", "done"]
        );
        // A forever ends, and the blocks under it run.
        let forever = around("zonk_forever", &[change("n", 1.0), stop]);
        assert_eq!(written(&[forever, log_value(&variable("n"))]), ["1"]);
    }

    #[test]
    fn notes_have_a_short_silence_and_the_newest_sound_wins() {
        let mut bench = Bench::new(&[when_started(&[
            note("A4", 0.5),
            note("A4", 0.1),
            note("A4", 0.0),
        ])]);
        assert_eq!(bench.until(5_000), Next::Finished);
        assert_eq!(
            bench.devices.told,
            ["0 D5 440", "475 D5 quiet", "500 D5 440", "580 D5 quiet"]
        );

        let mut bench = Bench::new(&[
            when_started(&[note("A4", 0.5)]),
            when_started(&[wait(0.2), note("A5", 0.5)]),
        ]);
        bench.until(5_000);
        assert_eq!(
            bench.devices.told,
            ["0 D5 440", "200 D5 880", "675 D5 quiet"]
        );
    }

    #[test]
    fn a_note_does_not_end_a_tone_that_replaced_it() {
        let start = block(
            "mod:buzzer:start",
            "start",
            r#""SOCKET":"D5""#,
            &number("HZ", 9_999.0),
        );
        let mut bench = Bench::new(&[
            when_started(&[note("A4", 0.5)]),
            when_started(&[wait(0.1), start, wait(1.0), buzzer("stop", "")]),
        ]);
        assert_eq!(bench.until(5_000), Next::Finished);
        assert_eq!(
            bench.devices.told,
            ["0 D5 440", "100 D5 5000", "1100 D5 quiet"]
        );
    }

    #[test]
    fn a_restarted_script_ends_its_own_note() {
        let mut bench = Bench::new(&[
            when_started(&[broadcast("go"), wait(0.1), broadcast("go")]),
            when_received("go", &[wait(0.05), note("A4", 1.0)]),
        ]);
        bench.until(120);
        assert_eq!(bench.devices.told, ["50 D5 440", "100 D5 quiet"]);
    }

    #[test]
    fn tunes_follow_the_tempo_and_join_without_a_gap() {
        let tempo = |beats| block("zonk_set_tempo", "tempo", "", &number("TEMPO", beats));
        let play = buzzer("play_tune", r#","TUNE":"t""#);
        let text = project(&[when_started(&[
            play.clone(),
            tempo(240.0),
            play,
            log("end"),
        ])]);
        let tunes = r#"{"zonk_tunes":[{"id":"t","name":"verse","notes":"A4:1 R:1 A5:0.5"}],"#;
        let mut bench = Bench::from_text(&text.replacen('{', tunes, 1));
        assert_eq!(bench.until(5_000), Next::Finished);
        assert_eq!(
            bench.devices.told,
            [
                "0 D5 440",
                "475 D5 quiet",
                "1000 D5 880",
                "1225 D5 quiet",
                "1250 D5 440",
                "1475 D5 quiet",
                "1750 D5 880",
                "1850 D5 quiet"
            ]
        );
        assert_eq!(bench.reports[0].0, 1_875);
    }

    #[test]
    fn morse_code_flashes_and_sounds_in_time() {
        let dot = block("zonk_set_morse_dot", "dot", "", &number("SECONDS", 0.1));
        let flash = block(
            "mod:led_button:flash_morse",
            "f",
            r#""SOCKET":"D16","CODE":".-""#,
            "",
        );
        let mut bench = Bench::new(&[when_started(&[dot, flash, log("end")])]);
        assert_eq!(bench.until(5_000), Next::Finished);
        assert_eq!(
            bench.devices.told,
            ["0 D16 on", "100 D16 off", "200 D16 on", "500 D16 off"]
        );
        assert_eq!(bench.reports[0].0, 1_200);

        let mut bench = Bench::new(&[when_started(&[buzzer("play_morse", r#","CODE":".""#)])]);
        bench.until(5_000);
        assert_eq!(bench.devices.told, ["0 D5 600", "150 D5 quiet"]);
    }

    #[test]
    fn values_out_of_range_are_moved_to_the_nearest_allowed_one() {
        // Each block with a huge and a tiny number, and when the light after it comes on.
        let flash = block(
            "mod:led_button:flash_morse",
            "f",
            r#""SOCKET":"D16","CODE":".""#,
            "",
        );
        let tune = buzzer("play_tune", r#","TUNE":"t""#);
        let tempo = |beats| block("zonk_set_tempo", "tempo", "", &number("TEMPO", beats));
        let dot = |seconds| block("zonk_set_morse_dot", "dot", "", &number("SECONDS", seconds));
        for (blocks, done) in [
            (vec![note("A4", 1e300)], 60_000),
            (vec![note("A4", -1.0)], 0),
            (vec![wait(1e300)], 86_400_000),
            (vec![tempo(1e9), tune.clone()], 120),
            (vec![tempo(0.0), tune], 3_000),
            (vec![dot(99.0), flash.clone()], 8_000),
            (vec![dot(0.0), flash], 400),
        ] {
            let mut stack = blocks;
            stack.push(log("done"));
            let text = project(&[when_started(&stack)]);
            let tunes = r#"{"zonk_tunes":[{"id":"t","name":"one beat","notes":"A4:1"}],"#;
            let mut bench = Bench::from_text(&text.replacen('{', tunes, 1));
            assert_eq!(bench.until(90_000_000), Next::Finished);
            assert_eq!(
                bench.reports,
                [(done, Report::Wrote("done".into()))],
                "{text}"
            );
        }
        for (hz, told) in [(1e300, "0 D5 5000"), (-3.0, "0 D5 20")] {
            let start = block(
                "mod:buzzer:start",
                "start",
                r#""SOCKET":"D5""#,
                &number("HZ", hz),
            );
            let mut bench = Bench::new(&[when_started(&[start])]);
            assert_eq!(bench.until(1_000), Next::KeepingOn);
            assert_eq!(bench.devices.told, [told]);
        }
    }

    #[test]
    fn loops_with_no_waiting_in_them_still_rest_until_the_next_tick() {
        for busy in [wait(0.0), wait(-1.0), note("A4", 0.0)] {
            let mut bench = Bench::new(&[
                when_started(&[around("zonk_forever", &[busy])]),
                when_started(&[around("zonk_forever", &[wait(0.003)])]),
                when_started(&[around("zonk_forever", &[change("n", 1.0)])]),
            ]);
            bench.until(1_000);
            assert!(bench.turns <= 101, "{} turns", bench.turns);
        }
    }

    #[test]
    fn broadcast_and_wait_ends_when_the_other_script_has_a_problem() {
        let mut bench = Bench::new(&[
            when_started(&[broadcast_wait("go"), log("after")]),
            when_received("go", &[note("A4", 0.5)]),
        ]);
        bench.until(100);
        bench.devices.broken = true;
        bench.until(1_000);
        assert_eq!(bench.problems(), ["475 note pin_failed"]);
        assert_eq!(bench.lines(), ["after"]);
    }

    #[test]
    fn the_same_problem_is_reported_once_a_second() {
        let divide = log_value(&two("zonk_math", "divide", 1.0, 0.0));
        let mut bench = Bench::new(&[
            when_started(&[around("zonk_forever", &[broadcast("go")])]),
            when_received("go", &[divide]),
        ]);
        bench.until(2_500);
        let name = "two divided_by_zero";
        assert_eq!(
            bench.problems(),
            [
                format!("0 {name}"),
                format!("1000 {name}"),
                format!("2000 {name}")
            ]
        );
    }

    #[test]
    fn a_message_nobody_receives_keeps_the_beat() {
        let mut bench = Bench::new(&[when_started(&[repeat(
            3.0,
            &[note("A4", 0.25), broadcast_wait("nobody")],
        )])]);
        let (mut now, mut due) = (Duration::ZERO, Vec::new());
        while let Next::At(next) = bench.run.advance(now, &mut bench.devices) {
            due.push(next.as_millis());
            now = next + Duration::from_millis(3);
        }
        assert_eq!(due, [225, 250, 475, 500, 725, 750]);
    }

    #[test]
    fn stop_works_in_the_middle_of_a_tune() {
        let play = buzzer("play_morse", r#","CODE":"---""#);
        let mut bench = Bench::new(&[when_started(&[around("zonk_forever", &[play])])]);
        bench.until(200);
        bench.run.stop(&mut bench.devices).unwrap();
        assert_eq!(bench.devices.told.last().unwrap(), "0 all safe");
        assert_eq!(
            bench
                .run
                .advance(Duration::from_secs(1), &mut bench.devices),
            Next::Finished
        );
    }

    #[test]
    fn a_broken_output_stops_the_script_that_used_it() {
        let mut bench = Bench::new(&[
            when_started(&[light("on"), log("never")]),
            when_started(&[log("fine")]),
        ]);
        bench.devices.broken = true;
        assert_eq!(
            bench.until(1_000),
            Next::Finished,
            "nothing is on, so it doesn't wait for Stop"
        );
        assert_eq!(bench.problems(), ["0 light pin_failed"]);
        assert_eq!(bench.lines(), ["fine"]);
    }

    #[test]
    fn a_sound_that_cannot_be_ended_is_reported() {
        let mut bench = Bench::new(&[when_started(&[note("A4", 0.5), log("never")])]);
        bench.until(100);
        bench.devices.broken = true;
        bench.until(1_000);
        assert_eq!(bench.problems(), ["475 note pin_failed"]);
        assert!(bench.lines().is_empty());
        let mut bench = Bench::new(&[
            when_started(&[note("A4", 0.5)]),
            when_started(&[wait(0.1), stop("others")]),
        ]);
        bench.until(50);
        bench.devices.broken = true;
        bench.until(1_000);
        assert_eq!(bench.problems(), ["100 note pin_failed"]);
    }

    #[test]
    fn tight_loops_share_each_tick_fairly() {
        let names: Vec<String> = (0..10).map(|place| format!("v{place}")).collect();
        let mut stacks: Vec<String> = names
            .iter()
            .map(|name| when_started(&[around("zonk_forever", &[change(name, 1.0)])]))
            .collect();
        let report = names
            .iter()
            .map(|name| log_value(&variable(name)))
            .collect::<Vec<_>>();
        stacks.push(with_next(&when_started(&[wait(1.0)]), &[]));
        let mut last = vec![wait(1.0)];
        last.extend(report);
        stacks.push(when_started(&last));
        let mut bench = Bench::new(&stacks);
        bench.until(1_000);
        assert!(bench.turns <= 102, "once each tick, not {}", bench.turns);
        let counts: Vec<f64> = bench
            .lines()
            .iter()
            .map(|line| line.parse().unwrap())
            .collect();
        assert_eq!(counts.len(), 10);
        let (least, most) = counts.iter().fold((f64::MAX, 0.0), |(least, most), count| {
            (count.min(least), count.max(most))
        });
        assert!(least > 5_000.0 && most - least <= 100.0, "{counts:?}");
    }

    #[test]
    fn a_wait_ends_on_time_beside_many_busy_loops() {
        let mut stacks = vec![when_started(&[around("zonk_forever", &[change("n", 1.0)])]); 199];
        stacks.push(when_started(&[wait(0.5), log("on time")]));
        let mut bench = Bench::new(&stacks);
        bench.until(600);
        assert_eq!(bench.reports[0], (500, Report::Wrote("on time".into())));
    }

    #[test]
    fn print_goes_to_the_console_and_log_goes_to_the_log() {
        let mut bench = Bench::new(&[when_started(&[print("for you"), log("for later")])]);
        bench.until(1_000);
        assert_eq!(bench.printed(), ["for you"]);
        assert_eq!(bench.lines(), ["for later"]);
    }

    #[test]
    fn too_many_prints_in_a_second_are_left_out() {
        let mut bench = Bench::new(&[when_started(&[around(
            "zonk_forever",
            &[print("x"), wait(0.01)],
        )])]);
        bench.until(1_995);
        assert_eq!(bench.printed().len(), 100, "50 a second");
        let skipped = bench
            .reports
            .iter()
            .filter(|(_, report)| *report == Report::PrintsSkipped);
        assert_eq!(skipped.count(), 2);
        assert!(bench.lines().is_empty(), "nothing goes in the log");
        let mut long = Bench::new(&[when_started(&[print(&"é".repeat(300))])]);
        long.until(100);
        assert_eq!(long.printed()[0].chars().count(), 200);
    }

    #[test]
    fn too_many_lines_in_a_second_are_left_out() {
        let mut bench = Bench::new(&[when_started(&[around(
            "zonk_forever",
            &[log("x"), wait(0.05)],
        )])]);
        bench.until(1_990);
        assert_eq!(bench.lines().len(), 20);
        let skipped = bench
            .reports
            .iter()
            .filter(|(_, report)| *report == Report::LinesSkipped);
        assert_eq!(skipped.count(), 2);
        let long = written(&[log(&"é".repeat(300))]);
        assert_eq!(long[0].chars().count(), 200);
    }

    /// A project that goes step by step from the start.
    fn stepping(stacks: &[String]) -> Bench {
        let mut bench = Bench::new(stacks);
        bench.run.step();
        bench
    }

    fn named(kind: &str, id: &str, inputs: &str) -> String {
        block(kind, id, "", inputs)
    }

    /// Presses Step until the project ends. Gives the block that was next each time.
    fn blocks_in_order(bench: &mut Bench, most: usize) -> Vec<String> {
        let mut order = Vec::new();
        for _ in 0..most {
            if bench.until(60_000) != Next::Paused {
                break;
            }
            order.push(bench.run.next_block().unwrap());
            bench.run.step();
        }
        order
    }

    #[test]
    fn step_by_step_one_block_runs_at_a_time() {
        let mut bench = stepping(&[when_started(&[light("on"), log("hi"), light("off")])]);
        assert_eq!(bench.until(0), Next::Paused);
        assert!(bench.run.is_stepping());
        assert_eq!(bench.run.next_block().as_deref(), Some("light"));
        assert!(bench.devices.told.is_empty());
        // Being asked again changes nothing. Only a step does.
        assert_eq!(bench.until(0), Next::Paused);
        bench.run.step();
        assert_eq!(bench.until(0), Next::Paused);
        assert_eq!(bench.devices.told, ["0 D16 on"]);
        assert_eq!(bench.run.next_block().as_deref(), Some("log"));
        assert!(bench.lines().is_empty());
        // The block that is done was busy. The one that comes next isn't yet.
        assert_eq!(bench.run.busy_blocks(), ["light".to_owned()].into());
        assert!(bench.run.busy_blocks().is_empty());
        bench.run.step();
        assert_eq!(bench.until(0), Next::Paused);
        assert_eq!(bench.lines(), ["hi"]);
        bench.run.step();
        assert_eq!(bench.until(0), Next::Finished);
        assert_eq!(bench.run.next_block(), None);
    }

    #[test]
    fn a_step_does_a_whole_wait_and_time_stands_still_between_steps() {
        let reset = named("zonk_reset_timer", "reset", "");
        let timer = named("zonk_timer", "time", "");
        let blocks = [reset, wait(1.0), log_value(&timer), note("A4", 0.5)];
        let mut bench = stepping(&[when_started(&blocks)]);
        bench.until(0);
        bench.run.step();
        assert_eq!(bench.until(5_000), Next::Paused);
        bench.run.busy_blocks();
        bench.run.step();
        // While the block goes on, time does too, and nothing else is next.
        assert_eq!(bench.until(500), Next::At(Duration::from_secs(1)));
        assert_eq!(bench.run.next_block(), None);
        assert_eq!(
            bench.run.busy_blocks(),
            ["n", "wait"].map(String::from).into()
        );
        assert_eq!(bench.run.busy_blocks(), ["wait".to_owned()].into());
        // A press too early does nothing.
        bench.run.step();
        assert_eq!(bench.until(60_000), Next::Paused);
        assert_eq!(bench.run.next_block().as_deref(), Some("log"));
        bench.run.step();
        assert_eq!(bench.until(60_000), Next::Paused);
        assert_eq!(bench.lines(), ["1"]);
        bench.run.step();
        assert_eq!(bench.until(60_000), Next::Finished);
        assert_eq!(bench.devices.told, ["1000 D5 440", "1475 D5 quiet"]);
    }

    #[test]
    fn loops_are_next_once_before_each_pass() {
        let again = |kind: &str, inputs: &str| {
            let inputs = format!("{inputs}{}", slot("DO", &log("x")));
            named(kind, "loop", &inputs)
        };
        let twice = again("zonk_repeat", &format!("{},", number("TIMES", 2.0)));
        let mut bench = stepping(&[when_started(&[twice])]);
        assert_eq!(
            blocks_in_order(&mut bench, 9),
            ["loop", "log", "loop", "log", "loop"]
        );
        assert_eq!(bench.lines(), ["x", "x"]);

        let mut bench = stepping(&[when_started(&[again("zonk_forever", "")])]);
        assert_eq!(
            blocks_in_order(&mut bench, 5),
            ["loop", "log", "loop", "log", "loop"]
        );

        let mut bench = stepping(&[when_started(&[again("zonk_repeat_until", "")])]);
        assert_eq!(
            blocks_in_order(&mut bench, 4),
            ["loop", "log", "loop", "log"]
        );

        // Even an empty one, which would never get anywhere.
        let mut bench = stepping(&[when_started(&[named("zonk_forever", "loop", "")])]);
        assert_eq!(blocks_in_order(&mut bench, 3), ["loop", "loop", "loop"]);
    }

    #[test]
    fn only_the_blocks_that_run_are_stepped_through() {
        let inputs = format!("{},{}", slot("DO", &log("yes")), slot("ELSE", &light("on")));
        let choice = named("zonk_if_else", "choice", &inputs);
        let mut bench = stepping(&[when_started(&[choice])]);
        assert_eq!(blocks_in_order(&mut bench, 9), ["choice", "light"]);
    }

    #[test]
    fn stacks_take_turns_as_they_do_without_pausing() {
        let mut bench = stepping(&[
            when_started(&[log("a1"), log("a2"), wait(5.0), log("a3")]),
            when_started(&[log("b1"), log("b2")]),
        ]);
        let mut said = Vec::new();
        for _ in 0..3 {
            assert_eq!(bench.until(0), Next::Paused);
            said.push(bench.run.next_block().unwrap());
            bench.run.step();
        }
        assert_eq!(said, ["log", "log", "wait"]);
        // While the first stack waits, the other one can be stepped through.
        bench.until(1_000);
        assert_eq!(bench.run.next_block().as_deref(), Some("log"));
        bench.step_at(1_000);
        bench.until(1_000);
        bench.step_at(2_000);
        assert_eq!(bench.until(2_000), Next::At(Duration::from_secs(5)));
        assert_eq!(bench.lines(), ["a1", "a2", "b1", "b2"]);
        assert_eq!(bench.until(60_000), Next::Paused);
        bench.run.step();
        assert_eq!(bench.until(60_000), Next::Finished);
        assert_eq!(bench.lines().last(), Some(&"a3"));
    }

    #[test]
    fn broadcast_and_wait_is_done_when_the_other_stack_is() {
        let mut bench = stepping(&[
            when_started(&[broadcast_wait("go"), log("after")]),
            when_received("go", &[log("during")]),
        ]);
        assert_eq!(blocks_in_order(&mut bench, 9), ["send", "log", "log"]);
        assert_eq!(bench.lines(), ["during", "after"]);
    }

    #[test]
    fn a_press_is_noticed_while_paused() {
        let mut bench = stepping(&[
            when_started(&[log("started")]),
            when_pressed(&[log("pressed")]),
        ]);
        bench.set("D16", Ok(Reading::On(false)));
        assert_eq!(bench.until(0), Next::Paused);
        bench.set("D16", Ok(Reading::On(true)));
        bench.until(0);
        bench.set("D16", Ok(Reading::On(false)));
        assert_eq!(bench.until(0), Next::Paused);
        bench.run.step();
        assert_eq!(bench.until(0), Next::Paused);
        bench.run.step();
        bench.until(100);
        assert_eq!(bench.lines(), ["started", "pressed"]);
        // With nothing to step through, it waits for the next press.
        assert_eq!(bench.run.next_block(), None);
    }

    #[test]
    fn a_block_that_looks_at_a_sensor_again_stays_one_step() {
        let pressed = block("mod:led_button:is_pressed", "is", r#""SOCKET":"D16""#, "");
        let until = named("zonk_wait_until", "until", &slot("CONDITION", &pressed));
        let mut bench = stepping(&[when_started(&[until, log_value(&pressed)])]);
        bench.until(0);
        bench.run.step();
        // First the sensor isn't ready, then the button isn't pressed.
        assert!(matches!(bench.until(100), Next::At(_)));
        bench.set("D16", Ok(Reading::On(false)));
        assert!(matches!(bench.until(200), Next::At(_)));
        assert_eq!(bench.run.next_block(), None);
        bench.set("D16", Ok(Reading::On(true)));
        assert_eq!(bench.until(300), Next::Paused);
        assert_eq!(bench.run.next_block().as_deref(), Some("log"));
    }

    #[test]
    fn many_steps_at_one_moment_dont_use_up_the_limits() {
        let inputs = format!("{},{}", number("TIMES", 800.0), slot("DO", &log("x")));
        let many = named("zonk_repeat", "loop", &inputs);
        let mut bench = stepping(&[when_started(&[many])]);
        assert_eq!(blocks_in_order(&mut bench, 5_000).len(), 1_601);
        assert_eq!(bench.lines().len(), 800);
    }

    #[test]
    fn a_running_project_can_be_paused_and_keep_going() {
        let blocks = [wait(1.0), log("one"), log("two"), log("three")];
        let mut bench = Bench::new(&[when_started(&blocks)]);
        bench.until(500);
        assert!(!bench.run.is_stepping());
        bench.run.step();
        assert_eq!(bench.until(60_000), Next::Paused);
        assert!(bench.lines().is_empty());
        bench.run.step();
        assert_eq!(bench.until(60_000), Next::Paused);
        assert_eq!(bench.lines(), ["one"]);
        bench.run.keep_going();
        assert!(!bench.run.is_stepping());
        assert_eq!(bench.until(60_000), Next::Finished);
        assert_eq!(bench.lines(), ["one", "two", "three"]);
    }

    /// A project whose variable `c` is called "count".
    fn with_count(stacks: &[String]) -> Bench {
        let variables = r#"[{"id":"c","name":"count","type":"Number"}]"#;
        let stacks = stacks.join(",");
        Bench::from_text(&format!(
            r#"{{"variables":{variables},"blocks":{{"blocks":[{stacks}]}}}}"#
        ))
    }

    fn breakpoints(blocks: &[&str]) -> BTreeSet<String> {
        blocks.iter().map(|&block| block.to_owned()).collect()
    }

    #[test]
    fn a_breakpoint_pauses_every_stack_and_continue_goes_to_the_next_one() {
        let inputs = format!("{},{}", number("TIMES", 3.0), slot("DO", &change("c", 1.0)));
        let three = named("zonk_repeat", "loop", &inputs);
        let mut bench = with_count(&[
            when_started(&[three, log("done")]),
            when_received("never", &[log("no")]),
            when_started(&[wait(5.0), log("late")]),
        ]);
        bench.run.set_breakpoints(breakpoints(&["change"]));
        assert_eq!(bench.until(1_000), Next::Paused);
        let inside = bench.run.inside();
        assert!(inside.paused);
        assert_eq!(inside.next_block.as_deref(), Some("change"));
        assert_eq!(inside.variables, [("count".into(), Value::Number(0.0))]);
        let doing: Vec<_> = inside.stacks.iter().map(|stack| stack.doing).collect();
        assert_eq!(
            doing,
            [Doing::Paused, Doing::NotRunning, Doing::Paused],
            "a stack that started at the same moment pauses before its first block"
        );
        assert_eq!(inside.stacks[0].top, "top");
        assert_eq!(inside.stacks[0].block.as_deref(), Some("change"));
        assert_eq!(inside.stacks[1].block, None);
        assert_eq!(inside.stacks[2].block.as_deref(), Some("wait"));
        assert_eq!(
            inside.timer,
            Duration::ZERO,
            "time stands still while paused"
        );
        // The waiting stack finishes its block, then pauses too.
        for count in [1.0, 2.0] {
            bench.run.keep_going();
            assert_eq!(bench.until(60_000), Next::Paused);
            let inside = bench.run.inside();
            assert_eq!(inside.variables[0].1, Value::Number(count));
            assert_eq!(inside.stacks[0].doing, Doing::Paused);
            assert_eq!(inside.stacks[0].block.as_deref(), Some("change"));
        }
        // Without breakpoints, it runs to the end.
        bench.run.set_breakpoints(BTreeSet::new());
        bench.run.keep_going();
        assert_eq!(bench.until(60_000), Next::Finished);
        assert_eq!(bench.lines(), ["late", "done"]);
        assert!(!bench.run.inside().paused);
    }

    #[test]
    fn pause_and_step_work_with_a_breakpoint_and_the_inside_says_what_each_stack_waits_for() {
        let mut bench = Bench::new(&[
            when_started(&[note("A4", 2.0), log("after")]),
            when_started(&[broadcast_wait("go"), log("sent")]),
            when_received("go", &[wait(1.0)]),
            when_started(&[wait(0.5), log("half")]),
        ]);
        bench.until(500);
        let doing: Vec<_> = bench
            .run
            .inside()
            .stacks
            .iter()
            .map(|stack| stack.doing)
            .collect();
        assert_eq!(
            doing,
            [
                Doing::Sound(Duration::from_millis(1_500)),
                Doing::WaitingForStacks,
                Doing::Waiting(Duration::from_millis(500)),
                Doing::NotRunning
            ]
        );
        assert_eq!(bench.run.inside().timer, Duration::from_millis(500));
        bench.run.pause();
        bench.run.pause();
        assert_eq!(bench.until(60_000), Next::Paused);
        assert_eq!(bench.run.inside().next_block.as_deref(), Some("log"));
        bench.run.set_breakpoints(breakpoints(&["log"]));
        bench.run.step();
        assert_eq!(
            bench.until(60_000),
            Next::Paused,
            "the other stack is still paused"
        );
        assert_eq!(bench.lines().len(), 2);
        // A breakpoint on the block a stack is paused at doesn't hold it there.
        bench.run.keep_going();
        assert_eq!(bench.until(60_000), Next::Finished);
        assert_eq!(bench.lines().len(), 3);
    }

    #[test]
    fn a_breakpoint_on_an_event_block_pauses_its_stack_each_time_it_starts() {
        let mut bench = Bench::new(&[
            when_started(&[broadcast("go"), wait(1.0), broadcast("go")]),
            when_received("go", &[log("got")]),
        ]);
        bench.run.set_breakpoints(breakpoints(&["received"]));
        for got in [0, 1] {
            assert_eq!(bench.until(60_000), Next::Paused);
            let inside = bench.run.inside();
            assert_eq!(inside.stacks[1].doing, Doing::Paused);
            assert_eq!(inside.stacks[1].block.as_deref(), Some("received"));
            assert_eq!(bench.lines().len(), got, "nothing below it has run");
            bench.run.keep_going();
        }
        assert_eq!(bench.until(60_000), Next::Finished);
        assert_eq!(bench.lines(), ["got", "got"]);
        // A stack with nothing under its event block pauses too.
        let mut empty = Bench::new(&[when_started(&[])]);
        empty.run.set_breakpoints(breakpoints(&["top"]));
        assert_eq!(empty.until(0), Next::Paused);
        assert_eq!(empty.run.next_block().as_deref(), Some("top"));
        empty.run.keep_going();
        assert_eq!(empty.until(0), Next::Finished);
    }

    /// Logs 1 + 2 × 3, from blocks named `sum` and `times`.
    fn sum() -> String {
        let times = block(
            "zonk_math",
            "times",
            r#""OP":"times""#,
            &format!("{},{}", number("A", 2.0), number("B", 3.0)),
        );
        let inputs = format!("{},{}", number("A", 1.0), slot("B", &times));
        log_value(&block("zonk_math", "sum", r#""OP":"plus""#, &inputs))
    }

    #[test]
    fn a_breakpoint_on_a_value_block_pauses_before_it_is_worked_out() {
        for (breakpoint, shown) in [("times", "times"), ("sum", "sum"), ("log", "log")] {
            let mut bench = Bench::new(&[when_started(&[sum()])]);
            bench.run.set_breakpoints(breakpoints(&[breakpoint]));
            assert_eq!(bench.until(0), Next::Paused, "{breakpoint}");
            let inside = bench.run.inside();
            assert_eq!(inside.next_block.as_deref(), Some(shown));
            assert_eq!(inside.stacks[0].block.as_deref(), Some(shown));
            assert!(bench.lines().is_empty());
            bench.run.keep_going();
            assert_eq!(bench.until(0), Next::Finished);
            assert_eq!(bench.lines(), ["7"]);
        }
    }

    #[test]
    fn blocks_that_begin_together_each_hold_a_breakpoint_from_the_outside_in() {
        // The event block, the log block, the sum and its 1 all begin with the same step.
        let mut bench = Bench::new(&[when_started(&[sum()])]);
        bench
            .run
            .set_breakpoints(breakpoints(&["top", "log", "sum", "times"]));
        let mut order = Vec::new();
        while bench.until(0) == Next::Paused {
            order.push(bench.run.next_block().unwrap());
            bench.run.keep_going();
        }
        assert_eq!(order, ["top", "log", "sum", "times"]);
        assert_eq!(bench.lines(), ["7"]);
        // Step from the event block stops at the block under it, then at the breakpoint inside.
        let mut bench = stepping(&[when_started(&[sum()])]);
        bench.run.set_breakpoints(breakpoints(&["top", "sum"]));
        assert_eq!(blocks_in_order(&mut bench, 9), ["top", "log", "sum"]);
    }

    #[test]
    fn step_stops_only_at_blocks_in_a_stack_unless_a_value_block_is_a_breakpoint() {
        let mut bench = stepping(&[when_started(&[sum(), log("after")])]);
        assert_eq!(blocks_in_order(&mut bench, 9), ["log", "log"]);
        let mut bench = stepping(&[when_started(&[sum(), log("after")])]);
        bench.run.set_breakpoints(breakpoints(&["times"]));
        assert_eq!(blocks_in_order(&mut bench, 9), ["log", "times", "log"]);
        assert_eq!(bench.lines(), ["7", "after"]);
    }

    #[test]
    fn a_breakpoint_on_a_loop_condition_pauses_on_every_pass() {
        let count = block("variables_get", "count", r#""VAR":{"id":"c"}"#, "");
        let inputs = format!("{},{}", slot("A", &count), number("B", 1.0));
        let more = block("zonk_compare", "more", r#""OP":"more""#, &inputs);
        let inputs = format!(
            "{},{}",
            slot("CONDITION", &more),
            slot("DO", &change("c", 1.0))
        );
        let until = named("zonk_repeat_until", "until", &inputs);
        let mut bench = with_count(&[when_started(&[until])]);
        bench.run.set_breakpoints(breakpoints(&["more"]));
        let mut seen = Vec::new();
        while bench.until(60_000) == Next::Paused {
            seen.push(bench.run.inside().variables[0].1.clone());
            bench.run.keep_going();
        }
        assert_eq!(seen, [0.0, 1.0, 2.0].map(Value::Number));
    }

    #[test]
    fn a_breakpoint_in_a_wait_until_pauses_only_its_first_look() {
        // "wait until count > 1 + 0" looks again at every tick until another stack changes count.
        let count = block("variables_get", "count", r#""VAR":{"id":"c"}"#, "");
        let inputs = format!("{},{}", number("A", 1.0), number("B", 0.0));
        let limit = block("zonk_math", "limit", r#""OP":"plus""#, &inputs);
        let inputs = format!("{},{}", slot("A", &count), slot("B", &limit));
        let more = block("zonk_compare", "more", r#""OP":"more""#, &inputs);
        let until = named("zonk_wait_until", "until", &slot("CONDITION", &more));
        for breakpoint in ["until", "more", "limit"] {
            let mut bench = with_count(&[
                when_started(&[until.clone(), log("done")]),
                when_started(&[wait(0.5), change("c", 2.0)]),
            ]);
            bench.run.set_breakpoints(breakpoints(&[breakpoint]));
            let mut pauses = 0;
            while bench.until(60_000) == Next::Paused && pauses < 10 {
                pauses += 1;
                bench.run.keep_going();
            }
            assert_eq!(pauses, 1, "{breakpoint}");
            assert_eq!(bench.lines(), ["done"]);
        }
    }

    fn slow(bench: &mut Bench, seconds: f64) {
        bench.run.set_slow(Some(Duration::from_secs_f64(seconds)));
    }

    #[test]
    fn slow_motion_waits_before_each_block_and_shows_the_block_it_waits_to_do() {
        let mut bench = Bench::new(&[when_started(&[light("on"), log("hi"), light("off")])]);
        slow(&mut bench, 0.5);
        bench.until(499);
        assert!(
            bench.devices.told.is_empty(),
            "it waits before the first block"
        );
        let inside = bench.run.inside();
        assert_eq!(inside.slow, Some(Duration::from_millis(500)));
        assert_eq!(inside.stacks[0].doing, Doing::Running);
        assert_eq!(inside.stacks[0].block.as_deref(), Some("light"));
        assert_eq!(bench.run.busy_blocks(), ["light".to_owned()].into());
        assert_eq!(bench.until(60_000), Next::Finished);
        assert_eq!(bench.devices.told, ["500 D16 on", "1500 D16 off"]);
        assert_eq!(bench.lines(), ["hi"]);
    }

    #[test]
    fn slow_motion_keeps_waits_whole_and_a_loop_waits_on_every_round() {
        let inputs = format!("{},{}", number("TIMES", 2.0), slot("DO", &light("on")));
        let twice = named("zonk_repeat", "loop", &inputs);
        let mut bench = Bench::new(&[when_started(&[wait(1.0), twice])]);
        slow(&mut bench, 0.25);
        assert_eq!(bench.until(60_000), Next::KeepingOn);
        // 0.25 before the wait, 1 for the wait, 0.25 before the loop, then 0.25 before the light
        // and before the loop's next round, each time.
        assert_eq!(bench.devices.told, ["1750 D16 on", "2250 D16 on"]);
    }

    #[test]
    fn slow_motion_can_change_while_it_runs_and_has_limits() {
        let mut bench = Bench::new(&[when_started(&[light("on"), light("off")])]);
        slow(&mut bench, 10.0);
        assert_eq!(bench.run.inside().slow, Some(Duration::from_secs(2)));
        slow(&mut bench, 0.01);
        assert_eq!(bench.run.inside().slow, Some(Duration::from_millis(100)));
        slow(&mut bench, 2.0);
        bench.until(1_000);
        // Turned off part way through a wait before a block, it goes on at once.
        bench.run.set_slow(None);
        bench.wake_at(1_000);
        assert_eq!(bench.run.inside().slow, None);
        bench.until(60_000);
        assert_eq!(bench.devices.told, ["1000 D16 on", "1000 D16 off"]);
    }

    #[test]
    fn breakpoints_pause_slow_motion_and_step_does_not_wait() {
        let mut bench = Bench::new(&[when_started(&[light("on"), log("hi"), light("off")])]);
        slow(&mut bench, 0.5);
        bench.run.set_breakpoints(breakpoints(&["log"]));
        assert_eq!(bench.until(60_000), Next::Paused);
        assert_eq!(bench.devices.told, ["500 D16 on"]);
        assert_eq!(bench.run.next_block().as_deref(), Some("log"));
        // It paused after its wait before the block, so the block runs as soon as it goes on.
        bench.run.step();
        assert_eq!(bench.until(60_000), Next::Paused);
        assert_eq!(bench.lines(), ["hi"]);
        bench.run.step();
        assert_eq!(bench.until(60_000), Next::Finished);
        assert_eq!(bench.devices.told[1], "1000 D16 off", "Step doesn't wait");
    }

    #[test]
    fn slow_motion_waits_once_before_a_wait_until_not_at_every_look() {
        let count = block("variables_get", "count", r#""VAR":{"id":"c"}"#, "");
        let inputs = format!("{},{}", slot("A", &count), number("B", 0.0));
        let more = block("zonk_compare", "more", r#""OP":"more""#, &inputs);
        let until = named("zonk_wait_until", "until", &slot("CONDITION", &more));
        let mut bench = with_count(&[
            when_started(&[until, light("on")]),
            when_started(&[wait(1.0), change("c", 1.0)]),
        ]);
        slow(&mut bench, 2.0);
        // The count changes at 5 s: 2 before the wait, 1 for it, 2 before the change. Looking
        // again at every tick, the first stack sees it then, and waits 2 before the light.
        bench.until(60_000);
        let on = bench.devices.told[0].split(' ').next().unwrap();
        let on: u64 = on.parse().unwrap();
        assert!((7_000..7_100).contains(&on), "{on}");
    }

    #[test]
    fn a_problem_while_stepping_stops_only_its_stack() {
        let inputs = format!("{},{}", number("A", 1.0), number("B", 0.0));
        let sum = block("zonk_math", "sum", r#""OP":"divide""#, &inputs);
        let mut bench = stepping(&[
            when_started(&[log_value(&sum), log("never")]),
            when_started(&[light("on")]),
        ]);
        assert_eq!(blocks_in_order(&mut bench, 9), ["log", "light"]);
        assert_eq!(bench.problems(), ["0 sum divided_by_zero"]);
        bench.run.stop(&mut bench.devices).unwrap();
        assert_eq!(bench.run.next_block(), None);
    }
}
