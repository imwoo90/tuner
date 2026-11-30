//! # External Hot-Swappable Web Dashboard Asset Server (`assets_http.rs`)
//!
//! ## Overview
//! Serves the external Web Dashboard UI bundle (`index.html`, `login.html`, `sw.js`,
//! `manifest.webmanifest`, `icon.svg`, and nested `/dashboard/assets/*` WASM/JS/CSS files)
//! directly from disk with zero compile-time asset embedding, weak `ETag` `304 Not Modified`
//! caching for live `--upgrade-ui` hot-swaps, strict path-traversal rejection, and `--no-ui`
//! (`TUNER_NO_UI=1`) headless mode enforcement.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #web-assets, #ui-bundle-server, #wasm-mime, #etag-hotswap, #headless-no-ui

use super::auth_http::require_auth;
use super::{resolve_ctx, WebAppCtx};
use axum::{
    extract::Path,
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Extension,
};
use std::path::{Path as FsPath, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

const DISABLED_MSG: &str = "Web Dashboard UI is disabled (--no-ui headless mode)";
const MISSING_BUNDLE_MSG: &str =
    "Web Dashboard UI bundle not found on disk. Run 'tuner --upgrade-ui' to install.";

static CLI_NO_UI: AtomicBool = AtomicBool::new(false);

/// Records whether `--no-ui` was passed on the daemon command line.
pub fn set_cli_no_ui(disabled: bool) {
    CLI_NO_UI.store(disabled, Ordering::Relaxed);
}

/// Returns `true` when the Web Dashboard static UI is disabled via `--no-ui` or `TUNER_NO_UI`.
pub fn ui_disabled() -> bool {
    CLI_NO_UI.load(Ordering::Relaxed)
        || std::env::var("TUNER_NO_UI")
            .is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
}

fn disabled_response() -> Response {
    (StatusCode::NOT_FOUND, DISABLED_MSG).into_response()
}

fn is_non_empty_dir(path: &FsPath) -> bool {
    path.is_dir() && std::fs::read_dir(path).is_ok_and(|mut it| it.next().is_some())
}

/// Resolves the active disk UI directory in priority order:
/// 1. `TUNER_UI_DIR` env var (if non-empty dir exists)
/// 2. `<current_exe_parent>/ui` (e.g. `~/.tuner/bin/ui`)
/// 3. `<tuner_home>/ui` (`~/.tuner/ui`)
/// 4. `<CARGO_MANIFEST_DIR>/ui-dist` (dev/test fallback if dir exists)
pub fn resolve_ui_dir() -> Option<PathBuf> {
    resolve_ui_dir_for(None)
}

fn resolve_ui_dir_for(ctx: Option<&WebAppCtx>) -> Option<PathBuf> {
    if let Ok(raw) = std::env::var("TUNER_UI_DIR") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            let env_dir = PathBuf::from(trimmed);
            if is_non_empty_dir(&env_dir) {
                return Some(env_dir);
            }
        }
    }
    if let Some(exe_ui) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("ui")))
        && is_non_empty_dir(&exe_ui)
    {
        return Some(exe_ui);
    }
    let tuner_home = ctx
        .map(|c| c.tuner_home.clone())
        .or_else(|| super::global_web_ctx().map(|c| c.tuner_home.clone()))
        .unwrap_or_else(|| crate::workspace::paths::resolve_paths(None, None, None, None).tuner_home);
    let home_ui = tuner_home.join("ui");
    if is_non_empty_dir(&home_ui) {
        return Some(home_ui);
    }
    let dev_dist = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("ui-dist");
    if dev_dist.is_dir() {
        return Some(dev_dist);
    }
    None
}

/// Maps asset file extensions to strict `Content-Type` header values (including `application/wasm`).
pub fn detect_asset_mime(path: &FsPath) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase());
    match ext.as_deref() {
        Some("wasm") => "application/wasm",
        Some("js" | "mjs") => "application/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("json" | "map") => "application/json",
        Some("webmanifest") => "application/manifest+json",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("html") => "text/html; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// Computes a deterministic weak `ETag` from file byte length and modification timestamp.
pub fn compute_weak_etag(meta: &std::fs::Metadata) -> String {
    let len = meta.len();
    let (secs, nanos) = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| (d.as_secs(), d.subsec_nanos()))
        .unwrap_or((0, 0));
    format!("W/\"{len}-{secs}-{nanos}\"")
}

fn is_unsafe_rel_path(rel_path: &str) -> bool {
    rel_path.is_empty()
        || rel_path.contains("..")
        || rel_path.contains('\\')
        || rel_path.contains('\0')
        || rel_path.starts_with('/')
}

async fn serve_html_no_store(primary: PathBuf, fallback: Option<PathBuf>) -> Response {
    let target = if primary.is_file() {
        Some(primary)
    } else {
        fallback.filter(|p| p.is_file())
    };
    let Some(file_path) = target else {
        return (StatusCode::NOT_FOUND, MISSING_BUNDLE_MSG).into_response();
    };
    let Ok(bytes) = tokio::fs::read(&file_path).await else {
        return (StatusCode::NOT_FOUND, MISSING_BUNDLE_MSG).into_response();
    };
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::CACHE_CONTROL, "no-store, no-cache, must-revalidate"),
        ],
        bytes,
    )
        .into_response()
}

pub(crate) async fn handle_dashboard_page(
    ext: Option<Extension<Arc<WebAppCtx>>>,
    headers: HeaderMap,
) -> Response {
    if ui_disabled() {
        return disabled_response();
    }
    let ctx = match resolve_ctx(ext) {
        Ok(c) => c,
        Err(r) => return *r,
    };
    if require_auth(&ctx, &headers).await.is_err() {
        return (StatusCode::SEE_OTHER, [(header::LOCATION, "/dashboard/login")]).into_response();
    }
    let Some(ui_dir) = resolve_ui_dir_for(Some(&ctx)) else {
        return (StatusCode::NOT_FOUND, MISSING_BUNDLE_MSG).into_response();
    };
    serve_html_no_store(ui_dir.join("index.html"), Some(ui_dir.join("dashboard.html"))).await
}

pub(crate) async fn handle_login_page(ext: Option<Extension<Arc<WebAppCtx>>>) -> Response {
    if ui_disabled() {
        return disabled_response();
    }
    let ctx_ref = ext.as_ref().map(|Extension(c)| c.as_ref());
    let Some(ui_dir) = resolve_ui_dir_for(ctx_ref) else {
        return (StatusCode::NOT_FOUND, MISSING_BUNDLE_MSG).into_response();
    };
    serve_html_no_store(ui_dir.join("login.html"), Some(ui_dir.join("index.html"))).await
}

pub(crate) async fn handle_manifest(ext: Option<Extension<Arc<WebAppCtx>>>) -> Response {
    serve_root_static_file(ext, "manifest.webmanifest", "application/manifest+json").await
}

pub(crate) async fn handle_icon(ext: Option<Extension<Arc<WebAppCtx>>>) -> Response {
    serve_root_static_file(ext, "icon.svg", "image/svg+xml").await
}

async fn serve_root_static_file(
    ext: Option<Extension<Arc<WebAppCtx>>>,
    filename: &str,
    mime: &'static str,
) -> Response {
    if ui_disabled() {
        return disabled_response();
    }
    let ctx_ref = ext.as_ref().map(|Extension(c)| c.as_ref());
    let Some(ui_dir) = resolve_ui_dir_for(ctx_ref) else {
        return (StatusCode::NOT_FOUND, MISSING_BUNDLE_MSG).into_response();
    };
    let Ok(bytes) = tokio::fs::read(ui_dir.join(filename)).await else {
        return (StatusCode::NOT_FOUND, "Asset not found").into_response();
    };
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, mime),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        bytes,
    )
        .into_response()
}

pub(crate) async fn handle_sw(ext: Option<Extension<Arc<WebAppCtx>>>) -> Response {
    if ui_disabled() {
        return disabled_response();
    }
    let ctx_ref = ext.as_ref().map(|Extension(c)| c.as_ref());
    let Some(ui_dir) = resolve_ui_dir_for(ctx_ref) else {
        return (StatusCode::NOT_FOUND, MISSING_BUNDLE_MSG).into_response();
    };
    let Ok(bytes) = tokio::fs::read(ui_dir.join("sw.js")).await else {
        return (StatusCode::NOT_FOUND, "Service worker not found").into_response();
    };
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/javascript; charset=utf-8"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::CACHE_CONTROL, "no-cache"),
            (header::HeaderName::from_static("service-worker-allowed"), "/dashboard"),
        ],
        bytes,
    )
        .into_response()
}

fn etag_matches(headers: &HeaderMap, etag: &str) -> bool {
    headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|raw| raw.split(',').any(|part| part.trim() == etag))
}

fn resolve_safe_asset_file(ui_dir: &FsPath, rel_path: &str) -> Option<(PathBuf, std::fs::Metadata)> {
    let assets_root = ui_dir.join("assets");
    let canon_root = std::fs::canonicalize(&assets_root).ok()?;
    let canon_file = std::fs::canonicalize(assets_root.join(rel_path)).ok()?;
    if !canon_file.starts_with(&canon_root) || !canon_file.is_file() {
        return None;
    }
    let meta = std::fs::metadata(&canon_file).ok()?;
    Some((canon_file, meta))
}

pub(crate) async fn handle_asset(
    ext: Option<Extension<Arc<WebAppCtx>>>,
    Path(rel_path): Path<String>,
    headers: HeaderMap,
) -> Response {
    if ui_disabled() {
        return disabled_response();
    }
    if is_unsafe_rel_path(&rel_path) {
        return (StatusCode::BAD_REQUEST, "Invalid asset path").into_response();
    }
    let ctx_ref = ext.as_ref().map(|Extension(c)| c.as_ref());
    let Some(ui_dir) = resolve_ui_dir_for(ctx_ref) else {
        return (StatusCode::NOT_FOUND, MISSING_BUNDLE_MSG).into_response();
    };
    let Some((canon_file, meta)) = resolve_safe_asset_file(&ui_dir, &rel_path) else {
        return (StatusCode::NOT_FOUND, "Asset not found").into_response();
    };
    let etag = compute_weak_etag(&meta);
    if etag_matches(&headers, &etag) {
        let mut res = StatusCode::NOT_MODIFIED.into_response();
        if let Ok(hv) = HeaderValue::from_str(&etag) {
            res.headers_mut().insert(header::ETAG, hv);
        }
        res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
        return res;
    }
    let Ok(bytes) = tokio::fs::read(&canon_file).await else {
        return (StatusCode::NOT_FOUND, "Asset not found").into_response();
    };
    let mut res = (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, detect_asset_mime(&canon_file)),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        bytes,
    )
        .into_response();
    if let Ok(hv) = HeaderValue::from_str(&etag) {
        res.headers_mut().insert(header::ETAG, hv);
    }
    res
}
