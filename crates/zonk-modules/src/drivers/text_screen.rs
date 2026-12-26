//! A screen that shows lines of text, on the I2C bus, whose light may change color.

use std::borrow::Cow::Borrowed;

use serde::Deserialize;
use zonk_board::{Board, HardwareError, Place, Screen, ScreenSettings, SocketKind, Wire};
use zonk_engine::{
    Act, Choice, Command, Do, Input, InputKind, Param, Pattern, Places, Slot, Type, Undo, Value,
};
use zonk_errors::ZonkError;

use super::{BLUE, COLOR_PART, Driver, GREEN, Part, RED, Signal, settings, wrong_part};
use crate::error::Fault;

/// Which line of the screen.
const LINE: Slot = Slot::Input(Input {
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
/// What to show, which can be a value of any type.
const TEXT: Slot = Slot::Input(Input {
    name: Borrowed("text"),
    field: Borrowed("TEXT"),
    kind: InputKind::Text {
        start: Borrowed("hello"),
    },
});

pub(crate) const DRIVER: Driver = Driver {
    kind: Borrowed("text_screen"),
    socket: SocketKind::I2c,
    readings: Borrowed(&[]),
    commands: Borrowed(&[
        Command {
            name: Borrowed("show"),
            // The line, counted from 1, and the text.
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
    ]),
    actions: Borrowed(&[
        (
            Borrowed("show"),
            Pattern::Do(Do {
                command: Borrowed("show"),
            }),
            Borrowed(&[Slot::Socket, LINE, TEXT]),
        ),
        (
            Borrowed("clear"),
            Pattern::Do(Do {
                command: Borrowed("clear"),
            }),
            Borrowed(&[Slot::Socket]),
        ),
        (
            Borrowed("color"),
            Pattern::Do(Do {
                command: Borrowed("color"),
            }),
            Borrowed(&[Slot::Socket, RED, GREEN, BLUE]),
        ),
    ]),
    standard: Borrowed(&[]),
    read,
};

/// What clears it, and turns a color backlight off.
const CLEAR: Option<Undo> = Some(Undo {
    command: Borrowed("clear"),
    values: Borrowed(&[]),
});

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    backlight: bool,
}

#[derive(Debug)]
struct TextScreen {
    /// Whether its light can change color.
    backlight: bool,
}

fn read(name: &str, table: toml::Table) -> Result<Box<dyn Signal>, Fault> {
    let file: File = settings(name, table)?;
    Ok(Box::new(TextScreen {
        backlight: file.backlight,
    }))
}

impl Signal for TextScreen {
    fn wire(&self) -> Wire {
        Wire::First
    }

    /// Only a screen with a backlight can change color.
    fn can(&self, action: &str) -> bool {
        action != "color" || self.backlight
    }

    fn connect(
        &self,
        board: &dyn Board,
        place: &Place,
        socket: String,
    ) -> Result<Box<dyn Part>, HardwareError> {
        let settings = ScreenSettings {
            backlight: self.backlight,
        };
        Ok(Box::new(Connected {
            screen: board.screen(place, settings)?,
            socket,
        }))
    }
}

struct Connected {
    screen: Box<dyn Screen>,
    socket: String,
}

impl Part for Connected {
    fn socket(&self) -> &str {
        &self.socket
    }

    fn act(&mut self, act: Act) -> Result<(), ZonkError> {
        match &*act.command {
            "show" => self.screen.show(act.byte(0)?, act.text(1)?),
            "color" => {
                let [red, green, blue] = act.color(0)?;
                Ok(self.screen.color(red, green, blue)?)
            }
            "clear" => Ok(self.screen.clear()?),
            _ => Err(wrong_part(&self.socket)),
        }
    }

    fn make_safe(&mut self) -> Result<(), HardwareError> {
        self.screen.clear()
    }
}

#[cfg(test)]
mod tests {
    use zonk_board::MemoryBoard;

    use super::*;
    use crate::drivers::{
        testing::{connect, numbers, set},
        wrong_part,
    };

    #[test]
    fn a_screen_shows_text_sets_its_color_and_clears_when_made_safe() {
        let board = MemoryBoard::new();
        let mut plain = connect(&board, "I2C", "type = \"text_screen\"");
        let hello = Act::new(
            "show",
            vec![
                zonk_engine::Value::number(2.0),
                zonk_engine::Value::String("hello".into()),
            ],
        );
        plain.act(hello).unwrap();
        assert_eq!(
            plain.act(numbers("color", &[1.0, 2.0, 3.0])),
            Err(HardwareError::NoBacklight {
                socket: "I2C".into()
            }
            .into())
        );
        assert_eq!(plain.read(), Err(wrong_part("I2C")));
        assert!(!plain.is_sensor());
        plain.make_safe().unwrap();
        drop(plain);
        let mut colored = connect(&board, "I2C", "type = \"text_screen\"\nbacklight = true");
        colored.act(numbers("color", &[1.0, 2.0, 3.0])).unwrap();
        colored.act(numbers("clear", &[])).unwrap();
        assert_eq!(colored.act(set(true)), Err(wrong_part("I2C")));
        assert_eq!(
            board.told(),
            [
                "I2C line 2 hello",
                "I2C clear",
                "I2C color 1 2 3",
                "I2C clear"
            ]
        );
    }

    #[test]
    fn only_a_screen_with_a_backlight_offers_a_color_block() {
        let read = |text: &str| read("text", toml::from_str(text).unwrap()).unwrap();
        let (plain, colored) = (read(""), read("backlight = true"));
        assert!(plain.can("show") && plain.can("clear") && !plain.can("color"));
        assert!(colored.can("show") && colored.can("clear") && colored.can("color"));
        assert!(DRIVER.action(&*plain, "color").is_none());
        assert_eq!(
            DRIVER.action(&*colored, "color").map(|(action, _)| action),
            Some(&Pattern::Do(Do {
                command: Borrowed("color")
            }))
        );
        assert_eq!(colored.wire(), Wire::First, "it is found by its address");
    }
}
