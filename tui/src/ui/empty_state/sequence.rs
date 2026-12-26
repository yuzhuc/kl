//! Timing and easing for the KL empty-state mark.

use std::time::Duration;

pub(super) const STATIC_FADE: Duration = crate::motion::LOGO_FADE;
pub(super) const STATIC_OPACITY: f32 = 0.18;
pub(super) const LOOP_SECONDS: f64 = crate::motion::LOGO_LOOP.as_millis() as f64 / 1000.0;
pub(super) const SPIN_DURATION: Duration = Duration::from_millis(10_800);
// One settled pose to the next spans 7.2s; replay fades back over the final 400ms.
pub(super) const REPLAY_SPIN: Duration = Duration::from_millis(7_200);
pub(super) const SETTLED_PHASE: f64 = 0.5;

pub(super) fn static_opacity(elapsed: Duration, from: f32) -> f32 {
    STATIC_OPACITY + (from - STATIC_OPACITY) * (1.0 - progress(elapsed, STATIC_FADE)) as f32
}

pub(super) fn progress(elapsed: Duration, duration: Duration) -> f64 {
    let t = (elapsed.as_secs_f64() / duration.as_secs_f64()).min(1.0);
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}
