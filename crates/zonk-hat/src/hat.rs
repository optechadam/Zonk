//! The Base HAT as a board.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use zonk_board::HardwareError;
use zonk_board::{
    Air, Board, Dimmer, Input, InputSettings, Output, PartKind, Place, Screen, ScreenSettings,
    Sensor, Servo, Sockets, Strip, Tone, Wire,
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
    strip::{self, HelperStrip},
};

/// A Seeed Grove Base HAT on this Pi.
#[derive(Debug)]
pub struct Hat {
    gpio: Gpio,
    rangers: Rangers,
    levels: Levels,
    screens: Lcds,
    servos: Servos,
    /// Where the strip helper listens.
    strip_helper: PathBuf,
}

impl Hat {
    /// Finds the sockets. `GpioUnavailable` if this isn't a Pi or access is denied.
    pub fn open() -> Result<Self, HardwareError> {
        Ok(Self::with(
            Gpio::new(Header::open()?),
            Bus::default(),
            Servos::new(SysfsPwm),
            PathBuf::from(strip::SOCKET),
        ))
    }

    fn with(gpio: Gpio, bus: Bus, servos: Servos, strip_helper: PathBuf) -> Self {
        let bus = Arc::new(Mutex::new(bus));
        Self {
            gpio,
            rangers: Rangers::default(),
            levels: Levels::new(Arc::clone(&bus)),
            screens: Lcds::new(bus),
            servos,
            strip_helper,
        }
    }

    /// The HAT's sockets, whether or not it can be opened.
    #[must_use]
    pub fn all_sockets() -> Sockets {
        Sockets::base_hat()
    }

    /// Turns off every pin that was left as an output and stops the PWM socket's pulses. Tries
    /// them all, then returns the first error.
    pub fn all_off(&self) -> Result<(), HardwareError> {
        let pins = self.gpio.all_off();
        let pwm = self.servos.all_off();
        pins.and(pwm)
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
        PartKind::Climate.check(place)?;
        Ok(Dht::new(self.gpio.open(place, Setup::Pulses)?))
    }

    fn take_ranger(&self, place: &Place) -> Result<Ranger, HardwareError> {
        PartKind::Distance.check(place)?;
        Ok(Ranger::new(self.gpio.open(place, Setup::Output)?))
    }
}

impl Board for Hat {
    fn sockets(&self) -> Sockets {
        Self::all_sockets()
    }

    fn output(&self, place: &Place) -> Result<Box<dyn Output>, HardwareError> {
        PartKind::Output.check(place)?;
        Ok(Box::new(Light(self.gpio.open(place, Setup::Output)?)))
    }

    fn input(
        &self,
        place: &Place,
        settings: InputSettings,
    ) -> Result<Box<dyn Input>, HardwareError> {
        PartKind::Input.check(place)?;
        let InputSettings { pull, invert } = settings;
        let setup = Setup::Switch { pull, invert };
        Ok(Box::new(Button(self.gpio.open(place, setup)?)))
    }

    fn tone(&self, place: &Place) -> Result<Box<dyn Tone>, HardwareError> {
        PartKind::Tone.check(place)?;
        let wired = self.gpio.open(place, Setup::Output)?;
        Ok(Box::new(Buzzer::new(wired.socket, wired)?))
    }

    fn distance(&self, place: &Place) -> Result<Box<dyn Sensor<f64>>, HardwareError> {
        Ok(Box::new(self.rangers.add(self.take_ranger(place)?)?))
    }

    fn analog(&self, place: &Place) -> Result<Box<dyn Sensor<f64>>, HardwareError> {
        PartKind::Analog.check(place)?;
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

    fn dimmer(&self, place: &Place) -> Result<Box<dyn Dimmer>, HardwareError> {
        Ok(Box::new(self.servos.dimmer(place)?))
    }

    /// A strip of LEDs, lit by the strip helper. Only the PWM socket's first wire can time them.
    fn strip(&self, place: &Place, leds: u8) -> Result<Box<dyn Strip>, HardwareError> {
        PartKind::Strip.check(place)?;
        let strip = HelperStrip::connect(&self.strip_helper, &place.socket.to_string(), leds)?;
        Ok(Box::new(strip))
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
    use std::time::Duration;

    use zonk_board::Rgb;

    use crate::{
        bus::testing::FakeBus,
        strip::tests::{Told, helper},
        testing::{FakePins, FakePwms},
    };

    fn hat_with_helper(strip_helper: PathBuf) -> Hat {
        Hat::with(
            Gpio::new(FakePins::default()),
            FakeBus::default().bus(),
            Servos::new(FakePwms::default()),
            strip_helper,
        )
    }

    #[test]
    fn a_strip_of_leds_on_the_pwm_socket_is_lit_by_the_helper() {
        let lights = Told::default();
        let (_folder, path, _helper) = helper(lights.clone(), Duration::from_secs(1));
        let hat = hat_with_helper(path);
        let mut strip = hat
            .strip(&Place::new(SocketId::PWM, Wire::First), 2)
            .unwrap();
        strip.show(&[Rgb::new(0, 128, 255)]).unwrap();
        drop(strip);
        lights.wait_for("let go");
        assert_eq!(
            lights.said(),
            ["show [0 0 0, 0 0 0]", "show [0 128 255]", "let go"]
        );
    }

    #[test]
    fn a_strip_of_leds_says_where_it_looked_when_the_helper_isn_t_running() {
        let hat = hat_with_helper(PathBuf::from("/nowhere/socket"));
        let place = Place::new(SocketId::PWM, Wire::First);
        assert!(matches!(
            hat.strip(&place, 20).err(),
            Some(HardwareError::StripUnavailable { socket, detail })
                if socket == "PWM" && detail.contains("/nowhere/socket")
        ));
    }

    #[test]
    fn a_strip_of_leds_needs_the_pwm_socket_s_first_wire() {
        let hat = hat_with_helper(PathBuf::from("/nowhere/socket"));
        for place in [
            Place::new(SocketId::D5, Wire::First),
            Place::new(SocketId::PWM, Wire::Second),
        ] {
            assert!(matches!(
                hat.strip(&place, 20).err(),
                Some(HardwareError::NoTimingHere { module, .. }) if module == "LED strip"
            ));
        }
    }

    fn hat_with(pins: &FakePins, pwms: &FakePwms) -> Hat {
        Hat::with(
            Gpio::new(pins.clone()),
            FakeBus::default().bus(),
            Servos::new(pwms.clone()),
            PathBuf::from("/nowhere/socket"),
        )
    }

    #[test]
    fn all_off_stops_the_pwm_sockets_pulses_and_gives_the_channel_back() {
        let pins = FakePins::default();
        let pwms = FakePwms::default();
        pins.leave_as_output(26);
        hat_with(&pins, &pwms).all_off().unwrap();
        assert_eq!(pins.log(), ["26 Output", "26 Released"]);
        assert_eq!(pwms.log(), ["open 0", "stop", "stop", "closed"]);
    }

    #[test]
    fn all_off_turns_off_the_pins_when_the_pwm_isnt_there() {
        let pins = FakePins::default();
        let pwms = FakePwms::default();
        pwms.turn_off();
        pins.leave_as_output(26);
        hat_with(&pins, &pwms).all_off().unwrap();
        assert_eq!(pins.log(), ["26 Output", "26 Released"]);
        assert!(pwms.log().is_empty());
    }

    #[test]
    fn all_off_stops_the_pwm_after_a_pin_fails_and_says_what_the_pin_said() {
        let pins = FakePins::default();
        let pwms = FakePwms::default();
        let hat = hat_with(&pins, &pwms);
        pins.leave_as_output(5);
        let light = hat.output(&Place::new(SocketId::D5, Wire::First)).unwrap();
        assert_eq!(
            hat.all_off(),
            Err(HardwareError::SocketBusy {
                socket: "D5".into()
            })
        );
        assert_eq!(pwms.log(), ["open 0", "stop", "stop", "closed"]);
        drop(light);
    }

    #[test]
    fn all_off_says_when_the_pwm_wont_stop_after_turning_off_the_pins() {
        let pins = FakePins::default();
        let pwms = FakePwms::default();
        pwms.fail();
        pins.leave_as_output(26);
        assert_eq!(
            hat_with(&pins, &pwms).all_off(),
            Err(HardwareError::PinFailed {
                socket: "PWM".into(),
                detail: "unplugged".into()
            })
        );
        assert_eq!(pins.log(), ["26 Output", "26 Released"]);
    }

    #[test]
    fn it_takes_each_kind_of_part_only_where_the_base_hat_does() {
        let lights = Told::default();
        let (_folder, path, _helper) = helper(lights, Duration::from_secs(1));
        let hat = hat_with_helper(path);
        for (part, place, said) in zonk_board::placements() {
            assert_eq!(
                zonk_board::try_part(&hat, part, &place),
                said,
                "{part:?} at {place:?}"
            );
        }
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
            PathBuf::from("/nowhere/socket"),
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
            drop(servo);
            let mut dimmer = hat.dimmer(&first(SocketId::PWM)).unwrap();
            assert!(hat.servo(&first(SocketId::PWM)).is_err());
            dimmer.dim(50.0).unwrap();
            assert_eq!(pwms.log().last().map(String::as_str), Some("1000 500"));
            drop((
                light,
                button,
                buzzer,
                ranger,
                light_sensor,
                screen,
                air,
                dimmer,
            ));
            assert!(!pins.level(16) && !pins.level(5));
            assert_eq!(pwms.log().last().map(String::as_str), Some("closed"));
        }
        assert!(hat.ranger("D22").is_ok());
        assert!(hat.dht("D18").is_ok());
        hat.all_off().unwrap();
    }
}
