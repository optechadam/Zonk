//! One script while it runs: where it is, and what it is waiting for.

use std::{cmp::Ordering, sync::Arc, time::Duration};

use zonk_errors::{Internal, Problem as _, ZonkError};

use crate::{
    BlockError, Wanted,
    catalog::{Change, Command, Places},
    count::Count,
    list::{Full, Items, List, MOST_ITEMS, Missing},
    program::{DeviceId, Does, Named, Program, Stop, Summary, UNNAMED_LIST},
    value::{Type, Value, count_of},
    view::{Call, Doing, Listed, Question, Touched},
    world::{Act, Devices, LONGEST_LINE, Reading, Use, World, wrong_reading},
};

/// The most steps in one turn, so other scripts get theirs.
const TURN: u32 = 200;
/// A script later than this counts from now instead of catching up.
const LATEST: Duration = Duration::from_millis(50);
const NOTE_GAP: f64 = 0.025;
const LONGEST_NOTE: f64 = 60.0;
const LONGEST_WAIT: f64 = 86_400.0;
/// The slowest and fastest tempo, in beats a minute.
const SLOWEST_TEMPO: f64 = 20.0;
const FASTEST_TEMPO: f64 = 500.0;
/// The shortest and longest Morse dot, in seconds. Shorter ones blur together; longer ones are
/// too slow to read.
const SHORTEST_DOT: f64 = 0.05;
const LONGEST_DOT: f64 = 1.0;
/// The timer gives hundredths of a second.
const HUNDREDTHS: f64 = 100.0;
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

/// Whether a script can have a turn, and what must happen first.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Ready<'a> {
    /// Not yet.
    No,
    /// Yes, it isn't waiting.
    Now,
    /// It was asked to start, and can begin from the top.
    Begin,
    /// Its wait is over. The sound or light it had on for a while, if any, must end first.
    WaitOver(Option<Use>),
    /// Once these runs of other scripts have finished.
    Others(&'a [(usize, u64)]),
}

/// A tune or some Morse code that a script is playing, a note or part at a time.
#[derive(Debug, Clone)]
enum Playing {
    Tune {
        device: DeviceId,
        command: Arc<Command>,
        tune: usize,
    },
    Morse {
        device: DeviceId,
        command: Arc<Command>,
        on: Arc<[Value]>,
        code: usize,
    },
}

/// A loop that keeps count of where it is.
#[derive(Debug)]
enum Looping {
    /// A repeat, with this many passes left.
    Times(f64),
    /// A "for" going through its own copy of a list.
    Items { list: List, next: usize },
    /// A "for" counting, one number at a time.
    Numbers { count: Count, next: usize },
}

impl Looping {
    /// The next item of a "for", if it has one.
    fn next_item(&mut self) -> Option<Value> {
        let (item, next) = match self {
            Self::Times(_) => return None,
            Self::Items { list, next } => (list.get(*next), next),
            Self::Numbers { count, next } => (count.get(*next).map(Value::Number), next),
        };
        *next = next.saturating_add(1);
        item
    }
}

/// A function a script is in: where it goes back to, and its own copy of the inputs.
#[derive(Debug)]
struct Frame {
    function: usize,
    /// The step that went into it. The script goes on after it.
    call_step: usize,
    inputs: Vec<Value>,
    /// How many loops were keeping count when it began. A return inside one ends those.
    repeats: usize,
}

#[derive(Debug, Default)]
pub(crate) struct ScriptRun {
    running: bool,
    /// It was asked to start, and hasn't yet.
    start_asked: bool,
    started_tick: Option<u128>,
    /// Counts starts, so a wait for an old run ends when a new one replaces it.
    run_number: u64,
    waiting: Waiting,
    /// When the last wait or note was due. The next one counts from here.
    due: Option<Duration>,
    /// The sensor that stopped it. It starts again when that answers.
    lost: Option<DeviceId>,
    /// How many of its next step's blocks, from the outside in, it has gone past without pausing.
    /// While it is paused, the block it is paused at is the next one.
    passed: usize,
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
    /// The loops it is in that keep count, the innermost last.
    repeats: Vec<Looping>,
    playing: Option<(Playing, usize)>,
    /// The functions it is in, the innermost last.
    frames: Vec<Frame>,
    /// The item of a named list that its last block read or changed, and how deep in functions
    /// it was then. An input's item is only shown while the stack is still in that function.
    touched: Option<(Touched, usize)>,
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

    pub(crate) const fn is_running(&self) -> bool {
        self.running
    }

    /// Whether it is paused before a block, going step by step or at a breakpoint.
    pub(crate) fn is_paused(&self) -> bool {
        self.running && self.waiting == Waiting::Step
    }

    /// Whether it waits for something only a person or another script can end: the next step,
    /// an answer, or other scripts.
    pub(crate) const fn is_held(&self) -> bool {
        !self.start_asked
            && matches!(
                self.waiting,
                Waiting::Step | Waiting::Scripts(_) | Waiting::Answer { .. }
            )
    }

    /// When the last wait or note was due.
    pub(crate) const fn due(&self) -> Option<Duration> {
        self.due
    }

    /// The sensor that stopped it, if one did.
    pub(crate) const fn lost_sensor(&self) -> Option<DeviceId> {
        self.lost
    }

    /// Stops because a sensor stopped answering. It starts again when the sensor answers.
    pub(crate) fn lose_sensor(&mut self, device: DeviceId) {
        self.halt();
        self.lost = Some(device);
    }

    /// What it is doing now, for a debugger.
    pub(crate) fn doing(&self, now: Duration) -> Doing {
        if !self.running {
            return Doing::NotRunning;
        }
        match self.waiting {
            Waiting::No | Waiting::Tick(_) | Waiting::Slow(_) => Doing::Running,
            Waiting::Step => Doing::Paused,
            Waiting::Until(due) => Doing::Waiting(due.saturating_sub(now)),
            Waiting::Sound { due, .. } => Doing::Sound(due.saturating_sub(now)),
            Waiting::Scripts(_) => Doing::WaitingForStacks,
            Waiting::Answer { .. } => Doing::Asking,
        }
    }

    /// The question it is waiting to have answered, and its place in line.
    pub(crate) fn question(&self) -> Option<(u64, Question)> {
        match &self.waiting {
            Waiting::Answer {
                order,
                question,
                number,
            } if self.running => Some((
                *order,
                Question {
                    text: question.clone(),
                    number: *number,
                },
            )),
            Waiting::Answer { .. }
            | Waiting::No
            | Waiting::Tick(_)
            | Waiting::Until(_)
            | Waiting::Sound { .. }
            | Waiting::Scripts(_)
            | Waiting::Step
            | Waiting::Slow(_) => None,
        }
    }

    /// Whether a timed wait of its ends by this time.
    pub(crate) fn is_due(&self, now: Duration) -> bool {
        match self.waiting {
            Waiting::Until(due) | Waiting::Slow(due) | Waiting::Sound { due, .. } => due <= now,
            Waiting::No
            | Waiting::Tick(_)
            | Waiting::Scripts(_)
            | Waiting::Step
            | Waiting::Answer { .. } => false,
        }
    }

    /// When it next needs a turn, if it is running and waits for a time. `next_tick` is when
    /// the next tick begins.
    pub(crate) fn wakes_at(&self, next_tick: Duration) -> Option<Duration> {
        if !self.running {
            return None;
        }
        match self.waiting {
            _ if self.start_asked => Some(next_tick),
            Waiting::No | Waiting::Tick(_) => Some(next_tick),
            Waiting::Until(due)
            | Waiting::Slow(due)
            | Waiting::Sound {
                used: None, due, ..
            } => Some(due),
            Waiting::Sound { quiet, .. } => Some(quiet),
            Waiting::Scripts(_) | Waiting::Step | Waiting::Answer { .. } => None,
        }
    }

    /// Whether it can have a turn at this time and tick.
    pub(crate) fn ready(&self, now: Duration, tick: u128) -> Ready<'_> {
        if !self.running {
            return Ready::No;
        }
        if self.start_asked {
            return if self.started_tick == Some(tick) {
                Ready::No
            } else {
                Ready::Begin
            };
        }
        match &self.waiting {
            Waiting::No => Ready::Now,
            Waiting::Tick(before) if tick > *before => Ready::WaitOver(None),
            Waiting::Until(due) | Waiting::Slow(due) if *due <= now => Ready::WaitOver(None),
            Waiting::Sound { used, quiet, .. } if *quiet <= now => Ready::WaitOver(*used),
            Waiting::Scripts(runs) => Ready::Others(runs),
            Waiting::Tick(_)
            | Waiting::Until(_)
            | Waiting::Slow(_)
            | Waiting::Sound { .. }
            | Waiting::Step
            | Waiting::Answer { .. } => Ready::No,
        }
    }

    /// Ends a wait that [`ScriptRun::ready`] said was over, after the sound or light it had on
    /// has ended. A note goes quiet before it is due, so its script may still have to wait.
    /// Runs it waited for count from when the last of them was due. Returns whether it can go on.
    pub(crate) fn end_wait(&mut self, now: Duration, others_due: Option<Option<Duration>>) -> bool {
        if let Waiting::Sound { used, due, .. } = &mut self.waiting {
            *used = None;
            if *due > now {
                return false;
            }
        }
        if let Some(due) = others_due {
            self.due = due.or(self.due);
        }
        self.waiting = Waiting::No;
        true
    }

    /// Whether the run with this number has ended, and if so when its last wait was due. A run
    /// that a newer one replaced has ended too, with no time. `None` if it is still going.
    pub(crate) fn has_ended(&self, number: u64) -> Option<Option<Duration>> {
        if self.run_number != number {
            return Some(None);
        }
        if self.running {
            return None;
        }
        Some(self.due)
    }

    /// Waits for these runs to finish, unless it was asked to start again.
    pub(crate) fn wait_for(&mut self, runs: Vec<(usize, u64)>) {
        if !self.start_asked {
            self.waiting = Waiting::Scripts(runs);
        }
    }

    /// Goes on past a pause, if it is paused. It pauses again at the next breakpoint.
    pub(crate) fn leave_pause(&mut self) {
        if self.waiting == Waiting::Step {
            self.go_on();
        }
    }

    /// Stops waiting before a block in slow motion.
    pub(crate) fn end_slow_wait(&mut self) {
        if matches!(self.waiting, Waiting::Slow(_)) {
            self.waiting = Waiting::No;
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

    /// The item of a list that its last block read or changed, if it is running and the list
    /// can still be shown.
    pub(crate) fn touched(&self) -> Option<Touched> {
        let (touched, depth) = self.touched.filter(|_| self.running)?;
        match touched.list {
            Listed::Variable(_) => Some(touched),
            Listed::Input(_) => (depth == self.frames.len()).then_some(touched),
        }
    }

    /// Notes the item of a list that a step read or changed, if the list has a name.
    fn touch(&mut self, named: Named, position: usize) {
        let list = match named {
            Named::Variable(place) => Listed::Variable(place),
            Named::Input(place) => Listed::Input(place),
            Named::Nothing => return,
        };
        self.touched = Some((Touched { list, position }, self.frames.len()));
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
            let end = match self.playing.take() {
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
        if let Some(gap) = world.slow()
            && !world.is_stepping()
            && !self.waited_slowly
            && step.pause_at.is_some()
        {
            // A wait or a note after this counts from now, not from before the gap.
            self.waited_slowly = true;
            self.due = None;
            self.waiting = Waiting::Slow(world.now().saturating_add(gap));
            return Ok(None);
        }
        let quiet = if self.looking_again.is_some() {
            usize::MAX
        } else {
            self.passed
        };
        let blocks = step.begins.iter().enumerate().skip(quiet);
        let stepping = world.is_stepping() && self.over.is_none_or(|limit| depth <= limit);
        let mut pauses = blocks.filter(|&(_, block)| {
            world.is_breakpoint(block) || (stepping && step.pause_at.as_ref() == Some(block))
        });
        if let Some((place, _)) = pauses.next() {
            // A breakpoint pauses every stack, the way a debugger does.
            world.set_stepping(true);
            self.over = None;
            self.waiting = Waiting::Step;
            self.passed = place;
            return Ok(None);
        }
        self.passed = 0;
        self.waited_slowly = false;
        if step.pause_at.is_some() {
            // A new block begins, so the item the last one touched is forgotten.
            self.touched = None;
        }
        world.take_step(self.step);
        self.step = self.step.saturating_add(1);
        match step.does {
            Does::End => return Ok(Some(TurnEnd::Finished)),
            Does::Stop(what) => return Ok(Some(TurnEnd::Stop(what))),
            Does::Broadcast { message, wait } => {
                return Ok(Some(TurnEnd::Broadcast { message, wait }));
            }
            Does::Read {
                device,
                field,
                gives,
                change,
                places,
            } => {
                let read = Read {
                    field,
                    gives,
                    change,
                    places,
                };
                return self.read_sensor(device, read, world, devices);
            }

            Does::Give(ref value) => self.values.push(value.clone()),
            Does::Variable(place) => {
                self.values.push(world.variable(place)?);
            }
            Does::Timer => {
                let time = world.timer().as_secs_f64();
                self.give_number(to_places(time, HUNDREDTHS));
            }
            Does::Unary(operation) => {
                let answer = operation.apply(&self.take()?)?;
                self.values.push(answer);
            }
            Does::Binary(operation) => {
                let (left, right) = self.take_two()?;
                self.values
                    .push(operation.apply(&left, &right, world.random())?);
            }

            Does::SetVariable(place) => {
                let value = self.take()?;
                world.set_variable(place, value)?;
            }
            Does::ChangeVariable(place) => {
                let change = self.take()?;
                world.change_variable(place, &change)?;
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
            Does::MakeList { item, count } => {
                let first = self.values.len().saturating_sub(count);
                let items = self.values.split_off(first);
                let list = List::of(item, &items).map_err(|Full| full(UNNAMED_LIST.into()))?;
                self.values.push(Value::List(list));
            }
            Does::ListAdd(place) => {
                let item = self.take()?;
                let list = world.list_mut(place)?;
                let added = list.push(&item);
                let last = list.len().saturating_sub(1);
                added.map_err(|Full| full(variable_name(program, place)))?;
                self.touch(Named::Variable(place), last);
            }
            Does::ItemOf(named) => {
                let (position, list) = self.take_two()?;
                let list = list.as_list().ok_or_else(|| internal("no list".into()))?;
                let place = list.place(position.as_number()).map_err(|missing| {
                    no_item(missing, self.name_of(program, named), list, &position)
                })?;
                let item = list.get(place);
                self.values
                    .push(item.ok_or_else(|| internal(format!("no item {place}")))?);
                self.touch(named, place);
            }
            Does::ListReplace(place) => {
                let (position, item) = self.take_two()?;
                let list = world.list_mut(place)?;
                let at = list.place(position.as_number()).map_err(|missing| {
                    no_item(missing, variable_name(program, place), list, &position)
                })?;
                list.set(at, &item);
                self.touch(Named::Variable(place), at);
            }
            Does::ListDelete(place) => {
                let position = self.take()?;
                let list = world.list_mut(place)?;
                let at = list.place(position.as_number()).map_err(|missing| {
                    no_item(missing, variable_name(program, place), list, &position)
                })?;
                list.remove(at);
            }
            Does::ListClear(place) => world.list_mut(place)?.clear(),
            Does::ListRemove(place) => {
                let item = self.take()?;
                world.list_mut(place)?.remove_all(&item);
            }
            Does::ListInsert(place) => {
                let (item, position) = self.take_two()?;
                let name = || variable_name(program, place);
                let list = world.list_mut(place)?;
                let at = list.gap(position.as_number()).map_err(|missing| {
                    let position = position.to_string();
                    match missing {
                        Missing::NotWhole => BlockError::BadPosition { position },
                        Missing::PastEnd => BlockError::NoSuchGap {
                            list: name(),
                            length: list.len(),
                            position,
                        },
                    }
                })?;
                list.insert(at, &item).map_err(|Full| full(name()))?;
                self.touch(Named::Variable(place), at);
            }
            Does::PositionOf(named) => {
                let (item, list) = self.take_two()?;
                let found = list.as_list().and_then(|list| list.position(&item));
                let place = found.ok_or_else(|| BlockError::NotInList {
                    list: self.name_of(program, named),
                    item: item.shown(),
                })?;
                self.values.push(Value::Number(count_of(place)));
                self.touch(named, place);
            }
            Does::LastOf(named) => {
                self.take_item(program, named, Wanted::Last, |list| {
                    list.len().saturating_sub(1)
                })?;
            }
            Does::RandomOf(named) => {
                let random = world.random();
                self.take_item(program, named, Wanted::Random, |list| {
                    let last = count_of(list.len().saturating_sub(1));
                    list.place(random.between(0.0, last)).unwrap_or(0)
                })?;
            }
            Does::Summarize(named, summary) => {
                let list = self.take()?;
                let numbers = match list.as_list().map(List::items) {
                    Some(Items::Numbers(numbers)) => numbers,
                    _ => &[],
                };
                let (wanted, found) = match summary {
                    Summary::Sum => (Wanted::Average, Some((numbers.iter().sum(), None))),
                    Summary::Average => (
                        Wanted::Average,
                        (!numbers.is_empty()).then(|| {
                            let sum: f64 = numbers.iter().sum();
                            (sum / count_of(numbers.len()), None)
                        }),
                    ),
                    Summary::Smallest => (Wanted::Smallest, furthest(numbers, Ordering::Less)),
                    Summary::Largest => (Wanted::Largest, furthest(numbers, Ordering::Greater)),
                };
                let Some((number, place)) = found else {
                    let list = self.name_of(program, named);
                    return Err(BlockError::EmptyList { list, wanted }.into());
                };
                self.values.push(Value::number(number));
                if let Some(place) = place {
                    self.touch(named, place);
                }
            }
            Does::Numbers { by } => {
                let list = self.take_count(by)?.list();
                let list = list.map_err(|Full| full(UNNAMED_LIST.into()))?;
                self.values.push(Value::List(list));
            }
            Does::Ask { number } => {
                let question: String = self
                    .take()?
                    .to_string()
                    .chars()
                    .take(LONGEST_LINE)
                    .collect();
                world.prompt(&question);
                self.waiting = Waiting::Answer {
                    order: world.ask(),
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
            Does::ResetTimer => world.reset_timer(),
            Does::SetTempo => {
                world.set_tempo(self.take_number(SLOWEST_TEMPO, FASTEST_TEMPO)?);
            }
            Does::SetMorseDot => world.set_morse_dot(self.take_number(SHORTEST_DOT, LONGEST_DOT)?),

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
            Does::Switch(place) => {
                let value = self.take()?;
                let switch = program.switches.get(place);
                let switch = switch.ok_or_else(|| internal(format!("no switch {place}")))?;
                self.step = switch.step_for(&value);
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
                    self.repeats.push(Looping::Times(times));
                }
            }
            Does::RepeatAgain(body) => {
                let Some(Looping::Times(count)) = self.repeats.pop() else {
                    return Err(internal("a repeat has no count".into()));
                };
                let left = count - 1.0;
                if left >= 1.0 {
                    self.repeats.push(Looping::Times(left));
                    self.step = body;
                }
                return Ok(Some(TurnEnd::Paused));
            }
            Does::ForList => {
                let Value::List(list) = self.take()? else {
                    return Err(internal("a for has no list".into()));
                };
                self.repeats.push(Looping::Items { list, next: 0 });
            }
            Does::ForCount { by } => {
                let count = self.take_count(by)?;
                self.repeats.push(Looping::Numbers { count, next: 0 });
            }
            Does::ForNext { variable, end } => {
                let looping = self.repeats.last_mut();
                let looping = looping.ok_or_else(|| internal("a for has no list".into()))?;
                if let Some(item) = looping.next_item() {
                    world.set_variable(variable, item)?;
                } else {
                    self.repeats.pop();
                    self.step = end;
                }
            }
            Does::LeaveLoop { to, repeat } => {
                if repeat {
                    self.repeats.pop();
                }
                self.step = to;
            }

            Does::Send {
                device,
                ref command,
                ref fixed,
            } => {
                let act = self.act(command, fixed, world)?;
                if let [value] = act.values.as_slice() {
                    world.sent(device, &command.name, value.clone());
                }
                match &command.undo {
                    Some(undo) if undo.command == act.command && *undo.values == *act.values => {
                        world.turn_off(devices, device, act)?;
                    }
                    Some(undo) => {
                        let off = Act::new(undo.command.clone(), undo.values.to_vec());
                        world.turn_on(devices, device, act, off)?;
                    }
                    None => devices.act(device, act)?,
                }
            }
            Does::LastSent {
                device,
                ref command,
                places,
                ref not_yet,
            } => {
                let sent = world.last_sent(device, command).cloned();
                let sent = sent.ok_or_else(|| BlockError::NotSentYet {
                    sent_by: command.clone(),
                    says: not_yet.clone(),
                })?;
                self.values.push(places.value(sent));
            }
            Does::ForATime {
                device,
                ref command,
                ref fixed,
            } => {
                let seconds = self.take_number(0.0, LONGEST_NOTE)?;
                let act = self.act(command, fixed, world)?;
                let on = Some((device, (act, undo(command)?)));
                self.sound(on, seconds, gap(seconds), world, devices)?;
            }
            Does::Tune {
                device,
                ref command,
                tune,
            } => {
                let playing = Playing::Tune {
                    device,
                    command: Arc::clone(command),
                    tune,
                };
                self.playing = Some((playing, 0));
            }
            Does::Morse {
                device,
                ref command,
                ref on,
                code,
            } => {
                let playing = Playing::Morse {
                    device,
                    command: Arc::clone(command),
                    on: Arc::clone(on),
                    code,
                };
                self.playing = Some((playing, 0));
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
        world.answered(text.clone());
        let value = if number {
            match Value::String(text.clone()).to_number() {
                Ok(value) => value,
                Err(_) => {
                    let error = BlockError::AnswerNotANumber {
                        text: crate::value::start_of(&text),
                    };
                    world.prompt(&error.message());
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

    /// What a message calls a list.
    fn name_of(&self, program: &Program, named: Named) -> String {
        match named {
            Named::Variable(place) => variable_name(program, place),
            Named::Input(place) => {
                let function = self.frames.last().map(|frame| frame.function);
                let function = function.and_then(|function| program.functions.get(function));
                let name = function.and_then(|function| function.inputs.get(place));
                name.map_or_else(|| UNNAMED_LIST.to_owned(), Clone::clone)
            }
            Named::Nothing => UNNAMED_LIST.to_owned(),
        }
    }

    /// Goes into a function, with its inputs. `TooDeep` if too many are running inside each other.
    fn call(&mut self, program: &Program, function: usize) -> Result<(), ZonkError> {
        // The compiler only calls functions the program has.
        let found = program
            .functions
            .get(function)
            .ok_or_else(|| internal(format!("a call to function {function}, which isn't there")))?;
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
        // If the next note can't be worked out, the tune stays where it was.
        let next = match next_sound(program, &playing, place, world) {
            Ok(next) => next,
            Err(error) => {
                self.playing = Some((playing, place));
                return Err(error);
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
        what: Option<Sound>,
        seconds: f64,
        gap: f64,
        world: &mut World,
        devices: &mut dyn Devices,
    ) -> Result<(), ZonkError> {
        let due = self.next_due(seconds, world);
        let used = match what {
            Some((device, (act, off))) if seconds > 0.0 => {
                Some(world.turn_on(devices, device, act, off)?)
            }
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
            .filter(|due| world.now().saturating_sub(*due) <= LATEST)
            .unwrap_or(world.now());
        let due = from.saturating_add(time_of(seconds));
        self.due = Some(due);
        due
    }

    fn read_sensor(
        &mut self,
        device: DeviceId,
        Read {
            field,
            gives,
            change,
            places,
        }: Read,
        world: &World,
        devices: &mut dyn Devices,
    ) -> Result<Option<TurnEnd>, ZonkError> {
        let reading = match devices.read(device) {
            Ok(reading) => reading,
            Err(error) => return Ok(Some(TurnEnd::SensorLost(device, error))),
        };
        match (reading.get(field), gives) {
            (None, _) if reading == Reading::NotReady => {
                self.step = self.step.saturating_sub(1);
                self.wait_for_tick(world);
            }
            (Some(Value::Number(number)), Type::Number) => {
                let number = change.map_or(*number, |change| change.of(*number));
                self.give_number(places.round(number));
            }
            (Some(Value::Boolean(truth)), Type::Boolean) => self.give_truth(*truth),
            _ => return Err(wrong_reading(device, &reading, &(field, gives))),
        }
        Ok(None)
    }

    /// Waits to go on with the same block at the next tick.
    fn wait_for_tick(&mut self, world: &World) {
        // It is part way through this step, so none of the step's blocks pause it again.
        self.passed = usize::MAX;
        self.waited_slowly = true;
        self.due = None;
        self.waiting = Waiting::Tick(world.tick());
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

    /// Takes a list, and leaves the item at the place `pick` chooses. An empty list is a mistake
    /// that says what was `wanted`.
    fn take_item(
        &mut self,
        program: &Program,
        named: Named,
        wanted: Wanted,
        pick: impl FnOnce(&List) -> usize,
    ) -> Result<(), ZonkError> {
        let list = self.take()?;
        let list = list.as_list().ok_or_else(|| internal("no list".into()))?;
        let place = pick(list);
        let Some(item) = list.get(place) else {
            let list = self.name_of(program, named);
            return Err(BlockError::EmptyList { list, wanted }.into());
        };
        self.values.push(item);
        self.touch(named, place);
        Ok(())
    }

    /// The two newest values, oldest first.
    fn take_two(&mut self) -> Result<(Value, Value), ZonkError> {
        let right = self.take()?;
        Ok((self.take()?, right))
    }

    /// Takes where to count from and to, and how far apart if `by`.
    fn take_count(&mut self, by: bool) -> Result<Count, ZonkError> {
        let by = by.then(|| self.take()).transpose()?;
        let (from, to) = self.take_two()?;
        let by = by.as_ref().map(Value::as_number);
        Ok(Count::new(from.as_number(), to.as_number(), by)?)
    }

    fn take_number(&mut self, least: f64, most: f64) -> Result<f64, ZonkError> {
        Ok(self.take()?.as_number().clamp(least, most))
    }

    /// A command's values: each one from `fixed`, or taken from those left by the steps before.
    /// A number is kept in its range and rounded, saying so if the driver asks, and a string
    /// takes any value, written as the console would.
    fn act(
        &mut self,
        command: &Command,
        fixed: &[Option<Value>],
        world: &mut World,
    ) -> Result<Act, ZonkError> {
        // From the last, as the newest value left is the last one taken.
        let mut given = Vec::with_capacity(fixed.len());
        for value in fixed.iter().rev() {
            given.push(match value {
                Some(value) => value.clone(),
                None => self.take()?,
            });
        }
        given.reverse();
        let mut values = Vec::with_capacity(given.len());
        for (value, param) in given.into_iter().zip(command.takes.iter()) {
            values.push(match param.kind {
                Type::Number => {
                    let asked = value.as_number();
                    let went = param.range.as_ref().map_or(asked, |range| {
                        let went = asked.clamp(range.least, range.most);
                        // Said once for each block in a run, so a loop doesn't fill the console.
                        let place = self.step.saturating_sub(1);
                        let past = asked < range.least || asked > range.most;
                        if past
                            && let Some(words) = range.past.words(asked, went)
                            && world.first_past_end(place)
                        {
                            world.print(&words);
                        }
                        went
                    });
                    Value::number(param.places.round(went))
                }
                Type::String => Value::String(value.to_string()),
                // A part's command never takes a list: no driver can declare one.
                Type::Boolean | Type::List(_) => value,
            });
        }
        Ok(Act::new(command.name.clone(), values))
    }
}

/// Which reading a step gives, and how.
struct Read {
    field: usize,
    gives: Type,
    change: Option<Change>,
    places: Places,
}

/// Rounds to hundredths, as closer than that is only noise to a kid.
fn to_places(number: f64, parts: f64) -> f64 {
    (number * parts).round() / parts
}

/// Something the compiler promised isn't there.
/// A variable's name, as the kid wrote it.
fn variable_name(program: &Program, place: usize) -> String {
    let name = program.variable_names.get(place);
    name.map_or_else(|| UNNAMED_LIST.to_owned(), Clone::clone)
}

/// The number in a list that is furthest one way, less or greater, and where it comes first.
/// `None` for an empty list.
fn furthest(numbers: &[f64], way: Ordering) -> Option<(f64, Option<usize>)> {
    let mut found: Option<(f64, usize)> = None;
    for (place, &number) in numbers.iter().enumerate() {
        let further = found.is_none_or(|(best, _)| number.partial_cmp(&best) == Some(way));
        if further {
            found = Some((number, place));
        }
    }
    found.map(|(number, place)| (number, Some(place)))
}

/// A list was given more items than it can hold.
fn full(list: String) -> BlockError {
    let most = MOST_ITEMS;
    BlockError::ListFull { list, most }
}

/// A list has no item at the position a block asked for.
fn no_item(missing: Missing, list: String, found: &List, position: &Value) -> BlockError {
    let position = position.to_string();
    match missing {
        Missing::NotWhole => BlockError::BadPosition { position },
        Missing::PastEnd => BlockError::NoSuchItem {
            list,
            length: found.len(),
            position,
        },
    }
}

fn internal(detail: String) -> ZonkError {
    Internal { detail }.into()
}

/// A sound to turn on and the command that turns it off.
type Sound = (DeviceId, (Act, Act));

/// The next note of a tune or part of some Morse code: what to turn on, if anything, for how many
/// seconds, and how long it is quiet at its end. `None` when there are no more.
fn next_sound(
    program: &Program,
    playing: &Playing,
    place: usize,
    world: &World,
) -> Result<Option<(Option<Sound>, f64, f64)>, ZonkError> {
    let next = match *playing {
        Playing::Tune {
            device,
            ref command,
            tune,
        } => match program.tunes.get(tune).and_then(|notes| notes.get(place)) {
            Some(note) => {
                let seconds = world.beats_last(note.beats);
                let sound = match note.hz {
                    Some(hz) => {
                        let act = Act::new(command.name.clone(), vec![Value::number(hz)]);
                        Some((device, (act, undo(command)?)))
                    }
                    None => None,
                };
                Some((sound, seconds, gap(seconds)))
            }
            None => None,
        },
        Playing::Morse {
            device,
            ref command,
            ref on,
            code,
        } => match program.morse.get(code).and_then(|steps| steps.get(place)) {
            Some(step) => {
                let seconds = world.units_last(step.units);
                let sound = if step.on {
                    let act = Act::new(command.name.clone(), on.to_vec());
                    Some((device, (act, undo(command)?)))
                } else {
                    None
                };
                Some((sound, seconds, 0.0))
            }
            None => None,
        },
    };
    Ok(next)
}

/// What undoes a command that is sent for a while. Its driver must name one.
fn undo(command: &Command) -> Result<Act, ZonkError> {
    let undo = command.undo.as_ref().ok_or_else(|| {
        internal(format!(
            "nothing undoes {}, so it can't be sent for a while",
            command.name
        ))
    })?;
    Ok(Act::new(undo.command.clone(), undo.values.to_vec()))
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

    const fn at(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    fn waiting(waiting: Waiting) -> ScriptRun {
        ScriptRun {
            running: true,
            waiting,
            ..ScriptRun::default()
        }
    }

    #[test]
    fn a_call_to_a_function_that_isnt_there_is_a_mistake_inside_zonk() {
        let mut run = waiting(Waiting::No);
        let error = run.call(&Program::default(), 3).unwrap_err();
        match error.downcast_ref() {
            Some(Internal { detail }) => {
                assert!(detail.contains("function 3"), "{detail}");
            }
            _ => panic!("{error:?}"),
        }
        assert!(run.frames.is_empty());
    }

    #[test]
    fn a_script_is_ready_when_its_wait_is_over() {
        let used = Use::new(DeviceId::new(1), 7);
        assert_eq!(ScriptRun::default().ready(at(0), 0), Ready::No);
        assert_eq!(waiting(Waiting::No).ready(at(0), 0), Ready::Now);
        assert_eq!(waiting(Waiting::Tick(3)).ready(at(0), 3), Ready::No);
        assert_eq!(
            waiting(Waiting::Tick(3)).ready(at(0), 4),
            Ready::WaitOver(None)
        );
        let until = waiting(Waiting::Until(at(50)));
        assert_eq!(until.ready(at(49), 0), Ready::No);
        assert_eq!(until.ready(at(50), 0), Ready::WaitOver(None));
        let slow = waiting(Waiting::Slow(at(50)));
        assert_eq!(slow.ready(at(50), 0), Ready::WaitOver(None));
        let sound = waiting(Waiting::Sound {
            used: Some(used),
            quiet: at(40),
            due: at(50),
        });
        assert_eq!(sound.ready(at(39), 0), Ready::No);
        assert_eq!(sound.ready(at(40), 0), Ready::WaitOver(Some(used)));
        let runs = vec![(2, 5)];
        assert_eq!(
            waiting(Waiting::Scripts(runs.clone())).ready(at(0), 0),
            Ready::Others(&runs)
        );
        assert_eq!(waiting(Waiting::Step).ready(at(0), 0), Ready::No);
        let answer = Waiting::Answer {
            order: 1,
            question: "Name?".into(),
            number: false,
        };
        assert_eq!(waiting(answer).ready(at(0), 0), Ready::No);
    }

    #[test]
    fn a_script_asked_to_start_begins_once_a_tick() {
        let mut script = waiting(Waiting::Step);
        script.ask_start(None);
        assert_eq!(script.ready(at(0), 0), Ready::Begin);
        script.begin(0, 4);
        script.ask_start(None);
        assert_eq!(script.ready(at(0), 4), Ready::No);
        assert_eq!(script.ready(at(0), 5), Ready::Begin);
    }

    #[test]
    fn a_note_that_went_quiet_still_waits_until_it_is_due() {
        let mut script = waiting(Waiting::Sound {
            used: Some(Use::new(DeviceId::new(0), 1)),
            quiet: at(40),
            due: at(50),
        });
        assert!(!script.end_wait(at(45), None));
        assert_eq!(script.ready(at(45), 0), Ready::WaitOver(None));
        assert!(script.end_wait(at(50), None));
        assert_eq!(script.waiting, Waiting::No);
    }

    #[test]
    fn after_waiting_for_others_a_script_counts_from_when_they_were_due() {
        let mut script = waiting(Waiting::Scripts(vec![(1, 1)]));
        script.due = Some(at(10));
        assert!(script.end_wait(at(90), Some(Some(at(70)))));
        assert_eq!(script.due, Some(at(70)));
        script.waiting = Waiting::Scripts(vec![(1, 1)]);
        assert!(script.end_wait(at(90), Some(None)));
        assert_eq!(script.due, Some(at(70)));
    }

    #[test]
    fn a_run_has_ended_when_it_stops_or_a_newer_one_replaces_it() {
        let mut script = ScriptRun::default();
        let first = script.ask_start(Some(at(20)));
        assert_eq!(script.has_ended(first), None);
        script.halt();
        assert_eq!(script.has_ended(first), Some(Some(at(20))));
        script.ask_start(None);
        assert_eq!(script.has_ended(first), Some(None));
    }

    #[test]
    fn a_script_asked_to_start_again_does_not_wait_for_others() {
        let mut script = waiting(Waiting::No);
        script.wait_for(vec![(1, 1)]);
        assert_eq!(script.waiting, Waiting::Scripts(vec![(1, 1)]));
        let mut script = waiting(Waiting::No);
        script.ask_start(None);
        script.wait_for(vec![(1, 1)]);
        assert_eq!(script.waiting, Waiting::No);
    }

    #[test]
    fn a_script_waking_up_needs_a_turn_at_its_time() {
        let tick = at(10);
        assert_eq!(ScriptRun::default().wakes_at(tick), None);
        assert_eq!(waiting(Waiting::No).wakes_at(tick), Some(tick));
        assert_eq!(waiting(Waiting::Tick(0)).wakes_at(tick), Some(tick));
        assert_eq!(waiting(Waiting::Until(at(30))).wakes_at(tick), Some(at(30)));
        let sound = |used| {
            waiting(Waiting::Sound {
                used,
                quiet: at(25),
                due: at(30),
            })
        };
        assert_eq!(sound(None).wakes_at(tick), Some(at(30)));
        let used = Some(Use::new(DeviceId::new(0), 1));
        assert_eq!(sound(used).wakes_at(tick), Some(at(25)));
        assert_eq!(waiting(Waiting::Step).wakes_at(tick), None);
        let mut starting = waiting(Waiting::Step);
        starting.ask_start(None);
        assert_eq!(starting.wakes_at(tick), Some(tick));
    }

    #[test]
    fn a_script_is_held_only_by_a_person_or_other_scripts() {
        assert!(waiting(Waiting::Step).is_held());
        assert!(waiting(Waiting::Scripts(Vec::new())).is_held());
        assert!(!waiting(Waiting::Until(at(5))).is_held());
        let mut starting = waiting(Waiting::Step);
        starting.ask_start(None);
        assert!(!starting.is_held());
    }

    #[test]
    fn a_lost_sensor_stops_the_script_until_it_answers() {
        let mut script = waiting(Waiting::No);
        script.lose_sensor(DeviceId::new(3));
        assert!(!script.is_running());
        assert_eq!(script.lost_sensor(), Some(DeviceId::new(3)));
    }

    #[test]
    fn leaving_a_pause_or_a_slow_wait_only_changes_a_script_that_has_one() {
        let mut script = waiting(Waiting::Step);
        script.leave_pause();
        assert_eq!(script.waiting, Waiting::No);
        assert_eq!(script.passed, 1);
        let mut script = waiting(Waiting::Until(at(5)));
        script.leave_pause();
        script.end_slow_wait();
        assert_eq!(script.waiting, Waiting::Until(at(5)));
        let mut script = waiting(Waiting::Slow(at(5)));
        script.end_slow_wait();
        assert_eq!(script.waiting, Waiting::No);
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
