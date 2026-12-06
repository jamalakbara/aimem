//! Local filtering shared by capture and extraction.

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

pub fn clean(text: &str) -> String {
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
