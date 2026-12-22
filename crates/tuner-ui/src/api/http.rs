//! # CSRF-Aware Fetch Client & JS Bridges (`api/http.rs`)
//!
//! ## Overview
//! Executes same-origin HTTP requests via `web_sys::Window::fetch_with_request`, automatically
//! attaching `x-tuner-csrf` on mutating verbs (`POST`, `PATCH`, `PUT`, `DELETE`), redirecting to
//! `/dashboard/login` on `401`, and exposing `window.__tunerApiFetch` and `window.__tunerRenderMarkdown`.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #http-client, #csrf-header, #fetch-api, #js-bridge

use crate::api::RawApiResponse;
use crate::utils::dom::{is_login_route, replace_location};
use crate::utils::markdown::render_markdown;
use dioxus::prelude::{ReadableExt, Signal};
use wasm_bindgen::JsCast;
use wasm_bindgen::JsValue;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::JsFuture;

fn is_mutating_method(method: &str) -> bool {
    !matches!(method, "GET" | "HEAD")
}

async fn execute_request(req: &web_sys::Request) -> Result<web_sys::Response, String> {
    let win = web_sys::window().ok_or_else(|| "No window".to_string())?;
    let resp_val = JsFuture::from(win.fetch_with_request(req))
        .await
        .map_err(|e| format!("{e:?}"))?;
    let resp: web_sys::Response = resp_val
        .dyn_into()
        .map_err(|_| "Invalid Response object".to_string())?;
    if resp.status() == 401 && !is_login_route() {
        replace_location("/dashboard/login");
    }
    Ok(resp)
}

async fn read_raw_response(resp: web_sys::Response) -> Result<RawApiResponse, String> {
    let status = resp.status();
    let body = match resp.text() {
        Ok(promise) => JsFuture::from(promise)
            .await
            .ok()
            .and_then(|v| v.as_string())
            .unwrap_or_default(),
        Err(_) => String::new(),
    };
    Ok(RawApiResponse { status, body })
}

/// Performs an authenticated HTTP request with optional JSON string body and CSRF token.
pub async fn api_fetch(
    url: &str,
    method: &str,
    csrf_token: &str,
    json_body: Option<&str>,
) -> Result<RawApiResponse, String> {
    let upper = method.to_ascii_uppercase();
    let init = web_sys::RequestInit::new();
    init.set_method(&upper);
    init.set_credentials(web_sys::RequestCredentials::SameOrigin);
    let headers = web_sys::Headers::new().map_err(|e| format!("{e:?}"))?;
    if is_mutating_method(&upper) && !csrf_token.is_empty() {
        let _ = headers.set("x-tuner-csrf", csrf_token);
    }
    if let Some(body_str) = json_body {
        let _ = headers.set("Content-Type", "application/json");
        init.set_body(&JsValue::from_str(body_str));
    }
    init.set_headers(&headers);
    let req = web_sys::Request::new_with_str_and_init(url, &init).map_err(|e| format!("{e:?}"))?;
    let resp = execute_request(&req).await?;
    read_raw_response(resp).await
}

/// Convenience helper for `GET` requests returning deserialized JSON.
pub async fn api_get_json<T: for<'de> serde::Deserialize<'de>>(url: &str) -> Result<T, String> {
    let res = api_fetch(url, "GET", "", None).await?;
    if !res.ok() {
        return Err(res.error_message().unwrap_or_else(|| format!("HTTP {}", res.status)));
    }
    res.json::<T>().ok_or_else(|| "Invalid JSON payload".to_string())
}

/// Convenience helper for mutating JSON requests (`POST`, `PATCH`, `DELETE`).
pub async fn api_mutate_json<B: serde::Serialize>(
    url: &str,
    method: &str,
    csrf_token: &str,
    payload: &B,
) -> Result<RawApiResponse, String> {
    let encoded = serde_json::to_string(payload).map_err(|e| e.to_string())?;
    api_fetch(url, method, csrf_token, Some(&encoded)).await
}

/// Returns a clean upload filename, synthesizing `clipboard.<ext>` for unnamed pasted images.
pub fn resolve_upload_filename(raw_name: &str, mime_type: &str) -> String {
    let trimmed = raw_name.trim();
    if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("blob") {
        return trimmed.to_string();
    }
    let ext = match mime_type.trim().to_ascii_lowercase().as_str() {
        "image/png" => "png",
        "image/jpeg" | "image/jpg" => "jpg",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "image/bmp" => "bmp",
        "image/avif" => "avif",
        "application/pdf" => "pdf",
        _ => "bin",
    };
    format!("clipboard.{ext}")
}

/// Uploads a single [`web_sys::File`] via `multipart/form-data` to `/dashboard/api/sessions/upload`.
pub async fn api_upload_file(
    csrf_token: &str,
    session_key: &str,
    file: &web_sys::File,
) -> Result<RawApiResponse, String> {
    let fd = web_sys::FormData::new().map_err(|e| format!("{e:?}"))?;
    let _ = fd.append_with_str("session_key", session_key);
    let fname = resolve_upload_filename(&file.name(), &file.type_());
    let _ = fd.append_with_blob_and_filename("file", file, &fname);
    post_upload_formdata(csrf_token, &fd).await
}

/// Uploads raw PNG bytes (e.g. a Studio frame-region crop) to `/dashboard/api/sessions/upload`.
pub async fn api_upload_png_bytes(
    csrf_token: &str,
    session_key: &str,
    filename: &str,
    bytes: &[u8],
) -> Result<RawApiResponse, String> {
    let arr = js_sys::Uint8Array::from(bytes);
    let parts = js_sys::Array::of1(&arr.into());
    let bag = web_sys::BlobPropertyBag::new();
    bag.set_type("image/png");
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &bag)
        .map_err(|e| format!("{e:?}"))?;
    let fd = web_sys::FormData::new().map_err(|e| format!("{e:?}"))?;
    let _ = fd.append_with_str("session_key", session_key);
    let _ = fd.append_with_blob_and_filename("file", &blob, filename);
    post_upload_formdata(csrf_token, &fd).await
}

async fn post_upload_formdata(
    csrf_token: &str,
    fd: &web_sys::FormData,
) -> Result<RawApiResponse, String> {
    let init = web_sys::RequestInit::new();
    init.set_method("POST");
    init.set_credentials(web_sys::RequestCredentials::SameOrigin);
    init.set_body(fd);
    let headers = web_sys::Headers::new().map_err(|e| format!("{e:?}"))?;
    if !csrf_token.is_empty() {
        let _ = headers.set("x-tuner-csrf", csrf_token);
    }
    init.set_headers(&headers);
    let req = web_sys::Request::new_with_str_and_init("/dashboard/api/sessions/upload", &init)
        .map_err(|e| format!("{e:?}"))?;
    let resp = execute_request(&req).await?;
    read_raw_response(resp).await
}

fn copy_js_headers_into(src: &JsValue, dst: &web_sys::Headers) {
    if src.is_null() || src.is_undefined() {
        return;
    }
    if let Ok(existing) = src.clone().dyn_into::<web_sys::Headers>() {
        if let Ok(Some(it)) = js_sys::try_iter(&existing) {
            for item in it.flatten() {
                let arr = js_sys::Array::from(&item);
                if let (Some(k), Some(v)) = (arr.get(0).as_string(), arr.get(1).as_string()) {
                    let _ = dst.set(&k, &v);
                }
            }
        }
        return;
    }
    if src.is_object() {
        let entries = js_sys::Object::entries(src.unchecked_ref());
        for i in 0..entries.length() {
            let pair = js_sys::Array::from(&entries.get(i));
            if let (Some(k), Some(v)) = (pair.get(0).as_string(), pair.get(1).as_string()) {
                let _ = dst.set(&k, &v);
            }
        }
    }
}

fn build_js_fetch_promise(url: String, opts_val: JsValue, csrf: String) -> js_sys::Promise {
    wasm_bindgen_futures::future_to_promise(async move {
        let win = web_sys::window().ok_or_else(|| JsValue::from_str("No window"))?;
        let init = web_sys::RequestInit::new();
        init.set_credentials(web_sys::RequestCredentials::SameOrigin);
        let mut method = "GET".to_string();
        let headers = web_sys::Headers::new()?;
        if opts_val.is_object() {
            if let Ok(m) = js_sys::Reflect::get(&opts_val, &JsValue::from_str("method"))
                && let Some(ms) = m.as_string()
            {
                method = ms.to_ascii_uppercase();
            }
            if let Ok(h) = js_sys::Reflect::get(&opts_val, &JsValue::from_str("headers")) {
                copy_js_headers_into(&h, &headers);
            }
            if let Ok(b) = js_sys::Reflect::get(&opts_val, &JsValue::from_str("body"))
                && !b.is_undefined()
                && !b.is_null()
            {
                init.set_body(&b);
            }
        }
        init.set_method(&method);
        if is_mutating_method(&method) && !csrf.is_empty() {
            let _ = headers.set("x-tuner-csrf", &csrf);
        }
        init.set_headers(&headers);
        let req = web_sys::Request::new_with_str_and_init(&url, &init)?;
        let resp_val = JsFuture::from(win.fetch_with_request(&req)).await?;
        if let Ok(resp) = resp_val.clone().dyn_into::<web_sys::Response>()
            && resp.status() == 401
            && !is_login_route()
        {
            replace_location("/dashboard/login");
        }
        Ok(resp_val)
    })
}

/// Installs `window.__tunerRenderMarkdown` and `window.__tunerApiFetch` for E2E & module interop.
pub fn install_js_bridges(csrf_signal: Signal<String>) {
    let Some(win) = web_sys::window() else {
        return;
    };
    let md_cb = Closure::<dyn Fn(String) -> String>::new(|md: String| render_markdown(&md));
    let _ = js_sys::Reflect::set(&win, &JsValue::from_str("__tunerRenderMarkdown"), md_cb.as_ref());
    md_cb.forget();

    let fetch_cb = Closure::<dyn Fn(JsValue, JsValue) -> js_sys::Promise>::new(
        move |url_val: JsValue, opts_val: JsValue| {
            let url = url_val.as_string().unwrap_or_default();
            let csrf = csrf_signal.peek().clone();
            build_js_fetch_promise(url, opts_val, csrf)
        },
    );
    let _ = js_sys::Reflect::set(&win, &JsValue::from_str("__tunerApiFetch"), fetch_cb.as_ref());
    fetch_cb.forget();
}

#[cfg(test)]
mod tests {
    use super::resolve_upload_filename;

    #[test]
    fn test_resolve_upload_filename_handles_screenshots_and_named_files() {
        assert_eq!(resolve_upload_filename("image.png", "image/png"), "image.png");
        assert_eq!(resolve_upload_filename("", "image/png"), "clipboard.png");
        assert_eq!(resolve_upload_filename("blob", "image/jpeg"), "clipboard.jpg");
        assert_eq!(resolve_upload_filename("  ", "image/webp"), "clipboard.webp");
        assert_eq!(resolve_upload_filename("", "application/octet-stream"), "clipboard.bin");
    }
}
