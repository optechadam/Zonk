//! Builds `brand/tokens.css` and `brand/blockly-theme.js` from `brand/tokens.json`, the brand's
//! source of truth. Run `just tokens` after changing the tokens.

use std::{collections::BTreeMap, fs, io, path::Path};

use serde::Deserialize;
use zonk_drawers::Drawer;

/// The Blockly styles that use a drawer's color, Blockly's own included.
const fn styles(drawer: Drawer) -> &'static [&'static str] {
    match drawer {
        Drawer::Events => &["events_blocks", "hat_blocks"],
        Drawer::Control => &["control_blocks", "loop_blocks", "procedure_blocks"],
        Drawer::Operators => &["math_blocks", "text_blocks"],
        Drawer::Logic => &["logic_blocks"],
        Drawer::Variables => &[
            "variables_blocks",
            "variable_blocks",
            "variable_dynamic_blocks",
        ],
        Drawer::Lists => &["lists_blocks", "list_blocks"],
        Drawer::Lights => &["lights_blocks"],
        Drawer::Sound => &["sound_blocks"],
        Drawer::Sensors => &["sensors_blocks"],
        Drawer::Motion => &["motion_blocks"],
        Drawer::Screen => &["screen_blocks"],
        Drawer::Functions => &["functions_blocks"],
    }
}

/// Colors for blocks that aren't in a drawer, and their styles.
const OTHER_STYLES: [(&str, &[&str]); 1] = [("hood", &["hood_blocks"])];

/// Drawers with bright colors, whose words are dark.
const fn is_bright(drawer: Drawer) -> bool {
    match drawer {
        Drawer::Events
        | Drawer::Control
        | Drawer::Logic
        | Drawer::Lights
        | Drawer::Sensors
        | Drawer::Screen => true,
        Drawer::Sound
        | Drawer::Motion
        | Drawer::Operators
        | Drawer::Variables
        | Drawer::Lists
        | Drawer::Functions => false,
    }
}

/// Every color for blocks, with its styles, whether it starts stacks, and whether it is bright.
fn all_styles() -> impl Iterator<Item = (&'static str, &'static [&'static str], bool, bool)> {
    let drawers = Drawer::ALL.into_iter().map(|drawer| {
        (
            drawer.id(),
            styles(drawer),
            drawer.has_hats(),
            is_bright(drawer),
        )
    });
    let others = OTHER_STYLES
        .into_iter()
        .map(|(name, styles)| (name, styles, false, false));
    drawers.chain(others)
}

/// Something wrong in the tokens.
#[derive(Debug, thiserror::Error)]
pub enum BrandError {
    /// The file isn't the JSON this expects.
    #[error("tokens.json can't be read: {0}")]
    Unreadable(#[from] serde_json::Error),
    /// A color that some part needs isn't there.
    #[error("tokens.json has no color called {0}")]
    Missing(String),
    /// Colors that name each other in a circle.
    #[error("the color {0} names itself through other colors")]
    AliasLoop(String),
    /// A file can't be read or written.
    #[error("{0}")]
    File(#[from] io::Error),
    /// A color that isn't written as #rrggbb.
    #[error("the color {name} is {value}, not #rrggbb")]
    NotHex {
        /// The color's name.
        name: String,
        /// What it says.
        value: String,
    },
}

/// The two files made from the tokens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Built {
    /// `brand/tokens.css`.
    pub css: String,
    /// `brand/blockly-theme.js`.
    pub theme: String,
}

#[derive(Deserialize)]
struct Tokens {
    color: Colors,
    #[serde(rename = "type")]
    kind: Type,
    spacing: Sizes,
    radius: Sizes,
}

#[derive(Deserialize)]
struct Colors {
    themes: Vec<Theme>,
    tokens: Vec<ColorToken>,
}

#[derive(Deserialize)]
struct Theme {
    id: String,
}

#[derive(Deserialize)]
struct ColorToken {
    name: String,
    value: ColorValue,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ColorValue {
    Same(String),
    PerTheme(BTreeMap<String, String>),
}

#[derive(Deserialize)]
struct Type {
    fonts: Vec<Font>,
    families: Families,
}

#[derive(Deserialize)]
struct Font {
    family: String,
    file: String,
    weight: String,
    style: Option<String>,
}

#[derive(Deserialize)]
struct Families {
    display: String,
    body: String,
    code: String,
}

#[derive(Deserialize)]
struct Sizes {
    tokens: Vec<Size>,
}

#[derive(Deserialize)]
struct Size {
    name: String,
    value: String,
}

/// The colors of one theme, in the order of the tokens, with names of other colors resolved.
struct Palette(Vec<(String, String)>);

impl Palette {
    fn get(&self, name: &str) -> Result<&str, BrandError> {
        self.0
            .iter()
            .find(|(found, _)| found == name)
            .map(|(_, value)| value.as_str())
            .ok_or_else(|| BrandError::Missing(name.to_owned()))
    }

    /// One `--name: value;` line for each color.
    fn css(&self) -> String {
        let lines = self
            .0
            .iter()
            .map(|(name, value)| format!("  --{name}: {value};"));
        lines.collect::<Vec<_>>().join("\n")
    }
}

/// Builds both files from the text of `tokens.json`.
pub fn build(tokens: &str) -> Result<Built, BrandError> {
    let tokens: Tokens = serde_json::from_str(tokens)?;
    let light = palette(&tokens.color, "light")?;
    let dark = palette(&tokens.color, "dark")?;
    Ok(Built {
        css: css(&tokens, &light, &dark),
        theme: theme(&tokens, &light, &dark)?,
    })
}

/// Reads `tokens.json` in this folder and writes the two files beside it.
pub fn rebuild(folder: &Path) -> Result<(), BrandError> {
    let built = build(&fs::read_to_string(folder.join("tokens.json"))?)?;
    fs::write(folder.join("tokens.css"), built.css)?;
    fs::write(folder.join("blockly-theme.js"), built.theme)?;
    Ok(())
}

fn palette(colors: &Colors, theme: &str) -> Result<Palette, BrandError> {
    let first = colors.themes.first().map_or("", |first| first.id.as_str());
    let raw: Vec<(&str, &str)> = colors
        .tokens
        .iter()
        .map(|token| {
            let value = match &token.value {
                ColorValue::Same(value) => value.as_str(),
                ColorValue::PerTheme(values) => values
                    .get(theme)
                    .or_else(|| values.get(first))
                    .map_or("", String::as_str),
            };
            (token.name.as_str(), value)
        })
        .collect();
    let mut resolved = Vec::new();
    for &(name, _) in &raw {
        let mut seen = Vec::new();
        let mut at = name;
        let value = loop {
            let value = raw
                .iter()
                .find(|(found, _)| *found == at)
                .map(|(_, value)| *value)
                .ok_or_else(|| BrandError::Missing(at.to_owned()))?;
            let Some(other) = value.strip_prefix('{').and_then(|v| v.strip_suffix('}')) else {
                break value;
            };
            if seen.contains(&other) {
                return Err(BrandError::AliasLoop(name.to_owned()));
            }
            seen.push(other);
            at = other;
        };
        resolved.push((name.to_owned(), value.to_owned()));
    }
    Ok(Palette(resolved))
}

fn css(tokens: &Tokens, light: &Palette, dark: &Palette) -> String {
    let faces: Vec<String> = tokens
        .kind
        .fonts
        .iter()
        .map(|font| {
            format!(
                r#"@font-face{{font-family:"{}";src:url("./{}") format("woff2");font-weight:{};font-style:{};font-display:swap}}"#,
                font.family,
                font.file,
                font.weight,
                font.style.as_deref().unwrap_or("normal"),
            )
        })
        .collect();
    let sizes: Vec<String> = tokens
        .spacing
        .tokens
        .iter()
        .chain(&tokens.radius.tokens)
        .map(|size| format!("  --{}: {};", size.name, size.value))
        .collect();
    let families = &tokens.kind.families;
    let dark_inside: Vec<String> = dark.css().lines().map(|line| format!("  {line}")).collect();
    format!(
        "/* Zonk — generated from tokens.json by zonk-brand. Do not edit by hand. */
{faces}
:root {{
{light}
{sizes}
  --font-display: {display};
  --font-body: {body};
  --font-code: {code};
}}
[data-theme=\"dark\"] {{
{dark}
}}
@media (prefers-color-scheme: dark) {{
  :root:not([data-theme=\"light\"]) {{
{dark_inside}
  }}
}}
",
        faces = faces.join("\n"),
        light = light.css(),
        sizes = sizes.join("\n"),
        display = families.display,
        body = families.body,
        code = families.code,
        dark = dark.css(),
        dark_inside = dark_inside.join("\n"),
    )
}

/// JSON written the way the theme file is laid out: two spaces for each level.
enum Json {
    Text(String),
    Number(&'static str),
    Object(Vec<(String, Json)>),
}

impl Json {
    fn text(text: &str) -> Self {
        Self::Text(text.to_owned())
    }

    fn pretty(&self, depth: usize) -> String {
        match self {
            Self::Object(entries) => {
                let inner = "  ".repeat(depth + 1);
                let lines: Vec<String> = entries
                    .iter()
                    .map(|(key, value)| {
                        format!("{inner}{}: {}", quoted(key), value.pretty(depth + 1))
                    })
                    .collect();
                format!("{{\n{}\n{}}}", lines.join(",\n"), "  ".repeat(depth))
            }
            Self::Text(_) | Self::Number(_) => self.compact(),
        }
    }

    fn compact(&self) -> String {
        match self {
            Self::Text(text) => quoted(text),
            Self::Number(number) => (*number).to_owned(),
            Self::Object(entries) => {
                let parts: Vec<String> = entries
                    .iter()
                    .map(|(key, value)| format!("{}:{}", quoted(key), value.compact()))
                    .collect();
                format!("{{{}}}", parts.join(","))
            }
        }
    }
}

fn quoted(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}

fn theme(tokens: &Tokens, light: &Palette, dark: &Palette) -> Result<String, BrandError> {
    let mut block_styles = Vec::new();
    let mut category_styles = Vec::new();
    let mut bright_styles = Vec::new();
    for (drawer, styles, hats, bright) in all_styles() {
        let base = light.get(&format!("cat-{drawer}"))?;
        for style in styles {
            let mut colors = vec![
                ("colourPrimary".to_owned(), Json::text(base)),
                (
                    "colourSecondary".to_owned(),
                    Json::Text(mix(drawer, base, [255; 3], 0.35)?),
                ),
                (
                    "colourTertiary".to_owned(),
                    Json::Text(mix(drawer, base, [0; 3], 0.3)?),
                ),
            ];
            // A block that starts a stack gets a cap: event blocks, and the block that makes a
            // function. Blocks with something above them never show one.
            if hats {
                colors.push(("hat".to_owned(), Json::text("cap")));
            }
            block_styles.push(((*style).to_owned(), Json::Object(colors)));
            if bright {
                bright_styles.push(*style);
            }
        }
        category_styles.push((
            format!("{drawer}_category"),
            Json::Object(vec![("colour".to_owned(), Json::text(base))]),
        ));
    }
    let font = Json::Object(vec![
        (
            "family".to_owned(),
            Json::text(&tokens.kind.families.display),
        ),
        ("weight".to_owned(), Json::text("600")),
        ("size".to_owned(), Json::Number("14")),
    ]);
    Ok(format!(
        r#"// Zonk Blockly theme — generated from tokens.json by zonk-brand. Do not edit by hand.
// Written for Blockly's Theme API (Blockly 13). Category names in the toolbox use
// categorystyle="<name>_category"; custom blocks use style "<name>_blocks".
import * as Blockly from "blockly/core";

const blockStyles = {block_styles};

const categoryStyles = {category_styles};

const fontStyle = {font};

export const zonkLight = Blockly.Theme.defineTheme("zonk-light", {{
  base: Blockly.Themes.Classic,
  blockStyles,
  categoryStyles,
  componentStyles: {light},
  fontStyle,
  startHats: true,
}});

export const zonkDark = Blockly.Theme.defineTheme("zonk-dark", {{
  base: Blockly.Themes.Classic,
  blockStyles,
  categoryStyles,
  componentStyles: {dark},
  fontStyle,
  startHats: true,
}});

// Words on bright blocks are night, not Blockly's default white: their own
// words, the words of a list on them, and their pictures, which are drawn white.
// Blockly puts the block's style name on the block's SVG group; check these
// selectors against your renderer if the words stay white.
export const zonkBlockTextCss = `{words} {{ fill: {on_bright}; }}
{lists} {{ fill: {on_bright} !important; }}
{pictures} {{ filter: invert(1); }}`;

export function injectZonkBlockText(doc = document) {{
  if (doc.getElementById("zonk-block-text")) return;
  const s = doc.createElement("style");
  s.id = "zonk-block-text";
  s.textContent = zonkBlockTextCss;
  doc.head.appendChild(s);
}}
"#,
        block_styles = Json::Object(block_styles).pretty(0),
        category_styles = Json::Object(category_styles).pretty(0),
        font = font.compact(),
        light = components(light)?.pretty(0),
        dark = components(dark)?.pretty(0),
        words = rules(
            &bright_styles,
            ".blocklySvg .",
            " > g > text.blocklyText.blocklyFieldText"
        ),
        lists = rules(
            &bright_styles,
            ".injectionDiv .",
            " > g > text.blocklyDropdownText"
        ),
        pictures = rules(&bright_styles, ".injectionDiv .", " > g > image"),
        on_bright = light.get("on-bright")?,
    ))
}

/// One selector for each style, between a start and an end, joined into one rule's selectors.
fn rules(styles: &[&str], start: &str, end: &str) -> String {
    styles
        .iter()
        .map(|style| format!("{start}{style}{end}"))
        .collect::<Vec<_>>()
        .join(",\n")
}

fn components(palette: &Palette) -> Result<Json, BrandError> {
    let color = |name: &str| palette.get(name).map(Json::text);
    Ok(Json::Object(vec![
        ("workspaceBackgroundColour".into(), color("surface")?),
        ("toolboxBackgroundColour".into(), color("surface-tint")?),
        ("toolboxForegroundColour".into(), color("ink")?),
        ("flyoutBackgroundColour".into(), color("surface-tint")?),
        ("flyoutForegroundColour".into(), color("ink")?),
        ("flyoutOpacity".into(), Json::Number("1")),
        ("scrollbarColour".into(), color("line")?),
        ("scrollbarOpacity".into(), Json::Number("0.6")),
        ("insertionMarkerColour".into(), color("ink")?),
        ("insertionMarkerOpacity".into(), Json::Number("0.3")),
        ("cursorColour".into(), color("focus")?),
        ("selectedGlowColour".into(), color("focus")?),
        ("markerColour".into(), color("focus")?),
    ]))
}

/// A color part of the way to another, as `#rrggbb`.
fn mix(name: &str, hex: &str, to: [u8; 3], amount: f64) -> Result<String, BrandError> {
    let not_hex = || BrandError::NotHex {
        name: format!("cat-{name}"),
        value: hex.to_owned(),
    };
    let digits = hex.strip_prefix('#').filter(|digits| digits.len() == 6);
    let digits = digits.ok_or_else(not_hex)?;
    let mut mixed = String::from("#");
    for (place, target) in to.into_iter().enumerate() {
        let part = digits.get(place * 2..place * 2 + 2).ok_or_else(not_hex)?;
        let from = f64::from(u8::from_str_radix(part, 16).map_err(|_bad| not_hex())?);
        let wanted = (from + (f64::from(target) - from) * amount).round();
        let value = (0..=u8::MAX)
            .find(|&value| f64::from(value) >= wanted)
            .unwrap_or(u8::MAX);
        mixed.push_str(&format!("{value:02x}"));
    }
    Ok(mixed)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKENS: &str = include_str!("../../../brand/tokens.json");

    /// Tokens with only what each test needs, so a change to the real ones doesn't break them.
    fn tokens(colors: &str) -> String {
        format!(
            r#"{{"color":{{"themes":[{{"id":"light"}},{{"id":"dark"}}],"tokens":[{colors}]}},
                "type":{{"fonts":[],"families":{{"display":"D","body":"B","code":"C"}}}},
                "spacing":{{"tokens":[]}},"radius":{{"tokens":[]}}}}"#
        )
    }

    #[test]
    fn the_files_in_the_brand_folder_are_up_to_date() {
        let built = build(TOKENS).unwrap();
        assert_eq!(
            built.css,
            include_str!("../../../brand/tokens.css"),
            "run just tokens"
        );
        assert_eq!(
            built.theme,
            include_str!("../../../brand/blockly-theme.js"),
            "run just tokens"
        );
    }

    #[test]
    fn colors_can_name_other_colors_and_differ_by_theme() {
        let tokens: Tokens = serde_json::from_str(&tokens(
            r##"{"name":"a","value":"#111111"},{"name":"b","value":"{a}"},
                {"name":"c","value":"{b}"},
                {"name":"d","value":{"light":"#222222","dark":"#333333"}},
                {"name":"e","value":{"light":"#444444"}}"##,
        ))
        .unwrap();
        let dark = palette(&tokens.color, "dark").unwrap();
        assert_eq!(dark.get("c").unwrap(), "#111111");
        assert_eq!(dark.get("d").unwrap(), "#333333");
        assert_eq!(
            dark.get("e").unwrap(),
            "#444444",
            "the first theme fills in"
        );
        assert!(matches!(dark.get("z"), Err(BrandError::Missing(name)) if name == "z"));
    }

    #[test]
    fn a_circle_of_names_or_a_missing_name_is_refused() {
        let circle = tokens(r#"{"name":"a","value":"{b}"},{"name":"b","value":"{a}"}"#);
        let tokens: Tokens = serde_json::from_str(&circle).unwrap();
        assert!(matches!(
            palette(&tokens.color, "light"),
            Err(BrandError::AliasLoop(name)) if name == "a"
        ));
        let missing: Tokens =
            serde_json::from_str(&self::tokens(r#"{"name":"a","value":"{gone}"}"#)).unwrap();
        assert!(matches!(
            palette(&missing.color, "light"),
            Err(BrandError::Missing(name)) if name == "gone"
        ));
    }

    #[test]
    fn mixing_moves_part_of_the_way_and_rounds() {
        assert_eq!(mix("x", "#ffcc00", [255; 3], 0.35).unwrap(), "#ffde59");
        assert_eq!(mix("x", "#ffcc00", [0; 3], 0.3).unwrap(), "#b38f00");
        assert_eq!(mix("x", "#000000", [255; 3], 1.0).unwrap(), "#ffffff");
        for wrong in ["ffcc00", "#ffcc0", "#ffcc0g", "#ffécc0"] {
            assert!(
                matches!(mix("x", wrong, [0; 3], 0.5), Err(BrandError::NotHex { .. })),
                "{wrong}"
            );
        }
    }

    #[test]
    fn missing_or_broken_tokens_are_reported() {
        assert!(matches!(build("{}"), Err(BrandError::Unreadable(_))));
        let error = build(&tokens(r##"{"name":"cat-events","value":"#ffcc00"}"##)).unwrap_err();
        assert_eq!(
            error.to_string(),
            "tokens.json has no color called cat-control"
        );
        let mut colors: Vec<String> = Drawer::ALL
            .iter()
            .map(|drawer| format!(r##"{{"name":"cat-{}","value":"#123456"}}"##, drawer.id()))
            .collect();
        colors.push(r##"{"name":"cat-hood","value":"blue"}"##.into());
        let error = build(&tokens(&colors.join(","))).unwrap_err();
        assert_eq!(error.to_string(), "the color cat-hood is blue, not #rrggbb");
        colors.pop();
        colors.push(r##"{"name":"cat-hood","value":"#123456"}"##.into());
        let error = build(&tokens(&colors.join(","))).unwrap_err();
        assert_eq!(error.to_string(), "tokens.json has no color called surface");
    }

    #[test]
    fn rebuilding_writes_both_files_beside_the_tokens() {
        let folder = std::env::temp_dir().join(format!("zonk-brand-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        assert!(matches!(rebuild(&folder), Err(BrandError::File(_))));
        fs::write(folder.join("tokens.json"), TOKENS).unwrap();
        rebuild(&folder).unwrap();
        let built = build(TOKENS).unwrap();
        assert_eq!(
            fs::read_to_string(folder.join("tokens.css")).unwrap(),
            built.css
        );
        assert_eq!(
            fs::read_to_string(folder.join("blockly-theme.js")).unwrap(),
            built.theme
        );
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_lists_and_pictures_on_every_bright_style_are_dark_and_none_on_a_deep_one() {
        let built = build(TOKENS).unwrap();
        for (_, styles, _, bright) in all_styles() {
            for style in styles {
                for rule in [
                    format!(".injectionDiv .{style} > g > text.blocklyDropdownText"),
                    format!(".injectionDiv .{style} > g > image"),
                ] {
                    assert_eq!(
                        built.theme.contains(&format!("{rule},"))
                            || built.theme.contains(&format!("{rule} {{")),
                        bright,
                        "{rule}"
                    );
                }
            }
        }
    }

    #[test]
    fn bright_drawers_get_dark_words() {
        let built = build(TOKENS).unwrap();
        for style in ["events_blocks", "logic_blocks", "sensors_blocks"] {
            assert!(
                built.theme.contains(&format!(".blocklySvg .{style} > g")),
                "{style}"
            );
        }
        for style in ["math_blocks", "sound_blocks", "variables_blocks"] {
            assert!(
                !built.theme.contains(&format!(".blocklySvg .{style} > g")),
                "{style}"
            );
        }
    }
}
