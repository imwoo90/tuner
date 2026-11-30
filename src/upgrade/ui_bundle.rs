//! # Hot-Swappable Web UI Bundle Installer (`upgrade/ui_bundle.rs`)
//!
//! ## Overview
//! Downloads `tuner-ui-bundle.tar.gz` from GitHub Releases and atomically swaps `<exe_parent>/ui`
//! on disk with zero daemon restart, and provides shared atomic directory replacement helpers for
//! full binary + `_home_defaults` + `ui` upgrades.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #upgrade-ui, #ui-hotswap, #atomic-dir-swap, #release-bundle

use super::{get_latest_release, get_release_by_tag, GithubAsset};
use std::path::{Path, PathBuf};

/// Canonical GitHub Release asset filename for the standalone Web Dashboard UI bundle.
pub const UI_BUNDLE_ASSET_NAME: &str = "tuner-ui-bundle.tar.gz";

pub(crate) async fn download_archive(url: &str, dest: &Path) -> Result<(), String> {
    let client = reqwest::Client::builder()
        .user_agent("tuner-updater")
        .build()
        .map_err(|e| e.to_string())?;
    let mut res = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Download req failed: {}", e))?;
    if !res.status().is_success() {
        return Err(format!("Download failed status: {}", res.status()));
    }
    let mut tmp_file = tokio::fs::File::create(dest)
        .await
        .map_err(|e| format!("Create temp archive failed: {}", e))?;
    while let Some(chunk) = res
        .chunk()
        .await
        .map_err(|e| format!("Download error: {}", e))?
    {
        tokio::io::AsyncWriteExt::write_all(&mut tmp_file, &chunk)
            .await
            .map_err(|e| format!("Write failed: {}", e))?;
    }
    tokio::io::AsyncWriteExt::flush(&mut tmp_file)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub(crate) async fn unpack_archive(archive_path: &Path, dest_path: &Path) -> Result<(), String> {
    let archive_cloned = archive_path.to_path_buf();
    let dest_cloned = dest_path.to_path_buf();
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        let file = std::fs::File::open(&archive_cloned)
            .map_err(|e| format!("Open archive failed: {}", e))?;
        let tar = flate2::read::GzDecoder::new(file);
        let mut archive = tar::Archive::new(tar);
        std::fs::create_dir_all(&dest_cloned)
            .map_err(|e| format!("Create dir failed: {}", e))?;
        archive
            .unpack(&dest_cloned)
            .map_err(|e| format!("Unpack failed: {}", e))?;
        Ok(())
    })
    .await
    .map_err(|e| format!("Join error: {}", e))?
}

/// Applies an unpacked release directory (`tuner`, `_home_defaults`, and optional `ui`) into `parent_dir`.
pub fn apply_unpacked_release(
    ext_root: &Path,
    exe_path: &Path,
    parent_dir: &Path,
) -> Result<(), String> {
    let new_binary = ext_root.join("tuner");
    let new_defaults = ext_root.join("_home_defaults");
    let new_ui = ext_root.join("ui");

    if !new_binary.is_file() {
        return Err("Package missing tuner binary".to_string());
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&new_binary, std::fs::Permissions::from_mode(0o755));
    }

    std::fs::rename(&new_binary, exe_path).map_err(|e| format!("Replace binary failed: {e}"))?;
    if new_defaults.is_dir() {
        let _ = swap_dir_atomic(&new_defaults, &parent_dir.join("_home_defaults"));
    }
    if new_ui.is_dir() {
        let _ = swap_dir_atomic(&new_ui, &parent_dir.join("ui"));
    }
    Ok(())
}

/// Selects `tuner-ui-bundle.tar.gz` from a GitHub Release asset list.
pub fn select_ui_bundle_asset(assets: &[GithubAsset]) -> Option<&GithubAsset> {
    assets.iter().find(|a| a.name == UI_BUNDLE_ASSET_NAME)
}

/// Atomically replaces `target_dir` with `new_dir` on the same filesystem, rolling back on failure.
pub fn swap_dir_atomic(new_dir: &Path, target_dir: &Path) -> Result<(), String> {
    let parent = target_dir.parent().ok_or("Target directory has no parent")?;
    let name = target_dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("dir");
    let backup = parent.join(format!(".{name}.old.{}", rand::random::<u32>()));
    if target_dir.exists() {
        std::fs::rename(target_dir, &backup)
            .map_err(|e| format!("Failed to stage backup for {name}: {e}"))?;
    }
    if let Err(e) = std::fs::rename(new_dir, target_dir) {
        if backup.exists() {
            let _ = std::fs::rename(&backup, target_dir);
        }
        return Err(format!("Failed to activate new {name} directory: {e}"));
    }
    if backup.exists() {
        let _ = std::fs::remove_dir_all(&backup);
    }
    Ok(())
}

/// Locates the extracted UI bundle root (`<unpack>/ui` or flat `<unpack>` containing `index.html`).
pub fn locate_unpacked_ui_dir(unpack_dir: &Path) -> Option<PathBuf> {
    let nested = unpack_dir.join("ui");
    if nested.is_dir() {
        return Some(nested);
    }
    if unpack_dir.join("index.html").is_file() || unpack_dir.join("dashboard.html").is_file() {
        return Some(unpack_dir.to_path_buf());
    }
    None
}

/// Unpacks `archive_path` and atomically swaps its UI bundle into `parent_dir.join("ui")`.
pub async fn install_ui_bundle_archive(
    archive_path: &Path,
    parent_dir: &Path,
) -> Result<PathBuf, String> {
    let r = rand::random::<u32>();
    let tmp_unpack = parent_dir.join(format!(".tuner.ui.unpack.{r}"));
    if let Err(e) = unpack_archive(archive_path, &tmp_unpack).await {
        let _ = std::fs::remove_dir_all(&tmp_unpack);
        return Err(e);
    }
    let Some(extracted_ui) = locate_unpacked_ui_dir(&tmp_unpack) else {
        let _ = std::fs::remove_dir_all(&tmp_unpack);
        return Err("UI bundle archive is missing ui/ directory or index.html".to_string());
    };
    let stage_dir = parent_dir.join(format!(".tuner.ui.stage.{r}"));
    if extracted_ui == tmp_unpack {
        if let Err(e) = std::fs::rename(&tmp_unpack, &stage_dir) {
            let _ = std::fs::remove_dir_all(&tmp_unpack);
            return Err(format!("Failed to stage unpacked UI directory: {e}"));
        }
    } else if let Err(e) = std::fs::rename(&extracted_ui, &stage_dir) {
        let _ = std::fs::remove_dir_all(&tmp_unpack);
        return Err(format!("Failed to stage extracted ui/ directory: {e}"));
    }
    let _ = std::fs::remove_dir_all(&tmp_unpack);

    let target_ui = parent_dir.join("ui");
    if let Err(e) = swap_dir_atomic(&stage_dir, &target_ui) {
        let _ = std::fs::remove_dir_all(&stage_dir);
        return Err(e);
    }
    Ok(target_ui)
}

/// Downloads `url` (`tuner-ui-bundle.tar.gz`) and atomically swaps `<exe_parent>/ui`.
pub async fn perform_ui_upgrade(url: &str) -> Result<PathBuf, String> {
    let exe_path =
        std::env::current_exe().map_err(|e| format!("Failed to get exe path: {e}"))?;
    let parent_dir = exe_path.parent().ok_or("No exe parent dir")?;
    let r = rand::random::<u32>();
    let tmp_archive = parent_dir.join(format!(".tuner.ui.archive.{r}"));

    if let Err(e) = download_archive(url, &tmp_archive).await {
        let _ = std::fs::remove_file(&tmp_archive);
        return Err(e);
    }
    let res = install_ui_bundle_archive(&tmp_archive, parent_dir).await;
    let _ = std::fs::remove_file(&tmp_archive);
    res
}

/// Executes `tuner --upgrade-ui`, hot-swapping `<exe_parent>/ui` with zero daemon restart.
pub async fn run_cli_upgrade_ui() -> Result<(), String> {
    println!("Checking GitHub Releases for Web Dashboard UI bundle...");
    let latest_rel = get_latest_release().await;
    let release = match latest_rel {
        Ok(rel) if select_ui_bundle_asset(&rel.assets).is_some() => rel,
        Ok(rel) => {
            let tag = format!("v{}", env!("CARGO_PKG_VERSION"));
            match get_release_by_tag(&tag).await {
                Ok(tag_rel) if select_ui_bundle_asset(&tag_rel.assets).is_some() => tag_rel,
                _ => rel,
            }
        }
        Err(e) => {
            let tag = format!("v{}", env!("CARGO_PKG_VERSION"));
            get_release_by_tag(&tag).await.map_err(|_| e)?
        }
    };
    let asset = select_ui_bundle_asset(&release.assets).ok_or_else(|| {
        format!(
            "Release {} does not contain `{UI_BUNDLE_ASSET_NAME}`.",
            release.tag_name
        )
    })?;
    println!(
        "Downloading {} ({}) from {}...",
        UI_BUNDLE_ASSET_NAME, release.tag_name, asset.browser_download_url
    );
    let target_ui = perform_ui_upgrade(&asset.browser_download_url).await?;
    println!(
        "Web Dashboard UI upgraded to {} at {:?} (live hot-swap active; no daemon restart needed).",
        release.tag_name, target_ui
    );
    Ok(())
}
