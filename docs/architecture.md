# The HarmonyOS backends

`nsh-platform-harmonyos` provides one host CLI and one device library. The CLI selects the device
library features for each invocation of `package`, `run`, `dev` or `test`. Both renderers use the
`harmonyos` target, `libnsh_platform_harmonyos.so`, the same `app!` macro and the same bundle ID.
The generated runner and project live under `.nsh/harmonyos/` for ArkUI and `.nsh/harmonyos/gpui/`
for GPUI. Each runner has its own Cargo workspace and lock file. Both go through the existing
SDK discovery, crate metadata, permission, signing and deployment code.

| Selected engine | Rust root | TSX | Development and test host |
|---|---|---|---|
| `arkui` (default) | `arkui` with app features | Selected ArkUI features or `backend` | `dev` |
| `gpui` | `gpui` | `gpui-backend` | `gpui-dev` |

## Shared code

* The host CLI writes a common Stage project and links app UI sets through `src/linked.rs`. Renderer
  selection affects the runner's Cargo features and its Ability template. Cargo unifies features across
  dependencies, so a GPUI runner must disable the default `arkui` feature on every dependency path.
* `src/hap/` handles trusted HAP bytecode or UTF-8 source, app metadata, capabilities, source maps,
  static imports, dynamic chunks and asset path validation. Each renderer provides a rawfile reader.
* `src/services/net/` uses the system HTTP proxy and the same streaming, cancellation and per-surface
  request limits for both renderers. `src/services/executor.rs` bounds the connection and asset queues.
* `src/test/host.rs` manages device sessions, builds, forwarding, test state and failure artifacts.
  ArkUI uses hdc system input and UITest. GPUI uses its test agent and captures the selected window with
  the WindowManager ID returned by the Ability window plugin.

## GPUI

`gpui-ohos` provides the GPUI platform, including windows, input and GPU presentation. The NSH
renderer still needs to translate mount batches, shape text, paint the view tree, implement canvas
and dispatch events. This code in `src/gpui/` is adapted from `nsh-platform-gpui` 0.10.0 (see
[NOTICE](../NOTICE)). That release selects desktop Linux dependencies on OHOS because Rust reports
`target_os = "linux"` and `target_env = "ohos"`. Its GPUI platform enables X11 and Wayland.
A reusable upstream renderer would need to separate that platform selection from the NSH view and
painting code. ArkUI owns a separate native node tree and uses OH_Drawing for text.


The CLI applies the `template-gpui/` overrides to the common Stage project. `NativeAbility` loads
the library and `DefaultXComponent` hosts the surface. The generated Ability entry installs the
linked UI sets and retains the GPUI application handle. `src/gpui/ohos.rs` reads `nsh-launch.json`
from rawfile resources, then starts a Rust root, a packaged JS bundle or a development connection.
GPUI consumes NSH mount batches and handles layout, text, drawing and input in `src/gpui/`.
For a device test, hdc forwards the packaged loopback port to each test server's ephemeral port.
The GPUI test agent receives steps over that connection.

The Ability hosts the inline root outside NSH's list of windows. On desktop devices `Window.open()`
creates an additional OS window. The default quit mode for an inline Ability root is `explicit`
so that closing the last child leaves the root alive. An explicit `application.quitMode` wins.
The Ability plugin versions in `template-gpui/dependencies.json` include the subwindow bridge.
For `app.window(id).screenshot()` the agent waits for the requested GPUI frame and matches its live
native handle against the Ability windows. The window plugin supplies the WindowManager ID for capture.
The [desktop example capture](screenshots/gpui-child-window.png) shows the child window and its title bar.

`NativeHost.ets` is a session plugin on the generated Ability. It uses the main component root and
the child window roots supplied by the Ability. GPUI sends document and clip rectangles in logical
pixels. A clipped parent keeps the native node at full size while the viewport scrolls. These nodes
sit above the GPUI surface. GPUI siblings cannot cover parts of a native control by paint order.

* Both engines send the same WebView settings and input commands to `NativeWebViews`. They also
  share evaluation, cancellation and Promise handling. GPUI checks top-level navigation and media
  grants synchronously. The GPUI bridge does not provide the ArkUI download manager or custom
  resource protocol handlers.
* GPUI uses the system `Video` component for playback, pause, mute, seeking, repeat and controls.
  The ArkUI renderer uses its AVPlayer worker. The GPUI player treats zero volume as mute.
  It does not support fractional volume or report intrinsic video dimensions.
* The service HAR selects share, trash, tray and speech providers at build time. The GPUI host
  exposes sharing to Rust via `share(ShareRequest)`. The desktop commands use the same menu and
  icon encoders as ArkUI. The speech registry associates callbacks with a host session and
  retires outstanding requests on disconnect. OpenHarmony builds omit the HMS imports.

```sh
cargo check --locked --target aarch64-unknown-linux-ohos --lib --no-default-features --features gpui
cargo check --locked --target aarch64-unknown-linux-ohos --lib --no-default-features --features gpui-dev,api-26
```

## ArkUI

The library of this crate (`src/lib.rs`) renders NSH apps on HarmonyOS / OpenHarmony (API 20+, `arm64-v8a`) with ArkUI custom nodes
and lays text out with native `OH_Drawing_Typography`. Each `NshSurface` owns one `NodeContent`, one engine thread and
one QuickJS VM. How apps use it: [the README](../README.md), [embedding.md](embedding.md).

## Building and checking ArkUI

The backend builds for `aarch64-unknown-linux-ohos` with the OpenHarmony NDK (API 20+); off `target_env = "ohos"` the
crate is empty. The environment cargo needs (the NDK's clang as `CC` and linker, its sysroot for bindgen, its
libclang) is the one the `nsh-platform-harmonyos` program's `src/sdk.rs` sets:

```sh
OHOS_NDK_HOME=… nsh package examples/counter --target harmonyos -v   # the whole path: runner, library, project
cargo check -p nsh-platform-harmonyos --target aarch64-unknown-linux-ohos --lib --features "backend dev"   # with the NDK's CC_* / linker set
```

Features:
- Default (`arkui`): minimal API 20 Rust-only baseline (`OH_ArkUI_*` custom nodes, `OH_Drawing_Typography`,
  `NativeVSync`, `AVPlayer`, system `TextInput` / `TextArea`, without QuickJS or optional capability modules);
  the CLI enables only the individual features an app uses (`js`, `clipboard`, `webview`, `shader`, `updater`,
  `speech`, `editor`, `rich-editor`, `plot`, `term`, `highlight`, `math`, `emoji-picker`, `zlib`, `crypto`,
  `websocket`).
- `backend`: full API 20 runtime feature set (for embedders and fallback/development runners).
- `dev`: includes `backend` plus the `nsh dev` hot-reload client and device test agent.
- `api-23`: native accessibility providers, state descriptions and reduced-motion observation.
- `api-26`: includes `api-23` plus named custom accessibility actions.

## ArkUI on NSH's extension points

- **The environment**: `Environment { os, platform: Some("harmonyos"), .. }` (`app/runtime.rs`, `services/desktop.rs`).
  HarmonyOS is not one of NSH's `Os` variants: phones and tablets report `Os::Android` (matching Android's mobile
  idiom and system back gesture), while `2in1`/PC desktop devices report `Os::Linux`, and `platform.name` identifies
  HarmonyOS.
- **The linked app**: the runner, a `cdylib` named `nsh_platform_harmonyos` (the N-API module registers under the
  backend's crate name, which the library's name must match), defines `__nsh_platform_harmonyos_app` with the
  backend's `app!` macro (`linked.rs`): the UI sets and, for an app written in Rust, its root from NSH's generated
  `nsh_rust_app`. `NshSurface.runApp()` starts it; the UI sets serve TSX bundles too. A TSX app with Rust crates of
  its own (`nsh.json` `"rust"` without `"root"`) has no `nsh_rust_app`: the runner depends on each crate by path and
  serves `nsh/base`'s UI set, then each crate's `#[native_module]` `registry()` (`app!(sets = [..])`), while the
  bundle is a raw file of the HAP as for any TSX app.
- **Mount items** (`src/render/mount.rs`): `Shader`, `ShaderTransition` and `NavShader` are implemented; `ShaderInput`
  invalidates enclosing effects. NativeImage frame-available events deliver changed native content, including
  scrolling and nested shader fills. Only the initial fullscreen input uses an asynchronous content capture. The terminal-only projections (`TreeOrder`, `ProjectStates`)
  are ignored.
- **Streaming assets**: the video player and web views read large files through `services::assets::StreamAssets`,
  this backend's trait over `nsh_engine::Assets`.

## ArkUI architecture

- **One `NshSurface` per embedded view** (`src/app/`): the host creates `new NshSurface(this.getUIContext())` and places
  `surface.content` (`NodeContent`) inside a standard ArkUI `ContentSlot`. `@nsh/harmonyos` binds each window session
  explicitly from the provided `UIContext` (`UIAbilityContext` and `Window`) in a standard `UIAbility` without a custom
  base class or process-global context guessing. On cold start (`aboutToAppear()` before `ContentSlot` attaches),
  `NshSurface` uses the window's initial `windowRect` and `avoidArea` metrics, prewarms `Fonts::shared()` on the asset
  pool, boots the engine behind a `MountGate` with a bounded first-frame wait (`FlushGuard` releases early when no
  synchronous `mount()` occurs), and synchronously applies the buffered initial `MountBatch`es into `NodeContent` before
  ArkUI renders Frame 1.
- **Commits, frames and frame-rate arbitration** (`src/render/`, `src/app/frame_rate.rs`, `src/app/runtime.rs`): the
  engine submits each `MountBatch` through a N-API threadsafe function to the ArkUI UI thread. The surface's
  window-associated `NativeVSync` drives demanded NSH animation frames; its callback posts UI work through
  that same dispatcher and never accesses ArkUI off the UI thread. `FrameRate` owns the rate request on
  this actual frame source, combining explicit UI caps with the compositor's animation demand. Uncapped
  animations request the display's maximum supported rate supplied by the window host. Idle surfaces
  request no synthetic keepalive frames. GPU animations keep the shared clock at the panel rate;
  explicit UI caps resume when the last GPU vote ends. The native range setter performs synchronous RS IPC;
  a dedicated worker applies the latest demand without holding the arbitration lock. UI/GPU callbacks only
  enqueue a bounded wake. Successful IPC completion updates the applied range, then rechecks current demand.
- **Device tests** (`src/test/` of the program, `src/app/testing.rs`, `src/render/mount/testing.rs`): the
  CLI runs NSH's public `TestRun` and `Agent`, with a `RemoteScene` over the dev protocol. The device's `Model`
  observes mount batches and provides selectors, storage, network mocks and the manual clock. ArkUI answers native
  geometry queries on its UI thread; the CLI injects system input through hdc (`uitest` / `uinput`) and captures the
  marked surface. The test host uses the app's bundle ID and isolates each open in its own data directory.
  Quit retires the engine before removing its files; the CLI stops the host and removes its reverse forward.
- **Shaders and composition** (`src/render/shader/`, `src/render/composition/`, `src/interop/`): a per-surface
  `nsh-compositor` worker thread owns an EGL / GLES 3 (`glow`) context and renders outside the ArkUI UI thread across
  three lanes:
  1. **Native ArkUI content**: standard views, transforms, opacity, single blur / backdrop-blur and native blend modes
     are drawn by ArkUI `C-API` nodes into the surface's native texture producer. `Attribute::Blur` and
     `Attribute::BackdropBlur` pass through `native_blur_value(css_radius, scale)`, inverting ArkUI/Rosen's
     physical-pixel `ConvertRadiusToSigma(r) = 0.57735 * r + 0.5` mapping so native blur matches CSS `sigma = radius * scale`.
  2. **GPU effects** (`fill.rs`, `worker.rs` `Composite`): standalone fill shaders render directly into a child C
     `XComponent` surface. Content shaders, filter chains and transitions use a `BuilderNode` texture export
     into a `NativeImage`, then sample its external OES texture on the compositor worker. This follows the upstream
     split between native content recording and GPU effect presentation. On first enabling a fullscreen effect,
     public ArkUI asynchronous component capture supplies one actual shader input, matching upstream
     `Pictures` / `children_picture`. Pixel reading is asynchronous; the compositor normalizes and uploads
     owned RGBA bytes. The existing presentation-ready signal reveals this shader output before switching
     the native source to texture export. The initial input is released when NativeImage supplies its first
     texture; continuous GPU inputs require no CPU readback. Roots and dialogs keep their native display path until
     `EffectsPlan` requires an image input; configuring a navigation shader alone does not require export.
     Root pictures are bounded by the window viewport so an exiting toast or Sheet does not resize the
     whole-window buffer or change its capture padding; subtree pictures still include their painted overflow.
     A stable layout wrapper owns the content parent and sibling presentation surface. Attachment generations and
     worker release acknowledgement bound their lifetimes. The layout host remains mounted when capture starts
     or ends. It does not provide a preview image across native/texture producer changes. Shader
     programs adapt their vertex clip space to the top-left texture convention, avoiding a separate output-flip
     copy. Navigation retains a GPU texture of the old picture
     for the transition, just as upstream transitions retain their before image.
     Custom text, canvas ink, outlines, shadows and header glyphs use native `RenderNode` content modifiers
     (`paint_node.rs`). C custom-node draw events record one-shot commands via `DrawOnNode`; those recordings are not
     replayed by Rosen’s `DoFlushModifier` when a subtree changes renderer. A content modifier retains its draw
     callback, so renderer migration records the current ink without scroll tracking, subtree repaint loops or
     frame-count delays. Its property is invalidated only by actual content changes. The modifier is attached to its node
     before the property is attached, so Rosen assigns that property a live invalidation target.
     CSS background/mask gradients convert premultiplied stops into Drawing's straight-alpha shaders through
     `gradient.rs`; transparent limits and bounded alpha subdivision avoid dark fringes. Conic clipping preserves
     hard edges at the sweep seam. Canvas retains its separate interpolation semantics. Converted background
     shaders use the existing brush cache.
  3. **Surface `Scene` path** (`scene.rs`, `draw.rs`): subtrees requiring CSS `mask-image` (`masks[0]`, matching
     upstream mobile backends), multi-filter / backdrop-filter combinations, shader backdrop sampling, or blend modes
     unsupported natively are promoted into a minimal stable `Scene` root (`scene_root_for` keeps non-overflowing
     `mask-image` nodes on their own subtree and stops backdrop walks at the nearest ancestor whose opaque rounded-rect
     background covers the projected sample bounds). `Scene::prepare` builds the composition plan via `paint_plan()` /
     `build_paint_tree()`, commits processed state only on success under an RAII `preparing` guard, marks `Unsupported`
     requirements ineligible with one diagnostic, retries transient errors with bounded backoff (`0` / `100` / `500` ms),
     and unconditionally clears `scene_prepared` / `scene_root` on rollback. `nsh-compositor` reads exported NativeImage textures
     as bounded RGBA bitmaps, composites CPU masks / backdrop filters (`TileMode::Clamp`) and blends, runs any
     attached GLES passes, presents onto the `Scene` root wrapper's custom draw canvas, and logs throttled
     `[NSH] scene-stats` counters (active planes, readback bytes, upload bytes).
     Platform limitation: embedded separate hardware surfaces (`Video` / `ArkWeb` `XComponent`s) inside texture exports depend on
     system surface composition support; their inclusion must be checked on the target OS.
- **Typography** (`src/text/`): the engine thread shapes and measures paragraphs with `ohos-drawing-binding`
  (`FontCollection::shared()`, `Typography`) and hands recorded native drawing commands and selection geometry to the UI
  thread.
- **Controls and media** (`src/input/`, `src/scroll/`, `src/media/`, `src/interop/`): `Input` uses the system
  `TextInput` / `TextArea` BuilderNode; `Scroll` and `List` use native ArkUI `Scroll` (with on-demand `Refresh`);
  `WebView` uses `ArkWeb`; `Video` uses a C `XComponent` surface and an `AVPlayer` worker.
- **Alerts and action sheets** (`src/services/dialogs.rs`): Rust calls the bound window's
  `UIContext.showAlertDialog` / `showActionSheet` through N-API. ArkUI owns the entire layout, typography, colors,
  accessibility and animations; NSH does not build nodes or apply theme overrides. Actions keep their original
  indices; the first cancel action of a sheet becomes its system footer. ArkUI has no destructive button role,
  so destructive actions use the standard system appearance too. The queue advances after `onDidDisappear`.
  These system APIs expose no programmatic close operation: a displayed dialog belongs to its window and can
  outlive a surface reload/disposal until the user dismisses it or the window closes. Surface retirement
  invalidates its callbacks and queued requests; an orphaned dialog always permits system-back dismissal.
  Device tests resolve system buttons from `uitest dumpLayout`, then inject real input in screen pixels.
- **Navigation** (`src/navigation/`): on phones and tablets (`Os::Android`), HarmonyOS is a native-header platform, as iOS and Android: each `Screen` draws its own
  bar (back button, title) and places only the `headerLeft` / `headerTitle` / `headerRight` items in it; a screen's
  `header` slot (the bar on platforms without a native header) is never shown, as UIKit's and the Android toolbar's
  bars never place it. On `2in1`/PC desktop (`Os::Linux`), the backend reports `NO_NATIVE_HEADER` (`services/desktop.rs`). Screens and modals report `onInsets` as the other backends do: a screen's top inset is 0 below
  a visible, opaque header, else the safe area's top.
  Retained screens have a stable native wrapper before their content is mounted. ArkUI visibility applies to the
  screen content, while its wrapper carries presentation opacity and transforms. This keeps the hidden screen's
  host in the RS child list, so changing between ordinary display and texture export also synchronizes its zero
  opacity. Applying visibility to the host would remove it from that list: Rosen can then retain the previously
  visible page in the other renderer. Native content visibility still excludes hidden pages from hit testing and
  accessibility; no additional navigation state or retained page picture is needed.
- **Hit areas**: `hitSlop` and overflowing children widen `NODE_RESPONSE_REGION`, whose width and height are
  percentages of the node's size (`100` is the node itself), not ratios.
