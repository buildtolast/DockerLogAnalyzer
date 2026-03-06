# Architecture

This document describes the system architecture, data flow, and internal design of Docker Log Analyzer.

## High-Level Architecture

```
┌─────────────────────────────────────────────────────────────────────────┐
│                        Browser (Single-Page App)                       │
│   ┌──────────┐  ┌──────────┐  ┌───────────┐  ┌──────────┐  ┌───────┐ │
│   │  Search   │  │  Stream  │  │ Analytics │  │ Insights │  │ Panel │ │
│   └────┬─────┘  └────┬─────┘  └────┬──────┘  └────┬─────┘  └───┬───┘ │
│        │              │             │               │            │     │
│        └──────────────┼─────────────┼───────────────┼────────────┘     │
│                       │             │               │                  │
│               HTTP REST API     WebSocket         HTTP                 │
└───────────────────────┼─────────────┼───────────────┼──────────────────┘
                        │             │               │
┌───────────────────────┼─────────────┼───────────────┼──────────────────┐
│                     actix-web HTTP Server                              │
│                                                                        │
│   ┌──────────────────────────────────────────────────────────────┐     │
│   │                     API Layer (routes.rs)                     │     │
│   │  /api/logs  /api/sources  /api/analytics  /api/summarize     │     │
│   │  /api/insights  /api/health  /api/config  /api/containers    │     │
│   └──────────────┬──────────────────────────────────────────┬────┘     │
│                  │                                          │          │
│   ┌──────────────┼──────────────────────────────────────────┼────┐     │
│   │              ▼              Shared State                ▼    │     │
│   │   ┌────────────────┐  Arc<RwLock<DashboardState>>            │     │
│   │   │   MongoDB       │  ┌──────────────────────────────┐      │     │
│   │   │ ┌────────────┐ │  │  sources: HashMap<SourceInfo> │      │     │
│   │   │ │log_entries │ │  │  latest_analytics: HashMap    │      │     │
│   │   │ ├────────────┤ │  │  total_logs: u64              │      │     │
│   │   │ │analytics_  │ │  │  last_updated: DateTime       │      │     │
│   │   │ │ snapshots  │ │  └──────────────────────────────┘      │     │
│   │   │ ├────────────┤ │                                         │     │
│   │   │ │summaries   │ │                                         │     │
│   │   │ └────────────┘ │                                         │     │
│   │   └────────────────┘                                         │     │
│   └──────────────────────────────────────────────────────────────┘     │
│                                                                        │
│   ┌───────────────────── Background Workers ─────────────────────┐     │
│   │                                                               │     │
│   │  ┌─────────────┐  ┌─────────────────┐  ┌──────────────────┐ │     │
│   │  │   File       │  │    Docker        │  │    Analytics     │ │     │
│   │  │  Collector   │  │   Collector      │  │     Worker       │ │     │
│   │  │ (2s poll)    │  │ (5s reconcile)   │  │  (10s compute)   │ │     │
│   │  └──────┬───────┘  └───────┬──────────┘  └───────┬──────────┘ │     │
│   │         │                  │                     │            │     │
│   │         └──────┬───────────┘                     │            │     │
│   │                ▼                                 ▼            │     │
│   │        ingest_entries()                 compute_analytics()   │     │
│   │         │         │                      │         │          │     │
│   │         ▼         ▼                      ▼         ▼          │     │
│   │     MongoDB   WebSocket              MongoDB   WebSocket     │     │
│   │     INSERT    Broadcast              INSERT    Broadcast     │     │
│   │                                                               │     │
│   │  ┌─────────────────┐                                         │     │
│   │  │  Retention       │                                         │     │
│   │  │  Cleanup (1h)    │                                         │     │
│   │  └─────────────────┘                                         │     │
│   └───────────────────────────────────────────────────────────────┘     │
└────────────────────────────────────────────────────────────────────────┘

     ▲                              ▲
     │                              │
┌────┴────┐                  ┌──────┴──────┐
│ Log     │                  │   Docker    │
│ Files   │                  │  Containers │
│ (.log,  │                  │  (stdout/   │
│  .txt,  │                  │   stderr)   │
│  .json, │                  │             │
│  .out)  │                  │             │
└─────────┘                  └─────────────┘
```

## Module Structure

The codebase is organized into seven modules, each with a single responsibility:

```
src/
├── main.rs              ─── Server bootstrap, worker spawning
├── lib.rs               ─── Module root
├── config.rs            ─── CLI + env configuration (clap)
├── models.rs            ─── All data types
├── error.rs             ─── Error enum with HTTP status mapping
│
├── db/
│   ├── mod.rs           ─── MongoDB init, index creation
│   └── queries.rs       ─── 10 query functions (CRUD + aggregations)
│
├── collector/
│   ├── mod.rs           ─── File-based collection, shared ingestion
│   ├── parser.rs        ─── Multi-format log line parser
│   └── docker.rs        ─── Docker container auto-detection + streaming
│
├── analyzer/
│   ├── mod.rs           ─── Background analytics computation
│   ├── patterns.rs      ─── Error pattern normalization + grouping
│   ├── anomaly.rs       ─── Statistical anomaly detection
│   └── insights.rs      ─── Proactive insight generation
│
├── summarizer/
│   ├── mod.rs           ─── Summary orchestration (Claude or local)
│   ├── claude.rs        ─── Claude API integration
│   └── narrative.rs     ─── Rule-based narrative generator
│
├── api/
│   ├── mod.rs           ─── Module root
│   ├── routes.rs        ─── REST endpoint handlers
│   └── websocket.rs     ─── WebSocket handler and broadcast
│
├── frontend/
│   ├── mod.rs           ─── Embedded HTML serving
│   ├── shell_head.html  ─── HTML head
│   ├── shell_mid.html   ─── HTML body structure
│   ├── shell_foot.html  ─── HTML close
│   ├── styles/          ─── 10 CSS modules
│   └── js/              ─── 11 JS modules
│
└── build.rs             ─── Assembles frontend into single HTML
```

## Data Flow

### 1. Log Ingestion Pipeline

```
Log Source           Collector              Parser             Ingest          Storage
─────────           ─────────              ──────             ──────          ───────
File (.log)    ──▶  File Collector    ──▶  parse_log_line() ──▶              ──▶ MongoDB
                    (tail + poll)           │ JSON?                             log_entries
                                           │ ISO timestamp?    ingest_entries()
Docker stdout  ──▶  Docker Collector  ──▶  │ Bracketed level?   │
                    (bollard stream)        │ Plain text?        ├──▶ DashboardState
                                           ▼                   │    (source counts)
                                     ParsedLine {              │
                                       timestamp,              ├──▶ WebSocket
                                       level,                       Broadcast
                                       message,                     (NewLogs)
                                     }
```

**File Collector** (`collector/mod.rs`):
- Polls the `LOG_DIR` directory every 2 seconds
- Tracks per-file read positions in a `FileTracker` HashMap
- Handles file rotation (truncation detection)
- Supports `.log`, `.txt`, `.json`, `.out` extensions
- Source name = filename without extension (e.g., `app-1.log` → `app-1`)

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
        │
        ▼
┌──────────────────┐
│ For each source: │
│                  │
│ 1. Aggregate     │──▶ MongoDB aggregation pipeline
│    level counts  │    ($match source + window, $group by level)
│                  │
│ 2. Compute rates │──▶ error_rate = errors / window_seconds
│    (errors/s,    │    log_rate = total / window_seconds
│     logs/s)      │
│                  │
│ 3. Get top       │──▶ Fetch recent ERROR/WARN messages
│    patterns      │    Normalize (strip UUIDs, IPs, numbers)
│                  │    Group by normalized pattern, count
│                  │
│ 4. Detect        │──▶ Compare current error_rate to 24h
│    anomalies     │    avg + 2*stddev (need ≥6 data points)
│                  │
│ 5. Build         │──▶ AnalyticsSnapshot
│    snapshot      │
└──────────────────┘
        │
        ├──▶ MongoDB (analytics_snapshots collection)
        ├──▶ DashboardState (latest_analytics HashMap)
        └──▶ WebSocket Broadcast (AnalyticsUpdate)
```

**Pattern Normalization** (`patterns.rs`):
- UUIDs → `<UUID>`
- IP addresses → `<IP>`
- Hex values → `<HEX>`
- Large numbers (3+ digits) → `<N>`

**Anomaly Detection** (`anomaly.rs`):
- Statistical: current error rate > avg + 2×stddev (from 24h history)
- Also requires: rate > 2× average AND rate > 0.01/s
- Needs ≥6 historical data points for meaningful comparison

### 3. Insights Pipeline

```
GET /api/insights
        │
        ▼
┌──────────────────────────┐
│  generate_insights()     │
│                          │
│  Reads DashboardState    │
│  latest_analytics        │
│                          │
│  Checks:                 │
│  1. Anomaly flags        │──▶ "critical" severity
│  2. Error rate > 20%     │──▶ "critical" severity
│  3. Error rate > 5%      │──▶ "warning" severity
│  4. Repeated patterns    │──▶ count ≥ 10: "warning"/"critical"
│     (≥ 10 errors,        │    count ≥ 50: "critical"
│      ≥ 20 warnings)      │
│  5. Warn-heavy sources   │──▶ "info" severity
│     (>50 warns, <5 errs) │
│  6. Cross-source errors  │──▶ "critical" if ≥2 sources
│                          │
│  If nothing: "All clear" │──▶ "info" severity
│                          │
│  Sort: critical first    │
│  Limit: top 8            │
└──────────────────────────┘
        │
        ▼
  Vec<Insight> JSON response
```

### 4. Summarization Pipeline

```
POST /api/summarize { from, to, sources?, query? }
        │
        ▼
┌───────────────────────┐
│  summarize_window()   │
│                       │
│  1. Fetch log entries │──▶ get_logs_for_window()
│     (chronological,   │    up to 200 entries
│      up to 200)       │
│                       │
│  2. Choose strategy:  │
│     ┌─────────────┐   │
│     │ API key set? │   │
│     └──────┬──────┘   │
│       yes  │   no     │
│       ▼    │   ▼      │
│    Claude  │  Local   │
│    API     │  Narrative│
│    call    │  Generator│
│     │      │   │      │
│     ▼      │   ▼      │
│   (text,   │ (text,   │
│    [])     │  refs)   │
│            │          │
│  3. Build LogSummary  │
│     with references   │
│                       │
│  4. Store in MongoDB  │
│     (summaries)       │
└───────────────────────┘
```

**Local Narrative Generator** (`narrative.rs`):
- Produces 5-paragraph English prose without any external API
- Paragraph 1: Overview (counts, sources, time range)
- Paragraph 2: Chronological timeline (1-minute buckets, error/warning events)
- Paragraph 3: Error pattern analysis (repeated messages, first/last occurrence)
- Paragraph 4: Source-by-source breakdown (if multiple sources)
- Paragraph 5: Conclusion (current state, resolution assessment)
- Returns `LogReference` structs for frontend-navigable links to specific log entries

### 5. WebSocket Protocol

```
Client connects to /ws
        │
        ▼
Server sends: Connected { sources, total_logs, ai_available }
        │
        ▼
Server pushes (as new data arrives):
  ├── NewLogs { entries, timestamp }       ─── from collector
  ├── AnalyticsUpdate { snapshots, ts }    ─── from analyzer
  └── SourceDiscovered { source, path }    ─── from collector
```

Clients are tracked as `Vec<UnboundedSender<String>>` behind an `Arc<RwLock>`. The broadcast function retains only senders that haven't been dropped (dead connections are automatically cleaned up).

## Database Schema

### MongoDB Collections

**`log_entries`** — Primary log storage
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
  - { timestamp: -1 }           — Recent-first queries
  - { level: 1 }                — Level filtering
  - { source: 1 }               — Source filtering
  - { message: "text" }         — Full-text search
  - { ingested_at: 1 } TTL=30d  — Automatic retention
```

**`analytics_snapshots`** — Periodic analytics computations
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
  - { computed_at: -1 }                 — Recent-first
  - { source: 1, computed_at: -1 }      — Per-source history
```

**`summaries`** — Generated narrative summaries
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
    │
    ├── Read shell_head.html          ─── <html><head><style>
    ├── Read styles/*.css (10 files)  ─── Concatenate CSS
    ├── Read shell_mid.html           ─── </style></head><body>...<script>
    ├── Read js/*.js (11 files)       ─── Concatenate JS
    ├── Read shell_foot.html          ─── </script></body></html>
    │
    └── Write $OUT_DIR/index.html     ─── Single assembled file
```

At runtime, the assembled HTML is embedded via `include_str!` and served from memory — no file system reads, no static file directory.

### JavaScript Module Pattern

Each JS file is an IIFE that returns a public API:

```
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
1. `state.js` — Global state management + event pub/sub
2. `utils.js` — HTML escaping, formatting, color generation
3. `websocket.js` — WebSocket connection + reconnection
4. `search.js` — Search execution, pagination, filter management
5. `logs.js` — Log table rendering
6. `analytics.js` — Analytics cards rendering
7. `stream.js` — Live log stream with pause/resume
8. `panel.js` — Detail panel + summarize button
9. `insights.js` — Proactive insight cards
10. `app.js` — Application coordinator
11. `init.js` — DOMContentLoaded event wiring

### CSS Architecture

CSS uses custom properties (CSS variables) defined in `variables.css`:
- Dark theme by default
- Consistent spacing, colors, and font sizes across modules
- Each module scoped to its own CSS file

## Shared State Model

The `DashboardState` struct is the central in-memory cache shared across all workers and the API layer:

```rust
pub struct DashboardState {
    pub sources: HashMap<String, SourceInfo>,          // Known log sources
    pub latest_analytics: HashMap<String, AnalyticsSnapshot>,  // Latest per-source analytics
    pub total_logs: u64,                               // Running total
    pub last_updated: Option<DateTime<Utc>>,           // Last data arrival
}
```

Access pattern: `Arc<RwLock<DashboardState>>`
- Collectors **write** on each ingestion batch
- Analytics worker **writes** on each computation cycle
- API endpoints **read** for health, analytics, insights responses
- WebSocket handler **reads** for initial connected message

## Concurrency Model

The application spawns four background tokio tasks:

| Worker | Interval | Purpose |
|--------|----------|---------|
| File Collector | 2s poll | Tail log files, ingest new lines |
| Docker Collector | 5s reconcile | Discover containers, stream logs |
| Analytics Worker | 10s (configurable) | Compute per-source analytics |
| Retention Cleanup | 1h | Delete old log entries |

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
- **Container filter**: runtime-mutable whitelist restricts which sources are collected
- **CORS**: Permissive by default (any origin) for local development; tighten for production
- **MongoDB**: No authentication in default config; production should use auth URI
- **TTL indexes**: Automatic data expiration prevents unbounded storage growth
