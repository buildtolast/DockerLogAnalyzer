# Docker Log Analyzer

Real-time application log aggregation, analysis, and visualization dashboard. Built with Rust (actix-web) and an embedded single-file HTML frontend. Automatically discovers log sources from files and Docker containers, streams entries in real-time, detects error patterns and anomalies, generates narrative summaries with AI-powered cost optimization, and surfaces proactive insights — all without external dependencies beyond MongoDB.

## Quick Start

```bash
# Clone and run with demo data
git clone git@github.com:buildtolast/DockerLogAnalyzer.git
cd DockerLogAnalyzer
./run.sh --demo

# Open dashboard
open http://localhost:8080
```

The demo mode starts MongoDB in Docker, launches the app, and generates realistic sample logs from 5 simulated services.

## Prerequisites

- **Rust 1.75+** — `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`
- **MongoDB 6+** — via Docker or local install
- **Docker** (optional) — for container log collection and docker-compose

## Installation

```bash
# Build from source
cargo build --release

# Run tests (100 unit tests)
cargo test --lib
```

## Running

### Option 1: Local with file-based logs

```bash
# Start MongoDB
docker run -d -p 27017:27017 --name mongo mongo:7

# Run the app (watches ./logs directory)
cargo run
```

### Option 2: Docker Compose (full stack)

```bash
./run.sh --full
```

### Option 3: Demo mode (sample data generation)

```bash
./run.sh --demo
```

### Option 4: Production release

```bash
./run.sh --release
```

## Configuration

All options can be set via CLI flags or environment variables:

| Variable | Default | Description |
|----------|---------|-------------|
| `LOG_DIR` | `./logs` | Directory to watch for log files (.log, .txt, .json, .out) |
| `MONGODB_URI` | `mongodb://localhost:27017` | MongoDB connection string |
| `MONGODB_DATABASE` | `docker_log_analyzer` | Database name |
| `POLL_INTERVAL_SECS` | `10` | Analytics computation interval |
| `LOG_RETENTION_DAYS` | `30` | Auto-delete logs older than this (0 = keep all) |
| `SERVER_HOST` | `0.0.0.0` | HTTP server bind address |
| `SERVER_PORT` | `8080` | HTTP server port |
| `RUST_LOG` | `info` | Log level (trace/debug/info/warn/error) |
| `CONTAINERS` | *(empty)* | Comma-separated container name filter |
| `DOCKER_LABEL_FILTER` | *(empty)* | Docker label filter (e.g., `app=myservice`) |
| `DOCKER_HOST` | *(auto)* | Docker daemon URI override |
| `ANTHROPIC_API_KEY` | *(empty)* | Optional — enables AI-powered summaries via Claude |
| `ANTHROPIC_MODEL` | `claude-sonnet-4-20250514` | Claude model for AI summaries |
| `APP_TITLE` | `Docker Log Analyzer` | Custom application title displayed in the header |
| `APP_MONGO_URI` | *(empty)* | Application MongoDB URI (for explain plans) |
| `APP_MONGO_DATABASE` | *(empty)* | Application MongoDB database name (for explain plans) |

## Log Source Discovery

### File-based collection

Place log files in the `LOG_DIR` directory. The collector watches for `.log`, `.txt`, `.json`, and `.out` files and tails them continuously. The filename (without extension) becomes the source name.

### Docker container collection

When a Docker daemon is available, the app automatically discovers all running containers and streams their stdout/stderr logs. No configuration needed — it just works. Container names become source names.

- **Auto-detection**: Tries to connect on startup; if Docker isn't available, file-only mode continues
- **Container lifecycle**: New containers are picked up within 5 seconds; stopped containers are cleaned up automatically
- **OrbStack / Rancher Desktop**: Set `DOCKER_HOST` to the socket path if not using the default

### Log format support

The parser handles multiple formats automatically:

- **JSON logs**: `{"timestamp": "...", "level": "INFO", "message": "..."}`
- **ISO timestamps**: `2024-01-15T14:30:00Z INFO Server started`
- **Bracketed levels**: `[ERROR] Connection refused`
- **Plain text**: Level inferred from content keywords

## Dashboard Views

### Bird Eye View
Aggregated multi-series error/warning time series chart. All sources overlaid on a single SVG line chart — solid lines for errors, dashed lines for warnings, each in the source's unique color. Hover crosshair with tooltip showing per-source error/warning counts at that time. Click the chart or legend items to drill down into actual log entries in an in-tab detail pane. Time slider (15m–6h), auto-refresh every 30s, respects suppression and source exclusion rules.

### Search
Query logs with full-text search, filter by level/source/time filters, and paginate through results. Click any row to see full details in the side panel. Inline narrative summaries with adjustable time duration slider.

### Stream
Live real-time log feed with pause/resume. Buffers entries while paused and flushes on resume. Shows incoming log rate.

### Analytics
Per-source metrics including error/warn/info counts, error rates, and top recurring patterns. Log volume timeline chart with configurable range (1h/6h/24h/7d). Per-source breakdown tables and top error pattern analysis. Anomaly detection flags sources with unusual error activity compared to their 24-hour baseline.

### Queries
MongoDB query detection and analysis. Query shape grouping, per-collection breakdown, operation type distribution, slow query identification, and explain plan execution against application databases.

### Observability
Performance monitoring dashboard showing:
- Backend operation metrics (collector cycle, MongoDB insert, API latency, WebSocket broadcast)
- Frontend client-side metrics (XHR timing, render performance)
- API latency chart with time series visualization
- AI API usage tracking (model, requests, tokens, estimated cost)
- API call history (last 20 calls with timestamps, model, token counts)

### Insights Bar
Proactive analysis that surfaces actionable findings without user input:
- Error spikes and anomalies across services
- Repeated error patterns with occurrence counts
- Cross-service correlation (shared dependency failures)
- Warning clusters that may indicate developing issues

Each insight has **Explore** (sets search filters) and **Summarize** (generates narrative) actions. Insights can be suppressed/restored with grouped source badges.

## AI Features

### Narrative Summaries

Click "Summarize" on any log entry or insight card to generate a chronological English narrative of what happened. **Works without an API key** using the built-in rule-based narrative generator. If `ANTHROPIC_API_KEY` is set, summaries are enhanced with Claude AI for richer analysis.

Summaries include clickable **"Jump to related logs"** references that navigate directly to the matching time window in the Search view. A duration slider (5min to 6hr) controls the summary time window.

### AI Settings Modal

Click the lock icon in the topbar to access AI settings:

- **Enable/Disable AI**: Toggle AI-powered summaries on or off
- **API Key Management**: Provide your own Anthropic API key at runtime (stored in-memory only, never written to disk). Falls back to env var key when cleared
- **Key Status**: Shows whether the key is from environment, user-provided, or missing, with masked display
- **Model Selection**: Choose between Haiku 4.5, Sonnet 4, Sonnet 4.5, and Opus 4 with per-MTok pricing displayed

### Smart Cost Optimization

Enabled by default. Automatically selects the cheapest adequate model based on log complexity:

| Complexity | Criteria | Model | Cost Saving |
|-----------|----------|-------|-------------|
| Simple | < 30 entries, < 3 errors, 1 source, no stack traces | Haiku 4.5 | ~3x cheaper |
| Medium | < 100 entries, < 10 errors, no stack traces | Sonnet 4 | Baseline |
| Complex | Everything else | User's selected model | Full price |

Can be disabled in the AI Settings modal to always use the selected model.

### Summary Caching

Client-side caching of generated summaries. When suppressed patterns are only added (more suppression), cached summaries are reused instead of making a new API call. Only when patterns are un-suppressed (needing more data) does it fetch fresh from the API.

### Persistent Usage Tracking

API usage is tracked persistently in `~/.claude/api_usage.json`:
- Shared across all applications using the same home directory
- Survives server restarts
- Tracks total requests, input/output tokens, estimated cost
- Stores history of last 500 API calls
- Displayed in the topbar badge and Observability tab

## API Reference

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/logs` | GET | Search logs (`?q=&level=&source=&from=&to=&page=&limit=`) |
| `/api/sources` | GET | List discovered sources with counts |
| `/api/analytics` | GET | Latest analytics snapshots (one per source) |
| `/api/analytics/history` | GET | Analytics history (`?source=&hours=`) |
| `/api/summarize` | POST | Generate narrative summary (`{from, to, sources?, query?, model?, suppressed_patterns?}`) |
| `/api/insights` | GET | Proactive analysis suggestions |
| `/api/health` | GET | Health check (status, version, uptime, MongoDB) |
| `/api/config` | GET | Safe configuration (no secrets) |
| `/api/containers` | GET | Current container filter |
| `/api/containers` | POST | Update container filter (`{containers: [...]}`) |
| `/api/container-health` | GET | Container health (restart count, uptime, status) |
| `/api/queries` | GET | Detected MongoDB queries with filters |
| `/api/query-analytics` | GET | Aggregated query statistics |
| `/api/query-shapes` | GET | Query shape analytics (grouped by structure) |
| `/api/query-explain` | POST | Run explain plan (`{collection_name, query_body, operation?}`) |
| `/api/patterns/breakdown` | GET | Pattern sub-grouping breakdown |
| `/api/perf` | GET | Performance metrics snapshot |
| `/api/ai-usage` | GET | AI API usage metrics (persistent) |
| `/api/ai-model` | POST | Change active Claude model (`{model}`) |
| `/api/ai-key` | POST | Set/clear runtime API key (`{api_key}`) |
| `/api/ai-toggle` | POST | Enable/disable AI or smart mode (`{enabled?, smart_mode?}`) |
| `/ws` | WebSocket | Real-time log stream + analytics + metrics updates |

## Project Structure

```
src/
  main.rs              Server bootstrap, background workers, route wiring
  lib.rs               Module root
  config.rs            CLI args + env vars (clap), AppConfig, SafeConfig
  models.rs            All data types, API usage tracking, performance metrics
  error.rs             Error enum with HTTP status mapping
  db/
    mod.rs             MongoDB init, index creation
    queries.rs         Query functions (search, aggregate, insert, explain)
  collector/
    mod.rs             File-based log collection, shared ingestion
    parser.rs          Multi-format log line parser
    docker.rs          Docker container auto-detection and streaming
  analyzer/
    mod.rs             Background analytics worker
    patterns.rs        Error pattern grouping and normalization
    anomaly.rs         Statistical anomaly detection
    insights.rs        Proactive insight generation
    query_detector.rs  MongoDB query detection from log lines
    query_shape.rs     Query shape normalization for grouping
  summarizer/
    mod.rs             Summary orchestration (Claude or local), smart model routing
    claude.rs          Claude API integration with usage parsing
    narrative.rs       Rule-based narrative generator
  api/
    mod.rs             Module root
    routes.rs          REST endpoint handlers (20+ endpoints)
    websocket.rs       WebSocket handler and broadcast
  frontend/
    mod.rs             Embedded HTML serving
    shell_head.html    HTML head
    shell_mid.html     HTML body structure (topbar, views, modal, statusbar)
    shell_foot.html    HTML close
    styles/            13 CSS modules
    js/                14 JS modules
build.rs               Assembles frontend into single HTML at compile time
run.sh                 Dev/demo/release runner script
docker-compose.yml     Full stack deployment
```

## Testing

```bash
# Run all unit tests (100 tests)
cargo test --lib

# Or via the runner
./run.sh --test
```

Tests cover: log parsing (5 formats), pattern normalization, Docker log extraction, narrative generation, insight detection, keyword extraction, query detection (MongoTemplate find/update/aggregate/count), query shape normalization, explain plan execution, regex escaping, suppressed source extraction, and source-level ingestion filtering.

## Themes

Three built-in themes, cycled via the sun icon in the topbar:
- **GitHub Dark** (default)
- **VS Dark**
- **High Contrast**

Theme preference is persisted in localStorage.

## License

MIT
