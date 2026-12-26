//! What can go wrong with the board, its sockets and the parts plugged into them.

use thiserror::Error;
use zonk_errors::{Kind, Problem};

/// Why the board or a part on it failed.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum HardwareError {
    /// The computer's pins can't be opened.
    #[error("gpio_unavailable detail={detail:?}")]
    GpioUnavailable {
        /// What the system reported.
        detail: String,
    },
    /// No socket has this name.
    #[error("unknown_socket name={name:?}")]
    UnknownSocket {
        /// The name that was asked for.
        name: String,
    },
    /// A part that needs the Pi's own timing is on a socket, or a wire, that has none.
    #[error("no_timing_here module={module:?} socket={socket}")]
    NoTimingHere {
        /// The module's name.
        module: String,
        /// The socket that was picked.
        socket: String,
    },
    /// Another program is using the socket.
    #[error("socket_busy socket={socket}")]
    SocketBusy {
        /// The name printed on the board.
        socket: String,
    },
    /// Reading or changing a socket's pin failed.
    #[error("pin_failed socket={socket} detail={detail:?}")]
    PinFailed {
        /// The name printed on the board.
        socket: String,
        /// What the system reported.
        detail: String,
    },
    /// An output didn't confirm that it is off.
    #[error("output_not_safe socket={socket}")]
    OutputNotSafe {
        /// The name printed on the board.
        socket: String,
    },
    /// A distance sensor didn't answer several times in a row.
    #[error("sensor_no_echo socket={socket} misses={misses}")]
    SensorNoEcho {
        /// The name printed on the board.
        socket: String,
        /// Failed readings in a row.
        misses: u32,
    },
    /// The Pi was too busy to time a distance sensor's echoes.
    #[error("sensor_too_late socket={socket}")]
    SensorTooLate {
        /// The name printed on the board.
        socket: String,
    },
    /// A temperature and humidity sensor gave no good reading several times in a row.
    #[error("climate_no_answer socket={socket} misses={misses}")]
    ClimateNoAnswer {
        /// The name printed on the board.
        socket: String,
        /// Failed readings in a row.
        misses: u32,
    },
    /// A screen on the I2C bus doesn't answer.
    #[error("screen_missing socket={socket}")]
    ScreenMissing {
        /// The name printed on the board.
        socket: String,
    },
    /// A block sets a backlight color, but the screen has no color backlight.
    #[error("no_backlight socket={socket}")]
    NoBacklight {
        /// The name printed on the board.
        socket: String,
    },
    /// The analog and I2C sockets can't be reached.
    #[error("bus_unavailable detail={detail:?}")]
    BusUnavailable {
        /// What the system reported.
        detail: String,
    },
    /// The Pi's PWM, which a servo needs, isn't turned on. It is, once the Pi restarts after
    /// Zonk is installed.
    #[error("pwm_off socket={socket} detail={detail:?}")]
    PwmOff {
        /// The name printed on the board.
        socket: String,
        /// What the system reported.
        detail: String,
    },
    /// What drives a strip of LEDs, such as a ring or a stick, can't be reached.
    #[error("strip_unavailable socket={socket} detail={detail:?}")]
    StripUnavailable {
        /// The name printed on the board.
        socket: String,
        /// What went wrong.
        detail: String,
    },
    /// A block asked for an LED the strip doesn't have.
    #[error("no_such_led socket={socket} leds={leds} asked={asked}")]
    NoSuchLed {
        /// The name printed on the board.
        socket: String,
        /// How many LEDs the strip has, numbered from 0.
        leds: u8,
        /// The number asked for, as the kid would see it.
        asked: String,
    },
}

impl Problem for HardwareError {
    fn code(&self) -> &'static str {
        match self {
            Self::GpioUnavailable { .. } => "gpio_unavailable",
            Self::UnknownSocket { .. } => "unknown_socket",
            Self::NoTimingHere { .. } => "no_timing_here",
            Self::SocketBusy { .. } => "socket_busy",
            Self::PinFailed { .. } => "pin_failed",
            Self::OutputNotSafe { .. } => "output_not_safe",
            Self::SensorNoEcho { .. } => "sensor_no_echo",
            Self::SensorTooLate { .. } => "sensor_too_late",
            Self::ClimateNoAnswer { .. } => "climate_no_answer",
            Self::ScreenMissing { .. } => "screen_missing",
            Self::NoBacklight { .. } => "no_backlight",
            Self::BusUnavailable { .. } => "bus_unavailable",
            Self::PwmOff { .. } => "pwm_off",
            Self::StripUnavailable { .. } => "strip_unavailable",
            Self::NoSuchLed { .. } => "no_such_led",
        }
    }

    fn message(&self) -> String {
        match self {
            Self::GpioUnavailable { .. } => {
                "I can't reach the sockets. Is the green board pushed all the way onto the Pi?"
                    .into()
            }
            Self::UnknownSocket { name } => {
                format!("I don't have a socket called {name}. Check the name printed on the board.")
            }
            Self::NoTimingHere { module, socket } => {
                format!("The {module} can't use {socket}. Pick another socket on this block.")
            }
            Self::SocketBusy { socket } => {
                format!("Something else is using {socket}. Stop it first, then try again.")
            }
            Self::PinFailed { socket, .. } => {
                format!("I lost touch with {socket}. Unplug it, plug it back in and try again.")
            }
            Self::OutputNotSafe { socket } => {
                format!("I couldn't turn off {socket}. Unplug it, then turn the Pi off and on.")
            }
            Self::SensorNoEcho { socket, .. } => {
                format!("I can't hear the distance sensor on {socket}. Is it plugged in?")
            }
            Self::SensorTooLate { socket } => format!(
                "The Pi is too busy to measure distance on {socket}. Try stopping another project."
            ),
            Self::ClimateNoAnswer { socket, .. } => format!(
                "I can't hear the temperature sensor on {socket}. Check its cable is pushed in."
            ),
            Self::ScreenMissing { socket } => format!(
                "I can't find the screen on {socket}. Check its cable is pushed in, then try again."
            ),
            Self::NoBacklight { socket } => format!(
                "The screen on {socket} has no color light. Take out the color block, or use the \
                 LCD RGB Backlight screen."
            ),
            Self::BusUnavailable { .. } => {
                "I can't reach the analog and I2C sockets. Unplug what's in them and try again."
                    .into()
            }
            Self::PwmOff { socket, .. } => format!(
                "The {socket} socket isn't ready for a servo yet. Restart the Pi once, then try \
                 again."
            ),
            Self::StripUnavailable { socket, .. } => {
                format!("I can't light the LEDs on {socket}. Restart the Pi, then try again.")
            }
            Self::NoSuchLed {
                socket,
                leds,
                asked,
            } => {
                let last = leds.saturating_sub(1);
                format!("The LEDs on {socket} are numbered 0 to {last}, so there's no LED {asked}.")
            }
        }
    }

    fn kind(&self) -> Kind {
        match self {
            Self::SocketBusy { .. } => Kind::Clash,
            // The parts or the Pi failed. Nothing a page sends can cause these.
            Self::GpioUnavailable { .. }
            | Self::PinFailed { .. }
            | Self::OutputNotSafe { .. }
            | Self::SensorNoEcho { .. }
            | Self::SensorTooLate { .. }
            | Self::ClimateNoAnswer { .. }
            | Self::ScreenMissing { .. }
            | Self::BusUnavailable { .. }
            | Self::PwmOff { .. }
            | Self::StripUnavailable { .. } => Kind::PiFailed,
            // The blocks name a socket or ask for something the part can't do.
            Self::UnknownSocket { .. }
            | Self::NoTimingHere { .. }
            | Self::NoBacklight { .. }
            | Self::NoSuchLed { .. } => Kind::Mistake,
        }
    }
}

/// Every error of this area, one of each, for the tests that check them all.
#[cfg(any(test, feature = "test-fixtures"))]
#[must_use]
pub fn every_error() -> Vec<HardwareError> {
    let (socket, detail) = (|| "D5".to_owned(), || "ERRNO 5".to_owned());
    zonk_errors::every![HardwareError:
        GpioUnavailable { detail: detail() },
        UnknownSocket { name: "D7".into() },
        NoTimingHere {
            module: "servo".into(),
            socket: socket(),
        },
        SocketBusy { socket: socket() },
        PinFailed {
            socket: socket(),
            detail: detail(),
        },
        OutputNotSafe { socket: socket() },
        SensorNoEcho {
            socket: socket(),
            misses: 3,
        },
        SensorTooLate { socket: socket() },
        ClimateNoAnswer {
            socket: socket(),
            misses: 5,
        },
        ScreenMissing {
            socket: "I2C".into(),
        },
        NoBacklight {
            socket: "I2C".into(),
        },
        BusUnavailable { detail: detail() },
        PwmOff {
            socket: "PWM".into(),
            detail: detail(),
        },
        StripUnavailable {
            socket: "PWM".into(),
            detail: detail(),
        },
        NoSuchLed {
            socket: "PWM".into(),
            leds: 20,
            asked: "2.5".into(),
        },
    ]
}

#[cfg(test)]
mod tests {
    use zonk_errors::{ZonkError, testing::check_every};

    use super::*;

    #[test]
    fn every_error_has_its_own_code_and_a_short_plain_message() {
        let errors: Vec<ZonkError> = every_error().into_iter().map(ZonkError::from).collect();
        check_every(&errors, &[]);
    }

    #[test]
    fn each_error_has_a_kind() {
        let kinds: Vec<(&str, Kind)> = every_error()
            .iter()
            .map(|error| (error.code(), error.kind()))
            .collect();
        assert_eq!(
            kinds,
            [
                ("gpio_unavailable", Kind::PiFailed),
                ("unknown_socket", Kind::Mistake),
                ("no_timing_here", Kind::Mistake),
                ("socket_busy", Kind::Clash),
                ("pin_failed", Kind::PiFailed),
                ("output_not_safe", Kind::PiFailed),
                ("sensor_no_echo", Kind::PiFailed),
                ("sensor_too_late", Kind::PiFailed),
                ("climate_no_answer", Kind::PiFailed),
                ("screen_missing", Kind::PiFailed),
                ("no_backlight", Kind::Mistake),
                ("bus_unavailable", Kind::PiFailed),
                ("pwm_off", Kind::PiFailed),
                ("strip_unavailable", Kind::PiFailed),
                ("no_such_led", Kind::Mistake),
            ]
        );
    }
}
