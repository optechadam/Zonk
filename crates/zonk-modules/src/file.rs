//! Reads and checks module files.

use std::collections::BTreeMap;

use serde::Deserialize;
use zonk_board::{Pull, Sockets, Wire};
use zonk_engine::{Action, Catalog, Drawer, ModuleBlock, Slot};
use zonk_errors::ZonkError;

const BUILT_IN: [(&str, &str); 17] = [
    (
        "led_button.toml",
        include_str!("../../../modules/led_button.toml"),
    ),
    ("buzzer.toml", include_str!("../../../modules/buzzer.toml")),
    (
        "distance.toml",
        include_str!("../../../modules/distance.toml"),
    ),
    ("led.toml", include_str!("../../../modules/led.toml")),
    (
        "touch_sensor.toml",
        include_str!("../../../modules/touch_sensor.toml"),
    ),
    (
        "motion_sensor.toml",
        include_str!("../../../modules/motion_sensor.toml"),
    ),
    ("relay.toml", include_str!("../../../modules/relay.toml")),
    ("servo.toml", include_str!("../../../modules/servo.toml")),
    (
        "light_sensor.toml",
        include_str!("../../../modules/light_sensor.toml"),
    ),
    (
        "moisture_sensor.toml",
        include_str!("../../../modules/moisture_sensor.toml"),
    ),
    (
        "sound_sensor.toml",
        include_str!("../../../modules/sound_sensor.toml"),
    ),
    ("knob.toml", include_str!("../../../modules/knob.toml")),
    (
        "temp_humidity.toml",
        include_str!("../../../modules/temp_humidity.toml"),
    ),
    ("lcd.toml", include_str!("../../../modules/lcd.toml")),
    (
        "lcd_rgb.toml",
        include_str!("../../../modules/lcd_rgb.toml"),
    ),
    (
        "digital_reader.toml",
        include_str!("../../../modules/digital_reader.toml"),
    ),
    (
        "analog_reader.toml",
        include_str!("../../../modules/analog_reader.toml"),
    ),
];
const SCHEMA: u32 = 1;
/// The parts Zonk has an icon for, in `brand/icons/parts/`. A module names one with `icon =`, so a
/// new part can look like the one it is most like without a new program.
pub const PART_ICONS: [&str; 17] = [
    "button",
    "led",
    "buzzer",
    "distance",
    "knob",
    "light",
    "moisture",
    "motion",
    "sound",
    "touch",
    "temperature",
    "relay",
    "servo",
    "lcd",
    "color_lcd",
    "digital",
    "analog",
];
/// What every socket on the board supplies.
const BOARD_VOLTAGE: &str = "3.3V";

/// The modules that can be used.
#[derive(Debug, Clone, Default)]
pub struct Modules {
    /// The ones that were read, in order.
    pub modules: Vec<Module>,
    /// A `BadModule` for each file that was skipped.
    pub problems: Vec<ZonkError>,
}

/// One thing to plug in.
#[derive(Debug, Clone, PartialEq)]
pub struct Module {
    /// The ID used in saved projects. Never changes.
    pub id: String,
    /// The name people see.
    pub name: String,
    /// The kind of socket it plugs into.
    pub sockets: SocketKind,
    /// The socket its blocks start with: the board's first socket of its kind, so every new
    /// block of a kind starts on the same one.
    pub default_socket: String,
    /// Whether someone has tried it on a real board.
    pub tested: bool,
    /// One of [`PART_ICONS`], shown at the start of its blocks. Without one, each block shows
    /// its drawer's icon.
    pub icon: Option<String>,
    /// Its parts.
    pub signals: BTreeMap<String, Signal>,
    /// Its blocks.
    pub blocks: Vec<BlockText>,
}

/// What kind of part it is, and how it is wired.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    /// On or off, such as a light.
    Output(Wire),
    /// Reads on or off, such as a button.
    Input {
        /// The wire it uses.
        wire: Wire,
        /// What it reads when nothing drives it.
        pull: Pull,
        /// Whether low means on.
        invert: bool,
    },
    /// A buzzer.
    Tone(Wire),
    /// An ultrasonic distance sensor.
    PulseEcho(Wire),
    /// A level from 0 to 100, in an analog socket.
    Analog(Wire),
    /// A DHT11 temperature and humidity sensor, which sends its readings as pulses on one wire.
    Climate(Wire),
    /// A screen that shows lines of text, on the I2C bus.
    TextScreen {
        /// Whether its light can change color.
        backlight: bool,
    },
    /// A servo, which turns to an angle when given a steady pulse.
    Servo(Wire),
}

/// How a block looks in the editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockText {
    /// The block's type in saved projects, such as `mod:buzzer:stop`.
    pub kind: String,
    /// The drawer it is in.
    pub drawer: Drawer,
    /// Its words and slots, in order.
    pub parts: Vec<Part>,
    /// The part it uses.
    pub signal: String,
    /// What it does with that part.
    pub action: Action,
}

/// A piece of a module block's words: words to show, or a slot such as `{socket}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    /// Words, as they are written.
    Words(String),
    /// A slot.
    Slot(Slot),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModuleFile {
    schema: u32,
    id: String,
    name: String,
    sockets: SocketKind,
    #[serde(default)]
    icon: Option<String>,
    works_at: Vec<String>,
    #[serde(default)]
    tested: bool,
    signals: BTreeMap<String, SignalFile>,
    blocks: Vec<BlockFile>,
}

/// The kind of socket a module plugs into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SocketKind {
    /// A digital socket, such as D5.
    Digital,
    /// An analog socket, such as A0.
    Analog,
    /// The I2C bus, for a module with its own address.
    I2c,
    /// A socket with a steady pulse, for a servo.
    Pwm,
}

impl SocketKind {
    /// This kind's sockets on a board.
    #[must_use]
    pub fn names(self, sockets: &Sockets) -> &[String] {
        match self {
            Self::Digital => &sockets.digital,
            Self::Analog => &sockets.analog,
            Self::I2c => &sockets.i2c,
            Self::Pwm => &sockets.pwm,
        }
    }

    const fn word(self) -> &'static str {
        match self {
            Self::Digital => "digital",
            Self::Analog => "analog",
            Self::I2c => "i2c",
            Self::Pwm => "pwm",
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum SignalFile {
    DigitalOut {
        pin: u8,
    },
    DigitalIn {
        pin: u8,
        #[serde(default)]
        pull: PullFile,
        #[serde(default)]
        invert: bool,
    },
    Tone {
        pin: u8,
    },
    PulseEcho {
        pin: u8,
    },
    Analog {
        pin: u8,
    },
    Dht {
        pin: u8,
    },
    TextScreen {
        #[serde(default)]
        backlight: bool,
    },
    Servo {
        pin: u8,
    },
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum PullFile {
    Up,
    Down,
    #[default]
    None,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BlockFile {
    id: String,
    category: String,
    text: String,
    #[serde(rename = "use")]
    uses: String,
}

impl Modules {
    /// The modules that come with Zonk, then these extra files, given as name and contents.
    #[must_use]
    pub fn read(extra: &[(String, String)], sockets: &Sockets) -> Self {
        let extra = extra
            .iter()
            .map(|(file, text)| (file.as_str(), text.as_str()));
        let mut found = Self::default();
        for (file, text) in BUILT_IN.into_iter().chain(extra) {
            let module = read_module(text, sockets).and_then(|module| {
                if found.modules.iter().any(|other| other.id == module.id) {
                    Err(format!("another module already has the id {}", module.id))
                } else {
                    Ok(module)
                }
            });
            match module {
                Ok(module) => found.modules.push(module),
                Err(detail) => found.problems.push(ZonkError::BadModule {
                    file: file.to_owned(),
                    detail,
                }),
            }
        }
        found
    }

    /// Every module's blocks, for reading projects.
    #[must_use]
    pub fn catalog(&self, sockets: &Sockets) -> Catalog {
        let modules = self.modules.iter();
        modules
            .flat_map(|module| module.blocks.iter().map(move |block| (module, block)))
            .map(|(module, block)| {
                let found = ModuleBlock {
                    module: module.id.clone(),
                    name: module.name.clone(),
                    signal: block.signal.clone(),
                    action: block.action,
                    sockets: module.sockets.names(sockets).to_vec(),
                };
                (block.kind.clone(), found)
            })
            .collect()
    }

    /// One part of a module.
    pub(crate) fn signal(&self, module: &str, signal: &str) -> Option<Signal> {
        let module = self.modules.iter().find(|found| found.id == module)?;
        module.signals.get(signal).copied()
    }
}

/// Reads one file. The error says what to fix, for whoever wrote the file.
fn read_module(text: &str, sockets: &Sockets) -> Result<Module, String> {
    let file: ModuleFile = toml::from_str(text).map_err(|error| error.to_string())?;
    if file.schema != SCHEMA {
        return Err(format!("schema must be {SCHEMA}, not {}", file.schema));
    }
    check_id(&file.id)?;
    if file.name.trim().is_empty() {
        return Err("name is empty".into());
    }
    if let Some(icon) = &file.icon
        && !PART_ICONS.contains(&icon.as_str())
    {
        return Err(format!("icon must be one of {}", PART_ICONS.join(", ")));
    }
    if !file.works_at.iter().any(|voltage| voltage == BOARD_VOLTAGE) {
        return Err(format!(
            "works_at must include \"{BOARD_VOLTAGE}\", which is what the sockets supply"
        ));
    }
    let kind = file.sockets;
    let Some(default_socket) = kind.names(sockets).first().cloned() else {
        return Err(format!("this board has no {} sockets", kind.word()));
    };
    let mut signals = BTreeMap::new();
    for (name, signal) in file.signals {
        check_id(&name)?;
        let signal = read_signal(&signal).map_err(|error| format!("signal {name}: {error}"))?;
        if signal.socket_kind() != kind {
            return Err(format!(
                "signal {name} needs sockets = \"{}\"",
                signal.socket_kind().word()
            ));
        }
        signals.insert(name, signal);
    }
    let mut wires: Vec<Wire> = signals.values().map(|signal| signal.wire()).collect();
    wires.sort_unstable();
    wires.dedup();
    if wires.len() < signals.len() {
        return Err("two signals use the same pin".into());
    }
    let mut blocks: Vec<BlockText> = Vec::new();
    for block in file.blocks {
        check_id(&block.id)?;
        let block = read_block(&file.id, &block, &signals)
            .map_err(|error| format!("block {}: {error}", block.id))?;
        if blocks.iter().any(|other| other.kind == block.kind) {
            return Err(format!("two blocks are called {}", block.kind));
        }
        blocks.push(block);
    }
    Ok(Module {
        id: file.id,
        name: file.name,
        default_socket,
        tested: file.tested,
        icon: file.icon,
        sockets: kind,
        signals,
        blocks,
    })
}

fn check_id(id: &str) -> Result<(), String> {
    let allowed = |letter: char| matches!(letter, 'a'..='z' | '0'..='9' | '_');
    if !id.is_empty() && id.chars().all(allowed) {
        Ok(())
    } else {
        Err(format!(
            "\"{id}\" must use only small letters, digits and _"
        ))
    }
}

fn read_signal(signal: &SignalFile) -> Result<Signal, String> {
    let wire = |pin: u8| match pin {
        1 => Ok(Wire::First),
        2 => Ok(Wire::Second),
        _ => Err(format!("pin must be 1 or 2, not {pin}")),
    };
    Ok(match signal {
        SignalFile::DigitalOut { pin } => Signal::Output(wire(*pin)?),
        SignalFile::DigitalIn { pin, pull, invert } => Signal::Input {
            wire: wire(*pin)?,
            pull: match pull {
                PullFile::Up => Pull::Up,
                PullFile::Down => Pull::Down,
                PullFile::None => Pull::None,
            },
            invert: *invert,
        },
        SignalFile::Tone { pin } => Signal::Tone(wire(*pin)?),
        SignalFile::PulseEcho { pin } => Signal::PulseEcho(wire(*pin)?),
        SignalFile::Analog { pin } => Signal::Analog(wire(*pin)?),
        SignalFile::Dht { pin } => Signal::Climate(wire(*pin)?),
        SignalFile::TextScreen { backlight } => Signal::TextScreen {
            backlight: *backlight,
        },
        SignalFile::Servo { pin } => Signal::Servo(wire(*pin)?),
    })
}

impl Signal {
    const fn wire(self) -> Wire {
        match self {
            Self::Output(wire)
            | Self::Input { wire, .. }
            | Self::Tone(wire)
            | Self::PulseEcho(wire)
            | Self::Analog(wire)
            | Self::Climate(wire)
            | Self::Servo(wire) => wire,
            // A module on the bus is found by its address, not by a wire.
            Self::TextScreen { .. } => Wire::First,
        }
    }

    /// The kind of socket it needs.
    const fn socket_kind(self) -> SocketKind {
        match self {
            Self::Analog(_) => SocketKind::Analog,
            Self::TextScreen { .. } => SocketKind::I2c,
            Self::Servo(_) => SocketKind::Pwm,
            Self::Output(_)
            | Self::Input { .. }
            | Self::Tone(_)
            | Self::PulseEcho(_)
            | Self::Climate(_) => SocketKind::Digital,
        }
    }

    /// What a block can do with this part, and the slots its words must have.
    fn action(self, name: &str) -> Option<(Action, &'static [Slot])> {
        Some(match (self, name) {
            (Self::Output(_), "set") => (Action::Set, &[Slot::Socket, Slot::OnOff]),
            (Self::Output(_), "morse") => (Action::FlashMorse, &[Slot::Code, Slot::Socket]),
            (Self::Output(_), "is_on") => (Action::IsOn, &[Slot::Socket]),
            (Self::Input { .. }, "is_on") => (Action::IsOn, &[Slot::Socket]),
            (Self::Input { .. }, "turned_on") => (Action::TurnedOn, &[Slot::Socket]),
            (Self::Tone(_), "play") => {
                (Action::PlayNote, &[Slot::Note, Slot::Seconds, Slot::Socket])
            }
            (Self::Tone(_), "start") => (Action::StartTone, &[Slot::Hz, Slot::Socket]),
            (Self::Tone(_), "stop") => (Action::StopTone, &[Slot::Socket]),
            (Self::Tone(_), "tune") => (Action::PlayTune, &[Slot::Tune, Slot::Socket]),
            (Self::Tone(_), "morse") => (Action::PlayMorse, &[Slot::Code, Slot::Socket]),
            (Self::PulseEcho(_), "distance") => (Action::Distance, &[Slot::Socket, Slot::Unit]),
            (Self::PulseEcho(_), "closer_than") => {
                (Action::CloserThan, &[Slot::Socket, Slot::Limit, Slot::Unit])
            }
            (Self::Analog(_), "level") => (Action::Level, &[Slot::Socket]),
            (Self::Analog(_), "passes") => {
                (Action::Passes, &[Slot::Socket, Slot::Compare, Slot::Limit])
            }
            (Self::Climate(_), "temperature") => {
                (Action::Temperature, &[Slot::Socket, Slot::Scale])
            }
            (Self::Climate(_), "humidity") => (Action::Humidity, &[Slot::Socket]),
            (Self::TextScreen { .. }, "show") => {
                (Action::Show, &[Slot::Text, Slot::Socket, Slot::Line])
            }
            (Self::TextScreen { .. }, "clear") => (Action::ClearScreen, &[Slot::Socket]),
            (Self::TextScreen { backlight: true }, "color") => (
                Action::ScreenColor,
                &[Slot::Socket, Slot::Red, Slot::Green, Slot::Blue],
            ),
            (Self::Servo(_), "turn") => (Action::TurnServo, &[Slot::Socket, Slot::Degrees]),
            (Self::Servo(_), "angle") => (Action::ServoAngle, &[Slot::Socket]),
            _ => return None,
        })
    }
}

fn read_block(
    module: &str,
    block: &BlockFile,
    signals: &BTreeMap<String, Signal>,
) -> Result<BlockText, String> {
    let uses = &block.uses;
    let (signal, action) = uses
        .split_once('.')
        .ok_or_else(|| format!("use must look like \"signal.action\", not \"{uses}\""))?;
    let found = signals
        .get(signal)
        .ok_or_else(|| format!("there is no signal called {signal}"))?;
    let (action, slots) = found
        .action(action)
        .ok_or_else(|| format!("{signal} can't do \"{action}\""))?;
    let drawer = Drawer::from_id(&block.category).filter(|drawer| drawer.holds_modules());
    let drawer = drawer.ok_or_else(|| {
        let drawers = Drawer::ALL
            .into_iter()
            .filter(|drawer| drawer.holds_modules());
        let ids: Vec<&str> = drawers.map(Drawer::id).collect();
        format!("category must be one of {}", ids.join(", "))
    })?;
    Ok(BlockText {
        kind: format!("mod:{module}:{}", block.id),
        drawer,
        parts: parts_of(&block.text, slots)?,
        signal: signal.to_owned(),
        action,
    })
}

/// The words and slots in a block's text. Each slot it needs must be there once, and no other.
fn parts_of(text: &str, needs: &[Slot]) -> Result<Vec<Part>, String> {
    let mut missing = needs.to_vec();
    let mut parts = Vec::new();
    let words = |parts: &mut Vec<Part>, words: &str| {
        if !words.is_empty() {
            parts.push(Part::Words(words.to_owned()));
        }
    };
    let mut pieces = text.split('{');
    let before = pieces.next().unwrap_or_default();
    if before.contains('}') {
        return Err("the text has a } without a {".into());
    }
    words(&mut parts, before);
    let mut slots = Vec::new();
    for piece in pieces {
        match piece.split_once('}') {
            Some((name, after)) if !after.contains('}') => slots.push((name, after)),
            _ => return Err("each { in the text needs one }".into()),
        }
    }
    for (name, after) in slots {
        let place = Slot::from_name(name)
            .and_then(|slot| missing.iter().position(|&wanted| wanted == slot));
        let place =
            place.ok_or_else(|| format!("the slot {{{name}}} isn't needed, or is there twice"))?;
        parts.push(Part::Slot(missing.remove(place)));
        words(&mut parts, after);
    }
    if let Some(slot) = missing.first() {
        return Err(format!("the text needs the slot {{{}}}", slot.name()));
    }
    Ok(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blocks_words_become_words_and_slots_in_order() {
        let parts = parts_of(
            "play {note} for {seconds} s on {socket}",
            &[Slot::Note, Slot::Seconds, Slot::Socket],
        );
        let words = |text: &str| Part::Words(text.into());
        assert_eq!(
            parts,
            Ok(vec![
                words("play "),
                Part::Slot(Slot::Note),
                words(" for "),
                Part::Slot(Slot::Seconds),
                words(" s on "),
                Part::Slot(Slot::Socket),
            ])
        );
        let socket = [Slot::Socket];
        assert_eq!(
            parts_of("{socket}", &socket),
            Ok(vec![Part::Slot(Slot::Socket)])
        );
        let refused = |text: &str| parts_of(text, &socket).unwrap_err();
        assert_eq!(
            refused("on {sockets}"),
            "the slot {sockets} isn't needed, or is there twice"
        );
        assert_eq!(
            refused("{socket} {socket}"),
            "the slot {socket} isn't needed, or is there twice"
        );
        assert_eq!(refused("nothing"), "the text needs the slot {socket}");
        assert_eq!(refused("a } b {socket}"), "the text has a } without a {");
        assert_eq!(refused("{socket"), "each { in the text needs one }");
    }

    const GOOD: &str = r#"
schema = 1
id = "lamp"
name = "Lamp"
sockets = "digital"
works_at = ["3.3V"]

[signals]
bulb = { type = "digital_out", pin = 1 }
switch = { type = "digital_in", pin = 2 }

[[blocks]]
id = "set"
category = "lights"
text = "turn lamp {socket} {on_off}"
use = "bulb.set"
"#;

    fn sockets() -> Sockets {
        let names = |names: &[&str]| names.iter().map(|&name| name.to_owned()).collect();
        Sockets {
            digital: names(&["D5", "D16", "D18", "D22", "D24", "D26"]),
            analog: names(&["A0", "A2", "A4", "A6"]),
            i2c: names(&["I2C"]),
            pwm: names(&["PWM"]),
        }
    }

    fn read(text: &str) -> Modules {
        Modules::read(&[("lamp.toml".into(), text.into())], &sockets())
    }

    #[test]
    fn the_built_in_modules_are_good() {
        let found = Modules::read(&[], &sockets());
        assert_eq!(found.problems, []);
        let ids: Vec<_> = found
            .modules
            .iter()
            .map(|module| module.id.as_str())
            .collect();
        assert_eq!(
            ids,
            [
                "led_button",
                "buzzer",
                "distance",
                "led",
                "touch_sensor",
                "motion_sensor",
                "relay",
                "servo",
                "light_sensor",
                "moisture_sensor",
                "sound_sensor",
                "knob",
                "temp_humidity",
                "lcd",
                "lcd_rgb",
                "digital_reader",
                "analog_reader",
            ]
        );
        let catalog = found.catalog(&sockets());
        assert_eq!(catalog.len(), 40);
        assert_eq!(catalog["mod:servo:angle"].action, Action::ServoAngle);
        let digital = &catalog["mod:digital_reader:read"];
        assert_eq!((digital.action, digital.sockets.len()), (Action::IsOn, 6));
        // Off when nothing is plugged in, and on when the pin is high.
        assert_eq!(
            found.signal("digital_reader", "pin"),
            Some(Signal::Input {
                wire: Wire::First,
                pull: Pull::Down,
                invert: false
            })
        );
        assert_eq!(
            found.signal("analog_reader", "level"),
            Some(Signal::Analog(Wire::First))
        );
        let analog = &catalog["mod:analog_reader:read"];
        assert_eq!((analog.action, analog.sockets.len()), (Action::Level, 4));
        // Every light and relay can say whether it is on.
        for kind in [
            "mod:relay:is_on",
            "mod:led:is_on",
            "mod:led_button:light_on",
        ] {
            assert_eq!(catalog[kind].action, Action::IsOn, "{kind}");
        }
        let servo = &catalog["mod:servo:turn"];
        assert_eq!(
            (servo.action, servo.sockets.as_slice()),
            (Action::TurnServo, ["PWM".to_owned()].as_slice())
        );
        let light = &catalog["mod:led_button:set_light"];
        assert_eq!(
            (light.signal.as_str(), light.action),
            ("light", Action::Set)
        );
        assert_eq!(
            found.signal("led_button", "button"),
            Some(Signal::Input {
                wire: Wire::Second,
                pull: Pull::Up,
                invert: true
            })
        );
        assert_eq!(found.signal("led_button", "horn"), None);
        assert_eq!(found.signal("car", "horn"), None);
    }

    /// Parts that work in the tests but that nobody has tried on a real Pi yet. A part comes off
    /// this list, and gets `tested = true` in its file, once a person has tried it.
    const STILL_TO_TRY: [&str; 10] = [
        "led",
        "touch_sensor",
        "motion_sensor",
        "servo",
        "sound_sensor",
        "knob",
        "lcd",
        "lcd_rgb",
        "digital_reader",
        "analog_reader",
    ];

    #[test]
    fn new_blocks_start_on_the_boards_first_socket_of_their_kind() {
        let found = Modules::read(&[], &sockets());
        assert_eq!(found.problems, []);
        for module in &found.modules {
            let first = match module.sockets {
                SocketKind::Digital => "D5",
                SocketKind::Analog => "A0",
                SocketKind::I2c => "I2C",
                SocketKind::Pwm => "PWM",
            };
            assert_eq!(module.default_socket, first, "{}", module.id);
        }
        // Another board's first socket, not the HAT's.
        let other = Sockets {
            digital: vec!["G4".into(), "G17".into()],
            ..sockets()
        };
        let lamp = Modules::read(&[("lamp.toml".into(), GOOD.into())], &other);
        assert_eq!(lamp.problems, []);
        let lamp = lamp.modules.iter().find(|module| module.id == "lamp");
        assert_eq!(lamp.map(|lamp| lamp.default_socket.as_str()), Some("G4"));
    }

    #[test]
    fn a_module_needs_a_socket_of_its_kind_on_the_board() {
        let no_digital = Sockets {
            digital: Vec::new(),
            ..sockets()
        };
        let found = Modules::read(&[("lamp.toml".into(), GOOD.into())], &no_digital);
        assert!(
            found.problems.iter().any(|problem| matches!(problem,
                ZonkError::BadModule { file, detail }
                    if file == "lamp.toml" && detail.contains("no digital sockets"))),
            "{:?}",
            found.problems
        );
        assert!(found.modules.iter().all(|module| module.id != "lamp"));
    }

    #[test]
    fn the_built_in_modules_have_been_tried_on_a_pi_or_are_named_as_still_to_try() {
        let found = Modules::read(&[], &sockets());
        let untried: Vec<_> = found
            .modules
            .iter()
            .filter(|module| !module.tested)
            .map(|module| module.id.as_str())
            .collect();
        assert_eq!(untried, STILL_TO_TRY);
    }

    #[test]
    fn the_new_digital_parts_use_the_first_wire_and_read_on_when_high() {
        let found = Modules::read(&[], &sockets());
        for (module, signal) in [("motion_sensor", "motion"), ("touch_sensor", "touch")] {
            assert_eq!(
                found.signal(module, signal),
                Some(Signal::Input {
                    wire: Wire::First,
                    pull: Pull::Down,
                    invert: false
                }),
                "{module}"
            );
        }
        for (module, signal) in [("led", "light"), ("relay", "switch")] {
            assert_eq!(
                found.signal(module, signal),
                Some(Signal::Output(Wire::First)),
                "{module}"
            );
        }
        let catalog = found.catalog(&sockets());
        let actions = [
            ("mod:motion_sensor:when_motion", Action::TurnedOn),
            ("mod:motion_sensor:motion_seen", Action::IsOn),
            ("mod:touch_sensor:when_touched", Action::TurnedOn),
            ("mod:touch_sensor:is_touched", Action::IsOn),
            ("mod:relay:set_relay", Action::Set),
            ("mod:led:set_led", Action::Set),
            ("mod:led:flash_morse", Action::FlashMorse),
        ];
        for (kind, action) in actions {
            assert_eq!(catalog[kind].action, action, "{kind}");
        }
        let relay = found.modules.iter().find(|module| module.id == "relay");
        assert_eq!(relay.unwrap().blocks[0].drawer, Drawer::Motion);
    }

    #[test]
    fn analog_parts_give_levels_and_offer_only_analog_sockets() {
        let found = Modules::read(&[], &sockets());
        for (module, signal) in [
            ("light_sensor", "light"),
            ("moisture_sensor", "moisture"),
            ("sound_sensor", "sound"),
            ("knob", "turn"),
        ] {
            assert_eq!(
                found.signal(module, signal),
                Some(Signal::Analog(Wire::First)),
                "{module}"
            );
        }
        let catalog = found.catalog(&sockets());
        for (kind, action) in [
            ("mod:light_sensor:level", Action::Level),
            ("mod:light_sensor:when_level", Action::Passes),
            ("mod:moisture_sensor:level", Action::Level),
            ("mod:moisture_sensor:when_level", Action::Passes),
            ("mod:sound_sensor:when_level", Action::Passes),
            ("mod:knob:position", Action::Level),
            ("mod:knob:when_level", Action::Passes),
        ] {
            assert_eq!(catalog[kind].action, action, "{kind}");
        }
        assert_eq!(
            catalog["mod:light_sensor:level"].sockets,
            ["A0", "A2", "A4", "A6"]
        );
        assert_eq!(catalog["mod:led:set_led"].sockets.len(), 6);
    }

    #[test]
    fn the_temperature_sensor_gives_temperature_and_humidity_from_a_digital_socket() {
        let found = Modules::read(&[], &sockets());
        assert_eq!(
            found.signal("temp_humidity", "air"),
            Some(Signal::Climate(Wire::First))
        );
        let catalog = found.catalog(&sockets());
        let temperature = &catalog["mod:temp_humidity:temperature"];
        assert_eq!(temperature.action, Action::Temperature);
        assert_eq!(temperature.sockets.len(), 6);
        let humidity = &catalog["mod:temp_humidity:humidity"];
        assert_eq!(humidity.action, Action::Humidity);
        let no_scale = BlockFile {
            id: "warm".into(),
            category: "sensors".into(),
            text: "temperature {socket}".into(),
            uses: "air.temperature".into(),
        };
        let signals = BTreeMap::from([("air".to_owned(), Signal::Climate(Wire::First))]);
        assert_eq!(
            read_block("weather", &no_scale, &signals).unwrap_err(),
            "the text needs the slot {scale}"
        );
    }

    #[test]
    fn screens_are_on_i2c_and_only_a_backlight_can_change_color() {
        let found = Modules::read(&[], &sockets());
        assert_eq!(
            found.signal("lcd", "text"),
            Some(Signal::TextScreen { backlight: false })
        );
        assert_eq!(
            found.signal("lcd_rgb", "text"),
            Some(Signal::TextScreen { backlight: true })
        );
        let catalog = found.catalog(&sockets());
        for (kind, action) in [
            ("mod:lcd:show", Action::Show),
            ("mod:lcd:clear", Action::ClearScreen),
            ("mod:lcd_rgb:show", Action::Show),
            ("mod:lcd_rgb:color", Action::ScreenColor),
            ("mod:lcd_rgb:clear", Action::ClearScreen),
        ] {
            assert_eq!(catalog[kind].action, action, "{kind}");
            assert_eq!(catalog[kind].sockets, ["I2C"], "{kind}");
        }
        let screen = r#"
schema = 1
id = "panel"
name = "Panel"
sockets = "i2c"
works_at = ["3.3V"]

[signals]
text = { type = "text_screen" }

[[blocks]]
id = "color"
category = "screen"
text = "panel {socket} red {red} green {green} blue {blue}"
use = "text.color"
"#;
        let found = read(screen);
        assert!(
            matches!(found.problems.as_slice(), [ZonkError::BadModule { detail, .. }]
                if detail.contains("text can't do \"color\"")),
            "{:?}",
            found.problems
        );
        let lit = read(&screen.replace(
            r#"{ type = "text_screen" }"#,
            r#"{ type = "text_screen", backlight = true }"#,
        ));
        assert_eq!(lit.problems, []);
    }

    #[test]
    fn a_signal_must_fit_the_kind_of_socket() {
        let analog = GOOD.replace("sockets = \"digital\"", "sockets = \"analog\"");
        let found = read(&analog);
        assert!(
            matches!(found.problems.as_slice(), [ZonkError::BadModule { detail, .. }]
                if detail.contains("needs sockets = \"digital\"")),
            "{:?}",
            found.problems
        );
        let level = r#"
schema = 1
id = "dial"
name = "Dial"
sockets = "analog"
works_at = ["3.3V"]

[signals]
dial = { type = "analog", pin = 1 }
moved = { type = "digital_in", pin = 2 }

[[blocks]]
id = "level"
category = "sensors"
text = "dial {socket}"
use = "dial.level"
"#;
        let found = read(level);
        assert!(
            matches!(found.problems.as_slice(), [ZonkError::BadModule { detail, .. }]
                if detail.contains("signal moved needs sockets = \"digital\"")),
            "{:?}",
            found.problems
        );
        let fine = read(&level.replace("moved = { type = \"digital_in\", pin = 2 }\n", ""));
        assert_eq!(fine.problems, []);
        let dial = fine
            .modules
            .iter()
            .find(|module| module.id == "dial")
            .unwrap();
        assert_eq!(dial.sockets, SocketKind::Analog);
        assert_eq!(dial.default_socket, "A0");
    }

    #[test]
    fn an_extra_module_is_added() {
        let found = read(GOOD);
        assert_eq!(found.problems, []);
        let lamp = found.modules.last().unwrap();
        assert_eq!((lamp.name.as_str(), lamp.tested), ("Lamp", false));
        assert_eq!(
            lamp.signals["switch"],
            Signal::Input {
                wire: Wire::Second,
                pull: Pull::None,
                invert: false
            }
        );
        assert_eq!(lamp.blocks[0].kind, "mod:lamp:set");
        assert_eq!(lamp.icon, None, "its blocks show their drawer's icon");
    }

    #[test]
    fn a_module_can_name_one_of_zonks_part_icons() {
        for icon in PART_ICONS {
            let found =
                read(&GOOD.replacen("works_at", &format!("icon = \"{icon}\"\nworks_at"), 1));
            assert_eq!(found.problems, [], "{icon}");
            assert_eq!(found.modules.last().unwrap().icon.as_deref(), Some(icon));
        }
    }

    #[test]
    fn every_built_in_module_names_the_icon_of_its_part() {
        let found = Modules::read(&[], &sockets());
        let icons: Vec<_> = found
            .modules
            .iter()
            .map(|module| (module.id.as_str(), module.icon.as_deref()))
            .collect();
        assert_eq!(
            icons,
            [
                ("led_button", Some("button")),
                ("buzzer", Some("buzzer")),
                ("distance", Some("distance")),
                ("led", Some("led")),
                ("touch_sensor", Some("touch")),
                ("motion_sensor", Some("motion")),
                ("relay", Some("relay")),
                ("servo", Some("servo")),
                ("light_sensor", Some("light")),
                ("moisture_sensor", Some("moisture")),
                ("sound_sensor", Some("sound")),
                ("knob", Some("knob")),
                ("temp_humidity", Some("temperature")),
                ("lcd", Some("lcd")),
                ("lcd_rgb", Some("color_lcd")),
                ("digital_reader", Some("digital")),
                ("analog_reader", Some("analog")),
            ]
        );
        // Every icon is some part's, so none is drawn for nothing.
        for icon in PART_ICONS {
            assert!(icons.iter().any(|(_, used)| *used == Some(icon)), "{icon}");
        }
    }

    #[test]
    fn a_bad_file_is_skipped_and_says_what_to_fix() {
        for (from, to, hint) in [
            ("schema = 1", "schema = 2", "schema must be 1"),
            ("schema = 1", "", "missing field `schema`"),
            ("\"lamp\"", "\"Lamp 1\"", "small letters"),
            ("\"lamp\"", "\"\"", "small letters"),
            ("\"lamp\"", "\"buzzer\"", "already has the id buzzer"),
            ("\"Lamp\"", "\" \"", "name is empty"),
            ("\"digital\"", "\"round\"", "unknown variant `round`"),
            (
                "works_at",
                "default_socket = \"D16\"\nworks_at",
                "unknown field `default_socket`",
            ),
            ("[\"3.3V\"]", "[\"5V\"]", "must include \"3.3V\""),
            ("works_at", "color = 1\nworks_at", "unknown field `color`"),
            (
                "works_at",
                "icon = \"lamp\"\nworks_at",
                "icon must be one of button, led,",
            ),
            ("works_at", "icon = \"\"\nworks_at", "icon must be one of"),
            ("works_at", "icon = 1\nworks_at", "invalid type"),
            ("pin = 1", "pin = 3", "signal bulb: pin must be 1 or 2"),
            ("pin = 2", "pin = 1", "two signals use the same pin"),
            ("digital_out", "laser", "unknown variant `laser`"),
            ("bulb =", "Bulb =", "small letters"),
            ("\"set\"", "\"Set\"", "small letters"),
            (
                "\"lights\"",
                "\"magic\"",
                "block set: category must be one of",
            ),
            ("bulb.set", "bulb", "must look like"),
            ("bulb.set", "horn.set", "no signal called horn"),
            ("bulb.set", "bulb.sing", "bulb can't do \"sing\""),
            ("bulb.set", "switch.set", "switch can't do \"set\""),
            (" {on_off}", "", "needs the slot {on_off}"),
            ("{on_off}", "{on_off} {note}", "{note} isn't needed"),
            (
                "{on_off}",
                "{socket}",
                "{socket} isn't needed, or is there twice",
            ),
            ("{on_off}", "{on_off", "needs one }"),
            ("{on_off}", "{on_off}}", "needs one }"),
            ("turn", "tu}rn", "a } without a {"),
        ] {
            assert!(GOOD.contains(from), "{from}");
            let found = read(&GOOD.replacen(from, to, 1));
            assert_eq!(found.modules.len(), BUILT_IN.len(), "{to}");
            match found.problems.as_slice() {
                [ZonkError::BadModule { file, detail }] => {
                    assert_eq!(file, "lamp.toml");
                    assert!(detail.contains(hint), "{detail}");
                }
                other => panic!("{to}: {other:?}"),
            }
        }
    }

    #[test]
    fn two_blocks_cannot_share_an_id() {
        let (_, block) = GOOD.split_once("[[blocks]]").unwrap();
        let found = read(&format!("{GOOD}[[blocks]]{block}"));
        assert!(
            found.problems[0]
                .to_string()
                .contains("two blocks are called mod:lamp:set")
        );
    }

    #[test]
    fn a_typing_mistake_names_the_line() {
        let found = read(&GOOD.replacen("name = ", "name ", 1));
        assert!(found.problems[0].to_string().contains("line 4"));
    }
}
