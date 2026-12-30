//! Text screens on the I2C bus: the Grove 16 x 2 LCD and the Grove LCD RGB Backlight. Both have
//! the same text chip. The RGB one adds a second chip for the light, which has one of two
//! addresses depending on its version.
//!
//! Writing a line takes a few milliseconds, and a block must never wait for that. So a thread
//! owns the screen: blocks only change what it should show, and the thread writes the lines that
//! changed.

use std::{
    mem,
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use zonk_board::HardwareError;
use zonk_board::{PartKind, Place, SCREEN_LINES, Screen, SocketId, screen_row};
use zonk_errors::ZonkError;
use zonk_util::sync::lock;

use crate::bus::{Answer, Bus, I2cAddress};

/// The text chip.
const TEXT: I2cAddress = I2cAddress::new(0x3E);
/// The light chip on version 5.0 of the RGB screen, and on version 4.0 and earlier.
const LIGHT_V5: I2cAddress = I2cAddress::new(0x30);
const LIGHT_V4: I2cAddress = I2cAddress::new(0x62);
/// The socket name that the bus has in every module file.
const SOCKET: SocketId = SocketId::I2C;
pub(crate) const WIDTH: usize = 16;
/// The text chip shows this for a degree sign.
const DEGREE: u8 = 0xDF;

/// The first byte of each write to the text chip: whether a command or letters follow.
const COMMAND_NEXT: u8 = 0x80;
const LETTERS_NEXT: u8 = 0x40;
/// The text chip's commands, from the HD44780's datasheet. Two lines of letters 5 dots wide and
/// 8 high.
const TWO_LINES: u8 = 0x28;
/// It is sent four times at power-up so the chip catches it, with these waits after.
const TWO_LINES_WAITS: [Duration; 4] = [
    Duration::from_micros(4_500),
    Duration::from_micros(150),
    Duration::ZERO,
    Duration::ZERO,
];
/// A text chip answers on the bus as soon as it has power, but ignores commands for this long.
/// Seeed's library waits this long before setting it up. It matters when a screen is plugged back
/// in: it is found at once, and set up then it would stay blank while Zonk thinks it shows text.
const POWER_UP: Duration = Duration::from_millis(50);
/// The display on, with no cursor and no blinking.
const DISPLAY_ON: u8 = 0x0C;
/// Clears the display, which takes the chip up to 2 ms.
const CLEAR: u8 = 0x01;
const AFTER_CLEAR: Duration = Duration::from_millis(2);
/// Letters go left to right, and the text doesn't slide along.
const LEFT_TO_RIGHT: u8 = 0x06;
/// Goes to the start of the first line, or the second.
const LINE_STARTS: [u8; SCREEN_LINES] = [0x80, 0xC0];

/// The light chip on version 5.0: a register and a value to reset it, the time that takes, the
/// setting that turns all three lights on, and the red, green and blue registers.
const V5_RESET: [u8; 2] = [0x00, 0x07];
const V5_AFTER_RESET: Duration = Duration::from_micros(200);
const V5_ALL_ON: [u8; 2] = [0x04, 0x15];
const V5_COLORS: [u8; 3] = [0x06, 0x07, 0x08];
/// The PCA9633 light chip on version 4.0 and earlier: wake it, let each light follow its own
/// brightness, set the group setting Seeed's library uses, and its red, green and blue registers.
const V4_WAKE: [u8; 2] = [0x00, 0x00];
const V4_EACH_OWN: [u8; 2] = [0x08, 0xFF];
const V4_GROUP: [u8; 2] = [0x01, 0x20];
const V4_COLORS: [u8; 3] = [0x04, 0x03, 0x02];
const WHITE: (u8, u8, u8) = (255, 255, 255);
const CLEAR_LIMIT: Duration = Duration::from_millis(500);
/// Changes are written at most 5 times a second.
const BETWEEN_WRITES: Duration = Duration::from_millis(200);
/// How often the screen is checked, so one that was unplugged and plugged back in is set up again.
const CHECK_EVERY: Duration = Duration::from_secs(1);

/// What the screen should show.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Wanted {
    lines: [[u8; WIDTH]; SCREEN_LINES],
    color: (u8, u8, u8),
    /// Whether a color light is on. Clearing turns it off, and showing text turns it on again.
    lit: bool,
    /// Whether a block chose the color, which needs a light chip.
    chosen: bool,
}

impl Wanted {
    const fn blank() -> Self {
        Self {
            lines: [[b' '; WIDTH]; SCREEN_LINES],
            color: WHITE,
            lit: false,
            chosen: false,
        }
    }

    const fn light(&self) -> (u8, u8, u8) {
        if self.lit { self.color } else { (0, 0, 0) }
    }
}

enum Command {
    /// Something changed.
    Look,
    /// Write it now, then say how it went.
    Settle(Sender<Result<(), HardwareError>>),
}

/// Hands out the screen. Both kinds use the text chip's address, so there is one at a time.
#[derive(Debug)]
pub(crate) struct Lcds {
    bus: Arc<Mutex<Bus>>,
    taken: Arc<Mutex<bool>>,
}

impl Lcds {
    pub(crate) fn new(bus: Arc<Mutex<Bus>>) -> Self {
        Self {
            bus,
            taken: Arc::default(),
        }
    }

    /// Starts using the screen. `backlight` is for the RGB one.
    pub(crate) fn add(&self, place: &Place, backlight: bool) -> Result<Lcd, HardwareError> {
        PartKind::Screen.check(place)?;
        let mut taken = lock(&self.taken);
        if *taken {
            let socket = place.socket.to_string();
            return Err(HardwareError::SocketBusy { socket });
        }
        let wanted = Arc::new(Mutex::new(Wanted::blank()));
        let problem = Arc::new(Mutex::new(None));
        let (commands, inbox) = channel();
        let mut writer = Writer {
            bus: Arc::clone(&self.bus),
            wanted: Arc::clone(&wanted),
            problem: Arc::clone(&problem),
            backlight,
            written: None,
        };
        let writer = thread::Builder::new()
            .name("screen".into())
            .spawn(move || writer.run(&inbox))
            .map_err(|error| HardwareError::BusUnavailable {
                detail: error.to_string(),
            })?;
        *taken = true;
        Ok(Lcd {
            wanted,
            problem,
            commands,
            backlight,
            taken: Arc::clone(&self.taken),
            writer: Some(writer),
        })
    }
}

/// The screen in use. It is free again once this is dropped.
#[derive(Debug)]
pub(crate) struct Lcd {
    wanted: Arc<Mutex<Wanted>>,
    problem: Arc<Mutex<Option<HardwareError>>>,
    commands: Sender<Command>,
    backlight: bool,
    taken: Arc<Mutex<bool>>,
    writer: Option<JoinHandle<()>>,
}

impl Lcd {
    /// Changes what it should show, after giving any problem the thread found.
    fn change(&self, how: impl FnOnce(&mut Wanted)) -> Result<(), HardwareError> {
        if let Some(problem) = lock(&self.problem).take() {
            return Err(problem);
        }
        how(&mut lock(&self.wanted));
        // A thread that is gone has left a problem, which the next change gives.
        self.commands.send(Command::Look).unwrap_or_default();
        Ok(())
    }
}

impl Screen for Lcd {
    fn show(&mut self, line: u8, text: &str) -> Result<(), ZonkError> {
        let place = screen_row(line)?;
        let shown = self.change(|wanted| {
            if let Some(row) = wanted.lines.get_mut(place) {
                *row = characters(text);
            }
            wanted.lit = true;
        });
        Ok(shown?)
    }

    fn color(&mut self, red: u8, green: u8, blue: u8) -> Result<(), HardwareError> {
        if !self.backlight {
            let socket = SOCKET.to_string();
            return Err(HardwareError::NoBacklight { socket });
        }
        self.change(|wanted| {
            wanted.color = (red, green, blue);
            wanted.lit = true;
            wanted.chosen = true;
        })
    }

    fn clear(&mut self) -> Result<(), HardwareError> {
        *lock(&self.wanted) = Wanted::blank();
        self.settle()
    }
}

impl Lcd {
    /// Waits until the screen shows what it should.
    fn settle(&self) -> Result<(), HardwareError> {
        let (confirm, confirmed) = channel();
        let missing = || HardwareError::ScreenMissing {
            socket: SOCKET.to_string(),
        };
        self.commands
            .send(Command::Settle(confirm))
            .map_err(|_gone| missing())?;
        confirmed
            .recv_timeout(CLEAR_LIMIT)
            .map_err(|_late| missing())?
    }
}

impl Drop for Lcd {
    fn drop(&mut self) {
        // Swapping in a sender nobody listens to closes the writer's inbox. It writes what is
        // already there, then stops. Only then is the screen free, so a new one can't clear it
        // while the old writer is still drawing.
        let (closed, _) = channel();
        drop(mem::replace(&mut self.commands, closed));
        if let Some(writer) = self.writer.take() {
            // A panic in it was already reported by the panic hook.
            writer.join().unwrap_or_default();
        }
        *lock(&self.taken) = false;
    }
}

/// The text as the chip's letters: cut or filled with spaces to the width of the screen.
pub(crate) fn characters(text: &str) -> [u8; WIDTH] {
    let mut row = [b' '; WIDTH];
    let letters = text.chars().map(|letter| match letter {
        ' '..='~' => u8::try_from(letter).unwrap_or(b'?'),
        '°' => DEGREE,
        _ => b'?',
    });
    for (place, letter) in row.iter_mut().zip(letters) {
        *place = letter;
    }
    row
}

/// The light chip that answered, if any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Light {
    V5,
    V4,
    Missing,
}

/// What was last written, so only changes are written again.
#[derive(Debug)]
struct Written {
    lines: [[u8; WIDTH]; SCREEN_LINES],
    light: Option<(u8, u8, u8)>,
    chip: Light,
}

/// The thread's side.
struct Writer {
    bus: Arc<Mutex<Bus>>,
    wanted: Arc<Mutex<Wanted>>,
    problem: Arc<Mutex<Option<HardwareError>>>,
    backlight: bool,
    /// `None` until the screen has been set up.
    written: Option<Written>,
}

impl Writer {
    /// Writes changes at most every `BETWEEN_WRITES`, so a tight loop can't flood the bus. Looks
    /// again every second anyway, which sets up a screen that was plugged in late, and checks
    /// that the screen is still there.
    fn run(&mut self, inbox: &Receiver<Command>) {
        let mut next_write = Instant::now();
        let mut next_check = Instant::now() + CHECK_EVERY;
        let mut held = false;
        loop {
            let until = if held { next_write } else { next_check };
            match inbox.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(Command::Look) if Instant::now() < next_write => held = true,
                Ok(Command::Look) | Err(RecvTimeoutError::Timeout) => {
                    // Timed by the clock, not by a quiet second, so a loop showing the same
                    // text over and over still has its screen checked.
                    if Instant::now() >= next_check {
                        self.check();
                        next_check = Instant::now() + CHECK_EVERY;
                    }
                    if let Err(problem) = self.catch_up() {
                        *lock(&self.problem) = Some(problem);
                    }
                    next_write = Instant::now() + BETWEEN_WRITES;
                    held = false;
                }
                Ok(Command::Settle(confirm)) => {
                    // Nobody listening means it stopped waiting, and the problem is kept.
                    let done = self.catch_up();
                    if let Err(problem) = &done {
                        *lock(&self.problem) = Some(problem.clone());
                    }
                    confirm.send(done).unwrap_or_default();
                    next_write = Instant::now() + BETWEEN_WRITES;
                    held = false;
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    /// Sends a set-up screen a command that changes nothing. If it isn't taken, the screen was
    /// unplugged, so its setup is forgotten and done again once it answers.
    fn check(&mut self) {
        if self.written.is_some() && Talk(&self.bus).command(DISPLAY_ON).is_err() {
            self.written = None;
        }
    }

    /// Writes whatever differs from what it should show. A write that isn't taken may mean the
    /// screen was unplugged, which loses its settings and text, so it is set up and written in
    /// full again once it answers.
    fn catch_up(&mut self) -> Result<(), HardwareError> {
        let done = self.write_changes();
        if let Err(problem) = &done
            && !matches!(problem, HardwareError::NoBacklight { .. })
        {
            self.written = None;
        }
        done
    }

    /// Sets up the screen if it isn't yet, then writes the lines and light that changed.
    fn write_changes(&mut self) -> Result<(), HardwareError> {
        let wanted = lock(&self.wanted).clone();
        let mut talk = Talk(&self.bus);
        let written = match self.written.as_mut() {
            Some(written) => written,
            None => self.written.insert(set_up(&mut talk, self.backlight)?),
        };
        let lines = wanted.lines.iter().zip(&mut written.lines).zip(LINE_STARTS);
        for ((line, before), start) in lines {
            if line != before {
                talk.command(start)?;
                // One control byte, then every letter: the chip takes letters until the write ends.
                let mut letters = [LETTERS_NEXT; WIDTH + 1];
                letters[1..].copy_from_slice(line);
                talk.send(TEXT, &letters)?;
                *before = *line;
            }
        }
        let light = wanted.light();
        if self.backlight && written.chip == Light::Missing {
            // A screen without the light chip still shows text, until a block wants a color.
            if wanted.chosen {
                let socket = SOCKET.to_string();
                return Err(HardwareError::NoBacklight { socket });
            }
        } else if self.backlight && written.light != Some(light) {
            let (red, green, blue) = light;
            let registers = if written.chip == Light::V5 {
                V5_COLORS
            } else {
                V4_COLORS
            };
            let registers = registers.into_iter().zip([red, green, blue]);
            let address = if written.chip == Light::V5 {
                LIGHT_V5
            } else {
                LIGHT_V4
            };
            for (register, value) in registers {
                talk.send(address, &[register, value])?;
            }
            written.light = Some(light);
        }
        Ok(())
    }
}

/// Talks to the screen's chips. A chip that doesn't take what it is sent is missing. The bus is
/// held for one write at a time, so other sensors are read during the screen's waits.
struct Talk<'a>(&'a Mutex<Bus>);

impl Talk<'_> {
    fn send(&mut self, address: I2cAddress, bytes: &[u8]) -> Result<(), HardwareError> {
        let answer = lock(self.0).write(address, bytes)?;
        match answer {
            Answer::Value(_) => Ok(()),
            Answer::Nobody | Answer::TimedOut | Answer::Fault(_) => {
                Err(HardwareError::ScreenMissing {
                    socket: SOCKET.to_string(),
                })
            }
        }
    }

    fn command(&mut self, command: u8) -> Result<(), HardwareError> {
        self.send(TEXT, &[COMMAND_NEXT, command])
    }

    /// Whether a chip is at this address, by giving it its first setting.
    fn answers(&mut self, address: I2cAddress, bytes: &[u8]) -> Result<bool, HardwareError> {
        let answer = lock(self.0).write(address, bytes)?;
        Ok(matches!(answer, Answer::Value(_)))
    }
}

/// Sets up the text chip, and finds the light chip if there should be one. The steps and waits
/// are the ones in Seeed's own library, the wait for the chip to power up included.
fn set_up(talk: &mut Talk<'_>, backlight: bool) -> Result<Written, HardwareError> {
    // Asked first, so a screen that isn't there costs no wait.
    talk.command(TWO_LINES)?;
    thread::sleep(POWER_UP);
    for wait in TWO_LINES_WAITS {
        talk.command(TWO_LINES)?;
        thread::sleep(wait);
    }
    talk.command(DISPLAY_ON)?;
    talk.command(CLEAR)?;
    thread::sleep(AFTER_CLEAR);
    talk.command(LEFT_TO_RIGHT)?;
    let mut chip = Light::Missing;
    if backlight {
        if talk.answers(LIGHT_V5, &V5_RESET)? {
            thread::sleep(V5_AFTER_RESET);
            talk.send(LIGHT_V5, &V5_ALL_ON)?;
            chip = Light::V5;
        } else if talk.answers(LIGHT_V4, &V4_WAKE)? {
            talk.send(LIGHT_V4, &V4_EACH_OWN)?;
            talk.send(LIGHT_V4, &V4_GROUP)?;
            chip = Light::V4;
        }
    }
    Ok(Written {
        lines: [[b' '; WIDTH]; SCREEN_LINES],
        light: None,
        chip,
    })
}

#[cfg(test)]
mod tests {
    use zonk_board::Wire;
    use zonk_errors::Internal;

    use super::*;
    use crate::bus::testing::FakeBus;

    fn screens(fake: &FakeBus) -> Lcds {
        Lcds::new(Arc::new(Mutex::new(fake.bus())))
    }

    /// The text written to the text chip since the last look, as words.
    fn letters(written: &[(I2cAddress, Vec<u8>)]) -> String {
        written
            .iter()
            .filter(|(address, bytes)| *address == TEXT && bytes.first() == Some(&0x40))
            .flat_map(|(_, bytes)| bytes.iter().skip(1))
            .map(|letter| char::from(*letter))
            .collect()
    }

    fn sent_to(written: &[(I2cAddress, Vec<u8>)], address: I2cAddress) -> Vec<Vec<u8>> {
        written
            .iter()
            .filter(|(to, _)| *to == address)
            .map(|(_, bytes)| bytes.clone())
            .collect()
    }

    #[test]
    fn text_is_cut_or_filled_to_the_width_and_odd_letters_become_question_marks() {
        assert_eq!(&characters("Hi"), b"Hi              ");
        assert_eq!(&characters("Distance: 123.4 cm"), b"Distance: 123.4 ");
        let warm = characters("21°C é");
        assert_eq!(warm[2], DEGREE);
        assert_eq!(&warm[3..6], b"C ?");
    }

    #[test]
    fn a_line_the_screen_doesnt_have_is_refused_not_moved() {
        let fake = FakeBus::default();
        fake.listen(TEXT);
        let mut screen = screens(&fake)
            .add(&Place::new(SocketId::I2C, Wire::First), false)
            .unwrap();
        screen.show(2, "Kept").unwrap();
        for line in [0, 3] {
            assert!(
                matches!(
                    screen
                        .show(line, "Lost")
                        .as_ref()
                        .map_err(ZonkError::downcast_ref::<Internal>),
                    Err(Some(Internal { .. }))
                ),
                "line {line}"
            );
        }
        assert_eq!(lock(&screen.wanted).lines.get(1), Some(&characters("Kept")));
    }

    #[test]
    fn it_sets_up_the_screen_then_writes_only_the_lines_that_change() {
        let fake = FakeBus::default();
        fake.listen(TEXT);
        let mut screen = screens(&fake)
            .add(&Place::new(SocketId::I2C, Wire::First), false)
            .unwrap();
        screen.show(1, "Hello").unwrap();
        screen.settle().unwrap();
        screen.clear().unwrap();
        let written = fake.take_written();
        let commands: Vec<u8> = sent_to(&written, TEXT)
            .iter()
            .filter(|bytes| bytes.first() == Some(&0x80))
            .filter_map(|bytes| bytes.get(1).copied())
            .collect();
        // The first is the question whether it is there, before it is given time to power up.
        assert_eq!(
            &commands[..8],
            [0x28, 0x28, 0x28, 0x28, 0x28, 0x0C, 0x01, 0x06]
        );
        let shown = letters(&written);
        assert!(shown.starts_with("Hello"), "{shown:?}");
        assert!(shown.ends_with(&" ".repeat(WIDTH)), "cleared at the end");
        screen.show(2, "Bye").unwrap();
        screen.settle().unwrap();
        screen.show(2, "Bye").unwrap();
        screen.settle().unwrap();
        screen.clear().unwrap();
        let written = fake.take_written();
        assert!(
            sent_to(&written, TEXT).contains(&vec![0x80, 0xC0]),
            "line 2"
        );
        assert!(
            !written.iter().any(|(_, bytes)| bytes == &vec![0x80, 0x28]),
            "it is set up once"
        );
        assert!(
            letters(&written).len() <= WIDTH * 2,
            "only line 2, twice at most"
        );
    }

    #[test]
    fn a_line_is_sent_in_one_write() {
        let fake = FakeBus::default();
        fake.listen(TEXT);
        let mut screen = screens(&fake)
            .add(&Place::new(SocketId::I2C, Wire::First), false)
            .unwrap();
        screen.settle().unwrap();
        fake.take_written();
        screen.show(1, "Hello").unwrap();
        screen.show(2, "21°C").unwrap();
        screen.settle().unwrap();
        let written = sent_to(&fake.take_written(), TEXT);
        let mut first = vec![0x40];
        first.extend_from_slice(&characters("Hello"));
        let mut second = vec![0x40];
        second.extend_from_slice(&characters("21°C"));
        assert_eq!(
            written,
            [vec![0x80, 0x80], first, vec![0x80, 0xC0], second],
            "a place, then the line"
        );
    }

    #[test]
    fn many_quick_changes_are_written_a_few_times_ending_with_the_newest() {
        let fake = FakeBus::default();
        fake.listen(TEXT);
        let mut screen = screens(&fake)
            .add(&Place::new(SocketId::I2C, Wire::First), false)
            .unwrap();
        screen.settle().unwrap();
        fake.take_written();
        for count in 0..50 {
            screen.show(1, &count.to_string()).unwrap();
        }
        thread::sleep(BETWEEN_WRITES * 2);
        let shown = letters(&fake.take_written());
        assert!(shown.len() <= WIDTH * 2, "written at most twice: {shown:?}");
        assert!(shown.trim_end().ends_with("49"), "{shown:?}");
    }

    #[test]
    fn a_plain_screen_has_no_color_and_one_screen_is_used_at_a_time() {
        let fake = FakeBus::default();
        fake.listen(TEXT);
        let lcds = screens(&fake);
        let mut screen = lcds
            .add(&Place::new(SocketId::I2C, Wire::First), false)
            .unwrap();
        assert_eq!(
            screen.color(1, 2, 3),
            Err(HardwareError::NoBacklight {
                socket: "I2C".into()
            })
        );
        assert!(matches!(
            lcds.add(&Place::new(SocketId::I2C, Wire::First), true),
            Err(HardwareError::SocketBusy { .. })
        ));
        assert!(matches!(
            lcds.add(&Place::new(SocketId::D5, Wire::First), false),
            Err(HardwareError::UnknownSocket { .. })
        ));
        drop(screen);
        assert!(
            lcds.add(&Place::new(SocketId::I2C, Wire::First), true)
                .is_ok()
        );
    }

    #[test]
    fn the_screen_is_free_again_only_once_its_writer_has_stopped() {
        let fake = FakeBus::default();
        fake.listen(TEXT);
        let bus = Arc::new(Mutex::new(fake.bus()));
        let lcds = Lcds::new(Arc::clone(&bus));
        let mut screen = lcds
            .add(&Place::new(SocketId::I2C, Wire::First), false)
            .unwrap();
        // While the bus is busy, the writer waits for it with a change still to write.
        let busy = lock(&bus);
        screen.show(1, "Bye").unwrap();
        let dropping = thread::spawn(move || drop(screen));
        thread::sleep(Duration::from_millis(50));
        assert!(matches!(
            lcds.add(&Place::new(SocketId::I2C, Wire::First), false),
            Err(HardwareError::SocketBusy { .. })
        ));
        drop(busy);
        dropping.join().unwrap();
        // The old writer finished its last change before the screen was free.
        assert_eq!(letters(&fake.take_written()).trim_end(), "Bye");
        drop(
            lcds.add(&Place::new(SocketId::I2C, Wire::First), false)
                .unwrap(),
        );
        assert_eq!(fake.take_written(), []);
    }

    #[test]
    fn other_sensors_can_use_the_bus_while_the_screen_is_set_up() {
        let fake = FakeBus::default();
        fake.listen(TEXT);
        let bus = Arc::new(Mutex::new(fake.bus()));
        let screen = Lcds::new(Arc::clone(&bus))
            .add(&Place::new(SocketId::I2C, Wire::First), false)
            .unwrap();
        // The writer has sent its first step, and waits more than 4 ms before the next.
        while fake.take_written().is_empty() {
            thread::yield_now();
        }
        let asked = Instant::now();
        drop(lock(&bus));
        let waited = asked.elapsed();
        drop(screen);
        assert!(
            waited < Duration::from_millis(3),
            "waited {waited:?} for the bus"
        );
    }

    #[test]
    fn the_light_chip_is_found_at_either_address_and_set_in_its_own_way() {
        for (address, red_register) in [(LIGHT_V5, 0x06), (LIGHT_V4, 0x04)] {
            let fake = FakeBus::default();
            fake.listen(TEXT);
            fake.listen(address);
            let mut screen = screens(&fake)
                .add(&Place::new(SocketId::I2C, Wire::First), true)
                .unwrap();
            screen.color(10, 20, 30).unwrap();
            screen.show(1, "lit").unwrap();
            screen.settle().unwrap();
            screen.clear().unwrap();
            let light = sent_to(&fake.take_written(), address);
            assert!(
                light.contains(&vec![red_register, 10]),
                "{address}: {light:?}"
            );
            assert!(light.contains(&vec![red_register, 0]), "off when cleared");
        }
    }

    #[test]
    fn showing_text_after_a_clear_turns_the_light_back_on() {
        let fake = FakeBus::default();
        fake.listen(TEXT);
        fake.listen(LIGHT_V5);
        let mut screen = screens(&fake)
            .add(&Place::new(SocketId::I2C, Wire::First), true)
            .unwrap();
        screen.clear().unwrap();
        fake.take_written();
        screen.show(1, "again").unwrap();
        screen.settle().unwrap();
        screen.clear().unwrap();
        let light = sent_to(&fake.take_written(), LIGHT_V5);
        assert!(light.contains(&vec![0x06, 255]), "white: {light:?}");
    }

    #[test]
    fn a_screen_that_answers_is_given_time_to_power_up_before_it_is_set_up() {
        let fake = FakeBus::default();
        fake.listen(TEXT);
        let bus = Mutex::new(fake.bus());
        let started = Instant::now();
        set_up(&mut Talk(&bus), false).unwrap();
        // A screen plugged back in answers on the bus before it takes commands, and would stay
        // blank if it were set up at once.
        assert!(started.elapsed() >= POWER_UP, "{:?}", started.elapsed());
        let sent = commands(&fake.take_written());
        assert_eq!(sent.get(..5), Some(&[TWO_LINES; 5][..]), "{sent:?}");
    }

    #[test]
    fn a_missing_screen_is_said_by_the_first_command_of_the_set_up() {
        let fake = FakeBus::default();
        let bus = Mutex::new(fake.bus());
        assert_eq!(
            set_up(&mut Talk(&bus), false).unwrap_err(),
            HardwareError::ScreenMissing {
                socket: "I2C".into()
            }
        );
    }

    /// The commands sent to the text chip, without the byte that says a command follows.
    fn commands(written: &[(I2cAddress, Vec<u8>)]) -> Vec<u8> {
        sent_to(written, TEXT)
            .iter()
            .filter(|bytes| bytes.first() == Some(&COMMAND_NEXT))
            .filter_map(|bytes| bytes.get(1).copied())
            .collect()
    }

    /// Waits up to 3 seconds for the screen to be set up and shown again, and gives everything
    /// that was written meanwhile.
    fn set_up_again(fake: &FakeBus, keep_showing: Option<&mut Lcd>) -> Vec<(I2cAddress, Vec<u8>)> {
        let mut written = Vec::new();
        let mut screen = keep_showing;
        let until = Instant::now() + Duration::from_secs(3);
        loop {
            written.extend(fake.take_written());
            if commands(&written).contains(&TWO_LINES) && letters(&written).contains("Hello") {
                return written;
            }
            assert!(Instant::now() < until, "not set up again: {written:?}");
            if let Some(screen) = screen.as_deref_mut() {
                // A project that keeps showing the same text. A problem the thread found is
                // given once, which is fine here.
                screen.show(1, "Hello").unwrap_or_default();
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn a_screen_plugged_back_in_after_a_failed_write_is_set_up_and_shown_again() {
        let fake = FakeBus::default();
        fake.listen(TEXT);
        let mut screen = screens(&fake)
            .add(&Place::new(SocketId::I2C, Wire::First), false)
            .unwrap();
        screen.show(1, "Hello").unwrap();
        screen.settle().unwrap();
        fake.silence(true);
        screen.show(2, "Bye").unwrap();
        assert_eq!(
            screen.settle(),
            Err(HardwareError::ScreenMissing {
                socket: "I2C".into()
            })
        );
        fake.silence(false);
        fake.take_written();
        screen.settle().unwrap();
        let written = set_up_again(&fake, None);
        assert_eq!(
            &commands(&written)[..8],
            [0x28, 0x28, 0x28, 0x28, 0x28, 0x0C, 0x01, 0x06]
        );
        let shown = letters(&written);
        assert!(
            shown.contains("Hello") && shown.contains("Bye"),
            "{shown:?}"
        );
    }

    #[test]
    fn a_screen_unplugged_and_plugged_back_in_with_the_same_text_is_shown_again() {
        let fake = FakeBus::default();
        fake.listen(TEXT);
        let mut screen = screens(&fake)
            .add(&Place::new(SocketId::I2C, Wire::First), false)
            .unwrap();
        screen.show(1, "Hello").unwrap();
        screen.settle().unwrap();
        fake.silence(true);
        // Nothing changes, and within a second the thread finds the screen gone.
        let until = Instant::now() + Duration::from_secs(3);
        while lock(&screen.problem).is_none() {
            assert!(Instant::now() < until, "the missing screen wasn't noticed");
            thread::sleep(Duration::from_millis(20));
        }
        fake.silence(false);
        fake.take_written();
        set_up_again(&fake, None);
        assert_eq!(
            screen.show(1, "Hello"),
            Err(HardwareError::ScreenMissing {
                socket: "I2C".into()
            }
            .into()),
            "the next block still hears it went missing"
        );
    }

    #[test]
    fn a_screen_replugged_while_a_loop_shows_the_same_text_is_shown_again() {
        let fake = FakeBus::default();
        fake.listen(TEXT);
        let mut screen = screens(&fake)
            .add(&Place::new(SocketId::I2C, Wire::First), false)
            .unwrap();
        screen.show(1, "Hello").unwrap();
        screen.settle().unwrap();
        fake.silence(true);
        // Each show asks the thread to look, so it never waits a whole second for nothing.
        let until = Instant::now() + Duration::from_secs(3);
        while screen.show(1, "Hello").is_ok() {
            assert!(Instant::now() < until, "the missing screen wasn't noticed");
            thread::sleep(Duration::from_millis(20));
        }
        fake.silence(false);
        fake.take_written();
        set_up_again(&fake, Some(&mut screen));
    }

    #[test]
    fn the_color_light_is_set_again_after_the_screen_comes_back() {
        for (address, red_register) in [(LIGHT_V5, 0x06), (LIGHT_V4, 0x04)] {
            let fake = FakeBus::default();
            fake.listen(TEXT);
            fake.listen(address);
            let mut screen = screens(&fake)
                .add(&Place::new(SocketId::I2C, Wire::First), true)
                .unwrap();
            screen.color(10, 20, 30).unwrap();
            screen.show(1, "Hello").unwrap();
            screen.settle().unwrap();
            fake.silence(true);
            screen.show(2, "Bye").unwrap();
            assert!(screen.settle().is_err(), "{address}");
            fake.silence(false);
            fake.take_written();
            screen.settle().unwrap();
            let written = set_up_again(&fake, None);
            let light = sent_to(&written, address);
            assert!(
                light.contains(&vec![red_register, 10]),
                "{address}: {light:?}"
            );
        }
    }

    #[test]
    fn a_screen_that_keeps_answering_is_set_up_once_with_no_extra_text() {
        let fake = FakeBus::default();
        fake.listen(TEXT);
        fake.listen(LIGHT_V5);
        let mut screen = screens(&fake)
            .add(&Place::new(SocketId::I2C, Wire::First), true)
            .unwrap();
        screen.show(1, "Hello").unwrap();
        screen.settle().unwrap();
        fake.take_written();
        thread::sleep(Duration::from_millis(2_300));
        screen.show(1, "Hello").unwrap();
        screen.settle().unwrap();
        let written = fake.take_written();
        let commands = commands(&written);
        assert!(!commands.is_empty(), "the screen is checked");
        assert!(
            commands.iter().all(|command| *command == DISPLAY_ON),
            "only checked: {written:?}"
        );
        assert_eq!(letters(&written), "", "no text written again");
        assert_eq!(sent_to(&written, LIGHT_V5), Vec::<Vec<u8>>::new());
    }

    #[test]
    fn a_missing_screen_or_light_is_said_when_it_is_next_used() {
        let fake = FakeBus::default();
        let mut screen = screens(&fake)
            .add(&Place::new(SocketId::I2C, Wire::First), true)
            .unwrap();
        let missing = HardwareError::ScreenMissing {
            socket: "I2C".into(),
        };
        assert_eq!(screen.clear(), Err(missing.clone()));
        let until = Instant::now() + Duration::from_secs(2);
        // The thread keeps the problem for the next block.
        while screen.show(1, "x") != Err(missing.clone().into()) {
            assert!(Instant::now() < until);
            thread::sleep(Duration::from_millis(5));
        }
        fake.listen(TEXT);
        screen.clear().unwrap();
        screen.show(1, "here").unwrap();
        screen.settle().unwrap();
        screen.clear().unwrap();
        assert!(
            letters(&fake.take_written()).contains("here"),
            "text works without the light"
        );
        screen.color(1, 2, 3).unwrap();
        let no_light = HardwareError::NoBacklight {
            socket: "I2C".into(),
        };
        let until = Instant::now() + Duration::from_secs(2);
        while screen.show(1, "x") != Err(no_light.clone().into()) {
            assert!(Instant::now() < until, "a color needs the light chip");
            thread::sleep(Duration::from_millis(5));
        }
    }
}
