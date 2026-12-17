//! The Base HAT as a board.

use zonk_board::{Board, Distance, Input, Output, Place, Pull, Tone, Wire};
use zonk_errors::ZonkError;

use crate::{
    buzzer::Buzzer,
    gpio::{Button, Gpio, Light, Setup},
    hardware::Header,
    ranger::Ranger,
    rangers::Rangers,
    socket::Socket,
};

/// A Seeed Grove Base HAT on this Pi.
#[derive(Debug)]
pub struct Hat {
    gpio: Gpio,
    rangers: Rangers,
}

impl Hat {
    /// Finds the sockets. `GpioUnavailable` if this isn't a Pi or access is denied.
    pub fn open() -> Result<Self, ZonkError> {
        Ok(Self::with(Gpio::new(Header::open()?)))
    }

    fn with(gpio: Gpio) -> Self {
        Self {
            gpio,
            rangers: Rangers::default(),
        }
    }

    /// Turns off every pin that was left as an output. Tries them all, then returns the first error.
    pub fn all_off(&self) -> Result<(), ZonkError> {
        self.gpio.all_off()
    }

    /// A distance sensor that measures only when asked, for testing one.
    pub fn ranger(&self, socket: &str) -> Result<Ranger, ZonkError> {
        self.take_ranger(&Place {
            socket: socket.to_owned(),
            wire: Wire::First,
        })
    }

    fn take_ranger(&self, place: &Place) -> Result<Ranger, ZonkError> {
        Ok(Ranger::new(self.gpio.open(place, Setup::Output)?))
    }
}

impl Board for Hat {
    fn digital_sockets(&self) -> Vec<String> {
        Socket::ALL.iter().map(ToString::to_string).collect()
    }

    fn output(&self, place: &Place) -> Result<Box<dyn Output>, ZonkError> {
        Ok(Box::new(Light(self.gpio.open(place, Setup::Output)?)))
    }

    fn input(&self, place: &Place, pull: Pull, invert: bool) -> Result<Box<dyn Input>, ZonkError> {
        let setup = Setup::Switch { pull, invert };
        Ok(Box::new(Button(self.gpio.open(place, setup)?)))
    }

    fn tone(&self, place: &Place) -> Result<Box<dyn Tone>, ZonkError> {
        let wired = self.gpio.open(place, Setup::Output)?;
        Ok(Box::new(Buzzer::new(wired.socket, wired)?))
    }

    fn distance(&self, place: &Place) -> Result<Box<dyn Distance>, ZonkError> {
        Ok(Box::new(self.rangers.add(self.take_ranger(place)?)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakePins, place};

    #[test]
    fn every_kind_of_part_uses_its_socket_and_gives_it_back() {
        let pins = FakePins::default();
        let hat = Hat::with(Gpio::new(pins.clone()));
        assert_eq!(
            hat.digital_sockets(),
            ["D5", "D16", "D18", "D22", "D24", "D26", "PWM"]
        );
        let first = |socket| place(socket, Wire::First);
        for _ in 0..2 {
            let mut light = hat.output(&first("D16")).unwrap();
            let button = hat
                .input(&place("D16", Wire::Second), Pull::Up, true)
                .unwrap();
            let mut buzzer = hat.tone(&first("PWM")).unwrap();
            let ranger = hat.distance(&first("D22")).unwrap();
            assert!(hat.ranger("D22").is_err());
            light.set(true).unwrap();
            buzzer.start(440.0).unwrap();
            drop((light, button, buzzer, ranger));
            assert!(!pins.level(16) && !pins.level(12));
        }
        assert!(hat.ranger("D22").is_ok());
        hat.all_off().unwrap();
    }
}
