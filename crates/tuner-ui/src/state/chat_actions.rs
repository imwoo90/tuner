//! # Chat, AskQuestion, and File Upload Actions (`state/chat_actions.rs`)
//!
//! ## Overview
//! Handles Draft-to-Session auto-creation (`POST /dashboard/api/sessions`), prompt submission,
//! `/stop` and `/new` handover resets, sequential `AskQuestion` answers, multipart uploads,
//! and theme/language/Inspector toggles.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #chat-actions, #ask-submit, #upload-files, #auto-create-session

use crate::api::http::{api_mutate_json, api_upload_file};
use crate::api::{ActiveAskDto, HitlStartResponse, UploadFileResponse};
use crate::components::chat::slash_menu::parse_builtin_slash_input;
use crate::i18n::{normalize_lang, persist_lang, t};
use crate::state::AppState;
use crate::state::actions::{
    load_sessions, notify_inspector_refresh, refresh_hitl_status, select_session,
};
pub use crate::state::slash_ops::{open_engine_manager, run_builtin_slash, update_composer_config};
use crate::state::studio_state::build_studio_prompt_with_crops;
use crate::utils::dom::{
    apply_theme, now_epoch_ms, post_lang_to_hitl_iframe, scroll_chat_to_bottom,
    sync_textarea_height,
};
use crate::utils::url::derive_auto_topic_title;
use dioxus::prelude::*;
use tuner_proto::dto::{ChatMessageDto, SessionSummaryDto};

/// Opens a specific Inspector tab (`usage`, `cron`, `vault`, `browser`, `security`, `tree`, `engines`).
pub fn open_inspector_tab(mut state: AppState, tab: &str) {
    if tab == "engines" {
        state.engine_manager_open.set(false);
    }
    state.studio.studio_mode.set(false);
    state.inspector_tab.set(tab.into());
    state.inspector_open.set(true);
    state.inspector_mobile_open.set(true);
    state.sidebar_open.set(false);
    notify_inspector_refresh(state);
}

/// Opens the Inspector `browser` tab targeting a specific HITL session `token`.
pub fn open_browser_session(mut state: AppState, token: &str) {
    if !token.is_empty() {
        state.active_browser_token.set(token.to_string());
    }
    state.browser_done_site.set(None);
    state.browser_launch_error.set(String::new());
    open_inspector_tab(state, "browser");
    wasm_bindgen_futures::spawn_local(async move {
        refresh_hitl_status(state).await;
    });
}

/// Launches an isolated HITL remote Chrome session (`POST /dashboard/api/hitl/start`).
pub fn launch_browser_auth(mut state: AppState, target: String, explicit_url: Option<String>) {
    let clean = target.trim().to_string();
    if clean.is_empty() {
        return;
    }
    state.browser_done_site.set(None);
    state.browser_launch_error.set(String::new());
    state.browser_launching.set(true);
    open_inspector_tab(state, "browser");
    let prof = state.inspector_profile_id();
    let csrf = state.csrf_token.peek().clone();
    wasm_bindgen_futures::spawn_local(async move {
        let payload = serde_json::json!({
            "target": clean,
            "url": explicit_url.filter(|u| !u.trim().is_empty()),
            "profile": prof,
        });
        match api_mutate_json("/dashboard/api/hitl/start", "POST", &csrf, &payload).await {
            Ok(res) if res.ok() => {
                if let Some(parsed) = res.json::<HitlStartResponse>()
                    && let Some(sess) = parsed.session
                {
                    state.active_browser_token.set(sess.token.clone());
                    state.hitl_sessions.set(vec![sess]);
                }
                refresh_hitl_status(state).await;
            }
            Ok(res) => {
                let lang = *state.lang.peek();
                let fallback = format!("{} ({})", t(lang, "browserLaunchErr"), res.status);
                state
                    .browser_launch_error
                    .set(res.error_message().unwrap_or(fallback));
            }
            Err(e) => state.browser_launch_error.set(e),
        }
        state.browser_launching.set(false);
    });
}

/// Toggles light/dark theme and persists `"tuner_theme"`.
pub fn toggle_theme(mut state: AppState) {
    let next_dark = !*state.is_dark.peek();
    state.is_dark.set(next_dark);
    apply_theme(if next_dark { "dark" } else { "light" });
}

/// Toggles or sets the active UI language (`ko` <-> `en`) and syncs any open `#hitl-iframe`.
pub fn switch_ui_lang(mut state: AppState, explicit: Option<&str>) {
    let cur = *state.lang.peek();
    let next = explicit.and_then(normalize_lang).unwrap_or_else(|| cur.toggled());
    state.lang.set(next);
    persist_lang(next);
    post_lang_to_hitl_iframe(next.code());
}

/// Appends a local client-side bot notice bubble (used by `/help` and `/lang`).
pub fn append_local_notice(mut state: AppState, markdown: String) {
    let ts = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(now_epoch_ms()))
        .to_iso_string()
        .as_string()
        .unwrap_or_default();
    state.messages.write().push(ChatMessageDto {
        seq: None, session_id: None, timestamp: ts, sender: "bot".into(),
        bot_id: None, bot_name: None, bot_avatar: None, text: markdown,
        is_success: true, error: None, mentioned_bots: Vec::new(),
        mentions_owner: false, files: Vec::new(),
    });
    scroll_chat_to_bottom();
}

/// Ensures an active session exists, auto-creating one on `web` or `tg` when in Draft mode.
pub async fn ensure_active_session(
    mut state: AppState,
    seed_text: &str,
) -> Option<SessionSummaryDto> {
    if let Some(existing) = state.active_session() {
        return Some(existing);
    }
    let files = state.pending_attachments.peek().clone();
    let title = derive_auto_topic_title(seed_text, &files);
    let draft = state.draft.peek().clone();
    let prov = if draft.provider.is_empty() {
        "antigravity".to_string()
    } else {
        draft.provider
    };
    let model = (!draft.model.is_empty()).then_some(draft.model);
    let effort = (!draft.effort.is_empty()).then_some(draft.effort);
    let tr = state.transport_tab.peek().clone();
    let pref_chat = (tr == "tg").then(|| state.preferred_tg_chat_id()).flatten();
    let owner_bot = if tr == "web" { state.draft_owner_bot_id() } else { "default".into() };
    let csrf = state.csrf_token.peek().clone();
    let payload = serde_json::json!({
        "transport": tr,
        "chat_id": pref_chat,
        "silent_greeting": true,
        "topic_name": title,
        "provider": prov,
        "model": model,
        "effort": effort,
        "owner_bot_id": owner_bot,
    });
    let res = api_mutate_json("/dashboard/api/sessions", "POST", &csrf, &payload)
        .await
        .ok()?;
    if !res.ok() {
        return None;
    }
    let created = res.json::<SessionSummaryDto>()?;
    state.needs_onboarding.set(false);
    state.active_session_key.set(created.session_key.clone());
    state.sessions.write().insert(0, created.clone());
    load_sessions(state).await;
    Some(created)
}

/// Sends the current composer prompt (or runs an instant built-in slash command).
pub async fn send_composer_prompt(mut state: AppState) {
    let text = state.composer_text.peek().trim().to_string();
    let has_files = !state.pending_attachments.peek().is_empty();
    let studio_memos = state.studio.memos.peek().clone();
    let has_studio = !studio_memos.is_empty();
    if text.is_empty() && !has_files && !has_studio {
        return;
    }
    if state.ask_state.peek().is_none()
        && !has_files
        && !has_studio
        && let Some((cmd, args)) = parse_builtin_slash_input(&text)
    {
        state.composer_text.set(String::new());
        sync_textarea_height("chat-input", true);
        run_builtin_slash(state, &cmd, &args).await;
        return;
    }
    let seed = if text.is_empty() && has_studio { &studio_memos[0].text } else { &text };
    let Some(sess) = ensure_active_session(state, seed).await else {
        return;
    };
    state.composer_text.set(String::new());
    sync_textarea_height("chat-input", true);
    let csrf = state.csrf_token.peek().clone();
    let final_text = if has_studio {
        build_studio_prompt_with_crops(&csrf, &sess.session_key, &studio_memos, &text).await
    } else {
        text
    };
    let payload = serde_json::json!({ "session_key": sess.session_key, "text": final_text });
    if let Ok(res) = api_mutate_json("/dashboard/api/sessions/send", "POST", &csrf, &payload).await
        && res.ok()
    {
        state.pending_attachments.set(Vec::new());
        if has_studio {
            state.studio.clear_all();
        }
    }
}

/// Sends `/stop` (`POST /dashboard/api/sessions/stop`) for the active session.
pub async fn stop_current_session(state: AppState) {
    let key = state.active_session_key.peek().clone();
    if key.is_empty() {
        return;
    }
    let csrf = state.csrf_token.peek().clone();
    let payload = serde_json::json!({ "session_key": key });
    let _ = api_mutate_json("/dashboard/api/sessions/stop", "POST", &csrf, &payload).await;
}

/// Rotates to a fresh session with context handover (`POST /dashboard/api/sessions/new`).
pub async fn reset_current_session(state: AppState) {
    let Some(sess) = state.active_session() else {
        return;
    };
    let csrf = state.csrf_token.peek().clone();
    let payload = serde_json::json!({ "session_key": sess.session_key });
    if let Ok(res) = api_mutate_json("/dashboard/api/sessions/new", "POST", &csrf, &payload).await
        && res.ok()
    {
        load_sessions(state).await;
        let refreshed = state.active_session().unwrap_or(sess);
        select_session(state, Some(refreshed)).await;
    }
}

/// Submits an interactive `AskQuestion` action (`answer`, `submit`, `prev`, `skip`).
pub async fn submit_ask_action(
    mut state: AppState,
    action: &str,
    answer: Option<String>,
    selected_indices: Vec<usize>,
) {
    let key = state.active_session_key.peek().clone();
    if key.is_empty() {
        return;
    }
    let csrf = state.csrf_token.peek().clone();
    let payload = serde_json::json!({
        "session_key": key,
        "action": action,
        "answer": answer,
        "selected_indices": selected_indices,
    });
    if let Ok(res) = api_mutate_json("/dashboard/api/sessions/ask", "POST", &csrf, &payload).await
        && res.ok()
        && let Some(val) = res.json::<serde_json::Value>()
    {
        if val.get("resolved").and_then(|b| b.as_bool()) == Some(true) {
            state.ask_state.set(None);
        } else if let Some(next_ask) = val
            .get("ask")
            .and_then(|a| serde_json::from_value::<ActiveAskDto>(a.clone()).ok())
        {
            state.ask_state.set(Some(next_ask));
        }
    }
}

/// Uploads a list of browser [`web_sys::File`] items into the active or newly created session.
pub async fn upload_browser_files(mut state: AppState, files: Vec<web_sys::File>) {
    if files.is_empty() {
        return;
    }
    let seed = files[0].name();
    let Some(sess) = ensure_active_session(state, &seed).await else {
        return;
    };
    let csrf = state.csrf_token.peek().clone();
    for file in &files {
        if let Ok(res) = api_upload_file(&csrf, &sess.session_key, file).await
            && res.ok()
            && let Some(up) = res.json::<UploadFileResponse>()
        {
            if !up.pending_attachments.is_empty() {
                state.pending_attachments.set(up.pending_attachments);
            } else if !up.path.is_empty() {
                state.pending_attachments.write().push(up.path);
            }
        }
    }
}
