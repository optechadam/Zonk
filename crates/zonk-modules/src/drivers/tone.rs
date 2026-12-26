//! A buzzer, which plays a pitch until it is told to be quiet.

use std::borrow::Cow::Borrowed;

use zonk_board::{Board, HIGHEST_HZ, HardwareError, LOWEST_HZ, Place, SocketKind, Tone};
use zonk_engine::{
    Act, Command, Do, ForATime, Morse, Param, Past, Pattern, Places, Range, Slot, Tune, Type, Undo,
    Value,
};
use zonk_errors::ZonkError;

use super::{Driver, Part, number_input, one_pin, wrong_part};

/// A pitch in hertz, starting at the A above middle C.
const HZ: Slot = number_input("hz", "HZ", 440.0);

pub(crate) const DRIVER: Driver = Driver {
    kind: Borrowed("tone"),
    socket: SocketKind::Digital,
    readings: Borrowed(&[]),
    commands: Borrowed(&[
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
    ]),
    actions: Borrowed(&[
        (
            Borrowed("play"),
            Pattern::ForATime(ForATime {
                command: Borrowed("tone"),
            }),
            Borrowed(&[Slot::Note, Slot::Seconds, Slot::Socket]),
        ),
        (
            Borrowed("start"),
            Pattern::Do(Do {
                command: Borrowed("tone"),
            }),
            Borrowed(&[Slot::Socket, HZ]),
        ),
        (
            Borrowed("stop"),
            Pattern::Do(Do {
                command: Borrowed("quiet"),
            }),
            Borrowed(&[Slot::Socket]),
        ),
        (
            Borrowed("tune"),
            Pattern::Tune(Tune {
                command: Borrowed("tone"),
            }),
            Borrowed(&[Slot::Tune, Slot::Socket]),
        ),
        (
            Borrowed("morse"),
            Pattern::Morse(Morse {
                command: Borrowed("tone"),
                // The pitch of Morse code.
                values: Borrowed(&[Value::Number(600.0)]),
            }),
            Borrowed(&[Slot::Code, Slot::Socket]),
        ),
    ]),
    standard: Borrowed(&[]),
    read: |name, table| one_pin("Buzzer", name, table, connect),
};

/// What makes it quiet again.
const QUIET: Option<Undo> = Some(Undo {
    command: Borrowed("quiet"),
    values: Borrowed(&[]),
});

/// Connects it to the board, at this place, called `socket` in messages.
fn connect(
    board: &dyn Board,
    place: &Place,
    socket: String,
) -> Result<Box<dyn Part>, HardwareError> {
    Ok(Box::new(Connected {
        tone: board.tone(place)?,
        socket,
    }))
}

struct Connected {
    tone: Box<dyn Tone>,
    socket: String,
}

impl Part for Connected {
    fn socket(&self) -> &str {
        &self.socket
    }

    fn act(&mut self, act: Act) -> Result<(), ZonkError> {
        match &*act.command {
            "tone" => Ok(self.tone.start(act.number(0)?)?),
            "quiet" => Ok(self.tone.quiet()?),
            _ => Err(wrong_part(&self.socket)),
        }
    }

    /// Stops it for good, which is more than being quiet between notes.
    fn make_safe(&mut self) -> Result<(), HardwareError> {
        self.tone.stop()
    }
}

#[cfg(test)]
mod tests {
    use zonk_board::MemoryBoard;

    use crate::drivers::{
        testing::{connect, numbers, set},
        wrong_part,
    };

    #[test]
    fn it_plays_is_quiet_between_notes_and_stops_when_made_safe() {
        let board = MemoryBoard::new();
        let mut buzzer = connect(&board, "D5", "type = \"tone\"\npin = 1");
        buzzer.act(numbers("tone", &[440.0])).unwrap();
        buzzer.act(numbers("quiet", &[])).unwrap();
        assert_eq!(buzzer.read(), Err(wrong_part("D5")));
        assert!(!buzzer.is_sensor());
        assert_eq!(buzzer.act(set(true)), Err(wrong_part("D5")));
        buzzer.make_safe().unwrap();
        assert_eq!(board.told(), ["D5 440", "D5 quiet", "D5 stopped"]);
    }
}
