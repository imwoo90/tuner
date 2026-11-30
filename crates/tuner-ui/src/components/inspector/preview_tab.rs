//! # Split-Pane Workspace File Preview Tab (`components/inspector/preview_tab.rs`)
//!
//! ## Overview
//! Renders the Inspector `preview` tab (`#preview-path-input`, `#btn-preview-open`, `#preview-error`,
//! `#btn-toggle-md`, download link, image/PDF embeds, sanitized Markdown, and numbered source lines).
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #preview-tab, #file-preview, #split-pane, #inspector

use crate::api::FilePreviewDto;
use crate::i18n::{Lang, t, t_vars};
use crate::state::AppState;
use crate::state::actions::open_file_preview;
use crate::utils::markdown::render_markdown_with_lang;
use crate::utils::url::encode_uri_component;
use dioxus::prelude::*;

#[component]
fn PreviewFileCard(dto: FilePreviewDto, lang: Lang, mut raw_mode: Signal<bool>) -> Element {
    let state = use_context::<AppState>();
    let prof = state.inspector_profile_id();
    let raw_url = format!(
        "/dashboard/api/file?path={}&raw=1&profile={}",
        encode_uri_component(&dto.path),
        encode_uri_component(&prof)
    );
    let is_md = dto.language == "markdown";
    let show_raw = *raw_mode.read();
    let md_btn_txt = if show_raw { t(lang, "viewRendered") } else { t(lang, "viewSource") };

    rsx! {
        div { class: "card",
            div { class: "card-row",
                strong { class: "mono", "{dto.filename}" }
                div { class: "card-row",
                    if is_md {
                        button {
                            id: "btn-toggle-md",
                            class: "btn btn-sm",
                            r#type: "button",
                            onclick: move |_| {
                                let cur = *raw_mode.peek();
                                raw_mode.set(!cur);
                            },
                            "{md_btn_txt}"
                        }
                    }
                    a {
                        class: "btn btn-sm",
                        href: "{raw_url}",
                        download: "{dto.filename}",
                        "{t(lang, \"download\")}"
                    }
                }
            }
            div { class: "muted mono", "{dto.path} ({dto.size_bytes} bytes)" }
            if dto.language == "image" || dto.language == "svg" {
                img { class: "preview-img", src: "{raw_url}", alt: "{dto.filename}" }
            } else if dto.language == "pdf" {
                iframe { class: "preview-frame", src: "{raw_url}", title: "PDF Preview" }
            } else if dto.is_binary {
                div { class: "muted",
                    "{t_vars(lang, \"previewBinary\", &[(\"lang\", &dto.language)])}"
                    if !dto.content.is_empty() {
                        pre { class: "code-pre", "{dto.content}" }
                    }
                }
            } else if is_md && !show_raw {
                div {
                    class: "msg-body",
                    dangerous_inner_html: "{render_markdown_with_lang(&dto.content, lang)}",
                }
            } else {
                if dto.truncated {
                    div { class: "pill pill-warn", "{t(lang, \"previewTruncated\")}" }
                }
                pre { class: "code-pre",
                    code {
                        for (idx, line) in dto.content.split('\n').enumerate() {
                            div { key: "ln-{idx}", class: "code-line",
                                span { class: "ln", "{idx + 1}" }
                                span { "{line}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Renders the `preview` tab inside `#inspector-content`.
#[component]
pub fn PreviewTabPane(lang: Lang) -> Element {
    let mut state = use_context::<AppState>();
    let mut raw_mode = use_signal(|| false);
    let path_val = state.preview_path.read().clone();
    let preview_res = state.preview_data.read().clone();

    let mut trigger_open = move || {
        let p = state.preview_path.peek().trim().to_string();
        if !p.is_empty() {
            raw_mode.set(false);
            open_file_preview(state, p);
        }
    };

    rsx! {
        div { class: "card",
            div { class: "ask-writein-row",
                input {
                    id: "preview-path-input",
                    r#type: "text",
                    placeholder: "{t(lang, \"previewPlaceholder\")}",
                    value: "{path_val}",
                    oninput: move |e| state.preview_path.set(e.value()),
                    onkeydown: move |ev| {
                        if ev.key() == Key::Enter {
                            ev.prevent_default();
                            trigger_open();
                        }
                    },
                }
                button {
                    id: "btn-preview-open",
                    class: "btn btn-primary btn-sm",
                    r#type: "button",
                    onclick: move |_| trigger_open(),
                    "{t(lang, \"open\")}"
                }
            }
        }
        match preview_res {
            None if path_val.trim().is_empty() => rsx! {
                div { class: "card",
                    div { class: "muted", "{t(lang, \"previewEmptyHint\")}" }
                }
            },
            None => rsx! {
                div { class: "inspector-loading", role: "status",
                    span { class: "loading-spinner", "aria-hidden": "true" }
                    span { "{t(lang, \"loadingPreview\")}" }
                }
            },
            Some(Err(err_txt)) => rsx! {
                div { id: "preview-error", class: "alert alert-danger", "{err_txt}" }
            },
            Some(Ok(dto)) => rsx! {
                PreviewFileCard { dto, lang, raw_mode }
            },
        }
    }
}
