use crate::{PolicyRequest, Tool, ToolContext, ToolError, ToolOutcome, ToolRegistry};
use kl_policy::Action;
use kl_provider::ToolDefinition;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

pub const TOOL_SEARCH_NAME: &str = "tool_search";
const MAX_SEARCH_RESULTS: usize = 8;
const MAX_QUERY_CHARS: usize = 256;

pub fn tool_search_definition() -> ToolDefinition {
    ToolDefinition {
        name: TOOL_SEARCH_NAME.to_owned(),
        description: "Search deferred tools such as MCP and plugin actions by name, description or schema. Matching tool schemas are returned and activated for this session. Call tool_search before invoking a deferred tool that is not currently exposed.".to_owned(),
        parameters: json!({
            "type": "object",
            "properties": {
                "query": {
                    "type": "string",
                    "description": "Keywords describing the deferred tool capability you need"
                }
            },
            "required": ["query"],
            "additionalProperties": false
        }),
    }
}

pub struct ToolSearchTool {
    registry: Arc<ToolRegistry>,
    activated: Arc<Mutex<HashSet<String>>>,
}

impl ToolSearchTool {
    pub fn new(registry: Arc<ToolRegistry>, activated: Arc<Mutex<HashSet<String>>>) -> Self {
        Self {
            registry,
            activated,
        }
    }
}

impl Tool for ToolSearchTool {
    fn name(&self) -> &str {
        TOOL_SEARCH_NAME
    }

    fn description(&self) -> &str {
        "Search deferred tools and activate matching schemas for this session."
    }

    fn parameters(&self) -> Value {
        tool_search_definition().parameters
    }

    fn read_only(&self, _args: &Value) -> bool {
        true
    }

    fn validate(&self, args: &Value) -> Result<(), ToolError> {
        let query = args
            .get("query")
            .and_then(Value::as_str)
            .ok_or_else(|| ToolError::InvalidArgs("`query` must be a string".to_owned()))?;
        if query.trim().is_empty() {
            return Err(ToolError::InvalidArgs(
                "`query` must not be empty".to_owned(),
            ));
        }
        if query.chars().count() > MAX_QUERY_CHARS {
            return Err(ToolError::InvalidArgs(format!(
                "`query` exceeds {MAX_QUERY_CHARS} characters"
            )));
        }
        Ok(())
    }

    fn policy_request(&self, _args: &Value) -> Result<PolicyRequest, ToolError> {
        Ok(PolicyRequest {
            action: Action::Read,
            resource: ".".to_owned(),
        })
    }

    fn execute(&self, _context: &ToolContext<'_>, args: &Value) -> Result<ToolOutcome, ToolError> {
        self.validate(args)?;
        let query = args
            .get("query")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        let result = self.registry.search_deferred(query, MAX_SEARCH_RESULTS);
        let activated = result
            .tools
            .iter()
            .map(|tool| tool.name.clone())
            .collect::<Vec<_>>();
        {
            let mut current = self
                .activated
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            current.extend(activated.iter().cloned());
        }
        let payload = json!({
            "query": query,
            "activated": activated,
            "total_matches": result.total,
            "truncated": activated.len() < result.total,
            "tools": result.tools,
        });
        let output = serde_json::to_string_pretty(&payload)
            .map_err(|error| ToolError::Execution(error.to_string()))?;
        Ok(ToolOutcome::ok(
            format!("activated {} deferred tool(s)", activated.len()),
            output,
        ))
    }
}
