//! # In-Dashboard HITL Remote Browser Control API (`api_hitl.rs`)
//!
//! ## Overview
//! Exposes active `/auth/:token` Web-in-Web Human-in-the-Loop browser sessions to
//! authenticated Dashboard clients and allows launching on-demand remote Chrome
//! authentication sessions (`tuner --vault auth`) directly from the Dashboard UI.
//!
//! ## Search Tags
//! #web-hitl, #remote-browser, #vault-auth-ui

use super::auth_http::{json_err, require_auth, require_mutation_auth};
use super::{resolve_ctx, WebAppCtx};
use crate::security::vault_auth::cdp_state::validate_http_url;
use crate::security::vault_auth::options::canonical_storage_slug;
use crate::security::vault_auth::proxy::{list_active_auth_sessions, ActiveAuthSessionInfo};
use axum::{
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Extension, Json,
};
use serde::Deserialize;
use std::collections::HashSet;
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Lists active HITL remote browser sessions (`GET /dashboard/api/hitl`).
pub async fn handle_hitl_status(
    ext: Option<Extension<Arc<WebAppCtx>>>,
    headers: HeaderMap,
) -> Response {
    let ctx = match resolve_ctx(ext) {
        Ok(c) => c,
        Err(r) => return *r,
    };
    if let Err(r) = require_auth(&ctx, &headers).await {
        return *r;
    }
    let sessions = list_active_auth_sessions().await;
    Json(serde_json::json!({
        "active": !sessions.is_empty(),
        "sessions": sessions
    }))
    .into_response()
}

/// Request payload for `POST /dashboard/api/hitl/start`.
#[derive(Deserialize)]
pub struct StartHitlPayload {
    /// Vault `site_key` slug (e.g. `github`) or `https://...` URL.
    pub target: String,
    /// Optional explicit start URL when `target` is a new `site_key` not yet in Vault.
    #[serde(default)]
    pub url: Option<String>,
    /// Optional session TTL in seconds (`60..=1800`, default `600`).
    #[serde(default = "default_hitl_ttl")]
    pub ttl_secs: u64,
    /// Optional target profile slug (`default`, etc.).
    #[serde(default)]
    pub profile: Option<String>,
}

fn default_hitl_ttl() -> u64 {
    600
}

fn build_vault_auth_args(profile: &str, payload: &StartHitlPayload) -> Result<Vec<String>, String> {
    let raw = payload.target.trim();
    if raw.is_empty() {
        return Err("Target site_key or URL is required".to_string());
    }
    let ttl = payload.ttl_secs.clamp(60, 1800).to_string();
    let mut args = vec!["--profile".to_string(), profile.to_string(), "--vault".to_string(), "auth".to_string()];
    if raw.starts_with("http://") || raw.starts_with("https://") {
        let valid_url = validate_http_url(raw)?;
        args.push(valid_url);
    } else {
        let slug = canonical_storage_slug(raw);
        if slug.is_empty() || slug == "site" && raw != "site" {
            return Err("Invalid site_key format".to_string());
        }
        args.push(slug);
        if let Some(u) = payload.url.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let valid_url = validate_http_url(u)?;
            args.push("--url".to_string());
            args.push(valid_url);
        }
    }
    args.push("--ttl".to_string());
    args.push(ttl);
    args.push("--no-tunnel".to_string());
    Ok(args)
}

async fn wait_for_hitl_route(
    mut child: tokio::process::Child,
    known: HashSet<String>,
) -> Result<ActiveAuthSessionInfo, (StatusCode, String)> {
    let deadline = Instant::now() + Duration::from_secs(12);
    while Instant::now() < deadline {
        if let Ok(Some(status)) = child.try_wait() {
            return Err((
                StatusCode::BAD_REQUEST,
                format!("Remote browser exited early ({status}). Ensure URL is configured in Vault or provide https:// URL."),
            ));
        }
        let now_list = list_active_auth_sessions().await;
        if let Some(found) = now_list.iter().find(|s| !known.contains(&s.token)) {
            let info = found.clone();
            tokio::spawn(async move {
                let _ = child.wait().await;
            });
            return Ok(info);
        }
        tokio::time::sleep(Duration::from_millis(180)).await;
    }
    let _ = child.kill().await;
    Err((
        StatusCode::GATEWAY_TIMEOUT,
        "Timed out waiting for remote Chrome display to initialize".to_string(),
    ))
}

/// Spawns `tuner --vault auth` for `payload` and resolves its registered [`ActiveAuthSessionInfo`].
pub async fn launch_hitl_session(
    profile: &str,
    payload: &StartHitlPayload,
) -> Result<ActiveAuthSessionInfo, (StatusCode, String)> {
    let before = list_active_auth_sessions().await;
    if before.len() >= 2 {
        return Err((
            StatusCode::CONFLICT,
            "Maximum concurrent remote browser sessions (2) already active".to_string(),
        ));
    }
    let cli_args = build_vault_auth_args(profile, payload).map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    let exe = std::env::current_exe()
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "Failed to resolve tuner executable".to_string()))?;
    let known: HashSet<String> = before.into_iter().map(|s| s.token).collect();
    let child = tokio::process::Command::new(exe)
        .args(&cli_args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Failed to launch browser auth: {e}")))?;
    wait_for_hitl_route(child, known).await
}

/// Spawns a background `tuner --vault auth` session and waits for its `/auth/:token` route (`POST /dashboard/api/hitl/start`).
pub async fn handle_hitl_start(
    ext: Option<Extension<Arc<WebAppCtx>>>,
    headers: HeaderMap,
    Json(payload): Json<StartHitlPayload>,
) -> Response {
    let ctx = match resolve_ctx(ext) {
        Ok(c) => c,
        Err(r) => return *r,
    };
    if let Err(r) = require_mutation_auth(&ctx, &headers).await {
        return *r;
    }
    let (prof, _, _) = super::office::bots::resolve_profile_dirs(&ctx, payload.profile.as_deref());
    match launch_hitl_session(&prof, &payload).await {
        Ok(info) => (StatusCode::CREATED, Json(serde_json::json!({ "ok": true, "session": info }))).into_response(),
        Err((code, msg)) => json_err(code, &msg),
    }
}
