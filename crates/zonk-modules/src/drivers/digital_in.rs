//! Something that reads on or off, such as a button, a touch sensor or a motion sensor.

use std::borrow::Cow::Borrowed;

use serde::Deserialize;
use zonk_board::{Board, HardwareError, Input, InputSettings, Place, Pull, SocketKind, Wire};
use zonk_engine::{Act, Field, Give, Pattern, Places, Reading, Slot, Type, Watch, When};
use zonk_errors::ZonkError;

use super::{Driver, Part, Signal, settings, wire, wrong_part};
use crate::error::Fault;

pub(crate) const DRIVER: Driver = Driver {
    kind: Borrowed("digital_in"),
    socket: SocketKind::Digital,
    readings: Borrowed(&[Field {
        name: Borrowed("on"),
        kind: Type::Boolean,
        shown: Borrowed(&[]),
        range: None,
    }]),
    commands: Borrowed(&[]),
    actions: Borrowed(&[
        (
            Borrowed("is_on"),
            Pattern::Give(Give {
                field: 0,
                gives: Type::Boolean,
                places: Places::Exact,
            }),
            Borrowed(&[Slot::Socket]),
        ),
        (
            Borrowed("turned_on"),
            Pattern::When(When {
                field: 0,
                watch: Watch::TurnsTrue,
            }),
            Borrowed(&[Slot::Socket]),
        ),
    ]),
    standard: Borrowed(&[]),
    read,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    pin: u8,
    #[serde(default)]
    pull: PullFile,
    #[serde(default)]
    invert: bool,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum PullFile {
    Up,
    Down,
    #[default]
    None,
}

#[derive(Debug)]
struct DigitalIn {
    wire: Wire,
    /// What it reads when nothing drives it.
    pull: Pull,
    /// Whether low means on.
    invert: bool,
}

fn read(name: &str, table: toml::Table) -> Result<Box<dyn Signal>, Fault> {
    let file: File = settings(name, table)?;
    Ok(Box::new(DigitalIn {
        wire: wire(name, file.pin)?,
        pull: match file.pull {
            PullFile::Up => Pull::Up,
            PullFile::Down => Pull::Down,
            PullFile::None => Pull::None,
        },
        invert: file.invert,
    }))
}

impl Signal for DigitalIn {
    fn wire(&self) -> Wire {
        self.wire
    }

    fn connect(
        &self,
        board: &dyn Board,
        place: &Place,
        socket: String,
    ) -> Result<Box<dyn Part>, HardwareError> {
        let settings = InputSettings {
            pull: self.pull,
            invert: self.invert,
        };
        Ok(Box::new(Connected {
            input: board.input(place, settings)?,
            socket,
        }))
    }
}

struct Connected {
    input: Box<dyn Input>,
    socket: String,
}

impl Part for Connected {
    fn socket(&self) -> &str {
        &self.socket
    }

    fn act(&mut self, _act: Act) -> Result<(), ZonkError> {
        Err(wrong_part(&self.socket))
    }

    fn read(&mut self) -> Result<Reading, ZonkError> {
        Ok(Reading::truth(self.input.is_on()?))
    }

    fn is_sensor(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use zonk_board::MemoryBoard;

    use super::*;
    use crate::drivers::testing::{connect, set};

    #[test]
    fn it_reads_whether_it_is_on_and_can_be_told_nothing() {
        let board = MemoryBoard::new();
        let signal = "type = \"digital_in\"\npin = 2\npull = \"up\"\ninvert = true";
        let mut button = connect(&board, "D16", signal);
        assert!(button.is_sensor());
        assert_eq!(button.read(), Ok(Reading::truth(false)));
        board.press("D16", true);
        assert_eq!(button.read(), Ok(Reading::truth(true)));
        assert_eq!(button.act(set(true)), Err(wrong_part("D16")));
        button.make_safe().unwrap();
        assert_eq!(board.told(), Vec::<String>::new());
    }

    #[test]
    fn its_pull_is_none_unless_the_file_says_and_it_reads_high_as_on_unless_inverted() {
        let read = |text: &str| {
            format!(
                "{:?}",
                read("button", toml::from_str(text).unwrap()).unwrap()
            )
        };
        assert_eq!(
            read("pin = 1"),
            "DigitalIn { wire: First, pull: None, invert: false }"
        );
        assert_eq!(
            read("pin = 2\npull = \"down\""),
            "DigitalIn { wire: Second, pull: Down, invert: false }"
        );
        assert_eq!(
            read("pin = 1\npull = \"up\"\ninvert = true"),
            "DigitalIn { wire: First, pull: Up, invert: true }"
        );
        let Err(Fault::NotToml(said)) = super::read(
            "button",
            toml::from_str("pin = 1\npull = \"sideways\"").unwrap(),
        ) else {
            panic!("a pull that isn't up, down or none is refused");
        };
        assert!(said.contains("unknown variant `sideways`"), "{said}");
    }
}
