//! Compatibility facade for the composed UI renderer.

use crate::app::AppState;
use crate::motion::FrameRequester;
use crate::terminal::TerminalProfile;
use crate::ui::{FrameContext, Presentation};
use ratatui::Frame;
use ratatui::text::Line;
use std::time::Duration;

pub fn render(frame: &mut Frame, state: &AppState) {
    let requester = FrameRequester::new();
    let profile = TerminalProfile::detect();
    let elapsed = Duration::from_millis(state.tick.saturating_mul(100));
    requester.set_time(elapsed);
    let ctx = FrameContext {
        elapsed,
        mode: state.motion,
        requester: &requester,
        profile: &profile,
        focused: true,
    };
    let _ = crate::ui::render::render(frame, state, &ctx);
}

pub fn render_frame(frame: &mut Frame, state: &AppState, ctx: &FrameContext<'_>) -> Presentation {
    crate::ui::render::render(frame, state, ctx)
}

pub fn transcript_lines(state: &AppState, width: usize) -> Vec<Line<'static>> {
    crate::ui::transcript::lines(state, width)
}
