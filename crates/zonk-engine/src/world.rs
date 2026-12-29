//! What all scripts of one project share, and the devices they act on.

use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    fmt,
    time::Duration,
};

use zonk_errors::{Internal, ZonkError};

use crate::{
    catalog::Field,
    list::List,
    program::{DeviceId, Problem},
    random::Random,
    value::Value,
};

/// Time is divided into ticks. Sensors are looked at, and the step limit starts again, each tick.
pub(crate) const TICK: Duration = Duration::from_millis(10);
const STEPS_PER_TICK: u32 = 2_000;
/// The most letters in a line of the log or the console, and in a question or an answer.
pub(crate) const LONGEST_LINE: usize = 200;
const LINES_PER_SECOND: u32 = 10;
/// Printing isn't saved on the SD card, so it may be faster than the log.
const PRINTS_PER_SECOND: u32 = 50;
/// The shortest and longest wait before each block in slow motion.
const SLOW_LEAST: Duration = Duration::from_millis(100);
const SLOW_MOST: Duration = Duration::from_secs(2);

/// What an output should do: one of the commands its driver declares, with its values.
#[derive(Debug, Clone, PartialEq)]
pub struct Act {
    /// The command, by the name its driver gives it, such as `turn`.
    pub command: Cow<'static, str>,
    /// Its values, in order, each of the type the command takes.
    pub values: Vec<Value>,
}

impl Act {
    /// A command with these values. The name is a `&'static str` for a command written in
    /// Rust, or the name its driver declared, which costs nothing to copy when it is built in.
    #[must_use]
    pub fn new(command: impl Into<Cow<'static, str>>, values: Vec<Value>) -> Self {
        Self {
            command: command.into(),
            values,
        }
    }

    /// The number in this place.
    ///
    /// # Errors
    ///
    /// A mistake inside Zonk if there isn't one, as the engine sends what the command takes.
    pub fn number(&self, place: usize) -> Result<f64, ZonkError> {
        match self.values.get(place) {
            Some(&Value::Number(number)) => Ok(number),
            _ => Err(self.missing("number", place)),
        }
    }

    /// The boolean in this place.
    ///
    /// # Errors
    ///
    /// A mistake inside Zonk if there isn't one.
    pub fn truth(&self, place: usize) -> Result<bool, ZonkError> {
        match self.values.get(place) {
            Some(&Value::Boolean(truth)) => Ok(truth),
            _ => Err(self.missing("boolean", place)),
        }
    }

    /// The string in this place.
    ///
    /// # Errors
    ///
    /// A mistake inside Zonk if there isn't one.
    pub fn text(&self, place: usize) -> Result<&str, ZonkError> {
        match self.values.get(place) {
            Some(Value::String(text)) => Ok(text),
            _ => Err(self.missing("string", place)),
        }
    }

    /// The whole number from 0 to 255 in this place, as in a color.
    ///
    /// # Errors
    ///
    /// A mistake inside Zonk if there isn't one.
    pub fn byte(&self, place: usize) -> Result<u8, ZonkError> {
        let number = self.number(place)?;
        // The workspace allows no `as` casts, and there are only 256 to try.
        let byte = (0..=u8::MAX).find(|byte| f64::from(*byte).total_cmp(&number).is_eq());
        byte.ok_or_else(|| self.missing("whole number from 0 to 255", place))
    }

    /// The red, green and blue of the color in this place and the two after it, in that order.
    ///
    /// # Errors
    ///
    /// A mistake inside Zonk if they aren't whole numbers from 0 to 255.
    pub fn color(&self, place: usize) -> Result<[u8; 3], ZonkError> {
        let red = self.byte(place)?;
        let green = self.byte(place.saturating_add(1))?;
        let blue = self.byte(place.saturating_add(2))?;
        Ok([red, green, blue])
    }

    fn missing(&self, kind: &str, place: usize) -> ZonkError {
        Internal {
            detail: format!(
                "{} has no {kind} in place {place}: {:?}",
                self.command, self.values
            ),
        }
        .into()
    }
}

/// What a sensor says.
#[derive(Debug, Clone, PartialEq)]
pub enum Reading {
    /// It hasn't answered for the first time yet.
    NotReady,
    /// What it reads, in the order its driver declares its readings.
    Ready(Vec<Value>),
}

impl Reading {
    /// One reading that is true or false, such as whether a button is pressed.
    #[must_use]
    pub fn truth(on: bool) -> Self {
        Self::Ready(vec![Value::Boolean(on)])
    }

    /// One reading that is a number, such as a level.
    #[must_use]
    pub fn number(number: f64) -> Self {
        Self::number_list(&[number])
    }

    /// Readings that are all numbers, such as a temperature and a humidity.
    #[must_use]
    pub fn number_list(numbers: &[f64]) -> Self {
        Self::Ready(
            numbers
                .iter()
                .map(|number| Value::Number(*number))
                .collect(),
        )
    }

    /// One of its readings, if it has it.
    pub(crate) fn get(&self, field: usize) -> Option<&Value> {
        match self {
            Self::NotReady => None,
            Self::Ready(values) => values.get(field),
        }
    }
}

/// A part gave a kind of reading that its block or event can't use, such as on or off for a
/// level. The program was made for the part, so this is a bug, and nothing is converted.
pub(crate) fn wrong_reading(
    device: DeviceId,
    reading: &Reading,
    wanted: &dyn fmt::Debug,
) -> ZonkError {
    Internal {
        detail: format!("device {device} gave {reading:?} for {wanted:?}"),
    }
    .into()
}

/// The program has no variable in this place. It was made with its variables, so this is a bug.
fn no_variable(place: usize) -> ZonkError {
    Internal {
        detail: format!("no variable {place}"),
    }
    .into()
}

/// The things plugged in. A [`DeviceId`] is a place in [`Program::devices`](crate::Program).
pub trait Devices {
    /// Changes an output. Must not wait.
    fn act(&mut self, device: DeviceId, act: Act) -> Result<(), ZonkError>;
    /// The newest reading. Must not wait. A sensor that never gets ready must end in an error.
    fn read(&mut self, device: DeviceId) -> Result<Reading, ZonkError>;
    /// Whether this is something to read, not to change.
    fn is_sensor(&self, device: DeviceId) -> bool;
    /// What a device reads, as its driver declares it, so its readings can be shown.
    fn fields(&self, _device: DeviceId) -> &[Field] {
        &[]
    }
    /// Turns every output off, and waits until that is certain.
    fn all_safe(&mut self) -> Result<(), ZonkError>;
}

/// Something to tell the kid or write in the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Report {
    /// A "log" block, for the log on disk.
    Wrote(String),
    /// Lines were left out, because there were too many in one second.
    LinesSkipped,
    /// A "print" block, for the console. It isn't saved.
    Printed(String),
    /// Printed lines were left out, because there were too many in one second.
    PrintsSkipped,
    /// An answer typed in the console, to show there under its question. A terminal shows it
    /// already.
    Answered(String),
    /// A script stopped, or a sensor event stopped working.
    Problem(Problem),
    /// A lost sensor answers again.
    SensorBack(DeviceId),
}

/// An output that is on, and how to turn it off.
#[derive(Debug, Clone)]
struct Output {
    use_number: u64,
    off: Act,
}

/// A light or sound that a script turned on for a while.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Use {
    device: DeviceId,
    number: u64,
}

#[cfg(test)]
impl Use {
    pub(crate) const fn new(device: DeviceId, number: u64) -> Self {
        Self { device, number }
    }
}

#[derive(Debug)]
pub(crate) struct World {
    now: Duration,
    tick: u128,
    steps_left: u32,
    variables: Vec<Value>,
    timer_start: Duration,
    beats_per_minute: f64,
    morse_dot: f64,
    random: Random,
    reports: Vec<Report>,
    /// Which steps were taken since someone last asked.
    taken: Vec<bool>,
    /// Whether scripts wait before each block until they are told to do it.
    stepping: bool,
    /// The blocks to pause before, even when not going step by step.
    breakpoints: BTreeSet<String>,
    /// In slow motion, how long each stack waits before each block in it.
    slow: Option<Duration>,
    /// The value each part was last sent by each action in this run, such as the angle a servo
    /// was told, for a part that can't say it back.
    sent: BTreeMap<DeviceId, BTreeMap<String, Value>>,
    /// The "turn servo" steps that have said, in this run, that their angle was past an end.
    ends_said: BTreeSet<usize>,
    /// How many questions have been asked, so they are answered in order.
    asked: u64,
    on: BTreeMap<DeviceId, Output>,
    uses: u64,
    lines: Allowance,
    prints: Allowance,
    problems_second: u64,
    /// The blocks and errors already reported in that second.
    problems: BTreeSet<(Option<String>, String)>,
}

impl World {
    pub(crate) fn new(variables: Vec<Value>, steps: usize, seed: u64) -> Self {
        Self {
            now: Duration::ZERO,
            tick: 0,
            steps_left: STEPS_PER_TICK,
            variables,
            timer_start: Duration::ZERO,
            beats_per_minute: 120.0,
            morse_dot: 0.15,
            random: Random::new(seed),
            reports: Vec::new(),
            taken: vec![false; steps],
            stepping: false,
            breakpoints: BTreeSet::new(),
            slow: None,
            sent: BTreeMap::new(),
            ends_said: BTreeSet::new(),
            asked: 0,
            on: BTreeMap::new(),
            uses: 0,
            lines: Allowance::new(LINES_PER_SECOND),
            prints: Allowance::new(PRINTS_PER_SECOND),
            problems_second: 0,
            problems: BTreeSet::new(),
        }
    }

    /// The time since the run began.
    pub(crate) const fn now(&self) -> Duration {
        self.now
    }

    /// Which tick it is: the time since the run began, counted in ticks.
    pub(crate) const fn tick(&self) -> u128 {
        self.tick
    }

    /// How many steps are left in this tick.
    pub(crate) const fn steps_left(&self) -> u32 {
        self.steps_left
    }

    /// Whether scripts wait before each block until they are told to do it.
    pub(crate) const fn is_stepping(&self) -> bool {
        self.stepping
    }

    pub(crate) const fn set_stepping(&mut self, stepping: bool) {
        self.stepping = stepping;
    }

    pub(crate) fn set_breakpoints(&mut self, blocks: BTreeSet<String>) {
        self.breakpoints = blocks;
    }

    pub(crate) fn is_breakpoint(&self, block: &str) -> bool {
        self.breakpoints.contains(block)
    }

    /// In slow motion, how long each stack waits before each block in it.
    pub(crate) const fn slow(&self) -> Option<Duration> {
        self.slow
    }

    /// Runs in slow motion, or at full speed. The wait is kept between a tenth of a second and
    /// two seconds.
    pub(crate) fn set_slow(&mut self, gap: Option<Duration>) {
        self.slow = gap.map(|gap| gap.clamp(SLOW_LEAST, SLOW_MOST));
    }

    /// Notes that a step was taken, for the blocks that light up.
    pub(crate) fn take_step(&mut self, step: usize) {
        if let Some(taken) = self.taken.get_mut(step) {
            *taken = true;
        }
    }

    /// Which steps were taken since the last call.
    pub(crate) fn steps_taken(&mut self) -> Vec<bool> {
        let none = vec![false; self.taken.len()];
        std::mem::replace(&mut self.taken, none)
    }

    /// Every variable's value, in the order the program lists them.
    pub(crate) fn variables(&self) -> &[Value] {
        &self.variables
    }

    pub(crate) fn variable(&self, place: usize) -> Result<Value, ZonkError> {
        let value = self.variables.get(place).cloned();
        value.ok_or_else(|| no_variable(place))
    }

    pub(crate) fn set_variable(&mut self, place: usize, value: Value) -> Result<(), ZonkError> {
        let variable = self.variables.get_mut(place);
        *variable.ok_or_else(|| no_variable(place))? = value;
        Ok(())
    }

    /// A variable's own list, to change in place. The compiler only lets a block that changes a
    /// list name a list variable.
    pub(crate) fn list_mut(&mut self, place: usize) -> Result<&mut List, ZonkError> {
        match self.variables.get_mut(place) {
            Some(Value::List(list)) => Ok(list),
            Some(_) | None => Err(no_variable(place)),
        }
    }

    /// Adds to a variable, the way the "change by" block does.
    pub(crate) fn change_variable(&mut self, place: usize, by: &Value) -> Result<(), ZonkError> {
        let variable = self.variables.get_mut(place);
        let variable = variable.ok_or_else(|| no_variable(place))?;
        *variable = variable.plus(by);
        Ok(())
    }

    /// The time since the timer was last reset, or since the run began.
    pub(crate) const fn timer(&self) -> Duration {
        self.now.saturating_sub(self.timer_start)
    }

    pub(crate) const fn reset_timer(&mut self) {
        self.timer_start = self.now;
    }

    /// Where random numbers come from. It is seeded, so a test can know them.
    pub(crate) const fn random(&mut self) -> &mut Random {
        &mut self.random
    }

    /// Asks a question. Gives its place in line, so questions are answered in order.
    pub(crate) const fn ask(&mut self) -> u64 {
        self.asked = self.asked.saturating_add(1);
        self.asked
    }

    /// Shows an answer typed in the console under its question.
    pub(crate) fn answered(&mut self, text: String) {
        self.reports.push(Report::Answered(text));
    }

    /// What happened since the last call, oldest first.
    pub(crate) fn take_reports(&mut self) -> Vec<Report> {
        std::mem::take(&mut self.reports)
    }

    pub(crate) const fn set_tempo(&mut self, beats_per_minute: f64) {
        self.beats_per_minute = beats_per_minute;
    }

    /// How long this many beats last at the tempo.
    pub(crate) fn beats_last(&self, beats: f64) -> f64 {
        beats * 60.0 / self.beats_per_minute
    }

    pub(crate) const fn set_morse_dot(&mut self, seconds: f64) {
        self.morse_dot = seconds;
    }

    /// How long this many Morse code units last, a dot being one.
    pub(crate) fn units_last(&self, units: u8) -> f64 {
        f64::from(units) * self.morse_dot
    }

    /// Notes the value a part was sent by an action, such as the angle a servo was told.
    /// The name is copied only the first time, so a loop that sends again and again copies
    /// nothing.
    pub(crate) fn sent(&mut self, device: DeviceId, action: &str, value: Value) {
        let sent = self.sent.entry(device).or_default();
        match sent.get_mut(action) {
            Some(last) => *last = value,
            None => {
                sent.insert(action.to_owned(), value);
            }
        }
    }

    /// The value a part was last sent by an action in this run.
    pub(crate) fn last_sent(&self, device: DeviceId, action: &str) -> Option<&Value> {
        self.sent.get(&device)?.get(action)
    }

    /// Whether this step has yet to say, in this run, that a number it sent was past an end of
    /// its range. Asking marks it as said.
    pub(crate) fn first_past_end(&mut self, step: usize) -> bool {
        self.ends_said.insert(step)
    }

    /// Moves the clock. Returns whether a new tick began.
    pub(crate) fn set_time(&mut self, now: Duration) -> bool {
        self.now = self.now.max(now);
        let tick = self.now.as_nanos() / TICK.as_nanos();
        let new = tick != self.tick;
        if new {
            self.tick = tick;
            self.steps_left = STEPS_PER_TICK;
        }
        new
    }

    /// When the next tick begins.
    pub(crate) fn next_tick(&self) -> Duration {
        let into = self.now.as_nanos() % TICK.as_nanos();
        let into = Duration::from_nanos(u64::try_from(into).unwrap_or(0));
        self.now.saturating_sub(into).saturating_add(TICK)
    }

    /// Starts the limits again. Time stands still between blocks when going step by step, so they
    /// would never do that by themselves.
    pub(crate) fn renew_limits(&mut self) {
        self.steps_left = STEPS_PER_TICK;
        self.lines = Allowance::new(LINES_PER_SECOND);
        self.prints = Allowance::new(PRINTS_PER_SECOND);
        self.problems.clear();
    }

    pub(crate) const fn spend(&mut self, steps: u32) {
        self.steps_left = self.steps_left.saturating_sub(steps);
    }

    /// Turns something on. It stays on until it is turned off, replaced or ended.
    /// Sends an output a command, and keeps the one that undoes it for when it is used no more.
    pub(crate) fn turn_on(
        &mut self,
        devices: &mut dyn Devices,
        device: DeviceId,
        act: Act,
        off: Act,
    ) -> Result<Use, ZonkError> {
        devices.act(device, act)?;
        self.uses = self.uses.saturating_add(1);
        let number = self.uses;
        self.on.insert(
            device,
            Output {
                use_number: number,
                off,
            },
        );
        Ok(Use { device, number })
    }

    /// Sends an output the command that undoes it, and forgets that it is on.
    pub(crate) fn turn_off(
        &mut self,
        devices: &mut dyn Devices,
        device: DeviceId,
        off: Act,
    ) -> Result<(), ZonkError> {
        devices.act(device, off)?;
        self.on.remove(&device);
        Ok(())
    }

    /// Ends one use of an output, unless something newer is using it.
    pub(crate) fn end(&mut self, devices: &mut dyn Devices, used: Use) -> Result<(), ZonkError> {
        match self.on.get(&used.device) {
            Some(output) if output.use_number == used.number => {
                let off = output.off.clone();
                self.turn_off(devices, used.device, off)
            }
            _ => Ok(()),
        }
    }

    pub(crate) fn anything_on(&self) -> bool {
        !self.on.is_empty()
    }

    pub(crate) fn all_off(&mut self) {
        self.on.clear();
    }

    /// Reports a problem, but the same one on the same block only once a second.
    pub(crate) fn problem(&mut self, problem: Problem) {
        if self.problems_second != self.now.as_secs() {
            self.problems_second = self.now.as_secs();
            self.problems.clear();
        }
        let seen = (problem.block.clone(), problem.error.to_string());
        if self.problems.insert(seen) {
            self.reports.push(Report::Problem(problem));
        }
    }

    /// Says once that a sensor answers again, even if several scripts use it.
    pub(crate) fn sensor_back(&mut self, device: DeviceId) {
        let report = Report::SensorBack(device);
        if !self.reports.contains(&report) {
            self.reports.push(report);
        }
    }

    /// Keeps a line for the log, up to a few each second.
    pub(crate) fn write(&mut self, text: &str) {
        let report = match self.lines.take(self.now.as_secs()) {
            Allowed::Yes => Report::Wrote(text.chars().take(LONGEST_LINE).collect()),
            Allowed::NoMore => Report::LinesSkipped,
            Allowed::No => return,
        };
        self.reports.push(report);
    }

    /// Prints a line in the console, up to a few dozen each second.
    pub(crate) fn print(&mut self, text: &str) {
        let report = match self.prints.take(self.now.as_secs()) {
            Allowed::Yes => Report::Printed(text.chars().take(LONGEST_LINE).collect()),
            Allowed::NoMore => Report::PrintsSkipped,
            Allowed::No => return,
        };
        self.reports.push(report);
    }

    /// Prints a line that asks a person for an answer, such as a question, always. It isn't
    /// counted with the prints: a stack waits for a person after each one, so these can't flood
    /// the console.
    pub(crate) fn prompt(&mut self, text: &str) {
        let line = text.chars().take(LONGEST_LINE).collect();
        self.reports.push(Report::Printed(line));
    }
}

/// How many of something are allowed each second.
#[derive(Debug, Clone, Copy)]
struct Allowance {
    most: u32,
    second: u64,
    used: u32,
}

enum Allowed {
    Yes,
    /// The first one too many, so that it can be said once that some were left out.
    NoMore,
    No,
}

impl Allowance {
    const fn new(most: u32) -> Self {
        Self {
            most,
            second: 0,
            used: 0,
        }
    }

    fn take(&mut self, second: u64) -> Allowed {
        if self.second != second {
            self.second = second;
            self.used = 0;
        }
        self.used = self.used.saturating_add(1);
        if self.used <= self.most {
            Allowed::Yes
        } else if self.used == self.most.saturating_add(1) {
            Allowed::NoMore
        } else {
            Allowed::No
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::list::{Item, Items};

    fn world() -> World {
        World::new(vec![Value::number(1.0)], 3, 1)
    }

    #[test]
    fn a_driver_takes_each_value_of_its_command_by_its_place_and_type() {
        let act = Act::new(
            "show",
            vec![
                Value::number(2.0),
                Value::String("hi".into()),
                Value::Boolean(true),
                Value::number(255.0),
                Value::number(0.0),
                Value::number(12.0),
            ],
        );
        assert_eq!(act.number(0), Ok(2.0));
        assert_eq!(act.text(1), Ok("hi"));
        assert_eq!(act.truth(2), Ok(true));
        assert_eq!(act.byte(3), Ok(255));
        assert_eq!(act.color(3), Ok([255, 0, 12]));
        let missing = |kind: &str, place: usize| -> Result<(), ZonkError> {
            Err(Internal {
                detail: format!("show has no {kind} in place {place}: {:?}", act.values),
            }
            .into())
        };
        assert_eq!(act.number(1).map(drop), missing("number", 1));
        assert_eq!(act.text(0).map(drop), missing("string", 0));
        assert_eq!(act.truth(9).map(drop), missing("boolean", 9));
        assert_eq!(act.byte(0).map(drop), Ok(()));
        let past = Act::new("color", vec![Value::number(256.0), Value::number(2.5)]);
        let byte = |place: usize| -> Result<(), ZonkError> {
            Err(Internal {
                detail: format!(
                    "color has no whole number from 0 to 255 in place {place}: {:?}",
                    past.values
                ),
            }
            .into())
        };
        assert_eq!(past.byte(0).map(drop), byte(0));
        assert_eq!(past.byte(1).map(drop), byte(1));
        assert_eq!(past.color(0).map(drop), byte(0));
    }

    #[test]
    fn devices_that_declare_no_readings_have_none_to_show() {
        let devices = crate::testing::Pretend::default();
        assert!(devices.fields(DeviceId::new(0)).is_empty());
    }

    #[test]
    fn slow_motion_is_kept_between_a_tenth_of_a_second_and_two_seconds() {
        let mut world = world();
        world.set_slow(Some(Duration::from_millis(5)));
        assert_eq!(world.slow(), Some(SLOW_LEAST));
        world.set_slow(Some(Duration::from_secs(9)));
        assert_eq!(world.slow(), Some(SLOW_MOST));
        world.set_slow(Some(Duration::from_millis(500)));
        assert_eq!(world.slow(), Some(Duration::from_millis(500)));
        world.set_slow(None);
        assert_eq!(world.slow(), None);
    }

    #[test]
    fn steps_taken_are_given_once() {
        let mut world = world();
        world.take_step(1);
        world.take_step(7);
        assert_eq!(world.steps_taken(), [false, true, false]);
        assert_eq!(world.steps_taken(), [false, false, false]);
    }

    #[test]
    fn a_variable_the_program_does_not_have_is_a_bug() {
        let mut world = world();
        world.change_variable(0, &Value::number(2.0)).unwrap();
        assert_eq!(world.variable(0).unwrap(), Value::number(3.0));
        world.set_variable(0, Value::number(5.0)).unwrap();
        assert_eq!(world.variables(), [Value::number(5.0)]);
        for error in [
            world.variable(1).unwrap_err(),
            world.set_variable(1, Value::number(1.0)).unwrap_err(),
            world.change_variable(1, &Value::number(1.0)).unwrap_err(),
        ] {
            assert!(error.to_string().contains("no variable 1"), "{error}");
        }
    }

    #[test]
    fn the_timer_counts_from_its_last_reset() {
        let mut world = world();
        world.set_time(Duration::from_millis(300));
        assert_eq!(world.timer(), Duration::from_millis(300));
        world.reset_timer();
        world.set_time(Duration::from_millis(450));
        assert_eq!(world.timer(), Duration::from_millis(150));
    }

    #[test]
    fn beats_and_morse_units_last_as_long_as_the_settings_say() {
        let mut world = world();
        assert!((world.beats_last(2.0) - 1.0).abs() < f64::EPSILON);
        world.set_tempo(60.0);
        assert!((world.beats_last(2.0) - 2.0).abs() < f64::EPSILON);
        world.set_morse_dot(0.2);
        assert!((world.units_last(3) - 0.6).abs() < 1e-9);
    }

    #[test]
    fn a_servo_remembers_its_angle_and_says_past_an_end_once() {
        let mut world = world();
        let servo = DeviceId::new(2);
        assert_eq!(world.last_sent(servo, "turn"), None);
        world.sent(servo, "turn", Value::Number(45.0));
        assert_eq!(world.last_sent(servo, "turn"), Some(&Value::Number(45.0)));
        world.sent(servo, "turn", Value::Number(90.0));
        assert_eq!(
            world.last_sent(servo, "turn"),
            Some(&Value::Number(90.0)),
            "the newest value takes the place of the last"
        );
        assert_eq!(
            world.last_sent(servo, "spin"),
            None,
            "only what that action sent"
        );
        assert_eq!(world.last_sent(DeviceId::new(3), "turn"), None);
        assert!(world.first_past_end(4));
        assert!(!world.first_past_end(4));
        assert!(world.first_past_end(5));
    }

    #[test]
    fn questions_are_numbered_in_the_order_they_are_asked() {
        let mut world = world();
        assert_eq!(world.ask(), 1);
        assert_eq!(world.ask(), 2);
        world.answered("Sam".into());
        assert_eq!(world.take_reports(), [Report::Answered("Sam".into())]);
        assert!(world.take_reports().is_empty());
    }

    /// Where a list's items are kept in memory, to tell a shared list from a copy.
    fn kept_at(value: &Value) -> Option<*const f64> {
        match value.as_list().map(List::items) {
            Some(Items::Numbers(numbers)) => Some(numbers.as_ptr()),
            _ => None,
        }
    }

    #[test]
    fn reading_a_list_variable_shares_its_items_and_changing_it_leaves_the_copies_alone() {
        let numbers = [Value::number(1.0), Value::number(2.0)];
        let list = Value::List(List::of(Item::Number, &numbers).unwrap());
        let empty = Value::List(List::empty(Item::Number));
        let mut world = World::new(vec![list.clone(), empty], 3, 1);

        let read = world.variable(0).unwrap();
        let kept = kept_at(world.variables().first().unwrap());
        assert!(kept.is_some());
        assert_eq!(kept_at(&read), kept, "reading copies no items");
        world.set_variable(1, read.clone()).unwrap();
        assert_eq!(kept_at(world.variables().get(1).unwrap()), kept);

        world
            .list_mut(0)
            .unwrap()
            .push(&Value::number(3.0))
            .unwrap();
        assert_eq!(read, list, "the value read is as it was");
        assert_eq!(world.variable(1), Ok(list), "the other variable too");
        assert_eq!(world.variable(0).unwrap().to_string(), "[1, 2, 3]");
        let changed = kept_at(world.variables().first().unwrap());
        assert_ne!(changed, kept, "the changed list has its own items");

        // The changed items are the variable's alone, so changing them again copies nothing.
        world.list_mut(0).unwrap().set(0, &Value::number(9.0));
        assert_eq!(kept_at(world.variables().first().unwrap()), changed);
        assert_eq!(world.variable(0).unwrap().to_string(), "[9, 2, 3]");
    }
}
