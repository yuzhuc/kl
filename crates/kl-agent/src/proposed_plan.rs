//! Incremental parser for Codex-style `<proposed_plan>` blocks in Plan mode.

const OPEN_TAG: &str = "<proposed_plan>";
const CLOSE_TAG: &str = "</proposed_plan>";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum PlanSegment {
    Visible(String),
    Plan(String),
}

/// Line-aware parser matching Codex's tag rules: tags are recognized only when
/// they appear alone on a line, and partial tag prefixes stay buffered.
#[derive(Debug, Default)]
pub(super) struct ProposedPlanParser {
    active_tag: bool,
    detect_tag: bool,
    line_buffer: String,
}

impl ProposedPlanParser {
    pub(super) fn new() -> Self {
        Self {
            active_tag: false,
            detect_tag: true,
            line_buffer: String::new(),
        }
    }

    pub(super) fn push_str(&mut self, delta: &str) -> Vec<PlanSegment> {
        let mut parsed = Vec::new();
        let mut run = String::new();

        for ch in delta.chars() {
            if self.detect_tag {
                if !run.is_empty() {
                    self.push_text(std::mem::take(&mut run), &mut parsed);
                }
                self.line_buffer.push(ch);
                if ch == '\n' {
                    self.finish_line(&mut parsed);
                    continue;
                }
                let slug = self.line_buffer.trim_start();
                if slug.is_empty() || is_tag_prefix(slug) {
                    continue;
                }
                let buffered = std::mem::take(&mut self.line_buffer);
                self.detect_tag = false;
                self.push_text(buffered, &mut parsed);
            } else {
                run.push(ch);
                if ch == '\n' {
                    self.push_text(std::mem::take(&mut run), &mut parsed);
                    self.detect_tag = true;
                }
            }
        }

        if !run.is_empty() {
            self.push_text(run, &mut parsed);
        }
        merge_segments(&mut parsed);
        parsed
    }

    pub(super) fn finish(&mut self) -> Vec<PlanSegment> {
        let mut parsed = Vec::new();
        if !self.line_buffer.is_empty() {
            let buffered = std::mem::take(&mut self.line_buffer);
            let slug = buffered.trim();
            if !self.active_tag && slug == OPEN_TAG {
                self.active_tag = true;
            } else if self.active_tag && slug == CLOSE_TAG {
                self.active_tag = false;
            } else {
                self.push_text(buffered, &mut parsed);
            }
        }
        self.active_tag = false;
        self.detect_tag = true;
        merge_segments(&mut parsed);
        parsed
    }

    fn finish_line(&mut self, parsed: &mut Vec<PlanSegment>) {
        let line = std::mem::take(&mut self.line_buffer);
        let slug = line.trim();
        if !self.active_tag && slug == OPEN_TAG {
            self.active_tag = true;
            self.detect_tag = true;
            return;
        }
        if self.active_tag && slug == CLOSE_TAG {
            self.active_tag = false;
            self.detect_tag = true;
            return;
        }
        self.detect_tag = true;
        self.push_text(line, parsed);
    }

    fn push_text(&self, text: String, parsed: &mut Vec<PlanSegment>) {
        if text.is_empty() {
            return;
        }
        if self.active_tag {
            parsed.push(PlanSegment::Plan(text));
        } else {
            parsed.push(PlanSegment::Visible(text));
        }
    }
}

pub(super) fn strip_proposed_plan_blocks(text: &str) -> String {
    let mut parser = ProposedPlanParser::new();
    let mut visible = String::new();
    for segment in parser.push_str(text).into_iter().chain(parser.finish()) {
        if let PlanSegment::Visible(text) = segment {
            visible.push_str(&text);
        }
    }
    visible
}

fn is_tag_prefix(slug: &str) -> bool {
    let slug = slug.trim_end();
    OPEN_TAG.starts_with(slug) || CLOSE_TAG.starts_with(slug)
}

fn merge_segments(segments: &mut Vec<PlanSegment>) {
    let mut merged: Vec<PlanSegment> = Vec::with_capacity(segments.len());
    for segment in segments.drain(..) {
        match (merged.last_mut(), segment) {
            (Some(PlanSegment::Visible(existing)), PlanSegment::Visible(next)) => {
                existing.push_str(&next)
            }
            (Some(PlanSegment::Plan(existing)), PlanSegment::Plan(next)) => {
                existing.push_str(&next)
            }
            (_, segment) => merged.push(segment),
        }
    }
    *segments = merged;
}

#[cfg(test)]
mod tests {
    use super::{PlanSegment, ProposedPlanParser, strip_proposed_plan_blocks};

    #[test]
    fn streams_plan_segments_across_chunks() {
        let mut parser = ProposedPlanParser::new();
        assert_eq!(
            parser.push_str("Intro\n<prop"),
            vec![PlanSegment::Visible("Intro\n".to_owned())]
        );
        assert_eq!(
            parser.push_str("osed_plan>\n- step 1\n</proposed_plan>\nOutro"),
            vec![
                PlanSegment::Plan("- step 1\n".to_owned()),
                PlanSegment::Visible("Outro".to_owned()),
            ]
        );
        assert!(parser.finish().is_empty());
    }

    #[test]
    fn requires_standalone_plan_tags() {
        let mut parser = ProposedPlanParser::new();
        assert_eq!(
            parser.push_str("  <proposed_plan> extra\n"),
            vec![PlanSegment::Visible("  <proposed_plan> extra\n".to_owned())]
        );
        assert!(parser.finish().is_empty());
    }

    #[test]
    fn closes_unterminated_plan_and_strips_blocks() {
        let mut parser = ProposedPlanParser::new();
        let mut segments = parser.push_str("<proposed_plan>\n- step 1");
        segments.extend(parser.finish());
        assert_eq!(segments, vec![PlanSegment::Plan("- step 1".to_owned())]);
        assert_eq!(
            strip_proposed_plan_blocks("before\n<proposed_plan>\n- step\n</proposed_plan>\nafter"),
            "before\nafter"
        );
    }
}
