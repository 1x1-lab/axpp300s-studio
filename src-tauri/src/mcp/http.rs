use std::collections::HashMap;
use std::convert::Infallible;
use std::net::TcpListener;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::{Query, Request, State};
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};
use tokio::sync::{mpsc as tokio_mpsc, oneshot};
use tokio_stream::Stream;
use url::{Host, Url};

use crate::manager::DeviceManager;

use super::rpc::{contains_initialize, dispatch_jsonrpc_value, jsonrpc_error};
use super::{build_status, now_ms, McpRuntimeState, SERVER_NAME, SERVER_VERSION};

const HEADER_MCP_SESSION_ID: HeaderName = HeaderName::from_static("mcp-session-id");
const HEADER_X_ACCEL_BUFFERING: HeaderName = HeaderName::from_static("x-accel-buffering");

#[derive(Clone)]
struct HttpContext {
    stop_flag: Arc<AtomicBool>,
    app: AppHandle,
    device_mgr: Arc<DeviceManager>,
    state: Arc<Mutex<McpRuntimeState>>,
    seq: Arc<AtomicU64>,
}

pub(crate) fn serve_listener(
    std_listener: TcpListener,
    stop_flag: Arc<AtomicBool>,
    shutdown_rx: oneshot::Receiver<()>,
    app: AppHandle,
    device_mgr: Arc<DeviceManager>,
    state: Arc<Mutex<McpRuntimeState>>,
    seq: Arc<AtomicU64>,
) {
    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return;
    };

    rt.block_on(async move {
        let Ok(listener) = tokio::net::TcpListener::from_std(std_listener) else {
            return;
        };
        let ctx = HttpContext {
            stop_flag,
            app,
            device_mgr,
            state,
            seq,
        };
        let router = build_router(ctx);
        let _ = axum::serve(listener, router)
            .with_graceful_shutdown(async move {
                let _ = shutdown_rx.await;
            })
            .await;
    });

    rt.shutdown_timeout(Duration::from_secs(2));
}

fn build_router(ctx: HttpContext) -> Router {
    Router::new()
        .route("/", get(handle_health))
        .route("/health", get(handle_health))
        .route(
            "/mcp",
            post(handle_mcp_post)
                .get(handle_mcp_get)
                .delete(handle_mcp_delete),
        )
        .route("/sse", get(handle_legacy_sse))
        .route("/messages", post(handle_legacy_messages))
        .fallback(handle_not_found)
        .layer(middleware::from_fn(cors_and_origin_guard))
        .with_state(ctx)
}

pub(crate) fn is_allowed_origin(origin: &str) -> bool {
    let trimmed = origin.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("null") {
        return true;
    }
    let Ok(parsed) = Url::parse(trimmed) else {
        return false;
    };
    if !matches!(parsed.scheme(), "http" | "https" | "tauri") {
        return false;
    }
    match parsed.host() {
        Some(Host::Domain(domain)) => {
            domain.eq_ignore_ascii_case("localhost")
                || domain.eq_ignore_ascii_case("tauri.localhost")
        }
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

fn apply_cors_headers(headers: &mut HeaderMap, origin_hdr: Option<&str>) {
    let allow_origin = origin_hdr
        .filter(|o| is_allowed_origin(o))
        .and_then(|o| HeaderValue::from_str(o).ok())
        .unwrap_or_else(|| HeaderValue::from_static("*"));
    headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, allow_origin);
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, DELETE, OPTIONS"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static(
            "Content-Type, Accept, Mcp-Session-Id, Mcp-Protocol-Version, Last-Event-ID",
        ),
    );
    headers.insert(
        header::ACCESS_CONTROL_EXPOSE_HEADERS,
        HeaderValue::from_static("Mcp-Session-Id, Mcp-Protocol-Version"),
    );
}

async fn cors_and_origin_guard(req: Request, next: Next) -> Response {
    let origin_hdr = req
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);

    if let Some(ref origin) = origin_hdr {
        if !is_allowed_origin(origin) {
            let mut resp = (
                StatusCode::FORBIDDEN,
                Json(json!({ "error": "Forbidden Origin (localhost only)" })),
            )
                .into_response();
            apply_cors_headers(resp.headers_mut(), None);
            return resp;
        }
    }

    if req.method() == Method::OPTIONS {
        let mut resp = StatusCode::NO_CONTENT.into_response();
        apply_cors_headers(resp.headers_mut(), origin_hdr.as_deref());
        return resp;
    }

    let mut resp = next.run(req).await;
    apply_cors_headers(resp.headers_mut(), origin_hdr.as_deref());
    resp
}

async fn handle_health(State(ctx): State<HttpContext>) -> impl IntoResponse {
    let status = build_status(&ctx.state);
    let snap = ctx.device_mgr.snapshot();
    Json(json!({
        "status": "ok",
        "server": SERVER_NAME,
        "version": SERVER_VERSION,
        "transports": {
            "streamable_http": status.endpoint_url,
            "legacy_sse": status.sse_url,
            "stdio_command": [status.executable_path, "--mcp-stdio", "--port", status.port.to_string()],
        },
        "permissions": {
            "allow_control": status.allow_control,
            "allow_raw_hex": status.allow_raw_hex,
        },
        "device": {
            "connected": snap.connection.connected,
            "is_mock": snap.connection.is_mock,
            "port_name": snap.connection.port_name,
            "output_on": snap.latest_telemetry.as_ref().map(|t| t.output_on).unwrap_or(false),
        }
    }))
}

async fn dispatch_blocking(ctx: &HttpContext, incoming: Value) -> Option<Value> {
    let app = ctx.app.clone();
    let device_mgr = Arc::clone(&ctx.device_mgr);
    let state = Arc::clone(&ctx.state);
    let seq = Arc::clone(&ctx.seq);
    let stop_flag = Arc::clone(&ctx.stop_flag);
    tokio::task::spawn_blocking(move || {
        dispatch_jsonrpc_value(&incoming, &app, &device_mgr, &state, &seq, &stop_flag)
    })
    .await
    .ok()
    .flatten()
}

// MCP Streamable HTTP (2025-03-26 / 2025-06-18)
async fn handle_mcp_post(
    State(ctx): State<HttpContext>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let incoming: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => {
            let err = jsonrpc_error(Value::Null, -32700, format!("Parse error: {e}"));
            return (StatusCode::BAD_REQUEST, Json(err)).into_response();
        }
    };

    let is_init = contains_initialize(&incoming);
    let session_id = headers
        .get(&HEADER_MCP_SESSION_ID)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
        .or_else(|| {
            if is_init {
                Some(format!(
                    "axpp-{:x}-{}",
                    now_ms(),
                    ctx.seq.fetch_add(1, Ordering::Relaxed)
                ))
            } else {
                None
            }
        });

    let mut resp = match dispatch_blocking(&ctx, incoming).await {
        Some(val) => (StatusCode::OK, Json(val)).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    };

    if let Some(sid) = session_id {
        if let Ok(val) = HeaderValue::from_str(&sid) {
            resp.headers_mut().insert(HEADER_MCP_SESSION_ID, val);
        }
    }
    resp
}

async fn handle_mcp_get(State(ctx): State<HttpContext>, headers: HeaderMap) -> Response {
    let wants_sse = headers
        .get(header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .map(|a| a.to_ascii_lowercase().contains("text/event-stream"))
        .unwrap_or(false);

    if !wants_sse {
        let mut resp = (
            StatusCode::METHOD_NOT_ALLOWED,
            Json(json!({
                "error": "Use POST /mcp for JSON-RPC requests or Accept: text/event-stream"
            })),
        )
            .into_response();
        resp.headers_mut().insert(
            header::ALLOW,
            HeaderValue::from_static("POST, GET, DELETE, OPTIONS"),
        );
        return resp;
    }

    let (tx, rx) = tokio_mpsc::unbounded_channel::<String>();
    {
        let mut s = ctx.state.lock().unwrap();
        s.mcp_stream_senders.retain(|sender| !sender.is_closed());
        s.mcp_stream_senders.push(tx);
    }

    let stream = SseSessionStream {
        initial: Some(Event::default().comment("connected")),
        rx,
        cleanup: None,
    };
    let mut resp = Sse::new(stream)
        .keep_alive(
            KeepAlive::new()
                .interval(Duration::from_secs(15))
                .text("keepalive"),
        )
        .into_response();
    resp.headers_mut()
        .insert(HEADER_X_ACCEL_BUFFERING, HeaderValue::from_static("no"));
    resp
}

async fn handle_mcp_delete(State(ctx): State<HttpContext>, headers: HeaderMap) -> StatusCode {
    if let Some(sid) = headers
        .get(&HEADER_MCP_SESSION_ID)
        .and_then(|v| v.to_str().ok())
    {
        let removed = ctx.state.lock().unwrap().sse_sessions.remove(sid).is_some();
        if removed {
            let _ = ctx.app.emit("mcp-state", &build_status(&ctx.state));
        }
    }
    StatusCode::NO_CONTENT
}

// Legacy MCP HTTP + SSE (2024-11-05)
async fn handle_legacy_sse(State(ctx): State<HttpContext>) -> Response {
    let session_id = format!(
        "sse-{:x}-{}",
        now_ms(),
        ctx.seq.fetch_add(1, Ordering::Relaxed)
    );
    let (tx, rx) = tokio_mpsc::unbounded_channel::<String>();
    {
        let mut s = ctx.state.lock().unwrap();
        s.sse_sessions.insert(session_id.clone(), tx);
    }
    let _ = ctx.app.emit("mcp-state", &build_status(&ctx.state));

    let stream = SseSessionStream {
        initial: Some(
            Event::default()
                .event("endpoint")
                .data(format!("/messages?sessionId={session_id}")),
        ),
        rx,
        cleanup: Some((session_id, ctx.app.clone(), Arc::clone(&ctx.state))),
    };

    let mut resp = Sse::new(stream)
        .keep_alive(
            KeepAlive::new()
                .interval(Duration::from_secs(15))
                .text("keepalive"),
        )
        .into_response();
    resp.headers_mut()
        .insert(HEADER_X_ACCEL_BUFFERING, HeaderValue::from_static("no"));
    resp
}

async fn handle_legacy_messages(
    State(ctx): State<HttpContext>,
    Query(query): Query<HashMap<String, String>>,
    body: Bytes,
) -> Response {
    let Some(sid) = query.get("sessionId") else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Missing sessionId query parameter" })),
        )
            .into_response();
    };

    let tx_opt = {
        let s = ctx.state.lock().unwrap();
        s.sse_sessions.get(sid).cloned()
    };
    let Some(tx) = tx_opt else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Unknown or closed SSE sessionId" })),
        )
            .into_response();
    };

    let incoming: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => {
            let err = jsonrpc_error(Value::Null, -32700, format!("Parse error: {e}"));
            return (StatusCode::BAD_REQUEST, Json(err)).into_response();
        }
    };

    if let Some(resp) = dispatch_blocking(&ctx, incoming).await {
        let _ = tx.send(resp.to_string());
    }

    (StatusCode::ACCEPTED, "Accepted").into_response()
}

async fn handle_not_found() -> impl IntoResponse {
    (
        StatusCode::NOT_FOUND,
        Json(json!({
            "error": "Not Found",
            "endpoints": ["/mcp", "/sse", "/messages", "/health"]
        })),
    )
}

/// 带有断连自动清理的 SSE 流适配器
struct SseSessionStream {
    initial: Option<Event>,
    rx: tokio_mpsc::UnboundedReceiver<String>,
    cleanup: Option<(String, AppHandle, Arc<Mutex<McpRuntimeState>>)>,
}

impl Stream for SseSessionStream {
    type Item = Result<Event, Infallible>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        if let Some(ev) = self.initial.take() {
            return Poll::Ready(Some(Ok(ev)));
        }
        match self.rx.poll_recv(cx) {
            Poll::Ready(Some(msg)) => {
                Poll::Ready(Some(Ok(Event::default().event("message").data(msg))))
            }
            Poll::Ready(None) => Poll::Ready(None),
            Poll::Pending => Poll::Pending,
        }
    }
}

impl Drop for SseSessionStream {
    fn drop(&mut self) {
        if let Some((sid, app, state)) = self.cleanup.take() {
            let removed = state.lock().unwrap().sse_sessions.remove(&sid).is_some();
            if removed {
                let _ = app.emit("mcp-state", &build_status(&state));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_origin_validation() {
        assert!(is_allowed_origin(""));
        assert!(is_allowed_origin("null"));
        assert!(is_allowed_origin("http://localhost:1420"));
        assert!(is_allowed_origin("https://localhost"));
        assert!(is_allowed_origin("http://127.0.0.1:19300"));
        assert!(is_allowed_origin("http://[::1]:19300"));
        assert!(is_allowed_origin("tauri://localhost"));
        assert!(is_allowed_origin("http://tauri.localhost"));
        assert!(!is_allowed_origin("https://evil.example.com"));
        assert!(!is_allowed_origin("http://localhost.evil.com"));
        assert!(!is_allowed_origin("ftp://localhost"));
    }
}
