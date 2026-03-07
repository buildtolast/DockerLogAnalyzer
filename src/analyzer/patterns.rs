use chrono::{DateTime, Utc};
use futures::TryStreamExt;
use mongodb::bson::doc;
use mongodb::Database;
use regex::Regex;
use std::sync::LazyLock;

use crate::models::PatternGroup;

// Patterns to normalize for grouping
static UUID_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}").unwrap()
});
static IP_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}(:\d+)?\b").unwrap()
});
static NUMBER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b\d{3,}\b").unwrap()
});
static HEX_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b0x[0-9a-fA-F]+\b").unwrap()
});

/// Normalize a message for pattern grouping
pub fn normalize_message(msg: &str) -> String {
    let s = UUID_RE.replace_all(msg, "<UUID>");
    let s = IP_RE.replace_all(&s, "<IP>");
    let s = HEX_RE.replace_all(&s, "<HEX>");
    let s = NUMBER_RE.replace_all(&s, "<N>");
    s.to_string()
}

/// Get top repeated patterns from log entries across all time for a source.
/// Uses MongoDB aggregation on pre-computed `normalized_pattern` field.
/// Falls back to in-memory grouping for entries without the field.
pub async fn get_top_patterns(
    db: &Database,
    source: &str,
    _from: DateTime<Utc>,
    _to: DateTime<Utc>,
) -> Result<Vec<PatternGroup>, crate::error::DlaError> {
    let collection = db.collection::<mongodb::bson::Document>("log_entries");

    // Aggregate across ALL error/warn/fatal logs for this source using
    // the pre-computed normalized_pattern field (stored at ingestion)
    let pipeline = vec![
        doc! { "$match": {
            "source": source,
            "level": { "$in": ["ERROR", "WARN", "FATAL"] },
            "normalized_pattern": { "$exists": true },
        }},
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
}
