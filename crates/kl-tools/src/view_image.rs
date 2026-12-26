use crate::{PolicyRequest, Tool, ToolContext, ToolError, ToolImage, ToolOutcome, string_arg};
use kl_policy::{Action, Effect};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

const MAX_IMAGE_BYTES: u64 = 32 * 1024 * 1024;
const INVALID_IMAGE: &str = "unable to process image: invalid or unsupported image data";

pub struct ViewImageTool;

impl Tool for ViewImageTool {
    fn name(&self) -> &'static str {
        "view_image"
    }

    fn description(&self) -> &'static str {
        "View a local image file from the filesystem when visual inspection is needed. Use this for images already available on disk."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "Local filesystem path to an image file."
                },
                "detail": {
                    "type": "string",
                    "enum": ["high", "original"],
                    "description": "Image detail level. Defaults to `high`; use `original` to preserve exact resolution."
                }
            },
            "required": ["path"],
            "additionalProperties": false
        })
    }

    fn policy_request(&self, args: &Value) -> Result<PolicyRequest, ToolError> {
        Ok(PolicyRequest {
            action: Action::Read,
            resource: string_arg(args, "path")?.to_owned(),
        })
    }

    fn validate(&self, args: &Value) -> Result<(), ToolError> {
        let path = string_arg(args, "path")?;
        if path.trim().is_empty() || path.contains('\0') {
            return Err(ToolError::InvalidArgs(
                "`path` must not be empty".to_owned(),
            ));
        }
        parse_detail(args).map(|_| ())
    }

    fn execute(&self, context: &ToolContext<'_>, args: &Value) -> Result<ToolOutcome, ToolError> {
        self.validate(args)?;
        let path = string_arg(args, "path")?;
        let detail = parse_detail(args)?;
        let evaluation = context.policy.evaluate(Action::Read, path);
        if evaluation.effect == Effect::Deny {
            return Err(ToolError::Policy(evaluation.reason));
        }
        let resolved = evaluation
            .resolved
            .ok_or_else(|| ToolError::Io("path was not resolved".to_owned()))?;
        let metadata = fs::metadata(&resolved).map_err(|error| {
            ToolError::Io(format!("unable to locate image at `{path}`: {error}"))
        })?;
        if !metadata.is_file() {
            return Err(ToolError::NotFound(format!(
                "image path `{path}` is not a file"
            )));
        }
        if metadata.len() > MAX_IMAGE_BYTES {
            return Err(ToolError::InvalidArgs(format!(
                "image exceeds {MAX_IMAGE_BYTES} bytes"
            )));
        }
        let bytes = fs::read(&resolved)
            .map_err(|error| ToolError::Io(format!("unable to read image at `{path}`: {error}")))?;
        let media_type = detect_image_media_type(&bytes)
            .ok_or_else(|| ToolError::Execution(INVALID_IMAGE.to_owned()))?;
        let name = image_name(&resolved);
        let summary = format!(
            "viewed image {path} ({media_type}, {} bytes, detail {detail})",
            bytes.len()
        );
        let output = serde_json::to_string(&json!({
            "path": path,
            "media_type": media_type,
            "bytes": bytes.len(),
            "detail": detail,
        }))
        .unwrap_or_else(|_| "{}".to_owned());
        Ok(
            ToolOutcome::ok(summary, output).with_images(vec![ToolImage {
                name,
                media_type: media_type.to_owned(),
                bytes,
            }]),
        )
    }

    fn read_only(&self, _args: &Value) -> bool {
        true
    }

    fn requires_vision(&self) -> bool {
        true
    }
}

fn parse_detail(args: &Value) -> Result<&'static str, ToolError> {
    match args.get("detail") {
        None | Some(Value::Null) => Ok("high"),
        Some(Value::String(detail)) if detail == "high" => Ok("high"),
        Some(Value::String(detail)) if detail == "original" => Ok("original"),
        Some(Value::String(detail)) => Err(ToolError::InvalidArgs(format!(
            "view_image.detail only supports `high` or `original`; omit `detail` for default high resized behavior, got `{detail}`"
        ))),
        Some(_) => Err(ToolError::InvalidArgs(
            "`detail` must be a string".to_owned(),
        )),
    }
}

fn image_name(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("image")
        .chars()
        .take(255)
        .collect()
}

fn detect_image_media_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
            .is_ok()
            .then_some("image/png");
    }
    if is_jpeg(bytes) {
        return Some("image/jpeg");
    }
    if is_gif(bytes) {
        return Some("image/gif");
    }
    if is_webp(bytes) {
        return Some("image/webp");
    }
    None
}

fn is_jpeg(bytes: &[u8]) -> bool {
    bytes.len() >= 4
        && bytes.starts_with(&[0xff, 0xd8, 0xff])
        && bytes.windows(2).any(|marker| marker == [0xff, 0xd9])
}

fn is_gif(bytes: &[u8]) -> bool {
    (bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"))
        && bytes.len() >= 13
        && u16::from_le_bytes([bytes[6], bytes[7]]) > 0
        && u16::from_le_bytes([bytes[8], bytes[9]]) > 0
}

fn is_webp(bytes: &[u8]) -> bool {
    if bytes.len() < 20 || !bytes.starts_with(b"RIFF") || &bytes[8..12] != b"WEBP" {
        return false;
    }
    if !matches!(&bytes[12..16], b"VP8 " | b"VP8L" | b"VP8X") {
        return false;
    }
    let declared = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize + 8;
    declared <= bytes.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_supported_image_headers() {
        assert_eq!(
            detect_image_media_type(&[0xff, 0xd8, 0xff, 0xe0, 0x00, 0x00, 0xff, 0xd9]),
            Some("image/jpeg")
        );
        assert_eq!(
            detect_image_media_type(b"GIF89a\x01\x00\x01\x00\x00\x00\x00"),
            Some("image/gif")
        );
        assert_eq!(
            detect_image_media_type(b"RIFF\x0c\x00\x00\x00WEBPVP8 \x00\x00\x00\x00"),
            Some("image/webp")
        );
        assert_eq!(detect_image_media_type(b"plain text"), None);
        assert_eq!(
            detect_image_media_type(b"RIFF\xff\xff\x00\x00WEBPVP8 \x00\x00\x00\x00"),
            None
        );
    }
}
