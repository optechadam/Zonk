//! The Base HAT as a board.

use std::sync::{Arc, Mutex};

use zonk_board::HardwareError;
use zonk_board::{
    Air, Board, Input, InputSettings, Output, Place, Screen, ScreenSettings, Sensor, Servo,
    Sockets, Strip, Tone, Wire,
};

use crate::{
    bus::Bus,
    buzzer::Buzzer,
    dht::{Dht, Measuring, Pace},
    gpio::{Button, Gpio, Light, Setup},
    hardware::{Header, SysfsPwm},
    lcd::Lcds,
    levels::Levels,
    ranger::Ranger,
    rangers::Rangers,
    servo::Servos,
};

/// A Seeed Grove Base HAT on this Pi.
#[derive(Debug)]
pub struct Hat {
    gpio: Gpio,
    rangers: Rangers,
    levels: Levels,
    screens: Lcds,
    servos: Servos,
}

impl Hat {
    /// Finds the sockets. `GpioUnavailable` if this isn't a Pi or access is denied.
    pub fn open() -> Result<Self, HardwareError> {
        Ok(Self::with(
            Gpio::new(Header::open()?),
            Bus::default(),
            Servos::new(SysfsPwm),
        ))
    }

    fn with(gpio: Gpio, bus: Bus, servos: Servos) -> Self {
        let bus = Arc::new(Mutex::new(bus));
        Self {
            gpio,
            rangers: Rangers::default(),
            levels: Levels::new(Arc::clone(&bus)),
            screens: Lcds::new(bus),
            servos,
        }
    }

    /// The HAT's sockets, whether or not it can be opened.
    #[must_use]
    pub fn all_sockets() -> Sockets {
        Sockets::base_hat()
    }

    /// Turns off every pin that was left as an output. Tries them all, then returns the first error.
    pub fn all_off(&self) -> Result<(), HardwareError> {
        self.gpio.all_off()
    }

    /// A distance sensor that measures only when asked, for testing one.
    pub fn ranger(&self, socket: &str) -> Result<Ranger, HardwareError> {
        self.take_ranger(&Place::new(socket.parse()?, Wire::First))
    }

    /// A temperature and humidity sensor that reads only when asked, for testing one.
    pub fn dht(&self, socket: &str) -> Result<Dht, HardwareError> {
        self.take_dht(&Place::new(socket.parse()?, Wire::First))
    }

    fn take_dht(&self, place: &Place) -> Result<Dht, HardwareError> {
        Ok(Dht::new(self.gpio.open(place, Setup::Pulses)?))
    }

    fn take_ranger(&self, place: &Place) -> Result<Ranger, HardwareError> {
        Ok(Ranger::new(self.gpio.open(place, Setup::Output)?))
    }
}

impl Board for Hat {
    fn sockets(&self) -> Sockets {
        Self::all_sockets()
    }

    fn output(&self, place: &Place) -> Result<Box<dyn Output>, HardwareError> {
        Ok(Box::new(Light(self.gpio.open(place, Setup::Output)?)))
    }

    fn input(
        &self,
        place: &Place,
        settings: InputSettings,
    ) -> Result<Box<dyn Input>, HardwareError> {
        let InputSettings { pull, invert } = settings;
        let setup = Setup::Switch { pull, invert };
        Ok(Box::new(Button(self.gpio.open(place, setup)?)))
    }

    fn tone(&self, place: &Place) -> Result<Box<dyn Tone>, HardwareError> {
        let wired = self.gpio.open(place, Setup::Output)?;
        Ok(Box::new(Buzzer::new(wired.socket, wired)?))
    }

    fn distance(&self, place: &Place) -> Result<Box<dyn Sensor<f64>>, HardwareError> {
        Ok(Box::new(self.rangers.add(self.take_ranger(place)?)?))
    }

    fn analog(&self, place: &Place) -> Result<Box<dyn Sensor<f64>>, HardwareError> {
        Ok(Box::new(self.levels.add(place)?))
    }

    fn screen(
        &self,
        place: &Place,
        settings: ScreenSettings,
    ) -> Result<Box<dyn Screen>, HardwareError> {
        Ok(Box::new(self.screens.add(place, settings.backlight)?))
    }

    fn climate(&self, place: &Place) -> Result<Box<dyn Sensor<Air>>, HardwareError> {
        Ok(Box::new(Measuring::start(
            self.take_dht(place)?,
            Pace::DHT11,
        )?))
    }

    fn servo(&self, place: &Place) -> Result<Box<dyn Servo>, HardwareError> {
        Ok(Box::new(self.servos.add(place)?))
    }

    /// Not built yet: a strip of LEDs needs its own driver for its timing.
    fn strip(&self, place: &Place, _leds: u8) -> Result<Box<dyn Strip>, HardwareError> {
        Err(HardwareError::StripUnavailable {
            socket: place.socket.to_string(),
            detail: "no driver yet".into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use zonk_board::SocketId;

    use super::*;

    /// A screen whose light can change color, and one whose light can't.
    const COLOR: ScreenSettings = ScreenSettings { backlight: true };
    const PLAIN: ScreenSettings = ScreenSettings { backlight: false };

    /// A Grove button: pulled up, and low when pressed.
    const BUTTON: InputSettings = InputSettings {
        pull: zonk_board::Pull::Up,
        invert: true,
    };
    use crate::{
        bus::testing::FakeBus,
        testing::{FakePins, FakePwms},
    };

    #[test]
    fn a_strip_of_leds_says_it_cant_be_lit_until_its_driver_is_built() {
        let hat = Hat::with(
            Gpio::new(FakePins::default()),
            FakeBus::default().bus(),
            Servos::new(FakePwms::default()),
        );
        let place = Place::new(SocketId::PWM, Wire::First);
        assert!(matches!(
            hat.strip(&place, 20).err(),
            Some(HardwareError::StripUnavailable { socket, .. }) if socket == "PWM"
        ));
    }

    #[test]
    fn every_kind_of_part_uses_its_socket_and_gives_it_back() {
        let pins = FakePins::default();
        let chip = FakeBus::default();
        let pwms = FakePwms::default();
        let hat = Hat::with(
            Gpio::new(pins.clone()),
            chip.bus(),
            Servos::new(pwms.clone()),
        );
        assert_eq!(hat.sockets(), Sockets::base_hat());
        let first = |socket| Place::new(socket, Wire::First);
        for _ in 0..2 {
            let mut light = hat.output(&first(SocketId::D16)).unwrap();
            let button = hat
                .input(&Place::new(SocketId::D16, Wire::Second), BUTTON)
                .unwrap();
            let mut buzzer = hat.tone(&first(SocketId::D5)).unwrap();
            let mut servo = hat.servo(&first(SocketId::PWM)).unwrap();
            assert!(hat.servo(&first(SocketId::PWM)).is_err());
            let ranger = hat.distance(&first(SocketId::D22)).unwrap();
            assert!(hat.ranger("D22").is_err());
            let light_sensor = hat.analog(&first(SocketId::A0)).unwrap();
            let screen = hat.screen(&first(SocketId::I2C), COLOR).unwrap();
            assert!(hat.screen(&first(SocketId::I2C), PLAIN).is_err());
            assert!(hat.analog(&first(SocketId::A0)).is_err());
            assert!(
                hat.analog(&first(SocketId::D5)).is_err(),
                "not an analog socket"
            );
            let air = hat.climate(&first(SocketId::D18)).unwrap();
            assert!(hat.dht("D18").is_err());
            assert_eq!(light.is_on(), Ok(false));
            light.set(true).unwrap();
            assert_eq!(light.is_on(), Ok(true), "read back from the pin");
            assert!(pins.level(16));
            buzzer.start(440.0).unwrap();
            servo.turn(90.0).unwrap();
            drop((
                light,
                button,
                buzzer,
                ranger,
                light_sensor,
                screen,
                air,
                servo,
            ));
            assert!(!pins.level(16) && !pins.level(5));
            assert_eq!(pwms.log().last().map(String::as_str), Some("closed"));
        }
        assert!(hat.ranger("D22").is_ok());
        assert!(hat.dht("D18").is_ok());
        hat.all_off().unwrap();
    }
}
