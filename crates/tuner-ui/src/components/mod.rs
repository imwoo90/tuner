//! # UI Component Tree (`components/mod.rs`)
//!
//! ## Overview
//! Organizes all Dioxus 0.7 components for the Tuner Web Dashboard SPA: Login, AppShell,
//! Top-Left Multi-Profile Switcher, Sidebar & Session Rows, Chat Header, Chat Stream & Composer,
//! Virtual Office Board, Onboarding/Engine Manager, Right Inspector, and Voice Desk Stage.
//!
//! ## Submodules
//! - [`app_shell`] (`app_shell.rs`): Root 3-pane `#app-shell` layout, delegated click handlers, and file dropzone.
//! - [`chat`] (`chat/mod.rs`): Center chat scroll container, message bubbles, `AskQuestion` card, and composer.
//! - [`header`] (`header.rs`): Top `#topic-banner` chat header and global action buttons.
//! - [`inspector`] (`inspector/mod.rs`): Right collapsible `#inspector` drawer and tab shells.
//! - [`login`] (`login.rs`): `/dashboard/login` PBKDF2 PIN login screen and 429 lockout banner.
//! - [`office_board`] (`office_board.rs`): Full-pane `#office-stage` Virtual Office control board.
//! - [`office_cards`] (`office_cards.rs`): Deduplicated `.live-topic-card` items and Office navigation.
//! - [`onboarding`] (`onboarding/mod.rs`): Onboarding wizard, Engine Manager, and Telegram connect card.
//! - [`profile_create`] (`profile_create.rs`): Inline new-profile creation form inside the profile menu.
//! - [`profile_switcher`] (`profile_switcher.rs`): Top-left `#profile-switcher` dropdown and profile roster.
//! - [`sidebar`] (`sidebar.rs`): Left `#sidebar` date-bucketed `#session-list` and archive/prune footer.
//! - [`sidebar_rename`] (`sidebar_rename.rs`): Inline `.rename-input` editor row for sidebar sessions.
//! - [`sidebar_row`] (`sidebar_row.rs`): Individual `.session-row` item with pin, archive, rename, and delete.
//! - [`sidebar_top`] (`sidebar_top.rs`): Sidebar brand row, search input, and Web/Telegram transport tabs.
//! - [`voice`] (`voice/mod.rs`): Voice Desk Stage WebAudio bridge, WS client, config, deck, and dock.
//! - [`voice_stage`] (`voice_stage.rs`): Full-pane `#voice-bar` real-time Voice Desk Stage shell.
//!
//! ## Search Tags
//! #components, #ui-tree, #dioxus-spa, #three-pane-layout

pub mod app_shell;
pub mod chat;
pub mod header;
pub mod inspector;
pub mod login;
pub mod office_board;
pub mod office_cards;
pub mod onboarding;
pub mod profile_create;
pub mod profile_switcher;
pub mod sidebar;
pub mod sidebar_rename;
pub mod sidebar_row;
pub mod sidebar_top;
pub mod voice;
pub mod voice_stage;
