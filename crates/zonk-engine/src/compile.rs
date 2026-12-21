//! Turns a project's blocks into steps, and finds mistakes before anything runs.

use std::collections::BTreeMap;

use zonk_errors::ZonkError;

use crate::{
    music::{note_hz, read_morse, read_tune},
    program::{
        Comparison, Device, DeviceId, Does, Event, FunctionCode, Math, Problem, Program, Scale,
        Script, Step, Stop, Unit,
    },
    project::{Block, Field, Function, Project, with_room},
    value::{Type, Value},
};

const FURTHEST_CM: f64 = 350.0;
/// Levels, such as light or moisture, run from 0 to this.
const HIGHEST_LEVEL: f64 = 100.0;
const MOST_SCRIPTS: usize = 200;
/// As long as a line in the log. Comparing much longer text would hold up other scripts.
const LONGEST_TEXT: usize = 200;
/// The block that makes a function. Students build its blocks under it.
const FUNCTION_BLOCK: &str = "zonk_function";

/// A block that a module file describes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleBlock {
    /// The module's ID.
    pub module: String,
    /// The module's name, for messages.
    pub name: String,
    /// The part of the module it uses.
    pub signal: String,
    /// What it does with that part.
    pub action: Action,
    /// The sockets the module can be plugged into.
    pub sockets: Vec<String>,
}

/// What a module's block can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Turns a light or relay on or off.
    Set,
    /// Flashes Morse code.
    FlashMorse,
    /// Says whether something is on or pressed.
    IsOn,
    /// Starts a stack when something turns on.
    TurnedOn,
    /// Plays a note for a time.
    PlayNote,
    /// Starts a tone.
    StartTone,
    /// Stops the sound.
    StopTone,
    /// Plays a tune.
    PlayTune,
    /// Plays Morse code.
    PlayMorse,
    /// Measures distance.
    Distance,
    /// Starts a stack when something comes closer.
    CloserThan,
    /// Gives a level from 0 to 100.
    Level,
    /// Gives the temperature.
    Temperature,
    /// Gives the humidity.
    Humidity,
    /// Starts a stack when a level goes above or below a number, as the block's choice says.
    Passes,
    /// Shows text on a screen's line.
    Show,
    /// Clears a screen.
    ClearScreen,
    /// Sets a screen's backlight color.
    ScreenColor,
    /// Turns a servo to an angle.
    TurnServo,
    /// Gives the angle a servo was last told.
    ServoAngle,
}

/// The module blocks that are available, by block type.
pub type Catalog = BTreeMap<String, ModuleBlock>;

impl Program {
    /// Reads a saved project and gets it ready to run.
    pub fn read(text: &str, catalog: &Catalog) -> Result<Self, Problem> {
        let mut project = Project::read(text)?;
        upgrade_older_blocks(&mut project, catalog);
        with_room(|| Compiler::new(&project, catalog).compile())?
    }
}

/// The ends of the types of blocks that Zonk once had, and the choice their newer block makes.
const OLDER_LEVEL_EVENTS: [(&str, &str); 2] = [(":when_above", "above"), (":when_below", "below")];
/// The end of the type of the block that took their place.
const LEVEL_EVENT: &str = ":when_level";
/// "repeat while" or "repeat until", with a choice.
const REPEAT_WHILE_UNTIL: &str = "zonk_repeat_while_until";
/// The block "repeat until" was before it had a choice.
const OLDER_REPEAT_UNTIL: &str = "zonk_repeat_until";

/// Projects saved when "goes above" and "goes below" were two blocks still run: each becomes the
/// one block with its choice. So does "repeat until", from before it could be "repeat while". The
/// editor does the same when it opens them.
fn upgrade_older_blocks(project: &mut Project, catalog: &Catalog) {
    for block in &mut project.blocks {
        if block.kind == OLDER_REPEAT_UNTIL {
            block.kind = REPEAT_WHILE_UNTIL.into();
            block
                .fields
                .insert("MODE".into(), Field::Text("until".into()));
            continue;
        }
        if catalog.contains_key(&block.kind) {
            continue;
        }
        for (ending, compare) in OLDER_LEVEL_EVENTS {
            let Some(module) = block.kind.strip_suffix(ending) else {
                continue;
            };
            let newer = format!("{module}{LEVEL_EVENT}");
            if catalog
                .get(&newer)
                .is_some_and(|found| found.action == Action::Passes)
            {
                block.kind = newer;
                block
                    .fields
                    .insert("COMPARE".into(), Field::Text(compare.into()));
                break;
            }
        }
    }
}

type Outcome<T = ()> = Result<T, Problem>;

struct Compiler<'a> {
    project: &'a Project,
    catalog: &'a Catalog,
    program: Program,
    variables: BTreeMap<String, usize>,
    /// The type of each variable, in the order of their numbers.
    variable_kinds: Vec<Type>,
    messages: BTreeMap<String, usize>,
    tunes: BTreeMap<String, usize>,
    /// The module on each socket: its ID and name.
    sockets: BTreeMap<String, (String, String)>,
    /// The function blocks, by the ID of the function each one makes.
    definitions: BTreeMap<&'a str, Vec<&'a Block>>,
    /// Each function's number in the program, by its ID.
    function_numbers: BTreeMap<String, usize>,
    /// The functions used, in the order of their numbers, and the first block that used each.
    used: Vec<(&'a Function, &'a Block)>,
    /// The function whose blocks are being read, and its number.
    current: Option<(usize, &'a Function)>,
    /// The loops around the block being read, innermost last: whether each is a repeat, and its
    /// "stop this loop" steps, which go to the step after it.
    loops: Vec<(bool, Vec<usize>)>,
}

/// One of a function's inputs, found for a block that uses it.
struct InputUse<'a> {
    place: usize,
    kind: Type,
    name: &'a str,
}

impl<'a> Compiler<'a> {
    fn new(project: &'a Project, catalog: &'a Catalog) -> Self {
        Self {
            project,
            catalog,
            program: Program::default(),
            variables: BTreeMap::new(),
            variable_kinds: Vec::new(),
            messages: BTreeMap::new(),
            tunes: BTreeMap::new(),
            sockets: BTreeMap::new(),
            definitions: BTreeMap::new(),
            function_numbers: BTreeMap::new(),
            used: Vec::new(),
            current: None,
            loops: Vec::new(),
        }
    }

    fn compile(mut self) -> Outcome<Program> {
        for &top in &self.project.tops {
            let block = self.block(top)?;
            if block.kind == FUNCTION_BLOCK
                && let Ok(id) = choice(block, "FUNCTION")
            {
                self.definitions.entry(id).or_default().push(block);
            }
        }
        for &top in &self.project.tops {
            let block = self.block(top)?;
            let Some(event) = self.event(block)? else {
                continue;
            };
            let first_step = self.here();
            self.stack(block.next)?;
            self.step(block, Does::End);
            self.begins(first_step, block);
            self.program.scripts.push(Script {
                event,
                first_step,
                block: block.id.clone(),
            });
            if self.program.scripts.len() > MOST_SCRIPTS {
                let detail = format!("more than {MOST_SCRIPTS} scripts");
                return Err(ZonkError::ProjectTooBig { detail }.into());
            }
        }
        let can_start = |script: &Script| !matches!(script.event, Event::Message(_));
        if !self.program.scripts.iter().any(can_start) {
            return Err(ZonkError::NothingToStart.into());
        }
        // A function's blocks can use more functions, which join the end of the list.
        let mut place = 0;
        while place < self.used.len() {
            self.function_body(place)?;
            place = place.saturating_add(1);
        }
        self.program.variables = self
            .variable_kinds
            .iter()
            .map(|&kind| Value::starting(kind))
            .collect();
        Ok(self.program)
    }

    /// Adds the steps of a function that something uses.
    fn function_body(&mut self, place: usize) -> Outcome {
        let Some(&(function, first_use)) = self.used.get(place) else {
            return Ok(());
        };
        let define = match self
            .definitions
            .get(function.id.as_str())
            .map(Vec::as_slice)
        {
            Some([one]) => *one,
            Some([_, second, ..]) => {
                let name = function.name.clone();
                return Err(at(second, ZonkError::FunctionTwice { function: name }));
            }
            _ => {
                let name = function.name.clone();
                return Err(at(
                    first_use,
                    ZonkError::FunctionHasNoBlocks { function: name },
                ));
            }
        };
        let first_step = self.here();
        self.current = Some((place, function));
        self.stack(define.next)?;
        self.current = None;
        self.step(define, Does::Return { value: false });
        self.begins(first_step, define);
        if let Some(code) = self.program.functions.get_mut(place) {
            code.first_step = first_step;
        }
        match function.gives {
            Some(kind) if !self.always_returns(define.next)? => Err(at(
                define,
                ZonkError::MissingReturn {
                    function: function.name.clone(),
                    kind: kind.name().into(),
                },
            )),
            _ => Ok(()),
        }
    }

    /// Whether a stack never reaches its end without a return: it returns, stops or loops for
    /// ever on every path.
    fn always_returns(&self, first: Option<usize>) -> Outcome<bool> {
        let mut next = first;
        while let Some(place) = next {
            let block = self.block(place)?;
            let ends = match block.kind.as_str() {
                "zonk_return" | "zonk_return_value" => true,
                "zonk_forever" => !self.leaves_loop(block.inputs.get("DO").copied())?,
                "zonk_stop" => matches!(choice(block, "WHAT"), Ok("this" | "all")),
                "zonk_if_else" => {
                    self.always_returns(block.inputs.get("DO").copied())?
                        && self.always_returns(block.inputs.get("ELSE").copied())?
                }
                _ => false,
            };
            if ends {
                return Ok(true);
            }
            next = block.next;
        }
        Ok(false)
    }

    /// Whether a loop's blocks can stop it with "stop this loop". One inside a loop inside it
    /// stops only that loop.
    fn leaves_loop(&self, first: Option<usize>) -> Outcome<bool> {
        let mut next = first;
        while let Some(place) = next {
            let block = self.block(place)?;
            let leaves = match block.kind.as_str() {
                "zonk_stop" => matches!(choice(block, "WHAT"), Ok("loop")),
                "zonk_if" | "zonk_if_else" => {
                    self.leaves_loop(block.inputs.get("DO").copied())?
                        || self.leaves_loop(block.inputs.get("ELSE").copied())?
                }
                _ => false,
            };
            if leaves {
                return Ok(true);
            }
            next = block.next;
        }
        Ok(false)
    }

    /// The function a block uses, and its number. The first use puts it on the list to read.
    fn function(&mut self, block: &'a Block) -> Outcome<(usize, &'a Function)> {
        let id = choice(block, "FUNCTION")?;
        let project = self.project;
        let found = project.functions.iter().find(|found| found.id == id);
        let found = found.ok_or_else(|| at(block, ZonkError::UnknownFunction))?;
        let place = number_of(&mut self.function_numbers, id);
        if place == self.used.len() {
            self.used.push((found, block));
            self.program.functions.push(FunctionCode {
                name: found.name.clone(),
                inputs: found
                    .inputs
                    .iter()
                    .map(|input| input.name.clone())
                    .collect(),
                gives: found.gives,
                first_step: 0,
            });
        }
        Ok((place, found))
    }

    /// Adds the steps that leave each input a block puts in a function, oldest first.
    fn arguments(&mut self, block: &'a Block, function: &Function) -> Outcome {
        for input in &function.inputs {
            self.value(block, &format!("IN_{}", input.id), input.kind)?;
        }
        Ok(())
    }

    /// The input of the function being read that a block names. `InputOutside` if the input is
    /// another function's, or the block isn't in a function.
    fn input(&self, block: &Block) -> Outcome<InputUse<'a>> {
        let id = choice(block, "INPUT")?;
        let project = self.project;
        let current = self.current.map(|(_, function)| function);
        // The function being read comes first, in case two have an input with the same ID.
        let owner = current
            .into_iter()
            .chain(&project.functions)
            .find_map(|function| {
                let place = function.inputs.iter().position(|input| input.id == id)?;
                Some((function, place, function.inputs.get(place)?))
            });
        let Some((owner, place, input)) = owner else {
            return Err(unknown_choice(block, id));
        };
        match self.current {
            Some((_, current)) if current.id == owner.id => Ok(InputUse {
                place,
                kind: input.kind,
                name: &input.name,
            }),
            _ => Err(at(
                block,
                ZonkError::InputOutside {
                    input: input.name.clone(),
                    function: owner.name.clone(),
                },
            )),
        }
    }

    /// A return block, which has to match what its function gives back.
    fn return_steps(&mut self, block: &'a Block) -> Outcome {
        let Some((_, function)) = self.current else {
            return Err(at(block, ZonkError::ReturnOutside));
        };
        let name = || function.name.clone();
        match (block.kind == "zonk_return_value", function.gives) {
            (true, Some(kind)) => {
                self.value(block, "VALUE", kind)?;
                self.step(block, Does::Return { value: true });
                Ok(())
            }
            (false, None) => {
                self.step(block, Does::Return { value: false });
                Ok(())
            }
            (true, None) => Err(at(block, ZonkError::ReturnHasValue { function: name() })),
            (false, Some(kind)) => Err(at(
                block,
                ZonkError::ReturnNeedsValue {
                    function: name(),
                    kind: kind.name().into(),
                },
            )),
        }
    }

    /// The event a block waits for. `None` if it isn't an event block.
    fn event(&mut self, block: &Block) -> Outcome<Option<Event>> {
        Ok(Some(match block.kind.as_str() {
            "zonk_when_started" => Event::Started,
            "zonk_when_received" => Event::Message(self.message(block)?),
            kind => match self.catalog.get(kind).map(|found| (found, found.action)) {
                Some((found, Action::TurnedOn)) => Event::TurnedOn(self.device(block, found)?),
                Some((found, Action::CloserThan)) => {
                    let limit = number_field(block, "LIMIT")? * unit(block)?.centimeters();
                    Event::CloserThan(self.device(block, found)?, limit.clamp(0.0, FURTHEST_CM))
                }
                Some((found, Action::Passes)) => {
                    let limit = number_field(block, "LIMIT")?.clamp(0.0, HIGHEST_LEVEL);
                    let device = self.device(block, found)?;
                    match choice(block, "COMPARE")? {
                        "above" => Event::Above(device, limit),
                        "below" => Event::Below(device, limit),
                        other => return Err(unknown_choice(block, other)),
                    }
                }
                _ => return Ok(None),
            },
        }))
    }

    fn stack(&mut self, first: Option<usize>) -> Outcome {
        let mut next = first;
        while let Some(place) = next {
            let block = self.block(place)?;
            self.statement(block)?;
            next = block.next;
        }
        Ok(())
    }

    fn statement(&mut self, block: &'a Block) -> Outcome {
        let first = self.here();
        self.statement_steps(block)?;
        self.pause_at(first, block);
        Ok(())
    }

    fn statement_steps(&mut self, block: &'a Block) -> Outcome {
        match block.kind.as_str() {
            "zonk_wait" => self.with_number(block, "SECONDS", Does::Wait),
            "zonk_wait_until" => {
                let look = self.here();
                self.condition(block)?;
                let check = self.step(block, Does::JumpIfFalse(0));
                let done = self.step(block, Does::Jump(0));
                self.fix(check, Does::JumpIfFalse(self.here()));
                self.step(block, Does::LookAgain(look));
                self.fix(done, Does::Jump(self.here()));
                Ok(())
            }
            "zonk_repeat" => {
                self.value(block, "TIMES", Type::Number)?;
                let start = self.step(block, Does::Repeat(0));
                let body = self.here();
                let leaves = self.loop_body(block, true)?;
                let again = self.step(block, Does::RepeatAgain(body));
                self.pause_at(again, block);
                self.fix(start, Does::Repeat(self.here()));
                self.leave_to_here(&leaves, true);
                Ok(())
            }
            REPEAT_WHILE_UNTIL => {
                let until = match choice(block, "MODE")? {
                    "while" => false,
                    "until" => true,
                    other => return Err(unknown_choice(block, other)),
                };
                let look = self.here();
                self.condition(block)?;
                if until {
                    self.step(block, Does::Not);
                }
                let check = self.step(block, Does::JumpIfFalse(0));
                let leaves = self.loop_body(block, false)?;
                self.step(block, Does::NextPass(look));
                self.fix(check, Does::JumpIfFalse(self.here()));
                self.leave_to_here(&leaves, false);
                Ok(())
            }
            "zonk_forever" => {
                // A step of its own, so there is a place to pause before what is inside.
                let body = self.here().saturating_add(1);
                self.step(block, Does::Jump(body));
                let leaves = self.loop_body(block, false)?;
                let again = self.step(block, Does::NextPass(body));
                self.pause_at(again, block);
                self.leave_to_here(&leaves, false);
                Ok(())
            }
            "zonk_if" => {
                self.condition(block)?;
                let check = self.step(block, Does::JumpIfFalse(0));
                self.inside(block, "DO")?;
                self.fix(check, Does::JumpIfFalse(self.here()));
                Ok(())
            }
            "zonk_if_else" => {
                self.condition(block)?;
                let check = self.step(block, Does::JumpIfFalse(0));
                self.inside(block, "DO")?;
                let end = self.step(block, Does::Jump(0));
                self.fix(check, Does::JumpIfFalse(self.here()));
                self.inside(block, "ELSE")?;
                self.fix(end, Does::Jump(self.here()));
                Ok(())
            }
            "zonk_stop" => {
                let what = match choice(block, "WHAT")? {
                    "loop" => {
                        let repeat = match self.loops.last() {
                            Some(&(repeat, _)) => repeat,
                            None => return Err(at(block, ZonkError::StopLoopOutside)),
                        };
                        let leave = self.step(block, Does::LeaveLoop { to: 0, repeat });
                        if let Some((_, leaves)) = self.loops.last_mut() {
                            leaves.push(leave);
                        }
                        return Ok(());
                    }
                    "this" => Stop::This,
                    "others" => Stop::Others,
                    "all" => Stop::All,
                    other => return Err(unknown_choice(block, other)),
                };
                self.step(block, Does::Stop(what));
                Ok(())
            }
            "zonk_broadcast" | "zonk_broadcast_wait" => {
                let message = self.message(block)?;
                let wait = block.kind == "zonk_broadcast_wait";
                self.step(block, Does::Broadcast { message, wait });
                Ok(())
            }
            "variables_set" => {
                let (variable, kind) = self.variable(block)?;
                self.value(block, "VALUE", kind)?;
                self.step(block, Does::SetVariable(variable));
                Ok(())
            }
            "math_change" => {
                let (variable, kind) = self.variable(block)?;
                if kind != Type::Number {
                    let id = named(block, "VAR")?;
                    let saved = self.project.variables.iter().find(|saved| saved.id == id);
                    let error = ZonkError::ChangeNotNumber {
                        variable: saved.map_or(id, |saved| &saved.name).to_owned(),
                        kind: kind.name().into(),
                    };
                    return Err(at(block, error));
                }
                self.with_number(block, "DELTA", Does::ChangeVariable(variable))
            }
            "zonk_log" => {
                self.any_value(block, "TEXT")?;
                self.step(block, Does::Log);
                Ok(())
            }
            "zonk_print" => {
                self.any_value(block, "TEXT")?;
                self.step(block, Does::Print);
                Ok(())
            }
            "zonk_reset_timer" => {
                self.step(block, Does::ResetTimer);
                Ok(())
            }
            "zonk_set_tempo" => self.with_number(block, "TEMPO", Does::SetTempo),
            "zonk_set_morse_dot" => self.with_number(block, "SECONDS", Does::SetMorseDot),
            "zonk_call" => {
                let (place, function) = self.function(block)?;
                self.arguments(block, function)?;
                self.step(block, Does::Call(place));
                if function.gives.is_some() {
                    // Using a function only for what it does throws its answer away.
                    self.step(block, Does::Forget);
                }
                Ok(())
            }
            "zonk_return" | "zonk_return_value" => self.return_steps(block),
            "zonk_set_input" => {
                let input = self.input(block)?;
                self.value(block, "VALUE", input.kind)?;
                self.step(block, Does::SetInput(input.place));
                Ok(())
            }
            "zonk_change_input" => {
                let input = self.input(block)?;
                if input.kind != Type::Number {
                    let error = ZonkError::ChangeNotNumber {
                        variable: input.name.to_owned(),
                        kind: input.kind.name().into(),
                    };
                    return Err(at(block, error));
                }
                self.with_number(block, "DELTA", Does::ChangeInput(input.place))
            }
            _ => self.module_statement(block),
        }
    }

    fn module_statement(&mut self, block: &'a Block) -> Outcome {
        let Some(found) = self.catalog.get(&block.kind) else {
            return Err(unknown_block(block));
        };
        let device = self.device(block, found)?;
        let does = match found.action {
            Action::Set => match choice(block, "STATE")? {
                "on" => Does::SetLight(device, true),
                "off" => Does::SetLight(device, false),
                other => return Err(unknown_choice(block, other)),
            },
            Action::FlashMorse | Action::PlayMorse => {
                let steps = read_morse(choice(block, "CODE")?).map_err(|error| at(block, error))?;
                self.program.morse.push(steps);
                let code = self.program.morse.len().saturating_sub(1);
                if found.action == Action::PlayMorse {
                    Does::PlayMorse(device, code)
                } else {
                    Does::FlashMorse(device, code)
                }
            }
            Action::PlayNote => {
                let name = choice(block, "NOTE")?;
                let hz = note_hz(name).ok_or_else(|| unknown_choice(block, name))?;
                return self.with_number(block, "SECONDS", Does::PlayNote(device, hz));
            }
            Action::StartTone => return self.with_number(block, "HZ", Does::StartTone(device)),
            Action::StopTone => Does::StopTone(device),
            Action::PlayTune => Does::PlayTune(device, self.tune(block)?),
            Action::Show => {
                let line = match choice(block, "LINE")? {
                    "1" => 1,
                    "2" => 2,
                    other => return Err(unknown_choice(block, other)),
                };
                self.any_value(block, "TEXT")?;
                Does::Show(device, line)
            }
            Action::ClearScreen => Does::ClearScreen(device),
            Action::TurnServo => {
                return self.with_number(block, "DEGREES", Does::TurnServo(device));
            }
            Action::ScreenColor => {
                use Type::Number;
                self.takes(
                    block,
                    &[("RED", Number), ("GREEN", Number), ("BLUE", Number)],
                )?;
                Does::ScreenColor(device)
            }
            Action::IsOn
            | Action::TurnedOn
            | Action::Distance
            | Action::CloserThan
            | Action::Level
            | Action::ServoAngle
            | Action::Temperature
            | Action::Humidity
            | Action::Passes => {
                return Err(unknown_block(block));
            }
        };
        self.step(block, does);
        Ok(())
    }

    /// Adds the steps that leave the value of a block in a slot, and returns its type.
    fn expression(&mut self, block: &'a Block) -> Outcome<Type> {
        use Type::{Boolean, Number, String};
        let first = self.here();
        let (does, gives) = match block.kind.as_str() {
            "zonk_number" => (
                Does::Give(Value::number(number_field(block, "NUM")?)),
                Number,
            ),
            "zonk_text" => (
                Does::Give(Value::String(
                    choice(block, "TEXT")?.chars().take(LONGEST_TEXT).collect(),
                )),
                String,
            ),
            "zonk_boolean" => {
                let boolean = match choice(block, "BOOL")? {
                    "true" => true,
                    "false" => false,
                    other => return Err(unknown_choice(block, other)),
                };
                (Does::Give(Value::Boolean(boolean)), Boolean)
            }
            "variables_get" => {
                let (variable, kind) = self.variable(block)?;
                (Does::Variable(variable), kind)
            }
            "zonk_timer" => (Does::Timer, Number),
            "zonk_call_value" => {
                let (place, function) = self.function(block)?;
                let Some(gives) = function.gives else {
                    let name = function.name.clone();
                    return Err(at(block, ZonkError::GivesNothing { function: name }));
                };
                self.arguments(block, function)?;
                (Does::Call(place), gives)
            }
            "zonk_input" => {
                let input = self.input(block)?;
                (Does::Input(input.place), input.kind)
            }
            "zonk_math" => {
                let math = match choice(block, "OP")? {
                    "plus" => Math::Plus,
                    "minus" => Math::Minus,
                    "times" => Math::Times,
                    "divide" => Math::Divide,
                    other => return Err(unknown_choice(block, other)),
                };
                self.takes(block, &[("A", Number), ("B", Number)])?;
                (Does::Math(math), Number)
            }
            "zonk_remainder" => {
                self.takes(block, &[("A", Number), ("B", Number)])?;
                (Does::Math(Math::Remainder), Number)
            }
            "zonk_random" => {
                self.takes(block, &[("FROM", Number), ("TO", Number)])?;
                (Does::Math(Math::Random), Number)
            }
            "zonk_round" => {
                self.takes(block, &[("NUMBER", Number)])?;
                (Does::Round, Number)
            }
            "zonk_compare" => {
                let comparison = match choice(block, "OP")? {
                    "less" => Comparison::Less,
                    "less_or_equal" => Comparison::LessOrEqual,
                    "equal" => Comparison::Equal,
                    "not_equal" => Comparison::NotEqual,
                    "more_or_equal" => Comparison::MoreOrEqual,
                    "more" => Comparison::More,
                    other => return Err(unknown_choice(block, other)),
                };
                let left = self.any_value(block, "A")?;
                let in_order = !matches!(comparison, Comparison::Equal | Comparison::NotEqual);
                if in_order && left == Boolean {
                    return Err(at(block, ZonkError::CannotOrder));
                }
                self.value(block, "B", left)?;
                (Does::Compare(comparison), Boolean)
            }
            "zonk_and" | "zonk_or" => {
                self.truth(block, "A")?;
                self.truth(block, "B")?;
                let does = if block.kind == "zonk_and" {
                    Does::And
                } else {
                    Does::Or
                };
                (does, Boolean)
            }
            "zonk_not" => {
                self.truth(block, "A")?;
                (Does::Not, Boolean)
            }
            "zonk_join" => {
                self.takes(block, &[("A", String), ("B", String)])?;
                (Does::Join, String)
            }
            "zonk_string_times" => {
                self.takes(block, &[("TEXT", String), ("TIMES", Number)])?;
                (Does::RepeatString, String)
            }
            "zonk_contains" => {
                self.takes(block, &[("TEXT", String), ("PART", String)])?;
                (Does::Contains, Boolean)
            }
            "zonk_length" => {
                self.takes(block, &[("TEXT", String)])?;
                (Does::Length, Number)
            }
            "zonk_lowercase" => {
                self.takes(block, &[("TEXT", String)])?;
                (Does::Lowercase, String)
            }
            "zonk_as_number" => {
                self.takes(block, &[("TEXT", String)])?;
                (Does::ToNumber, Number)
            }
            "zonk_is_number" => {
                self.takes(block, &[("TEXT", String)])?;
                (Does::IsNumber, Boolean)
            }
            "zonk_number_as_string" => {
                self.takes(block, &[("NUMBER", Number)])?;
                (Does::Written, String)
            }
            "zonk_boolean_as_string" => {
                self.takes(block, &[("VALUE", Boolean)])?;
                (Does::Written, String)
            }
            "zonk_format" => {
                self.takes(block, &[("NUMBER", Number), ("PLACES", Number)])?;
                (Does::Format, String)
            }
            "zonk_ask" => {
                self.takes(block, &[("QUESTION", String)])?;
                (Does::Ask { number: false }, String)
            }
            "zonk_ask_number" => {
                self.takes(block, &[("QUESTION", String)])?;
                (Does::Ask { number: true }, Number)
            }
            kind => match self.catalog.get(kind).map(|found| (found, found.action)) {
                Some((found, Action::IsOn)) => (Does::IsOn(self.device(block, found)?), Boolean),
                Some((found, Action::Distance)) => (
                    Does::Distance(self.device(block, found)?, unit(block)?),
                    Number,
                ),
                Some((found, Action::Level)) => (Does::Level(self.device(block, found)?), Number),
                Some((found, Action::ServoAngle)) => {
                    (Does::ServoAngle(self.device(block, found)?), Number)
                }
                Some((found, Action::Temperature)) => (
                    Does::Temperature(self.device(block, found)?, scale(block)?),
                    Number,
                ),
                Some((found, Action::Humidity)) => {
                    (Does::Humidity(self.device(block, found)?), Number)
                }
                _ => return Err(unknown_block(block)),
            },
        };
        self.step(block, does);
        self.begins(first, block);
        Ok(gives)
    }

    /// Fills slots that must each hold a value of a type.
    fn takes(&mut self, block: &'a Block, slots: &[(&str, Type)]) -> Outcome {
        for &(slot, wanted) in slots {
            self.value(block, slot, wanted)?;
        }
        Ok(())
    }

    fn with_number(&mut self, block: &'a Block, slot: &str, does: Does) -> Outcome {
        self.value(block, slot, Type::Number)?;
        self.step(block, does);
        Ok(())
    }

    /// A slot that must hold a value of this type.
    fn value(&mut self, block: &'a Block, slot: &str, wanted: Type) -> Outcome {
        let inside = self.inside_slot(block, slot)?;
        let found = self.expression(inside)?;
        if found == wanted {
            Ok(())
        } else {
            let error = ZonkError::WrongType {
                needs: wanted.name().into(),
                found: found.name().into(),
            };
            Err(at(inside, error))
        }
    }

    /// A slot that must hold a value of any type. Returns the type.
    fn any_value(&mut self, block: &'a Block, slot: &str) -> Outcome<Type> {
        let inside = self.inside_slot(block, slot)?;
        self.expression(inside)
    }

    fn inside_slot(&self, block: &'a Block, slot: &str) -> Outcome<&'a Block> {
        let inside = block
            .inputs
            .get(slot)
            .ok_or_else(|| at(block, ZonkError::EmptySlot))?;
        self.block(*inside)
    }

    /// A slot for a boolean. Empty counts as false, as in Scratch.
    fn truth(&mut self, block: &'a Block, slot: &str) -> Outcome {
        if block.inputs.contains_key(slot) {
            self.value(block, slot, Type::Boolean)
        } else {
            self.step(block, Does::Give(Value::Boolean(false)));
            Ok(())
        }
    }

    fn condition(&mut self, block: &'a Block) -> Outcome {
        self.truth(block, "CONDITION")
    }

    fn inside(&mut self, block: &Block, slot: &str) -> Outcome {
        self.stack(block.inputs.get(slot).copied())
    }

    /// Reads the blocks inside a loop. Returns its "stop this loop" steps, to point past its end.
    fn loop_body(&mut self, block: &Block, repeat: bool) -> Outcome<Vec<usize>> {
        self.loops.push((repeat, Vec::new()));
        let read = self.inside(block, "DO");
        let leaves = self
            .loops
            .pop()
            .map(|(_, leaves)| leaves)
            .unwrap_or_default();
        read.map(|()| leaves)
    }

    /// Points "stop this loop" steps at the next step, which comes after their loop.
    fn leave_to_here(&mut self, leaves: &[usize], repeat: bool) {
        let to = self.here();
        for &leave in leaves {
            self.fix(leave, Does::LeaveLoop { to, repeat });
        }
    }

    fn device(&mut self, block: &Block, found: &ModuleBlock) -> Outcome<DeviceId> {
        let socket = choice(block, "SOCKET")?;
        if !found.sockets.iter().any(|allowed| allowed == socket) {
            return Err(at(
                block,
                ZonkError::WrongSocket {
                    module: found.name.clone(),
                    socket: socket.to_owned(),
                },
            ));
        }
        let (other_id, other_name) = self
            .sockets
            .entry(socket.to_owned())
            .or_insert_with(|| (found.module.clone(), found.name.clone()));
        if *other_id != found.module {
            return Err(at(
                block,
                ZonkError::SocketShared {
                    socket: socket.to_owned(),
                    first: other_name.clone(),
                    second: found.name.clone(),
                },
            ));
        }
        let device = Device {
            module: found.module.clone(),
            signal: found.signal.clone(),
            socket: socket.to_owned(),
        };
        let devices = &mut self.program.devices;
        Ok(devices
            .iter()
            .position(|known| *known == device)
            .unwrap_or_else(|| {
                devices.push(device);
                devices.len().saturating_sub(1)
            }))
    }

    /// A variable's number and type. One the project doesn't list is a number, as before types.
    fn variable(&mut self, block: &Block) -> Outcome<(usize, Type)> {
        let id = named(block, "VAR")?;
        let place = number_of(&mut self.variables, id);
        if place == self.variable_kinds.len() {
            let saved = self.project.variables.iter().find(|saved| saved.id == id);
            let kind = saved.map_or(Type::Number, |saved| saved.kind);
            self.variable_kinds.push(kind);
            let name = saved.map_or(id, |saved| saved.name.as_str());
            self.program.variable_names.push(name.to_owned());
        }
        // Each new variable's type was added above, so every variable has one.
        let kind = self.variable_kinds.get(place).copied();
        let missing = || ZonkError::Internal {
            detail: format!("variable {place} has no type"),
        };
        Ok((place, kind.ok_or_else(|| at(block, missing()))?))
    }

    fn message(&mut self, block: &Block) -> Outcome<usize> {
        Ok(number_of(&mut self.messages, named(block, "MESSAGE")?))
    }

    fn tune(&mut self, block: &Block) -> Outcome<usize> {
        let id = choice(block, "TUNE")?;
        if let Some(&known) = self.tunes.get(id) {
            return Ok(known);
        }
        let missing = || at(block, ZonkError::MissingTune);
        let tune = self.project.tunes.iter().find(|tune| tune.id == id);
        let tune = tune.ok_or_else(missing)?;
        let notes = read_tune(&tune.name, &tune.notes).map_err(|error| at(block, error))?;
        let place = self.program.tunes.len();
        self.program.tunes.push(notes);
        self.tunes.insert(id.to_owned(), place);
        Ok(place)
    }

    fn block(&self, place: usize) -> Outcome<&'a Block> {
        self.project.blocks.get(place).ok_or_else(|| {
            let detail = format!("no block at {place}");
            ZonkError::ProjectUnreadable { detail }.into()
        })
    }

    const fn here(&self) -> usize {
        self.program.steps.len()
    }

    /// Adds a step and returns its place.
    fn step(&mut self, block: &Block, does: Does) -> usize {
        let place = self.here();
        self.program.steps.push(Step {
            does,
            block: block.id.clone(),
            pause_at: None,
            begins: Vec::new(),
        });
        place
    }

    /// Makes a step one to pause before when going step by step.
    fn pause_at(&mut self, place: usize, block: &Block) {
        if let Some(step) = self.program.steps.get_mut(place) {
            step.pause_at = Some(block.id.clone());
        }
        self.begins(place, block);
    }

    /// Marks the step where a block's work begins. Blocks inside it were marked first, so it
    /// goes in front of them.
    fn begins(&mut self, place: usize, block: &Block) {
        if let Some(step) = self.program.steps.get_mut(place) {
            step.begins.insert(0, block.id.clone());
        }
    }

    /// Replaces a step whose target wasn't known yet.
    fn fix(&mut self, place: usize, does: Does) {
        if let Some(step) = self.program.steps.get_mut(place) {
            step.does = does;
        }
    }
}

/// Gives each ID a number, in the order they turn up.
fn number_of(known: &mut BTreeMap<String, usize>, id: &str) -> usize {
    let next = known.len();
    *known.entry(id.to_owned()).or_insert(next)
}

fn at(block: &Block, error: ZonkError) -> Problem {
    Problem {
        error,
        block: Some(block.id.clone()),
    }
}

fn unknown_block(block: &Block) -> Problem {
    at(
        block,
        ZonkError::UnknownBlock {
            kind: block.kind.clone(),
        },
    )
}

fn unknown_choice(block: &Block, choice: &str) -> Problem {
    at(
        block,
        ZonkError::UnknownChoice {
            choice: choice.to_owned(),
        },
    )
}

fn named<'b>(block: &'b Block, name: &str) -> Outcome<&'b str> {
    match block.fields.get(name) {
        Some(Field::Variable(id)) => Ok(id),
        _ => Err(at(block, ZonkError::EmptySlot)),
    }
}

fn choice<'b>(block: &'b Block, name: &str) -> Outcome<&'b str> {
    match block.fields.get(name) {
        Some(Field::Text(text)) => Ok(text),
        _ => Err(at(block, ZonkError::EmptySlot)),
    }
}

fn number_field(block: &Block, name: &str) -> Outcome<f64> {
    match block.fields.get(name) {
        Some(Field::Number(number)) => Ok(*number),
        _ => Err(at(block, ZonkError::EmptySlot)),
    }
}

fn unit(block: &Block) -> Outcome<Unit> {
    match choice(block, "UNIT")? {
        "cm" => Ok(Unit::Centimeters),
        "in" => Ok(Unit::Inches),
        other => Err(unknown_choice(block, other)),
    }
}

fn scale(block: &Block) -> Outcome<Scale> {
    match choice(block, "SCALE")? {
        "C" => Ok(Scale::Celsius),
        "F" => Ok(Scale::Fahrenheit),
        other => Err(unknown_choice(block, other)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{block, catalog, number, project, slot, with_next};

    fn read(stacks: &[String]) -> Outcome<Program> {
        Program::read(&project(stacks), &catalog())
    }

    /// A started stack with these blocks in it.
    fn started(blocks: &[String]) -> String {
        with_next(&block("zonk_when_started", "top", "", ""), blocks)
    }

    fn steps(blocks: &[String]) -> Vec<Does> {
        let program = read(&[started(blocks)]).unwrap();
        program.steps.into_iter().map(|step| step.does).collect()
    }

    fn problem(body: String) -> (ZonkError, String) {
        let problem = read(&[started(&[body])]).unwrap_err();
        (problem.error, problem.block.unwrap())
    }

    fn give(number: f64) -> Does {
        Does::Give(Value::Number(number))
    }

    fn log(id: &str) -> String {
        block("zonk_log", id, "", &number("TEXT", 1.0))
    }

    #[test]
    fn repeat_counts_and_goes_back() {
        let inputs = format!(
            "{},{}",
            number("TIMES", 3.0),
            format_args!(r#""DO":{{"block":{}}}"#, log("l"))
        );
        assert_eq!(
            steps(&[block("zonk_repeat", "r", "", &inputs)]),
            [
                give(3.0),
                Does::Repeat(5),
                give(1.0),
                Does::Log,
                Does::RepeatAgain(2),
                Does::End
            ]
        );
    }

    #[test]
    fn loops_and_choices_jump_to_the_right_steps() {
        let no = Does::Give(Value::Boolean(false));
        let body = format!(r#""DO":{{"block":{}}}"#, log("l"));
        let both = format!(r#"{body},"ELSE":{{"block":{}}}"#, log("m"));
        assert_eq!(
            steps(&[block("zonk_forever", "f", "", &body)]),
            [
                Does::Jump(1),
                give(1.0),
                Does::Log,
                Does::NextPass(1),
                Does::End
            ]
        );
        assert_eq!(
            steps(&[block("zonk_if", "i", "", &body)]),
            [
                no.clone(),
                Does::JumpIfFalse(4),
                give(1.0),
                Does::Log,
                Does::End
            ]
        );
        assert_eq!(
            steps(&[block("zonk_if_else", "e", "", &both)]),
            [
                no.clone(),
                Does::JumpIfFalse(5),
                give(1.0),
                Does::Log,
                Does::Jump(7),
                give(1.0),
                Does::Log,
                Does::End
            ]
        );
        let until = [
            no.clone(),
            Does::Not,
            Does::JumpIfFalse(6),
            give(1.0),
            Does::Log,
            Does::NextPass(0),
            Does::End,
        ];
        let mode = |mode: &str| format!(r#""MODE":"{mode}""#);
        let repeat = |mode: &str| block(REPEAT_WHILE_UNTIL, "u", mode, &body);
        assert_eq!(steps(&[repeat(&mode("until"))]), until);
        assert_eq!(
            steps(&[repeat(&mode("while"))]),
            [
                no.clone(),
                Does::JumpIfFalse(5),
                give(1.0),
                Does::Log,
                Does::NextPass(0),
                Does::End
            ]
        );
        // Saved before "repeat while", "repeat until" had no choice. It still runs.
        assert_eq!(steps(&[block(OLDER_REPEAT_UNTIL, "u", "", &body)]), until);
        assert_eq!(
            steps(&[block(OLDER_REPEAT_UNTIL, "u", &mode("while"), &body)]),
            until,
            "an older block is always until"
        );
        assert_eq!(
            steps(&[block("zonk_wait_until", "w", "", "")]),
            [
                no,
                Does::JumpIfFalse(3),
                Does::Jump(4),
                Does::LookAgain(0),
                Does::End
            ]
        );
    }

    fn stop_loop(id: &str) -> String {
        block("zonk_stop", id, r#""WHAT":"loop""#, "")
    }

    fn inside(blocks: &[String]) -> String {
        let (first, rest) = blocks.split_first().unwrap();
        format!(r#""DO":{{"block":{}}}"#, with_next(first, rest))
    }

    #[test]
    fn stop_this_loop_goes_past_the_closest_loop() {
        let times = |inside: &str| format!("{},{inside}", number("TIMES", 3.0));
        // In a repeat, it forgets the count too.
        let repeat = block(
            "zonk_repeat",
            "r",
            "",
            &times(&inside(&[stop_loop("s"), log("l")])),
        );
        assert_eq!(
            steps(&[repeat, log("after")]),
            [
                give(3.0),
                Does::Repeat(6),
                Does::LeaveLoop {
                    to: 6,
                    repeat: true
                },
                give(1.0),
                Does::Log,
                Does::RepeatAgain(2),
                give(1.0),
                Does::Log,
                Does::End
            ]
        );
        // In an "if" in a forever in a repeat, it leaves the forever, and the repeat goes on.
        let check = block("zonk_if", "i", "", &inside(&[stop_loop("s")]));
        let forever = block("zonk_forever", "f", "", &inside(&[check]));
        let repeat = block("zonk_repeat", "r", "", &times(&inside(&[forever])));
        assert_eq!(
            steps(&[repeat]),
            [
                give(3.0),
                Does::Repeat(8),
                Does::Jump(3),
                Does::Give(Value::Boolean(false)),
                Does::JumpIfFalse(6),
                Does::LeaveLoop {
                    to: 7,
                    repeat: false
                },
                Does::NextPass(3),
                Does::RepeatAgain(2),
                Does::End
            ]
        );
        // Outside a loop, or in an "if" that isn't in one, it can't work.
        assert_eq!(
            problem(stop_loop("s")),
            (ZonkError::StopLoopOutside, "s".into())
        );
        let lone = block("zonk_if", "i", "", &inside(&[stop_loop("t")]));
        assert_eq!(problem(lone), (ZonkError::StopLoopOutside, "t".into()));
        // After a loop it has left, it is outside again.
        let forever = block("zonk_forever", "f", "", &inside(&[stop_loop("s")]));
        let program = read(&[started(&[forever, stop_loop("late")])]);
        assert_eq!(program.unwrap_err().block.as_deref(), Some("late"));
    }

    #[test]
    fn loose_blocks_are_ignored_even_when_they_are_wrong() {
        let loose = block("nonsense", "x", "", "");
        let program = read(&[loose, started(&[])]).unwrap();
        assert_eq!(program.scripts.len(), 1);
        assert_eq!(program.steps.len(), 1);
    }

    #[test]
    fn a_project_needs_something_to_start_it() {
        let waiting = block("zonk_when_received", "m", r#""MESSAGE":{"id":"go"}"#, "");
        for stacks in [vec![], vec![log("l")], vec![waiting]] {
            assert_eq!(read(&stacks), Err(ZonkError::NothingToStart.into()));
        }
    }

    #[test]
    fn an_empty_space_is_a_mistake_on_that_block() {
        let broken = [
            block("zonk_wait", "b", "", ""),
            block("math_change", "b", r#""VAR":{"id":"v"}"#, ""),
            block("variables_set", "b", "", &number("VALUE", 1.0)),
            block("zonk_stop", "b", "", ""),
            block(
                "zonk_wait",
                "a",
                "",
                r#""SECONDS":{"shadow":{"type":"zonk_number","id":"b","fields":{"NUM":null}}}"#,
            ),
        ];
        for body in broken {
            assert_eq!(problem(body), (ZonkError::EmptySlot, "b".into()));
        }
    }

    #[test]
    fn unknown_blocks_and_choices_are_named() {
        let unknown = |kind: &str| ZonkError::UnknownBlock { kind: kind.into() };
        assert_eq!(
            problem(block("mod:camera:snap", "b", "", "")).0,
            unknown("mod:camera:snap")
        );
        let pressed = block("mod:led_button:is_pressed", "b", r#""SOCKET":"D16""#, "");
        assert_eq!(problem(pressed).0, unknown("mod:led_button:is_pressed"));
        let inside = r#""SECONDS":{"block":{"type":"zonk_forever","id":"b"}}"#;
        assert_eq!(
            problem(block("zonk_wait", "a", "", inside)),
            (unknown("zonk_forever"), "b".into())
        );
        for (kind, fields) in [
            ("zonk_stop", r#""WHAT":"odd""#),
            ("zonk_repeat_while_until", r#""MODE":"odd""#),
            (
                "mod:led_button:set_light",
                r#""SOCKET":"D16","STATE":"odd""#,
            ),
            ("mod:buzzer:play_note", r#""SOCKET":"D5","NOTE":"odd""#),
        ] {
            let choice = "odd".into();
            assert_eq!(
                problem(block(kind, "b", fields, "")).0,
                ZonkError::UnknownChoice { choice }
            );
        }
    }

    #[test]
    fn a_socket_must_fit_and_belong_to_one_module() {
        let light = |socket: &str| {
            let fields = format!(r#""SOCKET":"{socket}","STATE":"on""#);
            block("mod:led_button:set_light", "b", &fields, "")
        };
        assert!(matches!(
            problem(light("A0")).0,
            ZonkError::WrongSocket { .. }
        ));
        let buzzer = block("mod:buzzer:stop", "z", r#""SOCKET":"D16""#, "");
        let problem = read(&[started(&[light("D16"), buzzer])]).unwrap_err();
        assert_eq!(problem.block, Some("z".into()));
        assert_eq!(
            problem.error,
            ZonkError::SocketShared {
                socket: "D16".into(),
                first: "LED button".into(),
                second: "buzzer".into()
            }
        );
    }

    #[test]
    fn each_part_of_a_module_is_one_device() {
        let light = block(
            "mod:led_button:set_light",
            "a",
            r#""SOCKET":"D16","STATE":"on""#,
            "",
        );
        let pressed = block("mod:led_button:when_pressed", "p", r#""SOCKET":"D16""#, "");
        let program = read(&[started(&[light.clone(), light]), pressed]).unwrap();
        let signals: Vec<_> = program
            .devices
            .iter()
            .map(|device| device.signal.as_str())
            .collect();
        assert_eq!(signals, ["light", "button"]);
        assert_eq!(program.scripts[1].event, Event::TurnedOn(1));
    }

    #[test]
    fn a_distance_event_is_kept_in_centimeters_and_in_range() {
        for (limit, unit, expected) in [
            (20, "cm", 20.0),
            (10, "in", 25.4),
            (999, "in", 350.0),
            (-5, "cm", 0.0),
        ] {
            let fields = format!(r#""SOCKET":"D22","LIMIT":{limit},"UNIT":"{unit}""#);
            let program = read(&[block("mod:ranger:when_closer", "c", &fields, "")]).unwrap();
            assert_eq!(program.scripts[0].event, Event::CloserThan(0, expected));
        }
    }

    #[test]
    fn a_level_event_is_kept_in_range_and_needs_an_analog_socket() {
        for (compare, limit, expected) in [
            ("above", 40.0, Event::Above(0, 40.0)),
            ("above", 150.0, Event::Above(0, 100.0)),
            ("below", -5.0, Event::Below(0, 0.0)),
            ("below", 12.5, Event::Below(0, 12.5)),
        ] {
            let fields = format!(r#""SOCKET":"A0","COMPARE":"{compare}","LIMIT":{limit}"#);
            let program = read(&[block("mod:light:when_level", "l", &fields, "")]).unwrap();
            assert_eq!(program.scripts[0].event, expected, "{compare} {limit}");
        }
        let sideways = r#""SOCKET":"A0","COMPARE":"sideways","LIMIT":5"#;
        let found = read(&[block("mod:light:when_level", "l", sideways, "")]).unwrap_err();
        assert!(matches!(found.error, ZonkError::UnknownChoice { .. }));
        let level = block("mod:light:level", "v", r#""SOCKET":"D16""#, "");
        let log = block("zonk_log", "w", "", &slot("TEXT", &level));
        let found = read(&[started(&[log])]).unwrap_err();
        assert_eq!(
            found.error,
            ZonkError::WrongSocket {
                module: "light sensor".into(),
                socket: "D16".into()
            }
        );
    }

    #[test]
    fn temperature_is_in_celsius_or_fahrenheit_and_gives_a_number() {
        let temperature = |scale: &str| {
            let fields = format!(r#""SOCKET":"D5","SCALE":"{scale}""#);
            let reading = block("mod:air:temperature", "t", &fields, "");
            read(&[started(&[block(
                "zonk_log",
                "w",
                "",
                &slot("TEXT", &reading),
            )])])
        };
        for (scale, expected) in [("C", Scale::Celsius), ("F", Scale::Fahrenheit)] {
            let program = temperature(scale).unwrap();
            let wanted = Does::Temperature(0, expected);
            assert!(program.steps.iter().any(|step| step.does == wanted));
        }
        assert!(matches!(
            temperature("K").unwrap_err().error,
            ZonkError::UnknownChoice { .. }
        ));
        let humidity = block("mod:air:humidity", "h", r#""SOCKET":"D5""#, "");
        let wait = block("zonk_wait", "w", "", &slot("SECONDS", &humidity));
        let program = read(&[started(&[wait])]).unwrap();
        assert!(
            program
                .steps
                .iter()
                .any(|step| step.does == Does::Humidity(0))
        );
        let as_text = block("zonk_print", "p", "", &slot("TEXT", &humidity));
        assert!(
            read(&[started(&[as_text])]).is_ok(),
            "print takes any value"
        );
    }

    #[test]
    fn a_screen_has_two_lines_and_colors_take_numbers() {
        let text = block("zonk_text", "t", r#""TEXT":"Hi""#, "");
        let show = |line: &str| {
            let fields = format!(r#""SOCKET":"I2C","LINE":"{line}""#);
            block("mod:screen:show", "s", &fields, &slot("TEXT", &text))
        };
        let program = read(&[started(&[show("2")])]).unwrap();
        assert!(
            program
                .steps
                .iter()
                .any(|step| step.does == Does::Show(0, 2))
        );
        assert!(matches!(
            read(&[started(&[show("3")])]).unwrap_err().error,
            ZonkError::UnknownChoice { .. }
        ));
        let inputs = format!(
            "{},{},{}",
            number("RED", 1.0),
            slot("GREEN", &text),
            number("BLUE", 3.0)
        );
        let color = block("mod:screen:color", "c", r#""SOCKET":"I2C""#, &inputs);
        assert!(matches!(
            read(&[started(&[color])]).unwrap_err().error,
            ZonkError::WrongType { .. }
        ));
    }

    #[test]
    fn older_goes_above_and_goes_below_blocks_still_run() {
        for (kind, expected) in [
            ("mod:light:when_above", Event::Above(0, 40.0)),
            ("mod:light:when_below", Event::Below(0, 40.0)),
        ] {
            let older = block(kind, "l", r#""SOCKET":"A0","LIMIT":40"#, "");
            let program = read(&[older]).unwrap();
            assert_eq!(program.scripts[0].event, expected, "{kind}");
        }
        // Only where the newer block is a level event with a choice. Otherwise it stays unknown,
        // so it isn't an event and nothing starts.
        let unknown = block("mod:air:when_above", "a", r#""SOCKET":"D5","LIMIT":4"#, "");
        assert_eq!(
            read(&[unknown]).unwrap_err().error,
            ZonkError::NothingToStart
        );
    }

    #[test]
    fn a_servo_takes_a_number_of_degrees() {
        let text = block("zonk_text", "t", r#""TEXT":"far""#, "");
        let turn = |inside: &str| {
            block(
                "mod:servo:turn",
                "s",
                r#""SOCKET":"PWM""#,
                &slot("DEGREES", inside),
            )
        };
        let ninety = block("zonk_number", "n", r#""NUM":90"#, "");
        let program = read(&[started(&[turn(&ninety)])]).unwrap();
        assert!(
            program
                .steps
                .iter()
                .any(|step| step.does == Does::TurnServo(0))
        );
        assert!(matches!(
            read(&[started(&[turn(&text)])]).unwrap_err().error,
            ZonkError::WrongType { .. }
        ));
        let on_d5 = block(
            "mod:servo:turn",
            "s",
            r#""SOCKET":"D5""#,
            &number("DEGREES", 1.0),
        );
        assert!(matches!(
            read(&[started(&[on_d5])]).unwrap_err().error,
            ZonkError::WrongSocket { .. }
        ));
    }

    #[test]
    fn variables_and_messages_are_shared_by_id() {
        let set = |id: &str| {
            block(
                "variables_set",
                "s",
                &format!(r#""VAR":{{"id":"{id}"}}"#),
                &number("VALUE", 1.0),
            )
        };
        let program = read(&[started(&[set("x"), set("y"), set("x")])]).unwrap();
        assert_eq!(program.variables, [Value::Number(0.0), Value::Number(0.0)]);
        assert_eq!(program.steps[5].does, Does::SetVariable(0));
    }

    #[test]
    fn a_tune_is_read_once_and_a_missing_one_is_a_mistake() {
        let play = |id: &str| {
            block(
                "mod:buzzer:play_tune",
                "b",
                &format!(r#""SOCKET":"D5","TUNE":"{id}""#),
                "",
            )
        };
        let text = project(&[started(&[play("t1"), play("t1")])]);
        let with = |notes: &str| {
            text.replacen(
                '{',
                &format!(r#"{{"zonk_tunes":[{{"id":"t1","name":"verse","notes":"{notes}"}}],"#),
                1,
            )
        };
        let program = Program::read(&with("A4:1"), &catalog()).unwrap();
        assert_eq!(program.tunes.len(), 1);
        assert_eq!(program.steps[1].does, Does::PlayTune(0, 0));
        let damaged = Program::read(&with("A4"), &catalog()).unwrap_err();
        assert!(matches!(damaged.error, ZonkError::BadTune { .. }));
        assert_eq!(problem(play("gone")).0, ZonkError::MissingTune);
    }

    #[test]
    fn too_many_stacks_are_refused() {
        assert!(read(&vec![started(&[]); 200]).is_ok());
        let problem = read(&vec![started(&[]); 201]).unwrap_err();
        assert!(matches!(problem.error, ZonkError::ProjectTooBig { .. }));
    }

    #[test]
    fn morse_code_is_played_or_flashed() {
        let flash = block(
            "mod:led_button:flash_morse",
            "f",
            r#""SOCKET":"D16","CODE":".""#,
            "",
        );
        let play = block(
            "mod:buzzer:play_morse",
            "p",
            r#""SOCKET":"D5","CODE":"-""#,
            "",
        );
        assert_eq!(
            steps(&[flash, play]),
            [Does::FlashMorse(0, 0), Does::PlayMorse(1, 1), Does::End]
        );
        let wrong = block(
            "mod:buzzer:play_morse",
            "p",
            r#""SOCKET":"D5","CODE":"SOS""#,
            "",
        );
        assert_eq!(problem(wrong).0, ZonkError::BadMorse { found: "S".into() });
    }

    #[test]
    fn very_long_text_is_cut_off() {
        let text = "é".repeat(LONGEST_TEXT + 1);
        let inputs = format!(
            r#""TEXT":{{"shadow":{{"type":"zonk_text","id":"t","fields":{{"TEXT":"{text}"}}}}}}"#
        );
        let cut = Value::String("é".repeat(LONGEST_TEXT));
        assert_eq!(
            steps(&[block("zonk_log", "l", "", &inputs)])[0],
            Does::Give(cut)
        );
    }

    fn text(id: &str, words: &str) -> String {
        block("zonk_text", id, &format!(r#""TEXT":"{words}""#), "")
    }

    fn boolean(id: &str, value: &str) -> String {
        block("zonk_boolean", id, &format!(r#""BOOL":"{value}""#), "")
    }

    fn num(id: &str, value: f64) -> String {
        block("zonk_number", id, &format!(r#""NUM":{value}"#), "")
    }

    fn with(kind: &str, id: &str, fields: &str, slots: &[(&str, &str)]) -> String {
        let slots: Vec<_> = slots
            .iter()
            .map(|(name, inside)| slot(name, inside))
            .collect();
        block(kind, id, fields, &slots.join(","))
    }

    fn compare(op: &str, left: &str, right: &str) -> String {
        with(
            "zonk_compare",
            "c",
            &format!(r#""OP":"{op}""#),
            &[("A", left), ("B", right)],
        )
    }

    fn log_of(value: &str) -> String {
        with("zonk_log", "l", "", &[("TEXT", value)])
    }

    fn wrong(needs: &str, found: &str) -> ZonkError {
        ZonkError::WrongType {
            needs: needs.into(),
            found: found.into(),
        }
    }

    /// Reads a started stack in a project with these variables and their types.
    fn with_variables(variables: &str, blocks: &[String]) -> Outcome<Program> {
        let text = project(&[started(blocks)]).replacen(
            '{',
            &format!(r#"{{"variables":[{variables}],"#),
            1,
        );
        Program::read(&text, &catalog())
    }

    #[test]
    fn each_block_gives_a_value_of_its_type() {
        let string = text("t", "hi");
        let number = num("n", 2.0);
        let truth = boolean("b", "true");
        let pressed = block("mod:led_button:is_pressed", "p", r#""SOCKET":"D16""#, "");
        let distance = block(
            "mod:ranger:distance",
            "d",
            r#""SOCKET":"D22","UNIT":"cm""#,
            "",
        );
        for (value, does) in [
            (
                with("zonk_join", "j", "", &[("A", &string), ("B", &string)]),
                Does::Join,
            ),
            (
                with(
                    "zonk_string_times",
                    "x",
                    "",
                    &[("TEXT", &string), ("TIMES", &number)],
                ),
                Does::RepeatString,
            ),
            (
                with(
                    "zonk_contains",
                    "c",
                    "",
                    &[("TEXT", &string), ("PART", &string)],
                ),
                Does::Contains,
            ),
            (
                with("zonk_length", "l", "", &[("TEXT", &string)]),
                Does::Length,
            ),
            (
                with("zonk_lowercase", "l", "", &[("TEXT", &string)]),
                Does::Lowercase,
            ),
            (
                with("zonk_as_number", "a", "", &[("TEXT", &string)]),
                Does::ToNumber,
            ),
            (
                with("zonk_is_number", "i", "", &[("TEXT", &string)]),
                Does::IsNumber,
            ),
            (
                with("zonk_number_as_string", "w", "", &[("NUMBER", &number)]),
                Does::Written,
            ),
            (
                with("zonk_boolean_as_string", "w", "", &[("VALUE", &truth)]),
                Does::Written,
            ),
            (
                with(
                    "zonk_format",
                    "f",
                    "",
                    &[("NUMBER", &number), ("PLACES", &number)],
                ),
                Does::Format,
            ),
            (
                compare("not_equal", &truth, &truth),
                Does::Compare(Comparison::NotEqual),
            ),
            (
                compare("equal", &string, &string),
                Does::Compare(Comparison::Equal),
            ),
            (
                compare("less", &string, &string),
                Does::Compare(Comparison::Less),
            ),
            (
                compare("less_or_equal", &string, &string),
                Does::Compare(Comparison::LessOrEqual),
            ),
            (
                compare("more_or_equal", &string, &string),
                Does::Compare(Comparison::MoreOrEqual),
            ),
            (truth.clone(), Does::Give(Value::Boolean(true))),
            (boolean("f", "false"), Does::Give(Value::Boolean(false))),
            (pressed.clone(), Does::IsOn(0)),
            (distance, Does::Distance(0, Unit::Centimeters)),
        ] {
            let steps = steps(&[log_of(&value)]);
            assert_eq!(steps[steps.len() - 3], does, "{value}");
            assert_eq!(steps[steps.len() - 2], Does::Log);
        }
        assert!(
            read(&[started(&[with(
                "zonk_wait",
                "w",
                "",
                &[("SECONDS", &number)]
            )])])
            .is_ok()
        );
        for (value, kind, id) in [
            (string, "string", "t"),
            (truth, "boolean", "b"),
            (pressed, "boolean", "p"),
        ] {
            let inside = with("zonk_wait", "w", "", &[("SECONDS", &value)]);
            assert_eq!(problem(inside), (wrong("number", kind), id.into()));
        }
    }

    #[test]
    fn a_block_of_the_wrong_type_is_a_mistake_on_that_block() {
        let string = text("s", "4");
        let number = num("n", 4.0);
        for (body, needs, found, id) in [
            (
                with(
                    "zonk_log",
                    "l",
                    "",
                    &[(
                        "TEXT",
                        &with("zonk_length", "len", "", &[("TEXT", &number)]),
                    )],
                ),
                "string",
                "number",
                "n",
            ),
            (
                with("zonk_if", "i", "", &[("CONDITION", &number)]),
                "boolean",
                "number",
                "n",
            ),
            (
                with("zonk_repeat_until", "u", "", &[("CONDITION", &string)]),
                "boolean",
                "string",
                "s",
            ),
            (
                with("zonk_repeat", "r", "", &[("TIMES", &string)]),
                "number",
                "string",
                "s",
            ),
            (
                log_of(&with(
                    "zonk_math",
                    "m",
                    r#""OP":"plus""#,
                    &[("A", &number), ("B", &string)],
                )),
                "number",
                "string",
                "s",
            ),
            (
                log_of(&with("zonk_not", "x", "", &[("A", &number)])),
                "boolean",
                "number",
                "n",
            ),
            (
                log_of(&compare("equal", &number, &string)),
                "number",
                "string",
                "s",
            ),
            (
                log_of(&compare("more", &string, &number)),
                "string",
                "number",
                "n",
            ),
            (
                log_of(&with(
                    "zonk_join",
                    "j",
                    "",
                    &[("A", &string), ("B", &number)],
                )),
                "string",
                "number",
                "n",
            ),
            (
                log_of(&with(
                    "zonk_boolean_as_string",
                    "w",
                    "",
                    &[("VALUE", &string)],
                )),
                "boolean",
                "string",
                "s",
            ),
        ] {
            assert_eq!(problem(body), (wrong(needs, found), id.into()));
        }
    }

    #[test]
    fn booleans_can_be_equal_but_not_in_order() {
        let yes = boolean("y", "true");
        for op in ["less", "less_or_equal", "more_or_equal", "more"] {
            assert_eq!(
                problem(log_of(&compare(op, &yes, &yes))),
                (ZonkError::CannotOrder, "c".into())
            );
        }
        for op in ["equal", "not_equal"] {
            assert!(read(&[started(&[log_of(&compare(op, &yes, &yes))])]).is_ok());
        }
        let odd = block("zonk_boolean", "b", r#""BOOL":"maybe""#, "");
        assert_eq!(
            problem(log_of(&odd)).0,
            ZonkError::UnknownChoice {
                choice: "maybe".into()
            }
        );
    }

    #[test]
    fn print_and_the_log_take_any_type() {
        for value in [text("s", "hi"), num("n", 1.0), boolean("b", "false")] {
            assert!(read(&[started(&[log_of(&value)])]).is_ok());
            let print = with("zonk_print", "p", "", &[("TEXT", &value)]);
            assert!(steps(&[print]).contains(&Does::Print));
        }
    }

    #[test]
    fn a_variable_only_holds_its_own_type() {
        let variables = r#"{"id":"s","name":"greeting","type":"String"},
                           {"id":"b","name":"done","type":"Boolean"}"#;
        let set = |id: &str, value: &str| {
            with(
                "variables_set",
                "set",
                &format!(r#""VAR":{{"id":"{id}"}}"#),
                &[("VALUE", value)],
            )
        };
        let get = |id: &str| {
            block(
                "variables_get",
                "get",
                &format!(r#""VAR":{{"id":"{id}"}}"#),
                "",
            )
        };
        let program = with_variables(
            variables,
            &[
                set("s", &text("t", "hi")),
                set("b", &boolean("y", "true")),
                set("n", &num("n", 1.0)),
                log_of(&with("zonk_length", "len", "", &[("TEXT", &get("s"))])),
            ],
        )
        .unwrap();
        assert_eq!(
            program.variables,
            [
                Value::String(String::new()),
                Value::Boolean(false),
                Value::Number(0.0)
            ]
        );
        let problem = with_variables(variables, &[set("s", &num("n", 1.0))]).unwrap_err();
        assert_eq!(problem.error, wrong("string", "number"));
        assert_eq!(problem.block, Some("n".into()));
        let problem = with_variables(
            variables,
            &[log_of(&with(
                "zonk_math",
                "m",
                r#""OP":"plus""#,
                &[("A", &get("b")), ("B", &num("n", 1.0))],
            ))],
        )
        .unwrap_err();
        assert_eq!(
            (problem.error, problem.block),
            (wrong("number", "boolean"), Some("get".into()))
        );
    }

    #[test]
    fn only_a_number_variable_changes_by_an_amount() {
        let variables = r#"{"id":"s","name":"greeting","type":"String"}"#;
        let change = |id: &str| {
            block(
                "math_change",
                "ch",
                &format!(r#""VAR":{{"id":"{id}"}}"#),
                &number("DELTA", 1.0),
            )
        };
        assert!(with_variables(variables, &[change("n")]).is_ok());
        let problem = with_variables(variables, &[change("s")]).unwrap_err();
        assert_eq!(problem.block, Some("ch".into()));
        assert_eq!(
            problem.error,
            ZonkError::ChangeNotNumber {
                variable: "greeting".into(),
                kind: "string".into()
            }
        );
        let both = format!(r#"{variables},{{"id":"b","name":"done","type":"Boolean"}}"#);
        let problem = with_variables(&both, &[change("b")]).unwrap_err();
        assert!(
            matches!(problem.error, ZonkError::ChangeNotNumber { kind, .. } if kind == "boolean")
        );
    }

    #[test]
    fn deeply_nested_sums_are_compiled() {
        let mut sum = r#"{"type":"zonk_number","id":"n","fields":{"NUM":1}}"#.to_owned();
        for _ in 0..600 {
            sum = block(
                "zonk_round",
                "r",
                "",
                &format!(r#""NUMBER":{{"block":{sum}}}"#),
            );
        }
        let wait = block(
            "zonk_wait",
            "w",
            "",
            &format!(r#""SECONDS":{{"block":{sum}}}"#),
        );
        assert_eq!(steps(&[wait]).len(), 603);
    }
}
