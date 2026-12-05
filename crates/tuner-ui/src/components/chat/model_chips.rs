//! # Provider, Model, and Effort Chip Selects (`components/chat/model_chips.rs`)
//!
//! ## Overview
//! Renders `#sel-provider` (ready providers + `__manage_engines__`, using `"agy"` compact label on
//! narrow mobile), `#sel-model`, and `#sel-effort` inside `.composer-toolbar`.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #provider-select, #model-select, #effort-select, #mobile-agy-chip

use crate::i18n::{Lang, t, t_vars};
use crate::state::AppState;
use crate::state::chat_actions::{open_engine_manager, update_composer_config};
use dioxus::prelude::*;
use dioxus::web::WebEventExt;
use wasm_bindgen::JsCast;

const ALL_PROVIDERS: &[&str] = &["antigravity", "claude", "codex"];

/// Ready-only `#sel-provider` dropdown with `__manage_engines__` trigger.
#[component]
pub fn ProviderSelectChip(lang: Lang, prov: String) -> Element {
    let state = use_context::<AppState>();
    let narrow = *state.is_mobile_narrow.read();
    let ready = state.ready_providers.read().clone();
    let unready: Vec<&str> = ALL_PROVIDERS
        .iter()
        .copied()
        .filter(|p| !ready.iter().any(|r| r == p))
        .collect();
    let mgr_label = if unready.is_empty() {
        t(lang, "provDropdownManageAll").to_string()
    } else {
        t_vars(lang, "provDropdownAdd", &[("list", &unready.join(" · "))])
    };
    let prov_fallback = prov.clone();

    rsx! {
        select {
            id: "sel-provider",
            class: "chip-select",
            title: "{t(lang, \"providerTitle\")}",
            "aria-label": "{t(lang, \"providerTitle\")}",
            value: "{prov}",
            onchange: move |ev| {
                let val = ev.value();
                if val == "__manage_engines__" {
                    if let Some(sel) = ev
                        .as_web_event()
                        .target()
                        .and_then(|t| t.dyn_into::<web_sys::HtmlSelectElement>().ok())
                    {
                        sel.set_value(&prov_fallback);
                    }
                    open_engine_manager(state);
                    return;
                }
                wasm_bindgen_futures::spawn_local(async move {
                    update_composer_config(state, Some(val), None, None).await;
                });
            },
            for &p in ALL_PROVIDERS {
                if ready.iter().any(|r| r == p) {
                    option {
                        key: "prov-{p}",
                        value: "{p}",
                        selected: p == prov,
                        if narrow && p == "antigravity" { "agy" } else { "{p}" }
                    }
                }
            }
            if !ready.iter().any(|r| r == &prov) {
                option {
                    value: "{prov}",
                    disabled: true,
                    selected: true,
                    "{prov} ({t(lang, \"provNeedAuthBadge\")})"
                }
            }
            hr {}
            option { value: "__manage_engines__", "{mgr_label}" }
        }
    }
}

fn sync_select_dom_value(element_id: &str, desired: &str) {
    if desired.is_empty() {
        return;
    }
    if let Some(doc) = web_sys::window().and_then(|w| w.document())
        && let Some(el) = doc.get_element_by_id(element_id)
        && let Ok(sel) = el.dyn_into::<web_sys::HtmlSelectElement>()
        && sel.value() != desired
    {
        sel.set_value(desired);
    }
}

#[component]
fn EffortSelectChip(
    lang: Lang,
    selected_effort: String,
    efforts: Vec<String>,
) -> Element {
    let state = use_context::<AppState>();
    let eff_cls = if efforts.is_empty() {
        "chip-select chip-effort hidden"
    } else {
        "chip-select chip-effort"
    };
    let eff_sync = selected_effort.clone();
    let eff_sig = efforts.join("|");
    use_effect(use_reactive((&eff_sync, &eff_sig), move |(val, _)| {
        sync_select_dom_value("sel-effort", &val);
    }));
    rsx! {
        select {
            id: "sel-effort",
            class: "{eff_cls}",
            disabled: efforts.is_empty(),
            title: "{t(lang, \"effortTitle\")}",
            "aria-label": "{t(lang, \"effortTitle\")}",
            value: "{selected_effort}",
            onchange: move |ev| {
                let ef = ev.value();
                wasm_bindgen_futures::spawn_local(async move {
                    update_composer_config(state, None, None, Some(ef)).await;
                });
            },
            for ef in &efforts {
                option { key: "eff-{ef}", value: "{ef}", selected: *ef == selected_effort, "{ef}" }
            }
        }
    }
}

/// `#sel-model` and `#sel-effort` dropdown chips.
#[component]
pub fn ModelAndEffortChips(
    lang: Lang,
    prov: String,
    cur_model: String,
    cur_effort: String,
) -> Element {
    let state = use_context::<AppState>();
    let cat = state.models_by_provider.read().get(&prov).cloned().unwrap_or_default();
    let has_cur_in_cat = cat.iter().any(|m| m.model == cur_model);
    let selected_model = if !cur_model.is_empty() {
        cur_model.clone()
    } else {
        cat.first().map(|m| m.model.clone()).unwrap_or_default()
    };
    let efforts = cat
        .iter()
        .find(|m| m.model == selected_model)
        .map(|m| m.efforts.clone())
        .unwrap_or_default();
    let me = state.auth_me.read().clone();
    let selected_effort = if !cur_effort.is_empty() && efforts.contains(&cur_effort) {
        cur_effort
    } else {
        crate::state::boot::preferred_effort_for_model(&me, &prov, &selected_model, &efforts)
    };

    let mdl_sync = selected_model.clone();
    let cat_len = cat.len();
    use_effect(use_reactive((&mdl_sync, &cat_len), move |(val, _)| {
        sync_select_dom_value("sel-model", &val);
    }));

    rsx! {
        select {
            id: "sel-model",
            class: "chip-select chip-model",
            title: "{t(lang, \"modelTitle\")}",
            "aria-label": "{t(lang, \"modelTitle\")}",
            value: "{selected_model}",
            onchange: move |ev| {
                let m = ev.value();
                wasm_bindgen_futures::spawn_local(async move {
                    update_composer_config(state, None, Some(m), None).await;
                });
            },
            for item in &cat {
                option {
                    key: "mdl-{item.model}",
                    value: "{item.model}",
                    selected: item.model == selected_model,
                    "{item.model}"
                }
            }
            if !has_cur_in_cat && !cur_model.is_empty() {
                option { value: "{cur_model}", selected: true, "{cur_model}" }
            }
        }
        EffortSelectChip {
            lang,
            selected_effort,
            efforts,
        }
    }
}
