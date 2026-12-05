use aimem_redact::clean;
use aimem_schema::SessionEvent;

#[derive(Clone, Copy)]
pub(super) enum ToolOutput {
    Drop,
    Errors,
    Full,
}

impl ToolOutput {
    pub(super) fn from_setting(value: Option<&std::ffi::OsStr>) -> Self {
        match value {
            None => Self::Errors,
            Some(mode) if mode == "errors" => Self::Errors,
            Some(mode) if mode == "full" => Self::Full,
            Some(_) => Self::Drop,
        }
    }
}

pub(super) fn sanitize(event: &mut SessionEvent, tool_output: ToolOutput) -> bool {
    event.text = if let Some(tool) = &mut event.tool {
        let limit = match (tool.name.is_some(), tool.error, tool_output) {
            (true, _, _) => 0,
            (false, true, ToolOutput::Errors) => 512,
            (false, _, ToolOutput::Full) => 2048,
            _ => return false,
        };
        tool.args_summary = tool.args_summary.take().and_then(|summary| {
            let mut fields: serde_json::Map<String, serde_json::Value> =
                serde_json::from_str(&summary).ok()?;
            fields.retain(|_, value| match value {
                serde_json::Value::String(path) => {
                    !matches!(tool_output, ToolOutput::Drop) && clean(path) == *path
                }
                _ => true,
            });
            (!fields.is_empty()).then(|| serde_json::to_string(&fields).unwrap_or_default())
        });
        clean_optional(&mut tool.name);
        clean_identifier(&mut tool.call_id);
        if limit == 0 {
            String::new()
        } else {
            clean(&event.text).chars().take(limit).collect()
        }
    } else {
        clean(&event.text)
    };
    clean_optional(&mut event.ts);
    clean_identifier(&mut event.locator.entry_id);
    !event.text.trim().is_empty() || event.tool.is_some()
}

fn clean_identifier(value: &mut Option<String>) {
    use sha2::{Digest, Sha256};

    if let Some(id) = value
        && clean(id) != *id
    {
        // Preserve equality for a call/result pair without storing the ID.
        *id = format!("sha256:{:x}", Sha256::digest(id.as_bytes()));
    }
}

fn clean_optional(value: &mut Option<String>) {
    if let Some(text) = value {
        *text = clean(text);
    }
}
