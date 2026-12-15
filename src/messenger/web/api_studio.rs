//! # Sandboxed Studio Media Metadata & Filmstrip API (`api_studio.rs`)
//!
//! ## Overview
//! Provides authenticated, workspace-sandboxed `ffprobe` frame-accurate metadata
//! (`GET /dashboard/api/studio/video/meta`) and cached horizontal JPEG filmstrip contact sheets
//! (`GET /dashboard/api/studio/video/strip`) for the Tuner Video Studio plugin.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #studio-api, #video-meta, #filmstrip-sprite, #ffprobe, #frame-exact

use super::api_files::validate_preview_file_in_ws;
use super::auth_http::{json_err, require_auth};
use super::{resolve_ctx, WebAppCtx};
use crate::messenger::telegram::review::detect_language;
use axum::{
    extract::Query,
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Extension, Json,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};
use tokio::process::Command;

const PROBE_TIMEOUT_SECS: u64 = 5;
const STRIP_TIMEOUT_SECS: u64 = 15;
const DEFAULT_STRIP_COLS: u32 = 16;

/// Query parameters for `GET /dashboard/api/studio/video/meta`.
#[derive(Deserialize)]
pub struct StudioVideoMetaQuery {
    /// Absolute or workspace-relative video file path.
    pub path: String,
    /// Optional profile ID for workspace-relative path resolution.
    #[serde(default)]
    pub profile: String,
}

/// Query parameters for `GET /dashboard/api/studio/video/strip`.
#[derive(Deserialize)]
pub struct StudioVideoStripQuery {
    /// Absolute or workspace-relative video file path.
    pub path: String,
    /// Optional profile ID for workspace-relative path resolution.
    #[serde(default)]
    pub profile: String,
    /// Number of horizontal thumbnail tiles (`4..=32`, default `16`).
    #[serde(default = "default_strip_cols")]
    pub cols: u32,
}

fn default_strip_cols() -> u32 {
    DEFAULT_STRIP_COLS
}

/// Frame-accurate video metadata response returned by `/dashboard/api/studio/video/meta`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VideoMetaDto {
    /// Whether `ffprobe` succeeded.
    pub probed: bool,
    /// Canonical video path.
    pub path: String,
    /// Video filename.
    pub filename: String,
    /// Frames per second (e.g. `24.0`, `23.976`, `30.0`).
    pub fps: f64,
    /// Exact or estimated total frame count.
    pub total_frames: u64,
    /// Total video duration in seconds.
    pub duration_secs: f64,
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
}

/// Parses an `ffprobe` rational framerate string (e.g. `"24000/1001"` or `"30/1"`) into FPS.
pub(crate) fn parse_rational_fps(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "0/0" {
        return None;
    }
    if let Some((n_s, d_s)) = trimmed.split_once('/') {
        let num = n_s.trim().parse::<f64>().ok()?;
        let den = d_s.trim().parse::<f64>().ok()?;
        if den <= 0.0 || num <= 0.0 {
            return None;
        }
        let fps = num / den;
        if fps.is_finite() && (1.0..=240.0).contains(&fps) {
            return Some(fps);
        }
        return None;
    }
    let val = trimmed.parse::<f64>().ok()?;
    (val.is_finite() && (1.0..=240.0).contains(&val)).then_some(val)
}

fn json_pos_f64(obj: Option<&serde_json::Value>, key: &str) -> Option<f64> {
    obj?.get(key)?
        .as_str()?
        .parse::<f64>()
        .ok()
        .filter(|d| d.is_finite() && *d > 0.0)
}

fn parse_ffprobe_json(canon: &Path, json: &serde_json::Value) -> VideoMetaDto {
    let filename = canon.file_name().and_then(|n| n.to_str()).unwrap_or("video").to_string();
    let stream = json.get("streams").and_then(|s| s.as_array()).and_then(|a| a.first());
    let avg_fps = stream.and_then(|s| s.get("avg_frame_rate")).and_then(|v| v.as_str()).and_then(parse_rational_fps);
    let r_fps = stream.and_then(|s| s.get("r_frame_rate")).and_then(|v| v.as_str()).and_then(parse_rational_fps);
    let fps = avg_fps.or(r_fps).unwrap_or(30.0);
    let duration_secs = json_pos_f64(json.get("format"), "duration")
        .or_else(|| json_pos_f64(stream, "duration"))
        .unwrap_or(0.0);
    let nb_frames = stream
        .and_then(|s| s.get("nb_frames"))
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|&n| n > 0);
    let total_frames = nb_frames.unwrap_or_else(|| {
        if duration_secs > 0.0 { (duration_secs * fps).round().max(1.0) as u64 } else { 0 }
    });
    let width = stream.and_then(|s| s.get("width")).and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    let height = stream.and_then(|s| s.get("height")).and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    VideoMetaDto {
        probed: true,
        path: canon.to_string_lossy().to_string(),
        filename,
        fps: (fps * 1000.0).round() / 1000.0,
        total_frames,
        duration_secs: (duration_secs * 1000.0).round() / 1000.0,
        width,
        height,
    }
}

fn fallback_video_meta(canon: &Path) -> VideoMetaDto {
    let filename = canon
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("video")
        .to_string();
    VideoMetaDto {
        probed: false,
        path: canon.to_string_lossy().to_string(),
        filename,
        fps: 30.0,
        total_frames: 0,
        duration_secs: 0.0,
        width: 0,
        height: 0,
    }
}

async fn probe_video_meta(canon: &Path) -> VideoMetaDto {
    let fut = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=r_frame_rate,avg_frame_rate,nb_frames,width,height,duration",
            "-show_entries",
            "format=duration",
            "-of",
            "json",
        ])
        .arg(canon)
        .output();
    let Ok(Ok(out)) = tokio::time::timeout(Duration::from_secs(PROBE_TIMEOUT_SECS), fut).await
    else {
        return fallback_video_meta(canon);
    };
    if !out.status.success() {
        return fallback_video_meta(canon);
    }
    let Ok(parsed) = serde_json::from_slice::<serde_json::Value>(&out.stdout) else {
        return fallback_video_meta(canon);
    };
    parse_ffprobe_json(canon, &parsed)
}

fn compute_strip_cache_path(tuner_home: &Path, canon: &Path, cols: u32) -> PathBuf {
    let meta = std::fs::metadata(canon).ok();
    let len = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let (secs, nanos) = meta
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| (d.as_secs(), d.subsec_nanos()))
        .unwrap_or((0, 0));
    let key = format!("{}|{}|{}|{}|{}", canon.to_string_lossy(), len, secs, nanos, cols);
    let digest = ring::digest::digest(&ring::digest::SHA256, key.as_bytes());
    let name = format!("{}.jpg", hex::encode(&digest.as_ref()[..16]));
    tuner_home.join("cache").join("studio_strips").join(name)
}

async fn render_filmstrip_sprite(canon: &Path, cache_path: &Path, cols: u32, dur_secs: f64) -> bool {
    if let Some(parent) = cache_path.parent()
        && tokio::fs::create_dir_all(parent).await.is_err()
    {
        return false;
    }
    let safe_dur = if dur_secs > 0.05 { dur_secs } else { 1.0 };
    let sample_fps = ((cols as f64) / safe_dur).clamp(0.01, 60.0);
    let vf = format!(
        "fps={sample_fps:.5},scale=160:90:force_original_aspect_ratio=decrease,\
         pad=160:90:(ow-iw)/2:(oh-ih)/2:color=0x0d1016,tile={cols}x1"
    );
    let tmp_path = cache_path.with_extension(format!("tmp.{}.jpg", std::process::id()));
    let fut = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-i"])
        .arg(canon)
        .args(["-vf", &vf, "-frames:v", "1", "-q:v", "4"])
        .arg(&tmp_path)
        .output();
    let ok = match tokio::time::timeout(Duration::from_secs(STRIP_TIMEOUT_SECS), fut).await {
        Ok(Ok(out)) => out.status.success() && tmp_path.is_file(),
        _ => false,
    };
    if ok && tokio::fs::rename(&tmp_path, cache_path).await.is_ok() {
        return true;
    }
    let _ = tokio::fs::remove_file(&tmp_path).await;
    false
}

fn validate_studio_video(
    ctx: &WebAppCtx,
    profile: &str,
    raw_path: &str,
) -> Result<PathBuf, Box<Response>> {
    let (_, ws_dir, v_dir) = crate::office::bots::resolve_profile_dirs(ctx, Some(profile));
    let canon = validate_preview_file_in_ws(ctx, &ws_dir, &v_dir, raw_path)
        .map_err(|(code, msg)| Box::new(json_err(code, msg)))?;
    if detect_language(&canon) != "video" {
        return Err(Box::new(json_err(
            StatusCode::BAD_REQUEST,
            "Target file is not a supported video",
        )));
    }
    Ok(canon)
}

/// Returns frame-accurate video metadata (`GET /dashboard/api/studio/video/meta`).
pub async fn handle_studio_video_meta(
    ext: Option<Extension<Arc<WebAppCtx>>>,
    headers: HeaderMap,
    Query(q): Query<StudioVideoMetaQuery>,
) -> Response {
    let ctx = match resolve_ctx(ext) {
        Ok(c) => c,
        Err(r) => return *r,
    };
    if let Err(r) = require_auth(&ctx, &headers).await {
        return *r;
    }
    let canon = match validate_studio_video(&ctx, &q.profile, &q.path) {
        Ok(p) => p,
        Err(r) => return *r,
    };
    let meta = probe_video_meta(&canon).await;
    Json(meta).into_response()
}

/// Serves a cached horizontal JPEG filmstrip contact sheet (`GET /dashboard/api/studio/video/strip`).
pub async fn handle_studio_video_strip(
    ext: Option<Extension<Arc<WebAppCtx>>>,
    headers: HeaderMap,
    Query(q): Query<StudioVideoStripQuery>,
) -> Response {
    let ctx = match resolve_ctx(ext) {
        Ok(c) => c,
        Err(r) => return *r,
    };
    if let Err(r) = require_auth(&ctx, &headers).await {
        return *r;
    }
    let canon = match validate_studio_video(&ctx, &q.profile, &q.path) {
        Ok(p) => p,
        Err(r) => return *r,
    };
    let cols = q.cols.clamp(4, 32);
    let cache_path = compute_strip_cache_path(&ctx.tuner_home, &canon, cols);
    if !cache_path.is_file() {
        let meta = probe_video_meta(&canon).await;
        if !render_filmstrip_sprite(&canon, &cache_path, cols, meta.duration_secs).await {
            return StatusCode::NO_CONTENT.into_response();
        }
    }
    let Ok(bytes) = tokio::fs::read(&cache_path).await else {
        return StatusCode::NO_CONTENT.into_response();
    };
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "image/jpeg"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::CACHE_CONTROL, "private, max-age=3600"),
        ],
        bytes,
    )
        .into_response()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_rational_fps_variants() {
        let ntsc = parse_rational_fps("24000/1001").unwrap();
        assert!((ntsc - 23.976).abs() < 0.01);
        assert_eq!(parse_rational_fps("24/1"), Some(24.0));
        assert_eq!(parse_rational_fps("60"), Some(60.0));
        assert_eq!(parse_rational_fps("0/0"), None);
        assert_eq!(parse_rational_fps("bad"), None);
    }

    #[test]
    fn test_parse_ffprobe_json_extracts_exact_frames() {
        let sample = serde_json::json!({
            "streams": [{
                "avg_frame_rate": "24/1",
                "r_frame_rate": "24/1",
                "nb_frames": "672",
                "width": 1080,
                "height": 1920,
                "duration": "28.000000"
            }],
            "format": { "duration": "28.000000" }
        });
        let dto = parse_ffprobe_json(Path::new("/tmp/buldak_v2.mp4"), &sample);
        assert!(dto.probed);
        assert_eq!(dto.fps, 24.0);
        assert_eq!(dto.total_frames, 672);
        assert_eq!(dto.width, 1080);
        assert_eq!(dto.height, 1920);
        assert_eq!(dto.filename, "buldak_v2.mp4");
    }

    #[test]
    fn test_strip_cache_path_changes_with_cols() {
        let dir = tempfile::tempdir().unwrap();
        let vid = dir.path().join("clip.mp4");
        std::fs::write(&vid, b"dummy").unwrap();
        let p16 = compute_strip_cache_path(dir.path(), &vid, 16);
        let p24 = compute_strip_cache_path(dir.path(), &vid, 24);
        assert_ne!(p16, p24);
        assert!(p16.to_string_lossy().ends_with(".jpg"));
    }
}

