//! # Antigravity Live Model Catalog Cache (`model_spec_catalog.rs`)
//!
//! ## Overview
//! Maintains the TTL-refreshed in-memory `agy models` capability cache, base-model
//! lookup helpers, retired-model auto-healing (`gemini-3.8-flash` / `gemini-4-argon`),
//! and the `agy 1.6.4` static fallback model catalog.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #agy-catalog, #model-cache, #fallback-models, #retired-model-healing

use crate::cli::common::strip_effort_suffix;
use std::sync::{LazyLock, RwLock};
use std::time::Instant;

type CatalogState = (Option<Instant>, Vec<String>);

static LIVE_AGY_CATALOG: LazyLock<RwLock<CatalogState>> =
    LazyLock::new(|| RwLock::new((None, Vec::new())));

#[cfg(not(test))]
static CATALOG_REFRESH_LOCK: LazyLock<tokio::sync::Mutex<()>> =
    LazyLock::new(|| tokio::sync::Mutex::new(()));

#[cfg(not(test))]
const CATALOG_TTL: std::time::Duration = std::time::Duration::from_secs(600);

/// Updates the in-memory `agy models` catalog used to detect newly introduced
/// effortless, single-variant, or extended-effort models dynamically at runtime.
/// No-op under `#[cfg(test)]` to keep parallel unit tests isolated from host `agy`.
pub fn update_live_catalog(models: &[String]) {
    #[cfg(test)]
    {
        let _ = models;
    }
    #[cfg(not(test))]
    {
        if models.is_empty() {
            return;
        }
        if let Ok(mut guard) = LIVE_AGY_CATALOG.write() {
            *guard = (Some(Instant::now()), models.to_vec());
        }
    }
}

#[cfg(not(test))]
fn is_catalog_fresh() -> bool {
    LIVE_AGY_CATALOG
        .read()
        .ok()
        .is_some_and(|g| !g.1.is_empty() && g.0.is_some_and(|t| t.elapsed() < CATALOG_TTL))
}

pub(super) fn with_live_catalog<R>(f: impl FnOnce(Option<&[String]>) -> R) -> R {
    let guard = LIVE_AGY_CATALOG.read().ok();
    let cat = guard.as_ref().map(|g| g.1.as_slice()).filter(|c| !c.is_empty());
    f(cat)
}

/// Lazily populates or refreshes the `agy models` capability cache when empty or older
/// than 10 minutes (`CATALOG_TTL`). No-op under `#[cfg(test)]`.
pub async fn ensure_live_catalog_fresh() {
    #[cfg(not(test))]
    {
        if is_catalog_fresh() {
            return;
        }
        let _guard = CATALOG_REFRESH_LOCK.lock().await;
        if !is_catalog_fresh() {
            let models = super::super::discovery::discover_models("agy").await;
            update_live_catalog(&models);
        }
    }
}

pub(super) fn cat_has_base(cat: &[String], target_base: &str) -> bool {
    cat.iter().any(|m| {
        m.eq_ignore_ascii_case(target_base)
            || strip_effort_suffix(m).0.eq_ignore_ascii_case(target_base)
    })
}

pub(super) fn heal_retired_in_catalog<'a>(norm: &'a str, cat: &[String]) -> &'a str {
    if cat_has_base(cat, norm) {
        return norm;
    }
    match norm {
        "gemini-3.8-flash" if cat_has_base(cat, "gemini-4-hydrogen") => "gemini-4-hydrogen",
        "gemini-4-argon" if cat_has_base(cat, "gemini-4-carbon") => "gemini-4-carbon",
        "gemini-4-argon" if cat_has_base(cat, "gemini-4-neon") => "gemini-4-neon",
        _ => norm,
    }
}

/// Checks whether `canonical_or_base` appears in the cached live `agy models` list.
pub fn is_in_live_catalog(canonical_or_base: &str) -> bool {
    let low = canonical_or_base.trim().to_ascii_lowercase();
    with_live_catalog(|cat| cat.is_some_and(|c| cat_has_base(c, &low)))
}

/// Static fallback Antigravity (`agy 1.6.4`) model catalog when live `agy models` fails.
pub fn fallback_models() -> Vec<String> {
    [
        "gemini-4-neon-high", "gemini-4-neon-xhigh", "gemini-4-neon-medium", "gemini-4-neon-low",
        "gemini-4-carbon-medium", "gemini-4-carbon-high", "gemini-4-carbon-low",
        "gemini-helium-high", "gemini-helium-xhigh", "gemini-helium-medium", "gemini-helium-low",
        "gemini-4-hydrogen-high", "gemini-4-hydrogen-xhigh", "gemini-4-hydrogen-medium", "gemini-4-hydrogen-low",
        "gemini-pro-orchestrator-neon", "gemini-pro-orchestrator", "gemini-pro-orchestrator-argon",
        "claude-opus-5-5-low", "claude-opus-5-5-medium", "claude-opus-5-5-high",
        "claude-sonnet-5-5-low", "claude-sonnet-5-5-medium", "claude-sonnet-5-5-high",
        "antigravity-default",
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}
