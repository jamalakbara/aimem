use aimem_redact::clean;
use aimem_schema::SessionEvent;

pub(super) fn sanitize(event: &mut SessionEvent) -> bool {
    event.text = if let Some(tool) = &mut event.tool {
        // Keep names and short errors. Arbitrary argument strings and
        // successful tool output are excluded from the initial local slice.
        if !tool.error && tool.name.is_none() {
            return false;
        }
        tool.args_summary = None;
        clean_optional(&mut tool.name);
        clean_identifier(&mut tool.call_id);
        clean(&event.text).chars().take(512).collect()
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
