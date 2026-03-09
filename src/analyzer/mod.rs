pub mod patterns;
pub mod anomaly;
pub mod insights;
pub mod query_detector;
pub mod query_shape;

use std::sync::Arc;
use chrono::Utc;
use tokio::sync::RwLock;
use tokio::time::{self, Duration};
use tracing::{info, error, debug};
use mongodb::Database;

use crate::api::websocket;
use crate::collector::WsClients;
use crate::db::queries;
use crate::models::{AnalyticsSnapshot, DashboardState, WsMessage, SharedPerfMetrics, SuppressedPattern, extract_suppressed_sources};

/// Background analytics worker
pub async fn run_analyzer(
    db: Database,
    ws_clients: WsClients,
    state: Arc<RwLock<DashboardState>>,
    poll_interval_secs: u64,
    perf: SharedPerfMetrics,
) {
    let mut interval = time::interval(Duration::from_secs(poll_interval_secs));
    // Start scanning from 1 hour ago to re-derive queries from existing logs on restart
    let mut last_query_scan = Utc::now() - chrono::Duration::hours(1);

    // Clear derived data on startup so it gets re-computed from existing log entries
    match queries::clear_detected_queries(&db).await {
        Ok(n) => { if n > 0 { info!("Cleared {} old detected queries for re-derivation", n); } }
        Err(e) => error!("Failed to clear detected queries: {}", e),
    }
    match queries::clear_analytics_snapshots(&db).await {
        Ok(n) => { if n > 0 { info!("Cleared {} old analytics snapshots for re-derivation", n); } }
        Err(e) => error!("Failed to clear analytics snapshots: {}", e),
    }

    info!("Analytics worker started (interval: {}s)", poll_interval_secs);

    loop {
        interval.tick().await;

        let now = Utc::now();
        let window_start = now - chrono::Duration::hours(1);

        // Get sources from dashboard state
        let sources: Vec<String> = {
            let dashboard = state.read().await;
            dashboard.sources.keys().cloned().collect()
        };

        if sources.is_empty() {
            continue;
        }

        // Load suppressed patterns once per cycle for efficient DB-level filtering
        let suppressed = queries::get_suppressed_patterns(&db).await.unwrap_or_default();
        let suppressed_sources = extract_suppressed_sources(&suppressed);

        let mut snapshots = Vec::new();

        for source in &sources {
            // Skip sources that have been suppressed entirely
            if suppressed_sources.contains(source) {
                continue;
            }
            let compute_start = std::time::Instant::now();
            match compute_analytics(&db, source, window_start, now, &suppressed).await {
                Ok(snapshot) => {
                    {
                        let mut pm = perf.write().await;
                        pm.analytics_compute.record(compute_start.elapsed().as_secs_f64() * 1000.0);
                    }
                    // Store in MongoDB
                    if let Err(e) = queries::insert_analytics_snapshot(&db, &snapshot).await {
                        error!("Failed to store analytics for {}: {}", source, e);
                    }
                    snapshots.push(snapshot);
                }
                Err(e) => {
                    error!("Analytics computation failed for {}: {}", source, e);
                }
            }
        }

        // Scan for MongoDB queries (only process entries ingested since last scan)
        for source in &sources {
            let query_start = std::time::Instant::now();
            match query_detector::scan_logs_for_queries(&db, source, last_query_scan, now).await {
                Ok(detected) => {
                    {
                        let mut pm = perf.write().await;
                        pm.query_detection.record(query_start.elapsed().as_secs_f64() * 1000.0);
                    }
                    if !detected.is_empty() {
                        debug!("Detected {} MongoDB queries from source '{}'", detected.len(), source);
                        if let Err(e) = queries::insert_detected_queries(&db, &detected).await {
                            error!("Failed to store detected queries for {}: {}", source, e);
                        }
                    }
                }
                Err(e) => {
                    debug!("Query detection failed for {}: {}", source, e);
                }
            }
        }
        last_query_scan = now;

        if snapshots.is_empty() {
            continue;
        }

        // Update dashboard state
        {
            let mut dashboard = state.write().await;
            for s in &snapshots {
                dashboard.latest_analytics.insert(s.source.clone(), s.clone());
            }
        }

        // Broadcast analytics update
        let msg = WsMessage::AnalyticsUpdate {
            snapshots: snapshots.clone(),
            timestamp: now,
        };
        if let Ok(json) = serde_json::to_string(&msg) {
            websocket::broadcast(&ws_clients, &json, Some(&perf)).await;
        }

        debug!("Analytics computed for {} sources", snapshots.len());
    }
}

async fn compute_analytics(
    db: &Database,
    source: &str,
    window_start: chrono::DateTime<Utc>,
    window_end: chrono::DateTime<Utc>,
    suppressed: &[SuppressedPattern],
) -> Result<AnalyticsSnapshot, crate::error::DlaError> {
    let collection = db.collection::<mongodb::bson::Document>("log_entries");

    // Aggregate counts by level for this source in the time window
    let pipeline = vec![
        mongodb::bson::doc! { "$match": {
            "source": source,
            "timestamp": {
                "$gte": mongodb::bson::DateTime::from_chrono(window_start),
                "$lte": mongodb::bson::DateTime::from_chrono(window_end),
            }
        }},
        mongodb::bson::doc! { "$group": {
            "_id": "$level",
            "count": { "$sum": 1 },
        }},
    ];

    use futures::TryStreamExt;
    let mut cursor = collection.aggregate(pipeline).await?;

    let mut error_count: i64 = 0;
    let mut warn_count: i64 = 0;
    let mut info_count: i64 = 0;
    let mut debug_count: i64 = 0;
    let mut total_count: i64 = 0;

    while let Some(doc) = cursor.try_next().await? {
        let level = doc.get_str("_id").unwrap_or("");
        let count = doc.get_i64("count")
            .unwrap_or(doc.get_i32("count").map(|v| v as i64).unwrap_or(0));
        total_count += count;
        match level {
            "ERROR" | "FATAL" => error_count += count,
            "WARN" => warn_count += count,
            "INFO" => info_count += count,
            "DEBUG" | "TRACE" => debug_count += count,
            _ => {}
        }
    }

    let window_secs = (window_end - window_start).num_seconds().max(1) as f64;
    let error_rate = error_count as f64 / window_secs;
    let log_rate = total_count as f64 / window_secs;

    // Extract suppressed normalized patterns relevant to this source
    // Keys are formatted as "PAT|{source}|{pattern}" — extract the pattern part
    let suppressed_normalized: Vec<String> = suppressed.iter()
        .filter_map(|s| {
            let prefix_all = "PAT||";       // Source-less pattern suppression
            let prefix_src = format!("PAT|{}|", source);
            if s.key.starts_with(&prefix_src) {
                Some(s.key[prefix_src.len()..].to_string())
            } else if s.key.starts_with(prefix_all) {
                Some(s.key[prefix_all.len()..].to_string())
            } else {
                None
            }
        })
        .collect();

    // Get top patterns (excluding suppressed ones at the DB level)
    let top_patterns = patterns::get_top_patterns(db, source, window_start, window_end, &suppressed_normalized).await
        .unwrap_or_default();

    // Check for anomalies
    let anomaly_detected = anomaly::check_anomaly(db, source, error_rate).await
        .unwrap_or(false);

    Ok(AnalyticsSnapshot {
        id: None,
        window_start,
        window_end,
        source: source.to_string(),
        error_count,
        warn_count,
        info_count,
        debug_count,
        total_count,
        error_rate,
        log_rate,
        top_patterns,
        anomaly_detected,
        computed_at: Utc::now(),
    })
}
