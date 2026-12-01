//! Multi-Transport Real-Time AI Streaming Layer for vcode Studio.
//!
//! Supports three production real-time AI transports:
//! 1. **SSE (`Server-Sent Events`)** over HTTP/HTTPS (`stream: true`)
//! 2. **WebSocket (`ws://` / `wss://`)** via native `tungstenite` + `rustls`
//! 3. **Socket.IO v4 (`Engine.IO v4` over WebSocket)** with automatic handshake,
//!    ping/pong keepalive (`2` -> `3`), and real-time event streaming (`42[...]`)

use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Instant;
use tauri::{AppHandle, Emitter};
use tungstenite::{Message, client::IntoClientRequest};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamMetrics {
    pub transport: String,
    pub ttft_ms: u64,
    pub chunks: usize,
    pub tok_per_sec: f32,
}

pub fn resolve_transport(mode: &str, api_url: &str) -> &'static str {
    let m = mode.trim().to_ascii_lowercase();
    if m == "socketio" || m == "socket.io" {
        return "socketio";
    }
    if m == "websocket" || m == "ws" {
        return "websocket";
    }
    if m == "sse" {
        return "sse";
    }
    // Auto-detect from URL scheme / path
    let lower = api_url.to_ascii_lowercase();
    if lower.starts_with("socketio://") || lower.contains("/socket.io") {
        "socketio"
    } else if lower.starts_with("ws://") || lower.starts_with("wss://") {
        "websocket"
    } else {
        "sse"
    }
}

/// Stream via HTTP/HTTPS Server-Sent Events (`stream: true`) with JSON fallback.
pub fn stream_via_sse(
    app: &AppHandle,
    cancel: &Arc<AtomicBool>,
    api_url: &str,
    api_key: &str,
    body: &serde_json::Value,
) -> Result<String, String> {
    let started = Instant::now();
    let _ = app.emit("ai-stream-status", "SSE • Connecting...");

    let agent = ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .timeout_global(Some(std::time::Duration::from_secs(120)))
            .build(),
    );

    let mut builder = agent
        .post(api_url)
        .header("Content-Type", "application/json")
        .header("Accept", "text/event-stream")
        .header("HTTP-Referer", "https://vcode.studio")
        .header("X-Title", "vcode Studio");
    if !api_key.trim().is_empty() {
        builder = builder.header("Authorization", &format!("Bearer {}", api_key.trim()));
    }

    let resp = builder.send_json(body).map_err(|e| {
        let msg = e.to_string();
        if (api_url.contains("127.0.0.1") || api_url.contains("localhost"))
            && (msg.contains("10061") || msg.contains("refused"))
        {
            format!(
                "Local AI server is not running at `{api_url}`. Start Ollama locally, or open Settings (Ctrl+,) → AI & Providers and switch back to OpenRouter."
            )
        } else {
            format!("SSE request to `{api_url}` failed: {msg}")
        }
    })?;

    let _ = app.emit("ai-stream-status", "SSE • Streaming...");

    let reader = BufReader::new(resp.into_body().into_reader());
    let mut full_raw = String::new();
    let mut saw_sse = false;
    let mut fallback_json = String::new();
    let mut chunks = 0usize;
    let mut ttft_ms = 0u64;

    for line_res in reader.lines() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let Ok(line) = line_res else { break };
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with(':') {
            continue;
        }
        if let Some(data) = trimmed.strip_prefix("data:") {
            saw_sse = true;
            let payload = data.trim();
            if payload == "[DONE]" {
                break;
            }
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(payload) {
                if let Some(delta) = extract_delta_text(&v) {
                    if !delta.is_empty() {
                        if chunks == 0 {
                            ttft_ms = started.elapsed().as_millis() as u64;
                        }
                        chunks += 1;
                        full_raw.push_str(&delta);
                        let _ = app.emit("ai-stream-delta", &delta);
                        emit_metrics(app, "SSE", ttft_ms, chunks, started);
                    }
                }
            }
        } else if !saw_sse {
            fallback_json.push_str(trimmed);
        }
    }

    if !saw_sse && !fallback_json.is_empty() {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&fallback_json) {
            if let Some(content) = v
                .pointer("/choices/0/message/content")
                .and_then(|c| c.as_str())
            {
                ttft_ms = started.elapsed().as_millis() as u64;
                full_raw = content.to_owned();
                let _ = app.emit("ai-stream-delta", content);
                emit_metrics(app, "HTTP", ttft_ms, 1, started);
            }
        }
    }

    Ok(full_raw)
}

/// Stream via native WebSocket (`ws://` or `wss://`).
pub fn stream_via_websocket(
    app: &AppHandle,
    cancel: &Arc<AtomicBool>,
    api_url: &str,
    api_key: &str,
    body: &serde_json::Value,
) -> Result<String, String> {
    let started = Instant::now();
    let ws_url = normalize_ws_url(api_url);
    let _ = app.emit("ai-stream-status", "WebSocket • Connecting...");

    let mut req = ws_url
        .as_str()
        .into_client_request()
        .map_err(|e| format!("Invalid WebSocket URL `{ws_url}`: {e}"))?;
    if !api_key.trim().is_empty() {
        if let Ok(val) = format!("Bearer {}", api_key.trim()).parse() {
            req.headers_mut().insert("Authorization", val);
        }
    }

    let (mut socket, _) = tungstenite::connect(req)
        .map_err(|e| format!("WebSocket connection to `{ws_url}` failed: {e}"))?;

    let _ = app.emit("ai-stream-status", "WebSocket • Streaming...");
    let payload_str = serde_json::to_string(body).map_err(|e| e.to_string())?;
    socket
        .send(Message::Text(payload_str.into()))
        .map_err(|e| format!("WebSocket send failed: {e}"))?;

    let mut full_raw = String::new();
    let mut chunks = 0usize;
    let mut ttft_ms = 0u64;

    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = socket.close(None);
            break;
        }
        match socket.read() {
            Ok(Message::Text(txt)) => {
                let s = txt.as_str().trim();
                if s == "[DONE]" {
                    break;
                }
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(s) {
                    if v.get("done").and_then(|d| d.as_bool()) == Some(true)
                        || v.get("type").and_then(|t| t.as_str()) == Some("done")
                    {
                        break;
                    }
                    if let Some(delta) = extract_delta_text(&v) {
                        if !delta.is_empty() {
                            if chunks == 0 {
                                ttft_ms = started.elapsed().as_millis() as u64;
                            }
                            chunks += 1;
                            full_raw.push_str(&delta);
                            let _ = app.emit("ai-stream-delta", &delta);
                            emit_metrics(app, "WebSocket", ttft_ms, chunks, started);
                        }
                    }
                } else if !s.is_empty() {
                    if chunks == 0 {
                        ttft_ms = started.elapsed().as_millis() as u64;
                    }
                    chunks += 1;
                    full_raw.push_str(s);
                    let _ = app.emit("ai-stream-delta", s);
                    emit_metrics(app, "WebSocket", ttft_ms, chunks, started);
                }
            }
            Ok(Message::Ping(p)) => {
                let _ = socket.send(Message::Pong(p));
            }
            Ok(Message::Close(_)) => break,
            Err(_) => break,
            _ => {}
        }
    }

    Ok(full_raw)
}

/// Stream via Socket.IO v4 (`Engine.IO v4` over WebSocket).
pub fn stream_via_socketio(
    app: &AppHandle,
    cancel: &Arc<AtomicBool>,
    api_url: &str,
    api_key: &str,
    event_name: &str,
    body: &serde_json::Value,
) -> Result<String, String> {
    let started = Instant::now();
    let ws_url = build_socketio_ws_url(api_url);
    let _ = app.emit("ai-stream-status", "Socket.IO v4 • Handshaking...");

    let mut req = ws_url
        .as_str()
        .into_client_request()
        .map_err(|e| format!("Invalid Socket.IO URL `{ws_url}`: {e}"))?;
    if !api_key.trim().is_empty() {
        if let Ok(val) = format!("Bearer {}", api_key.trim()).parse() {
            req.headers_mut().insert("Authorization", val);
        }
    }

    let (mut socket, _) = tungstenite::connect(req)
        .map_err(|e| format!("Socket.IO connection to `{ws_url}` failed: {e}"))?;

    let mut connected_ns = false;
    let mut full_raw = String::new();
    let mut chunks = 0usize;
    let mut ttft_ms = 0u64;
    let ev = if event_name.trim().is_empty() {
        "ai:chat"
    } else {
        event_name.trim()
    };

    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = socket.close(None);
            break;
        }
        match socket.read() {
            Ok(Message::Text(txt)) => {
                let s = txt.as_str();
                if s.starts_with('0') {
                    // Engine.IO OPEN -> send Socket.IO CONNECT (`40`) with auth token
                    let auth_pkt = if api_key.trim().is_empty() {
                        "40".to_owned()
                    } else {
                        format!("40{}", serde_json::json!({ "token": api_key.trim() }))
                    };
                    socket
                        .send(Message::Text(auth_pkt.into()))
                        .map_err(|e| format!("Socket.IO connect failed: {e}"))?;
                } else if s == "2" {
                    // Engine.IO PING -> reply PONG (`3`)
                    let _ = socket.send(Message::Text("3".into()));
                } else if s.starts_with("40") && !connected_ns {
                    connected_ns = true;
                    let _ = app.emit("ai-stream-status", "Socket.IO v4 • Streaming...");
                    let emit_pkt = format!("42{}", serde_json::json!([ev, body]));
                    socket
                        .send(Message::Text(emit_pkt.into()))
                        .map_err(|e| format!("Socket.IO emit failed: {e}"))?;
                } else if let Some(json_arr) = s.strip_prefix("42") {
                    if let Ok(arr) = serde_json::from_str::<serde_json::Value>(json_arr) {
                        let evt_name = arr.get(0).and_then(|v| v.as_str()).unwrap_or("");
                        let payload = arr.get(1);
                        if matches!(evt_name, "ai:done" | "done" | "end" | "complete") {
                            break;
                        }
                        if matches!(evt_name, "ai:error" | "error") {
                            let err_msg = payload
                                .and_then(|p| p.as_str())
                                .unwrap_or("Socket.IO server returned error");
                            return Err(err_msg.to_owned());
                        }
                        if let Some(p) = payload {
                            let delta = p
                                .as_str()
                                .map(|x| x.to_owned())
                                .or_else(|| extract_delta_text(p));
                            if let Some(d) = delta {
                                if !d.is_empty() {
                                    if chunks == 0 {
                                        ttft_ms = started.elapsed().as_millis() as u64;
                                    }
                                    chunks += 1;
                                    full_raw.push_str(&d);
                                    let _ = app.emit("ai-stream-delta", &d);
                                    emit_metrics(app, "Socket.IO", ttft_ms, chunks, started);
                                }
                            }
                        }
                    }
                }
            }
            Ok(Message::Ping(p)) => {
                let _ = socket.send(Message::Pong(p));
            }
            Ok(Message::Close(_)) => break,
            Err(_) => break,
            _ => {}
        }
    }

    Ok(full_raw)
}

fn extract_delta_text(v: &serde_json::Value) -> Option<String> {
    if let Some(s) = v.pointer("/choices/0/delta/content").and_then(|c| c.as_str()) {
        return Some(s.to_owned());
    }
    if let Some(s) = v.get("delta").and_then(|c| c.as_str()) {
        return Some(s.to_owned());
    }
    if let Some(s) = v.get("token").and_then(|c| c.as_str()) {
        return Some(s.to_owned());
    }
    if let Some(s) = v.get("content").and_then(|c| c.as_str()) {
        return Some(s.to_owned());
    }
    if let Some(s) = v.get("text").and_then(|c| c.as_str()) {
        return Some(s.to_owned());
    }
    None
}

fn normalize_ws_url(url: &str) -> String {
    if let Some(rest) = url.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = url.strip_prefix("http://") {
        format!("ws://{rest}")
    } else if let Some(rest) = url.strip_prefix("socketio://") {
        format!("ws://{rest}")
    } else {
        url.to_owned()
    }
}

fn build_socketio_ws_url(url: &str) -> String {
    let base = normalize_ws_url(url).trim_end_matches('/').to_owned();
    if base.contains("EIO=") {
        base
    } else if base.contains("/socket.io") {
        format!("{base}/?EIO=4&transport=websocket")
    } else {
        format!("{base}/socket.io/?EIO=4&transport=websocket")
    }
}

fn emit_metrics(app: &AppHandle, transport: &str, ttft_ms: u64, chunks: usize, started: Instant) {
    let secs = started.elapsed().as_secs_f32().max(0.05);
    let _ = app.emit(
        "ai-stream-metrics",
        StreamMetrics {
            transport: transport.to_owned(),
            ttft_ms,
            chunks,
            tok_per_sec: (chunks as f32 / secs * 10.0).round() / 10.0,
        },
    );
}
