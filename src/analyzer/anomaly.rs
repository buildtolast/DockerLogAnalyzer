use chrono::Utc;
use futures::TryStreamExt;
use mongodb::bson::doc;
use mongodb::Database;
use tracing::debug;

/// Check if the current error rate is anomalous compared to historical average
pub async fn check_anomaly(
    db: &Database,
    source: &str,
    current_error_rate: f64,
) -> Result<bool, crate::error::DlaError> {
    if current_error_rate <= 0.0 {
        return Ok(false);
    }

    let collection = db.collection::<mongodb::bson::Document>("analytics_snapshots");

    // Get average error rate from last 24 hours
    let since = Utc::now() - chrono::Duration::hours(24);

    let pipeline = vec![
        doc! { "$match": {
            "source": source,
            "computed_at": { "$gte": mongodb::bson::DateTime::from_chrono(since) },
        }},
        doc! { "$group": {
            "_id": null,
            "avg_error_rate": { "$avg": "$error_rate" },
            "stddev_error_rate": { "$stdDevPop": "$error_rate" },
            "count": { "$sum": 1 },
        }},
    ];

    let mut cursor = collection.aggregate(pipeline).await?;

    if let Some(doc) = cursor.try_next().await? {
        let avg = doc.get_f64("avg_error_rate").unwrap_or(0.0);
        let stddev = doc.get_f64("stddev_error_rate").unwrap_or(0.0);
        let count = doc.get_i32("count").unwrap_or(0);

        // Need at least 6 data points for meaningful comparison
        if count < 6 {
            return Ok(false);
        }

        // Anomaly if current rate > avg + 2*stddev (and at least 2x average)
        let threshold = (avg + 2.0 * stddev).max(avg * 2.0);

        if current_error_rate > threshold && current_error_rate > 0.01 {
            debug!(
                "Anomaly detected for {}: current={:.4}/s, avg={:.4}/s, threshold={:.4}/s",
                source, current_error_rate, avg, threshold
            );
            return Ok(true);
        }
    }

    Ok(false)
}
