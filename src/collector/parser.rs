use chrono::{DateTime, NaiveDateTime, Utc};
use regex::Regex;
use std::sync::LazyLock;
use crate::models::LogLevel;

pub struct ParsedLine {
    pub timestamp: Option<DateTime<Utc>>,
    pub level: LogLevel,
    pub message: String,
}

// Common log line patterns
static JSON_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^\s*\{.*\}\s*$"#).unwrap()
});

// ISO timestamp: 2024-01-15T14:23:01.123Z or 2024-01-15 14:23:01
static ISO_TS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:Z|[+-]\d{2}:?\d{2})?)").unwrap()
});

// Common log format: TIMESTAMP LEVEL [source] message
static LOG_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:Z|[+-]\d{2}:?\d{2})?)\s+(TRACE|DEBUG|DBG|INFO|INF|WARN|WRN|WARNING|ERROR|ERR|FATAL|FTL|CRITICAL|CRIT|PANIC)\s+(.+)").unwrap()
});

// Level-only pattern: ERROR some message
static LEVEL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(TRACE|DEBUG|DBG|INFO|INF|WARN|WRN|WARNING|ERROR|ERR|FATAL|FTL|CRITICAL|CRIT|PANIC)\s+(.+)").unwrap()
});

// Bracketed level: [ERROR] or [ERR]
static BRACKET_LEVEL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\[(TRACE|DEBUG|DBG|INFO|INF|WARN|WRN|WARNING|ERROR|ERR|FATAL|FTL|CRITICAL|CRIT|PANIC)\]").unwrap()
});

pub fn parse_log_line(line: &str, _source: &str) -> ParsedLine {
    // 1. Try JSON format
    if JSON_RE.is_match(line) {
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(line) {
            return parse_json_log(&json, line);
        }
    }

    // 2. Try common log format: TIMESTAMP LEVEL message
    if let Some(caps) = LOG_RE.captures(line) {
        let ts = parse_timestamp(caps.get(1).map(|m| m.as_str()).unwrap_or(""));
        let level = LogLevel::from_str_loose(caps.get(2).map(|m| m.as_str()).unwrap_or(""));
        let message = caps.get(3).map(|m| m.as_str()).unwrap_or(line).to_string();
        return ParsedLine { timestamp: ts, level, message };
    }

    // 3. Try to extract level from brackets: [ERROR] message
    let level = if let Some(caps) = BRACKET_LEVEL_RE.captures(line) {
        LogLevel::from_str_loose(caps.get(1).map(|m| m.as_str()).unwrap_or(""))
    } else if let Some(caps) = LEVEL_RE.captures(line) {
        LogLevel::from_str_loose(caps.get(1).map(|m| m.as_str()).unwrap_or(""))
    } else {
        // Infer level from content
        infer_level(line)
    };

    // Try to extract timestamp
    let timestamp = if let Some(caps) = ISO_TS_RE.captures(line) {
        parse_timestamp(caps.get(1).map(|m| m.as_str()).unwrap_or(""))
    } else {
        None
    };

    ParsedLine {
        timestamp,
        level,
        message: line.to_string(),
    }
}

fn parse_json_log(json: &serde_json::Value, raw: &str) -> ParsedLine {
    // Common JSON log field names
    let timestamp = json.get("timestamp")
        .or_else(|| json.get("time"))
        .or_else(|| json.get("ts"))
        .or_else(|| json.get("@timestamp"))
        .and_then(|v| v.as_str())
        .and_then(|s| parse_timestamp(s));

    let level = json.get("level")
        .or_else(|| json.get("severity"))
        .or_else(|| json.get("log_level"))
        .or_else(|| json.get("lvl"))
        .and_then(|v| v.as_str())
        .map(|s| LogLevel::from_str_loose(s))
        .unwrap_or(LogLevel::Info);

    let message = json.get("message")
        .or_else(|| json.get("msg"))
        .or_else(|| json.get("log"))
        .or_else(|| json.get("text"))
        .and_then(|v| v.as_str())
        .unwrap_or(raw)
        .to_string();

    ParsedLine { timestamp, level, message }
}

fn parse_timestamp(s: &str) -> Option<DateTime<Utc>> {
    // Try RFC 3339 / ISO 8601
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(dt.with_timezone(&Utc));
    }

    // Try common formats
    let formats = [
        "%Y-%m-%dT%H:%M:%S%.fZ",
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S",
    ];

    for fmt in &formats {
        if let Ok(dt) = NaiveDateTime::parse_from_str(s, fmt) {
            return Some(dt.and_utc());
        }
    }

    None
}

// Timestamp prefix: line starts with a date like 2024-01-15T... or 2024-01-15 14:...
static TIMESTAMP_PREFIX_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\d{4}-\d{2}-\d{2}[T ]").unwrap()
});

// New log entry: line starts with a level keyword (optionally bracketed)
static NEW_ENTRY_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:\[?\s*)(?:TRACE|DEBUG|DBG|INFO|INF|WARN|WRN|WARNING|ERROR|ERR|FATAL|FTL|CRITICAL|CRIT|PANIC)[\s\]\[]").unwrap()
});

/// Check if a line looks like the start of a new log entry (has timestamp or level prefix)
fn looks_like_new_entry(line: &str) -> bool {
    TIMESTAMP_PREFIX_RE.is_match(line) || NEW_ENTRY_RE.is_match(line)
}

/// Detect whether a line is a continuation of a previous multi-line log entry
/// (e.g., stack trace frame, exception chain, indented content).
/// Returns true if the line should be merged with the preceding entry.
pub fn is_continuation_line(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return false;
    }

    // If it looks like a standalone new log entry, it's NOT a continuation
    if looks_like_new_entry(trimmed) {
        return false;
    }

    // Positive signals: indentation or known stack trace patterns
    line.starts_with('\t')                           // Tab-indented (Java stack traces)
        || line.starts_with("  ")                    // 2+ space indented
        || trimmed.starts_with("at ")                // Java stack frame
        || trimmed.starts_with("Caused by:")         // Java chained exception
        || trimmed.starts_with("Suppressed:")        // Java suppressed exception
        || trimmed.starts_with("... ")               // Java "... 42 more"
        || trimmed.starts_with("Traceback")          // Python traceback header
        || trimmed.starts_with("File \"")            // Python stack frame
        || trimmed.starts_with("}")                  // Closing brace (multi-line JSON/object)
        || trimmed.starts_with("]")                  // Closing bracket
}

fn infer_level(line: &str) -> LogLevel {
    let lower = line.to_lowercase();
    if lower.contains("error") || lower.contains("exception") || lower.contains("failed") {
        LogLevel::Error
    } else if lower.contains("warn") {
        LogLevel::Warn
    } else if lower.contains("debug") {
        LogLevel::Debug
    } else {
        LogLevel::Info
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_iso_log() {
        let line = "2024-01-15T14:23:01.123Z ERROR Connection refused to postgres:5432";
        let parsed = parse_log_line(line, "test");
        assert!(parsed.timestamp.is_some());
        assert!(matches!(parsed.level, LogLevel::Error));
        assert!(parsed.message.contains("Connection refused"));
    }

    #[test]
    fn test_parse_json_log() {
        let line = r#"{"timestamp":"2024-01-15T14:23:01Z","level":"error","message":"Connection timeout"}"#;
        let parsed = parse_log_line(line, "test");
        assert!(parsed.timestamp.is_some());
        assert!(matches!(parsed.level, LogLevel::Error));
        assert_eq!(parsed.message, "Connection timeout");
    }

    #[test]
    fn test_parse_bracketed_level() {
        let line = "2024-01-15 14:23:01 [WARN] Slow query detected";
        let parsed = parse_log_line(line, "test");
        assert!(matches!(parsed.level, LogLevel::Warn));
    }

    #[test]
    fn test_parse_plain_text() {
        let line = "Something happened without any format";
        let parsed = parse_log_line(line, "test");
        assert!(matches!(parsed.level, LogLevel::Info));
        assert_eq!(parsed.message, line);
    }

    #[test]
    fn test_infer_error_level() {
        let line = "Application failed to start due to exception";
        let parsed = parse_log_line(line, "test");
        assert!(matches!(parsed.level, LogLevel::Error));
    }

    // ─── Continuation line detection tests ──────────────────────

    #[test]
    fn test_continuation_java_stack_frame() {
        assert!(is_continuation_line("\tat com.example.Service.connect(Service.java:42)"));
        assert!(is_continuation_line("  at com.example.App.main(App.java:10)"));
        assert!(is_continuation_line("    at java.lang.Thread.run(Thread.java:750)"));
    }

    #[test]
    fn test_continuation_java_caused_by() {
        assert!(is_continuation_line("Caused by: java.net.ConnectException: Connection refused"));
        assert!(is_continuation_line("Suppressed: java.io.IOException: Stream closed"));
        assert!(is_continuation_line("... 42 more"));
    }

    #[test]
    fn test_continuation_python_traceback() {
        assert!(is_continuation_line("Traceback (most recent call last):"));
        assert!(is_continuation_line("  File \"/app/main.py\", line 42, in connect"));
    }

    #[test]
    fn test_continuation_indented_lines() {
        assert!(is_continuation_line("    indented content"));
        assert!(is_continuation_line("\ttab indented"));
        assert!(is_continuation_line("  double space indent"));
    }

    #[test]
    fn test_continuation_closing_braces() {
        assert!(is_continuation_line("}"));
        assert!(is_continuation_line("]"));
        assert!(is_continuation_line("  }"));
    }

    #[test]
    fn test_not_continuation_timestamp_line() {
        assert!(!is_continuation_line("2024-01-15T14:23:01.123Z ERROR Connection refused"));
        assert!(!is_continuation_line("2024-01-15 14:23:01 INFO Request processed"));
    }

    #[test]
    fn test_not_continuation_level_line() {
        assert!(!is_continuation_line("ERROR Something bad happened"));
        assert!(!is_continuation_line("[WARN] Slow query detected"));
        assert!(!is_continuation_line("INFO Health check passed"));
    }

    #[test]
    fn test_not_continuation_empty_line() {
        assert!(!is_continuation_line(""));
        assert!(!is_continuation_line("   "));
    }

    #[test]
    fn test_not_continuation_normal_message() {
        // A non-indented, non-timestamped message that's also not a stack frame
        // This is ambiguous — but since it doesn't have positive signals, it's NOT a continuation
        assert!(!is_continuation_line("Connection pool: 184 active, 44 idle"));
    }
}
