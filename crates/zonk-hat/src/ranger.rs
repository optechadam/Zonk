//! The Grove ultrasonic ranger: one wire that carries both the ping and its echo.

use std::{
    collections::VecDeque,
    hint::spin_loop,
    time::{Duration, Instant},
};

use zonk_board::FURTHEST_CM;
use zonk_board::HardwareError;

use crate::{
    gpio::{Setup, Wired},
    socket::Socket,
};

const PING: Duration = Duration::from_micros(10);
const START_LIMIT: Duration = Duration::from_millis(20);
const END_LIMIT: Duration = Duration::from_millis(40);
const OUT_OF_RANGE_US: f64 = 30_000.0;
const US_PER_CM: f64 = 58.0;
/// Looks at the pin further apart than this make a reading wrong by 2 cm or more.
const WIDEST_GAP: Duration = Duration::from_micros(120);
/// Pings timed by watching the pin after one was late.
const WATCHED_PINGS: u32 = 50;
const KEPT_READINGS: usize = 3;
const MISSES_ALLOWED: u32 = 3;
/// About three seconds of pings that were too late to time.
const LATE_ALLOWED: u32 = 50;

/// What came back from one ping.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Echo {
    /// Something is this many centimeters away, or [`FURTHEST_CM`] when nothing is in range.
    Distance(f64),
    /// The sensor didn't answer.
    NoAnswer,
    /// The Pi was too busy to time the echo.
    Late,
}

/// An ultrasonic ranger.
#[derive(Debug)]
pub struct Ranger {
    wired: Wired,
    watched_pings: u32,
}

impl Ranger {
    /// Leave at least 60 ms between pings.
    pub(crate) const fn new(wired: Wired) -> Self {
        Self {
            wired,
            watched_pings: 0,
        }
    }

    /// The socket it is plugged into.
    #[must_use]
    pub const fn socket(&self) -> Socket {
        self.wired.socket
    }

    /// Sends one ping and waits for its echo, for up to 60 ms.
    ///
    /// The kernel times the echo. On a very busy Pi it starts too late, so after a late ping the
    /// next ones are timed by watching the pin, which costs more processor time.
    pub fn ping(&mut self) -> Result<Echo, HardwareError> {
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

    fn hear(&self) -> Result<Echo, HardwareError> {
        self.wired.change(Setup::Listen { edges: true })?;
        let Some(first) = self.wired.next_edge(START_LIMIT)? else {
            return Ok(Echo::NoAnswer);
        };
        if !first.rising {
            return Ok(Echo::Late);
        }
        let end = self.wired.next_edge(END_LIMIT)?;
        Ok(echo_between(first.at_ns, end.map(|edge| edge.at_ns)))
    }

    fn watch(&self) -> Result<Echo, HardwareError> {
        self.wired.change(Setup::Listen { edges: false })?;
        let look = || self.wired.reads_on();
        let Some(start) = watch_for(true, START_LIMIT, look, Instant::now)? else {
            return Ok(Echo::NoAnswer);
        };
        let end = watch_for(false, END_LIMIT, look, Instant::now)?;
        Ok(echo_watched(start, end))
    }

    fn talk(&self) -> Result<(), HardwareError> {
        self.wired.change(Setup::Output)?;
        while self.wired.next_edge(Duration::ZERO)?.is_some() {}
        self.wired.turn(true)?;
        let end = Instant::now() + PING;
        while Instant::now() < end {
            spin_loop();
        }
        self.wired.turn(false)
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
    wanted: bool,
    limit: Duration,
    mut look: impl FnMut() -> Result<bool, HardwareError>,
    mut now: impl FnMut() -> Instant,
) -> Result<Option<Seen>, HardwareError> {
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
        return Echo::Distance(f64::from(FURTHEST_CM));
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
        return Echo::Distance(f64::from(FURTHEST_CM));
    };
    echo_of(Duration::from_nanos(end.saturating_sub(start)))
}

fn echo_of(length: Duration) -> Echo {
    let microseconds = length.as_secs_f64() * 1e6;
    if microseconds >= OUT_OF_RANGE_US {
        Echo::Distance(f64::from(FURTHEST_CM))
    } else {
        Echo::Distance((microseconds / US_PER_CM).min(f64::from(FURTHEST_CM)))
    }
}

/// Smooths readings and decides when a sensor has stopped answering.
#[derive(Debug)]
pub struct DistanceFilter {
    socket: Socket,
    recent: VecDeque<f64>,
    misses: u32,
    late: u32,
}

impl DistanceFilter {
    /// A filter with no readings yet.
    #[must_use]
    pub const fn new(socket: Socket) -> Self {
        Self {
            socket,
            recent: VecDeque::new(),
            misses: 0,
            late: 0,
        }
    }

    /// Adds one echo. `None` until there is a reading. `SensorNoEcho` after three misses in a row,
    /// or `SensorTooLate` after three seconds without one that could be timed.
    pub fn add(&mut self, echo: Echo) -> Result<Option<f64>, HardwareError> {
        match echo {
            Echo::Distance(cm) => {
                self.misses = 0;
                self.late = 0;
                self.recent.push_back(cm);
                if self.recent.len() > KEPT_READINGS {
                    self.recent.pop_front();
                }
            }
            Echo::NoAnswer => self.misses = self.misses.saturating_add(1),
            Echo::Late => self.late = self.late.saturating_add(1),
        }
        if self.misses >= MISSES_ALLOWED {
            self.recent.clear();
            return Err(HardwareError::SensorNoEcho {
                socket: self.socket.to_string(),
                misses: self.misses,
            });
        }
        if self.late >= LATE_ALLOWED {
            self.recent.clear();
            return Err(HardwareError::SensorTooLate {
                socket: self.socket.to_string(),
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
    use zonk_board::SocketId;

    use std::cell::Cell;

    use zonk_board::{Place, Wire};

    use super::*;
    use crate::{gpio::Gpio, testing::FakePins};

    fn micros(length: u64) -> Echo {
        echo_between(1_000, Some(1_000 + length * 1_000))
    }

    fn ranger(pins: &FakePins) -> Ranger {
        let gpio = Gpio::new(pins.clone());
        Ranger::new(
            gpio.open(&Place::new(SocketId::D22, Wire::First), Setup::Output)
                .unwrap(),
        )
    }

    #[test]
    fn a_ping_talks_then_listens_on_the_same_wire() {
        let pins = FakePins::default();
        pins.give_edges(&[Some((true, 100)), Some((false, 680))]);
        assert_eq!(ranger(&pins).ping(), Ok(Echo::Distance(10.0)));
        assert_eq!(
            pins.log(),
            ["22 Output", "22 Output", "22 Listen { edges: true }"]
        );
        assert!(!pins.level(22), "the ping was ended");
    }

    #[test]
    fn a_ping_without_an_echo_is_no_answer_and_an_endless_echo_is_far() {
        let pins = FakePins::default();
        pins.give_edges(&[None, Some((true, 100)), None]);
        let mut ranger = ranger(&pins);
        assert_eq!(ranger.ping(), Ok(Echo::NoAnswer));
        assert_eq!(ranger.ping(), Ok(Echo::Distance(350.0)));
    }

    #[test]
    fn after_a_late_ping_the_pin_is_watched_for_a_while() {
        let pins = FakePins::default();
        pins.give_edges(&[Some((false, 680))]);
        let mut ranger = ranger(&pins);
        ranger.watched_pings = 0;
        assert_eq!(ranger.ping(), Ok(Echo::Late));
        assert_eq!(ranger.ping(), Ok(Echo::NoAnswer));
        assert_eq!(pins.log().last().unwrap(), "22 Listen { edges: false }");
        ranger.watched_pings = 0;
        assert_eq!(ranger.ping(), Ok(Echo::NoAnswer));
        assert_eq!(pins.log().last().unwrap(), "22 Listen { edges: true }");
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
    fn watch_script(looks: &[(bool, u64)], limit: Duration) -> Option<Seen> {
        let begin = Instant::now();
        let clock = Cell::new(0);
        let mut script = looks.iter();
        let look = || {
            let &(value, pause) = script.next().unwrap();
            clock.set(clock.get() + pause);
            Ok(value)
        };
        let now = || begin + Duration::from_micros(clock.get());
        watch_for(false, limit, look, now).unwrap()
    }

    #[test]
    fn a_change_seen_at_once_is_sharp() {
        let looks = [(true, 3), (true, 3), (false, 3)];
        assert!(watch_script(&looks, END_LIMIT).unwrap().sharp());
    }

    #[test]
    fn a_pause_right_after_a_look_is_not_sharp() {
        let looks = [(true, 3), (true, 4_000), (false, 3)];
        assert!(!watch_script(&looks, END_LIMIT).unwrap().sharp());
    }

    #[test]
    fn a_pause_during_the_last_look_is_not_sharp() {
        let looks = [(true, 3), (false, 4_000)];
        assert!(!watch_script(&looks, END_LIMIT).unwrap().sharp());
    }

    #[test]
    fn a_change_before_the_first_look_is_not_sharp() {
        assert!(!watch_script(&[(false, 3)], END_LIMIT).unwrap().sharp());
    }

    #[test]
    fn watching_gives_up_at_the_limit() {
        let looks = [(true, 15_000); 3];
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
            Err(HardwareError::SensorNoEcho {
                socket: "D22".into(),
                misses: 3
            })
        );
        assert_eq!(filter.add(Echo::Distance(30.0)), Ok(Some(30.0)));
    }

    #[test]
    fn a_late_reading_is_not_a_miss() {
        let mut filter = DistanceFilter::new(Socket::D22);
        for _ in 1..LATE_ALLOWED {
            assert_eq!(filter.add(Echo::Late), Ok(None));
        }
        let socket = "D22".into();
        assert_eq!(
            filter.add(Echo::Late),
            Err(HardwareError::SensorTooLate { socket })
        );
        assert_eq!(filter.add(Echo::Distance(20.0)), Ok(Some(20.0)));
        assert_eq!(filter.add(Echo::Late), Ok(Some(20.0)));
    }
}
