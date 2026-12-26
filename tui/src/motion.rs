//! Time-based motion primitives and demand-driven frame scheduling.
//!
//! Widgets never sleep or redraw on their own. They ask a [`FrameRequester`]
//! for the next deadline while rendering, and the event loop owns all timing.

use ratatui::style::{Modifier, Style};
use ratatui::text::Span;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Maximum redraw rate shared with the reference TUI (120 FPS).
pub const TARGET_FRAME_INTERVAL: Duration = Duration::from_nanos(8_333_334);
pub const LOADING_FRAME_INTERVAL: Duration = Duration::from_millis(100);
pub const ACTIVITY_BLINK_INTERVAL: Duration = Duration::from_millis(600);
pub const SHIMMER_PERIOD: Duration = Duration::from_millis(2_000);
pub const LOGO_FADE: Duration = Duration::from_millis(400);
pub const LOGO_LOOP: Duration = Duration::from_millis(7_200);

const LOADING_FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const SHIMMER_PADDING: usize = 10;
const SHIMMER_BAND_HALF_WIDTH: f64 = 5.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MotionMode {
    #[default]
    Animated,
    Reduced,
}

impl MotionMode {
    pub fn from_animations_enabled(enabled: bool) -> Self {
        if enabled {
            Self::Animated
        } else {
            Self::Reduced
        }
    }

    pub fn is_animated(self) -> bool {
        matches!(self, Self::Animated)
    }
}

#[derive(Debug)]
struct FrameSchedule {
    current: Duration,
    pending: Option<Duration>,
    last_emitted: Option<Duration>,
}

/// Cloneable, logical-clock frame requester shared by the runtime and widgets.
#[derive(Clone, Debug)]
pub struct FrameRequester {
    schedule: Arc<Mutex<FrameSchedule>>,
}

impl Default for FrameRequester {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameRequester {
    pub fn new() -> Self {
        Self {
            schedule: Arc::new(Mutex::new(FrameSchedule {
                current: Duration::ZERO,
                pending: None,
                last_emitted: None,
            })),
        }
    }

    pub fn set_time(&self, now: Duration) {
        self.lock().current = now;
    }

    /// Start collecting requests for a frame that is about to be rendered.
    pub fn begin_frame(&self, now: Duration) {
        let mut schedule = self.lock();
        schedule.current = now;
        schedule.pending = None;
        schedule.last_emitted = Some(now);
    }

    pub fn request_redraw(&self) {
        let now = self.lock().current;
        self.request_at(now);
    }

    pub fn schedule_in(&self, delay: Duration) {
        let now = self.lock().current;
        self.request_at(now.saturating_add(delay));
    }

    fn request_at(&self, requested: Duration) {
        let mut schedule = self.lock();
        let floor = schedule
            .last_emitted
            .map(|last| last.saturating_add(TARGET_FRAME_INTERVAL))
            .unwrap_or(requested);
        let deadline = requested.max(floor);
        schedule.pending = Some(
            schedule
                .pending
                .map_or(deadline, |current| current.min(deadline)),
        );
    }

    pub fn next_deadline(&self) -> Option<Duration> {
        self.lock().pending
    }

    pub fn is_due(&self, now: Duration) -> bool {
        self.lock().pending.is_some_and(|deadline| deadline <= now)
    }

    pub fn take_due(&self, now: Duration) -> bool {
        let mut schedule = self.lock();
        schedule.current = now;
        if schedule.pending.is_some_and(|deadline| deadline <= now) {
            schedule.pending = None;
            schedule.last_emitted = Some(now);
            true
        } else {
            false
        }
    }

    pub fn clear_pending(&self) {
        self.lock().pending = None;
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, FrameSchedule> {
        self.schedule
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Returns the deterministic loading glyph for the supplied activity age.
pub fn loading_glyph(
    active_for: Duration,
    mode: MotionMode,
    requester: &FrameRequester,
) -> &'static str {
    if mode == MotionMode::Reduced {
        return "•";
    }
    requester.schedule_in(LOADING_FRAME_INTERVAL);
    let frame = (active_for.as_millis() / LOADING_FRAME_INTERVAL.as_millis()) as usize;
    LOADING_FRAMES[frame % LOADING_FRAMES.len()]
}

/// Shimmer text with a 2 second cosine band. Non-animated mode is plain text.
pub fn shimmer_spans(
    text: &str,
    elapsed: Duration,
    mode: MotionMode,
    base: Style,
    highlight: Style,
    requester: &FrameRequester,
) -> Vec<Span<'static>> {
    if text.is_empty() {
        return Vec::new();
    }
    if mode == MotionMode::Reduced || contains_rtl(text) {
        return vec![Span::styled(text.to_owned(), base)];
    }

    requester.schedule_in(TARGET_FRAME_INTERVAL);
    let chars: Vec<char> = text.chars().collect();
    // Keep a ten-cell pad on each side while working in logical time.
    let period = chars.len() as f64 + (SHIMMER_PADDING * 2) as f64;
    let phase =
        (elapsed.as_secs_f64() % SHIMMER_PERIOD.as_secs_f64()) / SHIMMER_PERIOD.as_secs_f64();
    let position = phase * period;
    chars
        .into_iter()
        .enumerate()
        .map(|(index, ch)| {
            let cell = (index + SHIMMER_PADDING) as f64;
            let distance = (cell - position).abs();
            let intensity = if distance <= SHIMMER_BAND_HALF_WIDTH {
                let angle = std::f64::consts::PI * distance / SHIMMER_BAND_HALF_WIDTH;
                0.5 * (1.0 + angle.cos())
            } else {
                0.0
            };
            let style = if intensity >= 0.6 {
                highlight.add_modifier(Modifier::BOLD)
            } else if intensity < 0.2 {
                base.add_modifier(Modifier::DIM)
            } else {
                base
            };
            Span::styled(ch.to_string(), style)
        })
        .collect()
}

fn contains_rtl(text: &str) -> bool {
    text.chars().any(|ch| {
        matches!(
            ch as u32,
            0x0590..=0x08ff | 0xfb1d..=0xfdff | 0xfe70..=0xfefc
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requester_coalesces_deadlines_and_caps_frame_rate() {
        let requester = FrameRequester::new();
        requester.begin_frame(Duration::ZERO);
        requester.schedule_in(Duration::from_millis(100));
        requester.schedule_in(Duration::from_millis(20));
        assert_eq!(requester.next_deadline(), Some(Duration::from_millis(20)));

        requester.take_due(Duration::from_millis(20));
        requester.set_time(Duration::from_millis(20));
        requester.request_redraw();
        assert_eq!(
            requester.next_deadline(),
            Some(Duration::from_millis(20) + TARGET_FRAME_INTERVAL)
        );
    }

    #[test]
    fn loading_glyph_advances_every_hundred_milliseconds() {
        let requester = FrameRequester::new();
        let first = loading_glyph(Duration::ZERO, MotionMode::Animated, &requester);
        let second = loading_glyph(Duration::from_millis(100), MotionMode::Animated, &requester);
        assert_eq!(first, LOADING_FRAMES[0]);
        assert_eq!(second, LOADING_FRAMES[1]);
        assert_eq!(requester.next_deadline(), Some(LOADING_FRAME_INTERVAL));
    }

    #[test]
    fn reduced_motion_never_schedules_animation_frames() {
        let requester = FrameRequester::new();
        assert_eq!(
            loading_glyph(Duration::from_secs(1), MotionMode::Reduced, &requester),
            "•"
        );
        let spans = shimmer_spans(
            "Working",
            Duration::from_secs(1),
            MotionMode::Reduced,
            Style::default(),
            Style::default(),
            &requester,
        );
        assert_eq!(spans[0].content, "Working");
        assert_eq!(requester.next_deadline(), None);
    }

    #[test]
    fn shimmer_is_time_varying() {
        let requester = FrameRequester::new();
        let a = shimmer_spans(
            "Working",
            Duration::ZERO,
            MotionMode::Animated,
            Style::default(),
            Style::default(),
            &requester,
        );
        let b = shimmer_spans(
            "Working",
            Duration::from_millis(500),
            MotionMode::Animated,
            Style::default(),
            Style::default(),
            &requester,
        );
        assert_ne!(format!("{a:?}"), format!("{b:?}"));
    }
}
