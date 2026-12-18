//! The DHT11 temperature and humidity sensor. It answers on one wire: the Pi holds the wire low to
//! ask, then the sensor sends 40 bits as high pulses, short for 0 and long for 1. The kernel
//! times each edge, so a busy Pi still reads the pulses right. A reading that doesn't add up is
//! thrown away, and the next one is tried a second later.

use std::{
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        mpsc::{RecvTimeoutError, Sender, channel},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use zonk_board::{Air, Climate};
use zonk_errors::ZonkError;

use crate::{
    gpio::{Edge, Setup, Wired},
    socket::Socket,
};

/// How long the Pi holds the wire low to ask. The sensor needs at least 18 ms.
const ASK: Duration = Duration::from_millis(20);
/// The longest wait for the next edge. Edges in an answer are at most 80 µs apart.
const EDGE_LIMIT: Duration = Duration::from_millis(5);
/// More edges than any answer has, so a noisy wire can't keep the reader busy.
const MOST_EDGES: usize = 100;
const BITS: usize = 40;
/// A high pulse longer than this is a 1. A 0 lasts about 27 µs and a 1 about 70 µs.
const ONE_FROM_NS: u64 = 48_000;
/// Readings without a good answer before the sensor counts as lost.
const MISSES_ALLOWED: u32 = 5;
const LOWEST_CELSIUS: f64 = -40.0;
const HIGHEST_CELSIUS: f64 = 80.0;
const HIGHEST_HUMIDITY: f64 = 100.0;

/// Why an answer was thrown away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Garbled {
    /// Fewer than 40 pulses came back. Nothing came back if the sensor isn't plugged in.
    TooFewPulses(usize),
    /// The bits don't add up to the check at the end.
    Checksum,
    /// The numbers can't be real, such as everything 0.
    OutOfRange,
}

/// What came back from asking once.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Heard {
    /// How many edges the kernel saw.
    pub edges: usize,
    /// The reading, or why there wasn't one.
    pub air: Result<Air, Garbled>,
}

/// A DHT11 that reads only when asked, for testing one.
#[derive(Debug)]
pub struct Dht(Wired);

impl Dht {
    /// The wire must be set up for `Setup::Pulses`. Leave at least a second between readings.
    pub(crate) const fn new(wired: Wired) -> Self {
        Self(wired)
    }

    /// The socket it is plugged into.
    #[must_use]
    pub const fn socket(&self) -> Socket {
        self.0.socket
    }

    /// Asks for a reading and waits for it, which takes about 30 ms.
    pub fn ask(&mut self) -> Result<Heard, ZonkError> {
        self.0.change(Setup::Output)?;
        // Edges left from before would spoil this answer.
        for _ in 0..MOST_EDGES {
            if self.0.next_edge(Duration::ZERO)?.is_none() {
                break;
            }
        }
        thread::sleep(ASK);
        self.0.change(Setup::Pulses)?;
        let mut edges = Vec::with_capacity(MOST_EDGES);
        while edges.len() < MOST_EDGES {
            match self.0.next_edge(EDGE_LIMIT)? {
                Some(edge) => edges.push(edge),
                None => break,
            }
        }
        Ok(Heard {
            edges: edges.len(),
            air: decode(&edges),
        })
    }
}

/// Reads the last 40 high pulses as five bytes: humidity, its tenths, temperature, its tenths,
/// and a check. Any edges before them, such as the sensor saying it is ready, are left out.
fn decode(edges: &[Edge]) -> Result<Air, Garbled> {
    let pulses: Vec<u64> = edges
        .windows(2)
        .filter_map(|pair| match pair {
            [start, end] if start.rising && !end.rising => {
                Some(end.at_ns.saturating_sub(start.at_ns))
            }
            _ => None,
        })
        .collect();
    let first = pulses
        .len()
        .checked_sub(BITS)
        .ok_or(Garbled::TooFewPulses(pulses.len()))?;
    let mut bytes = [0_u8; 5];
    let bits = pulses.get(first..).unwrap_or_default();
    for (byte, chunk) in bytes.iter_mut().zip(bits.chunks(8)) {
        for &pulse in chunk {
            *byte = (*byte << 1) | u8::from(pulse > ONE_FROM_NS);
        }
    }
    let [humidity, humidity_tenths, whole, tenths, check] = bytes;
    let sum = [humidity, humidity_tenths, whole, tenths]
        .iter()
        .fold(0_u8, |sum, &byte| sum.wrapping_add(byte));
    if sum != check {
        return Err(Garbled::Checksum);
    }
    // Below freezing, the top bit of the tenths is set.
    let size = f64::from(whole) + f64::from(tenths & 0x7F) / 10.0;
    let celsius = if tenths & 0x80 == 0 { size } else { -size };
    let humidity = f64::from(humidity) + f64::from(humidity_tenths) / 10.0;
    let real = (LOWEST_CELSIUS..=HIGHEST_CELSIUS).contains(&celsius)
        && humidity > 0.0
        && humidity <= HIGHEST_HUMIDITY;
    if real {
        Ok(Air { celsius, humidity })
    } else {
        Err(Garbled::OutOfRange)
    }
}

/// How often to read.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Pace {
    /// Before the first reading.
    pub(crate) first: Duration,
    /// After a good reading.
    pub(crate) between: Duration,
    /// After one that was thrown away. The sensor needs a second between readings.
    pub(crate) retry: Duration,
}

impl Pace {
    /// The DHT11 measures about once a second, and warms itself up if read more often.
    pub(crate) const DHT11: Self = Self {
        first: Duration::from_millis(50),
        between: Duration::from_secs(2),
        retry: Duration::from_secs(1),
    };
}

type Latest = Arc<Mutex<Result<Option<Air>, ZonkError>>>;

/// A sensor that reads in the background, on its own thread. Its socket is free once this is
/// dropped.
#[derive(Debug)]
pub(crate) struct Measuring {
    latest: Latest,
    stop: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Measuring {
    pub(crate) fn start(dht: Dht, pace: Pace) -> Result<Self, ZonkError> {
        let socket = dht.socket().to_string();
        let latest = Latest::new(Mutex::new(Ok(None)));
        let (stop, stopped) = channel::<()>();
        let shared = Arc::clone(&latest);
        let thread = thread::Builder::new()
            .name(format!("dht {socket}"))
            .spawn(move || {
                let mut dht = dht;
                let mut misses = 0_u32;
                let mut wait = pace.first;
                // Anything but a timeout means this was dropped.
                while stopped.recv_timeout(wait) == Err(RecvTimeoutError::Timeout) {
                    let reading = match dht.ask() {
                        Ok(Heard { air: Ok(air), .. }) => {
                            misses = 0;
                            Some(Ok(Some(air)))
                        }
                        Ok(Heard { air: Err(_), .. }) => {
                            misses = misses.saturating_add(1);
                            (misses >= MISSES_ALLOWED).then(|| {
                                let socket = dht.socket().to_string();
                                Err(ZonkError::ClimateNoAnswer { socket, misses })
                            })
                        }
                        Err(error) => Some(Err(error)),
                    };
                    wait = if misses == 0 {
                        pace.between
                    } else {
                        pace.retry
                    };
                    // A thrown-away reading keeps the last good one, until there are too many.
                    if let Some(reading) = reading {
                        *lock(&shared) = reading;
                    }
                }
            })
            .map_err(|error| ZonkError::PinFailed {
                socket,
                detail: error.to_string(),
            })?;
        Ok(Self {
            latest,
            stop: Some(stop),
            thread: Some(thread),
        })
    }
}

impl Climate for Measuring {
    fn latest(&mut self) -> Result<Option<Air>, ZonkError> {
        lock(&self.latest).clone()
    }
}

impl Drop for Measuring {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(thread) = self.thread.take() {
            // A reading takes about 30 ms, then the thread ends and gives the wire back. A panic
            // in it was already reported by the panic hook.
            thread.join().unwrap_or_default();
        }
    }
}

fn lock(latest: &Latest) -> MutexGuard<'_, Result<Option<Air>, ZonkError>> {
    latest.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::time::Instant;

    use zonk_board::Wire;

    use super::*;
    use crate::{
        gpio::Gpio,
        testing::{FakePins, place},
    };

    /// The edges of a whole answer, as rising and microseconds, with the sensor's "ready" first.
    pub(crate) fn answer(bytes: [u8; 5]) -> Vec<Option<(bool, u64)>> {
        let mut now = 0;
        let mut edges = vec![Some((true, now))];
        let mut at = |rising: bool, after: u64| {
            now += after;
            edges.push(Some((rising, now)));
        };
        at(false, 30);
        at(true, 80);
        at(false, 80);
        for byte in bytes {
            for bit in (0..8).rev() {
                at(true, 50);
                at(false, if (byte >> bit) & 1 == 1 { 70 } else { 27 });
            }
        }
        at(true, 50);
        edges.push(None);
        edges
    }

    fn edges(given: &[Option<(bool, u64)>]) -> Vec<Edge> {
        given
            .iter()
            .flatten()
            .map(|&(rising, micros)| Edge {
                rising,
                at_ns: micros * 1_000,
            })
            .collect()
    }

    fn air(celsius: f64, humidity: f64) -> Air {
        Air { celsius, humidity }
    }

    #[test]
    fn an_answer_gives_temperature_in_tenths_and_humidity() {
        assert_eq!(
            decode(&edges(&answer([45, 0, 23, 4, 72]))),
            Ok(air(23.4, 45.0))
        );
        assert_eq!(
            decode(&edges(&answer([80, 5, 0, 0, 85]))),
            Ok(air(0.0, 80.5))
        );
    }

    #[test]
    fn below_freezing_has_the_top_bit_of_the_tenths_set() {
        let tenths = 0x80 | 5;
        let check = 30_u8.wrapping_add(2).wrapping_add(tenths);
        let found = decode(&edges(&answer([30, 0, 2, tenths, check])));
        assert_eq!(found, Ok(air(-2.5, 30.0)));
    }

    #[test]
    fn the_check_byte_wraps_around() {
        // 95 + 5 + 39 + 133 is 272, which is 16 once it wraps past 255.
        let found = decode(&edges(&answer([95, 5, 39, 0x80 | 5, 16])));
        assert_eq!(found, Ok(air(-39.5, 95.5)));
    }

    #[test]
    fn noise_before_the_answer_is_left_out() {
        let mut noisy = vec![Some((false, 0)), Some((true, 1)), Some((true, 2))];
        let later = answer([45, 0, 23, 4, 72])
            .into_iter()
            .map(|edge| edge.map(|(rising, micros)| (rising, micros + 10)));
        noisy.extend(later);
        assert_eq!(decode(&edges(&noisy)), Ok(air(23.4, 45.0)));
    }

    #[test]
    fn a_bad_answer_is_thrown_away_and_says_why() {
        assert_eq!(decode(&[]), Err(Garbled::TooFewPulses(0)));
        let mut short = answer([45, 0, 23, 4, 72]);
        short.truncate(60);
        // The wire let go, the sensor's "ready" and 28 bits.
        assert_eq!(decode(&edges(&short)), Err(Garbled::TooFewPulses(30)));
        let wrong = decode(&edges(&answer([45, 0, 23, 4, 73])));
        assert_eq!(wrong, Err(Garbled::Checksum));
        let nothing = decode(&edges(&answer([0, 0, 0, 0, 0])));
        assert_eq!(nothing, Err(Garbled::OutOfRange));
        let too_damp = decode(&edges(&answer([101, 0, 20, 0, 121])));
        assert_eq!(too_damp, Err(Garbled::OutOfRange));
    }

    fn dht(pins: &FakePins) -> Result<Dht, ZonkError> {
        let gpio = Gpio::new(pins.clone());
        Ok(Dht::new(
            gpio.open(&place("D5", Wire::First), Setup::Pulses)?,
        ))
    }

    #[test]
    fn asking_holds_the_wire_low_then_listens() {
        let pins = FakePins::default();
        pins.give_edges(&answer([45, 0, 23, 4, 72]));
        let mut sensor = dht(&pins).unwrap();
        let heard = sensor.ask().unwrap();
        assert_eq!(heard.edges, 85);
        assert_eq!(heard.air, Ok(air(23.4, 45.0)));
        assert_eq!(pins.log(), ["5 Pulses", "5 Output", "5 Pulses"]);
        assert_eq!(sensor.socket(), Socket::D5);
        let silent = sensor.ask().unwrap();
        assert_eq!(silent.edges, 0);
        pins.fail();
        assert!(matches!(sensor.ask(), Err(ZonkError::PinFailed { .. })));
    }

    #[test]
    fn a_noisy_wire_is_read_only_so_far() {
        let pins = FakePins::default();
        pins.echo(Some(10));
        let mut sensor = dht(&pins).unwrap();
        let heard = sensor.ask().unwrap();
        assert_eq!(heard.edges, MOST_EDGES);
    }

    const FAST: Pace = Pace {
        first: Duration::from_millis(1),
        between: Duration::from_millis(5),
        retry: Duration::from_millis(1),
    };

    fn wait_for(sensor: &mut Measuring, wanted: impl Fn(&Result<Option<Air>, ZonkError>) -> bool) {
        let end = Instant::now() + Duration::from_secs(5);
        while !wanted(&sensor.latest()) {
            assert!(Instant::now() < end, "still {:?}", sensor.latest());
            thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn it_reads_by_itself_and_keeps_a_good_reading_through_a_few_misses() {
        let pins = FakePins::default();
        let mut sensor = Measuring::start(dht(&pins).unwrap(), FAST).unwrap();
        assert_eq!(sensor.latest(), Ok(None));
        pins.give_edges(&answer([45, 0, 23, 4, 72]));
        wait_for(&mut sensor, |latest| *latest == Ok(Some(air(23.4, 45.0))));
        wait_for(&mut sensor, |latest| {
            matches!(latest, Err(ZonkError::ClimateNoAnswer { misses: 5.., .. }))
        });
        pins.give_edges(&answer([50, 0, 20, 0, 70]));
        wait_for(&mut sensor, |latest| *latest == Ok(Some(air(20.0, 50.0))));
        pins.fail();
        wait_for(&mut sensor, |latest| {
            matches!(latest, Err(ZonkError::PinFailed { .. }))
        });
    }

    #[test]
    fn a_dropped_sensor_gives_its_socket_back_at_once() {
        let pins = FakePins::default();
        for _ in 0..3 {
            let sensor = Measuring::start(dht(&pins).unwrap(), Pace::DHT11).unwrap();
            assert!(dht(&pins).is_err());
            drop(sensor);
        }
        assert!(dht(&pins).is_ok());
    }
}
