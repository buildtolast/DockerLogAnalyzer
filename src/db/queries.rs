use chrono::{DateTime, Utc};
use futures::TryStreamExt;
use mongodb::bson::{doc, Document};
use mongodb::Database;
use mongodb::options::FindOptions;
use crate::error::AlaError;
use crate::models::{LogEntry, AnalyticsSnapshot, LogSummary, SearchQuery, SearchResult, SourceInfo};

/// Insert a batch of log entries
pub async fn insert_log_entries(db: &Database, entries: &[LogEntry]) -> Result<u64, AlaError> {
    if entries.is_empty() {
        return Ok(0);
    }

    let collection = db.collection::<LogEntry>("log_entries");
    let docs: Vec<LogEntry> = entries.to_vec();
    let result = collection.insert_many(docs).await?;
    Ok(result.inserted_ids.len() as u64)
}

/// Search log entries with filters and pagination
pub async fn search_logs(db: &Database, query: &SearchQuery) -> Result<SearchResult, AlaError> {
    let collection = db.collection::<LogEntry>("log_entries");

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
    let entries: Vec<LogEntry> = cursor.try_collect().await?;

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
            log_count: doc.get_i64("log_count").unwrap_or(0),
            last_seen: doc.get_datetime("last_seen").ok().map(|d| d.to_chrono()),
            error_count: doc.get_i64("error_count").unwrap_or(0),
            warn_count: doc.get_i64("warn_count").unwrap_or(0),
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

/// Insert analytics snapshot
pub async fn insert_analytics_snapshot(db: &Database, snapshot: &AnalyticsSnapshot) -> Result<(), AlaError> {
    let collection = db.collection::<AnalyticsSnapshot>("analytics_snapshots");
    collection.insert_one(snapshot.clone()).await?;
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
        if let Ok(snapshot) = mongodb::bson::from_document::<AnalyticsSnapshot>(doc) {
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
    let collection = db.collection::<AnalyticsSnapshot>("analytics_snapshots");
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
    let snapshots: Vec<AnalyticsSnapshot> = cursor.try_collect().await?;

    Ok(snapshots)
}

/// Insert AI-generated summary
pub async fn insert_summary(db: &Database, summary: &LogSummary) -> Result<(), AlaError> {
    let collection = db.collection::<LogSummary>("summaries");
    collection.insert_one(summary.clone()).await?;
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
    limit: i64,
) -> Result<Vec<LogEntry>, AlaError> {
    let collection = db.collection::<LogEntry>("log_entries");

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

    let options = FindOptions::builder()
        .sort(doc! { "timestamp": -1 })
        .limit(Some(limit))
        .build();

    let cursor = collection.find(filter).with_options(options).await?;
    let entries: Vec<LogEntry> = cursor.try_collect().await?;

    Ok(entries)
}
