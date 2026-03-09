pub mod queries;

use mongodb::{Client, Database, IndexModel, options::IndexOptions};
use mongodb::bson::doc;
use tracing::info;

pub async fn init_database(uri: &str, db_name: &str) -> Result<Database, mongodb::error::Error> {
    let client = Client::with_uri_str(uri).await?;
    let db = client.database(db_name);

    // Verify connection
    db.run_command(doc! { "ping": 1 }).await?;
    info!("Connected to MongoDB: {}/{}", uri, db_name);

    // Ensure indexes
    ensure_indexes(&db).await?;

    Ok(db)
}

async fn ensure_indexes(db: &Database) -> Result<(), mongodb::error::Error> {
    // ─── log_entries ─────────────────────────────────────────────
    let log_entries = db.collection::<mongodb::bson::Document>("log_entries");

    // Timestamp index (descending for recent-first queries)
    log_entries.create_index(
        IndexModel::builder()
            .keys(doc! { "timestamp": -1 })
            .build()
    ).await?;

    // Level index
    log_entries.create_index(
        IndexModel::builder()
            .keys(doc! { "level": 1 })
            .build()
    ).await?;

    // Source index
    log_entries.create_index(
        IndexModel::builder()
            .keys(doc! { "source": 1 })
            .build()
    ).await?;

    // Compound: source + timestamp — analytics, patterns, summarization, query detection
    // Covers: compute_analytics (source + timestamp range), get_logs_for_window (timestamp + source),
    //         search_logs (source + timestamp sort)
    log_entries.create_index(
        IndexModel::builder()
            .keys(doc! { "source": 1, "timestamp": -1 })
            .build()
    ).await?;

    // Compound: source + timestamp + level — top patterns query
    // Covers: get_top_patterns (source + timestamp range + level $in ["ERROR","WARN","FATAL"])
    log_entries.create_index(
        IndexModel::builder()
            .keys(doc! { "source": 1, "timestamp": -1, "level": 1 })
            .build()
    ).await?;

    // Compound: source + ingested_at — query detector scan
    // Covers: scan_logs_for_queries (source + ingested_at range)
    log_entries.create_index(
        IndexModel::builder()
            .keys(doc! { "source": 1, "ingested_at": -1 })
            .build()
    ).await?;

    // Compound: level + timestamp — search filtered by level with time sort
    // Covers: search_logs (level filter + timestamp sort), pattern breakdown (level + timestamp)
    log_entries.create_index(
        IndexModel::builder()
            .keys(doc! { "level": 1, "timestamp": -1 })
            .build()
    ).await?;

    // Normalized pattern grouping: covers $match source + level + normalized_pattern exists,
    // then $group by normalized_pattern
    log_entries.create_index(
        IndexModel::builder()
            .keys(doc! { "source": 1, "level": 1, "normalized_pattern": 1 })
            .build()
    ).await?;

    // Compound text index: source prefix narrows text search scope dramatically
    // When source is specified, MongoDB filters to that source BEFORE text-scanning
    // Note: MongoDB only allows one text index per collection, so drop any old
    // standalone text index first (ignore errors if it doesn't exist)
    let _ = log_entries.drop_index("message_text").await;
    log_entries.create_index(
        IndexModel::builder()
            .keys(doc! { "source": 1, "message": "text" })
            .build()
    ).await?;

    // ESR-optimal compound: source (equality) + level (equality) + timestamp (range/sort)
    // Covers the most common search pattern: filter by source + level with timestamp sort
    log_entries.create_index(
        IndexModel::builder()
            .keys(doc! { "source": 1, "level": 1, "timestamp": -1 })
            .build()
    ).await?;

    // TTL index on ingested_at for automatic retention cleanup
    // (retention period is configured at application level, TTL set to 30 days as safety net)
    log_entries.create_index(
        IndexModel::builder()
            .keys(doc! { "ingested_at": 1 })
            .options(
                IndexOptions::builder()
                    .expire_after(std::time::Duration::from_secs(30 * 24 * 3600))
                    .build()
            )
            .build()
    ).await?;

    // ─── analytics_snapshots ─────────────────────────────────────
    let analytics = db.collection::<mongodb::bson::Document>("analytics_snapshots");
    analytics.create_index(
        IndexModel::builder()
            .keys(doc! { "computed_at": -1 })
            .build()
    ).await?;
    analytics.create_index(
        IndexModel::builder()
            .keys(doc! { "source": 1, "computed_at": -1 })
            .build()
    ).await?;

    // ─── detected_queries ────────────────────────────────────────
    let detected_queries = db.collection::<mongodb::bson::Document>("detected_queries");

    // Primary time range filter — every query on this collection filters by timestamp
    detected_queries.create_index(
        IndexModel::builder()
            .keys(doc! { "timestamp": -1 })
            .build()
    ).await?;

    // Compound: timestamp + source + operation — filtered query listing
    // Covers: get_detected_queries (timestamp range + optional source + optional operation)
    detected_queries.create_index(
        IndexModel::builder()
            .keys(doc! { "timestamp": -1, "source": 1, "operation": 1 })
            .build()
    ).await?;

    // Compound: timestamp + duration_ms — slow query sorting
    // Covers: get_query_analytics slow query pipeline ($match timestamp, $sort duration_ms desc)
    detected_queries.create_index(
        IndexModel::builder()
            .keys(doc! { "timestamp": -1, "duration_ms": -1 })
            .build()
    ).await?;

    // TTL index on ingested_at for automatic retention (30 days, matching log_entries)
    detected_queries.create_index(
        IndexModel::builder()
            .keys(doc! { "ingested_at": 1 })
            .options(
                IndexOptions::builder()
                    .expire_after(std::time::Duration::from_secs(30 * 24 * 3600))
                    .build()
            )
            .build()
    ).await?;

    // Shape grouping: covers $match on query_shape exists + $group by shape/collection/operation
    detected_queries.create_index(
        IndexModel::builder()
            .keys(doc! { "query_shape": 1, "collection_name": 1, "operation": 1 })
            .build()
    ).await?;

    // Time-filtered shape queries: $match timestamp range + query_shape existence
    detected_queries.create_index(
        IndexModel::builder()
            .keys(doc! { "timestamp": -1, "query_shape": 1 })
            .build()
    ).await?;

    // ─── suppressed_patterns ────────────────────────────────────
    let suppressed = db.collection::<mongodb::bson::Document>("suppressed_patterns");
    suppressed.create_index(
        IndexModel::builder()
            .keys(doc! { "key": 1 })
            .options(IndexOptions::builder().unique(true).build())
            .build()
    ).await?;

    info!("MongoDB indexes ensured");
    Ok(())
}
