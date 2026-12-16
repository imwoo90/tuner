//! # Dashboard Boot & Browser Event Listeners (`state/boot.rs`)
//!
//! ## Overview
//! Bootstraps `/dashboard` by verifying `GET /dashboard/api/auth/me`, initializing CSRF, language,
//! ready providers, JS interop bridges, responsive `matchMedia` listeners, `postMessage` HITL hooks,
//! Service Worker registration, initial REST hydration, and the `/dashboard/api/ws` stream.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #boot, #auth-me, #viewport-listener, #hitl-postmessage, #service-worker

use crate::api::http::{api_fetch, install_js_bridges};
use crate::api::ws::spawn_ws_client;
use crate::i18n::{detect_initial_lang, persist_lang};
use crate::state::AppState;
use crate::state::actions::{
    ensure_models_loaded, load_sessions, notify_inspector_refresh, refresh_hitl_status,
    refresh_office_state,
};
use crate::state::studio_state::{StudioMemoItem, js_message_to_json};
use crate::state::voice_state::install_voice_js_bridge;
use crate::utils::dom::{
    copy_text_to_clipboard, effective_is_dark_theme, is_compact_mobile_viewport,
    register_service_worker, replace_location,
};
use dioxus::prelude::*;
use tuner_proto::dto::{AuthMeResponse, ModelOptionDto};
use wasm_bindgen::JsCast;
use wasm_bindgen::JsValue;
use wasm_bindgen::closure::Closure;

fn install_resize_listener(mut state: AppState, win: &web_sys::Window) {
    let on_resize = Closure::<dyn FnMut()>::new(move || {
        let narrow = is_compact_mobile_viewport();
        if *state.is_mobile_narrow.peek() != narrow {
            state.is_mobile_narrow.set(narrow);
        }
    });
    let _ = win.add_event_listener_with_callback("resize", on_resize.as_ref().unchecked_ref());
    on_resize.forget();
}

fn handle_hitl_clipboard_msg(win_now: &web_sys::Window, data: &JsValue) {
    if let Ok(txt_val) = js_sys::Reflect::get(data, &JsValue::from_str("text"))
        && let Some(txt) = txt_val.as_string()
        && !txt.is_empty()
    {
        copy_text_to_clipboard(&txt);
        if let Some(doc) = win_now.document()
            && let Ok(Some(el)) = doc.query_selector(".oauth-code-input")
            && let Ok(inp) = el.dyn_into::<web_sys::HtmlInputElement>()
            && inp.value().is_empty()
        {
            inp.set_value(&txt);
            if let Ok(input_ev) = web_sys::Event::new("input") {
                let _ = inp.dispatch_event(&input_ev);
            }
        }
    }
}

fn handle_window_postmessage(mut state: AppState, ev: web_sys::MessageEvent) {
    let Some(win_now) = web_sys::window() else {
        return;
    };
    let Ok(expected_origin) = win_now.location().origin() else {
        return;
    };
    if ev.origin() != expected_origin {
        return;
    };
    let data = ev.data();
    if !data.is_object() {
        return;
    }
    let msg_type = js_sys::Reflect::get(&data, &JsValue::from_str("type"))
        .ok()
        .and_then(|v| v.as_string())
        .unwrap_or_default();
    if msg_type == "tuner_hitl_done" {
        let site = js_sys::Reflect::get(&data, &JsValue::from_str("site_key"))
            .ok()
            .and_then(|v| v.as_string())
            .unwrap_or_else(|| "site".to_string());
        state.browser_done_site.set(Some(site));
        state.active_browser_token.set(String::new());
        state.hitl_sessions.set(Vec::new());
        notify_inspector_refresh(state);
        wasm_bindgen_futures::spawn_local(async move {
            refresh_hitl_status(state).await;
        });
    } else if msg_type == "tuner_hitl_clipboard" {
        handle_hitl_clipboard_msg(&win_now, &data);
    } else if msg_type == "tuner_studio_ready" {
        let next = state.studio.ready_seq.peek().wrapping_add(1);
        state.studio.ready_seq.set(next);
    } else if msg_type == "tuner_studio_memos_changed"
        && let Some(val) = js_message_to_json(&data)
    {
        handle_studio_memos_message(state, &val);
    }
}

fn handle_studio_memos_message(state: AppState, val: &serde_json::Value) {
    let art_path = val
        .get("artifact_path")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| state.preview_path.peek().clone());
    let memos: Vec<StudioMemoItem> = val
        .get("memos")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    let active_id = val
        .get("active_memo_id")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    state
        .studio
        .merge_artifact_memos(&art_path, memos, active_id);
}

/// Clamps a previously selected reasoning effort level to the closest supported level in `efforts`.
pub fn clamp_effort_to_supported(req: &str, efforts: &[String]) -> Option<String> {
    let norm = req.trim().to_ascii_lowercase();
    if norm.is_empty() || efforts.is_empty() {
        return None;
    }
    if efforts.iter().any(|e| e == &norm) {
        return Some(norm);
    }
    let cands: &[&str] = match norm.as_str() {
        "minimal" | "low" => &["minimal", "low", "medium", "high", "xhigh", "max"],
        "medium" => &["medium", "high", "low", "xhigh", "max"],
        "high" => &["high", "medium", "xhigh", "low", "max"],
        "xhigh" | "max" | "ultra" => &["xhigh", "max", "high", "medium", "low"],
        _ => &[],
    };
    cands
        .iter()
        .find_map(|&c| efforts.iter().find(|e| e.as_str() == c).cloned())
}

/// Picks the best default reasoning effort for `(provider, model)` from `AuthMeResponse` and `ModelOptionDto`.
pub fn preferred_effort_for_model(
    me: &AuthMeResponse,
    provider: &str,
    model: &str,
    model_opt: Option<&ModelOptionDto>,
    efforts: &[String],
) -> String {
    if efforts.is_empty() {
        return String::new();
    }
    let same_prov = me.default_provider.as_deref() == Some(provider);
    let same_model = me
        .default_model
        .as_deref()
        .is_none_or(|m| m.is_empty() || m == model);
    if same_prov
        && same_model
        && let Some(ce) = me.default_effort.as_ref().filter(|e| efforts.contains(e))
    {
        return ce.clone();
    }
    if let Some(de) = model_opt
        .and_then(|m| m.default_effort.as_ref())
        .filter(|e| efforts.contains(e))
    {
        return de.clone();
    }
    efforts[0].clone()
}

/// Resets `state.draft` to the authenticated profile's configured `(provider, model, effort)`.
pub fn reset_draft_to_defaults(mut state: AppState) -> String {
    let me = state.auth_me.peek().clone();
    let ready = state.ready_providers.peek().clone();
    let def_prov = me
        .default_provider
        .clone()
        .filter(|s| !s.is_empty())
        .or_else(|| ready.first().cloned())
        .unwrap_or_else(|| "antigravity".to_string());
    let chosen_prov = if !ready.is_empty() && !ready.contains(&def_prov) {
        ready[0].clone()
    } else {
        def_prov
    };
    let matches_def = Some(&chosen_prov) == me.default_provider.as_ref();
    let def_model = if matches_def {
        me.default_model.clone().unwrap_or_default()
    } else {
        String::new()
    };
    let def_effort = if matches_def {
        me.default_effort.clone().unwrap_or_default()
    } else {
        String::new()
    };
    let mut d = state.draft.write();
    d.provider = chosen_prov.clone();
    d.model = def_model;
    d.effort = def_effort;
    chosen_prov
}

fn apply_auth_me_state(mut state: AppState, me: AuthMeResponse) -> String {
    let csrf = me.csrf_token.clone().unwrap_or_default();
    let lang = detect_initial_lang(Some(&me.language));
    persist_lang(lang);
    let ready = me.ready_providers.clone();
    state.csrf_token.set(csrf);
    state.lang.set(lang);
    state.telegram_connected.set(me.telegram_connected);
    state
        .telegram_bot_username
        .set(me.bot_username.clone().unwrap_or_default());
    state.ready_providers.set(ready);
    state.needs_onboarding.set(me.needs_onboarding);
    state.auth_me.set(me);
    state.active_session_key.set(String::new());
    reset_draft_to_defaults(state)
}

/// Runs the one-time Dashboard startup sequence on mount.
pub fn spawn_dashboard_boot(mut state: AppState) {
    install_js_bridges(state.csrf_token);
    install_voice_js_bridge(state);
    if let Some(win) = web_sys::window() {
        install_resize_listener(state, &win);
        let on_msg = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |ev| {
            handle_window_postmessage(state, ev);
        });
        let _ = win.add_event_listener_with_callback("message", on_msg.as_ref().unchecked_ref());
        on_msg.forget();
    }
    state.is_dark.set(effective_is_dark_theme());
    state.is_mobile_narrow.set(is_compact_mobile_viewport());

    wasm_bindgen_futures::spawn_local(async move {
        let Ok(raw) = api_fetch("/dashboard/api/auth/me", "GET", "", None).await else {
            replace_location("/dashboard/login");
            return;
        };
        let Some(me) = raw.json::<AuthMeResponse>() else {
            replace_location("/dashboard/login");
            return;
        };
        if !raw.ok() || !me.authenticated {
            replace_location("/dashboard/login");
            return;
        }
        let chosen_prov = apply_auth_me_state(state, me);
        refresh_office_state(state).await;
        load_sessions(state).await;
        ensure_models_loaded(state, &chosen_prov).await;
        refresh_hitl_status(state).await;
        spawn_ws_client(state);
        register_service_worker();
    });
}

#[cfg(test)]
mod tests {
    use super::{clamp_effort_to_supported, preferred_effort_for_model};
    use tuner_proto::dto::{AuthMeResponse, ModelOptionDto};

    #[test]
    fn test_draft_effort_clamping_and_per_model_default_priority() {
        let claude_effs = vec!["low".into(), "medium".into(), "high".into()];
        assert_eq!(clamp_effort_to_supported("xhigh", &claude_effs).as_deref(), Some("high"));
        assert_eq!(clamp_effort_to_supported("max", &claude_effs).as_deref(), Some("high"));
        assert_eq!(clamp_effort_to_supported("minimal", &claude_effs).as_deref(), Some("low"));

        let me = AuthMeResponse {
            authenticated: true,
            default_provider: Some("antigravity".into()),
            default_model: Some("gemini-4-neon".into()),
            default_effort: Some("medium".into()),
            ..Default::default()
        };
        let opus_opt = ModelOptionDto {
            model: "claude-opus-5-5".into(),
            efforts: claude_effs.clone(),
            default_effort: Some("high".into()),
        };
        assert_eq!(
            preferred_effort_for_model(&me, "antigravity", "claude-opus-5-5", Some(&opus_opt), &claude_effs),
            "high"
        );
        let neon_effs = vec!["high".into(), "xhigh".into(), "medium".into(), "low".into()];
        let neon_opt = ModelOptionDto {
            model: "gemini-4-neon".into(),
            efforts: neon_effs.clone(),
            default_effort: Some("medium".into()),
        };
        assert_eq!(
            preferred_effort_for_model(&me, "antigravity", "gemini-4-neon", Some(&neon_opt), &neon_effs),
            "medium"
        );
    }
}
