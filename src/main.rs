use std::sync::Arc;
use actix_cors::Cors;
use actix_web::{web, App, HttpServer, middleware};
use tokio::sync::RwLock;
use tracing::info;

use docker_log_analyzer::api;
use docker_log_analyzer::collector;
use docker_log_analyzer::analyzer;
use docker_log_analyzer::config::AppConfig;
use docker_log_analyzer::db;
use docker_log_analyzer::frontend;
use docker_log_analyzer::models::DashboardState;
use docker_log_analyzer::models::SharedPerfMetrics;
use docker_log_analyzer::models::{SharedApiUsage, ApiUsageTracker};
use docker_log_analyzer::models::{SharedSuppressedSources, extract_suppressed_sources};

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    // Parse config from CLI args + env vars
    let config = AppConfig::from_args_and_env();

    // Initialize tracing/logging
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(&config.log_level))
        )
        .init();

    info!("Starting {} v{}", config.app_title, env!("CARGO_PKG_VERSION"));
    info!("Log directory: {}", config.log_dir);
    info!("MongoDB: {}/{}", config.mongodb_uri, config.mongodb_database);
    if !config.containers.is_empty() {
        info!("Container filter: {:?}", config.containers);
    }
    if config.anthropic_api_key.is_some() {
        info!("AI summarization: enabled");
    }

    // Initialize MongoDB
    let database = db::init_database(&config.mongodb_uri, &config.mongodb_database)
        .await
        .expect("Failed to connect to MongoDB");

    // Shared state
    let state = Arc::new(RwLock::new(DashboardState::default()));
    let ws_clients: collector::WsClients = Arc::new(RwLock::new(Vec::new()));
    let container_filter: collector::SharedContainerFilter =
        Arc::new(RwLock::new(config.container_filter()));

    let start_time = std::time::Instant::now();

    let perf_metrics: SharedPerfMetrics = std::sync::Arc::new(tokio::sync::RwLock::new(
        docker_log_analyzer::models::PerformanceMetrics::default()
    ));

    // Load persistent API usage from ~/.claude/api_usage.json
    let api_usage: SharedApiUsage = Arc::new(RwLock::new(
        ApiUsageTracker::load(&config.anthropic_model, config.anthropic_api_key.clone())
    ));
    {
        let tracker = api_usage.read().await;
        if tracker.data.total_requests > 0 {
            info!("Loaded API usage history: {} requests, ${:.4} total", tracker.data.total_requests, tracker.data.total_cost_usd);
        }
    }

    // Initialize suppressed sources from MongoDB (for source-level ingestion filtering)
    let suppressed_sources: SharedSuppressedSources = {
        let patterns = db::queries::get_suppressed_patterns(&database).await.unwrap_or_default();
        let sources = extract_suppressed_sources(&patterns);
        if !sources.is_empty() {
            info!("Loaded {} suppressed sources: {:?}", sources.len(), sources);
        }
        SharedSuppressedSources::new(sources)
    };

    // Spawn background workers
    // 1. Log collector
    let collector_db = database.clone();
    let collector_ws = ws_clients.clone();
    let collector_state = state.clone();
    let collector_filter = container_filter.clone();
    let collector_log_dir = config.log_dir.clone();
    let collector_perf = perf_metrics.clone();
    let collector_suppressed = suppressed_sources.clone();
    tokio::spawn(async move {
        collector::run_collector(
            collector_log_dir,
            collector_db,
            collector_ws,
            collector_state,
            collector_filter,
            collector_perf,
            collector_suppressed,
        ).await;
    });

    // 1b. Docker container log collector (auto-detects Docker availability)
    let docker_db = database.clone();
    let docker_ws = ws_clients.clone();
    let docker_state = state.clone();
    let docker_filter = container_filter.clone();
    let docker_label = config.docker_label_filter.clone();
    let docker_host = config.docker_host.clone();
    let docker_perf = perf_metrics.clone();
    let docker_suppressed = suppressed_sources.clone();
    tokio::spawn(async move {
        collector::docker::run_docker_collector(
            docker_db,
            docker_ws,
            docker_state,
            docker_filter,
            docker_label,
            docker_host,
            docker_perf,
            docker_suppressed,
        ).await;
    });

    // 2. Analytics worker
    let analyzer_db = database.clone();
    let analyzer_ws = ws_clients.clone();
    let analyzer_state = state.clone();
    let analyzer_interval = config.poll_interval_secs;
    let analyzer_perf = perf_metrics.clone();
    tokio::spawn(async move {
        analyzer::run_analyzer(
            analyzer_db,
            analyzer_ws,
            analyzer_state,
            analyzer_interval,
            analyzer_perf,
        ).await;
    });

    // 3. Retention cleanup worker
    let retention_db = database.clone();
    let retention_days = config.log_retention_days;
    if retention_days > 0 {
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(3600)); // hourly
            loop {
                interval.tick().await;
                let cutoff = chrono::Utc::now()
                    - chrono::Duration::days(retention_days as i64);
                match db::queries::delete_old_entries(&retention_db, cutoff).await {
                    Ok(deleted) => {
                        if deleted > 0 {
                            info!("Retention cleanup: deleted {} old entries", deleted);
                        }
                    }
                    Err(e) => {
                        tracing::error!("Retention cleanup error: {}", e);
                    }
                }
            }
        });
    }

    // HTTP server
    let bind_addr = format!("{}:{}", config.server_host, config.server_port);
    info!("Server listening on http://{}", bind_addr);

    // 4. Metrics broadcast worker (perf tab live updates)
    let metrics_ws = ws_clients.clone();
    let metrics_perf = perf_metrics.clone();
    let metrics_start = start_time;
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(10));
        loop {
            interval.tick().await;
            let snapshot = {
                let pm = metrics_perf.read().await;
                pm.snapshot(metrics_start.elapsed().as_secs())
            };
            let msg = docker_log_analyzer::models::WsMessage::MetricsUpdate {
                snapshot,
                timestamp: chrono::Utc::now(),
            };
            if let Ok(json) = serde_json::to_string(&msg) {
                docker_log_analyzer::api::websocket::broadcast(&metrics_ws, &json, None).await;
            }
        }
    });

    let config_data = web::Data::new(config.clone());
    let state_data = web::Data::new(state.clone());
    let ws_data = web::Data::new(ws_clients.clone());
    let db_data = web::Data::new(database.clone());
    let filter_data = web::Data::new(container_filter.clone());
    let start_data = web::Data::new(start_time);
    let perf_data = web::Data::new(perf_metrics.clone());
    let api_usage_data = web::Data::new(api_usage.clone());
    let suppressed_sources_data = web::Data::new(suppressed_sources.clone());

    HttpServer::new(move || {
        let cors = Cors::default()
            .allow_any_origin()
            .allow_any_method()
            .allow_any_header()
            .max_age(3600);

        App::new()
            .wrap(cors)
            .wrap(middleware::Logger::new("%s %r %Dms"))
            .app_data(config_data.clone())
            .app_data(state_data.clone())
            .app_data(ws_data.clone())
            .app_data(db_data.clone())
            .app_data(filter_data.clone())
            .app_data(start_data.clone())
            .app_data(perf_data.clone())
            .app_data(api_usage_data.clone())
            .app_data(suppressed_sources_data.clone())
            .service(
                web::scope("/api")
                    .route("/logs", web::get().to(api::routes::search_logs))
                    .route("/sources", web::get().to(api::routes::get_sources))
                    .route("/analytics", web::get().to(api::routes::get_analytics))
                    .route("/analytics/history", web::get().to(api::routes::get_analytics_history))
                    .route("/summarize", web::post().to(api::routes::summarize))
                    .route("/health", web::get().to(api::routes::health_check))
                    .route("/config", web::get().to(api::routes::get_config))
                    .route("/insights", web::get().to(api::routes::get_insights))
                    .route("/containers", web::get().to(api::routes::get_containers))
                    .route("/containers", web::post().to(api::routes::set_containers))
                    .route("/container-health", web::get().to(api::routes::get_container_health))
                    .route("/queries", web::get().to(api::routes::get_queries))
                    .route("/query-analytics", web::get().to(api::routes::get_query_analytics))
                    .route("/patterns/breakdown", web::get().to(api::routes::get_pattern_breakdown))
                    .route("/query-shapes", web::get().to(api::routes::get_query_shapes))
                    .route("/query-explain", web::post().to(api::routes::run_explain))
                    .route("/perf", web::get().to(api::routes::get_perf))
                    .route("/ai-usage", web::get().to(api::routes::get_ai_usage))
                    .route("/ai-model", web::post().to(api::routes::set_ai_model))
                    .route("/ai-key", web::post().to(api::routes::set_ai_key))
                    .route("/ai-toggle", web::post().to(api::routes::toggle_ai))
                    .route("/suppressions", web::get().to(api::routes::get_suppressions))
                    .route("/suppressions", web::post().to(api::routes::add_suppression))
                    .route("/suppressions", web::delete().to(api::routes::clear_suppressions))
                    .route("/unsuppress", web::post().to(api::routes::remove_suppression))
            )
            .route("/ws", web::get().to(api::websocket::ws_handler))
            .default_service(web::get().to(frontend::serve_index))
    })
    .bind(&bind_addr)?
    .run()
    .await
}
