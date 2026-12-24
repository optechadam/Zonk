//! Turns a project's blocks into steps, and finds mistakes before anything runs.

use std::collections::BTreeMap;

use zonk_board::HardwareError;
use zonk_errors::{Internal, ProjectError, ZonkError};

use crate::{
    BlockError,
    built_in::{BuiltIn, Takes},
    catalog::{
        Catalog, Change, ChangedBy, Command, Compare, InputKind, ModuleBlock, Pattern, Shape, Slot,
        Watch, When,
    },
    count::Count,
    list::Item,
    music::{note_hz, read_morse, read_tune},
    program::{
        BinaryOp, Comparison, Device, DeviceId, Does, Event, FunctionCode, Math, Named, Problem,
        Program, Scale, Script, Step, Stop, Summary, SwitchCode, Trigger, UNNAMED_LIST, UnaryOp,
        Unit,
    },
    project::{Block, Field, Function, Project, with_room},
    value::{Type, Value, start_of},
};

const MOST_SCRIPTS: usize = 200;

/// As long as a line in the log. Comparing much longer text would hold up other scripts.
const LONGEST_TEXT: usize = 200;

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
/// The block "repeat until" was before it had a choice.
const OLDER_REPEAT_UNTIL: &str = "zonk_repeat_until";
/// The block "if else" was before "if" could grow an else. Its slots are the ones "if" has.
const OLDER_IF_ELSE: &str = "zonk_if_else";

/// Projects saved when "goes above" and "goes below" were two blocks still run: each becomes the
/// one block with its choice. So does "repeat until", from before it could be "repeat while", and
/// "if else", from before "if" could grow an else. The editor does the same when it opens them.
fn upgrade_older_blocks(project: &mut Project, catalog: &Catalog) {
    for block in &mut project.blocks {
        if block.kind == OLDER_REPEAT_UNTIL {
            block.kind = BuiltIn::RepeatWhileUntil.kind().into();
            block
                .fields
                .insert("MODE".into(), Field::Text("until".into()));
            continue;
        }
        if block.kind == OLDER_IF_ELSE {
            block.kind = BuiltIn::If.kind().into();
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
                .is_some_and(|found| chooses_above_or_below(found.pattern))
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
            if BuiltIn::from_kind(&block.kind) == Some(BuiltIn::Function)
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
                return Err(ZonkError::from(ProjectError::TooBig { detail }).into());
            }
        }
        let can_start = |script: &Script| !matches!(script.event, Event::Message(_));
        if !self.program.scripts.iter().any(can_start) {
            return Err(BlockError::NothingToStart.into());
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
                return Err(at(second, BlockError::FunctionTwice { function: name }));
            }
            _ => {
                let name = function.name.clone();
                return Err(at(
                    first_use,
                    BlockError::FunctionHasNoBlocks { function: name },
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
                BlockError::MissingReturn {
                    function: function.name.clone(),
                    kind,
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
            let ends = match BuiltIn::from_kind(&block.kind) {
                Some(BuiltIn::Return | BuiltIn::ReturnValue) => true,
                Some(BuiltIn::Forever) => !self.leaves_loop(block.inputs.get("DO").copied())?,
                Some(BuiltIn::Stop) => matches!(choice(block, "WHAT"), Ok("this" | "all")),
                // Only with an else: without one, it goes past when nothing is true.
                Some(BuiltIn::If) => {
                    let mut every = true;
                    for stack in if_stacks(block) {
                        every = every && self.always_returns(stack)?;
                    }
                    every
                }
                // Only with a default: without one, a value no case matches goes past it.
                Some(BuiltIn::Switch) => {
                    let mut every = true;
                    for stack in switch_stacks(block) {
                        every = every && self.always_returns(stack)?;
                    }
                    every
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
            let leaves = match BuiltIn::from_kind(&block.kind) {
                Some(BuiltIn::Stop) => matches!(choice(block, "WHAT"), Ok("loop")),
                Some(BuiltIn::If) => {
                    let mut any = false;
                    for stack in if_stacks(block) {
                        any = any || self.leaves_loop(stack)?;
                    }
                    any
                }
                Some(BuiltIn::Switch) => {
                    let mut any = false;
                    for stack in switch_stacks(block) {
                        any = any || self.leaves_loop(stack)?;
                    }
                    any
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
        let found = found.ok_or_else(|| at(block, BlockError::UnknownFunction))?;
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
                BlockError::InputOutside {
                    input: input.name.clone(),
                    function: owner.name.clone(),
                },
            )),
        }
    }

    /// A return block, which has to match what its function gives back.
    fn return_steps(&mut self, block: &'a Block, gives: bool) -> Outcome {
        let Some((_, function)) = self.current else {
            return Err(at(block, BlockError::ReturnOutside));
        };
        let name = || function.name.clone();
        match (gives, function.gives) {
            (true, Some(kind)) => {
                self.value(block, "VALUE", kind)?;
                self.step(block, Does::Return { value: true });
                Ok(())
            }
            (false, None) => {
                self.step(block, Does::Return { value: false });
                Ok(())
            }
            (true, None) => Err(at(block, BlockError::ReturnHasValue { function: name() })),
            (false, Some(kind)) => Err(at(
                block,
                BlockError::ReturnNeedsValue {
                    function: name(),
                    kind,
                },
            )),
        }
    }

    /// The event a block waits for. `None` if it isn't an event block.
    fn event(&mut self, block: &Block) -> Outcome<Option<Event>> {
        Ok(Some(match BuiltIn::from_kind(&block.kind) {
            Some(BuiltIn::WhenStarted) => Event::Started,
            Some(BuiltIn::WhenReceived) => Event::Message(self.message(block)?),
            // A function's blocks, or loose blocks, which are left out.
            Some(_) => return Ok(None),
            None => match self
                .catalog
                .get(&block.kind)
                .filter(|found| found.pattern.shape() == Shape::Event)
                .map(|found| (found, found.pattern))
            {
                Some((found, Pattern::When(when))) => Event::Reading {
                    device: self.device(block, found)?,
                    field: when.field,
                    trigger: trigger(block, found, when)?,
                },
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
        let Some(built_in) = BuiltIn::from_kind(&block.kind) else {
            return self.module_statement(block);
        };
        if built_in.shape() != Shape::Step {
            return Err(unknown_block(block));
        }
        self.check_choices(block, built_in)?;
        match built_in {
            BuiltIn::Wait => self.fill_then(block, built_in, Does::Wait),
            BuiltIn::WaitUntil => {
                let look = self.here();
                self.fill(block, built_in)?;
                let check = self.step(block, Does::JumpIfFalse(0));
                let done = self.step(block, Does::Jump(0));
                self.fix(check, Does::JumpIfFalse(self.here()));
                self.step(block, Does::LookAgain(look));
                self.fix(done, Does::Jump(self.here()));
                Ok(())
            }
            BuiltIn::Repeat => {
                self.fill(block, built_in)?;
                let start = self.step(block, Does::Repeat(0));
                let body = self.here();
                let leaves = self.loop_body(block, true)?;
                let again = self.step(block, Does::RepeatAgain(body));
                self.pause_at(again, block);
                self.fix(start, Does::Repeat(self.here()));
                self.leave_to_here(&leaves, true);
                Ok(())
            }
            BuiltIn::RepeatWhileUntil => {
                let until = match choice(block, "MODE")? {
                    "while" => false,
                    "until" => true,
                    other => return Err(unknown_choice(block, other)),
                };
                let look = self.here();
                self.fill(block, built_in)?;
                if until {
                    self.step(block, Does::Unary(UnaryOp::Not));
                }
                let check = self.step(block, Does::JumpIfFalse(0));
                let leaves = self.loop_body(block, false)?;
                self.step(block, Does::NextPass(look));
                self.fix(check, Does::JumpIfFalse(self.here()));
                self.leave_to_here(&leaves, false);
                Ok(())
            }
            BuiltIn::Forever => {
                // A step of its own, so there is a place to pause before what is inside.
                let body = self.here().saturating_add(1);
                self.step(block, Does::Jump(body));
                let leaves = self.loop_body(block, false)?;
                let again = self.step(block, Does::NextPass(body));
                self.pause_at(again, block);
                self.leave_to_here(&leaves, false);
                Ok(())
            }
            BuiltIn::If => self.if_chain(block),
            BuiltIn::Switch => self.switch(block),
            BuiltIn::Stop => {
                let what = match choice(block, "WHAT")? {
                    "loop" => {
                        let repeat = match self.loops.last() {
                            Some(&(repeat, _)) => repeat,
                            None => return Err(at(block, BlockError::StopLoopOutside)),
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
            BuiltIn::Broadcast | BuiltIn::BroadcastWait => {
                let message = self.message(block)?;
                let wait = built_in == BuiltIn::BroadcastWait;
                self.step(block, Does::Broadcast { message, wait });
                Ok(())
            }
            BuiltIn::SetVariable => {
                let (variable, kind) = self.variable(block)?;
                self.value(block, "VALUE", kind)?;
                self.step(block, Does::SetVariable(variable));
                Ok(())
            }
            BuiltIn::ChangeVariable => {
                let (variable, kind) = self.variable(block)?;
                if kind != Type::Number {
                    let id = named(block, "VAR")?;
                    let saved = self.project.variables.iter().find(|saved| saved.id == id);
                    let error = BlockError::ChangeNotNumber {
                        variable: saved.map_or(id, |saved| &saved.name).to_owned(),
                        kind,
                    };
                    return Err(at(block, error));
                }
                self.fill_then(block, built_in, Does::ChangeVariable(variable))
            }
            BuiltIn::Log => {
                self.any_value(block, "TEXT")?;
                self.step(block, Does::Log);
                Ok(())
            }
            BuiltIn::Print => {
                self.any_value(block, "TEXT")?;
                self.step(block, Does::Print);
                Ok(())
            }
            BuiltIn::ResetTimer => {
                self.step(block, Does::ResetTimer);
                Ok(())
            }
            BuiltIn::SetTempo => self.fill_then(block, built_in, Does::SetTempo),
            BuiltIn::SetMorseDot => self.fill_then(block, built_in, Does::SetMorseDot),
            BuiltIn::Call => {
                let (place, function) = self.function(block)?;
                self.arguments(block, function)?;
                self.step(block, Does::Call(place));
                if function.gives.is_some() {
                    // Using a function only for what it does throws its answer away.
                    self.step(block, Does::Forget);
                }
                Ok(())
            }
            BuiltIn::Return => self.return_steps(block, false),
            BuiltIn::ReturnValue => self.return_steps(block, true),
            BuiltIn::SetInput => {
                let input = self.input(block)?;
                self.value(block, "VALUE", input.kind)?;
                self.step(block, Does::SetInput(input.place));
                Ok(())
            }
            BuiltIn::ChangeInput => {
                let input = self.input(block)?;
                if input.kind != Type::Number {
                    let error = BlockError::ChangeNotNumber {
                        variable: input.name.to_owned(),
                        kind: input.kind,
                    };
                    return Err(at(block, error));
                }
                self.fill_then(block, built_in, Does::ChangeInput(input.place))
            }
            BuiltIn::For => self.for_loop(block),
            BuiltIn::ListAdd => {
                let (variable, item, name) = self.list_variable(block)?;
                self.item(block, "ITEM", item, &name)?;
                self.step(block, Does::ListAdd(variable));
                Ok(())
            }
            BuiltIn::ListReplace => {
                let (variable, item, name) = self.list_variable(block)?;
                self.fill(block, built_in)?;
                self.item(block, "ITEM", item, &name)?;
                self.step(block, Does::ListReplace(variable));
                Ok(())
            }
            BuiltIn::ListDelete => {
                let (variable, ..) = self.list_variable(block)?;
                self.fill_then(block, built_in, Does::ListDelete(variable))
            }
            BuiltIn::ListClear => {
                let (variable, ..) = self.list_variable(block)?;
                self.step(block, Does::ListClear(variable));
                Ok(())
            }
            BuiltIn::ListRemove => {
                let (variable, item, name) = self.list_variable(block)?;
                self.item(block, "ITEM", item, &name)?;
                self.step(block, Does::ListRemove(variable));
                Ok(())
            }
            BuiltIn::ListInsert => {
                let (variable, item, name) = self.list_variable(block)?;
                self.item(block, "ITEM", item, &name)?;
                self.fill_then(block, built_in, Does::ListInsert(variable))
            }
            // Their shape isn't a step, so they never get here.
            BuiltIn::WhenStarted
            | BuiltIn::WhenReceived
            | BuiltIn::List
            | BuiltIn::ListJoin
            | BuiltIn::ListPosition
            | BuiltIn::ListLast
            | BuiltIn::ListRandom
            | BuiltIn::Split
            | BuiltIn::ListToString
            | BuiltIn::Letters
            | BuiltIn::Letter
            | BuiltIn::ListSum
            | BuiltIn::ListAverage
            | BuiltIn::ListSmallest
            | BuiltIn::ListLargest
            | BuiltIn::ListSort
            | BuiltIn::ListReverse
            | BuiltIn::Numbers
            | BuiltIn::ListItem
            | BuiltIn::ListLength
            | BuiltIn::ListIsEmpty
            | BuiltIn::ListContains
            | BuiltIn::Math
            | BuiltIn::Remainder
            | BuiltIn::WholePart
            | BuiltIn::Round
            | BuiltIn::Random
            | BuiltIn::NumberAsString
            | BuiltIn::Format
            | BuiltIn::Join
            | BuiltIn::StringTimes
            | BuiltIn::Length
            | BuiltIn::Lowercase
            | BuiltIn::AsNumber
            | BuiltIn::Boolean
            | BuiltIn::Compare
            | BuiltIn::And
            | BuiltIn::Or
            | BuiltIn::Not
            | BuiltIn::Contains
            | BuiltIn::IsNumber
            | BuiltIn::BooleanAsString
            | BuiltIn::GetVariable
            | BuiltIn::Ask
            | BuiltIn::AskNumber
            | BuiltIn::Timer
            | BuiltIn::Number
            | BuiltIn::Text
            | BuiltIn::Function
            | BuiltIn::CallValue
            | BuiltIn::Input => Err(unknown_block(block)),
        }
    }

    fn module_statement(&mut self, block: &'a Block) -> Outcome {
        let found = self.catalog.get(&block.kind);
        let Some(found) = found.filter(|found| found.pattern.shape() == Shape::Step) else {
            return Err(unknown_block(block));
        };
        let device = self.device(block, found)?;
        let does = match found.pattern {
            Pattern::Do(what) => Does::Send {
                device,
                command: command(block, found, what.command)?,
                fixed: self.command_values(block, found)?,
            },
            Pattern::ForATime(what) => {
                let command = command(block, found, what.command)?;
                let fixed = self.command_values(block, found)?;
                let does = Does::ForATime {
                    device,
                    command,
                    fixed,
                };
                return self.with_number(block, "SECONDS", does);
            }
            Pattern::Tune(what) => Does::Tune {
                device,
                command: command(block, found, what.command)?,
                tune: self.tune(block)?,
            },
            Pattern::Morse(what) => {
                let command = command(block, found, what.command)?;
                let steps = read_morse(choice(block, "CODE")?).map_err(|error| at(block, error))?;
                self.program.morse.push(steps);
                Does::Morse {
                    device,
                    command,
                    on: what.values,
                    code: self.program.morse.len().saturating_sub(1),
                }
            }
            // Their shape isn't a step, so they never get here.
            Pattern::When(_) | Pattern::Give(_) | Pattern::Remembered(_) => {
                return Err(unknown_block(block));
            }
        };
        self.step(block, does);
        Ok(())
    }

    /// Adds the steps that leave the value of a block in a slot, and returns its type.
    fn expression(&mut self, block: &'a Block) -> Outcome<Type> {
        let first = self.here();
        let (does, gives) = match BuiltIn::from_kind(&block.kind) {
            Some(built_in) => self.built_in_value(block, built_in)?,
            None => self.module_value(block)?,
        };
        self.step(block, does);
        self.begins(first, block);
        Ok(gives)
    }

    /// The step a built-in block that gives a value adds last, and the type of that value.
    #[expect(
        clippy::too_many_lines,
        reason = "one match, an arm for each built-in block"
    )]
    fn built_in_value(&mut self, block: &'a Block, built_in: BuiltIn) -> Outcome<(Does, Type)> {
        let listed = match built_in.shape() {
            Shape::Gives(kind) => Some(kind),
            Shape::GivesNamed => None,
            Shape::Event | Shape::Step => return Err(unknown_block(block)),
        };
        self.check_choices(block, built_in)?;
        self.fill(block, built_in)?;
        let (does, named) = match built_in {
            BuiltIn::Number => (Does::Give(Value::number(number_field(block, "NUM")?)), None),
            BuiltIn::Text => (
                Does::Give(Value::String(
                    choice(block, "TEXT")?.chars().take(LONGEST_TEXT).collect(),
                )),
                None,
            ),
            BuiltIn::Boolean => {
                let boolean = match choice(block, "BOOL")? {
                    "true" => true,
                    "false" => false,
                    other => return Err(unknown_choice(block, other)),
                };
                (Does::Give(Value::Boolean(boolean)), None)
            }
            BuiltIn::GetVariable => {
                let (variable, kind) = self.variable(block)?;
                (Does::Variable(variable), Some(kind))
            }
            BuiltIn::Timer => (Does::Timer, None),
            BuiltIn::CallValue => {
                let (place, function) = self.function(block)?;
                let Some(gives) = function.gives else {
                    let name = function.name.clone();
                    return Err(at(block, BlockError::GivesNothing { function: name }));
                };
                self.arguments(block, function)?;
                (Does::Call(place), Some(gives))
            }
            BuiltIn::Input => {
                let input = self.input(block)?;
                (Does::Input(input.place), Some(input.kind))
            }
            BuiltIn::Math => {
                let math = match choice(block, "OP")? {
                    "plus" => Math::Plus,
                    "minus" => Math::Minus,
                    "times" => Math::Times,
                    "divide" => Math::Divide,
                    other => return Err(unknown_choice(block, other)),
                };
                (Does::Binary(BinaryOp::Math(math)), None)
            }
            BuiltIn::Remainder => (Does::Binary(BinaryOp::Math(Math::Remainder)), None),
            BuiltIn::WholePart => (Does::Binary(BinaryOp::Math(Math::WholePart)), None),
            BuiltIn::Random => (Does::Binary(BinaryOp::Math(Math::Random)), None),
            BuiltIn::Round => (Does::Unary(UnaryOp::Round), None),
            BuiltIn::Compare => {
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
                match left {
                    Type::Boolean if in_order => return Err(at(block, BlockError::CannotOrder)),
                    Type::List(_) if in_order => {
                        return Err(at(block, BlockError::CannotOrderLists));
                    }
                    Type::Number | Type::String | Type::Boolean | Type::List(_) => {}
                }
                self.value(block, "B", left)?;
                (Does::Binary(BinaryOp::Compare(comparison)), None)
            }
            BuiltIn::And => (Does::Binary(BinaryOp::And), None),
            BuiltIn::Or => (Does::Binary(BinaryOp::Or), None),
            BuiltIn::Not => (Does::Unary(UnaryOp::Not), None),
            BuiltIn::Join => (Does::Binary(BinaryOp::Join), None),
            BuiltIn::StringTimes => (Does::Binary(BinaryOp::RepeatString), None),
            BuiltIn::Contains => (Does::Binary(BinaryOp::Contains), None),
            BuiltIn::Length => (Does::Unary(UnaryOp::Length), None),
            BuiltIn::Lowercase => (Does::Unary(UnaryOp::Lowercase), None),
            BuiltIn::AsNumber => (Does::Unary(UnaryOp::ToNumber), None),
            BuiltIn::IsNumber => (Does::Unary(UnaryOp::IsNumber), None),
            BuiltIn::NumberAsString | BuiltIn::BooleanAsString => {
                (Does::Unary(UnaryOp::Written), None)
            }
            BuiltIn::Format => (Does::Binary(BinaryOp::Format), None),
            BuiltIn::Ask => (Does::Ask { number: false }, None),
            BuiltIn::AskNumber => (Does::Ask { number: true }, None),
            BuiltIn::List => {
                let item = list_item_type(block)?;
                // A project has fewer blocks than a list has room for, so this always fits.
                let count = item_count(block);
                for number in 0..count {
                    self.item(block, &format!("{LIST_ITEM}{number}"), item, "This")?;
                }
                (Does::MakeList { item, count }, Some(Type::List(item)))
            }
            BuiltIn::Numbers => {
                let by = self.count(block)?;
                (Does::Numbers { by }, None)
            }
            BuiltIn::ListItem => {
                let (item, named) = self.list(block, "LIST")?;
                (Does::ItemOf(named), Some(item.kind()))
            }
            BuiltIn::ListLength => {
                self.list(block, "LIST")?;
                (Does::Unary(UnaryOp::ListLength), None)
            }
            BuiltIn::ListIsEmpty => {
                self.list(block, "LIST")?;
                (Does::Unary(UnaryOp::ListIsEmpty), None)
            }
            BuiltIn::ListContains => {
                let (item, named) = self.list(block, "LIST")?;
                let name = self.name_of(named);
                self.item(block, "ITEM", item, &name)?;
                (Does::Binary(BinaryOp::ListContains), None)
            }
            BuiltIn::ListJoin => {
                let (item, _) = self.list(block, "A")?;
                let kind = Type::List(item);
                self.value(block, "B", kind)?;
                (Does::Binary(BinaryOp::ListJoin), Some(kind))
            }
            BuiltIn::Split => (Does::Binary(BinaryOp::Split), None),
            BuiltIn::ListToString => {
                self.list(block, "LIST")?;
                (Does::Binary(BinaryOp::ListToString), None)
            }
            BuiltIn::Letters => (Does::Unary(UnaryOp::Letters), None),
            BuiltIn::Letter => (Does::Binary(BinaryOp::Letter), None),
            BuiltIn::ListSum => self.summary(block, Summary::Sum)?,
            BuiltIn::ListAverage => self.summary(block, Summary::Average)?,
            BuiltIn::ListSmallest => self.summary(block, Summary::Smallest)?,
            BuiltIn::ListLargest => self.summary(block, Summary::Largest)?,
            BuiltIn::ListSort => {
                let (item, _) = self.list(block, "LIST")?;
                if item == Item::Boolean {
                    let inside = self.inside_slot(block, "LIST")?;
                    return Err(at(inside, BlockError::CannotSortBooleans));
                }
                let sort = match choice(block, "ORDER")? {
                    "up" => UnaryOp::SortUp,
                    "down" => UnaryOp::SortDown,
                    other => return Err(unknown_choice(block, other)),
                };
                (Does::Unary(sort), Some(Type::List(item)))
            }
            BuiltIn::ListReverse => {
                let (item, _) = self.list(block, "LIST")?;
                (Does::Unary(UnaryOp::Reverse), Some(Type::List(item)))
            }
            BuiltIn::ListPosition => {
                let (item, named) = self.list(block, "LIST")?;
                let name = self.name_of(named);
                self.item(block, "ITEM", item, &name)?;
                (Does::PositionOf(named), None)
            }
            BuiltIn::ListLast => {
                let (item, named) = self.list(block, "LIST")?;
                (Does::LastOf(named), Some(item.kind()))
            }
            BuiltIn::ListRandom => {
                let (item, named) = self.list(block, "LIST")?;
                (Does::RandomOf(named), Some(item.kind()))
            }
            // Their shape isn't a value, so they never get here.
            BuiltIn::WhenStarted
            | BuiltIn::WhenReceived
            | BuiltIn::Broadcast
            | BuiltIn::BroadcastWait
            | BuiltIn::Wait
            | BuiltIn::WaitUntil
            | BuiltIn::Repeat
            | BuiltIn::RepeatWhileUntil
            | BuiltIn::Forever
            | BuiltIn::If
            | BuiltIn::Switch
            | BuiltIn::Stop
            | BuiltIn::SetVariable
            | BuiltIn::ChangeVariable
            | BuiltIn::Print
            | BuiltIn::Log
            | BuiltIn::ResetTimer
            | BuiltIn::SetTempo
            | BuiltIn::SetMorseDot
            | BuiltIn::Function
            | BuiltIn::Call
            | BuiltIn::SetInput
            | BuiltIn::ChangeInput
            | BuiltIn::Return
            | BuiltIn::ReturnValue
            | BuiltIn::For
            | BuiltIn::ListAdd
            | BuiltIn::ListReplace
            | BuiltIn::ListDelete
            | BuiltIn::ListClear
            | BuiltIn::ListRemove
            | BuiltIn::ListInsert => return Err(unknown_block(block)),
        };
        match listed.or(named) {
            Some(gives) => Ok((does, gives)),
            None => Err(unknown_block(block)),
        }
    }

    /// The step a module's block that gives a value adds last, and the type of that value.
    fn module_value(&mut self, block: &'a Block) -> Outcome<(Does, Type)> {
        let found = self.catalog.get(&block.kind);
        let Some((found, gives)) = found.and_then(|found| Some((found, found.pattern.gives()?)))
        else {
            return Err(unknown_block(block));
        };
        let device = self.device(block, found)?;
        let does = match found.pattern {
            Pattern::Give(give) => Does::Read {
                device,
                field: give.field,
                gives: give.gives,
                change: change(block, give.changed_by)?,
                places: give.places,
            },
            Pattern::Remembered(remembered) => Does::LastSent {
                device,
                command: remembered.sent_by,
                places: remembered.places,
                not_yet: remembered.not_yet,
            },
            // Their shape isn't a value, so they never get here.
            Pattern::Do(_)
            | Pattern::When(_)
            | Pattern::ForATime(_)
            | Pattern::Tune(_)
            | Pattern::Morse(_) => return Err(unknown_block(block)),
        };
        Ok((does, gives))
    }

    /// Fills the slots that take a value of one type, or a condition, in the order the block
    /// lists them. The block fills the others itself.
    fn fill(&mut self, block: &'a Block, built_in: BuiltIn) -> Outcome {
        for &(slot, takes) in built_in.slots() {
            match takes {
                Takes::Value(wanted) => self.value(block, slot, wanted)?,
                Takes::Condition => self.truth(block, slot)?,
                // The block's own code reads these, because their types follow its list.
                Takes::AnyValue | Takes::Stack | Takes::List | Takes::Item | Takes::Variable => {}
            }
        }
        Ok(())
    }

    /// The values a block's command takes. Each slot after the socket, but for how many seconds,
    /// gives one, in order: a list's choice now, or a value worked out by the steps added here.
    fn command_values(
        &mut self,
        block: &'a Block,
        found: &ModuleBlock,
    ) -> Outcome<Vec<Option<Value>>> {
        let mut fixed = Vec::new();
        let slots = found.slots.iter().copied();
        for slot in slots.filter(|&slot| slot != Slot::Socket && slot != Slot::Seconds) {
            fixed.push(match slot {
                Slot::Note => {
                    let name = choice(block, "NOTE")?;
                    let hz = note_hz(name).ok_or_else(|| unknown_choice(block, name))?;
                    Some(Value::number(hz))
                }
                Slot::Input(input) => match input.kind {
                    InputKind::Number { .. } => {
                        self.value(block, input.field, Type::Number)?;
                        None
                    }
                    InputKind::Text { .. } => {
                        self.any_value(block, input.field)?;
                        None
                    }
                    InputKind::Choice(choices) => {
                        let picked = choice(block, input.field)?;
                        let chosen = choices.iter().find(|choice| choice.id == picked);
                        let chosen = chosen.ok_or_else(|| unknown_choice(block, picked))?;
                        Some(chosen.value.clone())
                    }
                },
                other => {
                    let detail = format!("{} can't send a {} slot", block.kind, other.name());
                    return Err(at(block, Internal { detail }));
                }
            });
        }
        Ok(fixed)
    }

    /// Fills a module block's number slot, then adds a step.
    fn with_number(&mut self, block: &'a Block, slot: &str, does: Does) -> Outcome {
        self.value(block, slot, Type::Number)?;
        self.step(block, does);
        Ok(())
    }

    /// Fills the slots, then adds a step.
    fn fill_then(&mut self, block: &'a Block, built_in: BuiltIn, does: Does) -> Outcome {
        self.fill(block, built_in)?;
        self.step(block, does);
        Ok(())
    }

    /// Checks that each list on the block has one of its choices picked.
    fn check_choices(&self, block: &Block, built_in: BuiltIn) -> Outcome {
        for &(field, choices) in built_in.about().choices {
            let picked = choice(block, field)?;
            if !choices.contains(&picked) {
                return Err(unknown_choice(block, picked));
            }
        }
        Ok(())
    }

    /// A slot that must hold a value of this type.
    fn value(&mut self, block: &'a Block, slot: &str, wanted: Type) -> Outcome {
        let inside = self.inside_slot(block, slot)?;
        let found = self.expression(inside)?;
        if found == wanted {
            Ok(())
        } else {
            let error = BlockError::WrongType {
                needs: wanted,
                found,
            };
            Err(at(inside, error))
        }
    }

    /// The step of a block that works one number out from the list of numbers in its slot,
    /// which [`Compiler::fill`] has read already.
    fn summary(&mut self, block: &'a Block, summary: Summary) -> Outcome<(Does, Option<Type>)> {
        let inside = self.inside_slot(block, "LIST")?;
        let named = self.names(inside)?;
        Ok((Does::Summarize(named, summary), None))
    }

    /// What names the list a block gives: a variable, an input, or nothing.
    fn names(&mut self, inside: &Block) -> Outcome<Named> {
        Ok(match BuiltIn::from_kind(&inside.kind) {
            Some(BuiltIn::GetVariable) => Named::Variable(self.variable(inside)?.0),
            Some(BuiltIn::Input) => Named::Input(self.input(inside)?.place),
            _ => Named::Nothing,
        })
    }

    /// A slot that must hold a list. Returns the type of its items, and what names it.
    fn list(&mut self, block: &'a Block, slot: &str) -> Outcome<(Item, Named)> {
        let inside = self.inside_slot(block, slot)?;
        let named = self.names(inside)?;
        match self.expression(inside)? {
            Type::List(item) => Ok((item, named)),
            found @ (Type::Number | Type::String | Type::Boolean) => {
                Err(at(inside, BlockError::NotAList { found }))
            }
        }
    }

    /// A "for" loop: one step begins going through the list, the next puts each item in the
    /// variable or leaves when there are no more, and the last goes back for the next item. A
    /// "numbers from" block right in the loop is counted one number at a time, so the loop can
    /// count further than a list can hold.
    fn for_loop(&mut self, block: &'a Block) -> Outcome {
        let (variable, kind) = self.loop_variable(block)?;
        if !block.inputs.contains_key("LIST") {
            return Err(at(block, BlockError::ForNeedsList));
        }
        let inside = self.inside_slot(block, "LIST")?;
        let item = if BuiltIn::from_kind(&inside.kind) == Some(BuiltIn::Numbers) {
            let first = self.here();
            self.fill(inside, BuiltIn::Numbers)?;
            let by = self.count(inside)?;
            self.step(inside, Does::ForCount { by });
            self.begins(first, inside);
            Item::Number
        } else {
            let (item, _) = self.list(block, "LIST")?;
            self.step(block, Does::ForList);
            item
        };
        if kind != item.kind() {
            let variable = self.name_of(Named::Variable(variable));
            let error = BlockError::ForWrongVariable {
                variable,
                kind,
                item,
            };
            return Err(at(block, error));
        }
        let next = self.step(block, Does::ForNext { variable, end: 0 });
        let leaves = self.loop_body(block, true)?;
        let again = self.step(block, Does::NextPass(next));
        self.pause_at(again, block);
        let end = self.here();
        self.fix(next, Does::ForNext { variable, end });
        self.leave_to_here(&leaves, true);
        Ok(())
    }

    /// The variable a "for" loop sets: the one named by the variable block in its first space.
    /// Nothing else fits there, as the loop puts each item in it.
    fn loop_variable(&mut self, block: &'a Block) -> Outcome<(usize, Type)> {
        let needs = || at(block, BlockError::ForNeedsVariable);
        let inside = *block.inputs.get("VAR").ok_or_else(needs)?;
        let inside = self.block(inside)?;
        if BuiltIn::from_kind(&inside.kind) != Some(BuiltIn::GetVariable) {
            return Err(needs());
        }
        self.variable(inside)
    }

    /// Adds the steps that leave where a "numbers from" block counts from and to, which
    /// [`Compiler::fill`] has read already, and how far apart if it has a "by". Returns whether
    /// it has one. With all three typed in, a "by" of 0 or one that points away from the end is
    /// found here, before anything runs.
    fn count(&mut self, block: &'a Block) -> Outcome<bool> {
        let by = block.inputs.contains_key(COUNT_BY);
        if !by {
            return Ok(false);
        }
        self.value(block, COUNT_BY, Type::Number)?;
        let typed = |slot: &str| {
            let inside = self.inside_slot(block, slot).ok()?;
            (BuiltIn::from_kind(&inside.kind) == Some(BuiltIn::Number))
                .then(|| number_field(inside, "NUM").ok())
                .flatten()
        };
        match (typed("FROM"), typed("TO"), typed(COUNT_BY)) {
            (_, _, Some(0.0)) => Err(at(block, BlockError::CountByZero)),
            (Some(from), Some(to), Some(by)) if Count::wrong_way(from, to, by) => {
                let written = |number| Value::number(number).to_string();
                let error = BlockError::CountWrongWay {
                    from: written(from),
                    to: written(to),
                    by: written(by),
                };
                Err(at(block, error))
            }
            _ => Ok(true),
        }
    }

    /// The list variable that a block which changes a list names: its number, the type of its
    /// items and its name.
    fn list_variable(&mut self, block: &Block) -> Outcome<(usize, Item, String)> {
        let (place, kind) = self.variable(block)?;
        let name = self.name_of(Named::Variable(place));
        match kind {
            Type::List(item) => Ok((place, item, name)),
            Type::Number | Type::String | Type::Boolean => {
                let variable = name;
                Err(at(block, BlockError::NotAListVariable { variable, kind }))
            }
        }
    }

    /// What a message calls a list.
    fn name_of(&self, named: Named) -> String {
        let name = match named {
            Named::Variable(place) => self.program.variable_names.get(place),
            Named::Input(place) => self
                .current
                .and_then(|(_, function)| function.inputs.get(place))
                .map(|input| &input.name),
            Named::Nothing => None,
        };
        name.map_or_else(|| UNNAMED_LIST.to_owned(), Clone::clone)
    }

    /// A slot that must hold a value of the type of a list's items. `list` is what a message
    /// calls the list.
    fn item(&mut self, block: &'a Block, slot: &str, item: Item, list: &str) -> Outcome {
        let inside = self.inside_slot(block, slot)?;
        let found = self.expression(inside)?;
        if found == item.kind() {
            return Ok(());
        }
        let found = typed_in(inside).unwrap_or_else(|| format!("a {found}"));
        let list = list.to_owned();
        Err(at(inside, BlockError::ListCantHold { list, item, found }))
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
            .ok_or_else(|| at(block, BlockError::EmptySlot))?;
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

    /// A switch: one step goes to the blocks of the matching case, each case's blocks end by
    /// going past the default's, and the default's are last.
    fn switch(&mut self, block: &'a Block) -> Outcome {
        let checked = self.inside_slot(block, "VALUE")?;
        let kind = self.expression(checked)?;
        match kind {
            Type::Boolean => return Err(at(checked, BlockError::SwitchOnBoolean)),
            Type::List(_) => return Err(at(checked, BlockError::SwitchOnList)),
            Type::Number | Type::String => {}
        }
        let values = cases(block, kind)?;
        let place = self.program.switches.len();
        self.program.switches.push(SwitchCode::default());
        self.step(block, Does::Switch(place));
        let mut cases = Vec::with_capacity(values.len());
        let mut ends = Vec::with_capacity(values.len());
        for (number, value) in values.into_iter().enumerate() {
            cases.push((value, self.here()));
            self.inside(block, &format!("{CASE_STACK}{number}"))?;
            ends.push(self.step(block, Does::Jump(0)));
        }
        let otherwise = self.here();
        self.inside(block, "DEFAULT")?;
        let end = self.here();
        for jump in ends {
            self.fix(jump, Does::Jump(end));
        }
        if let Some(switch) = self.program.switches.get_mut(place) {
            *switch = SwitchCode { cases, otherwise };
        }
        Ok(())
    }

    /// Checks each part's condition in turn, and runs the blocks of the first that is true, or
    /// the else's if none is. The conditions after it aren't checked.
    fn if_chain(&mut self, block: &'a Block) -> Outcome {
        let parts = if_parts(block);
        let has_else = block.inputs.contains_key(ELSE);
        let mut ends = Vec::with_capacity(parts.len());
        let last = parts.len().saturating_sub(1);
        for (number, (condition, stack)) in parts.iter().enumerate() {
            self.truth(block, condition)?;
            let check = self.step(block, Does::JumpIfFalse(0));
            self.inside(block, stack)?;
            if number < last || has_else {
                ends.push(self.step(block, Does::Jump(0)));
            }
            self.fix(check, Does::JumpIfFalse(self.here()));
        }
        self.inside(block, ELSE)?;
        let end = self.here();
        for jump in ends {
            self.fix(jump, Does::Jump(end));
        }
        Ok(())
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
                HardwareError::WrongSocket {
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
                BlockError::SocketShared {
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
        Ok(DeviceId::new(
            devices
                .iter()
                .position(|known| *known == device)
                .unwrap_or_else(|| {
                    devices.push(device);
                    devices.len().saturating_sub(1)
                }),
        ))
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
        let missing = || Internal {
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
        let missing = || at(block, BlockError::MissingTune);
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
            ZonkError::from(ProjectError::Unreadable { detail }).into()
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

/// The slot a "numbers from" block has once "+ by" is pressed.
const COUNT_BY: &str = "BY";

/// The slot of each item of a list block, with a number after it, counting from 0.
const LIST_ITEM: &str = "ITEM";

/// The type of a list block's items, from the field that never changes once it is placed.
fn list_item_type(block: &Block) -> Outcome<Item> {
    let name = choice(block, "TYPE")?;
    let kind = Type::checked(name).and_then(Item::of);
    kind.ok_or_else(|| unknown_choice(block, name))
}

/// How many items a list block has: one for each slot `ITEM0`, `ITEM1` and so on, up to the
/// last one that holds something. One left empty before that is found when it is read.
fn item_count(block: &Block) -> usize {
    let numbered = |name: &String| name.strip_prefix(LIST_ITEM)?.parse::<usize>().ok();
    let last = block.inputs.keys().filter_map(numbered).max();
    last.map_or(0, |last| last.saturating_add(1))
}

/// What was typed into a number, string or true-or-false block, as a message shows it.
fn typed_in(block: &Block) -> Option<String> {
    match BuiltIn::from_kind(&block.kind)? {
        BuiltIn::Number => Some(Value::number(number_field(block, "NUM").ok()?).to_string()),
        BuiltIn::Text => Some(format!("\"{}\"", start_of(choice(block, "TEXT").ok()?))),
        BuiltIn::Boolean => Some(choice(block, "BOOL").ok()?.to_owned()),
        _ => None,
    }
}

/// The slots of an "if" part: its condition and its blocks. An "else if" adds a number to each.
const IF_CONDITION: &str = "CONDITION";
const IF_STACK: &str = "DO";
/// The slot of the blocks an "if" runs when nothing is true.
const ELSE: &str = "ELSE";

/// The start of the name of a switch's field for each case's value, and of its slot for each
/// case's blocks. The first case's are `CASE0` and `DO0`.
const CASE_VALUE: &str = "CASE";
const CASE_STACK: &str = "DO";

/// A switch's case values, in order. Each has to be of the type the switch checks, and no two
/// can be the same.
fn cases(block: &Block, kind: Type) -> Outcome<Vec<Value>> {
    let mut values: Vec<Value> = Vec::new();
    for number in 0..case_count(block) {
        let (found, value) = match block.fields.get(&format!("{CASE_VALUE}{number}")) {
            Some(Field::Number(number)) => (Type::Number, Value::number(*number)),
            Some(Field::Text(text)) => (Type::String, Value::String(text.clone())),
            _ => return Err(at(block, BlockError::EmptySlot)),
        };
        if found != kind {
            return Err(at(block, BlockError::CaseWrongType { needs: kind, found }));
        }
        if values.contains(&value) {
            let case = match &value {
                Value::String(text) => format!("\"{}\"", start_of(text)),
                other => other.to_string(),
            };
            return Err(at(block, BlockError::CaseTwice { case }));
        }
        values.push(value);
    }
    Ok(values)
}

/// How many cases a switch has: one for each field `CASE0`, `CASE1` and so on, counting up.
fn case_count(block: &Block) -> usize {
    (0..=block.fields.len())
        .find(|number| !block.fields.contains_key(&format!("{CASE_VALUE}{number}")))
        .unwrap_or_default()
}

/// The slots of an "if": `CONDITION` and `DO`, then a numbered pair for each "else if", such as
/// `CONDITION1` and `DO1`. An empty "else if" saves neither, so the last pair with either is the
/// last part.
fn if_parts(block: &Block) -> Vec<(String, String)> {
    let numbered = |name: &str| {
        [IF_CONDITION, IF_STACK]
            .iter()
            .find_map(|start| name.strip_prefix(start)?.parse::<usize>().ok())
    };
    let last = block
        .inputs
        .keys()
        .filter_map(|name| numbered(name))
        .max()
        .unwrap_or(0);
    let mut parts = vec![(IF_CONDITION.to_owned(), IF_STACK.to_owned())];
    parts.extend((1..=last).map(|number| {
        (
            format!("{IF_CONDITION}{number}"),
            format!("{IF_STACK}{number}"),
        )
    }));
    parts
}

/// The first block of each part of an "if", then of its else.
fn if_stacks(block: &Block) -> Vec<Option<usize>> {
    if_parts(block)
        .into_iter()
        .map(|(_, stack)| stack)
        .chain([ELSE.to_owned()])
        .map(|slot| block.inputs.get(&slot).copied())
        .collect()
}

/// The first block of each case of a switch, then of its default.
fn switch_stacks(block: &Block) -> Vec<Option<usize>> {
    (0..case_count(block))
        .map(|number| format!("{CASE_STACK}{number}"))
        .chain(["DEFAULT".to_owned()])
        .map(|slot| block.inputs.get(&slot).copied())
        .collect()
}

/// Gives each ID a number, in the order they turn up.
fn number_of(known: &mut BTreeMap<String, usize>, id: &str) -> usize {
    let next = known.len();
    *known.entry(id.to_owned()).or_insert(next)
}

fn at(block: &Block, error: impl Into<ZonkError>) -> Problem {
    Problem {
        error: error.into(),
        block: Some(block.id.clone()),
    }
}

/// The command of a block's part that it sends, by its name. Not having it is a mistake in the
/// part's driver.
fn command(block: &Block, found: &ModuleBlock, name: &str) -> Outcome<&'static Command> {
    let command = found.commands.iter().find(|command| command.name == name);
    command.ok_or_else(|| {
        let detail = format!("{} has no {name} command", block.kind);
        at(block, Internal { detail })
    })
}

/// Whether a block waits for a number to go past a limit, above or below as its own choice says,
/// as the older "goes above" and "goes below" blocks became.
fn chooses_above_or_below(action: Pattern) -> bool {
    matches!(
        action,
        Pattern::When(When {
            watch: Watch::Passes { compare: None, .. },
            ..
        })
    )
}

/// What a block's slot changes a reading into, if anything.
fn change(block: &Block, changed_by: Option<ChangedBy>) -> Outcome<Option<Change>> {
    Ok(match changed_by {
        None => None,
        Some(ChangedBy::Unit) => Some(Change::Length(unit(block)?)),
        Some(ChangedBy::Scale) => Some(Change::Heat(scale(block)?)),
    })
}

/// What a "when" block's reading must do to start its stack. A limit is changed into the
/// reading's own unit and kept inside the range its driver declares.
fn trigger(block: &Block, found: &ModuleBlock, when: When) -> Outcome<Trigger> {
    let Watch::Passes {
        compare,
        changed_by,
        ..
    } = when.watch
    else {
        return Ok(Trigger::TurnsTrue);
    };
    let range = found.readings.get(when.field).and_then(|field| field.range);
    let Some(range) = range else {
        let detail = format!("{} has no range for reading {}", block.kind, when.field);
        return Err(at(block, Internal { detail }));
    };
    let (least, most) = (f64::from(range.least), f64::from(range.most));
    let limit = number_field(block, "LIMIT")?;
    let limit = change(block, changed_by)?.map_or(limit, |change| change.back(limit));
    let limit = limit.clamp(least, most);
    let compare = match compare {
        Some(compare) => compare,
        None => match choice(block, "COMPARE")? {
            "above" => Compare::Above,
            "below" => Compare::Below,
            other => return Err(unknown_choice(block, other)),
        },
    };
    let rearm = f64::from(range.rearm);
    Ok(match compare {
        Compare::Above => Trigger::Above {
            limit,
            rearm: (limit - rearm).max(least),
        },
        Compare::Below => Trigger::Below {
            limit,
            rearm: (limit + rearm).min(most),
        },
    })
}

fn unknown_block(block: &Block) -> Problem {
    at(
        block,
        BlockError::UnknownBlock {
            kind: block.kind.clone(),
        },
    )
}

fn unknown_choice(block: &Block, choice: &str) -> Problem {
    at(
        block,
        BlockError::UnknownChoice {
            choice: choice.to_owned(),
        },
    )
}

fn named<'b>(block: &'b Block, name: &str) -> Outcome<&'b str> {
    match block.fields.get(name) {
        Some(Field::Variable(id)) => Ok(id),
        _ => Err(at(block, BlockError::EmptySlot)),
    }
}

fn choice<'b>(block: &'b Block, name: &str) -> Outcome<&'b str> {
    match block.fields.get(name) {
        Some(Field::Text(text)) => Ok(text),
        _ => Err(at(block, BlockError::EmptySlot)),
    }
}

fn number_field(block: &Block, name: &str) -> Outcome<f64> {
    match block.fields.get(name) {
        Some(Field::Number(number)) => Ok(*number),
        _ => Err(at(block, BlockError::EmptySlot)),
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
    use crate::Item;
    use crate::catalog::{Command, Places};
    use crate::testing::{
        LIGHT_COMMANDS, RING_COMMANDS, SCREEN_COMMANDS, SERVO_COMMANDS, TONE_COMMANDS, block,
        block_error, catalog, number, project, slot, when_started, with_next,
    };

    /// The step that sends the first device this command.
    fn send(command: &'static Command, fixed: Vec<Option<Value>>) -> Does {
        Does::Send {
            device: DeviceId::new(0),
            command,
            fixed,
        }
    }

    fn read(stacks: &[String]) -> Outcome<Program> {
        Program::read(&project(stacks), &catalog())
    }

    fn steps(blocks: &[String]) -> Vec<Does> {
        let program = read(&[when_started(blocks)]).unwrap();
        program.steps.into_iter().map(|step| step.does).collect()
    }

    fn problem(body: String) -> (BlockError, String) {
        let problem = read(&[when_started(&[body])]).unwrap_err();
        (block_error(&problem.error), problem.block.unwrap())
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
            Does::Unary(UnaryOp::Not),
            Does::JumpIfFalse(6),
            give(1.0),
            Does::Log,
            Does::NextPass(0),
            Does::End,
        ];
        let mode = |mode: &str| format!(r#""MODE":"{mode}""#);
        let repeat = |mode: &str| block(BuiltIn::RepeatWhileUntil.kind(), "u", mode, &body);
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
            (BlockError::StopLoopOutside, "s".into())
        );
        let lone = block("zonk_if", "i", "", &inside(&[stop_loop("t")]));
        assert_eq!(problem(lone), (BlockError::StopLoopOutside, "t".into()));
        // After a loop it has left, it is outside again.
        let forever = block("zonk_forever", "f", "", &inside(&[stop_loop("s")]));
        let program = read(&[when_started(&[forever, stop_loop("late")])]);
        assert_eq!(program.unwrap_err().block.as_deref(), Some("late"));
    }

    #[test]
    fn loose_blocks_are_ignored_even_when_they_are_wrong() {
        let loose = block("nonsense", "x", "", "");
        let program = read(&[loose, when_started(&[])]).unwrap();
        assert_eq!(program.scripts.len(), 1);
        assert_eq!(program.steps.len(), 1);
    }

    #[test]
    fn a_project_needs_something_to_start_it() {
        let waiting = block("zonk_when_received", "m", r#""MESSAGE":{"id":"go"}"#, "");
        for stacks in [vec![], vec![log("l")], vec![waiting]] {
            assert_eq!(read(&stacks), Err(BlockError::NothingToStart.into()));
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
            assert_eq!(problem(body), (BlockError::EmptySlot, "b".into()));
        }
    }

    #[test]
    fn unknown_blocks_and_choices_are_named() {
        let unknown = |kind: &str| BlockError::UnknownBlock { kind: kind.into() };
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
                BlockError::UnknownChoice { choice }
            );
        }
    }

    #[test]
    fn a_socket_must_fit_and_belong_to_one_module() {
        let light = |socket: &str| {
            let fields = format!(r#""SOCKET":"{socket}","STATE":"on""#);
            block("mod:led_button:set_light", "b", &fields, "")
        };
        let wrong = read(&[when_started(&[light("A0")])]).unwrap_err();
        assert!(matches!(
            wrong.error.downcast_ref(),
            Some(HardwareError::WrongSocket { .. })
        ));
        // An analog socket on a button is refused when the project is read, before anything
        // runs, at the block that picked it.
        let button = block("mod:led_button:when_pressed", "p", r#""SOCKET":"A2""#, "");
        let refused = read(&[button]).unwrap_err();
        assert_eq!(refused.block, Some("p".into()));
        assert_eq!(
            refused.error.message(),
            "The LED button can't use A2. Pick another socket on this block."
        );
        let buzzer = block("mod:buzzer:stop", "z", r#""SOCKET":"D16""#, "");
        let problem = read(&[when_started(&[light("D16"), buzzer])]).unwrap_err();
        assert_eq!(problem.block, Some("z".into()));
        assert_eq!(
            block_error(&problem.error),
            BlockError::SocketShared {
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
        let program = read(&[when_started(&[light.clone(), light]), pressed]).unwrap();
        let signals: Vec<_> = program
            .devices
            .iter()
            .map(|device| device.signal.as_str())
            .collect();
        assert_eq!(signals, ["light", "button"]);
        assert_eq!(
            program.scripts[1].event,
            Event::Reading {
                device: DeviceId::new(1),
                field: 0,
                trigger: Trigger::TurnsTrue
            }
        );
    }

    /// A "when" block's event on the first device.
    fn first(field: usize, trigger: Trigger) -> Event {
        Event::Reading {
            device: DeviceId::new(0),
            field,
            trigger,
        }
    }

    fn above(limit: f64, rearm: f64) -> Trigger {
        Trigger::Above { limit, rearm }
    }

    fn below(limit: f64, rearm: f64) -> Trigger {
        Trigger::Below { limit, rearm }
    }

    #[test]
    fn a_distance_event_is_kept_in_centimeters_and_in_range() {
        for (limit, unit, expected) in [
            (20, "cm", below(20.0, 22.0)),
            (10, "in", below(25.4, 27.4)),
            (999, "in", below(350.0, 350.0)),
            (-5, "cm", below(0.0, 2.0)),
        ] {
            let fields = format!(r#""SOCKET":"D22","LIMIT":{limit},"UNIT":"{unit}""#);
            let program = read(&[block("mod:ranger:when_closer", "c", &fields, "")]).unwrap();
            assert_eq!(
                program.scripts[0].event,
                first(0, expected),
                "{limit} {unit}"
            );
        }
    }

    #[test]
    fn a_when_block_watches_the_reading_it_names_with_its_limit_in_that_reading_s_unit() {
        let humid = block("mod:air:when_humid", "h", r#""SOCKET":"D5","LIMIT":70"#, "");
        assert_eq!(
            read(&[humid]).unwrap().scripts[0].event,
            first(1, above(70.0, 68.0))
        );
        for (limit, scale, expected) in [
            (77, "F", above(25.0, 24.0)),
            (212, "F", above(80.0, 79.0)),
            (-50, "C", above(-40.0, -40.0)),
        ] {
            let fields = format!(r#""SOCKET":"D5","LIMIT":{limit},"SCALE":"{scale}""#);
            let warmer = block("mod:air:when_warmer", "w", &fields, "");
            assert_eq!(
                read(&[warmer]).unwrap().scripts[0].event,
                first(0, expected),
                "{limit} {scale}"
            );
        }
    }

    #[test]
    fn a_when_block_whose_reading_has_no_range_is_a_mistake_in_its_driver() {
        let mut catalog = catalog();
        if let Some(found) = catalog.get_mut("mod:light:when_level") {
            found.readings = &[];
        }
        let fields = r#""SOCKET":"A0","COMPARE":"above","LIMIT":5"#;
        let text = project(&[block("mod:light:when_level", "l", fields, "")]);
        let problem = Program::read(&text, &catalog).unwrap_err();
        assert_eq!(problem.block.as_deref(), Some("l"));
        assert!(
            problem.error.downcast_ref::<Internal>().is_some(),
            "{}",
            problem.error
        );
    }

    #[test]
    fn a_level_event_is_kept_in_range_and_needs_an_analog_socket() {
        for (compare, limit, expected) in [
            ("above", 40.0, above(40.0, 38.0)),
            ("above", 150.0, above(100.0, 98.0)),
            ("above", 1.0, above(1.0, 0.0)),
            ("below", -5.0, below(0.0, 2.0)),
            ("below", 12.5, below(12.5, 14.5)),
            ("below", 99.0, below(99.0, 100.0)),
        ] {
            let fields = format!(r#""SOCKET":"A0","COMPARE":"{compare}","LIMIT":{limit}"#);
            let program = read(&[block("mod:light:when_level", "l", &fields, "")]).unwrap();
            assert_eq!(
                program.scripts[0].event,
                first(0, expected),
                "{compare} {limit}"
            );
        }
        let sideways = r#""SOCKET":"A0","COMPARE":"sideways","LIMIT":5"#;
        let found = read(&[block("mod:light:when_level", "l", sideways, "")]).unwrap_err();
        assert!(matches!(
            block_error(&found.error),
            BlockError::UnknownChoice { .. }
        ));
        let level = block("mod:light:level", "v", r#""SOCKET":"D16""#, "");
        let log = block("zonk_log", "w", "", &slot("TEXT", &level));
        let found = read(&[when_started(&[log])]).unwrap_err();
        assert_eq!(
            found.error,
            HardwareError::WrongSocket {
                module: "light sensor".into(),
                socket: "D16".into()
            }
            .into()
        );
    }

    #[test]
    fn temperature_is_in_celsius_or_fahrenheit_and_gives_a_number() {
        let temperature = |scale: &str| {
            let fields = format!(r#""SOCKET":"D5","SCALE":"{scale}""#);
            let reading = block("mod:air:temperature", "t", &fields, "");
            read(&[when_started(&[block(
                "zonk_log",
                "w",
                "",
                &slot("TEXT", &reading),
            )])])
        };
        for (scale, expected) in [("C", Scale::Celsius), ("F", Scale::Fahrenheit)] {
            let program = temperature(scale).unwrap();
            let wanted = Does::Read {
                device: DeviceId::new(0),
                field: 0,
                gives: Type::Number,
                change: Some(Change::Heat(expected)),
                places: Places::Tenths,
            };
            assert!(program.steps.iter().any(|step| step.does == wanted));
        }
        assert!(matches!(
            block_error(&temperature("K").unwrap_err().error),
            BlockError::UnknownChoice { .. }
        ));
        let humidity = block("mod:air:humidity", "h", r#""SOCKET":"D5""#, "");
        let wait = block("zonk_wait", "w", "", &slot("SECONDS", &humidity));
        let program = read(&[when_started(&[wait])]).unwrap();
        assert!(program.steps.iter().any(|step| step.does
            == Does::Read {
                device: DeviceId::new(0),
                field: 1,
                gives: Type::Number,
                change: None,
                places: Places::Whole,
            }));
        let as_text = block("zonk_print", "p", "", &slot("TEXT", &humidity));
        assert!(
            read(&[when_started(&[as_text])]).is_ok(),
            "print takes any value"
        );
    }

    #[test]
    fn a_block_sends_its_command_with_its_list_s_choice_and_the_values_in_its_slots() {
        let light = |state: &str| {
            let fields = format!(r#""SOCKET":"D16","STATE":"{state}""#);
            block("mod:led_button:set_light", "l", &fields, "")
        };
        for (state, on) in [("on", true), ("off", false)] {
            assert_eq!(
                steps(&[light(state)])[0],
                send(&LIGHT_COMMANDS[0], vec![Some(Value::Boolean(on))])
            );
        }
        assert_eq!(
            problem(light("dim")),
            (
                BlockError::UnknownChoice {
                    choice: "dim".into()
                },
                "l".into()
            )
        );
    }

    #[test]
    fn a_block_whose_command_or_slot_its_driver_lacks_is_a_mistake_in_the_driver() {
        let off = block("mod:ring:off", "o", r#""SOCKET":"PWM""#, "");
        let text = project(&[when_started(&[off])]);
        let mut lacking = catalog();
        if let Some(found) = lacking.get_mut("mod:ring:off") {
            found.commands = &[];
        }
        let problem = Program::read(&text, &lacking).unwrap_err();
        assert_eq!(problem.block.as_deref(), Some("o"));
        assert_eq!(
            problem
                .error
                .downcast_ref::<Internal>()
                .map(|found| found.detail.as_str()),
            Some("mod:ring:off has no off command")
        );
        let mut odd = catalog();
        if let Some(found) = odd.get_mut("mod:ring:off") {
            found.slots = &[Slot::Socket, Slot::Code];
        }
        let problem = Program::read(&text, &odd).unwrap_err();
        assert_eq!(
            problem
                .error
                .downcast_ref::<Internal>()
                .map(|found| found.detail.as_str()),
            Some("mod:ring:off can't send a code slot")
        );
    }

    #[test]
    fn a_screen_has_two_lines_and_colors_take_numbers() {
        let text = block("zonk_text", "t", r#""TEXT":"Hi""#, "");
        let show = |line: &str| {
            let fields = format!(r#""SOCKET":"I2C","LINE":"{line}""#);
            block("mod:screen:show", "s", &fields, &slot("TEXT", &text))
        };
        let program = read(&[when_started(&[show("2")])]).unwrap();
        assert!(program.steps.iter().any(
            |step| step.does == send(&SCREEN_COMMANDS[0], vec![Some(Value::number(2.0)), None])
        ));
        assert!(matches!(
            block_error(&read(&[when_started(&[show("3")])]).unwrap_err().error),
            BlockError::UnknownChoice { .. }
        ));
        let inputs = format!(
            "{},{},{}",
            number("RED", 1.0),
            slot("GREEN", &text),
            number("BLUE", 3.0)
        );
        let color = block("mod:screen:color", "c", r#""SOCKET":"I2C""#, &inputs);
        assert!(matches!(
            block_error(&read(&[when_started(&[color])]).unwrap_err().error),
            BlockError::WrongType { .. }
        ));
    }

    #[test]
    fn a_strip_s_blocks_take_numbers_for_the_led_and_its_color() {
        let text = block("zonk_text", "t", r#""TEXT":"one""#, "");
        let color = format!(
            "{},{},{}",
            number("RED", 1.0),
            number("GREEN", 2.0),
            number("BLUE", 3.0)
        );
        let set = |led: &str| {
            let inputs = format!("{led},{color}");
            block("mod:ring:set_led", "s", r#""SOCKET":"PWM""#, &inputs)
        };
        let all = block("mod:ring:set_all", "a", r#""SOCKET":"PWM""#, &color);
        let off = block("mod:ring:off", "o", r#""SOCKET":"PWM""#, "");
        let program = read(&[when_started(&[set(&number("LED", 4.0)), all, off])]).unwrap();
        let ring = DeviceId::new(0);
        let does: Vec<_> = program.steps.iter().map(|step| step.does.clone()).collect();
        assert_eq!(ring, DeviceId::new(0));
        for wanted in [
            send(&RING_COMMANDS[0], vec![None; 4]),
            send(&RING_COMMANDS[1], vec![None; 3]),
            send(&RING_COMMANDS[2], Vec::new()),
        ] {
            assert!(does.contains(&wanted), "{wanted:?} in {does:?}");
        }
        assert!(matches!(
            block_error(
                &read(&[when_started(&[set(&slot("LED", &text))])])
                    .unwrap_err()
                    .error
            ),
            BlockError::WrongType { .. }
        ));
        let in_d5 = block("mod:ring:off", "o", r#""SOCKET":"D5""#, "");
        assert!(
            read(&[when_started(&[in_d5])]).is_err(),
            "only the PWM socket"
        );
    }

    #[test]
    fn older_goes_above_and_goes_below_blocks_still_run() {
        for (kind, expected) in [
            ("mod:light:when_above", first(0, above(40.0, 38.0))),
            ("mod:light:when_below", first(0, below(40.0, 42.0))),
        ] {
            let older = block(kind, "l", r#""SOCKET":"A0","LIMIT":40"#, "");
            let program = read(&[older]).unwrap();
            assert_eq!(program.scripts[0].event, expected, "{kind}");
        }
        // Only where the newer block is a level event with a choice. Otherwise it stays unknown,
        // so it isn't an event and nothing starts.
        let unknown = block("mod:air:when_above", "a", r#""SOCKET":"D5","LIMIT":4"#, "");
        assert_eq!(
            block_error(&read(&[unknown]).unwrap_err().error),
            BlockError::NothingToStart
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
        let program = read(&[when_started(&[turn(&ninety)])]).unwrap();
        assert!(
            program
                .steps
                .iter()
                .any(|step| step.does == send(&SERVO_COMMANDS[0], vec![None]))
        );
        assert!(matches!(
            block_error(&read(&[when_started(&[turn(&text)])]).unwrap_err().error),
            BlockError::WrongType { .. }
        ));
        let on_d5 = block(
            "mod:servo:turn",
            "s",
            r#""SOCKET":"D5""#,
            &number("DEGREES", 1.0),
        );
        assert!(matches!(
            read(&[when_started(&[on_d5])])
                .unwrap_err()
                .error
                .downcast_ref(),
            Some(HardwareError::WrongSocket { .. })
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
        let program = read(&[when_started(&[set("x"), set("y"), set("x")])]).unwrap();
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
        let text = project(&[when_started(&[play("t1"), play("t1")])]);
        let with = |notes: &str| {
            text.replacen(
                '{',
                &format!(r#"{{"zonk_tunes":[{{"id":"t1","name":"verse","notes":"{notes}"}}],"#),
                1,
            )
        };
        let program = Program::read(&with("A4:1"), &catalog()).unwrap();
        assert_eq!(program.tunes.len(), 1);
        assert_eq!(
            program.steps[1].does,
            Does::Tune {
                device: DeviceId::new(0),
                command: &TONE_COMMANDS[0],
                tune: 0
            }
        );
        let damaged = Program::read(&with("A4"), &catalog()).unwrap_err();
        assert!(matches!(
            block_error(&damaged.error),
            BlockError::BadTune { .. }
        ));
        assert_eq!(problem(play("gone")).0, BlockError::MissingTune);
    }

    #[test]
    fn too_many_stacks_are_refused() {
        assert!(read(&vec![when_started(&[]); 200]).is_ok());
        let problem = read(&vec![when_started(&[]); 201]).unwrap_err();
        assert!(matches!(
            problem.error.downcast_ref(),
            Some(ProjectError::TooBig { .. })
        ));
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
            [
                Does::Morse {
                    device: DeviceId::new(0),
                    command: &LIGHT_COMMANDS[0],
                    on: &[Value::Boolean(true)],
                    code: 0
                },
                Does::Morse {
                    device: DeviceId::new(1),
                    command: &TONE_COMMANDS[0],
                    on: &[Value::Number(600.0)],
                    code: 1
                },
                Does::End
            ]
        );
        let wrong = block(
            "mod:buzzer:play_morse",
            "p",
            r#""SOCKET":"D5","CODE":"SOS""#,
            "",
        );
        assert_eq!(problem(wrong).0, BlockError::BadMorse { found: "S".into() });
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

    fn wrong(needs: Type, found: Type) -> BlockError {
        BlockError::WrongType { needs, found }
    }

    /// Reads a started stack in a project with these variables and their types.
    fn with_variables(variables: &str, blocks: &[String]) -> Outcome<Program> {
        let text = project(&[when_started(blocks)]).replacen(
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
                Does::Binary(BinaryOp::Join),
            ),
            (
                with(
                    "zonk_string_times",
                    "x",
                    "",
                    &[("TEXT", &string), ("TIMES", &number)],
                ),
                Does::Binary(BinaryOp::RepeatString),
            ),
            (
                with(
                    "zonk_contains",
                    "c",
                    "",
                    &[("TEXT", &string), ("PART", &string)],
                ),
                Does::Binary(BinaryOp::Contains),
            ),
            (
                with("zonk_length", "l", "", &[("TEXT", &string)]),
                Does::Unary(UnaryOp::Length),
            ),
            (
                with("zonk_lowercase", "l", "", &[("TEXT", &string)]),
                Does::Unary(UnaryOp::Lowercase),
            ),
            (
                with("zonk_as_number", "a", "", &[("TEXT", &string)]),
                Does::Unary(UnaryOp::ToNumber),
            ),
            (
                with("zonk_is_number", "i", "", &[("TEXT", &string)]),
                Does::Unary(UnaryOp::IsNumber),
            ),
            (
                with("zonk_number_as_string", "w", "", &[("NUMBER", &number)]),
                Does::Unary(UnaryOp::Written),
            ),
            (
                with("zonk_boolean_as_string", "w", "", &[("VALUE", &truth)]),
                Does::Unary(UnaryOp::Written),
            ),
            (
                with(
                    "zonk_format",
                    "f",
                    "",
                    &[("NUMBER", &number), ("PLACES", &number)],
                ),
                Does::Binary(BinaryOp::Format),
            ),
            (
                compare("not_equal", &truth, &truth),
                Does::Binary(BinaryOp::Compare(Comparison::NotEqual)),
            ),
            (
                compare("equal", &string, &string),
                Does::Binary(BinaryOp::Compare(Comparison::Equal)),
            ),
            (
                compare("less", &string, &string),
                Does::Binary(BinaryOp::Compare(Comparison::Less)),
            ),
            (
                compare("less_or_equal", &string, &string),
                Does::Binary(BinaryOp::Compare(Comparison::LessOrEqual)),
            ),
            (
                compare("more_or_equal", &string, &string),
                Does::Binary(BinaryOp::Compare(Comparison::MoreOrEqual)),
            ),
            (truth.clone(), Does::Give(Value::Boolean(true))),
            (boolean("f", "false"), Does::Give(Value::Boolean(false))),
            (
                pressed.clone(),
                Does::Read {
                    device: DeviceId::new(0),
                    field: 0,
                    gives: Type::Boolean,
                    change: None,
                    places: Places::Exact,
                },
            ),
            (
                distance,
                Does::Read {
                    device: DeviceId::new(0),
                    field: 0,
                    gives: Type::Number,
                    change: Some(Change::Length(Unit::Centimeters)),
                    places: Places::Tenths,
                },
            ),
        ] {
            let steps = steps(&[log_of(&value)]);
            assert_eq!(steps[steps.len() - 3], does, "{value}");
            assert_eq!(steps[steps.len() - 2], Does::Log);
        }
        assert!(
            read(&[when_started(&[with(
                "zonk_wait",
                "w",
                "",
                &[("SECONDS", &number)]
            )])])
            .is_ok()
        );
        for (value, kind, id) in [
            (string, Type::String, "t"),
            (truth, Type::Boolean, "b"),
            (pressed, Type::Boolean, "p"),
        ] {
            let inside = with("zonk_wait", "w", "", &[("SECONDS", &value)]);
            assert_eq!(problem(inside), (wrong(Type::Number, kind), id.into()));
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
                Type::String,
                Type::Number,
                "n",
            ),
            (
                with("zonk_if", "i", "", &[("CONDITION", &number)]),
                Type::Boolean,
                Type::Number,
                "n",
            ),
            (
                with("zonk_repeat_until", "u", "", &[("CONDITION", &string)]),
                Type::Boolean,
                Type::String,
                "s",
            ),
            (
                with("zonk_repeat", "r", "", &[("TIMES", &string)]),
                Type::Number,
                Type::String,
                "s",
            ),
            (
                log_of(&with(
                    "zonk_math",
                    "m",
                    r#""OP":"plus""#,
                    &[("A", &number), ("B", &string)],
                )),
                Type::Number,
                Type::String,
                "s",
            ),
            (
                log_of(&with("zonk_not", "x", "", &[("A", &number)])),
                Type::Boolean,
                Type::Number,
                "n",
            ),
            (
                log_of(&compare("equal", &number, &string)),
                Type::Number,
                Type::String,
                "s",
            ),
            (
                log_of(&compare("more", &string, &number)),
                Type::String,
                Type::Number,
                "n",
            ),
            (
                log_of(&with(
                    "zonk_join",
                    "j",
                    "",
                    &[("A", &string), ("B", &number)],
                )),
                Type::String,
                Type::Number,
                "n",
            ),
            (
                log_of(&with(
                    "zonk_boolean_as_string",
                    "w",
                    "",
                    &[("VALUE", &string)],
                )),
                Type::Boolean,
                Type::String,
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
                (BlockError::CannotOrder, "c".into())
            );
        }
        for op in ["equal", "not_equal"] {
            assert!(read(&[when_started(&[log_of(&compare(op, &yes, &yes))])]).is_ok());
        }
        let odd = block("zonk_boolean", "b", r#""BOOL":"maybe""#, "");
        assert_eq!(
            problem(log_of(&odd)).0,
            BlockError::UnknownChoice {
                choice: "maybe".into()
            }
        );
    }

    #[test]
    fn print_and_the_log_take_any_type() {
        for value in [text("s", "hi"), num("n", 1.0), boolean("b", "false")] {
            assert!(read(&[when_started(&[log_of(&value)])]).is_ok());
            let print = with("zonk_print", "p", "", &[("TEXT", &value)]);
            assert!(steps(&[print]).contains(&Does::Print));
        }
    }

    const LISTS: &str = r#"{"id":"nums","name":"scores","type":"ListOfNumber"},
                           {"id":"more","name":"more scores","type":"ListOfNumber"},
                           {"id":"strs","name":"names","type":"ListOfString"},
                           {"id":"bools","name":"flags","type":"ListOfBoolean"}"#;

    fn set_to(id: &str, value: &str) -> String {
        with(
            "variables_set",
            "set",
            &format!(r#""VAR":{{"id":"{id}"}}"#),
            &[("VALUE", value)],
        )
    }

    fn get(id: &str) -> String {
        block(
            "variables_get",
            "get",
            &format!(r#""VAR":{{"id":"{id}"}}"#),
            "",
        )
    }

    fn list_problem(blocks: &[String]) -> (BlockError, Option<String>) {
        let problem = with_variables(LISTS, blocks).unwrap_err();
        (block_error(&problem.error), problem.block)
    }

    #[test]
    fn a_list_variable_starts_empty_and_only_holds_its_own_list_type() {
        let program = with_variables(
            LISTS,
            &[
                set_to("nums", &get("more")),
                set_to("strs", &get("strs")),
                set_to("bools", &get("bools")),
            ],
        )
        .unwrap();
        assert_eq!(
            program.variables,
            [
                Value::starting(Type::List(Item::Number)),
                Value::starting(Type::List(Item::Number)),
                Value::starting(Type::List(Item::String)),
                Value::starting(Type::List(Item::Boolean)),
            ]
        );
        let numbers = Type::List(Item::Number);
        for (value, found) in [
            (get("strs"), Type::List(Item::String)),
            (get("bools"), Type::List(Item::Boolean)),
            (num("n", 1.0), Type::Number),
            (text("t", "hello"), Type::String),
        ] {
            assert_eq!(
                list_problem(&[set_to("nums", &value)]).0,
                wrong(numbers, found)
            );
        }
        // A list is no number, string or boolean either.
        assert_eq!(
            list_problem(&[set_to("n", &get("nums"))]),
            (wrong(Type::Number, numbers), Some("get".into()))
        );
        let wait = with("zonk_wait", "w", "", &[("SECONDS", &get("nums"))]);
        assert_eq!(list_problem(&[wait]).0, wrong(Type::Number, numbers));
        let length = with("zonk_length", "len", "", &[("TEXT", &get("strs"))]);
        assert_eq!(
            list_problem(&[log_of(&length)]).0,
            wrong(Type::String, Type::List(Item::String))
        );
    }

    #[test]
    fn joining_takes_two_lists_of_one_type_and_gives_that_type() {
        let join = |a: &str, b: &str| with("zonk_list_join", "join", "", &[("A", a), ("B", b)]);
        let (numbers, strings) = (Type::List(Item::Number), Type::List(Item::String));
        let both = join(&get("nums"), &get("more"));
        assert!(with_variables(LISTS, &[set_to("nums", &both)]).is_ok());
        assert_eq!(
            list_problem(&[set_to("strs", &both)]),
            (wrong(strings, numbers), Some("join".into()))
        );
        assert_eq!(
            list_problem(&[log_of(&join(&get("nums"), &get("strs")))]).0,
            wrong(numbers, strings)
        );
        assert_eq!(
            list_problem(&[log_of(&join(&get("strs"), &get("bools")))]).0,
            wrong(strings, Type::List(Item::Boolean))
        );
        // No list + item: "add" does that job.
        assert_eq!(
            list_problem(&[log_of(&join(&get("nums"), &num("n", 1.0)))]).0,
            wrong(numbers, Type::Number)
        );
        assert_eq!(
            list_problem(&[log_of(&join(&num("n", 1.0), &get("nums")))]).0,
            BlockError::NotAList {
                found: Type::Number
            }
        );
        let empty = with("zonk_list_join", "join", "", &[("A", &get("nums"))]);
        assert!(with_variables(LISTS, &[log_of(&empty)]).is_err());
    }

    #[test]
    fn remove_and_insert_take_an_item_of_the_list_s_type() {
        let hello = text("wrong", "hello");
        let insert = |list: &str, item: &str, at: &str| {
            changes("zonk_list_insert", list, &[("ITEM", item), ("INDEX", at)])
        };
        let remove = |list: &str, item: &str| changes("zonk_list_remove", list, &[("ITEM", item)]);
        let zero = num("at", 0.0);
        assert!(with_variables(LISTS, &[remove("nums", &num("n", 1.0))]).is_ok());
        assert!(with_variables(LISTS, &[remove("strs", &hello)]).is_ok());
        assert!(with_variables(LISTS, &[insert("strs", &hello, &zero)]).is_ok());
        for block in [remove("nums", &hello), insert("nums", &hello, &zero)] {
            assert_eq!(
                list_problem(&[block]),
                (
                    cant_hold("scores", Item::Number, "\"hello\""),
                    Some("wrong".into())
                )
            );
        }
        assert_eq!(
            list_problem(&[insert("nums", &num("n", 1.0), &text("at", "0"))]),
            (wrong(Type::Number, Type::String), Some("at".into()))
        );
        for block in [
            changes("zonk_list_remove", "nums", &[]),
            changes("zonk_list_insert", "nums", &[("ITEM", &zero)]),
            changes("zonk_list_insert", "nums", &[("INDEX", &zero)]),
        ] {
            assert!(with_variables(LISTS, &[block]).is_err());
        }
    }

    #[test]
    fn position_last_and_random_take_a_list_and_give_a_number_or_an_item() {
        let position = |item: &str, list: &str| {
            with(
                "zonk_list_position",
                "where",
                "",
                &[("ITEM", item), ("LIST", list)],
            )
        };
        let one = |kind: &str, list: &str| with(kind, "one", "", &[("LIST", list)]);
        let hello = text("wrong", "hello");
        assert!(
            with_variables(
                LISTS,
                &[set_to(
                    "nums",
                    &list_block("Number", &[&position(&hello, &get("strs"))])
                )]
            )
            .is_ok()
        );
        assert_eq!(
            list_problem(&[log_of(&position(&hello, &get("nums")))]),
            (
                cant_hold("scores", Item::Number, "\"hello\""),
                Some("wrong".into())
            )
        );
        assert_eq!(
            list_problem(&[log_of(&position(&hello, &list_block("Number", &[])))]).0,
            cant_hold("The list", Item::Number, "\"hello\"")
        );
        for kind in ["zonk_list_last", "zonk_list_random"] {
            for (list, item) in [("nums", "Number"), ("strs", "String"), ("bools", "Boolean")] {
                let holds = list_block(item, &[&one(kind, &get(list))]);
                assert!(with_variables(LISTS, &[log_of(&holds)]).is_ok(), "{kind}");
            }
            let holds = list_block("String", &[&one(kind, &get("nums"))]);
            assert_eq!(
                list_problem(&[log_of(&holds)]).0,
                cant_hold("This", Item::String, "a number")
            );
            assert_eq!(
                list_problem(&[log_of(&one(kind, &num("n", 1.0)))]).0,
                BlockError::NotAList {
                    found: Type::Number
                }
            );
            assert!(with_variables(LISTS, &[log_of(&with(kind, "one", "", &[]))]).is_err());
        }
    }

    #[test]
    fn the_string_blocks_for_lists_take_and_give_the_right_types() {
        let comma = text("by", ",");
        let hello = text("t", "hello");
        let split = with(
            "zonk_split",
            "split",
            "",
            &[("TEXT", &hello), ("BY", &comma)],
        );
        let letters = with("zonk_letters", "letters", "", &[("TEXT", &hello)]);
        let letter = with(
            "zonk_letter",
            "letter",
            "",
            &[("INDEX", &num("n", 0.0)), ("TEXT", &hello)],
        );
        let join = |list: &str, with_it: &str| {
            with(
                "zonk_list_to_string",
                "join",
                "",
                &[("LIST", list), ("WITH", with_it)],
            )
        };
        // Each gives what it says: a list of strings, or a string.
        for block in [&split, &letters] {
            assert!(with_variables(LISTS, &[set_to("strs", block)]).is_ok());
            assert_eq!(
                list_problem(&[set_to("nums", block)]).0,
                wrong(Type::List(Item::Number), Type::List(Item::String))
            );
        }
        for block in [&letter, &join(&get("nums"), &comma)] {
            let holds = list_block("String", &[block]);
            assert!(with_variables(LISTS, &[log_of(&holds)]).is_ok());
        }
        for list in ["nums", "strs", "bools"] {
            assert!(with_variables(LISTS, &[log_of(&join(&get(list), &comma))]).is_ok());
        }
        assert_eq!(
            list_problem(&[log_of(&join(&hello, &comma))]).0,
            BlockError::NotAList {
                found: Type::String
            }
        );
        assert_eq!(
            list_problem(&[log_of(&join(&get("nums"), &num("by", 1.0)))]),
            (wrong(Type::String, Type::Number), Some("by".into()))
        );
        let no_list = with("zonk_list_to_string", "join", "", &[("WITH", &comma)]);
        assert!(with_variables(LISTS, &[log_of(&no_list)]).is_err());
    }

    #[test]
    fn the_number_list_tools_take_only_a_list_of_numbers() {
        let numbers = Type::List(Item::Number);
        for kind in [
            "zonk_list_sum",
            "zonk_list_average",
            "zonk_list_smallest",
            "zonk_list_largest",
        ] {
            let tool = |list: &str| with(kind, "tool", "", &[("LIST", list)]);
            let holds = list_block("Number", &[&tool(&get("nums"))]);
            assert!(with_variables(LISTS, &[log_of(&holds)]).is_ok(), "{kind}");
            assert!(with_variables(LISTS, &[log_of(&tool(&list_block("Number", &[])))]).is_ok());
            for (list, found) in [
                ("strs", Type::List(Item::String)),
                ("bools", Type::List(Item::Boolean)),
            ] {
                assert_eq!(
                    list_problem(&[log_of(&tool(&get(list)))]),
                    (wrong(numbers, found), Some("get".into())),
                    "{kind}"
                );
            }
            assert_eq!(
                list_problem(&[log_of(&tool(&num("n", 1.0)))]).0,
                wrong(numbers, Type::Number)
            );
            assert!(with_variables(LISTS, &[log_of(&with(kind, "tool", "", &[]))]).is_err());
        }
    }

    #[test]
    fn sort_and_reverse_give_the_type_of_their_list() {
        let sort = |list: &str, order: &str| {
            let fields = format!(r#""ORDER":"{order}""#);
            with("zonk_list_sort", "sort", &fields, &[("LIST", list)])
        };
        let reverse = |list: &str| with("zonk_list_reverse", "reverse", "", &[("LIST", list)]);
        for order in ["up", "down"] {
            assert!(with_variables(LISTS, &[set_to("nums", &sort(&get("more"), order))]).is_ok());
            assert!(with_variables(LISTS, &[set_to("strs", &sort(&get("strs"), order))]).is_ok());
        }
        assert_eq!(
            list_problem(&[set_to("strs", &sort(&get("nums"), "up"))]).0,
            wrong(Type::List(Item::String), Type::List(Item::Number))
        );
        assert_eq!(
            list_problem(&[log_of(&sort(&get("bools"), "up"))]),
            (BlockError::CannotSortBooleans, Some("get".into()))
        );
        assert_eq!(
            list_problem(&[log_of(&sort(&get("nums"), "sideways"))]).0,
            BlockError::UnknownChoice {
                choice: "sideways".into()
            }
        );
        for list in ["nums", "strs", "bools"] {
            assert!(with_variables(LISTS, &[set_to(list, &reverse(&get(list)))]).is_ok());
        }
        assert_eq!(
            list_problem(&[set_to("nums", &reverse(&get("bools")))]).0,
            wrong(Type::List(Item::Number), Type::List(Item::Boolean))
        );
        for block in [sort(&num("n", 1.0), "up"), reverse(&num("n", 1.0))] {
            assert_eq!(
                list_problem(&[log_of(&block)]).0,
                BlockError::NotAList {
                    found: Type::Number
                }
            );
        }
    }

    fn list_block(kind: &str, items: &[&str]) -> String {
        let slots: Vec<(String, &str)> = items
            .iter()
            .enumerate()
            .map(|(place, item)| (format!("ITEM{place}"), *item))
            .collect();
        let slots: Vec<(&str, &str)> = slots
            .iter()
            .map(|(name, item)| (name.as_str(), *item))
            .collect();
        with("zonk_list", "list", &format!(r#""TYPE":"{kind}""#), &slots)
    }

    fn changes(kind: &str, list: &str, slots: &[(&str, &str)]) -> String {
        with(kind, "it", &format!(r#""VAR":{{"id":"{list}"}}"#), slots)
    }

    fn cant_hold(list: &str, item: Item, found: &str) -> BlockError {
        BlockError::ListCantHold {
            list: list.into(),
            item,
            found: found.into(),
        }
    }

    #[test]
    fn a_list_only_holds_items_of_its_own_type() {
        let hello = text("wrong", "hello");
        let seven = num("wrong", 7.0);
        let yes = boolean("wrong", "true");
        let as_string = with(
            "zonk_number_as_string",
            "wrong",
            "",
            &[("NUMBER", &num("n", 1.0))],
        );
        let wrong = Some("wrong".to_owned());
        // The list block has no name, so it is "This".
        for (kind, item, inside, found) in [
            ("Number", Item::Number, &hello, "\"hello\""),
            ("Number", Item::Number, &yes, "true"),
            ("String", Item::String, &seven, "7"),
            ("Boolean", Item::Boolean, &seven, "7"),
            ("Number", Item::Number, &as_string, "a string"),
        ] {
            // A wrong item after a right one is found too.
            let ok = num("ok", 1.0);
            let list = if kind == "Number" {
                list_block(kind, &[&ok, inside])
            } else {
                list_block(kind, &[inside])
            };
            assert_eq!(
                list_problem(&[log_of(&list)]),
                (cant_hold("This", item, found), wrong.clone()),
                "{kind} {found}"
            );
        }
        // A block that changes a list names its variable.
        let index = num("i", 0.0);
        for block in [
            changes("zonk_list_add", "nums", &[("ITEM", &hello)]),
            changes(
                "zonk_list_replace",
                "nums",
                &[("INDEX", &index), ("ITEM", &hello)],
            ),
            log_of(&with(
                "zonk_list_contains",
                "has",
                "",
                &[("LIST", &get("nums")), ("ITEM", &hello)],
            )),
        ] {
            assert_eq!(
                list_problem(&[block]),
                (
                    cant_hold("scores", Item::Number, "\"hello\""),
                    wrong.clone()
                )
            );
        }
        let unnamed = list_block("String", &[]);
        let has = with(
            "zonk_list_contains",
            "has",
            "",
            &[("LIST", &unnamed), ("ITEM", &seven)],
        );
        assert_eq!(
            list_problem(&[log_of(&has)]).0,
            cant_hold("The list", Item::String, "7")
        );
        let long = text("wrong", &"x".repeat(30));
        let BlockError::ListCantHold { found, .. } =
            list_problem(&[changes("zonk_list_add", "nums", &[("ITEM", &long)])]).0
        else {
            panic!("a string in a list of numbers is a mistake");
        };
        assert_eq!(found, format!("\"{}…\"", "x".repeat(20)));
    }

    #[test]
    fn what_an_item_block_gives_follows_its_list() {
        let item = |list: &str| {
            with(
                "zonk_list_item",
                "item",
                "",
                &[("INDEX", &num("i", 0.0)), ("LIST", list)],
            )
        };
        let length = |value: &str| log_of(&with("zonk_length", "len", "", &[("TEXT", value)]));
        assert!(with_variables(LISTS, &[length(&item(&get("strs")))]).is_ok());
        assert_eq!(
            list_problem(&[length(&item(&get("nums")))]).0,
            wrong(Type::String, Type::Number)
        );
        assert_eq!(
            list_problem(&[length(&item(&get("bools")))]).0,
            wrong(Type::String, Type::Boolean)
        );
        let program = with_variables(
            LISTS,
            &[
                log_of(&item(&get("nums"))),
                log_of(&item(&list_block("Number", &[]))),
            ],
        )
        .unwrap();
        let named: Vec<&Does> = program
            .steps
            .iter()
            .map(|step| &step.does)
            .filter(|does| matches!(does, Does::ItemOf(_)))
            .collect();
        assert_eq!(
            named,
            [
                &Does::ItemOf(Named::Variable(0)),
                &Does::ItemOf(Named::Nothing)
            ]
        );
    }

    #[test]
    fn a_list_s_spaces_need_a_list_and_its_blocks_a_list_variable() {
        let seven = num("wrong", 7.0);
        for kind in ["zonk_list_length", "zonk_list_is_empty"] {
            let block = with(kind, "it", "", &[("LIST", &seven)]);
            assert_eq!(
                list_problem(&[log_of(&block)]),
                (
                    BlockError::NotAList {
                        found: Type::Number
                    },
                    Some("wrong".into())
                )
            );
        }
        let item = with(
            "zonk_list_item",
            "it",
            "",
            &[("INDEX", &num("i", 0.0)), ("LIST", &text("wrong", "abc"))],
        );
        assert_eq!(
            list_problem(&[log_of(&item)]).0,
            BlockError::NotAList {
                found: Type::String
            }
        );
        let has = with(
            "zonk_list_contains",
            "it",
            "",
            &[("LIST", &seven), ("ITEM", &seven)],
        );
        assert_eq!(
            list_problem(&[log_of(&has)]).0,
            BlockError::NotAList {
                found: Type::Number
            }
        );
        let index = num("i", 0.0);
        for block in [
            changes("zonk_list_add", "n", &[("ITEM", &seven)]),
            changes(
                "zonk_list_replace",
                "n",
                &[("INDEX", &index), ("ITEM", &seven)],
            ),
            changes("zonk_list_delete", "n", &[("INDEX", &index)]),
            changes("zonk_list_clear", "n", &[]),
        ] {
            assert_eq!(
                list_problem(&[block]),
                (
                    BlockError::NotAListVariable {
                        variable: "n".into(),
                        kind: Type::Number
                    },
                    Some("it".into())
                )
            );
        }
        // A position is a number.
        let delete = changes(
            "zonk_list_delete",
            "nums",
            &[("INDEX", &text("wrong", "first"))],
        );
        assert_eq!(list_problem(&[delete]).0, wrong(Type::Number, Type::String));
    }

    #[test]
    fn a_list_block_needs_every_item_filled_in_and_a_type_it_knows() {
        let gap = with(
            "zonk_list",
            "list",
            r#""TYPE":"Number""#,
            &[("ITEM0", &num("a", 1.0)), ("ITEM2", &num("c", 3.0))],
        );
        assert_eq!(
            list_problem(&[log_of(&gap)]),
            (BlockError::EmptySlot, Some("list".into()))
        );
        for odd in ["Colour", "ListOfNumber", "number"] {
            assert_eq!(
                list_problem(&[log_of(&list_block(odd, &[]))]),
                (
                    BlockError::UnknownChoice { choice: odd.into() },
                    Some("list".into())
                )
            );
        }
        let untyped = block("zonk_list", "list", "", "");
        assert!(with_variables(LISTS, &[log_of(&untyped)]).is_err());
        let program = with_variables(
            LISTS,
            &[log_of(&list_block(
                "String",
                &[&text("a", "R"), &text("b", "G")],
            ))],
        )
        .unwrap();
        let made = Does::MakeList {
            item: Item::String,
            count: 2,
        };
        assert!(program.steps.iter().any(|step| step.does == made));
    }

    fn numbers_from(from: &str, to: &str, by: Option<&str>) -> String {
        let mut slots = vec![("FROM", from), ("TO", to)];
        slots.extend(by.map(|by| ("BY", by)));
        with("zonk_numbers", "count", "", &slots)
    }

    #[test]
    fn numbers_from_gives_a_list_of_numbers_with_or_without_a_step() {
        let (zero, ten, two) = (num("a", 0.0), num("b", 10.0), num("c", 2.0));
        let does = |block: &str| {
            let program = with_variables(LISTS, &[set_to("nums", block)]).unwrap();
            let steps = program.steps.into_iter().map(|step| step.does);
            steps
                .filter(|does| matches!(does, Does::Numbers { .. }))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            does(&numbers_from(&zero, &ten, None)),
            [Does::Numbers { by: false }]
        );
        assert_eq!(
            does(&numbers_from(&zero, &ten, Some(&two))),
            [Does::Numbers { by: true }]
        );
        assert_eq!(
            list_problem(&[set_to("strs", &numbers_from(&zero, &ten, None))]).0,
            wrong(Type::List(Item::String), Type::List(Item::Number))
        );
        for (from, to, by) in [
            (&text("t", "a"), &ten, None),
            (&zero, &text("t", "z"), None),
            (&zero, &ten, Some(&text("t", "b"))),
        ] {
            assert_eq!(
                list_problem(&[log_of(&numbers_from(from, to, by.map(String::as_str)))]).0,
                wrong(Type::Number, Type::String)
            );
        }
        let no_end = with("zonk_numbers", "count", "", &[("FROM", &zero)]);
        assert_eq!(list_problem(&[log_of(&no_end)]).0, BlockError::EmptySlot);
    }

    #[test]
    fn a_step_typed_in_that_is_0_or_points_the_wrong_way_is_found_before_running() {
        let typed = |from: f64, to: f64, by: f64| {
            numbers_from(&num("a", from), &num("b", to), Some(&num("c", by)))
        };
        let wrong_way = |from: &str, to: &str, by: &str| BlockError::CountWrongWay {
            from: from.into(),
            to: to.into(),
            by: by.into(),
        };
        assert_eq!(
            list_problem(&[log_of(&typed(0.0, 10.0, -1.0))]),
            (wrong_way("0", "10", "-1"), Some("count".into()))
        );
        assert_eq!(
            list_problem(&[log_of(&typed(10.0, 0.0, 2.5))]).0,
            wrong_way("10", "0", "2.5")
        );
        assert_eq!(
            list_problem(&[log_of(&typed(0.0, 10.0, 0.0))]),
            (BlockError::CountByZero, Some("count".into()))
        );
        for (from, to, by) in [
            (0.0, 10.0, 2.0),
            (10.0, 0.0, -2.0),
            (5.0, 5.0, -1.0),
            (5.0, 5.0, 1.0),
        ] {
            assert!(with_variables(LISTS, &[log_of(&typed(from, to, by))]).is_ok());
        }
        // A number that comes from another block is only known while running.
        let n = get("n");
        let zero = num("z", 0.0);
        assert!(
            with_variables(
                LISTS,
                &[log_of(&numbers_from(
                    &n,
                    &num("b", 10.0),
                    Some(&num("c", -1.0))
                ))]
            )
            .is_ok()
        );
        assert!(
            with_variables(
                LISTS,
                &[log_of(&numbers_from(
                    &num("a", 0.0),
                    &num("b", 10.0),
                    Some(&n)
                ))]
            )
            .is_ok()
        );
        // A step of 0 that is typed in is wrong wherever it counts from.
        assert_eq!(
            list_problem(&[log_of(&numbers_from(&n, &n, Some(&zero)))]).0,
            BlockError::CountByZero
        );
    }

    /// The variable block in a "for" loop's first space.
    fn loop_variable(variable: &str) -> String {
        let fields = format!(r#""VAR":{{"id":"{variable}"}}"#);
        block("variables_get", "loop-variable", &fields, "")
    }

    fn for_in(variable: &str, list: &str) -> String {
        let inside = with("zonk_log", "in", "", &[("TEXT", &num("x", 1.0))]);
        with(
            "zonk_for",
            "for",
            "",
            &[
                ("VAR", &loop_variable(variable)),
                ("LIST", list),
                ("DO", &inside),
            ],
        )
    }

    fn does(blocks: &[String]) -> Vec<Does> {
        let program = with_variables(LISTS, blocks).unwrap();
        program.steps.into_iter().map(|step| step.does).collect()
    }

    #[test]
    fn a_for_sets_its_variable_then_goes_back_for_the_next_item() {
        let steps = does(&[for_in("n", &get("nums"))]);
        assert_eq!(
            steps,
            [
                Does::Variable(1),
                Does::ForList,
                Does::ForNext {
                    variable: 0,
                    end: 6
                },
                give(1.0),
                Does::Log,
                Does::NextPass(2),
                Does::End,
            ]
        );
    }

    #[test]
    fn a_for_counts_numbers_from_one_at_a_time() {
        let count = numbers_from(&num("a", 0.0), &num("b", 5000.0), Some(&num("c", 2.0)));
        let steps = does(&[for_in("n", &count)]);
        assert_eq!(
            steps[..4],
            [
                give(0.0),
                give(5000.0),
                give(2.0),
                Does::ForCount { by: true }
            ]
        );
        assert!(
            !steps
                .iter()
                .any(|does| matches!(does, Does::Numbers { .. } | Does::ForList))
        );
        let plain = numbers_from(&num("a", 0.0), &num("b", 19.0), None);
        assert!(does(&[for_in("n", &plain)]).contains(&Does::ForCount { by: false }));
        // Anywhere else, the same block makes a list.
        let kept = does(&[set_to("nums", &plain), for_in("n", &get("nums"))]);
        assert!(kept.contains(&Does::Numbers { by: false }) && kept.contains(&Does::ForList));
        // Its mistakes are found in a loop too, on the numbers block.
        let wrong_way = numbers_from(&num("a", 0.0), &num("b", 10.0), Some(&num("c", -1.0)));
        let (error, at) = list_problem(&[for_in("n", &wrong_way)]);
        assert!(
            matches!(error, BlockError::CountWrongWay { .. }),
            "{error:?}"
        );
        assert_eq!(at.as_deref(), Some("count"));
        let no_end = with("zonk_numbers", "count", "", &[("FROM", &num("a", 0.0))]);
        assert_eq!(
            list_problem(&[for_in("n", &no_end)]),
            (BlockError::EmptySlot, Some("count".into()))
        );
    }

    #[test]
    fn a_for_s_variable_must_have_the_type_of_the_items() {
        let variables = format!(
            r#"{LISTS},{{"id":"word","name":"word","type":"String"}},
               {{"id":"flag","name":"flag","type":"Boolean"}}"#
        );
        let read = |variable: &str, list: &str| {
            with_variables(&variables, &[for_in(variable, list)])
                .map(|_| ())
                .map_err(|problem| (block_error(&problem.error), problem.block))
        };
        for (variable, list) in [("n", "nums"), ("word", "strs"), ("flag", "bools")] {
            assert_eq!(read(variable, &get(list)), Ok(()));
        }
        let wrong = |variable: &str, kind, item| {
            let error = BlockError::ForWrongVariable {
                variable: variable.into(),
                kind,
                item,
            };
            Err((error, Some("for".to_owned())))
        };
        assert_eq!(
            read("n", &get("strs")),
            wrong("n", Type::Number, Item::String)
        );
        assert_eq!(
            read("word", &get("nums")),
            wrong("word", Type::String, Item::Number)
        );
        assert_eq!(
            read("flag", &get("strs")),
            wrong("flag", Type::Boolean, Item::String)
        );
        // A list variable can't be the loop's variable: a list holds no lists.
        assert_eq!(
            read("nums", &get("more")),
            wrong("scores", Type::List(Item::Number), Item::Number)
        );
        let count = numbers_from(&num("a", 0.0), &num("b", 3.0), None);
        assert_eq!(
            read("word", &count),
            wrong("word", Type::String, Item::Number)
        );
    }

    #[test]
    fn a_for_needs_a_list_to_go_through() {
        assert_eq!(
            list_problem(&[for_in("n", &text("wrong", "abc"))]),
            (
                BlockError::NotAList {
                    found: Type::String
                },
                Some("wrong".into())
            )
        );
        let n = loop_variable("n");
        let no_list = with("zonk_for", "for", "", &[("VAR", &n)]);
        assert_eq!(
            list_problem(&[no_list]),
            (BlockError::ForNeedsList, Some("for".into()))
        );
        // With nothing inside, it still goes through the list.
        let hollow = [("VAR", n.as_str()), ("LIST", &get("nums"))];
        let hollow = with("zonk_for", "for", "", &hollow);
        assert!(does(&[hollow]).contains(&Does::NextPass(2)));
    }

    #[test]
    fn a_for_needs_a_variable_block_in_its_first_space() {
        let needs = (BlockError::ForNeedsVariable, Some("for".to_owned()));
        // As it comes out of the drawer, with both spaces empty.
        assert_eq!(list_problem(&[with("zonk_for", "for", "", &[])]), needs);
        let no_variable = with("zonk_for", "for", "", &[("LIST", &get("nums"))]);
        assert_eq!(list_problem(&[no_variable]), needs);
        // Only a variable's block names a variable: a number can't be set to each item.
        let number = [("VAR", num("one", 1.0)), ("LIST", get("nums"))];
        let number = number
            .each_ref()
            .map(|(slot, inside)| (*slot, inside.as_str()));
        assert_eq!(list_problem(&[with("zonk_for", "for", "", &number)]), needs);
        // A variable named on the block itself, with no block for it, names nothing.
        let fields = r#""VAR":{"id":"n"}"#;
        let on_the_block = with("zonk_for", "for", fields, &[("LIST", &get("nums"))]);
        assert_eq!(list_problem(&[on_the_block]), needs);
    }

    #[test]
    fn stop_this_loop_leaves_a_for_and_forgets_its_place() {
        let stop = block("zonk_stop", "stop", r#""WHAT":"loop""#, "");
        let looped = with(
            "zonk_for",
            "for",
            "",
            &[
                ("VAR", &loop_variable("n")),
                ("LIST", &get("nums")),
                ("DO", &stop),
            ],
        );
        let steps = does(&[looped]);
        assert!(
            steps.contains(&Does::LeaveLoop {
                to: 5,
                repeat: true
            }),
            "{steps:?}"
        );
    }

    #[test]
    fn a_list_cant_change_by_an_amount_or_be_switched_on() {
        let change = with(
            "math_change",
            "change",
            r#""VAR":{"id":"nums"}"#,
            &[("DELTA", &num("n", 1.0))],
        );
        assert_eq!(
            list_problem(&[change]).0,
            BlockError::ChangeNotNumber {
                variable: "scores".into(),
                kind: Type::List(Item::Number),
            }
        );
        let switch = with("zonk_switch", "sw", "", &[("VALUE", &get("nums"))]);
        assert_eq!(
            list_problem(&[switch]),
            (BlockError::SwitchOnList, Some("get".into()))
        );
    }

    #[test]
    fn lists_can_be_equal_but_not_in_order() {
        for op in ["less", "less_or_equal", "more_or_equal", "more"] {
            let compared = compare(op, &get("nums"), &get("more"));
            assert_eq!(
                list_problem(&[log_of(&compared)]),
                (BlockError::CannotOrderLists, Some("c".into()))
            );
        }
        for op in ["equal", "not_equal"] {
            let compared = compare(op, &get("nums"), &get("more"));
            assert!(with_variables(LISTS, &[log_of(&compared)]).is_ok());
            let mixed = compare(op, &get("nums"), &get("strs"));
            assert_eq!(
                list_problem(&[log_of(&mixed)]).0,
                wrong(Type::List(Item::Number), Type::List(Item::String))
            );
        }
    }

    #[test]
    fn print_and_the_log_take_a_list() {
        let print = with("zonk_print", "p", "", &[("TEXT", &get("nums"))]);
        let program = with_variables(LISTS, &[print, log_of(&get("strs"))]).unwrap();
        let does: Vec<&Does> = program.steps.iter().map(|step| &step.does).collect();
        assert!(does.contains(&&Does::Print) && does.contains(&&Does::Log));
    }

    #[test]
    fn a_function_takes_a_list_and_gives_one_back() {
        let functions = r#""zonk_functions":[{"id":"f","name":"copy","inputs":[
            {"id":"in","name":"from","type":"ListOfNumber"}],"gives":"ListOfNumber"}],"#;
        let read = |argument: &str, answer: &str, into: &str| {
            let call = with(
                "zonk_call_value",
                "call",
                r#""FUNCTION":"f""#,
                &[("IN_in", argument)],
            );
            let define = with_next(
                &block("zonk_function", "def", r#""FUNCTION":"f""#, ""),
                &[with("zonk_return_value", "ret", "", &[("VALUE", answer)])],
            );
            let stacks = [when_started(&[set_to(into, &call)]), define];
            let text = project(&stacks).replacen(
                '{',
                &format!(r#"{{{functions}"variables":[{LISTS}],"#),
                1,
            );
            Program::read(&text, &catalog()).map_err(|problem| block_error(&problem.error))
        };
        let input = block("zonk_input", "input", r#""INPUT":"in""#, "");
        let numbers = Type::List(Item::Number);
        let strings = Type::List(Item::String);
        assert!(read(&get("more"), &input, "nums").is_ok());
        assert_eq!(
            read(&get("strs"), &input, "nums"),
            Err(wrong(numbers, strings))
        );
        assert_eq!(
            read(&get("more"), &get("strs"), "nums"),
            Err(wrong(numbers, strings))
        );
        assert_eq!(
            read(&get("more"), &input, "strs"),
            Err(wrong(strings, numbers))
        );
        assert_eq!(
            read(&num("n", 1.0), &input, "nums"),
            Err(wrong(numbers, Type::Number))
        );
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
        assert_eq!(
            block_error(&problem.error),
            wrong(Type::String, Type::Number)
        );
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
            (block_error(&problem.error), problem.block),
            (wrong(Type::Number, Type::Boolean), Some("get".into()))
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
            block_error(&problem.error),
            BlockError::ChangeNotNumber {
                variable: "greeting".into(),
                kind: Type::String
            }
        );
        let both = format!(r#"{variables},{{"id":"b","name":"done","type":"Boolean"}}"#);
        let problem = with_variables(&both, &[change("b")]).unwrap_err();
        assert!(matches!(
            block_error(&problem.error),
            BlockError::ChangeNotNumber {
                kind: Type::Boolean,
                ..
            }
        ));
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
