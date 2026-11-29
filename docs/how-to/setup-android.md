# Set up Glass for Android

The Android backend drives a native Android app in an AVD emulator over `adb`. It is
**host-OS-agnostic** — it shells out to `adb`, so it runs from a Linux, Windows, or macOS host — and
the emulator VM *is* the sandbox, so there is no separate containment step. This guide is the same for
every host; the few host-specific differences (the `adb` path, the SDK location) are called out
inline.

Select the backend per launch with `glass_start`'s `backend: "android"`, or make it the default with
`GLASS_BACKEND=android`.

## Supported Android versions

Glass is developed and tested against **Android 14 (API 34)** — use an `android-34` Google APIs image
when in doubt. The `adb` backend (capture, input, windows, logs) assumes no particular version and
runs on older releases too. The optional companions (below) declare an Android 7.0 (API 24) `minSdk`
floor, but API 34 is what's exercised. The agent reaches non-public framework internals by reflection,
with a fallback for the one that moved at API 34 (input injection), so newer releases should keep
working; wide cross-API testing isn't done.

## Install the Android SDK tools

You need `adb` and `emulator` from the Android SDK — via Android Studio (its SDK manager installs
`platform-tools` and `emulator`) or the command-line tools:

```bash
sdkmanager "platforms;android-34" "platform-tools" "emulator"
```

Point Glass at `adb` with `GLASS_ADB`, or put it on `PATH`:

```bash
export GLASS_ADB=~/android-sdk/platform-tools/adb          # Linux/macOS
```

> On **Windows**, use the full path to `adb.exe`, e.g.
> `$env:GLASS_ADB = "$env:LOCALAPPDATA\Android\Sdk\platform-tools\adb.exe"`.

Set `ANDROID_SDK_ROOT` (or `ANDROID_HOME`) so Glass can find the `emulator` alongside `adb`:

```bash
export ANDROID_SDK_ROOT=~/android-sdk                       # Windows: %LOCALAPPDATA%\Android\Sdk
```

## Create an AVD

If you don't have an emulator image yet, install a system image and create one (named `glass` here,
which `GLASS_AVD=glass` then selects). These commands use an x86-64 host image; on Apple Silicon,
choose an `arm64-v8a` image in the SDK Manager instead:

```bash
sdkmanager "system-images;android-34;google_apis;x86_64"
avdmanager create avd -n glass -k "system-images;android-34;google_apis;x86_64" --device pixel_6
```

> If `emulator -list-avds` doesn't list an AVD you just created, `avdmanager` and `emulator`
> disagree on where AVDs live on your system (e.g. an XDG `~/.config/.android/avd` vs. legacy
> `~/.android/avd` split) — set `ANDROID_AVD_HOME` to one directory so both agree.

## Managed AVD (attach-or-boot)

Like Android Studio, Glass prefers to attach: if an emulator is already online it uses it
(`GLASS_ANDROID_SERIAL` picks one when several are running). If none is running, Glass boots a
**headless** AVD itself and stops it on server shutdown — choose it with `GLASS_AVD` (needed only when you
have more than one AVD). Force attach-only with `GLASS_ANDROID_LIFECYCLE=attach`.

`glass_stop` force-stops the app and retains the emulator for another launch through that server.

The `emulator` binary resolves from `GLASS_EMULATOR` / `ANDROID_SDK_ROOT` / `ANDROID_HOME`; pass extra
boot flags via `GLASS_EMULATOR_ARGS`; keep a Glass-booted emulator alive past shutdown with
`GLASS_EMULATOR_KEEP`. (All variables: [reference/environment.md](../reference/environment.md#android).)

## Optional companions: clipboard, high-fidelity input, and a Compose-rich a11y tree

Two small optional companions — both from the one Apache-2.0
[glass-android-agent](https://github.com/fixed-width/glass-android-agent) repo — sharpen the Android
backend. Glass pushes, launches, installs, and tears them down for you once the files are in place;
without them it falls back to the plain-`adb` paths.

**The easy way to install both:** download `glass-agent.jar` and `glass-a11y.apk` from the agent repo's
[Releases](https://github.com/fixed-width/glass-android-agent/releases) and drop them in the **same
directory as your `glass-mcp` binary**. Glass finds them there automatically on start — no environment
variables, no build step. Run `GLASS_BACKEND=android glass-mcp doctor` (below) to confirm they're picked
up.

> On macOS, if you launch the notarized **GlassMcp.app**, put the two files in Glass's data dir
> (`~/Library/Application Support/glass`) instead — adding files inside the signed `.app` bundle breaks
> its signature.

### Agent — clipboard + high-fidelity input

Over plain `adb`, Glass types with `input text`/`keyevent` and can't reach the system clipboard. The
agent closes both gaps: it runs on the device as a shell-uid `app_process` server and gives Glass real
`MotionEvent`/`KeyEvent` injection (faithful Unicode and multi-touch `gesture` actions in `glass_do`) and
clipboard get/set. Without `glass-agent.jar`, Glass uses the `adb` input path and `glass_clipboard_*`
report unsupported. Set `GLASS_ANDROID_AGENT=off` to force the `adb` paths even when the jar is present.

### A11y service — Compose-rich tree + high-fidelity `set_value`

`glass_a11y_snapshot` works over plain `adb` via `uiautomator`, but `uiautomator` tends to flatten
Jetpack Compose UIs, and the `set_value` action falls back to keystroke simulation. The on-device
**AccessibilityService** reads the live `AccessibilityNodeInfo` tree (so Compose semantics come through)
and sets editable fields via the real `ACTION_SET_TEXT`; Glass enables it and restores the device's
prior accessibility state on teardown. Without `glass-a11y.apk`, Glass uses the `uiautomator` reader.
Set `GLASS_ANDROID_A11Y=off` to force `uiautomator` even when the APK is present.

The service must advertise accessibility node schema 2. Older APKs do not publish focus,
visibility, focusability, or password state, so Glass rejects them before requesting a tree and
prints that it selected `uiautomator`. Until the APK is upgraded, Compose-rich snapshots, native
accessibility focus, and `ACTION_SET_TEXT` are unavailable; pointer focus and keystroke-based value
entry continue through the fallback reader.

A click or `set_value` through this reader tolerates a control that moved. A screen whose open
transition is playing reports its content at an offset that decays over about half a second, so
Glass can read the element tens of pixels from where your snapshot had it; where its role, name,
value and size all still match, it acts on it where it now is. Where two elements in the tree match
on all four, it refuses and names both positions rather than guess between them — as it does for an
element that was resized, renamed, now holds different data, or is gone.

The service also backs `click_element` in `glass_do`, which actuates through Android's `ACTION_CLICK`
instead of tapping the element's centre. That reaches a control scrolled far below the fold or
covered by something else, and it makes two outcomes honest that a tap cannot:

- Clicking a **disabled** control is an error, not a tap that silently does nothing.
- A **checkbox or switch** is only reported clicked once its state is read back changed; a radio
  button or tab that was already selected counts as clicked, since re-selecting it is a no-op.

Where a control's label is a separate element from the control itself — the usual Jetpack Compose
shape — the action fires on the enclosing control that handles the tap, and the result names it in
`actuated_id`. Without `glass-a11y.apk` (or with `GLASS_ANDROID_A11Y=off`) clicks stay coordinate
taps via the `uiautomator` reader.

### Other locations, and building from source

Glass auto-discovers `glass-agent.jar` / `glass-a11y.apk` next to the `glass-mcp` binary or in its data
dir (`~/.local/share/glass` on Linux, `~/Library/Application Support/glass` on macOS, `%APPDATA%\glass`
on Windows). To keep them anywhere else, point `GLASS_ANDROID_AGENT_JAR` / `GLASS_ANDROID_A11Y_APK` at an
absolute path — an explicit path wins over auto-discovery. To build instead of download, in the agent
repo: `./gradlew dex` produces the jar and `./gradlew :a11y:assembleDebug` the APK.

## Check the setup

```bash
GLASS_BACKEND=android glass-mcp doctor
# or with --deep to actually launch + ping the agent:
GLASS_BACKEND=android glass-mcp doctor --deep
```

Reports `adb`, the emulator + AVDs, the online/attachable device, and the agent + a11y-service status.
Then [connect your agent](connect-an-agent.md).

## Running the device suites

Contributors can run the Android tests against an emulator. They are `#[ignore]`d in the ordinary
workspace test run. Two scripts run them the same way CI does:

```bash
# Against an already-booted emulator. Needs the jar + APKs from the sections above.
GLASS_ADB=$HOME/android-sdk/platform-tools/adb \
  GLASS_ANDROID_AGENT_JAR=/path/to/glass-agent.jar \
  GLASS_ANDROID_A11Y_APK=/path/to/glass-a11y.apk \
  GLASS_ANDROID_FIXTURE_APK=/path/to/fixture-compose-debug.apk \
  ./scripts/test-android.sh

# With NO emulator running — this one is about Glass booting its own.
ANDROID_SDK_ROOT=$HOME/android-sdk GLASS_AVD=glass ./scripts/test-android-lifecycle.sh
```

No test is skipped, so all three artifacts are required. `GLASS_ANDROID_FIXTURE_APK` is read by
`native_invoke_actuates_the_fixture` and by the session-level click leg in
`crates/glass-mcp/tests/android_session_loop.rs`; both fail loudly without it.

That leg is the reason `./scripts/test-android.sh` runs `cargo test` twice. It lives in
`glass-mcp` because that crate owns the backend factory choosing a session's accessibility
reader, and it is the only test that can see a session fall back to pointer taps.

The role-histogram probes in `crates/glass-android/tests/role_probe.rs` are deliberately not in
either script; they print evidence for a human rather than asserting, and take
`GLASS_A11Y_PROBE_APPS`. Run them by hand when mapping new widget classes.
