# App Log Analysis

Real-time application log aggregation, analysis, and visualization dashboard. Built with Rust (actix-web) and an embedded single-file HTML frontend. Automatically discovers log sources from files and Docker containers, streams entries in real-time, detects error patterns and anomalies, and generates narrative summaries — all without external dependencies beyond MongoDB.

## Quick Start

```bash
# Clone and run with demo data
git clone git@github.com:buildtolast/ApplictionLogAnalyzer.git
cd ApplictionLogAnalyzer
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

# Run tests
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
| `MONGODB_DATABASE` | `app_log_analysis` | Database name |
| `POLL_INTERVAL_SECS` | `10` | Analytics computation interval |
| `LOG_RETENTION_DAYS` | `30` | Auto-delete logs older than this |
| `SERVER_HOST` | `0.0.0.0` | HTTP server bind address |
| `SERVER_PORT` | `8080` | HTTP server port |
| `RUST_LOG` | `info` | Log level (trace/debug/info/warn/error) |
| `CONTAINERS` | *(empty)* | Comma-separated container name filter |
| `DOCKER_LABEL_FILTER` | *(empty)* | Docker label filter (e.g., `app=myservice`) |
| `DOCKER_HOST` | *(auto)* | Docker daemon URI override |
| `ANTHROPIC_API_KEY` | *(empty)* | Optional — enables AI-powered summaries via Claude |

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

### Search
Query logs with full-text search, filter by level/source/time range, and paginate through results. Click any row to see full details in the side panel.

### Stream
Live real-time log feed with pause/resume. Buffers entries while paused and flushes on resume. Shows incoming log rate.

### Analytics
Per-source metrics including error/warn/info counts, error rates, and top recurring patterns. Anomaly detection flags sources with unusual error activity compared to their 24-hour baseline.

### Insights Bar
Proactive analysis that surfaces actionable findings without user input:
- Error spikes and anomalies across services
- Repeated error patterns with occurrence counts
- Cross-service correlation (shared dependency failures)
- Warning clusters that may indicate developing issues

Each insight has **Explore** (sets search filters) and **Summarize** (generates narrative) actions.

## Narrative Summaries

Click "Summarize" on any log entry or insight card to generate a chronological English narrative of what happened:

> *Between 14:00:00 and 14:05:00, 47 log entries matching "Connection" were recorded across web-api and auth-svc. Of these, 12 were errors, 5 were warnings, and 30 were informational.*
>
> *At 14:01, 3 repeated errors appeared in web-api: Connection refused to database. At 14:03, an error occurred in auth-svc: Token validation timeout...*

**Works without an API key** using the built-in rule-based narrative generator. If `ANTHROPIC_API_KEY` is set, summaries are enhanced with Claude AI for richer analysis.

Summaries include clickable **"Jump to related logs"** references that navigate directly to the matching time window in the Search view.

## API Reference

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/logs` | GET | Search logs (`?q=&level=&source=&from=&to=&page=&limit=`) |
| `/api/sources` | GET | List discovered sources with counts |
| `/api/analytics` | GET | Latest analytics snapshots (one per source) |
| `/api/analytics/history` | GET | Analytics history (`?source=&hours=`) |
| `/api/summarize` | POST | Generate narrative summary (body: `{from, to, sources?, query?}`) |
| `/api/insights` | GET | Proactive analysis suggestions |
| `/api/health` | GET | Health check (status, version, uptime, MongoDB) |
| `/api/config` | GET | Safe configuration (no secrets) |
| `/api/containers` | GET | Current container filter |
| `/api/containers` | POST | Update container filter (body: `{containers: [...]}`) |
| `/ws` | WebSocket | Real-time log stream + analytics updates |

## Project Structure

```
src/
  main.rs              Server bootstrap, background workers
  lib.rs               Module root
  config.rs            CLI args + env vars (clap)
  models.rs            All data types
  error.rs             Error enum with HTTP status mapping
  db/
    mod.rs             MongoDB init, indexes
    queries.rs         10 query functions
  collector/
    mod.rs             File-based log collection, shared ingestion
    parser.rs          Multi-format log line parser
    docker.rs          Docker container auto-detection and streaming
  analyzer/
    mod.rs             Background analytics worker
    patterns.rs        Error pattern grouping and normalization
    anomaly.rs         Statistical anomaly detection
    insights.rs        Proactive insight generation
  summarizer/
    mod.rs             Summary orchestration (Claude or local)
    claude.rs          Claude API integration
    narrative.rs       Rule-based narrative generator
  api/
    mod.rs             Module root
    routes.rs          REST endpoint handlers
    websocket.rs       WebSocket handler and broadcast
  frontend/
    mod.rs             Embedded HTML serving
    shell_head.html    HTML head
    shell_mid.html     HTML body structure
    shell_foot.html    HTML close
    styles/            10 CSS modules
    js/                11 JS modules
build.rs               Assembles frontend into single HTML at compile time
run.sh                 Dev/demo/release runner script
docker-compose.yml     Full stack deployment
```

## Testing

```bash
# Run all unit tests (26 tests)
cargo test --lib

# Or via the runner
./run.sh --test
```

Tests cover: log parsing (5 formats), pattern normalization, Docker log extraction, narrative generation, insight detection, and keyword extraction.

## License

MIT
