//! The Pi's pins: finding them, simple outputs and inputs, and turning everything off.

use std::{path::PathBuf, time::Duration};

use gpiocdev::{
    Request,
    chip::{Chip, chips},
    line::{Bias, Direction, EdgeDetection, Value},
};
use zonk_errors::ZonkError;

use crate::{buzzer::Pin, socket::Socket};

/// Labels of the chip behind the 40-pin header, by Raspberry Pi model.
const HEADER_CHIPS: [&str; 2] = ["pinctrl-bcm2711", "pinctrl-bcm2835"];
const DEBOUNCE: Duration = Duration::from_millis(20);
const CONSUMER: &str = "zonk";

/// Access to the pins on the Pi's header.
#[derive(Debug, Clone)]
pub struct Gpio {
    chip: PathBuf,
}

impl Gpio {
    /// Finds the header's pins. `GpioUnavailable` if this isn't a Pi or access is denied.
    pub fn open() -> Result<Self, ZonkError> {
        let unavailable = |error: gpiocdev::Error| ZonkError::GpioUnavailable {
            detail: error.to_string(),
        };
        for path in chips().map_err(unavailable)? {
            let label = Chip::from_path(&path)
                .and_then(|chip| chip.info())
                .map_err(unavailable)?
                .label;
            if HEADER_CHIPS.contains(&label.as_str()) {
                return Ok(Self { chip: path });
            }
        }
        Err(ZonkError::GpioUnavailable {
            detail: "no Raspberry Pi header found".into(),
        })
    }

    /// The light in an LED button, or a plain LED. Starts off.
    pub fn light(&self, socket: Socket) -> Result<Light, ZonkError> {
        Ok(Light {
            line: self.output(socket)?,
        })
    }

    /// The button in an LED button: the second wire, connected to ground when pressed.
    pub fn button(&self, socket: Socket) -> Result<Button, ZonkError> {
        let request = Request::builder()
            .on_chip(&self.chip)
            .with_consumer(CONSUMER)
            .with_line(socket.second_pin())
            .as_input()
            .as_active_low()
            .with_bias(Bias::PullUp)
            .with_edge_detection(EdgeDetection::BothEdges)
            .with_debounce_period(DEBOUNCE)
            .request()
            .map_err(|error| pin_error(socket, &error))?;
        Ok(Button {
            line: Line { request, socket },
        })
    }

    /// The first wire of a socket as an output that is off.
    pub(crate) fn output(&self, socket: Socket) -> Result<Line, ZonkError> {
        let request = Request::builder()
            .on_chip(&self.chip)
            .with_consumer(CONSUMER)
            .with_line(socket.first_pin())
            .as_output(Value::Inactive)
            .request()
            .map_err(|error| pin_error(socket, &error))?;
        Ok(Line { request, socket })
    }

    /// Turns off every pin that was left as an output. Tries them all, then returns the first error.
    pub fn all_off(&self) -> Result<(), ZonkError> {
        let mut result = Ok(());
        for socket in Socket::ALL {
            for pin in [socket.first_pin(), socket.second_pin()] {
                result = result.and(self.pin_off(socket, pin));
            }
        }
        result
    }

    /// Drives an output low, then makes it an input. Inputs are left alone, as a module may drive them.
    fn pin_off(&self, socket: Socket, pin: u32) -> Result<(), ZonkError> {
        let failed = |error: gpiocdev::Error| pin_error(socket, &error);
        let info = Chip::from_path(&self.chip)
            .and_then(|chip| chip.line_info(pin))
            .map_err(failed)?;
        if info.direction != Direction::Output {
            return Ok(());
        }
        let request = Request::builder()
            .on_chip(&self.chip)
            .with_consumer(CONSUMER)
            .with_line(pin)
            .as_output(Value::Inactive)
            .request()
            .map_err(failed)?;
        let mut released = request.config();
        released.with_line(pin).as_input().with_bias(Bias::PullDown);
        request.reconfigure(&released).map_err(failed)
    }
}

/// One requested pin and the socket it belongs to.
#[derive(Debug)]
pub(crate) struct Line {
    pub(crate) request: Request,
    pub(crate) socket: Socket,
}

impl Pin for Line {
    fn set(&mut self, on: bool) -> Result<(), ZonkError> {
        self.request
            .set_lone_value(if on { Value::Active } else { Value::Inactive })
            .map_err(|error| pin_error(self.socket, &error))
    }
}

/// A light that is on or off.
#[derive(Debug)]
pub struct Light {
    line: Line,
}

impl Light {
    /// Turns the light on or off.
    pub fn set(&mut self, on: bool) -> Result<(), ZonkError> {
        self.line.set(on)
    }
}

/// A button that is pressed or not.
#[derive(Debug)]
pub struct Button {
    line: Line,
}

impl Button {
    /// Whether the button is down now.
    pub fn is_pressed(&self) -> Result<bool, ZonkError> {
        let value = self
            .line
            .request
            .lone_value()
            .map_err(|error| pin_error(self.line.socket, &error))?;
        Ok(value == Value::Active)
    }

    /// Waits for the next press or release. `None` if nothing changed in time.
    pub fn wait_change(&self, limit: Duration) -> Result<Option<bool>, ZonkError> {
        let failed = |error: gpiocdev::Error| pin_error(self.line.socket, &error);
        if !self.line.request.wait_edge_event(limit).map_err(failed)? {
            return Ok(None);
        }
        let event = self.line.request.read_edge_event().map_err(failed)?;
        Ok(Some(event.kind == gpiocdev::line::EdgeKind::Rising))
    }
}

/// Names the socket in a pin error, and tells "in use" apart from other failures.
pub(crate) fn pin_error(socket: Socket, error: &gpiocdev::Error) -> ZonkError {
    let (socket, detail) = (socket.to_string(), error.to_string());
    if detail.to_lowercase().contains("busy") {
        ZonkError::SocketBusy { socket }
    } else {
        ZonkError::PinFailed { socket, detail }
    }
}
