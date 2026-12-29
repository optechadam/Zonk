//! Reads and checks module files.

use std::{borrow::Cow, collections::BTreeMap, sync::Arc};

use serde::Deserialize;
use zonk_board::{SocketKind, Sockets, Wire};
use zonk_engine::{Catalog, Command, Drawer, Field, ModuleBlock, Pattern, Slot};

use crate::{
    drivers::{self, DRIVERS, Driver, Drivers, PART, Signal},
    error::{BlockFault, Fault, ModuleError},
};

const BUILT_IN: [(&str, &str); 19] = [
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
        "led_strip.toml",
        include_str!("../../../modules/led_strip.toml"),
    ),
    (
        "pwm_output.toml",
        include_str!("../../../modules/pwm_output.toml"),
    ),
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
pub(crate) const SCHEMA: u32 = 1;
/// The parts Zonk has an icon for, in `brand/icons/parts/`. A module names one with `icon =`, so a
/// new part can look like the one it is most like without a new program.
pub const PART_ICONS: [&str; 18] = [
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
    "strip",
    "lcd",
    "color_lcd",
    "digital",
    "analog",
];
/// What every socket on the board supplies.
pub(crate) const BOARD_VOLTAGE: &str = "3.3V";

/// The supply voltages of a module file that doesn't list them: Grove modules work at both.
fn usual_voltages() -> Vec<String> {
    vec![BOARD_VOLTAGE.to_owned(), "5V".to_owned()]
}

/// The modules that can be used.
#[derive(Debug, Clone, Default)]
pub struct Modules {
    /// The ones that were read, in order.
    modules: Vec<Module>,
    /// Each file that was skipped, and why.
    problems: Vec<ModuleError>,
}

/// One thing to plug in.
#[derive(Debug, Clone)]
pub struct Module {
    /// The ID used in saved projects. Never changes.
    id: String,
    /// The name people see.
    name: String,
    /// The kind of socket it plugs into.
    sockets: SocketKind,
    /// The socket its blocks start with: the board's first socket of its kind, so every new
    /// block of a kind starts on the same one.
    default_socket: String,
    /// Whether someone has tried it on a real board.
    tested: bool,
    /// One of [`PART_ICONS`], shown at the start of its blocks. Without one, each block shows
    /// its drawer's icon.
    icon: Option<String>,
    /// Its parts, each with its driver.
    signals: BTreeMap<String, Wired>,
    /// Its blocks.
    blocks: Vec<BlockText>,
}

/// A signal of a module, and the driver that read it.
#[derive(Debug, Clone)]
struct Wired {
    driver: Arc<Driver>,
    signal: Arc<dyn Signal>,
}

/// How a block looks in the editor.
#[derive(Debug, Clone, PartialEq)]
pub struct BlockText {
    /// The block's type in saved projects, such as `mod:buzzer:stop`.
    pub kind: String,
    /// The drawer it is in.
    pub drawer: Drawer,
    /// Its words and slots, in order.
    pub parts: Vec<Piece>,
    /// The part it uses.
    pub signal: String,
    /// What it does with that part.
    pub pattern: Pattern,
    /// What that part reads, as its driver declares it.
    pub readings: Cow<'static, [Field]>,
    /// What that part can be told, as its driver declares it.
    pub commands: Cow<'static, [Command]>,
    /// Its slots, in the order its driver lists them.
    pub slots: Cow<'static, [Slot]>,
}

/// A piece of a module block's words: words to show, or a slot such as `{socket}`.
#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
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
    #[serde(default = "usual_voltages")]
    works_at: Vec<String>,
    #[serde(default)]
    tested: bool,
    signals: BTreeMap<String, toml::Table>,
    /// The signals whose drivers' standard blocks the module takes.
    #[serde(default)]
    standard: Vec<String>,
    #[serde(default)]
    blocks: Vec<BlockFile>,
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

impl Module {
    /// The ID used in saved projects. Never changes.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The name people see.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The kind of socket it plugs into.
    #[must_use]
    pub const fn sockets(&self) -> SocketKind {
        self.sockets
    }

    /// The socket its blocks start with.
    #[must_use]
    pub fn default_socket(&self) -> &str {
        &self.default_socket
    }

    /// Whether someone has tried it on a real board.
    #[must_use]
    pub const fn tested(&self) -> bool {
        self.tested
    }

    /// The icon at the start of its blocks, if it has one.
    #[must_use]
    pub fn icon(&self) -> Option<&str> {
        self.icon.as_deref()
    }

    /// Its blocks.
    #[must_use]
    pub fn blocks(&self) -> &[BlockText] {
        &self.blocks
    }
}

impl Modules {
    /// The ones that were read, in order.
    #[must_use]
    pub fn modules(&self) -> &[Module] {
        &self.modules
    }

    /// Each file that was skipped, and why.
    #[must_use]
    pub fn problems(&self) -> &[ModuleError] {
        &self.problems
    }

    /// Keeps only the modules `keep` says to, for other crates' tests.
    #[cfg(any(test, feature = "test-fixtures"))]
    pub fn retain(&mut self, keep: impl FnMut(&Module) -> bool) {
        self.modules.retain(keep);
    }

    /// Takes every module's icon away, for other crates' tests.
    #[cfg(any(test, feature = "test-fixtures"))]
    pub fn forget_icons(&mut self) {
        for module in &mut self.modules {
            module.icon = None;
        }
    }

    /// The modules that come with Zonk, then these extra files, given as name and contents.
    #[must_use]
    pub fn read(extra: &[(String, String)], sockets: &Sockets) -> Self {
        Self::read_with(&DRIVERS, extra, sockets)
    }

    /// The modules that come with Zonk, then these extra files, with these drivers. Each driver
    /// is checked first: one that doesn't agree with itself is refused, and so is every module
    /// file that uses it, with what is wrong.
    ///
    /// A driver may be made while Zonk runs: the modules keep their own copy of each one.
    #[must_use]
    pub fn read_with(drivers: &[&Driver], extra: &[(String, String)], sockets: &Sockets) -> Self {
        let drivers = Drivers::sort(drivers);
        let extra = extra
            .iter()
            .map(|(file, text)| (file.as_str(), text.as_str()));
        let mut found = Self::default();
        for (file, text) in BUILT_IN.into_iter().chain(extra) {
            let module = read_module(&drivers, text, sockets).and_then(|module| {
                if found.modules.iter().any(|other| other.id == module.id) {
                    Err(Fault::IdTaken { id: module.id })
                } else {
                    Ok(module)
                }
            });
            match module {
                Ok(module) => found.modules.push(module),
                Err(fault) => found.problems.push(ModuleError {
                    file: file.to_owned(),
                    fault,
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
                    pattern: block.pattern.clone(),
                    readings: block.readings.clone(),
                    commands: block.commands.clone(),
                    slots: block.slots.clone(),
                    sockets: module.sockets.names(sockets).to_vec(),
                };
                (block.kind.clone(), found)
            })
            .collect()
    }

    /// One part of a module, ready to connect, and its driver.
    #[must_use]
    pub fn signal(&self, module: &str, signal: &str) -> Option<(&Driver, &dyn Signal)> {
        let module = self.modules.iter().find(|found| found.id == module)?;
        let wired = module.signals.get(signal)?;
        Some((&*wired.driver, &*wired.signal))
    }
}

/// Reads one file. The error says what to fix, for whoever wrote the file.
fn read_module(drivers: &Drivers, text: &str, sockets: &Sockets) -> Result<Module, Fault> {
    let file: ModuleFile =
        toml::from_str(text).map_err(|error| Fault::NotToml(error.to_string()))?;
    if file.schema != SCHEMA {
        return Err(Fault::WrongSchema { found: file.schema });
    }
    check_id(&file.id)?;
    if file.name.trim().is_empty() {
        return Err(Fault::EmptyName);
    }
    if let Some(icon) = &file.icon
        && !PART_ICONS.contains(&icon.as_str())
    {
        return Err(Fault::UnknownIcon { icon: icon.clone() });
    }
    if !file.works_at.iter().any(|voltage| voltage == BOARD_VOLTAGE) {
        return Err(Fault::WrongVoltage);
    }
    let kind = file.sockets;
    let Some(default_socket) = kind.names(sockets).first().cloned() else {
        return Err(Fault::NoSockets { kind });
    };
    let mut signals = BTreeMap::new();
    for (name, signal) in file.signals {
        check_id(&name)?;
        let (driver, signal) = drivers::read_signal(drivers, &name, signal)?;
        if driver.socket != kind {
            return Err(Fault::SignalNeedsSockets {
                signal: name,
                needs: driver.socket,
            });
        }
        let signal = Arc::from(signal);
        signals.insert(name, Wired { driver, signal });
    }
    let wires = signals.values().map(|wired| wired.signal.wire());
    let mut wires: Vec<Wire> = wires.collect();
    wires.sort_unstable();
    wires.dedup();
    if wires.len() < signals.len() {
        return Err(Fault::PinShared);
    }
    let mut blocks: Vec<BlockText> = Vec::new();
    for block in blocks_wanted(file.standard, file.blocks, &signals)? {
        check_id(&block.id)?;
        let block = read_block(&file.id, &block, &signals).map_err(|fault| Fault::Block {
            block: block.id.clone(),
            fault,
        })?;
        if blocks.iter().any(|other| other.kind == block.kind) {
            return Err(Fault::BlockTwice { kind: block.kind });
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

/// The blocks a module file asks for: the standard blocks of each signal it names in
/// `standard`, in order, then its own. Its own block that uses the same action as a standard one
/// takes that one's place, so a file can reword a standard block or give it another ID.
fn blocks_wanted(
    standard: Vec<String>,
    own: Vec<BlockFile>,
    signals: &BTreeMap<String, Wired>,
) -> Result<Vec<BlockFile>, Fault> {
    let mut wanted = Vec::new();
    for signal in standard {
        let wired = signals.get(&signal).ok_or_else(|| Fault::UnknownStandard {
            signal: signal.clone(),
        })?;
        let offered = wired.driver.standard.iter();
        let offered: Vec<_> = offered
            .filter(|block| wired.signal.can(&block.action))
            .collect();
        if offered.is_empty() {
            return Err(Fault::NoStandard {
                signal,
                kind: wired.driver.kind.to_string(),
            });
        }
        wanted.extend(offered.into_iter().map(|block| BlockFile {
            id: block.id.to_string(),
            category: block.drawer.id().to_owned(),
            text: block.text.replace(PART, &signal),
            uses: format!("{signal}.{}", block.action),
        }));
    }
    let mut replaced = vec![false; wanted.len()];
    for block in own {
        let standard = wanted
            .iter()
            .zip(&replaced)
            .position(|(standard, &replaced)| !replaced && standard.uses == block.uses);
        let place = standard.and_then(|place| wanted.get_mut(place).zip(replaced.get_mut(place)));
        match place {
            Some((slot, done)) => {
                *slot = block;
                *done = true;
            }
            None => wanted.push(block),
        }
    }
    if wanted.is_empty() {
        return Err(Fault::NoBlocks);
    }
    Ok(wanted)
}

pub(crate) fn check_id(id: &str) -> Result<(), Fault> {
    let allowed = |letter: char| matches!(letter, 'a'..='z' | '0'..='9' | '_');
    if !id.is_empty() && id.chars().all(allowed) {
        Ok(())
    } else {
        Err(Fault::BadId { id: id.to_owned() })
    }
}

fn read_block(
    module: &str,
    block: &BlockFile,
    signals: &BTreeMap<String, Wired>,
) -> Result<BlockText, BlockFault> {
    let uses = &block.uses;
    let (signal, action) = uses
        .split_once('.')
        .ok_or_else(|| BlockFault::BadUse { uses: uses.clone() })?;
    let found = signals.get(signal).ok_or_else(|| BlockFault::NoSignal {
        signal: signal.to_owned(),
    })?;
    let driver = &found.driver;
    let found = driver.action(&*found.signal, action);
    let (action, slots) = found.ok_or_else(|| BlockFault::CantDo {
        signal: signal.to_owned(),
        action: action.to_owned(),
    })?;
    let drawer = Drawer::from_id(&block.category).filter(|drawer| drawer.holds_modules());
    let drawer = drawer.ok_or_else(|| BlockFault::UnknownCategory {
        category: block.category.clone(),
    })?;
    Ok(BlockText {
        kind: format!("mod:{module}:{}", block.id),
        drawer,
        parts: parts_of(&block.text, slots)?,
        signal: signal.to_owned(),
        pattern: action.clone(),
        readings: driver.readings.clone(),
        commands: driver.commands.clone(),
        slots: slots.clone(),
    })
}

/// The words and slots in a block's text. Each slot it needs must be there once, and no other.
pub(crate) fn parts_of(text: &str, needs: &[Slot]) -> Result<Vec<Piece>, BlockFault> {
    let mut missing = needs.to_vec();
    let mut parts = Vec::new();
    let words = |parts: &mut Vec<Piece>, words: &str| {
        if !words.is_empty() {
            parts.push(Piece::Words(words.to_owned()));
        }
    };
    let mut pieces = text.split('{');
    let before = pieces.next().unwrap_or_default();
    if before.contains('}') {
        return Err(BlockFault::CloseFirst);
    }
    words(&mut parts, before);
    let mut slots = Vec::new();
    for piece in pieces {
        match piece.split_once('}') {
            Some((name, after)) if !after.contains('}') => slots.push((name, after)),
            _ => return Err(BlockFault::Unclosed),
        }
    }
    for (name, after) in slots {
        let place = missing.iter().position(|wanted| wanted.name() == name);
        let place = place.ok_or_else(|| BlockFault::ExtraSlot {
            name: name.to_owned(),
        })?;
        parts.push(Piece::Slot(missing.remove(place)));
        words(&mut parts, after);
    }
    if let Some(slot) = missing.first() {
        let name = slot.name().to_owned();
        return Err(BlockFault::MissingSlot { name });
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
        let words = |text: &str| Piece::Words(text.into());
        assert_eq!(
            parts,
            Ok(vec![
                words("play "),
                Piece::Slot(Slot::Note),
                words(" for "),
                Piece::Slot(Slot::Seconds),
                words(" s on "),
                Piece::Slot(Slot::Socket),
            ])
        );
        let socket = [Slot::Socket];
        assert_eq!(
            parts_of("{socket}", &socket),
            Ok(vec![Piece::Slot(Slot::Socket)])
        );
        let refused = |text: &str| parts_of(text, &socket).unwrap_err();
        let extra = |name: &str| BlockFault::ExtraSlot { name: name.into() };
        assert_eq!(refused("on {sockets}"), extra("sockets"));
        assert_eq!(refused("{socket} {socket}"), extra("socket"));
        assert_eq!(
            refused("nothing"),
            BlockFault::MissingSlot {
                name: "socket".into()
            }
        );
        assert_eq!(refused("a } b {socket}"), BlockFault::CloseFirst);
        assert_eq!(refused("{socket"), BlockFault::Unclosed);
    }

    #[test]
    fn a_module_is_seen_through_its_getters() {
        let mut found = read(GOOD);
        assert_eq!(found.problems(), []);
        let lamp = found.modules().iter().find(|module| module.id() == "lamp");
        let lamp = lamp.unwrap();
        assert_eq!((lamp.name(), lamp.default_socket()), ("Lamp", "D5"));
        assert_eq!(
            (lamp.sockets(), lamp.tested(), lamp.icon()),
            (SocketKind::Digital, false, None)
        );
        assert_eq!(lamp.blocks().len(), lamp.blocks.len());
        found.retain(|module| module.id() != "lamp");
        assert!(found.modules().iter().all(|module| module.id() != "lamp"));
        found.forget_icons();
        assert!(found.modules().iter().all(|module| module.icon().is_none()));
    }

    #[test]
    fn a_file_without_works_at_works_at_the_usual_voltages() {
        let without = GOOD.replace("works_at = [\"3.3V\"]\n", "");
        assert!(!without.contains("works_at"));
        let found = read(&without);
        assert_eq!(found.problems, []);
        assert!(found.modules.iter().any(|module| module.id == "lamp"));
        assert_eq!(usual_voltages(), ["3.3V", "5V"]);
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

    /// What the driver for signals of this type offers for an action.
    fn sends(command: &str) -> Pattern {
        Pattern::Do(zonk_engine::Do {
            command: Cow::Owned(command.to_owned()),
        })
    }

    fn offered(kind: &str, action: &str) -> Pattern {
        let driver = drivers::driver(kind).unwrap();
        let found = driver.actions.iter().find(|(name, _, _)| *name == action);
        found.unwrap().1.clone()
    }

    /// How a module's signal was read, as its driver shows it.
    fn signal_of(found: &Modules, module: &str, signal: &str) -> Option<String> {
        let found = found.signal(module, signal);
        found.map(|(_, signal)| format!("{signal:?}"))
    }

    fn read(text: &str) -> Modules {
        Modules::read(&[("lamp.toml".into(), text.into())], &Sockets::base_hat())
    }

    /// What is wrong with lamp.toml, the only file that was skipped.
    fn fault(found: &Modules) -> Fault {
        match found.problems.as_slice() {
            [ModuleError { file, fault }] if file == "lamp.toml" => fault.clone(),
            other => panic!("{other:?}"),
        }
    }

    fn in_block(block: &str, fault: BlockFault) -> Fault {
        Fault::Block {
            block: block.into(),
            fault,
        }
    }

    #[test]
    fn the_built_in_modules_are_good() {
        let found = Modules::read(&[], &Sockets::base_hat());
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
                "led_strip",
                "pwm_output",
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
        let catalog = found.catalog(&Sockets::base_hat());
        assert_eq!(catalog.len(), 44);
        assert_eq!(
            catalog["mod:servo:angle"].pattern,
            offered("servo", "angle")
        );
        for (kind, action) in [
            ("mod:led_strip:set_led", sends("set_led")),
            ("mod:led_strip:set_all", sends("set_all")),
            ("mod:led_strip:off", sends("off")),
        ] {
            assert_eq!(
                (&catalog[kind].pattern, catalog[kind].sockets.as_slice()),
                (&action, ["PWM".to_owned()].as_slice())
            );
        }
        assert_eq!(
            signal_of(&found, "led_strip", "lights"),
            Some("LedStrip { wire: First, leds: 255 }".into())
        );
        let digital = &catalog["mod:digital_reader:read"];
        assert_eq!(
            (&digital.pattern, digital.sockets.len()),
            (&offered("digital_in", "is_on"), 6)
        );
        // Off when nothing is plugged in, and on when the pin is high.
        assert_eq!(
            signal_of(&found, "digital_reader", "pin"),
            Some("DigitalIn { wire: First, pull: Down, invert: false }".into())
        );
        assert_eq!(
            signal_of(&found, "analog_reader", "level"),
            Some("Analog { wire: First }".into())
        );
        let analog = &catalog["mod:analog_reader:read"];
        assert_eq!(
            (&analog.pattern, analog.sockets.len()),
            (&offered("analog", "level"), 4)
        );
        // Every light and relay can say whether it is on.
        for kind in [
            "mod:relay:is_on",
            "mod:led:is_on",
            "mod:led_button:light_on",
        ] {
            assert_eq!(
                catalog[kind].pattern,
                offered("digital_in", "is_on"),
                "{kind}"
            );
        }
        let servo = &catalog["mod:servo:turn"];
        assert_eq!(
            (&servo.pattern, servo.sockets.as_slice()),
            (&sends("turn"), ["PWM".to_owned()].as_slice())
        );
        let light = &catalog["mod:led_button:set_light"];
        assert_eq!(
            (light.signal.as_str(), &light.pattern),
            ("light", &sends("set"))
        );
        assert_eq!(
            signal_of(&found, "led_button", "button"),
            Some("DigitalIn { wire: Second, pull: Up, invert: true }".into())
        );
        assert_eq!(signal_of(&found, "led_button", "horn"), None);
        assert_eq!(signal_of(&found, "car", "horn"), None);
    }

    /// Parts that work in the tests but that nobody has tried on a real Pi yet. A part comes off
    /// this list, and gets `tested = true` in its file, once a person has tried it.
    const STILL_TO_TRY: [&str; 12] = [
        "led",
        "touch_sensor",
        "motion_sensor",
        "servo",
        "led_strip",
        "pwm_output",
        "sound_sensor",
        "knob",
        "lcd",
        "lcd_rgb",
        "digital_reader",
        "analog_reader",
    ];

    #[test]
    fn every_built_in_driver_does_each_command_it_declares() {
        let found = Modules::read(&[], &Sockets::base_hat());
        assert_eq!(found.problems, []);
        for driver in crate::DRIVERS {
            // The first part of this kind in the module files that come with Zonk, on the
            // socket its blocks start with.
            let wired = found.modules.iter().find_map(|module| {
                let mut signals = module.signals.values();
                let wired = signals.find(|wired| wired.driver.kind == driver.kind)?;
                Some((module, wired))
            });
            let (module, wired) =
                wired.unwrap_or_else(|| panic!("no module uses `{}`", driver.kind));
            let board = zonk_board::MemoryBoard::new();
            let socket = &module.default_socket;
            let place = zonk_board::Place::new(socket.parse().unwrap(), wired.signal.wire());
            let mut part = wired
                .signal
                .connect(&board, &place, socket.clone())
                .unwrap();
            assert_eq!(
                crate::drivers::check_part(driver, &mut *part),
                Ok(()),
                "{}",
                module.id
            );
        }
    }

    #[test]
    fn new_blocks_start_on_the_boards_first_socket_of_their_kind() {
        let found = Modules::read(&[], &Sockets::base_hat());
        assert_eq!(found.problems, []);
        for module in &found.modules {
            let first = module.sockets.names(&Sockets::base_hat()).first().cloned();
            assert_eq!(
                Some(&module.default_socket),
                first.as_ref(),
                "{}",
                module.id
            );
        }
        // Another board's first socket, not the HAT's.
        let other = Sockets {
            digital: vec!["G4".into(), "G17".into()],
            ..Sockets::base_hat()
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
            ..Sockets::base_hat()
        };
        let found = Modules::read(&[("lamp.toml".into(), GOOD.into())], &no_digital);
        let lamp = ModuleError {
            file: "lamp.toml".into(),
            fault: Fault::NoSockets {
                kind: SocketKind::Digital,
            },
        };
        assert!(found.problems.contains(&lamp), "{:?}", found.problems);
        assert!(found.modules.iter().all(|module| module.id != "lamp"));
    }

    #[test]
    fn the_built_in_modules_have_been_tried_on_a_pi_or_are_named_as_still_to_try() {
        let found = Modules::read(&[], &Sockets::base_hat());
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
        let found = Modules::read(&[], &Sockets::base_hat());
        for (module, signal) in [("motion_sensor", "motion"), ("touch_sensor", "touch")] {
            assert_eq!(
                signal_of(&found, module, signal),
                Some("DigitalIn { wire: First, pull: Down, invert: false }".into()),
                "{module}"
            );
        }
        for (module, signal) in [("led", "light"), ("relay", "switch")] {
            assert_eq!(
                signal_of(&found, module, signal),
                Some("DigitalOut { wire: First }".into()),
                "{module}"
            );
        }
        let catalog = found.catalog(&Sockets::base_hat());
        let actions = [
            (
                "mod:motion_sensor:when_motion",
                offered("digital_in", "turned_on"),
            ),
            (
                "mod:motion_sensor:motion_seen",
                offered("digital_in", "is_on"),
            ),
            (
                "mod:touch_sensor:when_touched",
                offered("digital_in", "turned_on"),
            ),
            (
                "mod:touch_sensor:is_touched",
                offered("digital_in", "is_on"),
            ),
            ("mod:relay:set_relay", sends("set")),
            ("mod:led:set_led", sends("set")),
            ("mod:led:flash_morse", offered("digital_out", "morse")),
        ];
        for (kind, action) in actions {
            assert_eq!(catalog[kind].pattern, action, "{kind}");
        }
        let relay = found.modules.iter().find(|module| module.id == "relay");
        assert_eq!(relay.unwrap().blocks[0].drawer, Drawer::Motion);
    }

    #[test]
    fn analog_parts_give_levels_and_offer_only_analog_sockets() {
        let found = Modules::read(&[], &Sockets::base_hat());
        for (module, signal) in [
            ("light_sensor", "light"),
            ("moisture_sensor", "moisture"),
            ("sound_sensor", "sound"),
            ("knob", "turn"),
        ] {
            assert_eq!(
                signal_of(&found, module, signal),
                Some("Analog { wire: First }".into()),
                "{module}"
            );
        }
        let catalog = found.catalog(&Sockets::base_hat());
        for (kind, action) in [
            ("mod:light_sensor:level", offered("analog", "level")),
            ("mod:light_sensor:when_level", offered("analog", "passes")),
            ("mod:moisture_sensor:level", offered("analog", "level")),
            (
                "mod:moisture_sensor:when_level",
                offered("analog", "passes"),
            ),
            ("mod:sound_sensor:when_level", offered("analog", "passes")),
            ("mod:knob:position", offered("analog", "level")),
            ("mod:knob:when_level", offered("analog", "passes")),
        ] {
            assert_eq!(catalog[kind].pattern, action, "{kind}");
        }
        assert_eq!(
            catalog["mod:light_sensor:level"].sockets,
            ["A0", "A2", "A4", "A6"]
        );
        let level = &catalog["mod:knob:when_level"].readings;
        assert_eq!(*level, drivers::driver("analog").unwrap().readings);
        assert_eq!(
            level.iter().map(|field| &*field.name).collect::<Vec<_>>(),
            ["level"]
        );
        assert_eq!(catalog["mod:led:set_led"].sockets.len(), 6);
    }

    #[test]
    fn the_temperature_sensor_gives_temperature_and_humidity_from_a_digital_socket() {
        let found = Modules::read(&[], &Sockets::base_hat());
        assert_eq!(
            signal_of(&found, "temp_humidity", "air"),
            Some("Climate { wire: First }".into())
        );
        let catalog = found.catalog(&Sockets::base_hat());
        let temperature = &catalog["mod:temp_humidity:temperature"];
        assert_eq!(temperature.pattern, offered("dht", "temperature"));
        assert_eq!(temperature.sockets.len(), 6);
        let humidity = &catalog["mod:temp_humidity:humidity"];
        assert_eq!(humidity.pattern, offered("dht", "humidity"));
        let no_scale = BlockFile {
            id: "warm".into(),
            category: "sensors".into(),
            text: "temperature {socket}".into(),
            uses: "air.temperature".into(),
        };
        let air = found
            .modules
            .iter()
            .find(|module| module.id == "temp_humidity");
        let signals = air.unwrap().signals.clone();
        assert_eq!(
            read_block("weather", &no_scale, &signals).unwrap_err(),
            BlockFault::MissingSlot {
                name: "scale".into()
            }
        );
    }

    #[test]
    fn screens_are_on_i2c_and_only_a_backlight_can_change_color() {
        let found = Modules::read(&[], &Sockets::base_hat());
        assert_eq!(
            signal_of(&found, "lcd", "text"),
            Some("TextScreen { backlight: false }".into())
        );
        assert_eq!(
            signal_of(&found, "lcd_rgb", "text"),
            Some("TextScreen { backlight: true }".into())
        );
        let catalog = found.catalog(&Sockets::base_hat());
        for (kind, action) in [
            ("mod:lcd:show", sends("show")),
            ("mod:lcd:clear", sends("clear")),
            ("mod:lcd_rgb:show", sends("show")),
            ("mod:lcd_rgb:color", sends("color")),
            ("mod:lcd_rgb:clear", sends("clear")),
        ] {
            assert_eq!(catalog[kind].pattern, action, "{kind}");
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
        let cant = BlockFault::CantDo {
            signal: "text".into(),
            action: "color".into(),
        };
        assert_eq!(fault(&read(screen)), in_block("color", cant));
        let lit = read(&screen.replace(
            r#"{ type = "text_screen" }"#,
            r#"{ type = "text_screen", backlight = true }"#,
        ));
        assert_eq!(lit.problems, []);
    }

    /// A module file for a stick of LEDs, as someone would write one for a part Zonk doesn't have.
    const STICK: &str = r#"
schema = 1
id = "lamp"
name = "LED stick"
sockets = "pwm"
icon = "strip"

[signals]
lights = { type = "led_strip", pin = 1, leds = 10 }

[[blocks]]
id = "set_led"
category = "lights"
text = "set stick {socket} LED {led} to red {red} green {green} blue {blue}"
use = "lights.set_led"

[[blocks]]
id = "set_all"
category = "lights"
text = "set all of stick {socket} to red {red} green {green} blue {blue}"
use = "lights.set_all"

[[blocks]]
id = "off"
category = "lights"
text = "turn stick {socket} off"
use = "lights.off"
"#;

    #[test]
    fn any_strip_of_leds_needs_only_a_module_file_with_its_count() {
        let found = read(STICK);
        assert_eq!(found.problems, []);
        assert_eq!(
            signal_of(&found, "lamp", "lights"),
            Some("LedStrip { wire: First, leds: 10 }".into())
        );
        let catalog = found.catalog(&Sockets::base_hat());
        assert_eq!(catalog["mod:lamp:set_led"].pattern, sends("set_led"));
        assert_eq!(catalog["mod:lamp:off"].sockets, ["PWM"]);
    }

    #[test]
    fn a_strip_needs_leds_the_pwm_socket_and_the_slots_its_blocks_use() {
        let none = STICK.replace("leds = 10", "leds = 0");
        let no_leds = Fault::NoLeds {
            signal: "lights".into(),
        };
        assert_eq!(fault(&read(&none)), no_leds);
        let digital = STICK.replace("sockets = \"pwm\"", "sockets = \"digital\"");
        let needs = Fault::SignalNeedsSockets {
            signal: "lights".into(),
            needs: SocketKind::Pwm,
        };
        assert_eq!(fault(&read(&digital)), needs);
        let no_led = STICK.replace("LED {led} to", "LED to");
        let missing = BlockFault::MissingSlot { name: "led".into() };
        assert_eq!(fault(&read(&no_led)), in_block("set_led", missing));
        assert!(
            fault(&read(&STICK.replace("leds = 10", "leds = 300")))
                .to_string()
                .contains("leds"),
            "more than 255 doesn't fit"
        );
    }

    #[test]
    fn a_signal_must_fit_the_kind_of_socket() {
        let analog = GOOD.replace("sockets = \"digital\"", "sockets = \"analog\"");
        let needs = |signal: &str| Fault::SignalNeedsSockets {
            signal: signal.into(),
            needs: SocketKind::Digital,
        };
        assert_eq!(fault(&read(&analog)), needs("bulb"));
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
        assert_eq!(fault(&read(level)), needs("moved"));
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
            signal_of(&found, "lamp", "switch"),
            Some("DigitalIn { wire: Second, pull: None, invert: false }".into())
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
        let found = Modules::read(&[], &Sockets::base_hat());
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
                ("led_strip", Some("strip")),
                ("pwm_output", Some("led")),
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
    fn a_bad_file_is_skipped_and_says_what_is_wrong() {
        let id = |id: &str| Fault::BadId { id: id.into() };
        let set = |fault| in_block("set", fault);
        let cant = |signal: &str, action: &str| {
            set(BlockFault::CantDo {
                signal: signal.into(),
                action: action.into(),
            })
        };
        let extra = |name: &str| set(BlockFault::ExtraSlot { name: name.into() });
        for (from, to, wanted) in [
            ("schema = 1", "schema = 2", Fault::WrongSchema { found: 2 }),
            ("\"lamp\"", "\"Lamp 1\"", id("Lamp 1")),
            ("\"lamp\"", "\"\"", id("")),
            (
                "\"lamp\"",
                "\"buzzer\"",
                Fault::IdTaken {
                    id: "buzzer".into(),
                },
            ),
            ("\"Lamp\"", "\" \"", Fault::EmptyName),
            ("[\"3.3V\"]", "[\"5V\"]", Fault::WrongVoltage),
            ("[\"3.3V\"]", "[]", Fault::WrongVoltage),
            (
                "works_at",
                "icon = \"lamp\"\nworks_at",
                Fault::UnknownIcon {
                    icon: "lamp".into(),
                },
            ),
            (
                "works_at",
                "icon = \"\"\nworks_at",
                Fault::UnknownIcon {
                    icon: String::new(),
                },
            ),
            (
                "pin = 1",
                "pin = 3",
                Fault::BadPin {
                    signal: "bulb".into(),
                    pin: 3,
                },
            ),
            ("pin = 2", "pin = 1", Fault::PinShared),
            ("bulb =", "Bulb =", id("Bulb")),
            ("\"set\"", "\"Set\"", id("Set")),
            (
                "\"lights\"",
                "\"magic\"",
                set(BlockFault::UnknownCategory {
                    category: "magic".into(),
                }),
            ),
            (
                "bulb.set",
                "bulb",
                set(BlockFault::BadUse {
                    uses: "bulb".into(),
                }),
            ),
            (
                "bulb.set",
                "horn.set",
                set(BlockFault::NoSignal {
                    signal: "horn".into(),
                }),
            ),
            ("bulb.set", "bulb.sing", cant("bulb", "sing")),
            ("bulb.set", "switch.set", cant("switch", "set")),
            (
                " {on_off}",
                "",
                set(BlockFault::MissingSlot {
                    name: "on_off".into(),
                }),
            ),
            ("{on_off}", "{on_off} {note}", extra("note")),
            ("{on_off}", "{socket}", extra("socket")),
            ("{on_off}", "{on_off", set(BlockFault::Unclosed)),
            ("{on_off}", "{on_off}}", set(BlockFault::Unclosed)),
            ("turn", "tu}rn", set(BlockFault::CloseFirst)),
        ] {
            assert!(GOOD.contains(from), "{from}");
            let found = read(&GOOD.replacen(from, to, 1));
            assert_eq!(found.modules.len(), BUILT_IN.len(), "{to}");
            assert_eq!(fault(&found), wanted, "{to}");
        }
    }

    #[test]
    fn a_file_that_doesnt_fit_the_format_says_what_the_reader_found() {
        for (from, to, said) in [
            ("schema = 1", "", "missing field `schema`"),
            ("\"digital\"", "\"round\"", "unknown variant `round`"),
            (
                "works_at",
                "default_socket = \"D16\"\nworks_at",
                "unknown field `default_socket`",
            ),
            ("works_at", "color = 1\nworks_at", "unknown field `color`"),
            ("works_at", "icon = 1\nworks_at", "invalid type"),
            ("digital_out", "laser", "unknown variant `laser`"),
        ] {
            assert!(GOOD.contains(from), "{from}");
            let found = read(&GOOD.replacen(from, to, 1));
            assert_eq!(found.modules.len(), BUILT_IN.len(), "{to}");
            let Fault::NotToml(text) = fault(&found) else {
                panic!("{to}: {:?}", found.problems);
            };
            assert!(text.contains(said), "{text}");
        }
    }

    #[test]
    fn a_part_that_needs_the_pis_timing_must_use_pin_1_of_the_pwm_socket() {
        for (file, signal) in [
            ("servo.toml", "arm"),
            ("pwm_output.toml", "pin"),
            ("led_strip.toml", "lights"),
        ] {
            let (_, text) = BUILT_IN
                .into_iter()
                .find(|(name, _)| *name == file)
                .unwrap();
            let (id, _) = file.split_once('.').unwrap();
            let own = text.replacen(&format!("id = \"{id}\""), "id = \"lamp\"", 1);
            assert_eq!(read(&own).problems, [], "{file}");
            let second = own.replacen(", pin = 1", ", pin = 2", 1);
            assert_ne!(second, own, "{file}");
            let found = read(&second);
            assert_eq!(found.modules.len(), BUILT_IN.len(), "{file}");
            let refused = fault(&found);
            assert_eq!(
                refused,
                Fault::OnlyFirstPin {
                    signal: signal.into()
                },
                "{file}"
            );
            assert_eq!(
                refused.to_string(),
                format!(
                    "signal {signal}: pin must be 1, because only pin 1 of the PWM socket can do \
                     this"
                )
            );
        }
    }

    #[test]
    fn two_blocks_cannot_share_an_id() {
        let (_, block) = GOOD.split_once("[[blocks]]").unwrap();
        let found = read(&format!("{GOOD}[[blocks]]{block}"));
        let twice = Fault::BlockTwice {
            kind: "mod:lamp:set".into(),
        };
        assert_eq!(fault(&found), twice);
    }

    #[test]
    fn a_driver_with_a_mistake_is_refused_with_every_module_file_that_uses_it() {
        let broken = Driver {
            commands: Cow::Owned(Vec::new()),
            ..drivers::driver("digital_out").unwrap().clone()
        };
        let drivers: Vec<&Driver> = DRIVERS
            .into_iter()
            .map(|driver| {
                if driver.kind == "digital_out" {
                    &broken
                } else {
                    driver
                }
            })
            .collect();
        let found = Modules::read_with(&drivers, &[], &Sockets::base_hat());
        let refused: Vec<(&str, &Fault)> = found
            .problems
            .iter()
            .map(|problem| (problem.file.as_str(), &problem.fault))
            .collect();
        let why = "digital_out set: there is no set command".to_owned();
        let fault = |signal: &str| Fault::BrokenDriver {
            signal: signal.into(),
            kind: "digital_out".into(),
            why: why.clone(),
        };
        assert_eq!(
            refused,
            [
                ("led_button.toml", &fault("light")),
                ("led.toml", &fault("light")),
                ("relay.toml", &fault("switch")),
            ]
        );
        let ids: Vec<&str> = found.modules.iter().map(Module::id).collect();
        assert!(ids.contains(&"buzzer") && !ids.contains(&"led"), "{ids:?}");
        // A second tone driver that offers nothing: if it were used, the buzzer's blocks would
        // be refused.
        let second = Driver {
            actions: Cow::Owned(Vec::new()),
            ..drivers::driver("tone").unwrap().clone()
        };
        let again = [DRIVERS.as_slice(), &[&second]].concat();
        let found = Modules::read_with(&again, &[], &Sockets::base_hat());
        assert_eq!(
            found.problems,
            [],
            "a second driver for a type is refused, and the first one is used"
        );
        let all = Modules::read(&[], &Sockets::base_hat());
        assert_eq!(found.modules.len(), all.modules.len());
    }

    /// A kind of part that no constant describes: every name and list is made here, as it would
    /// be for a part that a file describes after Zonk has started. It is wired like a light.
    fn glow_driver() -> Driver {
        use zonk_engine::{Choice, Do, Give, Input, InputKind, Param, Places, Type, Undo, Value};

        let owned = |text: &str| -> Cow<'static, str> { Cow::Owned(String::from(text)) };
        let choice = |id: &str, value: bool| Choice {
            shown: owned(id),
            id: owned(id),
            value: Value::Boolean(value),
        };
        let glow = Slot::Input(Input {
            name: owned("glow"),
            field: owned("GLOW"),
            kind: InputKind::Choice(Cow::Owned(vec![
                choice("bright", true),
                choice("dark", false),
            ])),
        });
        Driver {
            kind: owned("glow"),
            socket: SocketKind::Digital,
            readings: Cow::Owned(vec![Field {
                name: owned("on"),
                kind: Type::Boolean,
                shown: Cow::Owned(Vec::new()),
                range: None,
            }]),
            commands: Cow::Owned(vec![Command {
                name: owned("set"),
                takes: Cow::Owned(vec![Param {
                    kind: Type::Boolean,
                    range: None,
                    places: Places::Exact,
                }]),
                undo: Some(Undo {
                    command: owned("set"),
                    values: Cow::Owned(vec![Value::Boolean(false)]),
                }),
            }]),
            actions: Cow::Owned(vec![
                (
                    owned("set"),
                    Pattern::Do(Do {
                        command: owned("set"),
                    }),
                    Cow::Owned(vec![Slot::Socket, glow]),
                ),
                (
                    owned("is_on"),
                    Pattern::Give(Give {
                        field: 0,
                        gives: Type::Boolean,
                        places: Places::Exact,
                    }),
                    Cow::Owned(vec![Slot::Socket]),
                ),
            ]),
            standard: Cow::Owned(vec![drivers::StandardBlock {
                id: owned("glowing"),
                drawer: Drawer::Lights,
                text: owned("{part} is glowing {socket}"),
                action: owned("is_on"),
            }]),
            read: drivers::driver("digital_out").unwrap().read,
        }
    }

    const GLOW_STICK: &str = r#"
schema = 1
id = "glow_stick"
name = "Glow stick"
sockets = "digital"
standard = ["stick"]

[signals]
stick = { type = "glow", pin = 1 }

[[blocks]]
id = "glow"
category = "lights"
text = "make {socket} {glow}"
use = "stick.set"
"#;

    #[test]
    fn a_driver_made_while_zonk_runs_reads_module_files_and_runs_its_part() {
        let found = {
            let glow = glow_driver();
            let drivers = [DRIVERS.as_slice(), &[&glow]].concat();
            let file = ("glow_stick.toml".to_owned(), GLOW_STICK.to_owned());
            Modules::read_with(&drivers, &[file], &Sockets::base_hat())
            // The driver ends here. The modules keep their own copy of it.
        };
        assert_eq!(found.problems, []);
        let all = Modules::read(&[], &Sockets::base_hat());
        assert_eq!(found.modules.len(), all.modules.len() + 1);

        let stick = found
            .modules
            .iter()
            .find(|module| module.id == "glow_stick");
        let kinds: Vec<&str> = stick
            .unwrap()
            .blocks
            .iter()
            .map(|block| block.kind.as_str())
            .collect();
        assert_eq!(kinds, ["mod:glow_stick:glowing", "mod:glow_stick:glow"]);

        // Its blocks are in the catalog with what the driver declared.
        let made = glow_driver();
        let catalog = found.catalog(&Sockets::base_hat());
        let glow = &catalog["mod:glow_stick:glow"];
        assert_eq!(glow.pattern, sends("set"));
        assert_eq!(glow.commands, made.commands);
        assert_eq!(glow.readings, made.readings);
        assert_eq!(glow.slots, made.actions[0].2);
        assert_eq!(glow.slots[1].name(), "glow");
        let glowing = &catalog["mod:glow_stick:glowing"];
        assert_eq!(glowing.pattern, made.actions[1].1);
        assert_eq!(glowing.slots.as_ref(), [Slot::Socket]);

        // Its part connects and does every command the driver declared.
        let (driver, signal) = found.signal("glow_stick", "stick").unwrap();
        assert_eq!(driver.kind, "glow");
        let board = zonk_board::MemoryBoard::new();
        let place = zonk_board::Place::new("D5".parse().unwrap(), signal.wire());
        let mut part = signal.connect(&board, &place, "D5".into()).unwrap();
        assert_eq!(drivers::check_part(driver, &mut *part), Ok(()));
        let on =
            zonk_engine::Act::new(String::from("set"), vec![zonk_engine::Value::Boolean(true)]);
        part.act(on).unwrap();
        assert_eq!(board.told().last().map(String::as_str), Some("D5 on"));
    }

    #[test]
    fn a_driver_made_while_zonk_runs_is_checked_like_any_other() {
        let mut glow = glow_driver();
        glow.commands = Cow::Owned(Vec::new());
        let drivers = [DRIVERS.as_slice(), &[&glow]].concat();
        let file = ("glow_stick.toml".to_owned(), GLOW_STICK.to_owned());
        let found = Modules::read_with(&drivers, &[file], &Sockets::base_hat());
        assert_eq!(
            found.problems,
            [ModuleError {
                file: "glow_stick.toml".into(),
                fault: Fault::BrokenDriver {
                    signal: "stick".into(),
                    kind: "glow".into(),
                    why: "glow set: there is no set command".into(),
                },
            }]
        );
    }

    /// The words of each block of the only module read, by block type.
    fn words(found: &Modules) -> Vec<(String, String)> {
        assert_eq!(found.problems, []);
        let module = found
            .modules
            .iter()
            .find(|module| module.id == "dial")
            .unwrap();
        module
            .blocks
            .iter()
            .map(|block| {
                let text = block.parts.iter().map(|part| match part {
                    Piece::Words(words) => words.clone(),
                    Piece::Slot(slot) => format!("{{{}}}", slot.name()),
                });
                (block.kind.clone(), text.collect())
            })
            .collect()
    }

    #[test]
    fn a_module_takes_its_driver_s_standard_blocks_and_can_reword_one() {
        let dial = |rest: &str| {
            let text = format!(
                "schema = 1\nid = \"dial\"\nname = \"dial\"\nsockets = \"analog\"\n{rest}\n\
                 [signals]\nturn = {{ type = \"analog\", pin = 1 }}\n"
            );
            Modules::read(&[("dial.toml".into(), text)], &Sockets::base_hat())
        };
        let pair = |kind: &str, text: &str| (format!("mod:dial:{kind}"), text.to_owned());
        assert_eq!(
            words(&dial("standard = [\"turn\"]")),
            [
                pair("when_level", "when turn level {socket} {compare} {limit}"),
                pair("level", "turn level {socket}"),
            ],
            "the standard blocks, named after the signal"
        );
        let reworded = r#"
schema = 1
id = "dial"
name = "dial"
sockets = "analog"
standard = ["turn"]

[signals]
turn = { type = "analog", pin = 1 }

[[blocks]]
id = "position"
category = "sensors"
text = "dial {socket} position"
use = "turn.level"

[[blocks]]
id = "again"
category = "sensors"
text = "dial {socket} again"
use = "turn.level"
"#;
        let found = Modules::read(
            &[("dial.toml".into(), reworded.into())],
            &Sockets::base_hat(),
        );
        assert_eq!(
            words(&found),
            [
                pair("when_level", "when turn level {socket} {compare} {limit}"),
                pair("position", "dial {socket} position"),
                pair("again", "dial {socket} again"),
            ],
            "a block of the file's own that uses a standard block's action takes its place, once"
        );
        let refused = |top: &str| {
            let text = GOOD.replace("[signals]", &format!("{top}\n[signals]"));
            fault(&read(&text))
        };
        assert_eq!(
            refused("standard = [\"lamp\"]"),
            Fault::UnknownStandard {
                signal: "lamp".into()
            }
        );
        assert_eq!(
            refused("standard = [\"bulb\"]"),
            Fault::NoStandard {
                signal: "bulb".into(),
                kind: "digital_out".into(),
            }
        );
        let (no_blocks, _) = GOOD.split_once("[[blocks]]").unwrap();
        assert_eq!(fault(&read(no_blocks)), Fault::NoBlocks);
    }

    #[test]
    fn a_standard_block_the_signal_cannot_do_is_left_out() {
        use zonk_engine::Drawer;

        use crate::drivers::StandardBlock;

        let block = |id: &str, text: &str| StandardBlock {
            id: Cow::Owned(id.to_owned()),
            drawer: Drawer::Screen,
            text: Cow::Owned(text.to_owned()),
            action: Cow::Owned(id.to_owned()),
        };
        let screen = Driver {
            standard: Cow::Owned(vec![
                block("clear", "clear {part} {socket}"),
                block("color", "{part} {socket} color {red} {green} {blue}"),
            ]),
            ..drivers::driver("text_screen").unwrap().clone()
        };
        let drivers: Vec<&Driver> = DRIVERS
            .into_iter()
            .map(|driver| {
                if driver.kind == "text_screen" {
                    &screen
                } else {
                    driver
                }
            })
            .collect();
        let dial = |backlight: bool| {
            let text = format!(
                "schema = 1\nid = \"dial\"\nname = \"dial\"\nsockets = \"i2c\"\n\
                 standard = [\"screen\"]\n\n[signals]\n\
                 screen = {{ type = \"text_screen\", backlight = {backlight} }}\n"
            );
            Modules::read_with(
                &drivers,
                &[("dial.toml".into(), text)],
                &Sockets::base_hat(),
            )
        };
        let kinds = |found: &Modules| -> Vec<String> {
            words(found).into_iter().map(|(kind, _)| kind).collect()
        };
        assert_eq!(kinds(&dial(true)), ["mod:dial:clear", "mod:dial:color"]);
        assert_eq!(kinds(&dial(false)), ["mod:dial:clear"]);
    }

    #[test]
    fn a_typing_mistake_names_the_line() {
        let found = read(&GOOD.replacen("name = ", "name ", 1));
        let Fault::NotToml(said) = fault(&found) else {
            panic!("{:?}", found.problems);
        };
        assert!(said.contains("line 4"), "{said}");
    }
}
