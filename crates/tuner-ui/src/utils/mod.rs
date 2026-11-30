//! # Browser & Text Utilities (`utils/mod.rs`)
//!
//! ## Overview
//! Aggregates pure-Rust URL/Base64/slug text helpers, safe `web-sys` DOM wrappers, and the
//! sanitizer-safe Markdown-to-HTML renderer used across the `tuner-ui` WASM SPA.
//!
//! ## Submodules
//! - [`dom`] (`dom.rs`): Safe `web-sys` wrappers for storage, location, theme, viewport, and clipboard.
//! - [`markdown`] (`markdown.rs`): Block-level pure-Rust Markdown renderer and file path sanitizer.
//! - [`markdown_blocks`] (`markdown_blocks.rs`): CoT spoiler, table, list, and blockquote HTML builders.
//! - [`markdown_inline`] (`markdown_inline.rs`): Token-stashed inline Markdown, `file://` chip, and URL parser.
//! - [`url`] (`url.rs`): Pure-Rust URI component codec, UTF-8 Base64 codec, and topic title helpers.
//!
//! ## Search Tags
//! #utils, #markdown, #dom-helpers, #uri-encoding, #base64

pub mod dom;
pub mod markdown;
pub mod markdown_blocks;
pub mod markdown_inline;
pub mod url;
