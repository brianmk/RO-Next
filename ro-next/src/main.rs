//! RO-Next client entry point.
//!
//! Windows builds use the GUI subsystem so launching the client from the
//! patcher does not open a console window; stderr logging still works when a
//! console or redirection is attached.
#![cfg_attr(windows, windows_subsystem = "windows")]

use clap::Parser;
use ro_next::Client;

#[derive(Parser)]
#[command(name = "RO-Next", version, about, long_about = None)]
struct Arguments {
    /// Synchronize the asset cache and exit.
    #[arg(long)]
    sync_cache: bool,

    /// Keep the outdoor light at midday by disabling the day/night cycle.
    /// Overrides the game setting for this launch (useful for captures and
    /// benchmarks, where a moving sun would skew the comparison).
    #[arg(long)]
    no_day_night_cycle: bool,

    /// Validate the item stats data and exit.
    ///
    /// Without a path the compiled fallback is validated; with a path that data
    /// file is validated (for example an archive override of
    /// `data\client\item_stats.ron`). Exits 0 when valid, 1 with the schema
    /// errors otherwise.
    #[arg(long, value_name = "PATH", num_args = 0..=1)]
    check_items: Option<Option<std::path::PathBuf>>,

    /// Validate the unified skill effect descriptor data and exit.
    ///
    /// Without a path the compiled fallback is validated; with a path that data
    /// file is validated (for example an archive override of
    /// `data\client\skill_effects.ron`). Exits 0 when valid, 1 with the schema
    /// errors otherwise.
    #[arg(long, value_name = "PATH", num_args = 0..=1)]
    check_skill_effects: Option<Option<std::path::PathBuf>>,

    /// Validate the data-driven protocol result-code message table and exit.
    #[arg(long = "check-messages", value_name = "PATH", num_args = 0..=1)]
    check_messages: Option<Option<std::path::PathBuf>>,

    /// Validate the data-driven paper-doll slot table and exit.
    ///
    /// Without a path the compiled fallback is validated; with a path that data
    /// file is validated (for example an archive override of
    /// `data\client\paper_doll_slots.ron`). Exits 0 when valid, 1 with the
    /// schema errors otherwise.
    #[arg(long, value_name = "PATH", num_args = 0..=1)]
    check_paper_doll: Option<Option<std::path::PathBuf>>,

    /// Validate the data-driven key binding table and exit.
    ///
    /// Without a path the compiled fallback is validated; with a path that data
    /// file is validated (for example an archive override of
    /// `data\client\keybinds.ron`). Exits 0 when valid, 1 with the schema
    /// errors otherwise.
    #[arg(long, value_name = "PATH", num_args = 0..=1)]
    check_keybinds: Option<Option<std::path::PathBuf>>,

    /// Validate the data-driven status-effect table and exit.
    #[arg(long, value_name = "PATH", num_args = 0..=1)]
    check_status_effects: Option<Option<std::path::PathBuf>>,

    /// Validate the data-driven status body-visual table and exit.
    #[arg(long, value_name = "PATH", num_args = 0..=1)]
    check_status_visuals: Option<Option<std::path::PathBuf>>,

    /// Validate the data-driven job/appearance registry and exit.
    #[arg(long, value_name = "PATH", num_args = 0..=1)]
    check_jobs: Option<Option<std::path::PathBuf>>,

    /// Validate the generated alias tables (job skill-tree fallbacks, monster
    /// sprite aliases, skill icon aliases) and exit.
    ///
    /// Without a path the compiled fallback is validated; with a path that data
    /// file is validated (for example an archive override of
    /// `data\client\aliases.ron`). Exits 0 when valid, 1 with the schema
    /// errors otherwise.
    #[arg(long, value_name = "PATH", num_args = 0..=1)]
    check_aliases: Option<Option<std::path::PathBuf>>,

    /// Validate the data-driven skill behaviour and procedural effect data and
    /// exit.
    ///
    /// Without a path the compiled fallback is validated; with a path that data
    /// file is validated (for example an archive override of
    /// `data\client\skills.ron`). Exits 0 when valid, 1 with the schema errors
    /// otherwise.
    #[arg(long, value_name = "PATH", num_args = 0..=1)]
    check_skills: Option<Option<std::path::PathBuf>>,

    /// Dump the skill tree the library resolves for the given job ids and exit.
    ///
    /// Diagnostic for missing skill names/icons in the skill tree and hotbar.
    #[arg(long, value_name = "JOB_ID", num_args = 1..)]
    dump_job_skills: Vec<u16>,

    /// Validate the data-driven world/login configuration and exit.
    ///
    /// Without a path the compiled fallback is validated; with a path that data
    /// file is validated (for example an archive override of
    /// `data\client\world_config.ron`). Exits 0 when valid, 1 with the schema
    /// errors otherwise.
    #[arg(long, value_name = "PATH", num_args = 0..=1)]
    check_world: Option<Option<std::path::PathBuf>>,

    /// Validate the data-driven UI audio paths and exit.
    ///
    /// Without a path the compiled fallback is validated; with a path that data
    /// file is validated (for example an archive override of
    /// `data\client\ui_audio.ron`).
    #[arg(long, value_name = "PATH", num_args = 0..=1)]
    check_ui_audio: Option<Option<std::path::PathBuf>>,

    /// Validate the data-driven debug map warp list and exit.
    ///
    /// Without a path the compiled fallback is validated; with a path that data
    /// file is validated (for example an archive override of
    /// `data\client\debug_maps.ron`). Debug-only convenience list.
    #[arg(long, value_name = "PATH", num_args = 0..=1)]
    check_debug_maps: Option<Option<std::path::PathBuf>>,

    /// Validate every job/body/hair/palette/headgear sprite against the game
    /// archives and exit.
    #[arg(long)]
    check_appearance: bool,

    /// Increase log verbosity: -v info, -vv debug, -vvv trace.
    ///
    /// Logs are written to stderr; the launcher scripts redirect them to
    /// logs/ro-next-client-*.log. The environment variable RO_NEXT_LOG_LEVEL
    /// (0-3) can be used instead when arguments cannot be passed.
    #[arg(short = 'v', long = "verbose", action = clap::ArgAction::Count, help = "Increase log verbosity (-v info, -vv debug, -vvv trace)")]
    verbose: u8,
}

fn main() {
    let arguments = Arguments::parse();
    let verbosity = ro_next::logging::resolve_verbosity(arguments.verbose);

    ro_next::logging::init(verbosity);
    ro_next::crash::install();

    // Packet layout validation is log-only in release; route the (deduplicated)
    // mismatches through the client logging facade so they end up in the log
    // file with the normal level prefixes.
    ragnarok_packets::validation::set_reporter(report_packet_layout_mismatch);

    // Must happen before the display backend is initialized (see below).
    sanitize_environment();

    // If the presentation watchdog restarted this client on X11/XWayland, print one
    // clear line so it is obvious why the backend changed.
    ro_next::log_presentation_fallback_startup_line();

    if let Some(path) = arguments.check_items {
        match ro_next::check_item_stats(path.as_deref()) {
            Ok(count) => {
                println!("item stats: {count} item rows are valid");
                return;
            }
            Err(error) => {
                eprintln!("item stats: invalid data: {error}");
                std::process::exit(1);
            }
        }
    }

    if let Some(path) = arguments.check_skill_effects {
        match ro_next::check_skill_effects(path.as_deref()) {
            Ok(count) => {
                println!("skill effects: {count} (skill, phase) descriptors are valid");
                return;
            }
            Err(error) => {
                eprintln!("skill effects: invalid data: {error}");
                std::process::exit(1);
            }
        }
    }

    if let Some(path) = arguments.check_messages {
        match ro_next::check_messages(path.as_deref()) {
            Ok(count) => {
                println!("messages: {count} protocol result messages are valid");
                return;
            }
            Err(error) => {
                eprintln!("messages: invalid data: {error}");
                std::process::exit(1);
            }
        }
    }

    if let Some(path) = arguments.check_paper_doll {
        match ro_next::check_paper_doll(path.as_deref()) {
            Ok(count) => {
                println!("paper doll: {count} equipment slots are valid");
                return;
            }
            Err(error) => {
                eprintln!("paper doll: invalid data: {error}");
                std::process::exit(1);
            }
        }
    }

    if let Some(path) = arguments.check_keybinds {
        match ro_next::check_keybinds(path.as_deref()) {
            Ok(count) => {
                println!("keybinds: {count} key bindings are valid");
                return;
            }
            Err(error) => {
                eprintln!("keybinds: invalid data: {error}");
                std::process::exit(1);
            }
        }
    }

    if let Some(path) = arguments.check_status_effects {
        match ro_next::check_status_effects(path.as_deref()) {
            Ok(count) => {
                println!("status effects: {count} statuses are valid");
                return;
            }
            Err(error) => {
                eprintln!("status effects: invalid data: {error}");
                std::process::exit(1);
            }
        }
    }

    if let Some(path) = arguments.check_status_visuals {
        match ro_next::check_status_visuals(path.as_deref()) {
            Ok(count) => {
                println!("status visuals: {count} rows are valid");
                return;
            }
            Err(error) => {
                eprintln!("status visuals: invalid data: {error}");
                std::process::exit(1);
            }
        }
    }

    if let Some(path) = arguments.check_jobs {
        match ro_next::check_jobs(path.as_deref()) {
            Ok(count) => {
                println!("jobs: {count} job rows are valid");
                return;
            }
            Err(error) => {
                eprintln!("jobs: invalid data: {error}");
                std::process::exit(1);
            }
        }
    }

    if let Some(path) = arguments.check_aliases {
        match ro_next::check_aliases(path.as_deref()) {
            Ok(summary) => {
                println!(
                    "aliases: {} job skill-tree fallbacks, {} monster sprite aliases and {} skill icon aliases are valid",
                    summary.job_skill_tree_fallbacks, summary.monster_sprite_aliases, summary.skill_icon_aliases
                );
                return;
            }
            Err(error) => {
                eprintln!("aliases: invalid data: {error}");
                std::process::exit(1);
            }
        }
    }

    if !arguments.dump_job_skills.is_empty() {
        ro_next::dump_job_skills(&arguments.dump_job_skills);
        return;
    }

    if let Some(path) = arguments.check_skills {
        match ro_next::check_skills(path.as_deref()) {
            Ok(summary) => {
                println!(
                    "skills: {} behaviour rows and {} cloud rows are valid",
                    summary.behaviours, summary.clouds
                );
                return;
            }
            Err(error) => {
                eprintln!("skills: invalid data: {error}");
                std::process::exit(1);
            }
        }
    }

    if let Some(path) = arguments.check_world {
        match ro_next::check_world_config(path.as_deref()) {
            Ok(summary) => {
                println!(
                    "world config: default map {:?} and {} quest colours are valid",
                    summary.default_map, summary.quest_colors
                );
                return;
            }
            Err(error) => {
                eprintln!("world config: invalid data: {error}");
                std::process::exit(1);
            }
        }
    }

    if let Some(path) = arguments.check_ui_audio {
        match ro_next::check_ui_audio(path.as_deref()) {
            Ok(summary) => {
                println!(
                    "ui audio: menu music {:?}, {} sound effects are valid",
                    summary.background_music, summary.sound_effects
                );
                return;
            }
            Err(error) => {
                eprintln!("ui audio: invalid data: {error}");
                std::process::exit(1);
            }
        }
    }

    if let Some(path) = arguments.check_debug_maps {
        match ro_next::check_debug_maps(path.as_deref()) {
            Ok(count) => {
                println!("debug maps: {count} warps are valid");
                return;
            }
            Err(error) => {
                eprintln!("debug maps: invalid data: {error}");
                std::process::exit(1);
            }
        }
    }

    if arguments.check_appearance {
        match ro_next::check_appearance() {
            Ok(report) => {
                println!(
                    "appearance: {} jobs ({} with both sexes), {} embedded palettes, {} hair style entries, {} headgear view ids ({} \
                     documented missing)",
                    report.jobs,
                    report.jobs_with_both_sexes,
                    report.embedded_palettes,
                    report.hair_styles,
                    report.headgear,
                    report.headgear_without_sprite
                );
                if !report.jobs_without_identity.is_empty() {
                    println!(
                        "appearance: {} job(s) without a client JobIdentity entry (NPC rendering only, informational): {:?}",
                        report.jobs_without_identity.len(),
                        report.jobs_without_identity
                    );
                }
                return;
            }
            Err(error) => {
                eprintln!("appearance: {error}");
                std::process::exit(1);
            }
        }
    }

    ro_next::logging::log_info!(
        "RO-Next {} starting (log verbosity {}, {} command line -v flags)",
        env!("CARGO_PKG_VERSION"),
        verbosity,
        arguments.verbose,
    );

    ro_next::set_cycle_disabled_by_cli(arguments.no_day_night_cycle);

    if let Some(mut client) = Client::init(arguments.sync_cache) {
        client.run();
    }

    ro_next::logging::log_info!("RO-Next exited normally");
}

/// Removes environment variables that would make the display backend detection
/// fail before the client can even try to start.
///
/// Some launchers export an empty `WAYLAND_SOCKET` variable. The Wayland client
/// library treats a set `WAYLAND_SOCKET` as a file descriptor and fails with
/// "InvalidFd" if it is empty or not a valid file descriptor, even when
/// `WAYLAND_DISPLAY` points to a perfectly usable compositor. The client cannot
/// recover from that once the Wayland connection is attempted, so the variable
/// is sanitized before anything else looks at the environment.
fn sanitize_environment() {
    // WAYLAND_SOCKET is a Linux/libwayland concept; Windows has no such
    // variable and no POSIX fcntl(2), so this is a no-op there.
    #[cfg(unix)]
    {
        let Ok(value) = std::env::var("WAYLAND_SOCKET") else {
            return;
        };

        let valid = value.trim().parse::<libc::c_int>().ok().is_some_and(|file_descriptor| {
            // SAFETY: `fcntl` with `F_GETFD` only queries the file descriptor
            // table and does not dereference any pointer.
            unsafe { libc::fcntl(file_descriptor, libc::F_GETFD) != -1 }
        });

        if !valid {
            // SAFETY: This runs at the very start of `main`, before any thread or
            // library is started, so there is no concurrent access to the
            // environment.
            unsafe { std::env::remove_var("WAYLAND_SOCKET") };

            ro_next::logging::log_warn!("[display] ignoring invalid WAYLAND_SOCKET environment variable");
        }
    }
}

/// Reports a packet layout mismatch at warn (fixed-size) or debug
/// (variable-length) level.
///
/// The check itself is log-only in release builds; tests and
/// `RO_NEXT_PACKET_STRICT=1` turn it into an error instead.
fn report_packet_layout_mismatch(mismatch: &ragnarok_packets::validation::SizeMismatch) {
    match mismatch.check {
        ragnarok_packets::validation::LengthCheck::Fixed { .. } => ro_next::logging::log_warn!(
            "packets: layout mismatch for {} (0x{:04X}): declared {} bytes, consumed {} bytes",
            mismatch.packet_type,
            mismatch.header.0,
            mismatch.check.claim(),
            mismatch.check.actual(),
        ),
        ragnarok_packets::validation::LengthCheck::Variable { .. } => ro_next::logging::log_debug!(
            "packets: layout mismatch for {} (0x{:04X}): declared {} bytes, consumed {} bytes",
            mismatch.packet_type,
            mismatch.header.0,
            mismatch.check.claim(),
            mismatch.check.actual(),
        ),
    }
}
