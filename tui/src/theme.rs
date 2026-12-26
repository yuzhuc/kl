use ratatui::style::Color;
use serde::Deserialize;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Theme {
    pub name: String,
    pub background: Color,
    pub foreground: Color,
    pub accent: Color,
    pub muted: Color,
    pub success: Color,
    pub warning: Color,
    pub error: Color,
    pub user: Color,
    pub assistant: Color,
    pub code: Color,
    pub selection: Color,
}

impl Default for Theme {
    fn default() -> Self {
        builtin("codex").unwrap()
    }
}

pub fn builtin(name: &str) -> Option<Theme> {
    match name.trim().to_ascii_lowercase().as_str() {
        "dark" | "codex" | "github-dark" => Some(Theme {
            name: "codex".to_owned(),
            background: rgb(0x0d, 0x11, 0x17),
            foreground: rgb(0xe6, 0xed, 0xf3),
            accent: rgb(0x58, 0xa6, 0xff),
            muted: rgb(0x8b, 0x94, 0x9e),
            success: rgb(0x3f, 0xb9, 0x50),
            warning: rgb(0xd2, 0x99, 0x22),
            error: rgb(0xf8, 0x51, 0x49),
            user: rgb(0x79, 0xc0, 0xff),
            assistant: rgb(0xd2, 0xa8, 0xff),
            code: rgb(0x7e, 0xe7, 0x87),
            selection: rgb(0x26, 0x3b, 0x57),
        }),
        "light" => Some(Theme {
            name: "light".to_owned(),
            background: rgb(0xff, 0xff, 0xff),
            foreground: rgb(0x1f, 0x23, 0x28),
            accent: rgb(0x09, 0x69, 0xda),
            muted: rgb(0x65, 0x6d, 0x76),
            success: rgb(0x1a, 0x7f, 0x37),
            warning: rgb(0x9a, 0x67, 0x00),
            error: rgb(0xcf, 0x22, 0x2e),
            user: rgb(0x09, 0x69, 0xda),
            assistant: rgb(0x82, 0x50, 0xdf),
            code: rgb(0x11, 0x63, 0x29),
            selection: rgb(0xd8, 0xe8, 0xff),
        }),
        "solarized" | "solarized-dark" => Some(Theme {
            name: "solarized".to_owned(),
            background: rgb(0x00, 0x2b, 0x36),
            foreground: rgb(0x83, 0x94, 0x96),
            accent: rgb(0x26, 0x8b, 0xd2),
            muted: rgb(0x58, 0x6e, 0x75),
            success: rgb(0x85, 0x99, 0x00),
            warning: rgb(0xb5, 0x89, 0x00),
            error: rgb(0xdc, 0x32, 0x2f),
            user: rgb(0x2a, 0xa1, 0x98),
            assistant: rgb(0x6c, 0x71, 0xc4),
            code: rgb(0x93, 0xa1, 0xa1),
            selection: rgb(0x07, 0x36, 0x42),
        }),
        "mono" | "monochrome" => Some(Theme {
            name: "mono".to_owned(),
            background: Color::Black,
            foreground: Color::White,
            accent: Color::White,
            muted: Color::Gray,
            success: Color::White,
            warning: Color::White,
            error: Color::White,
            user: Color::White,
            assistant: Color::White,
            code: Color::Gray,
            selection: Color::DarkGray,
        }),
        _ => None,
    }
}

pub fn load(home: &Path) -> Theme {
    let Ok(text) = std::fs::read_to_string(home.join("tui.toml")) else {
        return Theme::default();
    };
    let Ok(config) = toml::from_str::<TuiToml>(&text) else {
        return Theme::default();
    };
    from_toml(config.theme)
}

pub(crate) fn from_toml(file: Option<ThemeToml>) -> Theme {
    let mut theme = file
        .as_ref()
        .and_then(|file| file.name.as_deref())
        .and_then(builtin)
        .unwrap_or_default();
    if let Some(file) = file {
        if let Some(name) = file.name {
            theme.name = name;
        }
        apply(&mut theme.background, file.background);
        apply(&mut theme.foreground, file.foreground);
        apply(&mut theme.accent, file.accent);
        apply(&mut theme.muted, file.muted);
        apply(&mut theme.success, file.success);
        apply(&mut theme.warning, file.warning);
        apply(&mut theme.error, file.error);
        apply(&mut theme.user, file.user);
        apply(&mut theme.assistant, file.assistant);
        apply(&mut theme.code, file.code);
        apply(&mut theme.selection, file.selection);
    }
    theme
}

#[derive(Debug, Deserialize, Default)]
struct TuiToml {
    theme: Option<ThemeToml>,
}

#[derive(Debug, Deserialize, Default)]
pub(crate) struct ThemeToml {
    name: Option<String>,
    background: Option<String>,
    foreground: Option<String>,
    accent: Option<String>,
    muted: Option<String>,
    success: Option<String>,
    warning: Option<String>,
    error: Option<String>,
    user: Option<String>,
    assistant: Option<String>,
    code: Option<String>,
    selection: Option<String>,
}

fn apply(slot: &mut Color, value: Option<String>) {
    if let Some(color) = value.as_deref().and_then(parse_color) {
        *slot = color;
    }
}

pub fn parse_color(value: &str) -> Option<Color> {
    let value = value.trim();
    if let Some(hex) = value.strip_prefix('#') {
        if hex.len() != 6 {
            return None;
        }
        let red = u8::from_str_radix(&hex[0..2], 16).ok()?;
        let green = u8::from_str_radix(&hex[2..4], 16).ok()?;
        let blue = u8::from_str_radix(&hex[4..6], 16).ok()?;
        return Some(rgb(red, green, blue));
    }
    match value.to_ascii_lowercase().as_str() {
        "black" => Some(Color::Black),
        "red" => Some(Color::Red),
        "green" => Some(Color::Green),
        "yellow" => Some(Color::Yellow),
        "blue" => Some(Color::Blue),
        "magenta" => Some(Color::Magenta),
        "cyan" => Some(Color::Cyan),
        "gray" | "grey" => Some(Color::Gray),
        "darkgray" | "darkgrey" => Some(Color::DarkGray),
        "white" => Some(Color::White),
        "reset" => Some(Color::Reset),
        _ => None,
    }
}

fn rgb(red: u8, green: u8, blue: u8) -> Color {
    Color::Rgb(red, green, blue)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_and_named_colors() {
        assert_eq!(parse_color("#102030"), Some(Color::Rgb(0x10, 0x20, 0x30)));
        assert_eq!(parse_color("cyan"), Some(Color::Cyan));
        assert_eq!(parse_color("nope"), None);
    }

    #[test]
    fn loads_theme_overrides_from_tui_toml() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(
            home.path().join("tui.toml"),
            "[theme]\nname = \"light\"\naccent = \"#abcdef\"\n",
        )
        .unwrap();
        let theme = load(home.path());
        assert_eq!(theme.name, "light");
        assert_eq!(theme.accent, Color::Rgb(0xab, 0xcd, 0xef));
    }
}
