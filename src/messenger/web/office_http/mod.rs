//! # Virtual Office HTTP Control Plane (`web/office_http/mod.rs`)
//!
//! ## Overview
//! Thin Axum HTTP router mounting `/dashboard/api/office/*` endpoints onto the core
//! top-level [`crate::office`] Multi-Profile Virtual Office subsystem.
//!
//! ## Submodules
//! - [`api_bots`] (`api_bots.rs`): REST endpoints for live office state and specialist bot CRUD.
//! - [`api_rooms`] (`api_rooms.rs`): REST endpoints for multi-bot rooms and synchronous discussions.
//!
//! ## Search Tags
//! #office-http, #axum-office-routes, #office-api

pub mod api_bots;
pub mod api_rooms;

use axum::{
    routing::{get, patch, post},
    Router,
};

/// Builds `/dashboard/api/office/*` routes merged into the main dashboard router.
pub fn office_routes() -> Router {
    Router::new()
        .route("/dashboard/api/office/state", get(api_bots::handle_get_office_state))
        .route("/dashboard/api/office/bots", post(api_bots::handle_create_bot))
        .route(
            "/dashboard/api/office/bots/:bot_id",
            patch(api_bots::handle_update_bot).delete(api_bots::handle_delete_bot),
        )
        .route("/dashboard/api/office/rooms", post(api_rooms::handle_create_office_room))
        .route("/dashboard/api/office/discuss", post(api_rooms::handle_office_discuss))
}
