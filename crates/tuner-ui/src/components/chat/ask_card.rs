//! # Interactive AskQuestion Card (`components/chat/ask_card.rs`)
//!
//! ## Overview
//! Renders `section#ask-card` supporting both single-question and sequential multi-question
//! (`1 / N` -> `2 / N` -> resolved) interactive prompts, multi-select checkboxes, custom write-in
//! text answers, `← Prev`, and `Skip`, without vanishing when preamble deltas arrive.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #ask-card, #ask-question, #multi-step-prompt, #hitl-question

use crate::i18n::{Lang, t};
use crate::state::AppState;
use crate::state::chat_actions::submit_ask_action;
use crate::utils::markdown::render_markdown_with_lang;
use dioxus::prelude::*;
use std::collections::BTreeSet;

fn is_writein_option(opt: &str) -> bool {
    opt.to_ascii_lowercase().contains("write-in") || opt.contains("직접 입력")
}

#[component]
fn AskOptionsList(
    step_idx: usize,
    is_multi: bool,
    options: Vec<(usize, String)>,
    mut selected_indices: Signal<BTreeSet<usize>>,
) -> Element {
    let state = use_context::<AppState>();
    rsx! {
        div { id: "ask-options", class: "ask-options",
            for (opt_idx, opt_txt) in options {
                if is_multi {
                    label { key: "chk-{step_idx}-{opt_idx}", class: "ask-check",
                        input {
                            r#type: "checkbox",
                            checked: selected_indices.read().contains(&opt_idx),
                            onchange: move |_| {
                                let mut set = selected_indices.write();
                                if set.contains(&opt_idx) {
                                    set.remove(&opt_idx);
                                } else {
                                    set.insert(opt_idx);
                                }
                            },
                        }
                        "{opt_txt}"
                    }
                } else {
                    button {
                        key: "opt-{step_idx}-{opt_idx}",
                        r#type: "button",
                        class: "btn btn-sm ask-opt-btn",
                        onclick: move |_| {
                            wasm_bindgen_futures::spawn_local(async move {
                                submit_ask_action(state, "answer", None, vec![opt_idx]).await;
                            });
                        },
                        "{opt_txt}"
                    }
                }
            }
        }
    }
}

#[component]
fn AskWriteinRow(lang: Lang, mut writein_val: Signal<String>) -> Element {
    let state = use_context::<AppState>();
    let send_writein = move || {
        let val = writein_val.peek().trim().to_string();
        if !val.is_empty() {
            writein_val.set(String::new());
            wasm_bindgen_futures::spawn_local(async move {
                submit_ask_action(state, "answer", Some(val), Vec::new()).await;
            });
        }
    };

    rsx! {
        div { id: "ask-writein-row", class: "ask-writein-row",
            input {
                id: "ask-writein-input",
                r#type: "text",
                placeholder: "{t(lang, \"askWriteinPlaceholder\")}",
                value: "{writein_val}",
                oninput: move |e| writein_val.set(e.value()),
                onkeydown: move |ev| {
                    if ev.key() == Key::Enter {
                        ev.prevent_default();
                        let mut sw = send_writein;
                        sw();
                    }
                },
            }
            button {
                id: "ask-writein-btn",
                class: "btn btn-primary btn-sm",
                r#type: "button",
                onclick: move |_| {
                    let mut sw = send_writein;
                    sw();
                },
                "{t(lang, \"askSendBtn\")}"
            }
        }
    }
}

#[component]
fn AskFooterButtons(
    lang: Lang,
    step_idx: usize,
    is_multi: bool,
    selected_indices: Signal<BTreeSet<usize>>,
) -> Element {
    let state = use_context::<AppState>();
    let prev_cls = if step_idx == 0 { "btn btn-sm hidden" } else { "btn btn-sm" };
    let submit_cls = if is_multi { "btn btn-primary btn-sm" } else { "btn btn-primary btn-sm hidden" };

    rsx! {
        div { class: "ask-footer",
            button {
                id: "ask-prev-btn",
                class: "{prev_cls}",
                r#type: "button",
                onclick: move |_| {
                    wasm_bindgen_futures::spawn_local(async move {
                        submit_ask_action(state, "prev", None, Vec::new()).await;
                    });
                },
                "{t(lang, \"askPrevBtn\")}"
            }
            button {
                id: "ask-submit-btn",
                class: "{submit_cls}",
                r#type: "button",
                onclick: move |_| {
                    let indices: Vec<usize> = selected_indices.peek().iter().copied().collect();
                    wasm_bindgen_futures::spawn_local(async move {
                        submit_ask_action(state, "submit", None, indices).await;
                    });
                },
                "{t(lang, \"askSubmitBtn\")}"
            }
            button {
                id: "ask-skip-btn",
                class: "btn btn-sm",
                r#type: "button",
                onclick: move |_| {
                    wasm_bindgen_futures::spawn_local(async move {
                        submit_ask_action(state, "skip", None, Vec::new()).await;
                    });
                },
                "{t(lang, \"askSkipBtn\")}"
            }
        }
    }
}

/// Renders `#ask-card` inside `#chat-scroll`.
#[component]
pub fn AskQuestionCard() -> Element {
    let state = use_context::<AppState>();
    let lang = *state.lang.read();
    let managing = *state.engine_manager_open.read();
    let ask_opt = state.ask_state.read().clone();

    let mut selected_indices = use_signal(BTreeSet::<usize>::new);
    let mut writein_val = use_signal(String::new);
    let mut last_step_sig = use_signal(String::new);

    let Some(ask) = ask_opt.filter(|a| !managing && !a.questions.is_empty()) else {
        return rsx! {
            section { id: "ask-card", class: "ask-card hidden", "aria-live": "polite",
                div { class: "ask-header", span { class: "ask-badge", "{t(lang, \"askBadge\")}" } span { id: "ask-progress", class: "muted mono" } }
                div { id: "ask-question-text", class: "ask-question-text msg-body" }
                div { id: "ask-options", class: "ask-options" }
            }
        };
    };

    let idx = ask.current_index.min(ask.questions.len() - 1);
    let step_sig = format!("{}:{idx}", ask.session_id);
    if *last_step_sig.peek() != step_sig {
        last_step_sig.set(step_sig);
        selected_indices.set(BTreeSet::new());
        writein_val.set(String::new());
    }

    let q = &ask.questions[idx];
    let progress_txt = format!("{} / {}", idx + 1, ask.questions.len());
    let q_html = render_markdown_with_lang(&q.question, lang);
    let is_multi = q.is_multi_select;
    let options: Vec<(usize, String)> = q
        .options
        .iter()
        .enumerate()
        .filter(|(_, opt)| !is_writein_option(opt))
        .map(|(i, opt)| (i, opt.clone()))
        .collect();

    rsx! {
        section { id: "ask-card", class: "ask-card", "aria-live": "polite",
            div { class: "ask-header",
                span { class: "ask-badge", "{t(lang, \"askBadge\")}" }
                span { id: "ask-progress", class: "muted mono", "{progress_txt}" }
            }
            div { id: "ask-question-text", class: "ask-question-text msg-body", dangerous_inner_html: "{q_html}" }
            AskOptionsList { step_idx: idx, is_multi, options, selected_indices }
            AskWriteinRow { lang, writein_val }
            AskFooterButtons { lang, step_idx: idx, is_multi, selected_indices }
        }
    }
}
