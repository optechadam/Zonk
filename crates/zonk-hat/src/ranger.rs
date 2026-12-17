//! The Grove ultrasonic ranger: one wire that carries both the ping and its echo.

use std::{
    collections::VecDeque,
    hint::spin_loop,
    time::{Duration, Instant},
};

use gpiocdev::{
    line::{EdgeDetection, EdgeEvent, EdgeKind, Value},
    request::Config,
};
use zonk_errors::ZonkError;

use crate::{
    gpio::{Gpio, Line, pin_error},
    socket::Socket,
};

const PING: Duration = Duration::from_micros(10);
const START_LIMIT: Duration = Duration::from_millis(20);
const END_LIMIT: Duration = Duration::from_millis(40);
const OUT_OF_RANGE_US: f64 = 30_000.0;
const US_PER_CM: f64 = 58.0;
const FURTHEST_CM: f64 = 350.0;
const KEPT_READINGS: usize = 3;
const MISSES_ALLOWED: u32 = 3;

/// What came back from one ping.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Echo {
    /// Something is this many centimeters away, or 350 when nothing is in range.
    Distance(f64),
    /// The sensor didn't answer.
    NoAnswer,
    /// The echo had already begun when the pin started listening.
    MissedStart,
}

/// An ultrasonic ranger on a socket's first wire.
#[derive(Debug)]
pub struct Ranger {
    line: Line,
}

impl Ranger {
    /// Takes the socket. Leave at least 60 ms between pings.
    pub fn new(gpio: &Gpio, socket: Socket) -> Result<Self, ZonkError> {
        Ok(Self {
            line: gpio.output(socket)?,
        })
    }

    /// Sends one ping and waits for its echo, for up to 60 ms.
    pub fn ping(&mut self) -> Result<Echo, ZonkError> {
        self.talk()?;
        self.listen()?;
        let Some(first) = self.next_edge(START_LIMIT)? else {
            return Ok(Echo::NoAnswer);
        };
        if first.kind == EdgeKind::Falling {
            return Ok(Echo::MissedStart);
        }
        let end = self.next_edge(END_LIMIT)?;
        Ok(echo_between(
            first.timestamp_ns,
            end.map(|edge| edge.timestamp_ns),
        ))
    }

    fn talk(&self) -> Result<(), ZonkError> {
        let mut output = Config::default();
        output
            .with_line(self.line.socket.first_pin())
            .as_output(Value::Inactive);
        self.change(&output)?;
        while self
            .line
            .request
            .has_edge_event()
            .map_err(|error| self.failed(&error))?
        {
            self.line
                .request
                .read_edge_event()
                .map_err(|error| self.failed(&error))?;
        }
        self.level(Value::Active)?;
        let end = Instant::now() + PING;
        while Instant::now() < end {
            spin_loop();
        }
        self.level(Value::Inactive)
    }

    fn listen(&self) -> Result<(), ZonkError> {
        let mut input = Config::default();
        input
            .with_line(self.line.socket.first_pin())
            .as_input()
            .with_edge_detection(EdgeDetection::BothEdges);
        self.change(&input)
    }

    fn next_edge(&self, limit: Duration) -> Result<Option<EdgeEvent>, ZonkError> {
        if !self
            .line
            .request
            .wait_edge_event(limit)
            .map_err(|error| self.failed(&error))?
        {
            return Ok(None);
        }
        self.line
            .request
            .read_edge_event()
            .map(Some)
            .map_err(|error| self.failed(&error))
    }

    fn change(&self, config: &Config) -> Result<(), ZonkError> {
        self.line
            .request
            .reconfigure(config)
            .map_err(|error| self.failed(&error))
    }

    fn level(&self, value: Value) -> Result<(), ZonkError> {
        self.line
            .request
            .set_lone_value(value)
            .map_err(|error| self.failed(&error))
    }

    fn failed(&self, error: &gpiocdev::Error) -> ZonkError {
        pin_error(self.line.socket, error)
    }
}

/// Turns the echo's start and end, in nanoseconds, into a distance.
fn echo_between(start: u64, end: Option<u64>) -> Echo {
    let Some(end) = end else {
        return Echo::Distance(FURTHEST_CM);
    };
    let microseconds = Duration::from_nanos(end.saturating_sub(start)).as_secs_f64() * 1e6;
    if microseconds >= OUT_OF_RANGE_US {
        Echo::Distance(FURTHEST_CM)
    } else {
        Echo::Distance((microseconds / US_PER_CM).min(FURTHEST_CM))
    }
}

/// Smooths readings and decides when a sensor has stopped answering.
#[derive(Debug)]
pub struct DistanceFilter {
    socket: Socket,
    recent: VecDeque<f64>,
    misses: u32,
}

impl DistanceFilter {
    /// A filter with no readings yet.
    #[must_use]
    pub const fn new(socket: Socket) -> Self {
        Self {
            socket,
            recent: VecDeque::new(),
            misses: 0,
        }
    }

    /// Adds one echo. `None` until there is a reading, `SensorNoEcho` after three misses in a row.
    pub fn add(&mut self, echo: Echo) -> Result<Option<f64>, ZonkError> {
        match echo {
            Echo::Distance(cm) => {
                self.misses = 0;
                self.recent.push_back(cm);
                if self.recent.len() > KEPT_READINGS {
                    self.recent.pop_front();
                }
            }
            Echo::NoAnswer => self.misses = self.misses.saturating_add(1),
            Echo::MissedStart => {}
        }
        if self.misses >= MISSES_ALLOWED {
            self.recent.clear();
            return Err(ZonkError::SensorNoEcho {
                socket: self.socket.to_string(),
                misses: self.misses,
            });
        }
        Ok(self.median())
    }

    fn median(&self) -> Option<f64> {
        let mut sorted: Vec<f64> = self.recent.iter().copied().collect();
        sorted.sort_by(f64::total_cmp);
        sorted.get(sorted.len() / 2).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn micros(length: u64) -> Echo {
        echo_between(1_000, Some(1_000 + length * 1_000))
    }

    #[test]
    fn echo_length_becomes_centimeters() {
        assert_eq!(micros(580), Echo::Distance(10.0));
        assert_eq!(micros(1_160), Echo::Distance(20.0));
    }

    #[test]
    fn nothing_in_range_reads_350_and_so_does_the_furthest_echo() {
        for far in [micros(25_000), micros(30_000), echo_between(0, None)] {
            assert_eq!(far, Echo::Distance(350.0));
        }
    }

    #[test]
    fn one_wild_reading_is_ignored() {
        let mut filter = DistanceFilter::new(Socket::D22);
        assert_eq!(filter.add(Echo::Distance(20.0)), Ok(Some(20.0)));
        filter.add(Echo::Distance(21.0)).unwrap();
        assert_eq!(filter.add(Echo::Distance(350.0)), Ok(Some(21.0)));
    }

    #[test]
    fn three_misses_in_a_row_are_an_error_and_an_answer_recovers() {
        let mut filter = DistanceFilter::new(Socket::D22);
        filter.add(Echo::Distance(20.0)).unwrap();
        assert_eq!(filter.add(Echo::NoAnswer), Ok(Some(20.0)));
        assert_eq!(filter.add(Echo::NoAnswer), Ok(Some(20.0)));
        assert_eq!(
            filter.add(Echo::NoAnswer),
            Err(ZonkError::SensorNoEcho {
                socket: "D22".into(),
                misses: 3
            })
        );
        assert_eq!(filter.add(Echo::Distance(30.0)), Ok(Some(30.0)));
    }

    #[test]
    fn a_missed_start_is_not_a_miss() {
        let mut filter = DistanceFilter::new(Socket::D22);
        for _ in 0..10 {
            assert_eq!(filter.add(Echo::MissedStart), Ok(None));
        }
    }
}
