//! Hit regions built while rendering and consumed by the next mouse event.

use crate::attachments::GraphicsProtocol;
use ratatui::layout::Rect;
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitTarget {
    Transcript,
    EmptyLogo,
    Composer,
    ComposerCell(usize),
    PromptInput,
    PopupRow(usize),
    Overlay,
    OverlayItem(usize),
    Pager,
    PagerLine(usize),
    ApprovalOption(usize),
    PermissionOption(usize),
    ConfirmOption(usize),
    UserInputOption(usize),
    UserInputCustom,
    ModalBackdrop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct HitRegion {
    rect: Rect,
    target: HitTarget,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HitMap {
    regions: Vec<HitRegion>,
}

impl HitMap {
    pub fn add(&mut self, rect: Rect, target: HitTarget) {
        if rect.width > 0 && rect.height > 0 {
            self.regions.push(HitRegion { rect, target });
        }
    }

    pub fn target_at(&self, column: u16, row: u16) -> Option<HitTarget> {
        self.regions.iter().rev().find_map(|region| {
            let rect = region.rect;
            let inside = column >= rect.x
                && column < rect.x.saturating_add(rect.width)
                && row >= rect.y
                && row < rect.y.saturating_add(rect.height);
            inside.then_some(region.target)
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImagePlacement {
    pub image_id: u32,
    pub area: Rect,
    pub protocol: GraphicsProtocol,
    pub payload: Arc<[u8]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Presentation {
    pub hit_map: HitMap,
    pub next_frame: Option<Duration>,
    pub image_placements: Vec<ImagePlacement>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn later_regions_win_for_overlapping_cells() {
        let mut hit = HitMap::default();
        hit.add(Rect::new(0, 0, 10, 5), HitTarget::Transcript);
        hit.add(Rect::new(2, 2, 3, 1), HitTarget::PopupRow(4));
        assert_eq!(hit.target_at(1, 1), Some(HitTarget::Transcript));
        assert_eq!(hit.target_at(3, 2), Some(HitTarget::PopupRow(4)));
        assert_eq!(hit.target_at(9, 4), Some(HitTarget::Transcript));
        assert_eq!(hit.target_at(10, 2), None);
    }
}
