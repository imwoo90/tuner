//! # Prompt Submission, Send Lock & Optimistic UI (`state/send_actions.rs`)
//!
//! ## Overview
//! Serializes prompt submission with an RAII `is_sending` guard to prevent Enter-mash duplicate
//! topics, renders instant optimistic user bubbles before WS echo deduplication, and auto-creates
//! Draft-first `web` or `tg` sessions without blocking on full sidebar reloads.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #send-actions, #optimistic-ui, #send-lock, #auto-create-session

use crate::api::http::api_mutate_json;
use crate::components::chat::slash_menu::parse_builtin_slash_input;
use crate::i18n::t;
use crate::state::AppState;
use crate::state::actions::load_sessions;
use crate::state::slash_ops::run_builtin_slash;
use crate::state::studio_state::build_studio_prompt_with_crops;
use crate::utils::dom::{now_epoch_ms, scroll_chat_to_bottom, sync_textarea_height};
use crate::utils::url::derive_auto_topic_title;
use dioxus::prelude::*;
use tuner_proto::dto::{ChatMessageDto, SessionSummaryDto};

struct SendingGuard(Signal<bool>);
impl Drop for SendingGuard {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

/// Returns `true` when `text` should render an instant optimistic user bubble before WS echo.
pub fn should_optimistic_echo(text: &str) -> bool {
    let t = text.trim();
    !t.is_empty() && !t.starts_with("@model") && (!t.starts_with('@') || t.contains(char::is_whitespace))
}

fn push_optimistic_user_bubble(mut state: AppState, text: &str) {
    let ts = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(now_epoch_ms()))
        .to_iso_string()
        .as_string()
        .unwrap_or_default();
    state.messages.write().push(ChatMessageDto {
        seq: None,
        session_id: None,
        timestamp: ts,
        sender: "user".into(),
        bot_id: None,
        bot_name: None,
        bot_avatar: None,
        text: text.to_string(),
        is_success: true,
        error: None,
        mentioned_bots: Vec::new(),
        mentions_owner: false,
        files: Vec::new(),
    });
    state.pending_user_echoes.write().push(text.to_string());
    scroll_chat_to_bottom();
}

fn rollback_optimistic_send(
    mut state: AppState,
    prev_text: String,
    echoed: Option<&str>,
    err: String,
) {
    if let Some(txt) = echoed {
        let mut msgs = state.messages.write();
        if msgs.last().is_some_and(|m| m.sender == "user" && m.text == txt) {
            msgs.pop();
        }
        let mut echoes = state.pending_user_echoes.write();
        if let Some(pos) = echoes.iter().rposition(|e| e == txt) {
            echoes.remove(pos);
        }
    }
    if state.composer_text.peek().is_empty() && !prev_text.is_empty() {
        state.composer_text.set(prev_text);
        sync_textarea_height("chat-input", false);
    }
    state.composer_error.set(Some(err));
}

fn set_local_session_busy(mut state: AppState, sk: &str, busy: bool) {
    if let Some(s) = state.sessions.write().iter_mut().find(|s| s.session_key == sk) {
        s.busy = busy;
    }
}

async fn ensure_active_session_inner(
    mut state: AppState,
    seed_text: &str,
    mark_busy: bool,
) -> Result<(SessionSummaryDto, bool), String> {
    if let Some(existing) = state.active_session() {
        return Ok((existing, false));
    }
    let files = state.pending_attachments.peek().clone();
    let title = derive_auto_topic_title(seed_text, &files);
    let draft = state.draft.peek().clone();
    let prov = if draft.provider.is_empty() { "antigravity".to_string() } else { draft.provider };
    let tr = state.transport_tab.peek().clone();
    let pref_chat = (tr == "tg").then(|| state.preferred_tg_chat_id()).flatten();
    let owner_bot = if tr == "web" { state.draft_owner_bot_id() } else { "default".into() };
    let csrf = state.csrf_token.peek().clone();
    let payload = serde_json::json!({
        "transport": tr, "chat_id": pref_chat, "silent_greeting": true, "topic_name": title,
        "provider": prov, "model": (!draft.model.is_empty()).then_some(draft.model),
        "effort": (!draft.effort.is_empty()).then_some(draft.effort), "owner_bot_id": owner_bot,
    });
    let res = api_mutate_json("/dashboard/api/sessions", "POST", &csrf, &payload).await?;
    if !res.ok() {
        return Err(res.error_message().unwrap_or_else(|| format!("HTTP {}", res.status)));
    }
    let mut created = res
        .json::<SessionSummaryDto>()
        .ok_or_else(|| "Invalid session payload".to_string())?;
    if mark_busy {
        created.busy = true;
    }
    state.needs_onboarding.set(false);
    if state.active_session_key.peek().is_empty() {
        state.active_session_key.set(created.session_key.clone());
    }
    {
        let mut list = state.sessions.write();
        if !list.iter().any(|s| s.session_key == created.session_key) {
            list.insert(0, created.clone());
        }
    }
    Ok((created, true))
}

/// Ensures an active session exists, returning an error message if auto-creation fails.
pub async fn ensure_active_session_result(
    state: AppState,
    seed_text: &str,
) -> Result<SessionSummaryDto, String> {
    let (created, is_new) = ensure_active_session_inner(state, seed_text, false).await?;
    if is_new {
        wasm_bindgen_futures::spawn_local(async move {
            load_sessions(state).await;
        });
    }
    Ok(created)
}

/// Ensures an active session exists, auto-creating one on `web` or `tg` when in Draft mode.
pub async fn ensure_active_session(
    state: AppState,
    seed_text: &str,
) -> Option<SessionSummaryDto> {
    ensure_active_session_result(state, seed_text).await.ok()
}

async fn dispatch_prompt_payload(
    mut state: AppState,
    sess: SessionSummaryDto,
    is_new: bool,
    final_text: String,
    prev_text: String,
    echoed: Option<String>,
    has_studio: bool,
) {
    let csrf = state.csrf_token.peek().clone();
    set_local_session_busy(state, &sess.session_key, true);
    let payload = serde_json::json!({ "session_key": sess.session_key, "text": final_text });
    match api_mutate_json("/dashboard/api/sessions/send", "POST", &csrf, &payload).await {
        Ok(res) if res.ok() => {
            state.pending_attachments.set(Vec::new());
            if has_studio {
                state.studio.clear_all();
            }
            if is_new {
                wasm_bindgen_futures::spawn_local(async move {
                    load_sessions(state).await;
                });
            }
        }
        Ok(res) => {
            set_local_session_busy(state, &sess.session_key, false);
            let fb = t(*state.lang.peek(), "sendFailedFallback").to_string();
            let msg = res.error_message().unwrap_or(fb);
            rollback_optimistic_send(state, prev_text, echoed.as_deref(), msg);
        }
        Err(err) => {
            set_local_session_busy(state, &sess.session_key, false);
            rollback_optimistic_send(state, prev_text, echoed.as_deref(), err);
        }
    }
}

async fn try_run_builtin_slash(
    mut state: AppState,
    text: &str,
    has_files: bool,
    has_studio: bool,
) -> bool {
    if state.ask_state.peek().is_none()
        && !has_files
        && !has_studio
        && let Some((cmd, args)) = parse_builtin_slash_input(text)
    {
        state.composer_text.set(String::new());
        sync_textarea_height("chat-input", true);
        run_builtin_slash(state, &cmd, &args).await;
        return true;
    }
    false
}

/// Sends the current composer prompt (or runs an instant built-in slash command).
pub async fn send_composer_prompt(mut state: AppState) {
    if *state.is_sending.peek() {
        return;
    }
    let text = state.composer_text.peek().trim().to_string();
    let has_files = !state.pending_attachments.peek().is_empty();
    let studio_memos = state.studio.memos.peek().clone();
    let has_studio = !studio_memos.is_empty();
    if (text.is_empty() && !has_files && !has_studio)
        || try_run_builtin_slash(state, &text, has_files, has_studio).await
    {
        return;
    }
    state.is_sending.set(true);
    let _guard = SendingGuard(state.is_sending);
    state.composer_error.set(None);
    let prev_text = text.clone();
    state.composer_text.set(String::new());
    sync_textarea_height("chat-input", true);

    let mut echoed = None;
    if !has_studio && should_optimistic_echo(&text) {
        push_optimistic_user_bubble(state, &text);
        echoed = Some(text.clone());
    }
    let seed = if text.is_empty() && has_studio { &studio_memos[0].text } else { &text };
    let (sess, is_new) = match ensure_active_session_inner(state, seed, true).await {
        Ok(pair) => pair,
        Err(err) => {
            rollback_optimistic_send(state, prev_text, echoed.as_deref(), err);
            return;
        }
    };
    let final_text = if has_studio {
        let csrf = state.csrf_token.peek().clone();
        let built = build_studio_prompt_with_crops(&csrf, &sess.session_key, &studio_memos, &text).await;
        if !built.trim().is_empty() {
            push_optimistic_user_bubble(state, &built);
            echoed = Some(built.clone());
        }
        built
    } else {
        text
    };
    dispatch_prompt_payload(state, sess, is_new, final_text, prev_text, echoed, has_studio).await;
}

#[cfg(test)]
mod tests {
    use super::should_optimistic_echo;

    #[test]
    fn test_optimistic_echo_filter_handles_prompts_and_bare_directives() {
        assert!(should_optimistic_echo("안녕하세요 첫 대화입니다"));
        assert!(should_optimistic_echo("@neon 이거 확인해줘"));
        assert!(should_optimistic_echo("@dev API 스펙 정리해줘"));
        assert!(!should_optimistic_echo(""));
        assert!(!should_optimistic_echo("   "));
        assert!(!should_optimistic_echo("@neon"));
        assert!(!should_optimistic_echo("@model gemini-4-carbon"));
    }
}
