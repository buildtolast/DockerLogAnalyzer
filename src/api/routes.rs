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

/// GET /api/logs — Search logs with filters and pagination
pub async fn search_logs(
    db: web::Data<mongodb::Database>,
    query: web::Query<SearchQuery>,
) -> Result<HttpResponse, DlaError> {
    let result = queries::search_logs(&db, &query).await?;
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
) -> Result<HttpResponse, DlaError> {
    let dashboard = state.read().await;
    let snapshots: Vec<&AnalyticsSnapshot> = dashboard.latest_analytics.values().collect();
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
/// Uses Claude API if ANTHROPIC_API_KEY is set, otherwise uses built-in narrative generator
pub async fn summarize(
    db: web::Data<mongodb::Database>,
    config: web::Data<AppConfig>,
    body: web::Json<SummarizeRequest>,
) -> Result<HttpResponse, DlaError> {
    let api_key = config.anthropic_api_key.as_deref();

    let from: DateTime<Utc> = body.from.parse()
        .map_err(|_| DlaError::Parse("Invalid 'from' datetime".into()))?;
    let to: DateTime<Utc> = body.to.parse()
        .map_err(|_| DlaError::Parse("Invalid 'to' datetime".into()))?;

    let sources_ref = body.sources.as_deref();
    let query_ref = body.query.as_deref();
    let summary = crate::summarizer::summarize_window(
        &db, api_key, from, to, sources_ref, query_ref, &body.suppressed_patterns,
    ).await?;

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
    state: web::Data<Arc<RwLock<DashboardState>>>,
) -> Result<HttpResponse, DlaError> {
    let dashboard = state.read().await;
    let insights = crate::analyzer::insights::generate_insights(&dashboard);
    Ok(HttpResponse::Ok().json(insights))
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
