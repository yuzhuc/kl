//! Persistent reasoning mode commands.

use super::*;

impl AppState {
    pub(super) fn persistent_supported(&self) -> bool {
        self.reasoning_efforts
            .iter()
            .any(|effort| *effort == ReasoningEffort::Persistent)
    }

    pub(super) fn available_efforts(&self) -> Vec<String> {
        let advertised = self
            .reasoning_efforts
            .iter()
            .filter(|effort| **effort != ReasoningEffort::Default)
            .map(|effort| effort.as_str().to_owned())
            .collect::<Vec<_>>();
        if advertised.is_empty() {
            EFFORT_LEVELS
                .iter()
                .map(|level| (*level).to_owned())
                .collect()
        } else {
            advertised
        }
    }

    pub(super) fn command_persistent(&mut self, args: &str) -> Vec<AppAction> {
        if !args.trim().is_empty() {
            self.items.push(ChatItem {
                kind: ChatItemKind::Error("usage: /persistent".to_owned()),
            });
            return Vec::new();
        }
        if self.reasoning_effort.eq_ignore_ascii_case("persistent") {
            let levels = self.available_efforts();
            let next = self
                .effort_before_persistent
                .take()
                .filter(|effort| {
                    effort != "persistent" && levels.iter().any(|level| level == effort)
                })
                .or_else(|| levels.iter().find(|level| *level != "persistent").cloned());
            let Some(next) = next else {
                self.items.push(ChatItem {
                    kind: ChatItemKind::Error(format!(
                        "no non-persistent reasoning effort is available for {}",
                        self.snapshot.model
                    )),
                });
                return Vec::new();
            };
            self.reasoning_effort = next.clone();
            self.items.push(ChatItem {
                kind: ChatItemKind::Info(format!(
                    "persistent mode disabled; reasoning effort: {next}"
                )),
            });
            return vec![AppAction::SetEffort(Some(next))];
        }
        if !self.persistent_supported() {
            self.items.push(ChatItem {
                kind: ChatItemKind::Error(format!(
                    "persistent mode is unavailable for {}/{}; advertise \"persistent\" in its reasoning_efforts",
                    self.snapshot.provider, self.snapshot.model
                )),
            });
            return Vec::new();
        }
        self.effort_before_persistent = Some(self.reasoning_effort.clone());
        self.reasoning_effort = "persistent".to_owned();
        self.items.push(ChatItem {
            kind: ChatItemKind::Info("persistent mode enabled".to_owned()),
        });
        vec![AppAction::SetEffort(Some("persistent".to_owned()))]
    }
}
