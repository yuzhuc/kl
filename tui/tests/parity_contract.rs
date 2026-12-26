use kl_tui::keymap::{Action, KeyChord, KeyContext, Resolution, RuntimeKeymap};
use kl_tui::motion::{
    ACTIVITY_BLINK_INTERVAL, LOADING_FRAME_INTERVAL, LOGO_FADE, LOGO_LOOP, SHIMMER_PERIOD,
    TARGET_FRAME_INTERVAL,
};
use kl_tui::ui::empty_state::{
    EMPTY_STATE_REPLAY_SPIN, EMPTY_STATE_SETTLED_PHASE, EMPTY_STATE_SPIN_DURATION,
    EMPTY_STATE_STATIC_OPACITY, FRAME_INTERVAL, MAX_STAGE_COLUMNS, MAX_STAGE_ROWS, MIN_STAGE_ROWS,
    STAGE_ROWS,
};
use serde_json::Value;

const MANIFEST: &str = include_str!("../parity/codex-main.json");

fn contract() -> Value {
    serde_json::from_str::<Value>(MANIFEST).unwrap()["contract"].clone()
}

#[test]
fn verified_manifest_matches_motion_contract_implemented_by_kl() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    assert_eq!(manifest["schema"], 1);
    assert_eq!(manifest["repository"], "https://github.com/openai/codex");
    assert_eq!(
        manifest["reference_commit"].as_str().unwrap().len(),
        40,
        "reference commit must be a full git SHA"
    );
    assert_eq!(
        manifest["codex_tui_tree"].as_str().unwrap().len(),
        40,
        "TUI tree must be a full git tree SHA"
    );

    let contract = contract();
    assert_eq!(
        contract["target_frame_interval_ns"].as_u64().unwrap(),
        TARGET_FRAME_INTERVAL.as_nanos() as u64
    );
    assert_eq!(
        contract["loading_frame_interval_ms"].as_u64().unwrap(),
        LOADING_FRAME_INTERVAL.as_millis() as u64
    );
    assert_eq!(
        contract["activity_blink_interval_ms"].as_u64().unwrap(),
        ACTIVITY_BLINK_INTERVAL.as_millis() as u64
    );
    assert_eq!(
        contract["shimmer_period_ms"].as_u64().unwrap(),
        SHIMMER_PERIOD.as_millis() as u64
    );
    assert_eq!(
        contract["logo_fade_ms"].as_u64().unwrap(),
        LOGO_FADE.as_millis() as u64
    );
    assert_eq!(
        contract["logo_loop_ms"].as_u64().unwrap(),
        LOGO_LOOP.as_millis() as u64
    );
    assert_eq!(
        contract["logo_static_opacity_permille"].as_u64().unwrap(),
        (EMPTY_STATE_STATIC_OPACITY * 1000.0).round() as u64
    );
    assert_eq!(
        contract["empty_state_frame_interval_ms"].as_u64().unwrap(),
        FRAME_INTERVAL.as_millis() as u64
    );
    assert_eq!(
        contract["empty_state_spin_duration_ms"].as_u64().unwrap(),
        EMPTY_STATE_SPIN_DURATION.as_millis() as u64
    );
    assert_eq!(
        contract["empty_state_replay_spin_ms"].as_u64().unwrap(),
        EMPTY_STATE_REPLAY_SPIN.as_millis() as u64
    );
    assert_eq!(
        contract["empty_state_settled_phase_permille"]
            .as_u64()
            .unwrap(),
        (EMPTY_STATE_SETTLED_PHASE * 1000.0).round() as u64
    );
    assert_eq!(
        contract["empty_state_stage_rows"].as_u64().unwrap(),
        u64::from(STAGE_ROWS)
    );
    assert_eq!(
        contract["empty_state_min_stage_rows"].as_u64().unwrap(),
        u64::from(MIN_STAGE_ROWS)
    );
    assert_eq!(
        contract["empty_state_max_columns"].as_u64().unwrap(),
        u64::from(MAX_STAGE_COLUMNS)
    );
    assert_eq!(
        contract["empty_state_max_rows"].as_u64().unwrap(),
        u64::from(MAX_STAGE_ROWS)
    );
}

#[test]
fn default_keymap_covers_every_kl_runtime_context() {
    let keymap = RuntimeKeymap::defaults();
    for context in [
        KeyContext::Composer,
        KeyContext::Editor,
        KeyContext::Chat,
        KeyContext::Popup,
        KeyContext::VimNormal,
        KeyContext::VimOperator,
        KeyContext::VimSearch,
        KeyContext::VimTextObject,
        KeyContext::List,
        KeyContext::History,
        KeyContext::Pager,
        KeyContext::Approval,
        KeyContext::Prompt,
        KeyContext::UserInput,
    ] {
        assert!(
            keymap.hint(context, Action::Close).is_some()
                || keymap.hint(context, Action::Accept).is_some()
                || keymap.hint(context, Action::VimCancel).is_some()
                || keymap.hint(context, Action::SkipQuestion).is_some()
                || (context == KeyContext::Editor && keymap.hint(context, Action::Yank).is_some()),
            "context {} has no terminal action",
            context.config_name()
        );
    }
    assert!(keymap.hint(KeyContext::Global, Action::Interrupt).is_some());
    let composer = [KeyContext::Composer, KeyContext::Global];
    assert_eq!(
        keymap.resolve(&composer, &[], &KeyChord::parse("enter").unwrap()),
        Resolution::Matched(Action::Submit)
    );
    assert_eq!(
        keymap.resolve(&composer, &[], &KeyChord::parse("ctrl+t").unwrap()),
        Resolution::Matched(Action::OpenTranscript)
    );
}
