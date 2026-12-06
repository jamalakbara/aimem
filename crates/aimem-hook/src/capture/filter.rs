use aimem_schema::SessionEvent;
use regex::Regex;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

static MEMORY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?is)<aimem-memory(?:\s[^>]*)?>(?:.*?</aimem-memory>|.*\z)|<aimem-memory(?:\s[^>]*)?\z",
    )
    .unwrap()
});
static SECRET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r#"(?is)-----BEGIN [A-Z ]*PRIVATE KEY-----.*?(?:-----END [A-Z ]*PRIVATE KEY-----|\z)"#,
        r#"|\bauthorization["']?\s*[:=]\s*["']?(?:bearer\s+|basic\s+)?[^\s,;]+"#,
        r#"|\b(?:[a-z0-9_-]*[_-])?(?:api[_-]?key|password|passwd|secret(?:[_-]?access[_-]?key)?|(?:access|refresh|auth|id)[_-]?token|client[_-]?secret|token)["']?\s*[:=]\s*(?:"[^"]*"|'[^']*'|[^\s,;]+)"#,
        r#"|https?://[^/\s@]+:[^/\s@]+@|[a-z][a-z0-9+.-]*://[^/\s@]+:[^/\s@]+@"#,
        r#"|\b(?:AKIA|ASIA)[A-Z0-9]{16}\b"#,
        r#"|\b(?:sk-|gh[pousr]_|github_pat_|xox[baprs]-)[a-z0-9_-]{8,}"#,
    ))
    .unwrap()
});
static TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Za-z0-9_+/=-]{24,}").unwrap());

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

fn clean(text: &str) -> String {
    let text: String = text
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .nfc()
        .collect();
    let text = MEMORY.replace_all(&text, "");
    let text = SECRET.replace_all(&text, "[REDACTED:secret]");
    let text = TOKEN.replace_all(&text, |caps: &regex::Captures<'_>| {
        let token = &caps[0];
        if entropy(token) >= 4.0 {
            "[REDACTED:secret]".to_owned()
        } else {
            token.to_owned()
        }
    });
    text.split('\n')
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
}

fn entropy(token: &str) -> f64 {
    let mut counts = [0u32; 128];
    for byte in token.bytes() {
        counts[byte as usize] += 1;
    }
    counts
        .into_iter()
        .filter(|&count| count > 0)
        .map(|count| {
            let probability = f64::from(count) / token.len() as f64;
            -probability * probability.log2()
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::clean;

    #[test]
    fn filters_credentials_without_removing_ordinary_bearer_text() {
        let sample = "the bearer of bad news <AIMEM-MEMORY>injected</AIMEM-MEMORY> \
            postgres://test:fake-password@example.invalid/db \
            accessToken: synthetic-a clientSecret=synthetic-b AWS_SECRET_ACCESS_KEY=synthetic-c \
            AKIA0000000000000000";
        let filtered = clean(sample);
        assert!(filtered.starts_with("the bearer of bad news"));
        for dropped in [
            "injected",
            "fake-password",
            "synthetic-a",
            "synthetic-b",
            "synthetic-c",
            "AKIA",
        ] {
            assert!(!filtered.contains(dropped), "{dropped}");
        }
    }
}
