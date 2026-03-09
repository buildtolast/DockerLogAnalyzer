use chrono::{DateTime, Utc};
use futures::TryStreamExt;
use mongodb::bson::{self, doc, Document, Bson};
use mongodb::Database;
use mongodb::options::FindOptions;
use crate::analyzer::patterns::normalize_message;
use crate::error::DlaError;
use crate::models::{LogEntry, AnalyticsSnapshot, LogSummary, SearchQuery, SearchResult, SourceInfo, LogLevel, DetectedQuery, QueryAnalytics, OperationCount, CollectionStats, PatternBreakdown, PatternSourceCount, PatternVariation, QueryShapeGroup, QueryShapeAnalytics, ExplainResult, SuppressedPattern};

/// Convert a LogEntry to a BSON Document with proper Date types
fn log_entry_to_doc(entry: &LogEntry) -> Document {
    let mut d = doc! {
        "timestamp": bson::DateTime::from_chrono(entry.timestamp),
        "level": entry.level.as_str(),
        "source": &entry.source,
        "message": &entry.message,
        "raw_line": &entry.raw_line,
        "file_path": &entry.file_path,
        "ingested_at": bson::DateTime::from_chrono(entry.ingested_at),
        "line_count": entry.line_count as i32,
    };
    // Store normalized pattern for ERROR/FATAL entries (used by pattern grouping)
    match entry.level {
        LogLevel::Error | LogLevel::Fatal => {
            let first_line = entry.message.split('\n').next().unwrap_or("");
            d.insert("normalized_pattern", normalize_message(first_line));
        }
        _ => {}
    }
    d
}

/// Convert a BSON Document back to a LogEntry
fn doc_to_log_entry(doc: &Document) -> Option<LogEntry> {
    Some(LogEntry {
        id: doc.get_object_id("_id").ok().map(|oid| oid.to_owned()),
        timestamp: doc.get_datetime("timestamp").ok()?.to_chrono(),
        level: LogLevel::from_str_loose(doc.get_str("level").unwrap_or("UNKNOWN")),
        source: doc.get_str("source").unwrap_or("").to_string(),
        message: doc.get_str("message").unwrap_or("").to_string(),
        raw_line: doc.get_str("raw_line").unwrap_or("").to_string(),
        file_path: doc.get_str("file_path").unwrap_or("").to_string(),
        ingested_at: doc.get_datetime("ingested_at").ok()?.to_chrono(),
        line_count: doc.get_i32("line_count").unwrap_or(1) as u32,
    })
}

/// Convert an AnalyticsSnapshot to a BSON Document with proper Date types
fn analytics_to_doc(s: &AnalyticsSnapshot) -> Document {
    let patterns: Vec<Bson> = s.top_patterns.iter().map(|p| {
        Bson::Document(doc! {
            "pattern": &p.pattern,
            "count": p.count,
            "level": &p.level,
            "example": &p.example,
        })
    }).collect();

    doc! {
        "window_start": bson::DateTime::from_chrono(s.window_start),
        "window_end": bson::DateTime::from_chrono(s.window_end),
        "source": &s.source,
        "error_count": s.error_count,
        "warn_count": s.warn_count,
        "info_count": s.info_count,
        "debug_count": s.debug_count,
        "total_count": s.total_count,
        "error_rate": s.error_rate,
        "log_rate": s.log_rate,
        "top_patterns": patterns,
        "anomaly_detected": s.anomaly_detected,
        "computed_at": bson::DateTime::from_chrono(s.computed_at),
    }
}

/// Convert a BSON Document to AnalyticsSnapshot
fn doc_to_analytics(doc: &Document) -> Option<AnalyticsSnapshot> {
    let top_patterns = doc.get_array("top_patterns").ok()
        .map(|arr| {
            arr.iter().filter_map(|b| {
                if let Bson::Document(d) = b {
                    Some(crate::models::PatternGroup {
                        pattern: d.get_str("pattern").unwrap_or("").to_string(),
                        count: d.get_i64("count").unwrap_or(d.get_i32("count").map(|v| v as i64).unwrap_or(0)),
                        level: d.get_str("level").unwrap_or("").to_string(),
                        example: d.get_str("example").unwrap_or("").to_string(),
                    })
                } else { None }
            }).collect()
        })
        .unwrap_or_default();

    Some(AnalyticsSnapshot {
        id: doc.get_object_id("_id").ok().map(|oid| oid.to_owned()),
        window_start: doc.get_datetime("window_start").ok()?.to_chrono(),
        window_end: doc.get_datetime("window_end").ok()?.to_chrono(),
        source: doc.get_str("source").unwrap_or("").to_string(),
        error_count: doc.get_i64("error_count").unwrap_or(doc.get_i32("error_count").map(|v| v as i64).unwrap_or(0)),
        warn_count: doc.get_i64("warn_count").unwrap_or(doc.get_i32("warn_count").map(|v| v as i64).unwrap_or(0)),
        info_count: doc.get_i64("info_count").unwrap_or(doc.get_i32("info_count").map(|v| v as i64).unwrap_or(0)),
        debug_count: doc.get_i64("debug_count").unwrap_or(doc.get_i32("debug_count").map(|v| v as i64).unwrap_or(0)),
        total_count: doc.get_i64("total_count").unwrap_or(doc.get_i32("total_count").map(|v| v as i64).unwrap_or(0)),
        error_rate: doc.get_f64("error_rate").unwrap_or(0.0),
        log_rate: doc.get_f64("log_rate").unwrap_or(0.0),
        top_patterns,
        anomaly_detected: doc.get_bool("anomaly_detected").unwrap_or(false),
        computed_at: doc.get_datetime("computed_at").ok()?.to_chrono(),
    })
}

/// Insert a batch of log entries with proper BSON Date types
pub async fn insert_log_entries(db: &Database, entries: &[LogEntry]) -> Result<u64, DlaError> {
    if entries.is_empty() {
        return Ok(0);
    }

    let collection = db.collection::<Document>("log_entries");
    let docs: Vec<Document> = entries.iter().map(log_entry_to_doc).collect();
    let result = collection.insert_many(docs).await?;
    Ok(result.inserted_ids.len() as u64)
}

/// Escape special regex characters so user input is treated as a literal string.
fn regex_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '\\' | '.' | '*' | '+' | '?' | '^' | '$' | '{' | '}' | '(' | ')' | '|' | '[' | ']' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

/// Search log entries with filters and pagination
/// Uses $facet aggregation to get count + page in a single MongoDB round-trip
pub async fn search_logs(db: &Database, query: &SearchQuery) -> Result<SearchResult, DlaError> {
    let collection = db.collection::<Document>("log_entries");

    let mut filter = Document::new();

    // Text search — use $regex for exact case-insensitive substring matching.
    // MongoDB $text uses word-level OR + stemming which returns results that
    // don't visibly contain the user's query.  $regex is intuitive (exact match).
    // When there's no time filter (large result set), also add $text for index
    // pre-filtering to keep queries fast.
    if let Some(ref q) = query.q {
        if !q.is_empty() {
            let escaped = regex_escape(q);
            filter.insert("message", doc! { "$regex": &escaped, "$options": "i" });
        }
    }

    // Level filter
    if let Some(ref level) = query.level {
        if !level.is_empty() {
            filter.insert("level", level.to_uppercase());
        }
    }

    // Source filter (single include)
    if let Some(ref source) = query.source {
        if !source.is_empty() {
            filter.insert("source", source);
        }
    }

    // Exclude sources filter (comma-separated list)
    if let Some(ref exclude) = query.exclude_sources {
        if !exclude.is_empty() {
            let excluded: Vec<&str> = exclude.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
            if !excluded.is_empty() {
                filter.insert("source", doc! { "$nin": excluded });
            }
        }
    }

    // Time range filter
    let mut time_filter = Document::new();
    if let Some(ref from) = query.from {
        if let Ok(dt) = from.parse::<DateTime<Utc>>() {
            time_filter.insert("$gte", bson::DateTime::from_chrono(dt));
        }
    }
    if let Some(ref to) = query.to {
        if let Ok(dt) = to.parse::<DateTime<Utc>>() {
            time_filter.insert("$lte", bson::DateTime::from_chrono(dt));
        }
    }
    if !time_filter.is_empty() {
        filter.insert("timestamp", time_filter);
    }

    let page = query.page_or_default();
    let limit = query.limit_or_default();
    let skip = (page - 1) * limit;

    // Single-pass $facet: count + page in one MongoDB round-trip
    let pipeline = vec![
        doc! { "$match": filter },
        doc! { "$facet": {
            "metadata": [
                { "$count": "total" }
            ],
            "data": [
                { "$sort": { "timestamp": -1 } },
                { "$skip": skip as i64 },
                { "$limit": limit as i64 },
            ]
        }},
    ];

    let mut cursor = collection.aggregate(pipeline).await?;
    let mut entries = Vec::new();
    let mut total: u64 = 0;

    if let Some(result) = cursor.try_next().await? {
        // Extract total count from metadata facet
        if let Ok(metadata) = result.get_array("metadata") {
            if let Some(Bson::Document(meta_doc)) = metadata.first() {
                total = meta_doc.get_i64("total")
                    .or_else(|_| meta_doc.get_i32("total").map(|v| v as i64))
                    .unwrap_or(0) as u64;
            }
        }

        // Extract page data from data facet
        if let Ok(data) = result.get_array("data") {
            for item in data {
                if let Bson::Document(doc) = item {
                    if let Some(entry) = doc_to_log_entry(doc) {
                        entries.push(entry);
                    }
                }
            }
        }
    }

    let pages = if total == 0 { 1 } else { (total + limit - 1) / limit };

    Ok(SearchResult {
        entries,
        total,
        page,
        limit,
        pages,
    })
}

/// Get distinct sources with counts
pub async fn get_sources(db: &Database) -> Result<Vec<SourceInfo>, DlaError> {
    let collection = db.collection::<Document>("log_entries");

    let pipeline = vec![
        doc! { "$group": {
            "_id": "$source",
            "log_count": { "$sum": 1 },
            "last_seen": { "$max": "$timestamp" },
            "error_count": { "$sum": { "$cond": [{ "$eq": ["$level", "ERROR"] }, 1, 0] } },
            "warn_count": { "$sum": { "$cond": [{ "$eq": ["$level", "WARN"] }, 1, 0] } },
            "file_path": { "$first": "$file_path" },
        }},
        doc! { "$sort": { "log_count": -1 } },
    ];

    let mut cursor = collection.aggregate(pipeline).await?;
    let mut sources = Vec::new();

    while let Some(doc) = cursor.try_next().await? {
        sources.push(SourceInfo {
            name: doc.get_str("_id").unwrap_or("unknown").to_string(),
            file_path: doc.get_str("file_path").unwrap_or("").to_string(),
            log_count: doc.get_i64("log_count").unwrap_or(doc.get_i32("log_count").map(|v| v as i64).unwrap_or(0)),
            last_seen: doc.get_datetime("last_seen").ok().map(|d| d.to_chrono()),
            error_count: doc.get_i64("error_count").unwrap_or(doc.get_i32("error_count").map(|v| v as i64).unwrap_or(0)),
            warn_count: doc.get_i64("warn_count").unwrap_or(doc.get_i32("warn_count").map(|v| v as i64).unwrap_or(0)),
        });
    }

    Ok(sources)
}

/// Get total log count
pub async fn get_total_count(db: &Database) -> Result<u64, DlaError> {
    let collection = db.collection::<Document>("log_entries");
    let count = collection.count_documents(doc! {}).await? as u64;
    Ok(count)
}

/// Insert analytics snapshot with proper BSON dates
pub async fn insert_analytics_snapshot(db: &Database, snapshot: &AnalyticsSnapshot) -> Result<(), DlaError> {
    let collection = db.collection::<Document>("analytics_snapshots");
    collection.insert_one(analytics_to_doc(snapshot)).await?;
    Ok(())
}

/// Get latest analytics snapshots (one per source)
pub async fn get_latest_analytics(db: &Database) -> Result<Vec<AnalyticsSnapshot>, DlaError> {
    let collection = db.collection::<Document>("analytics_snapshots");

    let pipeline = vec![
        doc! { "$sort": { "computed_at": -1 } },
        doc! { "$group": {
            "_id": "$source",
            "doc": { "$first": "$$ROOT" },
        }},
        doc! { "$replaceRoot": { "newRoot": "$doc" } },
        doc! { "$sort": { "source": 1 } },
    ];

    let mut cursor = collection.aggregate(pipeline).await?;
    let mut snapshots = Vec::new();

    while let Some(doc) = cursor.try_next().await? {
        if let Some(snapshot) = doc_to_analytics(&doc) {
            snapshots.push(snapshot);
        }
    }

    Ok(snapshots)
}

/// Get analytics history for sparklines
pub async fn get_analytics_history(
    db: &Database,
    source: Option<&str>,
    hours: u64,
) -> Result<Vec<AnalyticsSnapshot>, DlaError> {
    let collection = db.collection::<Document>("analytics_snapshots");
    let since = Utc::now() - chrono::Duration::hours(hours as i64);

    let mut filter = doc! {
        "computed_at": { "$gte": bson::DateTime::from_chrono(since) }
    };

    if let Some(s) = source {
        filter.insert("source", s);
    }

    let options = FindOptions::builder()
        .sort(doc! { "computed_at": 1 })
        .build();

    let cursor = collection.find(filter).with_options(options).await?;
    let docs: Vec<Document> = cursor.try_collect().await?;
    let snapshots: Vec<AnalyticsSnapshot> = docs.iter().filter_map(doc_to_analytics).collect();

    Ok(snapshots)
}

/// Insert AI-generated summary
pub async fn insert_summary(db: &Database, summary: &LogSummary) -> Result<(), DlaError> {
    let collection = db.collection::<Document>("summaries");
    let doc = doc! {
        "window_start": bson::DateTime::from_chrono(summary.window_start),
        "window_end": bson::DateTime::from_chrono(summary.window_end),
        "sources": &summary.sources,
        "summary_text": &summary.summary_text,
        "log_count_analyzed": summary.log_count_analyzed,
        "created_at": bson::DateTime::from_chrono(summary.created_at),
    };
    collection.insert_one(doc).await?;
    Ok(())
}

/// Delete old log entries (retention)
pub async fn delete_old_entries(db: &Database, before: DateTime<Utc>) -> Result<u64, DlaError> {
    let collection = db.collection::<Document>("log_entries");
    let filter = doc! { "ingested_at": { "$lt": bson::DateTime::from_chrono(before) } };
    let result = collection.delete_many(filter).await?;
    Ok(result.deleted_count)
}

/// Get log entries for a time window (for AI summarization)
pub async fn get_logs_for_window(
    db: &Database,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    sources: Option<&[String]>,
    query: Option<&str>,
    limit: i64,
) -> Result<Vec<LogEntry>, DlaError> {
    let collection = db.collection::<Document>("log_entries");

    let mut filter = doc! {
        "timestamp": {
            "$gte": bson::DateTime::from_chrono(from),
            "$lte": bson::DateTime::from_chrono(to),
        }
    };

    if let Some(srcs) = sources {
        if !srcs.is_empty() {
            filter.insert("source", doc! { "$in": srcs });
        }
    }

    if let Some(q) = query {
        if !q.is_empty() {
            filter.insert("$text", doc! { "$search": q });
        }
    }

    let options = FindOptions::builder()
        .sort(doc! { "timestamp": 1 }) // chronological order for narrative
        .limit(Some(limit))
        .build();

    let cursor = collection.find(filter).with_options(options).await?;
    let docs: Vec<Document> = cursor.try_collect().await?;
    let entries: Vec<LogEntry> = docs.iter().filter_map(doc_to_log_entry).collect();

    Ok(entries)
}

// ─── Detected MongoDB Queries ────────────────────────────────

/// Convert a DetectedQuery to a BSON Document
fn detected_query_to_doc(q: &DetectedQuery) -> Document {
    let mut doc = doc! {
        "timestamp": bson::DateTime::from_chrono(q.timestamp),
        "source": &q.source,
        "operation": &q.operation,
        "collection_name": &q.collection_name,
        "query_text": &q.query_text,
        "raw_line": &q.raw_line,
        "ingested_at": bson::DateTime::from_chrono(q.ingested_at),
    };
    if let Some(dur) = q.duration_ms {
        doc.insert("duration_ms", dur);
    }
    if let Some(ref body) = q.query_body {
        doc.insert("query_body", body);
    }
    if let Some(ref shape) = q.query_shape {
        doc.insert("query_shape", shape);
    }
    doc
}

/// Convert a BSON Document to DetectedQuery
fn doc_to_detected_query(doc: &Document) -> Option<DetectedQuery> {
    Some(DetectedQuery {
        id: doc.get_object_id("_id").ok().map(|oid| oid.to_owned()),
        timestamp: doc.get_datetime("timestamp").ok()?.to_chrono(),
        source: doc.get_str("source").unwrap_or("").to_string(),
        operation: doc.get_str("operation").unwrap_or("").to_string(),
        collection_name: doc.get_str("collection_name").unwrap_or("").to_string(),
        duration_ms: doc.get_f64("duration_ms").ok(),
        query_text: doc.get_str("query_text").unwrap_or("").to_string(),
        raw_line: doc.get_str("raw_line").unwrap_or("").to_string(),
        ingested_at: doc.get_datetime("ingested_at").ok()?.to_chrono(),
        query_body: doc.get_str("query_body").ok().map(String::from),
        query_shape: doc.get_str("query_shape").ok().map(String::from),
    })
}

/// Clear all detected queries (called on startup to re-derive from existing logs)
pub async fn clear_detected_queries(db: &Database) -> Result<u64, DlaError> {
    let collection = db.collection::<Document>("detected_queries");
    let result = collection.delete_many(doc! {}).await?;
    Ok(result.deleted_count)
}

/// Clear old analytics snapshots (called on startup to re-compute fresh)
pub async fn clear_analytics_snapshots(db: &Database) -> Result<u64, DlaError> {
    let collection = db.collection::<Document>("analytics_snapshots");
    let result = collection.delete_many(doc! {}).await?;
    Ok(result.deleted_count)
}

/// Insert a batch of detected queries
pub async fn insert_detected_queries(db: &Database, queries: &[DetectedQuery]) -> Result<u64, DlaError> {
    if queries.is_empty() {
        return Ok(0);
    }
    let collection = db.collection::<Document>("detected_queries");
    let docs: Vec<Document> = queries.iter().map(detected_query_to_doc).collect();
    let result = collection.insert_many(docs).await?;
    Ok(result.inserted_ids.len() as u64)
}

/// Get detected queries with filters
pub async fn get_detected_queries(
    db: &Database,
    source: Option<&str>,
    operation: Option<&str>,
    min_duration_ms: Option<f64>,
    hours: u64,
    page: u64,
    limit: u64,
) -> Result<(Vec<DetectedQuery>, u64), DlaError> {
    let collection = db.collection::<Document>("detected_queries");
    let since = Utc::now() - chrono::Duration::hours(hours as i64);

    let mut filter = doc! {
        "timestamp": { "$gte": bson::DateTime::from_chrono(since) }
    };
    if let Some(s) = source {
        if !s.is_empty() {
            filter.insert("source", s);
        }
    }
    if let Some(op) = operation {
        if !op.is_empty() {
            filter.insert("operation", op);
        }
    }
    if let Some(min_dur) = min_duration_ms {
        filter.insert("duration_ms", doc! { "$gte": min_dur });
    }

    let total = collection.count_documents(filter.clone()).await? as u64;

    let skip = (page.max(1) - 1) * limit;
    let options = FindOptions::builder()
        .sort(doc! { "timestamp": -1 })
        .skip(Some(skip))
        .limit(Some(limit as i64))
        .build();

    let cursor = collection.find(filter).with_options(options).await?;
    let docs: Vec<Document> = cursor.try_collect().await?;
    let queries: Vec<DetectedQuery> = docs.iter().filter_map(doc_to_detected_query).collect();

    Ok((queries, total))
}

/// Get query analytics aggregation
pub async fn get_query_analytics(db: &Database, hours: u64) -> Result<QueryAnalytics, DlaError> {
    let collection = db.collection::<Document>("detected_queries");
    let since = Utc::now() - chrono::Duration::hours(hours as i64);
    let since_bson = bson::DateTime::from_chrono(since);

    let match_stage = doc! { "$match": { "timestamp": { "$gte": &since_bson } } };

    // Operation breakdown
    let op_pipeline = vec![
        match_stage.clone(),
        doc! { "$group": { "_id": "$operation", "count": { "$sum": 1 } } },
        doc! { "$sort": { "count": -1 } },
    ];
    let mut op_cursor = collection.aggregate(op_pipeline).await?;
    let mut operation_breakdown = Vec::new();
    let mut total_queries: i64 = 0;
    while let Some(d) = op_cursor.try_next().await? {
        let count = d.get_i64("count").unwrap_or(d.get_i32("count").map(|v| v as i64).unwrap_or(0));
        total_queries += count;
        operation_breakdown.push(OperationCount {
            operation: d.get_str("_id").unwrap_or("unknown").to_string(),
            count,
        });
    }

    // Collection breakdown
    let col_pipeline = vec![
        match_stage.clone(),
        doc! { "$group": {
            "_id": "$collection_name",
            "count": { "$sum": 1 },
            "avg_duration_ms": { "$avg": { "$ifNull": ["$duration_ms", 0.0] } },
            "slow_count": { "$sum": { "$cond": [{ "$gt": [{ "$ifNull": ["$duration_ms", 0] }, 100] }, 1, 0] } },
        }},
        doc! { "$sort": { "count": -1 } },
        doc! { "$limit": 20 },
    ];
    let mut col_cursor = collection.aggregate(col_pipeline).await?;
    let mut collection_breakdown = Vec::new();
    while let Some(d) = col_cursor.try_next().await? {
        collection_breakdown.push(CollectionStats {
            collection: d.get_str("_id").unwrap_or("unknown").to_string(),
            count: d.get_i64("count").unwrap_or(d.get_i32("count").map(|v| v as i64).unwrap_or(0)),
            avg_duration_ms: d.get_f64("avg_duration_ms").unwrap_or(0.0),
            slow_count: d.get_i64("slow_count").unwrap_or(d.get_i32("slow_count").map(|v| v as i64).unwrap_or(0)),
        });
    }

    // Overall stats
    let stats_pipeline = vec![
        match_stage.clone(),
        doc! { "$group": {
            "_id": null,
            "total": { "$sum": 1 },
            "slow": { "$sum": { "$cond": [{ "$gt": [{ "$ifNull": ["$duration_ms", 0] }, 100] }, 1, 0] } },
            "avg_dur": { "$avg": { "$ifNull": ["$duration_ms", 0.0] } },
            "max_dur": { "$max": { "$ifNull": ["$duration_ms", 0.0] } },
        }},
    ];
    let mut stats_cursor = collection.aggregate(stats_pipeline).await?;
    let (slow_queries, avg_duration_ms, max_duration_ms) = if let Some(d) = stats_cursor.try_next().await? {
        (
            d.get_i64("slow").unwrap_or(d.get_i32("slow").map(|v| v as i64).unwrap_or(0)),
            d.get_f64("avg_dur").unwrap_or(0.0),
            d.get_f64("max_dur").unwrap_or(0.0),
        )
    } else {
        (0, 0.0, 0.0)
    };

    // Top 10 slowest queries
    let slow_pipeline = vec![
        match_stage,
        doc! { "$match": { "duration_ms": { "$exists": true, "$gt": 0 } } },
        doc! { "$sort": { "duration_ms": -1 } },
        doc! { "$limit": 10 },
    ];
    let slow_cursor = collection.aggregate(slow_pipeline).await?;
    let slow_docs: Vec<Document> = slow_cursor.try_collect().await?;
    let recent_slow: Vec<DetectedQuery> = slow_docs.iter().filter_map(doc_to_detected_query).collect();

    let window_secs = (hours * 3600) as f64;
    let queries_per_sec = if window_secs > 0.0 { total_queries as f64 / window_secs } else { 0.0 };

    Ok(QueryAnalytics {
        total_queries,
        slow_queries,
        avg_duration_ms,
        max_duration_ms,
        queries_per_sec,
        operation_breakdown,
        collection_breakdown,
        recent_slow,
    })
}

// ─── Query Shape Analytics ───────────────────────────────────

/// Get query analytics grouped by shape
pub async fn get_query_shape_analytics(
    db: &Database,
    hours: u64,
    collection_filter: Option<&str>,
    operation_filter: Option<&str>,
    limit: u64,
) -> Result<QueryShapeAnalytics, DlaError> {
    let collection = db.collection::<Document>("detected_queries");
    let since = Utc::now() - chrono::Duration::hours(hours as i64);
    let since_bson = bson::DateTime::from_chrono(since);

    let mut match_doc = doc! {
        "timestamp": { "$gte": &since_bson },
        "query_shape": { "$exists": true, "$ne": bson::Bson::Null },
    };
    if let Some(coll) = collection_filter {
        if !coll.is_empty() {
            match_doc.insert("collection_name", coll);
        }
    }
    if let Some(op) = operation_filter {
        if !op.is_empty() {
            match_doc.insert("operation", op);
        }
    }

    let pipeline = vec![
        doc! { "$match": match_doc },
        doc! { "$group": {
            "_id": {
                "shape": "$query_shape",
                "collection": "$collection_name",
                "operation": "$operation",
            },
            "count": { "$sum": 1 },
            "avg_duration_ms": { "$avg": { "$ifNull": ["$duration_ms", 0.0] } },
            "max_duration_ms": { "$max": { "$ifNull": ["$duration_ms", 0.0] } },
            "min_duration_ms": { "$min": { "$ifNull": ["$duration_ms", 0.0] } },
            "example_query": { "$first": "$query_body" },
            "example_query_text": { "$first": "$query_text" },
            "sources": { "$addToSet": "$source" },
            "first_seen": { "$min": "$timestamp" },
            "last_seen": { "$max": "$timestamp" },
        }},
        doc! { "$sort": { "count": -1 } },
        doc! { "$limit": limit as i64 },
    ];

    let mut cursor = collection.aggregate(pipeline).await?;
    let mut shapes = Vec::new();
    let mut total_queries: i64 = 0;

    while let Some(d) = cursor.try_next().await? {
        let id = d.get_document("_id").ok();
        let count = d.get_i64("count")
            .unwrap_or(d.get_i32("count").map(|v| v as i64).unwrap_or(0));
        total_queries += count;

        let sources: Vec<String> = d.get_array("sources")
            .map(|arr| arr.iter().filter_map(|v| v.as_str().map(String::from)).collect())
            .unwrap_or_default();

        shapes.push(QueryShapeGroup {
            query_shape: id.and_then(|id| id.get_str("shape").ok())
                .unwrap_or("").to_string(),
            collection_name: id.and_then(|id| id.get_str("collection").ok())
                .unwrap_or("").to_string(),
            operation: id.and_then(|id| id.get_str("operation").ok())
                .unwrap_or("").to_string(),
            count,
            avg_duration_ms: d.get_f64("avg_duration_ms").unwrap_or(0.0),
            max_duration_ms: d.get_f64("max_duration_ms").unwrap_or(0.0),
            min_duration_ms: d.get_f64("min_duration_ms").unwrap_or(0.0),
            example_query: d.get_str("example_query").unwrap_or("").to_string(),
            example_query_text: d.get_str("example_query_text").unwrap_or("").to_string(),
            sources,
            first_seen: d.get_datetime("first_seen").ok()
                .map(|dt| dt.to_chrono()).unwrap_or_else(Utc::now),
            last_seen: d.get_datetime("last_seen").ok()
                .map(|dt| dt.to_chrono()).unwrap_or_else(Utc::now),
        });
    }

    Ok(QueryShapeAnalytics {
        total_shapes: shapes.len() as i64,
        total_queries,
        shapes,
    })
}

/// Run explain plan against the application's MongoDB
pub async fn run_explain_plan(
    app_db: &Database,
    collection_name: &str,
    query_body_json: &str,
    operation: &str,
) -> Result<ExplainResult, DlaError> {
    // Try to parse the query body as a BSON document
    // Handle both strict JSON and relaxed MongoDB shell syntax
    let filter: Document = serde_json::from_str(query_body_json)
        .or_else(|_| {
            // Try with single quotes replaced
            let cleaned = query_body_json.replace('\'', "\"");
            serde_json::from_str(&cleaned)
        })
        .map_err(|e| DlaError::Parse(format!(
            "Cannot parse query body as JSON: {}. Body: {}", e, query_body_json
        )))?;

    // Build the explain command
    let cmd_doc = match operation {
        "update" | "delete" => {
            // For update/delete, use the filter as the query
            doc! {
                operation: collection_name,
                "filter": &filter,
            }
        }
        _ => {
            // Default to find
            doc! {
                "find": collection_name,
                "filter": &filter,
            }
        }
    };

    let explain_cmd = doc! {
        "explain": cmd_doc,
        "verbosity": "executionStats",
    };

    let result = app_db.run_command(explain_cmd).await
        .map_err(|e| DlaError::Api(format!("Explain failed: {}", e)))?;

    // Parse the explain output — structure varies by MongoDB version
    let exec_stats = result.get_document("executionStats").ok();
    let query_planner = result.get_document("queryPlanner").ok();

    // Extract winning plan as a string representation
    let winning_plan = query_planner
        .and_then(|qp| qp.get_document("winningPlan").ok())
        .map(|wp| format!("{}", wp));

    // Extract index name from winning plan (may be nested in inputStage)
    let index_used = query_planner
        .and_then(|qp| qp.get_document("winningPlan").ok())
        .and_then(|wp| {
            // Try direct indexName first
            wp.get_str("indexName").ok()
                .or_else(|| {
                    // Try inputStage.indexName
                    wp.get_document("inputStage").ok()
                        .and_then(|is| is.get_str("indexName").ok())
                })
        })
        .map(String::from);

    let docs_examined = exec_stats.and_then(|es| {
        es.get_i64("totalDocsExamined").ok()
            .or_else(|| es.get_i32("totalDocsExamined").ok().map(|v| v as i64))
    });

    let docs_returned = exec_stats.and_then(|es| {
        es.get_i64("nReturned").ok()
            .or_else(|| es.get_i32("nReturned").ok().map(|v| v as i64))
    });

    let execution_time = exec_stats.and_then(|es| {
        es.get_i64("executionTimeMillis").ok()
            .or_else(|| es.get_i32("executionTimeMillis").ok().map(|v| v as i64))
    }).map(|v| v as f64);

    let is_collection_scan = winning_plan.as_ref()
        .map(|p| p.contains("COLLSCAN"))
        .unwrap_or(false);

    Ok(ExplainResult {
        collection_name: collection_name.to_string(),
        query_body: query_body_json.to_string(),
        winning_plan,
        index_used,
        docs_examined,
        docs_returned,
        execution_time_ms: execution_time,
        is_collection_scan,
    })
}

// ─── Pattern Breakdown ──────────────────────────────────────

/// Get breakdown of a normalized error pattern
pub async fn get_pattern_breakdown(
    db: &Database,
    pattern: &str,
    level: Option<&str>,
    source: Option<&str>,
    hours: u64,
) -> Result<PatternBreakdown, DlaError> {
    let collection = db.collection::<Document>("log_entries");
    let since = Utc::now() - chrono::Duration::hours(hours as i64);

    // Build a text search filter using the pattern as keywords
    let mut filter = doc! {
        "timestamp": { "$gte": bson::DateTime::from_chrono(since) },
    };
    if let Some(lvl) = level {
        if !lvl.is_empty() {
            filter.insert("level", lvl.to_uppercase());
        }
    }
    if let Some(src) = source {
        if !src.is_empty() {
            filter.insert("source", src);
        }
    }

    // Use regex to match the first 40 meaningful chars of the pattern
    // Strip normalization placeholders for regex matching
    let search_text = pattern.replace("<UUID>", "")
        .replace("<IP>", "")
        .replace("<HEX>", "")
        .replace("<N>", "");
    let search_words: Vec<&str> = search_text.split_whitespace()
        .filter(|w| w.len() >= 3)
        .take(5)
        .collect();

    if search_words.is_empty() {
        return Ok(PatternBreakdown {
            pattern: pattern.to_string(),
            level: level.unwrap_or("").to_string(),
            total: 0,
            by_source: vec![],
            by_variation: vec![],
        });
    }

    // Build a regex that matches messages containing all key words
    let regex_parts: Vec<String> = search_words.iter()
        .map(|w| regex::escape(w))
        .collect();
    let regex_pattern = regex_parts.join(".*");
    filter.insert("message", doc! { "$regex": &regex_pattern, "$options": "i" });

    // Count by source
    let source_pipeline = vec![
        doc! { "$match": filter.clone() },
        doc! { "$group": { "_id": "$source", "count": { "$sum": 1 } } },
        doc! { "$sort": { "count": -1 } },
        doc! { "$limit": 20 },
    ];
    let mut source_cursor = collection.aggregate(source_pipeline).await?;
    let mut by_source = Vec::new();
    let mut total: i64 = 0;
    while let Some(d) = source_cursor.try_next().await? {
        let count = d.get_i64("count").unwrap_or(d.get_i32("count").map(|v| v as i64).unwrap_or(0));
        total += count;
        by_source.push(PatternSourceCount {
            source: d.get_str("_id").unwrap_or("unknown").to_string(),
            count,
        });
    }

    // Count by exact message variation (top 10)
    let variation_pipeline = vec![
        doc! { "$match": filter },
        doc! { "$group": { "_id": "$message", "count": { "$sum": 1 } } },
        doc! { "$sort": { "count": -1 } },
        doc! { "$limit": 10 },
    ];
    let mut var_cursor = collection.aggregate(variation_pipeline).await?;
    let mut by_variation = Vec::new();
    while let Some(d) = var_cursor.try_next().await? {
        by_variation.push(PatternVariation {
            message: d.get_str("_id").unwrap_or("").to_string(),
            count: d.get_i64("count").unwrap_or(d.get_i32("count").map(|v| v as i64).unwrap_or(0)),
        });
    }

    Ok(PatternBreakdown {
        pattern: pattern.to_string(),
        level: level.unwrap_or("").to_string(),
        total,
        by_source,
        by_variation,
    })
}

// ─── Suppressed Patterns ──────────────────────────────────────

pub async fn get_suppressed_patterns(db: &Database) -> Result<Vec<SuppressedPattern>, DlaError> {
    let collection = db.collection::<Document>("suppressed_patterns");
    let mut cursor = collection.find(doc! {}).await?;
    let mut results = Vec::new();
    while let Some(d) = cursor.try_next().await? {
        results.push(SuppressedPattern {
            id: d.get_object_id("_id").ok().map(|oid| oid.to_owned()),
            key: d.get_str("key").unwrap_or("").to_string(),
            title: d.get_str("title").unwrap_or("").to_string(),
            source: d.get_str("source").ok().map(|s| s.to_string()),
            suppressed_at: d.get_datetime("suppressed_at")
                .map(|dt| dt.to_chrono())
                .unwrap_or_else(|_| Utc::now()),
        });
    }
    Ok(results)
}

pub async fn add_suppressed_pattern(db: &Database, pattern: &SuppressedPattern) -> Result<(), DlaError> {
    let collection = db.collection::<Document>("suppressed_patterns");
    // Upsert by key to avoid duplicates
    let filter = doc! { "key": &pattern.key };
    let mut update_doc = doc! {
        "key": &pattern.key,
        "title": &pattern.title,
        "suppressed_at": bson::DateTime::from_chrono(pattern.suppressed_at),
    };
    if let Some(ref source) = pattern.source {
        update_doc.insert("source", source);
    }
    collection.update_one(
        filter,
        doc! { "$set": update_doc },
    ).upsert(true).await?;
    Ok(())
}

pub async fn remove_suppressed_pattern(db: &Database, key: &str) -> Result<bool, DlaError> {
    let collection = db.collection::<Document>("suppressed_patterns");
    let result = collection.delete_one(doc! { "key": key }).await?;
    Ok(result.deleted_count > 0)
}

pub async fn clear_suppressed_patterns(db: &Database) -> Result<u64, DlaError> {
    let collection = db.collection::<Document>("suppressed_patterns");
    let result = collection.delete_many(doc! {}).await?;
    Ok(result.deleted_count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_regex_escape_special_chars() {
        assert_eq!(regex_escape("hello.world"), r"hello\.world");
        assert_eq!(regex_escape("a*b+c?d"), r"a\*b\+c\?d");
        assert_eq!(regex_escape("(foo|bar)"), r"\(foo\|bar\)");
        assert_eq!(regex_escape("[0-9]{3}"), r"\[0-9\]\{3\}");
        assert_eq!(regex_escape("end$"), r"end\$");
        assert_eq!(regex_escape("^start"), r"\^start");
        assert_eq!(regex_escape("back\\slash"), r"back\\slash");
    }

    #[test]
    fn test_regex_escape_no_special_chars() {
        assert_eq!(regex_escape("connection refused"), "connection refused");
        assert_eq!(regex_escape("simple text 123"), "simple text 123");
        assert_eq!(regex_escape(""), "");
    }

    #[test]
    fn test_regex_escape_real_log_patterns() {
        // IP address with port
        assert_eq!(regex_escape("192.168.1.100:5432"), r"192\.168\.1\.100:5432");
        // MongoDB query fragment
        let input = r#"{$set: {status: "done"}}"#;
        let expected = r#"\{\$set: \{status: "done"\}\}"#;
        assert_eq!(regex_escape(input), expected);
    }
}
