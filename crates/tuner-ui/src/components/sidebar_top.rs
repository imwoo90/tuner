//! # Sidebar Brand, Search, and Transport Tabs (`components/sidebar_top.rs`)
//!
//! ## Overview
//! Renders `.sidebar-top` inside `#sidebar`: brand row (`#profile-badge`, `#ws-status`,
//! `#btn-new-topic`), `<ProfileSwitcher />`, `#session-search`, and `#sidebar-transport-tabs`
//! (`#seg-web`, `#seg-tg`).
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #sidebar-top, #ws-status, #btn-new-topic, #transport-tabs

use crate::components::profile_switcher::ProfileSwitcher;
use crate::i18n::{Lang, t};
use crate::state::AppState;
use crate::state::actions::{open_draft_mode, switch_transport_tab};
use dioxus::prelude::*;

#[component]
fn TransportSegTabs(lang: Lang, is_tg: bool, web_cnt: usize, tg_cnt: usize) -> Element {
    let state = use_context::<AppState>();
    rsx! {
        div { id: "sidebar-transport-tabs", class: "seg-tabs", role: "tablist",
            button {
                id: "seg-web",
                class: if !is_tg { "seg-tab active" } else { "seg-tab" },
                "data-transport": "web",
                r#type: "button",
                onclick: move |_| {
                    wasm_bindgen_futures::spawn_local(async move {
                        switch_transport_tab(state, "web").await;
                    });
                },
                span { "{t(lang, \"segWeb\")}" }
                span { id: "seg-web-count", class: "seg-count", "{web_cnt}" }
            }
            button {
                id: "seg-tg",
                class: if is_tg { "seg-tab active" } else { "seg-tab" },
                "data-transport": "tg",
                r#type: "button",
                onclick: move |_| {
                    wasm_bindgen_futures::spawn_local(async move {
                        switch_transport_tab(state, "tg").await;
                    });
                },
                span { "{t(lang, \"segTg\")}" }
                span { id: "seg-tg-count", class: "seg-count", "{tg_cnt}" }
            }
        }
    }
}

/// Renders the top control section of `#sidebar`.
#[component]
pub fn SidebarTopSection(
    profile_menu_open: Signal<bool>,
    web_cnt: usize,
    tg_cnt: usize,
) -> Element {
    let mut state = use_context::<AppState>();
    let lang = *state.lang.read();
    let ws_online = *state.ws_online.read();
    let is_tg = *state.transport_tab.read() == "tg";
    let tg_connected = *state.telegram_connected.read();
    let is_draft = state.active_session_key.read().is_empty();
    let warm_active = *state.warm_pool_active.read();
    let prof_slug = state.auth_me.read().profile.clone().unwrap_or_else(|| "default".into());

    let ws_cls = if ws_online { "ws-dot online" } else { "ws-dot offline" };
    let ws_title = if ws_online { t(lang, "wsConnected") } else { t(lang, "wsReconnecting") };
    let mut new_btn_cls = String::from("ghost-btn btn-new-topic");
    if is_draft {
        new_btn_cls.push_str(" active");
    }
    if is_tg && !tg_connected {
        new_btn_cls.push_str(" hidden");
    }
    let new_btn_txt = if is_tg { t(lang, "newTgTopicBtn") } else { t(lang, "newTopicBtn") };
    let new_btn_title = if is_tg { t(lang, "newTgTopicTitle") } else { t(lang, "newTopicTitle") };

    rsx! {
        div { class: "sidebar-top",
            div { class: "brand-row",
                div { class: "brand-title-group",
                    span { class: "brand-mark", "T" }
                    span { class: "brand-name", "Tuner" }
                    span { id: "profile-badge", class: "profile-tag hidden", "{prof_slug}" }
                    span { id: "ws-status", class: "{ws_cls}", title: "{ws_title}" }
                }
                button {
                    id: "btn-new-topic",
                    class: "{new_btn_cls}",
                    r#type: "button",
                    title: "{new_btn_title}",
                    onclick: move |_| {
                        wasm_bindgen_futures::spawn_local(async move {
                            open_draft_mode(state).await;
                        });
                    },
                    "{new_btn_txt}"
                }
            }
            ProfileSwitcher { menu_open: profile_menu_open }
            input {
                id: "session-search",
                class: "search-input",
                r#type: "search",
                placeholder: "{t(lang, \"searchPlaceholder\")}",
                autocomplete: "off",
                value: "{state.search_query}",
                oninput: move |e| state.search_query.set(e.value()),
            }
            TransportSegTabs { lang, is_tg, web_cnt, tg_cnt }
            span { id: "warm-pool-pill", class: "hidden", "{warm_active}" }
        }
    }
}
