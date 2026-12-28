//! `zonk test`: checks each kind of hardware while a person watches and listens.

use std::{
    str::FromStr,
    thread,
    time::{Duration, Instant},
};

use zonk_board::{
    Board, InputSettings, Output, Place, Pull, Rgb, ScreenSettings, SocketId, Tone, Wire,
};
use zonk_errors::{CommandError, Problem, ZonkError, words};
use zonk_hat::{Bus, DistanceFilter, Echo, Garbled, Hat, Heard};

use crate::{
    logging::{self, Notes},
    say,
};

const USAGE: &str = "Try: zonk test light D16, button D16, tone D5 440, song D5, distance D22, \
                     analog A0, air D5, servo PWM, dim PWM, strip PWM 20, screen, color screen or \
                     bus";
/// Where `zonk test servo` sends the arm, and what to see.
const SWEEP: [(f64, &str); 5] = [
    (90.0, "the middle"),
    (0.0, "one end"),
    (180.0, "the other end"),
    (45.0, "a quarter of the way round"),
    (90.0, "the middle again"),
];
/// How much of the time `zonk test dim` keeps the light on, and what to see.
const BRIGHTNESSES: [(f64, &str); 4] = [
    (10.0, "dim"),
    (50.0, "brighter"),
    (100.0, "as bright as it gets"),
    (0.0, "off"),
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
/// How long the servo holds each place, to see where the arm went, and a dimmed light each
/// brightness.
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
        ["dim", socket] => dim(socket),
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
    say(&words::test_light(socket, BLINKS))?;
    for _ in 0..BLINKS {
        blink(light.as_mut())?;
    }
    say(words::TEST_LIGHT_DONE)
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
    say(&words::test_button(pressed, socket, LISTEN_FOR.as_secs()))?;
    let end = Instant::now() + LISTEN_FOR;
    let mut presses = 0_u32;
    while Instant::now() < end {
        thread::sleep(LOOK_EVERY);
        let now = button.is_on()?;
        if now != pressed {
            pressed = now;
            presses = presses.saturating_add(u32::from(pressed));
            say(if pressed {
                words::TEST_PRESSED
            } else {
                words::TEST_LET_GO
            })?;
        }
    }
    say(&words::test_presses(presses))
}

fn servo(socket: &str) -> Result<(), ZonkError> {
    let mut servo = Hat::open()?.servo(&Place::new(socket.parse()?, Wire::First))?;
    say(&words::test_servo(socket, SWEEP.len(), HOLD_EACH.as_secs()))?;
    for (degrees, where_to) in SWEEP {
        say(&words::test_servo_place(degrees, where_to))?;
        servo.turn(degrees)?;
        thread::sleep(HOLD_EACH);
    }
    servo.relax()?;
    say(words::TEST_SERVO_DONE)
}

/// Dims a light on the PWM socket. It should never flicker.
fn dim(socket: &str) -> Result<(), ZonkError> {
    let mut light = Hat::open()?.dimmer(&Place::new(socket.parse()?, Wire::First))?;
    let seconds = HOLD_EACH.as_secs();
    say(&words::test_dim(socket, BRIGHTNESSES.len(), seconds))?;
    for (percent, look) in BRIGHTNESSES {
        say(&words::test_dim_step(percent, look))?;
        light.dim(percent)?;
        thread::sleep(HOLD_EACH);
    }
    say(words::TEST_LIGHT_DONE)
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
    say(&words::test_strip(socket, leds.saturating_sub(1)))?;
    say(words::TEST_STRIP_THEN)?;
    let [(white, _), colors @ ..] = STRIP_COLORS;
    for led in 0..leds {
        let mut lit = vec![Rgb::OFF; usize::from(led)];
        lit.push(white);
        strip.show(&lit)?;
        thread::sleep(EACH_LED);
    }
    for (color, name) in colors {
        say(&words::test_strip_color(name))?;
        strip.show(&vec![color; usize::from(leds)])?;
        thread::sleep(EACH_COLOR);
    }
    strip.show(&[])?;
    say(words::TEST_STRIP_DONE)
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
    say(&words::test_silent(asked.elapsed().as_micros()))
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
    say(words::TEST_SONG_DONE)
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
                Ok(Some(cm)) => words::test_distance(cm),
                Ok(None) => words::TEST_WAITING.into(),
                Err(error) => words::test_no_distance(&error.message()),
            })?;
        }
        thread::sleep(BETWEEN_PINGS);
    }
    say(&words::test_pings(PINGS, no_answer, late))
}

/// Reads a sensor the way a project does, in the background, for ten seconds.
fn analog(socket: &str) -> Result<(), ZonkError> {
    let hat = Hat::open()?;
    let mut sensor = hat.analog(&Place::new(socket.parse()?, Wire::First))?;
    say(words::TEST_ANALOG)?;
    for _ in 0..LEVEL_READS {
        thread::sleep(BETWEEN_READS);
        match sensor.latest()? {
            Some(level) => say(&words::test_level(level))?,
            None => say(words::TEST_NO_READING)?,
        }
    }
    Ok(())
}

/// Asks a temperature and humidity sensor for a reading every two seconds, and says how each went.
fn air(socket: &str) -> Result<(), ZonkError> {
    let mut sensor = Hat::open()?.dht(socket)?;
    say(words::TEST_AIR)?;
    let mut good = 0_u32;
    for _ in 0..AIR_TRIES {
        thread::sleep(BETWEEN_TRIES);
        let Heard { edges, missed, air } = sensor.ask()?;
        say(&match air {
            Ok(air) => {
                good = good.saturating_add(1);
                words::test_air(air.celsius, air.humidity, edges, missed)
            }
            Err(Garbled::TooFewBits(bits)) => words::test_air_cut_short(bits, edges, missed),
            Err(Garbled::Checksum) => words::test_air_bad_check(edges, missed),
            Err(Garbled::OutOfRange) => words::test_air_out_of_range(edges, missed),
        })?;
    }
    say(&words::test_air_tries(AIR_TRIES, good))
}

/// Shows text on a screen on I2C, and with `colors`, changes its light.
fn screen(colors: bool) -> Result<(), ZonkError> {
    let hat = Hat::open()?;
    let settings = ScreenSettings { backlight: colors };
    let mut screen = hat.screen(&Place::new(SocketId::I2C, Wire::First), settings)?;
    screen.show(1, "Hello from Zonk")?;
    screen.show(2, "Line 2: 21°C")?;
    say(words::TEST_SCREEN_TEXT)?;
    thread::sleep(TEXT_FOR);
    if colors {
        for (name, red, green, blue) in [
            ("red", 255, 0, 0),
            ("green", 0, 255, 0),
            ("blue", 0, 0, 255),
            ("white", 255, 255, 255),
        ] {
            screen.color(red, green, blue)?;
            say(&words::test_screen_light(name))?;
            thread::sleep(COLOR_FOR);
        }
    }
    screen.clear()?;
    say(words::TEST_SCREEN_EMPTY)
}

fn bus() -> Result<(), ZonkError> {
    let found: Vec<String> = Bus::default()
        .scan()?
        .iter()
        .map(|address| address.to_string())
        .collect();
    say(&words::test_bus(&found))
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
