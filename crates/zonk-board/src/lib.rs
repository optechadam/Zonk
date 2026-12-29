//! What a board with sockets can do, whichever board it is.

mod error;
#[cfg(any(test, feature = "memory"))]
mod memory;
mod part;
mod socket;

pub use error::HardwareError;
#[cfg(any(test, feature = "test-fixtures"))]
pub use error::every_error;
#[cfg(any(test, feature = "memory"))]
pub use memory::MemoryBoard;
pub use part::PartKind;
#[cfg(any(test, feature = "test-fixtures"))]
pub use part::{placements, try_part};
pub use socket::{SocketId, SocketKind};
use zonk_errors::{Internal, ZonkError};

/// One of the two signal wires in a socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Wire {
    /// The first, or yellow, wire.
    First,
    /// The second, or white, wire.
    Second,
}

/// Where something is plugged in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Place {
    /// The socket.
    pub socket: SocketId,
    /// The wire in that socket.
    pub wire: Wire,
}

impl Place {
    /// The wire in this socket.
    #[must_use]
    pub const fn new(socket: SocketId, wire: Wire) -> Self {
        Self { socket, wire }
    }
}

/// What an input reads when nothing drives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pull {
    /// High.
    Up,
    /// Low.
    Down,
    /// Whatever the module's own parts make it.
    None,
}

/// How an input module is wired, given to its driver when it is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputSettings {
    /// What it reads when nothing drives it.
    pub pull: Pull,
    /// Whether low means on, for modules that are low when on.
    pub invert: bool,
}

/// What kind of text screen a module is, given to its driver when it is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ScreenSettings {
    /// Whether its light can change color.
    pub backlight: bool,
}

/// The names of a board's sockets, by the kind of module that fits each.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sockets {
    /// For modules that turn a pin on and off or read one, such as a button.
    pub digital: Vec<String>,
    /// For modules that give a level, such as a light sensor.
    pub analog: Vec<String>,
    /// For modules on the I2C bus, such as a screen.
    pub i2c: Vec<String>,
    /// For modules that need a steady pulse, such as a servo or a dimmed light.
    pub pwm: Vec<String>,
}

/// A board with sockets. Taking a wire that is in use is a `SocketBusy` error. Dropping what a
/// method returns turns it off and gives the wire back. Every project's thread uses the same one.
pub trait Board: Send + Sync {
    /// The names of its sockets.
    fn sockets(&self) -> Sockets;
    /// Something to turn on and off. Starts off.
    fn output(&self, place: &Place) -> Result<Box<dyn Output>, HardwareError>;
    /// Something that is on or off, such as a button.
    fn input(
        &self,
        place: &Place,
        settings: InputSettings,
    ) -> Result<Box<dyn Input>, HardwareError>;
    /// A buzzer. Starts silent.
    fn tone(&self, place: &Place) -> Result<Box<dyn Tone>, HardwareError>;
    /// An ultrasonic distance sensor. It measures in centimeters, up to [`FURTHEST_CM`].
    fn distance(&self, place: &Place) -> Result<Box<dyn Sensor<f64>>, HardwareError>;
    /// Something that gives a level, in an analog socket, from 0 to [`HIGHEST_LEVEL`].
    fn analog(&self, place: &Place) -> Result<Box<dyn Sensor<f64>>, HardwareError>;
    /// A text screen on the I2C bus. Starts blank.
    fn screen(
        &self,
        place: &Place,
        settings: ScreenSettings,
    ) -> Result<Box<dyn Screen>, HardwareError>;
    /// A temperature and humidity sensor, read in the background.
    fn climate(&self, place: &Place) -> Result<Box<dyn Sensor<Air>>, HardwareError>;
    /// A servo. Starts limp, until it is told an angle.
    fn servo(&self, place: &Place) -> Result<Box<dyn Servo>, HardwareError>;
    /// Something that is on for part of the time, many times a second, such as a light to dim.
    /// Starts off.
    fn dimmer(&self, place: &Place) -> Result<Box<dyn Dimmer>, HardwareError>;
    /// A strip of `leds` LEDs that can each be any color, such as a ring or a stick. Starts dark.
    fn strip(&self, place: &Place, leds: u8) -> Result<Box<dyn Strip>, HardwareError>;
}

/// A light or relay.
pub trait Output: Send {
    /// Turns it on or off. It has happened when this returns.
    fn set(&mut self, on: bool) -> Result<(), HardwareError>;
    /// Whether its pin is on now, read back from the pin. A relay that is on but has nothing
    /// plugged in reads on too: only the pin can be read.
    fn is_on(&mut self) -> Result<bool, HardwareError>;
}

/// A button or other switch.
pub trait Input: Send {
    /// Whether it is on now.
    fn is_on(&mut self) -> Result<bool, HardwareError>;
}

/// A buzzer.
pub trait Tone: Send {
    /// Starts a tone, replacing the last one. Doesn't wait.
    fn start(&mut self, hz: f64) -> Result<(), HardwareError>;
    /// Asks for silence. Doesn't wait.
    fn quiet(&mut self) -> Result<(), HardwareError>;
    /// Stops, and waits until it is certainly silent.
    fn stop(&mut self) -> Result<(), HardwareError>;
}

/// A servo, which turns its arm to an angle and holds it there.
pub trait Servo: Send {
    /// Turns to an angle from 0 to 180 degrees, and holds it. Doesn't wait for the arm to get
    /// there.
    fn turn(&mut self, degrees: f64) -> Result<(), HardwareError>;
    /// Stops holding, so the arm can be turned by hand. It has happened when this returns.
    fn relax(&mut self) -> Result<(), HardwareError>;
}

/// Something switched on and off many times a second, too fast to see, such as a light. The
/// more of the time it is on, the brighter it looks.
pub trait Dimmer: Send {
    /// Keeps it on for this much of the time, from 0, off, to 100 percent, on all the time. A
    /// number past either end goes to that end. It has happened when this returns.
    fn dim(&mut self, percent: f64) -> Result<(), HardwareError>;
}

/// A color, mixed from red, green and blue, each from 0 to 255.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rgb {
    /// How much red.
    pub red: u8,
    /// How much green.
    pub green: u8,
    /// How much blue.
    pub blue: u8,
}

impl From<[u8; 3]> for Rgb {
    /// Red, green and blue, in that order.
    fn from([red, green, blue]: [u8; 3]) -> Self {
        Self::new(red, green, blue)
    }
}

impl Rgb {
    /// No light at all.
    pub const OFF: Self = Self::new(0, 0, 0);

    /// A color from its three parts.
    #[must_use]
    pub const fn new(red: u8, green: u8, blue: u8) -> Self {
        Self { red, green, blue }
    }
}

/// LEDs in a row on one wire, each of which can be any color, such as the Grove RGB LED Ring or
/// RGB LED Stick. A ring is a strip with its ends joined.
pub trait Strip: Send {
    /// Shows these colors, the first on the first light, in place of what was there. A list
    /// shorter than the strip leaves the rest dark. It has happened when this returns.
    fn show(&mut self, colors: &[Rgb]) -> Result<(), HardwareError>;
}

/// The furthest a distance sensor measures, in centimeters. It reads this when nothing is in
/// range.
pub const FURTHEST_CM: u16 = 350;

/// Levels, such as light or moisture, run from 0 to this.
pub const HIGHEST_LEVEL: u16 = 100;

/// The lowest tone a buzzer plays, in hertz. Lower ones are clicks.
pub const LOWEST_HZ: f64 = 20.0;
/// The highest tone a buzzer plays, in hertz. Higher ones are too quiet and too shrill.
pub const HIGHEST_HZ: f64 = 5_000.0;

/// A servo turns from 0 to this many degrees.
pub const MOST_DEGREES: f64 = 180.0;

/// A dimmer is on from 0 to this many percent of the time.
pub const MOST_PERCENT: f64 = 100.0;

/// A sensor that measures by itself in the background, such as a distance sensor, a light
/// sensor or a temperature sensor. `T` is what it measures; the [`Board`] method that gives it
/// says in what unit.
pub trait Sensor<T>: Send {
    /// The newest measurement. `None` before the first one.
    fn latest(&mut self) -> Result<Option<T>, HardwareError>;
}

/// What a temperature and humidity sensor measured.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Air {
    /// The temperature in degrees Celsius.
    pub celsius: f64,
    /// The relative humidity, from 0 to 100 percent.
    pub humidity: f64,
}

/// How many lines of text every screen Zonk drives has.
pub const SCREEN_LINES: usize = 2;

/// Which row a line, counted from 1, is on a screen, counted from 0. `Internal` for a line the
/// screen doesn't have: blocks only offer the lines there are, so it is a mistake inside Zonk.
pub fn screen_row(line: u8) -> Result<usize, ZonkError> {
    usize::from(line)
        .checked_sub(1)
        .filter(|row| *row < SCREEN_LINES)
        .ok_or_else(|| {
            ZonkError::from(Internal {
                detail: format!("line {line} on a screen with {SCREEN_LINES} lines"),
            })
        })
}

/// A screen that shows lines of text.
pub trait Screen: Send {
    /// Shows text on a line, counted from 1, in place of what was there. Doesn't wait.
    /// `Internal` for a line the screen doesn't have.
    fn show(&mut self, line: u8, text: &str) -> Result<(), ZonkError>;
    /// Sets the backlight's color, each from 0 to 255. Doesn't wait.
    fn color(&mut self, red: u8, green: u8, blue: u8) -> Result<(), HardwareError>;
    /// Clears the text and turns a color backlight off, and waits until that is certain.
    fn clear(&mut self) -> Result<(), HardwareError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_a_socket_and_a_wire() {
        let place = Place::new(SocketId::D16, Wire::Second);
        assert_eq!(place.socket.name(), "D16");
        assert_eq!(place.wire, Wire::Second);
        assert_ne!(Place::new(SocketId::D16, Wire::First), place);
    }

    #[test]
    fn three_numbers_make_a_color_as_red_green_and_blue() {
        assert_eq!(Rgb::from([255, 0, 12]), Rgb::new(255, 0, 12));
        assert_eq!(Rgb::from([0, 0, 0]), Rgb::OFF);
    }

    #[test]
    fn a_screen_line_counted_from_1_is_a_row_counted_from_0() {
        assert_eq!(screen_row(1), Ok(0));
        assert_eq!(screen_row(2), Ok(1));
        for line in [0, 3, u8::MAX] {
            assert!(
                matches!(
                    screen_row(line)
                        .as_ref()
                        .map_err(ZonkError::downcast_ref::<Internal>),
                    Err(Some(Internal { .. }))
                ),
                "line {line}"
            );
        }
    }
}
