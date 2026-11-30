//! # Wizard, Service Installer, and System Doctor Module
//!
//! ## Overview
//! Operates the setup wizard CLI prompt, loads `.env` files, installs `systemd` user services,
//! and provides the `tuner --doctor` dependency checker and auto-installer.
//!
//! ## Submodules
//! - [`doctor`] (`doctor.rs`): Multi-tier dependency diagnostics (`agy`, `cloudflared`, `_home_defaults`) and report formatting.
//! - [`doctor_tiers`] (`doctor_tiers.rs`): Tier 2 OS/media utility checks and Tier 3 Python/Playwright CDP headless browser checks.
//! - [`doctor_fix`] (`doctor_fix.rs`): Automated user-space binary downloads (`cloudflared`), Python/Playwright CDP setup, and OS package installation.
//!
//! ## Search Tags
//! #wizard-installer, #systemd-setup, #env-loader, #system-doctor

pub mod doctor;
pub mod doctor_fix;
pub mod doctor_tiers;

use crate::config::CliConfig;
use std::io::Write;
use std::path::Path;

fn prompt_input(query: &str) -> Result<String, String> {
    print!("{}", query);
    std::io::stdout().flush().map_err(|e| e.to_string())?;
    let mut input = String::new();
    std::io::stdin().read_line(&mut input).map_err(|e| e.to_string())?;
    Ok(input.trim().to_string())
}

/// Runs the interactive `tuner --setup` CLI configuration wizard.
pub fn run_setup_wizard(paths: &crate::workspace::paths::TunerPaths) -> Result<(), String> {
    println!("🤖 [tuner] Setup Wizard");
    crate::workspace::sync::init_workspace(paths)?;

    let token = loop {
        let t = prompt_input("Enter your Telegram Bot Token: ")?;
        if !t.is_empty() && t != "YOUR_BOT_TOKEN_HERE" {
            break t;
        }
        println!("❌ Token cannot be empty. Please try again.");
    };

    let content = std::fs::read_to_string(paths.config_path()).map_err(|e| e.to_string())?;
    let mut config_val: serde_json::Value =
        serde_json::from_str(&content).map_err(|e| e.to_string())?;

    if let Some(obj) = config_val.as_object_mut() {
        obj.insert("telegram_token".to_string(), serde_json::Value::String(token));
        obj.insert("allowed_user_ids".to_string(), serde_json::Value::Array(Vec::new()));
        obj.insert("allowed_group_ids".to_string(), serde_json::Value::Array(Vec::new()));
    }

    let config_content = serde_json::to_string_pretty(&config_val).map_err(|e| e.to_string())?;
    std::fs::write(paths.config_path(), config_content).map_err(|e| e.to_string())?;
    println!("✅ Configuration saved successfully to {:?}", paths.config_path());

    let config = CliConfig::load_from_file(&paths.config_path())?;

    let install_sys =
        prompt_input("Do you want to install tuner as a systemd user service? (y/n): ")?;
    if install_sys.to_lowercase().starts_with('y') {
        install_systemd_service(&config)?;
    }

    let _ = doctor_fix::run_doctor_cli(&["--doctor".to_string(), "--fix".to_string()]);

    println!("🎉 Setup complete! Please start the tuner bot and send a message (e.g. /start) to register as owner.");
    println!("📌 Note: If you invite the bot to a group chat/supergroup, you MUST promote it to Administrator (specifically enabling message reading) to bypass Telegram's default Privacy Mode.");
    Ok(())
}

/// Executes `load_env_file` (load env file).
pub fn load_env_file(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Ok(());
    }
    let content = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let line_to_parse = if let Some(rest) = trimmed.strip_prefix("export ") {
            rest.trim()
        } else {
            trimmed
        };
        if let Some(pos) = line_to_parse.find('=') {
            let key = line_to_parse[..pos].trim();
            let mut val = line_to_parse[pos + 1..].trim().to_string();
            if ((val.starts_with('"') && val.ends_with('"'))
                || (val.starts_with('\'') && val.ends_with('\'')))
                && val.len() >= 2
            {
                val = val[1..val.len() - 1].to_string();
            }
            if !key.is_empty() && std::env::var(key).is_err() {
                unsafe {
                    std::env::set_var(key, val);
                }
            }
        }
    }
    Ok(())
}

fn resolve_token_env_line(config: &CliConfig) -> String {
    if let Ok(tok) = std::env::var("TELEGRAM_TOKEN") {
        format!("Environment=\"TELEGRAM_TOKEN={}\"\n", tok)
    } else if !config.telegram_token.is_empty() && config.telegram_token != "YOUR_BOT_TOKEN_HERE" {
        format!("Environment=\"TELEGRAM_TOKEN={}\"\n", config.telegram_token)
    } else {
        String::new()
    }
}

/// Executes `install_systemd_service` (install systemd service).
pub fn install_systemd_service(config: &CliConfig) -> Result<(), String> {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    let current_exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let project_root = current_exe
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| {
            std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."))
        });
    let path_env =
        std::env::var("PATH").unwrap_or_else(|_| "/usr/local/bin:/usr/bin:/bin".to_string());
    let token_line = resolve_token_env_line(config);

    let unit_content = format!(
        "[Unit]\nDescription=Tuner Bot\nAfter=network.target\n\n[Service]\nType=simple\n\
         WorkingDirectory={}\nExecStart={}\n{}Environment=\"HOME={}\"\nEnvironment=\"PATH={}\"\n\
         Restart=always\nRestartSec=10\nOOMPolicy=continue\n\n\
         [Install]\nWantedBy=default.target\n",
        project_root.to_string_lossy(),
        current_exe.to_string_lossy(),
        token_line,
        home,
        path_env
    );
    let systemd_dir = std::path::PathBuf::from(&home).join(".config/systemd/user");
    std::fs::create_dir_all(&systemd_dir).map_err(|e| e.to_string())?;
    let service_file = systemd_dir.join("tuner.service");
    std::fs::write(&service_file, unit_content).map_err(|e| e.to_string())?;
    println!("🤖 [tuner] Installed successfully to {:?}", service_file);
    println!("💡 Run: systemctl --user daemon-reload && systemctl --user restart tuner");
    Ok(())
}

/// Executes `override_profile_config` (override profile config).
pub fn override_profile_config(
    config: &mut CliConfig,
    profile_name: &str,
    paths: &crate::workspace::paths::TunerPaths,
) -> Result<(), String> {
    let profile_cfg = config
        .profiles
        .iter()
        .find(|p| p.name == profile_name)
        .ok_or_else(|| format!("Profile '{}' not found in config.json", profile_name))?;
    if !profile_cfg.telegram_token.is_empty()
        && profile_cfg.telegram_token != "YOUR_BOT_TOKEN_HERE"
        && !profile_cfg.telegram_token.starts_with("YOUR_")
    {
        config.telegram_token = profile_cfg.telegram_token.clone();
    } else if profile_name != "default" {
        config.telegram_token = String::new();
    }
    if !profile_cfg.allowed_user_ids.is_empty() && profile_cfg.allowed_user_ids != vec![123456789] {
        config.allowed_user_ids = profile_cfg.allowed_user_ids.clone();
    }
    if !profile_cfg.allowed_group_ids.is_empty()
        && profile_cfg.allowed_group_ids != vec![-1001234567890]
    {
        config.allowed_group_ids = profile_cfg.allowed_group_ids.clone();
    }
    config.working_dir = profile_cfg
        .working_dir
        .clone()
        .unwrap_or_else(|| paths.workspace());
    if let Some(ref m) = profile_cfg.model {
        config.model = Some(m.clone());
    }
    if let Some(ref e) = profile_cfg.effort {
        config.effort = Some(e.clone());
    }
    if let Some(ref p) = profile_cfg.system_prompt {
        config.system_prompt = Some(p.clone());
    }
    if let Some(ref p) = profile_cfg.append_system_prompt {
        config.append_system_prompt = Some(p.clone());
    }
    if let Some(ref l) = profile_cfg.language {
        config.language = Some(l.clone());
    }
    Ok(())
}
