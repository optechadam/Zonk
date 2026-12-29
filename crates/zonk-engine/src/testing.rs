//! Short ways to write projects in tests, and a bench that runs them on pretend devices with a
//! pretend clock. Built for tests, and for other crates' tests and this crate's own `tests/` with
//! the `test-fixtures` feature.

use std::{borrow::Cow::Borrowed, collections::BTreeMap, time::Duration};

use zonk_board::{HIGHEST_HZ, HardwareError, LOWEST_HZ, MOST_DEGREES};
use zonk_errors::ZonkError;

pub use crate::fixtures::{block, number, project, slot, when_started, when_started_as, with_next};
use crate::{
    BlockError,
    catalog::{
        Catalog, Change, Choice, Command, Compare, Do, Field, ForATime, Give, Input, InputKind,
        ModuleBlock, Morse, Param, Past, Pattern, Places, Range, Remembered, Slot, Span, Tune,
        Undo, Unit, Units, Watch, When,
    },
    program::{DeviceId, Program},
    run::{Next, Run},
    value::{Type, Value},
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
    places: Places::Exact,
};
/// A distance, in the block's unit, to a tenth.
pub const DISTANCE: Give = Give {
    field: 0,
    gives: Type::Number,
    places: Places::Tenths,
};
/// A level, to a whole number.
pub const LEVEL: Give = Give {
    field: 0,
    gives: Type::Number,
    places: Places::Whole,
};
/// A temperature, the first of two readings, in the block's scale, to a tenth.
pub const TEMPERATURE: Give = Give {
    field: 0,
    gives: Type::Number,
    places: Places::Tenths,
};
/// A humidity, the second of two readings, to a whole number.
pub const HUMIDITY: Give = Give {
    field: 1,
    gives: Type::Number,
    places: Places::Whole,
};
/// The unit slot of the distance blocks: centimeters, which the sensor reads, or inches.
pub const UNIT: Slot = Slot::Units(Units {
    name: Borrowed("unit"),
    field: Borrowed("UNIT"),
    units: Borrowed(&[
        Unit {
            id: Borrowed("cm"),
            shown: Borrowed("cm"),
            change: None,
        },
        Unit {
            id: Borrowed("in"),
            shown: Borrowed("inches"),
            change: Some(Change {
                times: 1.0,
                over: 2.54,
                plus: 0.0,
            }),
        },
    ]),
});
/// The scale slot of the temperature blocks: degrees Celsius, which the sensor reads, or
/// Fahrenheit.
pub const SCALE: Slot = Slot::Units(Units {
    name: Borrowed("scale"),
    field: Borrowed("SCALE"),
    units: Borrowed(&[
        Unit {
            id: Borrowed("C"),
            shown: Borrowed("°C"),
            change: None,
        },
        Unit {
            id: Borrowed("F"),
            shown: Borrowed("°F"),
            change: Some(Change {
                times: 1.8,
                over: 1.0,
                plus: 32.0,
            }),
        },
    ]),
});
/// What a button reads: whether it is pressed.
pub const BUTTON_READS: &[Field] = &[Field {
    name: Borrowed("on"),
    kind: Type::Boolean,
    shown: Borrowed(&[]),
    range: None,
}];
/// What a distance sensor reads: centimeters, from 0 to 350.
pub const RANGER_READS: &[Field] = &[Field {
    name: Borrowed("centimeters"),
    kind: Type::Number,
    shown: Borrowed(&[]),
    range: Some(Span {
        least: 0,
        most: 350,
        rearm: 2,
    }),
}];
/// What a light sensor reads: a level from 0 to 100.
pub const LEVEL_READS: &[Field] = &[Field {
    name: Borrowed("level"),
    kind: Type::Number,
    shown: Borrowed(&[]),
    range: Some(Span {
        least: 0,
        most: 100,
        rearm: 2,
    }),
}];
/// What a temperature and humidity sensor reads: degrees Celsius from 0 to 50, then a humidity
/// from 0 to 100.
pub const AIR_READS: &[Field] = &[
    Field {
        name: Borrowed("celsius"),
        kind: Type::Number,
        shown: Borrowed(&[]),
        range: Some(Span {
            least: 0,
            most: 50,
            rearm: 1,
        }),
    },
    Field {
        name: Borrowed("humidity"),
        kind: Type::Number,
        shown: Borrowed(&[]),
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
        start: 20,
    },
};
/// When a level goes above or below the block's limit, as the block chooses.
pub const LEVEL_PASSES: When = When {
    field: 0,
    watch: Watch::Passes {
        compare: None,
        start: 50,
    },
};
/// When the second of two readings, a humidity, goes above the block's limit. No built-in driver
/// has a block like it.
pub const HUMID: When = When {
    field: 1,
    watch: Watch::Passes {
        compare: Some(Compare::Above),
        start: 60,
    },
};
/// When a temperature goes above the block's limit, in the block's scale. No built-in driver has
/// a block like it.
pub const WARMER: When = When {
    field: 0,
    watch: Watch::Passes {
        compare: Some(Compare::Above),
        start: 25,
    },
};

/// The angle a servo's "turn" block last sent it.
pub const ANGLE: Remembered = Remembered {
    sent_by: Borrowed("turn"),
    gives: Type::Number,
    places: Places::Tenths,
    not_yet: Borrowed(
        "I don't know which way the servo points yet. Turn it to an angle first, then ask.",
    ),
};

/// A light's commands: on or off, and off undoes it.
pub const LIGHT_COMMANDS: &[Command] = &[Command {
    name: Borrowed("set"),
    takes: Borrowed(&[Param {
        kind: Type::Boolean,
        range: None,
        places: Places::Exact,
    }]),
    undo: Some(Undo {
        command: Borrowed("set"),
        values: Borrowed(&[Value::Boolean(false)]),
    }),
}];
/// Undoes a buzzer.
const QUIET: Option<Undo> = Some(Undo {
    command: Borrowed("quiet"),
    values: Borrowed(&[]),
});
/// A buzzer's commands: a tone from 20 to 5,000 hertz, or quiet.
pub const TONE_COMMANDS: &[Command] = &[
    Command {
        name: Borrowed("tone"),
        takes: Borrowed(&[Param {
            kind: Type::Number,
            range: Some(Range {
                least: LOWEST_HZ,
                most: HIGHEST_HZ,
                past: Past::Quietly,
            }),
            places: Places::Exact,
        }]),
        undo: QUIET,
    },
    Command {
        name: Borrowed("quiet"),
        takes: Borrowed(&[]),
        undo: QUIET,
    },
];
/// One part of a color, a whole number from 0 to 255.
const COLOR_PART: Param = Param {
    kind: Type::Number,
    range: Some(Range {
        least: 0.0,
        most: 255.0,
        past: Past::Quietly,
    }),
    places: Places::Whole,
};
/// Undoes a screen.
const CLEAR: Option<Undo> = Some(Undo {
    command: Borrowed("clear"),
    values: Borrowed(&[]),
});
/// A screen's commands: show text on a line, set the backlight's color, or clear it.
pub const SCREEN_COMMANDS: &[Command] = &[
    Command {
        name: Borrowed("show"),
        takes: Borrowed(&[
            Param {
                kind: Type::Number,
                range: None,
                places: Places::Exact,
            },
            Param {
                kind: Type::String,
                range: None,
                places: Places::Exact,
            },
        ]),
        undo: CLEAR,
    },
    Command {
        name: Borrowed("color"),
        takes: Borrowed(&[COLOR_PART, COLOR_PART, COLOR_PART]),
        undo: CLEAR,
    },
    Command {
        name: Borrowed("clear"),
        takes: Borrowed(&[]),
        undo: CLEAR,
    },
];
/// Undoes a servo.
const RELAX: Option<Undo> = Some(Undo {
    command: Borrowed("relax"),
    values: Borrowed(&[]),
});
/// A servo's commands: turn from 0 to 180 degrees, saying so past an end, or go limp.
pub const SERVO_COMMANDS: &[Command] = &[
    Command {
        name: Borrowed("turn"),
        takes: Borrowed(&[Param {
            kind: Type::Number,
            range: Some(Range {
                least: 0.0,
                most: MOST_DEGREES,
                past: Past::Says(Borrowed(zonk_errors::words::SERVO_PAST_END)),
            }),
            places: Places::Exact,
        }]),
        undo: RELAX,
    },
    Command {
        name: Borrowed("relax"),
        takes: Borrowed(&[]),
        undo: RELAX,
    },
];
/// Undoes a strip.
const LEDS_OFF: Option<Undo> = Some(Undo {
    command: Borrowed("off"),
    values: Borrowed(&[]),
});
/// A strip's commands: set one LED, as the blocks numbered it, or all of them, to a color, or
/// turn them all off.
pub const RING_COMMANDS: &[Command] = &[
    Command {
        name: Borrowed("set_led"),
        takes: Borrowed(&[
            Param {
                kind: Type::Number,
                range: None,
                places: Places::Exact,
            },
            COLOR_PART,
            COLOR_PART,
            COLOR_PART,
        ]),
        undo: LEDS_OFF,
    },
    Command {
        name: Borrowed("set_all"),
        takes: Borrowed(&[COLOR_PART, COLOR_PART, COLOR_PART]),
        undo: LEDS_OFF,
    },
    Command {
        name: Borrowed("off"),
        takes: Borrowed(&[]),
        undo: LEDS_OFF,
    },
    // No built-in driver has it, so it shows that any driver can declare its own inputs.
    Command {
        name: Borrowed("spin"),
        takes: Borrowed(&[
            Param {
                kind: Type::Number,
                range: Some(Range {
                    least: 0.0,
                    most: 10.0,
                    past: Past::Quietly,
                }),
                places: Places::Whole,
            },
            Param {
                kind: Type::Boolean,
                range: None,
                places: Places::Exact,
            },
        ]),
        undo: LEDS_OFF,
    },
];

/// A number input, as a driver declares one.
const fn number_input(name: &'static str, field: &'static str, start: f64) -> Slot {
    Slot::Input(Input {
        name: Borrowed(name),
        field: Borrowed(field),
        kind: InputKind::Number { start },
    })
}

/// On or off, as the light's driver declares it.
pub const ON_OFF: Slot = Slot::Input(Input {
    name: Borrowed("on_off"),
    field: Borrowed("STATE"),
    kind: InputKind::Choice(Borrowed(&[
        Choice {
            shown: Borrowed("on"),
            id: Borrowed("on"),
            value: Value::Boolean(true),
        },
        Choice {
            shown: Borrowed("off"),
            id: Borrowed("off"),
            value: Value::Boolean(false),
        },
    ])),
});
/// The screen's line, as its driver declares it.
pub const LINE: Slot = Slot::Input(Input {
    name: Borrowed("line"),
    field: Borrowed("LINE"),
    kind: InputKind::Choice(Borrowed(&[
        Choice {
            shown: Borrowed("1"),
            id: Borrowed("1"),
            value: Value::Number(1.0),
        },
        Choice {
            shown: Borrowed("2"),
            id: Borrowed("2"),
            value: Value::Number(2.0),
        },
    ])),
});
/// The screen's text, as its driver declares it.
pub const TEXT: Slot = Slot::Input(Input {
    name: Borrowed("text"),
    field: Borrowed("TEXT"),
    kind: InputKind::Text {
        start: Borrowed("hello"),
    },
});
/// The buzzer's pitch, as its driver declares it.
pub const HZ: Slot = number_input("hz", "HZ", 440.0);
/// The servo's angle, as its driver declares it.
pub const DEGREES: Slot = number_input("degrees", "DEGREES", 90.0);
/// Which LED of a ring, as its driver declares it.
pub const LED: Slot = number_input("led", "LED", 0.0);
/// How much red, as the screen's and ring's drivers declare it.
pub const RED: Slot = number_input("red", "RED", 0.0);
/// How much green, as the screen's and ring's drivers declare it.
pub const GREEN: Slot = number_input("green", "GREEN", 128.0);
/// How much blue, as the screen's and ring's drivers declare it.
pub const BLUE: Slot = number_input("blue", "BLUE", 255.0);

/// How many times the ring spins, an input no built-in driver has.
const TURNS: Slot = number_input("turns", "TURNS", 3.0);
/// Which way the ring spins, a list no built-in driver has.
const WAY: Slot = Slot::Input(Input {
    name: Borrowed("way"),
    field: Borrowed("WAY"),
    kind: InputKind::Choice(Borrowed(&[
        Choice {
            shown: Borrowed("clockwise"),
            id: Borrowed("clockwise"),
            value: Value::Boolean(true),
        },
        Choice {
            shown: Borrowed("back"),
            id: Borrowed("back"),
            value: Value::Boolean(false),
        },
    ])),
});

/// The blocks of one part of a module.
struct Part {
    module: &'static str,
    name: &'static str,
    signal: &'static str,
    sockets: &'static [&'static str],
    readings: &'static [Field],
    commands: &'static [Command],
    blocks: &'static [(&'static str, Pattern, &'static [Slot])],
}

const DIGITAL: &[&str] = &["D5", "D16", "D18", "D22"];

/// The blocks of [`catalog`] that no module that comes with Zonk has, which show that the engine
/// can run any block a driver declares. Every other block is a copy of a real one, and a test in
/// `zonk-modules` checks that it still declares what the real one does.
pub const ONLY_IN_TESTS: &[&str] = &[
    "mod:led_strip:spin",
    "mod:temp_humidity:when_humid",
    "mod:temp_humidity:when_warmer",
];

/// The first three modules, a light sensor in the analog sockets, a temperature and humidity
/// sensor, a screen on I2C, a servo and a ring of LEDs, each with the module ID and block IDs of
/// the real one. Its blocks are copies of the real ones, but for [`ONLY_IN_TESTS`].
pub fn catalog() -> Catalog {
    const PARTS: &[Part] = &[
        Part {
            module: "led_button",
            name: "LED button",
            signal: "light",
            sockets: DIGITAL,
            readings: BUTTON_READS,
            commands: LIGHT_COMMANDS,
            blocks: &[
                (
                    "set_light",
                    Pattern::Do(Do {
                        command: Borrowed("set"),
                    }),
                    &[Slot::Socket, ON_OFF],
                ),
                (
                    "flash_morse",
                    Pattern::Morse(Morse {
                        command: Borrowed("set"),
                        values: Borrowed(&[Value::Boolean(true)]),
                    }),
                    &[Slot::Code, Slot::Socket],
                ),
            ],
        },
        Part {
            module: "led_button",
            name: "LED button",
            signal: "button",
            sockets: DIGITAL,
            readings: BUTTON_READS,
            commands: &[],
            blocks: &[
                ("is_pressed", Pattern::Give(IS_ON), &[Slot::Socket]),
                ("when_pressed", Pattern::When(PRESSED), &[Slot::Socket]),
            ],
        },
        Part {
            module: "buzzer",
            name: "buzzer",
            signal: "sound",
            sockets: DIGITAL,
            readings: &[],
            commands: TONE_COMMANDS,
            blocks: &[
                (
                    "play_note",
                    Pattern::ForATime(ForATime {
                        command: Borrowed("tone"),
                    }),
                    &[Slot::Note, Slot::Seconds, Slot::Socket],
                ),
                (
                    "start_tone",
                    Pattern::Do(Do {
                        command: Borrowed("tone"),
                    }),
                    &[Slot::Socket, HZ],
                ),
                (
                    "stop",
                    Pattern::Do(Do {
                        command: Borrowed("quiet"),
                    }),
                    &[Slot::Socket],
                ),
                (
                    "play_tune",
                    Pattern::Tune(Tune {
                        command: Borrowed("tone"),
                    }),
                    &[Slot::Tune, Slot::Socket],
                ),
                (
                    "play_morse",
                    Pattern::Morse(Morse {
                        command: Borrowed("tone"),
                        values: Borrowed(&[Value::Number(600.0)]),
                    }),
                    &[Slot::Code, Slot::Socket],
                ),
            ],
        },
        Part {
            module: "distance",
            name: "distance sensor",
            signal: "echo",
            sockets: DIGITAL,
            readings: RANGER_READS,
            commands: &[],
            blocks: &[
                ("distance", Pattern::Give(DISTANCE), &[Slot::Socket, UNIT]),
                (
                    "when_closer",
                    Pattern::When(CLOSER),
                    &[Slot::Socket, Slot::Limit, UNIT],
                ),
            ],
        },
        Part {
            module: "light_sensor",
            name: "light sensor",
            signal: "light",
            sockets: &["A0", "A2"],
            readings: LEVEL_READS,
            commands: &[],
            blocks: &[
                ("level", Pattern::Give(LEVEL), &[Slot::Socket]),
                (
                    "when_level",
                    Pattern::When(LEVEL_PASSES),
                    &[Slot::Socket, Slot::Compare, Slot::Limit],
                ),
            ],
        },
        Part {
            module: "temp_humidity",
            name: "temperature and humidity sensor",
            signal: "air",
            sockets: &["D5", "D16"],
            readings: AIR_READS,
            commands: &[],
            blocks: &[
                (
                    "temperature",
                    Pattern::Give(TEMPERATURE),
                    &[Slot::Socket, SCALE],
                ),
                ("humidity", Pattern::Give(HUMIDITY), &[Slot::Socket]),
                (
                    "when_humid",
                    Pattern::When(HUMID),
                    &[Slot::Socket, Slot::Limit],
                ),
                (
                    "when_warmer",
                    Pattern::When(WARMER),
                    &[Slot::Socket, Slot::Limit, SCALE],
                ),
            ],
        },
        Part {
            module: "lcd_rgb",
            name: "screen",
            signal: "text",
            sockets: &["I2C"],
            readings: &[],
            commands: SCREEN_COMMANDS,
            blocks: &[
                (
                    "show",
                    Pattern::Do(Do {
                        command: Borrowed("show"),
                    }),
                    &[Slot::Socket, LINE, TEXT],
                ),
                (
                    "clear",
                    Pattern::Do(Do {
                        command: Borrowed("clear"),
                    }),
                    &[Slot::Socket],
                ),
                (
                    "color",
                    Pattern::Do(Do {
                        command: Borrowed("color"),
                    }),
                    &[Slot::Socket, RED, GREEN, BLUE],
                ),
            ],
        },
        Part {
            module: "servo",
            name: "servo",
            signal: "arm",
            sockets: &["PWM"],
            readings: &[],
            commands: SERVO_COMMANDS,
            blocks: &[
                (
                    "turn",
                    Pattern::Do(Do {
                        command: Borrowed("turn"),
                    }),
                    &[Slot::Socket, DEGREES],
                ),
                ("angle", Pattern::Remembered(ANGLE), &[Slot::Socket]),
            ],
        },
        Part {
            module: "led_strip",
            name: "LED ring",
            signal: "lights",
            sockets: &["PWM"],
            readings: &[],
            commands: RING_COMMANDS,
            blocks: &[
                (
                    "set_led",
                    Pattern::Do(Do {
                        command: Borrowed("set_led"),
                    }),
                    &[Slot::Socket, LED, RED, GREEN, BLUE],
                ),
                (
                    "set_all",
                    Pattern::Do(Do {
                        command: Borrowed("set_all"),
                    }),
                    &[Slot::Socket, RED, GREEN, BLUE],
                ),
                (
                    "off",
                    Pattern::Do(Do {
                        command: Borrowed("off"),
                    }),
                    &[Slot::Socket],
                ),
                (
                    "spin",
                    Pattern::Do(Do {
                        command: Borrowed("spin"),
                    }),
                    &[Slot::Socket, TURNS, WAY],
                ),
            ],
        },
    ];
    PARTS
        .iter()
        .flat_map(|part| {
            part.blocks.iter().map(move |(id, action, slots)| {
                let block = ModuleBlock {
                    module: part.module.into(),
                    name: part.name.into(),
                    signal: part.signal.into(),
                    pattern: action.clone(),
                    readings: Borrowed(part.readings),
                    commands: Borrowed(part.commands),
                    slots: Borrowed(slots),
                    sockets: part.sockets.iter().map(|&socket| socket.into()).collect(),
                };
                (format!("mod:{}:{id}", part.module), block)
            })
        })
        .collect()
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
        let what = match (&*act.command, act.values.as_slice()) {
            ("set", [Value::Boolean(true)]) => "on".into(),
            ("set", [Value::Boolean(false)]) => "off".into(),
            ("tone", [Value::Number(hz)]) => format!("{hz:.0}"),
            ("quiet", []) => "quiet".into(),
            ("show", [line, text]) => format!("line {line} {text}"),
            ("color", [red, green, blue]) => format!("color {red} {green} {blue}"),
            ("clear", []) => "clear".into(),
            ("turn", [Value::Number(degrees)]) => format!("{degrees:.1} degrees"),
            ("relax", []) => "relaxed".into(),
            ("dim", [Value::Number(percent)]) => format!("{percent} percent"),
            ("set_led", [led, red, green, blue]) => format!("led {led} {red} {green} {blue}"),
            ("set_all", [red, green, blue]) => format!("all {red} {green} {blue}"),
            ("off", []) => "ring off".into(),
            (command, values) => format!("{command} {values:?}"),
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
