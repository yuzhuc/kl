//! Terminal presentation layer. Rendering is pure: it reads state and timing,
//! draws one frame, schedules motion deadlines, and returns a hit map.

pub mod components;
pub mod empty_state;
pub mod hit;
pub mod render;
pub mod transcript;

pub use hit::{HitMap, HitTarget, ImagePlacement, Presentation};

use crate::motion::{FrameRequester, MotionMode};
use crate::terminal::TerminalProfile;
use std::time::Duration;

pub struct FrameContext<'a> {
    pub elapsed: Duration,
    pub mode: MotionMode,
    pub requester: &'a FrameRequester,
    pub profile: &'a TerminalProfile,
    pub focused: bool,
}

impl<'a> FrameContext<'a> {
    pub fn test(
        elapsed: Duration,
        requester: &'a FrameRequester,
        profile: &'a TerminalProfile,
    ) -> Self {
        Self {
            elapsed,
            mode: MotionMode::Reduced,
            requester,
            profile,
            focused: true,
        }
    }
}
