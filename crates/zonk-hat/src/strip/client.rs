//! A strip, as the Zonk service sees it: colors sent to the helper.

use std::{os::unix::net::UnixStream, path::Path, time::Duration};

use zonk_board::{HardwareError, Rgb, Strip};

use super::message;

/// The longest the helper takes to answer. Lighting the most LEDs takes about 8 ms, and waiting
/// for another project's strip about a second.
const ANSWER: Duration = Duration::from_secs(3);

/// A strip lit by the helper. Dropping it hangs up, and the helper darkens it and lets it go.
#[derive(Debug)]
pub(crate) struct HelperStrip {
    stream: UnixStream,
    /// The socket it's plugged into, as printed on the board.
    socket: String,
    leds: u8,
    /// How many LEDs from the first may be lit. Every LED past them is dark.
    lit: usize,
}

impl HelperStrip {
    /// Connects to the helper at this path and darkens the whole strip, so anything wrong shows as
    /// the project starts and not at its first color, and no LED is left lit from before.
    pub(crate) fn connect(path: &Path, socket: &str, leds: u8) -> Result<Self, HardwareError> {
        let unavailable = |detail: String| HardwareError::StripUnavailable {
            socket: socket.into(),
            detail,
        };
        let stream = UnixStream::connect(path).map_err(|error| {
            unavailable(format!(
                "the strip helper isn't listening at {}: {error}",
                path.display()
            ))
        })?;
        stream
            .set_read_timeout(Some(ANSWER))
            .and_then(|()| stream.set_write_timeout(Some(ANSWER)))
            .map_err(|error| unavailable(error.to_string()))?;
        let mut strip = Self {
            stream,
            socket: socket.into(),
            leds,
            lit: 0,
        };
        strip.send(&vec![Rgb::OFF; usize::from(leds)])?;
        Ok(strip)
    }

    fn unavailable(&self, detail: String) -> HardwareError {
        HardwareError::StripUnavailable {
            socket: self.socket.clone(),
            detail,
        }
    }

    fn send(&mut self, colors: &[Rgb]) -> Result<(), HardwareError> {
        let answer = message::send_colors(&mut self.stream, colors)
            .and_then(|()| message::read_answer(&mut self.stream));
        match answer {
            Ok(Ok(())) => Ok(()),
            Ok(Err(sentence)) => Err(self.unavailable(sentence)),
            Err(error) => Err(self.unavailable(format!("the strip helper: {error}"))),
        }
    }
}

impl Strip for HelperStrip {
    fn show(&mut self, colors: &[Rgb]) -> Result<(), HardwareError> {
        if colors.len() > usize::from(self.leds) {
            return Err(self.unavailable(format!(
                "{} colors for {} LEDs",
                colors.len(),
                self.leds
            )));
        }
        // Only as far as the last LED lit now or before, which darkens any past the list. The
        // rest are dark already, and a long strip takes a while to send in full.
        let now = colors
            .iter()
            .rposition(|color| *color != Rgb::OFF)
            .map_or(0, |last| last + 1);
        let mut reach = vec![Rgb::OFF; now.max(self.lit)];
        for (led, color) in reach.iter_mut().zip(colors) {
            *led = *color;
        }
        self.send(&reach)?;
        self.lit = now;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::{os::unix::net::UnixListener, thread};

    use tempfile::TempDir;

    use super::*;
    use crate::strip::helper::tests::{Told, helper};

    const SKY: Rgb = Rgb::new(0, 128, 255);

    fn detail(error: HardwareError) -> String {
        match error {
            HardwareError::StripUnavailable { socket, detail } => {
                assert_eq!(socket, "PWM");
                detail
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_strip_starts_all_dark_then_each_show_reaches_as_far_as_any_led_lit_now_or_before() {
        let lights = Told::default();
        let (_folder, path, _helper) = helper(lights.clone(), Duration::from_secs(1));
        let mut strip = HelperStrip::connect(&path, "PWM", 4).unwrap();
        strip.show(&[SKY]).unwrap();
        strip.show(&[SKY, Rgb::OFF, SKY, Rgb::OFF]).unwrap();
        // LED 2 was lit, so it is darkened, but LED 3 never was.
        strip.show(&[SKY]).unwrap();
        strip.show(&[]).unwrap();
        strip.show(&[Rgb::OFF; 4]).unwrap();
        drop(strip);
        lights.wait_for("let go");
        assert_eq!(
            lights.said(),
            [
                "show [0 0 0, 0 0 0, 0 0 0, 0 0 0]",
                "show [0 128 255]",
                "show [0 128 255, 0 0 0, 0 128 255]",
                "show [0 128 255, 0 0 0, 0 0 0]",
                "show [0 0 0]",
                "show []",
                "let go",
            ]
        );
    }

    #[test]
    fn a_long_strip_is_only_sent_as_far_as_its_lit_leds() {
        let lights = Told::default();
        let (_folder, path, _helper) = helper(lights.clone(), Duration::from_secs(1));
        let mut strip = HelperStrip::connect(&path, "PWM", 255).unwrap();
        let mut colors = vec![Rgb::OFF; 255];
        if let Some(third) = colors.get_mut(2) {
            *third = SKY;
        }
        strip.show(&colors).unwrap();
        let said = lights.said();
        assert_eq!(said.len(), 2);
        assert_eq!(
            said.last().map(String::as_str),
            Some("show [0 0 0, 0 0 0, 0 128 255]")
        );
    }

    #[test]
    fn a_show_that_fails_still_darkens_what_was_lit_the_next_time() {
        let lights = Told::default();
        let (_folder, path, _helper) = helper(lights.clone(), Duration::from_secs(1));
        let mut strip = HelperStrip::connect(&path, "PWM", 3).unwrap();
        strip.show(&[SKY, SKY]).unwrap();
        assert!(strip.show(&[SKY; 4]).is_err(), "more colors than LEDs");
        strip.show(&[]).unwrap();
        assert_eq!(
            lights.said().last().map(String::as_str),
            Some("show [0 0 0, 0 0 0]")
        );
    }

    #[test]
    fn more_colors_than_leds_are_refused_without_reaching_the_helper() {
        let lights = Told::default();
        let (_folder, path, _helper) = helper(lights.clone(), Duration::from_secs(1));
        let mut strip = HelperStrip::connect(&path, "PWM", 2).unwrap();
        let error = strip.show(&[SKY; 3]).unwrap_err();
        assert_eq!(detail(error), "3 colors for 2 LEDs");
        assert_eq!(lights.said(), ["show [0 0 0, 0 0 0]"]);
    }

    #[test]
    fn without_the_helper_the_strip_says_where_it_looked() {
        let folder = TempDir::new().unwrap();
        let path = folder.path().join("socket");
        let error = HelperStrip::connect(&path, "PWM", 20).unwrap_err();
        let detail = detail(error);
        assert!(
            detail.starts_with("the strip helper isn't listening at "),
            "{detail}"
        );
        assert!(detail.contains(&path.display().to_string()), "{detail}");
    }

    #[test]
    fn a_strip_the_helper_can_t_light_fails_as_the_project_starts_saying_why() {
        let lights = Told {
            failing: Some("no driver yet"),
            ..Told::default()
        };
        let (_folder, path, _helper) = helper(lights, Duration::from_secs(1));
        let error = HelperStrip::connect(&path, "PWM", 20).unwrap_err();
        assert_eq!(detail(error), "no driver yet");
    }

    #[test]
    fn a_helper_that_hangs_up_or_says_nothing_makes_the_strip_fail() {
        let folder = TempDir::new().unwrap();
        let path = folder.path().join("socket");
        let listener = UnixListener::bind(&path).unwrap();
        thread::spawn(move || {
            // Answers the first colors, then hangs up.
            let (mut stream, _) = listener.accept().unwrap();
            message::read_colors(&mut stream).unwrap();
            message::send_answer(&mut stream, Ok(())).unwrap();
        });
        let mut strip = HelperStrip::connect(&path, "PWM", 1).unwrap();
        let detail = detail(strip.show(&[SKY]).unwrap_err());
        assert!(detail.starts_with("the strip helper: "), "{detail}");
    }
}
