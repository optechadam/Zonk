//! `zonk test`: checks each kind of hardware while a person watches and listens.

use std::{
    str::FromStr,
    thread,
    time::{Duration, Instant},
};

use zonk_board::{
    Board, InputSettings, Output, Place, Pull, Rgb, ScreenSettings, SocketId, Tone, Wire,
};
use zonk_errors::{CommandError, Problem, ZonkError};
use zonk_hat::{Bus, DistanceFilter, Echo, Garbled, Hat, Heard};

use crate::{
    logging::{self, Notes},
    say,
};

const USAGE: &str = "Try: zonk test light D16, button D16, tone D5 440, song D5, distance D22, \
                     analog A0, air D5, servo PWM, strip PWM 20, screen, color screen or bus";
/// Where `zonk test servo` sends the arm, and what to see.
const SWEEP: [(f64, &str); 5] = [
    (90.0, "the middle"),
    (0.0, "one end"),
    (180.0, "the other end"),
    (45.0, "a quarter of the way round"),
    (90.0, "the middle again"),
];
/// How many times `zonk test light` blinks, and how long each half of a blink lasts: slow
/// enough to count by eye.
const BLINKS: u32 = 5;
const BLINK_HALF: Duration = Duration::from_millis(400);
/// How long `zonk test button` listens, time for a few presses, and how often it looks: much
/// more often than a finger can press.
const LISTEN_FOR: Duration = Duration::from_secs(20);
const LOOK_EVERY: Duration = Duration::from_millis(5);
/// How long `zonk test strip` lights each LED on its own, and each color on all of them.
const EACH_LED: Duration = Duration::from_millis(250);
const EACH_COLOR: Duration = Duration::from_secs(1);
/// Dim, so a long strip doesn't ask the socket for more power than it has, and easy on the eyes.
const STRIP_COLORS: [(Rgb, &str); 4] = [
    (Rgb::new(48, 48, 48), "white"),
    (Rgb::new(64, 0, 0), "red"),
    (Rgb::new(0, 64, 0), "green"),
    (Rgb::new(0, 0, 64), "blue"),
];
/// How long the servo holds each place, to see where the arm went.
const HOLD_EACH: Duration = Duration::from_secs(2);
/// How long `zonk test tone` sounds before it is stopped and timed.
const TONE_FOR: Duration = Duration::from_secs(1);
/// `zonk test analog` reads this many times, this far apart: ten seconds in all.
const LEVEL_READS: u32 = 40;
const BETWEEN_READS: Duration = Duration::from_millis(250);
/// How long the screen shows its text, and then each color, before the next.
const TEXT_FOR: Duration = Duration::from_secs(4);
const COLOR_FOR: Duration = Duration::from_secs(2);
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
    // What the board warns about is the point of a check, so it is shown, on standard error.
    logging::set_up(Notes::Warnings);
    match words {
        ["light", socket] => light(socket),
        ["button", socket] => button(socket),
        ["tone", socket, hz] => tone(socket, number(hz)?),
        ["song", socket] => song(socket),
        ["distance", socket] => distance(socket),
        ["analog", socket] => analog(socket),
        ["air", socket] => air(socket),
        ["servo", socket] => servo(socket),
        ["strip", socket, leds] => strip(socket, leds),
        ["screen"] => screen(false),
        ["color", "screen"] => screen(true),
        ["bus"] => bus(),
        _ => Err(ZonkError::from(CommandError::BadCommand {
            hint: USAGE.into(),
        })),
    }
}

fn number(text: &str) -> Result<f64, ZonkError> {
    f64::from_str(text).map_err(|_not_a_number| {
        ZonkError::from(CommandError::BadCommand {
            hint: format!("{text} is not a number."),
        })
    })
}

fn light(socket: &str) -> Result<(), ZonkError> {
    let mut light = Hat::open()?.output(&Place::new(socket.parse()?, Wire::First))?;
    say(&format!("The light on {socket} blinks {BLINKS} times."))?;
    for _ in 0..BLINKS {
        blink(light.as_mut())?;
    }
    say("Done. The light should be off.")
}

fn blink(light: &mut dyn Output) -> Result<(), ZonkError> {
    for on in [true, false] {
        light.set(on)?;
        thread::sleep(BLINK_HALF);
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
        "Pressed now: {pressed}. Press the button on {socket}; you have {} seconds.",
        LISTEN_FOR.as_secs()
    ))?;
    let end = Instant::now() + LISTEN_FOR;
    let mut presses = 0_u32;
    while Instant::now() < end {
        thread::sleep(LOOK_EVERY);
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
        "The servo on {socket} turns to {} places, {} seconds each.",
        SWEEP.len(),
        HOLD_EACH.as_secs()
    ))?;
    for (degrees, where_to) in SWEEP {
        say(&format!("  {degrees:.0} degrees: {where_to}"))?;
        servo.turn(degrees)?;
        thread::sleep(HOLD_EACH);
    }
    servo.relax()?;
    say("Done. The arm should turn by hand now.")
}

/// Lights each LED on its own, from the first, then all of them in each color. Goes through the
/// strip helper, as a project does, so it needs root or the zonk group.
fn strip(socket: &str, leds: &str) -> Result<(), ZonkError> {
    let leds: u8 = leds.parse().map_err(|_not_a_count| {
        ZonkError::from(CommandError::BadCommand {
            hint: format!("{leds} is not a number of LEDs from 1 to 255."),
        })
    })?;
    let mut strip = Hat::open()?.strip(&Place::new(socket.parse()?, Wire::First), leds)?;
    say(&format!(
        "Each LED on {socket} lights white on its own, from LED 0 to LED {}. Then all of them \
         turn red, green and blue, a second each.",
        leds.saturating_sub(1)
    ))?;
    let [(white, _), colors @ ..] = STRIP_COLORS;
    for led in 0..leds {
        let mut lit = vec![Rgb::OFF; usize::from(led)];
        lit.push(white);
        strip.show(&lit)?;
        thread::sleep(EACH_LED);
    }
    for (color, name) in colors {
        say(&format!("  all {name}"))?;
        strip.show(&vec![color; usize::from(leds)])?;
        thread::sleep(EACH_COLOR);
    }
    strip.show(&[])?;
    say("Done. The LEDs should be dark.")
}

fn buzzer(socket: &str) -> Result<Box<dyn Tone>, ZonkError> {
    Ok(Hat::open()?.tone(&Place::new(socket.parse()?, Wire::First))?)
}

fn tone(socket: &str, hz: f64) -> Result<(), ZonkError> {
    let mut buzzer = buzzer(socket)?;
    buzzer.start(hz)?;
    thread::sleep(TONE_FOR);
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
    for _ in 0..LEVEL_READS {
        thread::sleep(BETWEEN_READS);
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
    thread::sleep(TEXT_FOR);
    if colors {
        for (name, red, green, blue) in [
            ("red", 255, 0, 0),
            ("green", 0, 255, 0),
            ("blue", 0, 0, 255),
            ("white", 255, 255, 255),
        ] {
            screen.color(red, green, blue)?;
            say(&format!("The light should be {name}."))?;
            thread::sleep(COLOR_FOR);
        }
    }
    screen.clear()?;
    say("Now the screen should be empty.")
}

fn bus() -> Result<(), ZonkError> {
    let found: Vec<String> = Bus::default()
        .scan()?
        .iter()
        .map(|address| address.to_string())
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
