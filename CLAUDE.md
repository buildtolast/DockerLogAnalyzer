# Docker Log Analyzer — Project Memory

## Project Overview
Real-time application log aggregation, analysis, and visualization dashboard. Rust/actix-web server with embedded single-file HTML frontend. Collects logs from files and Docker containers, streams entries in real-time via WebSocket, detects error patterns and anomalies, generates narrative summaries, and surfaces proactive insights — all with only MongoDB as an external dependency.

## Key Files — Source

### Core
- `src/main.rs` — actix-web server bootstrap, background worker spawning, routing
- `src/lib.rs` — Module root
- `src/config.rs` — CLI args (clap) + env vars, validation, `AppConfig`, `SafeConfig`
- `src/models.rs` — All data types: `LogEntry`, `LogLevel`, `AnalyticsSnapshot`, `PatternGroup`, `LogSummary`, `LogReference`, `Insight`, `DashboardState`, `WsMessage`, etc.
- `src/error.rs` — `DlaError` enum with actix ResponseError (HTTP status mapping)

### Database
- `src/db/mod.rs` — MongoDB init, index creation (5 indexes on log_entries, 2 on analytics_snapshots)
- `src/db/queries.rs` — 10 query functions: insert_log_entries, search_logs, get_sources, get_total_count, insert_analytics_snapshot, get_latest_analytics, get_analytics_history, insert_summary, delete_old_entries, get_logs_for_window

### Collection
- `src/collector/mod.rs` — File-based log collection (2s poll, FileTracker), shared `ingest_entries()` helper, `WsClients` and `SharedContainerFilter` type aliases
- `src/collector/parser.rs` — Multi-format log line parser (JSON, ISO timestamp, bracketed level, plain text inference)
- `src/collector/docker.rs` — Docker container auto-detection via bollard, reconciliation loop (5s), per-container streaming, batched ingestion (50/500ms)

### Analysis
- `src/analyzer/mod.rs` — Background analytics worker, `compute_analytics()` per source
- `src/analyzer/patterns.rs` — Error pattern normalization (UUID, IP, hex, number → placeholders) and grouping
- `src/analyzer/anomaly.rs` — Statistical anomaly detection (current vs 24h avg + 2×stddev)
- `src/analyzer/insights.rs` — Proactive insight generation from `DashboardState` (6 detection rules, sorted by severity, capped at 8)

### Summarization
- `src/summarizer/mod.rs` — Summary orchestration: Claude API if key set, otherwise local narrative
- `src/summarizer/claude.rs` — Claude API integration (reqwest POST)
- `src/summarizer/narrative.rs` — Rule-based narrative generator: 5-paragraph English prose, `LogReference` entries for clickable navigation

### API
- `src/api/mod.rs` — Module root
- `src/api/routes.rs` — REST handlers: search_logs, get_sources, get_analytics, get_analytics_history, summarize, health_check, get_insights, get_config, get_containers, set_containers
- `src/api/websocket.rs` — WebSocket handler (actix-ws) + broadcast function

### Frontend
- `src/frontend/mod.rs` — `include_str!(concat!(env!("OUT_DIR"), "/index.html"))` compile-time embedding
- `src/frontend/shell_head.html` — HTML head
- `src/frontend/shell_mid.html` — HTML body structure (topbar, search bar, insights bar, views, panel, statusbar)
- `src/frontend/shell_foot.html` — HTML close
- `src/frontend/styles/` — 10 CSS modules: variables, layout, topbar, search, logs, analytics, stream, panel, insights, settings
- `src/frontend/js/` — 11 JS modules: state, utils, websocket, search, logs, analytics, stream, panel, insights, app, init

### Build
- `build.rs` — Assembles frontend from `src/frontend/{styles/*.css, js/*.js, shell_*.html}` → `$OUT_DIR/index.html`
- `Cargo.toml` — Rust 1.75+, key deps: actix-web 4, mongodb 3, bollard 0.18, chrono, clap 4, regex, tokio

### Deployment
- `run.sh` — Dev/demo/release/test runner script
- `docker-compose.yml` — Full stack deployment (MongoDB + app)

## Architecture
- **Server**: actix-web HTTP with embedded HTML frontend (`include_str!`)
- **Collectors**: Two background workers — file collector (2s poll) + Docker collector (5s reconcile, per-container streaming tasks)
- **Shared ingestion**: Both collectors call `ingest_entries()` → MongoDB insert + DashboardState update + WebSocket broadcast
- **Analytics**: Background worker computes per-source metrics every N seconds (aggregation pipeline)
- **Insights**: On-demand analysis of DashboardState (anomalies, error rates, patterns, cross-service correlation)
- **Summarization**: Local narrative generator (default) or Claude API (when key set)
- **Real-time**: WebSocket broadcast channel for live updates to all browsers
- **Shared state**: `Arc<RwLock<DashboardState>>` for in-memory cache
- **Frontend**: Modular source files (10 CSS + 11 JS + 3 HTML shell) assembled by `build.rs` at compile time. Vanilla JS, dark theme, event pub/sub

## Config (CLI/Env)
`LOG_DIR`, `MONGODB_URI`, `MONGODB_DATABASE`, `POLL_INTERVAL_SECS`, `LOG_RETENTION_DAYS`, `SERVER_HOST`, `SERVER_PORT`, `RUST_LOG`, `CONTAINERS`, `DOCKER_LABEL_FILTER`, `DOCKER_HOST`, `ANTHROPIC_API_KEY`

## Build & Test
- `cargo build` / `cargo run` — Dev build + run
- `cargo test --lib` — 26 unit tests
- `./run.sh --demo` — Demo mode with sample data
- `./run.sh --full` — Docker Compose full stack
- Frontend changes require `cargo build` (build.rs reassembles HTML)

## Important Patterns
- Frontend assembled by `build.rs` from modular files → single `$OUT_DIR/index.html`. Adding new CSS/JS files requires updating `build.rs` file lists
- BSON date handling: Use `bson::DateTime::from_chrono()` for writes, `.to_chrono()` for reads — never pass chrono DateTime directly to MongoDB
- i32/i64 flexibility in queries: Always try `get_i64()` first, fall back to `get_i32().map(|v| v as i64)` for MongoDB compatibility
- Pattern normalization: UUIDs, IPs, hex, numbers replaced with placeholders for grouping
- Container filter: `HashSet<String>` behind `Arc<RwLock>`, empty = allow all, runtime-mutable via API
- Narrative generator: No API key needed — produces 5-paragraph English prose with LogReference navigation links
- Insights: Generated from in-memory DashboardState, not from MongoDB — fast, no queries needed
- WebSocket clients: `Vec<UnboundedSender>` behind `Arc<RwLock>`, dead connections cleaned on broadcast via `.retain()`
- JS module pattern: Each file is an IIFE returning a public API object, loaded in dependency order
- CSS custom properties in `variables.css` for consistent dark theming

## MongoDB Collections
- `log_entries` — Primary log storage (indexes: timestamp desc, level, source, message text, ingested_at TTL)
- `analytics_snapshots` — Periodic analytics (indexes: computed_at desc, source + computed_at compound)
- `summaries` — Generated narrative summaries

## Recent Work
- **Phase 1.4: Proactive Insights** — Insight generation, insights bar, explore/summarize actions
- **Phase 1.3: Narrative Summaries** — Rule-based narrative generator, Claude API integration, LogReference navigation
- **Phase 1.2: Analytics & Anomaly Detection** — Background analytics, pattern normalization, statistical anomaly detection
- **Phase 1.1: Docker Container Auto-Detection** — bollard integration, container reconciliation, per-container streaming
- **Phase 1.0: Core Foundation** — Server, file collection, parser, search, WebSocket, dashboard
