//! One script while it runs: where it is, and what it is waiting for.

use std::{cmp::Ordering, time::Duration};

use zonk_board::{HIGHEST_HZ, LOWEST_HZ, MOST_DEGREES};
use zonk_errors::{Internal, Problem as _, ZonkError};

use crate::{
    BlockError,
    program::{Comparison, DeviceId, Does, Math, Program, Stop},
    value::Value,
    view::Call,
    world::{Act, Devices, LONGEST_LINE, Reading, Report, Use, World, wrong_reading},
};

/// The most steps in one turn, so other scripts get theirs.
const TURN: u32 = 200;
/// A script later than this counts from now instead of catching up.
const LATEST: Duration = Duration::from_millis(50);
const NOTE_GAP: f64 = 0.025;
const LONGEST_NOTE: f64 = 60.0;
const LONGEST_WAIT: f64 = 86_400.0;
const MORSE_HZ: f64 = 600.0;
/// The slowest and fastest tempo, in beats a minute.
const SLOWEST_TEMPO: f64 = 20.0;
const FASTEST_TEMPO: f64 = 500.0;
/// The shortest and longest Morse dot, in seconds. Shorter ones blur together; longer ones are
/// too slow to read.
const SHORTEST_DOT: f64 = 0.05;
const LONGEST_DOT: f64 = 1.0;
/// The timer gives hundredths of a second, and a servo's angle tenths of a degree.
const HUNDREDTHS: f64 = 100.0;
const TENTHS: f64 = 10.0;
/// The most functions that can run inside each other in one stack.
pub(crate) const DEEPEST: usize = 100;

/// How a turn ended.
#[derive(Debug, PartialEq)]
pub(crate) enum TurnEnd {
    /// It waits, or it is someone else's turn.
    Paused,
    /// The stack ran to its end.
    Finished,
    Broadcast {
        message: usize,
        wait: bool,
    },
    Stop(Stop),
    Failed(ZonkError),
    /// A sensor it needs doesn't answer.
    SensorLost(DeviceId, ZonkError),
}

#[derive(Debug, Default, PartialEq)]
pub(crate) enum Waiting {
    /// For nothing: it can have a turn now.
    #[default]
    No,
    /// For a later tick than this one.
    Tick(u128),
    Until(Duration),
    /// For a note or flash to end. It goes quiet a little before the next one is due.
    Sound {
        used: Option<Use>,
        quiet: Duration,
        due: Duration,
    },
    /// For these runs of other scripts to finish.
    Scripts(Vec<(usize, u64)>),
    /// To be told to do the next block, when going step by step.
    Step,
    /// In slow motion, for the moment before its next block is due.
    Slow(Duration),
    /// For an answer typed in the console. `order` counts questions, so the oldest is answered
    /// first.
    Answer {
        order: u64,
        question: String,
        number: bool,
    },
}

#[derive(Debug, Clone, Copy)]
enum Playing {
    Tune(DeviceId, usize),
    SoundMorse(DeviceId, usize),
    LightMorse(DeviceId, usize),
}

/// A function a script is in: where it goes back to, and its own copy of the inputs.
#[derive(Debug)]
struct Frame {
    function: usize,
    /// The step that went into it. The script goes on after it.
    call_step: usize,
    inputs: Vec<Value>,
    /// How many repeats were counting when it began. A return inside a repeat ends those.
    repeats: usize,
}

#[derive(Debug, Default)]
pub(crate) struct ScriptRun {
    pub(crate) running: bool,
    /// It was asked to start, and hasn't yet.
    pub(crate) start_asked: bool,
    pub(crate) started_tick: Option<u128>,
    /// Counts starts, so a wait for an old run ends when a new one replaces it.
    pub(crate) run_number: u64,
    pub(crate) waiting: Waiting,
    /// When the last wait or note was due. The next one counts from here.
    pub(crate) due: Option<Duration>,
    /// The sensor that stopped it. It starts again when that answers.
    pub(crate) lost: Option<DeviceId>,
    /// How many of its next step's blocks, from the outside in, it has gone past without pausing.
    /// While it is paused, the block it is paused at is the next one.
    pub(crate) passed: usize,
    /// While a "wait until" looks again, the step where that look ends, and how deep in functions
    /// it is. Nothing before it pauses the script, or a breakpoint in the condition would hold it
    /// at every tick. A function the condition uses is part of the look.
    looking_again: Option<(usize, usize)>,
    /// Going step by step, it doesn't pause in functions deeper than this: Step over and Step
    /// out run them whole. Breakpoints still pause it.
    over: Option<usize>,
    /// In slow motion, it has waited before the block its next step begins.
    waited_slowly: bool,
    step: usize,
    values: Vec<Value>,
    repeats: Vec<f64>,
    playing: Option<(Playing, usize)>,
    /// The functions it is in, the innermost last.
    frames: Vec<Frame>,
}

impl ScriptRun {
    /// Goes to the top, as a new run.
    pub(crate) fn begin(&mut self, first_step: usize, tick: u128) {
        *self = Self {
            running: true,
            started_tick: Some(tick),
            run_number: self.run_number,
            due: self.due,
            step: first_step,
            ..Self::default()
        };
    }

    /// Asks to start from the top when the run next looks at it, as a new run due then. Gives
    /// the new run's number.
    pub(crate) fn ask_start(&mut self, due: Option<Duration>) -> u64 {
        self.running = true;
        self.start_asked = true;
        self.lost = None;
        self.run_number = self.run_number.saturating_add(1);
        self.due = due;
        self.run_number
    }

    /// Stops, and gives back the sound or light it had on for a while.
    pub(crate) fn halt(&mut self) -> Option<Use> {
        self.running = false;
        self.start_asked = false;
        self.lost = None;
        self.playing = None;
        self.over = None;
        self.frames.clear();
        match std::mem::take(&mut self.waiting) {
            Waiting::Sound { used, .. } => used,
            Waiting::No
            | Waiting::Tick(_)
            | Waiting::Until(_)
            | Waiting::Scripts(_)
            | Waiting::Step
            | Waiting::Slow(_)
            | Waiting::Answer { .. } => None,
        }
    }

    /// The block it is on. In slow motion, while it waits before a block, that block.
    pub(crate) fn block(&self, program: &Program) -> Option<String> {
        if matches!(self.waiting, Waiting::Slow(_)) {
            return program.steps.get(self.step)?.pause_at.clone();
        }
        let step = self.step.saturating_sub(1);
        program.steps.get(step).map(|step| step.block.clone())
    }

    /// The block it is paused at.
    pub(crate) fn pause_at<'a>(&self, program: &'a Program) -> Option<&'a String> {
        program.steps.get(self.step)?.begins.get(self.passed)
    }

    /// Goes on past the block it is paused at. A block inside it that begins with the same step
    /// can still pause it.
    pub(crate) fn go_on(&mut self) {
        self.waiting = Waiting::No;
        self.passed = self.passed.saturating_add(1);
    }

    /// Goes on past the block it is paused at, and runs any function that block uses whole. With
    /// `out`, it also runs the rest of the function it is in.
    pub(crate) fn go_over(&mut self, out: bool) {
        let depth = self.frames.len();
        self.over = Some(if out { depth.saturating_sub(1) } else { depth });
        self.go_on();
    }

    /// Goes step by step again everywhere, as after Pause.
    pub(crate) fn stop_going_over(&mut self) {
        self.over = None;
    }

    /// Whether it is inside a function.
    pub(crate) fn in_function(&self) -> bool {
        !self.frames.is_empty()
    }

    /// The functions it is in, the innermost first.
    pub(crate) fn calls(&self, program: &Program) -> Vec<Call> {
        self.frames
            .iter()
            .rev()
            .filter_map(|frame| {
                let function = program.functions.get(frame.function)?;
                let inputs = function.inputs.iter().cloned();
                Some(Call {
                    function: function.name.clone(),
                    block: program.steps.get(frame.call_step)?.block.clone(),
                    inputs: inputs.zip(frame.inputs.iter().cloned()).collect(),
                })
            })
            .collect()
    }

    /// Runs steps until something ends the turn.
    pub(crate) fn turn(
        &mut self,
        program: &Program,
        world: &mut World,
        devices: &mut dyn Devices,
    ) -> TurnEnd {
        for _ in 0..TURN {
            world.spend(1);
            let end = match self.playing {
                Some((playing, place)) => self
                    .play(program, playing, place, world, devices)
                    .map(|()| None),
                None => self.take_step(program, world, devices),
            };
            match end {
                Ok(Some(end)) => return end,
                Ok(None) if self.waiting != Waiting::No => return TurnEnd::Paused,
                Ok(None) => {}
                Err(error) => return TurnEnd::Failed(error),
            }
        }
        TurnEnd::Paused
    }

    /// Does one step. Returns what ends the turn, if anything other than waiting does.
    fn take_step(
        &mut self,
        program: &Program,
        world: &mut World,
        devices: &mut dyn Devices,
    ) -> Result<Option<TurnEnd>, ZonkError> {
        let Some(step) = program.steps.get(self.step) else {
            return Ok(Some(TurnEnd::Finished));
        };
        let depth = self.frames.len();
        if self
            .looking_again
            .is_some_and(|(end, deep)| deep == depth && self.step > end)
        {
            self.looking_again = None;
        }
        if let Some(gap) = world.slow
            && !world.stepping
            && !self.waited_slowly
            && step.pause_at.is_some()
        {
            // A wait or a note after this counts from now, not from before the gap.
            self.waited_slowly = true;
            self.due = None;
            self.waiting = Waiting::Slow(world.now.saturating_add(gap));
            return Ok(None);
        }
        let quiet = if self.looking_again.is_some() {
            usize::MAX
        } else {
            self.passed
        };
        let blocks = step.begins.iter().enumerate().skip(quiet);
        let stepping = world.stepping && self.over.is_none_or(|limit| depth <= limit);
        let mut pauses = blocks.filter(|&(_, block)| {
            world.breakpoints.contains(block) || (stepping && step.pause_at.as_ref() == Some(block))
        });
        if let Some((place, _)) = pauses.next() {
            // A breakpoint pauses every stack, the way a debugger does.
            world.stepping = true;
            self.over = None;
            self.waiting = Waiting::Step;
            self.passed = place;
            return Ok(None);
        }
        self.passed = 0;
        self.waited_slowly = false;
        if let Some(taken) = world.taken.get_mut(self.step) {
            *taken = true;
        }
        self.step = self.step.saturating_add(1);
        match step.does {
            Does::End => return Ok(Some(TurnEnd::Finished)),
            Does::Stop(what) => return Ok(Some(TurnEnd::Stop(what))),
            Does::Broadcast { message, wait } => {
                return Ok(Some(TurnEnd::Broadcast { message, wait }));
            }
            Does::Distance(device, _)
            | Does::IsOn(device)
            | Does::Level(device)
            | Does::Temperature(device, _)
            | Does::Humidity(device) => {
                return self.read_sensor(&step.does, device, world, devices);
            }

            Does::Give(ref value) => self.values.push(value.clone()),
            Does::Variable(place) => {
                let value = world.variables.get(place).cloned();
                let value = value.ok_or_else(|| internal(format!("no variable {place}")))?;
                self.values.push(value);
            }
            Does::Timer => {
                let time = world.now.saturating_sub(world.timer_start);
                self.give_number(to_places(time.as_secs_f64(), HUNDREDTHS));
            }
            Does::Math(math) => {
                let (left, right) = self.take_two()?;
                let answer = match math {
                    Math::Plus => left.plus(&right),
                    Math::Minus => left.minus(&right),
                    Math::Times => left.times(&right),
                    Math::Divide => left.divided_by(&right)?,
                    Math::Remainder => left.remainder_of(&right)?,
                    Math::Random => {
                        Value::number(world.random.between(left.as_number(), right.as_number()))
                    }
                };
                self.values.push(answer);
            }
            Does::Round => {
                let rounded = self.take()?.rounded();
                self.values.push(rounded);
            }
            Does::Compare(comparison) => {
                let (left, right) = self.take_two()?;
                let order = left.compare(&right);
                self.give_truth(match comparison {
                    Comparison::Less => order == Some(Ordering::Less),
                    Comparison::LessOrEqual => order.is_some_and(Ordering::is_le),
                    Comparison::Equal => order == Some(Ordering::Equal),
                    Comparison::NotEqual => order != Some(Ordering::Equal),
                    Comparison::MoreOrEqual => order.is_some_and(Ordering::is_ge),
                    Comparison::More => order == Some(Ordering::Greater),
                });
            }
            Does::And => {
                let (left, right) = self.take_two()?;
                self.give_truth(left.as_boolean() && right.as_boolean());
            }
            Does::Or => {
                let (left, right) = self.take_two()?;
                self.give_truth(left.as_boolean() || right.as_boolean());
            }
            Does::Not => {
                let opposite = !self.take()?.as_boolean();
                self.give_truth(opposite);
            }
            Does::Join => {
                let (left, right) = self.take_two()?;
                self.values.push(left.joined(&right)?);
            }
            Does::RepeatString => {
                let (text, times) = self.take_two()?;
                self.values.push(text.repeated(&times)?);
            }
            Does::Contains => {
                let (text, part) = self.take_two()?;
                self.values.push(text.contains(&part));
            }
            Does::Length => {
                let length = self.take()?.length();
                self.values.push(length);
            }
            Does::Lowercase => {
                let lowercase = self.take()?.lowercase()?;
                self.values.push(lowercase);
            }
            Does::ToNumber => {
                let number = self.take()?.to_number()?;
                self.values.push(number);
            }
            Does::IsNumber => {
                let is_number = self.take()?.is_number();
                self.values.push(is_number);
            }
            Does::Written => {
                let written = self.take()?.written();
                self.values.push(written);
            }
            Does::Format => {
                let (number, places) = self.take_two()?;
                self.values.push(number.formatted(&places));
            }

            Does::SetVariable(place) => {
                let value = self.take()?;
                let variable = world.variables.get_mut(place);
                *variable.ok_or_else(|| internal(format!("no variable {place}")))? = value;
            }
            Does::ChangeVariable(place) => {
                let change = self.take()?;
                let variable = world.variables.get_mut(place);
                let variable = variable.ok_or_else(|| internal(format!("no variable {place}")))?;
                *variable = variable.plus(&change);
            }
            Does::Log => {
                let line = self.take()?.to_string();
                world.write(&line);
            }
            Does::Print => {
                let line = self.take()?.to_string();
                world.print(&line);
            }
            Does::Forget => {
                self.take()?;
            }
            Does::Ask { number } => {
                let question: String = self
                    .take()?
                    .to_string()
                    .chars()
                    .take(LONGEST_LINE)
                    .collect();
                world.print(&question);
                world.asked = world.asked.saturating_add(1);
                self.waiting = Waiting::Answer {
                    order: world.asked,
                    question,
                    number,
                };
            }
            Does::Call(function) => self.call(program, function)?,
            Does::Input(place) => {
                let value = self.frame_input(place).cloned();
                let value = value.ok_or_else(|| internal(format!("no input {place}")))?;
                self.values.push(value);
            }
            Does::SetInput(place) => {
                let value = self.take()?;
                let input = self.frame_input_mut(place);
                *input.ok_or_else(|| internal(format!("no input {place}")))? = value;
            }
            Does::ChangeInput(place) => {
                let change = self.take()?;
                let input = self.frame_input_mut(place);
                let input = input.ok_or_else(|| internal(format!("no input {place}")))?;
                *input = input.plus(&change);
            }
            Does::Return { value } => {
                let answer = value.then(|| self.take()).transpose()?;
                let Some(frame) = self.frames.pop() else {
                    return Ok(Some(TurnEnd::Finished));
                };
                self.repeats.truncate(frame.repeats);
                self.step = frame.call_step.saturating_add(1);
                let gives = program
                    .functions
                    .get(frame.function)
                    .and_then(|found| found.gives);
                if let Some(kind) = gives {
                    self.values
                        .push(answer.unwrap_or_else(|| Value::starting(kind)));
                }
            }
            Does::ResetTimer => world.timer_start = world.now,
            Does::SetTempo => {
                world.beats_per_minute = self.take_number(SLOWEST_TEMPO, FASTEST_TEMPO)?
            }
            Does::SetMorseDot => world.morse_dot = self.take_number(SHORTEST_DOT, LONGEST_DOT)?,

            Does::Wait => {
                let seconds = self.take_number(0.0, LONGEST_WAIT)?;
                self.waiting = Waiting::Until(self.next_due(seconds, world));
            }
            Does::Jump(place) => self.step = place,
            Does::JumpIfFalse(place) => {
                if !self.take()?.as_boolean() {
                    self.step = place;
                }
            }
            Does::NextPass(place) => {
                self.step = place;
                return Ok(Some(TurnEnd::Paused));
            }
            Does::LookAgain(place) => {
                // This step, which has already moved `step` on, is where the look ends.
                self.looking_again = Some((self.step.saturating_sub(1), depth));
                self.step = place;
                self.wait_for_tick(world);
            }
            Does::Repeat(end) => {
                let times = self.take()?.rounded().as_number();
                if times < 1.0 {
                    self.step = end;
                } else {
                    self.repeats.push(times);
                }
            }
            Does::RepeatAgain(body) => {
                let count = self.repeats.pop();
                let left = count.ok_or_else(|| internal("a repeat has no count".into()))? - 1.0;
                if left >= 1.0 {
                    self.repeats.push(left);
                    self.step = body;
                }
                return Ok(Some(TurnEnd::Paused));
            }
            Does::LeaveLoop { to, repeat } => {
                if repeat {
                    self.repeats.pop();
                }
                self.step = to;
            }

            Does::SetLight(device, true) => {
                world.turn_on(devices, device, Act::Light(true))?;
            }
            Does::SetLight(device, false) => {
                world.turn_off(devices, device, Act::Light(false))?;
            }
            Does::StartTone(device) => {
                let hz = self.take_number(LOWEST_HZ, HIGHEST_HZ)?;
                world.turn_on(devices, device, Act::Tone(hz))?;
            }
            Does::StopTone(device) => world.turn_off(devices, device, Act::Silence)?,
            Does::Show(device, line) => {
                let text = self.take()?.to_string();
                world.turn_on(devices, device, Act::Show { line, text })?;
            }
            Does::ClearScreen(device) => world.turn_off(devices, device, Act::ClearScreen)?,
            Does::ScreenColor(device) => {
                let blue = self.take_color()?;
                let green = self.take_color()?;
                let red = self.take_color()?;
                world.turn_on(devices, device, Act::ScreenColor(red, green, blue))?;
            }
            Does::TurnServo(device) => {
                let asked = self.take()?.as_number();
                let degrees = asked.clamp(0.0, MOST_DEGREES);
                // Said once for each block in a run, so a loop doesn't fill the console.
                let place = self.step.saturating_sub(1);
                if (asked < 0.0 || asked > MOST_DEGREES) && world.servo_ends_said.insert(place) {
                    world.print(&past_the_end(asked, degrees));
                }
                world.turn_on(devices, device, Act::Angle(degrees))?;
                world.angles.insert(device, degrees);
            }
            Does::ServoAngle(device) => {
                let degrees = world.angles.get(&device).copied();
                let degrees = degrees.ok_or(BlockError::ServoAngleUnknown)?;
                self.give_number(to_places(degrees, TENTHS));
            }
            Does::PlayNote(device, hz) => {
                let seconds = self.take_number(0.0, LONGEST_NOTE)?;
                let note = Some((device, Act::Tone(hz)));
                self.sound(note, seconds, gap(seconds), world, devices)?;
            }
            Does::PlayTune(device, tune) => self.playing = Some((Playing::Tune(device, tune), 0)),
            Does::PlayMorse(device, code) => {
                self.playing = Some((Playing::SoundMorse(device, code), 0));
            }
            Does::FlashMorse(device, code) => {
                self.playing = Some((Playing::LightMorse(device, code), 0));
            }
        }
        Ok(None)
    }

    /// Takes an answer typed in the console, and shows it under the question. A number that
    /// isn't one is asked for again. Returns whether it went in.
    pub(crate) fn answer(&mut self, text: &str, world: &mut World) -> bool {
        let Waiting::Answer { number, .. } = self.waiting else {
            return false;
        };
        let text: String = text.chars().take(LONGEST_LINE).collect();
        world.reports.push(Report::Answered(text.clone()));
        let value = if number {
            match Value::String(text.clone()).to_number() {
                Ok(value) => value,
                Err(_) => {
                    let error = BlockError::AnswerNotANumber {
                        text: crate::value::start_of(&text),
                    };
                    world.print(&error.message());
                    return false;
                }
            }
        } else {
            Value::String(text)
        };
        self.values.push(value);
        self.waiting = Waiting::No;
        true
    }

    /// Goes into a function, with its inputs. `TooDeep` if too many are running inside each other.
    fn call(&mut self, program: &Program, function: usize) -> Result<(), ZonkError> {
        let Some(found) = program.functions.get(function) else {
            return Ok(());
        };
        if self.frames.len() >= DEEPEST {
            return Err(BlockError::TooDeep { most: DEEPEST }.into());
        }
        let inputs = self
            .values
            .split_off(self.values.len().saturating_sub(found.inputs.len()));
        self.frames.push(Frame {
            function,
            call_step: self.step.saturating_sub(1),
            inputs,
            repeats: self.repeats.len(),
        });
        self.step = found.first_step;
        Ok(())
    }

    fn frame_input(&self, place: usize) -> Option<&Value> {
        self.frames.last()?.inputs.get(place)
    }

    fn frame_input_mut(&mut self, place: usize) -> Option<&mut Value> {
        self.frames.last_mut()?.inputs.get_mut(place)
    }

    /// Plays the next note of a tune, or the next part of some Morse code.
    fn play(
        &mut self,
        program: &Program,
        playing: Playing,
        place: usize,
        world: &mut World,
        devices: &mut dyn Devices,
    ) -> Result<(), ZonkError> {
        let next = match playing {
            Playing::Tune(device, tune) => {
                let note = program.tunes.get(tune).and_then(|notes| notes.get(place));
                note.map(|note| {
                    let seconds = note.beats * 60.0 / world.beats_per_minute;
                    let sound = note.hz.map(|hz| (device, Act::Tone(hz)));
                    (sound, seconds, gap(seconds))
                })
            }
            Playing::SoundMorse(device, code) | Playing::LightMorse(device, code) => {
                let act = match playing {
                    Playing::LightMorse(..) => Act::Light(true),
                    _ => Act::Tone(MORSE_HZ),
                };
                let step = program.morse.get(code).and_then(|steps| steps.get(place));
                step.map(|step| {
                    let seconds = f64::from(step.units) * world.morse_dot;
                    (step.on.then_some((device, act)), seconds, 0.0)
                })
            }
        };
        if let Some((sound, seconds, gap)) = next {
            self.playing = Some((playing, place.saturating_add(1)));
            self.sound(sound, seconds, gap, world, devices)
        } else {
            self.playing = None;
            Ok(())
        }
    }

    /// Turns something on for a while, or rests if there is nothing to turn on.
    fn sound(
        &mut self,
        what: Option<(DeviceId, Act)>,
        seconds: f64,
        gap: f64,
        world: &mut World,
        devices: &mut dyn Devices,
    ) -> Result<(), ZonkError> {
        let due = self.next_due(seconds, world);
        let used = match what {
            Some((device, act)) if seconds > 0.0 => Some(world.turn_on(devices, device, act)?),
            _ => None,
        };
        self.waiting = Waiting::Sound {
            used,
            quiet: due.saturating_sub(time_of(gap)),
            due,
        };
        Ok(())
    }

    /// When something this long ends. Counts from when the last wait or note was due, so small
    /// delays don't add up, or from now if that was too long ago.
    fn next_due(&mut self, seconds: f64, world: &World) -> Duration {
        let from = self
            .due
            .filter(|due| world.now.saturating_sub(*due) <= LATEST)
            .unwrap_or(world.now);
        let due = from.saturating_add(time_of(seconds));
        self.due = Some(due);
        due
    }

    fn read_sensor(
        &mut self,
        does: &Does,
        device: DeviceId,
        world: &World,
        devices: &mut dyn Devices,
    ) -> Result<Option<TurnEnd>, ZonkError> {
        let reading = match devices.read(device) {
            Ok(reading) => reading,
            Err(error) => return Ok(Some(TurnEnd::SensorLost(device, error))),
        };
        match (does, reading) {
            (_, Reading::NotReady) => {
                self.step = self.step.saturating_sub(1);
                self.wait_for_tick(world);
            }
            (Does::IsOn(_), Reading::On(on)) => self.give_truth(on),
            (Does::Distance(_, unit), Reading::Distance(centimeters)) => {
                self.give_number(to_places(centimeters / unit.centimeters(), 10.0));
            }
            // A whole number, so a level that wobbles a little doesn't fill the console.
            (Does::Level(_), Reading::Level(level)) => self.give_number(level.round()),
            (Does::Temperature(_, scale), Reading::Air { celsius, .. }) => {
                self.give_number(to_places(scale.degrees(celsius), 10.0));
            }
            (Does::Humidity(_), Reading::Air { humidity, .. }) => {
                self.give_number(humidity.round());
            }
            (does, reading) => return Err(wrong_reading(device, reading, does)),
        }
        Ok(None)
    }

    /// Waits to go on with the same block at the next tick.
    fn wait_for_tick(&mut self, world: &World) {
        // It is part way through this step, so none of the step's blocks pause it again.
        self.passed = usize::MAX;
        self.waited_slowly = true;
        self.due = None;
        self.waiting = Waiting::Tick(world.tick);
    }

    fn give_number(&mut self, number: f64) {
        self.values.push(Value::number(number));
    }

    fn give_truth(&mut self, truth: bool) {
        self.values.push(Value::Boolean(truth));
    }

    /// The newest value. Every step that takes one comes after the steps that give it, so none
    /// there is a bug in Zonk, not something to answer with 0.
    fn take(&mut self) -> Result<Value, ZonkError> {
        let value = self.values.pop();
        value.ok_or_else(|| internal("a step needed a value and none was there".into()))
    }

    /// The two newest values, oldest first.
    fn take_two(&mut self) -> Result<(Value, Value), ZonkError> {
        let right = self.take()?;
        Ok((self.take()?, right))
    }

    fn take_number(&mut self, least: f64, most: f64) -> Result<f64, ZonkError> {
        Ok(self.take()?.as_number().clamp(least, most))
    }

    /// A number from 0 to 255, for one part of a color.
    fn take_color(&mut self) -> Result<u8, ZonkError> {
        let number = self.take_number(0.0, 255.0)?.round();
        // The workspace allows no `as` casts, and there are only 256 to try.
        Ok((0..=255_u8)
            .find(|whole| f64::from(*whole) >= number)
            .unwrap_or(u8::MAX))
    }
}

/// Says that a servo was told an angle it can't reach, and where it went instead.
fn past_the_end(asked: f64, went: f64) -> String {
    let (asked, went) = (Value::Number(asked), Value::Number(went));
    format!("The servo turns from 0 to 180 degrees, so it went to {went} instead of {asked}.")
}

/// Rounds to tenths or hundredths, as closer than that is only noise to a kid.
fn to_places(number: f64, parts: f64) -> f64 {
    (number * parts).round() / parts
}

/// Something the compiler promised isn't there.
fn internal(detail: String) -> ZonkError {
    Internal { detail }.into()
}

/// The silence at the end of a note, so repeated notes sound separate.
fn gap(seconds: f64) -> f64 {
    NOTE_GAP.min(seconds / 5.0)
}

/// A number of seconds as a time. Numbers are clamped before they get here, but a time can't be
/// less than nothing, and one too long to hold is as long as can be, rather than a panic.
fn time_of(seconds: f64) -> Duration {
    if seconds > 0.0 {
        Duration::try_from_secs_f64(seconds).unwrap_or(Duration::MAX)
    } else {
        Duration::ZERO
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asking_to_start_makes_a_new_run_that_waits_to_begin() {
        let mut script = ScriptRun {
            lost: Some(DeviceId::new(0)),
            ..ScriptRun::default()
        };
        let soon = Some(Duration::from_millis(30));
        assert_eq!(script.ask_start(soon), 1);
        assert!(script.running && script.start_asked);
        assert_eq!((script.lost, script.due), (None, soon));
        script.halt();
        assert!(!script.running && !script.start_asked);
        assert_eq!(script.ask_start(None), 2);
        assert_eq!(script.due, None);
    }

    #[test]
    fn any_number_of_seconds_is_a_time() {
        assert_eq!(time_of(1.5), Duration::from_millis(1500));
        assert_eq!(time_of(0.0), Duration::ZERO);
        assert_eq!(time_of(-2.0), Duration::ZERO);
        assert_eq!(time_of(f64::NAN), Duration::ZERO);
        assert_eq!(time_of(f64::MAX), Duration::MAX);
        assert_eq!(time_of(f64::INFINITY), Duration::MAX);
    }
}
