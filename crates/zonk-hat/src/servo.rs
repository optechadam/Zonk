//! A servo or a dimmed light on the Pi's own PWM, which sends a steady pulse without the
//! processor's help.
//!
//! A servo looks at a pulse every 20 ms: the longer the pulse, the further round its arm turns.
//! A light is pulsed a thousand times a second, too fast to see: the longer each pulse, the
//! brighter it looks.

use std::{
    fmt,
    sync::{Arc, Mutex},
    time::Duration,
};

use zonk_board::HardwareError;
use zonk_board::{Dimmer, MOST_DEGREES, MOST_PERCENT, Place, Servo, SocketId, Wire};
use zonk_util::sync::lock;

use crate::socket::Socket;

/// How often a servo wants a pulse.
const PERIOD: Duration = Duration::from_millis(20);
/// The pulse for 0 degrees. Tried on the Grove servo: 0.6 to 2.4 ms swings it end to end.
const NO_TURN_MICROS: f64 = 600.0;
/// How much longer the pulse gets for each degree.
const MICROS_PER_DEGREE: f64 = 10.0;
/// How often a dimmed light is pulsed: a thousand times a second, far past what an eye or a
/// phone's camera sees flicker.
const DIM_PERIOD: Duration = Duration::from_millis(1);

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

/// The servos and dimmers, one part on each socket that has a PWM channel.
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
        self.take(place, "servo").map(Arm)
    }

    /// Takes a socket to dim what is in it. Only the PWM socket's first wire has a channel.
    pub(crate) fn dimmer(&self, place: &Place) -> Result<Dimmed, HardwareError> {
        self.take(place, "dimmer").map(Dimmed)
    }

    /// Stops the PWM socket's pulses, which a process that was killed leaves running, and gives
    /// the channel back. A PWM that isn't turned on has nothing to stop. `SocketBusy` if a part
    /// here still has it.
    pub(crate) fn all_off(&self) -> Result<(), HardwareError> {
        match self.take(&Place::new(SocketId::PWM, Wire::First), "servo") {
            // Taking the channel stops its pulses and says if that fails. Dropping it gives it
            // back.
            Ok(_channel) => Ok(()),
            Err(HardwareError::PwmOff { detail, .. }) => {
                tracing::info!(detail, "no PWM to stop");
                Ok(())
            }
            Err(error) => Err(error),
        }
    }

    /// Takes a socket's channel for a part, called `module` if it can't have it.
    fn take(&self, place: &Place, module: &str) -> Result<Channel, HardwareError> {
        let socket = Socket::try_from(place.socket)?;
        let name = socket.to_string();
        // Only the PWM socket's first wire has a PWM channel.
        if socket != Socket::Pwm || place.wire != Wire::First {
            return Err(HardwareError::NoTimingHere {
                module: module.into(),
                socket: name,
            });
        }
        let mut taken = lock(&self.taken);
        if *taken {
            return Err(HardwareError::SocketBusy { socket: name });
        }
        let mut line = self
            .pwms
            .open(0)
            .map_err(|PwmFault(detail)| HardwareError::PwmOff {
                socket: name.clone(),
                detail,
            })?;
        // A project that was killed leaves its last pulse running, so a servo would hold its old
        // angle and a light its old brightness. Every other part starts off; this one does too.
        line.stop()
            .map_err(|PwmFault(detail)| HardwareError::PinFailed {
                socket: name.clone(),
                detail,
            })?;
        *taken = true;
        Ok(Channel {
            line,
            socket: name,
            taken: Arc::clone(&self.taken),
        })
    }
}

/// A socket's PWM channel that was taken. Dropping it stops the pulses and gives the socket back.
#[derive(Debug)]
struct Channel {
    line: Box<dyn PwmLine>,
    socket: String,
    taken: Arc<Mutex<bool>>,
}

impl Channel {
    fn pulse(&mut self, period: Duration, high: Duration) -> Result<(), HardwareError> {
        let done = self.line.pulse(period, high);
        done.map_err(|fault| self.failed(fault))
    }

    fn stop(&mut self) -> Result<(), HardwareError> {
        let done = self.line.stop();
        done.map_err(|fault| self.failed(fault))
    }

    fn failed(&self, PwmFault(detail): PwmFault) -> HardwareError {
        HardwareError::PinFailed {
            socket: self.socket.clone(),
            detail,
        }
    }
}

impl Drop for Channel {
    fn drop(&mut self) {
        // Whoever stops a project makes its parts safe first, so an error was already reported.
        drop(self.line.stop());
        *lock(&self.taken) = false;
    }
}

/// A servo that was taken. Dropping it lets the arm go limp and gives the socket back.
#[derive(Debug)]
pub(crate) struct Arm(Channel);

impl Servo for Arm {
    fn turn(&mut self, degrees: f64) -> Result<(), HardwareError> {
        let Self(channel) = self;
        channel.pulse(PERIOD, pulse_for(degrees))
    }

    fn relax(&mut self) -> Result<(), HardwareError> {
        let Self(channel) = self;
        channel.stop()
    }
}

/// A socket taken to dim what is in it. Dropping it turns it off and gives the socket back.
#[derive(Debug)]
pub(crate) struct Dimmed(Channel);

impl Dimmer for Dimmed {
    fn dim(&mut self, percent: f64) -> Result<(), HardwareError> {
        let Self(channel) = self;
        let high = on_for(percent);
        // No pulses at all is off for certain, whatever the PWM does with a pulse of no length.
        if high.is_zero() {
            channel.stop()
        } else {
            channel.pulse(DIM_PERIOD, high)
        }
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

/// How long of each period a dimmer is on. Percentages past either end go to that end.
fn on_for(percent: f64) -> Duration {
    let percent = if percent.is_nan() {
        0.0
    } else {
        percent.clamp(0.0, MOST_PERCENT)
    };
    DIM_PERIOD.mul_f64(percent / MOST_PERCENT)
}

#[cfg(test)]
mod tests {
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
                "stop",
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
    fn a_percentage_is_that_much_of_each_millisecond_and_none_is_no_pulses() {
        let pwms = FakePwms::default();
        let servos = Servos::new(pwms.clone());
        let place = Place::new(SocketId::PWM, Wire::First);
        let mut dimmed = servos.dimmer(&place).unwrap();
        for percent in [50.0, 100.0, 10.0, 0.5, 0.0, 250.0, -5.0, f64::NAN] {
            dimmed.dim(percent).unwrap();
        }
        assert_eq!(
            pwms.log(),
            [
                "open 0",
                "stop",
                "1000 500",
                "1000 1000",
                "1000 100",
                "1000 5",
                "stop",
                "1000 1000",
                "stop",
                "stop",
            ]
        );
        pwms.fail();
        for percent in [50.0, 0.0] {
            assert_eq!(
                dimmed.dim(percent).unwrap_err(),
                HardwareError::PinFailed {
                    socket: "PWM".into(),
                    detail: "unplugged".into()
                }
            );
        }
    }

    #[test]
    fn a_dimmer_and_a_servo_cant_share_the_socket_and_dropping_one_frees_it() {
        let pwms = FakePwms::default();
        let servos = Servos::new(pwms.clone());
        let place = Place::new(SocketId::PWM, Wire::First);
        let busy = HardwareError::SocketBusy {
            socket: "PWM".into(),
        };
        let dimmed = servos.dimmer(&place).unwrap();
        assert_eq!(servos.add(&place).unwrap_err(), busy);
        assert_eq!(servos.dimmer(&place).unwrap_err(), busy);
        drop(dimmed);
        assert_eq!(pwms.log(), ["open 0", "stop", "stop", "closed"]);
        let arm = servos.add(&place).unwrap();
        assert_eq!(servos.dimmer(&place).unwrap_err(), busy);
        drop(arm);
        assert!(servos.dimmer(&place).is_ok());
    }

    #[test]
    fn a_dimmer_needs_the_pwm_sockets_first_wire() {
        let servos = Servos::new(FakePwms::default());
        let error = servos
            .dimmer(&Place::new(SocketId::D5, Wire::First))
            .unwrap_err();
        assert_eq!(
            error,
            HardwareError::NoTimingHere {
                module: "dimmer".into(),
                socket: "D5".into()
            }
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
        assert_eq!(pwms.log(), ["open 0", "stop", "stop", "closed"]);
        assert!(servos.add(&Place::new(SocketId::PWM, Wire::First)).is_ok());
    }

    #[test]
    fn only_the_pwm_sockets_first_wire_has_a_channel() {
        let servos = Servos::new(FakePwms::default());
        for (socket, wire) in [(SocketId::D5, Wire::First), (SocketId::PWM, Wire::Second)] {
            let error = servos.add(&Place::new(socket, wire)).unwrap_err();
            assert_eq!(
                error,
                HardwareError::NoTimingHere {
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
    fn a_servo_and_a_dimmer_start_with_no_pulses() {
        // A project killed while it held the socket leaves its last pulse running.
        let place = Place::new(SocketId::PWM, Wire::First);
        let pwms = FakePwms::default();
        let servos = Servos::new(pwms.clone());
        let arm = servos.add(&place).unwrap();
        assert_eq!(pwms.log(), ["open 0", "stop"]);
        drop(arm);
        let pwms = FakePwms::default();
        let servos = Servos::new(pwms.clone());
        let _dimmed = servos.dimmer(&place).unwrap();
        assert_eq!(pwms.log(), ["open 0", "stop"]);
    }

    #[test]
    fn a_first_stop_that_fails_names_the_socket_and_frees_it() {
        let place = Place::new(SocketId::PWM, Wire::First);
        let pwms = FakePwms::default();
        let servos = Servos::new(pwms.clone());
        let failed = HardwareError::PinFailed {
            socket: "PWM".into(),
            detail: "unplugged".into(),
        };
        pwms.fail();
        assert_eq!(servos.add(&place).unwrap_err(), failed);
        assert_eq!(servos.dimmer(&place).unwrap_err(), failed);
        assert_eq!(pwms.log(), ["open 0", "closed", "open 0", "closed"]);
        pwms.mend();
        assert!(servos.add(&place).is_ok());
    }

    #[test]
    fn all_off_leaves_a_servo_that_is_still_held_alone() {
        let pwms = FakePwms::default();
        let servos = Servos::new(pwms.clone());
        let mut arm = servos.add(&Place::new(SocketId::PWM, Wire::First)).unwrap();
        arm.turn(90.0).unwrap();
        assert_eq!(
            servos.all_off(),
            Err(HardwareError::SocketBusy {
                socket: "PWM".into()
            })
        );
        assert_eq!(pwms.log(), ["open 0", "stop", "20000 1500"]);
        drop(arm);
        servos.all_off().unwrap();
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
