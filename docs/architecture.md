# The HarmonyOS backend (ArkUI)

The library of this crate (`src/lib.rs`) renders NSH apps on HarmonyOS / OpenHarmony (API 20+, `arm64-v8a`) with ArkUI custom nodes
and lays text out with native `OH_Drawing_Typography`. Each `NshSurface` owns one `NodeContent`, one engine thread and
one QuickJS VM. How apps use it: [the README](../README.md), [embedding.md](embedding.md).

## Building and checking

The backend builds for `aarch64-unknown-linux-ohos` with the OpenHarmony NDK (API 20+); off `target_env = "ohos"` the
crate is empty. The environment cargo needs (the NDK's clang as `CC` and linker, its sysroot for bindgen, its
libclang) is the one the `nsh-platform-harmonyos` program's `src/sdk.rs` sets:

```sh
OHOS_NDK_HOME=… nsh package examples/counter --target harmonyos -v   # the whole path: runner, library, project
cargo check -p nsh-platform-harmonyos --target aarch64-unknown-linux-ohos --lib --features "backend dev"   # with the NDK's CC_* / linker set
```

Features:
- Default (`[]`): minimal API 20 Rust-only baseline (`OH_ArkUI_*` custom nodes, `OH_Drawing_Typography`,
  `NativeVSync`, `AVPlayer`, system `TextInput` / `TextArea`, without QuickJS or optional capability modules);
  the CLI enables only the individual features an app uses (`js`, `clipboard`, `webview`, `shader`, `updater`,
  `speech`, `editor`, `rich-editor`, `plot`, `term`, `highlight`, `math`, `emoji-picker`, `zlib`, `crypto`,
  `websocket`).
- `backend`: full API 20 runtime feature set (for embedders and fallback/development runners).
- `dev`: includes `backend` plus the `nsh dev` hot-reload client and device test agent.
- `api-23`: native accessibility providers, state descriptions and reduced-motion observation.
- `api-26` includes `api-23`, named custom accessibility actions and, with `dev`, ArkUI pointer injection.

## On NSH's extension points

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

## Architecture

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
  Quit retires the engine before removing its files. The CLI stops the host and removes its reverse forward.
  With `api-26`, held touches use ArkUI pointer events in the main window. Both agents use NSH's `drag_path`
  and the upstream `Agent` owns the pointer between steps.
- **Attached tests** use the dev protocol's `Attachable` event. A device-side NSH `Worker` drives the live
  `Model` through `Native` in `src/render/mount/testing/attached.rs`. Only native operations run on the ArkUI
  thread. The app retains its storage, network, clipboard and clock. The worker survives a dev server reconnect
  and the model observes subsequent builds.
- **Shaders and composition** (`src/render/shader/`, `src/render/composition/`, `src/interop/`): a per-surface
  `nsh-compositor` worker thread owns an EGL / GLES 3 (`glow`) context and renders outside the ArkUI UI thread across
  three lanes:
  1. **Native ArkUI content**: standard views, transforms, opacity, single blur / backdrop-blur and native blend modes
     are drawn by ArkUI `C-API` nodes into the surface's native texture producer. `Attribute::Blur` and
     `Attribute::BackdropBlur` pass through `native_blur_value(css_radius, scale)`, inverting ArkUI/Rosen's
     physical-pixel `ConvertRadiusToSigma(r) = 0.57735 * r + 0.5` mapping so native blur matches CSS `sigma = radius * scale`.
     A single non-repeating linear `mask-image` on a plain `View` or `Scroll` isolates the view and its children
     with ArkUI `SRC_OVER` + `OFFSCREEN`. The last foreground modifier draws the gradient with `DstIn` in
     the view's local bounds. Scrolling moves the children under the retained mask without exporting textures.
     When a `Scene` owns the subtree, it applies the mask once and the native foreground mask is disabled.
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
  3. **Surface `Scene` path** (`scene.rs`, `draw.rs`): subtrees with masks outside the native path (including
     masks combined with filters, shadows, unclipped border radii or custom clips), multi-filter / backdrop-filter combinations, shader backdrop sampling, or blend modes
     unsupported natively are promoted into a minimal stable `Scene` root (`scene_root_for` keeps non-overflowing
     `mask-image` nodes on their own subtree and stops backdrop walks at the nearest ancestor whose opaque rounded-rect
     background covers the projected sample bounds). `Scene::prepare` builds the composition plan via `paint_plan()` /
     `build_paint_tree()`, commits processed state only on success under an RAII `preparing` guard, marks `Unsupported`
     requirements ineligible with one diagnostic, retries transient errors with bounded backoff (`0` / `100` / `500` ms),
     and unconditionally clears `scene_prepared` / `scene_root` on rollback. `nsh-compositor` reads exported NativeImage textures
     as bounded RGBA bitmaps, composites CPU masks / backdrop filters (`TileMode::Clamp`) and blends, runs any
     attached GLES passes, and logs throttled `[NSH] scene-stats` counters (active planes, readback bytes, upload bytes).
     A `Scene` root creates a retained `PaintNode` on its wrapper when the first bitmap arrives. It replays
     that bitmap when an ancestor switches to or from texture export for a screen effect. New frames and
     leaving the scene invalidate the modifier so the wrapper cannot keep a stale picture. When a GPU
     input re-enters a scene with no CPU copy, the worker reads its latest resolved texture once, even if
     the producer is static. Subsequent readbacks follow producer updates.
     Platform limitation: embedded separate hardware surfaces (`Video` / `ArkWeb` `XComponent`s) inside texture exports depend on
     system surface composition support; their inclusion must be checked on the target OS.
- **Typography** (`src/text/`): the engine thread shapes and measures paragraphs with `ohos-drawing-binding`
  (`FontCollection::shared()`, `Typography`) and hands recorded native drawing commands and selection geometry to the UI
  thread.
- **Controls and media** (`src/input/`, `src/scroll/`, `src/media/`, `src/interop/`): `Input` uses the system
  `TextInput` / `TextArea` BuilderNode; `Scroll` and `List` use native ArkUI `Scroll` (with on-demand `Refresh`);
  `WebView` uses `ArkWeb`; `Video` uses a C `XComponent` surface and an `AVPlayer` worker. Focused non-native custom
  views that listen with `onTextInput` attach an OpenHarmony InputMethodFramework (`@ohos.inputMethod`, `NativeIme.ets`)
  session on focus so IME-composed text (`onCompositionChange` / `onTextInput`) and soft-keyboard editing keys work
  alongside direct hardware keystrokes, yielding IMF ownership automatically when focus moves to a native `Input`.
- **Alerts and action sheets** (`src/services/dialogs.rs`, `src/services/dialog_policy.rs`, `arkts/.../NativeAlerts.ets`):
  Rust presents alerts through `UIContext.getPromptAction().openCustomDialog` (`AlertDialogV2` / `CustomContentDialogV2`,
  with a scrollable fallback above 4 buttons) and action sheets through `UIContext.openBindSheet` (`showClose: false`,
  scrollable action list, separated cancel card). Default-themed apps keep native ArkUI styling; custom `Command::Tokens`
  themes map surface, text, primary (with WCAG 3:1 contrast guard) and destructive accents. Input alerts (`input`) focus
  and apply `selectAll` / caret placement, enforce `required`, and submit the last `"default"` action on Return; alerts
  without an input place initial focus on the last `"default"` (else `"cancel"`, never `"destructive"`) button. The
  queue advances after `onDidDisappear`, and native dialogs support programmatic closing (`closeCustomDialog` /
  `closeBindSheet`) as well as surface retirement cleanup.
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

## Platform limitations

- **Hardware surfaces inside texture exports**: Embedded separate hardware surfaces (`Video` / `ArkWeb`
  `XComponent`s) inside GPU texture exports or `Scene` captures depend on system surface composition support and
  must be checked on the target OS.
