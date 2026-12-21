//! The DHT11 temperature and humidity sensor. It answers on one wire: the Pi holds the wire low to
//! ask, then the sensor sends 40 bits as high pulses, short for 0 and long for 1. The kernel
//! times each edge, so a busy Pi still reads the pulses right. A reading that doesn't add up is
//! thrown away, and the next one is tried a second later.

use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        mpsc::{RecvTimeoutError, Sender, channel},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use zonk_board::{Air, Climate};
use zonk_errors::ZonkError;
use zonk_util::sync::lock;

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
const BITS: u32 = 40;
/// A high pulse longer than this is a 1. A 0 lasts about 27 µs and a 1 about 70 µs.
const ONE_FROM_NS: u64 = 48_000;
/// From one fall to the next, or one rise to the next, longer than this is a 1. Each bit is a low
/// of about 50 µs and then its pulse, so a 0 takes about 78 µs and a 1 about 124 µs.
const ONE_FROM_PERIOD_NS: u64 = 100_000;
/// Readings without a good answer before the sensor counts as lost.
const MISSES_ALLOWED: u32 = 5;
const LOWEST_CELSIUS: f64 = -40.0;
const HIGHEST_CELSIUS: f64 = 80.0;
const HIGHEST_HUMIDITY: f64 = 100.0;

/// Why an answer was thrown away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Garbled {
    /// Fewer than 40 bits could be read: this many. None can be if the sensor isn't plugged in.
    TooFewBits(usize),
    /// The bits don't add up to the check at the end.
    Checksum,
    /// The numbers can't be real, such as everything 0.
    OutOfRange,
}

/// What came back from asking once.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Heard {
    /// How many edges the kernel reported.
    pub edges: usize,
    /// How many more it saw but couldn't report, because they came too close together.
    pub missed: u32,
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
            missed: missed(&edges),
            air: decode(&edges),
        })
    }
}

/// How many edges are missing from the numbers between the first and the last.
fn missed(edges: &[Edge]) -> u32 {
    let (Some(first), Some(last)) = (edges.first(), edges.last()) else {
        return 0;
    };
    let counted = last.number.saturating_sub(first.number).saturating_add(1);
    counted.saturating_sub(u32::try_from(edges.len()).unwrap_or(u32::MAX))
}

/// Reads the 40 bits at the end of an answer as five bytes: humidity, its tenths, temperature,
/// its tenths, and a check.
fn decode(edges: &[Edge]) -> Result<Air, Garbled> {
    let answer = Answer::new(edges);
    let mut bits: Vec<Option<bool>> = (0..BITS)
        .map(|bit| answer.as_ref().and_then(|answer| answer.one(bit)))
        .collect();
    // The first bit comes while the wire is still being set to listen, so its edges are often
    // missed. It is the top bit of the humidity, worth 128, and humidity is never more than 100,
    // so it is always 0. Any later bit shows that an answer came.
    if let Some((first, rest)) = bits.split_first_mut()
        && rest.iter().any(Option::is_some)
    {
        first.get_or_insert(false);
    }
    let heard = bits.iter().flatten().count();
    if heard < bits.len() {
        return Err(Garbled::TooFewBits(heard));
    }
    let mut bytes = [0_u8; 5];
    for (byte, chunk) in bytes.iter_mut().zip(bits.chunks(8)) {
        for &one in chunk.iter().flatten() {
            *byte = (*byte << 1) | u8::from(one);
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

/// The edges of an answer, found by counting back from its end.
///
/// The kernel can lose an edge that comes within about 25 µs of the one before, and then says
/// the next one went the wrong way. It still counts every edge, so the count shows which edges
/// are missing and which way each one went. An answer ends with the sensor letting go of the
/// wire, a rise, so each bit's rise is an even number of edges before that, and its fall comes
/// next.
struct Answer {
    times: BTreeMap<u32, u64>,
    last: u32,
}

impl Answer {
    fn new(edges: &[Edge]) -> Option<Self> {
        let last = edges.last()?.number;
        let times = edges.iter().map(|edge| (edge.number, edge.at_ns)).collect();
        Some(Self { times, last })
    }

    /// When the edge this many before the last one came, if the kernel reported it.
    fn before_end(&self, count: u32) -> Option<u64> {
        let number = self.last.checked_sub(count)?;
        self.times.get(&number).copied()
    }

    /// Whether a bit is 1, or `None` if too many of its edges are missing to tell.
    fn one(&self, bit: u32) -> Option<bool> {
        let rise = BITS.checked_sub(bit)?.checked_mul(2)?;
        let fall = rise.checked_sub(1)?;
        let time = |count| self.before_end(count);
        let between = |earlier, later| Some(time(later)?.saturating_sub(time(earlier)?));
        if let Some(pulse) = between(rise, fall) {
            return Some(pulse > ONE_FROM_NS);
        }
        // Without its rise, the time since the last bit's fall. Without its fall, the time to the
        // next bit's rise.
        let period =
            between(rise.saturating_add(1), fall).or_else(|| between(rise, rise.checked_sub(2)?));
        period.map(|period| period > ONE_FROM_PERIOD_NS)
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

/// Answers thrown away in a row.
#[derive(Debug, Default)]
struct Misses(u32);

impl Misses {
    /// What the latest reading becomes after asking once, or nothing to keep the one before. A
    /// thrown-away answer keeps the last good reading, until there are too many in a row. The log
    /// notes when the sensor counts as lost, with why the last answer was thrown away, and when
    /// it answers again.
    fn after(
        &mut self,
        asked: Result<Heard, ZonkError>,
        socket: &str,
    ) -> Option<Result<Option<Air>, ZonkError>> {
        match asked {
            Ok(Heard { air: Ok(air), .. }) => {
                if self.0 >= MISSES_ALLOWED {
                    tracing::info!(socket, misses = self.0, "the sensor answers again");
                }
                self.0 = 0;
                Some(Ok(Some(air)))
            }
            Ok(Heard {
                air: Err(garbled),
                edges,
                missed,
            }) => {
                self.0 = self.0.saturating_add(1);
                if self.0 == MISSES_ALLOWED {
                    tracing::warn!(
                        socket,
                        ?garbled,
                        edges,
                        missed,
                        "the sensor stopped answering"
                    );
                }
                (self.0 >= MISSES_ALLOWED).then(|| {
                    Err(ZonkError::ClimateNoAnswer {
                        socket: socket.to_owned(),
                        misses: self.0,
                    })
                })
            }
            Err(error) => Some(Err(error)),
        }
    }
}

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
                let mut misses = Misses::default();
                let mut wait = pace.first;
                // Anything but a timeout means this was dropped.
                while stopped.recv_timeout(wait) == Err(RecvTimeoutError::Timeout) {
                    let socket = dht.socket().to_string();
                    let reading = misses.after(dht.ask(), &socket);
                    wait = if misses.0 == 0 {
                        pace.between
                    } else {
                        pace.retry
                    };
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

#[cfg(test)]
pub(crate) mod tests {
    use std::time::Instant;

    use zonk_board::Wire;
    use zonk_util::log::logged;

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

    /// Edges numbered in turn, as the kernel numbers them when it misses none.
    fn edges(given: &[Option<(bool, u64)>]) -> Vec<Edge> {
        given
            .iter()
            .flatten()
            .zip(1..)
            .map(|(&(rising, micros), number)| Edge {
                rising,
                at_ns: micros * 1_000,
                number,
            })
            .collect()
    }

    /// Where each bit's edges are in [`answer`]: after the wire let go, the sensor pulls it low,
    /// says it is ready with a high and a low, then sends each bit as a rise and a fall.
    const fn rise_of(bit: usize) -> usize {
        4 + 2 * bit
    }

    const fn fall_of(bit: usize) -> usize {
        rise_of(bit) + 1
    }

    fn bit_of(bytes: [u8; 5], bit: usize) -> bool {
        (bytes[bit / 8] >> (7 - bit % 8)) & 1 == 1
    }

    /// What a busy Pi's kernel reports for a whole answer: it leaves out the edges at the places
    /// `lost` picks, and says the edge after each one went the wrong way. Each edge keeps its
    /// number, so a lost one leaves a gap. This is what a Pi 4 did with a DHT11 on D24.
    fn busy(bytes: [u8; 5], lost: impl Fn(usize) -> bool) -> Vec<Edge> {
        let mut heard = Vec::new();
        let mut wrong_way = false;
        for (place, edge) in edges(&answer(bytes)).into_iter().enumerate() {
            if lost(place) {
                wrong_way = true;
            } else {
                heard.push(Edge {
                    rising: edge.rising != wrong_way,
                    ..edge
                });
                wrong_way = false;
            }
        }
        heard
    }

    const READING: [u8; 5] = [45, 0, 23, 4, 72];

    #[test]
    fn a_short_pulse_whose_rise_was_lost_is_read_from_the_falls() {
        let short_pulse_rises =
            |place| (0..40).any(|bit| place == rise_of(bit) && !bit_of(READING, bit));
        let heard = busy(READING, short_pulse_rises);
        // 29 of the bits are 0.
        assert_eq!(heard.len(), 85 - 29);
        assert_eq!(decode(&heard), Ok(air(23.4, 45.0)));
    }

    #[test]
    fn a_pulse_whose_fall_was_lost_is_read_from_the_rises() {
        let falls = |place| [5, 17, 26, 39].into_iter().any(|bit| place == fall_of(bit));
        assert_eq!(decode(&busy(READING, falls)), Ok(air(23.4, 45.0)));
    }

    #[test]
    fn a_bit_with_none_of_its_edges_cant_be_read() {
        let bit_10 = |place| place == rise_of(10) || place == fall_of(10);
        assert_eq!(decode(&busy(READING, bit_10)), Err(Garbled::TooFewBits(39)));
        let second_bit = |place| place == rise_of(1) || place == fall_of(1);
        assert_eq!(
            decode(&busy(READING, second_bit)),
            Err(Garbled::TooFewBits(39))
        );
        let one_edge = edges(&answer(READING)).split_off(84);
        assert_eq!(decode(&one_edge), Err(Garbled::TooFewBits(0)));
    }

    #[test]
    fn missed_edges_are_counted_from_the_gaps() {
        assert_eq!(missed(&[]), 0);
        assert_eq!(missed(&edges(&answer(READING))), 0);
        let some = |place| place == 0 || place == rise_of(3) || place == fall_of(7);
        // Edges lost before the first one reported can't be counted.
        assert_eq!(missed(&busy(READING, some)), 2);
    }

    #[test]
    fn the_first_bit_is_0_when_the_start_of_the_answer_was_lost() {
        // The wire is still being set to listen when the sensor starts, so this happens often.
        let start = |place| place <= rise_of(0);
        assert_eq!(decode(&busy(READING, start)), Ok(air(23.4, 45.0)));
        let whole_first_bit = |place| place <= fall_of(0);
        assert_eq!(decode(&busy(READING, whole_first_bit)), Ok(air(23.4, 45.0)));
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
        assert_eq!(decode(&[]), Err(Garbled::TooFewBits(0)));
        let mut short = answer([45, 0, 23, 4, 72]);
        short.truncate(rise_of(28));
        // An answer cut off after 28 bits is read back from its last edge, so bits 1 to 10 have
        // no edges at all. The first bit counts as 0.
        assert_eq!(decode(&edges(&short)), Err(Garbled::TooFewBits(30)));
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
        assert_eq!(heard.missed, 0);
        assert_eq!(heard.air, Ok(air(23.4, 45.0)));
        assert_eq!(pins.log(), ["5 Pulses", "5 Output", "5 Pulses"]);
        assert_eq!(sensor.socket(), Socket::D5);
        let silent = sensor.ask().unwrap();
        assert_eq!(silent.edges, 0);
        pins.fail();
        assert!(matches!(sensor.ask(), Err(ZonkError::PinFailed { .. })));
    }

    #[test]
    fn a_busy_kernel_still_gives_a_reading() {
        let pins = FakePins::default();
        let short_pulse_rises =
            |place| (0..40).any(|bit| place == rise_of(bit) && !bit_of(READING, bit));
        pins.give_heard(&busy(READING, |place| {
            place < 3 || short_pulse_rises(place)
        }));
        let heard = dht(&pins).unwrap().ask().unwrap();
        assert_eq!(heard.edges, 85 - 3 - 29);
        assert_eq!(heard.missed, 29);
        assert_eq!(heard.air, Ok(air(23.4, 45.0)));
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

    fn garbled(why: Garbled) -> Result<Heard, ZonkError> {
        Ok(Heard {
            edges: 12,
            missed: 3,
            air: Err(why),
        })
    }

    #[test]
    fn a_sensor_that_stops_answering_is_noted_once_with_the_last_reason() {
        let mut misses = Misses::default();
        let ((), notes) = logged(|| {
            for _ in 1..MISSES_ALLOWED {
                assert_eq!(misses.after(garbled(Garbled::Checksum), "D24"), None);
            }
        });
        assert_eq!(notes, "");
        let (lost, notes) = logged(|| misses.after(garbled(Garbled::TooFewBits(30)), "D24"));
        let no_answer = |misses| {
            Some(Err(ZonkError::ClimateNoAnswer {
                socket: "D24".into(),
                misses,
            }))
        };
        assert_eq!(lost, no_answer(MISSES_ALLOWED));
        assert!(notes.contains("the sensor stopped answering"), "{notes}");
        for part in [
            "socket=\"D24\"",
            "garbled=TooFewBits(30)",
            "edges=12",
            "missed=3",
        ] {
            assert!(notes.contains(part), "{part} in {notes}");
        }
        let (still_lost, notes) = logged(|| misses.after(garbled(Garbled::OutOfRange), "D24"));
        assert_eq!(still_lost, no_answer(MISSES_ALLOWED + 1));
        assert_eq!(notes, "");
    }

    #[test]
    fn a_sensor_that_answers_again_is_noted_and_starts_counting_again() {
        let mut misses = Misses(MISSES_ALLOWED);
        let good = || {
            Ok(Heard {
                edges: 84,
                missed: 0,
                air: Ok(air(21.0, 40.0)),
            })
        };
        let (back, notes) = logged(|| misses.after(good(), "D24"));
        assert_eq!(back, Some(Ok(Some(air(21.0, 40.0)))));
        assert!(notes.contains("the sensor answers again"), "{notes}");
        assert_eq!(misses.0, 0);
        let (again, notes) = logged(|| misses.after(good(), "D24"));
        assert_eq!(again, Some(Ok(Some(air(21.0, 40.0)))));
        assert_eq!(notes, "");
    }

    #[test]
    fn a_pin_that_fails_is_passed_on_at_once_without_counting() {
        let mut misses = Misses::default();
        let failed = ZonkError::PinFailed {
            socket: "D24".into(),
            detail: "gone".into(),
        };
        assert_eq!(misses.after(Err(failed.clone()), "D24"), Some(Err(failed)));
        assert_eq!(misses.0, 0);
    }
}
