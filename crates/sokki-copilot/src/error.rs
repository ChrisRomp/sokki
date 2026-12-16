//! Error types and classification for the GitHub Copilot SDK bridge.

use std::fmt;

/// High-level failure category matching `meeting_core::cli_llm::CliFailure`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    /// The `copilot` binary is not installed or could not be found.
    Missing,
    /// Copilot is installed, but no user is signed in (or auth expired).
    LoggedOut,
    /// Rate limit or account usage quota reached.
    Limit,
    /// The request or startup exceeded its timeout.
    Timeout,
    /// Any other CLI, protocol, or model failure.
    Failed,
}

/// Structured error returned by `sokki-copilot` operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopilotError {
    /// Classified failure category.
    pub failure: FailureKind,
    /// Short human-readable diagnostic detail (never contains credentials).
    pub detail: String,
    /// Optional Unix timestamp (seconds) when a usage/rate limit resets.
    pub resets_at: Option<i64>,
}

impl CopilotError {
    /// Create a new [`CopilotError`] without a reset timestamp.
    pub fn new(failure: FailureKind, detail: impl Into<String>) -> Self {
        Self {
            failure,
            detail: shorten(&detail.into()),
            resets_at: None,
        }
    }

    /// Create a [`FailureKind::Limit`] error with an optional reset timestamp.
    pub fn limit(detail: impl Into<String>, resets_at: Option<i64>) -> Self {
        Self {
            failure: FailureKind::Limit,
            detail: shorten(&detail.into()),
            resets_at,
        }
    }
}

impl fmt::Display for CopilotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.detail.is_empty() {
            write!(f, "GitHub Copilot {:?}", self.failure)
        } else {
            write!(f, "GitHub Copilot: {}", self.detail)
        }
    }
}

impl std::error::Error for CopilotError {}

/// Classify a raw error message and recent stderr output into a [`CopilotError`].
pub fn classify_error(message: &str, stderr_tail: &str) -> CopilotError {
    let combined = if stderr_tail.trim().is_empty() {
        message.to_string()
    } else if message.trim().is_empty() {
        stderr_tail.to_string()
    } else {
        format!("{message} ({stderr_tail})")
    };
    let lower = combined.to_ascii_lowercase();

    if contains_any(
        &lower,
        &[
            "no such file or directory",
            "program not found",
            "cannot find the file",
            "enoent",
            "not installed",
        ],
    ) {
        return CopilotError::new(FailureKind::Missing, combined);
    }

    if contains_any(
        &lower,
        &[
            "not authenticated",
            "unauthenticated",
            "unauthorized",
            "401",
            "login required",
            "not logged in",
            "please sign in",
            "sign in to github",
            "run `copilot login`",
            "copilot login",
            "no github token",
            "authentication failed",
            "token expired",
            "bad credentials",
        ],
    ) {
        return CopilotError::new(FailureKind::LoggedOut, combined);
    }

    if contains_any(
        &lower,
        &[
            "429",
            "rate limit",
            "rate-limit",
            "too many requests",
            "quota exceeded",
            "usage limit",
            "limit reached",
            "premium request",
        ],
    ) {
        let resets_at = extract_reset_timestamp(&combined);
        return CopilotError::limit(combined, resets_at);
    }

    if contains_any(&lower, &["timed out", "timeout", "deadline elapsed"]) {
        return CopilotError::new(FailureKind::Timeout, combined);
    }

    CopilotError::new(FailureKind::Failed, combined)
}

/// Validate and normalize JSON text returned from a structured-output call.
///
/// Provider-native `response_schema` returns raw JSON directly; as a defensive
/// fallback, accidental Markdown code fences (` ```json ... ``` `) are stripped
/// before validating JSON syntax.
pub fn extract_json_payload(raw: &str) -> Result<String, CopilotError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CopilotError::new(
            FailureKind::Failed,
            "model returned an empty response",
        ));
    }

    if serde_json::from_str::<serde_json::Value>(trimmed).is_ok() {
        return Ok(trimmed.to_string());
    }

    if let Some(unwrapped) = strip_markdown_fence(trimmed) {
        if serde_json::from_str::<serde_json::Value>(unwrapped).is_ok() {
            return Ok(unwrapped.to_string());
        }
    }

    Err(CopilotError::new(
        FailureKind::Failed,
        "model output was not valid JSON",
    ))
}

fn strip_markdown_fence(text: &str) -> Option<&str> {
    let rest = text.strip_prefix("```")?;
    let after_lang = rest.find('\n').map(|i| &rest[i + 1..])?;
    let body = after_lang.trim_end().strip_suffix("```")?.trim();
    (!body.is_empty()).then_some(body)
}

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| haystack.contains(needle))
}

/// Extract an RFC 3339 reset timestamp if present in an error or quota string.
pub fn extract_reset_timestamp(text: &str) -> Option<i64> {
    for token in
        text.split(|c: char| c.is_whitespace() || matches!(c, ',' | ')' | '(' | '"' | '\''))
    {
        let candidate = token.trim_end_matches('.');
        if candidate.len() >= 20 && candidate.contains('T') {
            if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(candidate) {
                return Some(dt.timestamp());
            }
        }
    }
    None
}

fn shorten(text: &str) -> String {
    let single_line = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    const MAX: usize = 240;
    if single_line.chars().count() <= MAX {
        single_line
    } else {
        let mut out: String = single_line.chars().take(MAX - 1).collect();
        out.push('…');
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_auth_errors() {
        let err = classify_error("RPC error: Not authenticated", "");
        assert_eq!(err.failure, FailureKind::LoggedOut);

        let err = classify_error("", "HTTP 401 Unauthorized: please run copilot login");
        assert_eq!(err.failure, FailureKind::LoggedOut);
    }

    #[test]
    fn classifies_limit_and_extracts_reset() {
        let err = classify_error(
            "429 rate limit exceeded, resets at 2026-12-16T20:00:00Z",
            "",
        );
        assert_eq!(err.failure, FailureKind::Limit);
        assert!(err.resets_at.is_some());

        let legacy = classify_error("Quota exceeded for premium requests", "");
        assert_eq!(legacy.failure, FailureKind::Limit);
    }

    #[test]
    fn classifies_missing_timeout_and_generic() {
        assert_eq!(
            classify_error("No such file or directory", "").failure,
            FailureKind::Missing
        );
        assert_eq!(
            classify_error("Session send_and_wait timed out after 60s", "").failure,
            FailureKind::Timeout
        );
        assert_eq!(
            classify_error("unexpected internal protocol error", "").failure,
            FailureKind::Failed
        );
    }

    #[test]
    fn extracts_raw_and_fenced_json() {
        let raw = r#"{"summary":"ok","items":["a"]}"#;
        assert_eq!(extract_json_payload(raw).unwrap(), raw);

        let fenced = "```json\n{\"summary\":\"ok\"}\n```";
        assert_eq!(extract_json_payload(fenced).unwrap(), r#"{"summary":"ok"}"#);

        let bad =
            extract_json_payload("Confidential meeting transcript: secret revenue").unwrap_err();
        assert_eq!(bad.failure, FailureKind::Failed);
        assert_eq!(bad.detail, "model output was not valid JSON");
        assert!(!bad.to_string().contains("Confidential"));
        assert!(!bad.to_string().contains("secret revenue"));
        assert_eq!(
            extract_json_payload("   ").unwrap_err().failure,
            FailureKind::Failed
        );
    }
}
