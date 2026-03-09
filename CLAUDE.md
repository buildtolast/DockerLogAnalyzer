# Docker Log Analyzer — Project Memory

## Project Overview
Real-time application log aggregation, analysis, and visualization dashboard. Rust/actix-web server with embedded single-file HTML frontend. Collects logs from files and Docker containers, streams entries in real-time via WebSocket, detects error patterns and anomalies, generates narrative summaries with AI-powered cost optimization, detects MongoDB queries from logs, and surfaces proactive insights — all with only MongoDB as an external dependency.

## Key Files — Source

### Core (5 files)
- `src/main.rs` — actix-web server bootstrap, 5 background workers, route wiring, shared state setup
- `src/lib.rs` — Module root
- `src/config.rs` — CLI args (clap) + env vars, validation, `AppConfig`, `SafeConfig`, `APP_TITLE` support
- `src/models.rs` — All data types: `LogEntry`, `LogLevel`, `AnalyticsSnapshot`, `PatternGroup`, `LogSummary`, `LogReference`, `Insight`, `DashboardState`, `WsMessage`, `PerformanceMetrics`, `ApiUsageTracker`, `ApiKeyStatus`, query types
- `src/error.rs` — `DlaError` enum with actix ResponseError (HTTP status mapping)

### Database (2 files)
- `src/db/mod.rs` — MongoDB init, index creation (5 indexes on log_entries, 2 on analytics_snapshots)
- `src/db/queries.rs` — 12+ query functions: insert_log_entries, search_logs, get_sources, get_total_count, insert_analytics_snapshot, get_latest_analytics, get_analytics_history, insert_summary, delete_old_entries, get_logs_for_window, detected queries, explain plans

### Collection (3 files)
- `src/collector/mod.rs` — File-based log collection (2s poll, FileTracker), shared `ingest_entries()` helper, `WsClients` and `SharedContainerFilter` type aliases
- `src/collector/parser.rs` — Multi-format log line parser (JSON, ISO timestamp, bracketed level, plain text inference)
- `src/collector/docker.rs` — Docker container auto-detection via bollard, reconciliation loop (5s), per-container streaming, batched ingestion (50/500ms)

### Analysis (6 files)
- `src/analyzer/mod.rs` — Background analytics worker, `compute_analytics()` per source
- `src/analyzer/patterns.rs` — Error pattern normalization (UUID, IP, hex, number -> placeholders) and grouping
- `src/analyzer/anomaly.rs` — Statistical anomaly detection (current vs 24h avg + 2*stddev)
- `src/analyzer/insights.rs` — Proactive insight generation from `DashboardState` (6 detection rules, sorted by severity, capped at 8)
- `src/analyzer/query_detector.rs` — MongoDB query detection from log lines (MongoTemplate find/update/aggregate/count)
- `src/analyzer/query_shape.rs` — Query shape normalization for grouping similar queries

### Summarization (3 files)
- `src/summarizer/mod.rs` — Summary orchestration: Claude API if key set, otherwise local narrative; smart model routing based on log complexity
- `src/summarizer/claude.rs` — Claude API integration (reqwest POST), returns `ClaudeResult` with usage metrics and model info
- `src/summarizer/narrative.rs` — Rule-based narrative generator: 5-paragraph English prose, `LogReference` entries for clickable navigation

### API (3 files)
- `src/api/mod.rs` — Module root
- `src/api/routes.rs` — 20+ REST handlers: search_logs, get_sources, get_analytics, get_analytics_history, summarize, health_check, get_insights, get_config, get_containers, set_containers, get_container_health, get_queries, get_query_analytics, get_query_shapes, run_explain, get_pattern_breakdown, get_perf, get_ai_usage, set_ai_model, set_ai_key, toggle_ai
- `src/api/websocket.rs` — WebSocket handler (actix-ws) + broadcast function, MetricsUpdate messages

### Frontend (28 files)
- `src/frontend/mod.rs` — `include_str!(concat!(env!("OUT_DIR"), "/index.html"))` compile-time embedding
- `src/frontend/shell_head.html` — HTML head
- `src/frontend/shell_mid.html` — HTML body structure (topbar, AI settings modal, search bar, insights bar, views, panel, statusbar)
- `src/frontend/shell_foot.html` — HTML close
- `src/frontend/styles/` — 13 CSS modules: variables, layout, topbar, search, logs, analytics, queries, stream, panel, insights, perf, health, settings
- `src/frontend/js/` — 14 JS modules: state, utils, websocket, search, logs, analytics, queries, stream, panel, insights, perf, health, app, init

### Build & Deploy
- `build.rs` — Assembles frontend from `src/frontend/{styles/*.css, js/*.js, shell_*.html}` -> `$OUT_DIR/index.html`
- `Cargo.toml` — Rust 1.75+, key deps: actix-web 4, mongodb 3, bollard 0.18, chrono, clap 4, regex, tokio, reqwest, serde
- `run.sh` — Dev/demo/release/test runner script
- `docker-compose.yml` — Full stack deployment (MongoDB + app)

## Architecture
- **Server**: actix-web HTTP with embedded HTML frontend (`include_str!`)
- **Collectors**: Two background workers — file collector (2s poll) + Docker collector (5s reconcile, per-container streaming tasks)
- **Shared ingestion**: Both collectors call `ingest_entries()` -> MongoDB insert + DashboardState update + WebSocket broadcast
- **Analytics**: Background worker computes per-source metrics every N seconds (aggregation pipeline)
- **Insights**: On-demand analysis of DashboardState (anomalies, error rates, patterns, cross-service correlation)
- **Summarization**: Local narrative generator (default) or Claude API (when key set), with smart model routing
- **Real-time**: WebSocket broadcast channel for live updates to all browsers
- **Shared state**: `Arc<RwLock<DashboardState>>` for in-memory cache, `SharedApiUsage` for API tracking
- **Performance tracking**: `SharedPerfMetrics` for backend operation metrics (collector cycle, MongoDB insert, API latency, WebSocket broadcast)
- **API usage tracking**: Persistent storage in `~/.claude/api_usage.json`, shared across sessions
- **Frontend**: Modular source files (13 CSS + 14 JS + 3 HTML shell) assembled by `build.rs` at compile time. Vanilla JS, 3 themes, event pub/sub

## Config (CLI/Env)
`LOG_DIR`, `MONGODB_URI`, `MONGODB_DATABASE`, `POLL_INTERVAL_SECS`, `LOG_RETENTION_DAYS`, `SERVER_HOST`, `SERVER_PORT`, `RUST_LOG`, `CONTAINERS`, `DOCKER_LABEL_FILTER`, `DOCKER_HOST`, `ANTHROPIC_API_KEY`, `ANTHROPIC_MODEL`, `APP_TITLE`, `APP_MONGO_URI`, `APP_MONGO_DATABASE`

## Build & Test
- `cargo build` / `cargo run` — Dev build + run
- `cargo test --lib` — 100 unit tests
- `./run.sh --demo` — Demo mode with sample data
- `./run.sh --full` — Docker Compose full stack
- `./run.sh --test` — Run tests
- `./run.sh --release` — Production release build
- Frontend changes require `cargo build` (build.rs reassembles HTML)

## Important Patterns
- **Frontend assembly**: `build.rs` assembles from modular files -> single `$OUT_DIR/index.html`. Adding new CSS/JS files requires updating `build.rs` file lists
- **BSON date handling**: Use `bson::DateTime::from_chrono()` for writes, `.to_chrono()` for reads — never pass chrono DateTime directly to MongoDB
- **i32/i64 flexibility**: Always try `get_i64()` first, fall back to `get_i32().map(|v| v as i64)` for MongoDB compatibility
- **Pattern normalization**: UUIDs, IPs, hex, numbers replaced with placeholders for grouping
- **Container filter**: `HashSet<String>` behind `Arc<RwLock>`, empty = allow all, runtime-mutable via API
- **Narrative generator**: No API key needed — produces 5-paragraph English prose with LogReference navigation links
- **Insights**: Generated from in-memory DashboardState, not from MongoDB — fast, no queries needed
- **WebSocket clients**: `Vec<UnboundedSender>` behind `Arc<RwLock>`, dead connections cleaned on broadcast via `.retain()`
- **JS module pattern**: Each file is an IIFE returning a public API object, loaded in dependency order
- **CSS custom properties**: Defined in `variables.css` for consistent theming across 3 themes
- **API key hierarchy**: runtime_api_key (in-memory, user-provided) > env_api_key (from ANTHROPIC_API_KEY) > none
- **Smart model routing**: Analyzes log complexity (entry count, error count, source count, stack traces) to auto-select cheapest adequate model
- **Summary caching**: Client-side cache keyed on (sources, from, to, query). Additive suppressions reuse cache; removing suppressions triggers refetch
- **Persistent API usage**: `~/.claude/api_usage.json` tracks requests, tokens, cost across server restarts
- **Performance metrics**: `SharedPerfMetrics` behind `Arc<RwLock>`, tracks operation timings and counts, broadcast every 10s via WebSocket
- **Theme cycling**: 3 themes (GitHub Dark, VS Dark, High Contrast) cycled via sun icon, persisted in localStorage

## MongoDB Collections
- `log_entries` — Primary log storage (indexes: timestamp desc, level, source, message text, ingested_at TTL)
- `analytics_snapshots` — Periodic analytics (indexes: computed_at desc, source + computed_at compound)
- `summaries` — Generated narrative summaries

## API Endpoints (20+)
| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/logs` | GET | Search logs with filters and pagination |
| `/api/sources` | GET | List discovered sources with counts |
| `/api/analytics` | GET | Latest analytics snapshots (one per source) |
| `/api/analytics/history` | GET | Analytics time series |
| `/api/summarize` | POST | Generate narrative summary |
| `/api/insights` | GET | Proactive analysis suggestions |
| `/api/health` | GET | Health check (status, uptime, MongoDB) |
| `/api/config` | GET | Safe configuration (no secrets) |
| `/api/containers` | GET/POST | Container filter management |
| `/api/container-health` | GET | Container health (restart count, uptime) |
| `/api/queries` | GET | Detected MongoDB queries |
| `/api/query-analytics` | GET | Aggregated query statistics |
| `/api/query-shapes` | GET | Query shape analytics |
| `/api/query-explain` | POST | Run explain plan |
| `/api/patterns/breakdown` | GET | Pattern sub-grouping |
| `/api/perf` | GET | Performance metrics |
| `/api/ai-usage` | GET | AI API usage metrics |
| `/api/ai-model` | POST | Change active Claude model |
| `/api/ai-key` | POST | Set/clear runtime API key |
| `/api/ai-toggle` | POST | Enable/disable AI or smart mode |
| `/ws` | WebSocket | Real-time log stream + analytics + metrics |

## Recent Work
- **Phase 2.4: Bird Eye View** — Aggregated multi-series error/warning time series chart (new tab). Single SVG with all sources as colored lines (solid=errors, dashed=warnings), hover crosshair + tooltip, click drill-down to actual logs, time slider (15m–6h), auto-refresh, suppression-aware
- **Phase 2.3: Search & Filtering Improvements** — Fixed search to use `$regex` for exact substring matching (replaced `$text` OR semantics), added `regex_escape()` for safe user input, DB-level pattern filtering, source-level ingestion filtering
- **Phase 2.2: AI Settings & Cost Optimization** — AI settings modal, runtime API key management, smart cost optimization (auto-select cheapest model based on complexity), summary caching, enable/disable AI toggle
- **Phase 2.1: Observability & AI Usage** — Performance metrics dashboard, API usage tracking with persistent storage, topbar badges, model selection, container health monitoring
- **Phase 2.0: MongoDB Query Analysis** — Query detection from logs, query shape grouping, explain plan execution, queries tab with filters, operation type distribution
- **Phase 1.5: Data Management** — Log retention, TTL indexes, BSON fixes, i32/i64 compatibility
- **Phase 1.4: Proactive Insights** — Insight generation, insights bar, explore/summarize actions, suppression
- **Phase 1.3: Narrative Summaries** — Rule-based narrative generator, Claude API integration, LogReference navigation
- **Phase 1.2: Analytics & Anomaly Detection** — Background analytics, pattern normalization, statistical anomaly detection
- **Phase 1.1: Docker Container Auto-Detection** — bollard integration, container reconciliation, per-container streaming
- **Phase 1.0: Core Foundation** — Server, file collection, parser, search, WebSocket, dashboard

## Codebase Stats
- **23 Rust source files** (~6,500 lines)
- **13 CSS modules** + **14 JS modules** + **3 HTML shell files** (~8,000 lines frontend)
- **100 unit tests** covering: log parsing, pattern normalization, Docker log extraction, narrative generation, insight detection, keyword extraction, query detection, query shape normalization, explain plans, regex escaping, suppressed source extraction, source-level ingestion filtering
- **5 background workers**: file collector, Docker collector, analytics worker, retention cleanup, metrics broadcast
