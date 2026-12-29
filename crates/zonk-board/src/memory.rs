//! A board in memory. It records what it is told and gives back the readings it is given. It
//! takes each kind of part only where the Base HAT does, but doesn't imitate hardware beyond
//! that, so passing a test with it says nothing about the drivers.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex, MutexGuard},
};

use zonk_errors::ZonkError;
use zonk_util::sync::lock;

use crate::{
    Air, Board, Dimmer, HardwareError, Input, InputSettings, Output, PartKind, Place, Rgb, Screen,
    ScreenSettings, Sensor, Servo, Sockets, Strip, Tone, Wire,
};

/// The board. Copies share the same sockets.
#[derive(Debug, Clone, Default)]
pub struct MemoryBoard(Arc<Mutex<State>>);

#[derive(Debug, Default)]
struct State {
    told: Vec<String>,
    taken: BTreeSet<Place>,
    on: BTreeMap<String, bool>,
    lit: BTreeSet<Place>,
    distances: BTreeMap<String, Result<Option<f64>, HardwareError>>,
    levels: BTreeMap<String, Result<Option<f64>, HardwareError>>,
    air: BTreeMap<String, Result<Option<Air>, HardwareError>>,
    broken: BTreeSet<String>,
    /// Sockets whose part panics, once, as it is given back.
    panicky: BTreeSet<String>,
}

impl MemoryBoard {
    /// A board with nothing plugged in.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// What outputs were told, oldest first, such as `D5 440`.
    #[must_use]
    pub fn told(&self) -> Vec<String> {
        self.state().told.clone()
    }

    /// The sockets in use.
    #[must_use]
    pub fn taken(&self) -> Vec<String> {
        let state = self.state();
        state
            .taken
            .iter()
            .map(|place| place.socket.to_string())
            .collect()
    }

    /// Presses or lets go of a button.
    pub fn press(&self, socket: &str, on: bool) {
        self.state().on.insert(socket.into(), on);
    }

    /// Sets what a distance sensor says.
    pub fn set_distance(&self, socket: &str, reading: Result<Option<f64>, HardwareError>) {
        self.state().distances.insert(socket.into(), reading);
    }

    /// Sets what an analog sensor says.
    pub fn set_level(&self, socket: &str, reading: Result<Option<f64>, HardwareError>) {
        self.state().levels.insert(socket.into(), reading);
    }

    /// Sets what a temperature and humidity sensor says.
    pub fn set_air(&self, socket: &str, reading: Result<Option<Air>, HardwareError>) {
        self.state().air.insert(socket.into(), reading);
    }

    /// Makes everything on a socket fail from now on.
    pub fn break_socket(&self, socket: &str) {
        self.state().broken.insert(socket.into());
    }

    /// Makes the next part given back from this socket panic once it is free, as a driver with a
    /// bug might.
    pub fn panic_when_freed(&self, socket: &str) {
        self.state().panicky.insert(socket.into());
    }

    fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.0)
    }

    /// Takes a wire for a part of this kind, where the Base HAT would take it.
    fn take(&self, part: PartKind, place: &Place) -> Result<Box<Taken>, HardwareError> {
        part.check(place)?;
        self.check(place.socket.name())?;
        if !self.state().taken.insert(*place) {
            let socket = place.socket.to_string();
            return Err(HardwareError::SocketBusy { socket });
        }
        Ok(Box::new(Taken {
            board: self.clone(),
            place: *place,
        }))
    }

    fn check(&self, socket: &str) -> Result<(), HardwareError> {
        if self.state().broken.contains(socket) {
            Err(HardwareError::PinFailed {
                socket: socket.into(),
                detail: "broken for a test".into(),
            })
        } else {
            Ok(())
        }
    }
}

impl Board for MemoryBoard {
    fn sockets(&self) -> Sockets {
        // The same as the Base HAT's, so module files can name any of them.
        Sockets::base_hat()
    }

    fn output(&self, place: &Place) -> Result<Box<dyn Output>, HardwareError> {
        Ok(self.take(PartKind::Output, place)?)
    }

    fn input(&self, place: &Place, _: InputSettings) -> Result<Box<dyn Input>, HardwareError> {
        Ok(self.take(PartKind::Input, place)?)
    }

    fn tone(&self, place: &Place) -> Result<Box<dyn Tone>, HardwareError> {
        Ok(self.take(PartKind::Tone, place)?)
    }

    fn distance(&self, place: &Place) -> Result<Box<dyn Sensor<f64>>, HardwareError> {
        Ok(Box::new(MemoryDistance(
            self.take(PartKind::Distance, place)?,
        )))
    }

    fn analog(&self, place: &Place) -> Result<Box<dyn Sensor<f64>>, HardwareError> {
        Ok(Box::new(MemoryLevel(self.take(PartKind::Analog, place)?)))
    }

    fn screen(
        &self,
        place: &Place,
        settings: ScreenSettings,
    ) -> Result<Box<dyn Screen>, HardwareError> {
        let taken = self.take(PartKind::Screen, place)?;
        let backlight = settings.backlight;
        Ok(Box::new(MemoryScreen { taken, backlight }))
    }

    fn climate(&self, place: &Place) -> Result<Box<dyn Sensor<Air>>, HardwareError> {
        Ok(self.take(PartKind::Climate, place)?)
    }

    fn servo(&self, place: &Place) -> Result<Box<dyn Servo>, HardwareError> {
        Ok(self.take(PartKind::Servo, place)?)
    }

    fn dimmer(&self, place: &Place) -> Result<Box<dyn Dimmer>, HardwareError> {
        Ok(self.take(PartKind::Dimmer, place)?)
    }

    fn strip(&self, place: &Place, leds: u8) -> Result<Box<dyn Strip>, HardwareError> {
        let taken = self.take(PartKind::Strip, place)?;
        Ok(Box::new(MemoryStrip { taken, leds }))
    }
}

/// A strip of LEDs, which says which are lit and in what color, counted from 0.
struct MemoryStrip {
    taken: Box<Taken>,
    leds: u8,
}

impl Strip for MemoryStrip {
    fn show(&mut self, colors: &[Rgb]) -> Result<(), HardwareError> {
        if colors.len() > usize::from(self.leds) {
            return Err(HardwareError::PinFailed {
                socket: self.taken.place.socket.to_string(),
                detail: format!("{} colors for {} lights", colors.len(), self.leds),
            });
        }
        let lit: Vec<String> = colors
            .iter()
            .enumerate()
            .filter(|(_, color)| **color != Rgb::OFF)
            .map(|(number, Rgb { red, green, blue })| format!("{number} {red} {green} {blue}"))
            .collect();
        if lit.is_empty() {
            self.taken.tell("leds dark")
        } else {
            self.taken.tell(&format!("leds {}", lit.join(", ")))
        }
    }
}

/// A screen, which says what it shows. Setting a color without a backlight is an error.
struct MemoryScreen {
    taken: Box<Taken>,
    backlight: bool,
}

impl Screen for MemoryScreen {
    fn show(&mut self, line: u8, text: &str) -> Result<(), ZonkError> {
        crate::screen_row(line)?;
        Ok(self.taken.tell(&format!("line {line} {text}"))?)
    }

    fn color(&mut self, red: u8, green: u8, blue: u8) -> Result<(), HardwareError> {
        if !self.backlight {
            let socket = self.taken.place.socket.to_string();
            return Err(HardwareError::NoBacklight { socket });
        }
        self.taken.tell(&format!("color {red} {green} {blue}"))
    }

    fn clear(&mut self) -> Result<(), HardwareError> {
        self.taken.tell("clear")
    }
}

/// One wire in use, whatever it is used for.
struct Taken {
    board: MemoryBoard,
    place: Place,
}

impl Taken {
    fn tell(&self, what: &str) -> Result<(), HardwareError> {
        let socket = self.place.socket.name();
        self.board.check(socket)?;
        let wire = match self.place.wire {
            Wire::First => "",
            Wire::Second => " second wire",
        };
        let line = format!("{socket}{wire} {what}");
        self.board.state().told.push(line);
        Ok(())
    }
}

impl Drop for Taken {
    #[expect(
        clippy::panic,
        reason = "acts out a driver with a bug, for tests of what happens next"
    )]
    fn drop(&mut self) {
        let mut state = self.board.state();
        state.taken.remove(&self.place);
        state.lit.remove(&self.place);
        let panics = state.panicky.remove(self.place.socket.name());
        drop(state);
        if panics {
            panic!(
                "{} panicked as it was given back, for a test",
                self.place.socket
            );
        }
    }
}

impl Output for Taken {
    fn set(&mut self, on: bool) -> Result<(), HardwareError> {
        self.tell(if on { "on" } else { "off" })?;
        let mut state = self.board.state();
        if on {
            state.lit.insert(self.place);
        } else {
            state.lit.remove(&self.place);
        }
        Ok(())
    }

    fn is_on(&mut self) -> Result<bool, HardwareError> {
        self.board.check(self.place.socket.name())?;
        Ok(self.board.state().lit.contains(&self.place))
    }
}

impl Input for Taken {
    fn is_on(&mut self) -> Result<bool, HardwareError> {
        self.board.check(self.place.socket.name())?;
        let state = self.board.state();
        Ok(state
            .on
            .get(self.place.socket.name())
            .copied()
            .unwrap_or(false))
    }
}

impl Tone for Taken {
    fn start(&mut self, hz: f64) -> Result<(), HardwareError> {
        self.tell(&format!("{hz:.0}"))
    }

    fn quiet(&mut self) -> Result<(), HardwareError> {
        self.tell("quiet")
    }

    fn stop(&mut self) -> Result<(), HardwareError> {
        self.tell("stopped")
    }
}

impl Servo for Taken {
    fn turn(&mut self, degrees: f64) -> Result<(), HardwareError> {
        self.tell(&format!("{degrees:.0} degrees"))
    }

    fn relax(&mut self) -> Result<(), HardwareError> {
        self.tell("relaxed")
    }
}

impl Dimmer for Taken {
    fn dim(&mut self, percent: f64) -> Result<(), HardwareError> {
        self.tell(&format!("{percent:.0} percent"))
    }
}

/// A distance sensor in memory, which gives what `set_distance` set.
struct MemoryDistance(Box<Taken>);

impl Sensor<f64> for MemoryDistance {
    fn latest(&mut self) -> Result<Option<f64>, HardwareError> {
        let Self(taken) = self;
        taken.board.check(taken.place.socket.name())?;
        let state = taken.board.state();
        let reading = state.distances.get(taken.place.socket.name()).cloned();
        reading.unwrap_or(Ok(None))
    }
}

/// An analog sensor in memory, which gives what `set_level` set.
struct MemoryLevel(Box<Taken>);

impl Sensor<f64> for MemoryLevel {
    fn latest(&mut self) -> Result<Option<f64>, HardwareError> {
        let Self(taken) = self;
        taken.board.check(taken.place.socket.name())?;
        let state = taken.board.state();
        let reading = state.levels.get(taken.place.socket.name()).cloned();
        reading.unwrap_or(Ok(None))
    }
}

impl Sensor<Air> for Taken {
    fn latest(&mut self) -> Result<Option<Air>, HardwareError> {
        self.board.check(self.place.socket.name())?;
        let state = self.board.state();
        let reading = state.air.get(self.place.socket.name()).cloned();
        reading.unwrap_or(Ok(None))
    }
}

#[cfg(test)]
mod tests {
    use zonk_errors::Internal;

    use crate::SocketId;

    use super::*;

    /// A screen whose light can change color, and one whose light can't.
    const COLOR: ScreenSettings = ScreenSettings { backlight: true };
    const PLAIN: ScreenSettings = ScreenSettings { backlight: false };

    /// A Grove button: pulled up, and low when pressed.
    const BUTTON: InputSettings = InputSettings {
        pull: crate::Pull::Up,
        invert: true,
    };

    #[test]
    fn it_takes_each_kind_of_part_only_where_the_base_hat_does() {
        let board = MemoryBoard::new();
        for (part, place, said) in crate::placements() {
            assert_eq!(
                crate::try_part(&board, part, &place),
                said,
                "{part:?} at {place:?}"
            );
            assert!(
                board.taken().is_empty(),
                "{part:?} at {place:?} was given back"
            );
        }
    }

    #[test]
    fn a_wire_belongs_to_one_user_until_it_is_dropped() {
        let board = MemoryBoard::new();
        let first = Place::new(SocketId::D16, Wire::First);
        let mut light = board.output(&first).unwrap();
        let busy = board.tone(&first).err();
        assert_eq!(
            busy,
            Some(HardwareError::SocketBusy {
                socket: "D16".into()
            })
        );
        let button = board
            .input(&Place::new(SocketId::D16, Wire::Second), BUTTON)
            .unwrap();
        assert_eq!(board.taken(), ["D16", "D16"]);
        light.set(true).unwrap();
        drop((light, button));
        assert!(board.taken().is_empty());
        assert!(board.output(&first).is_ok());
        assert_eq!(board.told(), ["D16 on"]);
    }

    #[test]
    fn it_gives_back_the_readings_it_was_given() {
        let board = MemoryBoard::new();
        let mut button = board
            .input(&Place::new(SocketId::D16, Wire::Second), BUTTON)
            .unwrap();
        assert_eq!(button.is_on(), Ok(false));
        board.press("D16", true);
        assert_eq!(button.is_on(), Ok(true));
        let mut ranger = board
            .distance(&Place::new(SocketId::D22, Wire::First))
            .unwrap();
        assert_eq!(ranger.latest(), Ok(None));
        board.set_distance("D22", Ok(Some(12.0)));
        assert_eq!(ranger.latest(), Ok(Some(12.0)));
        let mut light = board
            .analog(&Place::new(SocketId::A0, Wire::First))
            .unwrap();
        assert_eq!(light.latest(), Ok(None));
        board.set_level("A0", Ok(Some(55.0)));
        assert_eq!(light.latest(), Ok(Some(55.0)));
        let mut air = board
            .climate(&Place::new(SocketId::D5, Wire::First))
            .unwrap();
        assert_eq!(air.latest(), Ok(None));
        let warm = Air {
            celsius: 24.0,
            humidity: 40.0,
        };
        board.set_air("D5", Ok(Some(warm)));
        assert_eq!(air.latest(), Ok(Some(warm)));
        board.break_socket("A0");
        assert!(light.latest().is_err());
        board.break_socket("D5");
        assert!(air.latest().is_err());
    }

    #[test]
    fn a_distance_and_a_level_are_kept_apart() {
        let board = MemoryBoard::new();
        let mut ranger = board
            .distance(&Place::new(SocketId::D22, Wire::First))
            .unwrap();
        board.set_level("D22", Ok(Some(55.0)));
        assert_eq!(ranger.latest(), Ok(None));
        let mut level = board
            .analog(&Place::new(SocketId::A0, Wire::First))
            .unwrap();
        board.set_level("A0", Ok(Some(40.0)));
        board.set_distance("A0", Ok(Some(12.0)));
        assert_eq!(level.latest(), Ok(Some(40.0)));
        assert_eq!(ranger.latest(), Ok(None));
    }

    #[test]
    fn an_output_says_whether_it_is_on() {
        let board = MemoryBoard::new();
        let mut relay = board
            .output(&Place::new(SocketId::D5, Wire::First))
            .unwrap();
        assert_eq!(relay.is_on(), Ok(false));
        relay.set(true).unwrap();
        assert_eq!(relay.is_on(), Ok(true));
        relay.set(false).unwrap();
        assert_eq!(relay.is_on(), Ok(false));
        relay.set(true).unwrap();
        drop(relay);
        let mut again = board
            .output(&Place::new(SocketId::D5, Wire::First))
            .unwrap();
        assert_eq!(again.is_on(), Ok(false), "a dropped output is off");
        board.break_socket("D5");
        assert!(again.is_on().is_err());
    }

    #[test]
    fn a_servo_says_its_angle_and_when_it_relaxes() {
        let board = MemoryBoard::new();
        let mut servo = board
            .servo(&Place::new(SocketId::PWM, Wire::First))
            .unwrap();
        assert!(
            board
                .servo(&Place::new(SocketId::PWM, Wire::First))
                .is_err()
        );
        servo.turn(90.0).unwrap();
        servo.turn(12.4).unwrap();
        servo.relax().unwrap();
        board.break_socket("PWM");
        assert!(servo.turn(0.0).is_err());
        assert_eq!(
            board.told(),
            ["PWM 90 degrees", "PWM 12 degrees", "PWM relaxed"]
        );
        drop(servo);
        assert_eq!(board.taken(), Vec::<String>::new());
    }

    #[test]
    fn a_dimmer_says_how_much_of_the_time_it_is_on() {
        let board = MemoryBoard::new();
        let place = Place::new(SocketId::PWM, Wire::First);
        let mut dimmer = board.dimmer(&place).unwrap();
        assert!(board.dimmer(&place).is_err(), "one part on a socket");
        assert!(board.servo(&place).is_err(), "and not a servo beside it");
        dimmer.dim(50.0).unwrap();
        dimmer.dim(12.4).unwrap();
        dimmer.dim(0.0).unwrap();
        board.break_socket("PWM");
        assert!(dimmer.dim(100.0).is_err());
        assert_eq!(
            board.told(),
            ["PWM 50 percent", "PWM 12 percent", "PWM 0 percent"]
        );
        drop(dimmer);
        assert_eq!(board.taken(), Vec::<String>::new());
    }

    #[test]
    fn a_strip_says_which_leds_are_lit_and_in_what_color() {
        let board = MemoryBoard::new();
        let place = Place::new(SocketId::PWM, Wire::First);
        let mut strip = board.strip(&place, 3).unwrap();
        assert!(board.strip(&place, 3).is_err(), "one part on a socket");
        let red = Rgb::new(255, 0, 0);
        strip.show(&[red, Rgb::OFF, Rgb::new(0, 0, 9)]).unwrap();
        strip.show(&[Rgb::OFF; 3]).unwrap();
        strip.show(&[]).unwrap();
        assert!(strip.show(&[red; 4]).is_err(), "more colors than lights");
        board.break_socket("PWM");
        assert!(strip.show(&[red]).is_err());
        assert_eq!(
            board.told(),
            [
                "PWM leds 0 255 0 0, 2 0 0 9",
                "PWM leds dark",
                "PWM leds dark"
            ]
        );
        drop(strip);
        assert_eq!(board.taken(), Vec::<String>::new());
    }

    #[test]
    fn a_strip_as_long_as_a_strip_can_be_numbers_its_last_led_254() {
        let board = MemoryBoard::new();
        let mut strip = board
            .strip(&Place::new(SocketId::PWM, Wire::First), 255)
            .unwrap();
        let mut colors = vec![Rgb::OFF; 255];
        colors.push(Rgb::new(1, 2, 3));
        colors.remove(0);
        strip.show(&colors).unwrap();
        assert_eq!(board.told(), ["PWM leds 254 1 2 3"]);
    }

    #[test]
    fn it_has_the_base_hats_sockets() {
        let sockets = MemoryBoard::new().sockets();
        assert_eq!(sockets, Sockets::base_hat());
        // The PWM socket is the servo's: its first pin belongs to the Pi's PWM.
        assert!(!sockets.digital.contains(&"PWM".to_owned()));
    }

    #[test]
    fn a_screen_says_what_it_shows_and_needs_a_backlight_for_color() {
        let board = MemoryBoard::new();
        let mut plain = board
            .screen(&Place::new(SocketId::I2C, Wire::First), PLAIN)
            .unwrap();
        assert!(
            board
                .screen(&Place::new(SocketId::I2C, Wire::First), COLOR)
                .is_err()
        );
        plain.show(1, "hello").unwrap();
        for line in [0, 3] {
            assert!(
                matches!(
                    plain
                        .show(line, "lost")
                        .as_ref()
                        .map_err(ZonkError::downcast_ref::<Internal>),
                    Err(Some(Internal { .. }))
                ),
                "line {line}"
            );
        }
        assert_eq!(
            plain.color(0, 0, 255),
            Err(HardwareError::NoBacklight {
                socket: "I2C".into()
            })
        );
        plain.clear().unwrap();
        drop(plain);
        let mut colored = board
            .screen(&Place::new(SocketId::I2C, Wire::First), COLOR)
            .unwrap();
        colored.color(0, 128, 255).unwrap();
        assert_eq!(
            board.told(),
            ["I2C line 1 hello", "I2C clear", "I2C color 0 128 255"]
        );
    }

    #[test]
    fn a_broken_socket_fails() {
        let board = MemoryBoard::new();
        let mut buzzer = board.tone(&Place::new(SocketId::D5, Wire::Second)).unwrap();
        buzzer.start(440.4).unwrap();
        buzzer.quiet().unwrap();
        board.break_socket("D5");
        assert!(buzzer.stop().is_err());
        assert!(
            board
                .output(&Place::new(SocketId::D5, Wire::First))
                .is_err()
        );
        assert_eq!(board.told(), ["D5 second wire 440", "D5 second wire quiet"]);
    }

    #[test]
    fn a_part_can_panic_once_as_it_is_given_back() {
        let board = MemoryBoard::new();
        board.panic_when_freed("D16");
        let light = board
            .output(&Place::new(SocketId::D16, Wire::First))
            .unwrap();
        let dropped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(light)));
        assert!(dropped.is_err());
        assert!(board.taken().is_empty());
        drop(
            board
                .output(&Place::new(SocketId::D16, Wire::First))
                .unwrap(),
        );
    }

    #[test]
    fn every_sensor_fails_once_its_socket_breaks() {
        let board = MemoryBoard::new();
        let broken = || HardwareError::PinFailed {
            socket: "D22".into(),
            detail: "broken for a test".into(),
        };
        let mut ranger = board
            .distance(&Place::new(SocketId::D22, Wire::First))
            .unwrap();
        board.set_distance("D22", Ok(Some(12.0)));
        assert_eq!(ranger.latest(), Ok(Some(12.0)));
        let mut level = board
            .analog(&Place::new(SocketId::A0, Wire::First))
            .unwrap();
        let mut air = board
            .climate(&Place::new(SocketId::D5, Wire::First))
            .unwrap();
        board.break_socket("D22");
        board.break_socket("A0");
        board.break_socket("D5");
        assert_eq!(ranger.latest(), Err(broken()));
        assert!(level.latest().is_err());
        assert!(air.latest().is_err());
    }
}
