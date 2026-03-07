use chrono::{DateTime, Utc};
use futures::TryStreamExt;
use mongodb::bson::{doc, DateTime as BsonDateTime};
use mongodb::Database;
use regex::Regex;
use std::sync::LazyLock;
use tracing::debug;

use crate::analyzer::query_shape::normalize_to_shape;
use crate::models::DetectedQuery;

/// Extracted query info from a log message
pub struct QueryInfo {
    pub operation: String,
    pub collection_name: String,
    pub duration_ms: Option<f64>,
    pub query_text: String,
    pub query_body: Option<String>,
}

/// Extract balanced brace content `{...}` from text starting at `search_start`.
/// Handles nested braces correctly.
fn extract_brace_content(text: &str, search_start: usize) -> Option<String> {
    let bytes = text.as_bytes();
    let mut brace_start = None;
    let mut depth: i32 = 0;
    let mut in_string = false;
    let mut string_char: u8 = 0;

    let start = search_start.min(text.len());
    for i in start..bytes.len() {
        if in_string {
            if bytes[i] == string_char && (i == 0 || bytes[i - 1] != b'\\') {
                in_string = false;
            }
            continue;
        }
        match bytes[i] {
            b'"' | b'\'' => {
                in_string = true;
                string_char = bytes[i];
            }
            b'{' => {
                if brace_start.is_none() {
                    brace_start = Some(i);
                }
                depth += 1;
            }
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    if let Some(start) = brace_start {
                        return Some(text[start..=i].to_string());
                    }
                }
            }
            _ => {}
        }
    }
    None
}

/// Extract query body after a keyword like "query:" or "filter:"
fn extract_after_keyword(text: &str, keyword: &str) -> Option<String> {
    let lower = text.to_lowercase();
    if let Some(pos) = lower.find(keyword) {
        extract_brace_content(text, pos + keyword.len())
    } else {
        None
    }
}

/// Extract query body from a method call like `.find({...})` or `.insertOne({...})`
fn extract_method_body(text: &str, caps_end: usize) -> Option<String> {
    // Look for the opening paren, then extract the first brace block
    let search = if caps_end > 0 { caps_end.saturating_sub(1) } else { 0 };
    extract_brace_content(text, search)
}

// MongoDB shell-style: db.users.find({...})
static SHELL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"db\.(\w+)\.(find|findOne|findOneAndUpdate|findOneAndDelete|findOneAndReplace|insert|insertOne|insertMany|update|updateOne|updateMany|delete|deleteOne|deleteMany|aggregate|countDocuments|estimatedDocumentCount|distinct|bulkWrite|replaceOne)\s*\(").unwrap()
});

// Mongoose debug: Mongoose: users.find({ email: ... })
static MONGOOSE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"Mongoose:\s*(\w+)\.(find|findOne|save|create|update|updateOne|updateMany|remove|deleteOne|deleteMany|aggregate|countDocuments|distinct|findOneAndUpdate|findOneAndDelete)\s*\(").unwrap()
});

// MongoDB driver command: command started/succeeded/failed { find: "users" ... }
static DRIVER_CMD_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"command\s+(?:started|succeeded|failed).*?[{,]\s*(?:"?(find|insert|update|delete|aggregate|getMore|count|distinct|findAndModify)"?\s*:\s*"?(\w+)"?)"#).unwrap()
});

// JSON profiler style: "op": "query", "ns": "mydb.users"
static PROFILER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#""op"\s*:\s*"(query|insert|update|remove|command|getmore)".*?"ns"\s*:\s*"[^"]*\.(\w+)""#).unwrap()
});

// Generic MongoDB operation log: MongoDB query: find on collection 'users' took 45ms
static GENERIC_MONGO_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)(?:mongo(?:db)?|mgo)\s+(?:query|operation)?:?\s*(find|insert|update|delete|aggregate|count)\w*\s+(?:on\s+)?(?:collection\s+)?['"]?(\w+)['"]?"#).unwrap()
});

// Node.js/Python driver structured log: "find" command on "users" collection, or command find { ... } on mydb.users
static STRUCTURED_CMD_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)(?:"?(find|insert|update|delete|aggregate|getMore|count|distinct|findAndModify)"?\s+command\s+on\s+"?(\w+)"?|command\s+"?(find|insert|update|delete|aggregate|getMore|count|distinct|findAndModify)"?\s+.*?(?:on\s+\w+\.)?(\w+))"#).unwrap()
});

// Collection operation log: users.find() or collection.users.find({...}) — common in ORMs and ODMs
static COLLECTION_OP_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:collection[.:])?(\w+)\.(find|findOne|findOneAndUpdate|findOneAndDelete|insert|insertOne|insertMany|update|updateOne|updateMany|delete|deleteOne|deleteMany|aggregate|countDocuments|distinct|bulkWrite|replaceOne|save|create|remove)\s*\(").unwrap()
});

// Spring Data MongoTemplate: "find using query: {...} in collection: users"
// Also: "Calling update using query: {...} in collection: users"
// Also: "Executing aggregation: [...] in collection users"
static MONGO_TEMPLATE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)(?:(find|insert|update|delete|remove|count|aggregate|distinct)\s+using\s+query|Calling\s+(find|insert|update|delete|remove|count)\w*|Executing\s+(find|aggregation|count|distinct)\w*).*?(?:in\s+collection|on\s+collection)[:\s]+(\w+)"#).unwrap()
});

// Duration extraction: 45ms, 1234.5ms, 2675 ms, took 150ms, "millis": 250, (45ms), in 45ms
static DURATION_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?:took\s+|[:(]\s*|in\s+|"millis"\s*:\s*)(\d+(?:\.\d+)?)\s*(?:ms)?"#).unwrap()
});

// Slow query: "Slow query detected: 2675ms" or "slow query: 150ms"
static SLOW_QUERY_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)slow\s+query[^:]*:\s*(\d+(?:\.\d+)?)\s*ms").unwrap()
});

/// Normalize an operation name to a canonical form
fn normalize_operation(op: &str) -> String {
    match op.to_lowercase().as_str() {
        "find" | "findone" | "findoneanduodate" | "findoneanddelete" | "findoneandreoplace"
        | "query" | "getmore" => "find".to_string(),
        "insert" | "insertone" | "insertmany" | "save" | "create" => "insert".to_string(),
        "update" | "updateone" | "updatemany" | "findoneandupdate" | "replaceone"
        | "findandmodify" => "update".to_string(),
        "delete" | "deleteone" | "deletemany" | "remove" | "findoneanddelete2" => {
            "delete".to_string()
        }
        "aggregate" | "aggregation" => "aggregate".to_string(),
        "count" | "countdocuments" | "estimateddocumentcount" => "count".to_string(),
        "distinct" => "distinct".to_string(),
        "bulkwrite" => "bulkWrite".to_string(),
        _ => op.to_lowercase(),
    }
}

/// Detect a MongoDB query in a log message
pub fn detect_query(message: &str) -> Option<QueryInfo> {
    // Try shell-style: db.users.find(...)
    if let Some(caps) = SHELL_RE.captures(message) {
        let collection = caps.get(1)?.as_str().to_string();
        let operation = normalize_operation(caps.get(2)?.as_str());
        let duration = extract_duration(message);
        let query_body = extract_method_body(message, caps.get(0)?.end());
        return Some(QueryInfo {
            operation,
            collection_name: collection,
            duration_ms: duration,
            query_text: message.to_string(),
            query_body,
        });
    }

    // Try Mongoose debug: Mongoose: users.find(...)
    if let Some(caps) = MONGOOSE_RE.captures(message) {
        let collection = caps.get(1)?.as_str().to_string();
        let operation = normalize_operation(caps.get(2)?.as_str());
        let duration = extract_duration(message);
        let query_body = extract_method_body(message, caps.get(0)?.end());
        return Some(QueryInfo {
            operation,
            collection_name: collection,
            duration_ms: duration,
            query_text: message.to_string(),
            query_body,
        });
    }

    // Try driver command: command started { find: "users", filter: {...} }
    if let Some(caps) = DRIVER_CMD_RE.captures(message) {
        let operation = normalize_operation(caps.get(1)?.as_str());
        let collection = caps.get(2)?.as_str().to_string();
        let duration = extract_duration(message);
        let query_body = extract_after_keyword(message, "filter:")
            .or_else(|| extract_after_keyword(message, "query:"));
        return Some(QueryInfo {
            operation,
            collection_name: collection,
            duration_ms: duration,
            query_text: message.to_string(),
            query_body,
        });
    }

    // Try JSON profiler: "op": "query", "ns": "mydb.users"
    if let Some(caps) = PROFILER_RE.captures(message) {
        let operation = normalize_operation(caps.get(1)?.as_str());
        let collection = caps.get(2)?.as_str().to_string();
        let duration = extract_duration(message);
        // Try to extract filter from profiler JSON command
        let query_body = extract_after_keyword(message, "\"filter\":")
            .or_else(|| extract_after_keyword(message, "\"query\":"));
        return Some(QueryInfo {
            operation,
            collection_name: collection,
            duration_ms: duration,
            query_text: message.to_string(),
            query_body,
        });
    }

    // Try generic MongoDB operation log
    if let Some(caps) = GENERIC_MONGO_RE.captures(message) {
        let operation = normalize_operation(caps.get(1)?.as_str());
        let collection = caps.get(2)?.as_str().to_string();
        let duration = extract_duration(message);
        let query_body = extract_brace_content(message, caps.get(0)?.end());
        return Some(QueryInfo {
            operation,
            collection_name: collection,
            duration_ms: duration,
            query_text: message.to_string(),
            query_body,
        });
    }

    // Try structured command log: "find" command on "users" or command find on db.users
    if let Some(caps) = STRUCTURED_CMD_RE.captures(message) {
        let (op_str, coll_str) = if let (Some(op), Some(coll)) = (caps.get(1), caps.get(2)) {
            (op.as_str(), coll.as_str())
        } else if let (Some(op), Some(coll)) = (caps.get(3), caps.get(4)) {
            (op.as_str(), coll.as_str())
        } else {
            return None;
        };
        let operation = normalize_operation(op_str);
        let duration = extract_duration(message);
        let query_body = extract_after_keyword(message, "filter:")
            .or_else(|| extract_brace_content(message, caps.get(0)?.end()));
        return Some(QueryInfo {
            operation,
            collection_name: coll_str.to_string(),
            duration_ms: duration,
            query_text: message.to_string(),
            query_body,
        });
    }

    // Try Spring Data MongoTemplate: "find using query: {...} in collection: users"
    if let Some(caps) = MONGO_TEMPLATE_RE.captures(message) {
        // Collection is in group 4 (last group)
        let collection = caps.get(4)?.as_str().to_string();
        // Operation is in group 1, 2, or 3 depending on which alternative matched
        let op_str = caps.get(1)
            .or_else(|| caps.get(2))
            .or_else(|| caps.get(3))
            .map(|m| m.as_str())
            .unwrap_or("find");
        let operation = normalize_operation(op_str);
        let duration = extract_duration(message);
        let query_body = extract_after_keyword(message, "query:");
        return Some(QueryInfo {
            operation,
            collection_name: collection,
            duration_ms: duration,
            query_text: message.to_string(),
            query_body,
        });
    }

    // Try collection.operation() pattern (ORMs, ODMs)
    if let Some(caps) = COLLECTION_OP_RE.captures(message) {
        let collection = caps.get(1)?.as_str().to_string();
        // Skip false positives: common non-collection words
        if !matches!(
            collection.as_str(),
            "console" | "window" | "document" | "Math" | "JSON" | "Object" | "Array"
                | "String" | "Date" | "Promise" | "Error"
        ) {
            let operation = normalize_operation(caps.get(2)?.as_str());
            let duration = extract_duration(message);
            let query_body = extract_method_body(message, caps.get(0)?.end());
            return Some(QueryInfo {
                operation,
                collection_name: collection,
                duration_ms: duration,
                query_text: message.to_string(),
                query_body,
            });
        }
    }

    // Try slow query pattern (no collection info, but captures duration)
    if let Some(caps) = SLOW_QUERY_RE.captures(message) {
        let duration: f64 = caps.get(1)?.as_str().parse().ok()?;
        return Some(QueryInfo {
            operation: "find".to_string(), // assume find for slow queries
            collection_name: "unknown".to_string(),
            duration_ms: Some(duration),
            query_text: message.to_string(),
            query_body: None,
        });
    }

    None
}

/// Extract duration in ms from a message
fn extract_duration(message: &str) -> Option<f64> {
    DURATION_RE
        .captures(message)
        .and_then(|caps| caps.get(1)?.as_str().parse::<f64>().ok())
}

/// Scan recent log entries for MongoDB queries
pub async fn scan_logs_for_queries(
    db: &Database,
    source: &str,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Result<Vec<DetectedQuery>, crate::error::DlaError> {
    let collection = db.collection::<mongodb::bson::Document>("log_entries");

    // Fetch log messages for this source in the time window
    let filter = doc! {
        "source": source,
        "ingested_at": {
            "$gte": BsonDateTime::from_chrono(from),
            "$lte": BsonDateTime::from_chrono(to),
        },
    };

    let options = mongodb::options::FindOptions::builder()
        .sort(doc! { "timestamp": -1 })
        .limit(Some(2000)) // scan up to 2000 recent entries
        .projection(doc! { "timestamp": 1, "message": 1, "raw_line": 1, "ingested_at": 1 })
        .build();

    let cursor = collection.find(filter).with_options(options).await?;
    let docs: Vec<mongodb::bson::Document> = cursor.try_collect().await?;

    let mut detected = Vec::new();

    for doc in &docs {
        let message = doc.get_str("message").unwrap_or("");
        let raw_line = doc.get_str("raw_line").unwrap_or("");

        // Try message first, then raw_line as fallback
        let qi = detect_query(message).or_else(|| {
            if !raw_line.is_empty() && raw_line != message {
                detect_query(raw_line)
            } else {
                None
            }
        });

        if let Some(qi) = qi {
            let timestamp = doc
                .get_datetime("timestamp")
                .map(|d| d.to_chrono())
                .unwrap_or(Utc::now());
            let ingested_at = doc
                .get_datetime("ingested_at")
                .map(|d| d.to_chrono())
                .unwrap_or(Utc::now());

            let query_shape = qi.query_body.as_ref()
                .map(|body| normalize_to_shape(body));

            detected.push(DetectedQuery {
                id: None,
                timestamp,
                source: source.to_string(),
                operation: qi.operation,
                collection_name: qi.collection_name,
                duration_ms: qi.duration_ms,
                query_text: qi.query_text,
                raw_line: if raw_line.is_empty() { message.to_string() } else { raw_line.to_string() },
                ingested_at,
                query_body: qi.query_body,
                query_shape,
            });
        }
    }

    debug!(
        "Scanned {} log entries for source '{}', detected {} queries",
        docs.len(),
        source,
        detected.len()
    );

    Ok(detected)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detect_shell_style() {
        let msg = "db.users.find({ email: 'test@example.com' })";
        let q = detect_query(msg).unwrap();
        assert_eq!(q.operation, "find");
        assert_eq!(q.collection_name, "users");
    }

    #[test]
    fn test_detect_shell_insert() {
        let msg = "db.orders.insertOne({ item: 'widget', qty: 5 })";
        let q = detect_query(msg).unwrap();
        assert_eq!(q.operation, "insert");
        assert_eq!(q.collection_name, "orders");
    }

    #[test]
    fn test_detect_mongoose_debug() {
        let msg = "Mongoose: users.find({ email: 'test@example.com' }, { projection: {} })";
        let q = detect_query(msg).unwrap();
        assert_eq!(q.operation, "find");
        assert_eq!(q.collection_name, "users");
    }

    #[test]
    fn test_detect_driver_command() {
        let msg = r#"command started { find: "users", filter: { active: true } } took 45ms"#;
        let q = detect_query(msg).unwrap();
        assert_eq!(q.operation, "find");
        assert_eq!(q.collection_name, "users");
        assert_eq!(q.duration_ms, Some(45.0));
    }

    #[test]
    fn test_detect_profiler() {
        let msg = r#"{ "op": "query", "ns": "mydb.users", "millis": 250 }"#;
        let q = detect_query(msg).unwrap();
        assert_eq!(q.operation, "find");
        assert_eq!(q.collection_name, "users");
        assert_eq!(q.duration_ms, Some(250.0));
    }

    #[test]
    fn test_detect_profiler_with_ms() {
        let msg = r#"{ "op": "insert", "ns": "mydb.orders" } took 150ms"#;
        let q = detect_query(msg).unwrap();
        assert_eq!(q.operation, "insert");
        assert_eq!(q.collection_name, "orders");
        assert_eq!(q.duration_ms, Some(150.0));
    }

    #[test]
    fn test_detect_slow_query() {
        let msg = "Slow query detected: 2675ms";
        let q = detect_query(msg).unwrap();
        assert_eq!(q.duration_ms, Some(2675.0));
    }

    #[test]
    fn test_detect_generic_mongo() {
        let msg = "MongoDB query: find on collection 'users' took 45ms";
        let q = detect_query(msg).unwrap();
        assert_eq!(q.operation, "find");
        assert_eq!(q.collection_name, "users");
        assert_eq!(q.duration_ms, Some(45.0));
    }

    #[test]
    fn test_no_detect_normal_message() {
        let msg = "Connection pool: 184 active, 44 idle";
        assert!(detect_query(msg).is_none());
    }

    #[test]
    fn test_extract_duration() {
        assert_eq!(extract_duration("took 45ms"), Some(45.0));
        assert_eq!(extract_duration("in 1234.5 ms"), Some(1234.5));
        assert_eq!(extract_duration("no duration here"), None);
    }

    #[test]
    fn test_detect_collection_op() {
        let msg = r#"users.findOne({ email: "test@example.com" }) took 12ms"#;
        let q = detect_query(msg).unwrap();
        assert_eq!(q.operation, "find");
        assert_eq!(q.collection_name, "users");
        assert_eq!(q.duration_ms, Some(12.0));
    }

    #[test]
    fn test_detect_collection_op_with_source_prefix() {
        let msg = r#"[web-api] orders.insertOne({ item: "widget" }) took 5ms"#;
        let q = detect_query(msg).unwrap();
        assert_eq!(q.operation, "insert");
        assert_eq!(q.collection_name, "orders");
    }

    #[test]
    fn test_detect_mongoose_with_duration() {
        let msg = r#"Mongoose: sessions.find({ active: true }) (23ms)"#;
        let q = detect_query(msg).unwrap();
        assert_eq!(q.operation, "find");
        assert_eq!(q.collection_name, "sessions");
        assert_eq!(q.duration_ms, Some(23.0));
    }

    #[test]
    fn test_no_detect_false_positive() {
        let msg = "console.log('test message')";
        assert!(detect_query(msg).is_none());
    }

    #[test]
    fn test_detect_mongotemplate_find() {
        let msg = r#"find using query: { "email" : "test@example.com" } fields: Document{{}} for class: class com.example.User in collection: users"#;
        let q = detect_query(msg).unwrap();
        assert_eq!(q.operation, "find");
        assert_eq!(q.collection_name, "users");
    }

    #[test]
    fn test_detect_mongotemplate_update() {
        let msg = r#"Calling update using query: { "status" : "active" } and update: { "$set" : { "status" : "inactive" } } in collection: orders"#;
        let q = detect_query(msg).unwrap();
        assert_eq!(q.operation, "update");
        assert_eq!(q.collection_name, "orders");
    }

    #[test]
    fn test_detect_mongotemplate_aggregate() {
        let msg = "Executing aggregation: [{ $match: { active: true } }] in collection users";
        let q = detect_query(msg).unwrap();
        assert_eq!(q.operation, "aggregate");
        assert_eq!(q.collection_name, "users");
    }

    // ─── Query body extraction tests ──────────────────────

    #[test]
    fn test_extract_body_shell() {
        let msg = "db.users.find({ email: 'test@example.com' })";
        let q = detect_query(msg).unwrap();
        assert_eq!(q.query_body.as_deref(), Some("{ email: 'test@example.com' }"));
    }

    #[test]
    fn test_extract_body_mongoose() {
        let msg = "Mongoose: users.find({ active: true }, { projection: {} })";
        let q = detect_query(msg).unwrap();
        assert_eq!(q.query_body.as_deref(), Some("{ active: true }"));
    }

    #[test]
    fn test_extract_body_driver_filter() {
        let msg = r#"command started { find: "users", filter: { active: true } } took 45ms"#;
        let q = detect_query(msg).unwrap();
        assert_eq!(q.query_body.as_deref(), Some("{ active: true }"));
    }

    #[test]
    fn test_extract_body_mongotemplate() {
        let msg = r#"find using query: { "email" : "test@example.com" } fields: Document{{}} for class: class com.example.User in collection: users"#;
        let q = detect_query(msg).unwrap();
        assert_eq!(q.query_body.as_deref(), Some(r#"{ "email" : "test@example.com" }"#));
    }

    #[test]
    fn test_extract_body_collection_op() {
        let msg = r#"users.findOne({ email: "test@example.com" }) took 12ms"#;
        let q = detect_query(msg).unwrap();
        assert_eq!(q.query_body.as_deref(), Some(r#"{ email: "test@example.com" }"#));
    }

    #[test]
    fn test_extract_body_nested_braces() {
        let msg = r#"db.orders.find({ status: { $in: ["pending", "active"] }, amount: { $gt: 100 } })"#;
        let q = detect_query(msg).unwrap();
        let body = q.query_body.as_deref().unwrap();
        assert!(body.starts_with('{'));
        assert!(body.ends_with('}'));
        assert!(body.contains("$in"));
        assert!(body.contains("$gt"));
    }

    #[test]
    fn test_extract_body_insert() {
        let msg = "db.orders.insertOne({ item: 'widget', qty: 5 })";
        let q = detect_query(msg).unwrap();
        assert_eq!(q.query_body.as_deref(), Some("{ item: 'widget', qty: 5 }"));
    }

    #[test]
    fn test_extract_body_slow_query_none() {
        let msg = "Slow query detected: 2675ms";
        let q = detect_query(msg).unwrap();
        assert!(q.query_body.is_none());
    }

    #[test]
    fn test_detect_mongotemplate_count() {
        let msg = r#"count using query: { "type" : "premium" } in collection: subscriptions"#;
        let q = detect_query(msg).unwrap();
        assert_eq!(q.operation, "count");
        assert_eq!(q.collection_name, "subscriptions");
    }
}
