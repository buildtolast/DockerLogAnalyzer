use std::sync::Arc;
use std::collections::HashSet;
use actix_web::{web, HttpResponse};
use chrono::{DateTime, Utc};
use tokio::sync::RwLock;
use tracing::info;

use crate::collector::SharedContainerFilter;
use crate::config::AppConfig;
use crate::db::queries;
use crate::error::DlaError;
use crate::models::*;
use crate::models::{SharedPerfMetrics, SharedApiUsage, SharedSuppressedSources, extract_suppressed_sources};

/// GET /api/logs — Search logs with filters and pagination
pub async fn search_logs(
    db: web::Data<mongodb::Database>,
    query: web::Query<SearchQuery>,
    perf: web::Data<SharedPerfMetrics>,
) -> Result<HttpResponse, DlaError> {
    let start = std::time::Instant::now();
    let result = queries::search_logs(&db, &query).await?;
    {
        let mut pm = perf.write().await;
        pm.api_search.record(start.elapsed().as_secs_f64() * 1000.0);
        pm.total_api_requests += 1;
    }
    Ok(HttpResponse::Ok().json(result))
}

/// GET /api/sources — List discovered log sources
pub async fn get_sources(
    db: web::Data<mongodb::Database>,
) -> Result<HttpResponse, DlaError> {
    let sources = queries::get_sources(&db).await?;
    Ok(HttpResponse::Ok().json(sources))
}

/// GET /api/analytics — Latest analytics snapshots
pub async fn get_analytics(
    state: web::Data<Arc<RwLock<DashboardState>>>,
    perf: web::Data<SharedPerfMetrics>,
) -> Result<HttpResponse, DlaError> {
    let start = std::time::Instant::now();
    let dashboard = state.read().await;
    let snapshots: Vec<&AnalyticsSnapshot> = dashboard.latest_analytics.values().collect();
    {
        let mut pm = perf.write().await;
        pm.api_analytics.record(start.elapsed().as_secs_f64() * 1000.0);
        pm.total_api_requests += 1;
    }
    Ok(HttpResponse::Ok().json(snapshots))
}

/// GET /api/analytics/history — Analytics history for sparklines
pub async fn get_analytics_history(
    db: web::Data<mongodb::Database>,
    query: web::Query<AnalyticsHistoryQuery>,
) -> Result<HttpResponse, DlaError> {
    let source = query.source.as_deref();
    let hours = query.hours.unwrap_or(24);
    let history = queries::get_analytics_history(&db, source, hours).await?;
    Ok(HttpResponse::Ok().json(history))
}

/// POST /api/summarize — Generate narrative summary
/// Uses Claude API if key is available and AI enabled, otherwise uses built-in narrative generator.
/// Supports smart model routing: auto-selects cheaper model for simple log sets.
pub async fn summarize(
    db: web::Data<mongodb::Database>,
    config: web::Data<AppConfig>,
    body: web::Json<SummarizeRequest>,
    perf: web::Data<SharedPerfMetrics>,
    api_usage: web::Data<SharedApiUsage>,
) -> Result<HttpResponse, DlaError> {
    let start = std::time::Instant::now();

    let from: DateTime<Utc> = body.from.parse()
        .map_err(|_| DlaError::Parse("Invalid 'from' datetime".into()))?;
    let to: DateTime<Utc> = body.to.parse()
        .map_err(|_| DlaError::Parse("Invalid 'to' datetime".into()))?;

    // Get effective API key and model from the tracker (runtime key > env key)
    let (api_key_owned, effective_model) = {
        let tracker = api_usage.read().await;
        let key = tracker.effective_api_key().map(|s| s.to_string());
        let model = match &body.model {
            Some(m) => m.clone(),
            None => {
                if tracker.current_model.is_empty() {
                    config.anthropic_model.clone()
                } else {
                    tracker.current_model.clone()
                }
            }
        };
        (key, model)
    };

    let api_key = api_key_owned.as_deref();

    let sources_ref = body.sources.as_deref();
    let query_ref = body.query.as_deref();
    let summary = crate::summarizer::summarize_window(
        &db, api_key, &effective_model, from, to, sources_ref, query_ref,
        &body.suppressed_patterns, Some(&**api_usage),
    ).await?;

    {
        let mut pm = perf.write().await;
        pm.api_summarize.record(start.elapsed().as_secs_f64() * 1000.0);
        pm.total_api_requests += 1;
    }
    Ok(HttpResponse::Ok().json(summary))
}

/// GET /api/health — Health check
pub async fn health_check(
    state: web::Data<Arc<RwLock<DashboardState>>>,
    db: web::Data<mongodb::Database>,
    _config: web::Data<AppConfig>,
    start_time: web::Data<std::time::Instant>,
) -> Result<HttpResponse, DlaError> {
    let dashboard = state.read().await;

    // Quick MongoDB ping
    let mongo_ok = db.run_command(mongodb::bson::doc! { "ping": 1 }).await.is_ok();

    let health = HealthResponse {
        status: if mongo_ok { "ok".into() } else { "degraded".into() },
        version: env!("CARGO_PKG_VERSION").to_string(),
        uptime_secs: start_time.elapsed().as_secs(),
        mongo_connected: mongo_ok,
        sources_count: dashboard.sources.len(),
        total_logs: dashboard.total_logs,
        ai_available: true, // Always available: local narrative or Claude API
    };

    Ok(HttpResponse::Ok().json(health))
}

/// GET /api/insights — Proactive analysis of log patterns
/// Returns actionable suggestions based on current analytics state
pub async fn get_insights(
    db: web::Data<mongodb::Database>,
    state: web::Data<Arc<RwLock<DashboardState>>>,
    perf: web::Data<SharedPerfMetrics>,
) -> Result<HttpResponse, DlaError> {
    let start = std::time::Instant::now();
    let suppressed = queries::get_suppressed_patterns(&db).await.unwrap_or_default();
    let dashboard = state.read().await;
    let insights = crate::analyzer::insights::generate_insights(&dashboard, &suppressed);
    {
        let mut pm = perf.write().await;
        pm.api_insights.record(start.elapsed().as_secs_f64() * 1000.0);
        pm.total_api_requests += 1;
    }
    Ok(HttpResponse::Ok().json(insights))
}

/// GET /api/suppressions — List all suppressed patterns
pub async fn get_suppressions(
    db: web::Data<mongodb::Database>,
) -> Result<HttpResponse, DlaError> {
    let suppressed = queries::get_suppressed_patterns(&db).await?;
    Ok(HttpResponse::Ok().json(suppressed))
}

/// Rebuild the shared suppressed-sources set from MongoDB after a suppression change.
async fn refresh_suppressed_sources(db: &mongodb::Database, ss: &SharedSuppressedSources) {
    let patterns = queries::get_suppressed_patterns(db).await.unwrap_or_default();
    let sources = extract_suppressed_sources(&patterns);
    let mut guard = ss.write().await;
    *guard = sources;
}

/// POST /api/suppressions — Add a suppressed pattern
pub async fn add_suppression(
    db: web::Data<mongodb::Database>,
    body: web::Json<SuppressRequest>,
    suppressed_sources: web::Data<SharedSuppressedSources>,
) -> Result<HttpResponse, DlaError> {
    let pattern = SuppressedPattern {
        id: None,
        key: body.key.clone(),
        title: body.title.clone(),
        source: body.source.clone(),
        suppressed_at: Utc::now(),
    };
    queries::add_suppressed_pattern(&db, &pattern).await?;
    refresh_suppressed_sources(&db, &suppressed_sources).await;
    Ok(HttpResponse::Ok().json(serde_json::json!({"ok": true})))
}

/// POST /api/unsuppress — Remove a suppressed pattern
pub async fn remove_suppression(
    db: web::Data<mongodb::Database>,
    body: web::Json<UnsuppressRequest>,
    suppressed_sources: web::Data<SharedSuppressedSources>,
) -> Result<HttpResponse, DlaError> {
    let removed = queries::remove_suppressed_pattern(&db, &body.key).await?;
    refresh_suppressed_sources(&db, &suppressed_sources).await;
    Ok(HttpResponse::Ok().json(serde_json::json!({"ok": true, "removed": removed})))
}

/// DELETE /api/suppressions — Clear all suppressed patterns
pub async fn clear_suppressions(
    db: web::Data<mongodb::Database>,
    suppressed_sources: web::Data<SharedSuppressedSources>,
) -> Result<HttpResponse, DlaError> {
    let count = queries::clear_suppressed_patterns(&db).await?;
    refresh_suppressed_sources(&db, &suppressed_sources).await;
    Ok(HttpResponse::Ok().json(serde_json::json!({"ok": true, "cleared": count})))
}

/// GET /api/config — Safe config (no secrets)
pub async fn get_config(
    config: web::Data<AppConfig>,
) -> Result<HttpResponse, DlaError> {
    Ok(HttpResponse::Ok().json(config.safe_subset()))
}

/// POST /api/containers — Update container filter at runtime
pub async fn set_containers(
    body: web::Json<ContainerFilterRequest>,
    container_filter: web::Data<SharedContainerFilter>,
) -> Result<HttpResponse, DlaError> {
    let new_filter: HashSet<String> = body.containers.iter().cloned().collect();
    {
        let mut filter = container_filter.write().await;
        *filter = new_filter.clone();
    }
    info!("Container filter updated: {:?}", body.containers);
    Ok(HttpResponse::Ok().json(serde_json::json!({
        "containers": body.containers,
        "message": "Container filter updated"
    })))
}

/// GET /api/containers — Get current container filter
pub async fn get_containers(
    container_filter: web::Data<SharedContainerFilter>,
) -> Result<HttpResponse, DlaError> {
    let filter = container_filter.read().await;
    let containers: Vec<String> = filter.iter().cloned().collect();
    Ok(HttpResponse::Ok().json(serde_json::json!({
        "containers": containers,
        "filter_active": !containers.is_empty(),
    })))
}

/// GET /api/container-health — Container health info (restart count, uptime, status)
pub async fn get_container_health(
    state: web::Data<Arc<RwLock<DashboardState>>>,
) -> Result<HttpResponse, DlaError> {
    let dashboard = state.read().await;
    let health: Vec<&crate::models::ContainerHealth> = dashboard.container_health.values().collect();
    Ok(HttpResponse::Ok().json(health))
}

/// GET /api/perf — Performance metrics snapshot
pub async fn get_perf(
    perf: web::Data<SharedPerfMetrics>,
    start_time: web::Data<std::time::Instant>,
) -> Result<HttpResponse, DlaError> {
    let pm = perf.read().await;
    let snapshot = pm.snapshot(start_time.elapsed().as_secs());
    Ok(HttpResponse::Ok().json(snapshot))
}

// Query struct for analytics history
#[derive(Debug, serde::Deserialize)]
pub struct AnalyticsHistoryQuery {
    pub source: Option<String>,
    pub hours: Option<u64>,
}

// ─── MongoDB Query Detection Endpoints ──────────────────────

/// GET /api/queries — List detected MongoDB queries
pub async fn get_queries(
    db: web::Data<mongodb::Database>,
    query: web::Query<DetectedQueryFilter>,
) -> Result<HttpResponse, DlaError> {
    let hours = query.hours.unwrap_or(24);
    let page = query.page.unwrap_or(1).max(1);
    let limit = query.limit.unwrap_or(50).min(200);
    let (results, total) = queries::get_detected_queries(
        &db,
        query.source.as_deref(),
        query.operation.as_deref(),
        query.min_duration_ms,
        hours,
        page,
        limit,
    ).await?;
    Ok(HttpResponse::Ok().json(serde_json::json!({
        "queries": results,
        "total": total,
        "page": page,
        "limit": limit,
    })))
}

/// GET /api/query-analytics — Aggregated query statistics
pub async fn get_query_analytics(
    db: web::Data<mongodb::Database>,
    query: web::Query<QueryAnalyticsFilter>,
) -> Result<HttpResponse, DlaError> {
    let hours = query.hours.unwrap_or(1);
    let analytics = queries::get_query_analytics(&db, hours).await?;
    Ok(HttpResponse::Ok().json(analytics))
}

/// GET /api/patterns/breakdown — Pattern sub-grouping breakdown
pub async fn get_pattern_breakdown(
    db: web::Data<mongodb::Database>,
    query: web::Query<PatternBreakdownQuery>,
) -> Result<HttpResponse, DlaError> {
    let hours = query.hours.unwrap_or(1);
    let breakdown = queries::get_pattern_breakdown(
        &db,
        &query.pattern,
        query.level.as_deref(),
        query.source.as_deref(),
        hours,
    ).await?;
    Ok(HttpResponse::Ok().json(breakdown))
}

/// GET /api/query-shapes — Query shape analytics (grouped by query structure)
pub async fn get_query_shapes(
    db: web::Data<mongodb::Database>,
    query: web::Query<QueryShapeFilter>,
) -> Result<HttpResponse, DlaError> {
    let hours = query.hours.unwrap_or(1);
    let limit = query.limit.unwrap_or(50).min(200);
    let analytics: crate::models::QueryShapeAnalytics = queries::get_query_shape_analytics(
        &db,
        hours,
        query.collection.as_deref(),
        query.operation.as_deref(),
        limit,
    ).await?;
    Ok(HttpResponse::Ok().json(analytics))
}

/// POST /api/query-explain — Run explain plan against application MongoDB
pub async fn run_explain(
    config: web::Data<AppConfig>,
    body: web::Json<ExplainRequest>,
) -> Result<HttpResponse, DlaError> {
    let uri = config.app_mongo_uri.as_deref()
        .ok_or_else(|| DlaError::NotAvailable(
            "APP_MONGO_URI not configured. Set APP_MONGO_URI and APP_MONGO_DATABASE environment variables to enable explain plans.".into()
        ))?;
    let db_name = config.app_mongo_database.as_deref()
        .ok_or_else(|| DlaError::NotAvailable(
            "APP_MONGO_DATABASE not configured. Set APP_MONGO_DATABASE to the application's database name.".into()
        ))?;

    let client = mongodb::Client::with_uri_str(uri).await
        .map_err(|e| DlaError::Api(format!("Cannot connect to app MongoDB: {}", e)))?;
    let app_db = client.database(db_name);

    let operation = body.operation.as_deref().unwrap_or("find");
    let result: crate::models::ExplainResult = queries::run_explain_plan(
        &app_db,
        &body.collection_name,
        &body.query_body,
        operation,
    ).await?;

    Ok(HttpResponse::Ok().json(result))
}

#[derive(Debug, serde::Deserialize)]
pub struct QueryShapeFilter {
    pub hours: Option<u64>,
    pub collection: Option<String>,
    pub operation: Option<String>,
    pub limit: Option<u64>,
}

#[derive(Debug, serde::Deserialize)]
pub struct DetectedQueryFilter {
    pub source: Option<String>,
    pub operation: Option<String>,
    pub min_duration_ms: Option<f64>,
    pub hours: Option<u64>,
    pub page: Option<u64>,
    pub limit: Option<u64>,
}

#[derive(Debug, serde::Deserialize)]
pub struct QueryAnalyticsFilter {
    pub hours: Option<u64>,
}

#[derive(Debug, serde::Deserialize)]
pub struct PatternBreakdownQuery {
    pub pattern: String,
    pub level: Option<String>,
    pub source: Option<String>,
    pub hours: Option<u64>,
}

// ─── AI Usage & Model Endpoints ─────────────────────────────

/// GET /api/ai-usage — API usage metrics (persistent, from ~/.claude/api_usage.json)
pub async fn get_ai_usage(
    api_usage: web::Data<SharedApiUsage>,
) -> Result<HttpResponse, DlaError> {
    let tracker = api_usage.read().await;
    Ok(HttpResponse::Ok().json(tracker.snapshot()))
}

/// POST /api/ai-model — Change the active Claude model at runtime
pub async fn set_ai_model(
    api_usage: web::Data<SharedApiUsage>,
    body: web::Json<SetModelRequest>,
) -> Result<HttpResponse, DlaError> {
    // Validate model ID
    let valid = crate::models::CLAUDE_MODELS.iter().any(|&(id, _, _, _)| id == body.model);
    if !valid {
        return Err(DlaError::Parse(format!("Unknown model: {}. Available models: {:?}",
            body.model,
            crate::models::CLAUDE_MODELS.iter().map(|m| m.0).collect::<Vec<_>>()
        )));
    }

    let mut tracker = api_usage.write().await;
    tracker.current_model = body.model.clone();
    info!("AI model changed to: {}", body.model);

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "model": body.model,
        "message": "Model updated"
    })))
}

/// POST /api/ai-key — Set or clear a runtime API key (NOT persisted to disk)
pub async fn set_ai_key(
    api_usage: web::Data<SharedApiUsage>,
    body: web::Json<SetApiKeyRequest>,
) -> Result<HttpResponse, DlaError> {
    let mut tracker = api_usage.write().await;
    let key = body.api_key.clone().filter(|k| !k.is_empty());
    let has_key = key.is_some();
    tracker.set_runtime_key(key);
    info!("Runtime API key {}", if has_key { "set" } else { "cleared" });

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "key_set": has_key,
        "status": tracker.key_status(),
    })))
}

/// POST /api/ai-toggle — Enable/disable AI features or smart model routing
pub async fn toggle_ai(
    api_usage: web::Data<SharedApiUsage>,
    body: web::Json<AiToggleRequest>,
) -> Result<HttpResponse, DlaError> {
    let mut tracker = api_usage.write().await;

    if let Some(enabled) = body.enabled {
        tracker.ai_enabled = enabled;
        info!("AI features {}", if enabled { "enabled" } else { "disabled" });
    }
    if let Some(smart) = body.smart_mode {
        tracker.smart_mode = smart;
        info!("Smart model routing {}", if smart { "enabled" } else { "disabled" });
    }

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "status": tracker.key_status(),
    })))
}
