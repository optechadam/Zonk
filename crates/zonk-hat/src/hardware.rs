//! The only code that touches the Pi's pins and I2C bus. It decides nothing, because automated
//! tests can't reach it: `zonk test` checks it on a real Pi.

use std::{
    fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use gpiocdev::{
    Request,
    chip::{Chip, chips},
    line::{Bias, Direction, EdgeDetection, EdgeKind, Value},
    request::Config,
};
use gpiocdev_uapi::Errno;
use i2cdev::{
    core::I2CDevice,
    linux::{LinuxI2CDevice, LinuxI2CError},
};
use zonk_board::HardwareError;
use zonk_board::Pull;

use crate::{
    bus::{Answer, I2cAddress, I2cDevice, I2cOpen},
    gpio::{Edge, Line, PinFault, Pins, Setup},
    servo::{PwmFault, PwmLine, Pwms},
    socket::Pin,
};

/// Labels of the chip behind the 40-pin header, by Raspberry Pi model.
const HEADER_CHIPS: [&str; 2] = ["pinctrl-bcm2711", "pinctrl-bcm2835"];
const CONSUMER: &str = "zonk";
const DEBOUNCE: Duration = Duration::from_millis(20);
const BUS: &str = "/dev/i2c-1";
/// Edges the kernel keeps for a line that answers in pulses: a DHT11 sends about 85.
const PULSE_EDGES: u32 = 128;
const PWM_CHIPS: &str = "/sys/class/pwm";
/// The Pi 4's PWM. Its first channel is GPIO 12, the PWM socket, once the `pwm` overlay that Zonk's
/// package adds to `config.txt` is loaded at startup.
const PI_PWM: &str = "fe20c000.pwm";
/// How long udev may take to let the `gpio` group use a channel that was just exported.
const PWM_READY: Duration = Duration::from_secs(2);

/// The Pi's 40-pin header.
#[derive(Debug)]
pub(crate) struct Header(PathBuf);

impl Header {
    pub(crate) fn open() -> Result<Self, HardwareError> {
        let unavailable = |error: gpiocdev::Error| HardwareError::GpioUnavailable {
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
        Err(HardwareError::GpioUnavailable {
            detail: "no Raspberry Pi header found".into(),
        })
    }
}

impl Pins for Header {
    fn open(&self, pin: Pin, setup: Setup) -> Result<Box<dyn Line>, PinFault> {
        let pin = pin.bcm();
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

    fn is_output(&self, pin: Pin) -> Result<bool, PinFault> {
        let info = Chip::from_path(&self.0)?.line_info(pin.bcm())?;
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
            number: event.line_seqno,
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
        let code = match &error {
            gpiocdev::Error::Os(Errno(code))
            | gpiocdev::Error::Uapi(_, gpiocdev_uapi::Error::Os(Errno(code))) => Some(*code),
            _ => None,
        };
        Self::from_os(code, error.to_string())
    }
}

/// Opens addresses on the Pi's I2C bus.
#[derive(Debug)]
pub(crate) struct LinuxI2c;

impl I2cOpen for LinuxI2c {
    fn open(&self, address: I2cAddress) -> Result<Box<dyn I2cDevice>, HardwareError> {
        let device = LinuxI2CDevice::new(BUS, address.get());
        let device = device.map_err(|error| HardwareError::BusUnavailable {
            detail: error.to_string(),
        })?;
        Ok(Box::new(device))
    }
}

impl I2cDevice for LinuxI2CDevice {
    fn read_byte(&mut self) -> Answer {
        answer(self.smbus_read_byte().map(u16::from))
    }

    fn read_word(&mut self, register: u8) -> Answer {
        answer(self.smbus_read_word_data(register))
    }

    fn write(&mut self, bytes: &[u8]) -> Answer {
        answer(I2CDevice::write(self, bytes).map(|()| 0))
    }
}

fn answer(result: Result<u16, LinuxI2CError>) -> Answer {
    match result {
        Ok(value) => Answer::Value(value),
        // Reads fail with an error number; plain writes fail with an I/O error that holds one.
        Err(error) => {
            let code = match &error {
                LinuxI2CError::Errno(code) => Some(*code),
                LinuxI2CError::Io(io) => io.raw_os_error(),
            };
            Answer::from_os(code, error.to_string())
        }
    }
}

/// The Pi's PWM, through the kernel's files in `/sys/class/pwm`.
#[derive(Debug)]
pub(crate) struct SysfsPwm;

impl Pwms for SysfsPwm {
    fn open(&self, channel: u32) -> Result<Box<dyn PwmLine>, PwmFault> {
        let chip = pwm_chip()?;
        let folder = chip.join(format!("pwm{channel}"));
        if !folder.exists() {
            // Busy if Zonk was stopped before it could give the channel back, which is fine.
            match fs::write(chip.join("export"), channel.to_string()) {
                Err(error) if error.raw_os_error() != Some(libc::EBUSY) => {
                    return Err(pwm_fault(&error));
                }
                _ => {}
            }
        }
        let started = Instant::now();
        while let Err(error) = fs::OpenOptions::new()
            .write(true)
            .open(folder.join("period"))
        {
            if started.elapsed() > PWM_READY {
                return Err(pwm_fault(&error));
            }
            thread::sleep(Duration::from_millis(20));
        }
        Ok(Box::new(SysfsChannel {
            chip,
            folder,
            channel,
        }))
    }
}

fn pwm_chip() -> Result<PathBuf, PwmFault> {
    let chips = fs::read_dir(PWM_CHIPS).map_err(|error| pwm_fault(&error))?;
    for chip in chips.flatten() {
        let device = fs::canonicalize(chip.path().join("device"));
        if device.is_ok_and(|device| device.ends_with(PI_PWM)) {
            return Ok(chip.path());
        }
    }
    Err(PwmFault(format!("no {PI_PWM} in {PWM_CHIPS}")))
}

fn pwm_fault(error: &io::Error) -> PwmFault {
    let detail = if error.kind() == ErrorKind::NotFound {
        format!("{error}: is dtoverlay=pwm,pin=12,func=4 in config.txt?")
    } else {
        error.to_string()
    };
    PwmFault(detail)
}

#[derive(Debug)]
struct SysfsChannel {
    chip: PathBuf,
    folder: PathBuf,
    channel: u32,
}

impl SysfsChannel {
    fn write(&self, file: &str, value: impl ToString) -> Result<(), PwmFault> {
        write_to(&self.folder.join(file), &value.to_string())
    }
}

fn write_to(path: &Path, value: &str) -> Result<(), PwmFault> {
    fs::write(path, value).map_err(|error| pwm_fault(&error))
}

impl PwmLine for SysfsChannel {
    fn pulse(&mut self, period: Duration, high: Duration) -> Result<(), PwmFault> {
        // The period first, because a pulse can't be set longer than it. The channel keeps the
        // pulse of whatever used it last, so a shorter period than that pulse is refused, such as
        // a dimmer's after a servo's: then the pulse is set to nothing first.
        if self.write("period", period.as_nanos()).is_err() {
            self.write("duty_cycle", 0)?;
            self.write("period", period.as_nanos())?;
        }
        self.write("duty_cycle", high.as_nanos())?;
        self.write("enable", 1)
    }

    fn stop(&mut self) -> Result<(), PwmFault> {
        self.write("enable", 0)
    }
}

impl Drop for SysfsChannel {
    fn drop(&mut self) {
        drop(self.stop());
        drop(write_to(
            &self.chip.join("unexport"),
            &self.channel.to_string(),
        ));
    }
}
