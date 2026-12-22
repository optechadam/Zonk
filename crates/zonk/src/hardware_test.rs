//! `zonk test`: checks each kind of hardware while a person watches and listens.

use std::{
    str::FromStr,
    thread,
    time::{Duration, Instant},
};

use zonk_board::{Board, InputSettings, Output, Place, Pull, ScreenSettings, SocketId, Tone, Wire};
use zonk_errors::{Problem, ZonkError};
use zonk_hat::{Bus, DistanceFilter, Echo, Garbled, Hat, Heard};

use crate::{error::ProgramError, say};

const USAGE: &str = "Try: zonk test light D16, button D16, tone D5 440, song D5, distance D22, \
                     analog A0, air D5, servo PWM, screen, color screen or bus";
/// Where `zonk test servo` sends the arm, and what to see.
const SWEEP: [(f64, &str); 5] = [
    (90.0, "the middle"),
    (0.0, "one end"),
    (180.0, "the other end"),
    (45.0, "a quarter of the way round"),
    (90.0, "the middle again"),
];
const BETWEEN_PINGS: Duration = Duration::from_millis(60);
const NOTE_GAP: Duration = Duration::from_millis(25);
const PINGS: u32 = 100;
const PINGS_PER_LINE: u32 = 5;
const AIR_TRIES: u32 = 15;
/// A DHT11 needs a second between readings. Two leaves it time to settle.
const BETWEEN_TRIES: Duration = Duration::from_secs(2);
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
        ["light", socket] => light(socket),
        ["button", socket] => button(socket),
        ["tone", socket, hz] => tone(socket, number(hz)?),
        ["song", socket] => song(socket),
        ["distance", socket] => distance(socket),
        ["analog", socket] => analog(socket),
        ["air", socket] => air(socket),
        ["servo", socket] => servo(socket),
        ["screen"] => screen(false),
        ["color", "screen"] => screen(true),
        ["bus"] => bus(),
        _ => Err(ZonkError::from(ProgramError::BadCommand {
            hint: USAGE.into(),
        })),
    }
}

fn number(text: &str) -> Result<f64, ZonkError> {
    f64::from_str(text).map_err(|_not_a_number| {
        ZonkError::from(ProgramError::BadCommand {
            hint: format!("{text} is not a number."),
        })
    })
}

fn light(socket: &str) -> Result<(), ZonkError> {
    let mut light = Hat::open()?.output(&Place::new(socket.parse()?, Wire::First))?;
    say(&format!("The light on {socket} blinks 5 times."))?;
    for _ in 0..5 {
        blink(light.as_mut())?;
    }
    say("Done. The light should be off.")
}

fn blink(light: &mut dyn Output) -> Result<(), ZonkError> {
    for on in [true, false] {
        light.set(on)?;
        thread::sleep(Duration::from_millis(400));
    }
    Ok(())
}

fn button(socket: &str) -> Result<(), ZonkError> {
    let place = Place::new(socket.parse()?, Wire::Second);
    let settings = InputSettings {
        pull: Pull::Up,
        invert: true,
    };
    let mut button = Hat::open()?.input(&place, settings)?;
    let mut pressed = button.is_on()?;
    say(&format!(
        "Pressed now: {pressed}. Press the button on {socket}; you have 20 seconds."
    ))?;
    let end = Instant::now() + Duration::from_secs(20);
    let mut presses = 0_u32;
    while Instant::now() < end {
        thread::sleep(Duration::from_millis(5));
        let now = button.is_on()?;
        if now != pressed {
            pressed = now;
            presses = presses.saturating_add(u32::from(pressed));
            say(if pressed { "  pressed" } else { "  let go" })?;
        }
    }
    say(&format!("Done. I counted {presses} presses."))
}

fn servo(socket: &str) -> Result<(), ZonkError> {
    let mut servo = Hat::open()?.servo(&Place::new(socket.parse()?, Wire::First))?;
    say(&format!(
        "The servo on {socket} turns to 5 places, 2 seconds each."
    ))?;
    for (degrees, where_to) in SWEEP {
        say(&format!("  {degrees:.0} degrees: {where_to}"))?;
        servo.turn(degrees)?;
        thread::sleep(Duration::from_secs(2));
    }
    servo.relax()?;
    say("Done. The arm should turn by hand now.")
}

fn buzzer(socket: &str) -> Result<Box<dyn Tone>, ZonkError> {
    Ok(Hat::open()?.tone(&Place::new(socket.parse()?, Wire::First))?)
}

fn tone(socket: &str, hz: f64) -> Result<(), ZonkError> {
    let mut buzzer = buzzer(socket)?;
    buzzer.start(hz)?;
    thread::sleep(Duration::from_secs(1));
    let asked = Instant::now();
    buzzer.stop()?;
    say(&format!(
        "Silent {} microseconds after asking.",
        asked.elapsed().as_micros()
    ))
}

fn song(socket: &str) -> Result<(), ZonkError> {
    let mut buzzer = buzzer(socket)?;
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

fn distance(socket: &str) -> Result<(), ZonkError> {
    let mut ranger = Hat::open()?.ranger(socket)?;
    let mut filter = DistanceFilter::new(ranger.socket());
    let (mut no_answer, mut late) = (0_u32, 0_u32);
    for count in 0..PINGS {
        let echo = ranger.ping()?;
        no_answer = no_answer.saturating_add(u32::from(echo == Echo::NoAnswer));
        late = late.saturating_add(u32::from(echo == Echo::Late));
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
        "{PINGS} pings: {no_answer} without an answer, {late} too late to time."
    ))
}

/// Reads a sensor the way a project does, in the background, for ten seconds.
fn analog(socket: &str) -> Result<(), ZonkError> {
    let hat = Hat::open()?;
    let mut sensor = hat.analog(&Place::new(socket.parse()?, Wire::First))?;
    say("Cover the sensor, turn the knob or clap, and watch the level change.")?;
    for _ in 0..40 {
        thread::sleep(Duration::from_millis(250));
        match sensor.latest()? {
            Some(level) => say(&format!("  {level:.1}"))?,
            None => say("  no reading yet")?,
        }
    }
    Ok(())
}

/// Asks a temperature and humidity sensor for a reading every two seconds, and says how each went.
fn air(socket: &str) -> Result<(), ZonkError> {
    let mut sensor = Hat::open()?.dht(socket)?;
    say("Breathe on the sensor, and watch the humidity go up.")?;
    let mut good = 0_u32;
    for _ in 0..AIR_TRIES {
        thread::sleep(BETWEEN_TRIES);
        let Heard { edges, missed, air } = sensor.ask()?;
        let kernel = format!("({edges} edges, {missed} missed)");
        say(&match air {
            Ok(air) => {
                good = good.saturating_add(1);
                format!(
                    "  {:.1} °C, humidity {:.0}%  {kernel}",
                    air.celsius, air.humidity
                )
            }
            Err(Garbled::TooFewBits(bits)) => {
                format!("  thrown away: {bits} bits of 40  {kernel}")
            }
            Err(Garbled::Checksum) => {
                format!("  thrown away: the check didn't match  {kernel}")
            }
            Err(Garbled::OutOfRange) => {
                format!("  thrown away: numbers out of range  {kernel}")
            }
        })?;
    }
    say(&format!("{AIR_TRIES} tries: {good} good."))
}

/// Shows text on a screen on I2C, and with `colors`, changes its light.
fn screen(colors: bool) -> Result<(), ZonkError> {
    let hat = Hat::open()?;
    let settings = ScreenSettings { backlight: colors };
    let mut screen = hat.screen(&Place::new(SocketId::I2C, Wire::First), settings)?;
    screen.show(1, "Hello from Zonk")?;
    screen.show(2, "Line 2: 21°C")?;
    say("The screen should say \"Hello from Zonk\" and \"Line 2: 21°C\".")?;
    thread::sleep(Duration::from_secs(4));
    if colors {
        for (name, red, green, blue) in [
            ("red", 255, 0, 0),
            ("green", 0, 255, 0),
            ("blue", 0, 0, 255),
            ("white", 255, 255, 255),
        ] {
            screen.color(red, green, blue)?;
            say(&format!("The light should be {name}."))?;
            thread::sleep(Duration::from_secs(2));
        }
    }
    screen.clear()?;
    say("Now the screen should be empty.")
}

fn bus() -> Result<(), ZonkError> {
    let found: Vec<String> = Bus::default()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_that_isnt_one_says_so_in_plain_words() {
        assert_eq!(number("440"), Ok(440.0));
        let error = number("loud").unwrap_err();
        assert_eq!(
            error.message(),
            "I don't understand that. loud is not a number."
        );
        assert!(!error.message().contains("float"));
    }
}
