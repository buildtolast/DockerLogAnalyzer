use chrono::{DateTime, Utc};
use futures::TryStreamExt;
use mongodb::bson::doc;
use mongodb::Database;
use regex::Regex;
use std::sync::LazyLock;

use crate::models::PatternGroup;

// Patterns to normalize for grouping (order matters: specific patterns first)
// ISO 8601 datetime: 2024-01-15T14:23:01.123Z or 2024-01-15 14:23:01+00:00
static DATETIME_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:Z|[+-]\d{2}:?\d{2})?").unwrap()
});
// Date-only: 2024-01-15
static DATE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b\d{4}-\d{2}-\d{2}\b").unwrap()
});
// Time-only: 14:23:01 or 14:23:01.123
static TIME_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b\d{2}:\d{2}:\d{2}(?:\.\d+)?\b").unwrap()
});
static UUID_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}").unwrap()
});
static IP_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}(:\d+)?\b").unwrap()
});
static NUMBER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b\d{2,}\b").unwrap()
});
static HEX_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b0x[0-9a-fA-F]+\b").unwrap()
});

/// Normalize a message for pattern grouping.
/// Replaces timestamps, UUIDs, IPs, hex values, and numbers (2+ digits)
/// with placeholders so identical error messages at different times group together.
pub fn normalize_message(msg: &str) -> String {
    // Order matters: replace most specific patterns first
    let s = DATETIME_RE.replace_all(msg, "<TS>");
    let s = DATE_RE.replace_all(&s, "<TS>");
    let s = TIME_RE.replace_all(&s, "<TS>");
    let s = UUID_RE.replace_all(&s, "<UUID>");
    let s = IP_RE.replace_all(&s, "<IP>");
    let s = HEX_RE.replace_all(&s, "<HEX>");
    let s = NUMBER_RE.replace_all(&s, "<N>");
    s.to_string()
}

/// Get top repeated patterns from log entries across all time for a source.
/// Uses MongoDB aggregation on pre-computed `normalized_pattern` field.
/// Excludes patterns whose normalized text matches any suppressed key.
pub async fn get_top_patterns(
    db: &Database,
    source: &str,
    _from: DateTime<Utc>,
    _to: DateTime<Utc>,
    suppressed_patterns: &[String],
) -> Result<Vec<PatternGroup>, crate::error::DlaError> {
    let collection = db.collection::<mongodb::bson::Document>("log_entries");

    // Build match filter — exclude suppressed normalized patterns at the DB level
    let mut match_filter = doc! {
        "source": source,
        "level": { "$in": ["ERROR", "FATAL"] },
    };
    // Combine $exists and $nin into a single operator document to avoid key overwrite
    if suppressed_patterns.is_empty() {
        match_filter.insert("normalized_pattern", doc! { "$exists": true });
    } else {
        match_filter.insert("normalized_pattern", doc! { "$exists": true, "$nin": suppressed_patterns });
    }

    // Aggregate across ERROR/FATAL logs for this source using
    // the pre-computed normalized_pattern field (stored at ingestion)
    let pipeline = vec![
        doc! { "$match": match_filter },
        doc! { "$group": {
            "_id": "$normalized_pattern",
            "count": { "$sum": 1 },
            "level": { "$first": "$level" },
            "example": { "$first": "$message" },
        }},
        doc! { "$sort": { "count": -1 } },
        doc! { "$limit": 10 },
    ];

    let cursor = collection.aggregate(pipeline).await?;
    let docs: Vec<mongodb::bson::Document> = cursor.try_collect().await?;

    let mut results = Vec::new();
    for d in &docs {
        let pattern = d.get_str("_id").unwrap_or("").to_string();
        let count = d.get_i64("count")
            .unwrap_or(d.get_i32("count").map(|v| v as i64).unwrap_or(0));
        let level = d.get_str("level").unwrap_or("ERROR").to_string();
        let example = d.get_str("example").unwrap_or("").to_string();
        // Use first line of example only
        let example_first = example.split('\n').next().unwrap_or("").to_string();

        results.push(PatternGroup {
            pattern,
            count,
            level,
            example: example_first,
        });
    }

    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_uuid() {
        let msg = "Failed to process request 550e8400-e29b-41d4-a716-446655440000";
        let norm = normalize_message(msg);
        assert!(norm.contains("<UUID>"));
        assert!(!norm.contains("550e8400"));
    }

    #[test]
    fn test_normalize_ip() {
        let msg = "Connection refused to 192.168.1.100:5432";
        let norm = normalize_message(msg);
        assert!(norm.contains("<IP>"));
    }

    #[test]
    fn test_normalize_numbers() {
        let msg = "Processed 12345 records in 67890 milliseconds";
        let norm = normalize_message(msg);
        assert_eq!(norm.matches("<N>").count(), 2);
    }

    #[test]
    fn test_normalize_two_digit_numbers() {
        let msg = "Retry attempt 42 of 50 failed";
        let norm = normalize_message(msg);
        assert_eq!(norm, "Retry attempt <N> of <N> failed");
    }

    #[test]
    fn test_normalize_iso_datetime() {
        let msg = "2024-01-15T14:23:01.123Z ERROR Connection refused";
        let norm = normalize_message(msg);
        assert!(norm.contains("<TS>"));
        assert!(!norm.contains("2024"));
        assert!(!norm.contains("14:23"));
    }

    #[test]
    fn test_normalize_datetime_space() {
        let msg = "Last seen at 2024-01-15 14:23:01 before disconnect";
        let norm = normalize_message(msg);
        assert!(norm.contains("<TS>"));
        assert!(!norm.contains("2024"));
    }

    #[test]
    fn test_normalize_date_only() {
        let msg = "Report for 2024-01-15 is ready";
        let norm = normalize_message(msg);
        assert!(norm.contains("<TS>"));
        assert!(!norm.contains("2024"));
    }

    #[test]
    fn test_normalize_time_only() {
        let msg = "Scheduled task failed at 14:23:01";
        let norm = normalize_message(msg);
        assert!(norm.contains("<TS>"));
        assert!(!norm.contains("14:23"));
    }

    #[test]
    fn test_same_error_different_timestamps_group() {
        let msg1 = "2024-01-15T14:23:01.123Z [ERROR] Connection refused";
        let msg2 = "2024-01-15T14:25:03.456Z [ERROR] Connection refused";
        let norm1 = normalize_message(msg1);
        let norm2 = normalize_message(msg2);
        assert_eq!(norm1, norm2, "Same error at different times should normalize identically");
    }
}
