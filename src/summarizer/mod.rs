pub mod claude;
pub mod narrative;

use chrono::{DateTime, Utc};
use mongodb::Database;
use tracing::{info, warn};

use crate::db::queries;
use crate::error::AlaError;
use crate::models::{LogSummary, LogEntry};

/// Check if AI summarization is available (Claude API)
pub fn is_available(api_key: &Option<String>) -> bool {
    api_key.as_ref().map_or(false, |k| !k.is_empty())
}

/// Generate a narrative summary for a time window, optionally filtered by search query.
/// If an API key is provided, uses Claude for richer summaries; otherwise falls back
/// to the built-in rule-based narrative generator.
pub async fn summarize_window(
    db: &Database,
    api_key: Option<&str>,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    sources: Option<&[String]>,
    query: Option<&str>,
) -> Result<LogSummary, AlaError> {
    // Fetch logs for the window (chronological order)
    let entries = queries::get_logs_for_window(db, from, to, sources, query, 200).await?;

    if entries.is_empty() {
        return Err(AlaError::NotFound("No logs found in the specified time window".into()));
    }

    info!(
        "Summarizing {} log entries from {} to {}{}",
        entries.len(),
        from,
        to,
        query.map(|q| format!(" (search: \"{}\")", q)).unwrap_or_default()
    );

    // Choose summarization strategy: Claude API if key exists, otherwise local narrative
    let (summary_text, references) = match api_key {
        Some(key) if !key.is_empty() => {
            info!("Using Claude API for summary");
            let prompt = build_prompt(&entries, from, to, query);
            let text = claude::call_claude(key, &prompt).await?;
            (text, vec![])
        }
        _ => {
            info!("Using local narrative generator (no API key configured)");
            let result = narrative::generate_narrative(&entries, query);
            (result.text, result.references)
        }
    };

    let summary = LogSummary {
        id: None,
        window_start: from,
        window_end: to,
        sources: sources.map(|s| s.to_vec()).unwrap_or_default(),
        summary_text,
        log_count_analyzed: entries.len() as i64,
        created_at: Utc::now(),
        references,
    };

    // Store summary
    if let Err(e) = queries::insert_summary(db, &summary).await {
        warn!("Failed to store summary: {}", e);
    }

    Ok(summary)
}

fn build_prompt(entries: &[LogEntry], from: DateTime<Utc>, to: DateTime<Utc>, query: Option<&str>) -> String {
    let time_range = format!(
        "{} to {}",
        from.format("%Y-%m-%d %H:%M:%S UTC"),
        to.format("%Y-%m-%d %H:%M:%S UTC"),
    );

    let mut prompt = if let Some(q) = query {
        format!(
            "You are analyzing application logs that match the search \"{q}\". \
             The logs below are from {time_range}, shown in chronological order.\n\n\
             Write a clear, narrative summary in plain English that tells the story of what happened. \
             Use natural sentences like a post-incident report:\n\
             - Start with what was happening first\n\
             - Describe events as they unfolded in time order: \"At 14:23, the database connection was refused. \
               This triggered a cascade of errors across the auth-service...\"\n\
             - Explain cause and effect when visible: \"Because X failed, Y started returning errors\"\n\
             - Note when issues started, how long they lasted, and if they resolved\n\
             - End with the current state and any recommended actions\n\n\
             Keep it concise — a few paragraphs, not bullet points. Write like you're explaining to a teammate.\n\n\
             Logs:\n"
        )
    } else {
        format!(
            "You are analyzing application logs from {time_range}, shown in chronological order.\n\n\
             Write a clear, narrative summary in plain English that tells the story of what happened. \
             Use natural sentences like a post-incident report:\n\
             - Describe events as they unfolded: \"The system started normally, then at 14:23 errors \
               began appearing in the payment gateway...\"\n\
             - Connect related events: \"Shortly after the database connection pool was exhausted, \
               the auth service began timing out\"\n\
             - Call out error spikes, repeated failures, or unusual patterns\n\
             - Note which services were affected and in what order\n\
             - End with the current state and any recommended actions\n\n\
             Keep it concise — a few paragraphs, not bullet points. Write like you're explaining to a teammate.\n\n\
             Logs:\n"
        )
    };

    for entry in entries.iter().take(150) {
        prompt.push_str(&format!(
            "[{}] {} [{}] {}\n",
            entry.timestamp.format("%H:%M:%S"),
            entry.level,
            entry.source,
            entry.message,
        ));
    }

    if entries.len() > 150 {
        prompt.push_str(&format!("\n... and {} more entries\n", entries.len() - 150));
    }

    prompt
}
