//! Short ways to write projects in tests.

use std::{collections::BTreeMap, time::Duration};

use zonk_errors::ZonkError;

use crate::{
    compile::{Action, Catalog, ModuleBlock},
    program::{DeviceId, Program},
    run::{Next, Run},
    world::{Act, Devices, Reading, Report},
};

/// One saved block, from the insides of its `fields` and `inputs`.
pub fn block(kind: &str, id: &str, fields: &str, inputs: &str) -> String {
    format!(r#"{{"type":"{kind}","id":"{id}","fields":{{{fields}}},"inputs":{{{inputs}}}}}"#)
}

/// A slot holding a number.
pub fn number(slot: &str, number: f64) -> String {
    format!(
        r#""{slot}":{{"shadow":{{"type":"zonk_number","id":"n","fields":{{"NUM":{number}}}}}}}"#
    )
}

/// A block with others below it.
pub fn with_next(top: &str, below: &[String]) -> String {
    match below.split_first() {
        Some((next, rest)) => {
            let open = top.strip_suffix('}').unwrap();
            format!(r#"{open},"next":{{"block":{}}}}}"#, with_next(next, rest))
        }
        None => top.to_owned(),
    }
}

/// A saved project with these stacks.
pub fn project(stacks: &[String]) -> String {
    format!(r#"{{"blocks":{{"blocks":[{}]}}}}"#, stacks.join(","))
}

/// The first three modules, a light sensor in the analog sockets, a temperature and humidity
/// sensor, a screen on I2C and a servo.
pub fn catalog() -> Catalog {
    let blocks = [
        (
            "led_button",
            "LED button",
            "light",
            "set_light",
            Action::Set,
        ),
        (
            "led_button",
            "LED button",
            "light",
            "flash_morse",
            Action::FlashMorse,
        ),
        (
            "led_button",
            "LED button",
            "button",
            "is_pressed",
            Action::IsOn,
        ),
        (
            "led_button",
            "LED button",
            "button",
            "when_pressed",
            Action::TurnedOn,
        ),
        ("buzzer", "buzzer", "sound", "play_note", Action::PlayNote),
        ("buzzer", "buzzer", "sound", "start", Action::StartTone),
        ("buzzer", "buzzer", "sound", "stop", Action::StopTone),
        ("buzzer", "buzzer", "sound", "play_tune", Action::PlayTune),
        ("buzzer", "buzzer", "sound", "play_morse", Action::PlayMorse),
        (
            "ranger",
            "distance sensor",
            "echo",
            "distance",
            Action::Distance,
        ),
        (
            "ranger",
            "distance sensor",
            "echo",
            "when_closer",
            Action::CloserThan,
        ),
    ];
    blocks
        .into_iter()
        .map(|(module, name, signal, id, action)| {
            let block = ModuleBlock {
                module: module.into(),
                name: name.into(),
                signal: signal.into(),
                action,
                sockets: ["D5", "D16", "D18", "D22"].map(String::from).to_vec(),
            };
            (format!("mod:{module}:{id}"), block)
        })
        .chain(
            [("level", Action::Level), ("when_level", Action::Passes)].map(|(id, action)| {
                let block = ModuleBlock {
                    module: "light".into(),
                    name: "light sensor".into(),
                    signal: "light".into(),
                    action,
                    sockets: ["A0", "A2"].map(String::from).to_vec(),
                };
                (format!("mod:light:{id}"), block)
            }),
        )
        .chain(
            [
                ("temperature", Action::Temperature),
                ("humidity", Action::Humidity),
            ]
            .map(|(id, action)| {
                let block = ModuleBlock {
                    module: "air".into(),
                    name: "temperature and humidity sensor".into(),
                    signal: "air".into(),
                    action,
                    sockets: ["D5", "D16"].map(String::from).to_vec(),
                };
                (format!("mod:air:{id}"), block)
            }),
        )
        .chain(
            [
                ("show", Action::Show),
                ("clear", Action::ClearScreen),
                ("color", Action::ScreenColor),
            ]
            .map(|(id, action)| {
                let block = ModuleBlock {
                    module: "screen".into(),
                    name: "screen".into(),
                    signal: "text".into(),
                    action,
                    sockets: vec!["I2C".into()],
                };
                (format!("mod:screen:{id}"), block)
            }),
        )
        .chain(
            [("turn", Action::TurnServo), ("angle", Action::ServoAngle)].map(|(id, action)| {
                let block = ModuleBlock {
                    module: "servo".into(),
                    name: "servo".into(),
                    signal: "arm".into(),
                    action,
                    sockets: vec!["PWM".into()],
                };
                (format!("mod:servo:{id}"), block)
            }),
        )
        .collect()
}

/// Any number slot filled with another block.
pub fn slot(name: &str, inside: &str) -> String {
    format!(r#""{name}":{{"block":{inside}}}"#)
}

/// Pretend devices that remember what they were told, and when.
#[derive(Default)]
pub struct Pretend {
    pub sockets: Vec<String>,
    pub now: Duration,
    /// Such as `500 D5 440`: at 500 ms, the buzzer on D5 got a 440 Hz tone.
    pub told: Vec<String>,
    pub readings: BTreeMap<String, Result<Reading, ZonkError>>,
    pub broken: bool,
}

impl Pretend {
    fn socket(&self, device: DeviceId) -> &str {
        &self.sockets[device]
    }
}

impl Devices for Pretend {
    fn act(&mut self, device: DeviceId, act: Act) -> Result<(), ZonkError> {
        let socket = self.socket(device).to_owned();
        if self.broken {
            let detail = "broken".into();
            return Err(ZonkError::PinFailed { socket, detail });
        }
        let what = match act {
            Act::Light(true) => "on".into(),
            Act::Light(false) => "off".into(),
            Act::Tone(hz) => format!("{hz:.0}"),
            Act::Silence => "quiet".into(),
            Act::Show { line, text } => format!("line {line} {text}"),
            Act::ScreenColor(red, green, blue) => format!("color {red} {green} {blue}"),
            Act::ClearScreen => "clear".into(),
            Act::Angle(degrees) => format!("{degrees:.1} degrees"),
            Act::Relax => "relaxed".into(),
        };
        self.told
            .push(format!("{} {socket} {what}", self.now.as_millis()));
        Ok(())
    }

    fn read(&mut self, device: DeviceId) -> Result<Reading, ZonkError> {
        let reading = self.readings.get(self.socket(device)).cloned();
        reading.unwrap_or(Ok(Reading::NotReady))
    }

    fn is_sensor(&self, device: DeviceId) -> bool {
        self.readings.contains_key(self.socket(device))
    }

    fn all_safe(&mut self) -> Result<(), ZonkError> {
        self.told.push(format!("{} all safe", self.now.as_millis()));
        Ok(())
    }
}

/// A running project with pretend devices and a pretend clock.
pub struct Bench {
    pub run: Run,
    pub devices: Pretend,
    /// What was reported, such as `500 Wrote("hi")`.
    pub reports: Vec<(u128, Report)>,
    pub turns: u32,
    next: Duration,
}

impl Bench {
    pub fn new(stacks: &[String]) -> Self {
        Self::from_text(&project(stacks))
    }

    pub fn from_text(text: &str) -> Self {
        Self::from_program(Program::read(text, &catalog()).unwrap())
    }

    pub fn from_program(program: Program) -> Self {
        let sockets = program.devices.iter().map(|device| device.socket.clone());
        Self {
            devices: Pretend {
                sockets: sockets.collect(),
                ..Pretend::default()
            },
            run: Run::new(program, 1),
            reports: Vec::new(),
            turns: 0,
            next: Duration::ZERO,
        }
    }

    /// Runs up to and including this time.
    pub fn until(&mut self, millis: u64) -> Next {
        let end = Duration::from_millis(millis);
        let mut last = Next::At(self.next);
        while self.next <= end {
            self.devices.now = self.next;
            self.turns += 1;
            last = self.run.advance(self.next, &mut self.devices);
            let at = self.next.as_millis();
            self.reports
                .extend(self.run.reports().into_iter().map(|report| (at, report)));
            match last {
                Next::At(next) => {
                    assert!(next > self.next, "stuck at {at} ms");
                    self.next = next;
                }
                Next::Paused | Next::Asking | Next::KeepingOn | Next::Finished => return last,
            }
        }
        last
    }

    /// Types an answer in the console at this time, as a page does.
    pub fn answer_at(&mut self, millis: u64, text: &str) {
        self.run.answer(text);
        self.reports.extend(
            self.run
                .reports()
                .into_iter()
                .map(|report| (u128::from(millis), report)),
        );
        self.wake_at(millis);
    }

    /// Presses Stop.
    pub fn stop(&mut self) {
        self.run.stop(&mut self.devices).unwrap();
    }

    /// Presses Step at this time, even if nothing is due then.
    pub fn step_at(&mut self, millis: u64) {
        self.run.step();
        self.wake_at(millis);
    }

    /// Runs it again at this time, even if nothing is due then, as the runner does when a page
    /// asks it for something.
    pub fn wake_at(&mut self, millis: u64) {
        self.next = self.next.min(Duration::from_millis(millis));
    }

    pub fn set(&mut self, socket: &str, reading: Result<Reading, ZonkError>) {
        self.devices.readings.insert(socket.into(), reading);
    }

    /// What "print" printed.
    pub fn printed(&self) -> Vec<&str> {
        let reports = self.reports.iter();
        reports
            .filter_map(|(_, report)| match report {
                Report::Printed(line) => Some(line.as_str()),
                _ => None,
            })
            .collect()
    }

    /// What the console shows: what "print" and "ask" printed, and the answers typed.
    pub fn console(&self) -> Vec<&str> {
        let reports = self.reports.iter();
        reports
            .filter_map(|(_, report)| match report {
                Report::Printed(line) | Report::Answered(line) => Some(line.as_str()),
                _ => None,
            })
            .collect()
    }

    /// What "log" wrote.
    pub fn lines(&self) -> Vec<&str> {
        let reports = self.reports.iter();
        reports
            .filter_map(|(_, report)| match report {
                Report::Wrote(line) => Some(line.as_str()),
                _ => None,
            })
            .collect()
    }

    /// The problems, as the block and the error's name for the log.
    pub fn problems(&self) -> Vec<String> {
        let reports = self.reports.iter();
        reports
            .filter_map(|(at, report)| match report {
                Report::Problem(problem) => {
                    let error = problem.error.to_string();
                    let name = error.split(' ').next().unwrap_or_default().to_owned();
                    let block = problem.block.clone().unwrap_or_default();
                    Some(format!("{at} {block} {name}"))
                }
                _ => None,
            })
            .collect()
    }
}
