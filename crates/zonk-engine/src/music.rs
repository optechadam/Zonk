//! Notes, tunes and Morse code, as lists of steps to play.

use crate::BlockError;

const LOWEST_NOTE: i32 = 48; // C3
const HIGHEST_NOTE: i32 = 96; // C7
const LONGEST_TUNE: f64 = 64.0;
const LONGEST_MORSE: usize = 200;
const LETTER_GAP: u8 = 3;
const WORD_GAP: u8 = 7;

/// One note of a tune.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TuneNote {
    /// The tone, or `None` for a rest.
    pub hz: Option<f64>,
    /// How long it lasts.
    pub beats: f64,
}

/// One part of some Morse code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MorseStep {
    /// Sound or light, rather than silence or dark.
    pub on: bool,
    /// How many dots long it is.
    pub units: u8,
}

/// The tone of a note such as `C4` or `F#5`. `None` if it isn't a note from C3 to C7.
pub fn note_hz(name: &str) -> Option<f64> {
    let mut letters = name.chars();
    let in_octave = match letters.next()?.to_ascii_uppercase() {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let rest = letters.as_str();
    let (sharp, octave) = match rest.strip_prefix('#') {
        Some(octave) => (1, octave),
        None => (0, rest),
    };
    let octave = octave
        .chars()
        .next()
        .filter(|_| octave.len() == 1)?
        .to_digit(10)?;
    let note = i32::try_from(octave).ok()? * 12 + 12 + in_octave + sharp;
    (LOWEST_NOTE..=HIGHEST_NOTE)
        .contains(&note)
        .then(|| 440.0 * 2_f64.powf(f64::from(note - 69) / 12.0))
}

/// Reads a tune such as `E4:1 R:0.5 C4:1.5`.
pub fn read_tune(name: &str, text: &str) -> Result<Vec<TuneNote>, BlockError> {
    let bad = |part: &str| BlockError::BadTune {
        name: name.to_owned(),
        detail: part.to_owned(),
    };
    let mut notes = Vec::new();
    let mut length = 0.0;
    for part in text.split_whitespace() {
        let (note, beats) = part.split_once(':').ok_or_else(|| bad(part))?;
        let beats = beats
            .parse()
            .ok()
            .filter(|beats: &f64| *beats > 0.0 && *beats <= LONGEST_TUNE)
            .ok_or_else(|| bad(part))?;
        let hz = if note == "R" {
            None
        } else {
            Some(note_hz(note).ok_or_else(|| bad(part))?)
        };
        length += beats;
        notes.push(TuneNote { hz, beats });
    }
    if length > LONGEST_TUNE {
        return Err(bad("too many beats"));
    }
    Ok(notes)
}

/// Reads dots, dashes, spaces and slashes. Ends with the gap between words, so it can repeat.
pub fn read_morse(text: &str) -> Result<Vec<MorseStep>, BlockError> {
    let mut steps = Vec::new();
    let mut gap = 0;
    for letter in text.chars().take(LONGEST_MORSE) {
        let (count, units) = match letter {
            '.' | '·' => (1, 1),
            '…' => (3, 1),
            '-' | '_' | '–' | '−' => (1, 3),
            '—' => (2, 3),
            '/' => {
                gap = WORD_GAP;
                continue;
            }
            space if space.is_whitespace() => {
                gap = gap.max(LETTER_GAP);
                continue;
            }
            other => {
                return Err(BlockError::BadMorse {
                    found: other.to_string(),
                });
            }
        };
        for _ in 0..count {
            if !steps.is_empty() {
                steps.push(MorseStep {
                    on: false,
                    units: gap,
                });
            }
            steps.push(MorseStep { on: true, units });
            gap = 1;
        }
    }
    if !steps.is_empty() {
        steps.push(MorseStep {
            on: false,
            units: WORD_GAP,
        });
    }
    Ok(steps)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Morse steps as text: `=` for each unit on, `.` for each unit off.
    fn drawn(text: &str) -> String {
        read_morse(text)
            .unwrap()
            .iter()
            .map(|step| if step.on { "=" } else { "." }.repeat(step.units.into()))
            .collect()
    }

    #[test]
    fn notes_have_the_right_tones() {
        for (name, hz) in [
            ("A4", 440.0),
            ("a5", 880.0),
            ("C4", 261.626),
            ("C#4", 277.183),
            ("C3", 130.813),
            ("C7", 2_093.005),
        ] {
            assert!((note_hz(name).unwrap() - hz).abs() < 0.001, "{name}");
        }
    }

    #[test]
    fn other_words_are_not_notes() {
        for name in [
            "", "C", "H4", "4", "B2", "C#7", "C44", "C4 ", "Cb4", "C##4", "Cé",
        ] {
            assert_eq!(note_hz(name), None, "{name}");
        }
    }

    #[test]
    fn a_tune_has_notes_and_rests() {
        assert_eq!(
            read_tune("verse", " A4:1  R:0.5 A5:1.5 "),
            Ok(vec![
                TuneNote {
                    hz: Some(440.0),
                    beats: 1.0
                },
                TuneNote {
                    hz: None,
                    beats: 0.5
                },
                TuneNote {
                    hz: Some(880.0),
                    beats: 1.5
                },
            ])
        );
        assert_eq!(read_tune("empty", ""), Ok(vec![]));
        assert!(read_tune("full", "A4:32 R:32").is_ok());
    }

    #[test]
    fn a_damaged_tune_names_the_part() {
        for part in [
            "A4", "X4:1", "A4:", "A4:0", "A4:-1", "A4:NaN", "A4:65", "r:1",
        ] {
            assert_eq!(
                read_tune("verse", &format!("C4:1 {part}")),
                Err(BlockError::BadTune {
                    name: "verse".into(),
                    detail: part.into()
                })
            );
        }
        assert!(read_tune("long", "A4:32 R:32 A4:0.5").is_err());
    }

    #[test]
    fn morse_code_gets_its_gaps() {
        assert_eq!(drawn("."), "=.......");
        assert_eq!(drawn(".-"), "=.===.......");
        assert_eq!(drawn(". ."), "=...=.......");
        assert_eq!(drawn("./."), "=.......=.......");
        assert_eq!(
            drawn(" .  /  . "),
            drawn("./."),
            "extra spaces change nothing"
        );
        assert_eq!(drawn(""), "");
        assert_eq!(drawn(" / "), "");
    }

    #[test]
    fn marks_that_devices_swap_in_still_work() {
        assert_eq!(drawn("… —"), drawn("... --"));
        assert_eq!(drawn("·_–"), drawn(".--"));
    }

    #[test]
    fn letters_are_not_morse_code() {
        assert_eq!(
            read_morse(".. S"),
            Err(BlockError::BadMorse { found: "S".into() })
        );
    }

    #[test]
    fn long_morse_code_is_cut_off() {
        assert_eq!(drawn(&".".repeat(500)), drawn(&".".repeat(200)));
    }
}
