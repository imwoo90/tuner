//! # Tuner Web Dashboard WASM Entry Point (`tuner-ui/src/main.rs`)
//!
//! ## Overview
//! Bootstraps the Dioxus 0.7 WebAssembly Single-Page Application (`tuner-ui`), routing
//! `/dashboard/login` to `<LoginView />` and `/dashboard` to `<AppShell />`.
//!
//! ## Submodules
//! - [`api`] (`api/mod.rs`): CSRF-aware `fetch` client, JS bridges, and auto-reconnecting WebSocket.
//! - [`components`] (`components/mod.rs`): Login, AppShell, Sidebar, Header, Chat, and Stage panels.
//! - [`i18n`] (`i18n/mod.rs`): Complete bilingual (`ko` / `en`) string lookup and command catalog.
//! - [`state`] (`state/mod.rs`): Global `Signal`-backed reactive application store and actions.
//! - [`utils`] (`utils/mod.rs`): Pure-Rust safe Markdown renderer, URL/Base64 helpers, and DOM wrappers.
//!
//! ## Search Tags
//! #tuner-ui, #wasm-spa, #dioxus-entry, #dashboard-root

pub mod api;
pub mod components;
pub mod i18n;
pub mod state;
pub mod utils;

use components::app_shell::AppShell;
use components::login::LoginView;
use dioxus::prelude::*;
use utils::dom::is_login_route;

fn main() {
    dioxus::launch(App);
}

/// Root router-free SPA switch mounting `<LoginView />` on `/dashboard/login` or `<AppShell />`.
#[component]
pub fn App() -> Element {
    if is_login_route() {
        rsx! { LoginView {} }
    } else {
        rsx! { AppShell {} }
    }
}
