//! Which kind of part can go where on the Base HAT. Every board follows these rules, so a test
//! on the in-memory board can't pass with a part in a place the Pi refuses.

use crate::{HardwareError, Place, SocketKind, Wire};

/// What a part is, as a board sees it: one for each [`Board`](crate::Board) method that takes
/// one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PartKind {
    /// Something to turn on and off, such as a light or relay.
    Output,
    /// Something that is on or off, such as a button.
    Input,
    /// A buzzer.
    Tone,
    /// An ultrasonic distance sensor.
    Distance,
    /// Something that gives a level, such as a light sensor.
    Analog,
    /// A text screen on the I2C bus.
    Screen,
    /// A temperature and humidity sensor.
    Climate,
    /// A servo.
    Servo,
    /// Something dimmed by switching it on and off many times a second.
    Dimmer,
    /// A strip of LEDs that can each be any color.
    Strip,
}

impl PartKind {
    /// Every kind, in the order the [`Board`](crate::Board) methods come.
    pub const ALL: [Self; 10] = [
        Self::Output,
        Self::Input,
        Self::Tone,
        Self::Distance,
        Self::Analog,
        Self::Screen,
        Self::Climate,
        Self::Servo,
        Self::Dimmer,
        Self::Strip,
    ];

    /// Whether a part of this kind can go in this place.
    ///
    /// A part with a pin of its own goes on either wire of a digital socket or the PWM socket,
    /// a level on either wire of an analog socket, and a screen on the I2C bus. A servo, a
    /// dimmer or a strip needs the Pi's own timing, which only the PWM socket's first wire has.
    ///
    /// # Errors
    ///
    /// `NoTimingHere` for a servo, a dimmer or a strip on another wire of a socket with pins of
    /// the Pi's own, and `UnknownSocket` for any other kind of socket the part can't use.
    pub fn check(self, place: &Place) -> Result<(), HardwareError> {
        let kind = place.socket.kind();
        let unknown = || HardwareError::UnknownSocket {
            name: place.socket.to_string(),
        };
        let only = |fits: bool| if fits { Ok(()) } else { Err(unknown()) };
        let timed = |module: &str| match kind {
            SocketKind::Pwm if place.wire == Wire::First => Ok(()),
            SocketKind::Digital | SocketKind::Pwm => Err(HardwareError::NoTimingHere {
                module: module.into(),
                socket: place.socket.to_string(),
            }),
            SocketKind::Analog | SocketKind::I2c => Err(unknown()),
        };
        match self {
            Self::Output | Self::Input | Self::Tone | Self::Distance | Self::Climate => {
                only(matches!(kind, SocketKind::Digital | SocketKind::Pwm))
            }
            Self::Analog => only(kind == SocketKind::Analog),
            Self::Screen => only(kind == SocketKind::I2c),
            Self::Servo => timed("servo"),
            Self::Dimmer => timed("dimmer"),
            Self::Strip => timed("LED strip"),
        }
    }
}

/// Every place on the Base HAT for every kind of part, with what the Base HAT says to a part of
/// that kind there. Written out from the HAT's sockets, not from [`PartKind::check`], so a test
/// can hold any board to it.
#[cfg(any(test, feature = "test-fixtures"))]
#[must_use]
pub fn placements() -> Vec<(PartKind, Place, Result<(), HardwareError>)> {
    use crate::SocketId;

    let pins = [
        SocketId::D5,
        SocketId::D16,
        SocketId::D18,
        SocketId::D22,
        SocketId::D24,
        SocketId::D26,
        SocketId::PWM,
    ];
    let levels = [SocketId::A0, SocketId::A2, SocketId::A4, SocketId::A6];
    let timed = |module: &str, place: Place| {
        if place == Place::new(SocketId::PWM, Wire::First) {
            Ok(())
        } else if pins.contains(&place.socket) {
            Err(HardwareError::NoTimingHere {
                module: module.into(),
                socket: place.socket.to_string(),
            })
        } else {
            Err(unknown(place))
        }
    };
    let only = |sockets: &[SocketId], place: Place| {
        if sockets.contains(&place.socket) {
            Ok(())
        } else {
            Err(unknown(place))
        }
    };
    let mut table = Vec::new();
    for part in PartKind::ALL {
        for socket in SocketId::ALL {
            for wire in [Wire::First, Wire::Second] {
                let place = Place::new(socket, wire);
                let said = match part {
                    PartKind::Output
                    | PartKind::Input
                    | PartKind::Tone
                    | PartKind::Distance
                    | PartKind::Climate => only(&pins, place),
                    PartKind::Analog => only(&levels, place),
                    PartKind::Screen => only(&[SocketId::I2C], place),
                    PartKind::Servo => timed("servo", place),
                    PartKind::Dimmer => timed("dimmer", place),
                    PartKind::Strip => timed("LED strip", place),
                };
                table.push((part, place, said));
            }
        }
    }
    table
}

#[cfg(any(test, feature = "test-fixtures"))]
fn unknown(place: Place) -> HardwareError {
    HardwareError::UnknownSocket {
        name: place.socket.to_string(),
    }
}

/// Takes a part of this kind in this place from a board, with settings that suit it, and gives
/// it back at once. What the board says, such as `UnknownSocket`.
#[cfg(any(test, feature = "test-fixtures"))]
pub fn try_part(
    board: &dyn crate::Board,
    part: PartKind,
    place: &Place,
) -> Result<(), HardwareError> {
    use crate::{InputSettings, Pull, ScreenSettings};

    let switch = InputSettings {
        pull: Pull::Up,
        invert: true,
    };
    let screen = ScreenSettings { backlight: true };
    match part {
        PartKind::Output => board.output(place).map(drop),
        PartKind::Input => board.input(place, switch).map(drop),
        PartKind::Tone => board.tone(place).map(drop),
        PartKind::Distance => board.distance(place).map(drop),
        PartKind::Analog => board.analog(place).map(drop),
        PartKind::Screen => board.screen(place, screen).map(drop),
        PartKind::Climate => board.climate(place).map(drop),
        PartKind::Servo => board.servo(place).map(drop),
        PartKind::Dimmer => board.dimmer(place).map(drop),
        PartKind::Strip => board.strip(place, 3).map(drop),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SocketId;

    #[test]
    fn each_kind_of_part_goes_only_where_the_base_hat_takes_it() {
        let table = placements();
        assert_eq!(table.len(), PartKind::ALL.len() * SocketId::ALL.len() * 2);
        for (part, place, said) in table {
            assert_eq!(part.check(&place), said, "{part:?} at {place:?}");
        }
    }

    #[test]
    fn a_part_that_needs_the_pis_timing_says_so_on_a_socket_without_it() {
        let second = Place::new(SocketId::PWM, Wire::Second);
        for (part, module) in [
            (PartKind::Servo, "servo"),
            (PartKind::Dimmer, "dimmer"),
            (PartKind::Strip, "LED strip"),
        ] {
            assert_eq!(
                part.check(&second),
                Err(HardwareError::NoTimingHere {
                    module: module.into(),
                    socket: "PWM".into()
                })
            );
            assert_eq!(
                part.check(&Place::new(SocketId::A0, Wire::First)),
                Err(HardwareError::UnknownSocket { name: "A0".into() })
            );
        }
    }
}
