//! Turns a project's blocks into steps, and finds mistakes before anything runs.

use std::collections::BTreeMap;

use zonk_errors::ZonkError;

use crate::{
    music::{note_hz, read_morse, read_tune},
    program::{
        Comparison, Device, DeviceId, Does, Event, Math, Problem, Program, Script, Step, Stop, Unit,
    },
    project::{Block, Field, Project, with_room},
    value::Value,
};

const FURTHEST_CM: f64 = 350.0;
const MOST_SCRIPTS: usize = 200;
/// As long as a line in the log. Comparing much longer text would hold up other scripts.
const LONGEST_TEXT: usize = 200;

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
}

/// The module blocks that are available, by block type.
pub type Catalog = BTreeMap<String, ModuleBlock>;

impl Program {
    /// Reads a saved project and gets it ready to run.
    pub fn read(text: &str, catalog: &Catalog) -> Result<Self, Problem> {
        let project = Project::read(text)?;
        with_room(|| Compiler::new(&project, catalog).compile())?
    }
}

type Outcome<T = ()> = Result<T, Problem>;

struct Compiler<'a> {
    project: &'a Project,
    catalog: &'a Catalog,
    program: Program,
    variables: BTreeMap<String, usize>,
    messages: BTreeMap<String, usize>,
    tunes: BTreeMap<String, usize>,
    /// The module on each socket: its ID and name.
    sockets: BTreeMap<String, (String, String)>,
}

impl<'a> Compiler<'a> {
    fn new(project: &'a Project, catalog: &'a Catalog) -> Self {
        Self {
            project,
            catalog,
            program: Program::default(),
            variables: BTreeMap::new(),
            messages: BTreeMap::new(),
            tunes: BTreeMap::new(),
            sockets: BTreeMap::new(),
        }
    }

    fn compile(mut self) -> Outcome<Program> {
        for &top in &self.project.tops {
            let block = self.block(top)?;
            let Some(event) = self.event(block)? else {
                continue;
            };
            let first_step = self.here();
            self.stack(block.next)?;
            self.step(block, Does::End);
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
        self.program.variables = self.variables.len();
        Ok(self.program)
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
        match block.kind.as_str() {
            "zonk_wait" => self.with_value(block, "SECONDS", Does::Wait),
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
                self.value(block, "TIMES")?;
                let start = self.step(block, Does::Repeat(0));
                let body = self.here();
                self.inside(block, "DO")?;
                self.step(block, Does::RepeatAgain(body));
                self.fix(start, Does::Repeat(self.here()));
                Ok(())
            }
            "zonk_repeat_until" => {
                let look = self.here();
                self.condition(block)?;
                self.step(block, Does::Not);
                let check = self.step(block, Does::JumpIfFalse(0));
                self.inside(block, "DO")?;
                self.step(block, Does::NextPass(look));
                self.fix(check, Does::JumpIfFalse(self.here()));
                Ok(())
            }
            "zonk_forever" => {
                let body = self.here();
                self.inside(block, "DO")?;
                self.step(block, Does::NextPass(body));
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
                let variable = self.variable(block)?;
                self.with_value(block, "VALUE", Does::SetVariable(variable))
            }
            "math_change" => {
                let variable = self.variable(block)?;
                self.with_value(block, "DELTA", Does::ChangeVariable(variable))
            }
            "zonk_log" => self.with_value(block, "TEXT", Does::Log),
            "zonk_reset_timer" => {
                self.step(block, Does::ResetTimer);
                Ok(())
            }
            "zonk_set_tempo" => self.with_value(block, "TEMPO", Does::SetTempo),
            "zonk_set_morse_dot" => self.with_value(block, "SECONDS", Does::SetMorseDot),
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
                return self.with_value(block, "SECONDS", Does::PlayNote(device, hz));
            }
            Action::StartTone => return self.with_value(block, "HZ", Does::StartTone(device)),
            Action::StopTone => Does::StopTone(device),
            Action::PlayTune => Does::PlayTune(device, self.tune(block)?),
            Action::IsOn | Action::TurnedOn | Action::Distance | Action::CloserThan => {
                return Err(unknown_block(block));
            }
        };
        self.step(block, does);
        Ok(())
    }

    /// Adds the steps that leave the value of a block in a slot.
    fn expression(&mut self, block: &'a Block) -> Outcome {
        let does = match block.kind.as_str() {
            "zonk_number" => Does::Give(Value::number(number_field(block, "NUM")?)),
            "zonk_text" => Does::Give(Value::Text(
                choice(block, "TEXT")?.chars().take(LONGEST_TEXT).collect(),
            )),
            "variables_get" => Does::Variable(self.variable(block)?),
            "zonk_timer" => Does::Timer,
            "zonk_math" => {
                let math = match choice(block, "OP")? {
                    "plus" => Math::Plus,
                    "minus" => Math::Minus,
                    "times" => Math::Times,
                    "divide" => Math::Divide,
                    other => return Err(unknown_choice(block, other)),
                };
                return self.with_two(block, ["A", "B"], Does::Math(math));
            }
            "zonk_remainder" => {
                return self.with_two(block, ["A", "B"], Does::Math(Math::Remainder));
            }
            "zonk_random" => {
                return self.with_two(block, ["FROM", "TO"], Does::Math(Math::Random));
            }
            "zonk_round" => return self.with_value(block, "NUMBER", Does::Round),
            "zonk_compare" => {
                let comparison = match choice(block, "OP")? {
                    "less" => Comparison::Less,
                    "equal" => Comparison::Equal,
                    "more" => Comparison::More,
                    other => return Err(unknown_choice(block, other)),
                };
                return self.with_two(block, ["A", "B"], Does::Compare(comparison));
            }
            "zonk_and" | "zonk_or" => {
                self.truth(block, "A")?;
                self.truth(block, "B")?;
                if block.kind == "zonk_and" {
                    Does::And
                } else {
                    Does::Or
                }
            }
            "zonk_not" => {
                self.truth(block, "A")?;
                Does::Not
            }
            kind => match self.catalog.get(kind).map(|found| (found, found.action)) {
                Some((found, Action::IsOn)) => Does::IsOn(self.device(block, found)?),
                Some((found, Action::Distance)) => {
                    Does::Distance(self.device(block, found)?, unit(block)?)
                }
                _ => return Err(unknown_block(block)),
            },
        };
        self.step(block, does);
        Ok(())
    }

    fn with_two(&mut self, block: &'a Block, slots: [&str; 2], does: Does) -> Outcome {
        for slot in slots {
            self.value(block, slot)?;
        }
        self.step(block, does);
        Ok(())
    }

    fn with_value(&mut self, block: &'a Block, slot: &str, does: Does) -> Outcome {
        self.value(block, slot)?;
        self.step(block, does);
        Ok(())
    }

    /// A slot that must be filled.
    fn value(&mut self, block: &'a Block, slot: &str) -> Outcome {
        let inside = block
            .inputs
            .get(slot)
            .ok_or_else(|| at(block, ZonkError::EmptySlot))?;
        self.expression(self.block(*inside)?)
    }

    /// A slot for something true or false. Empty counts as false, as in Scratch.
    fn truth(&mut self, block: &'a Block, slot: &str) -> Outcome {
        if block.inputs.contains_key(slot) {
            self.value(block, slot)
        } else {
            self.step(block, Does::Give(Value::Truth(false)));
            Ok(())
        }
    }

    fn condition(&mut self, block: &'a Block) -> Outcome {
        self.truth(block, "CONDITION")
    }

    fn inside(&mut self, block: &Block, slot: &str) -> Outcome {
        self.stack(block.inputs.get(slot).copied())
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

    fn variable(&mut self, block: &Block) -> Outcome<usize> {
        Ok(number_of(&mut self.variables, named(block, "VAR")?))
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
        });
        place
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{block, catalog, number, project, with_next};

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
        let no = Does::Give(Value::Truth(false));
        let body = format!(r#""DO":{{"block":{}}}"#, log("l"));
        let both = format!(r#"{body},"ELSE":{{"block":{}}}"#, log("m"));
        assert_eq!(
            steps(&[block("zonk_forever", "f", "", &body)]),
            [give(1.0), Does::Log, Does::NextPass(0), Does::End]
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
        assert_eq!(
            steps(&[block("zonk_repeat_until", "u", "", &body)]),
            [
                no.clone(),
                Does::Not,
                Does::JumpIfFalse(6),
                give(1.0),
                Does::Log,
                Does::NextPass(0),
                Does::End
            ]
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
        assert_eq!(program.variables, 2);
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
        let cut = Value::Text("é".repeat(LONGEST_TEXT));
        assert_eq!(
            steps(&[block("zonk_log", "l", "", &inputs)])[0],
            Does::Give(cut)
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
