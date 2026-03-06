pub mod patterns;
pub mod anomaly;
pub mod insights;

use std::sync::Arc;
use chrono::Utc;
use tokio::sync::RwLock;
use tokio::time::{self, Duration};
use tracing::{info, error, debug};
use mongodb::Database;

use crate::api::websocket;
use crate::collector::WsClients;
use crate::db::queries;
use crate::models::{AnalyticsSnapshot, DashboardState, WsMessage};

/// Background analytics worker
pub async fn run_analyzer(
    db: Database,
    ws_clients: WsClients,
    state: Arc<RwLock<DashboardState>>,
    poll_interval_secs: u64,
) {
    let mut interval = time::interval(Duration::from_secs(poll_interval_secs));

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

        let mut snapshots = Vec::new();

        for source in &sources {
            match compute_analytics(&db, source, window_start, now).await {
                Ok(snapshot) => {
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
            websocket::broadcast(&ws_clients, &json).await;
        }

        debug!("Analytics computed for {} sources", snapshots.len());
    }
}

async fn compute_analytics(
    db: &Database,
    source: &str,
    window_start: chrono::DateTime<Utc>,
    window_end: chrono::DateTime<Utc>,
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

    // Get top patterns
    let top_patterns = patterns::get_top_patterns(db, source, window_start, window_end).await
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
