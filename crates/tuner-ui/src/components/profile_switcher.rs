//! # Top-Left Multi-Profile Switcher (`components/profile_switcher.rs`)
//!
//! ## Overview
//! Renders `#profile-switcher`, `#btn-profile-switcher`, `#profile-switcher-label`, and
//! `#profile-switcher-menu` supporting `"all"` profile view, per-profile selection, 2-step profile
//! retirement (`DELETE /dashboard/api/office/bots/:id`), and inline profile creation.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #profile-switcher, #multi-profile, #office-bots

use crate::api::http::api_fetch;
use crate::components::profile_create::ProfileCreateInlineForm;
use crate::i18n::t;
use crate::state::AppState;
use crate::state::actions::{refresh_office_state, switch_profile_filter};
use crate::utils::dom::focus_by_id;
use crate::utils::url::encode_uri_component;
use dioxus::prelude::*;
use tuner_proto::office::DeskStatusView;

fn handle_retire_profile_click(
    state: AppState,
    target_id: String,
    mut confirm_retire_id: Signal<String>,
) {
    if *confirm_retire_id.peek() != target_id {
        confirm_retire_id.set(target_id);
        return;
    }
    confirm_retire_id.set(String::new());
    let csrf = state.csrf_token.peek().clone();
    wasm_bindgen_futures::spawn_local(async move {
        let url = format!("/dashboard/api/office/bots/{}", encode_uri_component(&target_id));
        if let Ok(res) = api_fetch(&url, "DELETE", &csrf, None).await && res.ok() {
            let was_sel = *state.active_profile.peek() == target_id;
            refresh_office_state(state).await;
            if was_sel {
                switch_profile_filter(state, "default".to_string()).await;
            }
        }
    });
}

#[component]
fn ProfileDeskMenuRow(
    desk: DeskStatusView,
    active_prof: String,
    mut menu_open: Signal<bool>,
    mut creating: Signal<bool>,
    mut confirm_retire_id: Signal<String>,
) -> Element {
    let state = use_context::<AppState>();
    let lang = *state.lang.read();
    let bid = desk.bot.id.clone();
    let bid_pick = bid.clone();
    let bid_del = bid.clone();
    let row_cls = if active_prof == bid { "profile-menu-row active" } else { "profile-menu-row" };
    let avatar = if desk.bot.avatar.is_empty() { "🗂️".into() } else { desk.bot.avatar.clone() };
    let can_retire = !desk.bot.is_secretary && bid != "default";
    let is_conf = *confirm_retire_id.read() == bid;
    let del_cls = if is_conf { "part-retire-btn confirm" } else { "part-retire-btn" };
    let del_txt = if is_conf { t(lang, "officeRetireConfirmBtn") } else { "×" };

    rsx! {
        div { class: "{row_cls}",
            button {
                r#type: "button",
                class: "profile-menu-pick",
                "data-profile-select": "{bid}",
                onclick: move |_| {
                    let chosen = bid_pick.clone();
                    menu_open.set(false);
                    creating.set(false);
                    confirm_retire_id.set(String::new());
                    wasm_bindgen_futures::spawn_local(async move {
                        switch_profile_filter(state, chosen).await;
                    });
                },
                span { class: "profile-menu-main",
                    span { "{avatar}" }
                    span { class: "profile-menu-text",
                        strong { "{desk.bot.name}" }
                        span { class: "muted mono", "@{bid}" }
                    }
                }
                if desk.needs_attention {
                    span { class: "bot-chip-attn", "!" }
                } else if desk.seated {
                    span { class: "pulse-dot" }
                }
            }
            if can_retire {
                button {
                    r#type: "button",
                    class: "{del_cls}",
                    "data-retire-profile": "{bid}",
                    title: "{t(lang, \"officeRetirePartTitle\")}",
                    onclick: move |ev| {
                        ev.stop_propagation();
                        handle_retire_profile_click(state, bid_del.clone(), confirm_retire_id);
                    },
                    "{del_txt}"
                }
            }
        }
    }
}

#[component]
fn ProfileSwitcherMenu() -> Element {
    let state = use_context::<AppState>();
    let mut menu_open = state.profile_menu_open;
    let mut creating = state.profile_creating;
    let lang = *state.lang.read();
    let active_prof = state.active_profile.read().clone();
    let desks = state.office_state.read().desks.clone();
    let mut confirm_retire_id = use_signal(String::new);

    let menu_cls = if *menu_open.read() { "profile-switcher-menu" } else { "profile-switcher-menu hidden" };
    let all_cls = if active_prof == "all" { "profile-menu-item active" } else { "profile-menu-item" };

    rsx! {
        div { id: "profile-switcher-menu", class: "{menu_cls}", role: "listbox", onclick: move |ev| ev.stop_propagation(),
            button {
                r#type: "button",
                class: "{all_cls}",
                "data-profile-select": "all",
                onclick: move |_| {
                    menu_open.set(false);
                    creating.set(false);
                    confirm_retire_id.set(String::new());
                    wasm_bindgen_futures::spawn_local(async move {
                        switch_profile_filter(state, "all".to_string()).await;
                    });
                },
                span { class: "profile-menu-main", span { "🌐" } span { "{t(lang, \"botFilterAll\")}" } }
                span { class: "muted mono", "{desks.len()}" }
            }
            div { class: "profile-menu-divider" }
            for desk in desks {
                ProfileDeskMenuRow {
                    key: "{desk.bot.id}",
                    desk,
                    active_prof: active_prof.clone(),
                    menu_open,
                    creating,
                    confirm_retire_id,
                }
            }
            div { class: "profile-menu-divider" }
            if !*creating.read() {
                button {
                    id: "btn-profile-new-open",
                    r#type: "button",
                    class: "profile-menu-item profile-menu-add",
                    onclick: move |ev| {
                        ev.stop_propagation();
                        creating.set(true);
                        wasm_bindgen_futures::spawn_local(async move {
                            gloo_timers::future::TimeoutFuture::new(10).await;
                            focus_by_id("inp-new-profile-name");
                        });
                    },
                    "{t(lang, \"profileAddBtn\")}"
                }
            } else {
                ProfileCreateInlineForm { menu_open, creating }
            }
        }
    }
}

/// Top-left Multi-Profile Switcher widget inside `#sidebar`.
#[component]
pub fn ProfileSwitcher() -> Element {
    let state = use_context::<AppState>();
    let mut menu_open = state.profile_menu_open;
    let mut creating = state.profile_creating;
    let lang = *state.lang.read();
    let active_prof = state.active_profile.read().clone();
    let desks = state.office_state.read().desks.clone();
    let is_open = *menu_open.read();

    let (avatar, label_name, label_sub) = if active_prof == "all" {
        ("🌐".to_string(), t(lang, "botFilterAll").to_string(), format!("({})", desks.len()))
    } else if let Some(bot) = desks.iter().find(|d| d.bot.id == active_prof).map(|d| &d.bot).or_else(|| desks.first().map(|d| &d.bot)) {
        (
            if bot.avatar.is_empty() { "🗂️".into() } else { bot.avatar.clone() },
            bot.name.clone(),
            format!("@{}", bot.id),
        )
    } else {
        ("🤖".to_string(), "우튜너".to_string(), "@default".to_string())
    };

    rsx! {
        div { id: "profile-switcher", class: "profile-switcher",
            button {
                id: "btn-profile-switcher",
                class: "profile-switcher-btn",
                r#type: "button",
                "aria-haspopup": "listbox",
                "aria-expanded": if is_open { "true" } else { "false" },
                title: "{t(lang, \"profileSwitcherTitle\")}",
                onclick: move |ev| {
                    ev.stop_propagation();
                    let next = !*menu_open.peek();
                    menu_open.set(next);
                    if !next {
                        creating.set(false);
                    }
                },
                span { id: "profile-switcher-label", class: "profile-switcher-label",
                    span { "{avatar}" }
                    span { class: "profile-lbl-name", "{label_name}" }
                    span { class: "profile-lbl-sub mono", "{label_sub}" }
                }
                span { class: "profile-switcher-caret", "▾" }
            }
            ProfileSwitcherMenu {}
        }
    }
}
