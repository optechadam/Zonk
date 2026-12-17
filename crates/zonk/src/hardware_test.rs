//! `zonk test`: checks each kind of hardware while a person watches and listens.

use std::{
    str::FromStr,
    thread,
    time::{Duration, Instant},
};

use zonk_errors::ZonkError;
use zonk_hat::{Bus, Buzzer, DistanceFilter, Echo, Gpio, Light, Ranger, Socket};

use crate::say;

const USAGE: &str = "Try: zonk test light D16, button D16, tone D5 440, song D5, distance D22, \
                     analog A0 or bus";
const BETWEEN_PINGS: Duration = Duration::from_millis(60);
const NOTE_GAP: Duration = Duration::from_millis(25);
const PINGS: u32 = 100;
const PINGS_PER_LINE: u32 = 5;
/// The first line of the "Jingle Bells" chorus, as tone and seconds.
const SONG: [(f64, f64); 11] = [
    (329.63, 0.3),
    (329.63, 0.3),
    (329.63, 0.6),
    (329.63, 0.3),
    (329.63, 0.3),
    (329.63, 0.6),
    (329.63, 0.3),
    (392.0, 0.3),
    (261.63, 0.45),
    (293.66, 0.15),
    (329.63, 1.2),
];

/// Runs one check.
pub fn run(words: &[&str]) -> Result<(), ZonkError> {
    match words {
        ["light", socket] => light(socket.parse()?),
        ["button", socket] => button(socket.parse()?),
        ["tone", socket, hz] => tone(socket.parse()?, number(hz)?),
        ["song", socket] => song(socket.parse()?),
        ["distance", socket] => distance(socket.parse()?),
        ["analog", socket] => analog(socket),
        ["bus"] => bus(),
        _ => Err(ZonkError::BadCommand {
            detail: USAGE.into(),
        }),
    }
}

fn number(text: &str) -> Result<f64, ZonkError> {
    f64::from_str(text).map_err(|error| ZonkError::BadCommand {
        detail: format!("{text} is not a number: {error}"),
    })
}

fn light(socket: Socket) -> Result<(), ZonkError> {
    let mut light = Gpio::open()?.light(socket)?;
    say(&format!("The light on {socket} blinks 5 times."))?;
    for _ in 0..5 {
        blink(&mut light)?;
    }
    say("Done. The light should be off.")
}

fn blink(light: &mut Light) -> Result<(), ZonkError> {
    for on in [true, false] {
        light.set(on)?;
        thread::sleep(Duration::from_millis(400));
    }
    Ok(())
}

fn button(socket: Socket) -> Result<(), ZonkError> {
    let button = Gpio::open()?.button(socket)?;
    say(&format!(
        "Pressed now: {}. Press the button on {socket}; you have 20 seconds.",
        button.is_pressed()?
    ))?;
    let end = Instant::now() + Duration::from_secs(20);
    let mut presses = 0_u32;
    while let Some(pressed) = button.wait_change(end.saturating_duration_since(Instant::now()))? {
        presses = presses.saturating_add(u32::from(pressed));
        say(if pressed { "  pressed" } else { "  let go" })?;
    }
    say(&format!("Done. I counted {presses} presses."))
}

fn tone(socket: Socket, hz: f64) -> Result<(), ZonkError> {
    let buzzer = Buzzer::new(&Gpio::open()?, socket)?;
    buzzer.start(hz)?;
    thread::sleep(Duration::from_secs(1));
    let asked = Instant::now();
    buzzer.stop()?;
    say(&format!(
        "Silent {} microseconds after asking.",
        asked.elapsed().as_micros()
    ))
}

fn song(socket: Socket) -> Result<(), ZonkError> {
    let buzzer = Buzzer::new(&Gpio::open()?, socket)?;
    let mut due = Instant::now();
    for (hz, seconds) in SONG {
        buzzer.start(hz)?;
        due += Duration::from_secs_f64(seconds);
        thread::sleep(
            due.saturating_duration_since(Instant::now())
                .saturating_sub(NOTE_GAP),
        );
        buzzer.stop()?;
        thread::sleep(due.saturating_duration_since(Instant::now()));
    }
    say("Done. That was Jingle Bells.")
}

fn distance(socket: Socket) -> Result<(), ZonkError> {
    let mut ranger = Ranger::new(&Gpio::open()?, socket)?;
    let mut filter = DistanceFilter::new(socket);
    let (mut no_answer, mut missed_start) = (0_u32, 0_u32);
    for count in 0..PINGS {
        let echo = ranger.ping()?;
        no_answer = no_answer.saturating_add(u32::from(echo == Echo::NoAnswer));
        missed_start = missed_start.saturating_add(u32::from(echo == Echo::MissedStart));
        let reading = filter.add(echo);
        if count % PINGS_PER_LINE == 0 {
            say(&match reading {
                Ok(Some(cm)) => format!("  {cm:.1} cm"),
                Ok(None) => "  waiting".into(),
                Err(error) => format!("  {}", error.message()),
            })?;
        }
        thread::sleep(BETWEEN_PINGS);
    }
    say(&format!(
        "{PINGS} pings: {no_answer} without an answer, {missed_start} with a missed start."
    ))
}

fn analog(socket: &str) -> Result<(), ZonkError> {
    let socket = socket.parse()?;
    for _ in 0..20 {
        say(&format!("  {:.1}%", Bus.level(socket)?))?;
        thread::sleep(Duration::from_millis(250));
    }
    Ok(())
}

fn bus() -> Result<(), ZonkError> {
    let found: Vec<String> = Bus
        .scan()?
        .iter()
        .map(|address| format!("{address:#04x}"))
        .collect();
    say(&format!(
        "The bus works. Answering: {}",
        if found.is_empty() {
            "nothing".into()
        } else {
            found.join(", ")
        }
    ))
}
