//! A buzzer, which plays a pitch until it is told to be quiet.

use serde::Deserialize;
use zonk_board::{Board, HardwareError, Place, SocketKind, Tone, Wire};
use zonk_engine::{Act, Action, Slot};
use zonk_errors::ZonkError;

use super::{Driver, Part, Signal, settings, wire, wrong_part};
use crate::error::Fault;

pub(crate) const DRIVER: Driver = Driver {
    kind: "tone",
    socket: SocketKind::Digital,
    readings: &[],
    actions: &[
        (
            "play",
            Action::PlayNote,
            &[Slot::Note, Slot::Seconds, Slot::Socket],
        ),
        ("start", Action::StartTone, &[Slot::Hz, Slot::Socket]),
        ("stop", Action::StopTone, &[Slot::Socket]),
        ("tune", Action::PlayTune, &[Slot::Tune, Slot::Socket]),
        ("morse", Action::PlayMorse, &[Slot::Code, Slot::Socket]),
    ],
    read,
};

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
        match act {
            Act::Tone(hz) => Ok(self.tone.start(hz)?),
            Act::Silence => Ok(self.tone.quiet()?),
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

    use super::*;
    use crate::drivers::{testing::connect, wrong_part};

    #[test]
    fn it_plays_is_quiet_between_notes_and_stops_when_made_safe() {
        let board = MemoryBoard::new();
        let mut buzzer = connect(&board, "D5", "type = \"tone\"\npin = 1");
        buzzer.act(Act::Tone(440.0)).unwrap();
        buzzer.act(Act::Silence).unwrap();
        assert_eq!(buzzer.read(), Err(wrong_part("D5")));
        assert!(!buzzer.is_sensor());
        assert_eq!(buzzer.act(Act::Light(true)), Err(wrong_part("D5")));
        buzzer.make_safe().unwrap();
        assert_eq!(board.told(), ["D5 440", "D5 quiet", "D5 stopped"]);
    }
}
