//! Desktop notifications emitted through terminal control sequences.

use crate::config::{NotificationCondition, NotificationMethod, NotificationSettings};
use std::io::{self, Write};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotificationKind {
    AgentTurnComplete,
    ApprovalRequested,
    AsyncQuestion,
}

impl NotificationKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AgentTurnComplete => "agent-turn-complete",
            Self::ApprovalRequested => "approval-requested",
            Self::AsyncQuestion => "async-question",
        }
    }
}

pub fn should_emit(settings: &NotificationSettings, kind: NotificationKind, focused: bool) -> bool {
    settings.notifications.allows(kind.as_str())
        && match settings.condition {
            NotificationCondition::Unfocused => !focused,
            NotificationCondition::Always => true,
        }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WireMethod {
    Osc9,
    Osc777,
    Bel,
}

#[derive(Debug)]
pub struct NotificationBackend {
    method: WireMethod,
    max_body_bytes: usize,
    dcs_passthrough: bool,
    failed: bool,
}

impl NotificationBackend {
    pub fn new(settings: &NotificationSettings) -> Self {
        Self::from_env(settings.method, |name| std::env::var(name).ok())
    }

    fn from_env(method: NotificationMethod, get: impl Fn(&str) -> Option<String>) -> Self {
        let term = get("TERM").unwrap_or_default().to_ascii_lowercase();
        let term_program = get("TERM_PROGRAM").unwrap_or_default().to_ascii_lowercase();
        let ghostty = term_program.contains("ghostty") || term.contains("ghostty");
        let supports_osc9 = ghostty
            || term_program.contains("iterm")
            || term_program.contains("wezterm")
            || term_program.contains("warp")
            || term_program.contains("kitty")
            || term.contains("kitty")
            || term.contains("wezterm");
        let method = match method {
            NotificationMethod::Auto if supports_osc9 => WireMethod::Osc9,
            NotificationMethod::Auto => WireMethod::Bel,
            NotificationMethod::Osc9 => WireMethod::Osc9,
            NotificationMethod::Osc777 => WireMethod::Osc777,
            NotificationMethod::Bel => WireMethod::Bel,
        };
        Self {
            method,
            max_body_bytes: if ghostty { 255 } else { usize::MAX },
            dcs_passthrough: get("TMUX").is_some_and(|value| !value.trim().is_empty()),
            failed: false,
        }
    }

    pub fn notify(&mut self, message: &str) {
        if self.failed {
            return;
        }
        let sequence = encode_notification(
            self.method,
            message,
            self.max_body_bytes,
            self.dcs_passthrough,
        );
        let mut stdout = io::stdout().lock();
        if stdout
            .write_all(sequence.as_bytes())
            .and_then(|()| stdout.flush())
            .is_err()
        {
            self.failed = true;
        }
    }
}

fn encode_notification(
    method: WireMethod,
    message: &str,
    max_body_bytes: usize,
    dcs_passthrough: bool,
) -> String {
    let message = sanitize_notification(message, max_body_bytes);
    let sequence = match method {
        WireMethod::Osc9 => format!("\x1b]9;{message}\x07"),
        WireMethod::Osc777 => format!("\x1b]777;notify;KL;{message}\x1b\\"),
        WireMethod::Bel => "\x07".to_owned(),
    };
    if dcs_passthrough {
        format!("\x1bPtmux;{}\x1b\\", sequence.replace('\x1b', "\x1b\x1b"))
    } else {
        sequence
    }
}

fn sanitize_notification(message: &str, max_body_bytes: usize) -> String {
    let mut normalized = String::new();
    for ch in message.chars() {
        if ch.is_control() {
            normalized.push(' ');
        } else if ch == ';' {
            normalized.push('；');
        } else {
            normalized.push(ch);
        }
    }
    truncate_utf8_bytes(&normalized, max_body_bytes)
}

fn truncate_utf8_bytes(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_owned();
    }
    if max_bytes == 0 {
        return String::new();
    }
    const ELLIPSIS: char = '…';
    let limit = max_bytes.saturating_sub(ELLIPSIS.len_utf8());
    let mut end = 0;
    for (index, ch) in text.char_indices() {
        let next = index + ch.len_utf8();
        if next > limit {
            break;
        }
        end = next;
    }
    let mut truncated = text[..end].to_owned();
    truncated.push(ELLIPSIS);
    truncated
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Notifications;
    use std::collections::HashMap;

    fn settings(
        notifications: Notifications,
        method: NotificationMethod,
        condition: NotificationCondition,
    ) -> NotificationSettings {
        NotificationSettings {
            notifications,
            method,
            condition,
        }
    }

    fn env(values: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let values = values
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect::<HashMap<_, _>>();
        move |name| values.get(name).cloned()
    }

    #[test]
    fn notification_conditions_and_filters_match_codex_semantics() {
        let unfocused = settings(
            Notifications::Enabled(true),
            NotificationMethod::Auto,
            NotificationCondition::Unfocused,
        );
        assert!(!should_emit(
            &unfocused,
            NotificationKind::AgentTurnComplete,
            true
        ));
        assert!(should_emit(
            &unfocused,
            NotificationKind::AgentTurnComplete,
            false
        ));

        let custom = settings(
            Notifications::Custom(vec!["approval-requested".to_owned()]),
            NotificationMethod::Auto,
            NotificationCondition::Always,
        );
        assert!(should_emit(
            &custom,
            NotificationKind::ApprovalRequested,
            true
        ));
        assert!(!should_emit(
            &custom,
            NotificationKind::AgentTurnComplete,
            false
        ));
    }

    #[test]
    fn notification_sequences_escape_controls_and_wrap_tmux() {
        assert_eq!(
            encode_notification(WireMethod::Osc9, "done\x07\x1b", usize::MAX, false),
            "\x1b]9;done  \x07"
        );
        assert_eq!(
            encode_notification(WireMethod::Osc777, "cargo test; clean", usize::MAX, false),
            "\x1b]777;notify;KL;cargo test； clean\x1b\\"
        );
        assert_eq!(
            encode_notification(WireMethod::Osc9, "done", usize::MAX, true),
            "\x1bPtmux;\x1b\x1b]9;done\x07\x1b\\"
        );
        assert_eq!(
            encode_notification(WireMethod::Bel, "ignored", usize::MAX, false),
            "\x07"
        );
    }

    #[test]
    fn notification_body_truncates_at_utf8_boundaries() {
        let message = format!("{}🦀{}", "a".repeat(250), "b".repeat(20));
        let encoded = encode_notification(WireMethod::Osc9, &message, 255, false);
        assert!(encoded.ends_with("…\x07"));
        assert!(encoded.len() <= 255 + "\x1b]9;\x07".len());
        assert!(encoded.is_char_boundary(encoded.len() - 1));
    }

    #[test]
    fn auto_method_uses_osc9_only_for_supported_terminals() {
        let osc9 = NotificationBackend::from_env(
            NotificationMethod::Auto,
            env(&[("TERM_PROGRAM", "WezTerm")]),
        );
        assert_eq!(osc9.method, WireMethod::Osc9);

        let bel = NotificationBackend::from_env(
            NotificationMethod::Auto,
            env(&[("TERM_PROGRAM", "Apple_Terminal")]),
        );
        assert_eq!(bel.method, WireMethod::Bel);

        let ghostty = NotificationBackend::from_env(
            NotificationMethod::Auto,
            env(&[
                ("TERM_PROGRAM", "ghostty"),
                ("TMUX", "/tmp/tmux-1000/default,1,0"),
            ]),
        );
        assert_eq!(ghostty.method, WireMethod::Osc9);
        assert_eq!(ghostty.max_body_bytes, 255);
        assert!(ghostty.dcs_passthrough);
    }
}
