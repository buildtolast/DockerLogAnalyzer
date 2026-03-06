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
use crate::models::{LogEntry, WsMessage, DashboardState};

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

/// Shared ingestion: insert entries to MongoDB, update dashboard state, broadcast via WebSocket
pub async fn ingest_entries(
    entries: Vec<LogEntry>,
    db: &Database,
    ws_clients: &WsClients,
    state: &Arc<RwLock<DashboardState>>,
) {
    if entries.is_empty() {
        return;
    }

    let entry_count = entries.len();

    // Insert into MongoDB
    match queries::insert_log_entries(db, &entries).await {
        Ok(inserted) => {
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
        websocket::broadcast(ws_clients, &json).await;
    }
}

/// Main collector loop: watch log directory, tail files, ingest to MongoDB
pub async fn run_collector(
    log_dir: String,
    db: Database,
    ws_clients: WsClients,
    state: Arc<RwLock<DashboardState>>,
    container_filter: SharedContainerFilter,
) {
    let log_path = PathBuf::from(&log_dir);
    let mut tracker = FileTracker::new();
    let mut interval = time::interval(Duration::from_secs(2));
    let mut known_sources: HashSet<String> = HashSet::new();

    info!("Log collector started, watching: {}", log_dir);

    loop {
        interval.tick().await;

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
                    websocket::broadcast(&ws_clients, &json).await;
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
            ingest_entries(all_new_entries, &db, &ws_clients, &state).await;
        }
    }
}

/// Read new lines from a file starting at the given position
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

    while let Some(line) = lines.next_line().await? {
        pos += line.len() as u64 + 1; // +1 for newline

        if line.trim().is_empty() {
            continue;
        }

        let parsed = parser::parse_log_line(&line, source);

        entries.push(LogEntry {
            id: None,
            timestamp: parsed.timestamp.unwrap_or(now),
            level: parsed.level,
            source: source.to_string(),
            message: parsed.message,
            raw_line: line,
            file_path: file_path_str.clone(),
            ingested_at: now,
        });
    }

    Ok((entries, pos))
}
