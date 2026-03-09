pub mod parser;
pub mod docker;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use chrono::Utc;
use tokio::sync::RwLock;
use tokio::time::{self, Duration};
use tokio::io::{AsyncBufReadExt, BufReader, AsyncSeekExt};
use tracing::{info, warn, error, debug};
use mongodb::Database;

use crate::api::websocket;
use crate::db::queries;
use crate::models::{LogEntry, WsMessage, DashboardState, SharedPerfMetrics, SharedSuppressedSources};

pub type WsClients = Arc<RwLock<Vec<tokio::sync::mpsc::UnboundedSender<String>>>>;
pub type SharedContainerFilter = Arc<RwLock<HashSet<String>>>;

/// File tracking state: path → last read position
struct FileTracker {
    positions: HashMap<PathBuf, u64>,
}

impl FileTracker {
    fn new() -> Self {
        Self { positions: HashMap::new() }
    }
}

/// Extract source name from filename (e.g., "app-1.log" → "app-1")
fn source_from_path(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("unknown")
        .to_string()
}

/// Check if a source passes the container filter
pub fn passes_filter(source: &str, filter: &HashSet<String>) -> bool {
    if filter.is_empty() {
        return true; // No filter = allow all
    }
    filter.contains(source)
}

/// Shared ingestion: insert entries to MongoDB, update dashboard state, broadcast via WebSocket.
/// Entries from suppressed sources are silently dropped before insertion.
pub async fn ingest_entries(
    entries: Vec<LogEntry>,
    db: &Database,
    ws_clients: &WsClients,
    state: &Arc<RwLock<DashboardState>>,
    perf: &SharedPerfMetrics,
    suppressed_sources: &SharedSuppressedSources,
) {
    if entries.is_empty() {
        return;
    }

    // Filter out entries from suppressed sources
    let entries: Vec<LogEntry> = {
        let suppressed = suppressed_sources.read().await;
        if suppressed.is_empty() {
            entries
        } else {
            entries.into_iter()
                .filter(|e| !suppressed.contains(&e.source))
                .collect()
        }
    };

    if entries.is_empty() {
        return;
    }

    let entry_count = entries.len();

    // Insert into MongoDB
    let insert_start = std::time::Instant::now();
    match queries::insert_log_entries(db, &entries).await {
        Ok(inserted) => {
            {
                let mut pm = perf.write().await;
                pm.mongodb_insert.record(insert_start.elapsed().as_secs_f64() * 1000.0);
                pm.entries_ingested += entry_count as u64;
            }
            debug!("Inserted {} log entries", inserted);
        }
        Err(e) => {
            error!("MongoDB insert error: {}", e);
            return;
        }
    }

    // Update dashboard state
    {
        let mut dashboard = state.write().await;
        dashboard.total_logs += entry_count as u64;
        dashboard.last_updated = Some(Utc::now());

        for entry in &entries {
            let source_info = dashboard.sources.entry(entry.source.clone()).or_insert_with(|| {
                crate::models::SourceInfo {
                    name: entry.source.clone(),
                    file_path: entry.file_path.clone(),
                    log_count: 0,
                    last_seen: None,
                    error_count: 0,
                    warn_count: 0,
                }
            });
            source_info.log_count += 1;
            source_info.last_seen = Some(entry.timestamp);
            if entry.level == crate::models::LogLevel::Error {
                source_info.error_count += 1;
            }
            if entry.level == crate::models::LogLevel::Warn {
                source_info.warn_count += 1;
            }
        }
    }

    // Broadcast new logs via WebSocket
    let msg = WsMessage::NewLogs {
        entries,
        timestamp: Utc::now(),
    };
    if let Ok(json) = serde_json::to_string(&msg) {
        websocket::broadcast(ws_clients, &json, Some(perf)).await;
    }
}

/// Main collector loop: watch log directory, tail files, ingest to MongoDB
pub async fn run_collector(
    log_dir: String,
    db: Database,
    ws_clients: WsClients,
    state: Arc<RwLock<DashboardState>>,
    container_filter: SharedContainerFilter,
    perf: SharedPerfMetrics,
    suppressed_sources: SharedSuppressedSources,
) {
    let log_path = PathBuf::from(&log_dir);
    let mut tracker = FileTracker::new();
    let mut interval = time::interval(Duration::from_secs(2));
    let mut known_sources: HashSet<String> = HashSet::new();

    info!("Log collector started, watching: {}", log_dir);

    loop {
        interval.tick().await;
        let cycle_start = std::time::Instant::now();

        // Read current container filter
        let filter = container_filter.read().await.clone();

        // Scan directory for log files
        let entries = match tokio::fs::read_dir(&log_path).await {
            Ok(e) => e,
            Err(e) => {
                warn!("Cannot read log directory '{}': {}", log_dir, e);
                continue;
            }
        };

        let mut dir_entries = entries;
        let mut all_new_entries: Vec<LogEntry> = Vec::new();

        while let Ok(Some(entry)) = dir_entries.next_entry().await {
            let path = entry.path();

            // Only process .log and .txt files
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            if !matches!(ext, "log" | "txt" | "json" | "out") {
                continue;
            }

            let source = source_from_path(&path);

            // Apply container filter
            if !passes_filter(&source, &filter) {
                continue;
            }

            // Check for new source
            if !known_sources.contains(&source) {
                known_sources.insert(source.clone());
                info!("Discovered new log source: {} ({})", source, path.display());

                // Broadcast source discovery
                let msg = WsMessage::SourceDiscovered {
                    source: source.clone(),
                    file_path: path.display().to_string(),
                };
                if let Ok(json) = serde_json::to_string(&msg) {
                    websocket::broadcast(&ws_clients, &json, None).await;
                }
            }

            // Get file metadata
            let metadata = match tokio::fs::metadata(&path).await {
                Ok(m) => m,
                Err(_) => continue,
            };
            let file_size = metadata.len();

            // Get last read position
            let last_pos = tracker.positions.get(&path).copied().unwrap_or(0);

            // Skip if no new data
            if file_size <= last_pos {
                // Handle file truncation (log rotation)
                if file_size < last_pos {
                    debug!("File truncated (rotation?): {}", path.display());
                    tracker.positions.insert(path.clone(), 0);
                }
                continue;
            }

            // Read new lines
            match read_new_lines(&path, last_pos, &source).await {
                Ok((entries, new_pos)) => {
                    tracker.positions.insert(path.clone(), new_pos);
                    all_new_entries.extend(entries);
                }
                Err(e) => {
                    warn!("Error reading {}: {}", path.display(), e);
                }
            }
        }

        if !all_new_entries.is_empty() {
            ingest_entries(all_new_entries, &db, &ws_clients, &state, &perf, &suppressed_sources).await;
        }

        {
            let mut pm = perf.write().await;
            pm.collector_cycle.record(cycle_start.elapsed().as_secs_f64() * 1000.0);
        }
    }
}

/// Maximum number of continuation lines to merge into a single entry (safety limit)
const MAX_CONTINUATION_LINES: usize = 50;

/// Accumulator for multi-line log entries (stack traces, exceptions, etc.)
struct PendingEntry {
    first_line: String,
    extra_lines: Vec<String>,
    parsed: parser::ParsedLine,
    source: String,
    file_path: String,
    timestamp: chrono::DateTime<Utc>,
}

impl PendingEntry {
    fn into_log_entry(self, now: chrono::DateTime<Utc>) -> LogEntry {
        let line_count = 1 + self.extra_lines.len() as u32;
        let mut full_message = self.parsed.message;
        let mut full_raw = self.first_line;
        for extra in &self.extra_lines {
            full_message.push('\n');
            full_message.push_str(extra);
            full_raw.push('\n');
            full_raw.push_str(extra);
        }
        LogEntry {
            id: None,
            timestamp: self.timestamp,
            level: self.parsed.level,
            source: self.source,
            message: full_message,
            raw_line: full_raw,
            file_path: self.file_path,
            ingested_at: now,
            line_count,
        }
    }
}

/// Read new lines from a file starting at the given position.
/// Merges continuation lines (stack traces, etc.) into the parent entry.
async fn read_new_lines(
    path: &Path,
    start_pos: u64,
    source: &str,
) -> Result<(Vec<LogEntry>, u64), std::io::Error> {
    let mut file = tokio::fs::File::open(path).await?;
    file.seek(std::io::SeekFrom::Start(start_pos)).await?;

    let reader = BufReader::new(file);
    let mut lines = reader.lines();
    let mut entries = Vec::new();
    let mut pos = start_pos;
    let now = Utc::now();
    let file_path_str = path.display().to_string();
    let mut pending: Option<PendingEntry> = None;

    while let Some(line) = lines.next_line().await? {
        pos += line.len() as u64 + 1; // +1 for newline

        if line.trim().is_empty() {
            continue;
        }

        // Check if this line is a continuation of the previous entry
        if parser::is_continuation_line(&line) {
            if let Some(ref mut p) = pending {
                if p.extra_lines.len() < MAX_CONTINUATION_LINES {
                    p.extra_lines.push(line);
                }
                continue;
            }
            // No pending entry — treat as standalone (orphan continuation at file start)
        }

        // This is a new log entry — flush any pending entry first
        if let Some(p) = pending.take() {
            entries.push(p.into_log_entry(now));
        }

        // Start a new pending entry
        let parsed = parser::parse_log_line(&line, source);
        let ts = parsed.timestamp.unwrap_or(now);
        pending = Some(PendingEntry {
            first_line: line,
            extra_lines: Vec::new(),
            parsed,
            source: source.to_string(),
            file_path: file_path_str.clone(),
            timestamp: ts,
        });
    }

    // Flush final pending entry
    if let Some(p) = pending.take() {
        entries.push(p.into_log_entry(now));
    }

    Ok((entries, pos))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{LogLevel, SharedSuppressedSources};

    fn make_entry(source: &str) -> LogEntry {
        LogEntry {
            id: None,
            timestamp: Utc::now(),
            level: LogLevel::Error,
            source: source.to_string(),
            message: "test error".to_string(),
            raw_line: "test error".to_string(),
            file_path: format!("/logs/{}.log", source),
            ingested_at: Utc::now(),
            line_count: 1,
        }
    }

    #[tokio::test]
    async fn test_suppressed_sources_filter_entries() {
        let suppressed = SharedSuppressedSources::new(
            ["web-api".to_string(), "db-worker".to_string()].into_iter().collect()
        );

        let entries = vec![
            make_entry("web-api"),       // should be filtered
            make_entry("auth-service"),   // should pass
            make_entry("db-worker"),      // should be filtered
            make_entry("payment-svc"),    // should pass
        ];

        // Replicate the filtering logic from ingest_entries
        let filtered: Vec<LogEntry> = {
            let suppressed_set = suppressed.read().await;
            entries.into_iter()
                .filter(|e| !suppressed_set.contains(&e.source))
                .collect()
        };

        assert_eq!(filtered.len(), 2);
        assert_eq!(filtered[0].source, "auth-service");
        assert_eq!(filtered[1].source, "payment-svc");
    }

    #[tokio::test]
    async fn test_empty_suppressed_sources_passes_all() {
        let suppressed = SharedSuppressedSources::new(HashSet::new());

        let entries = vec![
            make_entry("web-api"),
            make_entry("auth-service"),
        ];

        let filtered: Vec<LogEntry> = {
            let suppressed_set = suppressed.read().await;
            if suppressed_set.is_empty() {
                entries
            } else {
                entries.into_iter()
                    .filter(|e| !suppressed_set.contains(&e.source))
                    .collect()
            }
        };

        assert_eq!(filtered.len(), 2);
    }

    #[tokio::test]
    async fn test_all_entries_suppressed_yields_empty() {
        let suppressed = SharedSuppressedSources::new(
            ["web-api".to_string()].into_iter().collect()
        );

        let entries = vec![
            make_entry("web-api"),
            make_entry("web-api"),
        ];

        let filtered: Vec<LogEntry> = {
            let suppressed_set = suppressed.read().await;
            entries.into_iter()
                .filter(|e| !suppressed_set.contains(&e.source))
                .collect()
        };

        assert!(filtered.is_empty());
    }
}
