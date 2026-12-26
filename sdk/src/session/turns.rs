use super::SessionClient;
use super::types::TurnStarted;
use crate::client::ClientError;
use crate::protocol::*;
use base64::Engine;
use serde_json::{Value, json};
use std::collections::BTreeMap;

impl SessionClient {
    pub fn set_model(&self, provider: Option<String>, model: Option<String>) {
        let mut options = self
            .session_options
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        options.provider = provider;
        options.model = model;
    }

    pub fn set_agent(&self, agent: Option<String>) {
        self.session_options
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .agent = agent;
    }

    pub fn set_quality(&self, quality: Option<String>) {
        self.session_options
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .quality = quality;
    }

    pub fn set_reasoning_effort(&self, effort: Option<String>) {
        self.session_options
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .reasoning_effort = effort;
    }

    pub fn start_turn(
        &self,
        prompt: &str,
        attachment_ids: Vec<String>,
    ) -> Result<TurnStarted, ClientError> {
        self.start_turn_with_rewind(prompt, attachment_ids, None)
    }

    pub fn start_turn_with_prompt_cache_ttl(
        &self,
        prompt: &str,
        attachment_ids: Vec<String>,
        prompt_cache_ttl: PromptCacheTtl,
    ) -> Result<TurnStarted, ClientError> {
        self.start_turn_with_rewind_and_controls(
            prompt,
            attachment_ids,
            None,
            None,
            Some(prompt_cache_ttl),
        )
    }

    pub fn start_turn_with_output_schema(
        &self,
        prompt: &str,
        attachment_ids: Vec<String>,
        output_schema: Option<Value>,
    ) -> Result<TurnStarted, ClientError> {
        self.start_turn_with_rewind_and_schema(prompt, attachment_ids, None, output_schema)
    }

    pub fn start_turn_with_rewind(
        &self,
        prompt: &str,
        attachment_ids: Vec<String>,
        rewind_from_seq: Option<u64>,
    ) -> Result<TurnStarted, ClientError> {
        self.start_turn_with_rewind_and_schema(prompt, attachment_ids, rewind_from_seq, None)
    }

    pub fn start_turn_with_rewind_and_schema(
        &self,
        prompt: &str,
        attachment_ids: Vec<String>,
        rewind_from_seq: Option<u64>,
        output_schema: Option<Value>,
    ) -> Result<TurnStarted, ClientError> {
        self.start_turn_with_rewind_and_controls(
            prompt,
            attachment_ids,
            rewind_from_seq,
            output_schema,
            None,
        )
    }

    pub(crate) fn start_turn_with_rewind_and_controls(
        &self,
        prompt: &str,
        attachment_ids: Vec<String>,
        rewind_from_seq: Option<u64>,
        output_schema: Option<Value>,
        prompt_cache_ttl: Option<PromptCacheTtl>,
    ) -> Result<TurnStarted, ClientError> {
        self.ensure_writer()?;
        let snapshot = self.snapshot();
        let options = self
            .session_options
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        let params = TurnStartParams {
            session_id: snapshot.session_id,
            prompt: prompt.to_owned(),
            provider: options.provider,
            model: options.model,
            quality: options.quality,
            agent: options.agent,
            rewind_from_seq,
            reasoning_effort: options.reasoning_effort,
            attachment_ids,
            output_schema,
            prompt_cache_ttl,
        };
        let result = self
            .rpc()
            .request(methods::TURN_START, Some(serde_json::to_value(params)?))?;
        let started: TurnStartResult = serde_json::from_value(result)
            .map_err(|error| ClientError::Config(error.to_string()))?;
        {
            let mut inner = self.inner.lock().unwrap_or_else(|error| error.into_inner());
            if !started.provider.is_empty() {
                inner.snapshot.provider = started.provider.clone();
            }
            if !started.model.is_empty() {
                inner.snapshot.model = started.model.clone();
            }
        }
        Ok(TurnStarted {
            turn_id: started.turn_id,
            provider: started.provider,
            model: started.model,
            structured_output_mode: started.structured_output_mode,
        })
    }

    pub fn cancel_turn(&self, turn_id: &str) -> Result<Value, ClientError> {
        self.rpc().request(
            methods::TURN_CANCEL,
            Some(json!({"session_id": self.session_id(), "turn_id": turn_id})),
        )
    }

    pub fn respond_approval(
        &self,
        approval_id: &str,
        decision: ApprovalDecision,
    ) -> Result<Value, ClientError> {
        self.ensure_writer()?;
        self.rpc().request(
            methods::APPROVAL_RESPOND,
            Some(json!({
                "session_id": self.session_id(),
                "approval_id": approval_id,
                "decision": decision
            })),
        )
    }

    pub fn respond_user_input(
        &self,
        request_id: &str,
        action: UserInputAction,
        answers: BTreeMap<String, UserInputAnswer>,
    ) -> Result<Value, ClientError> {
        self.ensure_writer()?;
        let params = UserInputRespondParams {
            session_id: self.session_id(),
            request_id: request_id.to_owned(),
            action,
            answers,
        };
        self.rpc().request(
            methods::USER_INPUT_RESPOND,
            Some(serde_json::to_value(params)?),
        )
    }

    pub fn respond_permissions(
        &self,
        request_id: &str,
        permissions: RequestPermissionProfile,
        scope: PermissionGrantScope,
        strict_auto_review: bool,
    ) -> Result<Value, ClientError> {
        self.ensure_writer()?;
        let params = PermissionsRequestRespondParams {
            session_id: self.session_id(),
            request_id: request_id.to_owned(),
            permissions,
            scope,
            strict_auto_review,
        };
        self.rpc().request(
            methods::PERMISSIONS_REQUEST_RESPOND,
            Some(serde_json::to_value(params)?),
        )
    }

    pub fn upload_attachment(
        &self,
        name: &str,
        media_type: &str,
        bytes: &[u8],
    ) -> Result<AttachmentRef, ClientError> {
        let params = SessionAttachmentPutParams {
            session_id: self.session_id(),
            name: name.to_owned(),
            media_type: media_type.to_owned(),
            data_base64: base64::engine::general_purpose::STANDARD.encode(bytes),
        };
        let result = self.rpc().request(
            methods::SESSION_ATTACHMENT_PUT,
            Some(serde_json::to_value(params)?),
        )?;
        let result: SessionAttachmentPutResult = serde_json::from_value(result)
            .map_err(|error| ClientError::Config(error.to_string()))?;
        Ok(result.attachment)
    }
}
