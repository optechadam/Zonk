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
/// Looks at the pin further apart than this make a reading wrong by 2 cm or more.
const WIDEST_GAP: Duration = Duration::from_micros(120);
/// Pings timed by watching the pin after one was late.
const WATCHED_PINGS: u32 = 50;
const KEPT_READINGS: usize = 3;
const MISSES_ALLOWED: u32 = 3;

/// What came back from one ping.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Echo {
    /// Something is this many centimeters away, or 350 when nothing is in range.
    Distance(f64),
    /// The sensor didn't answer.
    NoAnswer,
    /// The Pi was too busy to time the echo.
    Late,
}

/// An ultrasonic ranger on a socket's first wire.
#[derive(Debug)]
pub struct Ranger {
    line: Line,
    watched_pings: u32,
}

impl Ranger {
    /// Takes the socket. Leave at least 60 ms between pings.
    pub fn new(gpio: &Gpio, socket: Socket) -> Result<Self, ZonkError> {
        Ok(Self {
            line: gpio.output(socket)?,
            watched_pings: 0,
        })
    }

    /// Sends one ping and waits for its echo, for up to 60 ms.
    ///
    /// The kernel times the echo. On a very busy Pi it starts too late, so after a late ping the
    /// next ones are timed by watching the pin, which costs more processor time.
    pub fn ping(&mut self) -> Result<Echo, ZonkError> {
        self.talk()?;
        if self.watched_pings > 0 {
            self.watched_pings = self.watched_pings.saturating_sub(1);
            return self.watch();
        }
        let echo = self.hear()?;
        if echo == Echo::Late {
            self.watched_pings = WATCHED_PINGS;
        }
        Ok(echo)
    }

    fn hear(&self) -> Result<Echo, ZonkError> {
        self.listen(Some(EdgeDetection::BothEdges))?;
        let Some(first) = self.next_edge(START_LIMIT)? else {
            return Ok(Echo::NoAnswer);
        };
        if first.kind == EdgeKind::Falling {
            return Ok(Echo::Late);
        }
        let end = self.next_edge(END_LIMIT)?;
        Ok(echo_between(
            first.timestamp_ns,
            end.map(|edge| edge.timestamp_ns),
        ))
    }

    fn watch(&self) -> Result<Echo, ZonkError> {
        self.listen(None)?;
        let Some(start) = self.wait_level(Value::Active, START_LIMIT)? else {
            return Ok(Echo::NoAnswer);
        };
        let end = self.wait_level(Value::Inactive, END_LIMIT)?;
        Ok(echo_watched(start, end))
    }

    fn wait_level(&self, wanted: Value, limit: Duration) -> Result<Option<Seen>, ZonkError> {
        let look = || {
            self.line
                .request
                .lone_value()
                .map_err(|error| self.failed(&error))
        };
        watch_for(wanted, limit, look, Instant::now)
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

    fn listen(&self, edges: Option<EdgeDetection>) -> Result<(), ZonkError> {
        let mut input = Config::default();
        input
            .with_line(self.line.socket.first_pin())
            .as_input()
            .with_edge_detection(edges);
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

/// A change seen on the pin, and the last look before it.
#[derive(Debug, Clone, Copy)]
struct Seen {
    before: Option<Instant>,
    at: Instant,
}

impl Seen {
    /// Whether the change was seen soon enough after it happened.
    fn sharp(self) -> bool {
        self.before
            .is_some_and(|before| self.at.saturating_duration_since(before) <= WIDEST_GAP)
    }
}

/// Looks at the pin over and over until it reads `wanted`, or until `limit` has passed.
fn watch_for(
    wanted: Value,
    limit: Duration,
    mut look: impl FnMut() -> Result<Value, ZonkError>,
    mut now: impl FnMut() -> Instant,
) -> Result<Option<Seen>, ZonkError> {
    let begin = now();
    let mut before = None;
    loop {
        let asked = now();
        let value = look()?;
        let at = now();
        if value == wanted {
            return Ok(Some(Seen { before, at }));
        }
        if at.saturating_duration_since(begin) >= limit {
            return Ok(None);
        }
        before = Some(asked);
    }
}

/// Turns a watched echo into a distance, or `Late` if the Pi looked away at either end.
fn echo_watched(start: Seen, end: Option<Seen>) -> Echo {
    let Some(end) = end else {
        return Echo::Distance(FURTHEST_CM);
    };
    if start.sharp() && end.sharp() {
        echo_of(end.at.saturating_duration_since(start.at))
    } else {
        Echo::Late
    }
}

/// Turns the echo's start and end, in nanoseconds, into a distance.
fn echo_between(start: u64, end: Option<u64>) -> Echo {
    let Some(end) = end else {
        return Echo::Distance(FURTHEST_CM);
    };
    echo_of(Duration::from_nanos(end.saturating_sub(start)))
}

fn echo_of(length: Duration) -> Echo {
    let microseconds = length.as_secs_f64() * 1e6;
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
            Echo::Late => {}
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
    use std::cell::Cell;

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

    /// Runs `watch_for` on scripted looks: the pin's level, and the pause after reading it.
    fn watch_script(looks: &[(Value, u64)], limit: Duration) -> Option<Seen> {
        let begin = Instant::now();
        let clock = Cell::new(0);
        let mut script = looks.iter();
        let look = || {
            let &(value, pause) = script.next().unwrap();
            clock.set(clock.get() + pause);
            Ok(value)
        };
        let now = || begin + Duration::from_micros(clock.get());
        watch_for(Value::Inactive, limit, look, now).unwrap()
    }

    #[test]
    fn a_change_seen_at_once_is_sharp() {
        let looks = [(Value::Active, 3), (Value::Active, 3), (Value::Inactive, 3)];
        assert!(watch_script(&looks, END_LIMIT).unwrap().sharp());
    }

    #[test]
    fn a_pause_right_after_a_look_is_not_sharp() {
        let looks = [
            (Value::Active, 3),
            (Value::Active, 4_000),
            (Value::Inactive, 3),
        ];
        assert!(!watch_script(&looks, END_LIMIT).unwrap().sharp());
    }

    #[test]
    fn a_pause_during_the_last_look_is_not_sharp() {
        let looks = [(Value::Active, 3), (Value::Inactive, 4_000)];
        assert!(!watch_script(&looks, END_LIMIT).unwrap().sharp());
    }

    #[test]
    fn a_change_before_the_first_look_is_not_sharp() {
        assert!(
            !watch_script(&[(Value::Inactive, 3)], END_LIMIT)
                .unwrap()
                .sharp()
        );
    }

    #[test]
    fn watching_gives_up_at_the_limit() {
        let looks = [(Value::Active, 15_000); 3];
        assert!(watch_script(&looks, END_LIMIT).is_none());
    }

    #[test]
    fn a_watched_echo_counts_only_if_both_ends_were_sharp() {
        let begin = Instant::now();
        let seen = |at: u64, gap: u64| Seen {
            before: Some(begin + Duration::from_micros(at - gap)),
            at: begin + Duration::from_micros(at),
        };
        assert_eq!(
            echo_watched(seen(500, 5), Some(seen(1_080, 5))),
            Echo::Distance(10.0)
        );
        assert_eq!(echo_watched(seen(500, 5), None), Echo::Distance(350.0));
        assert_eq!(
            echo_watched(seen(500, 5), Some(seen(5_000, 900))),
            Echo::Late
        );
        assert_eq!(
            echo_watched(seen(500, 400), Some(seen(1_080, 5))),
            Echo::Late
        );
        let already_begun = Seen {
            before: None,
            at: begin,
        };
        assert_eq!(echo_watched(already_begun, Some(seen(580, 5))), Echo::Late);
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
    fn a_late_reading_is_not_a_miss() {
        let mut filter = DistanceFilter::new(Socket::D22);
        for _ in 0..10 {
            assert_eq!(filter.add(Echo::Late), Ok(None));
        }
    }
}
