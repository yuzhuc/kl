//! KL's full-color empty-state mark: a Braille morph with Codex-compatible timing.

mod geometry;
mod lighting;
mod renderer;
mod sequence;

use crate::motion::{FrameRequester, MotionMode};
use crate::terminal::{ColorDepth, TerminalProfile};
use crate::theme::Theme;
use crate::ui::FrameContext;
use lighting::Lighting;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use renderer::{MAX_COLUMNS, MAX_ROWS, Renderer};
use sequence::{
    LOOP_SECONDS, REPLAY_SPIN, SETTLED_PHASE, SPIN_DURATION, STATIC_FADE, STATIC_OPACITY,
};
use std::time::Duration;

pub const FRAME_INTERVAL: Duration = Duration::from_millis(50);
pub const STAGE_ROWS: u16 = 21;
pub const MAX_STAGE_COLUMNS: u16 = renderer::MAX_COLUMNS;
pub const MIN_STAGE_COLUMNS: u16 = 40;
pub const MIN_STAGE_ROWS: u16 = 14;
pub const MAX_STAGE_ROWS: u16 = renderer::MAX_ROWS;
pub const EMPTY_STATE_STATIC_OPACITY: f32 = sequence::STATIC_OPACITY;
pub const EMPTY_STATE_SPIN_DURATION: Duration = sequence::SPIN_DURATION;
pub const EMPTY_STATE_REPLAY_SPIN: Duration = sequence::REPLAY_SPIN;
pub const EMPTY_STATE_SETTLED_PHASE: f64 = sequence::SETTLED_PHASE;

#[derive(Clone, Debug)]
pub struct EmptyStateAnimation {
    renderer: Renderer,
    replaying: bool,
    replay_elapsed: Duration,
    last_frame: Option<Duration>,
    measured: Option<(u16, u16)>,
}

impl Default for EmptyStateAnimation {
    fn default() -> Self {
        Self {
            renderer: Renderer::default(),
            replaying: false,
            replay_elapsed: Duration::ZERO,
            last_frame: None,
            measured: None,
        }
    }
}

impl EmptyStateAnimation {
    pub fn starting() -> Self {
        let mut animation = Self::default();
        animation.replay();
        animation
    }

    pub fn replay(&mut self) {
        debug_assert_eq!(SPIN_DURATION, REPLAY_SPIN + Duration::from_millis(3_600));
        self.replaying = true;
        self.replay_elapsed = Duration::ZERO;
        self.last_frame = None;
    }

    pub fn pause(&mut self) {
        self.last_frame = None;
    }

    pub fn dismiss(&mut self) {
        self.replaying = false;
        self.replay_elapsed = Duration::ZERO;
        self.last_frame = None;
    }

    pub fn is_replaying(&self) -> bool {
        self.replaying
    }

    pub fn render_in(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        theme: &Theme,
        ctx: &FrameContext<'_>,
    ) {
        let screen = frame.area();
        if area.is_empty()
            || area.width > MAX_COLUMNS
            || area.height > MAX_ROWS
            || area.intersection(screen) != area
        {
            return;
        }
        self.refresh_window_size(screen, area, ctx.profile);
        let (phase, opacity) = self.frame_state(ctx.elapsed, ctx.mode, ctx.requester);
        let (background, foreground) = theme_rgb(theme);
        let background_color = ctx.profile.color(theme.background);
        let foreground_color = ctx.profile.color(theme.foreground);
        let blank = Style::default().bg(background_color).fg(foreground_color);
        let buffer = frame.buffer_mut();
        for y in area.y..area.bottom() {
            for x in area.x..area.right() {
                let cell = &mut buffer[(x, y)];
                cell.set_symbol(" ");
                cell.set_style(blank);
            }
        }
        let light = Lighting::terminal(foreground, background);
        for (index, cell) in self
            .renderer
            .frame(area.width, area.height, phase, &light)
            .iter()
            .enumerate()
        {
            if cell.dots == 0 {
                continue;
            }
            let [_, red, green, blue] = cell.rgb.to_be_bytes();
            let (red, green, blue) = blend((red, green, blue), background, opacity);
            let mut style = Style::default()
                .fg(ctx.profile.color(Color::Rgb(red, green, blue)))
                .bg(background_color);
            if opacity < 0.5
                && matches!(
                    ctx.profile.color_depth,
                    ColorDepth::Ansi16 | ColorDepth::Monochrome
                )
            {
                style = style.add_modifier(Modifier::DIM);
            }
            let target = &mut buffer[(
                area.x + index as u16 % area.width,
                area.y + index as u16 / area.width,
            )];
            target.set_symbol(
                &char::from_u32(0x2800 + u32::from(cell.dots))
                    .unwrap_or(' ')
                    .to_string(),
            );
            target.set_style(style);
        }
    }

    fn frame_state(
        &mut self,
        elapsed: Duration,
        mode: MotionMode,
        requester: &FrameRequester,
    ) -> (f64, f32) {
        if !mode.is_animated() {
            self.dismiss();
            return (SETTLED_PHASE, STATIC_OPACITY);
        }
        let delta = self
            .last_frame
            .map_or(Duration::ZERO, |last| elapsed.saturating_sub(last));
        self.last_frame = Some(elapsed);
        if !self.replaying {
            return (SETTLED_PHASE, STATIC_OPACITY);
        }
        self.replay_elapsed = self.replay_elapsed.saturating_add(delta);
        let (phase, opacity) = if self.replay_elapsed < REPLAY_SPIN {
            let phase = SETTLED_PHASE + self.replay_elapsed.as_secs_f64() / LOOP_SECONDS;
            let opacity = STATIC_OPACITY
                + (1.0 - STATIC_OPACITY)
                    * sequence::progress(self.replay_elapsed, STATIC_FADE) as f32;
            (phase, opacity)
        } else if self.replay_elapsed < REPLAY_SPIN + STATIC_FADE {
            let fade = self.replay_elapsed.saturating_sub(REPLAY_SPIN);
            (1.0, sequence::static_opacity(fade, 1.0))
        } else {
            self.replaying = false;
            (SETTLED_PHASE, STATIC_OPACITY)
        };
        if self.replaying {
            requester.schedule_in(FRAME_INTERVAL);
        }
        (phase, opacity)
    }

    fn refresh_window_size(&mut self, screen: Rect, stage: Rect, profile: &TerminalProfile) {
        let dimensions = (screen.width, screen.height);
        if self.measured == Some(dimensions) {
            return;
        }
        self.measured = Some(dimensions);
        #[cfg(not(test))]
        if profile.mouse {
            self.renderer.window_size =
                crossterm::terminal::window_size()
                    .ok()
                    .map(|size| renderer::WindowSize {
                        columns: size.columns,
                        rows: size.rows,
                        width: size.width,
                        height: size.height,
                    });
        }
        let _ = (profile, stage);
    }
}

fn theme_rgb(theme: &Theme) -> ((u8, u8, u8), (u8, u8, u8)) {
    (
        rgb(theme.foreground, (210, 221, 235)),
        rgb(theme.background, (15, 20, 37)),
    )
}

fn rgb(color: Color, fallback: (u8, u8, u8)) -> (u8, u8, u8) {
    match color {
        Color::Rgb(red, green, blue) => (red, green, blue),
        Color::Black => (0, 0, 0),
        Color::Red => (170, 0, 0),
        Color::Green => (0, 170, 0),
        Color::Yellow => (170, 85, 0),
        Color::Blue => (0, 0, 170),
        Color::Magenta => (170, 0, 170),
        Color::Cyan => (0, 170, 170),
        Color::Gray => (170, 170, 170),
        Color::DarkGray => (85, 85, 85),
        Color::LightRed => (255, 85, 85),
        Color::LightGreen => (85, 255, 85),
        Color::LightYellow => (255, 255, 85),
        Color::LightBlue => (85, 85, 255),
        Color::LightMagenta => (255, 85, 255),
        Color::LightCyan => (85, 255, 255),
        Color::White => (255, 255, 255),
        _ => fallback,
    }
}

fn blend(foreground: (u8, u8, u8), background: (u8, u8, u8), opacity: f32) -> (u8, u8, u8) {
    (
        (f32::from(foreground.0) * opacity + f32::from(background.0) * (1.0 - opacity)) as u8,
        (f32::from(foreground.1) * opacity + f32::from(background.1) * (1.0 - opacity)) as u8,
        (f32::from(foreground.2) * opacity + f32::from(background.2) * (1.0 - opacity)) as u8,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reduced_motion_stays_static_and_requests_no_frames() {
        let mut animation = EmptyStateAnimation::default();
        animation.replay();
        let requester = FrameRequester::new();
        let (phase, opacity) =
            animation.frame_state(Duration::from_secs(1), MotionMode::Reduced, &requester);
        assert_eq!(phase, SETTLED_PHASE);
        assert_eq!(opacity, STATIC_OPACITY);
        assert_eq!(requester.next_deadline(), None);
        assert!(!animation.is_replaying());
    }

    #[test]
    fn pausing_does_not_consume_hidden_wall_time() {
        let mut animation = EmptyStateAnimation::default();
        let requester = FrameRequester::new();
        requester.set_time(Duration::from_secs(1));
        animation.replay();
        animation.frame_state(Duration::from_secs(1), MotionMode::Animated, &requester);
        animation.pause();
        requester.begin_frame(Duration::from_secs(8));
        let (phase, opacity) =
            animation.frame_state(Duration::from_secs(8), MotionMode::Animated, &requester);
        assert_eq!(phase, SETTLED_PHASE);
        assert_eq!(opacity, STATIC_OPACITY);
        assert!(animation.is_replaying());
    }
    #[test]
    fn replay_advances_on_demand_and_finishes_back_at_the_settled_pose() {
        let mut animation = EmptyStateAnimation::default();
        let requester = FrameRequester::new();
        let start = Duration::from_secs(1);
        requester.set_time(start);
        animation.replay();
        let (_, start_opacity) = animation.frame_state(start, MotionMode::Animated, &requester);
        assert_eq!(start_opacity, STATIC_OPACITY);
        assert_eq!(requester.next_deadline(), Some(start + FRAME_INTERVAL));

        requester.begin_frame(start + FRAME_INTERVAL);
        let (mid_phase, mid_opacity) =
            animation.frame_state(start + FRAME_INTERVAL, MotionMode::Animated, &requester);
        assert!(mid_phase > SETTLED_PHASE);
        assert!(mid_opacity > STATIC_OPACITY);

        let finish = start + REPLAY_SPIN + STATIC_FADE;
        requester.begin_frame(finish);
        animation.frame_state(finish, MotionMode::Animated, &requester);
        let (phase, opacity) =
            animation.frame_state(finish + FRAME_INTERVAL, MotionMode::Animated, &requester);
        assert_eq!(phase, SETTLED_PHASE);
        assert_eq!(opacity, STATIC_OPACITY);
        assert!(!animation.is_replaying());
        assert_eq!(requester.next_deadline(), None);
    }
}
