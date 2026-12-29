//! The Pi's PWM, clock and DMA registers, and memory for the DMA, reached through `/dev/mem` and
//! the firmware's mailbox. Only the strip helper, running as root, gets this far.
//!
//! This is the only file that touches them. It can't run anywhere but a Pi, so `just coverage`
//! leaves it out; what is written to the registers, and when, is tested in `pwm_dma.rs`, and so is
//! the check of where the firmware put the DMA's memory.

#![expect(
    unsafe_code,
    reason = "the PWM, its clock and the DMA are only reached by mapping the Pi's memory"
)]

use std::{
    fs::{self, File, OpenOptions},
    io,
    os::{fd::AsRawFd, unix::fs::OpenOptionsExt},
    ptr,
    sync::atomic::{Ordering, fence},
};

use super::{
    pwm_dma::{Block, Hardware, MEMORY_BYTES, Opener, PAGE, Register, Registers, dma_memory_start},
    signal::Chip,
};

/// `_IOWR(100, 0, char *)`: a message for the firmware's mailbox.
const MAILBOX: libc::c_ulong = 0xC008_6400;
/// What the firmware answers when a message worked.
const MAILBOX_DONE: u32 = 0x8000_0000;
const ALLOCATE: u32 = 0x0003_000C;
const LOCK: u32 = 0x0003_000D;
const UNLOCK: u32 = 0x0003_000E;
const RELEASE: u32 = 0x0003_000F;

/// Opens the hardware of the Pi this runs on.
#[derive(Debug, Default)]
pub(crate) struct ThisPi;

impl Opener for ThisPi {
    fn open(&self) -> Result<(Box<dyn Hardware>, Chip), String> {
        let chip = find_chip()?;
        let memory = open_memory()?;
        let registers = PiRegisters::new(&memory, &chip)?;
        let dma_memory = DmaMemory::new(&memory, open_mailbox()?, chip.memory_flags)
            .map_err(|error| format!("memory for the DMA: {error}"))?;
        Ok((
            Box::new(PiHardware {
                registers,
                dma_memory,
            }),
            chip,
        ))
    }

    fn registers(&self) -> Result<Box<dyn Registers>, String> {
        let chip = find_chip()?;
        Ok(Box::new(PiRegisters::new(&open_memory()?, &chip)?))
    }

    fn release(&self, handle: u32) -> Result<(), String> {
        let mailbox = open_mailbox()?;
        // It may never have been locked, if the helper ended as it was given the memory.
        drop(ask(&mailbox, UNLOCK, &[handle]));
        match ask(&mailbox, RELEASE, &[handle]) {
            Ok(0) => Ok(()),
            Ok(answer) => Err(format!(
                "the firmware answered {answer:#x} when given back memory {handle:#x}"
            )),
            Err(error) => Err(format!("giving back memory {handle:#x}: {error}")),
        }
    }
}

/// Which chip this Pi has, and where its peripherals are.
fn find_chip() -> Result<Chip, String> {
    let read = |path: &str| fs::read(path).map_err(|error| format!("{path}: {error}"));
    let ranges = read("/proc/device-tree/soc/ranges")?;
    let compatible = read("/proc/device-tree/compatible").unwrap_or_default();
    Chip::find(&ranges, &compatible)
}

/// The Pi's memory, read and written past every cache.
fn open_memory() -> Result<File, String> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_SYNC)
        .open("/dev/mem")
        .map_err(|error| format!("/dev/mem: {error}"))
}

/// The firmware's mailbox, which hands out memory for the DMA.
fn open_mailbox() -> Result<File, String> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/vcio")
        .map_err(|error| format!("/dev/vcio: {error}"))
}

/// The blocks of registers, each a page.
#[derive(Debug)]
struct PiRegisters {
    gpio: Mapped,
    pwm: Mapped,
    clock: Mapped,
    dma: Mapped,
}

impl PiRegisters {
    fn new(memory: &File, chip: &Chip) -> Result<Self, String> {
        let map = |block: Block| {
            Mapped::new(memory, chip.peripherals + block.offset(), PAGE)
                .map_err(|error| format!("mapping the {block:?} registers: {error}"))
        };
        Ok(Self {
            gpio: map(Block::Gpio)?,
            pwm: map(Block::Pwm)?,
            clock: map(Block::Clock)?,
            dma: map(Block::Dma)?,
        })
    }

    fn block(&self, block: Block) -> &Mapped {
        match block {
            Block::Gpio => &self.gpio,
            Block::Pwm => &self.pwm,
            Block::Clock => &self.clock,
            Block::Dma => &self.dma,
        }
    }
}

impl Registers for PiRegisters {
    fn read(&self, register: Register) -> u32 {
        let (block, offset) = register.place();
        self.block(block).read(offset)
    }

    fn write(&mut self, register: Register, value: u32) {
        let (block, offset) = register.place();
        self.block(block).write(offset, value);
    }
}

/// The registers and the DMA's memory.
#[derive(Debug)]
struct PiHardware {
    registers: PiRegisters,
    dma_memory: DmaMemory,
}

impl Registers for PiHardware {
    fn read(&self, register: Register) -> u32 {
        self.registers.read(register)
    }

    fn write(&mut self, register: Register, value: u32) {
        self.registers.write(register, value);
    }
}

impl Hardware for PiHardware {
    fn fill(&mut self, words: &[u32]) -> Result<(), String> {
        let mapped = &self.dma_memory.mapped;
        if 4 * words.len() > mapped.bytes {
            return Err(format!(
                "{} words won't fit in the DMA's memory",
                words.len()
            ));
        }
        for (place, word) in words.iter().enumerate() {
            mapped.write(4 * place, *word);
        }
        // Every word is in memory before the DMA is started.
        fence(Ordering::SeqCst);
        Ok(())
    }

    fn bus_address(&self) -> u32 {
        self.dma_memory.bus
    }

    fn memory_handle(&self) -> u32 {
        self.dma_memory.handle
    }
}

/// A page or more of the Pi's memory, mapped into this program.
#[derive(Debug)]
struct Mapped {
    start: *mut u32,
    bytes: usize,
}

// SAFETY: the mapping belongs to whoever owns this, and its registers can be used from any thread.
unsafe impl Send for Mapped {}

impl Mapped {
    fn new(memory: &File, physical: u64, bytes: usize) -> io::Result<Self> {
        let offset = libc::off_t::try_from(physical).map_err(io::Error::other)?;
        // SAFETY: a new mapping, which nothing else in this program points into. The kernel checks
        // the file, the offset and the length.
        let start = unsafe {
            libc::mmap(
                ptr::null_mut(),
                bytes,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                memory.as_raw_fd(),
                offset,
            )
        };
        if start == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        Ok(Self {
            start: start.cast(),
            bytes,
        })
    }

    /// The word this many bytes in, or `None` if that isn't a whole word inside.
    fn word(&self, offset: usize) -> Option<*mut u32> {
        (offset.is_multiple_of(4) && offset + 4 <= self.bytes).then(|| {
            // SAFETY: the offset was checked to be inside the mapping, on a word.
            unsafe { self.start.add(offset / 4) }
        })
    }

    fn read(&self, offset: usize) -> u32 {
        self.word(offset).map_or(0, |word| {
            // SAFETY: a word inside the mapping, read as the hardware wants, every time.
            unsafe { ptr::read_volatile(word) }
        })
    }

    fn write(&self, offset: usize, value: u32) {
        if let Some(word) = self.word(offset) {
            // SAFETY: a word inside the mapping, written as the hardware wants, every time.
            unsafe { ptr::write_volatile(word, value) };
        }
    }
}

impl Drop for Mapped {
    fn drop(&mut self) {
        // SAFETY: the mapping made in `new`, which nothing uses after this.
        unsafe { libc::munmap(self.start.cast(), self.bytes) };
    }
}

/// Memory the firmware set aside, which stays in place for the DMA, and which the processor
/// reads and writes past its cache.
#[derive(Debug)]
struct DmaMemory {
    mapped: Mapped,
    mailbox: File,
    handle: u32,
    bus: u32,
}

impl DmaMemory {
    fn new(memory: &File, mailbox: File, flags: u32) -> io::Result<Self> {
        let bytes = u32::try_from(MEMORY_BYTES).map_err(io::Error::other)?;
        let page = u32::try_from(PAGE).map_err(io::Error::other)?;
        let handle = ask(&mailbox, ALLOCATE, &[bytes, page, flags])?;
        if handle == 0 {
            return Err(io::Error::other("the firmware had no memory to give"));
        }
        let given_back = |error: io::Error| {
            drop(ask(&mailbox, RELEASE, &[handle]));
            error
        };
        let bus = ask(&mailbox, LOCK, &[handle]).map_err(given_back)?;
        let unlocked = |error: io::Error| {
            drop(ask(&mailbox, UNLOCK, &[handle]));
            given_back(error)
        };
        let start = dma_memory_start(bus).map_err(|error| unlocked(io::Error::other(error)))?;
        let mapped = Mapped::new(memory, start, MEMORY_BYTES).map_err(unlocked)?;
        Ok(Self {
            mapped,
            mailbox,
            handle,
            bus,
        })
    }
}

impl Drop for DmaMemory {
    fn drop(&mut self) {
        // The DMA was stopped before this, so nothing reads the memory any more.
        drop(ask(&self.mailbox, UNLOCK, &[self.handle]));
        drop(ask(&self.mailbox, RELEASE, &[self.handle]));
    }
}

/// A message for the firmware, which it answers in place.
#[repr(C, align(16))]
struct Message([u32; 16]);

/// Asks the firmware one thing and returns the first word of its answer.
fn ask(mailbox: &File, tag: u32, values: &[u32]) -> io::Result<u32> {
    let value_bytes = u32::try_from(4 * values.len()).map_err(io::Error::other)?;
    // Its length, "a request", the tag, its values' room and length, the values, then the end.
    let words = 6 + values.len();
    let mut message = Message([0; 16]);
    let length = u32::try_from(4 * words).map_err(io::Error::other)?;
    let header = [length, 0, tag, value_bytes, value_bytes];
    let all = header.iter().chain(values).chain(&[0]);
    if words > message.0.len() {
        return Err(io::Error::other("too long for the mailbox"));
    }
    for (slot, value) in message.0.iter_mut().zip(all) {
        *slot = *value;
    }
    // SAFETY: the firmware reads and writes the message in place, within the length in its first
    // word, which is inside it; the message is aligned as the mailbox needs.
    let done = unsafe { libc::ioctl(mailbox.as_raw_fd(), MAILBOX, message.0.as_mut_ptr()) };
    if done < 0 {
        return Err(io::Error::last_os_error());
    }
    match message.0 {
        [_, MAILBOX_DONE, _, _, _, answer, ..] => Ok(answer),
        [_, status, ..] => Err(io::Error::other(format!(
            "the firmware answered {status:#x}"
        ))),
    }
}
