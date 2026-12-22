//! # Session Mutation & File Preview Operations (`state/session_ops.rs`)
//!
//! ## Overview
//! Handles session metadata patching (`pinned`, `archived`, `topic_name`), session deletion,
//! stale session pruning, and sandboxed `/dashboard/api/file` Split-Pane Preview loading.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #session-ops, #pin-archive, #prune-sessions, #file-preview

use crate::api::http::{api_fetch, api_mutate_json};
use crate::i18n::t_vars;
use crate::state::AppState;
use crate::state::actions::{close_mobile_drawers, load_sessions, select_session};
use crate::state::studio_sync::is_studio_artifact_path;
use crate::utils::dom::focus_by_id;
use crate::utils::url::encode_uri_component;
use dioxus::prelude::*;
use gloo_timers::future::TimeoutFuture;
use tuner_proto::dto::SessionSummaryDto;

/// Creates a live Telegram forum topic immediately from the sidebar `+ New Topic` inline form.
pub async fn create_telegram_topic_direct(
    mut state: AppState,
    raw_title: String,
) -> Result<SessionSummaryDto, String> {
    let draft = state.draft.peek().clone();
    let prov = if draft.provider.is_empty() { "antigravity".to_string() } else { draft.provider };
    let title = raw_title.trim().to_string();
    let csrf = state.csrf_token.peek().clone();
    let payload = serde_json::json!({
        "transport": "tg",
        "chat_id": state.preferred_tg_chat_id(),
        "silent_greeting": false,
        "topic_name": (!title.is_empty()).then_some(title),
        "provider": prov,
        "model": (!draft.model.is_empty()).then_some(draft.model),
        "effort": (!draft.effort.is_empty()).then_some(draft.effort),
        "owner_bot_id": "default",
    });
    let res = api_mutate_json("/dashboard/api/sessions", "POST", &csrf, &payload).await?;
    if !res.ok() {
        return Err(res.error_message().unwrap_or_else(|| format!("HTTP {}", res.status)));
    }
    let created = res.json::<SessionSummaryDto>().ok_or_else(|| "Invalid session payload".to_string())?;
    state.tg_topic_creating.set(false);
    state.needs_onboarding.set(false);
    state.office_open.set(false);
    close_mobile_drawers(state);
    {
        let mut list = state.sessions.write();
        if !list.iter().any(|s| s.session_key == created.session_key) {
            list.insert(0, created.clone());
        }
    }
    select_session(state, Some(created.clone())).await;
    focus_by_id("chat-input");
    wasm_bindgen_futures::spawn_local(async move { load_sessions(state).await; });
    Ok(created)
}

/// Patches session metadata (`pinned`, `archived`, `topic_name`, `provider`, `model`, `effort`).
pub async fn patch_session_meta(state: AppState, session_key: &str, patch: serde_json::Value) {
    let mut body = patch;
    if let Some(obj) = body.as_object_mut() {
        obj.insert(
            "session_key".to_string(),
            serde_json::Value::String(session_key.to_string()),
        );
    }
    let csrf = state.csrf_token.peek().clone();
    if let Ok(res) = api_mutate_json("/dashboard/api/sessions/config", "PATCH", &csrf, &body).await
        && res.ok()
    {
        load_sessions(state).await;
    }
}

/// Deletes a session (with `delete_remote_topic: true` on Telegram sessions).
pub async fn delete_session_by_key(mut state: AppState, session_key: String, is_tg: bool) {
    state.confirming_delete_key.set(String::new());
    let csrf = state.csrf_token.peek().clone();
    let payload = serde_json::json!({
        "session_key": session_key,
        "delete_remote_topic": is_tg,
    });
    if let Ok(res) = api_mutate_json("/dashboard/api/sessions", "DELETE", &csrf, &payload).await
        && res.ok()
    {
        let was_active = *state.active_session_key.peek() == session_key;
        load_sessions(state).await;
        if was_active {
            select_session(state, None).await;
        }
    }
}

/// Prunes empty or >30-day unpinned sessions in the active transport tab.
pub async fn prune_old_sessions(mut state: AppState) {
    let csrf = state.csrf_token.peek().clone();
    let tr = state.transport_tab.peek().clone();
    let payload = serde_json::json!({
        "transport": tr,
        "older_than_days": 30,
    });
    let Ok(res) = api_mutate_json("/dashboard/api/sessions/prune", "POST", &csrf, &payload).await
    else {
        return;
    };
    if !res.ok() {
        return;
    }
    let count = res
        .json::<serde_json::Value>()
        .and_then(|v| {
            v.get("pruned_count")
                .or_else(|| v.get("removed_count"))
                .and_then(|n| n.as_u64())
        })
        .unwrap_or(0);
    load_sessions(state).await;
    let lang = *state.lang.peek();
    let cnt_str = count.to_string();
    state
        .prune_toast
        .set(Some(t_vars(lang, "pruneDoneToast", &[("count", &cnt_str)])));
    TimeoutFuture::new(1_800).await;
    state.prune_toast.set(None);
}

/// Fetches `/dashboard/api/file` into `preview_data` and opens the Inspector `preview` tab.
pub fn open_file_preview(mut state: AppState, file_path: String) {
    state.studio.studio_mode.set(is_studio_artifact_path(&file_path));
    state.preview_path.set(file_path.clone());
    state.preview_data.set(None);
    state.inspector_tab.set("preview".to_string());
    state.inspector_open.set(true);
    state.inspector_mobile_open.set(true);
    state.sidebar_open.set(false);
    let prof = state.inspector_profile_id();
    wasm_bindgen_futures::spawn_local(async move {
        let url = format!(
            "/dashboard/api/file?path={}&profile={}",
            encode_uri_component(&file_path),
            encode_uri_component(&prof)
        );
        match api_fetch(&url, "GET", "", None).await {
            Ok(res) if res.ok() => {
                if let Some(dto) = res.json() {
                    state.preview_data.set(Some(Ok(dto)));
                } else {
                    state
                        .preview_data
                        .set(Some(Err("Invalid preview payload".to_string())));
                }
            }
            Ok(res) => {
                let lang = *state.lang.peek();
                let st_str = res.status.to_string();
                let fallback = t_vars(lang, "previewDenied", &[("status", &st_str)]);
                let err = res.error_message().unwrap_or(fallback);
                state.preview_data.set(Some(Err(err)));
            }
            Err(e) => state.preview_data.set(Some(Err(e))),
        }
    });
}
