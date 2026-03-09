# Architecture

This document describes the system architecture, data flow, and internal design of Docker Log Analyzer.

## High-Level Architecture

```
+-------------------------------------------------------------------------+
|                        Browser (Single-Page App)                        |
|   +---------+ +--------+ +--------+ +-----------+ +-------+ +---------+  |
|   |BirdEye  | | Search | | Stream | | Analytics | |Queries| |Observab.|  |
|   +----+----+ +----+---+ +----+---+ +-----+-----+ +---+--+ +----+----+  |
|        |             |            |              |              |        |
|   +----+-----+  +----+---+  +----+------+       |              |        |
|   | Insights |  | Panel  |  | AI Modal  |       |              |        |
|   +----+-----+  +----+---+  +-----+-----+       |              |        |
|        |             |            |              |              |        |
|        +-------------+------+-----+--------------+--------------+       |
|                              |                                          |
|                  HTTP REST API / WebSocket                              |
+------------------------------+------------------------------------------+
                               |
+------------------------------+------------------------------------------+
|                     actix-web HTTP Server                               |
|                                                                         |
|   +---------------------------------------------------------------+    |
|   |                     API Layer (routes.rs)                      |    |
|   |  /api/logs  /api/sources  /api/analytics  /api/summarize       |    |
|   |  /api/insights  /api/health  /api/config  /api/containers      |    |
|   |  /api/queries  /api/query-shapes  /api/query-explain           |    |
|   |  /api/perf  /api/ai-usage  /api/ai-model  /api/ai-key         |    |
|   |  /api/ai-toggle  /api/container-health  /api/patterns/breakdown|    |
|   +------+------------------------------------------+--------------+    |
|          |                                          |                   |
|   +------+------------------------------------------+-------------+    |
|   |                    Shared State                                |    |
|   |   MongoDB           Arc<RwLock<DashboardState>>                |    |
|   |  +--------------+  +-----------------------------+             |    |
|   |  | log_entries  |  | sources: HashMap<SourceInfo> |             |    |
|   |  +--------------+  | latest_analytics: HashMap    |             |    |
|   |  | analytics_   |  | total_logs: u64              |             |    |
|   |  |   snapshots  |  +-----------------------------+             |    |
|   |  +--------------+                                              |    |
|   |  | summaries    |  SharedPerfMetrics                           |    |
|   |  +--------------+  +-----------------------------+             |    |
|   |                     | operation timings & counts  |             |    |
|   |                     +-----------------------------+             |    |
|   |                                                                |    |
|   |                     SharedApiUsage                             |    |
|   |                     +-----------------------------+             |    |
|   |                     | tokens, cost, model, keys   |             |    |
|   |                     | persistent: api_usage.json  |             |    |
|   |                     +-----------------------------+             |    |
|   +----------------------------------------------------------------+    |
|                                                                         |
|   +-------------------- Background Workers ------------------------+   |
|   |                                                                 |   |
|   |  +-------------+  +-----------------+  +------------------+    |   |
|   |  |   File      |  |    Docker       |  |    Analytics     |    |   |
|   |  |  Collector  |  |   Collector     |  |     Worker       |    |   |
|   |  | (2s poll)   |  | (5s reconcile)  |  |  (10s compute)   |    |   |
|   |  +------+------+  +--------+--------+  +--------+---------+    |   |
|   |         |                  |                     |              |   |
|   |         +--------+---------+                     |              |   |
|   |                  |                               |              |   |
|   |          ingest_entries()               compute_analytics()     |   |
|   |           |         |                    |         |            |   |
|   |           v         v                    v         v            |   |
|   |       MongoDB   WebSocket            MongoDB   WebSocket       |   |
|   |       INSERT    Broadcast            INSERT    Broadcast       |   |
|   |                                                                 |   |
|   |  +-----------------+  +------------------+                      |   |
|   |  |  Retention      |  |  Metrics         |                      |   |
|   |  |  Cleanup (1h)   |  |  Broadcast (10s) |                      |   |
|   |  +-----------------+  +------------------+                      |   |
|   +-----------------------------------------------------------------+   |
+-------------------------------------------------------------------------+

     ^                              ^
     |                              |
+----+----+                  +------+------+
| Log     |                  |   Docker    |
| Files   |                  |  Containers |
| (.log,  |                  |  (stdout/   |
|  .txt,  |                  |   stderr)   |
|  .json, |                  |             |
|  .out)  |                  |             |
+---------+                  +-------------+
```

## Module Structure

The codebase is organized into seven modules, each with a single responsibility:

```
src/
+-- main.rs              --- Server bootstrap, 5 background workers
+-- lib.rs               --- Module root
+-- config.rs            --- CLI + env configuration (clap)
+-- models.rs            --- All data types + API usage tracking
+-- error.rs             --- Error enum with HTTP status mapping
|
+-- db/
|   +-- mod.rs           --- MongoDB init, index creation
|   +-- queries.rs       --- 12+ query functions (CRUD + aggregations)
|
+-- collector/
|   +-- mod.rs           --- File-based collection, shared ingestion
|   +-- parser.rs        --- Multi-format log line parser
|   +-- docker.rs        --- Docker container auto-detection + streaming
|
+-- analyzer/
|   +-- mod.rs           --- Background analytics computation
|   +-- patterns.rs      --- Error pattern normalization + grouping
|   +-- anomaly.rs       --- Statistical anomaly detection
|   +-- insights.rs      --- Proactive insight generation
|   +-- query_detector.rs--- MongoDB query detection from logs
|   +-- query_shape.rs   --- Query shape normalization for grouping
|
+-- summarizer/
|   +-- mod.rs           --- Summary orchestration + smart model routing
|   +-- claude.rs        --- Claude API integration with usage tracking
|   +-- narrative.rs     --- Rule-based narrative generator
|
+-- api/
|   +-- mod.rs           --- Module root
|   +-- routes.rs        --- 20+ REST endpoint handlers
|   +-- websocket.rs     --- WebSocket handler and broadcast
|
+-- frontend/
|   +-- mod.rs           --- Embedded HTML serving
|   +-- shell_head.html  --- HTML head
|   +-- shell_mid.html   --- HTML body structure + AI modal
|   +-- shell_foot.html  --- HTML close
|   +-- styles/          --- 13 CSS modules
|   +-- js/              --- 14 JS modules
|
+-- build.rs             --- Assembles frontend into single HTML
```

## Data Flow

### 1. Log Ingestion Pipeline

```
Log Source           Collector              Parser             Ingest          Storage
---------           ---------              ------             ------          -------
File (.log)    -->  File Collector    -->  parse_log_line() -->              --> MongoDB
                    (tail + poll)           | JSON?                             log_entries
                                           | ISO timestamp?    ingest_entries()
Docker stdout  -->  Docker Collector  -->  | Bracketed level?   |
                    (bollard stream)        | Plain text?        +---> DashboardState
                                           v                   |    (source counts)
                                     ParsedLine {              |
                                       timestamp,              +---> WebSocket
                                       level,                       Broadcast
                                       message,                     (NewLogs)
                                     }
```

**File Collector** (`collector/mod.rs`):
- Polls the `LOG_DIR` directory every 2 seconds
- Tracks per-file read positions in a `FileTracker` HashMap
- Handles file rotation (truncation detection)
- Supports `.log`, `.txt`, `.json`, `.out` extensions
- Source name = filename without extension (e.g., `app-1.log` -> `app-1`)

**Docker Collector** (`collector/docker.rs`):
- Connects to Docker daemon via `bollard` crate (local socket auto-detection)
- Reconciliation loop every 5 seconds: lists running containers, starts/stops streaming tasks
- Per-container streaming via `docker.logs(follow=true)` with batched ingestion
- Batch flush: 50 entries or 500ms timeout, whichever comes first
- Source name = container name (stripped of `/` prefix), file_path = `docker://<name>`
- Graceful degradation: if Docker is unavailable, file-only collection continues

**Shared Ingestion** (`ingest_entries()`):
Both collectors converge on a shared ingestion function that:
1. Inserts log entries into MongoDB via `insert_log_entries()`
2. Updates the in-memory `DashboardState` (total counts, per-source counts)
3. Broadcasts `WsMessage::NewLogs` to all connected WebSocket clients

### 2. Analytics Pipeline

```
Analytics Worker (every N seconds)
        |
        v
+------------------+
| For each source: |
|                  |
| 1. Aggregate     |--> MongoDB aggregation pipeline
|    level counts  |    ($match source + window, $group by level)
|                  |
| 2. Compute rates |--> error_rate = errors / window_seconds
|    (errors/s,    |    log_rate = total / window_seconds
|     logs/s)      |
|                  |
| 3. Get top       |--> Fetch recent ERROR/WARN messages
|    patterns      |    Normalize (strip UUIDs, IPs, numbers)
|                  |    Group by normalized pattern, count
|                  |
| 4. Detect        |--> Compare current error_rate to 24h
|    anomalies     |    avg + 2*stddev (need >=6 data points)
|                  |
| 5. Build         |--> AnalyticsSnapshot
|    snapshot      |
+------------------+
        |
        +--> MongoDB (analytics_snapshots collection)
        +--> DashboardState (latest_analytics HashMap)
        +--> WebSocket Broadcast (AnalyticsUpdate)
```

**Pattern Normalization** (`patterns.rs`):
- UUIDs -> `<UUID>`
- IP addresses -> `<IP>`
- Hex values -> `<HEX>`
- Large numbers (3+ digits) -> `<N>`

**Anomaly Detection** (`anomaly.rs`):
- Statistical: current error rate > avg + 2*stddev (from 24h history)
- Also requires: rate > 2x average AND rate > 0.01/s
- Needs >=6 historical data points for meaningful comparison

### 3. Insights Pipeline

```
GET /api/insights
        |
        v
+--------------------------+
|  generate_insights()     |
|                          |
|  Reads DashboardState    |
|  latest_analytics        |
|                          |
|  Checks:                 |
|  1. Anomaly flags        |--> "critical" severity
|  2. Error rate > 20%     |--> "critical" severity
|  3. Error rate > 5%      |--> "warning" severity
|  4. Repeated patterns    |--> count >= 10: "warning"/"critical"
|     (>= 10 errors,      |    count >= 50: "critical"
|      >= 20 warnings)     |
|  5. Warn-heavy sources   |--> "info" severity
|     (>50 warns, <5 errs) |
|  6. Cross-source errors  |--> "critical" if >=2 sources
|                          |
|  If nothing: "All clear" |--> "info" severity
|                          |
|  Sort: critical first    |
|  Limit: top 8            |
+--------------------------+
        |
        v
  Vec<Insight> JSON response
```

### 4. Summarization Pipeline

```
POST /api/summarize { from, to, sources?, query?, model?, suppressed_patterns? }
        |
        v
+---------------------------+
|  summarize_window()       |
|                           |
|  1. Get effective API key |---> runtime key > env key > none
|     from ApiUsageTracker  |     (respects ai_enabled flag)
|                           |
|  2. Fetch log entries     |---> get_logs_for_window()
|     (chronological,       |    up to 200 entries
|      up to 200)           |
|                           |
|  3. Choose strategy:      |
|     +---------------+     |
|     | API key avail?|     |
|     +-------+-------+     |
|       yes   |   no        |
|       v     |   v         |
|    Smart    |  Local      |
|    Model    |  Narrative  |
|    Select   |  Generator  |
|       |     |   |         |
|       v     |   v         |
|    Claude   | (text,      |
|    API      |  refs)      |
|    call     |             |
|       |     |             |
|       v     |             |
|   (text,    |             |
|    usage)   |             |
|                           |
|  4. Record API usage      |---> SharedApiUsage (persistent)
|     (tokens, cost, model) |
|                           |
|  5. Build LogSummary      |
|     with references       |
|                           |
|  6. Store in MongoDB      |
|     (summaries)           |
+---------------------------+
```

**Smart Model Selection** (`models.rs`):
When smart mode is enabled (default), analyzes log complexity before calling Claude:
- **Simple** (< 30 entries, < 3 errors, 1 source, no stack traces) -> Haiku 4.5 (~3x cheaper)
- **Medium** (< 100 entries, < 10 errors, no stack traces) -> Sonnet 4 (baseline)
- **Complex** (everything else) -> User's selected model (full price)

**Client-Side Caching** (`app.js`):
- Summaries cached by key: `(sources, from, to, query)`
- Additive suppression reuses cache (just hides patterns client-side)
- Removing suppressions triggers refetch (needs more data from API)

**Local Narrative Generator** (`narrative.rs`):
- Produces 5-paragraph English prose without any external API
- Paragraph 1: Overview (counts, sources, time range)
- Paragraph 2: Chronological timeline (1-minute buckets, error/warning events)
- Paragraph 3: Error pattern analysis (repeated messages, first/last occurrence)
- Paragraph 4: Source-by-source breakdown (if multiple sources)
- Paragraph 5: Conclusion (current state, resolution assessment)
- Returns `LogReference` structs for frontend-navigable links to specific log entries

### 5. Query Detection Pipeline

```
Log Entry arrives
        |
        v
+---------------------------+
|  detect_query()           |
|                           |
|  Pattern matching for:    |
|  - MongoTemplate find     |
|  - MongoTemplate update   |
|  - MongoTemplate aggregate|
|  - MongoTemplate count    |
|                           |
|  Extracts:                |
|  - collection name        |
|  - query body             |
|  - operation type         |
|  - execution time (if any)|
+---------------------------+
        |
        v
+---------------------------+
|  normalize_query_shape()  |
|                           |
|  Replaces values with     |
|  placeholders for grouping|
|  similar queries together |
+---------------------------+
        |
        v
  Query analytics endpoints
  (shapes, per-collection, slow queries)
```

### 6. WebSocket Protocol

```
Client connects to /ws
        |
        v
Server sends: Connected { sources, total_logs, ai_available }
        |
        v
Server pushes (as new data arrives):
  +-- NewLogs { entries, timestamp }       --- from collector
  +-- AnalyticsUpdate { snapshots, ts }    --- from analyzer
  +-- SourceDiscovered { source, path }    --- from collector
  +-- MetricsUpdate { snapshot, ts }       --- from metrics worker (10s)
```

Clients are tracked as `Vec<UnboundedSender<String>>` behind an `Arc<RwLock>`. The broadcast function retains only senders that haven't been dropped (dead connections are automatically cleaned up).

### 7. API Key Flow

```
Startup: config.anthropic_api_key (from env) --> ApiUsageTracker.env_api_key
         |
Runtime: POST /api/ai-key { api_key } --> ApiUsageTracker.runtime_api_key
         POST /api/ai-toggle { enabled, smart_mode } --> flags
         |
         v
effective_api_key() resolution:
  1. ai_enabled == false? --> None (AI disabled)
  2. runtime_api_key set? --> Use runtime key (user-provided)
  3. env_api_key set?     --> Use env key (from ANTHROPIC_API_KEY)
  4. Neither?             --> None (local narrative only)
```

## Database Schema

### MongoDB Collections

**`log_entries`** -- Primary log storage
```
{
  _id: ObjectId,
  timestamp: Date,          // When the log event occurred
  level: String,            // "ERROR", "WARN", "INFO", "DEBUG", "TRACE", "FATAL"
  source: String,           // Service/file name
  message: String,          // Parsed message content
  raw_line: String,         // Original unparsed line
  file_path: String,        // File path or "docker://<name>"
  ingested_at: Date         // When we received it
}

Indexes:
  - { timestamp: -1 }           -- Recent-first queries
  - { level: 1 }                -- Level filtering
  - { source: 1 }               -- Source filtering
  - { message: "text" }         -- Full-text search
  - { ingested_at: 1 } TTL=30d  -- Automatic retention
```

**`analytics_snapshots`** -- Periodic analytics computations
```
{
  _id: ObjectId,
  window_start: Date,
  window_end: Date,
  source: String,
  error_count: Int64,
  warn_count: Int64,
  info_count: Int64,
  debug_count: Int64,
  total_count: Int64,
  error_rate: Double,       // errors/second
  log_rate: Double,         // total/second
  top_patterns: [{
    pattern: String,        // Normalized message
    count: Int64,
    level: String,
    example: String         // Original message example
  }],
  anomaly_detected: Boolean,
  computed_at: Date
}

Indexes:
  - { computed_at: -1 }                 -- Recent-first
  - { source: 1, computed_at: -1 }      -- Per-source history
```

**`summaries`** -- Generated narrative summaries
```
{
  _id: ObjectId,
  window_start: Date,
  window_end: Date,
  sources: [String],
  summary_text: String,
  log_count_analyzed: Int64,
  created_at: Date
}
```

## Frontend Architecture

The frontend is a single HTML file assembled at compile time by `build.rs`.

### Build Process

```
build.rs (compile time)
    |
    +-- Read shell_head.html          --- <html><head><style>
    +-- Read styles/*.css (13 files)  --- Concatenate CSS
    +-- Read shell_mid.html           --- </style></head><body>...<script>
    +-- Read js/*.js (14 files)       --- Concatenate JS
    +-- Read shell_foot.html          --- </script></body></html>
    |
    +-- Write $OUT_DIR/index.html     --- Single assembled file
```

At runtime, the assembled HTML is embedded via `include_str!` and served from memory -- no file system reads, no static file directory.

### JavaScript Module Pattern

Each JS file is an IIFE that returns a public API:

```javascript
var ModuleName = (function() {
  // Private state and functions
  var _state = {};

  function privateHelper() { ... }

  // Public API
  return {
    init: function() { ... },
    publicMethod: function() { ... },
  };
})();
```

**Module dependency order** (loaded in this sequence):
1. `state.js` -- Global state management + event pub/sub
2. `utils.js` -- HTML escaping, formatting, color generation
3. `websocket.js` -- WebSocket connection + reconnection
4. `search.js` -- Search execution, pagination, filter management
5. `logs.js` -- Log table rendering + summary display
6. `analytics.js` -- Analytics cards rendering + volume chart
7. `queries.js` -- Query detection display + explain plans
8. `stream.js` -- Live log stream with pause/resume
9. `panel.js` -- Detail panel + summarize button
10. `insights.js` -- Proactive insight cards + suppression
11. `perf.js` -- Performance metrics + AI usage display
12. `health.js` -- Bird Eye View: multi-series error/warning time series chart
13. `app.js` -- Application coordinator, AI settings modal, summary cache, themes
14. `init.js` -- DOMContentLoaded event wiring + config fetch

### CSS Architecture

CSS uses custom properties (CSS variables) defined in `variables.css`:
- Three themes: GitHub Dark (default), VS Dark, High Contrast
- Consistent spacing, colors, and font sizes across modules
- Each module scoped to its own CSS file
- 13 CSS files: variables, layout, topbar, search, logs, analytics, queries, stream, panel, insights, perf, health, settings

## Shared State Model

### DashboardState
The central in-memory cache shared across all workers and the API layer:

```rust
pub struct DashboardState {
    pub sources: HashMap<String, SourceInfo>,
    pub latest_analytics: HashMap<String, AnalyticsSnapshot>,
    pub total_logs: u64,
    pub last_updated: Option<DateTime<Utc>>,
}
```

Access pattern: `Arc<RwLock<DashboardState>>`
- Collectors **write** on each ingestion batch
- Analytics worker **writes** on each computation cycle
- API endpoints **read** for health, analytics, insights responses
- WebSocket handler **reads** for initial connected message

### ApiUsageTracker
Persistent API usage tracking across server restarts:

```rust
pub struct ApiUsageTracker {
    pub data: ApiUsageData,           // tokens, cost, history
    pub current_model: String,        // active Claude model
    pub runtime_api_key: Option<String>, // user-provided (in-memory only)
    pub ai_enabled: bool,             // master toggle
    pub env_key_configured: bool,     // from ANTHROPIC_API_KEY
    env_api_key: Option<String>,      // never exposed
    pub smart_mode: bool,             // auto-select cheapest model
    file_path: PathBuf,               // ~/.claude/api_usage.json
}
```

Access pattern: `Arc<RwLock<ApiUsageTracker>>` (`SharedApiUsage`)
- Summarize handler **reads** for effective API key and model
- Summarize handler **writes** to record usage after API calls
- AI settings endpoints **write** to update key/toggle/model
- AI usage endpoint **reads** for display

### PerformanceMetrics
Backend operation timing and counts:

```rust
pub struct PerformanceMetrics {
    pub collector_cycle_ms: Vec<f64>,
    pub mongo_insert_ms: Vec<f64>,
    pub api_latency_ms: Vec<f64>,
    pub ws_broadcast_ms: Vec<f64>,
    // ... counts and summaries
}
```

Access pattern: `Arc<RwLock<PerformanceMetrics>>` (`SharedPerfMetrics`)
- Collectors/API **write** timings
- Metrics broadcast worker **reads** snapshots every 10s
- Perf endpoint **reads** for on-demand queries

## Concurrency Model

The application spawns five background tokio tasks:

| Worker | Interval | Purpose |
|--------|----------|---------|
| File Collector | 2s poll | Tail log files, ingest new lines |
| Docker Collector | 5s reconcile | Discover containers, stream logs |
| Analytics Worker | 10s (configurable) | Compute per-source analytics |
| Retention Cleanup | 1h | Delete old log entries |
| Metrics Broadcast | 10s | Push performance metrics via WebSocket |

Each Docker container also gets its own spawned streaming task, managed by the Docker collector's reconciliation loop. Tasks are aborted when containers stop or are filtered out.

## Error Handling

The `DlaError` enum maps to HTTP status codes:

| Variant | HTTP Status | Use |
|---------|------------|-----|
| `NotFound` | 404 | No logs in window, missing resource |
| `NotAvailable` | 404 | Feature not configured |
| `Config` / `Parse` | 400 | Invalid request parameters |
| `Api` | 400 | Bad API input |
| `Mongo` | 500 | Database errors |
| `Io` | 500 | File system errors |
| `Docker` | 500 | Docker daemon errors |
| `Anthropic` | 500 | Claude API errors |

All errors serialize to `{ "error": "...", "status": NNN }` JSON responses.

## Security

- **No secrets in API responses**: `SafeConfig` strips the API key before serialization
- **Runtime API keys**: Stored in-memory only, never written to disk. Masked display (first 8 + last 4 chars)
- **Container filter**: Runtime-mutable whitelist restricts which sources are collected
- **CORS**: Permissive by default (any origin) for local development; tighten for production
- **MongoDB**: No authentication in default config; production should use auth URI
- **TTL indexes**: Automatic data expiration prevents unbounded storage growth
- **Key hierarchy**: Runtime key > env key, with master enable/disable toggle
