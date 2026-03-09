# Features

A comprehensive catalog of Docker Log Analyzer capabilities.

## Log Collection

### File-Based Collection
- **Directory watching**: Continuously monitors `LOG_DIR` for log files (`.log`, `.txt`, `.json`, `.out`)
- **Tail-follow**: Tracks per-file read positions; only processes new content on each poll cycle
- **Log rotation handling**: Detects file truncation (rotation) and resets read position to 0
- **Source naming**: Filename without extension becomes the source name (e.g., `web-api.log` -> `web-api`)
- **Container filter**: Optional whitelist filters which sources are collected

### Docker Container Collection
- **Auto-detection**: Connects to Docker daemon on startup; if unavailable, silently falls back to file-only mode
- **Container discovery**: Reconciliation loop every 5 seconds lists all running containers
- **Live streaming**: Per-container `docker.logs(follow=true)` via the bollard crate
- **Lifecycle management**: New containers picked up automatically; stopped containers cleaned up (task aborted)
- **Label filtering**: Optional `DOCKER_LABEL_FILTER` restricts collection to containers with a specific label
- **Custom Docker host**: `DOCKER_HOST` env var for OrbStack, Rancher Desktop, or remote Docker daemons
- **Batched ingestion**: 50-entry or 500ms flush, whichever comes first, to prevent MongoDB overload
- **Container health**: Restart count, uptime, and status monitoring via `/api/container-health`

### Multi-Format Log Parser
- **JSON logs**: `{"timestamp":"...","level":"INFO","message":"..."}` — supports `timestamp`/`time`/`ts`/`@timestamp` and `message`/`msg`/`log`/`text` field variants
- **ISO timestamp format**: `2024-01-15T14:30:00Z INFO Server started`
- **Bracketed levels**: `[ERROR] Connection refused`
- **Plain text inference**: Level inferred from keywords (`error`, `exception`, `failed` -> ERROR; `warn` -> WARN)
- **Timestamp parsing**: RFC 3339, ISO 8601 with/without timezone, space-separated date/time

## Dashboard Views

### Bird Eye View
- **Multi-series line chart**: Single aggregated SVG chart with all sources overlaid as colored lines
- **Error lines**: Solid lines in source-unique colors showing error counts over time
- **Warning lines**: Dashed lines in matching source colors showing warning counts over time
- **Hover tooltip**: Crosshair line at mouse position with tooltip showing per-source error/warning counts at that time bucket
- **Interactive drill-down**: Click chart to drill down to nearest source's error/warning logs; click legend items for direct source drill-down
- **Detail pane**: In-tab pane below the chart showing actual log entries for the selected source
- **Time slider**: 15m, 30m, 1h, 2h, 3h, 6h range with 400ms debounce on change
- **Auto-refresh**: Fetches fresh data every 30 seconds while the tab is active
- **Suppression-aware**: Suppressed sources (via insight suppression) are hidden from the chart
- **Source exclusion**: Sources excluded via filter chips are filtered out
- **Auto-scaled Y-axis**: Grid lines with labels, niceMax rounding for clean axis values
- **Responsive**: Chart re-renders on window resize
- **Legend**: Clickable source pills with error/warning totals, line-type key (solid = error, dashed = warn)

### Search View
- **Full-text search**: MongoDB text index powered search across log messages
- **Filter by level**: ERROR, WARN, INFO, DEBUG, TRACE toggle buttons
- **Filter by source**: Dynamic dropdown populated from discovered sources
- **Time range filter**: Last 1h, 6h, 24h, 7d, 30d, or all time
- **Pagination**: Configurable page size (default 50, max 200), prev/next navigation
- **Log detail panel**: Click any row to see full details in a resizable side panel
- **Filter chips**: Active filters displayed as removable chips
- **Inline summaries**: Narrative summaries with adjustable duration slider (5min to 6hr)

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
- **Log volume chart**: Configurable time range (1h/6h/24h/7d) with per-source breakdown
- **Anomaly flags**: Sources with unusual error activity highlighted

### Queries View
- **MongoDB query detection**: Automatic detection of MongoDB queries from log lines
- **Query shape grouping**: Normalized query shapes for aggregation
- **Per-collection breakdown**: Operation type distribution per collection
- **Slow query identification**: Highlights queries exceeding performance thresholds
- **Explain plan execution**: Run explain plans against application databases
- **Filters**: Collection, operation type, and time range filtering

### Observability View
- **Backend metrics**: Collector cycle time, MongoDB insert latency, API response time, WebSocket broadcast time
- **Frontend metrics**: XHR timing, render performance
- **API latency chart**: Time series visualization of API response times
- **AI API usage**: Model, request count, token counts (input/output/total), estimated cost
- **API call history**: Last 20 calls with timestamps, model, and token counts

## Proactive Insights

The Insights Bar surfaces actionable findings without any user input:

### Insight Types
| Type | Trigger | Severity |
|------|---------|----------|
| Anomaly detected | Error rate > avg + 2*stddev (24h baseline) | Critical |
| High error rate | Error percentage > 20% of total | Critical |
| Elevated errors | Error percentage > 5% of total | Warning |
| Repeated errors | Same error pattern >= 10 times | Warning/Critical |
| Warning cluster | Same warning pattern >= 20 times | Info |
| Warn-heavy source | > 50 warnings with < 5 errors | Info |
| Cross-service errors | >= 2 sources with > 5 errors simultaneously | Critical |
| All healthy | No issues detected across all sources | Info |

### Insight Actions
- **Explore**: Sets search filters (source, level, query) and executes search — one click to investigate
- **Summarize**: Generates a narrative summary for the insight's source and time window, displayed in a modal overlay with clickable log references

### Behavior
- Fetches on initial load (3s delay) and on every analytics update
- Periodic refresh every 60 seconds
- Sorted by severity (critical -> warning -> info)
- Limited to top 8 insights
- Suppressible with grouped source badges; restorable individually

## AI Features

### Narrative Summaries

#### Rule-Based Generator (Default)
Works without any API key. Produces multi-paragraph English prose:

1. **Overview paragraph**: Time range, entry count, sources, level breakdown
2. **Chronological timeline**: Events grouped into 1-minute time buckets; describes errors and warning clusters as they occurred
3. **Error pattern analysis**: Repeated error messages with first/last occurrence times and counts
4. **Source-by-source breakdown**: Per-source error vs total counts (when multiple sources)
5. **Conclusion**: Current state assessment — errors still occurring, resolved, or all clear

#### Claude AI Enhancement (Optional)
When an API key is available (via environment or runtime input), summaries use the Claude API for richer, more contextual analysis. The prompt instructs Claude to write in a post-incident-report style with cause-and-effect reasoning.

#### Navigable References
Summaries include `LogReference` entries — clickable links in the frontend that navigate to a 2-minute search window around the referenced log event:
- Switches to Search view
- Sets time range to +/-1 minute around the event timestamp
- Filters to the specific source

### AI Settings Modal
Click the lock icon in the topbar to access AI settings:

- **Enable/Disable AI**: Toggle AI-powered summaries on or off
- **API Key Management**: Provide your own Anthropic API key at runtime (stored in-memory only, never written to disk). Falls back to env var key when cleared
- **Key Status Indicator**: Shows whether the key is from environment (green dot), user-provided (blue dot), or missing (grey dot)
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

## Analytics Engine

### Pattern Normalization
Error messages are normalized for grouping:
- UUIDs -> `<UUID>`
- IP addresses (with optional port) -> `<IP>`
- Hex values -> `<HEX>`
- Large numbers (3+ digits) -> `<N>`

This means `Connection refused to 192.168.1.100:5432` and `Connection refused to 10.0.0.5:5432` group together under `Connection refused to <IP>`.

### Anomaly Detection
Statistical anomaly detection comparing current error rate to 24-hour historical baseline:
- Requires >= 6 historical data points
- Threshold: `max(avg + 2*stddev, avg * 2)`
- Minimum error rate threshold: 0.01/s (ignores noise)

### Background Computation
- Runs on configurable interval (default 10 seconds)
- Per-source: aggregates level counts, computes rates, finds patterns, checks anomalies
- Results stored in MongoDB (`analytics_snapshots`) and broadcast via WebSocket

## Real-Time Updates

### WebSocket Protocol
- Single endpoint: `/ws`
- Messages are tagged JSON with a `type` field
- Server pushes: `new_logs`, `analytics_update`, `source_discovered`, `connected`, `metrics_update`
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
| `/api/analytics/history` | GET | Analytics time series for charts |
| `/api/summarize` | POST | Generate narrative summary for a time window |
| `/api/insights` | GET | Proactive analysis suggestions |
| `/api/health` | GET | Health check (status, version, uptime, MongoDB) |
| `/api/config` | GET | Safe configuration (no secrets) |
| `/api/containers` | GET | Current container filter |
| `/api/containers` | POST | Update container filter at runtime |
| `/api/container-health` | GET | Container health (restart count, uptime, status) |
| `/api/queries` | GET | Detected MongoDB queries with filters |
| `/api/query-analytics` | GET | Aggregated query statistics |
| `/api/query-shapes` | GET | Query shape analytics (grouped by structure) |
| `/api/query-explain` | POST | Run explain plan against application database |
| `/api/patterns/breakdown` | GET | Pattern sub-grouping breakdown |
| `/api/perf` | GET | Performance metrics snapshot |
| `/api/ai-usage` | GET | AI API usage metrics (persistent) |
| `/api/ai-model` | POST | Change active Claude model |
| `/api/ai-key` | POST | Set/clear runtime API key |
| `/api/ai-toggle` | POST | Enable/disable AI or smart mode |
| `/ws` | WebSocket | Real-time log stream + analytics + metrics updates |

## Frontend

### Single-File Deployment
- 13 CSS modules + 14 JS modules + 3 HTML shell files assembled by `build.rs` at compile time
- Embedded in the binary via `include_str!` — no static file serving needed
- Served from memory on any path not matching `/api/*` or `/ws`

### Themes
Three built-in themes, cycled via the sun icon in the topbar:
- **GitHub Dark** (default)
- **VS Dark**
- **High Contrast**

Theme preference is persisted in localStorage.

### Vanilla JavaScript
- No frameworks, no build tools, no npm
- Module pattern (IIFE) for encapsulation
- Event pub/sub system via `State.on()` / `State.emit()`
- XHR for API calls, native WebSocket for real-time updates

### Configurable Title
Set `APP_TITLE` environment variable to customize the application title displayed in the header. Fetched via `/api/config` on initialization.
