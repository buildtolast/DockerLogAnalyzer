use chrono::{DateTime, Utc};
use futures::TryStreamExt;
use mongodb::bson::{self, doc, Document, Bson};
use mongodb::Database;
use mongodb::options::FindOptions;
use crate::error::AlaError;
use crate::models::{LogEntry, AnalyticsSnapshot, LogSummary, SearchQuery, SearchResult, SourceInfo, LogLevel};

/// Convert a LogEntry to a BSON Document with proper Date types
fn log_entry_to_doc(entry: &LogEntry) -> Document {
    doc! {
        "timestamp": bson::DateTime::from_chrono(entry.timestamp),
        "level": entry.level.as_str(),
        "source": &entry.source,
        "message": &entry.message,
        "raw_line": &entry.raw_line,
        "file_path": &entry.file_path,
        "ingested_at": bson::DateTime::from_chrono(entry.ingested_at),
    }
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
pub async fn insert_log_entries(db: &Database, entries: &[LogEntry]) -> Result<u64, AlaError> {
    if entries.is_empty() {
        return Ok(0);
    }

    let collection = db.collection::<Document>("log_entries");
    let docs: Vec<Document> = entries.iter().map(log_entry_to_doc).collect();
    let result = collection.insert_many(docs).await?;
    Ok(result.inserted_ids.len() as u64)
}

/// Search log entries with filters and pagination
pub async fn search_logs(db: &Database, query: &SearchQuery) -> Result<SearchResult, AlaError> {
    let collection = db.collection::<Document>("log_entries");

    let mut filter = Document::new();

    // Text search
    if let Some(ref q) = query.q {
        if !q.is_empty() {
            filter.insert("$text", doc! { "$search": q });
        }
    }

    // Level filter
    if let Some(ref level) = query.level {
        if !level.is_empty() {
            filter.insert("level", level.to_uppercase());
        }
    }

    // Source filter
    if let Some(ref source) = query.source {
        if !source.is_empty() {
            filter.insert("source", source);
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

    // Count total matching documents
    let total = collection.count_documents(filter.clone()).await? as u64;
    let pages = if total == 0 { 1 } else { (total + limit - 1) / limit };

    // Fetch page
    let options = FindOptions::builder()
        .sort(doc! { "timestamp": -1 })
        .skip(Some(skip))
        .limit(Some(limit as i64))
        .build();

    let cursor = collection.find(filter).with_options(options).await?;
    let docs: Vec<Document> = cursor.try_collect().await?;
    let entries: Vec<LogEntry> = docs.iter().filter_map(doc_to_log_entry).collect();

    Ok(SearchResult {
        entries,
        total,
        page,
        limit,
        pages,
    })
}

/// Get distinct sources with counts
pub async fn get_sources(db: &Database) -> Result<Vec<SourceInfo>, AlaError> {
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
pub async fn get_total_count(db: &Database) -> Result<u64, AlaError> {
    let collection = db.collection::<Document>("log_entries");
    let count = collection.count_documents(doc! {}).await? as u64;
    Ok(count)
}

/// Insert analytics snapshot with proper BSON dates
pub async fn insert_analytics_snapshot(db: &Database, snapshot: &AnalyticsSnapshot) -> Result<(), AlaError> {
    let collection = db.collection::<Document>("analytics_snapshots");
    collection.insert_one(analytics_to_doc(snapshot)).await?;
    Ok(())
}

/// Get latest analytics snapshots (one per source)
pub async fn get_latest_analytics(db: &Database) -> Result<Vec<AnalyticsSnapshot>, AlaError> {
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
) -> Result<Vec<AnalyticsSnapshot>, AlaError> {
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
pub async fn insert_summary(db: &Database, summary: &LogSummary) -> Result<(), AlaError> {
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
pub async fn delete_old_entries(db: &Database, before: DateTime<Utc>) -> Result<u64, AlaError> {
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
) -> Result<Vec<LogEntry>, AlaError> {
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
