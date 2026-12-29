//! The pages and everything they load, built into the program.

use std::{collections::BTreeMap, sync::LazyLock};

use axum::{
    Router,
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use sha2::{Digest, Sha256};

const HTML: &str = "text/html; charset=utf-8";
const CSS: &str = "text/css; charset=utf-8";
const SCRIPT: &str = "text/javascript; charset=utf-8";
const FONT: &str = "font/woff2";
const SVG: &str = "image/svg+xml";
const SOUND: &str = "audio/mpeg";
const CURSOR: &str = "image/x-icon";

/// One file: its address, what it is and what is in it.
type File = (&'static str, &'static str, &'static [u8]);

macro_rules! files {
    ($($address:literal, $kind:expr, $path:literal;)*) => {
        &[$(($address, $kind, include_bytes!(concat!("../../../", $path)))),*]
    };
}

const FILES: &[File] = files! {
    "/", HTML, "web/editor/index.html";
    "/status", HTML, "web/editor/status.html";
    "/lessons", HTML, "web/editor/lessons.html";
    "/editor/editor.css", CSS, "web/editor/editor.css";
    "/editor/api.js", SCRIPT, "web/editor/api.js";
    "/editor/blockly-core.js", SCRIPT, "web/editor/blockly-core.js";
    "/editor/fields.js", SCRIPT, "web/editor/fields.js";
    "/editor/live.js", SCRIPT, "web/editor/live.js";
    "/editor/main.js", SCRIPT, "web/editor/main.js";
    "/editor/morse.js", SCRIPT, "web/editor/morse.js";
    "/editor/opening.js", SCRIPT, "web/editor/opening.js";
    "/editor/page.js", SCRIPT, "web/editor/page.js";
    "/editor/panels.js", SCRIPT, "web/editor/panels.js";
    "/editor/project-list.js", SCRIPT, "web/editor/project-list.js";
    "/editor/saving.js", SCRIPT, "web/editor/saving.js";
    "/editor/state.js", SCRIPT, "web/editor/state.js";
    "/editor/status.js", SCRIPT, "web/editor/status.js";
    "/editor/tunes.js", SCRIPT, "web/editor/tunes.js";
    "/editor/types.js", SCRIPT, "web/editor/types.js";
    "/editor/type-list.js", SCRIPT, "web/editor/type-list.js";
    "/editor/upgrade.js", SCRIPT, "web/editor/upgrade.js";
    "/editor/log.js", SCRIPT, "web/editor/log.js";
    "/editor/console.js", SCRIPT, "web/editor/console.js";
    "/editor/debugger.js", SCRIPT, "web/editor/debugger.js";
    "/editor/side.js", SCRIPT, "web/editor/side.js";
    "/editor/resize.js", SCRIPT, "web/editor/resize.js";
    "/editor/kept.js", SCRIPT, "web/editor/kept.js";
    "/editor/lessons.js", SCRIPT, "web/editor/lessons.js";
    "/editor/lessons-page.js", SCRIPT, "web/editor/lessons-page.js";
    "/editor/pointer.js", SCRIPT, "web/editor/pointer.js";
    "/editor/functions.js", SCRIPT, "web/editor/functions.js";
    "/editor/grow.js", SCRIPT, "web/editor/grow.js";
    "/editor/switch.js", SCRIPT, "web/editor/switch.js";
    "/editor/lists.js", SCRIPT, "web/editor/lists.js";
    "/editor/workspace.js", SCRIPT, "web/editor/workspace.js";
    "/brand/tokens.css", CSS, "brand/tokens.css";
    "/brand/zonk.css", CSS, "brand/zonk.css";
    "/brand/blockly-theme.js", SCRIPT, "brand/blockly-theme.js";
    "/brand/fonts/Rubik.woff2", FONT, "brand/fonts/Rubik.woff2";
    "/brand/fonts/Rubik-Italic.woff2", FONT, "brand/fonts/Rubik-Italic.woff2";
    "/brand/fonts/AtkinsonHyperlegibleNext.woff2", FONT, "brand/fonts/AtkinsonHyperlegibleNext.woff2";
    "/brand/fonts/AtkinsonHyperlegibleMono.woff2", FONT, "brand/fonts/AtkinsonHyperlegibleMono.woff2";
    "/brand/favicon.svg", SVG, "brand/icons/favicon.svg";
    "/brand/zonk-logo.svg", SVG, "brand/logo/zonk-logo.svg";
    "/brand/icons/drawers/events.svg", SVG, "brand/icons/drawers/events.svg";
    "/brand/icons/drawers/control.svg", SVG, "brand/icons/drawers/control.svg";
    "/brand/icons/drawers/lights.svg", SVG, "brand/icons/drawers/lights.svg";
    "/brand/icons/drawers/sound.svg", SVG, "brand/icons/drawers/sound.svg";
    "/brand/icons/drawers/sensors.svg", SVG, "brand/icons/drawers/sensors.svg";
    "/brand/icons/drawers/motion.svg", SVG, "brand/icons/drawers/motion.svg";
    "/brand/icons/drawers/screen.svg", SVG, "brand/icons/drawers/screen.svg";
    "/brand/icons/drawers/math.svg", SVG, "brand/icons/drawers/math.svg";
    "/brand/icons/drawers/logic.svg", SVG, "brand/icons/drawers/logic.svg";
    "/brand/icons/drawers/variables.svg", SVG, "brand/icons/drawers/variables.svg";
    "/brand/icons/drawers/lists.svg", SVG, "brand/icons/drawers/lists.svg";
    "/brand/icons/drawers/functions.svg", SVG, "brand/icons/drawers/functions.svg";
    "/brand/icons/parts/button.svg", SVG, "brand/icons/parts/button.svg";
    "/brand/icons/parts/led.svg", SVG, "brand/icons/parts/led.svg";
    "/brand/icons/parts/buzzer.svg", SVG, "brand/icons/parts/buzzer.svg";
    "/brand/icons/parts/distance.svg", SVG, "brand/icons/parts/distance.svg";
    "/brand/icons/parts/knob.svg", SVG, "brand/icons/parts/knob.svg";
    "/brand/icons/parts/light.svg", SVG, "brand/icons/parts/light.svg";
    "/brand/icons/parts/moisture.svg", SVG, "brand/icons/parts/moisture.svg";
    "/brand/icons/parts/motion.svg", SVG, "brand/icons/parts/motion.svg";
    "/brand/icons/parts/sound.svg", SVG, "brand/icons/parts/sound.svg";
    "/brand/icons/parts/touch.svg", SVG, "brand/icons/parts/touch.svg";
    "/brand/icons/parts/temperature.svg", SVG, "brand/icons/parts/temperature.svg";
    "/brand/icons/parts/relay.svg", SVG, "brand/icons/parts/relay.svg";
    "/brand/icons/parts/servo.svg", SVG, "brand/icons/parts/servo.svg";
    "/brand/icons/parts/strip.svg", SVG, "brand/icons/parts/strip.svg";
    "/brand/icons/parts/lcd.svg", SVG, "brand/icons/parts/lcd.svg";
    "/brand/icons/parts/color_lcd.svg", SVG, "brand/icons/parts/color_lcd.svg";
    "/brand/icons/parts/digital.svg", SVG, "brand/icons/parts/digital.svg";
    "/brand/icons/parts/analog.svg", SVG, "brand/icons/parts/analog.svg";
    "/brand/zonk-runner.svg", SVG, "brand/mascot/zonk-runner.svg";
    "/brand/zonk-runner-on-dark.svg", SVG, "brand/mascot/zonk-runner-on-dark.svg";
    "/blockly/blockly_compressed.js", SCRIPT, "web/vendor/blockly/blockly_compressed.js";
    "/blockly/en.js", SCRIPT, "web/vendor/blockly/en.js";
    "/blockly/media/click.mp3", SOUND, "web/vendor/blockly/media/click.mp3";
    "/blockly/media/delete.mp3", SOUND, "web/vendor/blockly/media/delete.mp3";
    "/blockly/media/disconnect.mp3", SOUND, "web/vendor/blockly/media/disconnect.mp3";
    "/blockly/media/drop.mp3", SOUND, "web/vendor/blockly/media/drop.mp3";
    "/blockly/media/delete-icon.svg", SVG, "web/vendor/blockly/media/delete-icon.svg";
    "/blockly/media/foldout-icon.svg", SVG, "web/vendor/blockly/media/foldout-icon.svg";
    "/blockly/media/resize-handle.svg", SVG, "web/vendor/blockly/media/resize-handle.svg";
    "/blockly/media/sprites.svg", SVG, "web/vendor/blockly/media/sprites.svg";
    "/blockly/media/handclosed.cur", CURSOR, "web/vendor/blockly/media/handclosed.cur";
    "/blockly/media/handdelete.cur", CURSOR, "web/vendor/blockly/media/handdelete.cur";
};

/// A short mark for each file that changes when the file does.
static TAGS: LazyLock<BTreeMap<&str, HeaderValue>> = LazyLock::new(|| {
    let tags = FILES.iter().filter_map(|(address, _, content)| {
        let mark: String = Sha256::digest(content)
            .iter()
            .take(8)
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let tag = HeaderValue::from_str(&format!("\"{mark}\"")).ok()?;
        Some((*address, tag))
    });
    tags.collect()
});

static POLICY: LazyLock<HeaderValue> = LazyLock::new(|| {
    let page = include_str!("../../../web/editor/index.html");
    let map = page.split_once("<script type=\"importmap\">");
    let map = map.and_then(|(_, rest)| rest.split_once("</script>"));
    let map = map.map_or("", |(map, _)| map);
    let policy = format!(
        "default-src 'none'; script-src 'self' 'sha256-{}'; style-src 'self' 'unsafe-inline'; \
         img-src 'self' data:; font-src 'self'; media-src 'self'; connect-src 'self'; \
         base-uri 'none'; form-action 'self'; frame-ancestors 'none'",
        base64(&Sha256::digest(map.as_bytes()))
    );
    HeaderValue::from_str(&policy).unwrap_or(HeaderValue::from_static("default-src 'none'"))
});

/// What pages may load: only files from this Pi, plus the one import map written in the page.
pub(crate) fn policy() -> HeaderValue {
    POLICY.clone()
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for part in bytes.chunks(3) {
        let bits = part
            .iter()
            .fold(0_u32, |bits, byte| bits << 8 | u32::from(*byte));
        let bits = bits << (8 * (3_usize.saturating_sub(part.len())));
        for place in 0..4 {
            let letter = LETTERS.get((bits >> (18 - 6 * place) & 63) as usize);
            let used = place <= part.len();
            text.push(
                letter
                    .filter(|_| used)
                    .map_or('=', |letter| char::from(*letter)),
            );
        }
    }
    text
}

pub(crate) fn routes<S: Clone + Send + Sync + 'static>() -> Router<S> {
    FILES.iter().fold(Router::new(), |router, file| {
        router.route(
            file.0,
            get(move |headers: HeaderMap| async move { send(file, &headers) }),
        )
    })
}

/// Sends a file, or only says that the browser's copy is still good.
fn send((address, kind, content): &File, headers: &HeaderMap) -> Response {
    let tag = TAGS.get(address).cloned();
    let known = headers.get(header::IF_NONE_MATCH);
    let mut response = if tag.is_some() && known == tag.as_ref() {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        ([(header::CONTENT_TYPE, *kind)], *content).into_response()
    };
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    headers.extend(tag.map(|tag| (header::ETAG, tag)));
    response
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use super::*;

    /// The number a page script exports under this name, as `export const NAME = 40;`.
    fn exported_number(script: &str, name: &str) -> Option<usize> {
        let start = format!("export const {name} = ");
        let line = script.lines().find_map(|line| line.strip_prefix(&start))?;
        line.strip_suffix(';')?.parse().ok()
    }

    #[test]
    fn the_pages_longest_project_name_is_the_stores() {
        let page = include_str!("../../../web/editor/page.js");
        assert_eq!(
            exported_number(page, "LONGEST_NAME"),
            Some(zonk_store::LONGEST_NAME)
        );
        // The check reads only the line it means.
        assert_eq!(exported_number("export const A = 7;\n", "A"), Some(7));
        assert_eq!(exported_number("export const A = 7;\n", "B"), None);
        assert_eq!(exported_number("export const A = seven;\n", "A"), None);
        assert_eq!(exported_number("const A = 7;\n", "A"), None);
    }

    /// The editor's running state is tried on its own, so it can't reach for the page.
    #[test]
    fn the_running_state_touches_no_page() {
        let script = include_str!("../../../web/editor/state.js");
        for word in ["document", "window", "Blockly", "globalThis"] {
            assert!(!script.contains(word), "state.js mentions {word}");
        }
        let served = FILES.iter().any(|(address, _, content)| {
            *address == "/editor/state.js" && *content == script.as_bytes()
        });
        assert!(served, "state.js isn't served");
    }

    #[test]
    fn every_file_of_the_editor_is_served() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for folder in [
            "web/editor",
            "web/vendor/blockly/media",
            "brand/icons/drawers",
            "brand/icons/parts",
        ] {
            for file in fs::read_dir(root.join(folder)).unwrap() {
                let content = fs::read(file.as_ref().unwrap().path()).unwrap();
                let served = FILES.iter().any(|(_, _, found)| *found == content);
                assert!(served, "{:?} isn't served", file.unwrap().path());
            }
        }
    }

    /// Checks that an icon is served as it is in `brand/icons/`, drawn on a 24 grid in one color.
    fn served_icon(path: &str) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let address = format!("/brand/icons/{path}.svg");
        let served = FILES.iter().find(|(found, _, _)| *found == address);
        let (_, kind, content) = served.unwrap_or_else(|| panic!("{address} isn't served"));
        assert_eq!(*kind, SVG);
        let file = root.join(format!("brand/icons/{path}.svg"));
        assert_eq!(fs::read(&file).unwrap(), *content);
        let text = std::str::from_utf8(content).unwrap();
        assert!(text.contains(r#"viewBox="0 0 24 24""#), "{path}");
        // Night only, so it can be used as it is, or as a mask in any color.
        let colors: Vec<String> = text
            .split('#')
            .skip(1)
            .map(|rest| rest.chars().take(6).collect())
            .collect();
        assert!(
            !colors.is_empty() && colors.iter().all(|color| *color == "14161F"),
            "{path}: {colors:?}"
        );
    }

    #[test]
    fn every_drawer_has_an_icon_in_one_color_on_a_24_grid() {
        for drawer in zonk_engine::Drawer::ALL {
            served_icon(&format!("drawers/{}", drawer.id()));
        }
        let drawers = FILES
            .iter()
            .filter(|(address, _, _)| address.starts_with("/brand/icons/drawers/"));
        assert_eq!(
            drawers.count(),
            zonk_engine::Drawer::ALL.len(),
            "no icon is served for a drawer that isn't there"
        );
    }

    #[test]
    fn every_part_has_an_icon_in_one_color_on_a_24_grid() {
        for part in zonk_modules::PART_ICONS {
            served_icon(&format!("parts/{part}"));
        }
        let parts = FILES
            .iter()
            .filter(|(address, _, _)| address.starts_with("/brand/icons/parts/"));
        assert_eq!(
            parts.count(),
            zonk_modules::PART_ICONS.len(),
            "no icon is served for nothing"
        );
    }

    /// The colors written as numbers in a file: `#` and 3, 4, 6 or 8 hex digits, or `rgb(`,
    /// `rgba(`, `hsl(` or `hsla(`. A name that starts with `#`, such as `#add-part`, isn't one,
    /// and neither is a character written as `&#123;`.
    fn colors_in(text: &str) -> Vec<String> {
        let mut found = Vec::new();
        let pieces: Vec<&str> = text.split('#').collect();
        for pair in pieces.windows(2) {
            let [before, after] = pair else { continue };
            if before.ends_with('&') {
                continue;
            }
            let name: String = after
                .chars()
                .take_while(|letter| letter.is_ascii_alphanumeric() || "-_".contains(*letter))
                .collect();
            let hex = name.chars().all(|letter| letter.is_ascii_hexdigit());
            if hex && [3, 4, 6, 8].contains(&name.len()) {
                found.push(format!("#{name}"));
            }
        }
        let lower = text.to_ascii_lowercase();
        for call in ["rgb(", "rgba(", "hsl(", "hsla("] {
            found.extend(lower.match_indices(call).map(|(_, call)| call.to_owned()));
        }
        found
    }

    #[test]
    fn colors_written_as_numbers_are_found() {
        let found = colors_in(
            "a{fill:#fff} b{stroke:#14161f} <path fill=\"#2EC4B6\"/> c{color:#ffcc0080} \
             d{color:#abcd} e{color:rgb(1, 2, 3)} f{color:RGBA(1,2,3,.5)} g{color:hsl(1 2% 3%)}",
        );
        assert_eq!(
            found,
            [
                "#fff",
                "#14161f",
                "#2EC4B6",
                "#ffcc0080",
                "#abcd",
                "rgb(",
                "rgba(",
                "hsl("
            ]
        );
        let names = "#runner{} #add-part{} #face_2{} #blocks{} &#123; #12345 #1234567 # #fade-in";
        assert_eq!(colors_in(names), Vec::<String>::new());
    }

    /// Every color of the editor comes from `brand/tokens.json`, through the variables in
    /// `brand/tokens.css`, so changing a token changes it everywhere.
    #[test]
    fn the_editor_writes_no_color_as_a_number() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/editor");
        let mut read = 0;
        let mut numbers = BTreeMap::new();
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let colors = colors_in(&fs::read_to_string(&path).unwrap());
            read += 1;
            if !colors.is_empty() {
                numbers.insert(path.file_name().unwrap().to_owned(), colors);
            }
        }
        assert!(read > 10, "only {read} files were read");
        assert_eq!(
            numbers,
            BTreeMap::new(),
            "use the variables of brand/tokens.css"
        );
    }

    #[test]
    fn base64_is_right_for_every_length() {
        let known = [
            ("", ""),
            ("M", "TQ=="),
            ("Ma", "TWE="),
            ("Man", "TWFu"),
            ("Man?", "TWFuPw=="),
        ];
        for (text, encoded) in known {
            assert_eq!(base64(text.as_bytes()), encoded);
        }
        assert_eq!(base64(&[0xfb, 0xff]), "+/8=");
    }

    #[test]
    fn nothing_from_other_places_is_allowed() {
        let policy = policy();
        let policy = policy.to_str().unwrap();
        assert!(policy.contains("script-src 'self' 'sha256-"));
        assert!(!policy.contains("http"));
        // The hash of nothing would mean the import map wasn't found.
        assert!(!policy.contains(&base64(&Sha256::digest(b""))));
    }
}
