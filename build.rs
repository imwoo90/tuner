//! Build script for `tuner`.
//!
//! Enforces Agent-Native architectural constraints and injects compile-time
//! version metadata (`TUNER_VERIFIED_AGY_VERSION` and `TUNER_GIT_BUILD_STAMP`).

#[path = "build_linter.rs"]
mod build_linter;

use std::path::Path;
use std::process::Command;

fn inject_verified_agy_version() {
    println!("cargo:rerun-if-changed=Cargo.toml");
    let mut verified = "unknown".to_string();
    if let Ok(cargo_toml) = std::fs::read_to_string("Cargo.toml") {
        for line in cargo_toml.lines() {
            if let Some(rest) = line.trim().strip_prefix("verified_version")
                && let Some((_, val)) = rest.split_once('=')
            {
                verified = val.trim().trim_matches('"').to_string();
                break;
            }
        }
    }
    println!("cargo:rustc-env=TUNER_VERIFIED_AGY_VERSION={}", verified);
}

fn run_git_stdout(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn inject_git_build_stamp() {
    for p in [".git/HEAD", ".git/index", ".git/refs/tags"] {
        if Path::new(p).exists() {
            println!("cargo:rerun-if-changed={p}");
        }
    }
    println!("cargo:rerun-if-env-changed=TUNER_OFFICIAL_RELEASE");
    let official_rel = std::env::var("TUNER_OFFICIAL_RELEASE").is_ok_and(|v| v == "1");
    let pkg_ver = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let expected_tag = format!("v{pkg_ver}");
    let exact_tag = run_git_stdout(&["describe", "--tags", "--exact-match", "HEAD"]);
    let porcelain = run_git_stdout(&["status", "--porcelain"]);

    let stamp = if official_rel
        || (exact_tag.as_deref() == Some(expected_tag.as_str())
            && porcelain.as_deref() == Some(""))
    {
        String::new()
    } else if let Some(sha) = run_git_stdout(&["rev-parse", "--short=7", "HEAD"])
        .filter(|s| !s.is_empty())
    {
        format!("+git.{sha}")
    } else {
        String::new()
    };
    println!("cargo:rustc-env=TUNER_GIT_BUILD_STAMP={stamp}");
}

fn main() {
    build_linter::run_linter();
    inject_verified_agy_version();
    inject_git_build_stamp();
}
