//! Short ways to write projects in tests, and a bench that runs them on pretend devices with a
//! pretend clock. Built for tests, and for other crates' tests and this crate's own `tests/` with
//! the `test-fixtures` feature.

use std::{collections::BTreeMap, time::Duration};

use zonk_board::{HardwareError, Rgb};
use zonk_errors::ZonkError;

pub use crate::fixtures::{block, number, project, slot, when_started, when_started_as, with_next};
use crate::{
    BlockError,
    catalog::{
        Action, Catalog, ChangedBy, Compare, Field, Give, ModuleBlock, NotYet, Places, Remembered,
        Span, Watch, When,
    },
    program::{DeviceId, Program},
    run::{Next, Run},
    value::Type,
    world::{Act, Devices, Reading, Report},
};

/// The block error inside a [`ZonkError`]. Fails the test if it is another kind of error.
#[expect(clippy::panic, reason = "a test that gets another kind of error fails")]
pub fn block_error(error: &ZonkError) -> BlockError {
    error
        .downcast_ref::<BlockError>()
        .cloned()
        .unwrap_or_else(|| panic!("not a block error: {error}"))
}

/// Whether a button is pressed, as its driver gives it.
pub const IS_ON: Give = Give {
    field: 0,
    gives: Type::Boolean,
    changed_by: None,
    places: Places::Exact,
};
/// A distance, in the block's unit, to a tenth.
pub const DISTANCE: Give = Give {
    field: 0,
    gives: Type::Number,
    changed_by: Some(ChangedBy::Unit),
    places: Places::Tenths,
};
/// A level, to a whole number.
pub const LEVEL: Give = Give {
    field: 0,
    gives: Type::Number,
    changed_by: None,
    places: Places::Whole,
};
/// A temperature, the first of two readings, in the block's scale, to a tenth.
pub const TEMPERATURE: Give = Give {
    field: 0,
    gives: Type::Number,
    changed_by: Some(ChangedBy::Scale),
    places: Places::Tenths,
};
/// A humidity, the second of two readings, to a whole number.
pub const HUMIDITY: Give = Give {
    field: 1,
    gives: Type::Number,
    changed_by: None,
    places: Places::Whole,
};
/// What a button reads: whether it is pressed.
pub const BUTTON_READS: &[Field] = &[Field {
    name: "on",
    kind: Type::Boolean,
    shown: &[],
    range: None,
}];
/// What a distance sensor reads: centimeters, from 0 to 350.
pub const RANGER_READS: &[Field] = &[Field {
    name: "centimeters",
    kind: Type::Number,
    shown: &[],
    range: Some(Span {
        least: 0,
        most: 350,
        rearm: 2,
    }),
}];
/// What a light sensor reads: a level from 0 to 100.
pub const LEVEL_READS: &[Field] = &[Field {
    name: "level",
    kind: Type::Number,
    shown: &[],
    range: Some(Span {
        least: 0,
        most: 100,
        rearm: 2,
    }),
}];
/// What a temperature and humidity sensor reads: degrees Celsius from -40 to 80, then a humidity
/// from 0 to 100.
pub const AIR_READS: &[Field] = &[
    Field {
        name: "celsius",
        kind: Type::Number,
        shown: &[],
        range: Some(Span {
            least: -40,
            most: 80,
            rearm: 1,
        }),
    },
    Field {
        name: "humidity",
        kind: Type::Number,
        shown: &[],
        range: Some(Span {
            least: 0,
            most: 100,
            rearm: 2,
        }),
    },
];

/// When a button is pressed.
pub const PRESSED: When = When {
    field: 0,
    watch: Watch::TurnsTrue,
};
/// When something comes closer than the block's limit, in the block's unit.
pub const CLOSER: When = When {
    field: 0,
    watch: Watch::Passes {
        compare: Some(Compare::Below),
        changed_by: Some(ChangedBy::Unit),
        start: 20,
    },
};
/// When a level goes above or below the block's limit, as the block chooses.
pub const LEVEL_PASSES: When = When {
    field: 0,
    watch: Watch::Passes {
        compare: None,
        changed_by: None,
        start: 50,
    },
};
/// When the second of two readings, a humidity, goes above the block's limit. No built-in driver
/// has a block like it.
pub const HUMID: When = When {
    field: 1,
    watch: Watch::Passes {
        compare: Some(Compare::Above),
        changed_by: None,
        start: 60,
    },
};
/// When a temperature goes above the block's limit, in the block's scale.
pub const WARMER: When = When {
    field: 0,
    watch: Watch::Passes {
        compare: Some(Compare::Above),
        changed_by: Some(ChangedBy::Scale),
        start: 25,
    },
};

/// The angle a servo's "turn" block last sent it.
pub const ANGLE: Remembered = Remembered {
    sent_by: "turn",
    gives: Type::Number,
    not_yet: NotYet {
        code: "servo_angle_unknown",
        says: "I don't know which way the servo points yet. Turn it to an angle first, then ask.",
    },
};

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
            Action::Give(IS_ON),
        ),
        (
            "led_button",
            "LED button",
            "button",
            "when_pressed",
            Action::When(PRESSED),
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
            Action::Give(DISTANCE),
        ),
        (
            "ranger",
            "distance sensor",
            "echo",
            "when_closer",
            Action::When(CLOSER),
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
                readings: match signal {
                    "button" => BUTTON_READS,
                    "echo" => RANGER_READS,
                    _ => &[],
                },
                sockets: ["D5", "D16", "D18", "D22"].map(String::from).to_vec(),
            };
            (format!("mod:{module}:{id}"), block)
        })
        .chain(
            [
                ("level", Action::Give(LEVEL)),
                ("when_level", Action::When(LEVEL_PASSES)),
            ]
            .map(|(id, action)| {
                let block = ModuleBlock {
                    module: "light".into(),
                    name: "light sensor".into(),
                    signal: "light".into(),
                    action,
                    readings: LEVEL_READS,
                    sockets: ["A0", "A2"].map(String::from).to_vec(),
                };
                (format!("mod:light:{id}"), block)
            }),
        )
        .chain(
            [
                ("temperature", Action::Give(TEMPERATURE)),
                ("humidity", Action::Give(HUMIDITY)),
                ("when_humid", Action::When(HUMID)),
                ("when_warmer", Action::When(WARMER)),
            ]
            .map(|(id, action)| {
                let block = ModuleBlock {
                    module: "air".into(),
                    name: "temperature and humidity sensor".into(),
                    signal: "air".into(),
                    action,
                    readings: AIR_READS,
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
                    readings: &[],
                    sockets: vec!["I2C".into()],
                };
                (format!("mod:screen:{id}"), block)
            }),
        )
        .chain(
            [
                ("turn", Action::TurnServo),
                ("angle", Action::Remembered(ANGLE)),
            ]
            .map(|(id, action)| {
                let block = ModuleBlock {
                    module: "servo".into(),
                    name: "servo".into(),
                    signal: "arm".into(),
                    action,
                    readings: &[],
                    sockets: vec!["PWM".into()],
                };
                (format!("mod:servo:{id}"), block)
            }),
        )
        .chain(
            [
                ("set_led", Action::SetLed),
                ("set_all", Action::SetAllLeds),
                ("off", Action::LedsOff),
            ]
            .map(|(id, action)| {
                let block = ModuleBlock {
                    module: "ring".into(),
                    name: "LED ring".into(),
                    signal: "lights".into(),
                    action,
                    readings: &[],
                    sockets: vec!["PWM".into()],
                };
                (format!("mod:ring:{id}"), block)
            }),
        )
        .collect()
}

/// A color as its three numbers.
fn rgb(Rgb { red, green, blue }: Rgb) -> String {
    format!("{red} {green} {blue}")
}

/// Pretend devices that remember what they were told, and when.
#[derive(Default)]
pub struct Pretend {
    /// Each device's socket, in the program's order.
    pub sockets: Vec<String>,
    /// The pretend clock.
    pub now: Duration,
    /// Such as `500 D5 440`: at 500 ms, the buzzer on D5 got a 440 Hz tone.
    pub told: Vec<String>,
    /// What the sensor in each socket reads. A socket that isn't here has no sensor.
    pub readings: BTreeMap<String, Result<Reading, ZonkError>>,
    /// Every device fails when it is told to do something.
    pub broken: bool,
}

impl Pretend {
    #[expect(
        clippy::indexing_slicing,
        reason = "every device a program has is in the list"
    )]
    fn socket(&self, device: DeviceId) -> &str {
        &self.sockets[device.index()]
    }
}

impl Devices for Pretend {
    fn act(&mut self, device: DeviceId, act: Act) -> Result<(), ZonkError> {
        let socket = self.socket(device).to_owned();
        if self.broken {
            let detail = "broken".into();
            return Err(HardwareError::PinFailed { socket, detail }.into());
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
            Act::Led { led, color } => format!("led {led} {}", rgb(color)),
            Act::AllLeds(color) => format!("all {}", rgb(color)),
            Act::LedsOff => "ring off".into(),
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
    /// The project running.
    pub run: Run,
    /// What it runs on.
    pub devices: Pretend,
    /// What was reported, such as `500 Wrote("hi")`.
    pub reports: Vec<(u128, Report)>,
    /// How many times the run was given a turn.
    pub turns: u32,
    next: Duration,
}

impl Bench {
    /// A project made of these stacks, read with [`catalog`].
    pub fn new(stacks: &[String]) -> Self {
        Self::from_text(&project(stacks))
    }

    /// A project saved as this text, read with [`catalog`]. Fails the test if it can't be read.
    #[expect(
        clippy::unwrap_used,
        reason = "a test whose project can't be read fails"
    )]
    pub fn from_text(text: &str) -> Self {
        Self::from_program(Program::read(text, &catalog()).unwrap())
    }

    /// A project read already, on pretend devices in its sockets.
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

    /// Presses Stop. Fails the test if the devices can't be made safe.
    #[expect(
        clippy::unwrap_used,
        reason = "a test whose devices fail to stop fails"
    )]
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

    /// Makes the sensor in `socket` read this from now on.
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
