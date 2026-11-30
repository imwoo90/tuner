//! # Tuner Daemon Application Entry Point (main.rs)
//!
//! ## Overview
//! The primary boot orchestrator for the `tuner` service. Operates as a supervisor master
//! spawning individual profile workers or as a worker managing bots.
//!
//! ## Submodules
//! - [`cli`] (`cli/mod.rs`): Agent CLI provider abstractions and PTY execution drivers.
//! - [`config`] (`config.rs`): JSON configuration parsing, defaults, and profile overrides.
//! - [`messenger`] (`messenger/mod.rs`): Messaging frontend adapters anchored by Telegram.
//! - [`office`] (`office/mod.rs`): Multi-profile Virtual Office roster, room ledger, and `@mention` wave coordinator.
//! - [`session`] (`session/mod.rs`): Persistent chat/topic session lifecycle and freshness tracking.
//! - [`cleanup`] (`cleanup/mod.rs`): Retention-based temporary file and process cleanup observer.
//! - [`heartbeat`] (`heartbeat/mod.rs`): Quiet-hour-aware periodic health telemetry scheduler.
//! - [`cron`] (`cron/mod.rs`): Timezone-aware periodic AI agent job scheduler and store.
//! - [`workspace`] (`workspace/mod.rs`): Profile directory layout, rule templates, and skill mounting.
//! - [`security`] (`security/mod.rs`): Path sandboxing and output credential filtering.
//! - [`bus`] (`bus/mod.rs`): Internal message bus, routing envelopes, and topic lock pool.
//! - [`i18n`] (`i18n/mod.rs`): TOML localization catalog loader and lookup macros.
//! - [`supervisor`] (`supervisor.rs`): Child process restart supervisor with backoff.
//! - [`setup`] (`setup/mod.rs`): Interactive setup wizard, `.env` loader, systemd installer, and system dependency doctor.
//! - [`upgrade`] (`upgrade/mod.rs`): GitHub release self-upgrade downloader and atomic binary swapper.
//!
//! ## Search Tags
//! #main-entry, #master-mode, #worker-mode, #process-supervisor

pub mod cli;
pub mod config;
pub mod messenger;
pub mod office;
pub use messenger::telegram;
pub mod session;
pub mod cleanup;
pub mod heartbeat;
pub mod cron;
pub mod workspace;
pub mod security;
pub mod bus;
pub mod i18n;
pub mod supervisor;
pub mod setup;
pub mod upgrade;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
pub mod telegram_tests;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
/// Test module/item.
pub mod config_tests;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
/// Test module/item.
pub mod upgrade_tests;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
pub mod supervisor_tests;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
/// Test module/item.
pub mod i18n_tests;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
pub mod cleanup_tests;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
pub mod heartbeat_tests;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
/// Test module/item.
pub mod cron_tests;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
pub mod workspace_tests;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
pub mod security_tests;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
pub mod bus_tests;






// setup wizard and load_env_file live in setup module

async fn spawn_worker(
    current_exe: &std::path::Path,
    name: &str,
    no_ui: bool,
) -> Result<tokio::process::Child, String> {
    let mut cmd = tokio::process::Command::new(current_exe);
    cmd.arg("--worker")
        .arg(name)
        .env_remove("TELEGRAM_TOKEN")
        .kill_on_drop(true);
    if no_ui {
        cmd.env("TUNER_NO_UI", "1");
    }
    cmd.spawn()
        .map_err(|e| format!("Failed to spawn worker '{}': {}", name, e))
}

async fn check_restart_marker(marker: &std::path::Path, workers: &mut [(String, tokio::process::Child)]) {
    if marker.exists() {
        let _ = std::fs::remove_file(marker);
        println!("🤖 [tuner] Master detected restart request. Terminating all workers...");
        for (name, child) in workers.iter_mut() {
            println!("🤖 [tuner] Killing worker: {}", name);
            let _ = child.kill().await;
        }
        std::process::exit(42);
    }
}

async fn monitor_workers(
    workers: &mut [(String, tokio::process::Child)],
    current_exe: &std::path::Path,
    no_ui: bool,
) -> Result<(), String> {
    let mut exit_requested = None;
    for (name, child) in workers.iter_mut() {
        match child.try_wait() {
            Ok(Some(status)) => {
                println!("🤖 [tuner] Worker '{}' exited with status: {}", name, status);
                if let Some(code) = status.code()
                    && code == 42 {
                        exit_requested = Some(name.clone());
                        break;
                    }
                println!("🤖 [tuner] Restarting worker: {}", name);
                *child = spawn_worker(current_exe, name, no_ui).await?;
            }
            Ok(None) => {}
            Err(e) => {
                eprintln!("🤖 [tuner] Error checking status of worker '{}': {}", name, e);
            }
        }
    }

    if let Some(ref requester) = exit_requested {
        println!("🤖 [tuner] Worker '{}' requested restart. Exiting master...", requester);
        for (name, child) in workers.iter_mut() {
            if name != requester {
                let _ = child.kill().await;
            }
        }
        std::process::exit(42);
    }
    Ok(())
}

async fn run_master_mode(
    config: config::CliConfig,
    paths: &workspace::paths::TunerPaths,
    no_ui: bool,
) -> Result<(), String> {
    println!("🤖 [tuner] Starting in Master Mode (Supervisor)...");
    let current_exe = std::env::current_exe()
        .map_err(|e| format!("Failed to resolve current binary path: {}", e))?;

    let mut workers = Vec::new();
    for profile in &config.profiles {
        println!("🤖 [tuner] Spawning worker for profile: {}", profile.name);
        let child = spawn_worker(&current_exe, &profile.name, no_ui).await?;
        workers.push((profile.name.clone(), child));
    }

    let marker = paths.tuner_home.join("restart-requested");
    let mut interval = tokio::time::interval(tokio::time::Duration::from_secs(1));

    loop {
        interval.tick().await;
        check_restart_marker(&marker, &mut workers).await;
        monitor_workers(&mut workers, &current_exe, no_ui).await?;
    }
}



fn print_version() {
    println!(
        "tuner {}{} (verified agy: {})",
        env!("CARGO_PKG_VERSION"),
        env!("TUNER_GIT_BUILD_STAMP"),
        env!("TUNER_VERIFIED_AGY_VERSION")
    );
}

fn print_help() {
    print_version();
    println!(
        "Usage: tuner [OPTIONS]\n\nOptions:\n  --setup            Run the interactive configuration wizard\n  --doctor [--fix]   Check (and optionally install) required tools & dependencies\n  --dashboard        Issue a single-use Web Dashboard Magic Link (--profile, --set-pin)\n  --office <subcmd>  Manage Multi-Profile Virtual Office parts & discussions\n  --no-ui            Run daemon in headless API-only mode (disable static Web UI)\n  --install-systemd  Register tuner as a systemd user service\n  --upgrade          Upgrade tuner binary, defaults, and UI bundle to the latest release\n  --upgrade-ui       Hot-swap the Web Dashboard UI bundle without restarting the daemon\n  --vault <subcmd>   Manage per-profile vault credentials (list|auth|session|exec)\n  --version, -V      Print version information\n  --help, -h         Print help information"
    );
}

async fn handle_early_args(args: &[String]) -> Result<Option<()>, String> {
    let has = |f: &str| args.iter().any(|a| a == f);
    if has("--doctor") {
        setup::doctor_fix::run_doctor_cli(args)?;
    } else if has("--vault") {
        security::vault_cli::run_vault_cli(args).await?;
    } else if has("--office") {
        office::cli::run_office_cli(args).await?;
    } else if has("--dashboard") {
        messenger::web::cli_dash::run_dashboard_cli(args).await?;
    } else if has("--help") || has("-h") {
        print_help();
    } else if has("--version") || has("-V") {
        print_version();
    } else if has("--upgrade-ui") {
        upgrade::run_cli_upgrade_ui().await?;
    } else if has("--upgrade") {
        upgrade::run_cli_upgrade().await?;
    } else {
        validate_remaining_args(args)?;
        return Ok(None);
    }
    Ok(Some(()))
}

pub(crate) fn validate_remaining_args(args: &[String]) -> Result<(), String> {
    if args.len() <= 1 {
        return Ok(());
    }
    const DAEMON_FLAGS: &[&str] = &[
        "--worker",
        "--setup",
        "--install-systemd",
        "--supervisor",
        "--no-ui",
    ];
    for arg in args.iter().skip(1) {
        if arg.starts_with('-') && !DAEMON_FLAGS.contains(&arg.as_str()) {
            return Err(format!("Unknown option: '{arg}'. Run 'tuner --help' for usage."));
        }
    }
    if !args.iter().skip(1).any(|a| DAEMON_FLAGS.contains(&a.as_str())) {
        return Err(format!("Unknown argument: '{}'. Run 'tuner --help' for usage.", args[1]));
    }
    Ok(())
}

async fn handle_daemon_mode(args: &[String], config: &config::CliConfig) -> Result<Option<()>, String> {
    if args.contains(&"--install-systemd".to_string()) {
        setup::install_systemd_service(config)?;
        return Ok(Some(()));
    }
    if args.contains(&"--supervisor".to_string()) {
        let current_exe = std::env::current_exe()
            .map_err(|e| format!("Failed to resolve current binary path: {}", e))?;
        let filtered_args: Vec<String> = args.iter().skip(1).filter(|&arg| arg != "--supervisor").cloned().collect();
        let supervisor = supervisor::Supervisor::with_args(current_exe, filtered_args);
        supervisor.run().await?;
        return Ok(Some(()));
    }
    Ok(None)
}

#[tokio::main]
async fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();

    if let Some(()) = handle_early_args(&args).await? {
        return Ok(());
    }

    let no_ui = args.iter().any(|a| a == "--no-ui") || messenger::web::assets_http::ui_disabled();
    if no_ui {
        messenger::web::assets_http::set_cli_no_ui(true);
    }

    let worker_profile = args.iter().position(|arg| arg == "--worker")
        .and_then(|pos| args.get(pos + 1).cloned());

    let paths = workspace::paths::resolve_paths(None, None, None, worker_profile.clone());

    if args.contains(&"--setup".to_string()) {
        return setup::run_setup_wizard(&paths);
    }

    let _ = setup::load_env_file(&paths.env_file());
    workspace::sync::init_workspace(&paths)?;

    let mut config = config::CliConfig::load_from_file(&paths.config_path())?;
    config.working_dir = paths.workspace().clone();

    if let Some(ref profile_name) = worker_profile {
        setup::override_profile_config(&mut config, profile_name, &paths)?;
        let profile_config_path = paths.profile_home().join("config").join("config.json");
        if profile_config_path.is_file() {
            config.merge_profile_file(&profile_config_path)?;
        }
    }

    let startup_lang = config.language.as_deref().unwrap_or("en");
    i18n::init(startup_lang);

    if let Some(()) = handle_daemon_mode(&args, &config).await? {
        return Ok(());
    }

    if let Some(ref p) = worker_profile {
        println!("🤖 [tuner] Starting Telegram bot worker for '{}'...", p);
        telegram::run_bot(config, paths).await
    } else {
        run_master_mode(config, &paths, no_ui).await
    }
}

// install_systemd_service moved to config module
