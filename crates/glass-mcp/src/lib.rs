//! glass-mcp library root. `main.rs` is a thin binary over this so the serve
//! path is reachable from integration tests.

/// The user-facing glass version, resolved at build time (see `build.rs`): the release tag in CI,
/// else the nearest git tag locally, else the crate version. Single source for `--version`,
/// `doctor`, and the MCP `initialize` handshake — the crate version itself is pinned at 0.0.0.
pub const VERSION: &str = env!("GLASS_VERSION");

/// glass's display title, mirrored from `server.json` at build time (see `build.rs`) so the MCP
/// `initialize` handshake and the MCP registry entry are written once.
pub(crate) const TITLE: &str = env!("GLASS_BUILD_TITLE");

/// glass's one-line description, mirrored from `server.json` the same way as [`TITLE`].
pub(crate) const DESCRIPTION: &str = env!("GLASS_BUILD_DESCRIPTION");

/// The site to read about glass, or `None` where `server.json` carries no `websiteUrl` — the
/// registry schema makes it optional, and an empty `cargo:rustc-env` is how `build.rs` spells the
/// absence `env!` cannot.
pub(crate) const WEBSITE_URL: Option<&str> = {
    let url = env!("GLASS_BUILD_WEBSITE_URL");
    if url.is_empty() { None } else { Some(url) }
};

#[cfg(test)]
mod artifact_resources_tests;
mod artifacts;
pub mod audit;
pub mod capabilities;
pub mod cli;
pub mod color;
pub mod doctor;
mod env;
pub(crate) mod health;
pub mod launch;
// `menubar::run` takes a `serve::config::ServeConfig`, so — like `serve` itself — this module
// only exists when the network transport is compiled in; a `--no-default-features` ("free",
// stdio-only) build has no HTTP transport for `--menubar` to serve over (see main.rs's Serve
// arm, which already bails for plain `serve --http` in that build).
#[cfg(feature = "network")]
pub mod menubar;
pub mod onboarding;
mod output;
mod output_policy;
mod params;
pub mod recordings;
#[cfg(feature = "network")]
pub mod serve;
pub(crate) mod server;
pub mod setup;
pub(crate) mod shutdown;
pub(crate) mod status;
pub mod tool_profile;
mod tools;
pub mod trace;
mod untrusted;
#[cfg(feature = "self-update")]
pub(crate) mod update;

use anyhow::Context;
use glass_core::{Backend, BaselineStore, Glass, GlassError, Result};
#[cfg(target_os = "linux")]
use glass_wayland::WaylandPlatform;
#[cfg(target_os = "linux")]
use glass_x11::X11Platform;
use rmcp::ServiceExt;
use rmcp::transport::stdio;

use crate::server::GlassServer;

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
compile_error!(
    "glass-mcp has no display backend for this target OS; add one (a Platform impl \
     mirroring the linux/windows/macos backends) plus its make_platform + doctor arms"
);

#[cfg(target_os = "macos")]
fn shared_desktop_restart_required() -> GlassError {
    GlassError::Backend(
        "shared-desktop use requires restarting this Glass MCP server after unenrollment".into(),
    )
    .before_dispatch()
}

/// Construct a backend by name. The only place that knows the concrete backends;
/// passed to `Glass` as a factory so the backend is built per `glass_start`.
pub fn make_platform(
    backend: &str,
    registry: &glass_android::EmulatorRegistry,
    agents: &glass_android::AgentRegistry,
    a11y: &glass_android::A11yServiceRegistry,
    #[cfg(target_os = "macos")] sim_registry: &glass_ios::SimulatorRegistry,
) -> Result<Backend> {
    #[cfg(target_os = "macos")]
    if backend == "macos" {
        let lease = macos_environment::application_lease()
            .map_err(|error| GlassError::Backend(error.to_string()).before_dispatch())?;
        if glass_macos::private_session::configured()? {
            return remote_backend::backend(
                macos_worker::backend_transport::NativeConnection::connect(lease)?,
            );
        }
        if !glass_macos::main_thread_initialized() {
            return Err(shared_desktop_restart_required());
        }
        return Ok(Backend {
            platform: Box::new(glass_macos::MacosPlatform::new()?.with_environment_lease(lease)),
            accessibility: Some(Box::new(glass_a11y_macos::MacosA11y::new())),
        });
    }
    #[cfg(target_os = "macos")]
    if backend == "ios" {
        let platform = glass_ios::IosPlatform::from_env(sim_registry)?;
        // The accessibility tree needs idb_companion. When it's present, the reader opens
        // its own client to the same socket the platform is bound to, so the two are boxed
        // as independent trait objects; when it's absent the backend runs observe-only
        // (capture/logs/clipboard) with no reader, so input and the tree report Unsupported
        // and the doctor warns. A genuine connect failure while the companion IS present is
        // still propagated here rather than degraded to observe-only.
        let accessibility: Option<Box<dyn glass_core::Accessibility + Send>> = platform
            .session_accessibility()?
            .map(|a| Box::new(a) as Box<dyn glass_core::Accessibility + Send>);
        return Ok(Backend {
            platform: Box::new(platform),
            accessibility,
        });
    }
    if backend == "android" {
        // Do not expand this back into a reader choice here — that is what let it drift from
        // the capability gate that reports it.
        let platform = glass_android::AndroidPlatform::from_env(registry, agents)?;
        let accessibility = platform.accessibility(a11y);
        return Ok(Backend {
            platform: Box::new(platform),
            accessibility: Some(accessibility),
        });
    }
    #[cfg(target_os = "macos")]
    {
        Err(GlassError::Backend(format!(
            "unknown backend {backend:?}; use \"macos\", \"android\", or \"ios\""
        )))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let platform: Box<dyn glass_core::Platform + Send> = match backend {
            #[cfg(target_os = "linux")]
            "wayland" => Box::new(WaylandPlatform::new()?),
            #[cfg(target_os = "linux")]
            "x11" => Box::new(X11Platform::from_env()?),
            #[cfg(windows)]
            "windows" => Box::new(glass_windows::WindowsPlatform::new()?),
            other => {
                #[cfg(target_os = "linux")]
                let valid = "\"x11\", \"wayland\", or \"android\"";
                #[cfg(windows)]
                let valid = "\"windows\" or \"android\"";
                return Err(GlassError::Backend(format!(
                    "unknown backend {other:?}; use {valid}"
                )));
            }
        };
        // Each reader attaches unconditionally; unavailable accessibility surfaces at call time.
        #[cfg(windows)]
        let accessibility: Option<Box<dyn glass_core::Accessibility + Send>> =
            Some(Box::new(glass_a11y_windows::WindowsA11y::new()));
        #[cfg(target_os = "linux")]
        let accessibility: Option<Box<dyn glass_core::Accessibility + Send>> =
            Some(Box::new(glass_a11y_linux::LinuxA11y::new()));
        Ok(Backend {
            platform,
            accessibility,
        })
    }
}

/// The canonical list of backend names glass accepts. Single source of truth: the
/// `backend` param doc, the description guard, and `default_backend` all key off this.
/// Adding a backend is one edit here (plus its `make_platform` arm).
///
/// Membership here is a backend-*name* vocabulary fact, not a this-host-*buildable* fact:
/// `make_platform`'s `#[cfg(...)]`-gated arms are the host-availability authority, so a
/// backend that's named here but unavailable on the current host (e.g. `"windows"` on a
/// Linux build) errors there, when actually constructed — not in `default_backend`.
pub const BACKENDS: &[&str] = &["x11", "wayland", "windows", "macos", "android", "ios"];

/// Default backend name from `GLASS_BACKEND` (case-insensitive; one of [`BACKENDS`]).
/// Both *unset* and *set-but-unrecognized* fall back to `host_default_backend` — the windows
/// backend on a Windows host, the macos backend on a macOS host, else X11. The unrecognized
/// case is additionally surfaced (a `boot` warning / `glass_doctor` `Warn`, via
/// `backend_env_unrecognized`) so a mis-set backend can't pass unnoticed, but a typo still
/// lands on the same backend an unset var would rather than surprising a mac/windows host with
/// x11.
pub fn default_backend(env: Option<&str>) -> &'static str {
    env.and_then(recognized_backend)
        .unwrap_or_else(host_default_backend)
}

/// The single backend-recognition predicate: the canonical [`BACKENDS`] entry `v` names
/// (case-insensitively), or `None`. `default_backend`, `backend_env_unrecognized`, and
/// `capabilities::render_json` all key off this one function, so "which values are recognized"
/// can never drift between the resolver and the code that warns about a mis-set value.
pub(crate) fn recognized_backend(v: &str) -> Option<&'static str> {
    BACKENDS.iter().find(|b| v.eq_ignore_ascii_case(b)).copied()
}

/// The backend to use when `GLASS_BACKEND` gives no usable name: the windows backend on a
/// Windows host, the macos backend on a macOS host, else X11.
fn host_default_backend() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "x11"
    }
}

/// True when `GLASS_BACKEND` is *set* to a value `recognized_backend` doesn't match — the case
/// where `default_backend` falls back to the host default instead of honoring the request (a
/// typo like `andriod`, or a backend name from a newer glass). Distinct from *unset* (`None`),
/// which legitimately means "use the host default". Callers surface this — a `boot` startup
/// warning, a `glass_doctor` `Warn` — so a mis-set backend can't pass unnoticed.
pub(crate) fn backend_env_unrecognized(env: Option<&str>) -> bool {
    matches!(env, Some(v) if recognized_backend(v).is_none())
}

/// `glass-mcp env [--json] [--color <auto|always|never>]`: print glass's configuration env vars
/// (secrets redacted).
pub fn run_env(json: bool, color: color::ColorChoice) -> ! {
    let current = |name: &str| env::current_from_env(name);
    let out = if json {
        env::render_json(&current)
    } else {
        env::render_styled(&current, color::palette(color))
    };
    print!("{out}");
    std::process::exit(0);
}

/// `glass-mcp status [--addr ADDR]`: report whether a glass server is running and its
/// endpoint. A thin `pub` forwarder to [`status::run`], the same shape as [`run_env`]/
/// [`run_doctor`] over their own private-to-this-crate modules: `status` (like `env`) is a
/// CLI-only concern with no library/integration-test consumer, so it stays `pub(crate)`
/// and only this wrapper is public — `main.rs` is a separate crate from this library, so it
/// can't name a `pub(crate)` item directly.
pub fn run_status(addr: Option<&str>) -> anyhow::Result<()> {
    status::run(addr)
}

/// `glass-mcp update [--check] [--yes] [--skip-attestation] [--json] [--color WHEN]`: replace this
/// binary with the latest release. A thin `pub` forwarder to the crate-private module, the same
/// shape as [`run_status`] over `status`.
#[cfg(feature = "self-update")]
pub async fn run_update(
    check: bool,
    yes: bool,
    skip_attestation: bool,
    json: bool,
    color: color::ColorChoice,
) -> anyhow::Result<()> {
    update::run_cli(check, yes, skip_attestation, json, color).await
}

/// Run the `uninstall` subcommand: stop + remove the login LaunchAgent, then print the "drag
/// GlassMcp.app to the Trash" note. Doesn't touch the app bundle itself — only the LaunchAgent's
/// stop/start-at-login registration, which is the part `glass-mcp` can actually reach; removing
/// the `.app` is a Finder action the user does by hand.
#[cfg(target_os = "macos")]
pub fn run_uninstall() -> anyhow::Result<()> {
    macos_environment::uninstall()?;
    setup::uninstall_launch_agent()?;
    println!("glass no longer starts at login. To remove the app, drag GlassMcp.app to the Trash.");
    Ok(())
}

/// Non-macOS: no LaunchAgent to remove.
#[cfg(not(target_os = "macos"))]
pub fn run_uninstall() -> anyhow::Result<()> {
    anyhow::bail!("uninstall is macOS-only")
}

/// Spike/diagnostic (`debug-grants`): poll the two TCC grants once a second in one long-lived
/// process, so you can watch which flips live when granted in System Settings (Accessibility)
/// vs. which stays stale until the process relaunches (Screen Recording — `CGPreflightScreen
/// CaptureAccess` is a launch-time snapshot). Confirms the mechanics the onboarding flow relies on.
#[cfg(target_os = "macos")]
pub fn run_debug_grants() -> anyhow::Result<()> {
    use std::io::Write as _;
    println!("watching TCC grants once a second (Ctrl-C to stop).");
    println!("grant each in System Settings > Privacy & Security and watch which flips here:");
    loop {
        let ax = glass_macos::accessibility_granted();
        let sr = glass_macos::screen_recording_granted();
        println!("accessibility={ax}  screen_recording={sr}");
        std::io::stdout().flush().ok();
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}

/// Non-macOS: no TCC to poll.
#[cfg(not(target_os = "macos"))]
pub fn run_debug_grants() -> anyhow::Result<()> {
    anyhow::bail!("debug-grants is macOS-only")
}

/// Spike/diagnostic (`debug-checklist`): show the onboarding permission-checklist window so its
/// rendering + the per-row "Request…" and "Re-check" buttons can be smoke-tested on-box
/// without building `GlassMcp.app`. Rows reflect real grant snapshots; Request only simulates
/// consent so a terminal-launched harness never requests grants for its parent. Open Settings
/// opens the actual pane, and Re-check only prints. Production consent belongs to the signed app.
#[cfg(target_os = "macos")]
pub fn run_debug_checklist() -> anyhow::Result<()> {
    use glass_macos::onboarding_window::{ChecklistActions, GrantRow, run_checklist};
    let actions = ChecklistActions {
        rows: vec![
            GrantRow {
                label: "Accessibility",
                granted: glass_macos::accessibility_granted(),
                on_request: Box::new(|| {
                    eprintln!("[debug-checklist] Request simulated; no consent requested");
                    glass_macos::accessibility_granted()
                }),
                on_open_settings: Box::new(|| {
                    glass_macos::open_pane(glass_macos::accessibility_pane_url())
                        .map_err(|error| error.to_string())
                }),
            },
            GrantRow {
                label: "Screen Recording",
                granted: glass_macos::screen_recording_granted(),
                on_request: Box::new(|| {
                    eprintln!("[debug-checklist] Request simulated; no consent requested");
                    glass_macos::screen_recording_granted()
                }),
                on_open_settings: Box::new(|| {
                    glass_macos::open_pane(glass_macos::screen_recording_pane_url())
                        .map_err(|error| error.to_string())
                }),
            },
        ],
        on_recheck: Box::new(|| eprintln!("[debug-checklist] Re-check clicked (harness: no-op)")),
    };
    run_checklist(actions).map_err(|e| anyhow::anyhow!(e))
}

/// Non-macOS: no checklist window.
#[cfg(not(target_os = "macos"))]
pub fn run_debug_checklist() -> anyhow::Result<()> {
    anyhow::bail!("debug-checklist is macOS-only")
}

/// Run the `doctor` subcommand and exit.
pub fn run_doctor(deep: bool, json: bool, audit_log: Option<&str>, color: color::ColorChoice) -> ! {
    let backend = default_backend(std::env::var("GLASS_BACKEND").ok().as_deref());
    let report = audit::report_from_config(audit_log, |k| std::env::var(k).ok());
    let diag = doctor::diagnose_with_audit(deep, &report);
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&diag).expect("serialize diagnosis")
        );
    } else {
        print!("{}", diag.render_styled(backend, color::palette(color)));
    }
    std::process::exit(diag.exit_code(backend));
}

/// Directory for visual baselines. Deliberately **absolute** and under the system temp dir:
/// baselines are per-session (they do not outlive the process), and a cwd-relative path breaks
/// when glass runs with a read-only working directory — e.g. a `.app`/LaunchAgent glass launched
/// by launchd, whose cwd is `/`, where the old cwd-relative store failed every
/// `glass_baseline_save` with a read-only-filesystem error. `std::env::temp_dir()` is always
/// writable and honors `TMPDIR`.
///
/// **Scoped by process id** (like the iOS companion's socket path): the base temp dir can be
/// shared across users (Linux `/tmp`), so an unscoped `…/glass/baselines` would let concurrent
/// sessions clobber each other's baselines by name and, on a multi-user host, leave the directory
/// owned by whoever ran glass first — readable by others and un-writable by everyone else. A
/// per-pid segment gives each server its own store owned by the user running it.
fn default_baseline_dir() -> std::path::PathBuf {
    std::env::temp_dir()
        .join(format!("glass-{}", std::process::id()))
        .join("baselines")
}

/// Build the `Glass` session manager, installing the audit sink if one is configured.
pub fn boot(audit: Option<Box<dyn glass_core::AuditSink>>) -> Glass {
    #[cfg(windows)]
    return boot_with_desktop(
        audit,
        std::sync::Arc::new(windows_environment::Manager::new()),
    );
    #[cfg(not(windows))]
    boot_inner(audit)
}

#[cfg(windows)]
pub(crate) fn boot_with_desktop(
    audit: Option<Box<dyn glass_core::AuditSink>>,
    desktop: std::sync::Arc<windows_environment::Manager>,
) -> Glass {
    boot_inner(audit, desktop)
}

fn boot_inner(
    audit: Option<Box<dyn glass_core::AuditSink>>,
    #[cfg(windows)] desktop: std::sync::Arc<windows_environment::Manager>,
) -> Glass {
    let raw = std::env::var("GLASS_BACKEND").ok();
    let default = default_backend(raw.as_deref()).to_string();
    if backend_env_unrecognized(raw.as_deref()) {
        // `default_backend` fell back to the host default because GLASS_BACKEND holds an
        // unrecognized value; say so rather than launching a surprising backend silently.
        // (stdout carries the MCP protocol, so diagnostics go to stderr.)
        eprintln!(
            "glass: GLASS_BACKEND={:?} is not a recognized backend; defaulting to {default}. \
             Recognized backends: {}.",
            raw.as_deref().unwrap_or_default(),
            BACKENDS.join(", "),
        );
    }
    let baselines = BaselineStore::new(default_baseline_dir());
    let registry = glass_android::EmulatorRegistry::new();
    let agents = glass_android::AgentRegistry::new();
    let a11y = glass_android::A11yServiceRegistry::new();
    #[cfg(target_os = "macos")]
    let sim_registry = glass_ios::SimulatorRegistry::new();
    let reg_factory = registry.clone();
    let agents_factory = agents.clone();
    let a11y_factory = a11y.clone();
    #[cfg(target_os = "macos")]
    let sim_factory = sim_registry.clone();
    // Two shapes of the same factory closure, so the iOS Simulator registry (and the
    // glass-ios dependency it requires) only exists on macOS — the only host that can
    // actually drive `xcrun simctl`. `#[cfg]` on a closure's captured argument isn't
    // stable, so the closure itself is defined once per branch instead.
    #[cfg(target_os = "macos")]
    let started_enrolled = !matches!(glass_macos::private_session::configured(), Ok(false));
    #[cfg(target_os = "macos")]
    let platform_factory: glass_core::PlatformFactory = Box::new(move |b| {
        if b == "macos" && started_enrolled && !glass_macos::private_session::configured()? {
            return Err(shared_desktop_restart_required());
        }
        make_platform(
            b,
            &reg_factory,
            &agents_factory,
            &a11y_factory,
            &sim_factory,
        )
    });
    #[cfg(all(not(target_os = "macos"), not(windows)))]
    let platform_factory: glass_core::PlatformFactory =
        Box::new(move |b| make_platform(b, &reg_factory, &agents_factory, &a11y_factory));
    #[cfg(windows)]
    let desktop_factory = std::sync::Arc::clone(&desktop);
    #[cfg(windows)]
    let platform_factory: glass_core::PlatformFactory = Box::new(move |backend| {
        if backend == "windows" {
            return desktop_factory.backend();
        }
        make_platform(backend, &reg_factory, &agents_factory, &a11y_factory)
    });
    let mut glass = Glass::new(platform_factory, default, baselines, 10_000);
    glass.set_shutdown_hook(Box::new(move |deadline| {
        #[cfg(windows)]
        if let Err(error) = desktop.shutdown(deadline)
            && !deadline.has_passed()
        {
            eprintln!("glass: Windows desktop shutdown incomplete: {error:#}");
        }
        glass_android::hand_the_device_back(&a11y, &agents, &registry, deadline);
        // Not under the deadline: it does not wait (see `request_shutdown_all`).
        #[cfg(target_os = "macos")]
        sim_registry.request_shutdown_all();
    }));
    if let Some(sink) = audit {
        glass.set_audit_sink(sink);
    }
    glass
}

pub(crate) async fn cleanup_artifacts(store: Option<crate::artifacts::ArtifactStore>) {
    let Some(store) = store else {
        return;
    };
    match tokio::task::spawn_blocking(move || store.shutdown()).await {
        Ok(Ok(())) => {}
        Ok(Err(_)) => eprintln!("glass: artifact cleanup failed"),
        Err(_) => eprintln!("glass: artifact cleanup worker failed"),
    }
}

pub(crate) async fn cleanup_evidence(
    trace: Option<crate::trace::TraceRecorder>,
    store: Option<crate::artifacts::ArtifactStore>,
) {
    if let Some(trace) = trace {
        trace.close().await;
    }
    cleanup_artifacts(store).await;
}

pub(crate) async fn finish_transport_lifecycle<T>(
    transport_result: T,
    teardown: impl std::future::Future<Output = ()>,
    cleanup: impl std::future::Future<Output = ()>,
) -> T {
    teardown.await;
    cleanup.await;
    transport_result
}

pub(crate) trait StdioServiceLifecycle {
    type Error;
    type QuitReason;

    fn is_transport_closed(&self) -> bool;

    fn close_with_timeout(
        &mut self,
        timeout: std::time::Duration,
    ) -> impl std::future::Future<
        Output = std::result::Result<Option<Self::QuitReason>, Self::Error>,
    > + Send;
}

impl<R, S> StdioServiceLifecycle for rmcp::service::RunningService<R, S>
where
    R: rmcp::service::ServiceRole,
    S: rmcp::service::Service<R>,
{
    type Error = tokio::task::JoinError;
    type QuitReason = rmcp::service::QuitReason;

    fn is_transport_closed(&self) -> bool {
        self.peer().is_transport_closed()
    }

    async fn close_with_timeout(
        &mut self,
        timeout: std::time::Duration,
    ) -> std::result::Result<Option<Self::QuitReason>, Self::Error> {
        rmcp::service::RunningService::close_with_timeout(self, timeout).await
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum StdioTransportOutcome<Q, E> {
    Normal(std::result::Result<Option<Q>, E>),
    Signal(std::result::Result<Option<Q>, E>),
}

pub(crate) async fn run_stdio_service_lifecycle<S>(
    mut service: S,
    signal: impl std::future::Future<Output = ()>,
    close_timeout: std::time::Duration,
    teardown: impl std::future::Future<Output = ()>,
    cleanup: impl std::future::Future<Output = ()>,
) -> StdioTransportOutcome<S::QuitReason, S::Error>
where
    S: StdioServiceLifecycle,
{
    tokio::pin!(signal);
    // Polling keeps the service's join handle owned here so the explicit bounded close below
    // cannot be bypassed by dropping a competing completion future.
    let mut poll = tokio::time::interval(std::time::Duration::from_millis(25));
    poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let via_signal = loop {
        tokio::select! {
            () = &mut signal => break true,
            _ = poll.tick() => {
                if service.is_transport_closed() {
                    break false;
                }
            }
        }
    };

    let close_result = service.close_with_timeout(close_timeout).await;
    let outcome = if via_signal {
        StdioTransportOutcome::Signal(close_result)
    } else {
        StdioTransportOutcome::Normal(close_result)
    };
    finish_transport_lifecycle(outcome, teardown, cleanup).await
}

/// Serve MCP over stdio (the default transport) and tear down on EOF or signal.
pub async fn run_stdio(glass: Glass, report: crate::audit::AuditReport) -> anyhow::Result<()> {
    run_stdio_with_profile(glass, report, tool_profile::ToolProfile::default()).await
}

/// Serve stdio with a tool profile fixed for the server lifetime.
pub async fn run_stdio_with_profile(
    glass: Glass,
    report: crate::audit::AuditReport,
    profile: tool_profile::ToolProfile,
) -> anyhow::Result<()> {
    run_stdio_configured(glass, report, profile, None).await
}

/// Serve stdio with optional persistent evidence recording.
pub async fn run_stdio_configured(
    glass: Glass,
    report: crate::audit::AuditReport,
    profile: tool_profile::ToolProfile,
    config: Option<&trace::TraceConfig>,
) -> anyhow::Result<()> {
    run_stdio_with_recordings(glass, report, profile, config, None).await
}

pub async fn run_stdio_with_recordings(
    glass: Glass,
    report: crate::audit::AuditReport,
    profile: tool_profile::ToolProfile,
    config: Option<&trace::TraceConfig>,
    recording_config: Option<&recordings::RecordingConfig>,
) -> anyhow::Result<()> {
    let server = if recording_config.is_some() {
        GlassServer::new_with_recordings(glass, report, profile, config, "stdio", recording_config)?
    } else {
        GlassServer::new_configured(glass, report, profile, config, "stdio")?
    };
    let sessions = server.sessions();
    let artifacts = server.artifact_store();
    let trace = server.trace_recorder();
    let service = match server.serve(stdio()).await {
        Ok(service) => service,
        Err(error) => {
            shutdown::run_shutdown_with_trace(sessions, glass_core::TEARDOWN_BUDGET, trace.clone())
                .await;
            cleanup_evidence(trace, artifacts).await;
            return Err(error).context("starting the MCP stdio service");
        }
    };

    let signal = async {
        shutdown::shutdown_signal().await;
        shutdown::report_diagnostic(|| {
            eprintln!("glass: received shutdown signal; tearing down sessions")
        });
    };
    let transport_outcome = run_stdio_service_lifecycle(
        service,
        signal,
        glass_core::TEARDOWN_BUDGET,
        shutdown::run_shutdown_with_trace(sessions, glass_core::TEARDOWN_BUDGET, trace.clone()),
        cleanup_evidence(trace, artifacts),
    )
    .await;
    match transport_outcome {
        StdioTransportOutcome::Normal(Ok(Some(_))) => Ok(()),
        StdioTransportOutcome::Normal(Ok(None)) => {
            Err(anyhow::anyhow!("MCP stdio service close timed out"))
        }
        StdioTransportOutcome::Normal(Err(_)) => {
            Err(anyhow::anyhow!("MCP stdio service task failed"))
        }
        StdioTransportOutcome::Signal(Ok(_)) => std::process::exit(0),
        StdioTransportOutcome::Signal(Err(_)) => Err(anyhow::anyhow!(
            "MCP stdio service task failed during shutdown"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::default_backend;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum FakeClose {
        Completed,
        TimedOut,
        JoinError,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct FakeJoinError;

    struct FakeStdioService {
        events: std::sync::Arc<std::sync::Mutex<Vec<&'static str>>>,
        transport_closed: bool,
        close: FakeClose,
        work_active: std::sync::Arc<std::sync::atomic::AtomicBool>,
    }

    impl super::StdioServiceLifecycle for FakeStdioService {
        type Error = FakeJoinError;
        type QuitReason = &'static str;

        fn is_transport_closed(&self) -> bool {
            self.transport_closed
        }

        async fn close_with_timeout(
            &mut self,
            _timeout: std::time::Duration,
        ) -> std::result::Result<Option<Self::QuitReason>, Self::Error> {
            self.work_active
                .store(false, std::sync::atomic::Ordering::SeqCst);
            let event = match self.close {
                FakeClose::Completed => "transport_complete",
                FakeClose::TimedOut => "bounded_close_timeout",
                FakeClose::JoinError => "close_join_error",
            };
            self.events.lock().unwrap().push(event);
            match self.close {
                FakeClose::Completed => Ok(Some("closed")),
                FakeClose::TimedOut => Ok(None),
                FakeClose::JoinError => Err(FakeJoinError),
            }
        }
    }

    async fn record_event(
        events: std::sync::Arc<std::sync::Mutex<Vec<&'static str>>>,
        event: &'static str,
    ) {
        events.lock().unwrap().push(event);
    }

    fn fake_stdio_service(
        events: std::sync::Arc<std::sync::Mutex<Vec<&'static str>>>,
        transport_closed: bool,
        close: FakeClose,
    ) -> (
        FakeStdioService,
        std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) {
        let work_active = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        (
            FakeStdioService {
                events,
                transport_closed,
                close,
                work_active: work_active.clone(),
            },
            work_active,
        )
    }

    #[tokio::test]
    async fn stdio_normal_completion_precedes_teardown_and_cleanup() {
        let events = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let (service, _) = fake_stdio_service(events.clone(), true, FakeClose::Completed);
        let result = super::run_stdio_service_lifecycle(
            service,
            std::future::pending(),
            std::time::Duration::from_secs(1),
            record_event(events.clone(), "target_teardown"),
            record_event(events.clone(), "artifact_cleanup"),
        )
        .await;
        assert_eq!(
            result,
            super::StdioTransportOutcome::Normal(Ok(Some("closed")))
        );
        assert_eq!(
            events.lock().unwrap().as_slice(),
            ["transport_complete", "target_teardown", "artifact_cleanup"]
        );
    }

    #[tokio::test]
    async fn stdio_signal_close_completion_precedes_teardown_and_cleanup() {
        let events = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let (service, _) = fake_stdio_service(events.clone(), false, FakeClose::Completed);
        let result = super::run_stdio_service_lifecycle(
            service,
            std::future::ready(()),
            std::time::Duration::from_secs(1),
            record_event(events.clone(), "target_teardown"),
            record_event(events.clone(), "artifact_cleanup"),
        )
        .await;
        assert_eq!(
            result,
            super::StdioTransportOutcome::Signal(Ok(Some("closed")))
        );
        assert_eq!(
            events.lock().unwrap().as_slice(),
            ["transport_complete", "target_teardown", "artifact_cleanup"]
        );
    }

    #[tokio::test]
    async fn stdio_signal_bounded_close_timeout_remains_observable_after_cleanup() {
        let events = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let (service, _) = fake_stdio_service(events.clone(), false, FakeClose::TimedOut);
        let result = super::run_stdio_service_lifecycle(
            service,
            std::future::ready(()),
            std::time::Duration::from_millis(1),
            record_event(events.clone(), "target_teardown"),
            record_event(events.clone(), "artifact_cleanup"),
        )
        .await;
        assert_eq!(result, super::StdioTransportOutcome::Signal(Ok(None)));
        assert_eq!(
            events.lock().unwrap().as_slice(),
            [
                "bounded_close_timeout",
                "target_teardown",
                "artifact_cleanup"
            ]
        );
    }

    #[tokio::test]
    async fn stdio_signal_close_join_error_remains_observable_after_cleanup() {
        let events = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let (service, _) = fake_stdio_service(events.clone(), false, FakeClose::JoinError);
        let result = super::run_stdio_service_lifecycle(
            service,
            std::future::ready(()),
            std::time::Duration::from_secs(1),
            record_event(events.clone(), "target_teardown"),
            record_event(events.clone(), "artifact_cleanup"),
        )
        .await;
        assert_eq!(
            result,
            super::StdioTransportOutcome::Signal(Err(FakeJoinError))
        );
        assert_eq!(
            events.lock().unwrap().as_slice(),
            ["close_join_error", "target_teardown", "artifact_cleanup"]
        );
    }

    #[tokio::test]
    async fn stdio_signal_close_stops_service_work_before_target_teardown() {
        let events = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let (service, work_active) =
            fake_stdio_service(events.clone(), false, FakeClose::Completed);
        let teardown_events = events.clone();
        let result = super::run_stdio_service_lifecycle(
            service,
            std::future::ready(()),
            std::time::Duration::from_secs(1),
            async move {
                assert!(!work_active.load(std::sync::atomic::Ordering::SeqCst));
                record_event(teardown_events, "target_teardown").await;
            },
            record_event(events.clone(), "artifact_cleanup"),
        )
        .await;
        assert_eq!(
            result,
            super::StdioTransportOutcome::Signal(Ok(Some("closed")))
        );
    }

    #[test]
    fn android_backend_is_selectable_by_name() {
        assert_eq!(super::default_backend(Some("android")), "android");
        assert_eq!(super::default_backend(Some("ANDROID")), "android");
    }

    #[test]
    fn default_backend_accepts_ios() {
        assert_eq!(default_backend(Some("ios")), "ios");
        assert_eq!(default_backend(Some("IOS")), "ios");
    }

    #[test]
    fn baseline_dir_is_absolute_so_it_survives_a_read_only_cwd() {
        // A cwd-relative baseline dir fails every save when glass runs with cwd `/` (a launchd
        // `.app`/LaunchAgent). The default must be absolute.
        assert!(super::default_baseline_dir().is_absolute());
    }

    #[test]
    fn baseline_dir_is_process_scoped_so_concurrent_sessions_dont_collide() {
        // The temp root can be shared across users/sessions; a per-pid segment keeps each
        // server's baselines separate and user-owned.
        let dir = super::default_baseline_dir();
        assert!(
            dir.to_string_lossy()
                .contains(&std::process::id().to_string())
        );
    }

    #[test]
    fn defaults_to_x11_unless_wayland() {
        assert_eq!(default_backend(Some("wayland")), "wayland");
        assert_eq!(default_backend(Some("WAYLAND")), "wayland");
        assert_eq!(default_backend(Some("windows")), "windows");
        assert_eq!(default_backend(Some("WINDOWS")), "windows");
        assert_eq!(default_backend(Some("macos")), "macos");
        assert_eq!(default_backend(Some("MACOS")), "macos");
        assert_eq!(default_backend(Some("x11")), "x11");
        #[cfg(windows)]
        assert_eq!(default_backend(None), "windows");
        #[cfg(target_os = "macos")]
        assert_eq!(default_backend(None), "macos");
        #[cfg(not(any(windows, target_os = "macos")))]
        assert_eq!(default_backend(None), "x11");
        // A set-but-unrecognized value falls to the host default — the same backend an unset
        // var resolves to — not a hardcoded x11 that would surprise a mac/windows host.
        assert_eq!(default_backend(Some("nonsense")), default_backend(None));
    }

    #[test]
    fn backend_env_unrecognized_flags_only_set_but_unknown() {
        use super::backend_env_unrecognized as unrec;
        // Unset is the legitimate "host default" case — not a warning.
        assert!(!unrec(None));
        // Every recognized name (either case) is accepted silently.
        for b in super::BACKENDS {
            assert!(!unrec(Some(b)), "lower {b}");
            assert!(!unrec(Some(&b.to_uppercase())), "upper {b}");
        }
        // A typo or a backend name from a newer glass is flagged, as is an empty value.
        assert!(unrec(Some("andriod")));
        assert!(unrec(Some("vnc")));
        assert!(unrec(Some("")));
        // No trimming: a stray space/newline (env-file or copy-paste) is unrecognized, so it
        // warns + host-defaults rather than being silently accepted. Pins the no-trim contract.
        assert!(unrec(Some("wayland ")));
        assert!(unrec(Some(" x11")));
    }

    #[test]
    fn host_default_backend_is_itself_a_recognized_backend() {
        // `default_backend`'s fallback must be a real BACKENDS entry, or the resolver could
        // hand `make_platform`/`capabilities_for` a name they'd reject.
        assert!(super::BACKENDS.contains(&super::host_default_backend()));
    }

    #[test]
    fn backends_list_is_the_source_of_truth_default_resolves_each() {
        // BACKENDS is the single list of accepted backend names.
        assert_eq!(
            super::BACKENDS,
            &["x11", "wayland", "windows", "macos", "android", "ios"]
        );
        // default_backend must resolve every listed name (either case) to itself, so the
        // resolver can never disagree with the list.
        for b in super::BACKENDS {
            assert_eq!(super::default_backend(Some(b)), *b, "lower {b}");
            assert_eq!(
                super::default_backend(Some(&b.to_uppercase())),
                *b,
                "upper {b}"
            );
        }
    }
}

#[cfg(any(windows, target_os = "macos", all(test, unix)))]
mod backend_worker;
#[cfg(target_os = "macos")]
pub mod macos_worker;
#[cfg(target_os = "macos")]
pub mod native_backend;
#[cfg(target_os = "macos")]
mod permission_journal;
#[cfg(any(windows, target_os = "macos", all(test, unix)))]
mod remote_backend;
#[cfg(any(windows, test))]
pub mod windows_environment;
#[cfg(target_os = "macos")]
mod workspace_permissions;

#[cfg(any(target_os = "macos", all(test, unix)))]
mod account_uid;
#[cfg(any(target_os = "macos", test))]
mod launchd;
#[cfg(any(target_os = "macos", test))]
mod macos_account;
#[cfg(target_os = "macos")]
pub mod macos_environment;
#[cfg(any(target_os = "macos", test))]
mod macos_setup;
