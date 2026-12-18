//! The only code that touches the Pi's pins and I2C bus. It decides nothing, because automated
//! tests can't reach it: `zonk test` checks it on a real Pi.

use std::{path::PathBuf, time::Duration};

use gpiocdev::{
    Request,
    chip::{Chip, chips},
    line::{Bias, Direction, EdgeDetection, EdgeKind, Value},
    request::Config,
};
use i2cdev::{
    core::I2CDevice,
    linux::{LinuxI2CDevice, LinuxI2CError},
};
use zonk_board::Pull;
use zonk_errors::ZonkError;

use crate::{
    bus::{Answer, I2c},
    gpio::{Edge, Line, PinFault, Pins, Setup},
};

/// Labels of the chip behind the 40-pin header, by Raspberry Pi model.
const HEADER_CHIPS: [&str; 2] = ["pinctrl-bcm2711", "pinctrl-bcm2835"];
const CONSUMER: &str = "zonk";
const DEBOUNCE: Duration = Duration::from_millis(20);
const BUS: &str = "/dev/i2c-1";
/// Edges the kernel keeps for a line that answers in pulses: a DHT11 sends about 85.
const PULSE_EDGES: u32 = 128;
const TIMED_OUT: i32 = 110;

/// The Pi's 40-pin header.
#[derive(Debug)]
pub(crate) struct Header(PathBuf);

impl Header {
    pub(crate) fn open() -> Result<Self, ZonkError> {
        let unavailable = |error: gpiocdev::Error| ZonkError::GpioUnavailable {
            detail: error.to_string(),
        };
        for path in chips().map_err(unavailable)? {
            let label = Chip::from_path(&path)
                .and_then(|chip| chip.info())
                .map_err(unavailable)?
                .label;
            if HEADER_CHIPS.contains(&label.as_str()) {
                return Ok(Self(path));
            }
        }
        Err(ZonkError::GpioUnavailable {
            detail: "no Raspberry Pi header found".into(),
        })
    }
}

impl Pins for Header {
    fn open(&self, pin: u32, setup: Setup) -> Result<Box<dyn Line>, PinFault> {
        // 0 is the kernel's own size, 16 edges.
        let edges = if setup == Setup::Pulses {
            PULSE_EDGES
        } else {
            0
        };
        let request = Request::from_config(config(pin, setup))
            .on_chip(&self.0)
            .with_consumer(CONSUMER)
            .with_kernel_event_buffer_size(edges)
            .request()?;
        Ok(Box::new(Requested { request, pin }))
    }

    fn is_output(&self, pin: u32) -> Result<bool, PinFault> {
        let info = Chip::from_path(&self.0)?.line_info(pin)?;
        Ok(info.direction == Direction::Output)
    }
}

#[derive(Debug)]
struct Requested {
    request: Request,
    pin: u32,
}

impl Line for Requested {
    fn set(&self, on: bool) -> Result<(), PinFault> {
        let value = if on { Value::Active } else { Value::Inactive };
        Ok(self.request.set_lone_value(value)?)
    }

    fn is_on(&self) -> Result<bool, PinFault> {
        Ok(self.request.lone_value()? == Value::Active)
    }

    fn change(&self, setup: Setup) -> Result<(), PinFault> {
        Ok(self.request.reconfigure(&config(self.pin, setup))?)
    }

    fn next_edge(&self, limit: Duration) -> Result<Option<Edge>, PinFault> {
        if !self.request.wait_edge_event(limit)? {
            return Ok(None);
        }
        let event = self.request.read_edge_event()?;
        Ok(Some(Edge {
            rising: event.kind == EdgeKind::Rising,
            at_ns: event.timestamp_ns,
        }))
    }
}

fn config(pin: u32, setup: Setup) -> Config {
    let mut config = Config::default();
    config.with_line(pin);
    match setup {
        Setup::Output => {
            config.as_output(Value::Inactive);
        }
        Setup::Switch { pull, invert } => {
            config
                .as_input()
                .with_edge_detection(EdgeDetection::BothEdges)
                .with_debounce_period(DEBOUNCE);
            match pull {
                Pull::Up => config.with_bias(Bias::PullUp),
                Pull::Down => config.with_bias(Bias::PullDown),
                Pull::None => config.with_bias(Bias::Disabled),
            };
            if invert {
                config.as_active_low();
            }
        }
        Setup::Listen { edges } => {
            let edges = edges.then_some(EdgeDetection::BothEdges);
            config.as_input().with_edge_detection(edges);
        }
        Setup::Released => {
            config.as_input().with_bias(Bias::PullDown);
        }
        Setup::Pulses => {
            config
                .as_input()
                .with_bias(Bias::PullUp)
                .with_edge_detection(EdgeDetection::BothEdges);
        }
    }
    config
}

impl From<gpiocdev::Error> for PinFault {
    fn from(error: gpiocdev::Error) -> Self {
        Self(error.to_string())
    }
}

/// The Pi's I2C bus.
#[derive(Debug)]
pub(crate) struct I2cBus;

impl I2c for I2cBus {
    fn read_byte(&mut self, address: u16) -> Result<Answer, ZonkError> {
        Ok(answer(device(address)?.smbus_read_byte().map(u16::from)))
    }

    fn read_word(&mut self, address: u16, register: u8) -> Result<Answer, ZonkError> {
        Ok(answer(device(address)?.smbus_read_word_data(register)))
    }

    fn write(&mut self, address: u16, bytes: &[u8]) -> Result<Answer, ZonkError> {
        Ok(answer(device(address)?.write(bytes).map(|()| 0)))
    }
}

fn device(address: u16) -> Result<LinuxI2CDevice, ZonkError> {
    LinuxI2CDevice::new(BUS, address).map_err(|error| ZonkError::BusUnavailable {
        detail: error.to_string(),
    })
}

fn answer(result: Result<u16, LinuxI2CError>) -> Answer {
    match result {
        Ok(value) => Answer::Value(value),
        Err(LinuxI2CError::Errno(TIMED_OUT)) => Answer::TimedOut,
        Err(_nobody) => Answer::Nobody,
    }
}
