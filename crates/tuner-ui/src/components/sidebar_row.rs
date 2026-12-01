//! # Sidebar Session Row Component (`components/sidebar_row.rs`)
//!
//! ## Overview
//! Renders an individual `.session-row` inside `#session-list`, supporting active selection,
//! inline `.rename-input`, pin toggle, archive/restore toggle, and 2-step confirmation deletion.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #sidebar-row, #session-item, #two-step-delete

use crate::components::sidebar_rename::RenameInputRow;
use crate::i18n::{Lang, t, t_vars};
use crate::state::AppState;
use crate::state::actions::{
    close_mobile_drawers, delete_session_by_key, notify_inspector_refresh, patch_session_meta,
    select_session,
};
use crate::utils::url::format_short_model;
use dioxus::prelude::*;
use gloo_timers::future::TimeoutFuture;
use tuner_proto::dto::SessionSummaryDto;

/// Formats a session's display label with localized Web/Telegram fallback when untitled.
pub fn format_session_label(s: &SessionSummaryDto, lang: Lang) -> String {
    if let Some(name) = s.topic_name.as_deref().filter(|n| !n.is_empty()) {
        return name.to_string();
    }
    if s.transport == "web" {
        t_vars(lang, "webTopicFallback", &[("id", &s.topic_id.unwrap_or(0).to_string())])
    } else {
        t_vars(lang, "tgTopicFallback", &[("id", &s.topic_id.unwrap_or(s.chat_id).to_string())])
    }
}

fn handle_delete_session_click(mut state: AppState, sk: String, is_tg: bool) {
    if *state.confirming_delete_key.peek() != sk {
        state.confirming_delete_key.set(sk.clone());
        wasm_bindgen_futures::spawn_local(async move {
            TimeoutFuture::new(3_500).await;
            if *state.confirming_delete_key.peek() == sk {
                state.confirming_delete_key.set(String::new());
            }
        });
        return;
    }
    wasm_bindgen_futures::spawn_local(async move {
        delete_session_by_key(state, sk, is_tg).await;
    });
}

fn spawn_flag_patch(state: AppState, sk: String, field: &'static str, val: bool) {
    wasm_bindgen_futures::spawn_local(async move {
        patch_session_meta(state, &sk, serde_json::json!({ field: val })).await;
    });
}

#[component]
fn SessionRowActions(session: SessionSummaryDto, is_confirming_del: bool) -> Element {
    let mut state = use_context::<AppState>();
    let lang = *state.lang.read();
    let is_tg = session.transport == "tg";
    let pin_cls = if session.pinned { "session-act-btn session-pin-btn pinned" } else { "session-act-btn session-pin-btn" };
    let pin_title = if session.pinned { t(lang, "unpinTopicTitle") } else { t(lang, "pinTopicTitle") };
    let arch_title = if session.archived { t(lang, "unarchiveTopicTitle") } else { t(lang, "archiveTopicTitle") };
    let arch_icon = if session.archived { "↩" } else { "✓" };
    let del_cls = if is_confirming_del { "session-del-btn confirm-del" } else { "session-del-btn" };
    let del_title = if is_tg { t(lang, "deleteTgTopicTitle") } else { t(lang, "deleteWebTopicTitle") };
    let del_txt = if is_confirming_del {
        if is_tg { t(lang, "confirmDeleteTgBtn") } else { t(lang, "confirmDeleteWebBtn") }
    } else {
        "×"
    };

    let (sk_pin, cur_pinned) = (session.session_key.clone(), session.pinned);
    let (sk_arch, cur_archived) = (session.session_key.clone(), session.archived);
    let sk_ren = session.session_key.clone();
    let sk_del = session.session_key;

    rsx! {
        div { class: "session-actions",
            if !is_confirming_del {
                if !cur_archived {
                    button {
                        r#type: "button",
                        class: "{pin_cls}",
                        title: "{pin_title}",
                        onclick: move |ev| {
                            ev.stop_propagation();
                            spawn_flag_patch(state, sk_pin.clone(), "pinned", !cur_pinned);
                        },
                        "📌"
                    }
                }
                button {
                    r#type: "button",
                    class: "session-act-btn session-archive-btn",
                    title: "{arch_title}",
                    onclick: move |ev| {
                        ev.stop_propagation();
                        spawn_flag_patch(state, sk_arch.clone(), "archived", !cur_archived);
                    },
                    "{arch_icon}"
                }
                if !cur_archived {
                    button {
                        r#type: "button",
                        class: "session-act-btn session-rename-btn",
                        title: "{t(lang, \"renameTopicTitle\")}",
                        onclick: move |ev| {
                            ev.stop_propagation();
                            state.confirming_delete_key.set(String::new());
                            state.renaming_key.set(sk_ren.clone());
                        },
                        "✎"
                    }
                }
            }
            button {
                r#type: "button",
                class: "{del_cls}",
                title: "{del_title}",
                onclick: move |ev| {
                    ev.stop_propagation();
                    handle_delete_session_click(state, sk_del.clone(), is_tg);
                },
                "{del_txt}"
            }
        }
    }
}

fn participant_avatars(state: &AppState, session: &SessionSummaryDto) -> String {
    session
        .participants
        .iter()
        .filter(|p| p.as_str() != "owner")
        .take(3)
        .map(|bid| {
            state
                .find_bot(bid)
                .map(|b| b.avatar)
                .filter(|a| !a.is_empty())
                .unwrap_or_else(|| if bid == "default" { "🤖".into() } else { "🧑‍💻".into() })
        })
        .collect()
}

/// Renders a single session row inside `#session-list`.
#[component]
pub fn SessionRowItem(session: SessionSummaryDto) -> Element {
    let mut state = use_context::<AppState>();
    let lang = *state.lang.read();
    let is_active = session.session_key == *state.active_session_key.read();
    let is_renaming = *state.renaming_key.read() == session.session_key;
    let is_confirming_del = *state.confirming_delete_key.read() == session.session_key;

    let label = format_session_label(&session, lang);
    let rename_row_cls = if is_active { "session-row active" } else { "session-row" };

    if is_renaming {
        return rsx! {
            RenameInputRow {
                row_cls: rename_row_cls,
                session_key: session.session_key,
                orig_name: session.topic_name.unwrap_or_default(),
                initial: label,
            }
        };
    }

    let mut row_cls = String::from(rename_row_cls);
    if is_confirming_del {
        row_cls.push_str(" confirming");
    }
    if session.archived {
        row_cls.push_str(" archived");
    }

    let avatars = participant_avatars(&state, &session);
    let short_model = format_short_model(&session.model).to_string();
    let sess_select = session.clone();
    let sk_attr = session.session_key.clone();
    let prov_txt = session.provider.clone();
    let needs_attn = session.needs_owner_attention;
    let is_running = session.busy || session.asking;
    let bot_only = session.bot_only;

    rsx! {
        div { class: "{row_cls}",
            button {
                r#type: "button",
                class: "session-item",
                "data-session-key": "{sk_attr}",
                onclick: move |_| {
                    let target = sess_select.clone();
                    state.confirming_delete_key.set(String::new());
                    close_mobile_drawers(state);
                    state.office_open.set(false);
                    wasm_bindgen_futures::spawn_local(async move {
                        select_session(state, Some(target)).await;
                        let tab = state.inspector_tab.peek().clone();
                        if tab == "tree" || tab == "usage" {
                            notify_inspector_refresh(state);
                        }
                    });
                },
                div { class: "session-item-top",
                    span { class: "session-name",
                        if !avatars.is_empty() { span { style: "margin-right:4px;", "{avatars}" } }
                        "{label}"
                    }
                    if needs_attn {
                        span { class: "bot-chip-attn", title: "{t(lang, \"officeNeedsOwnerBadge\")}", "!" }
                    } else if is_running {
                        span { class: "pulse-dot", title: "{t(lang, \"runningTitle\")}" }
                    }
                }
                div { class: "session-item-meta",
                    if bot_only { span { class: "bot-room-pill", "{t(lang, \"botOnlyRoomTag\")}" } }
                    span { "{prov_txt}" }
                    span { "·" }
                    span { class: "session-model-text", "{short_model}" }
                }
            }
            SessionRowActions { session, is_confirming_del }
        }
    }
}
