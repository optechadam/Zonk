//! Named sockets on top of plain pins.

use std::{fmt, sync::Arc, time::Duration};

use zonk_board::HardwareError;
use zonk_board::{Input, Output, Place, Pull, Wire};

use crate::{
    buzzer::Toggle,
    socket::{Pin, Socket},
};

/// How a pin is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Setup {
    /// An output that starts off.
    Output,
    /// A button or other switch, ignoring flickers shorter than 20 ms.
    Switch { pull: Pull, invert: bool },
    /// An input for an echo. The kernel times its edges if asked to.
    Listen { edges: bool },
    /// An input that rests low, so whatever is plugged in is off.
    Released,
    /// An input that rests high, for a sensor that answers in pulses. The kernel times its edges
    /// and keeps enough of them for a whole answer.
    Pulses,
}

/// A change on a pin, and when the kernel saw it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Edge {
    /// Which way the pin went. The kernel looks at the pin when it reports the edge, not when it
    /// saw it, so this can be wrong for an edge that came right after another.
    pub(crate) rising: bool,
    pub(crate) at_ns: u64,
    /// The kernel counts every edge on the pin, so one it couldn't report leaves a gap here.
    pub(crate) number: u32,
}

/// Why a pin couldn't be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PinFault {
    /// Something else, such as another program, has the pin.
    Busy,
    /// Anything else, with what the system said.
    Other(String),
}

impl PinFault {
    /// The fault from the system's error number, if it gave one, and what it said.
    pub(crate) fn from_os(code: Option<i32>, detail: String) -> Self {
        if code == Some(libc::EBUSY) {
            Self::Busy
        } else {
            Self::Other(detail)
        }
    }
}

/// A row of pins.
pub(crate) trait Pins: fmt::Debug + Send + Sync {
    /// Takes a pin. Dropping the line gives it back.
    fn open(&self, pin: Pin, setup: Setup) -> Result<Box<dyn Line>, PinFault>;
    /// Whether the pin is an output now, whoever made it one.
    fn is_output(&self, pin: Pin) -> Result<bool, PinFault>;
}

/// One pin that was taken.
pub(crate) trait Line: fmt::Debug + Send {
    fn set(&self, on: bool) -> Result<(), PinFault>;
    fn is_on(&self) -> Result<bool, PinFault>;
    fn change(&self, setup: Setup) -> Result<(), PinFault>;
    /// The next edge, or `None` if there was none in time.
    fn next_edge(&self, limit: Duration) -> Result<Option<Edge>, PinFault>;
}

/// The pins, by the socket they belong to.
#[derive(Debug, Clone)]
pub(crate) struct Gpio(Arc<dyn Pins>);

impl Gpio {
    pub(crate) fn new(pins: impl Pins + 'static) -> Self {
        Self(Arc::new(pins))
    }

    pub(crate) fn open(&self, place: &Place, setup: Setup) -> Result<Wired, HardwareError> {
        let socket = Socket::try_from(place.socket)?;
        let pin = match place.wire {
            Wire::First => socket.first_pin(),
            Wire::Second => socket.second_pin(),
        };
        let line = self.0.open(pin, setup);
        Ok(Wired {
            line: line.map_err(|fault| pin_error(socket, fault))?,
            socket,
        })
    }

    /// Turns off every pin that was left as an output. Tries them all, then returns the first error.
    pub(crate) fn all_off(&self) -> Result<(), HardwareError> {
        let mut result = Ok(());
        for socket in Socket::ALL {
            for pin in [socket.first_pin(), socket.second_pin()] {
                let done = self.pin_off(pin);
                result = result.and(done.map_err(|fault| pin_error(socket, fault)));
            }
        }
        result
    }

    /// Drives an output low, then makes it an input. Inputs are left alone, as a module may drive them.
    fn pin_off(&self, pin: Pin) -> Result<(), PinFault> {
        if self.0.is_output(pin)? {
            self.0.open(pin, Setup::Output)?.change(Setup::Released)?;
        }
        Ok(())
    }
}

/// A pin that was taken, and the socket it belongs to.
#[derive(Debug)]
pub(crate) struct Wired {
    line: Box<dyn Line>,
    pub(crate) socket: Socket,
}

impl Wired {
    pub(crate) fn turn(&self, on: bool) -> Result<(), HardwareError> {
        self.line
            .set(on)
            .map_err(|fault| pin_error(self.socket, fault))
    }

    pub(crate) fn reads_on(&self) -> Result<bool, HardwareError> {
        self.line
            .is_on()
            .map_err(|fault| pin_error(self.socket, fault))
    }

    pub(crate) fn change(&self, setup: Setup) -> Result<(), HardwareError> {
        let done = self.line.change(setup);
        done.map_err(|fault| pin_error(self.socket, fault))
    }

    pub(crate) fn next_edge(&self, limit: Duration) -> Result<Option<Edge>, HardwareError> {
        let edge = self.line.next_edge(limit);
        edge.map_err(|fault| pin_error(self.socket, fault))
    }
}

impl Toggle for Wired {
    fn set(&mut self, on: bool) -> Result<(), HardwareError> {
        self.turn(on)
    }
}

/// An output that is turned off when it is dropped.
#[derive(Debug)]
pub(crate) struct Light(pub(crate) Wired);

impl Output for Light {
    fn set(&mut self, on: bool) -> Result<(), HardwareError> {
        self.0.turn(on)
    }

    fn is_on(&mut self) -> Result<bool, HardwareError> {
        self.0.reads_on()
    }
}

impl Drop for Light {
    fn drop(&mut self) {
        // Whoever stops a project checks this with `set`, so an error was already reported there.
        drop(self.0.turn(false));
    }
}

#[derive(Debug)]
pub(crate) struct Button(pub(crate) Wired);

impl Input for Button {
    fn is_on(&mut self) -> Result<bool, HardwareError> {
        self.0.reads_on()
    }
}

/// Names the socket in a pin error.
fn pin_error(socket: Socket, fault: PinFault) -> HardwareError {
    let socket = socket.to_string();
    match fault {
        PinFault::Busy => HardwareError::SocketBusy { socket },
        PinFault::Other(detail) => HardwareError::PinFailed { socket, detail },
    }
}

#[cfg(test)]
mod tests {
    use zonk_board::SocketId;

    use super::*;
    use crate::testing::FakePins;

    #[test]
    fn each_wire_is_its_own_pin() {
        let pins = FakePins::default();
        let gpio = Gpio::new(pins.clone());
        let switch = Setup::Switch {
            pull: Pull::Up,
            invert: true,
        };
        let light = gpio
            .open(&Place::new(SocketId::D16, Wire::First), Setup::Output)
            .unwrap();
        let button = gpio
            .open(&Place::new(SocketId::D16, Wire::Second), switch)
            .unwrap();
        assert_eq!(
            pins.log(),
            ["16 Output", "17 Switch { pull: Up, invert: true }"]
        );
        drop((light, button));
        assert!(
            gpio.open(&Place::new(SocketId::D16, Wire::First), Setup::Output)
                .is_ok()
        );
    }

    #[test]
    fn errors_name_the_socket() {
        let pins = FakePins::default();
        let gpio = Gpio::new(pins.clone());
        let socket = || "D16".to_owned();
        let light = gpio
            .open(&Place::new(SocketId::D16, Wire::First), Setup::Output)
            .unwrap();
        let again = gpio.open(&Place::new(SocketId::D16, Wire::First), Setup::Output);
        assert_eq!(
            again.unwrap_err(),
            HardwareError::SocketBusy { socket: socket() }
        );
        pins.fail();
        let failed = HardwareError::PinFailed {
            socket: socket(),
            detail: "unplugged".into(),
        };
        assert_eq!(light.turn(true), Err(failed.clone()));
        assert_eq!(light.reads_on(), Err(failed.clone()));
        assert_eq!(light.change(Setup::Output), Err(failed.clone()));
        assert_eq!(light.next_edge(Duration::ZERO), Err(failed));
        // An analog socket has no pins of the Pi's own.
        let analog = gpio.open(&Place::new(SocketId::A0, Wire::First), Setup::Output);
        assert_eq!(
            analog.unwrap_err(),
            HardwareError::UnknownSocket { name: "A0".into() }
        );
    }

    #[test]
    fn a_dropped_light_is_off() {
        let pins = FakePins::default();
        let gpio = Gpio::new(pins.clone());
        let mut light = Light(
            gpio.open(&Place::new(SocketId::D16, Wire::First), Setup::Output)
                .unwrap(),
        );
        light.set(true).unwrap();
        assert!(pins.level(16));
        drop(light);
        assert!(!pins.level(16));
    }

    #[test]
    fn a_button_reads_its_pin() {
        let pins = FakePins::default();
        let gpio = Gpio::new(pins.clone());
        let switch = Setup::Switch {
            pull: Pull::Up,
            invert: true,
        };
        let mut button = Button(
            gpio.open(&Place::new(SocketId::D16, Wire::Second), switch)
                .unwrap(),
        );
        assert_eq!(button.is_on(), Ok(false));
        pins.set_level(17, true);
        assert_eq!(button.is_on(), Ok(true));
    }

    #[test]
    fn all_off_turns_off_outputs_and_leaves_inputs_alone() {
        let pins = FakePins::default();
        pins.leave_as_output(26);
        Gpio::new(pins.clone()).all_off().unwrap();
        assert_eq!(pins.log(), ["26 Output", "26 Released"]);
    }

    #[test]
    fn all_off_tries_the_rest_after_an_error() {
        let pins = FakePins::default();
        let gpio = Gpio::new(pins.clone());
        pins.leave_as_output(5);
        pins.leave_as_output(26);
        let taken = gpio
            .open(&Place::new(SocketId::D5, Wire::First), Setup::Output)
            .unwrap();
        assert_eq!(
            gpio.all_off(),
            Err(HardwareError::SocketBusy {
                socket: "D5".into()
            })
        );
        assert_eq!(pins.log(), ["5 Output", "26 Output", "26 Released"]);
        drop(taken);
    }

    #[test]
    fn a_pin_in_use_is_busy_by_its_number_and_anything_else_keeps_what_was_said() {
        let busy = || "Device or resource busy".to_owned();
        assert_eq!(PinFault::from_os(Some(libc::EBUSY), busy()), PinFault::Busy);
        assert_eq!(
            PinFault::from_os(Some(libc::EBUSY), "anything".into()),
            PinFault::Busy
        );
        // The words alone don't decide it.
        assert_eq!(PinFault::from_os(None, busy()), PinFault::Other(busy()));
        assert_eq!(
            PinFault::from_os(Some(libc::ENODEV), "No such device".into()),
            PinFault::Other("No such device".into())
        );
    }

    #[test]
    fn a_fault_becomes_an_error_that_names_the_socket() {
        let socket = || Socket::D16;
        assert_eq!(
            pin_error(socket(), PinFault::Busy),
            HardwareError::SocketBusy {
                socket: "D16".into()
            }
        );
        assert_eq!(
            pin_error(socket(), PinFault::Other("unplugged".into())),
            HardwareError::PinFailed {
                socket: "D16".into(),
                detail: "unplugged".into()
            }
        );
    }
}
