use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// ─── Log Entry ───────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    #[serde(rename = "_id", skip_serializing_if = "Option::is_none")]
    pub id: Option<bson::oid::ObjectId>,
    pub timestamp: DateTime<Utc>,
    pub level: LogLevel,
    pub source: String,
    pub message: String,
    pub raw_line: String,
    pub file_path: String,
    pub ingested_at: DateTime<Utc>,
    /// Number of raw lines merged into this entry (1 = single line, >1 = multi-line/stack trace)
    #[serde(default = "default_line_count")]
    pub line_count: u32,
}

fn default_line_count() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "UPPERCASE")]
pub enum LogLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
    Fatal,
    Unknown,
}

impl LogLevel {
    pub fn from_str_loose(s: &str) -> Self {
        match s.to_uppercase().as_str() {
            "TRACE" | "TRC" => LogLevel::Trace,
            "DEBUG" | "DBG" => LogLevel::Debug,
            "INFO" | "INF" | "INFORMATION" => LogLevel::Info,
            "WARN" | "WRN" | "WARNING" => LogLevel::Warn,
            "ERROR" | "ERR" => LogLevel::Error,
            "FATAL" | "FTL" | "CRITICAL" | "CRIT" | "PANIC" => LogLevel::Fatal,
            _ => LogLevel::Unknown,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            LogLevel::Trace => "TRACE",
            LogLevel::Debug => "DEBUG",
            LogLevel::Info => "INFO",
            LogLevel::Warn => "WARN",
            LogLevel::Error => "ERROR",
            LogLevel::Fatal => "FATAL",
            LogLevel::Unknown => "UNKNOWN",
        }
    }
}

impl std::fmt::Display for LogLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

// ─── Analytics ───────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalyticsSnapshot {
    #[serde(rename = "_id", skip_serializing_if = "Option::is_none")]
    pub id: Option<bson::oid::ObjectId>,
    pub window_start: DateTime<Utc>,
    pub window_end: DateTime<Utc>,
    pub source: String,
    pub error_count: i64,
    pub warn_count: i64,
    pub info_count: i64,
    pub debug_count: i64,
    pub total_count: i64,
    pub error_rate: f64,
    pub log_rate: f64,
    pub top_patterns: Vec<PatternGroup>,
    pub anomaly_detected: bool,
    pub computed_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PatternGroup {
    pub pattern: String,
    pub count: i64,
    pub level: String,
    pub example: String,
}

// ─── AI Summaries ────────────────────────────────────────────

/// A notable log entry reference for frontend navigation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogReference {
    pub timestamp: DateTime<Utc>,
    pub source: String,
    pub level: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogSummary {
    #[serde(rename = "_id", skip_serializing_if = "Option::is_none")]
    pub id: Option<bson::oid::ObjectId>,
    pub window_start: DateTime<Utc>,
    pub window_end: DateTime<Utc>,
    pub sources: Vec<String>,
    pub summary_text: String,
    pub log_count_analyzed: i64,
    pub created_at: DateTime<Utc>,
    /// Notable log references for frontend navigation (clickable links to logs)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<LogReference>,
}

// ─── Search ──────────────────────────────────────────────────

#[derive(Debug, Clone, Deserialize)]
pub struct SearchQuery {
    pub q: Option<String>,
    pub level: Option<String>,
    pub source: Option<String>,
    pub exclude_sources: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub page: Option<u64>,
    pub limit: Option<u64>,
}

impl SearchQuery {
    pub fn page_or_default(&self) -> u64 {
        self.page.unwrap_or(1).max(1)
    }

    pub fn limit_or_default(&self) -> u64 {
        self.limit.unwrap_or(50).min(200)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchResult {
    pub entries: Vec<LogEntry>,
    pub total: u64,
    pub page: u64,
    pub limit: u64,
    pub pages: u64,
}

// ─── Sources ─────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceInfo {
    pub name: String,
    pub file_path: String,
    pub log_count: i64,
    pub last_seen: Option<DateTime<Utc>>,
    pub error_count: i64,
    pub warn_count: i64,
}

// ─── WebSocket Messages ──────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WsMessage {
    NewLogs {
        entries: Vec<LogEntry>,
        timestamp: DateTime<Utc>,
    },
    AnalyticsUpdate {
        snapshots: Vec<AnalyticsSnapshot>,
        timestamp: DateTime<Utc>,
    },
    SourceDiscovered {
        source: String,
        file_path: String,
    },
    Connected {
        sources: Vec<String>,
        total_logs: u64,
        ai_available: bool,
    },
}

// ─── Dashboard State (in-memory cache) ──────────────────────

#[derive(Debug, Clone, Default)]
pub struct DashboardState {
    pub sources: HashMap<String, SourceInfo>,
    pub latest_analytics: HashMap<String, AnalyticsSnapshot>,
    pub total_logs: u64,
    pub last_updated: Option<DateTime<Utc>>,
    pub container_health: HashMap<String, ContainerHealth>,
}

// ─── API Request/Response ────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct SummarizeRequest {
    pub from: String,
    pub to: String,
    pub sources: Option<Vec<String>>,
    /// Optional search keyword — when set, summary focuses on matching logs
    pub query: Option<String>,
    /// Normalized patterns to exclude from the summary (user-suppressed errors)
    #[serde(default)]
    pub suppressed_patterns: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct HealthResponse {
    pub status: String,
    pub version: String,
    pub uptime_secs: u64,
    pub mongo_connected: bool,
    pub sources_count: usize,
    pub total_logs: u64,
    pub ai_available: bool,
}

// ─── Insights (proactive log analysis) ───────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct Insight {
    /// "critical", "warning", "info"
    pub severity: String,
    /// Short title, e.g. "Error spike in web-api"
    pub title: String,
    /// Longer description of what happened
    pub description: String,
    /// Source to filter on when exploring
    pub source: Option<String>,
    /// Suggested search query keyword
    pub suggested_query: Option<String>,
    /// Suggested level filter
    pub suggested_level: Option<String>,
}

// ─── Container Health ────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContainerHealth {
    pub name: String,
    pub status: String,
    pub restart_count: i64,
    pub uptime_secs: i64,
    pub started_at: Option<DateTime<Utc>>,
}

// ─── Detected MongoDB Queries ────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedQuery {
    #[serde(rename = "_id", skip_serializing_if = "Option::is_none")]
    pub id: Option<bson::oid::ObjectId>,
    pub timestamp: DateTime<Utc>,
    pub source: String,
    pub operation: String,
    pub collection_name: String,
    pub duration_ms: Option<f64>,
    pub query_text: String,
    pub raw_line: String,
    pub ingested_at: DateTime<Utc>,
    /// Extracted query filter/body (e.g., `{ email: "test@example.com" }`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query_body: Option<String>,
    /// Normalized query shape for grouping (values replaced with `?`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query_shape: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryAnalytics {
    pub total_queries: i64,
    pub slow_queries: i64,
    pub avg_duration_ms: f64,
    pub max_duration_ms: f64,
    pub queries_per_sec: f64,
    pub operation_breakdown: Vec<OperationCount>,
    pub collection_breakdown: Vec<CollectionStats>,
    pub recent_slow: Vec<DetectedQuery>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OperationCount {
    pub operation: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollectionStats {
    pub collection: String,
    pub count: i64,
    pub avg_duration_ms: f64,
    pub slow_count: i64,
}

// ─── Query Shape Grouping ────────────────────────────────────

/// A grouped query shape with aggregated statistics
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryShapeGroup {
    pub query_shape: String,
    pub collection_name: String,
    pub operation: String,
    pub count: i64,
    pub avg_duration_ms: f64,
    pub max_duration_ms: f64,
    pub min_duration_ms: f64,
    pub example_query: String,
    pub example_query_text: String,
    pub sources: Vec<String>,
    pub first_seen: DateTime<Utc>,
    pub last_seen: DateTime<Utc>,
}

/// Response for the query shapes endpoint
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryShapeAnalytics {
    pub total_shapes: i64,
    pub total_queries: i64,
    pub shapes: Vec<QueryShapeGroup>,
}

/// Request for explain plan
#[derive(Debug, Clone, Deserialize)]
pub struct ExplainRequest {
    pub collection_name: String,
    pub query_body: String,
    pub operation: Option<String>,
}

/// Response for explain plan
#[derive(Debug, Clone, Serialize)]
pub struct ExplainResult {
    pub collection_name: String,
    pub query_body: String,
    pub winning_plan: Option<String>,
    pub index_used: Option<String>,
    pub docs_examined: Option<i64>,
    pub docs_returned: Option<i64>,
    pub execution_time_ms: Option<f64>,
    pub is_collection_scan: bool,
}

// ─── Pattern Breakdown ──────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PatternBreakdown {
    pub pattern: String,
    pub level: String,
    pub total: i64,
    pub by_source: Vec<PatternSourceCount>,
    pub by_variation: Vec<PatternVariation>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PatternSourceCount {
    pub source: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PatternVariation {
    pub message: String,
    pub count: i64,
}

// ─── Container Filter (runtime-mutable) ─────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContainerFilterRequest {
    pub containers: Vec<String>,
}
