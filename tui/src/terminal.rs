//! Terminal capability detection and Codex-compatible rendering fallbacks.

use crate::theme::Theme;
use ratatui::style::Color;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorDepth {
    TrueColor,
    Ansi256,
    Ansi16,
    Monochrome,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalProfile {
    pub color_depth: ColorDepth,
    pub unicode: bool,
    pub mouse: bool,
    pub focus: bool,
    pub keyboard_enhancement: bool,
}

pub fn cell_pixels() -> Option<(u16, u16)> {
    let size = crossterm::terminal::window_size().ok()?;
    cell_pixels_from_window(size.columns, size.rows, size.width, size.height)
}

fn cell_pixels_from_window(columns: u16, rows: u16, width: u16, height: u16) -> Option<(u16, u16)> {
    let cell_width = width.checked_div(columns).filter(|value| *value > 0)?;
    let cell_height = height.checked_div(rows).filter(|value| *value > 0)?;
    Some((cell_width, cell_height))
}

impl Default for TerminalProfile {
    fn default() -> Self {
        Self::from_env(|_| None)
    }
}

impl TerminalProfile {
    pub fn detect() -> Self {
        Self::from_env(|name| std::env::var(name).ok())
    }

    pub fn from_env(get: impl Fn(&str) -> Option<String>) -> Self {
        let term = get("TERM").unwrap_or_default().to_ascii_lowercase();
        let color_term = get("COLORTERM").unwrap_or_default().to_ascii_lowercase();
        let term_program = get("TERM_PROGRAM").unwrap_or_default().to_ascii_lowercase();
        let no_color = get("NO_COLOR").is_some_and(|value| !value.is_empty());
        let color_depth = if no_color || term == "dumb" {
            ColorDepth::Monochrome
        } else if color_term == "truecolor"
            || color_term == "24bit"
            || get("WT_SESSION").is_some()
            || get("WEZTERM_EXECUTABLE").is_some()
        {
            ColorDepth::TrueColor
        } else if term.contains("256color")
            || term.contains("kitty")
            || term.contains("ghostty")
            || term_program.contains("vscode")
        {
            ColorDepth::Ansi256
        } else {
            ColorDepth::Ansi16
        };
        let unicode = if cfg!(windows) || cfg!(target_os = "macos") {
            true
        } else {
            let locale = get("LC_ALL")
                .or_else(|| get("LC_CTYPE"))
                .or_else(|| get("LANG"))
                .unwrap_or_default()
                .to_ascii_lowercase();
            locale.contains("utf") || term.contains("kitty") || term.contains("ghostty")
        };
        let keyboard_enhancement = cfg!(windows)
            || term_program.contains("wezterm")
            || term_program.contains("vscode")
            || term.contains("kitty")
            || term.contains("ghostty");
        Self {
            color_depth,
            unicode,
            mouse: term != "dumb",
            focus: term != "dumb",
            keyboard_enhancement,
        }
    }

    pub fn adapt_theme(&self, theme: &Theme) -> Theme {
        Theme {
            name: theme.name.clone(),
            background: self.color(theme.background),
            foreground: self.color(theme.foreground),
            accent: self.color(theme.accent),
            muted: self.color(theme.muted),
            success: self.color(theme.success),
            warning: self.color(theme.warning),
            error: self.color(theme.error),
            user: self.color(theme.user),
            assistant: self.color(theme.assistant),
            code: self.color(theme.code),
            selection: self.color(theme.selection),
        }
    }

    pub fn color(&self, color: Color) -> Color {
        match self.color_depth {
            ColorDepth::TrueColor => color,
            ColorDepth::Ansi256 => match color {
                Color::Rgb(red, green, blue) => Color::Indexed(nearest_xterm256(red, green, blue)),
                other => other,
            },
            ColorDepth::Ansi16 => match color {
                Color::Rgb(red, green, blue) => nearest_ansi16(red, green, blue),
                Color::Indexed(index) if index < 16 => ansi16(index),
                Color::Indexed(index) => {
                    let (red, green, blue) = xterm256_rgb(index);
                    nearest_ansi16(red, green, blue)
                }
                other => other,
            },
            ColorDepth::Monochrome => Color::Reset,
        }
    }
}

fn nearest_ansi16(red: u8, green: u8, blue: u8) -> Color {
    const PALETTE: [(u8, u8, u8); 16] = [
        (0, 0, 0),
        (170, 0, 0),
        (0, 170, 0),
        (170, 85, 0),
        (0, 0, 170),
        (170, 0, 170),
        (0, 170, 170),
        (170, 170, 170),
        (85, 85, 85),
        (255, 85, 85),
        (85, 255, 85),
        (255, 255, 85),
        (85, 85, 255),
        (255, 85, 255),
        (85, 255, 255),
        (255, 255, 255),
    ];
    let (index, _) = PALETTE
        .iter()
        .enumerate()
        .min_by_key(|(_, (r, g, b))| color_distance((red, green, blue), (*r, *g, *b)))
        .unwrap_or((0, &PALETTE[0]));
    ansi16(index as u8)
}

fn ansi16(index: u8) -> Color {
    match index {
        0 => Color::Black,
        1 => Color::Red,
        2 => Color::Green,
        3 => Color::Yellow,
        4 => Color::Blue,
        5 => Color::Magenta,
        6 => Color::Cyan,
        7 => Color::Gray,
        8 => Color::DarkGray,
        9 => Color::LightRed,
        10 => Color::LightGreen,
        11 => Color::LightYellow,
        12 => Color::LightBlue,
        13 => Color::LightMagenta,
        14 => Color::LightCyan,
        15 => Color::White,
        _ => Color::Reset,
    }
}

fn nearest_xterm256(red: u8, green: u8, blue: u8) -> u8 {
    let target = (red, green, blue);
    (16u8..=255)
        .min_by_key(|index| color_distance(target, xterm256_rgb(*index)))
        .unwrap_or(16)
}

fn xterm256_rgb(index: u8) -> (u8, u8, u8) {
    let index = u16::from(index);
    if index >= 232 {
        let level = (8 + (index - 232) * 10).min(255) as u8;
        return (level, level, level);
    }
    let cube = (index.saturating_sub(16)) % 216;
    let levels = [0u8, 95, 135, 175, 215, 255];
    let red = levels[(cube / 36) as usize];
    let green = levels[((cube % 36) / 6) as usize];
    let blue = levels[(cube % 6) as usize];
    (red, green, blue)
}

fn color_distance(left: (u8, u8, u8), right: (u8, u8, u8)) -> u32 {
    let dr = i32::from(left.0) - i32::from(right.0);
    let dg = i32::from(left.1) - i32::from(right.1);
    let db = i32::from(left.2) - i32::from(right.2);
    (dr * dr + dg * dg + db * db) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_truecolor_256_and_monochrome_profiles() {
        let truecolor = TerminalProfile::from_env(|name| match name {
            "COLORTERM" => Some("truecolor".to_owned()),
            "TERM" => Some("xterm-256color".to_owned()),
            "LANG" => Some("en_US.UTF-8".to_owned()),
            _ => None,
        });
        assert_eq!(truecolor.color_depth, ColorDepth::TrueColor);
        assert!(truecolor.unicode);

        let limited = TerminalProfile::from_env(|name| match name {
            "NO_COLOR" => Some("1".to_owned()),
            "TERM" => Some("xterm".to_owned()),
            _ => None,
        });
        assert_eq!(limited.color_depth, ColorDepth::Monochrome);
    }

    #[test]
    fn derives_cell_pixels_only_from_valid_window_metrics() {
        assert_eq!(cell_pixels_from_window(80, 24, 800, 480), Some((10, 20)));
        assert_eq!(cell_pixels_from_window(0, 24, 800, 480), None);
        assert_eq!(cell_pixels_from_window(80, 24, 0, 480), None);
        assert_eq!(cell_pixels_from_window(80, 24, 40, 480), None);
    }

    #[test]
    fn quantizes_rgb_consistently() {
        let profile = TerminalProfile {
            color_depth: ColorDepth::Ansi256,
            unicode: true,
            mouse: true,
            focus: true,
            keyboard_enhancement: false,
        };
        assert_eq!(profile.color(Color::Rgb(255, 0, 0)), Color::Indexed(196));
        let mono = TerminalProfile {
            color_depth: ColorDepth::Monochrome,
            ..profile
        };
        assert_eq!(mono.color(Color::Rgb(255, 0, 0)), Color::Reset);
    }
}
