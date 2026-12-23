//! What Zonk and the strip helper say to each other.
//!
//! Zonk sends colors: the number of LEDs, then a red, a green and a blue byte for each. The helper
//! answers [`SHOWN`] once they are lit, or [`FAILED`], the length of a sentence and the sentence,
//! for the log.

use std::io::{self, ErrorKind, Read, Write};

use zonk_board::Rgb;

/// The colors are lit.
const SHOWN: u8 = 0;
/// They aren't, and a sentence says why.
const FAILED: u8 = 1;

/// Sends one set of colors, the first for the first LED.
pub(crate) fn send_colors(to: &mut impl Write, colors: &[Rgb]) -> io::Result<()> {
    let count = u8::try_from(colors.len()).map_err(|too_many| {
        io::Error::new(
            ErrorKind::InvalidInput,
            format!(
                "{} colors, and a strip has 255 LEDs at most: {too_many}",
                colors.len()
            ),
        )
    })?;
    let mut bytes = Vec::with_capacity(1 + 3 * colors.len());
    bytes.push(count);
    for color in colors {
        bytes.extend([color.red, color.green, color.blue]);
    }
    to.write_all(&bytes)?;
    to.flush()
}

/// Reads one set of colors. `None` if the other end hung up between two.
pub(crate) fn read_colors(from: &mut impl Read) -> io::Result<Option<Vec<Rgb>>> {
    let mut count = [0];
    match from.read_exact(&mut count) {
        Err(error) if error.kind() == ErrorKind::UnexpectedEof => return Ok(None),
        done => done?,
    }
    let [count] = count;
    let mut bytes = vec![0; 3 * usize::from(count)];
    from.read_exact(&mut bytes)?;
    let (colors, _) = bytes.as_chunks::<3>();
    Ok(Some(
        colors
            .iter()
            .map(|&[red, green, blue]| Rgb::new(red, green, blue))
            .collect(),
    ))
}

/// Answers a set of colors. A sentence is cut to 255 bytes, at the end of a character.
pub(crate) fn send_answer(to: &mut impl Write, answer: Result<(), &str>) -> io::Result<()> {
    match answer {
        Ok(()) => to.write_all(&[SHOWN])?,
        Err(sentence) => {
            let mut end = sentence.len().min(usize::from(u8::MAX));
            while !sentence.is_char_boundary(end) {
                end -= 1;
            }
            let cut = sentence.get(..end).unwrap_or_default();
            let length = u8::try_from(cut.len()).unwrap_or(u8::MAX);
            to.write_all(&[FAILED, length])?;
            to.write_all(cut.as_bytes())?;
        }
    }
    to.flush()
}

/// Reads the answer to a set of colors: whether they are lit, or why not.
pub(crate) fn read_answer(from: &mut impl Read) -> io::Result<Result<(), String>> {
    let mut kind = [0];
    from.read_exact(&mut kind)?;
    match kind {
        [SHOWN] => Ok(Ok(())),
        [FAILED] => {
            let mut length = [0];
            from.read_exact(&mut length)?;
            let [length] = length;
            let mut sentence = vec![0; usize::from(length)];
            from.read_exact(&mut sentence)?;
            Ok(Err(String::from_utf8_lossy(&sentence).into_owned()))
        }
        [other] => Err(io::Error::new(
            ErrorKind::InvalidData,
            format!("the strip helper answered {other}, which means nothing"),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORANGE: Rgb = Rgb::new(255, 128, 0);
    const SKY: Rgb = Rgb::new(0, 128, 255);

    #[test]
    fn colors_go_as_a_count_then_red_green_and_blue_for_each_led() {
        let mut sent = Vec::new();
        send_colors(&mut sent, &[ORANGE, SKY]).unwrap();
        assert_eq!(sent, [2, 255, 128, 0, 0, 128, 255]);
        let colors = read_colors(&mut sent.as_slice()).unwrap();
        assert_eq!(colors, Some(vec![ORANGE, SKY]));
    }

    #[test]
    fn no_colors_and_the_most_a_strip_can_have_both_go_through() {
        for count in [0, 255] {
            let colors = vec![SKY; count];
            let mut sent = Vec::new();
            send_colors(&mut sent, &colors).unwrap();
            assert_eq!(sent.len(), 1 + 3 * count);
            assert_eq!(read_colors(&mut sent.as_slice()).unwrap(), Some(colors));
        }
    }

    #[test]
    fn more_colors_than_a_count_can_say_are_refused_before_anything_is_sent() {
        let mut sent = Vec::new();
        let error = send_colors(&mut sent, &[SKY; 256]).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidInput);
        assert!(error.to_string().contains("256 colors"), "{error}");
        assert!(sent.is_empty());
    }

    #[test]
    fn hanging_up_between_two_sets_is_the_end_but_hanging_up_inside_one_is_an_error() {
        assert_eq!(read_colors(&mut [].as_slice()).unwrap(), None);
        for cut in [&[2_u8][..], &[2, 255, 128, 0, 0], &[1, 9, 9]] {
            let error = read_colors(&mut &cut[..]).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::UnexpectedEof, "{cut:?}");
        }
    }

    #[test]
    fn one_set_is_read_at_a_time_and_the_next_waits() {
        let mut sent = Vec::new();
        send_colors(&mut sent, &[ORANGE]).unwrap();
        send_colors(&mut sent, &[SKY, SKY]).unwrap();
        let mut from = sent.as_slice();
        assert_eq!(read_colors(&mut from).unwrap(), Some(vec![ORANGE]));
        assert_eq!(read_colors(&mut from).unwrap(), Some(vec![SKY, SKY]));
        assert_eq!(read_colors(&mut from).unwrap(), None);
    }

    #[test]
    fn an_answer_says_the_colors_are_lit_or_why_not() {
        let mut sent = Vec::new();
        send_answer(&mut sent, Ok(())).unwrap();
        send_answer(&mut sent, Err("no driver yet")).unwrap();
        assert_eq!(sent.get(..3), Some(&[SHOWN, FAILED, 13][..]));
        let mut from = sent.as_slice();
        assert_eq!(read_answer(&mut from).unwrap(), Ok(()));
        assert_eq!(read_answer(&mut from).unwrap(), Err("no driver yet".into()));
        assert!(from.is_empty());
    }

    #[test]
    fn a_long_sentence_is_cut_where_a_character_ends() {
        // Each é is two bytes, so 255 bytes would split one.
        let long = "é".repeat(200);
        let mut sent = Vec::new();
        send_answer(&mut sent, Err(&long)).unwrap();
        let said = read_answer(&mut sent.as_slice()).unwrap().unwrap_err();
        assert_eq!(said, "é".repeat(127));
    }

    #[test]
    fn an_answer_that_means_nothing_or_stops_short_is_an_error() {
        let error = read_answer(&mut [7_u8].as_slice()).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidData);
        assert!(error.to_string().contains("answered 7"), "{error}");
        for cut in [&[][..], &[FAILED], &[FAILED, 5, b'n', b'o']] {
            let error = read_answer(&mut &cut[..]).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::UnexpectedEof, "{cut:?}");
        }
    }
}
