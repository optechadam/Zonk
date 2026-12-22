//! The digital sockets and the pins behind them.

use std::fmt;

use zonk_board::{HardwareError, SocketId, SocketKind};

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

/// `UnknownSocket` for a socket that isn't digital or PWM.
impl TryFrom<SocketId> for Socket {
    type Error = HardwareError;

    fn try_from(id: SocketId) -> Result<Self, HardwareError> {
        match id.kind() {
            // The digital sockets come first in `ALL`, in the same order.
            SocketKind::Digital => Self::ALL.get(usize::from(id.index())).copied(),
            SocketKind::Pwm => Some(Self::Pwm),
            SocketKind::Analog | SocketKind::I2c => None,
        }
        .ok_or_else(|| HardwareError::UnknownSocket {
            name: id.to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn each_socket_is_the_id_with_the_same_name() {
        for socket in Socket::ALL {
            let id: SocketId = socket.to_string().parse().unwrap();
            assert_eq!(Socket::try_from(id), Ok(socket));
            assert_eq!(id.to_string(), socket.to_string());
        }
        assert_eq!(Socket::try_from(SocketId::PWM), Ok(Socket::Pwm));
    }

    #[test]
    fn analog_and_i2c_sockets_have_no_pins_of_the_pis_own() {
        for id in [SocketId::A0, SocketId::A6, SocketId::I2C] {
            assert_eq!(
                Socket::try_from(id),
                Err(HardwareError::UnknownSocket {
                    name: id.to_string()
                })
            );
        }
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
