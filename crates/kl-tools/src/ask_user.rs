use crate::{PolicyRequest, Tool, ToolContext, ToolError, ToolOutcome, UserInputRequest};
use kl_policy::Action;
use kl_protocol::{QuestionOption, UserInputAction, UserQuestion};
use serde_json::{Value, json};

pub struct AskUserTool;

impl Tool for AskUserTool {
    fn name(&self) -> &str {
        "ask_user"
    }

    fn description(&self) -> &str {
        "Ask the user one or more structured questions and wait for their answer."
    }

    fn parameters(&self) -> Value {
        let question_schema = json!({
            "type": "object",
            "properties": {
                "id": {"type": "string"},
                "header": {"type": "string"},
                "question": {"type": "string"},
                "options": {
                    "type": "array",
                    "maxItems": 8,
                    "items": {
                        "oneOf": [
                            {"type": "string"},
                            {
                                "type": "object",
                                "properties": {
                                    "label": {"type": "string"},
                                    "description": {"type": "string"}
                                },
                                "required": ["label"],
                                "additionalProperties": false
                            }
                        ]
                    }
                },
                "multiple": {"type": "boolean"},
                "allow_other": {"type": "boolean"}
            },
            "required": ["question"],
            "additionalProperties": false
        });
        json!({
            "type": "object",
            "properties": {
                "question": {"type": "string"},
                "header": {"type": "string"},
                "questions": {
                    "type": "array",
                    "minItems": 1,
                    "maxItems": 8,
                    "items": question_schema
                },
                "options": {
                    "type": "array",
                    "maxItems": 8,
                    "items": question_schema["properties"]["options"]["items"]
                },
                "multiple": {"type": "boolean"},
                "allow_other": {"type": "boolean"}
            },
            "anyOf": [
                {"required": ["question"], "not": {"required": ["questions"]}},
                {"required": ["questions"], "not": {"required": ["question"]}}
            ],
            "additionalProperties": false
        })
    }

    fn validate(&self, args: &Value) -> Result<(), ToolError> {
        parse_questions(args).map(|_| ())
    }

    fn policy_request(&self, args: &Value) -> Result<PolicyRequest, ToolError> {
        parse_questions(args)?;
        Ok(PolicyRequest {
            action: Action::Read,
            resource: ".kl/ask_user".to_owned(),
        })
    }

    fn interactive_input(&self) -> bool {
        true
    }

    fn execute(&self, context: &ToolContext<'_>, args: &Value) -> Result<ToolOutcome, ToolError> {
        let questions = parse_questions(args)?;
        let input = context.input.ok_or_else(|| {
            ToolError::Execution("structured user input is unavailable".to_owned())
        })?;
        let response = input.request(UserInputRequest {
            request_id: format!("{}:{}:input", context.turn_id, context.call_id),
            turn_id: context.turn_id.to_owned(),
            call_id: context.call_id.to_owned(),
            source: "ask_user".to_owned(),
            title: "KL needs your input".to_owned(),
            questions: questions.clone(),
        });
        if response.action == UserInputAction::Cancel {
            return Err(ToolError::Execution(
                "user cancelled the question".to_owned(),
            ));
        }
        let output = serde_json::to_string(&response.answers)
            .map_err(|error| ToolError::Execution(error.to_string()))?;
        Ok(ToolOutcome::ok(
            format!("answered {} question(s)", questions.len()),
            output,
        ))
    }
}

fn parse_questions(args: &Value) -> Result<Vec<UserQuestion>, ToolError> {
    let object = args
        .as_object()
        .ok_or_else(|| ToolError::InvalidArgs("arguments must be an object".to_owned()))?;
    let has_question = object.contains_key("question");
    let has_questions = object.contains_key("questions");
    if has_question == has_questions {
        return Err(ToolError::InvalidArgs(
            "provide exactly one of question or questions".to_owned(),
        ));
    }
    if has_questions {
        let values = object
            .get("questions")
            .and_then(Value::as_array)
            .ok_or_else(|| ToolError::InvalidArgs("questions must be an array".to_owned()))?;
        if values.is_empty() || values.len() > 8 {
            return Err(ToolError::InvalidArgs(
                "questions must contain between 1 and 8 items".to_owned(),
            ));
        }
        let mut questions = Vec::with_capacity(values.len());
        for (index, value) in values.iter().enumerate() {
            questions.push(parse_question(value, None, index)?);
        }
        ensure_unique_ids(&questions)?;
        return Ok(questions);
    }

    let question = parse_question(args, object.get("header").and_then(Value::as_str), 0)?;
    Ok(vec![question])
}

fn parse_question(
    value: &Value,
    fallback_header: Option<&str>,
    index: usize,
) -> Result<UserQuestion, ToolError> {
    let object = value
        .as_object()
        .ok_or_else(|| ToolError::InvalidArgs("question must be an object".to_owned()))?;
    let question = object
        .get("question")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| ToolError::InvalidArgs("question must not be empty".to_owned()))?;
    let id = object
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("q{}", index + 1));
    let header = object
        .get("header")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .or(fallback_header)
        .unwrap_or_default()
        .to_owned();
    let options = parse_options(object.get("options"))?;
    Ok(UserQuestion {
        id,
        header,
        question: question.to_owned(),
        options,
        multiple: object
            .get("multiple")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        allow_other: object
            .get("allow_other")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

fn parse_options(value: Option<&Value>) -> Result<Vec<QuestionOption>, ToolError> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let values = value
        .as_array()
        .ok_or_else(|| ToolError::InvalidArgs("options must be an array".to_owned()))?;
    if values.len() > 8 {
        return Err(ToolError::InvalidArgs(
            "options must contain at most 8 items".to_owned(),
        ));
    }
    let mut options = Vec::with_capacity(values.len());
    for value in values {
        if let Some(label) = value.as_str() {
            let label = label.trim();
            if label.is_empty() {
                return Err(ToolError::InvalidArgs(
                    "option labels must not be empty".to_owned(),
                ));
            }
            options.push(QuestionOption {
                label: label.to_owned(),
                description: String::new(),
            });
            continue;
        }
        let object = value.as_object().ok_or_else(|| {
            ToolError::InvalidArgs("options must be strings or objects".to_owned())
        })?;
        let label = object
            .get("label")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|label| !label.is_empty())
            .ok_or_else(|| ToolError::InvalidArgs("option label must not be empty".to_owned()))?;
        options.push(QuestionOption {
            label: label.to_owned(),
            description: object
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
        });
    }
    Ok(options)
}

fn ensure_unique_ids(questions: &[UserQuestion]) -> Result<(), ToolError> {
    let mut seen = std::collections::HashSet::new();
    for question in questions {
        if !seen.insert(question.id.as_str()) {
            return Err(ToolError::InvalidArgs(format!(
                "duplicate question id: {}",
                question.id
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{UserInputGate, UserInputResponse};
    use kl_policy::{PolicyConfig, PolicyEngine};
    use std::collections::BTreeMap;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;

    struct FixedGate(UserInputResponse);

    impl UserInputGate for FixedGate {
        fn request(&self, _request: UserInputRequest) -> UserInputResponse {
            self.0.clone()
        }
    }

    fn context<'a>(
        cancel: &'a AtomicBool,
        input: Option<&'a dyn UserInputGate>,
    ) -> ToolContext<'a> {
        let policy = Box::leak(Box::new(
            PolicyEngine::new(std::env::temp_dir(), PolicyConfig::default()).unwrap(),
        ));
        ToolContext {
            policy,
            cancel,
            sandbox: Arc::new(kl_sandbox::SandboxManager::policy_only()),
            timeout: Duration::from_secs(1),
            max_output_bytes: 1024,
            turn_id: "turn-1",
            call_id: "call-1",
            session_id: "session-1",
            prompt_cache_key: None,
            input,
            permissions: None,
        }
    }

    #[test]
    fn validates_single_and_multiple_questions() {
        assert!(
            AskUserTool
                .validate(&json!({"question": "continue?"}))
                .is_ok()
        );
        assert!(
            AskUserTool
                .validate(&json!({
                    "questions": [
                        {"id": "scope", "header": "Scope", "question": "which files?", "multiple": true, "options": ["a", {"label": "b", "description": "second"}]},
                        {"id": "confirm", "question": "proceed?", "options": [{"label": "yes"}]}
                    ]
                }))
                .is_ok()
        );
        assert!(AskUserTool.validate(&json!({"question": " "})).is_err());
        assert!(
            AskUserTool
                .validate(&json!({"question": "x", "questions": []}))
                .is_err()
        );
        assert!(AskUserTool.validate(&json!({"questions": []})).is_err());
        assert!(
            AskUserTool
                .validate(&json!({
                    "questions": [
                        {"id": "same", "question": "a"},
                        {"id": "same", "question": "b"}
                    ]
                }))
                .is_err()
        );
    }

    #[test]
    fn execute_routes_structured_answers() {
        let cancel = AtomicBool::new(false);
        let gate = FixedGate(UserInputResponse {
            action: UserInputAction::Submit,
            answers: BTreeMap::from([
                (
                    "q1".to_owned(),
                    kl_protocol::UserInputAnswer::Text("yes".to_owned()),
                ),
                (
                    "q2".to_owned(),
                    kl_protocol::UserInputAnswer::Selected(vec!["a".to_owned()]),
                ),
            ]),
        });
        let context = context(&cancel, Some(&gate));
        let result = AskUserTool
            .execute(
                &context,
                &json!({"questions": [{"question": "continue?"}, {"question": "which?"}]}),
            )
            .unwrap();
        assert!(result.success);
        assert_eq!(result.summary, "answered 2 question(s)");
        assert!(result.output.contains("\"q1\""));
    }

    #[test]
    fn execute_requires_an_input_gate() {
        let cancel = AtomicBool::new(false);
        let context = context(&cancel, None);
        assert!(
            AskUserTool
                .execute(&context, &json!({"question": "continue?"}))
                .is_err()
        );
    }

    #[test]
    fn cancel_is_not_success() {
        let cancel = AtomicBool::new(false);
        let gate = FixedGate(UserInputResponse {
            action: UserInputAction::Cancel,
            answers: BTreeMap::new(),
        });
        let context = context(&cancel, Some(&gate));
        assert!(
            AskUserTool
                .execute(&context, &json!({"question": "continue?"}))
                .is_err()
        );
    }
}
