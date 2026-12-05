//! Headless agent runs for evaluation (docs/13, D53): how to start each
//! agent non-interactively and read its usage report. Pure: callers spawn
//! the process (side effects stay with the caller, docs/17 §3).
//!
//! Every run is isolated from the user's setup and leaves no transcript
//! behind for the daemon (Q21): Claude Code gets `--no-session-persistence`,
//! no user settings and no MCP servers; Codex gets `--ephemeral` and
//! `--ignore-user-config`. Hooks are passed per run only.

/// What to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeadlessSpec {
    pub prompt: String,
    /// Model override; `None` uses the agent's default.
    pub model: Option<String>,
    /// Shell command registered as the only `SessionStart` hook, if any.
    pub session_start_hook: Option<String>,
    /// Hook `timeout` in seconds (D53).
    pub hook_timeout_secs: u32,
    /// Codex reasoning effort (`low`, `medium`, `high`); ignored for Claude.
    pub reasoning_effort: Option<String>,
}

/// Program and arguments. Run with stdin closed (06 §5.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeadlessCommand {
    pub program: String,
    pub args: Vec<String>,
}

/// Usage of one run, as far as the agent reports it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RunUsage {
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub cache_write_tokens: u64,
    pub output_tokens: u64,
    pub turns: Option<u32>,
    /// Tool actions (commands, file changes, MCP calls), where reported.
    pub tool_calls: Option<u32>,
    /// API-equivalent cost reported by the agent (Claude Code only).
    pub cost_usd: Option<f64>,
    pub model: Option<String>,
    pub is_error: bool,
    pub final_text: Option<String>,
}

/// The login an eval sandbox gets (D55): only what the agent needs to call
/// its API, never the rest of the user's credential file, and never a
/// usable refresh token, so nothing inside can rotate the user's login.
#[derive(Clone, PartialEq, Eq)]
pub struct SandboxLogin {
    /// File contents to write (mode 0600) at the agent's login path.
    pub contents: String,
    /// Unix seconds until which the agent will not need a refresh. It
    /// cannot refresh inside the sandbox, so the harness refuses runs that
    /// would outlast this (they would only fail).
    pub valid_until: u64,
}

impl std::fmt::Debug for SandboxLogin {
    // Never print the token.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SandboxLogin")
            .field("valid_until", &self.valid_until)
            .finish_non_exhaustive()
    }
}

/// Unix seconds of an RFC 3339 UTC timestamp (`...Z` or `...+00:00`).
pub(crate) fn rfc3339_utc_secs(s: &str) -> Option<u64> {
    let b = s.as_bytes();
    if b.len() < 20 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[13] != b':' {
        return None;
    }
    let num = |r: std::ops::Range<usize>| s.get(r)?.parse::<u32>().ok();
    let (y, mo, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (h, mi, sec) = (num(11..13)?, num(14..16)?, num(17..19)?);
    let mut rest = &s[19..];
    if let Some(frac) = rest.strip_prefix('.') {
        let n = frac.bytes().take_while(u8::is_ascii_digit).count();
        if n == 0 {
            return None;
        }
        rest = &frac[n..];
    }
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let month_days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if !matches!(rest, "Z" | "z" | "+00:00")
        || !(1..=12).contains(&mo)
        || d == 0
        || d > month_days[mo as usize - 1]
    {
        return None;
    }
    if h > 23 || mi > 59 || sec > 60 {
        return None;
    }
    // Days from civil (H. Hinnant), for years from 1970.
    let y = i64::from(if mo <= 2 { y.checked_sub(1)? } else { y });
    let mp = i64::from((mo + 9) % 12);
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let (era, yoe) = (y / 400, y % 400);
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    let secs = days * 86_400 + i64::from(h * 3600 + mi * 60 + sec);
    u64::try_from(secs).ok()
}

/// The `exp` claim (Unix seconds) of a JWT, read without verifying it.
pub(crate) fn jwt_exp(token: &str) -> Option<u64> {
    let parts: Vec<&str> = token.split('.').collect();
    let [_, payload, _] = parts.as_slice() else {
        return None;
    };
    let bytes = base64url(payload)?;
    serde_json::from_slice::<serde_json::Value>(&bytes).ok()?["exp"].as_u64()
}

fn base64url(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.trim_end_matches('=').bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// What a `SessionStart` hook prints to add `text` to the agent's context.
/// The same JSON shape works for Claude Code and Codex (D53c).
pub fn session_start_context(text: &str) -> String {
    serde_json::json!({"hookSpecificOutput": {
        "hookEventName": "SessionStart",
        "additionalContext": text,
    }})
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_start_context_is_json_envelope() {
        let v: serde_json::Value =
            serde_json::from_str(&session_start_context("a \"b\"\nc")).unwrap();
        assert_eq!(v["hookSpecificOutput"]["hookEventName"], "SessionStart");
        assert_eq!(v["hookSpecificOutput"]["additionalContext"], "a \"b\"\nc");
    }

    #[test]
    fn parses_utc_timestamps() {
        assert_eq!(rfc3339_utc_secs("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            rfc3339_utc_secs("2026-12-03T14:44:07.159670483Z"),
            Some(1_796_309_047)
        );
        assert_eq!(
            rfc3339_utc_secs("2024-02-29T23:59:59+00:00"),
            Some(1_709_251_199)
        );
        for bad in [
            "2026-12-03T14:44:07+07:00",
            "2026-12-03 14:44:07Z",
            "2026-13-03T14:44:07Z",
            "2026-12-03T14:44:07.Z",
            "2026-02-29T00:00:00Z",
            "2026-04-31T00:00:00Z",
            "x",
        ] {
            assert_eq!(rfc3339_utc_secs(bad), None, "{bad}");
        }
    }

    #[test]
    fn reads_jwt_exp() {
        // {"alg":"none"} . {"exp":1800000000,"sub":"x"} . (no signature)
        let t = "eyJhbGciOiJub25lIn0.eyJleHAiOjE4MDAwMDAwMDAsInN1YiI6IngifQ.";
        assert_eq!(jwt_exp(t), Some(1_800_000_000));
        assert_eq!(jwt_exp("nodots"), None);
        assert_eq!(jwt_exp("a.!!!.b"), None);
        // Payload only, or extra parts: not a JWT.
        assert_eq!(jwt_exp(".eyJleHAiOjE4MDAwMDAwMDAsInN1YiI6IngifQ"), None);
        assert_eq!(jwt_exp(&format!("{t}.x")), None);
    }

    #[test]
    fn login_debug_hides_contents() {
        let l = SandboxLogin {
            contents: "secret-token".into(),
            valid_until: 1,
        };
        assert!(!format!("{l:?}").contains("secret"));
    }
}
