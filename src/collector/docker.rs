use std::collections::HashMap;
use std::sync::Arc;
use bollard::container::{ListContainersOptions, LogsOptions, LogOutput};
use bollard::Docker;
use chrono::Utc;
use futures::StreamExt;
use tokio::sync::RwLock;
use tokio::task::JoinHandle;
use tokio::time::{self, Duration};
use tracing::{info, warn, debug};
use mongodb::Database;

use crate::api::websocket;
use crate::collector::parser;
use crate::collector::{WsClients, SharedContainerFilter, passes_filter, ingest_entries};
use crate::models::{LogEntry, WsMessage, DashboardState, ContainerHealth, SharedPerfMetrics, SharedSuppressedSources};

/// Tracks active per-container log streaming tasks
struct ContainerTracker {
    /// container_id → (container_name, JoinHandle)
    active: HashMap<String, (String, JoinHandle<()>)>,
}

impl ContainerTracker {
    fn new() -> Self {
        Self { active: HashMap::new() }
    }
}

/// Connect to the Docker daemon
fn connect_docker(host: Option<&str>) -> Result<Docker, bollard::errors::Error> {
    match host {
        Some(uri) => Docker::connect_with_http(uri, 30, bollard::API_DEFAULT_VERSION),
        None => Docker::connect_with_local_defaults(),
    }
}

/// List running containers, optionally filtered by label.
/// Returns Vec<(container_id, container_name)>.
async fn list_target_containers(
    docker: &Docker,
    label_filter: Option<&str>,
) -> Result<Vec<(String, String)>, bollard::errors::Error> {
    let mut filters = HashMap::new();
    filters.insert("status", vec!["running"]);

    if let Some(label) = label_filter {
        filters.insert("label", vec![label]);
    }

    let options = Some(ListContainersOptions {
        all: false,
        filters,
        ..Default::default()
    });

    let containers = docker.list_containers(options).await?;

    let result: Vec<(String, String)> = containers
        .into_iter()
        .filter_map(|c| {
            let id = c.id?;
            // Container names from Docker API start with '/', strip it
            let name = c.names?
                .into_iter()
                .next()?
                .trim_start_matches('/')
                .to_string();
            Some((id, name))
        })
        .collect();

    Ok(result)
}

/// Extract text content from a Docker LogOutput
fn extract_log_line(output: &LogOutput) -> String {
    match output {
        LogOutput::StdOut { message } => String::from_utf8_lossy(message).trim_end().to_string(),
        LogOutput::StdErr { message } => String::from_utf8_lossy(message).trim_end().to_string(),
        LogOutput::Console { message } => String::from_utf8_lossy(message).trim_end().to_string(),
        LogOutput::StdIn { message } => String::from_utf8_lossy(message).trim_end().to_string(),
    }
}

/// Inspect containers and collect health info (restart count, uptime, status)
async fn collect_container_health(
    docker: &Docker,
    containers: &[(String, String)],
) -> HashMap<String, ContainerHealth> {
    let mut health = HashMap::new();
    let now = Utc::now();

    for (id, name) in containers {
        match docker.inspect_container(id, None).await {
            Ok(info) => {
                // restart_count is on ContainerInspectResponse directly
                let restart_count = info.restart_count.unwrap_or(0);

                let (status, started_at, uptime_secs) =
                    if let Some(ref state) = info.state {
                        let status = state.status.as_ref()
                            .map(|s| format!("{:?}", s).to_lowercase())
                            .unwrap_or_else(|| "unknown".to_string());
                        let started = state.started_at.as_ref().and_then(|s| {
                            chrono::DateTime::parse_from_rfc3339(s).ok()
                                .map(|dt| dt.with_timezone(&Utc))
                        });
                        let uptime = started.map(|s| (now - s).num_seconds().max(0)).unwrap_or(0);
                        (status, started, uptime)
                    } else {
                        ("unknown".to_string(), None, 0)
                    };

                health.insert(name.clone(), ContainerHealth {
                    name: name.clone(),
                    status,
                    restart_count,
                    uptime_secs,
                    started_at,
                });
            }
            Err(e) => {
                debug!("Failed to inspect container {}: {}", name, e);
            }
        }
    }

    health
}

/// Main Docker collector: auto-detects Docker, discovers containers, streams their logs
pub async fn run_docker_collector(
    db: Database,
    ws_clients: WsClients,
    state: Arc<RwLock<DashboardState>>,
    container_filter: SharedContainerFilter,
    label_filter: Option<String>,
    docker_host: Option<String>,
    perf: SharedPerfMetrics,
    suppressed_sources: SharedSuppressedSources,
) {
    // 1. Try connecting to Docker daemon
    let docker = match connect_docker(docker_host.as_deref()) {
        Ok(d) => d,
        Err(e) => {
            warn!("Docker collection disabled: cannot connect to Docker daemon: {}", e);
            return;
        }
    };

    // 2. Verify connection with a ping
    if let Err(e) = docker.ping().await {
        warn!("Docker daemon not responding: {}. Docker collection disabled.", e);
        return;
    }

    info!("Docker collector started — auto-detecting running containers");
    if let Some(ref label) = label_filter {
        info!("Docker label filter: {}", label);
    }

    let mut tracker = ContainerTracker::new();
    let mut interval = time::interval(Duration::from_secs(5));

    loop {
        interval.tick().await;

        // Read current container name filter
        let filter = container_filter.read().await.clone();

        // List running containers
        let containers = match list_target_containers(&docker, label_filter.as_deref()).await {
            Ok(c) => c,
            Err(e) => {
                warn!("Failed to list Docker containers: {}", e);
                continue;
            }
        };

        // Collect container health info and update shared state
        let health = collect_container_health(&docker, &containers).await;
        {
            let mut dashboard = state.write().await;
            dashboard.container_health = health;
        }

        // Build set of desired container IDs
        let mut desired: HashMap<String, String> = HashMap::new();
        for (id, name) in &containers {
            if passes_filter(name, &filter) {
                desired.insert(id.clone(), name.clone());
            }
        }

        // Stop tracking containers that are no longer running or no longer pass filter
        let stale_ids: Vec<String> = tracker.active.keys()
            .filter(|id| !desired.contains_key(*id))
            .cloned()
            .collect();

        for id in stale_ids {
            if let Some((name, handle)) = tracker.active.remove(&id) {
                let short = &id[..12.min(id.len())];
                info!("Docker container stopped or filtered out: {} ({})", name, short);
                handle.abort();
            }
        }

        // Start streaming for newly discovered containers
        for (id, name) in &desired {
            if tracker.active.contains_key(id) {
                continue; // Already streaming
            }

            let short = &id[..12.min(id.len())];
            info!("Discovered Docker container: {} ({})", name, short);

            // Broadcast source discovery
            let msg = WsMessage::SourceDiscovered {
                source: name.clone(),
                file_path: format!("docker://{}", name),
            };
            if let Ok(json) = serde_json::to_string(&msg) {
                websocket::broadcast(&ws_clients, &json, None).await;
            }

            // Spawn streaming task
            let handle = tokio::spawn(stream_container_logs(
                docker.clone(),
                id.clone(),
                name.clone(),
                db.clone(),
                ws_clients.clone(),
                state.clone(),
                perf.clone(),
                suppressed_sources.clone(),
            ));

            tracker.active.insert(id.clone(), (name.clone(), handle));
        }
    }
}

/// Maximum continuation lines for Docker multi-line merging
const MAX_CONTINUATION_LINES: usize = 50;

/// Strip Docker-prepended timestamp from a log line to inspect the actual payload.
/// Docker timestamp format: "2024-01-15T14:23:01.123456789Z actual log text"
fn strip_docker_timestamp(line: &str) -> &str {
    // Docker timestamps are ~30-35 chars: "2024-01-15T14:23:01.123456789Z "
    if line.len() > 20 {
        if let Some(pos) = line[..45.min(line.len())].find(' ') {
            let prefix = &line[..pos];
            // Verify it looks like a timestamp (starts with digit, contains 'T' or '-')
            if prefix.starts_with(|c: char| c.is_ascii_digit()) && prefix.contains('-') {
                return &line[pos + 1..];
            }
        }
    }
    line
}

/// Accumulator for multi-line log entries from Docker streams
struct DockerPendingEntry {
    first_line: String,
    extra_lines: Vec<String>,
    parsed: parser::ParsedLine,
    container_name: String,
    file_path: String,
    timestamp: chrono::DateTime<Utc>,
}

impl DockerPendingEntry {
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
            source: self.container_name,
            message: full_message,
            raw_line: full_raw,
            file_path: self.file_path,
            ingested_at: now,
            line_count,
        }
    }
}

/// Stream logs from a single Docker container, parse, and ingest.
/// Merges continuation lines (stack traces, etc.) into the parent entry.
async fn stream_container_logs(
    docker: Docker,
    container_id: String,
    container_name: String,
    db: Database,
    ws_clients: WsClients,
    state: Arc<RwLock<DashboardState>>,
    perf: SharedPerfMetrics,
    suppressed_sources: SharedSuppressedSources,
) {
    let short_id = &container_id[..12.min(container_id.len())];
    let file_path = format!("docker://{}", container_name);

    let options = Some(LogsOptions::<String> {
        follow: true,
        stdout: true,
        stderr: true,
        timestamps: true,
        tail: "100".to_string(),
        ..Default::default()
    });

    let mut stream = docker.logs(&container_id, options);
    let mut batch: Vec<LogEntry> = Vec::new();
    let mut pending: Option<DockerPendingEntry> = None;
    let mut last_flush = tokio::time::Instant::now();
    let flush_interval = Duration::from_millis(500);

    debug!("Streaming logs from container: {} ({})", container_name, short_id);

    loop {
        tokio::select! {
            item = stream.next() => {
                match item {
                    Some(Ok(log_output)) => {
                        let line = extract_log_line(&log_output);
                        if line.trim().is_empty() {
                            continue;
                        }

                        let now = Utc::now();

                        // Check if this is a continuation line (strip Docker timestamp first)
                        let payload = strip_docker_timestamp(&line);
                        if parser::is_continuation_line(payload) {
                            if let Some(ref mut p) = pending {
                                if p.extra_lines.len() < MAX_CONTINUATION_LINES {
                                    p.extra_lines.push(line);
                                }
                                continue;
                            }
                            // No pending — treat as standalone
                        }

                        // New log entry — flush pending first
                        if let Some(p) = pending.take() {
                            batch.push(p.into_log_entry(now));
                        }

                        // Start new pending entry
                        let parsed = parser::parse_log_line(&line, &container_name);
                        let ts = parsed.timestamp.unwrap_or(now);
                        pending = Some(DockerPendingEntry {
                            first_line: line,
                            extra_lines: Vec::new(),
                            parsed,
                            container_name: container_name.clone(),
                            file_path: file_path.clone(),
                            timestamp: ts,
                        });

                        // Flush if batch is large enough
                        if batch.len() >= 50 {
                            let entries: Vec<LogEntry> = batch.drain(..).collect();
                            ingest_entries(entries, &db, &ws_clients, &state, &perf, &suppressed_sources).await;
                            last_flush = tokio::time::Instant::now();
                        }
                    }
                    Some(Err(e)) => {
                        warn!("Log stream error for {} ({}): {}", container_name, short_id, e);
                        break;
                    }
                    None => {
                        debug!("Log stream ended for {} ({})", container_name, short_id);
                        break;
                    }
                }
            }
            _ = tokio::time::sleep_until(last_flush + flush_interval) => {
                // Time-based flush: flush pending entry + batch
                let now = Utc::now();
                if let Some(p) = pending.take() {
                    batch.push(p.into_log_entry(now));
                }
                if !batch.is_empty() {
                    let entries: Vec<LogEntry> = batch.drain(..).collect();
                    ingest_entries(entries, &db, &ws_clients, &state, &perf, &suppressed_sources).await;
                    last_flush = tokio::time::Instant::now();
                }
            }
        }
    }

    // Flush remaining pending entry + batch
    let now = Utc::now();
    if let Some(p) = pending.take() {
        batch.push(p.into_log_entry(now));
    }
    if !batch.is_empty() {
        let entries: Vec<LogEntry> = batch.drain(..).collect();
        ingest_entries(entries, &db, &ws_clients, &state, &perf, &suppressed_sources).await;
    }

    info!("Stopped streaming from container: {} ({})", container_name, short_id);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_log_line_stdout() {
        let output = LogOutput::StdOut {
            message: b"2024-01-01 INFO Hello world\n".to_vec().into(),
        };
        let line = extract_log_line(&output);
        assert_eq!(line, "2024-01-01 INFO Hello world");
    }

    #[test]
    fn test_extract_log_line_stderr() {
        let output = LogOutput::StdErr {
            message: b"ERROR something failed\n".to_vec().into(),
        };
        let line = extract_log_line(&output);
        assert_eq!(line, "ERROR something failed");
    }

    #[test]
    fn test_extract_log_line_empty() {
        let output = LogOutput::StdOut {
            message: b"\n".to_vec().into(),
        };
        let line = extract_log_line(&output);
        assert!(line.trim().is_empty());
    }
}
