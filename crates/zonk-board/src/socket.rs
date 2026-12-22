//! The sockets a board has: their kinds, their names and the one list of them.

use std::{fmt, str::FromStr};

use serde::Deserialize;

use crate::{HardwareError, Sockets};

/// The kind of socket a module plugs into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SocketKind {
    /// A digital socket, such as D5.
    Digital,
    /// An analog socket, such as A0.
    Analog,
    /// The I2C bus, for a module with its own address.
    I2c,
    /// A socket with a steady pulse, for a servo.
    Pwm,
}

impl SocketKind {
    /// Every kind, in the order the board lists them.
    pub const ALL: [Self; 4] = [Self::Digital, Self::Analog, Self::I2c, Self::Pwm];

    /// This kind's sockets on a board.
    #[must_use]
    pub fn names(self, sockets: &Sockets) -> &[String] {
        match self {
            Self::Digital => &sockets.digital,
            Self::Analog => &sockets.analog,
            Self::I2c => &sockets.i2c,
            Self::Pwm => &sockets.pwm,
        }
    }

    /// The kind as a module file writes it.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Digital => "digital",
            Self::Analog => "analog",
            Self::I2c => "i2c",
            Self::Pwm => "pwm",
        }
    }

    /// The names of this kind's sockets on the Base HAT, in order.
    const fn base_hat(self) -> &'static [&'static str] {
        match self {
            // The PWM socket's first pin belongs to the Pi's PWM, which Zonk turns on for
            // servos, so it isn't a digital socket.
            Self::Digital => &["D5", "D16", "D18", "D22", "D24", "D26"],
            Self::Analog => &["A0", "A2", "A4", "A6"],
            // The three I2C sockets are one bus, so modules on it are told apart by address.
            Self::I2c => &["I2C"],
            Self::Pwm => &["PWM"],
        }
    }
}

/// One socket on the Base HAT: its kind, and its place among the sockets of that kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SocketId {
    kind: SocketKind,
    index: u8,
}

impl SocketId {
    /// Digital socket D5.
    pub const D5: Self = Self::new(SocketKind::Digital, 0);
    /// Digital socket D16.
    pub const D16: Self = Self::new(SocketKind::Digital, 1);
    /// Digital socket D18.
    pub const D18: Self = Self::new(SocketKind::Digital, 2);
    /// Digital socket D22.
    pub const D22: Self = Self::new(SocketKind::Digital, 3);
    /// Digital socket D24.
    pub const D24: Self = Self::new(SocketKind::Digital, 4);
    /// Digital socket D26.
    pub const D26: Self = Self::new(SocketKind::Digital, 5);
    /// Analog socket A0.
    pub const A0: Self = Self::new(SocketKind::Analog, 0);
    /// Analog socket A2.
    pub const A2: Self = Self::new(SocketKind::Analog, 1);
    /// Analog socket A4.
    pub const A4: Self = Self::new(SocketKind::Analog, 2);
    /// Analog socket A6.
    pub const A6: Self = Self::new(SocketKind::Analog, 3);
    /// The I2C bus.
    pub const I2C: Self = Self::new(SocketKind::I2c, 0);
    /// The PWM socket.
    pub const PWM: Self = Self::new(SocketKind::Pwm, 0);

    /// Every socket, by kind, then in the order they are numbered.
    pub const ALL: [Self; 12] = [
        Self::D5,
        Self::D16,
        Self::D18,
        Self::D22,
        Self::D24,
        Self::D26,
        Self::A0,
        Self::A2,
        Self::A4,
        Self::A6,
        Self::I2C,
        Self::PWM,
    ];

    const fn new(kind: SocketKind, index: u8) -> Self {
        Self { kind, index }
    }

    /// What kind of socket it is.
    #[must_use]
    pub const fn kind(self) -> SocketKind {
        self.kind
    }

    /// Its place among the sockets of its kind, counting from 0.
    #[must_use]
    pub const fn index(self) -> u8 {
        self.index
    }

    /// The name printed on the board, such as `D5`.
    #[must_use]
    pub fn name(self) -> &'static str {
        self.kind
            .base_hat()
            .get(usize::from(self.index))
            .copied()
            .unwrap_or_default()
    }
}

impl fmt::Display for SocketId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

/// Reads a socket's name, in capitals or not: `D5`, `d5`, `A0`, `I2C`, `PWM`.
impl FromStr for SocketId {
    type Err = HardwareError;

    fn from_str(name: &str) -> Result<Self, HardwareError> {
        Self::ALL
            .into_iter()
            .find(|socket| socket.name().eq_ignore_ascii_case(name))
            .ok_or_else(|| HardwareError::UnknownSocket {
                name: name.to_owned(),
            })
    }
}

impl Sockets {
    /// The Base HAT's sockets.
    #[must_use]
    pub fn base_hat() -> Self {
        let names = |kind: SocketKind| {
            let of_kind = SocketId::ALL.into_iter().filter(|id| id.kind() == kind);
            of_kind.map(|id| id.name().to_owned()).collect()
        };
        Self {
            digital: names(SocketKind::Digital),
            analog: names(SocketKind::Analog),
            i2c: names(SocketKind::I2c),
            pwm: names(SocketKind::Pwm),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    const NAMES: [&str; 12] = [
        "D5", "D16", "D18", "D22", "D24", "D26", "A0", "A2", "A4", "A6", "I2C", "PWM",
    ];

    #[test]
    fn every_socket_is_read_from_its_name() {
        let names: Vec<&str> = SocketId::ALL.iter().map(|id| id.name()).collect();
        assert_eq!(names, NAMES);
        for id in SocketId::ALL {
            assert_eq!(id.name().parse(), Ok(id));
            assert_eq!(id.name().to_lowercase().parse(), Ok(id));
            assert_eq!(id.to_string(), id.name());
        }
        let d22: SocketId = "D22".parse().unwrap();
        assert_eq!((d22.kind(), d22.index()), (SocketKind::Digital, 3));
        let a6: SocketId = "a6".parse().unwrap();
        assert_eq!((a6.kind(), a6.index()), (SocketKind::Analog, 3));
    }

    #[test]
    fn wrong_names_are_refused() {
        for name in ["", "D7", "A1", "D 5", "D5 ", "I2C2", "PWM1", "5"] {
            assert_eq!(
                name.parse::<SocketId>(),
                Err(HardwareError::UnknownSocket { name: name.into() }),
                "{name:?}"
            );
        }
    }

    #[test]
    fn each_kind_has_its_sockets_and_its_word() {
        let sockets = Sockets::base_hat();
        assert_eq!(sockets.digital, ["D5", "D16", "D18", "D22", "D24", "D26"]);
        assert_eq!(sockets.analog, ["A0", "A2", "A4", "A6"]);
        assert_eq!(sockets.i2c, ["I2C"]);
        assert_eq!(sockets.pwm, ["PWM"]);
        let words: Vec<&str> = SocketKind::ALL.iter().map(|kind| kind.word()).collect();
        assert_eq!(words, ["digital", "analog", "i2c", "pwm"]);
        for kind in SocketKind::ALL {
            let ids: BTreeSet<SocketId> = kind
                .names(&sockets)
                .iter()
                .map(|name| name.parse().unwrap())
                .collect();
            assert!(ids.iter().all(|id| id.kind() == kind), "{kind:?}");
        }
    }

    #[test]
    fn a_place_past_the_list_has_no_name() {
        assert_eq!(SocketId::new(SocketKind::I2c, 1).name(), "");
    }
}
