//! # Browser DOM & Storage Wrappers (`utils/dom.rs`)
//!
//! ## Overview
//! Encapsulates `web_sys` interactions for URL inspection, redirects, `localStorage`, theme/lang
//! document attributes, mobile viewport checks, clipboard writes, chat auto-scroll, and PWA SW setup.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #web-sys, #dom-utils, #local-storage, #theme, #viewport, #clipboard

use crate::utils::url::decode_uri_component;
use wasm_bindgen::JsCast;
use wasm_bindgen::JsValue;

/// Returns the current `window.location.pathname`, defaulting to `"/dashboard"`.
pub fn current_pathname() -> String {
    web_sys::window()
        .and_then(|w| w.location().pathname().ok())
        .unwrap_or_else(|| "/dashboard".to_string())
}

/// Returns `true` when the browser is currently on `/dashboard/login`.
pub fn is_login_route() -> bool {
    let p = current_pathname();
    p == "/dashboard/login" || p.starts_with("/dashboard/login/")
}

/// Extracts a decoded query string parameter from `window.location.search`.
pub fn query_param(target_key: &str) -> Option<String> {
    let search = web_sys::window()?.location().search().ok()?;
    let trimmed = search.strip_prefix('?').unwrap_or(&search);
    for pair in trimmed.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if decode_uri_component(k) == target_key {
            return Some(decode_uri_component(v));
        }
    }
    None
}

/// Navigates the browser via `window.location.replace(url)`.
pub fn replace_location(url: &str) {
    if let Some(w) = web_sys::window() {
        let _ = w.location().replace(url);
    }
}

/// Reads a key from `window.localStorage`.
pub fn local_storage_get(key: &str) -> Option<String> {
    web_sys::window()?
        .local_storage()
        .ok()
        .flatten()?
        .get_item(key)
        .ok()
        .flatten()
}

/// Writes a key-value pair to `window.localStorage`.
pub fn local_storage_set(key: &str, value: &str) {
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = storage.set_item(key, value);
    }
}

/// Returns `navigator.language` if available.
pub fn browser_language() -> Option<String> {
    web_sys::window()?.navigator().language()
}

/// Sets the `<html lang="...">` attribute on `document.documentElement`.
pub fn set_document_lang(lang_code: &str) {
    if let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.document_element())
    {
        let _ = el.set_attribute("lang", lang_code);
    }
}

/// Checks whether dark mode is currently active via `data-theme` or `prefers-color-scheme`.
pub fn effective_is_dark_theme() -> bool {
    let Some(win) = web_sys::window() else {
        return false;
    };
    if let Some(attr) = win
        .document()
        .and_then(|d| d.document_element())
        .and_then(|el| el.get_attribute("data-theme"))
    {
        return attr == "dark";
    }
    win.match_media("(prefers-color-scheme: dark)")
        .ok()
        .flatten()
        .is_some_and(|mq| mq.matches())
}

/// Updates `<html data-theme="...">` and persists `"tuner_theme"` in `localStorage`.
pub fn apply_theme(theme: &str) {
    if let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.document_element())
    {
        let _ = el.set_attribute("data-theme", theme);
    }
    local_storage_set("tuner_theme", theme);
}

/// Returns `true` when viewport width is `<= 640px` (compact mobile layout).
pub fn is_compact_mobile_viewport() -> bool {
    let Some(win) = web_sys::window() else {
        return false;
    };
    if let Ok(Some(mq)) = win.match_media("(max-width: 640px)") {
        return mq.matches();
    }
    win.inner_width()
        .ok()
        .and_then(|v| v.as_f64())
        .is_some_and(|w| w <= 640.0)
}

/// Returns `true` when viewport width is `<= 1023px` (slide-over sidebar/inspector drawer layout).
pub fn is_drawer_mobile_viewport() -> bool {
    let Some(win) = web_sys::window() else {
        return false;
    };
    if let Ok(Some(mq)) = win.match_media("(max-width: 1023px)") {
        return mq.matches();
    }
    win.inner_width()
        .ok()
        .and_then(|v| v.as_f64())
        .is_some_and(|w| w <= 1023.0)
}

/// Copies UTF-8 text to the system clipboard via `navigator.clipboard.writeText`.
pub fn copy_text_to_clipboard(text: &str) {
    if let Some(win) = web_sys::window() {
        let clip = win.navigator().clipboard();
        let _ = clip.write_text(text);
    }
}

/// Checks whether `#chat-scroll` is within 140px of the bottom.
pub fn is_chat_near_bottom() -> bool {
    let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id("chat-scroll"))
    else {
        return true;
    };
    (el.scroll_height() - el.scroll_top() - el.client_height()) < 140
}

/// Scrolls `#chat-scroll` to its bottom offset.
pub fn scroll_chat_to_bottom() {
    scroll_element_to_bottom("chat-scroll");
}

/// Scrolls any scrollable container element by `id` to its bottom offset.
pub fn scroll_element_to_bottom(id: &str) {
    if let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(id))
    {
        el.set_scroll_top(el.scroll_height());
    }
}

/// Opens an external URL in a new browser tab (`_blank`, `noopener`).
pub fn open_external_url(url: &str) {
    if let Some(win) = web_sys::window() {
        let _ = win.open_with_url_and_target_and_features(url, "_blank", "noopener");
    }
}

/// Posts `{ type: "tuner_set_lang", lang }` to `#hitl-iframe` if currently mounted.
pub fn post_lang_to_hitl_iframe(lang_code: &str) {
    let Some(win) = web_sys::window() else {
        return;
    };
    let Ok(origin) = win.location().origin() else {
        return;
    };
    let Some(frame) = win
        .document()
        .and_then(|d| d.get_element_by_id("hitl-iframe"))
        .and_then(|el| el.dyn_into::<web_sys::HtmlIFrameElement>().ok())
    else {
        return;
    };
    let Some(cw) = frame.content_window() else {
        return;
    };
    let msg = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&msg, &JsValue::from_str("type"), &JsValue::from_str("tuner_set_lang"));
    let _ = js_sys::Reflect::set(&msg, &JsValue::from_str("lang"), &JsValue::from_str(lang_code));
    let _ = cw.post_message(&msg, &origin);
}

/// Focuses a DOM element by ID if present.
pub fn focus_by_id(id: &str) {
    if let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(id))
        .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
    {
        let _ = el.focus();
    }
}

/// Triggers `.click()` on a DOM element by ID (e.g. hidden file input).
pub fn click_by_id(id: &str) {
    if let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(id))
        .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
    {
        el.click();
    }
}

/// Adjusts a `<textarea>` height dynamically up to `160px`, or resets when empty.
pub fn sync_textarea_height(id: &str, reset: bool) {
    let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(id))
    else {
        return;
    };
    let _ = el.set_attribute("style", "height:auto;");
    if !reset {
        let h = el.scroll_height().min(160);
        let _ = el.set_attribute("style", &format!("height:{h}px;"));
    }
}

/// Registers `/dashboard/sw.js` with `{ scope: "/dashboard" }` when `navigator.serviceWorker` exists.
pub fn register_service_worker() {
    let Some(win) = web_sys::window() else {
        return;
    };
    let nav = win.navigator();
    let Ok(sw_val) = js_sys::Reflect::get(&nav, &JsValue::from_str("serviceWorker")) else {
        return;
    };
    if sw_val.is_undefined() || sw_val.is_null() {
        return;
    }
    let Ok(reg_fn) = js_sys::Reflect::get(&sw_val, &JsValue::from_str("register"))
        .and_then(|v| v.dyn_into::<js_sys::Function>())
    else {
        return;
    };
    let opts = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&opts, &JsValue::from_str("scope"), &JsValue::from_str("/dashboard"));
    let _ = reg_fn.call2(&sw_val, &JsValue::from_str("/dashboard/sw.js"), &opts);
}

/// Returns the current Unix epoch milliseconds via `js_sys::Date::now()`.
pub fn now_epoch_ms() -> f64 {
    js_sys::Date::now()
}
