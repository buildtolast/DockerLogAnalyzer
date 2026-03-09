use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use tokio::sync::RwLock;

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
    MetricsUpdate {
        snapshot: PerfSnapshot,
        timestamp: DateTime<Utc>,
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
    /// Optional model override for this request (e.g. "claude-haiku-4-5-20251001")
    pub model: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SetModelRequest {
    pub model: String,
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
    /// Normalized pattern for stable suppression key (only for pattern-based insights)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
}

// ─── Suppressed Patterns (persisted to MongoDB) ─────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SuppressedPattern {
    #[serde(rename = "_id", skip_serializing_if = "Option::is_none")]
    pub id: Option<bson::oid::ObjectId>,
    /// Stable key: normalized pattern or insight type identifier
    pub key: String,
    /// Display title for the UI
    pub title: String,
    /// Source this suppression applies to (None = all sources)
    pub source: Option<String>,
    /// When this was suppressed
    pub suppressed_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SuppressRequest {
    pub key: String,
    pub title: String,
    pub source: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UnsuppressRequest {
    pub key: String,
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

// ─── Performance Metrics ─────────────────────────────────────

pub type SharedPerfMetrics = Arc<RwLock<PerformanceMetrics>>;

/// Shared set of source names whose logs should be excluded from ingestion.
/// Sources are added when source-level suppressions (ANOM|, HERR|, EERR|, WARN|) exist.
/// Newtype wrapper (not a bare type alias) so actix-web can distinguish it from
/// SharedContainerFilter, which is also `Arc<RwLock<HashSet<String>>>`.
#[derive(Clone)]
pub struct SharedSuppressedSources(pub Arc<RwLock<HashSet<String>>>);

impl SharedSuppressedSources {
    pub fn new(sources: HashSet<String>) -> Self {
        Self(Arc::new(RwLock::new(sources)))
    }
    pub async fn read(&self) -> tokio::sync::RwLockReadGuard<'_, HashSet<String>> {
        self.0.read().await
    }
    pub async fn write(&self) -> tokio::sync::RwLockWriteGuard<'_, HashSet<String>> {
        self.0.write().await
    }
}

/// Extract source names from source-level suppression keys.
/// Source-level keys: ANOM|source, HERR|source, EERR|source, WARN|source
pub fn extract_suppressed_sources(patterns: &[SuppressedPattern]) -> HashSet<String> {
    let mut sources = HashSet::new();
    let prefixes = ["ANOM|", "HERR|", "EERR|", "WARN|"];
    for p in patterns {
        for prefix in &prefixes {
            if p.key.starts_with(prefix) {
                let source = &p.key[prefix.len()..];
                if !source.is_empty() {
                    sources.insert(source.to_string());
                }
            }
        }
    }
    sources
}

/// A single timing measurement
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimingSample {
    pub at: DateTime<Utc>,
    pub duration_ms: f64,
}

/// Ring buffer of timing samples for one operation
#[derive(Debug)]
pub struct OperationMetrics {
    pub samples: VecDeque<TimingSample>,
    pub count: u64,
    pub total_ms: f64,
}

impl Default for OperationMetrics {
    fn default() -> Self {
        Self {
            samples: VecDeque::new(),
            count: 0,
            total_ms: 0.0,
        }
    }
}

impl OperationMetrics {
    const MAX_SAMPLES: usize = 360;

    pub fn record(&mut self, duration_ms: f64) {
        let sample = TimingSample {
            at: Utc::now(),
            duration_ms,
        };
        self.samples.push_back(sample);
        if self.samples.len() > Self::MAX_SAMPLES {
            self.samples.pop_front();
        }
        self.count += 1;
        self.total_ms += duration_ms;
    }

    pub fn avg_ms(&self) -> f64 {
        if self.count == 0 { 0.0 } else { self.total_ms / self.count as f64 }
    }

    pub fn p95_ms(&self) -> f64 {
        if self.samples.is_empty() { return 0.0; }
        let mut vals: Vec<f64> = self.samples.iter().map(|s| s.duration_ms).collect();
        vals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let idx = ((vals.len() as f64) * 0.95).ceil() as usize;
        vals[idx.min(vals.len() - 1)]
    }

    pub fn max_ms(&self) -> f64 {
        self.samples.iter().map(|s| s.duration_ms).fold(0.0_f64, f64::max)
    }

    pub fn to_snapshot(&self) -> OpSnapshot {
        OpSnapshot {
            count: self.count,
            avg_ms: (self.avg_ms() * 100.0).round() / 100.0,
            p95_ms: (self.p95_ms() * 100.0).round() / 100.0,
            max_ms: (self.max_ms() * 100.0).round() / 100.0,
            last_ms: self.samples.back().map(|s| (s.duration_ms * 100.0).round() / 100.0).unwrap_or(0.0),
        }
    }
}

/// All performance metrics for the application
#[derive(Debug, Default)]
pub struct PerformanceMetrics {
    // Collector
    pub collector_cycle: OperationMetrics,
    pub mongodb_insert: OperationMetrics,
    pub entries_ingested: u64,
    // Analyzer
    pub analytics_compute: OperationMetrics,
    pub query_detection: OperationMetrics,
    // API endpoints
    pub api_search: OperationMetrics,
    pub api_summarize: OperationMetrics,
    pub api_analytics: OperationMetrics,
    pub api_insights: OperationMetrics,
    // WebSocket
    pub ws_client_count: usize,
    pub ws_broadcasts: u64,
    pub ws_broadcast_time: OperationMetrics,
    // System
    pub total_api_requests: u64,
    pub total_api_errors: u64,
}

impl PerformanceMetrics {
    pub fn snapshot(&self, uptime_secs: u64) -> PerfSnapshot {
        PerfSnapshot {
            collector_cycle: self.collector_cycle.to_snapshot(),
            mongodb_insert: self.mongodb_insert.to_snapshot(),
            entries_ingested: self.entries_ingested,
            analytics_compute: self.analytics_compute.to_snapshot(),
            query_detection: self.query_detection.to_snapshot(),
            api_search: self.api_search.to_snapshot(),
            api_summarize: self.api_summarize.to_snapshot(),
            api_analytics: self.api_analytics.to_snapshot(),
            api_insights: self.api_insights.to_snapshot(),
            ws_client_count: self.ws_client_count,
            ws_broadcasts: self.ws_broadcasts,
            ws_broadcast_time: self.ws_broadcast_time.to_snapshot(),
            uptime_secs,
            total_api_requests: self.total_api_requests,
            total_api_errors: self.total_api_errors,
            api_latency_series: self.api_search.samples.iter().cloned().collect(),
            collector_cycle_series: self.collector_cycle.samples.iter().cloned().collect(),
        }
    }
}

/// Serializable snapshot of performance metrics
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PerfSnapshot {
    pub collector_cycle: OpSnapshot,
    pub mongodb_insert: OpSnapshot,
    pub entries_ingested: u64,
    pub analytics_compute: OpSnapshot,
    pub query_detection: OpSnapshot,
    pub api_search: OpSnapshot,
    pub api_summarize: OpSnapshot,
    pub api_analytics: OpSnapshot,
    pub api_insights: OpSnapshot,
    pub ws_client_count: usize,
    pub ws_broadcasts: u64,
    pub ws_broadcast_time: OpSnapshot,
    pub uptime_secs: u64,
    pub total_api_requests: u64,
    pub total_api_errors: u64,
    pub api_latency_series: Vec<TimingSample>,
    pub collector_cycle_series: Vec<TimingSample>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpSnapshot {
    pub count: u64,
    pub avg_ms: f64,
    pub p95_ms: f64,
    pub max_ms: f64,
    pub last_ms: f64,
}

// ─── API Usage Tracking (persistent to ~/.claude/) ──────────

pub type SharedApiUsage = Arc<RwLock<ApiUsageTracker>>;

/// Available Claude models with pricing (per million tokens)
pub const CLAUDE_MODELS: &[(&str, &str, f64, f64)] = &[
    // (model_id, display_name, input_$/MTok, output_$/MTok)
    ("claude-haiku-4-5-20251001", "Haiku 4.5", 1.0, 5.0),
    ("claude-sonnet-4-20250514", "Sonnet 4", 3.0, 15.0),
    ("claude-sonnet-4-5-20250514", "Sonnet 4.5", 3.0, 15.0),
    ("claude-opus-4-20250514", "Opus 4", 5.0, 25.0),
];

/// A single API call record for history
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiCallRecord {
    pub timestamp: String,
    pub model: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cost_usd: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
}

/// Persistent API usage data (serialized to ~/.claude/api_usage.json)
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ApiUsageData {
    pub total_requests: u64,
    pub total_input_tokens: u64,
    pub total_output_tokens: u64,
    pub total_cost_usd: f64,
    pub history: Vec<ApiCallRecord>,
}

/// API key status for frontend display
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiKeyStatus {
    /// Whether any API key is configured (env or runtime)
    pub configured: bool,
    /// Whether AI features are enabled (user can toggle)
    pub enabled: bool,
    /// Where the key came from: "env", "user", or "none"
    pub source: String,
    /// Masked key for display (e.g., "sk-ant-...xY3z")
    pub masked_key: Option<String>,
    /// Whether smart model routing is enabled
    pub smart_mode: bool,
}

/// In-memory tracker with disk persistence
#[derive(Debug)]
pub struct ApiUsageTracker {
    pub data: ApiUsageData,
    pub current_model: String,
    /// Runtime API key (user-provided, NOT persisted to disk)
    pub runtime_api_key: Option<String>,
    /// Whether AI features are enabled (default: true if key exists)
    pub ai_enabled: bool,
    /// Whether env-var API key was configured at startup
    pub env_key_configured: bool,
    /// The env-var API key (kept for toggling back)
    env_api_key: Option<String>,
    /// Smart model routing: auto-select cheaper model when possible
    pub smart_mode: bool,
    file_path: std::path::PathBuf,
}

impl ApiUsageTracker {
    const MAX_HISTORY: usize = 500;

    /// Load from ~/.claude/api_usage.json, or create empty
    pub fn load(default_model: &str, env_api_key: Option<String>) -> Self {
        let file_path = Self::usage_file_path();
        let data = if file_path.exists() {
            match std::fs::read_to_string(&file_path) {
                Ok(contents) => serde_json::from_str(&contents).unwrap_or_default(),
                Err(_) => ApiUsageData::default(),
            }
        } else {
            ApiUsageData::default()
        };
        let env_configured = env_api_key.as_ref().map_or(false, |k| !k.is_empty());
        Self {
            data,
            current_model: default_model.to_string(),
            runtime_api_key: None,
            ai_enabled: env_configured,
            env_key_configured: env_configured,
            env_api_key: env_api_key,
            smart_mode: true, // enabled by default for cost optimization
            file_path,
        }
    }

    /// Get the effective API key (runtime override > env var)
    pub fn effective_api_key(&self) -> Option<&str> {
        if !self.ai_enabled {
            return None;
        }
        if let Some(ref key) = self.runtime_api_key {
            if !key.is_empty() {
                return Some(key.as_str());
            }
        }
        self.env_api_key.as_deref()
    }

    /// Set a user-provided runtime API key (NOT persisted to disk)
    pub fn set_runtime_key(&mut self, key: Option<String>) {
        self.runtime_api_key = key;
        // Auto-enable if a key is being set
        if self.runtime_api_key.as_ref().map_or(false, |k| !k.is_empty()) {
            self.ai_enabled = true;
        }
    }

    /// Get API key status for frontend display
    pub fn key_status(&self) -> ApiKeyStatus {
        let has_key = self.effective_api_key().is_some();
        let source = if self.runtime_api_key.as_ref().map_or(false, |k| !k.is_empty()) {
            "user".to_string()
        } else if self.env_key_configured {
            "env".to_string()
        } else {
            "none".to_string()
        };
        let masked = self.effective_api_key().map(|k| Self::mask_key(k));
        ApiKeyStatus {
            configured: has_key,
            enabled: self.ai_enabled,
            source,
            masked_key: masked,
            smart_mode: self.smart_mode,
        }
    }

    fn mask_key(key: &str) -> String {
        if key.len() <= 12 {
            return "***".to_string();
        }
        let prefix = &key[..8];
        let suffix = &key[key.len()-4..];
        format!("{}...{}", prefix, suffix)
    }

    /// Smart model selection based on log complexity
    /// Returns the model to use (may downgrade to cheaper model)
    pub fn smart_select_model(&self, entry_count: usize, error_count: usize, source_count: usize, has_stack_traces: bool) -> String {
        if !self.smart_mode {
            return self.current_model.clone();
        }

        // Simple heuristic for model selection:
        // - Very simple (< 30 entries, < 3 errors, single source, no stack traces) → Haiku
        // - Medium (< 100 entries, < 10 errors) → Sonnet 4 (cheapest sonnet)
        // - Complex (everything else) → user's selected model
        let is_simple = entry_count < 30 && error_count < 3 && source_count <= 1 && !has_stack_traces;
        let is_medium = entry_count < 100 && error_count < 10 && !has_stack_traces;

        if is_simple {
            // Use Haiku (cheapest)
            "claude-haiku-4-5-20251001".to_string()
        } else if is_medium {
            // Use Sonnet 4 (mid-tier)
            "claude-sonnet-4-20250514".to_string()
        } else {
            // Use whatever the user selected
            self.current_model.clone()
        }
    }

    /// Record a completed API call and persist to disk
    pub fn record(&mut self, model: &str, input_tokens: u64, output_tokens: u64, app_name: &str) {
        let cost = Self::compute_cost(model, input_tokens, output_tokens);
        let record = ApiCallRecord {
            timestamp: chrono::Utc::now().to_rfc3339(),
            model: model.to_string(),
            input_tokens,
            output_tokens,
            cost_usd: cost,
            app: Some(app_name.to_string()),
        };
        self.data.total_requests += 1;
        self.data.total_input_tokens += input_tokens;
        self.data.total_output_tokens += output_tokens;
        self.data.total_cost_usd = ((self.data.total_cost_usd + cost) * 10000.0).round() / 10000.0;
        self.data.history.push(record);
        if self.data.history.len() > Self::MAX_HISTORY {
            self.data.history.drain(0..self.data.history.len() - Self::MAX_HISTORY);
        }
        self.persist();
    }

    /// Get the pricing for a model (input_$/MTok, output_$/MTok)
    pub fn model_pricing(model: &str) -> (f64, f64) {
        for &(id, _, inp, out) in CLAUDE_MODELS {
            if model.contains(id) || id.contains(model) {
                return (inp, out);
            }
        }
        if model.contains("haiku") { return (1.0, 5.0); }
        if model.contains("opus") { return (5.0, 25.0); }
        (3.0, 15.0) // default to sonnet pricing
    }

    fn compute_cost(model: &str, input_tokens: u64, output_tokens: u64) -> f64 {
        let (in_rate, out_rate) = Self::model_pricing(model);
        let cost = (input_tokens as f64 / 1_000_000.0) * in_rate
                 + (output_tokens as f64 / 1_000_000.0) * out_rate;
        (cost * 10000.0).round() / 10000.0
    }

    fn persist(&self) {
        if let Some(parent) = self.file_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&self.data) {
            let _ = std::fs::write(&self.file_path, json);
        }
    }

    fn usage_file_path() -> std::path::PathBuf {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
        std::path::PathBuf::from(home).join(".claude").join("api_usage.json")
    }

    /// Snapshot for the frontend
    pub fn snapshot(&self) -> ApiUsageSnapshot {
        let recent: Vec<ApiCallRecord> = self.data.history.iter()
            .rev().take(20).cloned().collect::<Vec<_>>()
            .into_iter().rev().collect();
        ApiUsageSnapshot {
            total_requests: self.data.total_requests,
            total_input_tokens: self.data.total_input_tokens,
            total_output_tokens: self.data.total_output_tokens,
            total_cost_usd: self.data.total_cost_usd,
            current_model: self.current_model.clone(),
            recent_history: recent,
            available_models: CLAUDE_MODELS.iter().map(|&(id, name, inp, out)| {
                ModelInfo { id: id.to_string(), name: name.to_string(), input_price: inp, output_price: out }
            }).collect(),
            key_status: self.key_status(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiUsageSnapshot {
    pub total_requests: u64,
    pub total_input_tokens: u64,
    pub total_output_tokens: u64,
    pub total_cost_usd: f64,
    pub current_model: String,
    pub recent_history: Vec<ApiCallRecord>,
    pub available_models: Vec<ModelInfo>,
    pub key_status: ApiKeyStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    pub input_price: f64,
    pub output_price: f64,
}

/// Request to set/clear a runtime API key
#[derive(Debug, Deserialize)]
pub struct SetApiKeyRequest {
    /// API key string; empty or null to clear
    pub api_key: Option<String>,
}

/// Request to toggle AI or smart mode
#[derive(Debug, Deserialize)]
pub struct AiToggleRequest {
    /// Enable/disable AI features
    pub enabled: Option<bool>,
    /// Enable/disable smart model routing
    pub smart_mode: Option<bool>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_suppression(key: &str) -> SuppressedPattern {
        SuppressedPattern {
            id: None,
            key: key.to_string(),
            title: "test".to_string(),
            source: None,
            suppressed_at: Utc::now(),
        }
    }

    #[test]
    fn test_extract_suppressed_sources_anom() {
        let patterns = vec![make_suppression("ANOM|web-api")];
        let sources = extract_suppressed_sources(&patterns);
        assert!(sources.contains("web-api"));
        assert_eq!(sources.len(), 1);
    }

    #[test]
    fn test_extract_suppressed_sources_herr() {
        let patterns = vec![make_suppression("HERR|payment-svc")];
        let sources = extract_suppressed_sources(&patterns);
        assert!(sources.contains("payment-svc"));
    }

    #[test]
    fn test_extract_suppressed_sources_eerr() {
        let patterns = vec![make_suppression("EERR|auth-service")];
        let sources = extract_suppressed_sources(&patterns);
        assert!(sources.contains("auth-service"));
    }

    #[test]
    fn test_extract_suppressed_sources_warn() {
        let patterns = vec![make_suppression("WARN|db-worker")];
        let sources = extract_suppressed_sources(&patterns);
        assert!(sources.contains("db-worker"));
    }

    #[test]
    fn test_extract_suppressed_sources_ignores_pat_keys() {
        // Pattern-level keys should NOT trigger source-level suppression
        let patterns = vec![make_suppression("PAT|web-api|Connection refused to <IP>")];
        let sources = extract_suppressed_sources(&patterns);
        assert!(sources.is_empty(), "PAT keys should not suppress entire source");
    }

    #[test]
    fn test_extract_suppressed_sources_ignores_multi() {
        let patterns = vec![make_suppression("MULTI")];
        let sources = extract_suppressed_sources(&patterns);
        assert!(sources.is_empty(), "MULTI key has no source");
    }

    #[test]
    fn test_extract_suppressed_sources_deduplicates() {
        // Multiple keys for the same source should yield one entry
        let patterns = vec![
            make_suppression("ANOM|web-api"),
            make_suppression("HERR|web-api"),
            make_suppression("WARN|web-api"),
        ];
        let sources = extract_suppressed_sources(&patterns);
        assert_eq!(sources.len(), 1);
        assert!(sources.contains("web-api"));
    }

    #[test]
    fn test_extract_suppressed_sources_multiple_sources() {
        let patterns = vec![
            make_suppression("ANOM|web-api"),
            make_suppression("HERR|payment-svc"),
            make_suppression("PAT|auth|some pattern"),  // should be ignored
        ];
        let sources = extract_suppressed_sources(&patterns);
        assert_eq!(sources.len(), 2);
        assert!(sources.contains("web-api"));
        assert!(sources.contains("payment-svc"));
        assert!(!sources.contains("auth"), "PAT key should not suppress source");
    }

    #[test]
    fn test_extract_suppressed_sources_empty_source_ignored() {
        // Edge case: "ANOM|" with empty source should be ignored
        let patterns = vec![make_suppression("ANOM|")];
        let sources = extract_suppressed_sources(&patterns);
        assert!(sources.is_empty(), "Empty source should be ignored");
    }

    #[test]
    fn test_shared_suppressed_sources_filtering() {
        // Simulate the filtering logic used in ingest_entries
        let suppressed: HashSet<String> = ["web-api".to_string(), "db-worker".to_string()]
            .into_iter().collect();

        let sources = vec!["web-api", "auth-service", "db-worker", "payment-svc"];
        let allowed: Vec<&str> = sources.into_iter()
            .filter(|s| !suppressed.contains(*s))
            .collect();

        assert_eq!(allowed, vec!["auth-service", "payment-svc"]);
    }
}
