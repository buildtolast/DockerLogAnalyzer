#!/usr/bin/env bash
# ============================================================================
# DockerLogAnalyzer — run.sh
# ============================================================================
# Usage:
#   ./run.sh                      # Run with defaults (local MongoDB, ./logs/)
#   ./run.sh --full               # Full stack: Docker (MongoDB) + App
#   ./run.sh --docker             # Docker only: start MongoDB (no app)
#   ./run.sh --stop               # Stop whatever was started (auto-detects mode)
#   ./run.sh --test               # Run all tests
#   ./run.sh --release            # Build and run in release mode
#   ./run.sh --demo               # Full stack + generate sample log data
#   ./run.sh --help               # Show this help
# ============================================================================

set -euo pipefail

# ── MongoDB ────────────────────────────────────────────────────────────────
export MONGODB_URI="${MONGODB_URI:-mongodb://localhost:27017}"
export MONGODB_DATABASE="${MONGODB_DATABASE:-docker_log_analyzer}"

# ── Log Collection ─────────────────────────────────────────────────────────
export LOG_DIR="${LOG_DIR:-./logs}"
export POLL_INTERVAL_SECS="${POLL_INTERVAL_SECS:-10}"
export LOG_RETENTION_DAYS="${LOG_RETENTION_DAYS:-30}"

# ── Container Filter (comma-separated, empty = all) ───────────────────────
# export CONTAINERS="app-1,app-2,app-3"

# ── Server ─────────────────────────────────────────────────────────────────
export SERVER_HOST="${SERVER_HOST:-127.0.0.1}"
export SERVER_PORT="${SERVER_PORT:-8080}"

# ── Docker Collection (auto-detected — streams from running containers) ───
# export DOCKER_LABEL_FILTER="app=myservice"
# export DOCKER_HOST="unix:///var/run/docker.sock"

# ── AI Summarization (optional) ───────────────────────────────────────────
# export ANTHROPIC_API_KEY="sk-ant-..."

# ── Logging ────────────────────────────────────────────────────────────────
export RUST_LOG="${RUST_LOG:-info}"

# ============================================================================

print_help() {
    echo "DockerLogAnalyzer — Docker Container Log Aggregation & Analytics"
    echo ""
    echo "Usage:"
    echo "  ./run.sh                Run from source with cargo (default)"
    echo "  ./run.sh --full         Full stack: Docker (MongoDB) then run app"
    echo "  ./run.sh --docker       Docker only: start MongoDB (no app)"
    echo "  ./run.sh --stop         Stop whatever was started (auto-detects mode)"
    echo "  ./run.sh --test         Run all tests"
    echo "  ./run.sh --release      Build and run in release mode"
    echo "  ./run.sh --demo         Full stack + generate sample log data"
    echo "  ./run.sh --help         Show this help"
    echo ""
    echo "Environment Variables:"
    echo "  MONGODB_URI             MongoDB connection string              (default: mongodb://localhost:27017)"
    echo "  MONGODB_DATABASE        Database name                          (default: docker_log_analyzer)"
    echo "  LOG_DIR                 Directory to watch for log files       (default: ./logs)"
    echo "  POLL_INTERVAL_SECS      Analytics recompute interval (sec)     (default: 10)"
    echo "  LOG_RETENTION_DAYS      Auto-delete logs older than N days     (default: 30)"
    echo "  CONTAINERS              Container filter (comma-separated)     (default: all)"
    echo "  DOCKER_LABEL_FILTER     Docker label filter (e.g., app=myservice)(default: none)"
    echo "  DOCKER_HOST             Docker daemon URI override              (default: auto)"
    echo "  SERVER_HOST             Server bind host                       (default: 127.0.0.1)"
    echo "  SERVER_PORT             Server bind port                       (default: 8080)"
    echo "  ANTHROPIC_API_KEY       Claude API key (enables AI summaries)  (default: none)"
    echo "  RUST_LOG                Log level                              (default: info)"
    echo ""
    echo "Examples:"
    echo "  ./run.sh --full                                        # Easiest first run"
    echo "  ./run.sh --demo                                        # Full stack with sample data"
    echo "  CONTAINERS=app-1,app-2 ./run.sh                        # Filter specific containers"
    echo "  ANTHROPIC_API_KEY=sk-ant-... ./run.sh                  # Enable AI summaries"
    echo "  RUST_LOG=debug ./run.sh                                # Verbose logging"
    echo "  LOG_DIR=/var/log/containers ./run.sh                   # Custom log directory"
}

print_config() {
    echo "┌───────────────────────────────────────────────────────────┐"
    echo "│  Docker Log Analyzer                                         │"
    echo "├───────────────────────────────────────────────────────────┤"
    echo "│  MongoDB:        ${MONGODB_URI}/${MONGODB_DATABASE}"
    echo "│  Log Dir:        ${LOG_DIR}"
    echo "│  Server:         ${SERVER_HOST}:${SERVER_PORT}"
    echo "│  Poll Interval:  ${POLL_INTERVAL_SECS}s"
    echo "│  Retention:      ${LOG_RETENTION_DAYS} days"
    echo "│  Containers:     ${CONTAINERS:-all}"
    echo "│  Docker:         auto-detect (label: ${DOCKER_LABEL_FILTER:-none})"
    echo "│  AI Summaries:   $([ -n "${ANTHROPIC_API_KEY:-}" ] && echo "enabled" || echo "disabled")"
    echo "│  Log Level:      ${RUST_LOG}"
    echo "└───────────────────────────────────────────────────────────┘"
    echo ""
    echo "  Dashboard: http://${SERVER_HOST}:${SERVER_PORT}"
    echo "  Log Dir:   ${LOG_DIR}/"
    echo ""
}

build_args() {
    ARGS=(
        "--mongodb-uri" "${MONGODB_URI}"
        "--mongodb-database" "${MONGODB_DATABASE}"
        "--log-dir" "${LOG_DIR}"
        "--server-host" "${SERVER_HOST}"
        "--server-port" "${SERVER_PORT}"
        "--poll-interval-secs" "${POLL_INTERVAL_SECS}"
        "--log-retention-days" "${LOG_RETENTION_DAYS}"
    )

    if [[ -n "${CONTAINERS:-}" ]]; then
        ARGS+=("--containers" "${CONTAINERS}")
    fi
    if [[ -n "${ANTHROPIC_API_KEY:-}" ]]; then
        ARGS+=("--anthropic-api-key" "${ANTHROPIC_API_KEY}")
    fi
    if [[ -n "${DOCKER_LABEL_FILTER:-}" ]]; then
        ARGS+=("--docker-label-filter" "${DOCKER_LABEL_FILTER}")
    fi
    if [[ -n "${DOCKER_HOST:-}" ]]; then
        ARGS+=("--docker-host" "${DOCKER_HOST}")
    fi
}

run_cargo() {
    print_config
    build_args

    # Ensure log directory exists
    mkdir -p "${LOG_DIR}"

    echo "Starting with: cargo run -- ${ARGS[*]}"
    echo ""
    cargo run -- "${ARGS[@]}"
}

run_release() {
    print_config
    build_args

    mkdir -p "${LOG_DIR}"

    echo "Building release binary..."
    cargo build --release

    echo "Starting release binary..."
    echo ""
    ./target/release/docker-log-analyzer "${ARGS[@]}"
}

run_full() {
    echo "Starting Docker environment (MongoDB)..."
    echo ""
    docker compose up -d mongodb
    echo ""

    # Wait for MongoDB to be healthy
    echo "Waiting for MongoDB to be ready..."
    local attempts=0
    while [[ $attempts -lt 30 ]]; do
        if docker compose exec -T mongodb mongosh --eval "db.adminCommand('ping')" >/dev/null 2>&1; then
            echo "MongoDB is ready."
            break
        fi
        attempts=$((attempts + 1))
        sleep 2
    done

    if [[ $attempts -ge 30 ]]; then
        echo "Warning: MongoDB health check timed out, starting app anyway..."
    fi

    echo ""
    run_cargo
}

run_docker() {
    echo "Starting Docker environment (MongoDB)..."
    echo ""
    docker compose up -d mongodb
    echo ""
    echo "MongoDB:  localhost:27017"
    echo ""
    echo "To run the dashboard:"
    echo "  ./run.sh"
    echo ""
    echo "Logs:  docker compose logs -f mongodb"
    echo "Stop:  ./run.sh --stop"
}

run_demo() {
    # Start full stack
    echo "Starting full stack with demo data..."
    echo ""
    docker compose up -d mongodb
    echo ""

    # Wait for MongoDB
    echo "Waiting for MongoDB..."
    local attempts=0
    while [[ $attempts -lt 30 ]]; do
        if docker compose exec -T mongodb mongosh --eval "db.adminCommand('ping')" >/dev/null 2>&1; then
            echo "MongoDB is ready."
            break
        fi
        attempts=$((attempts + 1))
        sleep 2
    done

    echo ""

    # Ensure logs directory
    mkdir -p "${LOG_DIR}"

    # Generate sample log data
    echo "Generating sample log data..."
    generate_demo_logs &
    DEMO_PID=$!

    # Start the app
    trap "kill $DEMO_PID 2>/dev/null; exit" INT TERM
    run_cargo
}

generate_demo_logs() {
    local sources=("web-api" "auth-service" "payment-gateway" "user-db" "notification-worker")
    local levels=("INFO" "INFO" "INFO" "INFO" "WARN" "ERROR" "DEBUG")
    local messages_info=(
        "Request processed in %dms"
        "Health check passed"
        "Cache hit for key user:%d"
        "Connection pool: %d active, %d idle"
        "Batch processed: %d records"
        "Session created for user %d"
        "Metrics exported successfully"
    )
    local messages_warn=(
        "Slow query detected: %dms"
        "Connection pool near capacity: %d/%d"
        "Retry attempt %d for downstream call"
        "Rate limit approaching: %d/100 requests"
        "Certificate expires in %d days"
    )
    local messages_error=(
        "Connection refused to postgres:5432"
        "OOM: container memory limit exceeded"
        "Timeout after 30000ms waiting for response"
        "Authentication failed for user admin@example.com"
        "Unhandled exception in request handler"
        "Database connection pool exhausted"
        "SSL handshake failed: certificate expired"
    )

    # MongoDB query log patterns (operation, collection, filter)
    local mongo_operations=("find" "findOne" "insertOne" "updateOne" "deleteOne" "aggregate" "countDocuments")
    local mongo_collections=("users" "orders" "sessions" "products" "payments" "audit_logs" "notifications")
    local mongo_filters=(
        '{ "email": "user@example.com" }'
        '{ "status": "active" }'
        '{ "_id": ObjectId("507f1f77bcf86cd799439011") }'
        '{ "created_at": { "$gte": ISODate() } }'
        '{ "order_id": "ORD-12345" }'
        '{ "user_id": 42, "active": true }'
        '{ "type": "payment", "amount": { "$gt": 100 } }'
    )

    sleep 3  # Wait for app to start

    echo "Demo log generator running (Ctrl+C to stop)..."

    while true; do
        local source=${sources[$((RANDOM % ${#sources[@]}))]}
        local level=${levels[$((RANDOM % ${#levels[@]}))]}
        local ts
        ts=$(date -u +"%Y-%m-%dT%H:%M:%S.000Z")
        local msg=""

        # ~20% chance of generating a MongoDB query log instead of a regular message
        if (( RANDOM % 5 == 0 )); then
            local op=${mongo_operations[$((RANDOM % ${#mongo_operations[@]}))]}
            local coll=${mongo_collections[$((RANDOM % ${#mongo_collections[@]}))]}
            local filt=${mongo_filters[$((RANDOM % ${#mongo_filters[@]}))]}
            local dur=$((RANDOM % 500 + 1))
            local fmt=$((RANDOM % 4))
            case $fmt in
                0) msg="db.${coll}.${op}(${filt}) took ${dur}ms" ; level="DEBUG" ;;
                1) msg="command succeeded { ${op}: \"${coll}\", filter: ${filt} } took ${dur}ms" ; level="DEBUG" ;;
                2) msg="MongoDB query: ${op} on collection '${coll}' took ${dur}ms" ; level="DEBUG" ;;
                3) msg="Mongoose: ${coll}.${op}(${filt}) (${dur}ms)" ; level="DEBUG" ;;
            esac
        else
            case $level in
                INFO|DEBUG)
                    local idx=$((RANDOM % ${#messages_info[@]}))
                    local tmpl=${messages_info[$idx]}
                    case $idx in
                        0) msg=$(printf "$tmpl" $((RANDOM % 500 + 1))) ;;       # %dms
                        2) msg=$(printf "$tmpl" $((RANDOM % 10000))) ;;         # user:%d
                        3) msg=$(printf "$tmpl" $((RANDOM % 50)) $((RANDOM % 20))) ;;  # %d active, %d idle
                        4) msg=$(printf "$tmpl" $((RANDOM % 1000 + 1))) ;;      # %d records
                        5) msg=$(printf "$tmpl" $((RANDOM % 10000))) ;;         # user %d
                        *) msg="$tmpl" ;;                                        # no substitution needed
                    esac
                    ;;
                WARN)
                    local idx=$((RANDOM % ${#messages_warn[@]}))
                    local tmpl=${messages_warn[$idx]}
                    case $idx in
                        0) msg=$(printf "$tmpl" $((RANDOM % 5000 + 100))) ;;    # %dms
                        1) msg=$(printf "$tmpl" $((RANDOM % 50 + 30)) $((RANDOM % 50 + 50))) ;;  # %d/%d
                        2) msg=$(printf "$tmpl" $((RANDOM % 5 + 1))) ;;         # attempt %d
                        3) msg=$(printf "$tmpl" $((RANDOM % 40 + 60))) ;;       # %d/100
                        4) msg=$(printf "$tmpl" $((RANDOM % 30 + 1))) ;;        # %d days
                    esac
                    ;;
                ERROR)
                    msg=${messages_error[$((RANDOM % ${#messages_error[@]}))]}
                    ;;
            esac
        fi

        echo "${ts} ${level} [${source}] ${msg}" >> "${LOG_DIR}/${source}.log"

        # Random delay: 100ms - 2s
        sleep "0.$((RANDOM % 20 + 1))"
    done
}

run_test() {
    echo "Running all tests..."
    echo ""
    cargo test --lib
    echo ""
    echo "All tests passed."
}

run_stop() {
    local stopped=0

    # Check for Docker compose
    local compose_ps
    compose_ps=$(docker compose ps -q 2>/dev/null || true)
    if [[ -n "$compose_ps" ]]; then
        echo "Stopping Docker environment (MongoDB)..."
        docker compose down
        stopped=1
    fi

    # Check for cargo/binary process on the configured port
    local port_pid
    port_pid=$(lsof -ti :"${SERVER_PORT}" 2>/dev/null || true)
    if [[ -n "$port_pid" ]]; then
        echo "Stopping process on port ${SERVER_PORT} (PID: ${port_pid})..."
        kill $port_pid 2>/dev/null || true
        sleep 2
        # Force kill if still alive
        local remaining
        remaining=$(lsof -ti :"${SERVER_PORT}" 2>/dev/null || true)
        if [[ -n "$remaining" ]]; then
            echo "Force stopping remaining processes..."
            kill -9 $remaining 2>/dev/null || true
        fi
        stopped=1
    fi

    if [[ $stopped -eq 0 ]]; then
        echo "No running instances found."
    else
        echo ""
        echo "Stopped."
    fi
}

# ── Parse arguments ─────────────────────────────────────────────────────────

MODE=""
while [[ $# -gt 0 ]]; do
    case "$1" in
        --full)       MODE="full"; shift ;;
        --docker)     MODE="docker"; shift ;;
        --demo)       MODE="demo"; shift ;;
        --stop)       MODE="stop"; shift ;;
        --test)       MODE="test"; shift ;;
        --release)    MODE="release"; shift ;;
        --help|-h)    MODE="help"; shift ;;
        *)
            echo "Unknown option: $1"
            echo "Run ./run.sh --help for usage"
            exit 1 ;;
    esac
done

# ── Main ─────────────────────────────────────────────────────────────────────

case "${MODE}" in
    full)       run_full ;;
    docker)     run_docker ;;
    demo)       run_demo ;;
    stop)       run_stop ;;
    test)       run_test ;;
    release)    run_release ;;
    help)       print_help ;;
    *)          run_cargo ;;
esac
