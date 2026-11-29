//! Command-line interface for `glass-mcp` (clap derive). The parser lives here, not in
//! `main.rs`, so it can be unit-tested. `main.rs` calls [`Cli::parse`] and dispatches.
//!
//! `clap` gives `--help` (global + per-subcommand), `--version`, validation, and usage
//! errors for free, and keeps the help in sync as flags change. With no subcommand,
//! `glass-mcp` serves MCP over stdio (the default).

use clap::{Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(
    name = "glass-mcp",
    version = crate::VERSION,
    about = "glass MCP server — a build→see→interact→debug loop over native GUI apps",
    after_help = "With no command, glass-mcp serves MCP over stdio (the default)."
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,

    /// Windows desktop used by application tools. Separate requires desktop enable setup.
    #[cfg(windows)]
    #[arg(long, global = true, value_enum)]
    pub desktop: Option<crate::windows_environment::DesktopMode>,

    /// Append a JSONL audit log of every actuation to PATH (also GLASS_AUDIT_LOG).
    /// Opt-in; off when unset. Content redacted by default
    /// (GLASS_AUDIT_CONTENT=none|redacted|full, GLASS_AUDIT_PREFIX_LEN=N).
    #[arg(long, global = true, value_name = "PATH")]
    pub audit_log: Option<String>,

    /// Tool inventory. Lean uses glass_do for actions. Full adds standalone tools.
    #[arg(long, global = true, value_enum, default_value_t)]
    pub tool_profile: crate::tool_profile::ToolProfile,

    /// Retain tool inputs and requested app evidence (may contain sensitive content) in a new child of this existing absolute directory.
    #[arg(long, global = true, value_name = "DIRECTORY")]
    pub trace_dir: Option<std::path::PathBuf>,

    /// Maximum retained trace bytes, including metadata (default 268435456).
    #[arg(long, global = true, requires = "trace_dir", value_parser = clap::value_parser!(u64).range(1048576..=2147483648))]
    pub trace_max_bytes: Option<u64>,

    /// Retain explicitly selected workflow videos in this existing private directory.
    #[arg(long, global = true, value_name = "DIRECTORY")]
    pub record_dir: Option<std::path::PathBuf>,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    #[cfg(windows)]
    #[command(hide = true)]
    WindowsDesktopWorker {
        #[arg(long)]
        root: std::path::PathBuf,
        #[arg(long)]
        instance: String,
    },
    #[cfg(windows)]
    #[command(hide = true)]
    WindowsDesktopSetting {
        #[arg(value_enum)]
        action: crate::windows_environment::SettingAction,
    },
    /// Configure, inspect, or stop the local separate Windows desktop.
    #[cfg(windows)]
    Desktop {
        #[command(subcommand)]
        command: crate::windows_environment::DesktopCommand,
    },
    #[cfg(target_os = "macos")]
    #[command(hide = true)]
    MacosWorker { owner: u32 },
    #[cfg(target_os = "macos")]
    #[command(hide = true)]
    NativeBackend { owner: u32 },
    #[cfg(target_os = "macos")]
    #[command(hide = true)]
    MacosEnroll {
        account: String,
        #[arg(long)]
        onboarding: bool,
        #[arg(long)]
        repair: bool,
    },
    #[cfg(target_os = "macos")]
    #[command(hide = true)]
    MacosOnboarding {
        owner: u32,
        #[arg(long)]
        check: bool,
    },
    #[cfg(target_os = "macos")]
    #[command(hide = true)]
    MacosPermissionState,
    #[cfg(target_os = "macos")]
    #[command(hide = true)]
    MacosUnenroll,
    #[cfg(target_os = "macos")]
    #[command(hide = true)]
    MacosPrepareAccount {
        account: String,
        endpoint: std::path::PathBuf,
    },
    #[cfg(target_os = "macos")]
    #[command(hide = true)]
    MacosStartEnvironment { endpoint: std::path::PathBuf },

    /// Inspect or export a stopped session trace without starting a backend.
    Trace {
        #[command(subcommand)]
        command: TraceCommand,
    },
    /// List the selected profile's MCP tools and schema cost without starting a session.
    Tools {
        /// Include complete definitions and server instructions as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Check the environment glass needs and print remedies.
    Doctor {
        /// Additionally spawn + tear down the display to prove it starts.
        #[arg(long)]
        deep: bool,
        /// Machine-readable JSON output.
        #[arg(long)]
        json: bool,
        /// Colorize human output: auto (only a terminal), always, or never. Ignored with --json.
        #[arg(long, value_enum, default_value_t, value_name = "WHEN")]
        color: crate::color::ColorChoice,
    },
    /// List glass's configuration environment variables (purpose, default, current).
    Env {
        /// Machine-readable JSON output.
        #[arg(long)]
        json: bool,
        /// Colorize human output: auto (only a terminal), always, or never. Ignored with --json.
        #[arg(long, value_enum, default_value_t, value_name = "WHEN")]
        color: crate::color::ColorChoice,
    },
    /// Serve MCP over the network via Streamable HTTP.
    Serve {
        /// Use the Streamable HTTP transport (required — the only network transport today).
        #[arg(long)]
        http: bool,
        /// Address to bind (default 127.0.0.1:7300).
        #[arg(long)]
        addr: Option<String>,
        /// File containing the bearer token (overrides GLASS_TOKEN).
        #[arg(long)]
        token_file: Option<String>,
        /// Also run the visible menu-bar app (macOS). Implies --http; the app serves
        /// MCP on a background thread while an NSStatusItem shows it is running.
        #[arg(long)]
        menubar: bool,
        /// Run the resident Windows system-tray app. Implies --http.
        #[arg(long, conflicts_with = "menubar")]
        tray: bool,
        /// Open a configured Windows tray quietly after sign-in.
        #[arg(long, requires = "tray")]
        startup: bool,
    },
    /// Generate a bearer token for the network transport.
    GenToken {
        /// Write the token to PATH (0600 on Unix) instead of stdout.
        #[arg(long)]
        out: Option<String>,
    },
    /// Guided macOS first-run: request the TCC grants, install the run integration, confirm.
    Setup {
        /// Enroll an existing standard macOS account for apps off your desktop.
        #[arg(long)]
        account: Option<String>,
        /// Fail instead of prompting (scripting/CI).
        #[arg(long)]
        non_interactive: bool,
        /// Install the gui/uid LaunchAgent (unattended serve --http) instead of asking.
        #[arg(long)]
        launchagent: bool,
        /// Do NOT install the LaunchAgent (attended/stdio) instead of asking.
        #[arg(long, conflicts_with = "launchagent")]
        no_launchagent: bool,
        /// LaunchAgent HTTP bind address (default 127.0.0.1:7300).
        #[arg(long)]
        addr: Option<String>,
    },
    /// Report whether a glass server is running and its endpoint (reads /healthz).
    Status {
        /// Address to check (default: 127.0.0.1:7300).
        #[arg(long)]
        addr: Option<String>,
    },
    /// Update this binary to the latest release. Verifies the downloaded asset's checksum, and its
    /// build provenance when the GitHub CLI is installed.
    #[cfg(feature = "self-update")]
    Update {
        /// Report the current and latest version without changing anything.
        #[arg(long)]
        check: bool,
        /// Skip the confirmation prompt. Does not skip any verification.
        #[arg(long)]
        yes: bool,
        /// Proceed even if `gh attestation verify` fails.
        #[arg(long)]
        skip_attestation: bool,
        /// Machine-readable JSON output.
        #[arg(long)]
        json: bool,
        /// Colorize human output: auto (only a terminal), always, or never. Ignored with --json.
        #[arg(long, value_enum, default_value_t, value_name = "WHEN")]
        color: crate::color::ColorChoice,
    },
    /// Stop using an enrolled macOS account and return to shared-desktop operation.
    #[cfg(target_os = "macos")]
    Unenroll {
        /// Fail instead of prompting for administrator authentication.
        #[arg(long)]
        non_interactive: bool,
    },
    /// Remove the login LaunchAgent so glass stops starting at login (macOS). Then drag
    /// GlassMcp.app to the Trash to remove the app itself.
    Uninstall,
    /// Spike/diagnostic: poll the two TCC grants once a second in one long-lived process,
    /// so you can watch which flips live when granted (Accessibility) vs. stays stale until
    /// relaunch (Screen Recording). macOS-only; hidden from help.
    #[command(hide = true)]
    DebugGrants,
    /// Show the permission checklist with simulated consent requests and real Settings links.
    /// For UI debugging without requesting permissions for a terminal parent. macOS-only.
    #[command(hide = true)]
    DebugChecklist,
}

#[derive(Subcommand, Debug)]
pub enum TraceCommand {
    /// Validate evidence and show a bounded timeline. Exit 2 means valid but incomplete.
    Inspect {
        directory: std::path::PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Export validated evidence to a new ZIP. Exit 2 leaves a usable incomplete bundle.
    Export {
        directory: std::path::PathBuf,
        #[arg(long)]
        out: std::path::PathBuf,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn unenroll_is_public_and_worker_roles_require_an_owner() {
        let cli = Cli::try_parse_from(["glass-mcp", "unenroll", "--non-interactive"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Unenroll {
                non_interactive: true
            })
        ));
        assert!(Cli::try_parse_from(["glass-mcp", "macos-worker"]).is_err());
        assert!(Cli::try_parse_from(["glass-mcp", "native-backend"]).is_err());
    }

    #[test]
    fn tool_profile_defaults_and_global_placement() {
        use crate::tool_profile::ToolProfile;
        for args in [
            vec!["glass-mcp", "--tool-profile", "lean"],
            vec!["glass-mcp"],
            vec!["glass-mcp", "serve", "--http"],
            vec!["glass-mcp", "tools", "--json"],
        ] {
            assert_eq!(
                Cli::try_parse_from(args).unwrap().tool_profile,
                ToolProfile::Lean
            );
        }
        for args in [
            vec!["glass-mcp", "--tool-profile", "full"],
            vec!["glass-mcp", "serve", "--http", "--tool-profile", "full"],
            vec!["glass-mcp", "--tool-profile", "full", "tools", "--json"],
        ] {
            assert_eq!(
                Cli::try_parse_from(args).unwrap().tool_profile,
                ToolProfile::Full
            );
        }
        assert!(Cli::try_parse_from(["glass-mcp", "--tool-profile", "small"]).is_err());
    }

    #[test]
    fn no_subcommand_is_none() {
        let cli = Cli::try_parse_from(["glass-mcp"]).unwrap();
        assert!(
            cli.command.is_none(),
            "bare invocation must mean the stdio default"
        );
    }

    #[test]
    fn tray_implies_a_resident_mode_and_cannot_combine_with_menubar() {
        assert!(matches!(
            Cli::try_parse_from(["glass-mcp", "serve", "--tray"])
                .unwrap()
                .command,
            Some(Command::Serve {
                tray: true,
                http: false,
                ..
            })
        ));
        assert!(Cli::try_parse_from(["glass-mcp", "serve", "--tray", "--menubar"]).is_err());
    }

    #[test]
    fn doctor_flags_parse() {
        let cli = Cli::try_parse_from(["glass-mcp", "doctor", "--deep", "--json"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Doctor {
                deep: true,
                json: true,
                ..
            })
        ));
        // flags default to false
        let cli = Cli::try_parse_from(["glass-mcp", "doctor"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Doctor {
                deep: false,
                json: false,
                ..
            })
        ));
    }

    #[test]
    fn env_json_parses() {
        let cli = Cli::try_parse_from(["glass-mcp", "env", "--json"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Env { json: true, .. })));
    }

    #[test]
    fn color_defaults_to_auto_and_parses_each_choice() {
        use crate::color::ColorChoice;
        let cli = Cli::try_parse_from(["glass-mcp", "doctor"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Doctor {
                color: ColorChoice::Auto,
                ..
            })
        ));
        let cli = Cli::try_parse_from(["glass-mcp", "doctor", "--color", "always"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Doctor {
                color: ColorChoice::Always,
                ..
            })
        ));
        let cli = Cli::try_parse_from(["glass-mcp", "env", "--color", "never"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Env {
                color: ColorChoice::Never,
                ..
            })
        ));
    }

    #[test]
    fn an_unknown_color_choice_is_rejected() {
        let err = Cli::try_parse_from(["glass-mcp", "doctor", "--color", "rainbow"]).unwrap_err();
        assert_eq!(err.kind(), clap::error::ErrorKind::InvalidValue);
    }

    #[test]
    fn serve_flags_use_kebab_case() {
        let cli = Cli::try_parse_from([
            "glass-mcp",
            "serve",
            "--http",
            "--addr",
            "0.0.0.0:7300",
            "--token-file",
            "/t",
        ])
        .unwrap();
        match cli.command {
            Some(Command::Serve {
                http,
                addr,
                token_file,
                menubar,
                tray,
                startup,
            }) => {
                assert!(http);
                assert_eq!(addr.as_deref(), Some("0.0.0.0:7300"));
                assert_eq!(token_file.as_deref(), Some("/t"));
                assert!(!menubar, "menubar defaults to false");
                assert!(!tray, "tray defaults to false");
                assert!(!startup, "startup defaults to false");
            }
            other => panic!("expected serve, got {other:?}"),
        }
    }

    #[test]
    fn gen_token_subcommand_is_kebab_case() {
        let cli = Cli::try_parse_from(["glass-mcp", "gen-token", "--out", "/p"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::GenToken { out: Some(_) })
        ));
    }

    #[test]
    fn audit_log_is_global_and_optional() {
        let c = Cli::try_parse_from(["glass-mcp", "--audit-log", "/p"]).unwrap();
        assert!(c.command.is_none());
        assert_eq!(c.audit_log.as_deref(), Some("/p"));
        let c = Cli::try_parse_from(["glass-mcp", "serve", "--http", "--audit-log", "/q"]).unwrap();
        assert_eq!(c.audit_log.as_deref(), Some("/q"));
        assert!(
            Cli::try_parse_from(["glass-mcp"])
                .unwrap()
                .audit_log
                .is_none()
        );
    }

    #[test]
    fn unknown_subcommand_is_an_error() {
        assert!(Cli::try_parse_from(["glass-mcp", "bogus"]).is_err());
    }

    #[test]
    fn setup_flags_parse() {
        let cli = Cli::try_parse_from(["glass-mcp", "setup", "--non-interactive", "--launchagent"])
            .unwrap();
        match cli.command {
            Some(Command::Setup {
                account,
                non_interactive,
                launchagent,
                no_launchagent,
                addr,
            }) => {
                assert!(account.is_none());
                assert!(non_interactive);
                assert!(launchagent);
                assert!(!no_launchagent);
                assert!(addr.is_none());
            }
            other => panic!("expected setup, got {other:?}"),
        }
    }

    #[test]
    fn setup_flags_default_to_false() {
        let cli = Cli::try_parse_from(["glass-mcp", "setup"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Setup {
                account: None,
                non_interactive: false,
                launchagent: false,
                no_launchagent: false,
                addr: None
            })
        ));
    }

    #[test]
    fn setup_addr_parses() {
        let cli = Cli::try_parse_from(["glass-mcp", "setup", "--addr", "0.0.0.0:7300"]).unwrap();
        match cli.command {
            Some(Command::Setup { addr, .. }) => assert_eq!(addr.as_deref(), Some("0.0.0.0:7300")),
            other => panic!("expected setup, got {other:?}"),
        }
    }

    #[test]
    fn setup_launchagent_and_no_launchagent_conflict() {
        let err = Cli::try_parse_from(["glass-mcp", "setup", "--launchagent", "--no-launchagent"])
            .unwrap_err();
        assert_eq!(err.kind(), clap::error::ErrorKind::ArgumentConflict);
    }

    #[test]
    fn serve_accepts_menubar_flag() {
        let cli = Cli::try_parse_from(["glass-mcp", "serve", "--http", "--menubar"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Serve { menubar: true, .. })
        ));
    }

    #[test]
    fn status_subcommand_parses_with_optional_addr() {
        let cli = Cli::try_parse_from(["glass-mcp", "status"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Status { addr: None })));
        let cli = Cli::try_parse_from(["glass-mcp", "status", "--addr", "127.0.0.1:7300"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Status { addr: Some(_) })
        ));
    }

    #[test]
    fn uninstall_subcommand_parses() {
        let cli = Cli::try_parse_from(["glass-mcp", "uninstall"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Uninstall)));
    }

    #[cfg(feature = "self-update")]
    #[test]
    fn update_flags_parse_and_default_to_false() {
        let cli = Cli::try_parse_from(["glass-mcp", "update"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Update {
                check: false,
                yes: false,
                skip_attestation: false,
                json: false,
                ..
            })
        ));
        let cli = Cli::try_parse_from(["glass-mcp", "update", "--check", "--json"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Update {
                check: true,
                json: true,
                ..
            })
        ));
    }

    /// `--skip-attestation` is kebab-case and is NOT implied by `--yes`.
    #[cfg(feature = "self-update")]
    #[test]
    fn yes_does_not_imply_skipping_attestation() {
        let cli = Cli::try_parse_from(["glass-mcp", "update", "--yes"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Update {
                yes: true,
                skip_attestation: false,
                ..
            })
        ));
        assert!(Cli::try_parse_from(["glass-mcp", "update", "--skip-attestation"]).is_ok());
    }

    #[test]
    fn help_and_version_are_handled() {
        let help = Cli::try_parse_from(["glass-mcp", "--help"]).unwrap_err();
        assert_eq!(help.kind(), clap::error::ErrorKind::DisplayHelp);
        let version = Cli::try_parse_from(["glass-mcp", "--version"]).unwrap_err();
        assert_eq!(version.kind(), clap::error::ErrorKind::DisplayVersion);
        // per-subcommand help works too
        let dh = Cli::try_parse_from(["glass-mcp", "doctor", "--help"]).unwrap_err();
        assert_eq!(dh.kind(), clap::error::ErrorKind::DisplayHelp);
    }

    #[test]
    fn version_is_the_build_time_glass_version_not_the_crate_default() {
        use clap::CommandFactory;
        // `--version` must render the build-time `GLASS_VERSION` (via `crate::VERSION`), not the
        // crate's pinned `CARGO_PKG_VERSION` (`0.0.0`).
        assert_eq!(Cli::command().get_version(), Some(crate::VERSION));
        assert!(
            !crate::VERSION.is_empty(),
            "GLASS_VERSION must be populated by build.rs"
        );
    }
}
