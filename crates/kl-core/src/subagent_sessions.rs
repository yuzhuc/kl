//! Persistent child sessions backed by the normal session/turn pipeline.

use super::*;
use kl_protocol::{
    SubagentActivity, SubagentActivityKind, SubagentCloseParams, SubagentCloseResult,
    SubagentGetParams, SubagentGetResult, SubagentInfo, SubagentInterruptParams,
    SubagentInterruptResult, SubagentListParams, SubagentListResult, SubagentMessageParams,
    SubagentMessageResult, SubagentResumeParams, SubagentResumeResult, SubagentSpawnParams,
    SubagentSpawnResult, SubagentStatus, SubagentWaitParams, SubagentWaitResult,
};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

const MAX_SUBAGENT_WAIT_SLICE_MS: u64 = 250;

fn preserve_current_session<T>(
    core: &mut Core,
    operation: impl FnOnce(&mut Core) -> Result<T, RpcError>,
) -> Result<T, RpcError> {
    let previous = core.current_session.clone();
    let result = operation(core);
    core.current_session = previous;
    result
}

fn ensure_subagent_meta(meta: &SessionMeta) -> Result<(), RpcError> {
    if meta.kind == kl_protocol::SessionKind::Subagent {
        Ok(())
    } else {
        Err(rpc_error(
            error_codes::INVALID_PARAMS,
            "session is not a subagent",
        ))
    }
}

fn subagent_status(meta: &SessionMeta, active_turn: Option<&str>) -> SubagentStatus {
    if meta.status.as_deref() == Some("closed") {
        return SubagentStatus::Closed;
    }
    if active_turn.is_some() {
        return match meta.turn_state.as_str() {
            TURN_STATE_WAITING_APPROVAL => SubagentStatus::WaitingApproval,
            TURN_STATE_WAITING_INPUT => SubagentStatus::WaitingInput,
            _ => SubagentStatus::Working,
        };
    }
    match meta.status.as_deref() {
        Some("completed") => SubagentStatus::Completed,
        Some("cancelled") => SubagentStatus::Cancelled,
        Some("failed") => SubagentStatus::Failed,
        Some("closed") => SubagentStatus::Closed,
        _ => SubagentStatus::Ready,
    }
}

fn info_for(meta: &SessionMeta, message_count: usize, active_turn: Option<String>) -> SubagentInfo {
    let status = subagent_status(meta, active_turn.as_deref());
    SubagentInfo {
        session_id: meta.id.clone(),
        parent_session_id: meta.parent_session_id.clone().unwrap_or_default(),
        name: meta.name.clone(),
        task: meta.task.clone(),
        last_message: meta.last_message.clone(),
        status,
        active_turn_id: active_turn,
        message_count,
        created_at: meta.created_at.clone(),
        updated_at: meta.updated_at.clone(),
    }
}

fn start_child_turn(core: &mut Core, session_id: &str, prompt: &str) -> Result<Value, RpcError> {
    let (provider, model) = core
        .sessions
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .get(session_id)
        .map(|state| (state.meta.provider.clone(), state.meta.model.clone()))
        .ok_or_else(|| {
            rpc_error(
                error_codes::SESSION_NOT_FOUND,
                format!("session not found: {session_id}"),
            )
        })?;
    core.turn_start_with(
        json!({
            "session_id": session_id,
            "prompt": prompt,
            "provider": provider,
            "model": model,
            "agent": AgentPreset::Explore.as_str(),
        }),
        false,
    )
}

impl Core {
    fn current_subagent_info(&self, session_id: &str) -> Result<SubagentInfo, RpcError> {
        let data = self.store.load(session_id).map_err(store_error)?;
        ensure_subagent_meta(&data.meta)?;
        let loaded = self
            .sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(session_id)
            .map(|state| (state.messages.len(), state.active_turn.clone()));
        let (message_count, active_turn) = loaded.unwrap_or((data.messages.len(), None));
        Ok(info_for(&data.meta, message_count, active_turn))
    }

    pub(super) fn subagent_spawn(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SubagentSpawnParams = parse_params(params, methods::SUBAGENT_SPAWN)?;
        let prompt = params.prompt.trim();
        if prompt.is_empty() {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "subagent prompt must not be empty",
            ));
        }
        let name = params.name.as_deref().map(str::trim);
        if name.is_some_and(|name| name.is_empty() || name.chars().count() > 160) {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "subagent name must be 1-160 characters",
            ));
        }
        preserve_current_session(self, |core| {
            let parent_id = core.resolve_session_id(params.parent_session_id.as_deref())?;
            core.ensure_session_loaded(&parent_id)?;
            let parent = core
                .sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .get(&parent_id)
                .map(|state| state.meta.clone())
                .ok_or_else(|| {
                    rpc_error(
                        error_codes::SESSION_NOT_FOUND,
                        format!("session not found: {parent_id}"),
                    )
                })?;
            if parent.kind != kl_protocol::SessionKind::Main {
                return Err(rpc_error(
                    error_codes::POLICY_DENIED,
                    "only main sessions can spawn subagents",
                ));
            }
            let effort = parent
                .reasoning_effort
                .as_deref()
                .unwrap_or(core.config.agent.reasoning_effort.as_str());
            let mut child = core
                .store
                .create_subagent(
                    &parent_id,
                    &parent.workspace,
                    &parent.provider,
                    &parent.model,
                    effort,
                    name,
                )
                .map_err(store_error)?;
            child.meta.prompt_cache_key = parent.prompt_cache_key.clone();
            core.store.save(&child).map_err(store_error)?;
            let child_id = child.meta.id.clone();
            let child_model = child.meta.model.clone();
            let child_reasoning_effort = child.meta.reasoning_effort.clone();
            let hook_context = match core.run_session_start_hook(
                &child_id,
                Path::new(&parent.workspace),
                "subagent",
            ) {
                Ok(context) => context,
                Err(error) => {
                    let _ = core.store.delete(&child_id);
                    return Err(error);
                }
            };
            let start_hook_prompts = hook_context.additional_context.clone();
            core.hub.register(&child_id, 0);
            core.sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .insert(
                    child_id.clone(),
                    SessionState {
                        meta: child.meta,
                        messages: Vec::new(),
                        context_start: 0,
                        hook_context,
                        active_turn: None,
                        approval_rules: child.approval_rules,
                        queue: VecDeque::new(),
                        goal: None,
                        goal_turn_started: None,
                        discovered_tools: discovered_tool_set(&child.discovered_tools),
                        permission_grants: Vec::new(),
                    },
                );
            if !start_hook_prompts.is_empty() {
                let _ = core.hub.emit(
                    &child_id,
                    CoreEvent::HookPrompt {
                        turn_id: None,
                        fragments: start_hook_prompts,
                    },
                );
            }
            let started = match start_child_turn(core, &child_id, prompt) {
                Ok(started) => started,
                Err(error) => {
                    core.sessions
                        .lock()
                        .unwrap_or_else(|error| error.into_inner())
                        .remove(&child_id);
                    let _ = core.store.delete(&child_id);
                    return Err(error);
                }
            };
            let turn_id = started["turn_id"].as_str().unwrap_or_default().to_owned();
            core.emit_subagent_activity(
                &parent_id,
                SubagentActivity {
                    event_id: format!("subagent-started-{child_id}"),
                    agent_session_id: child_id.clone(),
                    turn_id: Some(turn_id.clone()),
                    kind: SubagentActivityKind::Started,
                    model: Some(child_model),
                    reasoning_effort: child_reasoning_effort,
                    occurred_at_ms: unix_ms().max(0),
                },
            );
            Ok(to_value(SubagentSpawnResult {
                subagent: core.current_subagent_info(&child_id)?,
                turn_id,
            })?)
        })
    }

    pub(super) fn subagent_list(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SubagentListParams = parse_params(params, methods::SUBAGENT_LIST)?;
        let parent = params
            .parent_session_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let metas = self.store.list().map_err(store_error)?;
        let states = self
            .sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let mut subagents = Vec::new();
        for meta in metas {
            if meta.kind != kl_protocol::SessionKind::Subagent
                || parent.is_some_and(|parent| meta.parent_session_id.as_deref() != Some(parent))
            {
                continue;
            }
            if !params.include_closed && meta.status.as_deref() == Some("closed") {
                continue;
            }
            let state = states.get(&meta.id);
            let message_count = state
                .map(|state| state.messages.len())
                .unwrap_or(meta.message_count);
            let active_turn = state.and_then(|state| state.active_turn.clone());
            subagents.push(info_for(&meta, message_count, active_turn));
        }
        drop(states);
        to_value(SubagentListResult { subagents })
    }

    pub(super) fn subagent_get(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SubagentGetParams = parse_params(params, methods::SUBAGENT_GET)?;
        to_value(SubagentGetResult {
            subagent: self.current_subagent_info(&params.session_id)?,
        })
    }

    pub(super) fn subagent_message(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SubagentMessageParams = parse_params(params, methods::SUBAGENT_MESSAGE)?;
        let prompt = params.prompt.trim();
        if prompt.is_empty() {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "subagent message must not be empty",
            ));
        }
        preserve_current_session(self, |core| {
            core.ensure_session_loaded(&params.session_id)?;
            let (meta, active_turn) = core
                .sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .get(&params.session_id)
                .map(|state| (state.meta.clone(), state.active_turn.clone()))
                .ok_or_else(|| {
                    rpc_error(
                        error_codes::SESSION_NOT_FOUND,
                        format!("session not found: {}", params.session_id),
                    )
                })?;
            ensure_subagent_meta(&meta)?;
            if meta.status.as_deref() == Some("closed") {
                return Err(rpc_error(
                    error_codes::INVALID_PARAMS,
                    "subagent is closed; resume it before sending a message",
                ));
            }
            let (turn_id, steered) = if let Some(active_turn) = active_turn {
                let result = core.turn_steer(json!({
                    "session_id": params.session_id,
                    "prompt": prompt,
                }))?;
                (
                    result["turn_id"]
                        .as_str()
                        .unwrap_or(&active_turn)
                        .to_owned(),
                    result["steered"].as_bool().unwrap_or(false),
                )
            } else {
                let result = start_child_turn(core, &params.session_id, prompt)?;
                (
                    result["turn_id"].as_str().unwrap_or_default().to_owned(),
                    false,
                )
            };
            if let Some(parent_id) = meta.parent_session_id.as_deref() {
                core.emit_subagent_activity(
                    parent_id,
                    SubagentActivity {
                        event_id: format!("subagent-interacted-{}", uuid::Uuid::new_v4()),
                        agent_session_id: params.session_id.clone(),
                        turn_id: Some(turn_id.clone()),
                        kind: SubagentActivityKind::Interacted,
                        model: None,
                        reasoning_effort: None,
                        occurred_at_ms: unix_ms().max(0),
                    },
                );
            }
            Ok(to_value(SubagentMessageResult {
                subagent: core.current_subagent_info(&params.session_id)?,
                turn_id,
                steered,
            })?)
        })
    }

    pub(super) fn subagent_wait(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SubagentWaitParams = parse_params(params, methods::SUBAGENT_WAIT)?;
        let requested = Duration::from_millis(params.timeout_ms);
        // shortcut: a Core wait call yields after 250ms so the daemon cannot be
        // stalled; CLI/TUI clients poll until their own timeout.
        let slice = requested.min(Duration::from_millis(MAX_SUBAGENT_WAIT_SLICE_MS));
        let deadline = Instant::now() + slice;
        loop {
            let subagent = self.current_subagent_info(&params.session_id)?;
            let done = !matches!(
                subagent.status,
                SubagentStatus::Working
                    | SubagentStatus::WaitingApproval
                    | SubagentStatus::WaitingInput
            );
            if done {
                return to_value(SubagentWaitResult {
                    subagent,
                    done: true,
                    timed_out: false,
                });
            }
            if slice.is_zero() || Instant::now() >= deadline {
                return to_value(SubagentWaitResult {
                    subagent,
                    done: false,
                    timed_out: !slice.is_zero() && params.timeout_ms <= MAX_SUBAGENT_WAIT_SLICE_MS,
                });
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    pub(super) fn subagent_interrupt(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SubagentInterruptParams = parse_params(params, methods::SUBAGENT_INTERRUPT)?;
        preserve_current_session(self, |core| {
            core.ensure_session_loaded(&params.session_id)?;
            let (meta, active_turn) = core
                .sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .get(&params.session_id)
                .map(|state| (state.meta.clone(), state.active_turn.clone()))
                .ok_or_else(|| {
                    rpc_error(
                        error_codes::SESSION_NOT_FOUND,
                        format!("session not found: {}", params.session_id),
                    )
                })?;
            ensure_subagent_meta(&meta)?;
            let interrupted_turn = active_turn.clone();
            let interrupted = if let Some(turn_id) = active_turn {
                let result = core.turn_cancel(json!({
                    "session_id": &params.session_id,
                    "turn_id": turn_id
                }))?;
                result["cancelled"].as_bool().unwrap_or(false)
            } else {
                false
            };
            if interrupted {
                if let Some(parent_id) = meta.parent_session_id.as_deref() {
                    core.emit_subagent_activity(
                        parent_id,
                        SubagentActivity {
                            event_id: format!("subagent-interrupted-{}", uuid::Uuid::new_v4()),
                            agent_session_id: params.session_id.clone(),
                            turn_id: interrupted_turn,
                            kind: SubagentActivityKind::Interrupted,
                            model: None,
                            reasoning_effort: None,
                            occurred_at_ms: unix_ms().max(0),
                        },
                    );
                }
            }
            Ok(to_value(SubagentInterruptResult {
                subagent: core.current_subagent_info(&params.session_id)?,
                interrupted,
            })?)
        })
    }

    pub(super) fn subagent_close(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SubagentCloseParams = parse_params(params, methods::SUBAGENT_CLOSE)?;
        preserve_current_session(self, |core| {
            core.ensure_session_loaded(&params.session_id)?;
            let (meta, active_turn) = core
                .sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .get_mut(&params.session_id)
                .map(|state| {
                    state.meta.status = Some("closed".to_owned());
                    (state.meta.clone(), state.active_turn.clone())
                })
                .ok_or_else(|| {
                    rpc_error(
                        error_codes::SESSION_NOT_FOUND,
                        format!("session not found: {}", params.session_id),
                    )
                })?;
            ensure_subagent_meta(&meta)?;
            let interrupted_turn = active_turn.clone();
            if let Some(turn_id) = active_turn {
                let _ = core.turn_cancel(json!({
                    "session_id": &params.session_id,
                    "turn_id": turn_id
                }))?;
            }
            if interrupted_turn.is_some() {
                if let Some(parent_id) = meta.parent_session_id.as_deref() {
                    core.emit_subagent_activity(
                        parent_id,
                        SubagentActivity {
                            event_id: format!("subagent-interrupted-{}", uuid::Uuid::new_v4()),
                            agent_session_id: params.session_id.clone(),
                            turn_id: interrupted_turn,
                            kind: SubagentActivityKind::Interrupted,
                            model: None,
                            reasoning_effort: None,
                            occurred_at_ms: unix_ms().max(0),
                        },
                    );
                }
            }
            let updated = core
                .store
                .set_status(&params.session_id, "closed")
                .map_err(store_error)?;
            if let Some(state) = core
                .sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .get_mut(&params.session_id)
            {
                state.meta = updated;
            }
            Ok(to_value(SubagentCloseResult {
                subagent: core.current_subagent_info(&params.session_id)?,
            })?)
        })
    }

    pub(super) fn subagent_resume(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SubagentResumeParams = parse_params(params, methods::SUBAGENT_RESUME)?;
        preserve_current_session(self, |core| {
            core.ensure_session_loaded(&params.session_id)?;
            let (meta, active_turn) = core
                .sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .get(&params.session_id)
                .map(|state| (state.meta.clone(), state.active_turn.clone()))
                .ok_or_else(|| {
                    rpc_error(
                        error_codes::SESSION_NOT_FOUND,
                        format!("session not found: {}", params.session_id),
                    )
                })?;
            ensure_subagent_meta(&meta)?;
            if active_turn.is_some() {
                return Err(rpc_error(
                    error_codes::TURN_IN_PROGRESS,
                    "cannot resume a subagent while it is running",
                ));
            }
            if meta.status.as_deref() == Some("closed") {
                let updated = core
                    .store
                    .set_status(&params.session_id, "ready")
                    .map_err(store_error)?;
                if let Some(state) = core
                    .sessions
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .get_mut(&params.session_id)
                {
                    state.meta = updated;
                }
            }
            Ok(to_value(SubagentResumeResult {
                subagent: core.current_subagent_info(&params.session_id)?,
            })?)
        })
    }
}
