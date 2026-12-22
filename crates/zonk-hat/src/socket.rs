//! The digital sockets and the pins behind them.

use std::{fmt, str::FromStr};

use zonk_board::HardwareError;

/// A digital or PWM socket on the Base HAT.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Socket {
    /// Pins 5 and 6.
    D5,
    /// Pins 16 and 17.
    D16,
    /// Pins 18 and 19.
    D18,
    /// Pins 22 and 23.
    D22,
    /// Pins 24 and 25.
    D24,
    /// Pins 26 and 27.
    D26,
    /// Pins 12 and 13.
    Pwm,
}

impl Socket {
    /// Every socket, in the order they are numbered.
    pub const ALL: [Self; 7] = [
        Self::D5,
        Self::D16,
        Self::D18,
        Self::D22,
        Self::D24,
        Self::D26,
        Self::Pwm,
    ];

    /// The BCM number of the socket's first signal wire.
    #[must_use]
    pub const fn first_pin(self) -> u32 {
        match self {
            Self::D5 => 5,
            Self::D16 => 16,
            Self::D18 => 18,
            Self::D22 => 22,
            Self::D24 => 24,
            Self::D26 => 26,
            Self::Pwm => 12,
        }
    }

    /// The BCM number of the socket's second signal wire.
    #[must_use]
    pub const fn second_pin(self) -> u32 {
        self.first_pin() + 1
    }
}

impl fmt::Display for Socket {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pwm => write!(formatter, "PWM"),
            other => write!(formatter, "D{}", other.first_pin()),
        }
    }
}

impl FromStr for Socket {
    type Err = HardwareError;

    fn from_str(name: &str) -> Result<Self, HardwareError> {
        Self::ALL
            .into_iter()
            .find(|socket| socket.to_string().eq_ignore_ascii_case(name))
            .ok_or_else(|| HardwareError::UnknownSocket {
                name: name.to_owned(),
            })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn names_round_trip() {
        for socket in Socket::ALL {
            assert_eq!(socket.to_string().parse(), Ok(socket));
        }
        assert_eq!("d16".parse(), Ok(Socket::D16));
    }

    #[test]
    fn unknown_names_are_refused() {
        assert_eq!(
            "D7".parse::<Socket>(),
            Err(HardwareError::UnknownSocket { name: "D7".into() })
        );
    }

    #[test]
    fn no_two_sockets_share_a_pin() {
        let pins: HashSet<u32> = Socket::ALL
            .iter()
            .flat_map(|socket| [socket.first_pin(), socket.second_pin()])
            .collect();
        assert_eq!(pins.len(), Socket::ALL.len() * 2);
    }
}
