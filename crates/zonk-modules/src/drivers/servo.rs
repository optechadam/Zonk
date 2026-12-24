//! A servo, which turns to an angle when given a steady pulse, in the PWM socket.

use serde::Deserialize;
use zonk_board::{Board, HardwareError, Place, Servo, SocketKind, Wire};
use zonk_engine::{Act, Action, NotYet, Remembered, Slot, Type};
use zonk_errors::ZonkError;

use super::{Driver, Part, Signal, settings, wire, wrong_part};
use crate::error::Fault;

pub(crate) const DRIVER: Driver = Driver {
    kind: "servo",
    socket: SocketKind::Pwm,
    readings: &[],
    actions: &[
        ("turn", Action::TurnServo, &[Slot::Socket, Slot::Degrees]),
        (
            "angle",
            Action::Remembered(Remembered {
                sent_by: "turn",
                gives: Type::Number,
                not_yet: NotYet {
                    code: "servo_angle_unknown",
                    says: "I don't know which way the servo points yet. Turn it to an angle first, \
                           then ask.",
                },
            }),
            &[Slot::Socket],
        ),
    ],
    read,
};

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
        match act {
            Act::Angle(degrees) => Ok(self.servo.turn(degrees)?),
            Act::Relax => Ok(self.servo.relax()?),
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

    use super::*;
    use crate::drivers::{testing::connect, wrong_part};

    #[test]
    fn a_servo_turns_and_goes_limp_when_the_project_is_made_safe() {
        let board = MemoryBoard::new();
        let mut servo = connect(&board, "PWM", "type = \"servo\"\npin = 1");
        servo.act(Act::Angle(45.0)).unwrap();
        servo.act(Act::Relax).unwrap();
        servo.act(Act::Angle(170.0)).unwrap();
        assert_eq!(servo.act(Act::Light(true)), Err(wrong_part("PWM")));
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
