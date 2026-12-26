use crate::permissions::{intersect_request_profiles, normalize_request_profile};
use crate::{
    PermissionRequest, PolicyRequest, Tool, ToolContext, ToolError, ToolOutcome, optional_string,
};
use kl_policy::Action;
use kl_protocol::{PermissionGrantScope, RequestPermissionProfile, RequestPermissionsResponse};
use serde_json::{Value, json};

pub struct RequestPermissionsTool;

struct ParsedRequest {
    environment_id: Option<String>,
    reason: Option<String>,
    permissions: RequestPermissionProfile,
}

impl Tool for RequestPermissionsTool {
    fn name(&self) -> &'static str {
        "request_permissions"
    }

    fn description(&self) -> &'static str {
        "Request additional filesystem or network permissions from the user and wait for the client to grant a subset. Relative paths resolve against the workspace. Turn grants apply to later shell-like commands in this turn; session grants persist for later turns in the session."
    }

    fn parameters(&self) -> Value {
        let file_system_entry = json!({
            "type": "object",
            "required": ["path", "access"],
            "properties": {
                "path": {
                    "oneOf": [
                        {
                            "type": "object",
                            "required": ["type", "path"],
                            "properties": {
                                "type": {"const": "path"},
                                "path": {"type": "string"}
                            },
                            "additionalProperties": false
                        },
                        {
                            "type": "object",
                            "required": ["type", "pattern"],
                            "properties": {
                                "type": {"const": "glob_pattern"},
                                "pattern": {"type": "string"}
                            },
                            "additionalProperties": false
                        },
                        {
                            "type": "object",
                            "required": ["type", "value"],
                            "properties": {
                                "type": {"const": "special"},
                                "value": {"type": "object"}
                            },
                            "additionalProperties": false
                        }
                    ]
                },
                "access": {"enum": ["read", "write", "deny"]},
                "missing_path_behavior": {"enum": ["skip"]}
            },
            "additionalProperties": false
        });
        json!({
            "type": "object",
            "properties": {
                "environment_id": {
                    "type": "string",
                    "description": "Optional environment id; KL currently targets the local workspace environment."
                },
                "reason": {
                    "type": "string",
                    "description": "Optional short explanation for why additional permissions are needed."
                },
                "permissions": {
                    "type": "object",
                    "properties": {
                        "network": {
                            "type": "object",
                            "properties": {"enabled": {"type": "boolean"}},
                            "additionalProperties": false
                        },
                        "file_system": {
                            "oneOf": [
                                {
                                    "type": "object",
                                    "properties": {
                                        "read": {"type": "array", "items": {"type": "string"}},
                                        "write": {"type": "array", "items": {"type": "string"}}
                                    },
                                    "additionalProperties": false
                                },
                                {
                                    "type": "object",
                                    "properties": {
                                        "entries": {
                                            "type": "array",
                                            "items": file_system_entry
                                        },
                                        "glob_scan_max_depth": {"type": "integer", "minimum": 0}
                                    },
                                    "additionalProperties": false
                                }
                            ]
                        }
                    },
                    "additionalProperties": false
                }
            },
            "required": ["permissions"],
            "additionalProperties": false
        })
    }

    fn validate(&self, args: &Value) -> Result<(), ToolError> {
        parse_request(args).map(|_| ())
    }

    fn policy_request(&self, args: &Value) -> Result<PolicyRequest, ToolError> {
        parse_request(args)?;
        Ok(PolicyRequest {
            action: Action::Read,
            resource: ".kl/request_permissions".to_owned(),
        })
    }

    fn interactive_input(&self) -> bool {
        true
    }

    fn execute(&self, context: &ToolContext<'_>, args: &Value) -> Result<ToolOutcome, ToolError> {
        let parsed = parse_request(args)?;
        let permissions =
            normalize_request_profile(context.policy.workspace(), &parsed.permissions)?;
        if permissions.is_empty() {
            return Err(ToolError::InvalidArgs(
                "request_permissions requires at least one permission".to_owned(),
            ));
        }
        let response = match context.permissions {
            Some(gate) => {
                let response = gate.request(PermissionRequest {
                    request_id: format!("{}:{}:permissions", context.turn_id, context.call_id),
                    turn_id: context.turn_id.to_owned(),
                    call_id: context.call_id.to_owned(),
                    environment_id: parsed.environment_id.clone(),
                    reason: parsed.reason.clone(),
                    permissions: permissions.clone(),
                    cwd: context.policy.workspace().to_string_lossy().into_owned(),
                });
                RequestPermissionsResponse {
                    permissions: intersect_request_profiles(
                        context.policy.workspace(),
                        &permissions,
                        &response.permissions,
                    ),
                    scope: response.scope,
                    strict_auto_review: false,
                }
            }
            None => RequestPermissionsResponse {
                permissions: RequestPermissionProfile::default(),
                scope: PermissionGrantScope::Turn,
                strict_auto_review: false,
            },
        };
        let output = serde_json::to_string(&response)
            .map_err(|error| ToolError::Execution(error.to_string()))?;
        Ok(ToolOutcome::ok("permission request resolved", output))
    }
}

fn parse_request(args: &Value) -> Result<ParsedRequest, ToolError> {
    let object = args
        .as_object()
        .ok_or_else(|| ToolError::InvalidArgs("arguments must be an object".to_owned()))?;
    if let Some(key) = object.keys().find(|key| {
        !matches!(
            key.as_str(),
            "environment_id" | "environmentId" | "reason" | "permissions"
        )
    }) {
        return Err(ToolError::InvalidArgs(format!("unknown field `{key}`")));
    }
    if object.contains_key("environment_id") && object.contains_key("environmentId") {
        return Err(ToolError::InvalidArgs(
            "duplicate field `environment_id`".to_owned(),
        ));
    }
    let environment_id = optional_string(args, "environment_id")
        .or_else(|| optional_string(args, "environmentId"))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    let reason = object
        .get("reason")
        .map(|value| {
            value
                .as_str()
                .ok_or_else(|| ToolError::InvalidArgs("`reason` must be a string".to_owned()))
                .map(|text| text.trim().to_owned())
        })
        .transpose()?
        .filter(|value| !value.is_empty());
    let permissions = object
        .get("permissions")
        .cloned()
        .ok_or_else(|| ToolError::InvalidArgs("`permissions` is required".to_owned()))?;
    let permissions: RequestPermissionProfile = serde_json::from_value(permissions)
        .map_err(|error| ToolError::InvalidArgs(format!("invalid permissions: {error}")))?;
    if permissions.is_empty() {
        return Err(ToolError::InvalidArgs(
            "request_permissions requires at least one permission".to_owned(),
        ));
    }
    Ok(ParsedRequest {
        environment_id,
        reason,
        permissions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PermissionGate, PermissionResponse};
    use kl_policy::{Effect, PolicyConfig, PolicyEngine};
    use kl_protocol::{
        FileSystemAccessMode, FileSystemPath, FileSystemPermissions, FileSystemSandboxEntry,
    };
    use kl_sandbox::SandboxManager;
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::Mutex;
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;

    struct FixedPermissionGate {
        response: PermissionResponse,
        requests: Mutex<Vec<PermissionRequest>>,
    }

    impl PermissionGate for FixedPermissionGate {
        fn request(&self, request: PermissionRequest) -> PermissionResponse {
            self.requests.lock().unwrap().push(request);
            self.response.clone()
        }
    }

    fn entry(path: &str, access: FileSystemAccessMode) -> FileSystemSandboxEntry {
        FileSystemSandboxEntry {
            path: FileSystemPath::Path {
                path: path.to_owned(),
            },
            access,
            missing_path_behavior: None,
        }
    }

    #[test]
    fn request_tool_clamps_response_to_requested_permissions() {
        let temp = tempfile::tempdir().unwrap();
        let policy = PolicyEngine::new(temp.path(), PolicyConfig::default()).unwrap();
        let cancel = AtomicBool::new(false);
        let gate = FixedPermissionGate {
            response: PermissionResponse {
                permissions: RequestPermissionProfile {
                    network: None,
                    file_system: Some(FileSystemPermissions {
                        entries: vec![
                            entry("out/a.txt", FileSystemAccessMode::Read),
                            entry("../outside", FileSystemAccessMode::Write),
                        ],
                        glob_scan_max_depth: None,
                    }),
                },
                scope: PermissionGrantScope::Session,
                strict_auto_review: false,
            },
            requests: Mutex::new(Vec::new()),
        };
        let context = ToolContext {
            policy: &policy,
            cancel: &cancel,
            sandbox: Arc::new(SandboxManager::policy_only()),
            timeout: Duration::from_secs(2),
            max_output_bytes: 4096,
            turn_id: "turn-1",
            call_id: "call-1",
            session_id: "session-1",
            prompt_cache_key: None,
            input: None,
            permissions: Some(&gate),
        };
        let outcome = RequestPermissionsTool
            .execute(
                &context,
                &json!({
                    "reason": "write output",
                    "permissions": {"file_system": {"write": ["out"]}}
                }),
            )
            .unwrap();
        let response: RequestPermissionsResponse = serde_json::from_str(&outcome.output).unwrap();
        assert_eq!(response.scope, PermissionGrantScope::Session);
        let entries = &response.permissions.file_system.as_ref().unwrap().entries;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].access, FileSystemAccessMode::Read);
        let FileSystemPath::Path { path } = &entries[0].path else {
            panic!("expected path");
        };
        assert!(Path::new(path).ends_with(Path::new("out").join("a.txt")));
        let requests = gate.requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].reason.as_deref(), Some("write output"));
        let requested = &requests[0]
            .permissions
            .file_system
            .as_ref()
            .unwrap()
            .entries[0];
        let FileSystemPath::Path { path } = &requested.path else {
            panic!("expected normalized path");
        };
        assert!(Path::new(path).is_absolute());
    }

    #[test]
    fn request_tool_fails_closed_without_a_gate_and_rejects_glob_reads() {
        let temp = tempfile::tempdir().unwrap();
        let policy = PolicyEngine::new(temp.path(), PolicyConfig::default()).unwrap();
        let cancel = AtomicBool::new(false);
        let context = ToolContext {
            policy: &policy,
            cancel: &cancel,
            sandbox: Arc::new(SandboxManager::policy_only()),
            timeout: Duration::from_secs(2),
            max_output_bytes: 4096,
            turn_id: "turn-1",
            call_id: "call-1",
            session_id: "session-1",
            prompt_cache_key: None,
            input: None,
            permissions: None,
        };
        let outcome = RequestPermissionsTool
            .execute(
                &context,
                &json!({"permissions": {"file_system": {"write": ["out"]}}}),
            )
            .unwrap();
        let response: RequestPermissionsResponse = serde_json::from_str(&outcome.output).unwrap();
        assert!(response.permissions.is_empty());
        assert_eq!(response.scope, PermissionGrantScope::Turn);

        let error = RequestPermissionsTool
            .execute(
                &context,
                &json!({
                    "permissions": {
                        "file_system": {
                            "entries": [{
                                "path": {"type": "glob_pattern", "pattern": "*.txt"},
                                "access": "read"
                            }]
                        }
                    }
                }),
            )
            .unwrap_err();
        assert!(matches!(error, ToolError::InvalidArgs(_)));
    }

    #[test]
    fn request_tool_policy_request_is_non_mutating() {
        let request = RequestPermissionsTool
            .policy_request(&json!({"permissions": {"network": {"enabled": true}}}))
            .unwrap();
        assert_eq!(request.action, Action::Read);
        assert_eq!(
            PolicyEngine::new(std::env::temp_dir(), PolicyConfig::default())
                .unwrap()
                .evaluate(request.action, &request.resource)
                .effect,
            Effect::Allow
        );
    }
}
