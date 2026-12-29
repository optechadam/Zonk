//! What can be wrong with a module file, for whoever wrote it.

use std::fmt;

use thiserror::Error;
use zonk_engine::Drawer;
use zonk_errors::{Kind, Problem};

use crate::{PART_ICONS, SocketKind, file::BOARD_VOLTAGE, file::SCHEMA};

/// A module file that was skipped, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleError {
    /// The file's name.
    pub file: String,
    /// What to fix.
    pub fault: Fault,
}

impl fmt::Display for ModuleError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let detail = self.fault.to_string();
        write!(
            formatter,
            "bad_module file={:?} detail={detail:?}",
            self.file
        )
    }
}

impl std::error::Error for ModuleError {}

impl Problem for ModuleError {
    fn code(&self) -> &'static str {
        "bad_module"
    }

    fn message(&self) -> String {
        format!(
            "I can't read the module file {}. Ask your teacher to check it.",
            self.file
        )
    }

    fn kind(&self) -> Kind {
        Kind::PiFailed
    }
}

/// What is wrong in a module file. The text says what to fix, for whoever wrote it.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum Fault {
    /// The file or folder couldn't be read, with what the system said.
    #[error("{0}")]
    Unreadable(String),
    /// The file isn't TOML of the right shape, with what the reader said.
    #[error("{0}")]
    NotToml(String),
    /// The file is for another version of the format.
    #[error("schema must be {SCHEMA}, not {found}")]
    WrongSchema {
        /// The schema it names.
        found: u32,
    },
    /// An ID has more than small letters, digits and _, or is empty.
    #[error("\"{id}\" must use only small letters, digits and _")]
    BadId {
        /// The ID.
        id: String,
    },
    /// Another module, read earlier, has the same ID.
    #[error("another module already has the id {id}")]
    IdTaken {
        /// The ID.
        id: String,
    },
    /// The name is empty.
    #[error("name is empty")]
    EmptyName,
    /// The icon isn't one of Zonk's part icons.
    #[error("icon must be one of {}", PART_ICONS.join(", "))]
    UnknownIcon {
        /// The icon named.
        icon: String,
    },
    /// The part doesn't say it works at what the sockets supply.
    #[error("works_at must include \"{BOARD_VOLTAGE}\", which is what the sockets supply")]
    WrongVoltage,
    /// The board has no socket of the module's kind.
    #[error("this board has no {} sockets", kind.word())]
    NoSockets {
        /// The kind it needs.
        kind: SocketKind,
    },
    /// A signal uses a pin a socket doesn't have.
    #[error("signal {signal}: pin must be 1 or 2, not {pin}")]
    BadPin {
        /// The signal's name.
        signal: String,
        /// The pin it names.
        pin: u8,
    },
    /// A signal that needs the Pi's own timing, such as a servo, uses the PWM socket's second
    /// pin, which has none.
    #[error("signal {signal}: pin must be 1, because only pin 1 of the PWM socket can do this")]
    OnlyFirstPin {
        /// The signal's name.
        signal: String,
    },
    /// A signal needs another kind of socket than the module's.
    #[error("signal {signal} needs sockets = \"{}\"", needs.word())]
    SignalNeedsSockets {
        /// The signal's name.
        signal: String,
        /// The kind it needs.
        needs: SocketKind,
    },
    /// Two signals use the same pin.
    #[error("two signals use the same pin")]
    PinShared,
    /// A signal's `type` has a driver with a mistake, so Zonk refused it.
    #[error("signal {signal}: Zonk can't use type {kind}, because its driver has a mistake: {why}")]
    BrokenDriver {
        /// The signal's name.
        signal: String,
        /// Its `type`.
        kind: String,
        /// What the driver check found.
        why: String,
    },
    /// A strip says it has no LEDs.
    #[error("signal {signal}: leds must be at least 1")]
    NoLeds {
        /// The signal's name.
        signal: String,
    },
    /// A block has a mistake.
    #[error("block {block}: {fault}")]
    Block {
        /// The block's ID.
        block: String,
        /// What is wrong with it.
        fault: BlockFault,
    },
    /// `standard` names a signal the file doesn't have.
    #[error("standard names {signal}, but there is no signal called {signal}")]
    UnknownStandard {
        /// The name in `standard`.
        signal: String,
    },
    /// `standard` names a signal whose type has no standard blocks.
    #[error("standard names {signal}, but type {kind} has no standard blocks")]
    NoStandard {
        /// The signal's name.
        signal: String,
        /// Its `type`.
        kind: String,
    },
    /// The file has no blocks of its own and takes no standard ones.
    #[error("the module has no blocks: add [[blocks]], or standard = [\"signal\"]")]
    NoBlocks,
    /// Two blocks have the same ID.
    #[error("two blocks are called {kind}")]
    BlockTwice {
        /// The block type they share.
        kind: String,
    },
}

/// What is wrong with one block in a module file.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BlockFault {
    /// `use` isn't a signal and an action.
    #[error("use must look like \"signal.action\", not \"{uses}\"")]
    BadUse {
        /// What it says.
        uses: String,
    },
    /// `use` names a signal the module doesn't have.
    #[error("there is no signal called {signal}")]
    NoSignal {
        /// The signal named.
        signal: String,
    },
    /// The signal can't do the action.
    #[error("{signal} can't do \"{action}\"")]
    CantDo {
        /// The signal's name.
        signal: String,
        /// The action named.
        action: String,
    },
    /// The category isn't a drawer that holds modules' blocks.
    #[error("category must be one of {}", module_drawers())]
    UnknownCategory {
        /// The category named.
        category: String,
    },
    /// The text has a slot the block doesn't need, or has one twice.
    #[error("the slot {{{name}}} isn't needed, or is there twice")]
    ExtraSlot {
        /// The slot's name.
        name: String,
    },
    /// The text is missing a slot the block needs.
    #[error("the text needs the slot {{{name}}}")]
    MissingSlot {
        /// The slot's name.
        name: String,
    },
    /// The text has a } before any {.
    #[error("the text has a }} without a {{")]
    CloseFirst,
    /// A { in the text has no } after it, or two.
    #[error("each {{ in the text needs one }}")]
    Unclosed,
}

/// The drawers that hold modules' blocks, by ID.
fn module_drawers() -> String {
    let drawers = Drawer::ALL
        .into_iter()
        .filter(|drawer| drawer.holds_modules());
    drawers.map(Drawer::id).collect::<Vec<_>>().join(", ")
}

/// Every error of this area, for the tests that check them all. A module file has one error,
/// whatever is wrong in it.
#[cfg(any(test, feature = "test-fixtures"))]
#[must_use]
pub fn every_error() -> Vec<ModuleError> {
    vec![ModuleError {
        file: "lamp.toml".into(),
        fault: Fault::EmptyName,
    }]
}

#[cfg(test)]
mod tests {
    use zonk_errors::{ZonkError, testing::check_every};

    use super::*;

    fn bad(fault: Fault) -> ModuleError {
        ModuleError {
            file: "lamp.toml".into(),
            fault,
        }
    }

    #[test]
    fn a_bad_module_has_a_short_plain_message_and_the_fault_in_the_log() {
        let errors: Vec<ZonkError> = every_error().into_iter().map(ZonkError::from).collect();
        check_every(&errors, &[]);
        let error = ZonkError::from(bad(Fault::EmptyName));
        assert_eq!(errors, std::slice::from_ref(&error));
        assert_eq!(
            error.message(),
            "I can't read the module file lamp.toml. Ask your teacher to check it."
        );
        assert_eq!(
            error.to_string(),
            r#"bad_module file="lamp.toml" detail="name is empty""#
        );
        assert_eq!(error.kind(), Kind::PiFailed);
        assert!(std::error::Error::source(&error).is_none());
    }

    #[test]
    fn each_fault_says_what_to_fix_in_the_files_own_words() {
        let block = |fault| Fault::Block {
            block: "set".into(),
            fault,
        };
        for (fault, text) in [
            (Fault::Unreadable("denied".into()), "denied"),
            (Fault::NotToml("line 4".into()), "line 4"),
            (Fault::WrongSchema { found: 2 }, "schema must be 1, not 2"),
            (
                Fault::BadId { id: "Lamp".into() },
                "\"Lamp\" must use only small letters, digits and _",
            ),
            (
                Fault::IdTaken {
                    id: "buzzer".into(),
                },
                "another module already has the id buzzer",
            ),
            (Fault::EmptyName, "name is empty"),
            (
                Fault::UnknownIcon {
                    icon: "lamp".into(),
                },
                "icon must be one of button, led, buzzer, distance, knob, light, moisture, \
                 motion, sound, touch, temperature, relay, servo, strip, lcd, color_lcd, \
                 digital, analog",
            ),
            (
                Fault::WrongVoltage,
                "works_at must include \"3.3V\", which is what the sockets supply",
            ),
            (
                Fault::NoSockets {
                    kind: SocketKind::Digital,
                },
                "this board has no digital sockets",
            ),
            (
                Fault::BadPin {
                    signal: "bulb".into(),
                    pin: 3,
                },
                "signal bulb: pin must be 1 or 2, not 3",
            ),
            (
                Fault::OnlyFirstPin {
                    signal: "arm".into(),
                },
                "signal arm: pin must be 1, because only pin 1 of the PWM socket can do this",
            ),
            (
                Fault::SignalNeedsSockets {
                    signal: "moved".into(),
                    needs: SocketKind::Digital,
                },
                "signal moved needs sockets = \"digital\"",
            ),
            (Fault::PinShared, "two signals use the same pin"),
            (
                Fault::BrokenDriver {
                    signal: "bulb".into(),
                    kind: "dimmer".into(),
                    why: "dimmer glow: there is no glow command".into(),
                },
                "signal bulb: Zonk can't use type dimmer, because its driver has a mistake: \
                 dimmer glow: there is no glow command",
            ),
            (
                Fault::NoLeds {
                    signal: "lights".into(),
                },
                "signal lights: leds must be at least 1",
            ),
            (
                Fault::UnknownStandard {
                    signal: "lamp".into(),
                },
                "standard names lamp, but there is no signal called lamp",
            ),
            (
                Fault::NoStandard {
                    signal: "bulb".into(),
                    kind: "digital_out".into(),
                },
                "standard names bulb, but type digital_out has no standard blocks",
            ),
            (
                Fault::NoBlocks,
                "the module has no blocks: add [[blocks]], or standard = [\"signal\"]",
            ),
            (
                Fault::BlockTwice {
                    kind: "mod:lamp:set".into(),
                },
                "two blocks are called mod:lamp:set",
            ),
            (
                block(BlockFault::BadUse {
                    uses: "bulb".into(),
                }),
                "block set: use must look like \"signal.action\", not \"bulb\"",
            ),
            (
                block(BlockFault::NoSignal {
                    signal: "horn".into(),
                }),
                "block set: there is no signal called horn",
            ),
            (
                block(BlockFault::CantDo {
                    signal: "bulb".into(),
                    action: "sing".into(),
                }),
                "block set: bulb can't do \"sing\"",
            ),
            (
                block(BlockFault::UnknownCategory {
                    category: "magic".into(),
                }),
                "block set: category must be one of events, lights, sound, sensors, motion, screen",
            ),
            (
                block(BlockFault::ExtraSlot {
                    name: "note".into(),
                }),
                "block set: the slot {note} isn't needed, or is there twice",
            ),
            (
                block(BlockFault::MissingSlot {
                    name: "on_off".into(),
                }),
                "block set: the text needs the slot {on_off}",
            ),
            (
                block(BlockFault::CloseFirst),
                "block set: the text has a } without a {",
            ),
            (
                block(BlockFault::Unclosed),
                "block set: each { in the text needs one }",
            ),
        ] {
            assert_eq!(fault.to_string(), text);
        }
    }
}
