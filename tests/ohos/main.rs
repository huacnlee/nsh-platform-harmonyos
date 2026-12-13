//! Host-side checks for OHOS geometry, motion and native ownership protocols.

extern crate self as ohos_arkui_binding;
use native_ownership::{common, component, event, render, types};
mod native_ownership;

#[path = "../../src/accessibility/value.rs"]
mod accessibility_value;
#[path = "../../src/accessibility/action_descriptions.rs"]
mod action_descriptions;
#[path = "../../src/render/composition/blend.rs"]
mod composite_blend;
#[path = "../../src/render/composition/geometry.rs"]
#[allow(dead_code)]
mod composite_geometry;
#[path = "../../src/render/effects.rs"]
#[allow(dead_code)]
mod effects;
#[path = "../../src/app/features.rs"]
#[allow(unreachable_pub)]
mod features;
#[path = "../../src/render/geometry.rs"]
mod geometry;
#[path = "../../src/render/gpu/helpers.rs"]
#[allow(dead_code)]
mod gpu;
#[path = "../../src/render/gradient.rs"]
mod gradient;
#[path = "../../src/media/request.rs"]
mod image_request;
#[path = "../../src/navigation/motion.rs"]
mod navigation_motion;
#[path = "../../src/scroll/motion.rs"]
mod scroll_motion;
mod selection;
#[path = "../../src/render/shader/navigation.rs"]
mod shader_navigation;
#[cfg(unix)]
#[path = "../../src/media/video/source.rs"]
mod video_source;

#[path = "../../src/app/dev/presentation.rs"]
mod dev_presentation;

#[path = "../../src/input/editor_state.rs"]
#[allow(dead_code)]
mod editor_state;

#[path = "../../src/input/intercept.rs"]
#[allow(dead_code)]
mod input_intercept;

#[path = "../../src/services/executor.rs"]
mod executor;

#[path = "../../src/media/video/controls.rs"]
mod video_controls;

#[path = "../../src/render/keyboard_avoid.rs"]
mod keyboard_avoid;

#[path = "../../src/render/shadow_geometry.rs"]
mod shadow_geometry;

#[path = "../../src/render/frame_clock.rs"]
mod frame_clock;

#[path = "../../src/app/chunks/preload.rs"]
mod chunks;

#[path = "../../src/app/preboot.rs"]
#[allow(dead_code)]
mod preboot;

#[path = "../../src/render/transition.rs"]
#[allow(dead_code)]
mod transition;

#[path = "../../src/services/system/core.rs"]
#[allow(dead_code)]
mod system;

#[path = "../../src/media/web_evaluation.rs"]
mod web_evaluation;

#[path = "../../src/app/frame_rate/core.rs"]
#[allow(dead_code)]
mod frame_rate;

#[path = "../../src/render/composition/mailbox.rs"]
#[allow(dead_code)]
mod composition_mailbox;

#[path = "../../src/media/video/mailbox.rs"]
#[allow(dead_code)]
mod video_mailbox;

#[path = "../../src/render/composition/scene_policy.rs"]
#[allow(dead_code)]
mod scene_policy;

#[path = "../../src/services/desktop/core.rs"]
#[allow(dead_code)]
mod desktop;

#[path = "../../src/text/family.rs"]
mod text_family;

#[path = "../../src/text/layout_geometry.rs"]
mod text_layout_geometry;

#[path = "../../src/render/canvas_render/spec.rs"]
mod canvas_render;

#[path = "../../src/media/web_downloads.rs"]
#[allow(dead_code)]
mod web_downloads;

#[path = "../../src/media/web_scheme.rs"]
mod web_scheme;

#[path = "../../src/extensions/core.rs"]
#[allow(dead_code, unreachable_pub)]
mod extensions;

#[path = "../../src/services/network_monitor/core.rs"]
#[allow(dead_code)]
mod network_monitor;

#[path = "../../src/services/net/transport.rs"]
#[allow(dead_code)]
mod net;

#[path = "../../src/services/speech/registry.rs"]
#[allow(dead_code)]
mod speech;

mod services {
    pub(crate) use super::desktop;
}

#[path = "../../src/input/pan.rs"]
#[allow(dead_code)]
mod pan;

#[path = "../../src/input/wheel.rs"]
#[allow(dead_code)]
mod wheel;

#[path = "../../src/render/canvas_cache.rs"]
mod canvas_cache;

#[test]
fn target_env_ohos_only_in_lib_rs() {
    use std::path::{Path, PathBuf};

    fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("read src dir") {
            let path = entry.expect("dir entry").path();
            if path.is_dir() {
                collect_rs_files(&path, out);
            } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
                out.push(path);
            }
        }
    }

    fn strip_comments(src: &str) -> String {
        let bytes = src.as_bytes();
        let mut out = String::with_capacity(src.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                i += 2;
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            } else if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
                i += 2;
                let mut depth = 1usize;
                while i < bytes.len() && depth > 0 {
                    if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
                        depth += 1;
                        i += 2;
                    } else if bytes[i] == b'*' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                        depth -= 1;
                        i += 2;
                    } else {
                        if bytes[i] == b'\n' {
                            out.push('\n');
                        }
                        i += 1;
                    }
                }
            } else if bytes[i] == b'r' {
                let start = i;
                let mut j = i + 1;
                while j < bytes.len() && bytes[j] == b'#' {
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b'"' {
                    let hashes = j - (i + 1);
                    j += 1;
                    while j < bytes.len() {
                        if bytes[j] == b'"'
                            && j + hashes < bytes.len()
                            && bytes[j + 1..=j + hashes].iter().all(|&b| b == b'#')
                        {
                            j += 1 + hashes;
                            break;
                        }
                        j += 1;
                    }
                    out.push_str(&src[start..j]);
                    i = j;
                } else {
                    out.push('r');
                    i += 1;
                }
            } else if bytes[i] == b'"' {
                let start = i;
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i = (i + 2).min(bytes.len());
                    } else if bytes[i] == b'"' {
                        i += 1;
                        break;
                    } else {
                        i += 1;
                    }
                }
                out.push_str(&src[start..i]);
            } else if bytes[i] == b'\'' {
                let start = i;
                if i + 3 < bytes.len() && bytes[i + 1] == b'\\' && bytes[i + 3] == b'\'' {
                    i += 4;
                } else if i + 2 < bytes.len() && bytes[i + 2] == b'\'' {
                    i += 3;
                } else {
                    i += 1;
                }
                out.push_str(&src[start..i]);
            } else {
                let ch = src[i..].chars().next().expect("valid utf-8");
                out.push(ch);
                i += ch.len_utf8();
            }
        }
        out
    }

    let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let lib_rs = src_dir.join("lib.rs");
    let mut files = Vec::new();
    collect_rs_files(&src_dir, &mut files);
    files.sort();

    let mut violations = Vec::new();
    for path in files {
        let content = std::fs::read_to_string(&path).expect("read rs file");
        let code = strip_comments(&content);
        if path == lib_rs {
            let matches: Vec<_> = code
                .lines()
                .enumerate()
                .filter(|(_, line)| line.contains("target_env"))
                .collect();
            assert_eq!(
                matches.len(),
                1,
                "src/lib.rs should contain only the crate-level `#![cfg(target_env = \"ohos\")]` gate, found: {matches:?}"
            );
            assert_eq!(matches[0].1.trim(), "#![cfg(target_env = \"ohos\")]");
            continue;
        }
        for (idx, line) in code.lines().enumerate() {
            if line.contains("target_env") {
                let rel = path.strip_prefix(&src_dir).unwrap_or(&path);
                violations.push(format!(
                    "src/{}:{}: {}",
                    rel.display(),
                    idx + 1,
                    line.trim()
                ));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "found `target_env` gates outside src/lib.rs; split pure host-testable logic into a separate submodule instead:\n{}",
        violations.join("\n")
    );
}

#[cfg(test)]
mod review79 {
    use super::editor_state;
    use std::fs;
    use std::path::{Path, PathBuf};

    fn resolve_node_with_strip_types() -> Option<PathBuf> {
        let candidates = [
            PathBuf::from("node"),
            PathBuf::from("/Applications/DevEco-Studio.app/Contents/tools/node/bin/node"),
        ];
        for bin in candidates {
            if bin.is_absolute() && !bin.is_file() {
                continue;
            }
            let ok = std::process::Command::new(&bin)
                .args([
                    "-e",
                    "process.exit(typeof require('node:module').stripTypeScriptTypes === 'function' ? 0 : 42)",
                ])
                .output()
                .is_ok_and(|out| out.status.success());
            if ok {
                return Some(bin);
            }
        }
        if std::env::var_os("NSH_REQUIRE_NODE_STRIP_TYPES").is_some() {
            panic!(
                "Node.js with module.stripTypeScriptTypes (Node >= 22.13) is required when \
                 NSH_REQUIRE_NODE_STRIP_TYPES=1"
            );
        }
        eprintln!("skipping ArkTS Node contract tests: Node with stripTypeScriptTypes unavailable");
        None
    }

    fn run_node_script(label: &str, script: &str) {
        let Some(node_bin) = resolve_node_with_strip_types() else {
            return;
        };
        let output = std::process::Command::new(node_bin)
            .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")))
            .args(["-e", script])
            .output()
            .expect(label);
        assert!(
            output.status.success(),
            "{label} failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn respects_paste_max_size_for_documents() {
        let path = std::env::temp_dir().join(format!("review79-{}-doc.pdf", std::process::id()));
        let _ = fs::remove_file(&path);
        let f = fs::File::create_new(&path).unwrap();
        f.set_len(49 * 1024 * 1024).unwrap();
        let mut paste = nsh_core::PasteEvent::default();
        paste.uris.push(format!("file://{}", path.display()));
        editor_state::populate_pasted_files(&mut paste, None, Some(64 * 1024 * 1024));
        fs::remove_file(path).unwrap();
        assert_eq!((paste.files.len(), paste.too_large.len()), (1, 0));
    }

    #[test]
    fn never_substitutes_local_bytes_for_another_provider() {
        let path = std::env::temp_dir().join(format!("review79-{}-own.txt", std::process::id()));
        let _ = fs::remove_file(&path);
        let mut f = fs::File::create_new(&path).unwrap();
        std::io::Write::write_all(&mut f, b"local fixture").unwrap();
        let mut paste = nsh_core::PasteEvent::default();
        paste
            .uris
            .push(format!("file://other.provider{}", path.display()));
        editor_state::populate_pasted_files(&mut paste, None, None);
        fs::remove_file(path).unwrap();
        assert!(
            paste.files.is_empty(),
            "unexpected local file: {:?}",
            paste.files
        );
    }

    #[cfg(unix)]
    #[test]
    fn reads_duped_fd_paste_and_closes_unused_fds_on_drop() {
        use std::os::fd::IntoRawFd;

        let path = std::env::temp_dir().join(format!("review79-{}-fd.txt", std::process::id()));
        let _ = fs::remove_file(&path);
        fs::write(&path, b"fd-paste-body").unwrap();

        let fd = fs::File::open(&path).unwrap().into_raw_fd();
        let json =
            serde_json::json!([{ "name": "fd.txt", "mime": "", "size": 13, "fd": fd }]).to_string();
        let mut paste = nsh_core::PasteEvent::default();
        editor_state::populate_pasted_files(&mut paste, Some(&json), Some(64));
        assert_eq!(paste.files.len(), 1);
        assert_eq!(paste.files[0].mime, "text/plain");
        assert_eq!(paste.files[0].data, b"fd-paste-body");

        // Verify dropping an unconsumed PastedFilesPayload closes its FD cleanly.
        let fd_unused = fs::File::open(&path).unwrap().into_raw_fd();
        let payload = editor_state::PastedFilesPayload::new(Some(
            serde_json::json!([{ "name": "fd.txt", "mime": "", "size": 13, "fd": fd_unused }])
                .to_string(),
        ));
        assert!(payload.is_some());
        drop(payload);
        if Path::new("/dev/fd").is_dir() {
            assert!(fs::metadata(format!("/dev/fd/{fd_unused}")).is_err());
        }
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn napi_index_d_ts_declarations_are_in_sync_with_rust_and_nsh_host() {
        run_node_script(
            "napi Index.d.ts sync check",
            r#"
const fs = require('node:fs');
const path = require('node:path');
const assert = require('node:assert/strict');
const camel = (s) => s.replace(/_([a-z0-9])/g, (_, c) => c.toUpperCase());

const dts = fs.readFileSync('arkts/src/main/cpp/types/libnsh_platform_harmonyos/Index.d.ts', 'utf8');
const sdkRs = fs.readFileSync('src/interop/sdk.rs', 'utf8');
const entryRs = fs.readFileSync('src/app/entry.rs', 'utf8');
const hostSrc = fs.readFileSync('arkts/src/main/ets/core/NshHost.ets', 'utf8');

// 1. Verify every #[napi(object)] struct & field in sdk.rs exists in Index.d.ts.
const dtsIfaces = new Map();
for (const m of dts.matchAll(/^export interface (\w+)\s*\{([\s\S]*?)^\}/gm)) {
  const fields = [...m[2].matchAll(/^\s*(\w+)\??\s*:/gm)].map((f) => f[1]);
  dtsIfaces.set(m[1], new Set(fields));
}
let objCount = 0;
for (const m of sdkRs.matchAll(/#\[napi\(object\)\]\s*[\s\S]*?struct\s+(\w+)\s*\{([\s\S]*?)^\}/gm)) {
  objCount += 1;
  const fields = dtsIfaces.get(m[1]);
  assert.ok(fields, `Index.d.ts missing interface ${m[1]}`);
  for (const f of m[2].matchAll(/^\s*pub\s+(\w+)\s*:/gm)) {
    const cf = camel(f[1]);
    assert.ok(fields.has(cf), `Index.d.ts ${m[1]} missing field ${cf}`);
  }
}
assert.ok(objCount >= 10, `expected >= 10 napi objects, got ${objCount}`);

// 2. Verify every #[napi] fn in entry.rs & sdk.rs exists in Index.d.ts, and every NshNativeModule method exists.
const dtsFns = new Set([...dts.matchAll(/^export declare function (\w+)\(/gm)].map((m) => m[1]));
let fnCount = 0;
for (const src of [entryRs, sdkRs]) {
  for (const m of src.matchAll(/#\[napi\]\s*(?:#\[[^\]]+\]\s*)*(?:pub(?:\([^)]*\))?\s+)?fn\s+(\w+)\s*\(/gm)) {
    fnCount += 1;
    const cf = camel(m[1]);
    assert.ok(dtsFns.has(cf), `Index.d.ts missing function ${cf}`);
  }
}
assert.ok(fnCount >= 25, `expected >= 25 napi fns, got ${fnCount}`);

const modMatch = hostSrc.match(/interface NshNativeModule \{[\s\S]*?\n\}/);
assert.ok(modMatch, 'NshNativeModule not found in NshHost.ets');
const methods = [...modMatch[0].matchAll(/^\s*(nsh[A-Za-z0-9_]+)\??\s*\(/gm)].map((m) => m[1]);
assert.ok(methods.length >= 25);
for (const method of methods) {
  assert.ok(dtsFns.has(method), `Index.d.ts missing NshHost method ${method}`);
}

// 3. When DevEco TypeScript is installed, strict type-check Index.d.ts against NshHost's methods.
const tsPath = '/Applications/DevEco-Studio.app/Contents/sdk/default/openharmony/ets/build-tools/ets-loader/node_modules/typescript';
if (fs.existsSync(tsPath)) {
  const ts = require(tsPath);
  const indexPath = path.resolve('arkts/src/main/cpp/types/libnsh_platform_harmonyos/Index.d.ts');
  const dir = path.dirname(indexPath);
  const globalsPath = path.join(dir, '__check_globals.d.ts');
  const consumerPath = path.join(dir, '__check_consumer.ts');
  const consumerSrc = `
import type { Batch, EditorSettings, EditorCommand, EditorEvent, HostInit, HostCommand, TabBarContext } from "./Index";
import type * as NativeIndex from "./Index";
declare const batch: Batch; declare const mod: typeof NativeIndex; declare const init: HostInit;
const _ed: EditorSettings = batch.editors[0];
const _cmd: EditorCommand = batch.commands[0];
const _ev: EditorEvent = { kind: "selection", x: 0, y: 0, text: "", count: 0, start: 0, end: 0, width: 0, height: 0 };
const _sid: number = mod.nshCreateSession(init, 1, {}, (_b: Batch) => {}, (_c: HostCommand) => {}, (_ctx: TabBarContext) => ({}), (_cb: { frame(timestamp: number): boolean }) => (_req: object) => {}, (_winId: number): number | undefined => 0);
${methods.map((m, idx) => `const _fn_${idx} = mod.${m};`).join('\n')}
void _ed; void _cmd; void _ev; void _sid;
`;
  const opts = { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ESNext, strict: true, noEmit: true, skipLibCheck: true };
  const host = ts.createCompilerHost(opts);
  const origRead = host.readFile.bind(host);
  const origExists = host.fileExists.bind(host);
  host.readFile = (f) => f === globalsPath ? 'declare class FrameNode {}\ndeclare class NodeContent {}\n' : f === consumerPath ? consumerSrc : origRead(f);
  host.fileExists = (f) => f === globalsPath || f === consumerPath || origExists(f);
  const diags = ts.getPreEmitDiagnostics(ts.createProgram([globalsPath, indexPath, consumerPath], opts, host));
  assert.equal(diags.length, 0, diags.map((d) => ts.flattenDiagnosticMessageText(d.messageText, '\n')).join('\n'));
}
"#,
        );
    }

    #[test]
    fn arkts_editor_mobile_menu_and_multidisplay_contracts() {
        run_node_script(
            "ArkTS contract test",
            r#"
const fs = require('node:fs');
const assert = require('node:assert/strict');
const { stripTypeScriptTypes } = require('node:module');

const readEts = (rel) => fs.readFileSync('arkts/src/main/ets/' + rel + '.ets', 'utf8');
function sliceBetween(src, from, until) {
  const a = src.indexOf(from);
  const b = src.indexOf(until, a + from.length);
  assert.ok(a >= 0 && b > a, 'Missing marker: ' + from + ' .. ' + until);
  return src.slice(a, b);
}

(async () => {
  // 1. NativeEditors.ets: commitComposition clips via planEdit to maxLength.
  const edSrc = readEts('features/NativeEditors');
  const noop = () => {};
  const Editor = new Function(stripTypeScriptTypes(
    sliceBetween(edSrc, 'function digitsOnly(', 'function inputType(') +
    'class Editor {\n' +
    sliceBetween(edSrc, '  private planEdit(', '  private planReplace(') +
    sliceBetween(edSrc, '  commitComposition(discardComposed', '  insertText(inserted:') +
    '\n}'
  ) + '\nreturn Editor;')();
  const edEvents = [];
  const editor = Object.assign(new Editor(), {
    settings: { maxLength: 3, keyboard: 'text', editable: true },
    context: {}, closed: false, preview: '', text: 'ab', selStart: 2, selEnd: 2,
    userContextVersion: 0, canEdit: () => true, isSink: () => false, pushUndoState: noop,
    refresh: noop, scheduleSize: noop, applyEditorSelection: noop,
    emit: (...args) => edEvents.push(args),
  });
  editor.testCompose('中文');
  editor.commitComposition();
  assert.equal(editor.text, 'ab中');
  assert.equal(editor.selEnd, 3);
  assert.deepEqual(edEvents.filter((e) => e[0] === 'change'), [['change', 'ab中']]);

  // 2. NativeMobileMenus.ets: rejected openMenu never emits open; late dismissal does not close second menu.
  const menuSrc = readEts('core/NativeMobileMenus');
  const Menu = new Function('Placement', 'ComponentContent', 'wrapBuilder', 'mobileMenuBuilder',
    stripTypeScriptTypes('class Menu {\n' +
      sliceBetween(menuSrc, '  protected openPopup(', '  testIsAnimating(): boolean {\n    return !this.closed') +
      sliceBetween(menuSrc.slice(menuSrc.indexOf('export class NativeContextMenu')), '  protected anchorFrameNode()', '  private parsePoint(') +
      '\n}') + '\nreturn Menu;'
  )({ BottomLeft: 0 }, class { dispose() {} }, noop, noop);
  const makeMenu = (openMenu) => {
    const events = [];
    const menu = Object.assign(new Menu(), {
      ui: { getPromptAction: () => ({ openMenu, closeMenu: async () => {} }) },
      node: { getUniqueId: () => 1 }, closed: false, disabled: false, items: [{ id: 'a' }],
      generation: 0, closingLeases: new Set(), isOpenRequested: true,
      context: { emit: (name) => events.push(name) },
    });
    return { menu, events };
  };
  const tick = () => new Promise((r) => setImmediate(r));
  const m1 = makeMenu(() => Promise.reject(new Error('rejected')));
  m1.menu.openPopup();
  await tick();
  assert.deepEqual(m1.events, ['close']);

  const cbs = [];
  const m2 = makeMenu(async (_, __, opts) => { cbs.push(opts); });
  m2.menu.openPopup();
  await tick();
  m2.menu.isOpenRequested = false;
  m2.menu.closePopup();
  m2.menu.isOpenRequested = true;
  m2.menu.openPopup();
  await tick();
  cbs[0].onDisappear();
  await tick();
  assert.deepEqual({ events: m2.events, requested: m2.menu.isOpenRequested, live: m2.menu.testIsOpen() },
    { events: ['open', 'open'], requested: true, live: true });

  // 3. NativeDesktop.ets: dual-display mixed-DPI layout, monotonic cache, and unknown displayHex rejection.
  const utilsSrc = readEts('desktop/DesktopMenuUtils');
  const desktopSrc = readEts('desktop/NativeDesktop');
  const fnvFn = new Function(stripTypeScriptTypes(
    utilsSrc.slice(utilsSrc.indexOf('const FNV_OFFSET_64')).replace('export function fnv1a64Hex', 'function fnv1a64Hex')
  ) + '\nreturn fnv1a64Hex;')();

  const screen11 = { id: 11, x: 0, y: 0, width: 3840, height: 2160, densityPixels: 2.0 };
  const screen0 = { id: 0, x: 192, y: 2160, width: 3120, height: 2080, densityPixels: 2.0 };
  const screenMixed = { id: 2, x: 3840, y: 0, width: 1920, height: 1080, densityPixels: 1.0 };
  let getAllImpl = async () => [screen11, screen0];
  let primaryImpl = () => screen11;
  const mockDisplay = {
    getAllDisplays: () => getAllImpl(),
    getPrimaryDisplaySync: () => primaryImpl(),
    getDefaultDisplaySync: () => primaryImpl(),
    getDisplayByIdSync: (id) => {
      const s = [screen11, screen0, screenMixed].find((d) => d.id === id);
      if (!s) throw new Error('missing');
      return s;
    },
  };
  let hostNotified = 0;
  const api = new Function('display', 'fnv1a64Hex', 'activeDesktopHosts', 'deviceInfo', 'window', 'resolveSubWindowZLevel', 'NodeContent', 'SubWindowPageBridge', 'LocalStorage', 'NSH_SUBWINDOW_BRIDGE_KEY', 'NSH_SUBWINDOW_ROUTE', stripTypeScriptTypes(
    sliceBetween(desktopSrc, 'function normalizeExplicitDisplayId(', 'interface WindowChromeState') +
    sliceBetween(desktopSrc, 'async function applyWindowBoundsHelper(', 'function applyTitleBarAndFrameHelper(') +
    'class MainLaunchHost {\n' +
    sliceBetween(desktopSrc, '  private computeMainTargetSizePx(', '  private async centerWindow(') +
    '\n}\n' +
    'class RealSubHost {\n' +
    sliceBetween(desktopSrc, '  open(cmd: WireCommand): void {', '  setAttributes(cmd: WireCommand): void {') +
    sliceBetween(desktopSrc, '  private cancelFocusableRestore(): void {', '  private scheduleFocusableRestore(') +
    sliceBetween(desktopSrc, '  private enqueue(task: () => Promise<void>): void {', '  private async computeInitialRect(') +
    sliceBetween(desktopSrc, '  private async openInternal(', '  private subscribe(') +
    '\n}'
  ) + '\nreturn { computeLogicalDisplayLayouts, globalPxToLogicalFromLayouts, logicalToGlobalPxFromLayouts, refreshLogicalDisplayLayouts, resolveTargetDisplay, displayIdHex, applyWindowBoundsHelper, moveWindowToGlobalPx, MainLaunchHost, RealSubHost };')(
    mockDisplay,
    fnvFn,
    [{ onDisplayLayoutsUpdated: () => { hostNotified += 1; } }],
    { sdkApiVersion: 26 },
    { ModalityType: { WINDOW_MODALITY: 0 } },
    () => 0,
    class {},
    class {},
    class { setOrCreate() {} },
    'bridge',
    'route',
  );

  // Dual-display HarmonyOS PC topology: Screen 11 (3840x2160 @ 0,0) + Screen 0 (3120x2080 @ 192,2160).
  const pcLayouts = api.computeLogicalDisplayLayouts([screen11, screen0], 11);
  assert.equal(pcLayouts.length, 2);
  assert.deepEqual([pcLayouts[0].lx, pcLayouts[0].ly, pcLayouts[0].lw, pcLayouts[0].lh], [0, 0, 1920, 1080]);
  assert.deepEqual([pcLayouts[1].lx, pcLayouts[1].ly, pcLayouts[1].lw, pcLayouts[1].lh], [96, 1080, 1560, 1040]);
  const ptOn0 = api.globalPxToLogicalFromLayouts(pcLayouts, 392, 2360, 0, { vp2px: () => 2 });
  assert.deepEqual(ptOn0, { x: 196, y: 1180 });
  const back0 = api.logicalToGlobalPxFromLayouts(pcLayouts, ptOn0.x, ptOn0.y, undefined, 11, { vp2px: () => 2 });
  assert.equal(back0.screen.id, 0);
  assert.deepEqual([back0.gx, back0.gy], [392, 2360]);

  // Mixed-DPI topology (2.0x + 1.0x): zero overlap and bijective round-trip.
  const mixed = api.computeLogicalDisplayLayouts([screen11, screenMixed], 11);
  assert.deepEqual([mixed[1].lx, mixed[1].ly, mixed[1].lw, mixed[1].lh], [1920, 0, 1920, 1080]);
  const ptMixed = api.globalPxToLogicalFromLayouts(mixed, 4040, 200, 2, { vp2px: () => 2 });
  assert.deepEqual(ptMixed, { x: 2120, y: 200 });
  const backMixed = api.logicalToGlobalPxFromLayouts(mixed, ptMixed.x, ptMixed.y, undefined, 11, { vp2px: () => 2 });
  assert.equal(backMixed.screen.id, 2);
  assert.equal(backMixed.scale, 1.0);
  assert.deepEqual([backMixed.gx, backMixed.gy], [4040, 200]);

  // Unknown explicit displayHex MUST throw instead of silently falling back to Display 0.
  assert.throws(
    () => api.logicalToGlobalPxFromLayouts(pcLayouts, 100, 100, 'deadbeefdeadbeef', 0, { vp2px: () => 2 }),
    /target display deadbeefdeadbeef is unavailable/,
  );
  await assert.rejects(
    () => api.resolveTargetDisplay('deadbeefdeadbeef', 0),
    /target display deadbeefdeadbeef is unavailable/,
  );

  // Valid explicit displayHex resolves exact display; failed getAllDisplays never wipes cache.
  const hex11 = api.displayIdHex('display-11');
  const resolved11 = await api.resolveTargetDisplay(hex11, 0);
  assert.equal(resolved11.id, 11);
  assert.ok(hostNotified >= 1);
  getAllImpl = async () => { throw new Error('transient ipc failure'); };
  const afterErr = await api.refreshLogicalDisplayLayouts();
  assert.equal(afterErr.length, 2);
  assert.equal(afterErr[0].id, 11);

  // 4. Fix #3: partial setBounds move on straddling mixed-DPI displays preserves omitted axis & display scale.
  getAllImpl = async () => [screen11, screenMixed];
  await api.refreshLogicalDisplayLayouts();
  const moveCalls = [];
  const straddleWin = {
    getWindowProperties: () => ({
      displayId: 2,
      globalDisplayRect: { left: 3740, top: 200, width: 800, height: 600 },
      windowRect: { left: -100, top: 200, width: 800, height: 600 },
    }),
    moveWindowToGlobal: async (x, y, opt) => { moveCalls.push({ x, y, opt }); },
    moveWindowToGlobalDisplay: async (x, y) => { moveCalls.push({ globalX: x, globalY: y }); },
    moveWindowTo: async (x, y) => { moveCalls.push({ localX: x, localY: y }); },
  };
  const movedY = await api.applyWindowBoundsHelper(straddleWin, { vp2px: () => 2 }, 'normal', undefined, 220);
  assert.equal(movedY, true);
  assert.deepEqual(moveCalls, [{ x: -100, y: 220, opt: { displayId: 2 } }]);
  moveCalls.length = 0;
  const movedX = await api.applyWindowBoundsHelper(straddleWin, { vp2px: () => 2 }, 'normal', 2020, undefined);
  assert.equal(movedX, true);
  assert.deepEqual(moveCalls, [{ x: 100, y: 200, opt: { displayId: 2 } }]);

  // 5. Fix #2: failed SubWindowHost.open rolls back registration, cleans partial win, and notifies Rust.
  const SubHost = new Function(stripTypeScriptTypes(
    'class SubHost {\n' +
    sliceBetween(desktopSrc, '  open(cmd: WireCommand): void {', '  setAttributes(cmd: WireCommand): void {') +
    sliceBetween(desktopSrc, '  private cancelFocusableRestore(): void {', '  private scheduleFocusableRestore(') +
    sliceBetween(desktopSrc, '  private enqueue(task: () => Promise<void>): void {', '  private async computeInitialRect(') +
    '\n}'
  ) + '\nreturn SubHost;')();
  const origWarn = console.warn;
  const warned = [];
  console.warn = (...args) => warned.push(args.join(' '));
  try {
    const subWindows = new Map();
    const emitted = [];
    let lifecycleCount = 0;
    const owner = {
      onSubWindowRemoved: (id) => subWindows.delete(id),
      emitEvent: (kind, payload) => emitted.push([kind, payload]),
      notifySubWindowLifecycleChanged: () => { lifecycleCount += 1; },
    };

    // (a) Throws before creating native window (e.g. unplugged explicit displayHex).
    const hostA = Object.assign(new SubHost(), {
      windowId: 42, owner, queue: Promise.resolve(), destroyed: false, closingByHost: false,
      unsubscribe: () => {},
      openInternal: async (cmd) => { await api.resolveTargetDisplay(cmd.display, 0); },
    });
    subWindows.set(42, hostA);
    hostA.open({ op: 'openSubWindow', windowId: 42, display: 'deadbeefdeadbeef' });
    await hostA.queue;
    assert.equal(hostA.destroyed, true);
    assert.equal(subWindows.has(42), false);
    assert.deepEqual(emitted, [['sub-window-destroyed', '{"windowId":42}']]);
    assert.equal(lifecycleCount, 1);

    // (b) Throws after creating partial native window: unsubscribes, destroys, and notifies Rust.
    let unsubCount = 0;
    let destroyCount = 0;
    const partialWin = { destroyWindow: async () => { destroyCount += 1; } };
    const hostB = Object.assign(new SubHost(), {
      windowId: 43, owner, queue: Promise.resolve(), destroyed: false, closingByHost: false,
      unsubscribe: (w) => { if (w === partialWin) unsubCount += 1; },
      openInternal: async function () {
        this.win = partialWin;
        this.ui = {};
        this.pageBridge = {};
        throw new Error('loadContentByName failed');
      },
    });
    subWindows.set(43, hostB);
    hostB.open({ op: 'openSubWindow', windowId: 43 });
    await hostB.queue;
    assert.equal(hostB.destroyed, true);
    assert.equal(hostB.win, undefined);
    assert.equal(hostB.ui, undefined);
    assert.equal(hostB.pageBridge, undefined);
    assert.equal(unsubCount, 1);
    assert.equal(destroyCount, 1);
    assert.equal(subWindows.has(43), false);
    assert.deepEqual(emitted[1], ['sub-window-destroyed', '{"windowId":43}']);
    assert.equal(lifecycleCount, 2);
    assert.equal(warned.length, 2);

    // 6. Move acceptance for unshown subwindow (displayId === undefined) vs rejection when stuck/failing,
    //    and explicit cross-display SubWindowHost.openInternal rollback.
    getAllImpl = async () => [screen11, screen0];
    await api.refreshLogicalDisplayLayouts();
    const unshownSub = {
      getWindowProperties: () => ({ displayId: undefined }),
      moveWindowToGlobal: async () => {},
      moveWindowToGlobalDisplay: async () => {},
      moveWindowTo: async () => {},
    };
    await api.moveWindowToGlobalPx(unshownSub, 100, 100, screen11);

    const stuckSub = {
      getWindowProperties: () => ({ displayId: 0 }),
      moveWindowToGlobal: async () => {},
      moveWindowToGlobalDisplay: async () => {},
      moveWindowTo: async () => {},
    };
    await assert.rejects(
      () => api.moveWindowToGlobalPx(stuckSub, 100, 100, screen11),
      /cross-display window move did not reach display 11/,
    );

    const rejectingSub = {
      getWindowProperties: () => ({ displayId: undefined }),
      moveWindowToGlobal: async () => { throw new Error('global move denied'); },
      moveWindowToGlobalDisplay: async () => { throw new Error('globalDisplay move denied'); },
      moveWindowTo: async () => {},
    };
    await assert.rejects(
      () => api.moveWindowToGlobalPx(rejectingSub, 100, 100, screen11),
      /globalDisplay move denied/,
    );

    let subUnsubCount = 0;
    let subDestroyCount = 0;
    let subShown = false;
    const failedCrossSub = {
      getWindowProperties: () => ({ id: 99, displayId: 0 }),
      getWindowLimits: () => ({}),
      moveWindowToGlobal: async () => { throw new Error('move denied'); },
      moveWindowToGlobalDisplay: async () => { throw new Error('move denied'); },
      destroyWindow: async () => { subDestroyCount += 1; },
      loadContentByName: async () => { throw new Error('must not load content after cross-display move failure'); },
      showWindow: async () => { subShown = true; },
    };
    const crossOwner = {
      ...owner,
      runWithAbilityVisibleForSubWindow: async (work) => { await work(); },
      mainWindowRef: () => ({
        getWindowProperties: () => ({ displayId: 0 }),
        createSubWindowWithOptions: async () => failedCrossSub,
      }),
      mainUiContext: () => ({ vp2px: () => 2 }),
      activeColorMode: () => 0,
    };
    const hostC = Object.assign(new api.RealSubHost(), {
      windowId: 44, owner: crossOwner, queue: Promise.resolve(), destroyed: false, closingByHost: false,
      computeInitialRect: async () => ({ rect: { left: 100, top: 100, width: 640, height: 480 }, screen: screen11 }),
      subscribe: () => {},
      unsubscribe: (w) => { if (w === failedCrossSub) subUnsubCount += 1; },
    });
    subWindows.set(44, hostC);
    hostC.open({ op: 'openSubWindow', windowId: 44, display: hex11, width: 320, height: 240 });
    await hostC.queue;
    assert.equal(hostC.destroyed, true);
    assert.equal(hostC.win, undefined);
    assert.equal(subUnsubCount, 1);
    assert.equal(subDestroyCount, 1);
    assert.equal(subShown, false);
    assert.equal(subWindows.has(44), false);
    assert.deepEqual(emitted[2], ['sub-window-destroyed', '{"windowId":44}']);
    assert.equal(lifecycleCount, 3);

    // 7. MainWindow launch preferred display fallback: disconnected cmd.display falls back to active display.
    const makeMainLaunch = () => {
      const moves = [];
      const resizes = [];
      let synced = 0;
      const host = Object.assign(new api.MainLaunchHost(), {
        closed: false,
        titleBarHidden: false,
        frameNone: false,
        ui: { vp2px: () => 2 },
        menuBarInsetPx: () => 0,
        setModeAsync: async () => {},
        hideMainWindowAsync: async () => {},
        syncWindowState: () => { synced += 1; },
        mainWindow: {
          getUIContext: () => ({ vp2px: () => 2 }),
          getWindowProperties: () => ({
            displayId: 0,
            windowRect: { left: 0, top: 0, width: 1000, height: 800 },
            drawableRect: { left: 0, top: 0, width: 1000, height: 800 },
          }),
          moveWindowToGlobal: async (x, y, opt) => { moves.push({ x, y, opt }); },
          moveWindowToGlobalDisplay: async (x, y) => { moves.push({ gx: x, gy: y }); },
          moveWindowTo: async (x, y) => { moves.push({ lx: x, ly: y }); },
          resize: async (w, h) => { resizes.push([w, h]); },
        },
      });
      return { host, moves, resizes, getSynced: () => synced };
    };

    const launchCenter = makeMainLaunch();
    await launchCenter.host.applyMainWindowLaunchAsync({
      op: 'applyMainWindowLaunch',
      display: 'deadbeefdeadbeef',
      position: 'center',
      width: 800,
      height: 600,
    });
    assert.deepEqual(launchCenter.moves, [{ x: 760, y: 440, opt: { displayId: 0 } }]);
    assert.deepEqual(launchCenter.resizes, [[1600, 1200]]);
    assert.equal(launchCenter.getSynced(), 1);

    const launchAt = makeMainLaunch();
    await launchAt.host.applyMainWindowLaunchAsync({
      op: 'applyMainWindowLaunch',
      display: 'deadbeefdeadbeef',
      position: 'at',
      x: 196,
      y: 1180,
      width: 700,
      height: 500,
    });
    assert.deepEqual(launchAt.moves, [{ x: 200, y: 200, opt: { displayId: 0 } }]);
    assert.deepEqual(launchAt.resizes, [[1400, 1000]]);
    assert.equal(launchAt.getSynced(), 1);
  } finally {
    console.warn = origWarn;
  }
})().catch((err) => {
  console.error(err);
  process.exit(1);
});
"#,
        );
    }
}
