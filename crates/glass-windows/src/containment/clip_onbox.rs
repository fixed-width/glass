//! On-box deterministic validation of the private-clipboard hook. `#[ignore]`d — it needs
//! Sandboxie running, the built `glass_clip_shim_windows.dll` (path in `GLASS_CLIP_SHIM_DLL`), and the built
//! `clipprobe` example. Run in the logged-in user's interactive Windows session. From SSH,
//! use a scheduled task with an interactive logon, as in `tools/windows-validation/run-onbox.ps1`;
//! direct execution in SSH session 0 can produce no boxed probe output. In the interactive session:
//! ```text
//!   set GLASS_CLIP_SHIM_DLL=C:\Users\<user>\glass\target\release\glass_clip_shim_windows.dll
//!   cargo test -p glass-windows --release private_clipboard_isolation -- --ignored --nocapture
//! ```

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use glass_core::logbuf::Stream;
use glass_core::{AppSpec, SandboxLevel};

use super::sandboxie::{Sandboxie, available, sandboxie_dir};

/// Cargo profile directory holding `examples/` for the test executable.
fn profile_dir() -> PathBuf {
    let exe = std::env::current_exe().expect("current_exe");
    let exe_dir = exe.parent().expect("test executable directory");
    // Cargo 1.100 puts unit test executables under <profile>/build/<crate>/<hash>/out.
    if let Some(build_dir) = exe_dir.ancestors().nth(3)
        && build_dir.ends_with("build")
        && exe_dir.ends_with("out")
    {
        return build_dir.parent().expect("profile dir").to_path_buf();
    }
    exe_dir.parent().expect("profile dir").to_path_buf()
}

/// Poll `sink` until a line contains `needle`, or `timeout` elapses.
fn wait_for_log(
    sink: &Arc<Mutex<Vec<(Stream, String)>>>,
    needle: &str,
    timeout: Duration,
) -> Option<String> {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if let Ok(g) = sink.lock()
            && let Some((_, line)) = g.iter().find(|(_, l)| l.contains(needle))
        {
            return Some(line.clone());
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    None
}

#[test]
#[ignore = "on-box: needs Sandboxie + GLASS_CLIP_SHIM_DLL + the clipprobe example"]
fn private_clipboard_isolation() {
    let dir = sandboxie_dir();
    assert!(available(&dir), "Sandboxie not available at {dir}");

    let probe = profile_dir().join("examples").join("clipprobe.exe");
    assert!(
        probe.exists(),
        "build the probe first: cargo build -p glass-clip-shim-windows --release --example clipprobe (looked at {})",
        probe.display()
    );
    let dll = super::config::shim_dll_env(&|k| std::env::var(k).ok())
        .expect("set GLASS_CLIP_SHIM_DLL to the built glass_clip_shim_windows.dll");
    assert!(
        PathBuf::from(&dll).exists(),
        "GLASS_CLIP_SHIM_DLL points at a missing file: {dll}"
    );

    // A sentinel on the AMBIENT (real) clipboard of this session's window station — the boxed
    // probe must never disturb it.
    let sentinel = format!("SENTINEL-{}", std::process::id());
    crate::clipboard::set(&sentinel).expect("set ambient clipboard");

    let sb = Sandboxie::new(
        dir.clone(),
        format!("glass_cliptest_{}", std::process::id()),
    );
    sb.configure(SandboxLevel::Default).expect("configure box");

    let spec = AppSpec {
        build: None,
        run: vec![
            probe.to_string_lossy().into_owned(),
            "roundtrip".into(),
            "FROM-BOX".into(),
        ],
        cwd: None,
        env: vec![],
        window_hint: None,
        timeout_ms: 15000,
        sandbox: SandboxLevel::Default,
        a11y: false,
    };
    let sink: Arc<Mutex<Vec<(Stream, String)>>> = Arc::new(Mutex::new(Vec::new()));
    let app = sb.launch(&spec, sink.clone()).expect("launch boxed probe");

    // The probe writes then reads CF_UNICODETEXT. The box also carries OpenClipboard=n, so the ONLY
    // way the probe can read back what it wrote is via the injected hook → a correct READBACK proves
    // interception, not the real clipboard.
    let line = wait_for_log(&sink, "READBACK=", Duration::from_secs(20));
    // Diagnostic: dump everything the boxed process emitted (stdout+stderr), so a missing READBACK
    // tells us whether the probe failed (FAIL: ...), ran silently, or didn't run at all.
    {
        let g = sink.lock().unwrap();
        eprintln!("--- boxed log sink: {} line(s) ---", g.len());
        for (s, l) in g.iter() {
            eprintln!("[{s:?}] {l}");
        }
        eprintln!("--- end sink ---");
    }
    let store = app.private_clipboard();
    let ambient_after = crate::clipboard::get().unwrap_or_default();
    eprintln!(
        "DIAG host_store={:?} ambient_after={:?} sentinel={:?}",
        store.as_ref().map(|s| s.get_text()),
        ambient_after,
        sentinel
    );
    app.kill();

    let line =
        line.expect("probe produced no READBACK= line (hook not intercepting? check the log sink)");
    assert!(
        line.contains("READBACK=FROM-BOX"),
        "boxed read-back mismatch: {line:?}"
    );

    let store =
        store.expect("Layer 2 inactive — GLASS_CLIP_SHIM_DLL not resolved / pipe server failed");
    assert_eq!(
        store.get_text().as_deref(),
        Some("FROM-BOX"),
        "host store did not see the boxed write"
    );

    assert_eq!(
        ambient_after, sentinel,
        "AMBIENT CLIPBOARD WAS TOUCHED — isolation breach"
    );
    println!(
        "PASS: boxed clipboard roundtrip served by the private store; ambient clipboard untouched"
    );
}

#[test]
#[ignore = "on-box: needs Sandboxie + GLASS_CLIP_SHIM_DLL + the clipprobe example"]
fn private_clipboard_multiformat() {
    let dir = sandboxie_dir();
    assert!(available(&dir), "Sandboxie not available at {dir}");

    let probe = profile_dir().join("examples").join("clipprobe.exe");
    assert!(
        probe.exists(),
        "build the probe first: cargo build -p glass-clip-shim-windows --release --example clipprobe (looked at {})",
        probe.display()
    );
    let dll = super::config::shim_dll_env(&|k| std::env::var(k).ok())
        .expect("set GLASS_CLIP_SHIM_DLL to the built glass_clip_shim_windows.dll");
    assert!(
        PathBuf::from(&dll).exists(),
        "GLASS_CLIP_SHIM_DLL points at a missing file: {dll}"
    );

    let sentinel = format!("SENTINEL-{}", std::process::id());
    crate::clipboard::set(&sentinel).expect("set ambient clipboard");

    let sb = Sandboxie::new(
        dir.clone(),
        format!("glass_clipmulti_{}", std::process::id()),
    );
    sb.configure(SandboxLevel::Default).expect("configure box");

    let spec = AppSpec {
        build: None,
        run: vec![
            probe.to_string_lossy().into_owned(),
            "roundtrip-multi".into(),
        ],
        cwd: None,
        env: vec![],
        window_hint: None,
        timeout_ms: 15000,
        sandbox: SandboxLevel::Default,
        a11y: false,
    };
    let sink: Arc<Mutex<Vec<(Stream, String)>>> = Arc::new(Mutex::new(Vec::new()));
    let app = sb.launch(&spec, sink.clone()).expect("launch boxed probe");

    // The probe writes text + HTML (named) + DIB in one session, then reads each back plus a
    // synthesized CF_BITMAP, ending with `PROBE-MULTI-DONE`. Boxed (OpenClipboard=n), every
    // READBACK is served by the hook from the private store.
    let done = wait_for_log(&sink, "PROBE-MULTI-DONE", Duration::from_secs(20));
    let lines: Vec<String> = sink
        .lock()
        .unwrap()
        .iter()
        .map(|(_, l)| l.clone())
        .collect();
    eprintln!("--- boxed log sink: {} line(s) ---", lines.len());
    for l in &lines {
        eprintln!("  {l}");
    }
    eprintln!("--- end sink ---");

    let store = app.private_clipboard();
    let ambient_after = crate::clipboard::get().unwrap_or_default();
    eprintln!(
        "DIAG host_store_text={:?} keys={:?} ambient_after={:?} sentinel={:?}",
        store.as_ref().map(|s| s.get_text()),
        store.as_ref().map(|s| s.list()),
        ambient_after,
        sentinel
    );
    app.kill();

    done.expect("probe produced no PROBE-MULTI-DONE line (hook not intercepting? check the sink)");

    let readback = |prefix: &str| -> String {
        lines
            .iter()
            .find_map(|l| l.strip_prefix(prefix).map(str::to_string))
            .unwrap_or_default()
    };
    assert_eq!(
        readback("READBACK-TEXT="),
        "FROM-BOX-MULTI",
        "text round-trip"
    );
    assert_eq!(
        readback("READBACK-HTML="),
        "<b>hi</b>",
        "HTML (named format) round-trip by name"
    );
    let dib_len: usize = readback("READBACK-DIB-LEN=").parse().unwrap_or(0);
    assert!(dib_len >= 56, "DIB round-trip too short: {dib_len}");
    assert_eq!(
        readback("READBACK-BMP="),
        "OK",
        "CF_BITMAP GDI-synthesized from the stored DIB"
    );

    let store =
        store.expect("Layer 2 inactive — GLASS_CLIP_SHIM_DLL not resolved / pipe server failed");
    assert_eq!(
        store.get_text().as_deref(),
        Some("FROM-BOX-MULTI"),
        "host store text"
    );
    let keys = store.list();
    assert!(
        keys.contains(&glass_clip_shim_windows::proto::FormatKey::Named(
            "HTML Format".into()
        )),
        "host store missing HTML Format: {keys:?}"
    );
    assert!(
        keys.contains(&glass_clip_shim_windows::proto::FormatKey::Standard(8)),
        "host store missing CF_DIB: {keys:?}"
    );
    assert!(
        keys.contains(&glass_clip_shim_windows::proto::FormatKey::Standard(13)),
        "host store missing CF_UNICODETEXT: {keys:?}"
    );

    assert_eq!(
        ambient_after, sentinel,
        "AMBIENT CLIPBOARD WAS TOUCHED — isolation breach"
    );
    println!(
        "PASS: boxed multi-format (text + HTML + DIB + synthesized CF_BITMAP) served by the private store; ambient untouched"
    );
}

#[test]
#[ignore = "on-box: needs Sandboxie + GLASS_CLIP_SHIM_DLL + the clipprobe example"]
fn private_clipboard_ole() {
    let dir = sandboxie_dir();
    assert!(available(&dir), "Sandboxie not available at {dir}");

    let probe = profile_dir().join("examples").join("clipprobe.exe");
    assert!(
        probe.exists(),
        "build the probe first: cargo build -p glass-clip-shim-windows --release --example clipprobe (looked at {})",
        probe.display()
    );
    let dll = super::config::shim_dll_env(&|k| std::env::var(k).ok())
        .expect("set GLASS_CLIP_SHIM_DLL to the built glass_clip_shim_windows.dll");
    assert!(
        PathBuf::from(&dll).exists(),
        "GLASS_CLIP_SHIM_DLL points at a missing file: {dll}"
    );

    let sentinel = format!("SENTINEL-{}", std::process::id());
    crate::clipboard::set(&sentinel).expect("set ambient clipboard");

    let sb = Sandboxie::new(dir.clone(), format!("glass_clipole_{}", std::process::id()));
    sb.configure(SandboxLevel::Default).expect("configure box");

    let spec = AppSpec {
        build: None,
        run: vec![probe.to_string_lossy().into_owned(), "roundtrip-ole".into()],
        cwd: None,
        env: vec![],
        window_hint: None,
        timeout_ms: 15000,
        sandbox: SandboxLevel::Default,
        a11y: false,
    };
    let sink: Arc<Mutex<Vec<(Stream, String)>>> = Arc::new(Mutex::new(Vec::new()));
    let app = sb.launch(&spec, sink.clone()).expect("launch boxed probe");

    // The probe pushes a source IDataObject (text + named HTML) via OleSetClipboard, then reads it
    // back via OleGetClipboard (glass's proxy) AND via raw user32 GetClipboardData (cross-surface
    // coherence), ending with `PROBE-OLE-DONE`. Boxed (OpenClipboard=n), every readback is served by
    // the hook from the private store.
    let done = wait_for_log(&sink, "PROBE-OLE-DONE", Duration::from_secs(20));
    let lines: Vec<String> = sink
        .lock()
        .unwrap()
        .iter()
        .map(|(_, l)| l.clone())
        .collect();
    eprintln!("--- boxed log sink: {} line(s) ---", lines.len());
    for l in &lines {
        eprintln!("  {l}");
    }
    eprintln!("--- end sink ---");

    let store = app.private_clipboard();
    let ambient_after = crate::clipboard::get().unwrap_or_default();
    eprintln!(
        "DIAG host_store_text={:?} keys={:?} ambient_after={:?} sentinel={:?}",
        store.as_ref().map(|s| s.get_text()),
        store.as_ref().map(|s| s.list()),
        ambient_after,
        sentinel
    );
    app.kill();

    done.expect(
        "probe produced no PROBE-OLE-DONE line (OLE detour not intercepting? check the sink)",
    );

    let readback = |prefix: &str| -> String {
        lines
            .iter()
            .find_map(|l| l.strip_prefix(prefix).map(str::to_string))
            .unwrap_or_default()
    };
    assert_eq!(
        readback("OLE-TEXT="),
        "OLE-FROM-BOX",
        "OLE text round-trip (OleGet → proxy)"
    );
    assert_eq!(
        readback("OLE-HTML="),
        "<i>ole</i>",
        "OLE HTML (named format) round-trip by name"
    );
    assert_eq!(
        readback("U32-TEXT="),
        "OLE-FROM-BOX",
        "cross-surface coherence — OLE copy visible to user32 GetClipboardData"
    );

    let store =
        store.expect("Layer 2 inactive — GLASS_CLIP_SHIM_DLL not resolved / pipe server failed");
    assert_eq!(
        store.get_text().as_deref(),
        Some("OLE-FROM-BOX"),
        "host store text"
    );
    let keys = store.list();
    assert!(
        keys.contains(&glass_clip_shim_windows::proto::FormatKey::Named(
            "HTML Format".into()
        )),
        "host store missing HTML Format: {keys:?}"
    );
    assert!(
        keys.contains(&glass_clip_shim_windows::proto::FormatKey::Standard(13)),
        "host store missing CF_UNICODETEXT: {keys:?}"
    );

    assert_eq!(
        ambient_after, sentinel,
        "AMBIENT CLIPBOARD WAS TOUCHED — isolation breach"
    );
    println!(
        "PASS: boxed OLE copy served by the private store + visible to user32 (coherence); ambient untouched"
    );
}

#[test]
#[ignore = "on-box: needs Sandboxie + GLASS_CLIP_SHIM_DLL + the clipprobe example"]
fn private_clipboard_hdrop() {
    let dir = sandboxie_dir();
    assert!(available(&dir), "Sandboxie not available at {dir}");

    let probe = profile_dir().join("examples").join("clipprobe.exe");
    assert!(
        probe.exists(),
        "build the probe first: cargo build -p glass-clip-shim-windows --release --example clipprobe (looked at {})",
        probe.display()
    );
    let dll = super::config::shim_dll_env(&|k| std::env::var(k).ok())
        .expect("set GLASS_CLIP_SHIM_DLL to the built glass_clip_shim_windows.dll");
    assert!(
        PathBuf::from(&dll).exists(),
        "GLASS_CLIP_SHIM_DLL points at a missing file: {dll}"
    );

    let sentinel = format!("SENTINEL-{}", std::process::id());
    crate::clipboard::set(&sentinel).expect("set ambient clipboard");

    let sb = Sandboxie::new(
        dir.clone(),
        format!("glass_cliphdrop_{}", std::process::id()),
    );
    sb.configure(SandboxLevel::Default).expect("configure box");

    let spec = AppSpec {
        build: None,
        run: vec![
            probe.to_string_lossy().into_owned(),
            "roundtrip-hdrop".into(),
        ],
        cwd: None,
        env: vec![],
        window_hint: None,
        timeout_ms: 15000,
        sandbox: SandboxLevel::Default,
        a11y: false,
    };
    let sink: Arc<Mutex<Vec<(Stream, String)>>> = Arc::new(Mutex::new(Vec::new()));
    let app = sb.launch(&spec, sink.clone()).expect("launch boxed probe");

    // The probe writes a synthetic CF_HDROP blob then reads it back via both user32 and OLE,
    // ending with `PROBE-HDROP-DONE`. Boxed (OpenClipboard=n), every readback is served by the
    // hook from the private store. CF_HDROP (id 15) passes through the generic byte path — this
    // test proves the store stores and serves arbitrary binary clipboard formats correctly.
    let done = wait_for_log(&sink, "PROBE-HDROP-DONE", Duration::from_secs(20));
    let lines: Vec<String> = sink
        .lock()
        .unwrap()
        .iter()
        .map(|(_, l)| l.clone())
        .collect();
    eprintln!("--- boxed log sink: {} line(s) ---", lines.len());
    for l in &lines {
        eprintln!("  {l}");
    }
    eprintln!("--- end sink ---");

    let store = app.private_clipboard();
    let ambient_after = crate::clipboard::get().unwrap_or_default();
    eprintln!(
        "DIAG host_store_keys={:?} ambient_after={:?} sentinel={:?}",
        store.as_ref().map(|s| s.list()),
        ambient_after,
        sentinel
    );
    app.kill();

    done.expect("probe produced no PROBE-HDROP-DONE line (hook not intercepting? check the sink)");

    let readback = |prefix: &str| -> String {
        lines
            .iter()
            .find_map(|l| l.strip_prefix(prefix).map(str::to_string))
            .unwrap_or_default()
    };
    assert_eq!(
        readback("HDROP-U32-OK="),
        "true",
        "user32 CF_HDROP byte round-trip"
    );
    assert_eq!(
        readback("HDROP-OLE-OK="),
        "true",
        "OLE CF_HDROP byte round-trip"
    );

    let store =
        store.expect("Layer 2 inactive — GLASS_CLIP_SHIM_DLL not resolved / pipe server failed");
    let keys = store.list();
    assert!(
        keys.contains(&glass_clip_shim_windows::proto::FormatKey::Standard(15)),
        "host store missing CF_HDROP (id 15): {keys:?}"
    );

    assert_eq!(
        ambient_after, sentinel,
        "AMBIENT CLIPBOARD WAS TOUCHED — isolation breach"
    );
    println!("PASS: boxed CF_HDROP real-file copy round-trips on both surfaces; ambient untouched");
}
