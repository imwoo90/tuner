//! # Profile-Scoped Zero-Knowledge Credential Vault API (`api_vault.rs`)
//!
//! ## Overview
//! Exposes masked listing, encrypted upsert, and deletion endpoints for `/dashboard/api/vault/entries`,
//! scoping each operation to the requested `~/.tuner/profiles/<profile>/vault` directory.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #vault-api, #profile-vault, #zero-knowledge-credentials

use super::auth_http::{json_err, require_auth, require_mutation_auth};
use super::{resolve_ctx, WebAppCtx};
use crate::security::vault::{VaultEntry, VaultStore};
use axum::{
    extract::{Path as AxumPath, Query},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Extension, Json,
};
use serde::Deserialize;
use std::sync::Arc;

/// Optional target profile query parameter for `/dashboard/api/vault/entries`.
#[derive(Default, Deserialize)]
pub struct VaultProfileQuery {
    /// Target profile slug (`default`, etc.).
    #[serde(default)]
    pub profile: String,
}

/// Lists masked Zero-Knowledge Vault entries (`GET /dashboard/api/vault/entries`).
pub async fn handle_vault_list(
    ext: Option<Extension<Arc<WebAppCtx>>>,
    headers: HeaderMap,
    Query(q): Query<VaultProfileQuery>,
) -> Response {
    let ctx = match resolve_ctx(ext) {
        Ok(c) => c,
        Err(r) => return *r,
    };
    if let Err(r) = require_auth(&ctx, &headers).await {
        return *r;
    }
    let (prof, _, v_dir) = super::office::bots::resolve_profile_dirs(&ctx, Some(&q.profile));
    let store = VaultStore::new(&v_dir);
    match store.list_masked() {
        Ok(entries) => Json(serde_json::json!({ "profile": prof, "entries": entries })).into_response(),
        Err(e) => json_err(StatusCode::INTERNAL_SERVER_ERROR, &e),
    }
}

/// Creates or updates a Vault entry (`POST /dashboard/api/vault/entries`), returning masked rows.
pub async fn handle_vault_upsert(
    ext: Option<Extension<Arc<WebAppCtx>>>,
    headers: HeaderMap,
    Query(q): Query<VaultProfileQuery>,
    Json(payload): Json<VaultEntry>,
) -> Response {
    let ctx = match resolve_ctx(ext) {
        Ok(c) => c,
        Err(r) => return *r,
    };
    if let Err(r) = require_mutation_auth(&ctx, &headers).await {
        return *r;
    }
    let (prof, _, v_dir) = super::office::bots::resolve_profile_dirs(&ctx, Some(&q.profile));
    let store = VaultStore::new(&v_dir);
    if let Err(e) = store.upsert_entry(payload) {
        return json_err(StatusCode::BAD_REQUEST, &e);
    }
    match store.list_masked() {
        Ok(entries) => Json(serde_json::json!({ "profile": prof, "entries": entries })).into_response(),
        Err(e) => json_err(StatusCode::INTERNAL_SERVER_ERROR, &e),
    }
}

/// Deletes a Vault entry by `site_key` (`DELETE /dashboard/api/vault/entries/:site_key`).
pub async fn handle_vault_delete(
    ext: Option<Extension<Arc<WebAppCtx>>>,
    headers: HeaderMap,
    AxumPath(site_key): AxumPath<String>,
    Query(q): Query<VaultProfileQuery>,
) -> Response {
    let ctx = match resolve_ctx(ext) {
        Ok(c) => c,
        Err(r) => return *r,
    };
    if let Err(r) = require_mutation_auth(&ctx, &headers).await {
        return *r;
    }
    let (prof, _, v_dir) = super::office::bots::resolve_profile_dirs(&ctx, Some(&q.profile));
    let store = VaultStore::new(&v_dir);
    if let Err(e) = store.delete_entry(&site_key) {
        return json_err(StatusCode::BAD_REQUEST, &e);
    }
    match store.list_masked() {
        Ok(entries) => Json(serde_json::json!({ "profile": prof, "entries": entries })).into_response(),
        Err(e) => json_err(StatusCode::INTERNAL_SERVER_ERROR, &e),
    }
}
