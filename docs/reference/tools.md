<!-- KEEP IN SYNC with the MCP tool definitions in `crates/glass-mcp` (and the platform matrix in
     reference/platforms.md) whenever a tool or parameter changes. -->

# Tool reference

Every tool Glass exposes to an agent over MCP. Tools are grouped by purpose; within a group each
entry gives the tool's parameters, what it returns, and any platform limits.

For the concepts behind these tools — the build→see→interact→debug loop and why the observe tools
return text — see [explanation/the-loop.md](../explanation/the-loop.md). For which tools each OS
supports, see [reference/platforms.md](platforms.md).

Jump to [profiles](#tool-profiles), [result format](#result-envelope),
[launch/stop](#session-lifecycle), [screenshots and diffs](#capture--visual-comparison),
[waits](#settling--waiting), [input](#input), [batches](#glass_do), [windows](#windows),
[accessibility](#accessibility-semantic-addressing), [selector actions](#selector-action-contract),
[clipboard](#clipboard), [logs and diagnostics](#logs--diagnostics), or [video](#workflow-evidence).

## Tool profiles

Starting in Glass 2.0, the default **lean** profile exposes 18 tools over stdio and HTTP. Select the
**full** profile with `--tool-profile full` to expose all 33 tools below. Add that flag to existing
server commands if your workflows rely on standalone tools from Glass 1.x.

Lean keeps lifecycle, discovery, observation, diagnostics, windows and clipboard. It uses
`glass_do` for individual actions as well as known sequences, omitting these standalone tools:
`glass_click`, `glass_move`, `glass_drag`, `glass_scroll`, `glass_type`, `glass_key`,
`glass_click_element`, `glass_set_value`, `glass_wait_for_element`, `glass_scroll_to_element`, and
`glass_wait_stable`, `glass_gesture`, `glass_a11y_marks`, `glass_wait_for_log`, and the experimental
`glass_a11y_snapshot_diff`. Gestures use the `gesture` action; numbered screenshots use
`glass_screenshot` with `annotations:"accessibility"`; log waits use `glass_logs` with `wait:{}`.
All other tools in this reference are included. For example, press Return with:

```json
{"actions":[{"action":"key","chord":"Return"}]}
```

The action uses the existing `glass_do` contract. Batched element waits and scroll-to-element
operations fail the sequence when unmatched; standalone predicates return `matched:false` softly.
A `settle` action can complete with `settled:false`; the overall sequence deadline still fails
the sequence. Inspect step outcomes before recovery and never replay completed or possibly
dispatched mutations blindly. Choose full for standalone soft predicates or background-window
`glass_wait_stable`, which the batch settle action does not provide.

An omitted tool is absent from `tools/list` and rejected by `tools/call`. Restart the server to
change profiles; changing the app or backend does not change the inventory. Shared tools have the
same schemas, annotations, handlers and results in both profiles. Capability reports identify the
profile separately from backend support.

`glass-mcp tools --json` prints the lean definitions and initialization instructions without starting
a session. Use `glass-mcp --tool-profile full tools --json` to inspect the full profile.
`tools_json_bytes` measures the compact UTF-8 tools array. `instructions_bytes` measures
initialization guidance. `total_bytes` is their sum.
These measure serialized context size, not model tokens or billing. Both inventories and instructions
have separate regression budgets; no safety guidance is removed automatically to fit them.

## Workflow evidence

### `glass_record`

Record a named workflow on the active backend. Requires operator `--record-dir` and an active
application. Available in both profiles; capture runs independently of input and observation calls.

- `op` (string) — `start`, `status`, `stop`, `buffer_start`, `mark`, `save`, or `buffer_stop`.
- `name` (string) — required for start/mark; forbidden for other operations.
- `max_duration_ms` (integer) — start only, default 30000, range 1000 through 60000.
- `outcome` (string) — required for stop/mark: `success`, `failure`, or `cancelled`.
- `keep` (boolean) — stop/mark retention defaults true for failure/cancellation and false for success; buffer_stop defaults true for pending marked evidence.
- `history_ms` (integer) — buffer_start only; default 10000, range 1000 through 30000.
- `tail_ms` (integer) — mark only; default 2000, range 0 through 5000.

For rolling history, mark requires name and outcome, with optional keep. buffer_start accepts only
history_ms; save accepts only op; buffer_stop accepts optional keep and saves pending marked evidence
by default. Status reports `buffer_supported` and `buffer`. Desktop backends support buffering;
mobile backends support scoped clips. Kept overlapping marks merge before save, with at most 32
marks and a 60-second/8-MiB movie. Unmarked history is discarded. Scoped and rolling captures are
exclusive. See the workflow guide for bounds, keyframe boundaries and lifecycle behavior.

Start returns its ID, backend, scope and progress after video data appears. Status returns enabled,
session supported, outstanding active and previous last recording. Stop finalizes and returns the
resulting disposition. Status accepts no fields besides op.

Names are nonblank, at most 120 UTF-8 bytes, without control characters. The default duration is
30 seconds, range 1–60 seconds; each clip is limited to 8 MiB. A limit stops recording and awaits
disposition. Another start is rejected while a clip is outstanding.

Retained `artifact` metadata gives a `glass-recording://` URI, a server-local `path` with
`path_scope:"server"`, MIME type, bytes and SHA-256. `resources/read` returns the untrusted movie
as a binary blob. Desktop and Android use MP4/H.264 and Simulator QuickTime/H.264. Scope and timing are described in the workflow guide.
Ordinary trace recording remains separate. See [Record a workflow video](../how-to/record-workflow-video.md).


## Conventions

- **Input and capture coordinates are window-relative.** `(0,0)` is the active window's top-left;
  Glass maps them internally. `glass_window` with `op:"move"` instead accepts a screen position.
- **Text vs image results.** Capture tools return a lossless WebP image. The observe tools
  (`glass_diff`, the `glass_wait_for_*` family, `glass_wait_stable` with `include_image:false`)
  return **text only**, so routine checks between screenshots cost no vision tokens.
- **Element ids** from `glass_a11y_snapshot` / `glass_a11y_marks`, and **window ids** from
  `glass_list_windows`, are valid only within the latest snapshot/listing — re-read rather than
  caching them. (Wire types for both are in [Type conventions](#type-conventions) below.)
- **No silent fallbacks.** A failed capture or input returns a structured error, never a blank or
  stale frame.
- **Unknown enum values are rejected, not silently coerced.** An out-of-set value for any closed
  choice — `button`, `op`, `condition`, `direction`, `mode`, `stream`, `backend`, `sandbox`, a
  `glass_do` action kind, and so on — comes back as a structured error naming the valid options.

## Result envelope

A successful logical result uses this text envelope (image ordering is described below).
The [bounded-output policy](#bounded-text-output-and-artifacts) can move it into a manifest resource:

`{ "ok": true, "tool": "<tool name>", "result": { ... } }`

Each tool's entry below gives its `result` shape as a "Returns" line.

`result` holds only Glass-computed or Glass-echoed fields — ids, geometry, counts, elapsed times,
matched flags. Bulk text the *target app* controls — the `glass_a11y_snapshot` outline, `glass_logs`
lines, clipboard text, the `glass_list_windows` array (window titles are app-supplied), the
`glass_a11y_marks` legend, and the matched element from `glass_wait_for_element` /
`glass_scroll_to_element` and matched line from `glass_wait_for_log` — never rides inside `result`. It
follows as its own subsequent content block, wrapped in an untrusted marker, so an app that puts an
instruction-shaped string in an element name or a log line can't pass it off as Glass itself
instructing the agent.

A capture tool (`glass_screenshot`, `glass_wait_stable` with an image, `glass_a11y_marks`, and
`glass_diff` / `glass_wait_for_region` when they attach one) emits the image content block *first*,
then the envelope, then a trailing note that the image is untrusted too. Every other tool — including
`glass_do`'s optional `then.screenshot`/`then.diff` image — puts the envelope first, with any sibling
blocks (an image, an app-controlled text block) following it.

A failed call comes back as an MCP **error** result, not this envelope — check for an error before
parsing `result`.

Most input/action tools (`glass_click`, `glass_move`, `glass_drag`, `glass_scroll`, `glass_gesture`,
`glass_type`, `glass_key`, `glass_stop`, `glass_clipboard_set`) return an empty `{}` — `ok:true` in
the envelope is itself the confirmation that the action ran. (`glass_type` can fold an optional
observe into that result via `return` — see its entry.)

### Accessibility subjects

`glass_wait_for_element`, `glass_scroll_to_element` and `glass_find_elements` return a trusted
`subject_mismatch` flag. When true, the backend reported that the observed tree describes a
different app than requested. The untrusted JSON observation includes `subject: {asked, actual}`;
returned IDs address `actual`. Inspect that subject before choosing a dependent action.

The disclosure comes from the same read as the element or search result. It remains present when
there is no element, including a satisfied `disappears` condition or an unmatched result. Wait and
scroll steps inside `glass_do` retain the flag in the step's `result` and the subject in its referenced
`content_blocks`. A false flag means no mismatch was reported; it does not verify agreement, since
some readers cannot identify the subject.

### Bounded text output and artifacts

Every tool response has one fixed ceiling of exactly **8,192 UTF-8 bytes**, summed across every MCP
text content block. This includes the JSON envelope and any `result.output` metadata serialized
inside it. Images, MCP resource-link content objects, annotations, and non-text MCP metadata are
excluded from text-byte accounting. A response at or below the ceiling is byte-compatible with the
original response: its content and order are unchanged, and it receives no new `result.output`
metadata.

For an oversized response, Glass replaces complete logical text blocks with read-only
`glass-artifact://` resource links. The links remain in the original block positions, and MCP
`resources/read` returns the exact omitted text. If the links plus the result envelope cannot fit,
the response instead contains one whole-response manifest link; that resource uses schema
`glass.output-manifest.v1` and records the original block sequence. Artifact resources are not
enumerable and do not support subscriptions.

When the output policy changes a response, the envelope includes `result.output` transport metadata:

| Field | Meaning |
|---|---|
| `mode` | `content_blocks` when individual blocks were externalized, `response_manifest` for one whole-response manifest, or `incomplete` when exact delivery could not be retained |
| `budget_bytes` | The fixed text ceiling, `8192` |
| `original_text_bytes` | UTF-8 bytes across all original text blocks before applying the policy |
| `inline_text_bytes` | UTF-8 bytes across all text blocks in the returned response |
| `complete` | Whether all original output remains available inline or through the linked artifacts |
| `target_access` | The server's guarantee about whether the active target can address the artifact paths: `denied_by_sandbox`, `not_guaranteed_sandbox_off`, `host_filesystem_unreachable`, or `no_active_target` |
| `externalized` | Optional descriptors for the created artifacts, including URI, server-local path, MIME type, byte count, SHA-256 digest, trust label, and original block indices |
| `omitted_content_blocks` | Optional individual indices of original blocks that were not retained |
| `omitted_content_block_ranges` | Optional half-open `start`/`end_exclusive` ranges of original blocks that were not retained |
| `error` | Optional output-delivery failure details, including `retry_safety` and recovery guidance |

`complete` describes **output delivery only**. It does not report whether the tool or action
succeeded; keep it distinct from MCP `isError` and the envelope's `ok`. `complete:false` means some
original output was not retained. Follow `error.retry_safety`: `safe_to_retry_read` allows a
read-only operation to be retried after correcting artifact storage or narrowing the read, while
`do_not_repeat_action` means a mutating action must not be repeated solely to recover its
observation.

Artifacts belong to the current `glass-mcp` process. They survive `glass_start` and `glass_stop`,
but disappear when the server shuts down or restarts. The store retains up to 64 MiB and evicts the
oldest-created unpinned artifacts first; reads do not refresh age, and artifacts pinned by an active
response or read are not evicted while in use. A descriptor's local path is only a convenience on
the server host and is unusable to clients that do not share that filesystem. Every client can read
the `glass-artifact://` URI with MCP `resources/read`.

Artifact text containing target-controlled content remains untrusted and is explicitly labeled with
`untrusted:true`. Trusted Glass-generated artifact text is labeled with `untrusted:false`. Explicit
observation tools and observations requested automatically after an action use this same output
policy.

## Type conventions

Exact wire types for the ids and coordinates used throughout this reference (freshness rules for
ids are in [Conventions](#conventions) above):

- **Element ids** — the `#id` in a `glass_a11y_snapshot` line, and the `id` param of
  `glass_click_element` / `glass_set_value` — are `u32`.
- **Window ids** — `glass_list_windows`' `id`, `glass_select_window`'s `id` param, and every tool's
  `window_id` param — are `u64`, carrying the platform's own window handle.
- **Input coordinates** — `x`/`y` (and `x1,y1,x2,y2`, and gesture `from`/`to`) on
  `glass_click`/`glass_move`/`glass_drag`/`glass_scroll`/`glass_gesture` — are signed `i32`,
  window-relative. The type is signed, but the accepted range is not: a point outside the window,
  negative or past its width/height, is rejected with `CoordOutOfBounds` naming the window size,
  before the backend sees it. For a drag or gesture, *every* endpoint is checked, so a partly
  out-of-range path is refused rather than clipped.
- **Region coordinates** — `region`/`stability_region`/the rects inside `ignore`
  (`x,y,width,height`), wherever a tool accepts one — are unsigned `u32`; they can never be
  negative.
- `glass_logs`' `max_lines` is a `u32`.

## Session lifecycle

### `glass_start`

Build, launch, and locate a native GUI app; returns its window geometry.

- `run` (array of string, **required**) — what to launch, then its arguments. `run[0]` is the
  executable on a desktop backend, an `.app` path or bundle id on `ios`, and a
  `package/.Activity` component — optionally with an `.apk` to install first — on `android`.
  For example: `run: ["/absolute/path/app.apk", "com.example.app/.MainActivity"]`. Android accepts
  relative (`package/.Activity`) and fully qualified (`package/com.example.Activity`) components.
  The APK is optional and is installed with `adb install -r -t`, replacing an existing installation.
  Invalid lengths or malformed components fail with the expected form. `glass_stop` force-stops the
  component package and leaves the APK installed and emulator running. On server shutdown, Glass
  stops emulators it booted unless `GLASS_EMULATOR_KEEP` is set; attached emulators are retained.
  `run[1..]` are the app's own arguments, passed to the launched process; `android` launches an
  activity rather than a command line, so it has nowhere to put them and returns an error naming
  what it could not use rather than ignoring it.
- `build` (string) — shell command run in `cwd` before launching, outside app containment.
- `cwd` (string) — working directory for `build` and `run`; defaults to the server's directory.
- `read_only_inputs` (array of absolute paths, default empty) — Linux X11/Wayland only, with
  containment enabled. Expose exactly these existing files or directories read-only, including
  files outside the workspace. File inputs do not expose sibling files. Paths are canonicalized;
  protected Glass paths are refused. Use the returned canonical path in file choosers.
- `env` (object) — extra environment variables, as `{ "KEY": "VALUE" }` pairs. They configure
  `build` and reach the launched app on the desktop backends and on `ios`; on `android` they
  configure the `build` command on the host only, since an app launched by `am start` is forked
  from zygote and never sees the shell's environment.
- `backend` (string) — `"x11"` or `"wayland"` (Linux), `"windows"` (Windows host), `"macos"` (macOS
  host), `"android"` (an AVD emulator, any host), or `"ios"` (an iOS Simulator, macOS host). Omit for
  the server default (`GLASS_BACKEND`, else `windows` on Windows, `macos` on macOS, else `x11`).
- `sandbox` (string) — `"default"`, `"strict"`, or `"off"`. Omit for the server default
  (`GLASS_SANDBOX`, else `default`). See [explanation/containment.md](../explanation/containment.md).
- `window_hint` (`{ title?, class? }`) — help X11 or Windows locate an app window by title or class,
  including windows handed off to another process. X11 matches `title` exactly and case-sensitively
  against `WM_NAME` and matches `class` exactly against either part of `WM_CLASS`. Windows matches a
  case-insensitive title substring or an exact class.
- `a11y` (boolean, default true) — **Linux only.** Spawn a private AT-SPI bus so the accessibility
  tools work against this app. On by default (the accessibility path is the cheap, low-token way to
  drive a UI); pass `false` to skip the bus for canvas/pixel-only apps, since it spawns extra
  processes. Other backends read accessibility ambiently and ignore this flag.
- `timeout_ms` (integer, default 10000) — window-publication timeout; does not bound the build.
- `accessibility_reader` — iOS Simulator only. Pass `"axbridge"` for WKWebView accessibility
  reads or `"ax"` for the host reader. Omit for the server default. Guest reads enable automation
  mode for the simulator and leave it enabled. [iOS setup](../how-to/setup-ios.md#read-wkwebview-content)

Returns the located window's geometry: `{x, y, width, height}`.
iOS includes `accessibility_reader` when the session has an accessibility connection.
Linux also returns `display: {width, height}` and `filesystem` with the workspace, ephemeral roots,
launch read-only roots and explicit inputs. Host HOME and `/tmp` are hidden except for these binds.
If a chooser reports an existing host file as missing, relaunch with that path in `read_only_inputs`.
Failed launches retain bounded stdout/stderr for `glass_logs`, together with the launch phase,
command, working directory, window hint, timeout and exit code when available.
When discovery times out on a private Xvfb, `glass_start` reports a bounded sample of rejected
candidates and why they were rejected. Retrieve the same report with
`glass_logs {"window_discovery": true}`.
Linux keeps `AT_SPI_BUS_ADDRESS` pinned to the managed accessibility bus through nested D-Bus
wrappers. A wrapper that replaces that variable routes the app elsewhere. A standard nested
session bus can also activate installed desktop services; portal startup may require its own
configuration and can exhaust the launch timeout. `glass_doctor` checks host prerequisites,
while launch logs describe this session's setup.

### `glass_stop`

Stop the running app and end the application session. No parameters. Returns `{}` when video
recording is disabled. With `--record-dir`, returns `{recording: ...}` containing the final
recording status, including any retained interrupted clip.

Mobile devices remain available between app runs. On server shutdown, Glass stops devices it
booted unless the corresponding keep variable is set; attached devices are retained.

The app is asked to close before anything terminates it, so it runs its own shutdown path and
saves whatever it saves on quit. This matters for the *next* run: an app that records whether it
exited cleanly — a Chromium-based browser, say — otherwise opens with a crash-recovery prompt
instead of its normal first screen, so a driven app's first screen changes from run to run.

An app that ignores the request, or blocks on a "save changes?" prompt, is forcibly terminated after
a bounded grace period. Normal forced cleanup is reported on stderr and still returns `{}`.
Unconfirmed cleanup or a backend failure returns an error; inspect it before replacing the session.
On Linux, a stop that leaves observed launch processes running reports their host PIDs. The
application session ends even when this cleanup fails. Wayland keeps its runtime directory and
reports the path; remove that directory only after the remaining processes have exited.

On Windows, a title/class hint can adopt a window owned by a process outside the launched process
set, such as an Explorer folder served by the existing shell. Glass discloses this at launch:
containment and process teardown do not cover that owner. Stop cleans up the launched app and ends
the session, but leaves the external window and process untouched. If that window is still open,
the call returns a backend error describing the partial stop instead of `{}`. Close the external
window explicitly if desired. A window that has already closed does not cause an error.

Two exceptions: a Windows app launched under Sandboxie containment (`sandbox` of `default` or
`strict`) is terminated without being asked, because a close request from outside the box never
reaches it; and an app with no window to ask is terminated immediately — one that opened none, or
(on X11) a client that never opted into the `WM_DELETE_WINDOW` protocol, which has no handler for
the request and will not act on it. Toolkit apps opt in; a bare-Xlib one may not.

One reporting limit: on Wayland the compositor performs the ask, and it disconnects a client that
has no close protocol instead of asking it. Glass sees the same thing either way — the window is
gone — so that case is reported as a clean close rather than as a termination. The X11 backend
reads the protocol list itself and does distinguish them.

## Capture & visual comparison

Glass uses four verification terms consistently:

- **Current semantic state**: one accessibility observation from `glass_a11y_snapshot`.
- **Current visual evidence**: one pixel observation from `glass_screenshot` or `glass_diff`.
- **Transition completion**: a requested semantic or pixel condition reached by
  `glass_wait_for_element` or `glass_wait_for_region`.
- **Visual quiescence**: consecutive frames stopped changing in `glass_wait_stable`; this does not
  prove that a particular semantic state or approved visual design was reached.

Choose the strongest check for the claim: exact text uses `glass_wait_for_element` with `name`,
`description` and/or `role` plus `value`; dialog dismissal uses `condition:"disappears"`;
canvas change uses `glass_wait_for_region`; animation completion uses `glass_wait_stable`.

### `glass_screenshot`

Capture current visual evidence from the app window, or an optional sub-rectangle, as a lossless
WebP image. A screenshot proves only visible pixels at capture time, not semantic state, transition
completion, or stability.

- `region` (`{ x, y, width, height }`, window-relative) — capture just this rectangle; omit for the
  whole window. Vision cost scales with pixel area, so a tight region is a recurring token saving.
- `annotations` (string) — `"accessibility"` overlays numbered accessibility boxes and an untrusted
  text legend, refreshing the IDs used by `click_element`. Active window only; cannot combine with
  `window_id`. Errors without an accessibility tree. Cropping and preview sizing still apply;
  annotation coordinates are mapped to the captured region before resizing.
- `window_id` (integer) — capture this window (id from `glass_list_windows`) instead of the active
  one, without changing which window subsequent ops target. Omit for the active window.
- `require_full` (boolean, default false) — refuse a clipped capture or a backend that cannot prove
  completeness. With `region`, require that complete region; otherwise require the complete window.
- `max_width`, `max_height` (optional positive integers) — shrink the returned image after cropping;
  see [image size controls](#image-size-controls). Omit both for native pixels.

Returns `{width, height}` — the returned image dimensions — plus native `x, y` (the region's origin)
when `region` was given. A size bound or backend capture geometry also adds `image` metadata.
Accessibility annotations
add `count` and an untrusted legend for elements intersecting the captured region. Boxes follow
toolkit geometry; inspect action results before relying on a marked target.
On Linux, `capture` reports `complete`, `window_complete`, the full screen-relative `window`
rectangle, window-relative `requested` and `captured` rectangles, and the `display` rectangle.
These describe native pixels independently of preview resizing. `image.source` uses the actual
captured origin, including left/top clipping. Fully off-display windows fail capture.
Set `GLASS_XVFB_SCREEN=1920x1080x24` or `GLASS_WAYLAND_SCREEN=1920x1080` before starting Glass
to enlarge the private display; both default to 1280×800. `glass_start.display` reports its size.

#### Image size controls

`glass_screenshot`, `glass_wait_stable`, `glass_diff` and `glass_wait_for_region` accept `max_width`
and `max_height`. The same controls work in `glass_do.then.screenshot` and `glass_do.then.diff`.
Each accepts an integer from 1 through 4294967295; omit it or use `null` for an unbounded axis.
Zero, negative, fractional and nonnumeric values fail argument parsing, including before any actions
in a batch with invalid terminal bounds.

Glass fits the already cropped image inside both bounds without enlarging, padding or clipping it.
Aspect ratio is preserved with fractional dimensions rounded down to at least one pixel per axis.
A 3840×2160 image bounded to width 1280 returns 1280×720. A 1001×667 image bounded to width 500
returns 500×333. The nearest-neighbor preview is encoded as lossless WebP; resizing discards native
detail even though the encoding preserves the returned pixels.

When a bound is supplied or the frame carries capture geometry, an image result includes:

```json
{"image":{"source":{"x":120,"y":80,"width":2400,"height":1600},
          "width":1200,"height":800,"scale_x":0.5,"scale_y":0.5,
          "resized":true,"pixel_exact":false,"encoding":"lossless_webp"}}
```

`source` is the native image rectangle in the observed window, after cropping; it does not report
the full window size or the OS display scale. `width`/`height` match the decoded returned image.
`scale_x`/`scale_y` are returned/source ratios and may differ slightly after rounding. A bound that
does not shrink the frame reports unit scale, `resized:false` and `pixel_exact:true`.

Input coordinates remain native window pixels. For returned pixel index `(i,j)`, its center maps
to native x `source.x + floor((i+0.5)*source.width/image.width)`, and analogously for y. Use indices
inside the returned image and coordinates inside the source rectangle. A `window_id` observation
still does not select that window for subsequent input.

Baselines, comparisons, masks, pixel counts, bboxes and stability detection use native pixels.
A resized preview can hide a change that an exact diff detects. Diff bboxes keep their existing
region-relative coordinates; the new image source origin is always window-relative.
Bounds do not enable images: suppressed images, unchanged diffs and unmatched region waits produce
no image metadata. Text-only settle retains native dimensions. Without bounds, images retain native
pixels; Linux capture geometry can still add `capture` and `image` metadata. Controls are per call;
marks remain native, and no file-output mode,
format/quality setting or automatic size limit is added. Compressed bytes and model token cost vary
with content. See [capture a smaller image](../how-to/capture-a-smaller-image.md) for examples.

### `glass_baseline_save`

Save the current frame as a named visual baseline for later `glass_diff` / `glass_wait_for_region`.

- `name` (string, **required**) — baseline name.

Returns `{name}`, echoing the saved name.

### `glass_diff`

Compare current visual evidence with a named baseline; returns change stats and a bounding box
**as text**. This is one comparison, not a wait for transition completion or stability.

- `name` (string, **required**) — baseline to compare against.
- `mode` (string) — `"perceptual"` (default) or `"exact"`.
- `threshold` (number, default `0.1`) — perceptual sensitivity, `0..1`; smaller is stricter.
- `tolerance` (integer 0–255, default `0`) — per-channel tolerance for `mode:"exact"`.
- `include_image` (boolean, default false) — also return the current frame cropped to the changed
  region. No image is returned when nothing changed.
- `max_width`, `max_height` — optional [image size controls](#image-size-controls) for that attachment;
  comparison statistics and bounding boxes remain native.
- `region` (`{x,y,width,height}`) — window-relative sub-rectangle to diff; omit to diff the whole
  window. Scopes the comparison (and the reported `bbox`, which becomes region-relative) to just
  this area — the way to ask "did *only* this part change?".
- `ignore` (array of `{x,y,width,height}`) — window-relative rectangles excluded from the
  comparison. Use for perpetually animating content (a blinking caret, a clock, a spinner) that
  would otherwise keep `changed_pct` non-zero forever. Combines with `region`: ignore rects are
  always window-relative and are intersected with it.

Returns `{changed_pixels, total_pixels, changed_pct, aa_ignored, ignored_pixels, bbox}` (`bbox` is
`null` when nothing changed), plus the given `region` echoed back when one was passed; only attaches
an image when `include_image:true` and something changed. `ignored_pixels` is the count excluded by
`ignore`; `changed_pct` is measured over `total_pixels - ignored_pixels`.

## Settling & waiting

All four return text and time out **softly** with `{matched:false}` (or `{settled:false}`) rather
than erroring — branch on that instead of retrying blindly.

### `glass_wait_stable`

Wait for visual quiescence, then return the last frame. This proves that consecutive frames stopped
changing, not that expected semantics or pixels were reached.

- `include_image` (boolean, default true) — set false for a text-only result (no image; cheap
  before a text `glass_diff`); `region` is ignored when false.
- `region` (`{x,y,width,height}`) — crop the returned frame.
- `max_width`, `max_height` — optional [image size controls](#image-size-controls) after that crop;
  they do not affect settling or text-only dimensions.
- `stability_region` (`{x,y,width,height}`) — watch only this sub-rectangle for settling, ignoring
  unrelated motion (a clock, a spinner) elsewhere. Independent of `region`.
- `settle_frames` (integer) — consecutive stable frames required.
- `interval_ms` (integer) — sample interval.
- `timeout_ms` (integer) — give up after this long.
- `tolerance` (integer 0–255) — per-frame change tolerance.
- `window_id` (integer) — observe this window (id from `glass_list_windows`) instead of the active
  one, without changing which window subsequent ops target.
- `ignore` (array of `{x,y,width,height}`) — window-relative rectangles excluded from the settle
  comparison. Use for perpetually animating content (a blinking caret, a clock, a spinner) that
  would otherwise keep the window from ever settling; pixels inside a rect never count as changed
  and never set `saw_motion`. Combines with `stability_region`: rects are always window-relative
  and are intersected with it. Independent of `region`, which only crops the returned image. A
  rect that falls partially or entirely outside the compared area — the frame, or the
  `stability_region` sub-rectangle when one is set — is silently clamped or dropped, masking less
  than requested or nothing at all; the excluded count is reported as `ignored_pixels`, so a
  smaller-than-expected value flags a misplaced rect.

Returns `{settled, saw_motion, observed_ms, ignored_pixels, width, height}`; `x, y` — the region's
origin — are added only when `include_image` attached a frame and `region` was given (the text-only
result never includes them). `saw_motion` and `observed_ms` make `settled` non-opaque: `settled:true`
with `saw_motion:false` over a short `observed_ms` is only a brief quiet window, not necessarily a
finished animation. `ignored_pixels` is the count an `ignore` mask excluded from the settle
comparison; when it equals the compared area, the mask covered everything and nothing was compared.

### `glass_wait_for_element`

Wait for semantic transition completion, then return the matching element as text. This verifies an
accessible condition and optional value, not pixels. Errors if the app exposes no accessibility
tree.

- `name` (string) — substring of the element's accessible name (selector).
- `description` (string) — substring of the element's accessible description (selector), useful
  for unnamed controls exposed through a hint or help label.
- `role` (string) — element role filter, e.g. `"Button"`, `"ProgressBar"` (selector).
- `condition` (string, default `appears`) — one of `appears`, `disappears`, `enabled`, `disabled`,
  `checked`, `unchecked`, `selected`, `unselected`, `expanded`, `collapsed`, `focused`, `visible`,
  `hidden`.
- `value` (string) — additionally require the matched element's complete accessible value to equal
  this string exactly (case-sensitive); not a standalone selector and mutually exclusive with
  `value_contains`.
- `value_contains` (string) — additionally require the matched element's value to contain this
  substring; not a standalone selector (`name`, `description`, and/or `role` still required). Only
  an element that reports a value can match one: on Android that is the editable elements alone (a
  change for the on-device accessibility-service reader), so filter a label, button or check box
  there on `name` or `description` instead — a `value_contains` against one waits out the whole timeout and returns
  `{matched:false}`.
- `interval_ms` (integer, default 200) — poll interval (one a11y snapshot per tick).
- `timeout_ms` (integer, default 10000) — returns `{matched:false}` on timeout.

Returns `{matched, elapsed_ms, subject_mismatch}`. On a match, the matched element
(`{id, role, name, description, value, bounds, states}`) rides as an untrusted sibling text block,
since its `name`, `description` and `value` are app-controlled; its `id` is usable with
`glass_click_element`. A satisfied `disappears` condition has no element. Optional
`subject: {asked, actual}` shares that block and is returned
without an element on disappearance or timeout when a [subject mismatch](#accessibility-subjects)
was reported. Otherwise a result without an element has no sibling.

### `glass_wait_for_region`

Wait for pixel transition completion: a visual region changes (diverges from a reference) or matches
(converges to a saved baseline), then return text metrics. This verifies pixels, not semantic state
or subsequent stability.

- `until` (string) — `"changes"` (default; diverge from reference) or `"matches"` (converge to
  `baseline`).
- `baseline` (string) — saved baseline to compare against; omit to use the frame at call start.
- `region` (`{x,y,width,height}`) — sub-rectangle to watch; omit for the whole window.
- `mode` (string) — `"perceptual"` (default) or `"exact"`.
- `threshold` (number, default `0.1`) / `tolerance` (integer 0–255, default `0`) — sensitivity.
- `interval_ms` (integer, default 100) — poll interval.
- `timeout_ms` (integer, default 10000) — returns `{matched:false}` on timeout.
- `include_image` (boolean, default false) — on match, also return the watched region as an image.
- `max_width`, `max_height` — optional [image size controls](#image-size-controls) for the matched
  image; they do not affect the predicate or its bounding box.
- `window_id` (integer) — observe this window (id from `glass_list_windows`) instead of the active
  one, without changing which window subsequent ops target.
- `ignore` (array of `{x,y,width,height}`) — window-relative rectangles excluded from the
  comparison. Use for perpetually animating content (a blinking caret, a clock, a spinner) that
  would otherwise keep `changed_pct` non-zero forever. `changed_pct` is measured over the pixels
  that remain. Combines with `region`: ignore rects are always window-relative and are intersected
  with it. A rect that falls partially or entirely outside the compared area — the frame, or the
  `region` sub-rectangle when one is set — is silently clamped or dropped, masking less than
  requested or nothing at all; the excluded count is reported as `ignored_pixels`, so a
  smaller-than-expected value flags a misplaced rect.

Returns `{matched, changed_pct, bbox, elapsed_ms, ignored_pixels}`. Use `until:"matches"` to confirm
the UI reached an approved design without spending vision tokens. `ignored_pixels` is the count an
`ignore` mask excluded from the last comparison; when it equals the watched area, nothing was
compared. For the non-blocking case — one already-captured frame instead of polling — `glass_diff`
takes the same `region`.

### `glass_wait_for_log`

Full-profile standalone form. Lean uses `glass_logs` with `contains` and `wait:{}`.

Wait for a log line containing `contains`, starting at the chosen cursor.

After an action has returned, use `glass_logs` to inspect buffered output, or pass `cursor:0`
to this tool to match retained history. Omitting the cursor watches only lines emitted after
the wait starts, so it can miss a fast startup or an action that already logged its result.

For a repeated event, drain `glass_logs` **before** acting: resume with each returned cursor
until a read returns fewer than `max_lines` lines. Save that final cursor, perform the action,
then pass the saved cursor to `glass_wait_for_log`. This catches output produced during the
action without accepting an older occurrence as proof of the new action. Reading after the
action and using that new cursor can skip the very event you wanted to verify.

- `contains` (string, **required**, non-empty) — substring to wait for.
- `stream` (string) — `"stdout"`, `"stderr"`, or `"both"` (default).
- `cursor` (integer) — scan from this position, including lines already buffered there. Use a
  cursor saved after draining logs before the action to verify its new event, or `0` for all retained history.
  Omit to match only lines emitted after the wait starts. Old lines can age out of the buffer.
- `interval_ms` (integer, default 100) — poll interval.
- `timeout_ms` (integer, default 10000) — returns `{matched:false}` on timeout.

Returns `{matched, cursor, elapsed_ms}`, plus `note` on a default-cursor timeout when the substring
was already in the log before this call. Follow its buffered-read advice; repeating the wait
without a cursor still watches only future lines. On a match, the matched line
(`{seq, stream, text}`) rides as an untrusted sibling text block, since log output is app-controlled;
no sibling on timeout. Resume reading from the returned `cursor`.

## Input

Standalone input tools require the full profile. In lean, pass the same arguments in a
`glass_do` action, adding `"action":"click"`, `"action":"type"`, or the corresponding kind.
The `glass_do` entry below describes batch results.

Basic coordinate and keyboard tools return an empty `result:{}` on success. `ok:true` confirms only that
Glass dispatched the action without an input error; it does not prove runtime state. Verify the
expected outcome with `glass_wait_for_element` (`name`, `description` and/or `role`, plus
`value` for exact text or `value_contains` for a substring), `glass_wait_for_region`, or
`glass_wait_stable`. The one exception is
`glass_type`'s optional `return` observe, which folds settle metadata or appends an accessibility
outline into the result.

`glass_click`, `glass_drag`, and `glass_scroll` accept an optional `modifiers` array — `"ctrl"`,
`"shift"`, `"alt"`, or `"super"` (e.g. `["ctrl"]`, `["ctrl","shift"]`; macOS calls this key ⌘ and
also accepts `"cmd"` as an alias) — held during the action, enabling shift/ctrl-click multi-select,
modified drags, and Ctrl+scroll.

On the **iOS** backend `glass_click`, `glass_type`, `glass_key`, `glass_scroll`, and `glass_drag`
drive the Simulator over `idb_companion` (install it — see
[setup-ios.md](../how-to/setup-ios.md#input--accessibility)). `glass_gesture` actuates a
two-finger pinch there; other multi-touch gestures are unsupported.

### `glass_click`

Click at window-relative coordinates.

- `x`, `y` (integer, **required**) — window-relative target.
- `button` (string) — `"left"` (default), `"right"`, or `"middle"`.
- `count` (integer, default 1, range 1–10) — consecutive click count (e.g. `2` for
  double-click). Larger values are rejected before input dispatch.
- `modifiers` (array of string) — keys held during the click.

### `glass_type`

Type text once. With no `target`, this preserves the original focused-window behavior and sends the
text wherever focus already is. With a `target`, Glass resolves one fresh unique semantic element,
focuses it by `focus_mode`, confirms focused state, and only then sends the text once. An unconfirmed
focus returns `focus_unconfirmed` and sends no text; Glass does not try a second focus path after a
focus may have dispatched.

- `text` (string, **required**).
- `target` (object) — optional semantic target. It follows the selector-action matching, deadline,
  completeness, and output contract below.
- `focus_mode` (string) — `"auto"` (default), `"native"`, or `"pointer"`; accepted only with
  `target`.
- `timeout_ms` (integer, range 0–120000, default 10000) — semantic-target deadline; accepted only
  with `target`.
- `max_nodes` (integer) — accessibility walk limit for semantic-target resolution; accepted only
  with `target`.
- `return` (string) — `"snapshot"`, `"settle"`, or `"none"` (default), as for
  `glass_click_element`. All three values are also accepted inside a `glass_do` `type` action;
  the chosen observation is retained in that action step's `result` and sibling `content_blocks`.

Targeted typing returns the resolved target, focus method, focus dispatch and confirmation, and the
single keyboard dispatch separately. Untargeted typing retains its existing empty result. Either
form also includes `observed: {settled, saw_motion, observed_ms}` when `return:"settle"`, exactly as
for `glass_click_element`.

An explicit `return:"snapshot"` returns the same current app-visible names, descriptions, and bounded
editable values as `glass_a11y_snapshot`, including text the app displays after typing. Secure values
remain redacted. The requested observation stays in untrusted content blocks and, when oversized,
read-only output artifacts. Action metadata, target/candidate details, and errors do not echo the
submitted type text. This applies to standalone typing and `glass_do` type steps.

### `glass_key`

Press a key chord.

- `chord` (string, **required**) — e.g. `"ctrl+s"`, `"Return"`, `"alt+F4"`.

### `glass_scroll`

Scroll at window-relative coordinates by wheel notches.

- `x`, `y` (integer, **required**) — window-relative point.
- `dx`, `dy` (integer, range -100–100) — horizontal/vertical scroll in **wheel notches**
  (discrete clicks — normal usage is small integers like 1–5, not pixels). Positive `dy` is
  wheel-down, negative wheel-up; positive `dx` reveals content to the **right**, negative to the
  left. Glass clicks `|dx|`/`|dy|` times. Values outside the safe range are rejected before input
  dispatch. How an app maps a notch to its view (lines, pixels, zoom) is the app's choice.
- `modifiers` (array of string) — keys held during the scroll.

> **On touch backends (Android, iOS), `glass_scroll` is a real one-finger swipe — it is *input*,
> not an inert viewport nudge.** There is no wheel on touch; Glass reproduces a scroll as a finger
> drag anchored at `x,y`, travelling roughly `notches × 120 px` opposite the wheel direction (the
> resulting pan is then amplified and made non-linear by the view's fling/deceleration, so it is not
> a fixed distance per notch). Three things follow:
>
> - **It can mutate app state.** Over an *interactive* surface — a drawing canvas, a slider, a
>   swipe-to-act row — the swipe registers as input (e.g. commits a stroke). Scroll from an inert
>   part of the container, or start the anchor on a non-actionable element.
> - **A scroll against the container's edge is an expected no-op.** At a scroll boundary there is
>   nothing to reveal in that direction, so nothing moves — and the tool still returns `ok`. That is
>   not a failure or a dropped `dx`; scroll the other way, or from a position that has room.
> - **Verify a pan by the accessibility tree, not a whole-window diff.** A thin container (a
>   toolbar) pans only a small fraction of the window, so `glass_diff`'s `changed_pct` barely moves
>   even when the scroll worked. Snapshot before/after and compare a container element's `bounds`
>   (they shift by the pan distance); items scrolled off-screen keep reporting `bounds` outside
>   `[0,width)`, which is the tell that it panned.

### `glass_drag`

Drag with a button held from one point to another.

- `x1`, `y1`, `x2`, `y2` (integer, **required**) — window-relative start and end.
- `button` (string) — mouse button held.
- `duration_ms` (integer, default 200) — span the motion over this long so a frame-based GUI
  (egui/winit) samples the path across multiple frames. Lower is faster but coarser.
- `modifiers` (array of string) — keys held during the drag.

### `glass_move`

Move the pointer to window-relative coordinates.

- `x`, `y` (integer, **required**).

### `glass_gesture`

Full-profile standalone form. Lean uses the same fields in a `glass_do` `gesture` action.

Perform a multi-touch gesture: 2–10 pointers, each a straight `from→to` segment, all down together
at `t=0` and up at `duration_ms`. Pinch = two pointers toward/apart; rotate = two on an arc;
two-finger swipe = two parallel segments; a `from==to` pointer is held in place. Multi-touch isn't
available on every backend — it returns a clear `Unsupported` error where the active backend can't
do it.

- `pointers` (array of `{ from{x,y}, to{x,y} }`, **required**) — 2–10 window-relative segments.
- `duration_ms` (integer, default 250) — gesture span.

**Platform notes:** the Android backend (via the optional on-device companion agent) actuates
arbitrary multi-pointer gestures. The **iOS** backend actuates a **two-finger pinch** — two pointers
whose separation changes — and refuses anything else by name: a rotation, a two-finger pan, a
stationary pair, three or more pointers, two pointers starting at the same point, or fingers
starting closer than 8pt from the centre. The pinch is delivered about the midpoint of the two
start points, so even a gesture that holds one finger still moves both. What Glass preserves is the
requested scale factor, not the individual finger paths; the delivered factor differs from the
request by a few percent, and by more as the fingers start closer together. A separation change
under 5% is refused rather than actuated, because it cannot be told apart from that delivery
error. On iOS a `duration_ms` of 0 becomes 300ms, matching the backend's swipe default. It also needs an `idb_companion` that implements
the event — Glass reports the binary and its build info if yours does not. Other backends return
`Unsupported`.

### `glass_do`

Prefer `glass_do` whenever at least two upcoming actions or verification waits are already known.
Give each known unique target directly to its action. Use `glass_find_elements` when the selector
still has several plausible candidates, and use `glass_a11y_snapshot` only when the task genuinely
needs broad tree inspection. In the full profile, standalone tools can handle steps chosen after
observing new state. In lean, use a new `glass_do` call for that step. Inspect the structured outcomes
before recovery.

The call runs a bounded, fixed sequence, then optionally observes. The sequence is a static list: it
cannot use variables, references to earlier results, interpolation, branching, loops, retries, or
dynamically generated actions.

- `actions` (array, **required**, 1–64 items) — each item uses one discriminator: `click`, `move`,
  `drag`, `gesture`, `scroll`, `type`, `key`, `settle`, `click_element`, `set_value`,
  `wait_for_element`, or `scroll_to_element`. Each action reuses the fields of its standalone tool, including per-action
  `return` where the standalone tool supports it. A `settle` action uses `interval_ms`,
  `settle_frames`, `tolerance`, `timeout_ms`, `stability_region`, and `ignore`; it targets the active
  window and does not return an image.
- Each action has the same backend support, setup requirements, and `Unsupported` behavior as its
  standalone tool. `glass_do` changes sequencing and outcome reporting, not platform capability.
- `then` (`{ settle?, diff?, screenshot? }`) — terminal observation after every action succeeds,
  performed in that order. Images are returned only when requested by `screenshot` or by a `diff`
  whose `include_image` is true.
- `timeout_ms` (integer, default 30000, range 1–120000) — one absolute deadline shared by all
  actions and terminal observations. A blocking operation's own timeout remains a shorter ceiling
  when it expires first.

The compact UTF-8 JSON encoding of the complete arguments object may be at most 65,536 bytes.
Preflight validation failures return `invalid_sequence` without action or terminal step outcomes.
Once execution starts, the sequence is fail-fast. In a batch, `wait_for_element` or
`scroll_to_element` returning
`matched:false` fails the sequence; the standalone tools keep their soft `{matched:false}` result.

On success without `then`, `result` contains `{steps, elapsed_ms}`. Each ordered step contains
`{result, content_blocks}`: its trusted result and zero-based references into the MCP content
blocks. `ok:true` means all requested actions completed; array position identifies the action in
the request. The completed count is `steps.length`. The redundant outer `status` and `executed`
and per-step `index`, `action`, and `status` fields are omitted.

Success with `then` retains `{status, executed, steps, elapsed_ms, then, terminal_steps}`.
Its action steps retain `index`, `action`, and `status:"completed"` alongside `result` and
`content_blocks`. Earlier versions also used this detailed action shape for success without
`then`; clients reading both versions can use the ordered step results in either format.

Failed execution remains an MCP tool error with wire field `isError:true`. Its `outcome` retains `status`,
`executed`, and each step's `index`, `action`, and `status`. `executed` counts only successfully
completed actions. The failed step records `attempted`, `side_effects_may_have_occurred`,
optional `result?` evidence produced before the failure, `error.{code,summary,category?}`, and
`content_blocks`; later steps use `status:"unexecuted"`. `effects_rolled_back:false` means Glass
performed no rollback, so landed effects may persist. App-derived names,
descriptions, values, outlines, and images remain untrusted sibling blocks. Non-secret raw error
details also remain untrusted siblings. Failures from `type` and `set_value` instead expose only
sanitized category and summary diagnostics; action metadata and error details never echo submitted
text. Explicit observations can contain text read from the app, with the same secure-value redaction
as standalone observations.
An error detail identical to the structured summary does not produce a duplicate sibling block.

Do not replay a completed action or a failed action with
`side_effects_may_have_occurred:true`. `attempted:false` proves only that the failed action itself
was not dispatched. Inspect the outcomes and current app state before deciding what is safe to run.

Example, resolving each intended target immediately before acting:

```json
{
  "actions": [
    {"action":"set_value","target":{"query":"Name","role":"TextField","states":["enabled"]},"text":"Alice"},
    {"action":"wait_for_element","description":"Name","role":"TextField","value":"Alice","timeout_ms":3000},
    {"action":"click_element","target":{"query":"Save","role":"Button","states":["enabled"]},"mode":"auto","return":"snapshot"},
    {"action":"wait_for_element","name":"Clicked 1","description":"Counter","timeout_ms":3000}
  ],
  "timeout_ms":10000
}
```

## Windows

### `glass_list_windows`

List the app's top-level windows. Returns `{count}`; the window array itself — `id`, `title`,
`class`, geometry, and which is active, as JSON — rides as an untrusted sibling text block, since a
window's `title` is app-controlled text. Ids are not stable across calls; re-list after windows open
or close.

### `glass_select_window`

Make a window active by `id` (from `glass_list_windows`). Subsequent capture/click/type/window ops
target it, with window-relative coordinates.

- `id` (integer, **required**) — window id from the latest listing.

Returns the now-active window's geometry: `{x, y, width, height}`.

### `glass_window`

Focus, resize, or move the active window, or read its geometry.

- `op` (string, **required**) — `"focus"`, `"resize"`, `"move"`, or `"geometry"`.
- `x`, `y` (integer) — screen position for `"move"`; this window-management operation is the
  exception to window-relative input/capture coordinates.
- `width`, `height` (integer) — target size for `"resize"`.

Resize/move are non-goals on Android and iOS (apps are full-screen); those backends serve `"focus"`
and `"geometry"` but return an unsupported error for `"resize"`/`"move"`.

Returns the window's geometry after the op: `{x, y, width, height}`.

## Accessibility (semantic addressing)

Deterministic, low-token element addressing that complements the pixel loop. Available where the app
exposes an accessibility tree (most GTK/Qt/toolkit apps — not bare canvas/game UIs); these tools
**error** for an app with no accessible UI rather than return a fake tree, so fall back to
`glass_screenshot` then. On Linux the accessibility bus is on by default — only relevant if you
launched with `a11y:false`, in which case relaunch without it. The **iOS** backend
reads the Simulator's accessibility tree over `idb_companion` (install it — see
[setup-ios.md](../how-to/setup-ios.md#input--accessibility)). See
[reference/platforms.md](platforms.md) for per-OS backends (AT-SPI / UI Automation / uiautomator / AX / idb).

### `glass_find_elements`

Find a small ranked set of accessibility elements from one fresh bounded read. Use this when target
text is approximate, duplicated, or not yet identified. Returned ids are actionable with the element
tools and remain valid only until the UI changes.

- `query` (string) — case-insensitive substring over accessible name, description and non-secure
  value; optional when `role` or `states` is present.
- `role` (string) — normalized target role.
- `states` (array of string) — target predicates combined with AND.
- `within` (object) — unique semantic scope with its own `query`, `role`, and `states`.
- `max_results` (integer, default 10, range 1 through 20) — ranked result ceiling before the byte
  budget.
- `max_nodes` (integer) — the same walk-limit control as `glass_a11y_snapshot`.
- `timeout_ms` (integer, default 0) — one read at zero; a positive value waits for at least one
  match.

Ranking is deterministic: exact name, name substring, description substring, value substring, then
filter-only matches, with tree order breaking ties. Every match includes fixed compact context from
up to four ancestors, the adjacent siblings, and up to three children. Target fields and the
`within` fields each combine with AND. A `within` selector that matches more than one element is an
ambiguous-scope error rather than a guessed scope.

A positive soft timeout performs fresh bounded accessibility reads until a match arrives or the
timeout expires, then returns trusted `matched`, `timed_out`, elapsed, scope, completeness,
truncation, and omission counts. Secure values are never searched, ranked, returned, or copied into
context. Application-derived match fields and context are contained in one nonce-delimited
untrusted match block. The result also includes `subject_mismatch`; on a mismatch the same untrusted
block adds `subject: {asked, actual}`, even when `matches` is empty. See
[Accessibility subjects](#accessibility-subjects). Complete success and error text is limited to
8 KiB; lower-ranked context and fields may be shortened, then lower-ranked matches omitted, with
the trusted counters reporting those omissions.

### `glass_a11y_snapshot`

Capture the active window's accessibility tree as compact text. Returns `{}`; the tree itself
rides as an untrusted sibling text block, one line per element:
`#<id> <Role> "<name>" desc="<description>" (x,y wxh) [states]`; pass an `#id` to
`glass_click_element`. `desc="…"` carries a secondary label the platform exposes separately from
the name — help or tooltip text, or the human-readable label where the name is a
developer-assigned id. It appears only where Glass' reader sources that label: the AT-SPI (Linux)
reader reads AT-SPI `Description`, the UI Automation (Windows) reader reads `HelpText`, the AX
(macOS) reader reads `AXHelp`, else `AXDescription` where `AXTitle` already supplied the name, the
Android readers read whichever of the element's text and content-description did not become the
name or the value, the on-device companion additionally supplies an editable element's hint where
that leaves it undescribed, and the `idb` (iOS) reader reads the element's hint, falling back to
the label an editable element's identifier displaced. It is omitted when the description duplicates
the name.
`glass_wait_for_element` and `glass_scroll_to_element` accept `description` as a selector. Like
`name`, it is a case-sensitive substring match and does not match a node with no description. All
populated selector fields must match; if several nodes qualify, the first in tree order wins.

On **Android** a description drawn from the element's own two labels needs one node to carry both,
and most controls carry only one — across four stock apps, only one node in roughly three hundred
had both — so on a non-editable element expect `desc` to be absent, not routinely present. An
editable element read through the on-device companion is the exception: its hint is a source of its
own (below), needing no second label. The other readers take the description from a separate
descriptor field, so there a node with a single label can still carry one.

Both Android readers name a control the same way: the visible text is the `name`, or the
content-description where there is no text — except on an editable element, where the text is
already the `value` and the content-description is the `name` instead. A filled field's name does
not change as its text changes, on either reader.

One consequence of that rule: two controls that differ only in their content-description — "Save
draft" and "Save and close", both reading `Save` on screen — now share a `name`, and a `name:`
selector picks the first of them in tree order without reporting that a second matched. Where two
controls read alike, add a `description` or `role` filter where those differ, or address the one you
want by its `id` from a snapshot.

An editable element with no content description falls back to the leaf of its view resource id
rather than staying unnamed — `open_search_view_edit_text`, not the package-qualified
`com.android.settings:id/open_search_view_edit_text`. Settings' search box, for example, reads that
name identically from both readers. Treat the id as a label of last resort: a resource id is not
unique within a tree — ten rows built from one layout can all carry the same one — so it tells
this element apart from unrelated ones, not from its own kind.

The on-device companion adds a second source of `desc` for an editable element: its hint
(Android's placeholder text) becomes the description. That source is companion-only — a
`uiautomator` dump carries no hint attribute at all, so `uiautomator` never supplies one — so a
text field's `desc` is richer through the companion than through `uiautomator`. A field with a
hint but no content description and no resource id has nothing left to name it, so it stays
unnamed but described, rendering as `#35 TextField desc="Search settings"`, which
`glass_a11y_marks` labels from that description (see below).

An element whose platform role Glass has no mapping for renders as `Other(<native token>)` — e.g.
`#4 Other(AXDisclosureTriangle) "Details" [enabled]` — so the platform's own token is still
visible; a bare `Other` means the platform named no token at all.

Web content — a browser's page, a WebView's content — arrives under a `Document` element whose
children are the page's own elements (headings, links, fields), addressable like any other. On
Windows a text editor's edit surface uses the same underlying control type and stays a
`TextArea`; the two are told apart by the framework each element reports (read 2026-08-24). A
`Document` with **no** children has nothing inside to address: the web engine has not published
its accessibility tree yet, the page is empty, or the walk did not complete — whether a bound cut
it short or it dropped a subtree it could not read — before reaching its content. The snapshot
says so in a separate notice naming the element's id and bounds, the same way a truncated tree is
disclosed. Where the walk completed, that notice steers to a fresh `glass_a11y_snapshot` first and
to the pixel path only if the page stays empty: on an Android WebView the first snapshot after a
launch was childless and the next held the whole page (read 2026-08-24). An app can also publish a
*placeholder* where the content would be — an element standing in for a web view whose
accessibility is off — and that gets its own notice: nothing behind it can be addressed by id and a
re-snapshot will not change that, so it steers straight to the pixel path. See
[Web content](../explanation/web-content.md) for what each platform's readings say.

- `max_nodes` (integer) — raise the element cap above the default (which protects the token
  budget), or `0` to remove the element-count limit. Omit for the default cap. (Structural
  depth/sibling safety rails still apply, so a pathologically deep tree can still truncate — the
  notice says which limit was hit.) A snapshot renumbers ids, so re-read them after changing this.

Roles are normalized across platforms; see [Accessibility roles by platform](a11y-roles.md) for
what each backend can produce.

### `glass_a11y_snapshot_diff`

**Experimental; full profile only.** Takes one fresh accessibility read on every call and returns
a lossless representation of the existing `compact-v1` outline. This tool is for clients that
reconstruct text and verify the protocol. `glass_a11y_snapshot` keeps its existing contract.

- `max_nodes` (integer, optional) — the snapshot node cap; omission uses defaults and `0` removes
  only the node cap. Depth and sibling limits still apply.
- `base_revision` (string or null, optional) — the caller's last verified revision. Omission/null
  requests a full read. Supplied values must be nonempty ASCII of at most 128 bytes.

The trusted `result` contains `version: 1`, `kind: "full" | "diff" | "unchanged"`, fresh opaque
`revision`, opaque `context_id`, `outline_format: "compact-v1"`, `body_sha256`, UTF-8 `body_bytes`,
LF `line_count`, `cacheable`, and `completeness`. Completeness repeats current `count`, nullable
`truncated: {limit: "nodes" | "depth" | "siblings" | "provider", limit_value, nodes_walked}`, `unreadable`,
`unexposed`, and `subject_mismatch`. Current recovery guidance accompanies every packet.

One untrusted JSON observation block carries the application text. A full packet contains
`{"outline":"…"}`. A diff contains `{"edits":[{"start":3,"delete":1,"insert":["new line\n"]}]}`;
unchanged contains `{"edits":[]}`. Optional `subject: {asked, actual}` stays inside this untrusted
payload. Diff and unchanged results include `base_revision`; full results include `full_reason`.

Lines retain their LF terminator, including CR before LF; a final unterminated line retains its
bytes. Empty text has zero lines. Edit offsets refer to the baseline, increase without overlap,
and must be applied in reverse order. Validate packet version, RPC order, expected baseline and
context, edit types/order/ranges, reconstructed byte/line counts and SHA-256 before replacing
local state. Fetch and verify every externalized resource first. Invalid, duplicate, late or
corrupt responses leave the client baseline unchanged; recover by omitting `base_revision`.
Finish decoding a response before issuing its dependent request. Reconstructed text stays untrusted.

The server retains one volatile baseline, bounded to 1 MiB of outline and owned metadata and
16,384 lines. Unknown or superseded revisions recover with a fresh full read. Session/window,
provider, process, limits, coordinate interpretation or disclosure changes require full output.
Keep `max_nodes` consistent across observations and semantic actions to preserve limit continuity;
an action's default limits can otherwise force a fresh full response.
Selecting even the same window breaks continuity. macOS attests the selected window, AX
root-selection uniqueness, and scale during the fresh read. Windows qualifies UI Automation reads
when the root identifies the adopted HWND and its live owner in the launched process set. Glass
checks the monitor and DPI around the fresh read and requires the UI Automation root bounds to
match the visible DWM frame or the native outer frame, which can include invisible resize borders.
Root and provider evidence has a separate time budget. Minimized, cloaked, fully off-display, and
externally owned windows yield uncached full snapshots whenever the ordinary snapshot succeeds.
Bounded Windows accessibility reads skip the optional scope check and end revision continuity.
The separate-desktop worker returns uncached full snapshots because its transport does not supply
this scope evidence.

Linux qualifies the application-wide AT-SPI tree when the launched process tree registers
exactly one application root on the private bus and its provider owns the selected window.
The reader checks the provider's top-level window bounds used to normalize the outline.

X11 qualifies viewable windows on owned Xvfb displays. Wayland qualifies visible native
`xdg_shell` windows that intersect the session's single headless output at the origin with
1× scale and normal orientation. Android qualifies uiautomator and accessibility-service reads
that identify the selected app's sole on-screen window when it has focus on the emulator's only
display. Glass checks the device boot, window owner, frame, and display rotation around the fresh
read. Uiautomator also reports its rotation in the dump. An older companion response without an
explicit package, a different foreground app, or a window whose live frame differs from the
session geometry yields an uncached full snapshot.
Bounded Android accessibility reads skip the optional window probe and end revision continuity.

iOS qualifies host `ax` and `axbridge` reads for apps whose installed manifest limits them to one
scene. The reported application PID must match the live launched process, and the application
frame must match the Simulator's backing scale and screen. The companion must report the expected
Simulator and portrait device orientation around the fresh read. Multi-scene apps, unverifiable
manifests, unknown orientation, older companions without the orientation query, and unverified
roots yield uncached full snapshots. Bounded iOS accessibility reads skip the optional probe and
end revision continuity.

Attached X11 displays, Xwayland, and unverified subjects or coordinate scopes return
`context_unproven` with `cacheable: false`.
Scope is an observed episode, with the ordinary snapshot's root guarantees; tokens do not identify
a native object's lifetime. IDs remain immediate references from the latest read.

Full reasons, in precedence order: `context_unproven`, `size_limit`, `requested`,
`baseline_unavailable`, `context_changed`, `metadata_changed`, `not_smaller`. Oversized observations
remain complete through normal output/resource handling but are not retained. Diff/unchanged is
chosen only when its complete logical response is smaller than full; transport externalization
can change wire savings. A partial observation retains its disclosures and cannot prove absence.
Unchanged describes outline bytes, not hidden state or verified action effects. Reads and failed
output/cancellation never authorize replaying an action. No native traversal is skipped.

The external interaction client includes a strict receiver in `tools/interaction-bench/snapshot_revisions.py`.

### `glass_a11y_marks`

Full-profile standalone form. Lean uses `glass_screenshot` with `annotations:"accessibility"`.

Screenshot of the active window with a numbered Set-of-Mark box on each interactable element, plus a
text legend (`#<id> <Role> "<name>"`). An element with no name but a description is labelled from it
and rendered as `#<id> <Role> desc="<description>"`, the same spelling the snapshot outline uses, so
the legend never shows a description where a matchable `name` would be.

No parameters. Returns `{count}` — the number of marked elements; the image and the legend text
follow as siblings (the legend untrusted-wrapped), per the image ordering above. IDs refer to the
fresh tree used for the image. Boxes depend on toolkit geometry; semantic action validation and
the active backend's actionability limits still apply.

## Selector action contract

`glass_click_element` and `glass_set_value` require exactly one of `id` or `target`. A target has
`target.query`, `target.role`, `target.states`, and optional `target.within`; the scope has the same
`query`, `role`, and `states` fields and cannot contain another scope. `query` is a case-insensitive
substring over accessible name, description, and non-secure value, `role` uses Glass's normalized
roles, and every supplied field and state is AND-combined. Secure values are never searched.

An ID missing from the current snapshot returns `stale_element` with `dispatch:"not_dispatched"`.
Take a fresh `glass_a11y_snapshot` and retry with the current ID or a semantic target. In `glass_do`,
that failed step is unattempted and later steps are unexecuted; earlier completed steps remain
completed. A stale-element failure after possible dispatch instead requires inspecting the current
state before retrying, including when the action succeeded but its return observation failed.

A selector action performs fresh reads until exactly one target exists in exactly one optional
scope. It refuses zero matches as `no_match`, duplicate targets as `ambiguous_target`, duplicate
scopes as `ambiguous_scope`, and a truncated, unreadable, or withheld tree as `incomplete_tree` when
that tree cannot prove uniqueness. Any explicitly requested selector state that the active reader
does not cover returns `unproven_selector_state` before the first tree read.

Selector `timeout_ms` defaults to 10000, accepts 0 through 120000, and zero performs one fresh
attempt. Selector `max_nodes` omitted installs the default walk cap; zero removes only the node-count
cap. One absolute deadline covers resolution, pointer stability, hit testing, backend rewalk,
dispatch, confirmation, and an optional `return`; an enclosing `glass_do` deadline wins when it is
earlier. Deadline failures are `action_deadline_exceeded` or `sequence_deadline_exceeded`.

Pointer actions require the same semantic identity and exact bounds in two fresh samples at least
100 ms apart. They require known enabled and visible state, stable in-window bounds, and no proven
occluder. Native accessibility actions may bypass visibility, stability, window, and occlusion
blockers because they do not depend on pointer geometry, while still disclosing those checks. Each
actionability entry reports a `passed`, `failed`, or `unproven` verdict, whether it was `required`,
and its evidence `source`. Actionability refusal is `not_actionable`; changed bounds that never
settle return `unstable_target`; unavailable requested paths return `unsupported_mode`.

On iOS, the point query is reconciled with a fresh tree using unique, process-scoped
accessibility identifiers. Missing or repeated identifiers, incomplete trees, and inconclusive
point results leave `non_occluded` as `unproven`; they do not independently prevent dispatch.
Accessibility hit testing cannot guarantee detection of a visible cover omitted from the
accessibility representation.

X11 also checks native window stacking and input regions, refusing a point intercepted by another
window without moving the pointer or changing focus. Wayland's accessibility hit test remains scoped
to the target window; it does not establish that another application's surface is clear of the point.

On Android 13 or newer, an updated accessibility companion can report `non_occluded=failed` when
a higher touchable window covers the tap point. It never reports `passed`: Android's accessibility
tree cannot establish which view inside a window receives a tap. Without covering-window evidence,
including with older companions and the UIAutomator reader, the result remains `unproven` and does
not independently prevent dispatch. See [platform limits](platforms.md).

Results distinguish dispatch from application effect. Click reports whether input dispatched and
requires a separate observation for the resulting app state. Set-value succeeds only after backend
value confirmation; uncertainty after a possible write is terminal and must not be retried. Targeted
type reports focus and typing as separate phases, returns `focus_unconfirmed` without typing when
focus cannot be proved, and never sends the text more than once.

Resolved targets and known-target failures place application-controlled fields in nonce-delimited
target content blocks. Ambiguity places candidates and their context in a nonce-delimited candidate
content block. Successes and errors share the 8 KiB response policy; oversized logical content is
externalized as a read-only artifact without changing error status.

Legacy ID actions keep their immediate timing and existing result fields: they do not resolve
freshly, wait for stability, or accept selector deadlines/limits. `glass_type` without `target`
keeps focused-window typing. Selector behavior and error codes are the same in standalone calls and
the corresponding `glass_do` actions.

### `glass_click_element`

Click one immediate `#id` or one freshly resolved semantic target. In `auto` mode Glass tries the
role-appropriate native accessibility operation and falls back to pointer only after a proven
pre-dispatch unsupported or unavailable native refusal. `native` and `pointer` force one path. No
path is retried after it may have dispatched. For a text editor, a native operation may focus and
confirm focus rather than activate it.

- `id` (integer) — the `#id` from the latest snapshot. Supply exactly one of `id` or `target`.
- `target` (object) — semantic target described above. Supply exactly one of `id` or `target`.
- `mode` (string) — `"auto"` (default), `"native"`, or `"pointer"`.
- `timeout_ms` (integer, range 0–120000, default 10000) — semantic-target deadline; accepted only
  with `target`.
- `max_nodes` (integer) — selector-only walk cap; omitted installs the default and `0` removes the
  node cap. Accepted only with `target`.
- `return` (string) — `"snapshot"` appends a fresh a11y outline as an untrusted sibling block (and
  refreshes the id cache), `"settle"` folds settle metadata into `result.observed`, or `"none"`
  (default) adds nothing.

Returns the resolved `id`, `method`, `dispatch`, `confirmation`, and `actionability`. The method is
`native-action` or `pointer`.
`native-action` is the stable umbrella label for the native path, not proof that an activation verb
fired. The result also includes `native_fallback` (why the pointer path was used) when it was,
`actuated_id` when the native operation targeted a different element than the one you named (a
control whose label is a separate element, as in Jetpack Compose, resolves to the enclosing control),
and `observed: {settled, saw_motion, observed_ms}` when `return:"settle"`.

### `glass_set_value`

Set exactly one immediate `#id` or one freshly resolved unique semantic target. Where the platform
can write the value directly this is instant and takes no keystrokes. On a mobile
backend (Android without the on-device accessibility service, and iOS Simulator with the host
reader) it taps the element, clears it and types, then reads the element back to confirm. It can
take up to three reads within the available time while the field's value updates. If a complete tree omits the
field, it can read once more within that same limit to give a transition time to finish. A field
that reappears must be the only match for its role and name in a complete tree. When both the old
and new bounds are available, they must overlap. Errors if the element isn't editable, changed
since the snapshot, does not hold the requested value afterwards, or the app exposes no
accessibility tree.

On iOS Simulator, text writes that reach the `axbridge` reader return `unsupported_operation`
with `dispatch: "not_dispatched"`. Glass handles boolean requests on checkable controls
separately. Use a screenshot to choose where to tap and check the field has focus. Select all
existing text before typing a replacement. Verify that the field selector is unique before
checking the exact value with `glass_wait_for_element`.
[Enter text with the guest reader](../how-to/setup-ios.md#enter-text-with-the-guest-reader)

On Linux, a text field can advertise `editable` while exposing no AT-SPI `EditableText` interface
(for example, egui/AccessKit). Glass checks that interface before attempting the write and returns
`not_editable` with `dispatch:"not_dispatched"`. Do not repeat `set_value` for that field: focus it
with `glass_click_element`, select existing text with `glass_key` if replacing it, then use
`glass_type` and verify the value. The corresponding `glass_do` actions follow the same rule.

The does-not-hold error names both values — what you asked for and what the element holds — because
three outcomes look alike without them. An element that **transformed** the write holds your text in
another form and writing again will not change that: a field that reformats (`"1234567890"` becoming
`"(123) 456-7890"`), or one that autocapitalizes (an iOS text field returning `"Hello"` for a typed
`"hello"`, intermittently — it depends on whether the field had finished emptying when the first key
arrived). An element holding **part** of your text dropped a keystroke, and writing again is the fix.
An element holding **what it held before** took no effect from the write, and only then does the
error close with what the backend that made it knows about that: a desktop element's value is often
a read-only projection, so focus it and use `glass_type` instead; a mobile write is a tap and then
keystrokes, so the tap may have missed; and a *Compose* field driven through Android's on-device
accessibility service cannot have its text *replaced*, only set into an empty field.

A cleared field (`text: ""`) that reads back holding its placeholder is the one false failure here —
the clear landed and the accessibility layer substituted the hint. Confirm it with a screenshot
rather than writing again.

One error is not a refusal: *the write went out, but could not be confirmed*. The write reached the
app and the read-back afterwards could not establish where it landed — it failed
outright, several elements now match the one you named, nothing does, the read was cut short, or the
element is no longer editable to read back. **Do not call `glass_set_value` again on that error** —
the app may have the text already, and on a backend that types, writing again types it twice.
Re-snapshot and read the element to
see what it holds. When the message names a node cap, raising `max_nodes` on the snapshot is what
fixes it. Clearing a field (`text: ""`) additionally needs the element to have a `name`: an empty
field is not by itself evidence the clear landed on the element you meant, so a nameless one reports
unconfirmed rather than a success it cannot prove.

- `id` (integer) — the element's `#id`. Supply exactly one of `id` or `target`.
- `target` (object) — semantic target described above. Supply exactly one of `id` or `target`.
- `text` (string, **required**) — the value to set.
- `timeout_ms` (integer, range 0–120000, default 10000) — semantic-target deadline; accepted only
  with `target`.
- `max_nodes` (integer) — selector-only walk cap; omitted installs the default and `0` removes the
  node cap. Accepted only with `target`.
- `return` (string) — `"snapshot"`, `"settle"`, or `"none"` (default), as for `glass_click_element`.

Returns the resolved `id`, value-write `method`, `dispatch`, backend `confirmation`, and
`actionability`, plus `observed: {settled, saw_motion, observed_ms}` when `return:"settle"`, exactly
as for `glass_click_element`.

### `glass_scroll_to_element`

Scroll a container on **either axis** until an accessibility element is **on-screen**, then
return it as text. Known bounds must provide a point within the window. When a backend's hit test
identifies another control at that point, scrolling continues; this avoids returning a realized
row that is still outside its viewport. An inconclusive hit test does not prove the point clear.
Missing bounds retain the existing match-without-scrolling behaviour. Errors if the app exposes
no accessibility tree.

- `name` (string) — substring of the target's accessible name (selector).
- `description` (string) — substring of the target's accessible description (selector), useful
  for unnamed controls exposed through a hint or help label. At least one of `name`, `description`,
  or `role` is required.
- `role` (string) — role filter, e.g. `"ListItem"`, `"Button"` (selector).
- `value_contains` (string) — additionally require the matched element's value to contain this
  substring; not a standalone selector. Only an element that reports a value can match one: on
  Android's on-device accessibility-service reader that is the editable elements alone, so filter
  a label, button or check box there on `name` or `description` instead.
- `direction` (string) — `"up"`/`"down"` (vertical) or `"left"`/`"right"` (horizontal). **Omit
  to infer** the direction from the target's off-screen position (e.g. an item at `x ≥ width`
  scrolls right); inference falls back to a vertical `down`→`up` sweep when the target isn't in
  the tree yet (a virtualized list). The search reverses to the other end if not found first.
- `x`, `y` (integer) — scroll anchor (window-relative). By default the swipe anchors on the
  target's own row/column, so a container that isn't centered in the window (a top toolbar) is
  driven correctly; set both to override (e.g. for an empty-tree virtualized list where there's
  no target row to anchor on yet).
- `step` (integer, default 3) — wheel notches per scroll step. A calibration escape hatch —
  larger covers distance faster but risks stepping past a row's/column's realized band.
- `timeout_ms` (integer, default 20000) — returns `{matched:false}` on timeout.

Returns `{matched, elapsed_ms, subject_mismatch, scrolled{steps, reversed, direction}}` —
`direction` is the resolved (possibly inferred) sweep direction. On a match, the matched element
(`{id, role, name, description, value, bounds, states}`) rides as an untrusted sibling text block,
since its `name`, `description` and `value` are app-controlled; its `id` is usable with
`glass_click_element`. Optional
`subject: {asked, actual}` shares that block and is returned without an element on an unmatched
result when a [subject mismatch](#accessibility-subjects) was reported. Otherwise an unmatched
result has no sibling.

## Clipboard

Both act on the app's clipboard. How isolated that is from your real desktop clipboard — or whether
it *is* your real clipboard — depends on the backend and sandbox; see the Platform notes on each tool
below, and [explanation/containment.md](../explanation/containment.md#clipboard-isolation) for the
mechanism.

### `glass_clipboard_get`

Read the app's clipboard as text (`""` if empty). No parameters. On success, `result` is `{}`; the
clipboard text itself rides as an untrusted sibling text block. Also the cheap text-extraction path:
`glass_do` `ctrl+a` then `ctrl+c`, then read here — faster and token-free versus OCR for any app
with selectable text. Returns `Unsupported` where the backend can't provide clipboard access.

**Platform notes:** clipboard containment depends on the backend and sandbox. On the private headless
Linux displays and a contained Windows app, the clipboard is a private box isolated from your real
system clipboard. In shared-desktop mode (`GLASS_DISPLAY=:0`) or an uncontained backend
(`sandbox: off`), get/set act on your **real** system clipboard — snapshot with `glass_clipboard_get`
first to preserve it. On a contained macOS app **not** built with the hardened runtime, Glass
redirects to a private pasteboard it shares (isolated, fully working); a hardened-runtime app (App
Store / notarized) can't be redirected and returns Unsupported.

### `glass_clipboard_set`

Write text to the app's clipboard so it can paste it. On success, `result` is `{}`. Returns
`Unsupported` where the backend can't provide clipboard access.

- `text` (string, **required**) — the text to write.

**Platform notes:** clipboard containment depends on the backend and sandbox. On the private headless
Linux displays and a contained Windows app, the clipboard is a private box isolated from your real
system clipboard. In shared-desktop mode (`GLASS_DISPLAY=:0`) or an uncontained backend
(`sandbox: off`), get/set act on your **real** system clipboard — snapshot with `glass_clipboard_get`
first to preserve it. On a contained macOS app **not** built with the hardened runtime, Glass
redirects to a private pasteboard it shares (isolated, fully working); a hardened-runtime app (App
Store / notarized) can't be redirected and returns Unsupported.

> **iOS paste-consent:** when the app then reads a pasteboard Glass wrote (`glass_clipboard_set` → an
> in-app `UIPasteboard` read), iOS raises a SpringBoard consent alert and the *first* read returns
> nothing. Click **Allow Paste** (it appears in the a11y tree) and retry — the two-step flow is in
> [setup-ios.md](../how-to/setup-ios.md#clipboard).

## Logs & diagnostics

### `glass_logs`

Read captured stdout/stderr log lines with a resumable cursor, or wait for a matching line.

Use this to inspect output from an action that has already returned. To verify a future occurrence,
drain the buffered pages and save the final cursor before performing the action. A page limited by
`max_lines` can leave older output unread.

- `contains` (string) — return only lines containing this substring.
- `stream` (string) — `"stdout"`, `"stderr"`, or `"both"` (default).
- `cursor` (integer) — resume from this cursor.
- `max_lines` (integer, `u32`) — cap the number of lines returned.
- `window_discovery` (boolean, default false) — return only the last failed launch's window
  discovery report. Supply on its own. The result carries `failed_launch` metadata, with
  `window_discovery` in an untrusted sibling block. The report is empty when the backend has no
  candidate diagnostics.
- `wait` (object) — wait for a non-empty `contains` substring. Optional `timeout_ms` defaults to
  10000 and `interval_ms` to 100. An empty object uses both defaults. While waiting, omitted `cursor`
  watches future lines only; `cursor:0` includes retained history. `max_lines` is rejected in wait
  mode, which returns at most one matching line. Omit `wait` for the existing immediate paged read.

Returns `{cursor}` — resume a later call from here; the matched lines themselves (each
`{seq, stream, text}`) ride as an untrusted sibling text block, since log output is app-controlled.
After a failed launch, logs remain readable without an active session and the result includes
`failed_launch` discovery criteria and phase. Retention ends at the next launch attempt; failed
launch logs retain at most 200 lines, each capped at 4096 characters.

With `wait`, returns `{matched, cursor, elapsed_ms}`, plus the optional diagnostic `note` described
under `glass_wait_for_log`. The matching line is an untrusted sibling object `{seq, stream, text}`;
on timeout, `matched:false` and no line. Waiting requires an active session.

```json
{"contains":"Saved", "cursor":42, "wait":{"timeout_ms":5000}}
```

### `glass_doctor`

Diagnose the Glass environment and report per-check status with a remedy for anything missing. Use
it to self-diagnose a `glass_start` failure.

- `deep` (boolean, default false) — also spawn and tear down the default backend's headless display
  to verify it actually starts (slower).

**Platform notes:** on Linux the checks cover the headless display servers (Xvfb for x11, sway for
wayland) and software GL; the report names exactly the checks it ran for the selected backend.

Returns `{report, sections, overall}`. `report` is the human-readable diagnostic text above, as a
single string. `sections` is the same checks, structured: each is `{title, backend, checks}`, where
`backend` names the backend the section diagnoses (`"x11"`, `"wayland"`, …) and is `null` — always
present, never omitted — for general checks that apply to every backend. Each entry in `checks` is
`{name, status, detail, remedy?, remedy_action?}` — `status` one of
`"ok"`/`"warn"`/`"fail"`/`"skip"`. `remedy` (human text) and `remedy_action` (a command/URL a tool
can run) are each omitted when the check carries none: an `"ok"` check never has them, and a
`"warn"` or `"fail"` check may still carry neither, one, or both — so read whichever is present
rather than expecting one because the status isn't `"ok"`. `overall` is the single
verdict to branch on — one of `"ok"`/`"warn"`/`"fail"` — and already applies the same severity rule
as the rendered summary, so a failing check in a section for a backend other than the one in use
counts only as a warning: a non-default backend's problem never reads as `overall: "fail"`.

Mirrors the `glass-mcp doctor` CLI — see [reference/cli.md](cli.md).

When session tracing is enabled, the MCP result also includes `trace` with recorder state,
retained bytes/calls, limits and omission/error counts. The field is absent when tracing is off.
See [session trace](session-trace.md) for scope and tool-result `_meta.glass.trace` status.

### `glass_capabilities`

Report which operations can be performed **right now** on a backend — so you can check before you
act, instead of discovering an `Unsupported` error by trying. The default backend report requires no session and works
before `glass_start`; session scope describes the actual active input environment.

- `backend` (string, optional) — which backend to report: `x11`, `wayland`, `windows`, `macos`,
  `android`, `ios`. Omit for the active/default backend.
- `scope` (`"backend"` or `"session"`, default `"backend"`) — retain the backend report or read
  support for the active session. Session scope requires an active session; an explicit backend
  must match it. The query does not focus a window, prepare input or request permissions.

Session scope returns `{scope: "session", backend, input, tool_profile}`. `input` contains `click`,
`scroll` and `text`, each with `status`, optional `note`/`restriction`, relevant `tools` and
`desktop_interference`. Support uses the same `supported`, `degraded`, `requires_setup`, `unsupported`
values as the backend report. `text` also describes ordinary keyboard dispatch through `glass_key`.
Tool lists are filtered for the full/lean profile; `glass_do` supports the stated operation subset.
Semantic accessibility support remains a separate capability, rather than being implied by a
coordinate-click entry.
An iOS session with an accessibility connection also returns `accessibility_reader`, which identifies
the reader selected at launch.

`desktop_interference` is `none`, `possible` or `unknown`, independently of operation support:

- **none**: admitted input stays within a private display/device or an attested non-interfering route.
- **possible**: input shares the user's display and may move their pointer or change foreground focus.
- **unknown**: the backend has no attestation; callers must not assume isolation.

Owned Xvfb, headless Wayland, Android emulator and iOS Simulator sessions already provide isolated
input with the normal tools. Explicitly attached X11 displays and shared-desktop macOS/Windows input
report possible desktop interference. The macOS separate-account and Windows child-desktop previews
report the connected environment's actual route. A virtual monitor alone does not isolate input. Session support uses
the connected mobile input driver, so unavailable companions and typing limitations remain visible.
No input mode or extra desktop-control permission is required; existing OS grants still apply.
These facts describe input dispatch, not startup activation, clipboard/file/network isolation or
confirmation that a dispatched action had the desired effect. Every action still validates its target
and current dispatch conditions; the capability query sends no probe input.

Returns JSON as `result` (no untrusted siblings — capability data is glass-computed, not read from
the app). For backend scope with a backend compiled into this binary:

`{ "backend", "available": true, "tool_profile": "full" | "lean", "capabilities": { <operation>: { "status", "note"?, "tools" } } }`

Each of the five operations — `input`, `multi_touch`, `clipboard`, `accessibility`,
`window_move_resize` — carries a live `status`, one of four states: `supported` (works now),
`degraded` (works now at reduced fidelity/coverage — `note` says what's lost and how to restore
it), `requires_setup` (a setup step is missing right now — `note` says what), or `unsupported`
(this backend never does it). `note` is present when there's something to explain (what's
degraded/missing, or a caveat — even a plain `supported` op can carry one, e.g. iOS `clipboard`
being supported but needing on-screen paste consent); omitted otherwise.

Every entry also carries `tools`: the MCP tools that operation gates, so a
`degraded`/`requires_setup`/`unsupported` entry tells you exactly which calls to expect trouble
from. In full, the links are:

- **input** → `glass_type`, `glass_click`, `glass_key`, `glass_drag`, `glass_scroll`,
  `glass_move`, `glass_do`
- **multi_touch** → `glass_gesture`, `glass_do`
- **clipboard** → `glass_clipboard_get`, `glass_clipboard_set`
- **accessibility** → `glass_find_elements`, `glass_a11y_snapshot`, `glass_a11y_marks`, `glass_screenshot`,
  `glass_click_element`, `glass_set_value`, `glass_wait_for_element`, `glass_scroll_to_element`
- **window_move_resize** → `glass_window`

Lean filters these links to its exposed tools and includes `glass_do` under accessibility for its
semantic actions. A profile's inclusion of a tool does not imply that the backend supports every
action the tool can perform.

For a valid backend **not** built into the running binary:
`{ "backend", "available": false, "tool_profile": "full" | "lean", "reason": "..." }`.

**Platform notes:** availability is live. android `input` is `degraded` (adb-only injection
unless the on-device agent is set up) and its `multi_touch`/`clipboard` need that same agent
(`GLASS_ANDROID_AGENT_JAR`); iOS `accessibility` needs `idb_companion`; those read
`requires_setup` until set up. Desktop-backend `accessibility` is live too: it reads
`requires_setup` when the enabling stack isn't ready — the Linux AT-SPI runtime isn't installed,
the macOS Accessibility grant isn't held, or Windows UI Automation can't initialize (e.g. a
non-interactive Session 0) — and `supported` once it is. Whether a given *window* then exposes a
tree is still app-dependent (bare canvas/game UIs don't), surfaced when you call the a11y tools;
`glass_doctor` reports the same per-OS readiness in more detail.
