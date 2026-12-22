//! What all scripts of one project share, and the devices they act on.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    time::Duration,
};

use zonk_errors::{Internal, ZonkError};

use crate::{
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

/// What an output should do.
#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    /// Turns on or off.
    Light(bool),
    /// Makes a tone, in hertz, until told otherwise.
    Tone(f64),
    /// Makes no sound.
    Silence,
    /// Shows text on a screen's line, counted from 1.
    Show {
        /// The line.
        line: u8,
        /// What to show.
        text: String,
    },
    /// Sets a screen's backlight color: red, green and blue, each from 0 to 255.
    ScreenColor(u8, u8, u8),
    /// Clears a screen and turns its color backlight off.
    ClearScreen,
    /// Turns a servo to an angle from 0 to 180 degrees, and holds it there.
    Angle(f64),
    /// Lets a servo go limp.
    Relax,
}

/// What a sensor says.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reading {
    /// It hasn't answered for the first time yet.
    NotReady,
    /// On or pressed.
    On(bool),
    /// A distance in centimeters.
    Distance(f64),
    /// A level from 0 to 100, such as light or moisture.
    Level(f64),
    /// A temperature and humidity.
    Air {
        /// Degrees Celsius.
        celsius: f64,
        /// Relative humidity, from 0 to 100 percent.
        humidity: f64,
    },
}

/// A part gave a kind of reading that its block or event can't use, such as on or off for a
/// level. The program was made for the part, so this is a bug, and nothing is converted.
pub(crate) fn wrong_reading(
    device: DeviceId,
    reading: Reading,
    wanted: &dyn fmt::Debug,
) -> ZonkError {
    Internal {
        detail: format!("device {device} gave {reading:?} for {wanted:?}"),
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

#[derive(Debug)]
pub(crate) struct World {
    pub(crate) now: Duration,
    pub(crate) tick: u128,
    pub(crate) steps_left: u32,
    pub(crate) variables: Vec<Value>,
    pub(crate) timer_start: Duration,
    pub(crate) beats_per_minute: f64,
    pub(crate) morse_dot: f64,
    pub(crate) random: Random,
    pub(crate) reports: Vec<Report>,
    /// Which steps were taken since someone last asked.
    pub(crate) taken: Vec<bool>,
    /// Whether scripts wait before each block until they are told to do it.
    pub(crate) stepping: bool,
    /// The blocks to pause before, even when not going step by step.
    pub(crate) breakpoints: BTreeSet<String>,
    /// In slow motion, how long each stack waits before each block in it.
    pub(crate) slow: Option<Duration>,
    /// The angle each servo was last told in this run. A servo can't say where its arm is.
    pub(crate) angles: BTreeMap<DeviceId, f64>,
    /// The "turn servo" steps that have said, in this run, that their angle was past an end.
    pub(crate) servo_ends_said: BTreeSet<usize>,
    /// How many questions have been asked, so they are answered in order.
    pub(crate) asked: u64,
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
            angles: BTreeMap::new(),
            servo_ends_said: BTreeSet::new(),
            asked: 0,
            on: BTreeMap::new(),
            uses: 0,
            lines: Allowance::new(LINES_PER_SECOND),
            prints: Allowance::new(PRINTS_PER_SECOND),
            problems_second: 0,
            problems: BTreeSet::new(),
        }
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
    pub(crate) fn turn_on(
        &mut self,
        devices: &mut dyn Devices,
        device: DeviceId,
        act: Act,
    ) -> Result<Use, ZonkError> {
        let off = match act {
            Act::Light(_) => Act::Light(false),
            Act::Tone(_) | Act::Silence => Act::Silence,
            Act::Show { .. } | Act::ScreenColor(..) | Act::ClearScreen => Act::ClearScreen,
            Act::Angle(_) | Act::Relax => Act::Relax,
        };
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
