//! Lights a strip with the Pi's PWM, fed by DMA so the colors go out without a gap.
//!
//! This is what the `rpi_ws281x` library does. The PWM sends 32 bits at a time from a small queue;
//! a DMA channel keeps the queue topped up from memory while the colors go out, so nothing the
//! processor does can break them. The PWM's own clock is set to send three bits for each of the
//! LEDs' bits. Linux's PWM driver can't do any of this, so the registers are written directly,
//! through [`Hardware`]; only `pi.rs` reaches the real ones.
//!
//! Before taking the PWM, it saves what Linux had set, and puts it back when the strip is let go,
//! so a servo on the same socket works again afterwards. What it saved is also kept in a file
//! while the strip has the hardware, so if the helper ends badly, the next one puts it back.

use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use zonk_board::Rgb;
use zonk_util::files::{Readers, write_whole};

use super::{
    helper::Lights,
    saved::Saved,
    signal::{self, Chip},
};

/// The DMA channel. Linux can give it to one of its own drivers too: on a Pi 4 with Raspberry Pi
/// OS, the device tree's `brcm,dma-channel-mask` is `0x7f5`, which gives Linux channels 0, 2 and 4
/// to 10. The two outside that, 1 and 3, belong to the GPU's firmware, so they are worse. Linux
/// gives out its channels lowest first, and only one of them was in use, so 10 is the last a driver
/// would get. It is the channel `rpi_ws281x` uses for the same reason. Taking the hardware refuses
/// it while something else is using it, but can't keep Linux from giving it out afterwards.
pub(crate) const DMA_CHANNEL: usize = 10;
/// The bytes of memory the DMA reads: its orders, then the colors.
pub(crate) const MEMORY_BYTES: usize = 4096;
/// The bytes in a page of the Pi's memory, the smallest piece that can be mapped.
pub(crate) const PAGE: usize = 4096;
/// The top two bits of a bus address say how the processor's caches see it.
const BUS_TO_PHYSICAL: u32 = !0xC000_0000;
/// The words of the DMA's orders, at the start of its memory.
const ORDERS: usize = 8;
/// Where the PWM's queue is, as the DMA sees it.
const PWM_QUEUE: u32 = 0x7E20_C018;
/// How many times to look before a register is taken to be stuck, a short pause apart.
const LOOKS: u32 = 10_000;
const SHORT: Duration = Duration::from_micros(10);
/// How long the colors still take to leave the queue once the DMA has filled it, with the low
/// time after them.
const DRAIN: Duration = Duration::from_micros(600);

/// The Pi's pin 12, the PWM socket's first wire, in the register that picks what pins 10 to 19
/// do. Its function 0 is the PWM.
const PIN_12_FUNCTION: u32 = 0b111 << 6;
const PIN_12_PWM: u32 = 0b100 << 6;

/// The clock manager wants this in the top byte of every write.
const PASSWORD: u32 = 0x5A << 24;
const CLOCK_FROM_OSCILLATOR: u32 = 1;
const CLOCK_ON: u32 = 1 << 4;
const CLOCK_KILL: u32 = 1 << 5;
const CLOCK_BUSY: u32 = 1 << 7;
/// The clock's settings, without the password byte.
const CLOCK_SETTINGS: u32 = 0x00FF_FFFF;

const PWM_ON: u32 = 1;
/// Sends the queued words bit by bit, not as pulse widths.
const PWM_SERIAL: u32 = 1 << 1;
const PWM_USE_QUEUE: u32 = 1 << 5;
const PWM_CLEAR_QUEUE: u32 = 1 << 6;
/// Asks the DMA for more once the queue is down to 7 words, and urgently at 3.
const PWM_DMA: u32 = 1 << 31 | 7 << 8 | 3;

const DMA_ACTIVE: u32 = 1;
const DMA_END: u32 = 1 << 1;
const DMA_INTERRUPT: u32 = 1 << 2;
const DMA_ERROR: u32 = 1 << 8;
const DMA_RESET: u32 = 1 << 31;
const DMA_GO: u32 = 1 << 28 | 15 << 20 | 15 << 16 | DMA_ACTIVE;
const DMA_CLEAR_ERRORS: u32 = 7;
/// Each order: read memory word by word, write to the PWM's queue when it asks, and wait to hear
/// each write was done.
const DMA_TO_PWM: u32 = 1 << 26 | 5 << 16 | 1 << 8 | 1 << 6 | 1 << 3;

/// Where the DMA's memory starts in the Pi's memory, from the bus address the firmware locked it
/// at. The helper maps that place and writes to it as root, so an address of nothing, or one that
/// isn't the start of a page, is refused with what the firmware answered.
pub(crate) fn dma_memory_start(bus: u32) -> Result<u64, String> {
    let start = bus & BUS_TO_PHYSICAL;
    if start == 0 {
        return Err(format!(
            "the firmware locked it at {bus:#x}, which is no address"
        ));
    }
    if !usize::try_from(start).is_ok_and(|start| start.is_multiple_of(PAGE)) {
        return Err(format!(
            "the firmware locked it at {bus:#x}, which isn't the start of a page"
        ));
    }
    Ok(u64::from(start))
}

/// The blocks of registers that are mapped, each a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Block {
    Gpio,
    Pwm,
    Clock,
    Dma,
}

impl Block {
    /// Every block.
    #[cfg(test)]
    pub(crate) const ALL: [Self; 4] = [Self::Gpio, Self::Pwm, Self::Clock, Self::Dma];

    /// How far its page is from the start of the peripherals.
    pub(crate) const fn offset(self) -> u64 {
        match self {
            Self::Gpio => 0x20_0000,
            Self::Pwm => 0x20_C000,
            Self::Clock => 0x10_1000,
            Self::Dma => 0x7000,
        }
    }
}

/// The registers the driver uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Register {
    /// What pins 10 to 19 do.
    PinFunctions,
    PwmControl,
    PwmDma,
    PwmRange,
    PwmData,
    ClockControl,
    ClockDivisor,
    DmaStatus,
    DmaOrders,
    DmaDebug,
}

impl Register {
    /// Its block, and how far into it it is in bytes.
    pub(crate) const fn place(self) -> (Block, usize) {
        let channel = 0x100 * DMA_CHANNEL;
        match self {
            Self::PinFunctions => (Block::Gpio, 0x04),
            Self::PwmControl => (Block::Pwm, 0x00),
            Self::PwmDma => (Block::Pwm, 0x08),
            Self::PwmRange => (Block::Pwm, 0x10),
            Self::PwmData => (Block::Pwm, 0x14),
            Self::ClockControl => (Block::Clock, 0xA0),
            Self::ClockDivisor => (Block::Clock, 0xA4),
            Self::DmaStatus => (Block::Dma, channel),
            Self::DmaOrders => (Block::Dma, channel + 0x04),
            Self::DmaDebug => (Block::Dma, channel + 0x20),
        }
    }
}

/// The registers, mapped for as long as this is kept.
pub(crate) trait Registers: Send {
    fn read(&self, register: Register) -> u32;
    fn write(&mut self, register: Register, value: u32);
    /// Waits about this long.
    fn pause(&self, time: Duration) {
        thread::sleep(time);
    }
}

/// The registers and the DMA's memory, taken for as long as this is kept.
pub(crate) trait Hardware: Registers {
    /// Copies these words to the start of the memory the DMA reads, so it sees them.
    fn fill(&mut self, words: &[u32]) -> Result<(), String>;
    /// Where that memory starts, as the DMA sees it.
    fn bus_address(&self) -> u32;
    /// The firmware's handle for that memory, kept so it can be given back if the helper ends
    /// badly.
    fn memory_handle(&self) -> u32;
}

/// Finds the chip and takes the hardware.
pub(crate) trait Opener: Send {
    fn open(&self) -> Result<(Box<dyn Hardware>, Chip), String>;
    /// Only the registers, to put back what a helper that ended badly had changed.
    fn registers(&self) -> Result<Box<dyn Registers>, String>;
    /// Gives the firmware back the memory with this handle, which a helper that ended badly was
    /// given.
    fn release(&self, handle: u32) -> Result<(), String>;
}

/// Lights a strip on the PWM socket. Takes the hardware with the first colors.
pub struct PwmDma {
    opener: Box<dyn Opener>,
    /// The file that keeps what Linux had set while a strip has the hardware.
    kept: PathBuf,
    taken: Option<Taken>,
}

impl std::fmt::Debug for PwmDma {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PwmDma")
            .field("taken", &self.taken.is_some())
            .finish_non_exhaustive()
    }
}

impl PwmDma {
    /// A strip that keeps what Linux had set in this file while it has the hardware.
    pub(crate) fn new(opener: impl Opener + 'static, kept: impl Into<PathBuf>) -> Self {
        Self {
            opener: Box::new(opener),
            kept: kept.into(),
            taken: None,
        }
    }

    /// Puts back what Linux had set, if a helper before this one ended while a strip had the
    /// hardware: it stops the DMA, writes back the PWM, its clock and pin 12, and gives the
    /// firmware back its memory. A kept file that can't be trusted is removed, and nothing is
    /// written from it. Does nothing if there is no file. What happened goes in the log.
    pub fn recover(&self) {
        if let Err(detail) = self.put_back_kept() {
            tracing::warn!(detail, "the PWM couldn't be put back as Linux had it");
        }
    }

    /// Puts back what the kept file says, if there is one, and removes it. Fails, and leaves
    /// the file for another try, only if the registers can't be reached.
    fn put_back_kept(&self) -> Result<(), String> {
        let saved = match fs::read(&self.kept) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
            Err(error) => Err(error.to_string()),
            Ok(bytes) => String::from_utf8(bytes)
                .map_err(|error| error.to_string())
                .and_then(|text| Saved::from_text(&text)),
        };
        let saved = match saved {
            Ok(saved) => saved,
            Err(detail) => {
                tracing::warn!(
                    detail,
                    path = %self.kept.display(),
                    "a file left by the strip helper can't be trusted, so nothing is put back from it"
                );
                forget(&self.kept);
                return Ok(());
            }
        };
        let mut registers = self.opener.registers()?;
        put_back(registers.as_mut(), &saved);
        if let Err(detail) = self.opener.release(saved.memory()) {
            tracing::warn!(
                detail,
                "the firmware's memory for the DMA wasn't given back"
            );
        }
        forget(&self.kept);
        tracing::info!("the PWM was put back as Linux had it, after the strip helper ended badly");
        Ok(())
    }

    fn take(&self) -> Result<Taken, String> {
        // A file still here means what Linux had set was never put back. Taking the hardware
        // over it would save the strip's settings as Linux's.
        self.put_back_kept()?;
        let (hardware, chip) = self.opener.open()?;
        if hardware.read(Register::DmaStatus) & DMA_ACTIVE != 0 {
            return Err(format!(
                "DMA channel {DMA_CHANNEL} is in use by something else"
            ));
        }
        let saved = Saved::read(hardware.as_ref(), hardware.memory_handle());
        // Kept before any register is changed, so it is always Linux's settings.
        write_whole(&self.kept, saved.to_text().as_bytes(), Readers::Owner)
            .map_err(|error| format!("{}: {error}", self.kept.display()))?;
        let mut taken = Taken {
            hardware,
            chip,
            saved,
            leds: 0,
        };
        if let Err(detail) = taken.start() {
            taken.give_back();
            drop(taken);
            forget(&self.kept);
            return Err(detail);
        }
        Ok(taken)
    }
}

/// Removes the kept file, once what it says is put back. One that is already gone is fine.
fn forget(kept: &Path) {
    match fs::remove_file(kept) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            tracing::warn!(%error, path = %kept.display(), "the strip helper's file wasn't removed");
        }
        _ => {}
    }
}

impl Lights for PwmDma {
    fn show(&mut self, colors: &[Rgb]) -> Result<(), String> {
        if self.taken.is_none() {
            self.taken = Some(self.take()?);
        }
        match &mut self.taken {
            Some(taken) => taken.send(colors),
            None => Err("the strip wasn't taken".into()),
        }
    }

    fn let_go(&mut self) {
        if let Some(mut taken) = self.taken.take() {
            let dark = vec![Rgb::OFF; taken.leds];
            if let Err(detail) = taken.send(&dark) {
                tracing::warn!(detail, "the strip couldn't be darkened");
            }
            taken.give_back();
            // The firmware has its memory back before the file that names it goes.
            drop(taken);
            forget(&self.kept);
        }
    }
}

/// The hardware while a strip has it.
struct Taken {
    hardware: Box<dyn Hardware>,
    chip: Chip,
    /// What Linux had set, to put back.
    saved: Saved,
    /// The most LEDs sent colors, so all of them are darkened.
    leds: usize,
}

impl Taken {
    /// Turns pin 12 over to the PWM, sets its clock for the LEDs and has it send from its queue
    /// whenever the DMA fills it.
    fn start(&mut self) -> Result<(), String> {
        let functions = self.hardware.read(Register::PinFunctions);
        self.write(
            Register::PinFunctions,
            functions & !PIN_12_FUNCTION | PIN_12_PWM,
        );
        self.write(Register::PwmControl, 0);
        stop_clock(self.hardware.as_mut())?;
        self.write(Register::ClockDivisor, PASSWORD | self.chip.divisor() << 12);
        self.write(Register::ClockControl, PASSWORD | CLOCK_FROM_OSCILLATOR);
        self.write(
            Register::ClockControl,
            PASSWORD | CLOCK_FROM_OSCILLATOR | CLOCK_ON,
        );
        wait(
            self.hardware.as_ref(),
            "the PWM's clock didn't start",
            |control| Ok(control & CLOCK_BUSY != 0),
            Register::ClockControl,
        )?;
        self.write(Register::PwmRange, 32);
        self.write(Register::PwmControl, PWM_CLEAR_QUEUE);
        self.write(Register::PwmDma, PWM_DMA);
        self.write(Register::PwmControl, PWM_USE_QUEUE | PWM_SERIAL);
        self.write(Register::PwmControl, PWM_USE_QUEUE | PWM_SERIAL | PWM_ON);
        Ok(())
    }

    fn write(&mut self, register: Register, value: u32) {
        settle(self.hardware.as_mut(), register, value);
    }

    /// Sends these colors and waits until they are lit.
    fn send(&mut self, colors: &[Rgb]) -> Result<(), String> {
        self.leds = self.leds.max(colors.len());
        let colors = signal::words(colors, self.chip.pwm_hz());
        let bytes = u32::try_from(4 * colors.len()).map_err(|error| error.to_string())?;
        let start = self.hardware.bus_address();
        let after_orders = start + 4 * 8;
        let mut memory = vec![DMA_TO_PWM, after_orders, PWM_QUEUE, bytes, 0, 0, 0, 0];
        debug_assert_eq!(memory.len(), ORDERS);
        memory.extend(colors);
        self.hardware.fill(&memory)?;
        self.write(Register::DmaStatus, DMA_RESET);
        self.write(Register::DmaStatus, DMA_INTERRUPT | DMA_END);
        self.hardware.write(Register::DmaOrders, start);
        self.hardware.write(Register::DmaDebug, DMA_CLEAR_ERRORS);
        self.hardware.write(Register::DmaStatus, DMA_GO);
        wait(
            self.hardware.as_ref(),
            "the DMA didn't finish sending the colors",
            |status| {
                if status & DMA_ERROR != 0 {
                    return Err(format!("the DMA failed, with status {status:#x}"));
                }
                Ok(status & DMA_ACTIVE == 0)
            },
            Register::DmaStatus,
        )?;
        self.hardware.pause(DRAIN);
        Ok(())
    }

    /// Stops the DMA and puts back what Linux had set.
    fn give_back(&mut self) {
        put_back(self.hardware.as_mut(), &self.saved);
    }
}

/// Writes a register, then gives it a moment, as the PWM and its clock need.
fn settle(registers: &mut dyn Registers, register: Register, value: u32) {
    registers.write(register, value);
    registers.pause(SHORT);
}

/// Looks until `done` says so, or gives up with this sentence.
fn wait(
    registers: &dyn Registers,
    stuck: &str,
    done: impl Fn(u32) -> Result<bool, String>,
    register: Register,
) -> Result<(), String> {
    for _ in 0..LOOKS {
        if done(registers.read(register))? {
            return Ok(());
        }
        registers.pause(SHORT);
    }
    Err(stuck.into())
}

fn stop_clock(registers: &mut dyn Registers) -> Result<(), String> {
    settle(registers, Register::ClockControl, PASSWORD | CLOCK_KILL);
    wait(
        registers,
        "the PWM's clock didn't stop",
        |control| Ok(control & CLOCK_BUSY == 0),
        Register::ClockControl,
    )
}

/// Stops the DMA and puts back what Linux had set: the PWM, its clock and pin 12.
fn put_back(registers: &mut dyn Registers, saved: &Saved) {
    settle(registers, Register::DmaStatus, DMA_RESET);
    settle(registers, Register::PwmControl, 0);
    settle(registers, Register::PwmDma, saved.get(Register::PwmDma));
    if let Err(detail) = stop_clock(registers) {
        tracing::warn!(detail, "the PWM's clock may not be as Linux left it");
    }
    let clock = saved.get(Register::ClockControl) & CLOCK_SETTINGS & !(CLOCK_KILL | CLOCK_BUSY);
    settle(
        registers,
        Register::ClockDivisor,
        PASSWORD | saved.get(Register::ClockDivisor) & CLOCK_SETTINGS,
    );
    settle(
        registers,
        Register::ClockControl,
        PASSWORD | clock & !CLOCK_ON,
    );
    if clock & CLOCK_ON != 0 {
        settle(registers, Register::ClockControl, PASSWORD | clock);
    }
    settle(registers, Register::PwmRange, saved.get(Register::PwmRange));
    settle(registers, Register::PwmData, saved.get(Register::PwmData));
    settle(
        registers,
        Register::PwmControl,
        saved.get(Register::PwmControl),
    );
    // Only pin 12: the others may have changed since.
    let functions = registers.read(Register::PinFunctions);
    let pin_12 = saved.get(Register::PinFunctions) & PIN_12_FUNCTION;
    settle(
        registers,
        Register::PinFunctions,
        functions & !PIN_12_FUNCTION | pin_12,
    );
}

#[cfg(test)]
mod tests {
    use std::{
        collections::BTreeMap,
        sync::{Arc, Mutex},
    };

    use std::os::unix::fs::PermissionsExt;

    use tempfile::TempDir;
    use zonk_util::sync::lock;

    use super::*;

    const BUS: u32 = 0xC123_4000;
    /// The firmware's handle for the DMA's memory.
    const HANDLE: u32 = 7;

    /// Where a strip keeps what Linux had set, in a folder of the test's own.
    fn kept(folder: &TempDir) -> PathBuf {
        folder.path().join("linux-pwm")
    }

    /// What Linux had set before: the clock from PLLD at 100 MHz for the servo, pin 12 the PWM's,
    /// and pins 16 and 17 as outputs.
    fn linux() -> BTreeMap<Register, u32> {
        BTreeMap::from([
            (Register::PinFunctions, 0b001_001 << 18 | PIN_12_PWM),
            (Register::PwmControl, 0x81),
            (Register::PwmDma, 0x0707),
            (Register::PwmRange, 20_000_000),
            (Register::PwmData, 1_500_000),
            (Register::ClockControl, 0x96),
            (Register::ClockDivisor, 5 << 12),
        ])
    }

    /// Registers that act just enough like the real ones.
    #[derive(Debug, Default)]
    struct State {
        registers: BTreeMap<Register, u32>,
        written: Vec<(Register, u32)>,
        memory: Vec<u32>,
        opened: u32,
        clock_stuck: bool,
        dma_fails: bool,
        dma_in_use: bool,
        memory_words: Option<usize>,
        /// How often only the registers were taken, to put them back.
        registers_taken: u32,
        released: Vec<u32>,
        release_fails: bool,
    }

    #[derive(Debug, Clone, Default)]
    struct Fake(Arc<Mutex<State>>);

    impl Fake {
        fn new() -> Self {
            let fake = Self::default();
            lock(&fake.0).registers = linux();
            fake
        }

        fn with(change: impl FnOnce(&mut State)) -> Self {
            let fake = Self::new();
            change(&mut lock(&fake.0));
            fake
        }

        fn state(&self) -> std::sync::MutexGuard<'_, State> {
            lock(&self.0)
        }

        fn register(&self, register: Register) -> u32 {
            self.state()
                .registers
                .get(&register)
                .copied()
                .unwrap_or_default()
        }

        fn writes_to(&self, register: Register) -> Vec<u32> {
            self.state()
                .written
                .iter()
                .filter_map(|&(to, value)| (to == register).then_some(value))
                .collect()
        }
    }

    impl Registers for Fake {
        fn read(&self, register: Register) -> u32 {
            let state = self.state();
            let value = state.registers.get(&register).copied().unwrap_or_default();
            match register {
                Register::DmaStatus if state.dma_in_use => DMA_ACTIVE,
                Register::DmaStatus if state.dma_fails && value & DMA_ACTIVE != 0 => {
                    DMA_ACTIVE | DMA_ERROR
                }
                // The transfer ends as soon as it is looked at.
                Register::DmaStatus => value & !DMA_ACTIVE,
                Register::ClockControl if state.clock_stuck => value & !CLOCK_BUSY,
                _ => value,
            }
        }

        fn write(&mut self, register: Register, value: u32) {
            let mut state = self.state();
            state.written.push((register, value));
            let kept = match register {
                // The clock runs while it is on and not killed.
                Register::ClockControl => {
                    let settings = value & CLOCK_SETTINGS;
                    if settings & CLOCK_ON != 0 && settings & CLOCK_KILL == 0 {
                        settings | CLOCK_BUSY
                    } else {
                        settings & !CLOCK_BUSY
                    }
                }
                Register::ClockDivisor => value & CLOCK_SETTINGS,
                _ => value,
            };
            state.registers.insert(register, kept);
        }

        fn pause(&self, _time: Duration) {}
    }

    impl Hardware for Fake {
        fn fill(&mut self, words: &[u32]) -> Result<(), String> {
            let mut state = self.state();
            if words.len() > state.memory_words.unwrap_or(MEMORY_BYTES / 4) {
                return Err(format!("{} words won't fit", words.len()));
            }
            state.memory = words.to_vec();
            Ok(())
        }

        fn bus_address(&self) -> u32 {
            BUS
        }

        fn memory_handle(&self) -> u32 {
            HANDLE
        }
    }

    impl Opener for Fake {
        fn open(&self) -> Result<(Box<dyn Hardware>, Chip), String> {
            self.state().opened += 1;
            Ok((Box::new(self.clone()), Chip::PI_4))
        }

        fn registers(&self) -> Result<Box<dyn Registers>, String> {
            self.state().registers_taken += 1;
            Ok(Box::new(self.clone()))
        }

        fn release(&self, handle: u32) -> Result<(), String> {
            let mut state = self.state();
            state.released.push(handle);
            if state.release_fails {
                return Err("the firmware answered 0x80000001".into());
            }
            Ok(())
        }
    }

    #[derive(Debug)]
    struct NoPi;

    impl Opener for NoPi {
        fn open(&self) -> Result<(Box<dyn Hardware>, Chip), String> {
            Err("/dev/mem: Permission denied".into())
        }

        fn registers(&self) -> Result<Box<dyn Registers>, String> {
            Err("/dev/mem: Permission denied".into())
        }

        fn release(&self, _handle: u32) -> Result<(), String> {
            Err("/dev/vcio: Permission denied".into())
        }
    }

    const SKY: Rgb = Rgb::new(0, 128, 255);

    #[test]
    fn the_first_colors_turn_pin_12_and_the_pwm_over_to_the_strip() {
        let fake = Fake::new();
        let folder = TempDir::new().unwrap();
        let mut strip = PwmDma::new(fake.clone(), kept(&folder));
        assert_eq!(format!("{strip:?}"), "PwmDma { taken: false, .. }");
        strip.show(&[SKY]).unwrap();
        assert_eq!(format!("{strip:?}"), "PwmDma { taken: true, .. }");
        // Pin 12 is the PWM's, and pins 16 and 17 stay outputs.
        assert_eq!(
            fake.register(Register::PinFunctions),
            0b001_001 << 18 | PIN_12_PWM
        );
        // The clock was stopped before it was changed, then runs from the crystal divided by 22.
        let clock = fake.writes_to(Register::ClockControl);
        assert_eq!(clock.first(), Some(&(PASSWORD | CLOCK_KILL)));
        assert_eq!(
            clock.last(),
            Some(&(PASSWORD | CLOCK_FROM_OSCILLATOR | CLOCK_ON))
        );
        assert_eq!(fake.register(Register::ClockDivisor), 22 << 12);
        assert_eq!(
            fake.writes_to(Register::ClockDivisor),
            [PASSWORD | 22 << 12]
        );
        // The PWM sends its queue bit by bit, 32 bits a word, and asks the DMA for more.
        assert_eq!(fake.register(Register::PwmRange), 32);
        assert_eq!(fake.register(Register::PwmDma), PWM_DMA);
        assert_eq!(
            fake.writes_to(Register::PwmControl),
            [
                0,
                PWM_CLEAR_QUEUE,
                PWM_USE_QUEUE | PWM_SERIAL,
                PWM_USE_QUEUE | PWM_SERIAL | PWM_ON
            ]
        );
    }

    #[test]
    fn the_dma_is_given_the_colors_with_orders_to_feed_them_to_the_pwm() {
        let fake = Fake::new();
        let folder = TempDir::new().unwrap();
        let mut strip = PwmDma::new(fake.clone(), kept(&folder));
        strip.show(&[SKY, Rgb::OFF]).unwrap();
        let colors = signal::words(&[SKY, Rgb::OFF], Chip::PI_4.pwm_hz());
        let bytes = u32::try_from(4 * colors.len()).unwrap();
        let memory = fake.state().memory.clone();
        assert_eq!(
            memory.get(..ORDERS),
            Some(&[DMA_TO_PWM, BUS + 32, PWM_QUEUE, bytes, 0, 0, 0, 0][..])
        );
        assert_eq!(memory.get(ORDERS..), Some(&colors[..]));
        assert_eq!(fake.writes_to(Register::DmaOrders), [BUS]);
        assert_eq!(
            fake.writes_to(Register::DmaStatus),
            [DMA_RESET, DMA_INTERRUPT | DMA_END, DMA_GO]
        );
        assert_eq!(fake.writes_to(Register::DmaDebug), [DMA_CLEAR_ERRORS]);
    }

    #[test]
    fn later_colors_use_the_hardware_already_taken() {
        let fake = Fake::new();
        let folder = TempDir::new().unwrap();
        let mut strip = PwmDma::new(fake.clone(), kept(&folder));
        strip.show(&[SKY]).unwrap();
        strip.show(&[Rgb::OFF, SKY]).unwrap();
        assert_eq!(fake.state().opened, 1);
        assert_eq!(fake.writes_to(Register::DmaOrders), [BUS, BUS]);
        assert_eq!(fake.writes_to(Register::ClockDivisor).len(), 1);
    }

    #[test]
    fn letting_go_darkens_every_led_lit_and_puts_back_what_linux_had_set() {
        let fake = Fake::new();
        let folder = TempDir::new().unwrap();
        let mut strip = PwmDma::new(fake.clone(), kept(&folder));
        strip.show(&[SKY, SKY, SKY]).unwrap();
        strip.show(&[SKY]).unwrap();
        // Linux sets pin 17 to an input while the strip has the PWM.
        let functions = fake.register(Register::PinFunctions) & !(0b111 << 21);
        fake.state()
            .registers
            .insert(Register::PinFunctions, functions);
        strip.let_go();
        let dark = signal::words(&[Rgb::OFF; 3], Chip::PI_4.pwm_hz());
        assert_eq!(fake.state().memory.get(ORDERS..), Some(&dark[..]));
        let before = linux();
        for register in [
            Register::PwmControl,
            Register::PwmDma,
            Register::PwmRange,
            Register::PwmData,
            Register::ClockControl,
            Register::ClockDivisor,
        ] {
            assert_eq!(fake.register(register), before[&register], "{register:?}");
        }
        assert_eq!(
            fake.register(Register::PinFunctions),
            0b001 << 18 | PIN_12_PWM
        );
        assert_eq!(fake.register(Register::DmaStatus), DMA_RESET);
        // The clock was stopped, set and then started, each with the password and without the
        // busy flag, which the clock sets itself.
        let clock = fake.writes_to(Register::ClockControl);
        assert_eq!(
            clock.get(clock.len() - 3..),
            Some(&[PASSWORD | CLOCK_KILL, PASSWORD | 0x06, PASSWORD | 0x16][..])
        );
        assert!(format!("{strip:?}").contains("taken: false"));
        // The next colors take it again.
        strip.show(&[SKY]).unwrap();
        assert_eq!(fake.state().opened, 2);
    }

    #[test]
    fn a_clock_that_was_off_stays_off_and_letting_go_twice_does_nothing_more() {
        let fake = Fake::with(|state| {
            state.registers.insert(Register::ClockControl, 0x06);
        });
        let folder = TempDir::new().unwrap();
        let mut strip = PwmDma::new(fake.clone(), kept(&folder));
        strip.show(&[SKY]).unwrap();
        strip.let_go();
        assert_eq!(fake.register(Register::ClockControl), 0x06);
        let written = fake.state().written.len();
        strip.let_go();
        assert_eq!(fake.state().written.len(), written);
    }

    #[test]
    fn a_dma_channel_in_use_is_left_alone() {
        let fake = Fake::with(|state| state.dma_in_use = true);
        let folder = TempDir::new().unwrap();
        let mut strip = PwmDma::new(fake.clone(), kept(&folder));
        assert_eq!(
            strip.show(&[SKY]),
            Err("DMA channel 10 is in use by something else".into())
        );
        assert!(fake.state().written.is_empty());
        assert!(format!("{strip:?}").contains("taken: false"));
    }

    #[test]
    fn a_clock_that_won_t_start_gives_everything_back() {
        let fake = Fake::with(|state| state.clock_stuck = true);
        let folder = TempDir::new().unwrap();
        let mut strip = PwmDma::new(fake.clone(), kept(&folder));
        assert_eq!(
            strip.show(&[SKY]),
            Err("the PWM's clock didn't start".into())
        );
        assert_eq!(
            fake.register(Register::PwmControl),
            linux()[&Register::PwmControl]
        );
        assert_eq!(fake.register(Register::PwmDma), linux()[&Register::PwmDma]);
        assert!(format!("{strip:?}").contains("taken: false"));
    }

    #[test]
    fn a_dma_that_fails_says_so_and_the_strip_can_still_be_let_go() {
        let fake = Fake::with(|state| state.dma_fails = true);
        let folder = TempDir::new().unwrap();
        let mut strip = PwmDma::new(fake.clone(), kept(&folder));
        let error = strip.show(&[SKY]).unwrap_err();
        assert_eq!(
            error,
            format!("the DMA failed, with status {:#x}", DMA_ACTIVE | DMA_ERROR)
        );
        strip.let_go();
        assert_eq!(
            fake.register(Register::PwmControl),
            linux()[&Register::PwmControl]
        );
    }

    #[test]
    fn colors_that_don_t_fit_the_dma_s_memory_are_refused() {
        let fake = Fake::with(|state| state.memory_words = Some(20));
        let folder = TempDir::new().unwrap();
        let mut strip = PwmDma::new(fake, kept(&folder));
        let error = strip.show(&[SKY]).unwrap_err();
        assert!(error.ends_with("words won't fit"), "{error}");
    }

    #[test]
    fn the_dma_s_memory_starts_where_the_firmware_locked_it_less_the_cache_bits() {
        assert_eq!(dma_memory_start(BUS), Ok(0x0123_4000));
        assert_eq!(dma_memory_start(0x3EAF_F000), Ok(0x3EAF_F000));
    }

    #[test]
    fn a_dma_memory_address_of_nothing_is_refused() {
        for bus in [0, 0x4000_0000, 0x8000_0000, 0xC000_0000] {
            assert_eq!(
                dma_memory_start(bus),
                Err(format!(
                    "the firmware locked it at {bus:#x}, which is no address"
                )),
            );
        }
    }

    #[test]
    fn a_dma_memory_address_inside_a_page_is_refused() {
        for bus in [0x1, 0xC000_0004, 0x0123_4800, 0xC123_4FFF] {
            assert_eq!(
                dma_memory_start(bus),
                Err(format!(
                    "the firmware locked it at {bus:#x}, which isn't the start of a page"
                )),
            );
        }
    }

    #[test]
    fn without_the_hardware_it_says_why_and_takes_nothing() {
        let folder = TempDir::new().unwrap();
        let mut strip = PwmDma::new(NoPi, kept(&folder));
        assert_eq!(
            strip.show(&[SKY]),
            Err("/dev/mem: Permission denied".into())
        );
        strip.let_go();
    }

    #[test]
    fn every_register_is_inside_its_block_s_page_and_on_a_word() {
        for register in [
            Register::PinFunctions,
            Register::PwmControl,
            Register::PwmDma,
            Register::PwmRange,
            Register::PwmData,
            Register::ClockControl,
            Register::ClockDivisor,
            Register::DmaStatus,
            Register::DmaOrders,
            Register::DmaDebug,
        ] {
            let (block, offset) = register.place();
            assert!(offset < 4096 && offset % 4 == 0, "{register:?}");
            assert!(Block::ALL.contains(&block));
        }
        assert_eq!(Register::DmaStatus.place(), (Block::Dma, 0xA00));
        assert_eq!(
            Block::Pwm.offset() + 0x18 + 0x7E00_0000,
            u64::from(PWM_QUEUE)
        );
    }

    /// The registers Linux had set, checked against what is in the fake's registers now. Pin 12
    /// is checked on its own, as the other pins aren't put back.
    fn assert_linux_s(fake: &Fake) {
        let before = linux();
        for register in [
            Register::PwmControl,
            Register::PwmDma,
            Register::PwmRange,
            Register::PwmData,
            Register::ClockControl,
            Register::ClockDivisor,
        ] {
            assert_eq!(fake.register(register), before[&register], "{register:?}");
        }
        assert_eq!(
            fake.register(Register::PinFunctions) & PIN_12_FUNCTION,
            PIN_12_PWM
        );
    }

    /// A strip that took the hardware, then a helper that ended without letting it go.
    fn ended_badly(fake: &Fake, folder: &TempDir) {
        let mut strip = PwmDma::new(fake.clone(), kept(folder));
        strip.show(&[SKY]).unwrap();
        drop(strip);
        assert_eq!(fake.register(Register::PwmRange), 32);
        fake.state().written.clear();
    }

    #[test]
    fn the_next_helper_puts_back_what_linux_had_set_after_one_that_ended_badly() {
        let fake = Fake::new();
        let folder = TempDir::new().unwrap();
        ended_badly(&fake, &folder);
        assert!(kept(&folder).exists());
        PwmDma::new(fake.clone(), kept(&folder)).recover();
        assert_linux_s(&fake);
        // The DMA was stopped first, the firmware got its memory back, and no new memory or
        // hardware was taken.
        assert_eq!(
            fake.state().written.first(),
            Some(&(Register::DmaStatus, DMA_RESET))
        );
        assert_eq!(fake.state().released, [HANDLE]);
        assert_eq!(fake.state().opened, 1);
        assert_eq!(fake.state().registers_taken, 1);
        assert!(!kept(&folder).exists());
    }

    #[test]
    fn after_putting_back_a_strip_taken_and_let_go_again_puts_back_linux_s_values() {
        let fake = Fake::new();
        let folder = TempDir::new().unwrap();
        ended_badly(&fake, &folder);
        let mut strip = PwmDma::new(fake.clone(), kept(&folder));
        strip.recover();
        strip.show(&[SKY]).unwrap();
        strip.let_go();
        assert_linux_s(&fake);
        assert!(!kept(&folder).exists());
    }

    #[test]
    fn a_strip_that_takes_the_hardware_again_first_puts_back_a_kept_file() {
        // As when the helper couldn't reach the registers as it started.
        let fake = Fake::new();
        let folder = TempDir::new().unwrap();
        ended_badly(&fake, &folder);
        let mut strip = PwmDma::new(fake.clone(), kept(&folder));
        strip.show(&[SKY]).unwrap();
        assert_eq!(fake.state().released, [HANDLE]);
        strip.let_go();
        assert_linux_s(&fake);
    }

    #[test]
    fn what_linux_had_set_is_kept_before_any_register_is_changed() {
        let fake = Fake::new();
        let folder = TempDir::new().unwrap();
        let path = kept(&folder);
        let mut strip = PwmDma::new(fake.clone(), &path);
        // Nothing is kept until the hardware is taken.
        assert!(!path.exists());
        strip.show(&[SKY]).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        let saved = Saved::from_text(&text).unwrap();
        assert_eq!(saved.memory(), HANDLE);
        for (register, value) in linux() {
            assert_eq!(saved.get(register), value, "{register:?}");
        }
        // Only root reads it, so nothing else can change what is written to the registers.
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn a_clean_let_go_leaves_no_file_and_a_start_without_one_writes_no_register() {
        let fake = Fake::new();
        let folder = TempDir::new().unwrap();
        let mut strip = PwmDma::new(fake.clone(), kept(&folder));
        strip.show(&[SKY]).unwrap();
        strip.let_go();
        assert!(!kept(&folder).exists());
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
        fake.state().written.clear();
        PwmDma::new(fake.clone(), kept(&folder)).recover();
        assert!(fake.state().written.is_empty());
        assert_eq!(fake.state().registers_taken, 0);
        assert!(fake.state().released.is_empty());
    }

    #[test]
    fn a_strip_that_couldn_t_start_leaves_no_file() {
        let fake = Fake::with(|state| state.clock_stuck = true);
        let folder = TempDir::new().unwrap();
        let mut strip = PwmDma::new(fake, kept(&folder));
        strip.show(&[SKY]).unwrap_err();
        assert!(!kept(&folder).exists());
    }

    #[test]
    fn a_damaged_or_half_written_file_is_removed_and_nothing_is_written_from_it() {
        let whole = Saved::read(&Fake::new(), HANDLE).to_text();
        let half = whole.get(..whole.len() / 2).unwrap();
        let fake = Fake::new();
        let folder = TempDir::new().unwrap();
        let path = kept(&folder);
        for damaged in [
            &b""[..],
            half.as_bytes(),
            b"not what it should be\n",
            whole.replace("linux-pwm 1", "linux-pwm 0").as_bytes(),
            &[0xFF, 0xFE, 0x00],
        ] {
            fs::write(&path, damaged).unwrap();
            PwmDma::new(fake.clone(), &path).recover();
            assert!(!path.exists(), "{damaged:?}");
        }
        let state = fake.state();
        assert!(state.written.is_empty());
        assert_eq!(state.registers_taken, 0);
        assert!(state.released.is_empty());
    }

    #[test]
    fn a_kept_file_is_left_for_later_when_the_registers_can_t_be_reached() {
        let folder = TempDir::new().unwrap();
        let path = kept(&folder);
        fs::write(&path, Saved::read(&Fake::new(), HANDLE).to_text()).unwrap();
        let mut strip = PwmDma::new(NoPi, &path);
        strip.recover();
        assert!(path.exists());
        // A strip isn't lit over it, so what Linux had set is never lost.
        assert_eq!(
            strip.show(&[SKY]),
            Err("/dev/mem: Permission denied".into())
        );
        assert!(path.exists());
    }

    #[test]
    fn memory_the_firmware_won_t_take_back_doesn_t_stop_the_rest_being_put_back() {
        let fake = Fake::new();
        let folder = TempDir::new().unwrap();
        ended_badly(&fake, &folder);
        fake.state().release_fails = true;
        PwmDma::new(fake.clone(), kept(&folder)).recover();
        assert_linux_s(&fake);
        assert_eq!(fake.state().released, [HANDLE]);
        assert!(!kept(&folder).exists());
    }

    #[test]
    fn a_strip_whose_file_can_t_be_written_takes_nothing() {
        let fake = Fake::new();
        let folder = TempDir::new().unwrap();
        let path = folder.path().join("gone").join("linux-pwm");
        let mut strip = PwmDma::new(fake.clone(), &path);
        let error = strip.show(&[SKY]).unwrap_err();
        assert!(
            error.starts_with(&format!("{}: ", path.display())),
            "{error}"
        );
        assert!(fake.state().written.is_empty());
        assert!(format!("{strip:?}").contains("taken: false"));
    }
}
