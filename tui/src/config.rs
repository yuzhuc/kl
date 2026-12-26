//! KL TUI preferences loaded from `~/.kl/tui.toml` before terminal setup.

use crate::keymap::{BindingSpec, RuntimeKeymap};
use crate::motion::MotionMode;
use crate::theme::{self, Theme, ThemeToml};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum StatusLineItem {
    Model,
    Effort,
    Permissions,
    Context,
    Session,
    Workspace,
    Goal,
    Cost,
    State,
}

impl StatusLineItem {
    pub const ALL: [Self; 9] = [
        Self::Model,
        Self::Effort,
        Self::Permissions,
        Self::Context,
        Self::Session,
        Self::Workspace,
        Self::Goal,
        Self::Cost,
        Self::State,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Model => "model",
            Self::Effort => "effort",
            Self::Permissions => "permissions",
            Self::Context => "context",
            Self::Session => "session",
            Self::Workspace => "workspace",
            Self::Goal => "goal",
            Self::Cost => "cost",
            Self::State => "state",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        let value = value.trim().to_ascii_lowercase();
        Self::ALL
            .into_iter()
            .find(|item| item.as_str() == value.as_str())
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Model => "Model",
            Self::Effort => "Effort",
            Self::Permissions => "Permissions",
            Self::Context => "Context",
            Self::Session => "Session",
            Self::Workspace => "Workspace",
            Self::Goal => "Goal",
            Self::Cost => "Cost",
            Self::State => "Run state",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Model => "current provider and model",
            Self::Effort => "current reasoning effort",
            Self::Permissions => "approval mode or read-only state",
            Self::Context => "context window usage percentage",
            Self::Session => "session name or short id",
            Self::Workspace => "current workspace folder",
            Self::Goal => "goal status when a goal exists",
            Self::Cost => "accumulated turn cost",
            Self::State => "idle, working, or connection state",
        }
    }
}

pub fn default_status_line() -> Vec<StatusLineItem> {
    vec![
        StatusLineItem::Model,
        StatusLineItem::Effort,
        StatusLineItem::Permissions,
        StatusLineItem::Context,
        StatusLineItem::Goal,
    ]
}

pub fn default_terminal_title() -> Vec<StatusLineItem> {
    vec![StatusLineItem::Session, StatusLineItem::State]
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum NotificationMethod {
    #[default]
    Auto,
    Osc9,
    Osc777,
    Bel,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum NotificationCondition {
    #[default]
    Unfocused,
    Always,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum Notifications {
    Enabled(bool),
    Custom(Vec<String>),
}

impl Default for Notifications {
    fn default() -> Self {
        Self::Enabled(true)
    }
}

impl Notifications {
    pub fn allows(&self, kind: &str) -> bool {
        match self {
            Self::Enabled(enabled) => *enabled,
            Self::Custom(allowed) => allowed.iter().any(|value| value.trim() == kind),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct NotificationSettings {
    #[serde(default)]
    pub notifications: Notifications,
    #[serde(default)]
    pub method: NotificationMethod,
    #[serde(default)]
    pub condition: NotificationCondition,
}

#[derive(Clone, Debug)]
pub struct Preferences {
    pub theme: Theme,
    pub motion: MotionMode,
    pub keymap: RuntimeKeymap,
    pub status_line: Vec<StatusLineItem>,
    pub terminal_title: Vec<StatusLineItem>,
    pub raw_output_mode: bool,
    pub fullscreen_transcript: bool,
    pub notifications: NotificationSettings,
    pub animations_configured: bool,
    pub screen_reader_detection_done: Option<bool>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme: Theme::default(),
            motion: MotionMode::Animated,
            keymap: RuntimeKeymap::defaults(),
            status_line: default_status_line(),
            terminal_title: default_terminal_title(),
            raw_output_mode: false,
            fullscreen_transcript: true,
            notifications: NotificationSettings::default(),
            animations_configured: false,
            screen_reader_detection_done: None,
        }
    }
}

impl Preferences {
    pub fn load(home: &Path) -> Result<Self, String> {
        let path = home.join("tui.toml");
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(error) => return Err(format!("cannot read {}: {error}", path.display())),
        };
        let file = toml::from_str::<FileConfig>(&text)
            .map_err(|error| format!("invalid {}: {error}", path.display()))?;
        let keymap = RuntimeKeymap::defaults()
            .with_overrides(&file.keymap)
            .map_err(|error| format!("invalid {}: {error}", path.display()))?;
        Ok(Self {
            theme: theme::from_toml(file.theme),
            motion: MotionMode::from_animations_enabled(file.ui.animations.unwrap_or(true)),
            keymap,
            status_line: file.ui.status_line.unwrap_or_else(default_status_line),
            terminal_title: file
                .ui
                .terminal_title
                .unwrap_or_else(default_terminal_title),
            raw_output_mode: file.ui.raw_output_mode,
            fullscreen_transcript: file.ui.fullscreen_transcript,
            notifications: NotificationSettings {
                notifications: file.ui.notifications,
                method: file.ui.notification_method,
                condition: file.ui.notification_condition,
            },
            animations_configured: file.ui.animations.is_some(),
            screen_reader_detection_done: file.ui.screen_reader_detection_done,
        })
    }
}

pub fn save_fullscreen_transcript(home: &Path, fullscreen: bool) -> Result<(), String> {
    let path = home.join("tui.toml");
    let mut document = match std::fs::read_to_string(&path) {
        Ok(text) => text
            .parse::<toml_edit::DocumentMut>()
            .map_err(|error| format!("invalid {}: {error}", path.display()))?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => toml_edit::DocumentMut::new(),
        Err(error) => return Err(format!("cannot read {}: {error}", path.display())),
    };
    let root = document.as_table_mut();
    let ui = root
        .entry("ui")
        .or_insert(toml_edit::Item::Table(toml_edit::Table::new()))
        .as_table_mut()
        .ok_or_else(|| format!("invalid {}: `ui` must be a table", path.display()))?;
    ui["fullscreen_transcript"] = toml_edit::value(fullscreen);
    std::fs::create_dir_all(home)
        .map_err(|error| format!("cannot create {}: {error}", home.display()))?;
    std::fs::write(&path, document.to_string())
        .map_err(|error| format!("cannot write {}: {error}", path.display()))
}

pub fn save_ui_preferences(
    home: &Path,
    status_line: &[StatusLineItem],
    terminal_title: &[StatusLineItem],
) -> Result<(), String> {
    let path = home.join("tui.toml");
    let mut root = match std::fs::read_to_string(&path) {
        Ok(text) => toml::from_str::<toml::Value>(&text)
            .map_err(|error| format!("invalid {}: {error}", path.display()))?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            toml::Value::Table(Default::default())
        }
        Err(error) => return Err(format!("cannot read {}: {error}", path.display())),
    };
    let root = root
        .as_table_mut()
        .ok_or_else(|| format!("invalid {}: root must be a table", path.display()))?;
    let ui = root
        .entry("ui".to_owned())
        .or_insert_with(|| toml::Value::Table(Default::default()))
        .as_table_mut()
        .ok_or_else(|| format!("invalid {}: `ui` must be a table", path.display()))?;
    ui.insert(
        "status_line".to_owned(),
        toml::Value::Array(
            status_line
                .iter()
                .map(|item| toml::Value::String(item.as_str().to_owned()))
                .collect(),
        ),
    );
    ui.insert(
        "terminal_title".to_owned(),
        toml::Value::Array(
            terminal_title
                .iter()
                .map(|item| toml::Value::String(item.as_str().to_owned()))
                .collect(),
        ),
    );
    std::fs::create_dir_all(home)
        .map_err(|error| format!("cannot create {}: {error}", home.display()))?;
    let text = toml::to_string_pretty(&root)
        .map_err(|error| format!("cannot serialize {}: {error}", path.display()))?;
    std::fs::write(&path, text).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

#[derive(Debug, Deserialize, Default)]
struct FileConfig {
    theme: Option<ThemeToml>,
    #[serde(default)]
    ui: UiConfig,
    #[serde(default)]
    keymap: BTreeMap<String, BTreeMap<String, BindingSpec>>,
}

#[derive(Debug, Deserialize)]
struct UiConfig {
    #[serde(default)]
    animations: Option<bool>,
    #[serde(default)]
    status_line: Option<Vec<StatusLineItem>>,
    #[serde(default)]
    terminal_title: Option<Vec<StatusLineItem>>,
    #[serde(default, alias = "raw_output")]
    raw_output_mode: bool,
    #[serde(default = "default_fullscreen_transcript")]
    fullscreen_transcript: bool,
    #[serde(default)]
    notifications: Notifications,
    #[serde(default)]
    notification_method: NotificationMethod,
    #[serde(default)]
    notification_condition: NotificationCondition,
    #[serde(default)]
    screen_reader_detection_done: Option<bool>,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            animations: None,
            status_line: None,
            terminal_title: None,
            raw_output_mode: false,
            fullscreen_transcript: true,
            notifications: Notifications::default(),
            notification_method: NotificationMethod::default(),
            notification_condition: NotificationCondition::default(),
            screen_reader_detection_done: None,
        }
    }
}

fn default_fullscreen_transcript() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_uses_defaults() {
        let home = tempfile::tempdir().unwrap();
        let preferences = Preferences::load(home.path()).unwrap();
        assert_eq!(preferences.motion, MotionMode::Animated);
        assert_eq!(preferences.theme.name, "codex");
    }

    #[test]
    fn fullscreen_transcript_defaults_true_and_loads_false() {
        let home = tempfile::tempdir().unwrap();
        assert!(
            Preferences::load(home.path())
                .unwrap()
                .fullscreen_transcript
        );

        std::fs::write(
            home.path().join("tui.toml"),
            "[ui]\nfullscreen_transcript = false\n",
        )
        .unwrap();
        assert!(
            !Preferences::load(home.path())
                .unwrap()
                .fullscreen_transcript
        );
    }

    #[test]
    fn saving_fullscreen_transcript_preserves_unrelated_config() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("tui.toml");
        std::fs::write(
            &path,
            "# keep this comment\n[ui]\nanimations = false\nraw_output_mode = true\n\n[keymap.composer]\nsubmit = \"ctrl+o\"\n",
        )
        .unwrap();

        save_fullscreen_transcript(home.path(), false).unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("# keep this comment"), "{saved}");
        let preferences = Preferences::load(home.path()).unwrap();
        assert!(!preferences.fullscreen_transcript);
        assert!(preferences.raw_output_mode);
        assert_eq!(preferences.motion, MotionMode::Reduced);

        save_fullscreen_transcript(home.path(), true).unwrap();
        assert!(
            Preferences::load(home.path())
                .unwrap()
                .fullscreen_transcript
        );
    }

    #[test]
    fn saving_fullscreen_transcript_rejects_malformed_config() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("tui.toml");
        std::fs::write(&path, "[invalid\n").unwrap();
        assert!(save_fullscreen_transcript(home.path(), false).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[invalid\n");
    }

    #[test]
    fn loads_animation_and_keymap_overrides() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(
            home.path().join("tui.toml"),
            r#"
[ui]
animations = false

[keymap.composer]
submit = "ctrl+o"
newline = "none"

[keymap.editor]
kill_whole_line = "ctrl+shift+u"
yank = "f10"
move_line_start = "f9"
"#,
        )
        .unwrap();
        let preferences = Preferences::load(home.path()).unwrap();
        assert_eq!(preferences.motion, MotionMode::Reduced);

        use crate::keymap::{Action, KeyChord, KeyContext, Resolution};
        let scopes = [KeyContext::Composer, KeyContext::Editor, KeyContext::Global];
        for (binding, action) in [
            ("ctrl+shift+u", Action::KillWholeLine),
            ("f10", Action::Yank),
            ("f9", Action::Home),
        ] {
            assert_eq!(
                preferences
                    .keymap
                    .resolve(&scopes, &[], &KeyChord::parse(binding).unwrap(),),
                Resolution::Matched(action),
                "{binding}"
            );
        }
        assert_eq!(
            preferences
                .keymap
                .resolve(&scopes, &[], &KeyChord::parse("shift+enter").unwrap(),),
            Resolution::NoMatch
        );
    }

    #[test]
    fn loads_shared_leader_from_toml() {
        use crate::keymap::{Action, KeyChord, KeyContext, Resolution};

        let home = tempfile::tempdir().unwrap();
        std::fs::write(
            home.path().join("tui.toml"),
            "[keymap.global]\nleader = \"f6\"\n",
        )
        .unwrap();
        let keymap = Preferences::load(home.path()).unwrap().keymap;
        let scopes = [KeyContext::Composer, KeyContext::Global];
        let leader = KeyChord::parse("f6").unwrap();
        assert_eq!(keymap.resolve(&scopes, &[], &leader), Resolution::Prefix);
        assert_eq!(
            keymap.resolve(&scopes, &[leader], &KeyChord::parse("a").unwrap()),
            Resolution::Matched(Action::OpenAgents)
        );
        assert_eq!(
            keymap.resolve(&scopes, &[], &KeyChord::parse("ctrl+x").unwrap()),
            Resolution::NoMatch
        );
    }

    #[test]
    fn loads_chat_context_and_legacy_composer_alias() {
        use crate::keymap::{Action, KeyChord, KeyContext, Resolution};

        let home = tempfile::tempdir().unwrap();
        std::fs::write(
            home.path().join("tui.toml"),
            r#"
[keymap.chat]
next_permission_mode = "f8"
skip_question = "f9"
scroll_up = "f5"
scroll_down = "f6"
interrupt_turn = "f4"
submit = "ctrl+o"
"#,
        )
        .unwrap();
        let keymap = Preferences::load(home.path()).unwrap().keymap;
        let scopes = [KeyContext::Chat, KeyContext::Composer, KeyContext::Global];
        for (key, action) in [
            ("f8", Action::NextPermissionMode),
            ("f9", Action::SkipQuestion),
            ("f5", Action::ScrollUp),
            ("f6", Action::ScrollDown),
            ("f4", Action::Close),
            ("ctrl+o", Action::Submit),
        ] {
            assert_eq!(
                keymap.resolve(&scopes, &[], &KeyChord::parse(key).unwrap()),
                Resolution::Matched(action),
                "{key}"
            );
        }
        assert_eq!(
            keymap.resolve(&scopes, &[], &KeyChord::parse("enter").unwrap()),
            Resolution::NoMatch
        );
    }

    #[test]
    fn invalid_leader_fails_before_terminal_setup() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(
            home.path().join("tui.toml"),
            "[keymap.global]\nleader = \"x\"\n",
        )
        .unwrap();
        let error = Preferences::load(home.path()).unwrap_err();
        assert!(error.contains("ordinary text input"), "{error}");
    }

    #[test]
    fn loads_raw_output_mode_for_startup_scrollback() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(
            home.path().join("tui.toml"),
            "[ui]\nraw_output_mode = true\n",
        )
        .unwrap();
        assert!(Preferences::load(home.path()).unwrap().raw_output_mode);

        std::fs::write(home.path().join("tui.toml"), "[ui]\nraw_output = true\n").unwrap();
        assert!(Preferences::load(home.path()).unwrap().raw_output_mode);
    }

    #[test]
    fn loads_status_line_and_terminal_title_items() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(
            home.path().join("tui.toml"),
            r#"
[ui]
status_line = ["model", "context", "state"]
terminal_title = ["session"]
"#,
        )
        .unwrap();
        let preferences = Preferences::load(home.path()).unwrap();
        assert_eq!(
            preferences.status_line,
            vec![
                StatusLineItem::Model,
                StatusLineItem::Context,
                StatusLineItem::State
            ]
        );
        assert_eq!(preferences.terminal_title, vec![StatusLineItem::Session]);
    }

    #[test]
    fn saving_ui_preferences_preserves_theme_and_keymap() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(
            home.path().join("tui.toml"),
            r#"
[theme]
name = "light"

[keymap.composer]
submit = "f5"
"#,
        )
        .unwrap();
        save_ui_preferences(
            home.path(),
            &[StatusLineItem::Workspace, StatusLineItem::Cost],
            &[StatusLineItem::Session],
        )
        .unwrap();
        let preferences = Preferences::load(home.path()).unwrap();
        assert_eq!(preferences.theme.name, "light");
        assert_eq!(
            preferences.status_line,
            vec![StatusLineItem::Workspace, StatusLineItem::Cost]
        );
        assert_eq!(preferences.terminal_title, vec![StatusLineItem::Session]);
        let text = std::fs::read_to_string(home.path().join("tui.toml")).unwrap();
        assert!(text.contains("f5"), "{text}");
    }

    #[test]
    fn invalid_status_item_fails_before_terminal_setup() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(
            home.path().join("tui.toml"),
            "[ui]\nstatus_line = [\"not-a-real-item\"]\n",
        )
        .unwrap();
        let error = Preferences::load(home.path()).unwrap_err();
        assert!(error.contains("unknown variant"), "{error}");
    }

    #[test]
    fn invalid_keymap_fails_before_terminal_setup() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(
            home.path().join("tui.toml"),
            "[keymap.composer]\nsubmit = \"tab\"\n",
        )
        .unwrap();
        let error = Preferences::load(home.path()).unwrap_err();
        assert!(error.contains("ambiguous"), "{error}");
    }

    #[test]
    fn loads_terminal_notification_preferences() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(
            home.path().join("tui.toml"),
            r#"
[ui]
notifications = ["agent-turn-complete", "approval-requested"]
notification_method = "osc777"
notification_condition = "always"
"#,
        )
        .unwrap();
        let preferences = Preferences::load(home.path()).unwrap();
        assert!(
            preferences
                .notifications
                .notifications
                .allows("agent-turn-complete")
        );
        assert!(
            !preferences
                .notifications
                .notifications
                .allows("async-question")
        );
        assert_eq!(preferences.notifications.method, NotificationMethod::Osc777);
        assert_eq!(
            preferences.notifications.condition,
            NotificationCondition::Always
        );
    }

    #[test]
    fn invalid_notification_method_fails_before_terminal_setup() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(
            home.path().join("tui.toml"),
            "[ui]\nnotification_method = \"carrier-pigeon\"\n",
        )
        .unwrap();
        let error = Preferences::load(home.path()).unwrap_err();
        assert!(error.contains("unknown variant"), "{error}");
    }
}
