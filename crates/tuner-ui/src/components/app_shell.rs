//! # Root Three-Pane Application Shell (`components/app_shell.rs`)
//!
//! ## Overview
//! Mounts `#app-shell.app-shell`, `#drawer-backdrop`, `<Sidebar />`, `<main id="chat-pane">`
//! (Header, VoiceStage, OfficeStage, DropOverlay, ChatScrollArea, ComposerFooter), and
//! `<InspectorPanel />`, plus delegated `.file-chip` / `.copy-code-btn` clicks and file drag-drop.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #app-shell, #workspace-grid, #delegated-click, #drag-and-drop

use crate::components::chat::ChatScrollArea;
use crate::components::chat::composer::ComposerFooter;
use crate::components::header::ChatHeader;
use crate::components::inspector::InspectorPanel;
use crate::components::office_board::OfficeStage;
use crate::components::sidebar::Sidebar;
use crate::components::voice_stage::VoiceStage;
use crate::i18n::{Lang, t};
use crate::state::AppState;
use crate::state::actions::{close_mobile_drawers, open_file_preview};
use crate::state::boot::spawn_dashboard_boot;
use crate::state::chat_actions::upload_browser_files;
use crate::utils::dom::{copy_text_to_clipboard, focus_by_id};
use crate::utils::url::base64_decode_utf8;
use dioxus::prelude::*;
use dioxus::web::WebEventExt;
use gloo_timers::future::TimeoutFuture;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;

fn handle_delegated_shell_click(state: AppState, lang: Lang, raw_ev: &web_sys::MouseEvent) {
    let Some(target) = raw_ev
        .target()
        .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
    else {
        return;
    };
    if let Ok(Some(copy_btn)) = target.closest(".copy-code-btn, .code-copy-btn") {
        if let Some(b64) = copy_btn.get_attribute("data-code-b64")
            && let Some(decoded) = base64_decode_utf8(&b64)
        {
            copy_text_to_clipboard(&decoded);
            copy_btn.set_text_content(Some(t(lang, "copied")));
            let copy_lbl = t(lang, "copy").to_string();
            wasm_bindgen_futures::spawn_local(async move {
                TimeoutFuture::new(1_200).await;
                copy_btn.set_text_content(Some(&copy_lbl));
            });
        }
        return;
    }
    if let Ok(Some(chip)) = target.closest(".file-chip")
        && let Some(fpath) = chip.get_attribute("data-file-path")
        && !fpath.is_empty()
    {
        open_file_preview(state, fpath);
    }
}

fn extract_dropped_files(ev: &DragEvent) -> Vec<web_sys::File> {
    let web_ev = ev.as_web_event();
    let raw: &web_sys::DragEvent = web_ev.unchecked_ref();
    let Some(dt) = raw.data_transfer() else {
        return Vec::new();
    };
    let Some(flist) = dt.files() else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(flist.length() as usize);
    for idx in 0..flist.length() {
        if let Some(f) = flist.get(idx) {
            out.push(f);
        }
    }
    out
}

fn is_unrelated_paste_target(ev: &web_sys::ClipboardEvent) -> bool {
    let Some(el) = ev.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) else {
        return false;
    };
    let tag = el.tag_name().to_ascii_uppercase();
    if tag == "INPUT" || tag == "TEXTAREA" {
        return el.id() != "chat-input";
    }
    el.get_attribute("contenteditable").is_some_and(|v| v != "false")
}

fn extract_clipboard_files(ev: &web_sys::ClipboardEvent) -> (Vec<web_sys::File>, String) {
    let Some(dt) = ev.clipboard_data() else {
        return (Vec::new(), String::new());
    };
    let plain = dt.get_data("text/plain").unwrap_or_default();
    let mut files = Vec::new();
    let items = dt.items();
    for idx in 0..items.length() {
        if let Some(item) = items.get(idx)
            && item.kind() == "file"
            && let Ok(Some(f)) = item.get_as_file()
        {
            files.push(f);
        }
    }
    if files.is_empty()
        && let Some(flist) = dt.files()
    {
        for idx in 0..flist.length() {
            if let Some(f) = flist.get(idx) {
                files.push(f);
            }
        }
    }
    (files, plain)
}

fn install_window_paste_listener(state: AppState) {
    let Some(win) = web_sys::window() else {
        return;
    };
    let on_paste = Closure::<dyn FnMut(web_sys::ClipboardEvent)>::new(move |ev| {
        let tg_draft_blocked = state.active_session_key.peek().is_empty()
            && *state.transport_tab.peek() == "tg"
            && !*state.telegram_connected.peek();
        if *state.voice_open.peek()
            || *state.engine_manager_open.peek()
            || *state.needs_onboarding.peek()
            || tg_draft_blocked
            || is_unrelated_paste_target(&ev)
        {
            return;
        }
        let (files, plain) = extract_clipboard_files(&ev);
        if files.is_empty() {
            return;
        }
        let trimmed = plain.trim();
        if trimmed.is_empty() || files.iter().any(|f| f.name() == trimmed) {
            ev.prevent_default();
        }
        wasm_bindgen_futures::spawn_local(async move {
            upload_browser_files(state, files).await;
            focus_by_id("chat-input");
        });
    });
    let _ = win.add_event_listener_with_callback("paste", on_paste.as_ref().unchecked_ref());
    on_paste.forget();
}

/// Root `/dashboard` SPA workspace component.
#[component]
pub fn AppShell() -> Element {
    let mut state = AppState::use_init();
    use_context_provider(|| state);
    let mut drag_active = use_signal(|| false);

    use_hook(move || {
        spawn_dashboard_boot(state);
        install_window_paste_listener(state);
    });

    let lang = *state.lang.read();
    let drawer_open = *state.sidebar_open.read() || *state.inspector_mobile_open.read();
    let backdrop_cls = if drawer_open {
        "drawer-backdrop"
    } else {
        "drawer-backdrop hidden"
    };

    let mut chat_pane_cls = String::from("chat-pane");
    if *state.voice_open.read() {
        chat_pane_cls.push_str(" voice-stage-open");
    }
    if *state.office_open.read() {
        chat_pane_cls.push_str(" office-mode-open");
    }
    let drop_cls = if *drag_active.read() {
        "drop-overlay"
    } else {
        "drop-overlay hidden"
    };

    let studio_split_open = *state.inspector_open.read()
        && (*state.studio.studio_mode.read() || *state.inspector_tab.read() == "browser");
    let grid_cls = if studio_split_open {
        "workspace-grid wide-panel-open"
    } else {
        "workspace-grid"
    };

    rsx! {
        div {
            id: "app-shell",
            class: "app-shell",
            onclick: move |ev| {
                if *state.profile_menu_open.peek() {
                    state.profile_menu_open.set(false);
                    state.profile_creating.set(false);
                }
                let web_ev = ev.as_web_event();
                let raw_mouse: &web_sys::MouseEvent = web_ev.unchecked_ref();
                handle_delegated_shell_click(state, *state.lang.peek(), raw_mouse);
            },
            div {
                id: "drawer-backdrop",
                class: "{backdrop_cls}",
                onclick: move |_| close_mobile_drawers(state),
            }
            div { class: "{grid_cls}",
                Sidebar {}
                main {
                    id: "chat-pane",
                    class: "{chat_pane_cls}",
                    ondragover: move |ev| {
                        ev.prevent_default();
                        drag_active.set(true);
                    },
                    ondragleave: move |_| {
                        drag_active.set(false);
                    },
                    ondrop: move |ev| {
                        ev.prevent_default();
                        drag_active.set(false);
                        let files = extract_dropped_files(&ev);
                        if !files.is_empty() {
                            wasm_bindgen_futures::spawn_local(async move {
                                upload_browser_files(state, files).await;
                            });
                        }
                    },
                    ChatHeader {}
                    VoiceStage {}
                    OfficeStage {}
                    div { id: "drop-overlay", class: "{drop_cls}",
                        div { class: "drop-overlay-box", "{t(lang, \"dropFiles\")}" }
                    }
                    ChatScrollArea {}
                    ComposerFooter {}
                }
                InspectorPanel {}
            }
        }
    }
}
