# Development Plan & Roadmap

## Completed Work

### Phase 1.0 — Core Foundation
- [x] Rust/actix-web HTTP server with embedded single-file HTML frontend
- [x] MongoDB integration with proper BSON date handling
- [x] File-based log collection with tail-follow and rotation handling
- [x] Multi-format log parser (JSON, ISO timestamp, bracketed level, plain text)
- [x] Full-text search with level/source/time filters and pagination
- [x] REST API (logs, sources, analytics, health, config)
- [x] WebSocket real-time log streaming
- [x] Dark-themed single-page dashboard (Search, Stream, Analytics views)
- [x] CLI + env var configuration via clap
- [x] Error handling with HTTP status code mapping

### Phase 1.1 — Docker Container Auto-Detection
- [x] bollard crate integration for Docker API access
- [x] Auto-detection: try Docker on startup, fall back to file-only silently
- [x] Container reconciliation loop (5s): discover new, clean up stopped
- [x] Per-container log streaming (follow + tail 100)
- [x] Batched ingestion (50 entries / 500ms)
- [x] Docker label filter (`DOCKER_LABEL_FILTER`)
- [x] Custom Docker host (`DOCKER_HOST`)
- [x] Runtime container filter API (`POST /api/containers`)

### Phase 1.2 — Analytics & Anomaly Detection
- [x] Background analytics worker (configurable interval)
- [x] Per-source level counts and rates
- [x] Error pattern normalization (UUIDs, IPs, hex, numbers -> placeholders)
- [x] Pattern grouping with occurrence counts
- [x] Statistical anomaly detection (vs 24h baseline)
- [x] Analytics broadcast via WebSocket
- [x] Analytics view in dashboard with log volume chart

### Phase 1.3 — Narrative Summaries
- [x] Rule-based narrative generator (works without API key)
- [x] 5-paragraph English prose output (overview, timeline, patterns, sources, conclusion)
- [x] LogReference structs for navigable links to specific log entries
- [x] Claude API integration (optional enhancement when API key is set)
- [x] Summarize endpoint accepts optional `query` parameter
- [x] Frontend: summarize button in detail panel, clickable log references

### Phase 1.4 — Proactive Insights
- [x] Insight generation from analytics state (6 detection rules)
- [x] Insights bar in dashboard (horizontal scrolling cards)
- [x] Explore action (sets search filters, executes search)
- [x] Summarize action (generates narrative, displays in overlay modal)
- [x] Severity-based sorting and color coding
- [x] Periodic refresh (60s) and event-driven updates
- [x] Insight suppression and restoration with grouped source badges
- [x] Duration slider (5min to 6hr) for summary time window

### Phase 1.5 — Data Management
- [x] Configurable log retention (`LOG_RETENTION_DAYS`)
- [x] Hourly retention cleanup worker
- [x] MongoDB TTL index safety net
- [x] BSON date handling bug fixes (proper DateTime conversions)
- [x] i32/i64 type mismatch fixes in analytics aggregation

### Phase 2.0 — MongoDB Query Analysis
- [x] MongoDB query detection from log lines (MongoTemplate patterns)
- [x] Query shape normalization for grouping similar queries
- [x] Per-collection breakdown with operation type distribution
- [x] Slow query identification
- [x] Explain plan execution against application databases (`APP_MONGO_URI`, `APP_MONGO_DATABASE`)
- [x] Queries tab with filters and interactive results
- [x] Pattern breakdown endpoint for sub-grouping analysis

### Phase 2.1 — Observability & Performance
- [x] Backend performance metrics (collector cycle, MongoDB insert, API latency, WebSocket broadcast)
- [x] Frontend client-side metrics (XHR timing, render performance)
- [x] API latency chart with time series visualization
- [x] Performance metrics broadcast via WebSocket (10s interval)
- [x] Observability tab in dashboard
- [x] Container health monitoring (restart count, uptime, status)
- [x] Configurable app title (`APP_TITLE` env var)

### Phase 2.2 — AI Features & Cost Optimization
- [x] Anthropic API usage tracking with persistent storage (`~/.claude/api_usage.json`)
- [x] Runtime model selection (Haiku 4.5, Sonnet 4, Sonnet 4.5, Opus 4) with per-MTok pricing
- [x] AI usage display in topbar badge and Observability tab
- [x] API call history (last 500 calls with timestamps, model, token counts)
- [x] AI Settings modal (lock icon in topbar)
- [x] Enable/disable AI toggle
- [x] Runtime API key management (in-memory only, never persisted)
- [x] Key status indicator (environment, user-provided, or missing)
- [x] Smart cost optimization — auto-select cheapest model based on log complexity
- [x] Client-side summary caching with suppression-aware invalidation
- [x] Three built-in themes (GitHub Dark, VS Dark, High Contrast) with localStorage persistence

### Phase 2.3 — Search & Filtering Improvements
- [x] Fixed search to use `$regex` for exact substring matching (replaced MongoDB `$text` OR semantics)
- [x] Added `regex_escape()` function for safe user input in MongoDB `$regex` queries
- [x] DB-level pattern filtering — exclude suppressed patterns from MongoDB aggregation
- [x] Source-level ingestion filtering — skip ingestion of fully-suppressed sources at collector level

### Phase 2.4 — Bird Eye View
- [x] New "Bird Eye View" tab — first tab in the navigation bar
- [x] Aggregated multi-series SVG line chart with all sources overlaid
- [x] Solid lines for errors, dashed lines for warnings, each in source-unique color (`Utils.sourceColor()`)
- [x] Hover crosshair + HTML tooltip showing per-source error/warning counts at the hovered time bucket
- [x] Click chart to drill down to nearest source's logs; click legend items for direct source drill-down
- [x] In-tab detail pane below chart showing actual error/warning log entries
- [x] Time slider (15m, 30m, 1h, 2h, 3h, 6h) with 400ms debounce
- [x] Auto-refresh every 30s while active, activate/deactivate lifecycle
- [x] Suppression-aware: respects source-level and pattern-level suppression
- [x] Source exclusion-aware: hidden sources filtered from chart
- [x] Responsive: re-renders on window resize
- [x] Auto-scaled Y-axis with grid lines and labels
- [x] New files: `health.css`, `health.js`; modified: `shell_mid.html`, `build.rs`, `app.js`

---

## Planned Work

### Phase 3.0 — Dashboard Enhancements
- [ ] **Keyboard shortcuts**: `/` to focus search, `Esc` to close panel, arrow keys for navigation
- [ ] **Search history**: Recent searches stored in localStorage with quick-access dropdown
- [ ] **Export**: Download search results as CSV or JSON

### Phase 3.1 — Advanced Filtering
- [ ] **Regex search**: Allow `regex:pattern` syntax for power users
- [ ] **Multi-level filter**: Select multiple levels simultaneously (checkboxes instead of dropdown)
- [ ] **Multi-source filter**: Select multiple sources simultaneously
- [ ] **Saved filters**: Save and recall named filter combinations
- [ ] **Negative filters**: Exclude specific patterns (e.g., `-source:healthcheck`)

### Phase 3.2 — Alerting & Notifications
- [ ] **Alert rules**: Define threshold-based alert conditions (e.g., "error rate > 5/s for source X")
- [ ] **Webhook notifications**: POST to external URL when alerts trigger
- [ ] **In-app notifications**: Toast notifications for critical insights
- [ ] **Alert history**: Log of past alerts with timestamps and resolution status
- [ ] **Mute/snooze**: Temporarily silence alerts for specific sources

### Phase 3.3 — Correlation & Context
- [ ] **Log correlation**: Group related logs across services by shared request IDs or trace IDs
- [ ] **Context window**: Show N lines before/after a selected log entry from the same source
- [ ] **Dependency mapping**: Infer service dependencies from cross-source error timing
- [ ] **Session replay**: Reconstruct a request's journey across services

### Phase 3.4 — Performance & Scale
- [ ] **Cursor-based pagination**: Replace skip/limit for large result sets
- [ ] **WebSocket compression**: gzip messages for bandwidth reduction
- [ ] **Compound indexes**: Optimized indexes for common query patterns (source + level + timestamp)
- [ ] **Archival**: Move old analytics snapshots to cold storage
- [ ] **Connection pooling**: Configurable MongoDB connection pool size
- [ ] **Prometheus metrics**: `/metrics` endpoint for monitoring the monitor

### Phase 3.5 — Multi-User & Deployment
- [ ] **Authentication**: Basic auth or API key for dashboard access
- [ ] **Read-only mode**: Disable container filter changes and other mutations
- [ ] **Multi-instance**: Stateless API servers sharing the same MongoDB
- [ ] **Kubernetes support**: Kubernetes API client for pod log collection
- [ ] **Helm chart**: Kubernetes deployment template
- [ ] **ARM builds**: Cross-compilation for ARM64 (Raspberry Pi, AWS Graviton)

### Phase 4.0 — Advanced Analysis
- [ ] **Log classification**: Auto-categorize log entries (deployment, crash, performance, security)
- [ ] **Trend analysis**: Detect gradual increases in error rates over days/weeks
- [ ] **Root cause suggestion**: Use pattern analysis to suggest probable root causes
- [ ] **Diff view**: Compare log patterns between two time windows (e.g., before/after deploy)
- [ ] **Custom dashboards**: User-defined cards and layouts saved per-user

---

## Technical Debt

- [ ] Replace XHR with fetch API in frontend JavaScript
- [ ] Add integration tests for Docker collector (requires Docker-in-Docker or mock)
- [ ] Add API endpoint tests with actix-web test harness
- [ ] Frontend: extract inline styles to CSS classes in insights.js and panel.js
- [ ] Add structured logging (JSON log output) to the server itself
- [ ] Consider OpenTelemetry integration for self-monitoring
- [ ] Add graceful shutdown handling (drain WebSocket connections, flush pending batches)
- [ ] Document MongoDB replica set support and connection string options
- [ ] Add WebSocket-driven updates for Queries tab (replace polling)

## Contributing

1. Fork the repository
2. Create a feature branch: `git checkout -b feature/my-feature`
3. Run tests: `cargo test --lib`
4. Build and verify: `cargo build && cargo run`
5. Submit a pull request

## Design Principles

- **Zero external dependencies beyond MongoDB**: No Redis, no Kafka, no Elasticsearch. One database.
- **Works out of the box**: Auto-detection, sensible defaults, no mandatory configuration.
- **Single binary deployment**: Frontend embedded at compile time. Copy one file, run it.
- **Graceful degradation**: Docker unavailable? File-only mode. No API key? Local summaries. No logs? Empty state, not errors.
- **Real-time first**: WebSocket-driven updates. No polling from the frontend except for insights (60s interval).
- **Cost-conscious AI**: Smart model routing minimizes API costs without sacrificing quality. Client-side caching avoids redundant API calls.
- **Privacy-first**: Runtime API keys stored in-memory only, never written to disk. Safe config subset strips all secrets.
