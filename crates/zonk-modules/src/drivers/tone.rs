//! A buzzer, which plays a pitch until it is told to be quiet.

use serde::Deserialize;
use zonk_board::{Board, HIGHEST_HZ, HardwareError, LOWEST_HZ, Place, SocketKind, Tone, Wire};
use zonk_engine::{
    Act, Command, Do, ForATime, Morse, Param, Past, Pattern, Places, Range, Slot, Tune, Type, Undo,
    Value,
};
use zonk_errors::ZonkError;

use super::{Driver, Part, Signal, number_input, settings, wire, wrong_part};
use crate::error::Fault;

/// A pitch in hertz, starting at the A above middle C.
const HZ: Slot = number_input("hz", "HZ", 440.0);

pub(crate) const DRIVER: Driver = Driver {
    kind: "tone",
    socket: SocketKind::Digital,
    readings: &[],
    commands: &[
        Command {
            name: "tone",
            takes: &[Param {
                kind: Type::Number,
                range: Some(Range {
                    least: LOWEST_HZ,
                    most: HIGHEST_HZ,
                    past: Past::Quietly,
                }),
                places: Places::Exact,
            }],
            undo: QUIET,
        },
        Command {
            name: "quiet",
            takes: &[],
            undo: QUIET,
        },
    ],
    actions: &[
        (
            "play",
            Pattern::ForATime(ForATime { command: "tone" }),
            &[Slot::Note, Slot::Seconds, Slot::Socket],
        ),
        (
            "start",
            Pattern::Do(Do { command: "tone" }),
            &[Slot::Socket, HZ],
        ),
        (
            "stop",
            Pattern::Do(Do { command: "quiet" }),
            &[Slot::Socket],
        ),
        (
            "tune",
            Pattern::Tune(Tune { command: "tone" }),
            &[Slot::Tune, Slot::Socket],
        ),
        (
            "morse",
            Pattern::Morse(Morse {
                command: "tone",
                // The pitch of Morse code.
                values: &[Value::Number(600.0)],
            }),
            &[Slot::Code, Slot::Socket],
        ),
    ],
    standard: &[],
    read,
};

/// What makes it quiet again.
const QUIET: Option<Undo> = Some(Undo {
    command: "quiet",
    values: &[],
});

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    pin: u8,
}

#[derive(Debug)]
struct Buzzer {
    wire: Wire,
}

fn read(name: &str, table: toml::Table) -> Result<Box<dyn Signal>, Fault> {
    let file: File = settings(name, table)?;
    Ok(Box::new(Buzzer {
        wire: wire(name, file.pin)?,
    }))
}

impl Signal for Buzzer {
    fn wire(&self) -> Wire {
        self.wire
    }

    fn connect(
        &self,
        board: &dyn Board,
        place: &Place,
        socket: String,
    ) -> Result<Box<dyn Part>, HardwareError> {
        Ok(Box::new(Connected {
            tone: board.tone(place)?,
            socket,
        }))
    }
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
        match act.command {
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
