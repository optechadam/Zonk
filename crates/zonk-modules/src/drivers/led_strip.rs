//! LEDs in a row that can each be any color, such as a WS2813 ring or stick, which take their
//! colors as pulses on one wire, in the PWM socket.

use serde::Deserialize;
use zonk_board::{Board, HardwareError, Place, Rgb, SocketKind, Strip, Wire};
use zonk_engine::{Act, Action, Slot, Value};
use zonk_errors::ZonkError;

use super::{Driver, Part, Signal, settings, wire, wrong_part};
use crate::error::Fault;

pub(crate) const DRIVER: Driver = Driver {
    kind: "led_strip",
    socket: SocketKind::Pwm,
    readings: &[],
    actions: &[
        (
            "set_led",
            Action::SetLed,
            &[Slot::Socket, Slot::Led, Slot::Red, Slot::Green, Slot::Blue],
        ),
        (
            "set_all",
            Action::SetAllLeds,
            &[Slot::Socket, Slot::Red, Slot::Green, Slot::Blue],
        ),
        ("off", Action::LedsOff, &[Slot::Socket]),
    ],
    read,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    pin: u8,
    leds: u8,
}

#[derive(Debug)]
struct LedStrip {
    wire: Wire,
    /// How many LEDs it has, numbered from 0.
    leds: u8,
}

/// `NoLeds` for a strip without any.
fn read(name: &str, table: toml::Table) -> Result<Box<dyn Signal>, Fault> {
    let file: File = settings(name, table)?;
    if file.leds == 0 {
        return Err(Fault::NoLeds {
            signal: name.to_owned(),
        });
    }
    Ok(Box::new(LedStrip {
        wire: wire(name, file.pin)?,
        leds: file.leds,
    }))
}

impl Signal for LedStrip {
    fn wire(&self) -> Wire {
        self.wire
    }

    fn connect(
        &self,
        board: &dyn Board,
        place: &Place,
        socket: String,
    ) -> Result<Box<dyn Part>, HardwareError> {
        Ok(Box::new(Connected {
            strip: board.strip(place, self.leds)?,
            colors: vec![Rgb::OFF; usize::from(self.leds)],
            socket,
        }))
    }
}

/// A connected strip, which keeps every LED's color and sends them all each time.
struct Connected {
    strip: Box<dyn Strip>,
    colors: Vec<Rgb>,
    socket: String,
}

impl Part for Connected {
    fn socket(&self) -> &str {
        &self.socket
    }

    fn act(&mut self, act: Act) -> Result<(), ZonkError> {
        match act {
            Act::Led { led, color } => {
                let place = led_place(&self.socket, self.colors.len(), led)?;
                if let Some(shown) = self.colors.get_mut(place) {
                    *shown = color;
                }
            }
            Act::AllLeds(color) => self.colors.fill(color),
            Act::LedsOff => self.colors.fill(Rgb::OFF),
            _ => return Err(wrong_part(&self.socket)),
        }
        Ok(self.strip.show(&self.colors)?)
    }

    fn make_safe(&mut self) -> Result<(), HardwareError> {
        self.colors.fill(Rgb::OFF);
        self.strip.show(&self.colors)
    }
}

/// Where an LED's number is in the strip. `NoSuchLed` for one that isn't a whole number from 0 to
/// one less than the strip's LEDs.
fn led_place(socket: &str, leds: usize, led: f64) -> Result<usize, HardwareError> {
    let whole = |number: usize| f64::from(u32::try_from(number).unwrap_or(0));
    // Adding 0 turns -0, which 0 times -1 gives, into 0.
    let led = led + 0.0;
    let place = (0..leds).find(|number| whole(*number).total_cmp(&led).is_eq());
    place.ok_or_else(|| HardwareError::NoSuchLed {
        socket: socket.to_owned(),
        leds: u8::try_from(leds).unwrap_or(u8::MAX),
        asked: Value::Number(led).to_string(),
    })
}

#[cfg(test)]
mod tests {
    use zonk_board::MemoryBoard;

    use super::*;
    use crate::drivers::{testing::connect, wrong_part};

    const RING: &str = "type = \"led_strip\"\npin = 1\nleds = 255";

    #[test]
    fn a_strip_keeps_each_led_s_color_until_it_is_set_again_and_goes_dark_when_made_safe() {
        let board = MemoryBoard::new();
        let mut strip = connect(&board, "PWM", RING);
        let (red, blue) = (Rgb::new(255, 0, 0), Rgb::new(0, 0, 255));
        let led = |led: f64, color: Rgb| Act::Led { led, color };
        strip.act(led(0.0, red)).unwrap();
        strip.act(led(19.0, blue)).unwrap();
        strip.act(led(0.0, blue)).unwrap();
        strip.act(Act::AllLeds(red)).unwrap();
        strip.act(Act::LedsOff).unwrap();
        strip.act(led(3.0, red)).unwrap();
        assert_eq!(strip.read(), Err(wrong_part("PWM")));
        assert!(!strip.is_sensor());
        assert_eq!(strip.act(Act::Light(true)), Err(wrong_part("PWM")));
        strip.make_safe().unwrap();
        let all_red: Vec<String> = (0..255).map(|led| format!("{led} 255 0 0")).collect();
        assert_eq!(
            board.told(),
            [
                "PWM leds 0 255 0 0".to_owned(),
                "PWM leds 0 255 0 0, 19 0 0 255".into(),
                "PWM leds 0 0 0 255, 19 0 0 255".into(),
                format!("PWM leds {}", all_red.join(", ")),
                "PWM leds dark".into(),
                "PWM leds 3 255 0 0".into(),
                "PWM leds dark".into(),
            ]
        );
    }

    #[test]
    fn a_strip_has_no_led_outside_0_to_254_and_says_so() {
        let board = MemoryBoard::new();
        let mut strip = connect(&board, "PWM", RING);
        for (led, says) in [(255.0, "255"), (300.0, "300"), (2.5, "2.5"), (-1.0, "-1")] {
            let error = strip
                .act(Act::Led {
                    led,
                    color: Rgb::OFF,
                })
                .unwrap_err();
            assert_eq!(
                error.message(),
                format!("The LEDs on PWM are numbered 0 to 254, so there's no LED {says}.")
            );
            assert_eq!(error.kind(), zonk_errors::Kind::Mistake);
        }
        assert_eq!(board.told(), Vec::<String>::new(), "nothing was shown");
        assert_eq!(led_place("PWM", 255, 254.0), Ok(254));
        assert_eq!(led_place("PWM", 20, 19.0), Ok(19));
        assert!(
            led_place("PWM", 20, 20.0).is_err(),
            "a part file can give a shorter strip"
        );
        assert_eq!(led_place("PWM", 20, 0.0), Ok(0));
        assert_eq!(led_place("PWM", 20, -0.0), Ok(0), "0 times -1 is LED 0 too");
    }

    #[test]
    fn a_strip_needs_at_least_one_led_and_a_count_it_can_number() {
        let read = |text: &str| read("lights", toml::from_str(text).unwrap());
        assert_eq!(
            read("pin = 1\nleds = 0").unwrap_err(),
            Fault::NoLeds {
                signal: "lights".into()
            }
        );
        assert!(matches!(
            read("pin = 1\nleds = 256"),
            Err(Fault::NotToml(_))
        ));
        assert!(matches!(read("pin = 1"), Err(Fault::NotToml(_))));
        assert_eq!(
            format!("{:?}", read("pin = 1\nleds = 20").unwrap()),
            "LedStrip { wire: First, leds: 20 }"
        );
    }
}
