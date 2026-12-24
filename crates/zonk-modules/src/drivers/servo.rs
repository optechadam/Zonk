//! A servo, which turns to an angle when given a steady pulse, in the PWM socket.

use serde::Deserialize;
use zonk_board::{Board, HardwareError, MOST_DEGREES, Place, Servo, SocketKind, Wire};
use zonk_engine::{
    Act, Command, Do, NotYet, Param, Past, Pattern, Places, Range, Remembered, Slot, Type, Undo,
};
use zonk_errors::ZonkError;

use super::{Driver, Part, Signal, number_input, settings, wire, wrong_part};
use crate::error::Fault;

/// An angle, starting in the middle, so the first try shows which way is which.
const DEGREES: Slot = number_input("degrees", "DEGREES", 90.0);

pub(crate) const DRIVER: Driver = Driver {
    kind: "servo",
    socket: SocketKind::Pwm,
    readings: &[],
    commands: &[
        Command {
            name: "turn",
            takes: &[Param {
                kind: Type::Number,
                range: Some(Range {
                    least: 0.0,
                    most: MOST_DEGREES,
                    past: Past::Says(
                        "The servo turns from 0 to 180 degrees, so it went to {went} instead of \
                         {asked}.",
                    ),
                }),
                places: Places::Exact,
            }],
            undo: RELAX,
        },
        Command {
            name: "relax",
            takes: &[],
            undo: RELAX,
        },
    ],
    actions: &[
        (
            "turn",
            Pattern::Do(Do { command: "turn" }),
            &[Slot::Socket, DEGREES],
        ),
        (
            "angle",
            Pattern::Remembered(Remembered {
                sent_by: "turn",
                gives: Type::Number,
                places: Places::Tenths,
                not_yet: NotYet {
                    code: "servo_angle_unknown",
                    says: "I don't know which way the servo points yet. Turn it to an angle first, \
                           then ask.",
                },
            }),
            &[Slot::Socket],
        ),
    ],
    standard: &[],
    read,
};

/// What lets it go limp.
const RELAX: Option<Undo> = Some(Undo {
    command: "relax",
    values: &[],
});

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    pin: u8,
}

#[derive(Debug)]
struct Arm {
    wire: Wire,
}

fn read(name: &str, table: toml::Table) -> Result<Box<dyn Signal>, Fault> {
    let file: File = settings(name, table)?;
    Ok(Box::new(Arm {
        wire: wire(name, file.pin)?,
    }))
}

impl Signal for Arm {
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
            servo: board.servo(place)?,
            socket,
        }))
    }
}

struct Connected {
    servo: Box<dyn Servo>,
    socket: String,
}

impl Part for Connected {
    fn socket(&self) -> &str {
        &self.socket
    }

    fn act(&mut self, act: Act) -> Result<(), ZonkError> {
        match act.command {
            "turn" => Ok(self.servo.turn(act.number(0)?)?),
            "relax" => Ok(self.servo.relax()?),
            _ => Err(wrong_part(&self.socket)),
        }
    }

    /// It can't say where its arm is, so it reads nothing: a run remembers the angle it sent.
    fn make_safe(&mut self) -> Result<(), HardwareError> {
        self.servo.relax()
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
    fn a_servo_turns_and_goes_limp_when_the_project_is_made_safe() {
        let board = MemoryBoard::new();
        let mut servo = connect(&board, "PWM", "type = \"servo\"\npin = 1");
        servo.act(numbers("turn", &[45.0])).unwrap();
        servo.act(numbers("relax", &[])).unwrap();
        servo.act(numbers("turn", &[170.0])).unwrap();
        assert_eq!(servo.act(set(true)), Err(wrong_part("PWM")));
        assert_eq!(servo.read(), Err(wrong_part("PWM")));
        assert!(!servo.is_sensor());
        servo.make_safe().unwrap();
        assert_eq!(
            board.told(),
            [
                "PWM 45 degrees",
                "PWM relaxed",
                "PWM 170 degrees",
                "PWM relaxed"
            ]
        );
    }
}
