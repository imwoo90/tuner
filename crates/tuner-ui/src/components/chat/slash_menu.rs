//! # Slash Command & `@Mention` Autocomplete (`components/chat/slash_menu.rs`)
//!
//! ## Overview
//! Computes `/` command and `@` profile/model autocomplete matches for `#chat-input`, renders
//! `#slash-menu.autocomplete-menu`, and handles `ArrowUp`/`ArrowDown`/`Tab`/`Enter`/`Escape`.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #slash-menu, #autocomplete, #mention-picker, #builtin-slash

use crate::i18n::{Lang, describe_slash_command, ko, t, t_vars};
use crate::state::AppState;
use crate::state::chat_actions::run_builtin_slash;
use crate::utils::dom::{focus_by_id, sync_textarea_height};
use dioxus::prelude::*;

const INSTANT_BUILTINS: &[&str] = &[
    "new", "reset", "stop", "abort", "usage", "cron", "vault", "auth", "security", "status",
    "help", "lang",
];

const ALL_BUILTINS: &[&str] = &[
    "new", "reset", "stop", "abort", "usage", "cron", "vault", "auth", "security", "status",
    "help", "provider", "model", "effort", "lang",
];

/// Autocomplete candidate kind inside `#slash-menu`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AcAction {
    /// `@profile_id` mention replacement across byte range `(start, end)`.
    Bot {
        /// Target bot ID.
        bot_id: String,
        /// Byte range `(start, end)` in raw input.
        range: (usize, usize),
    },
    /// `@model_id` inline model switch at start of message.
    Model {
        /// Model identifier.
        model: String,
    },
    /// `/command` built-in or workflow completion.
    Slash {
        /// Command name without leading `/`.
        command: String,
        /// `"builtin"` or `"workflow"`.
        kind: String,
    },
}

/// Single rendered row inside `#slash-menu`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AcItem {
    /// Token label (`@dev`, `/plan`, etc.).
    pub display: String,
    /// Localized description.
    pub desc: String,
    /// Right-aligned badge text.
    pub badge: String,
    /// Selection action.
    pub action: AcAction,
}

/// Parses a built-in client-side slash command (`(command, args)`) if matched.
pub fn parse_builtin_slash_input(raw_text: &str) -> Option<(String, String)> {
    let trimmed = raw_text.trim();
    let after_slash = trimmed.strip_prefix('/')?;
    let (tok_raw, args_raw) = match after_slash.find(' ') {
        Some(idx) => (&after_slash[..idx], after_slash[idx + 1..].trim()),
        None => (after_slash, ""),
    };
    let token = tok_raw.split('@').next().unwrap_or(tok_raw).to_ascii_lowercase();
    ALL_BUILTINS
        .contains(&token.as_str())
        .then(|| (token, args_raw.to_string()))
}

fn find_trailing_at_query(raw: &str) -> Option<(usize, &str)> {
    let at_pos = raw.rfind('@')?;
    if at_pos > 0 && !raw[..at_pos].chars().next_back()?.is_whitespace() {
        return None;
    }
    let query = &raw[at_pos + 1..];
    (!query.chars().any(|c| c.is_whitespace() || c == '@')).then_some((at_pos, query))
}

fn compute_mention_items(state: &AppState, raw: &str, lang: Lang, prov: &str) -> Vec<AcItem> {
    let Some((at_start, q_raw)) = find_trailing_at_query(raw) else {
        return Vec::new();
    };
    let q = q_raw.to_lowercase();
    let mut out = Vec::new();
    for b in state.office_bots() {
        if q.is_empty() || b.id.to_lowercase().contains(&q) || b.name.to_lowercase().contains(&q) {
            let av = if b.avatar.is_empty() { "🤖" } else { &b.avatar };
            out.push(AcItem {
                display: format!("{av} @{}", b.id),
                desc: format!("{} — {}", b.name, b.role),
                badge: t(lang, "acBotBadge").to_string(),
                action: AcAction::Bot {
                    bot_id: b.id,
                    range: (at_start, raw.len()),
                },
            });
        }
    }
    let ts = raw.trim_start();
    if ts.starts_with('@') && !ts.contains(' ') && !raw.contains('\n') {
        let models = state.models_by_provider.read().get(prov).cloned().unwrap_or_default();
        for m in models
            .into_iter()
            .filter(|m| q.is_empty() || m.model.to_lowercase().contains(&q))
            .take(12)
        {
            let desc = if m.efforts.is_empty() {
                t(lang, "acFixedEffortDesc").to_string()
            } else {
                t_vars(lang, "acEffortsDesc", &[("list", &m.efforts.join(" · "))])
            };
            out.push(AcItem {
                display: format!("@{}", m.model),
                desc,
                badge: t(lang, "acModelBadge").to_string(),
                action: AcAction::Model { model: m.model },
            });
        }
    }
    out
}

/// Computes matching autocomplete candidates for the current composer text.
pub fn compute_autocomplete_items(state: &AppState, raw: &str) -> Vec<AcItem> {
    let lang = *state.lang.read();
    let prov = state.effective_provider();
    let mentions = compute_mention_items(state, raw, lang, &prov);
    if !mentions.is_empty() {
        return mentions;
    }
    if raw.contains('\n') {
        return Vec::new();
    }
    let trimmed_start = raw.trim_start();
    if trimmed_start.contains(' ') {
        return Vec::new();
    }
    let Some(after_slash) = trimmed_start.strip_prefix('/') else {
        return Vec::new();
    };
    let q = after_slash.to_lowercase();
    let cmds = state.slash_commands.read().get(&prov).cloned().unwrap_or_default();
    cmds.into_iter()
        .filter(|c| {
            q.is_empty()
                || c.command.to_lowercase().contains(&q)
                || ko::slash_desc(&c.command).unwrap_or("").to_lowercase().contains(&q)
                || c.description.to_lowercase().contains(&q)
        })
        .take(18)
        .map(|c| {
            let badge = if c.kind == "builtin" {
                t(lang, "acBuiltinBadge").to_string()
            } else {
                t_vars(lang, "acWorkflowBadge", &[("prov", &prov)])
            };
            let desc = describe_slash_command(lang, &c);
            AcItem {
                display: format!("/{}", c.command),
                desc,
                badge,
                action: AcAction::Slash {
                    command: c.command,
                    kind: c.kind,
                },
            }
        })
        .collect()
}

/// Applies the selected `AcItem` (`trigger` is `"tab"`, `"enter"`, or `"click"`).
pub fn apply_autocomplete_item(
    mut state: AppState,
    mut menu_open: Signal<bool>,
    item: &AcItem,
    trigger: &str,
) -> bool {
    match &item.action {
        AcAction::Bot {
            bot_id,
            range: (start, end),
        } => {
            let cur = state.composer_text.peek().clone();
            let s = (*start).min(cur.len());
            let e = (*end).min(cur.len()).max(s);
            state.composer_text.set(format!("{}@{bot_id} {}", &cur[..s], &cur[e..]));
            menu_open.set(false);
            focus_by_id("chat-input");
            true
        }
        AcAction::Model { model } => {
            state.composer_text.set(format!("@{model} "));
            menu_open.set(false);
            focus_by_id("chat-input");
            true
        }
        AcAction::Slash { command, kind } => {
            if trigger != "tab" && INSTANT_BUILTINS.contains(&command.as_str()) {
                state.composer_text.set(String::new());
                sync_textarea_height("chat-input", true);
                menu_open.set(false);
                let cmd_owned = command.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    run_builtin_slash(state, &cmd_owned, "").await;
                });
                return true;
            }
            if trigger == "enter" && state.composer_text.peek().trim() == format!("/{command}") && kind == "workflow" {
                menu_open.set(false);
                return false;
            }
            state.composer_text.set(format!("/{command} "));
            menu_open.set(false);
            focus_by_id("chat-input");
            true
        }
    }
}

/// Renders `#slash-menu` above `.composer-card`.
#[component]
pub fn SlashMenu(
    items: Vec<AcItem>,
    menu_open: Signal<bool>,
    mut active_index: Signal<usize>,
) -> Element {
    let state = use_context::<AppState>();
    let visible = *menu_open.read() && !items.is_empty();
    let cls = if visible {
        "autocomplete-menu"
    } else {
        "autocomplete-menu hidden"
    };
    let cur_idx = (*active_index.read()).min(items.len().saturating_sub(1));

    rsx! {
        div { id: "slash-menu", class: "{cls}", role: "listbox",
            for (idx, it) in items.into_iter().enumerate() {
                {
                    let item_cls = if idx == cur_idx { "ac-item active" } else { "ac-item" };
                    let item_click = it.clone();
                    rsx! {
                        button {
                            key: "ac-{idx}-{it.display}",
                            r#type: "button",
                            class: "{item_cls}",
                            "data-idx": "{idx}",
                            onmouseenter: move |_| active_index.set(idx),
                            onmousedown: move |ev| {
                                ev.prevent_default();
                                apply_autocomplete_item(state, menu_open, &item_click, "click");
                            },
                            div { class: "ac-main",
                                span { class: "ac-token", "{it.display}" }
                                span { class: "ac-desc", "{it.desc}" }
                            }
                            span { class: "ac-badge", "{it.badge}" }
                        }
                    }
                }
            }
        }
    }
}
