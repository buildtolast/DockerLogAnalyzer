# TODO

## Future Enhancements

### WebSocket-driven Queries Tab
Replace GET polling on the Queries tab with WebSocket push updates for instant responsiveness:
- Add `QueryShapesUpdate` variant to `WsMessage` in the analytics worker
- Broadcast query shape aggregations alongside analytics snapshots every poll interval
- Frontend caches latest shapes in state, renders instantly on tab switch
- Keep REST endpoints as fallback for initial load
- Consider client-side subscription (`{"subscribe": "queries"}`) to avoid broadcasting when no one is on the Queries tab

### Dashboard Enhancements
- ~~Sparkline charts on analytics cards using analytics history data~~ (covered by Bird Eye View)
- ~~Timeline visualization showing error density across time windows~~ (covered by Bird Eye View)
- ~~Source health grid with green/yellow/red status indicators~~ (covered by Bird Eye View)
- Keyboard shortcuts (`/` focus search, arrow keys for navigation)
- Search history in localStorage with quick-access dropdown
- Export search results as CSV or JSON

### Advanced Filtering
- Regex search with `regex:pattern` syntax
- Multi-level filter (checkboxes instead of radio)
- Multi-source filter (select multiple sources)
- Saved filter combinations in localStorage
- Negative filters (e.g., `-source:healthcheck`)

### Alerting & Notifications
- Threshold-based alert rules
- Webhook notifications on alert trigger
- In-app toast notifications for critical insights
- Alert history with resolution tracking
- Mute/snooze per source

### Correlation & Context
- Log correlation via shared request/trace IDs
- Context window (N lines before/after a selected entry)
- Service dependency inference from cross-source error timing
- Session replay across services

### Performance & Scale
- Cursor-based pagination for large result sets
- WebSocket compression (gzip)
- Compound indexes for common query patterns
- Analytics archival to cold storage
- Configurable MongoDB connection pool
- Prometheus `/metrics` endpoint

### Multi-User & Deployment
- Basic auth or API key for dashboard access
- Read-only mode
- Stateless multi-instance with shared MongoDB
- Kubernetes pod log collection
- Helm chart
- ARM64 builds

### Advanced Analysis
- Auto-categorization of log entries (deployment, crash, performance, security)
- Trend analysis (gradual error rate increases over days/weeks)
- Root cause suggestion from pattern analysis
- Diff view comparing two time windows
- Custom user-defined dashboard layouts

## Technical Debt

- [ ] Replace XHR with fetch API in frontend JavaScript
- [ ] Add integration tests for Docker collector (mock or Docker-in-Docker)
- [ ] Add API endpoint tests with actix-web test harness
- [ ] Extract inline styles to CSS classes in insights.js and panel.js
- [ ] Add structured JSON logging to the server itself
- [ ] Consider OpenTelemetry integration for self-monitoring
- [ ] Add graceful shutdown (drain WebSocket connections, flush batches)
- [ ] Document MongoDB replica set support
- [ ] Add end-to-end tests for AI features (mock Claude API)
