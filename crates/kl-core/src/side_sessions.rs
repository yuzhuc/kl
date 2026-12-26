//! Persistent side conversations forked from a main session.

use super::*;
use kl_protocol::{
    SessionKind, SessionSideCloseParams, SessionSideCloseResult, SessionSideListParams,
    SessionSideListResult, SessionSideStartParams, SessionSideStartResult,
};
use serde_json::Value;

fn side_info(core: &Core, meta: &SessionMeta, message_count: usize) -> SessionInfo {
    session_info(
        meta,
        message_count,
        core.config.agent.reasoning_effort.as_str(),
    )
}

impl Core {
    pub(super) fn session_side_start(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SessionSideStartParams = parse_params(params, methods::SESSION_SIDE_START)?;
        let parent_id = self.resolve_session_id(params.parent_session_id.as_deref())?;
        self.ensure_session_loaded(&parent_id)?;
        let (parent, messages, context_start, approval_rules, discovered_tools) = {
            let sessions = self
                .sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let state = sessions.get(&parent_id).ok_or_else(|| {
                rpc_error(
                    error_codes::SESSION_NOT_FOUND,
                    format!("session not found: {parent_id}"),
                )
            })?;
            if state.meta.kind != SessionKind::Main {
                return Err(rpc_error(
                    error_codes::POLICY_DENIED,
                    "side conversations require a main session",
                ));
            }
            (
                state.meta.clone(),
                state.messages.clone(),
                state.context_start,
                state.approval_rules.clone(),
                discovered_tool_values(&state.discovered_tools),
            )
        };

        if params.reuse {
            let existing = self
                .store
                .list()
                .map_err(store_error)?
                .into_iter()
                .find(|meta| {
                    meta.kind == SessionKind::Side
                        && meta.parent_session_id.as_deref() == Some(parent_id.as_str())
                });
            if let Some(meta) = existing {
                self.ensure_session_loaded(&meta.id)?;
                let message_count = self
                    .sessions
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .get(&meta.id)
                    .map(|state| state.messages.len())
                    .unwrap_or(meta.message_count);
                self.current_session = Some(meta.id.clone());
                return to_value(SessionSideStartResult {
                    side: side_info(self, &meta, message_count),
                    reused: true,
                });
            }
        }

        let mut side = self
            .store
            .create_side(
                &parent_id,
                &parent.workspace,
                &parent.provider,
                &parent.model,
                parent
                    .reasoning_effort
                    .as_deref()
                    .unwrap_or(self.config.agent.reasoning_effort.as_str()),
            )
            .map_err(store_error)?;
        let side_id = side.meta.id.clone();
        side.meta.prompt_cache_key = parent.prompt_cache_key.clone();
        let mut side_messages = messages;
        let mut boundary = ChatMessage::user(SIDE_CONVERSATION_BOUNDARY);
        boundary.internal = true;
        side_messages.push(boundary);
        side.messages = side_messages
            .iter()
            .map(|message| {
                serde_json::to_value(message)
                    .map_err(|error| rpc_error(error_codes::INTERNAL_ERROR, error.to_string()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        side.context_start = context_start.min(side.messages.len());
        side.approval_rules = approval_rules;
        side.goal = None;
        side.discovered_tools = discovered_tools;
        if let Err(error) = self.store.copy_attachments(&parent_id, &side_id) {
            let _ = self.store.delete(&side_id);
            return Err(store_error(error));
        }
        if let Err(error) = self.store.save(&side) {
            let _ = self.store.delete(&side_id);
            return Err(store_error(error));
        }
        let hook_context =
            match self.run_session_start_hook(&side_id, Path::new(&parent.workspace), "side") {
                Ok(context) => context,
                Err(error) => {
                    let _ = self.store.delete(&side_id);
                    return Err(error);
                }
            };
        let start_hook_prompts = hook_context.additional_context.clone();
        self.hub.register(&side_id, 0);
        self.sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(
                side_id.clone(),
                SessionState {
                    meta: side.meta.clone(),
                    messages: side_messages,
                    context_start: side.context_start,
                    hook_context,
                    active_turn: None,
                    approval_rules: side.approval_rules,
                    queue: VecDeque::new(),
                    goal: None,
                    goal_turn_started: None,
                    discovered_tools: discovered_tool_set(&side.discovered_tools),
                    permission_grants: Vec::new(),
                },
            );
        if !start_hook_prompts.is_empty() {
            let _ = self.hub.emit(
                &side_id,
                CoreEvent::HookPrompt {
                    turn_id: None,
                    fragments: start_hook_prompts,
                },
            );
        }
        self.current_session = Some(side_id);
        to_value(SessionSideStartResult {
            side: side_info(self, &side.meta, side.messages.len()),
            reused: false,
        })
    }

    pub(super) fn session_side_list(&self, params: Value) -> Result<Value, RpcError> {
        let params: SessionSideListParams = parse_params(params, methods::SESSION_SIDE_LIST)?;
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
        let sides = metas
            .into_iter()
            .filter(|meta| {
                meta.kind == SessionKind::Side
                    && parent.is_none_or(|parent| meta.parent_session_id.as_deref() == Some(parent))
            })
            .map(|meta| {
                let message_count = states
                    .get(&meta.id)
                    .map(|state| state.messages.len())
                    .unwrap_or(meta.message_count);
                side_info(self, &meta, message_count)
            })
            .collect();
        to_value(SessionSideListResult { sides })
    }

    pub(super) fn session_side_close(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SessionSideCloseParams = parse_params(params, methods::SESSION_SIDE_CLOSE)?;
        let loaded = {
            let sessions = self
                .sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            sessions
                .get(&params.session_id)
                .map(|state| (state.meta.clone(), state.active_turn.clone()))
        };
        let (meta, active_turn) = match loaded {
            Some(loaded) => loaded,
            None => {
                let data = self.store.load(&params.session_id).map_err(store_error)?;
                (data.meta, None)
            }
        };
        if meta.kind != SessionKind::Side {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "session is not a side conversation",
            ));
        }
        if active_turn.is_some() {
            return Err(rpc_error(
                error_codes::TURN_IN_PROGRESS,
                "cancel the active side turn before closing it",
            ));
        }
        let parent_id = meta.parent_session_id.clone().ok_or_else(|| {
            rpc_error(
                error_codes::INVALID_PARAMS,
                "side conversation has no parent session",
            )
        })?;
        self.store.delete(&params.session_id).map_err(store_error)?;
        self.sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(&params.session_id);
        if self.current_session.as_deref() == Some(params.session_id.as_str()) {
            self.current_session = Some(parent_id.clone());
        }
        to_value(SessionSideCloseResult {
            parent_session_id: parent_id,
            closed: true,
        })
    }
}
