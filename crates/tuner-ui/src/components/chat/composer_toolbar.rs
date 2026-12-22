//! # Composer Single-Row Toolbar (`components/chat/composer_toolbar.rs`)
//!
//! ## Overview
//! Renders `.composer-toolbar` (`<= 38px` single-row height on 375px/412px mobile) with
//! `#file-upload-input`, `#btn-attach`, `#btn-slash`, `<ProviderSelectChip />`,
//! `<ModelAndEffortChips />`, `#btn-stop`, and `#btn-send`.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #composer-toolbar, #file-upload, #send-stop

use crate::components::chat::model_chips::{ModelAndEffortChips, ProviderSelectChip};
use crate::i18n::{Lang, t};
use crate::state::AppState;
use crate::state::chat_actions::{
    send_composer_prompt, stop_current_session, upload_browser_files,
};
use crate::utils::dom::{click_by_id, focus_by_id};
use dioxus::prelude::*;
use dioxus::web::WebEventExt;
use wasm_bindgen::JsCast;

fn extract_input_files(ev: &FormEvent) -> Vec<web_sys::File> {
    let raw = ev.as_web_event();
    let Some(inp) = raw.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(flist) = inp.files() {
        for idx in 0..flist.length() {
            if let Some(f) = flist.get(idx) {
                out.push(f);
            }
        }
    }
    inp.set_value("");
    out
}

#[component]
fn AttachAndSlashButtons(
    lang: Lang,
    mut slash_open: Signal<bool>,
    mut slash_idx: Signal<usize>,
) -> Element {
    let mut state = use_context::<AppState>();
    rsx! {
        input {
            id: "file-upload-input",
            r#type: "file",
            multiple: true,
            class: "hidden",
            onchange: move |ev| {
                let files = extract_input_files(&ev);
                if !files.is_empty() {
                    wasm_bindgen_futures::spawn_local(async move {
                        upload_browser_files(state, files).await;
                    });
                }
            },
        }
        button {
            id: "btn-attach",
            class: "tool-icon-btn",
            r#type: "button",
            title: "{t(lang, \"attachTitle\")}",
            "aria-label": "{t(lang, \"attachTitle\")}",
            onclick: move |_| click_by_id("file-upload-input"),
            svg {
                width: "15",
                height: "15",
                view_box: "0 0 24 24",
                fill: "none",
                stroke: "currentColor",
                stroke_width: "2",
                stroke_linecap: "round",
                stroke_linejoin: "round",
                path { d: "M21.44 11.05l-9.19 9.19a6 6 0 0 1-8.49-8.49l9.19-9.19a4 4 0 0 1 5.66 5.66l-9.2 9.19a2 2 0 0 1-2.83-2.83l8.49-8.48" }
            }
        }
        button {
            id: "btn-slash",
            class: "tool-icon-btn mono",
            r#type: "button",
            title: "{t(lang, \"slashBtnTitle\")}",
            onclick: move |_| {
                if *slash_open.peek() {
                    slash_open.set(false);
                    return;
                }
                if state.composer_text.peek().trim().is_empty() {
                    state.composer_text.set("/".to_string());
                }
                slash_idx.set(0);
                slash_open.set(true);
                focus_by_id("chat-input");
            },
            "/"
        }
    }
}

/// Renders `.composer-toolbar` inside `.composer-card`.
#[component]
pub fn ComposerToolbar(
    lang: Lang,
    mut slash_open: Signal<bool>,
    slash_idx: Signal<usize>,
) -> Element {
    let state = use_context::<AppState>();
    let managing = *state.engine_manager_open.read();
    let active_sess = state.active_session();
    let draft = state.draft.read().clone();

    let (prov, cur_model, cur_effort) = match &active_sess {
        Some(s) => (
            if s.provider.is_empty() { "antigravity".into() } else { s.provider.clone() },
            s.model.clone(),
            s.effort.clone().unwrap_or_default(),
        ),
        None => (
            if draft.provider.is_empty() { "antigravity".into() } else { draft.provider },
            draft.model,
            draft.effort,
        ),
    };
    let show_stop = !managing && active_sess.is_some_and(|s| s.busy || s.asking);
    let stop_cls = if show_stop { "stop-btn" } else { "stop-btn hidden" };
    let sending = *state.is_sending.read();

    rsx! {
        div { class: "composer-toolbar",
            div { class: "composer-tools-left",
                AttachAndSlashButtons { lang, slash_open, slash_idx }
                span { class: "toolbar-divider" }
                ProviderSelectChip { lang, prov: prov.clone() }
                ModelAndEffortChips { lang, prov, cur_model, cur_effort }
            }
            div { class: "composer-tools-right",
                button {
                    id: "btn-stop",
                    class: "{stop_cls}",
                    r#type: "button",
                    title: "{t(lang, \"stopBtnTitle\")}",
                    onclick: move |_| {
                        wasm_bindgen_futures::spawn_local(async move {
                            stop_current_session(state).await;
                        });
                    },
                    "{t(lang, \"stopBtn\")}"
                }
                button {
                    id: "btn-send",
                    class: "send-btn",
                    r#type: "button",
                    disabled: sending,
                    title: "{t(lang, \"sendBtnTitle\")}",
                    "aria-label": "{t(lang, \"sendBtnTitle\")}",
                    onclick: move |_| {
                        if *state.is_sending.peek() {
                            return;
                        }
                        slash_open.set(false);
                        wasm_bindgen_futures::spawn_local(async move {
                            send_composer_prompt(state).await;
                        });
                    },
                    "↑"
                }
            }
        }
    }
}
