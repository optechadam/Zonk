//! The I2C bus, and the analog sockets that are read over it.

use std::{fmt, path::Path, str::FromStr};

use i2cdev::{
    core::I2CDevice,
    linux::{LinuxI2CDevice, LinuxI2CError},
};
use zonk_errors::ZonkError;

const BUS: &str = "/dev/i2c-1";
const ANALOG_CHIPS: [u16; 2] = [0x04, 0x08];
const FIRST_RAW_REGISTER: u8 = 0x10;
const FULL_SCALE: f64 = 4_095.0;
const TIMED_OUT: i32 = 110;
/// A healthy bus answers "nobody here" at once. This many timeouts mean it is stuck.
const TIMEOUTS_ALLOWED: u32 = 2;

/// An analog socket on the Base HAT.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnalogSocket {
    /// Channels 0 and 1.
    A0,
    /// Channels 2 and 3.
    A2,
    /// Channels 4 and 5.
    A4,
    /// Channels 6 and 7.
    A6,
}

impl AnalogSocket {
    const ALL: [Self; 4] = [Self::A0, Self::A2, Self::A4, Self::A6];

    const fn channel(self) -> u8 {
        match self {
            Self::A0 => 0,
            Self::A2 => 2,
            Self::A4 => 4,
            Self::A6 => 6,
        }
    }
}

impl fmt::Display for AnalogSocket {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "A{}", self.channel())
    }
}

impl FromStr for AnalogSocket {
    type Err = ZonkError;

    fn from_str(name: &str) -> Result<Self, ZonkError> {
        Self::ALL
            .into_iter()
            .find(|socket| socket.to_string().eq_ignore_ascii_case(name))
            .ok_or_else(|| ZonkError::UnknownSocket {
                name: name.to_owned(),
            })
    }
}

/// The Pi's I2C bus.
#[derive(Debug, Clone, Copy, Default)]
pub struct Bus;

impl Bus {
    /// Addresses that answer. `BusUnavailable` if the bus is off or stuck.
    pub fn scan(self) -> Result<Vec<u16>, ZonkError> {
        let mut found = Vec::new();
        let mut timeouts = 0_u32;
        for address in 0x03..=0x77 {
            match device(address)?.smbus_read_byte() {
                Ok(_) => found.push(address),
                Err(LinuxI2CError::Errno(TIMED_OUT)) => timeouts = timeouts.saturating_add(1),
                Err(_nobody) => timeouts = 0,
            }
            if timeouts > TIMEOUTS_ALLOWED {
                return Err(ZonkError::BusUnavailable {
                    detail: "bus stuck: requests time out".into(),
                });
            }
        }
        Ok(found)
    }

    /// A socket's level from 0 to 100.
    pub fn level(self, socket: AnalogSocket) -> Result<f64, ZonkError> {
        let register = FIRST_RAW_REGISTER | socket.channel();
        let mut last = String::new();
        for address in ANALOG_CHIPS {
            match device(address)?.smbus_read_word_data(register) {
                Ok(raw) => return Ok(percent(raw)),
                Err(error) => last = error.to_string(),
            }
        }
        Err(ZonkError::BusUnavailable {
            detail: format!("analog chip: {last}"),
        })
    }
}

fn device(address: u16) -> Result<LinuxI2CDevice, ZonkError> {
    LinuxI2CDevice::new(Path::new(BUS), address).map_err(|error| ZonkError::BusUnavailable {
        detail: error.to_string(),
    })
}

fn percent(raw: u16) -> f64 {
    (f64::from(raw) / FULL_SCALE * 100.0).min(100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analog_names_round_trip() {
        for socket in AnalogSocket::ALL {
            assert_eq!(socket.to_string().parse(), Ok(socket));
        }
        assert!("A1".parse::<AnalogSocket>().is_err());
    }

    #[test]
    fn levels_run_from_0_to_100() {
        assert!(percent(0).abs() < f64::EPSILON);
        assert!((percent(4_095) - 100.0).abs() < f64::EPSILON);
        assert!((percent(u16::MAX) - 100.0).abs() < f64::EPSILON);
    }
}
