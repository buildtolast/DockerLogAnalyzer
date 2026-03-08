use std::sync::Arc;
use actix_web::{web, HttpRequest, HttpResponse};
use actix_ws::Message;
use futures::StreamExt;
use tokio::sync::RwLock;
use tracing::{info, debug};

use crate::collector::WsClients;
use crate::models::{DashboardState, WsMessage, SharedPerfMetrics};

/// WebSocket upgrade handler
pub async fn ws_handler(
    req: HttpRequest,
    body: web::Payload,
    ws_clients: web::Data<WsClients>,
    state: web::Data<Arc<RwLock<DashboardState>>>,
    _config: web::Data<crate::config::AppConfig>,
    perf: web::Data<SharedPerfMetrics>,
) -> Result<HttpResponse, actix_web::Error> {
    let (response, mut session, mut msg_stream) = actix_ws::handle(&req, body)?;

    // Send initial connected message
    {
        let dashboard = state.read().await;
        let sources: Vec<String> = dashboard.sources.keys().cloned().collect();
        let msg = WsMessage::Connected {
            sources,
            total_logs: dashboard.total_logs,
            ai_available: true, // Always available: local narrative or Claude API
        };
        if let Ok(json) = serde_json::to_string(&msg) {
            let _ = session.text(json).await;
        }
    }

    // Create channel for this client
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();

    // Register client
    ws_clients.write().await.push(tx);

    {
        let mut pm = perf.write().await;
        pm.ws_client_count += 1;
    }

    info!("WebSocket client connected");

    // Forward broadcast messages to this client
    let mut write_session = session.clone();
    let writer_handle = actix_web::rt::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if write_session.text(msg).await.is_err() {
                break;
            }
        }
    });

    // Read client messages (ping/pong/close)
    let perf_for_reader = perf.get_ref().clone();
    actix_web::rt::spawn(async move {
        while let Some(Ok(msg)) = msg_stream.next().await {
            match msg {
                Message::Ping(data) => {
                    if session.pong(&data).await.is_err() {
                        break;
                    }
                }
                Message::Close(_) => {
                    debug!("WebSocket client disconnected");
                    break;
                }
                _ => {}
            }
        }
        {
            let mut pm = perf_for_reader.write().await;
            pm.ws_client_count = pm.ws_client_count.saturating_sub(1);
        }
        writer_handle.abort();
    });

    Ok(response)
}

/// Broadcast a message to all connected WebSocket clients
pub async fn broadcast(clients: &WsClients, message: &str, perf: Option<&SharedPerfMetrics>) {
    let start = std::time::Instant::now();
    let mut clients_guard = clients.write().await;
    clients_guard.retain(|tx| tx.send(message.to_string()).is_ok());
    if let Some(perf) = perf {
        let mut pm = perf.write().await;
        pm.ws_broadcasts += 1;
        pm.ws_broadcast_time.record(start.elapsed().as_secs_f64() * 1000.0);
    }
}
