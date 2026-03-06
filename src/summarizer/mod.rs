pub mod claude;

use chrono::{DateTime, Utc};
use mongodb::Database;
use tracing::{info, warn};

use crate::db::queries;
use crate::error::AlaError;
use crate::models::{LogSummary, LogEntry};

/// Check if AI summarization is available
pub fn is_available(api_key: &Option<String>) -> bool {
    api_key.as_ref().map_or(false, |k| !k.is_empty())
}

/// Generate a summary for a time window
pub async fn summarize_window(
    db: &Database,
    api_key: &str,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    sources: Option<&[String]>,
) -> Result<LogSummary, AlaError> {
    // Fetch logs for the window
    let entries = queries::get_logs_for_window(db, from, to, sources, 200).await?;

    if entries.is_empty() {
        return Err(AlaError::NotFound("No logs found in the specified time window".into()));
    }

    info!("Summarizing {} log entries from {} to {}", entries.len(), from, to);

    // Build prompt from log entries
    let prompt = build_prompt(&entries, from, to);

    // Call Claude API
    let summary_text = claude::call_claude(api_key, &prompt).await?;

    let summary = LogSummary {
        id: None,
        window_start: from,
        window_end: to,
        sources: sources.map(|s| s.to_vec()).unwrap_or_default(),
        summary_text,
        log_count_analyzed: entries.len() as i64,
        created_at: Utc::now(),
    };

    // Store summary
    if let Err(e) = queries::insert_summary(db, &summary).await {
        warn!("Failed to store summary: {}", e);
    }

    Ok(summary)
}

fn build_prompt(entries: &[LogEntry], from: DateTime<Utc>, to: DateTime<Utc>) -> String {
    let mut prompt = format!(
        "Analyze the following application logs from {} to {}. \
         Provide a concise summary covering:\n\
         1. Key errors and their likely causes\n\
         2. Warning patterns that may need attention\n\
         3. Overall system health assessment\n\
         4. Recommended actions\n\n\
         Logs:\n",
        from.format("%Y-%m-%d %H:%M:%S UTC"),
        to.format("%Y-%m-%d %H:%M:%S UTC"),
    );

    for entry in entries.iter().take(100) {
        prompt.push_str(&format!(
            "[{}] {} [{}] {}\n",
            entry.timestamp.format("%H:%M:%S"),
            entry.level,
            entry.source,
            entry.message,
        ));
    }

    if entries.len() > 100 {
        prompt.push_str(&format!("\n... and {} more entries\n", entries.len() - 100));
    }

    prompt
}
