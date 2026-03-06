# Features

A comprehensive catalog of Docker Log Analyzer capabilities.

## Log Collection

### File-Based Collection
- **Directory watching**: Continuously monitors `LOG_DIR` for log files (`.log`, `.txt`, `.json`, `.out`)
- **Tail-follow**: Tracks per-file read positions; only processes new content on each poll cycle
- **Log rotation handling**: Detects file truncation (rotation) and resets read position to 0
- **Source naming**: Filename without extension becomes the source name (e.g., `web-api.log` → `web-api`)
- **Container filter**: Optional whitelist filters which sources are collected

### Docker Container Collection
- **Auto-detection**: Connects to Docker daemon on startup; if unavailable, silently falls back to file-only mode
- **Container discovery**: Reconciliation loop every 5 seconds lists all running containers
- **Live streaming**: Per-container `docker.logs(follow=true)` via the bollard crate
- **Lifecycle management**: New containers picked up automatically; stopped containers cleaned up (task aborted)
- **Label filtering**: Optional `DOCKER_LABEL_FILTER` restricts collection to containers with a specific label
- **Custom Docker host**: `DOCKER_HOST` env var for OrbStack, Rancher Desktop, or remote Docker daemons
- **Batched ingestion**: 50-entry or 500ms flush, whichever comes first, to prevent MongoDB overload

### Multi-Format Log Parser
- **JSON logs**: `{"timestamp":"...","level":"INFO","message":"..."}` — supports `timestamp`/`time`/`ts`/`@timestamp` and `message`/`msg`/`log`/`text` field variants
- **ISO timestamp format**: `2024-01-15T14:30:00Z INFO Server started`
- **Bracketed levels**: `[ERROR] Connection refused`
- **Plain text inference**: Level inferred from keywords (`error`, `exception`, `failed` → ERROR; `warn` → WARN)
- **Timestamp parsing**: RFC 3339, ISO 8601 with/without timezone, space-separated date/time

## Dashboard Views

### Search View
- **Full-text search**: MongoDB text index powered search across log messages
- **Filter by level**: ERROR, WARN, INFO, DEBUG, TRACE dropdown
- **Filter by source**: Dynamic dropdown populated from discovered sources
- **Time range filter**: Last 1h, 6h, 24h, 7d, 30d, or all time
- **Pagination**: Configurable page size (default 50, max 200), prev/next navigation
- **Log detail panel**: Click any row to see full details in a resizable side panel
- **Filter chips**: Active filters displayed as removable chips

### Stream View
- **Real-time feed**: Live log entries as they arrive via WebSocket
- **Pause/resume**: Buffer entries while paused; flush on resume
- **Rate display**: Current logs/second rate indicator
- **Auto-scroll**: Follows latest entries; pauses when user scrolls up
- **Buffer count**: Shows number of buffered entries while paused

### Analytics View
- **Per-source cards**: Error count, warn count, info count, total count for each source
- **Error rate**: Errors per second for each source
- **Top error patterns**: Most frequently recurring error messages with occurrence counts
- **Per-source breakdown**: Detailed metrics table for each discovered source

## Proactive Insights

The Insights Bar surfaces actionable findings without any user input:

### Insight Types
| Type | Trigger | Severity |
|------|---------|----------|
| Anomaly detected | Error rate > avg + 2×stddev (24h baseline) | Critical |
| High error rate | Error percentage > 20% of total | Critical |
| Elevated errors | Error percentage > 5% of total | Warning |
| Repeated errors | Same error pattern ≥ 10 times | Warning/Critical |
| Warning cluster | Same warning pattern ≥ 20 times | Info |
| Warn-heavy source | > 50 warnings with < 5 errors | Info |
| Cross-service errors | ≥ 2 sources with > 5 errors simultaneously | Critical |
| All healthy | No issues detected across all sources | Info |

### Insight Actions
- **Explore**: Sets search filters (source, level, query) and executes search — one click to investigate
- **Summarize**: Generates a narrative summary for the insight's source and time window, displayed in a modal overlay with clickable log references

### Behavior
- Fetches on initial load (3s delay) and on every analytics update
- Periodic refresh every 60 seconds
- Sorted by severity (critical → warning → info)
- Limited to top 8 insights

## Narrative Summaries

### Rule-Based Generator (Default)
Works without any API key. Produces multi-paragraph English prose:

1. **Overview paragraph**: Time range, entry count, sources, level breakdown
2. **Chronological timeline**: Events grouped into 1-minute time buckets; describes errors and warning clusters as they occurred
3. **Error pattern analysis**: Repeated error messages with first/last occurrence times and counts
4. **Source-by-source breakdown**: Per-source error vs total counts (when multiple sources)
5. **Conclusion**: Current state assessment — errors still occurring, resolved, or all clear

### Claude AI Enhancement (Optional)
When `ANTHROPIC_API_KEY` is set, summaries use the Claude API for richer, more contextual analysis. The prompt instructs Claude to write in a post-incident-report style with cause-and-effect reasoning.

### Navigable References
Summaries include `LogReference` entries — clickable links in the frontend that navigate to a 2-minute search window around the referenced log event:
- Switches to Search view
- Sets time range to ±1 minute around the event timestamp
- Filters to the specific source

## Analytics Engine

### Pattern Normalization
Error messages are normalized for grouping:
- UUIDs → `<UUID>`
- IP addresses (with optional port) → `<IP>`
- Hex values → `<HEX>`
- Large numbers (3+ digits) → `<N>`

This means `Connection refused to 192.168.1.100:5432` and `Connection refused to 10.0.0.5:5432` group together under `Connection refused to <IP>`.

### Anomaly Detection
Statistical anomaly detection comparing current error rate to 24-hour historical baseline:
- Requires ≥ 6 historical data points
- Threshold: `max(avg + 2×stddev, avg × 2)`
- Minimum error rate threshold: 0.01/s (ignores noise)

### Background Computation
- Runs on configurable interval (default 10 seconds)
- Per-source: aggregates level counts, computes rates, finds patterns, checks anomalies
- Results stored in MongoDB (`analytics_snapshots`) and broadcast via WebSocket

## Real-Time Updates

### WebSocket Protocol
- Single endpoint: `/ws`
- Messages are tagged JSON with a `type` field
- Server pushes: `new_logs`, `analytics_update`, `source_discovered`, `connected`
- Auto-reconnection in the frontend with exponential backoff
- Dead connections cleaned up automatically on broadcast

### Log Rate Tracking
- Displayed in the top bar as logs/second
- Updated on each WebSocket message containing new logs

## Data Management

### Retention
- Configurable via `LOG_RETENTION_DAYS` (default 30 days)
- Application-level cleanup runs hourly, deleting entries older than threshold
- MongoDB TTL index (30 days) as a safety net
- Set to 0 to disable retention (keep all logs)

### Container Filter
- Runtime-mutable via `POST /api/containers`
- Applies to both file and Docker collectors
- Empty filter = allow all sources
- Can be pre-set via `CONTAINERS` env var (comma-separated)

## REST API

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/logs` | GET | Search logs with filters and pagination |
| `/api/sources` | GET | List discovered sources with counts |
| `/api/analytics` | GET | Latest analytics snapshots (one per source) |
| `/api/analytics/history` | GET | Analytics time series for sparklines |
| `/api/summarize` | POST | Generate narrative summary for a time window |
| `/api/insights` | GET | Proactive analysis suggestions |
| `/api/health` | GET | Health check (status, uptime, MongoDB) |
| `/api/config` | GET | Safe configuration (no secrets) |
| `/api/containers` | GET | Current container filter |
| `/api/containers` | POST | Update container filter at runtime |
| `/ws` | WebSocket | Real-time log stream + analytics updates |

## Frontend

### Single-File Deployment
- 10 CSS modules + 11 JS modules + 3 HTML shell files assembled by `build.rs` at compile time
- Embedded in the binary via `include_str!` — no static file serving needed
- Served from memory on any path not matching `/api/*` or `/ws`

### Dark Theme
- CSS custom properties for consistent theming
- Dark background with high-contrast text
- Color-coded log levels and severity badges

### Vanilla JavaScript
- No frameworks, no build tools, no npm
- Module pattern (IIFE) for encapsulation
- Event pub/sub system via `State.on()` / `State.emit()`
- XHR for API calls, native WebSocket for real-time updates
