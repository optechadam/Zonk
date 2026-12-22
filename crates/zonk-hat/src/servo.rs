//! A servo on the Pi's own PWM, which sends a steady pulse without the processor's help.
//!
//! A servo looks at a pulse every 20 ms: the longer the pulse, the further round its arm turns.

use std::{
    fmt,
    sync::{Arc, Mutex},
    time::Duration,
};

use zonk_board::HardwareError;
use zonk_board::{Place, Servo, Wire};
use zonk_util::sync::lock;

use crate::socket::Socket;

/// How often a servo wants a pulse.
const PERIOD: Duration = Duration::from_millis(20);
/// The pulse for 0 degrees. Tried on the Grove servo: 0.6 to 2.4 ms swings it end to end.
const NO_TURN_MICROS: f64 = 600.0;
/// How much longer the pulse gets for each degree.
const MICROS_PER_DEGREE: f64 = 10.0;
const MOST_DEGREES: f64 = 180.0;

/// What the system said when the PWM couldn't be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PwmFault(pub(crate) String);

/// The Pi's PWM channels.
pub(crate) trait Pwms: fmt::Debug + Send + Sync {
    /// Takes a channel. Dropping it stops its pulses and gives it back.
    fn open(&self, channel: u32) -> Result<Box<dyn PwmLine>, PwmFault>;
}

/// One PWM channel that was taken.
pub(crate) trait PwmLine: fmt::Debug + Send {
    /// Sends a pulse this long once every period, from now on.
    fn pulse(&mut self, period: Duration, high: Duration) -> Result<(), PwmFault>;
    /// Stops the pulses.
    fn stop(&mut self) -> Result<(), PwmFault>;
}

/// The servos, one on each socket that has a PWM channel.
#[derive(Debug, Clone)]
pub(crate) struct Servos {
    pwms: Arc<dyn Pwms>,
    taken: Arc<Mutex<bool>>,
}

impl Servos {
    pub(crate) fn new(pwms: impl Pwms + 'static) -> Self {
        Self {
            pwms: Arc::new(pwms),
            taken: Arc::default(),
        }
    }

    /// Takes the servo on a socket. Only the PWM socket's first wire has a channel.
    pub(crate) fn add(&self, place: &Place) -> Result<Arm, HardwareError> {
        let socket = Socket::try_from(place.socket)?;
        let name = socket.to_string();
        // Only the PWM socket's first wire has a PWM channel.
        if socket != Socket::Pwm || place.wire != Wire::First {
            return Err(HardwareError::WrongSocket {
                module: "servo".into(),
                socket: name,
            });
        }
        let mut taken = lock(&self.taken);
        if *taken {
            return Err(HardwareError::SocketBusy { socket: name });
        }
        let line = self
            .pwms
            .open(0)
            .map_err(|PwmFault(detail)| HardwareError::PwmOff {
                socket: name.clone(),
                detail,
            })?;
        *taken = true;
        Ok(Arm {
            line,
            socket: name,
            taken: Arc::clone(&self.taken),
        })
    }
}

/// A servo that was taken. Dropping it lets the arm go limp and gives the socket back.
#[derive(Debug)]
pub(crate) struct Arm {
    line: Box<dyn PwmLine>,
    socket: String,
    taken: Arc<Mutex<bool>>,
}

impl Arm {
    fn failed(&self, PwmFault(detail): PwmFault) -> HardwareError {
        HardwareError::PinFailed {
            socket: self.socket.clone(),
            detail,
        }
    }
}

impl Servo for Arm {
    fn turn(&mut self, degrees: f64) -> Result<(), HardwareError> {
        let high = pulse_for(degrees);
        let done = self.line.pulse(PERIOD, high);
        done.map_err(|fault| self.failed(fault))
    }

    fn relax(&mut self) -> Result<(), HardwareError> {
        let done = self.line.stop();
        done.map_err(|fault| self.failed(fault))
    }
}

impl Drop for Arm {
    fn drop(&mut self) {
        // Whoever stops a project checks this with `relax`, so an error was already reported.
        drop(self.line.stop());
        *lock(&self.taken) = false;
    }
}

/// The pulse that turns the arm to an angle. Angles past either end go to that end.
fn pulse_for(degrees: f64) -> Duration {
    let degrees = if degrees.is_nan() {
        0.0
    } else {
        degrees.clamp(0.0, MOST_DEGREES)
    };
    let micros = MICROS_PER_DEGREE.mul_add(degrees, NO_TURN_MICROS);
    Duration::from_secs_f64(micros / 1_000_000.0)
}

#[cfg(test)]
mod tests {
    use zonk_board::SocketId;

    use zonk_errors::Problem;

    use super::*;
    use crate::testing::FakePwms;

    #[test]
    fn an_angle_is_a_pulse_from_0_6_to_2_4_ms_every_20_ms() {
        let pwms = FakePwms::default();
        let servos = Servos::new(pwms.clone());
        let mut arm = servos.add(&Place::new(SocketId::PWM, Wire::First)).unwrap();
        for degrees in [0.0, 90.0, 180.0, 45.5, -10.0, 900.0, f64::NAN] {
            arm.turn(degrees).unwrap();
        }
        arm.relax().unwrap();
        assert_eq!(
            pwms.log(),
            [
                "open 0",
                "20000 600",
                "20000 1500",
                "20000 2400",
                "20000 1055",
                "20000 600",
                "20000 2400",
                "20000 600",
                "stop",
            ]
        );
    }

    #[test]
    fn one_servo_at_a_time_and_dropping_it_lets_go() {
        let pwms = FakePwms::default();
        let servos = Servos::new(pwms.clone());
        let arm = servos.add(&Place::new(SocketId::PWM, Wire::First)).unwrap();
        assert_eq!(
            servos
                .add(&Place::new(SocketId::PWM, Wire::First))
                .unwrap_err(),
            HardwareError::SocketBusy {
                socket: "PWM".into()
            }
        );
        drop(arm);
        assert_eq!(pwms.log(), ["open 0", "stop", "closed"]);
        assert!(servos.add(&Place::new(SocketId::PWM, Wire::First)).is_ok());
    }

    #[test]
    fn only_the_pwm_sockets_first_wire_has_a_channel() {
        let servos = Servos::new(FakePwms::default());
        for (socket, wire) in [(SocketId::D5, Wire::First), (SocketId::PWM, Wire::Second)] {
            let error = servos.add(&Place::new(socket, wire)).unwrap_err();
            assert_eq!(
                error,
                HardwareError::WrongSocket {
                    module: "servo".into(),
                    socket: socket.to_string()
                }
            );
            assert!(error.message().contains("Pick another socket"));
        }
        assert!(matches!(
            servos.add(&Place::new(SocketId::A0, Wire::First)),
            Err(HardwareError::UnknownSocket { .. })
        ));
    }

    #[test]
    fn a_pwm_that_isnt_on_says_to_restart_and_frees_the_socket() {
        let pwms = FakePwms::default();
        pwms.turn_off();
        let servos = Servos::new(pwms.clone());
        let error = servos
            .add(&Place::new(SocketId::PWM, Wire::First))
            .unwrap_err();
        assert_eq!(
            error,
            HardwareError::PwmOff {
                socket: "PWM".into(),
                detail: "no PWM".into()
            }
        );
        assert!(error.message().contains("Restart the Pi"));
        pwms.turn_on();
        assert!(servos.add(&Place::new(SocketId::PWM, Wire::First)).is_ok());
    }

    #[test]
    fn a_failed_pulse_names_the_socket() {
        let pwms = FakePwms::default();
        let servos = Servos::new(pwms.clone());
        let mut arm = servos.add(&Place::new(SocketId::PWM, Wire::First)).unwrap();
        pwms.fail();
        assert_eq!(
            arm.turn(90.0).unwrap_err(),
            HardwareError::PinFailed {
                socket: "PWM".into(),
                detail: "unplugged".into()
            }
        );
        assert!(arm.relax().is_err());
    }
}
