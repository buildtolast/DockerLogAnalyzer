use chrono::{DateTime, Utc};
use futures::TryStreamExt;
use mongodb::bson::{doc, DateTime as BsonDateTime};
use mongodb::Database;
use regex::Regex;
use std::collections::HashMap;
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
fn normalize_message(msg: &str) -> String {
    let s = UUID_RE.replace_all(msg, "<UUID>");
    let s = IP_RE.replace_all(&s, "<IP>");
    let s = HEX_RE.replace_all(&s, "<HEX>");
    let s = NUMBER_RE.replace_all(&s, "<N>");
    s.to_string()
}

/// Get top repeated patterns from log entries in a time window
pub async fn get_top_patterns(
    db: &Database,
    source: &str,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Result<Vec<PatternGroup>, crate::error::AlaError> {
    let collection = db.collection::<mongodb::bson::Document>("log_entries");

    // Fetch recent error/warn messages for this source
    let filter = doc! {
        "source": source,
        "timestamp": {
            "$gte": BsonDateTime::from_chrono(from),
            "$lte": BsonDateTime::from_chrono(to),
        },
        "level": { "$in": ["ERROR", "WARN", "FATAL"] },
    };

    let options = mongodb::options::FindOptions::builder()
        .sort(doc! { "timestamp": -1 })
        .limit(Some(500))
        .projection(doc! { "message": 1, "level": 1 })
        .build();

    let cursor = collection.find(filter).with_options(options).await?;
    let docs: Vec<mongodb::bson::Document> = cursor.try_collect().await?;

    // Group by normalized pattern
    let mut groups: HashMap<String, PatternGroup> = HashMap::new();

    for doc in &docs {
        let msg = doc.get_str("message").unwrap_or("");
        let level = doc.get_str("level").unwrap_or("UNKNOWN");
        let normalized = normalize_message(msg);

        let group = groups.entry(normalized.clone()).or_insert_with(|| PatternGroup {
            pattern: normalized,
            count: 0,
            level: level.to_string(),
            example: msg.to_string(),
        });
        group.count += 1;
    }

    // Sort by count descending
    let mut sorted: Vec<PatternGroup> = groups.into_values().collect();
    sorted.sort_by(|a, b| b.count.cmp(&a.count));
    sorted.truncate(10);

    Ok(sorted)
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
