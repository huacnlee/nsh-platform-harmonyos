//! Host-side checks for OHOS geometry, motion and native ownership protocols.

extern crate self as ohos_arkui_binding;
use native_ownership::{common, component, event, render, types};
mod native_ownership;
mod upgrade_012_core;

#[path = "../../src/accessibility/selection.rs"]
mod accessibility_selection;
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
#[path = "../../src/media/file_stamp.rs"]
#[allow(dead_code)]
mod image_file_stamp;
#[path = "../../src/media/request.rs"]
mod image_request;
#[path = "../../src/navigation/motion.rs"]
mod navigation_motion;
#[path = "../../src/scroll/motion.rs"]
mod scroll_motion;
mod selection;
#[path = "../../src/render/shader/navigation.rs"]
mod shader_navigation;
#[path = "../../src/media/video/seek.rs"]
#[allow(dead_code)]
mod video_seek;
#[cfg(unix)]
#[path = "../../src/media/video/source.rs"]
mod video_source;

#[path = "../../src/app/dev/presentation.rs"]
mod dev_presentation;

#[path = "../../src/input/editor_state.rs"]
#[allow(dead_code)]
mod editor_state;

#[path = "../../src/input/custom_ime.rs"]
#[allow(dead_code)]
mod custom_ime;

#[path = "../../src/input/intercept.rs"]
#[allow(dead_code)]
mod input_intercept;

#[path = "../../src/services/dialog_policy.rs"]
#[allow(dead_code)]
mod dialog_policy;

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

#[path = "../../src/services/audio_relay.rs"]
#[allow(dead_code)]
mod audio_relay;

#[path = "../../src/services/speech/registry.rs"]
#[allow(dead_code)]
mod speech;

#[path = "../../src/services/location/core.rs"]
#[allow(dead_code)]
mod location;

#[path = "../../src/services/camera/core.rs"]
#[allow(dead_code)]
mod camera;

#[path = "../../src/services/photos/core.rs"]
#[allow(dead_code)]
mod photos;

#[path = "../../src/services/push/core.rs"]
#[allow(dead_code)]
mod push;

#[path = "../../src/services/share/registry.rs"]
#[allow(dead_code)]
mod share;

mod services {
    pub(crate) use super::desktop;
    pub(crate) use super::net;
}

#[path = "../../src/input/pan.rs"]
#[allow(dead_code)]
mod pan;

#[path = "../../src/input/wheel.rs"]
#[allow(dead_code)]
mod wheel;

#[path = "../../src/render/canvas_cache.rs"]
mod canvas_cache;

mod upgrade_012_services;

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

    fn strip_comments(src: &str, strip_strings: bool) -> String {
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
                    if strip_strings {
                        for &b in &bytes[start..j] {
                            if b == b'\n' {
                                out.push('\n');
                            }
                        }
                    } else {
                        out.push_str(&src[start..j]);
                    }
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
                if strip_strings {
                    for &b in &bytes[start..i] {
                        if b == b'\n' {
                            out.push('\n');
                        }
                    }
                } else {
                    out.push_str(&src[start..i]);
                }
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
        if path == lib_rs {
            let code = strip_comments(&content, false);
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
        // Strip string literals in non-lib files so codegen strings (e.g. the
        // `cap-primitives` OHOS patch emitted by `src/runner.rs`) are not
        // mistaken for Rust `#[cfg(target_env = ...)]` gates.
        let code = strip_comments(&content, true);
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

  // Menu dismissal and keyboard focus restoration can arrive in different frames.
  const closed = [];
  const timers = [];
  let open = false;
  const Field = new Function('onDesktopMenusClosed', 'isDesktopMenuOpen', 'setTimeout',
    stripTypeScriptTypes('class Field {\n' +
      sliceBetween(edSrc, '  private settleMenuBlur(', '  blurFromOther(') +
      '\n}') + '\nreturn Field;'
  )((cb) => closed.push(cb), () => open, (cb) => timers.push(cb));
  let blurs = 0;
  const field = Object.assign(new Field(), {
    closed: false, focused: true, focusGen: 1, heldBlurGen: 1, focusRefreshed: false,
    forceBlur: () => blurs++,
  });
  field.settleMenuBlur(1);
  closed.shift()();
  field.focusRefreshed = true;
  timers.shift()();
  assert.equal(blurs, 0);
  assert.equal(field.heldBlurGen, undefined);
  field.focusRefreshed = false;
  field.heldBlurGen = 1;
  field.settleMenuBlur(1);
  closed.shift()();
  open = true;
  timers.shift()();
  assert.equal(blurs, 0);
  open = false;
  closed.shift()();
  timers.shift()();
  assert.equal(blurs, 1);
  field.heldBlurGen = 2;
  field.settleMenuBlur(2);
  closed.shift()();
  field.focusGen = 3;
  timers.shift()();
  assert.equal(blurs, 1);

  // 2. NativeMobileMenus.ets: rejected openPopup never emits open; late dismissal does not close second menu.
  const menuSrc = readEts('core/NativeMobileMenus');
  const Menu = new Function('Placement', 'ThemeColorMode', 'BlurStyle', 'resolvePopupSurfaceColor', 'ComponentContent', 'wrapBuilder', 'mobileMenuBuilder',
    stripTypeScriptTypes('class Menu {\n' +
      sliceBetween(menuSrc, '  protected openPopup(', '  testIsAnimating(): boolean {\n    return !this.closed') +
      sliceBetween(menuSrc.slice(menuSrc.indexOf('export class NativeContextMenu')), '  protected anchorFrameNode()', '  private parsePoint(') +
      '\n}') + '\nreturn Menu;'
  )({ BottomLeft: 0 }, { SYSTEM: 0, LIGHT: 1, DARK: 2 }, { COMPONENT_ULTRA_THICK: 1 }, () => '#f2ffffff', class { dispose() {} }, noop, noop);
  const makeMenu = (openPopup) => {
    const events = [];
    const menu = Object.assign(new Menu(), {
      ui: { getPromptAction: () => ({ openPopup, updatePopup: async () => {}, closePopup: async () => {} }) },
      node: { getUniqueId: () => 1 }, closed: false, disabled: false, colorMode: 0, items: [{ id: 'a' }],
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
  cbs[0].onStateChange({ isVisible: false });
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

    #[test]
    fn arkts_native_ime_custom_view_contracts() {
        run_node_script(
            "ArkTS NativeIme custom-view IME contracts",
            r#"
const fs = require('node:fs');
const path = require('node:path');
const assert = require('node:assert/strict');
const { stripTypeScriptTypes } = require('node:module');

const src = fs
  .readFileSync(path.join(process.cwd(), 'arkts/src/main/ets/core/NativeIme.ets'), 'utf8')
  .replace(/^import .*$/gm, '')
  .replace(/\bexport\s+/g, '');

const inputMethodMock = {
  TextInputType: { TEXT: 0 },
  EnterKeyType: { UNSPECIFIED: 0 },
  getController: () => { throw new Error('expected injected controller'); },
};

const { CustomImeController } = new Function(
  'inputMethod',
  stripTypeScriptTypes(src) + '\nreturn { CustomImeController };',
)(inputMethodMock);

(async () => {
  const listeners = new Map();
  let attached = false;
  let attachCalls = [];
  let detachCalls = 0;
  let showCalls = 0;
  let cursorCalls = [];
  let pendingAttachResolve = null;
  let pendingAttachReject = null;
  let syncAttachThrow = false;
  let failPostAttachListener = false;
  let failPreviewListener = false;
  let failDetachMode = null;

  const ctrl = {
    on(type, cb) {
      if (failPreviewListener && type === 'finishTextPreview') {
        throw new Error('preview registration failed');
      }
      // HarmonyOS throws 12800009 if post-attach callbacks are registered before attach().
      if ((!attached || failPostAttachListener) && type !== 'setPreviewText' && type !== 'finishTextPreview') {
        const err = new Error('input method client detached');
        err.code = 12800009;
        throw err;
      }
      listeners.set(type, cb);
    },
    off(type, cb) {
      if (cb === undefined || listeners.get(type) === cb) {
        listeners.delete(type);
      }
    },
    attach(showKeyboard, config) {
      attachCalls.push({ showKeyboard, config });
      if (syncAttachThrow) {
        throw new Error('sync attach failure');
      }
      return new Promise((resolve, reject) => {
        pendingAttachResolve = () => {
          attached = true;
          resolve();
        };
        pendingAttachReject = (err) => {
          reject(err ?? new Error('attach rejected'));
        };
      });
    },
    detach() {
      detachCalls += 1;
      if (failDetachMode === 'throw') {
        throw new Error('sync detach failed');
      }
      if (failDetachMode === 'reject') {
        return Promise.reject(new Error('async detach failed'));
      }
      attached = false;
      return Promise.resolve();
    },
    updateCursor(cursor) {
      cursorCalls.push(cursor);
      return Promise.resolve();
    },
    showTextInput() {
      showCalls += 1;
      return Promise.resolve();
    },
  };

  const emitted = [];
  const ime = new CustomImeController((token, nodeId, kind, text, count) => {
    emitted.push([token, nodeId, kind, text, count]);
  }, ctrl);

  // 1. Preview listeners bind BEFORE attach(); post-attach listeners bind AFTER attach() resolves.
  ime.execute(JSON.stringify({
    op: 'attach', token: 1, nodeId: 42, windowId: 700, showKeyboard: false,
    left: 100, top: 200, width: 1, height: 1,
  }));
  assert.equal(attachCalls.length, 1);
  assert.equal(attachCalls[0].showKeyboard, false);
  assert.equal(attachCalls[0].config.windowId, 700);
  assert.ok(listeners.has('setPreviewText'));
  assert.ok(listeners.has('finishTextPreview'));
  assert.equal(listeners.has('insertText'), false);

  pendingAttachResolve();
  await Promise.resolve();
  assert.ok(listeners.has('insertText'));
  assert.ok(listeners.has('deleteLeft'));
  assert.ok(listeners.has('sendFunctionKey'));

  // 2. Incremental setPreviewText with Range -> finishTextPreview commits preview;
  //    insertText("") after preview clears preview & emits empty insert; insertText("") without
  //    preview is a no-op; deleteLeft/deleteRight clamp to 128 and ignore <= 0 / NaN.
  listeners.get('setPreviewText')('ni', { start: -1, end: -1 });
  listeners.get('setPreviewText')('hao', { start: 2, end: 2 });
  listeners.get('finishTextPreview')();
  listeners.get('setPreviewText')('ni', { start: -1, end: -1 });
  listeners.get('insertText')('你');
  listeners.get('finishTextPreview')();
  listeners.get('setPreviewText')('temp', { start: -1, end: -1 });
  listeners.get('insertText')('');
  listeners.get('insertText')('');
  listeners.get('finishTextPreview')();
  listeners.get('deleteLeft')(0);
  listeners.get('deleteRight')(0);
  listeners.get('deleteLeft')(Number.NaN);
  listeners.get('deleteLeft')(Number.POSITIVE_INFINITY);
  listeners.get('deleteRight')(-5);
  listeners.get('deleteLeft')(1);
  listeners.get('deleteRight')(5000);
  listeners.get('deleteLeft')(3_000_000_000);
  listeners.get('sendFunctionKey')({ enterKeyType: 0 });
  listeners.get('moveCursor')(3);
  assert.deepEqual(emitted, [
    [1, 42, 'preview', 'ni', 0],
    [1, 42, 'preview', 'nihao', 0],
    [1, 42, 'finish-preview', 'nihao', 0],
    [1, 42, 'preview', 'ni', 0],
    [1, 42, 'insert', '你', 0],
    [1, 42, 'finish-preview', '', 0],
    [1, 42, 'preview', 'temp', 0],
    [1, 42, 'insert', '', 0],
    [1, 42, 'finish-preview', '', 0],
    [1, 42, 'delete-left', '', 1],
    [1, 42, 'delete-right', '', 128],
    [1, 42, 'delete-left', '', 128],
    [1, 42, 'enter', '', 0],
    [1, 42, 'move-cursor', '', 3],
  ]);

  // 3. Re-attaching same (token, nodeId, windowId) only updates cursor when coordinates change;
  //    mismatched token on cursor/show is ignored.
  ime.execute(JSON.stringify({
    op: 'attach', token: 1, nodeId: 42, windowId: 700, showKeyboard: false,
    left: 100, top: 200, width: 1, height: 1,
  }));
  assert.equal(attachCalls.length, 1);
  assert.equal(cursorCalls.length, 0);
  ime.execute(JSON.stringify({
    op: 'cursor', token: 999, nodeId: 42, left: 120, top: 240, width: 1, height: 1,
  }));
  assert.equal(cursorCalls.length, 0);
  ime.execute(JSON.stringify({
    op: 'cursor', token: 1, nodeId: 42, left: 120, top: 240, width: 1, height: 1,
  }));
  assert.equal(cursorCalls.length, 1);
  assert.deepEqual(cursorCalls[0], { left: 120, top: 240, width: 1, height: 1 });
  ime.execute(JSON.stringify({ op: 'show', token: 1, nodeId: 42 }));
  assert.equal(showCalls, 1);
  ime.execute(JSON.stringify({ op: 'show', token: 2, nodeId: 42 }));
  assert.equal(showCalls, 1);

  // 4. Overlapping input alerts use refcount; yielding active custom IME emits "attach-failed"
  //    without calling controller.detach().
  emitted.length = 0;
  const releaseAlert1 = ime.acquireAlertInput();
  assert.equal(detachCalls, 0);
  assert.equal(listeners.size, 0);
  assert.deepEqual(emitted, [[1, 42, 'attach-failed', '', 0]]);
  const releaseAlert2 = ime.acquireAlertInput();
  releaseAlert1();
  // Second overlapping alert is still active -> attach must still be refused.
  emitted.length = 0;
  ime.execute(JSON.stringify({ op: 'attach', token: 2, nodeId: 42, windowId: 700, showKeyboard: true }));
  assert.equal(attachCalls.length, 1);
  assert.deepEqual(emitted, [[2, 42, 'attach-failed', '', 0]]);
  releaseAlert2();
  releaseAlert2(); // idempotent

  emitted.length = 0;
  ime.execute(JSON.stringify({
    op: 'attach', token: 3, nodeId: 42, windowId: 700, showKeyboard: false,
    left: 100, top: 200, width: 1, height: 1,
  }));
  pendingAttachResolve();
  await Promise.resolve();
  assert.equal(attachCalls.length, 2);

  // Native editor focusing yields custom IME without calling controller.detach() and notifies Rust.
  ime.setNativeEditorFocused(true);
  assert.equal(detachCalls, 0);
  assert.equal(listeners.size, 0);
  assert.deepEqual(emitted, [[3, 42, 'attach-failed', '', 0]]);
  emitted.length = 0;
  ime.execute(JSON.stringify({ op: 'attach', token: 4, nodeId: 42, windowId: 700, showKeyboard: false }));
  assert.equal(attachCalls.length, 2);
  assert.deepEqual(emitted, [[4, 42, 'attach-failed', '', 0]]);
  // Queued blur detach after native editor focused also must not detach native editor's IME.
  ime.execute(JSON.stringify({ op: 'detach', abandon: false }));
  assert.equal(detachCalls, 0);

  // 5. Re-attaching after native editor blurs, then detaching while attach() is in flight
  //    (with no prior native session), avoids premature detach() and releases once attach resolves.
  ime.setNativeEditorFocused(false);
  ime.execute(JSON.stringify({
    op: 'attach', token: 5, nodeId: 99, windowId: 700, showKeyboard: true,
    left: 10, top: 20, width: 1, height: 1,
  }));
  assert.equal(attachCalls.length, 3);
  assert.equal(attachCalls[2].showKeyboard, true);
  ime.execute(JSON.stringify({ op: 'detach', abandon: false }));
  assert.equal(detachCalls, 0);
  pendingAttachResolve();
  await Promise.resolve();
  assert.equal(detachCalls, 1);
  assert.equal(listeners.size, 0);

  // 6. Rejected attach() and synchronously throwing attach() with no prior live session
  //    make 0 controller.detach() calls and emit "attach-failed"; post-attach listener failure
  //    detaches the newly created session and emits "attach-failed".
  emitted.length = 0;
  const detachBeforeRejectNoPrior = detachCalls;
  ime.execute(JSON.stringify({
    op: 'attach', token: 6, nodeId: 55, windowId: 700, showKeyboard: true,
    left: 0, top: 0, width: 1, height: 1,
  }));
  pendingAttachReject(new Error('imf busy'));
  await Promise.resolve();
  await Promise.resolve();
  assert.equal(detachCalls, detachBeforeRejectNoPrior, 'rejected attach without prior session must not call detach');
  assert.equal(listeners.size, 0);
  assert.deepEqual(emitted, [[6, 55, 'attach-failed', '', 0]]);

  emitted.length = 0;
  syncAttachThrow = true;
  ime.execute(JSON.stringify({
    op: 'attach', token: 7, nodeId: 56, windowId: 700, showKeyboard: true,
    left: 0, top: 0, width: 1, height: 1,
  }));
  syncAttachThrow = false;
  assert.equal(detachCalls, detachBeforeRejectNoPrior, 'sync throw attach without prior session must not call detach');
  assert.equal(listeners.size, 0);
  assert.deepEqual(emitted, [[7, 56, 'attach-failed', '', 0]]);

  emitted.length = 0;
  failPostAttachListener = true;
  const detachBeforeBindFail = detachCalls;
  ime.execute(JSON.stringify({
    op: 'attach', token: 8, nodeId: 57, windowId: 700, showKeyboard: false,
    left: 0, top: 0, width: 1, height: 1,
  }));
  pendingAttachResolve();
  await Promise.resolve();
  failPostAttachListener = false;
  assert.equal(listeners.size, 0);
  assert.equal(detachCalls, detachBeforeBindFail + 1);
  assert.deepEqual(emitted, [[8, 57, 'attach-failed', '', 0]]);

  // Failing preview listener registration aborts BEFORE controller.attach(), unbinds partial
  // preview listener, resets state, and emits "attach-failed".
  emitted.length = 0;
  failPreviewListener = true;
  const attachCountBeforePreviewFail = attachCalls.length;
  ime.execute(JSON.stringify({
    op: 'attach', token: 9, nodeId: 58, windowId: 700, showKeyboard: true,
    left: 0, top: 0, width: 1, height: 1,
  }));
  failPreviewListener = false;
  assert.equal(attachCalls.length, attachCountBeforePreviewFail, 'must not call controller.attach on preview bind failure');
  assert.equal(listeners.size, 0, 'partial setPreviewText listener must be unbound');
  assert.deepEqual(emitted, [[9, 58, 'attach-failed', '', 0]]);

  // 7. Cross-surface colliding nodeId (same nodeId=10, distinct token 10 -> 11) starts a fresh
  //    attachment, resets previewText, and ignores stale generation callbacks.
  emitted.length = 0;
  const attachCountBeforeSwitch = attachCalls.length;
  ime.execute(JSON.stringify({
    op: 'attach', token: 10, nodeId: 10, windowId: 700, showKeyboard: false,
    left: 0, top: 0, width: 1, height: 1,
  }));
  pendingAttachResolve();
  await Promise.resolve();
  const stalePreview = listeners.get('setPreviewText');
  const staleFinish = listeners.get('finishTextPreview');
  const staleInsert = listeners.get('insertText');
  stalePreview('old', { start: -1, end: -1 });
  assert.deepEqual(emitted, [[10, 10, 'preview', 'old', 0]]);

  emitted.length = 0;
  ime.execute(JSON.stringify({
    op: 'attach', token: 11, nodeId: 10, windowId: 700, showKeyboard: false,
    left: 0, top: 0, width: 1, height: 1,
  }));
  assert.equal(attachCalls.length, attachCountBeforeSwitch + 2, 'distinct token with same nodeId must re-attach');
  stalePreview('stale', { start: -1, end: -1 });
  staleFinish();
  staleInsert('leak');
  assert.deepEqual(emitted, []);

  pendingAttachResolve();
  await Promise.resolve();
  stalePreview('stale2', { start: -1, end: -1 });
  staleFinish();
  staleInsert('leak2');
  assert.deepEqual(emitted, []);

  // Token 11's own callbacks route cleanly to token 11 with a fresh preview buffer.
  listeners.get('setPreviewText')('ok', { start: 0, end: 1 });
  listeners.get('finishTextPreview')();
  assert.deepEqual(emitted, [
    [11, 10, 'preview', 'ok', 0],
    [11, 10, 'finish-preview', 'ok', 0],
  ]);

  // 7b. Failed replacement attach() while a previous OS IMF session (token 11) is live
  //     must detach the native IMF session so it is never stranded with zero listeners.
  emitted.length = 0;
  failPreviewListener = true;
  const detachBeforeReplacementPreviewFail = detachCalls;
  ime.execute(JSON.stringify({
    op: 'attach', token: 12, nodeId: 11, windowId: 700, showKeyboard: true,
    left: 0, top: 0, width: 1, height: 1,
  }));
  failPreviewListener = false;
  assert.equal(
    detachCalls,
    detachBeforeReplacementPreviewFail + 1,
    'replacement preview bind failure must detach prior live native IMF session',
  );
  assert.equal(listeners.size, 0);
  assert.deepEqual(emitted, [[12, 11, 'attach-failed', '', 0]]);

  // Re-establish live token 13, then fail replacement token 14 via async rejection.
  emitted.length = 0;
  ime.execute(JSON.stringify({
    op: 'attach', token: 13, nodeId: 12, windowId: 700, showKeyboard: false,
    left: 0, top: 0, width: 1, height: 1,
  }));
  pendingAttachResolve();
  await Promise.resolve();
  const detachBeforeReplacementReject = detachCalls;
  ime.execute(JSON.stringify({
    op: 'attach', token: 14, nodeId: 13, windowId: 700, showKeyboard: false,
    left: 0, top: 0, width: 1, height: 1,
  }));
  pendingAttachReject(new Error('replacement rejected'));
  await Promise.resolve();
  await Promise.resolve();
  assert.equal(
    detachCalls,
    detachBeforeReplacementReject + 1,
    'replacement attach rejection must detach prior live native IMF session',
  );
  assert.equal(listeners.size, 0);
  assert.deepEqual(emitted, [[14, 13, 'attach-failed', '', 0]]);

  // 7c. Transient controller.detach() failures (sync throw or async rejection) keep
  //     nativeSessionActive=true so subsequent detach(false) / close() retries cleanly.
  emitted.length = 0;
  ime.execute(JSON.stringify({
    op: 'attach', token: 15, nodeId: 14, windowId: 700, showKeyboard: false,
    left: 0, top: 0, width: 1, height: 1,
  }));
  pendingAttachResolve();
  await Promise.resolve();
  const detachBeforeRejectRetry = detachCalls;
  failDetachMode = 'reject';
  ime.execute(JSON.stringify({ op: 'detach', abandon: false }));
  await Promise.resolve();
  await Promise.resolve();
  assert.equal(detachCalls, detachBeforeRejectRetry + 1);
  // First detach rejected -> nativeSessionActive stayed true -> sync throw retry still keeps it true.
  failDetachMode = 'throw';
  ime.execute(JSON.stringify({ op: 'detach', abandon: false }));
  assert.equal(detachCalls, detachBeforeRejectRetry + 2);
  // Third attempt succeeds and clears nativeSessionActive so a 4th detach is a no-op.
  failDetachMode = null;
  ime.execute(JSON.stringify({ op: 'detach', abandon: false }));
  await Promise.resolve();
  assert.equal(detachCalls, detachBeforeRejectRetry + 3);
  ime.execute(JSON.stringify({ op: 'detach', abandon: false }));
  assert.equal(detachCalls, detachBeforeRejectRetry + 3);

  // 7d. Lifecycle gating: a queued attach delivered after host transitions to inactive
  //     must NOT call controller.attach() and must emit "attach-failed"; in-flight attach
  //     that resolves after host becomes inactive detaches and emits "attach-failed";
  //     53-bit tokens above u32::MAX round-trip cleanly without 32-bit truncation.
  emitted.length = 0;
  const attachCountBeforeInactive = attachCalls.length;
  ime.setHostActive(false);
  ime.detach(false);
  ime.execute(JSON.stringify({
    op: 'attach', token: 4294967303, nodeId: 15, windowId: 700, showKeyboard: true,
    left: 0, top: 0, width: 1, height: 1,
  }));
  assert.equal(attachCalls.length, attachCountBeforeInactive, 'must not attach while host is inactive');
  assert.equal(listeners.size, 0);
  assert.deepEqual(emitted, [[4294967303, 15, 'attach-failed', '', 0]]);

  // Re-activating host accepts the 53-bit token and routes events with full precision.
  emitted.length = 0;
  ime.setHostActive(true);
  const bigToken = 4294967304;
  ime.execute(JSON.stringify({
    op: 'attach', token: bigToken, nodeId: 15, windowId: 700, showKeyboard: false,
    left: 0, top: 0, width: 1, height: 1,
  }));
  pendingAttachResolve();
  await Promise.resolve();
  listeners.get('insertText')('ok');
  assert.deepEqual(emitted, [[bigToken, 15, 'insert', 'ok', 0]]);

  // Host becoming inactive while attach is in flight detaches and emits attach-failed.
  emitted.length = 0;
  const detachBeforeInFlightInactive = detachCalls;
  ime.execute(JSON.stringify({
    op: 'attach', token: bigToken + 1, nodeId: 16, windowId: 700, showKeyboard: false,
    left: 0, top: 0, width: 1, height: 1,
  }));
  ime.setHostActive(false);
  pendingAttachResolve();
  await Promise.resolve();
  assert.equal(detachCalls, detachBeforeInFlightInactive + 1);
  assert.equal(listeners.size, 0);
  assert.deepEqual(emitted, [[bigToken + 1, 16, 'attach-failed', '', 0]]);
  ime.setHostActive(true);

  // 8. ComponentRuntimeContext tracks focused native editors as a Set and releases
  //    editorFocusHandler(false) when a focused editor retires without emitting "blur",
  //    and HostSession.onLifecycleChanged detaches customIme on ANY non-active lifecycle ("inactive" | "background").
  const hostSrc = fs.readFileSync(path.join(process.cwd(), 'arkts/src/main/ets/core/NshHost.ets'), 'utf8');
  assert.ok(
    hostSrc.includes('if (lifecycle !== "active") {\n      this.customIme.detach(false);\n    }'),
    'HostSession.onLifecycleChanged must detach customIme on inactive and background lifecycles',
  );
  const ctxStart = hostSrc.indexOf('class ComponentRuntimeContext');
  const ctxEnd = hostSrc.indexOf('class HostEnvironmentListener', ctxStart);
  assert.ok(ctxStart >= 0 && ctxEnd > ctxStart, 'ComponentRuntimeContext not found');
  const ctxCode = hostSrc
    .slice(ctxStart, ctxEnd)
    .replace('implements NshRuntimeContext', '');
  const { ComponentRuntimeContext } = new Function(
    'ThemeColorMode',
    'closeHostPastedFilesFds',
    stripTypeScriptTypes(ctxCode) + '\nreturn { ComponentRuntimeContext };',
  )({ SYSTEM: 0, LIGHT: 1, DARK: 2 }, () => {});

  const retiredIds = [];
  const focusTransitions = [];
  const runtimeCtx = new ComponentRuntimeContext(
    {},
    {
      nshEditorEvent: () => ({ accepted: true, count: 1 }),
      nshRetireNativeNode: (id) => { retiredIds.push(id); },
    },
  );
  runtimeCtx.setEditorFocusHandler((focused) => focusTransitions.push(focused));
  runtimeCtx.editorEvent(100, { kind: 'focus' });
  runtimeCtx.editorEvent(101, { kind: 'focus' });
  runtimeCtx.editorEvent(100, { kind: 'blur' });
  assert.deepEqual(focusTransitions, [true], 'must stay active while editor 101 is still focused');
  runtimeCtx.retireNativeNode(101);
  assert.deepEqual(retiredIds, [101]);
  assert.deepEqual(focusTransitions, [true, false], 'retireNativeNode must clear focus without blur');

  runtimeCtx.editorEvent(102, { kind: 'focus' });
  runtimeCtx.deactivate();
  assert.deepEqual(focusTransitions, [true, false, true, false]);
})().catch((err) => {
  console.error(err);
  process.exit(1);
});
"#,
        );
    }

    #[test]
    fn arkts_native_alerts_nsh_spec_contracts() {
        run_node_script(
            "ArkTS NativeAlerts NSH spec contracts",
            r#"
const fs = require('node:fs');
const path = require('node:path');
const assert = require('node:assert/strict');
const { stripTypeScriptTypes } = require('node:module');

const src = fs.readFileSync(path.join(process.cwd(), 'arkts/src/main/ets/core/NativeAlerts.ets'), 'utf8');
const sliceBetween = (from, until) => {
  const a = src.indexOf(from);
  const b = src.indexOf(until, a + from.length);
  assert.ok(a >= 0 && b > a, 'Missing marker: ' + from + ' .. ' + until);
  return src.slice(a, b);
};

// Strip ArkUI V2 decorators (`@ObservedV2`, `@Trace`) so Node executes the real AlertContent logic.
const code = sliceBetween('interface NativeAlertButton', '@ComponentV2\nstruct MultiButtonAlert')
  .replace(/^\s*@ObservedV2\s*$/gm, '')
  .replace(/^\s*@Trace\s+/gm, '  ')
  .replace(/\bexport\s+/g, '');

const mod = new Function(
  'ThemeColorMode',
  'ButtonRole',
  'AdvancedDialogV2Button',
  'ColorMetrics',
  '$r',
  stripTypeScriptTypes(code) +
    '\nreturn { AlertContent, resolveDefaultButtonIndex, resolveFocusButtonIndex, resolveSheetBackground };',
)(
  { SYSTEM: 0, LIGHT: 1, DARK: 2 },
  { NORMAL: 0, ERROR: 1 },
  class AdvancedDialogV2Button {
    constructor(opts) { Object.assign(this, opts); }
  },
  { numeric: (v) => ({ numeric: v }) },
  (name) => ({ resource: name }),
);

// 1. Default button picks LAST "default" action, never destructive or cancel;
//    initial focus falls back to cancel, never destructive.
assert.equal(
  mod.resolveDefaultButtonIndex([
    { style: 'cancel' },
    { style: 'default' },
    { style: 'default' },
  ]),
  2,
);
assert.equal(
  mod.resolveDefaultButtonIndex([
    { style: 'cancel' },
    { style: 'destructive', destructive: true },
  ]),
  -1,
);
assert.equal(
  mod.resolveFocusButtonIndex(
    [
      { style: 'cancel' },
      { style: 'destructive', destructive: true },
    ],
    -1,
  ),
  0,
);
assert.equal(
  mod.resolveFocusButtonIndex([{ style: 'destructive', destructive: true }], -1),
  -1,
);

// 2. AlertContent with required empty input disables non-cancel buttons, blocks
//    direct action invocation and Return (calling keepEditableState), then enables
//    and submits the LAST default button once text is entered.
let picked = [];
let closed = 0;
let observedText = [];
let keptOpen = 0;
const alert = new mod.AlertContent(
  {
    ui: {},
    title: 'Rename',
    message: '',
    autoCancel: false,
    sheet: false,
    appearance: 'dark',
    input: {
      text: '',
      placeholder: 'Name',
      selectAll: true,
      required: true,
      onChange: (v) => observedText.push(v),
    },
    buttons: [
      { value: 'Cancel', style: 'cancel', action: () => picked.push('cancel') },
      { value: 'Draft', style: 'default', action: () => picked.push('draft') },
      { value: 'Save', style: 'default', action: () => picked.push('save') },
    ],
    onDidDisappear: () => {},
  },
  (action) => { action(); closed += 1; },
);
assert.equal(alert.buttons[0].enabled, true);
assert.equal(alert.buttons[1].enabled, false);
assert.equal(alert.buttons[2].enabled, false);
assert.equal(alert.buttons[2].defaultFocus, false);

// Direct invocation and Return while empty must do nothing and keep editor open.
alert.buttons[2].action();
alert.submitInput({ keepEditableState: () => { keptOpen += 1; } });
assert.deepEqual(picked, []);
assert.equal(closed, 0);
assert.equal(keptOpen, 1);

// Typing re-enables non-cancel buttons, forwards value to onChange, and Return chooses LAST default ("Save").
alert.updateInput('Beach');
assert.deepEqual(observedText, ['Beach']);
assert.equal(alert.buttons[1].enabled, true);
assert.equal(alert.buttons[2].enabled, true);
assert.equal(alert.buttonStates[2].enabled, true);
alert.submitInput({ keepEditableState: () => { keptOpen += 1; } });
assert.deepEqual(picked, ['save']);
assert.equal(closed, 1);
assert.equal(keptOpen, 1);

// 3. Alert without input gives defaultFocus to Cancel when only destructive + cancel exist.
const confirmDelete = new mod.AlertContent(
  {
    ui: {},
    title: 'Delete?',
    message: 'Cannot undo',
    autoCancel: true,
    sheet: false,
    buttons: [
      { value: 'Cancel', style: 'cancel', action: () => {} },
      { value: 'Delete', style: 'destructive', destructive: true, action: () => {} },
    ],
    onDidDisappear: () => {},
  },
  () => {},
);
assert.equal(confirmDelete.buttons[0].defaultFocus, true);
assert.equal(confirmDelete.buttons[1].defaultFocus, false);

// 4. ActionSheet container background respects forced appearance instead of leaking system color.
assert.equal(mod.resolveSheetBackground({ appearance: 'dark', sheet: true }), '#ff141418');
assert.equal(mod.resolveSheetBackground({ appearance: 'light', sheet: true }), '#fff1f3f5');
assert.deepEqual(mod.resolveSheetBackground({ appearance: 'system', sheet: true }), {
  resource: 'sys.color.background_secondary',
});

// 5. Alert keyboard avoidance centers the dialog above the soft keyboard and caps card height.
const kbAlert = new mod.AlertContent(
  {
    ui: { px2vp: (px) => px / 3.25 },
    title: 'Rename',
    message: 'Enter a name',
    autoCancel: true,
    sheet: false,
    buttons: [
      { value: 'Cancel', style: 'cancel', action: () => {} },
      { value: 'Draft', style: 'default', action: () => {} },
      { value: 'Save', style: 'default', action: () => {} },
    ],
    onDidDisappear: () => {},
  },
  () => {},
);
assert.equal(kbAlert.keyboard.insetVp, 0);
assert.equal(kbAlert.keyboard.maxCardHeightVp, 0);
kbAlert.updateKeyboard({ keyboardHeightPx: 1044, windowHeightPx: 2720, topInsetPx: 124 });
assert.ok(Math.abs(kbAlert.keyboard.insetVp - 1044 / 3.25) < 0.01);
assert.ok(Math.abs(kbAlert.keyboard.maxCardHeightVp - ((2720 - 124 - 1044) / 3.25 - 24)) < 0.01);
kbAlert.updateKeyboard({ keyboardHeightPx: 0, windowHeightPx: 2720, topInsetPx: 124 });
assert.equal(kbAlert.keyboard.insetVp, 0);
assert.equal(kbAlert.keyboard.maxCardHeightVp, 0);

// 6. showNativeAlert falls back to KeyboardAvoidMode.DEFAULT when watchKeyboard returns undefined,
//    and cleans up both watchKeyboard and acquireInputAlert if ComponentContent throws synchronously.
const showIdx = src.indexOf('export function showNativeAlert(');
assert.ok(showIdx >= 0, 'showNativeAlert not found');
const showCode = src.slice(showIdx).replace(/\bexport\s+/g, '');

const KeyboardAvoidMode = { DEFAULT: 0, NONE: 1 };
const Color = { Transparent: 'transparent' };
const SheetSize = { FIT_CONTENT: 'fit' };
let throwInComponentContent = false;
let disposedViews = 0;

class FakeComponentContent {
  constructor(_ui, _builder, content) {
    if (throwInComponentContent) {
      throw new Error('ComponentContent failed synchronously');
    }
    this.content = content;
  }
  dispose() {
    disposedViews += 1;
  }
}

const { showNativeAlert } = new Function(
  'ThemeColorMode',
  'ButtonRole',
  'AdvancedDialogV2Button',
  'ColorMetrics',
  '$r',
  'ComponentContent',
  'wrapBuilder',
  'nativeAlert',
  'SheetSize',
  'KeyboardAvoidMode',
  'Color',
  stripTypeScriptTypes(code + '\n' + showCode) + '\nreturn { showNativeAlert };',
)(
  { SYSTEM: 0, LIGHT: 1, DARK: 2 },
  { NORMAL: 0, ERROR: 1 },
  class AdvancedDialogV2Button {
    constructor(opts) { Object.assign(this, opts); }
  },
  { numeric: (v) => ({ numeric: v }) },
  (name) => ({ resource: name }),
  FakeComponentContent,
  (b) => b,
  () => {},
  SheetSize,
  KeyboardAvoidMode,
  Color,
);

// Also verify HostSession.watchAlertKeyboard returns undefined when keyboardHeightChange throws.
const hostSrc = fs.readFileSync(path.join(process.cwd(), 'arkts/src/main/ets/core/NshHost.ets'), 'utf8');
const watchStart = hostSrc.indexOf('  private watchAlertKeyboard(');
const watchEnd = hostSrc.indexOf('  private readonly onWindowStageEvent', watchStart);
assert.ok(watchStart >= 0 && watchEnd > watchStart, 'watchAlertKeyboard not found');
const watchMethod = hostSrc.slice(watchStart, watchEnd).replace('private watchAlertKeyboard', 'watchAlertKeyboard');
const WatchHost = new Function(
  'window',
  'safeAvoidArea',
  'readWindowSize',
  stripTypeScriptTypes('class WatchHost {\n  closed = false;\n  constructor(mainWindow) { this.mainWindow = mainWindow; }\n' + watchMethod + '\n}') + '\nreturn WatchHost;',
)(
  { AvoidAreaType: { TYPE_KEYBOARD: 3, TYPE_SYSTEM: 0 } },
  () => ({ bottomRect: { height: 100 }, topRect: { height: 40 } }),
  () => ({ width: 1000, height: 2000 }),
);

let keyboardMetricsSeen = 0;
const brokenWatchHost = new WatchHost({
  on(event) {
    if (event === 'keyboardHeightChange') {
      throw new Error('listener registration failed');
    }
  },
  off() {},
});
const brokenUnwatch = brokenWatchHost.watchAlertKeyboard(() => { keyboardMetricsSeen += 1; });
assert.equal(brokenUnwatch, undefined);
assert.equal(keyboardMetricsSeen, 0);

// (a) When watchKeyboard returns undefined, showNativeAlert uses KeyboardAvoidMode.DEFAULT.
let openDialogOpts = null;
let didDisappearCount = 0;
showNativeAlert({
  ui: {
    getPromptAction: () => ({
      openCustomDialog: (_view, opts) => {
        openDialogOpts = opts;
        return Promise.resolve();
      },
      closeCustomDialog: () => Promise.resolve(),
    }),
  },
  title: 'Info',
  message: 'Body',
  autoCancel: true,
  sheet: false,
  watchKeyboard: () => undefined,
  onDidDisappear: () => { didDisappearCount += 1; },
});
assert.equal(openDialogOpts.keyboardAvoidMode, KeyboardAvoidMode.DEFAULT);

// (b) When ComponentContent throws synchronously, acquireInputAlert is NOT called (so an active
//     custom editor's IME is never detached), watchKeyboard cleans up, and onDidDisappear fires once.
let unwatchCalls = 0;
let acquireCalls = 0;
let alertGuardActive = false;
let releaseCalls = 0;
didDisappearCount = 0;
throwInComponentContent = true;
const origErr = console.error;
console.error = () => {};
try {
  showNativeAlert({
    ui: {
      getPromptAction: () => ({
        openCustomDialog: () => Promise.resolve(),
        closeCustomDialog: () => Promise.resolve(),
      }),
    },
    title: 'Rename',
    message: '',
    autoCancel: false,
    sheet: false,
    input: { text: 'a', selectAll: false, required: false, onChange: () => {} },
    watchKeyboard: () => () => { unwatchCalls += 1; },
    acquireInputAlert: () => {
      acquireCalls += 1;
      alertGuardActive = true;
      return () => {
        alertGuardActive = false;
        releaseCalls += 1;
      };
    },
    onDidDisappear: () => { didDisappearCount += 1; },
  });
} finally {
  console.error = origErr;
  throwInComponentContent = false;
}
assert.equal(unwatchCalls, 1, 'watchKeyboard cleanup must run on sync throw');
assert.equal(acquireCalls, 0, 'acquireInputAlert must not run before ComponentContent succeeds');
assert.equal(alertGuardActive, false);
assert.equal(releaseCalls, 0);
assert.equal(didDisappearCount, 1, 'onDidDisappear must fire once on sync throw');
assert.equal(disposedViews, 0);

// (b2) When openCustomDialog throws synchronously AFTER ComponentContent & acquireInputAlert,
//      watchKeyboard, acquireInputAlert release, view.dispose(), and onDidDisappear all run once.
unwatchCalls = 0;
acquireCalls = 0;
releaseCalls = 0;
didDisappearCount = 0;
disposedViews = 0;
console.error = () => {};
try {
  showNativeAlert({
    ui: {
      getPromptAction: () => ({
        openCustomDialog: () => { throw new Error('openCustomDialog failed synchronously'); },
        closeCustomDialog: () => Promise.resolve(),
      }),
    },
    title: 'Rename',
    message: '',
    autoCancel: false,
    sheet: false,
    input: { text: 'a', selectAll: false, required: false, onChange: () => {} },
    watchKeyboard: () => () => { unwatchCalls += 1; },
    acquireInputAlert: () => {
      acquireCalls += 1;
      alertGuardActive = true;
      return () => {
        alertGuardActive = false;
        releaseCalls += 1;
      };
    },
    onDidDisappear: () => { didDisappearCount += 1; },
  });
} finally {
  console.error = origErr;
}
assert.equal(unwatchCalls, 1);
assert.equal(acquireCalls, 1);
assert.equal(alertGuardActive, false);
assert.equal(releaseCalls, 1);
assert.equal(disposedViews, 1);
assert.equal(didDisappearCount, 1);

// (c) Deferred button action:
//     1) If closeCustomDialog rejects when clicking Delete, Delete must NOT run and closing resets to false.
//     2) Clicking a second button while closeCustomDialog is still in flight (closing===true)
//        must NOT overwrite the first button's pendingAction.
(async () => {
  let capturedView = null;
  let capturedOpts = null;
  let closeAttempt = 0;
  let resolveInFlightClose = null;
  const order = [];
  const origErr2 = console.error;
  console.error = () => {};
  try {
    showNativeAlert({
      ui: {
        getPromptAction: () => ({
          openCustomDialog: (v, opts) => {
            capturedView = v;
            capturedOpts = opts;
            return Promise.resolve();
          },
          closeCustomDialog: () => {
            closeAttempt += 1;
            if (closeAttempt === 1) {
              return Promise.reject(new Error('transient close failure'));
            }
            return new Promise((resolve) => {
              resolveInFlightClose = () => {
                capturedOpts.onDidDisappear();
                resolve();
              };
            });
          },
        }),
      },
      title: 'Delete item?',
      message: 'Cannot undo',
      autoCancel: false,
      sheet: false,
      buttons: [
        { value: 'Cancel', style: 'cancel', action: () => order.push('cancel') },
        { value: 'Delete', style: 'destructive', destructive: true, action: () => order.push('delete') },
      ],
      onDidDisappear: () => order.push('disappear'),
    });
    await Promise.resolve();
    // Click Delete -> closeCustomDialog rejects; Delete must NOT have fired.
    capturedView.content.buttons[1].action();
    await Promise.resolve();
    await Promise.resolve();
    assert.deepEqual(order, [], 'Delete action must not run when dismissal rejects');
    // autoCancel=false must still block backdrop dismissal after failed close.
    let backdropDismissed = false;
    capturedOpts.onWillDismiss({ dismiss: () => { backdropDismissed = true; } });
    assert.equal(backdropDismissed, false, 'closing must reset to false after failed close');
    // Click Cancel (starts in-flight dismissal), then click Delete while closing===true:
    // the second click must be ignored so Cancel (not Delete) runs onDidDisappear.
    capturedView.content.buttons[0].action();
    capturedView.content.buttons[1].action();
    assert.equal(closeAttempt, 2, 'second click during in-flight close must not re-invoke close');
    resolveInFlightClose();
    await Promise.resolve();
    assert.deepEqual(order, ['cancel', 'disappear']);

    // (d) Automatic backdrop/system dismissal (onWillDismiss with autoCancel: true) locks out
    //     any racing button click between onWillDismiss and onDidDisappear.
    order.length = 0;
    let dismissCloseCalls = 0;
    let autoDismissView = null;
    let autoDismissOpts = null;
    showNativeAlert({
      ui: {
        getPromptAction: () => ({
          openCustomDialog: (v, opts) => {
            autoDismissView = v;
            autoDismissOpts = opts;
            return Promise.resolve();
          },
          closeCustomDialog: () => {
            dismissCloseCalls += 1;
            return Promise.resolve();
          },
        }),
      },
      title: 'Delete item?',
      message: 'Tap outside to dismiss',
      autoCancel: true,
      sheet: false,
      buttons: [
        { value: 'Delete', style: 'destructive', destructive: true, action: () => order.push('delete') },
      ],
      onDidDisappear: () => order.push('disappear'),
    });
    await Promise.resolve();
    let dismissedByBackdrop = 0;
    autoDismissOpts.onWillDismiss({ dismiss: () => { dismissedByBackdrop += 1; } });
    // Consecutive onWillDismiss callback must be idempotent (never call event.dismiss() twice).
    autoDismissOpts.onWillDismiss({ dismiss: () => { dismissedByBackdrop += 1; } });
    assert.equal(dismissedByBackdrop, 1);
    // Racing click on Delete while dismissal is already underway must be ignored!
    autoDismissView.content.buttons[0].action();
    assert.equal(dismissCloseCalls, 0, 'must not call closeCustomDialog once dismissing===true');
    autoDismissOpts.onWillDisappear();
    autoDismissOpts.onDidDisappear();
    assert.deepEqual(order, ['disappear'], 'racing Delete click during backdrop dismissal must not fire');

    // (e) Real HarmonyOS 7.0 (API 26) DialogV2 callback order:
    //     Clicking an AdvancedDialogV2Button fires onWillDisappear() BEFORE invoking button.action(),
    //     followed by onDidDisappear(). item.action MUST still run before onDidDisappear (while a
    //     second click is ignored, and an external closer still cancels any late button click).
    order.length = 0;
    let dv2CloseCalls = 0;
    let dv2View = null;
    let dv2Opts = null;
    showNativeAlert({
      ui: {
        getPromptAction: () => ({
          openCustomDialog: (v, opts) => {
            dv2View = v;
            dv2Opts = opts;
            return Promise.resolve();
          },
          closeCustomDialog: () => {
            dv2CloseCalls += 1;
            return Promise.resolve();
          },
        }),
      },
      title: 'Confirm',
      message: 'Proceed?',
      autoCancel: true,
      sheet: false,
      buttons: [
        { value: 'Cancel', style: 'cancel', action: () => order.push('cancel') },
        { value: 'OK', style: 'default', action: () => order.push('ok') },
      ],
      onDidDisappear: () => order.push('disappear'),
    });
    await Promise.resolve();
    dv2Opts.onWillDisappear();
    dv2View.content.buttons[1].action();
    dv2View.content.buttons[0].action();
    assert.equal(dv2CloseCalls, 0, 'closeCustomDialog must be skipped when DialogV2 is already dismissing');
    dv2Opts.onDidDisappear();
    assert.deepEqual(order, ['ok', 'disappear']);

    // External close returned by showNativeAlert cancels any late button tap.
    order.length = 0;
    let extView = null;
    let extOpts = null;
    const closeExternally = showNativeAlert({
      ui: {
        getPromptAction: () => ({
          openCustomDialog: (v, opts) => {
            extView = v;
            extOpts = opts;
            return Promise.resolve();
          },
          closeCustomDialog: () => Promise.resolve(),
        }),
      },
      title: 'External',
      message: 'Closing programmatically',
      autoCancel: true,
      sheet: false,
      buttons: [
        { value: 'OK', style: 'default', action: () => order.push('ok') },
      ],
      onDidDisappear: () => order.push('disappear'),
    });
    await Promise.resolve();
    closeExternally();
    extView.content.buttons[0].action();
    extOpts.onWillDisappear();
    extOpts.onDidDisappear();
    assert.deepEqual(order, ['disappear']);
  } finally {
    console.error = origErr2;
  }
})().catch((err) => {
  console.error(err);
  process.exit(1);
});
"#,
        );
    }

    #[test]
    fn arkts_picker_webview_and_entry_ability_contracts() {
        run_node_script(
            "ArkTS picker, webview, and EntryAbility contracts",
            r#"
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const assert = require('node:assert/strict');
const { stripTypeScriptTypes } = require('node:module');

function sliceBetween(src, from, until) {
  const a = src.indexOf(from);
  const b = src.indexOf(until, a + from.length);
  assert.ok(a >= 0 && b > a, 'Missing marker: ' + from + ' .. ' + until);
  return src.slice(a, b);
}

(async () => {
  // 1. EntryAbility.ets: mobile sequences loadContent after setWindowLayoutFullScreen(true)
  //    settles, still loads if full-screen rejects or throws, keeps idempotent post-load fallback,
  //    and desktop calls loadContent immediately without requesting full-screen layout.
  const entrySrc = fs.readFileSync('template/entry/src/main/ets/entryability/EntryAbility.ets', 'utf8');
  const onWindowStageBody = sliceBetween(
    entrySrc,
    'onWindowStageCreate(windowStage: window.WindowStage): void {',
    'onPrepareToTerminateAsync(): Promise<boolean>',
  );
  const makeEntryRunner = (deviceType) => new Function(
    'deviceInfo',
    stripTypeScriptTypes(
      'class EntryAbility {\n  ' +
      onWindowStageBody +
      '\n}',
    ) + '\nreturn new EntryAbility();',
  )({ deviceType });

  for (const mobileType of ['phone', 'Tablet', ' default ']) {
    // Delayed full-screen IPC: loadContent must wait until setWindowLayoutFullScreen settles.
    const calls = [];
    let isFull = false;
    let resolveFull = null;
    const win = {
      setWindowLayoutFullScreen: (v) => {
        calls.push(['setFull', v]);
        return new Promise((resolve) => {
          resolveFull = () => { isFull = v; resolve(); };
        });
      },
      getWindowProperties: () => ({ isLayoutFullScreen: isFull }),
    };
    const stage = {
      getMainWindowSync: () => win,
      loadContent: async (page) => { calls.push(['loadContent', page]); },
    };
    makeEntryRunner(mobileType).onWindowStageCreate(stage);
    await new Promise((r) => setImmediate(r));
    assert.deepEqual(calls, [['setFull', true]], 'loadContent must wait for setWindowLayoutFullScreen');
    resolveFull();
    await new Promise((r) => setImmediate(r));
    assert.deepEqual(calls, [['setFull', true], ['loadContent', 'pages/Index']]);

    // Rejected pre-loadContent full-screen still calls loadContent and triggers post-load fallback.
    const rejectCalls = [];
    const rejectWin = {
      setWindowLayoutFullScreen: async (v) => {
        rejectCalls.push(['setFull', v]);
        if (rejectCalls.length === 1) {
          throw new Error('pre-load fullscreen rejected');
        }
      },
      getWindowProperties: () => ({ isLayoutFullScreen: false }),
    };
    const rejectStage = {
      getMainWindowSync: () => rejectWin,
      loadContent: async (page) => { rejectCalls.push(['loadContent', page]); },
    };
    makeEntryRunner(mobileType).onWindowStageCreate(rejectStage);
    await new Promise((r) => setImmediate(r));
    assert.deepEqual(rejectCalls, [['setFull', true], ['loadContent', 'pages/Index'], ['setFull', true]]);

    // Synchronous throw in getMainWindowSync() still loads pages/Index once.
    const syncErrCalls = [];
    const syncErrStage = {
      getMainWindowSync: () => { throw new Error('window not ready'); },
      loadContent: async (page) => { syncErrCalls.push(['loadContent', page]); },
    };
    makeEntryRunner(mobileType).onWindowStageCreate(syncErrStage);
    await new Promise((r) => setImmediate(r));
    assert.deepEqual(syncErrCalls, [['loadContent', 'pages/Index']]);
  }

  for (const desktopType of ['2in1', 'PC', 'desktop']) {
    const calls = [];
    const stage = {
      getMainWindowSync: () => ({
        setWindowLayoutFullScreen: async (v) => { calls.push(['setFull', v]); },
        getWindowProperties: () => ({ isLayoutFullScreen: false }),
      }),
      loadContent: async (page) => { calls.push(['loadContent', page]); },
    };
    makeEntryRunner(desktopType).onWindowStageCreate(stage);
    await new Promise((r) => setImmediate(r));
    assert.deepEqual(calls, [['loadContent', 'pages/Index']]);
  }

  // 2. NativePicker.ets & supportsFolderSelection: API 26 phone guard, staging, atomic errors,
  //    concurrent prune protection, closeSync error propagation, UTF-8 byte cap, single-decode.
  const typesSrc = fs.readFileSync('arkts/src/main/ets/core/NshRuntimeTypes.ets', 'utf8');
  const pickerSrc = fs.readFileSync('arkts/src/main/ets/features/NativePicker.ets', 'utf8');
  const supportsFnSrc = sliceBetween(
    typesSrc,
    'export function supportsFolderSelection(): boolean {',
    '/** Runs `waiter`',
  ).replace('export function', 'function');
  const pickerBody = sliceBetween(
    pickerSrc,
    'const STAGED_CACHE_SUBDIR =',
    'export async function saveFileDialog(',
  ).replace(/^export /gm, '');

  // Verify throwing canIUse degrades safely to false even on 2in1.
  const throwingSupports = new Function(
    'canIUse', 'deviceInfo',
    stripTypeScriptTypes(supportsFnSrc) + '\nreturn supportsFolderSelection();',
  )(() => { throw new Error('unavailable'); }, { deviceType: '2in1' });
  assert.equal(throwingSupports, false);

  const tmpRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'nsh-picker-test-'));
  try {
    const sandboxFiles = path.join(tmpRoot, 'sandbox', 'files');
    const sandboxCache = path.join(tmpRoot, 'sandbox', 'cache');
    const extRoot = path.join(tmpRoot, 'external');
    fs.mkdirSync(sandboxFiles, { recursive: true });
    fs.mkdirSync(sandboxCache, { recursive: true });
    fs.mkdirSync(path.join(extRoot, 'MyAlbum'), { recursive: true });
    fs.mkdirSync(path.join(extRoot, 'OtherAlbum'), { recursive: true });

    const ownFile = path.join(sandboxFiles, 'own.mp3');
    fs.writeFileSync(ownFile, 'own-sandbox-audio');
    const extTrack1 = path.join(extRoot, 'MyAlbum', '01 song.mp3');
    const extTrack2 = path.join(extRoot, 'MyAlbum', '02 song.mp3');
    const extDupTrack = path.join(extRoot, 'OtherAlbum', '01 song.mp3');
    fs.writeFileSync(extTrack1, 'track-one-bytes');
    fs.writeFileSync(extTrack2, 'track-two-bytes');
    fs.writeFileSync(extDupTrack, 'duplicate-basename-bytes');

    // Seed an expired staged batch (> 7 days old) to verify pruning.
    const expiredBatch = path.join(sandboxCache, 'nsh-picked', 'batch-expired');
    fs.mkdirSync(expiredBatch, { recursive: true });
    fs.writeFileSync(path.join(expiredBatch, 'stale.txt'), 'old');
    const oldTime = new Date(Date.now() - 10 * 24 * 60 * 60 * 1000);
    fs.utimesSync(expiredBatch, oldTime, oldTime);

    const longCjk = '音'.repeat(90); // 270 UTF-8 bytes
    const cjkUri1 = 'file://docs/storage/Users/currentUser/Music/MyAlbum/' + encodeURIComponent(longCjk + '.flac');
    const cjkUri2 = 'file://docs/storage/Users/currentUser/Music/OtherAlbum/' + encodeURIComponent(longCjk + '.flac');
    const hashFolderUri = 'file://docs/storage/Users/currentUser/Music/a%23b/01.mp3?token=abc#frag';
    const qmarkFolderUri = 'file://docs/storage/Users/currentUser/Music/a%3Fb/01.mp3';
    const pctFolderUri = 'file://docs/storage/Users/currentUser/Music/100%2520Disco/01.mp3';

    const uriMap = new Map([
      ['file://com.example.app' + ownFile, ownFile],
      ['file://com.other.app' + ownFile, extTrack1],
      ['file://docs/storage/Users/currentUser/Music/MyAlbum/01%20song.mp3', extTrack1],
      ['file://docs/storage/Users/currentUser/Music/MyAlbum/02%20song.mp3', extTrack2],
      ['file://docs/storage/Users/currentUser/Music/OtherAlbum/01%20song.mp3', extDupTrack],
      ['file://docs' + extTrack1, extTrack1],
      ['file://docs' + path.join(extRoot, 'MyAlbum'), path.join(extRoot, 'MyAlbum')],
      ['file://media/Audio/42/virtual.flac', extTrack2],
      [cjkUri1, extTrack1],
      [cjkUri2, extTrack2],
      [hashFolderUri, extTrack1],
      [qmarkFolderUri, extTrack1],
      [pctFolderUri, extTrack1],
    ]);
    const openFds = new Set();
    const destFds = new Set();
    const deviceInfo = { deviceType: 'phone' };
    let allowFolderSysCap = false;
    let selectedUris = [];
    let lastSelectOptions = null;
    let failOnDestClose = false;
    let failWriteOnMatch = null;
    let readHook = null;

    const mockFs = {
      OpenMode: { READ_ONLY: 0, CREATE: 1, WRITE_ONLY: 2, TRUNC: 4 },
      AccessModeType: { EXIST: 0, WRITE: 2, READ: 4, READ_WRITE: 6 },
      accessSync: (p, mode) => {
        try {
          fs.accessSync(p, mode === 4 ? fs.constants.R_OK : fs.constants.F_OK);
          return true;
        } catch {
          return false;
        }
      },
      statSync: (pOrFd) => {
        const st = typeof pOrFd === 'number' ? fs.fstatSync(pOrFd) : fs.statSync(pOrFd);
        return {
          size: st.size,
          mtime: Math.floor(st.mtimeMs / 1000),
          isFile: () => st.isFile(),
          isDirectory: () => st.isDirectory(),
        };
      },
      listFileSync: (dir) => fs.readdirSync(dir),
      mkdirSync: (dir, recursive) => fs.mkdirSync(dir, { recursive: Boolean(recursive) }),
      rmdirSync: (dir) => fs.rmSync(dir, { recursive: true, force: true }),
      unlinkSync: (file) => fs.unlinkSync(file),
      openSync: (target, mode) => {
        const resolved = uriMap.get(target) ?? target;
        const flags = mode === 0 ? 'r' : 'w';
        const fd = fs.openSync(resolved, flags);
        openFds.add(fd);
        if (mode !== 0) {
          destFds.add(fd);
          if (failWriteOnMatch && resolved.includes(failWriteOnMatch)) {
            destFds.add('fail-write:' + fd);
          }
        }
        return { fd };
      },
      closeSync: (fileOrFd) => {
        const fd = typeof fileOrFd === 'number' ? fileOrFd : fileOrFd.fd;
        const wasDest = destFds.delete(fd);
        destFds.delete('fail-write:' + fd);
        if (openFds.delete(fd)) {
          fs.closeSync(fd);
        }
        if (wasDest && failOnDestClose) {
          throw new Error('ENOSPC on close');
        }
      },
      read: async (fd, buf) => {
        if (readHook) {
          await readHook(fd);
        }
        const u8 = new Uint8Array(buf);
        const bytesRead = fs.readSync(fd, u8, 0, u8.length, null);
        return bytesRead;
      },
      write: async (fd, buf, opts) => {
        if (destFds.has('fail-write:' + fd)) {
          throw new Error('EIO on write');
        }
        const u8 = new Uint8Array(buf, 0, opts?.length ?? buf.byteLength);
        return fs.writeSync(fd, u8, 0, u8.length);
      },
    };
    const mockFileUri = {
      FileUri: class {
        constructor(u) {
          const rest = u.slice(7);
          const slash = rest.indexOf('/');
          this.path = decodeURIComponent(slash >= 0 ? rest.slice(slash) : rest);
          this.name = path.basename(this.path);
        }
      },
      getUriFromPath: (p) => 'file://docs' + p,
    };
    const mockPicker = {
      DocumentSelectMode: { FILE: 0, FOLDER: 1, MIXED: 2 },
      DocumentSelectOptions: class {},
      DocumentViewPicker: class {
        async select(opts) {
          lastSelectOptions = opts;
          return selectedUris;
        }
      },
    };

    const pickerApi = new Function(
      'canIUse', 'deviceInfo', 'fs', 'fileUri', 'picker', 'photoAccessHelper',
      stripTypeScriptTypes(supportsFnSrc + '\n' + pickerBody) +
      '\nreturn { supportsFolderSelection, openFileDialog, activeBatchDirs };',
    )(
      (cap) => cap === 'SystemCapability.FileManagement.UserFileService.FolderSelection' && allowFolderSysCap,
      deviceInfo,
      mockFs,
      mockFileUri,
      mockPicker,
      {},
    );

    const ctx = {
      filesDir: sandboxFiles,
      cacheDir: sandboxCache,
      abilityInfo: { bundleName: 'com.example.app' },
    };

    // (a) API 26 Phone hardware case (ALN-AL00): deviceType='phone' with FolderSelection SysCap=true
    //     MUST still return supportsFolderSelection() === false, use FILE mode, and stage into sandbox!
    deviceInfo.deviceType = 'phone';
    allowFolderSysCap = true;
    assert.equal(pickerApi.supportsFolderSelection(), false, 'API 26 phone must NOT report folder selection support');
    selectedUris = [
      'file://docs/storage/Users/currentUser/Music/MyAlbum/01%20song.mp3',
      'file://docs/storage/Users/currentUser/Music/MyAlbum/02%20song.mp3',
    ];
    const openCountsDuringCopy = [];
    readHook = async () => { openCountsDuringCopy.push(openFds.size); };
    const mobileFolder = await pickerApi.openFileDialog(ctx, 1, 'folders', ['.mp3']);
    readHook = null;
    assert.equal(lastSelectOptions.selectMode, 0);
    assert.equal(lastSelectOptions.maxSelectNumber, 500);
    assert.equal(lastSelectOptions.fileSuffixFilters, undefined);
    assert.equal(mobileFolder.length, 1);
    assert.equal(path.basename(mobileFolder[0]), 'MyAlbum');
    assert.equal(fs.readFileSync(path.join(mobileFolder[0], '01 song.mp3'), 'utf8'), 'track-one-bytes');
    assert.equal(fs.readFileSync(path.join(mobileFolder[0], '02 song.mp3'), 'utf8'), 'track-two-bytes');
    assert.equal(fs.existsSync(expiredBatch), false, 'expired staged batch should be pruned');
    // During file 1 read: 2 source FDs + 1 dest FD = 3; during file 2 read: file 1 source FD already closed -> 2!
    assert.ok(openCountsDuringCopy[0] === 3 && openCountsDuringCopy[openCountsDuringCopy.length - 1] === 2,
      'source FDs should be released immediately after each file copies: ' + JSON.stringify(openCountsDuringCopy));
    assert.equal(openFds.size, 0, 'all FDs must be closed');

    // (b) Mobile folder mode with duplicate basenames disambiguates cleanly; UTF-8 byte budget caps CJK names <= 180 bytes.
    selectedUris = [
      'file://docs/storage/Users/currentUser/Music/MyAlbum/01%20song.mp3',
      'file://docs/storage/Users/currentUser/Music/OtherAlbum/01%20song.mp3',
    ];
    const dupFolder = await pickerApi.openFileDialog(ctx, 1, 'folders');
    assert.equal(dupFolder.length, 1);
    assert.equal(path.basename(dupFolder[0]), 'picked-folder');
    assert.equal(fs.readFileSync(path.join(dupFolder[0], '01 song.mp3'), 'utf8'), 'track-one-bytes');
    assert.equal(fs.readFileSync(path.join(dupFolder[0], '01 song-2.mp3'), 'utf8'), 'duplicate-basename-bytes');
    assert.equal(openFds.size, 0);

    selectedUris = [cjkUri1, cjkUri2];
    const cjkFolder = await pickerApi.openFileDialog(ctx, 1, 'folders');
    const cjkEntries = fs.readdirSync(cjkFolder[0]).sort();
    assert.equal(cjkEntries.length, 2);
    for (const entry of cjkEntries) {
      assert.ok(Buffer.byteLength(entry, 'utf8') <= 180, `CJK filename exceeded 180 UTF-8 bytes: ${Buffer.byteLength(entry, 'utf8')}`);
      assert.ok(entry.endsWith('.flac'), `extension lost: ${entry}`);
    }
    assert.equal(openFds.size, 0);

    // (c) Single-decode folder names containing #, ?, and literal %20.
    for (const [uri, expectedName] of [[hashFolderUri, 'a#b'], [qmarkFolderUri, 'a?b'], [pctFolderUri, '100%20Disco']]) {
      selectedUris = [uri];
      const staged = await pickerApi.openFileDialog(ctx, 1, 'folders');
      assert.equal(path.basename(staged[0]), expectedName);
    }

    // (d) Mobile folder mode cancellation returns [].
    selectedUris = [];
    assert.deepEqual(await pickerApi.openFileDialog(ctx, 1, 'folders'), []);

    // (e) Atomic failure on partial error in stagePickedFolder & resolveOrStagePickedItems,
    //     including destination closeSync errors, cleans up batchDir and leaks 0 FDs.
    const cacheRoot = path.join(sandboxCache, 'nsh-picked');
    const batchesBeforeFail = new Set(fs.readdirSync(cacheRoot));

    // Partial pin failure in folder mode (2nd URI missing) -> atomic throw, 0 FDs leaked, no batch created.
    selectedUris = [
      'file://docs/storage/Users/currentUser/Music/MyAlbum/01%20song.mp3',
      'file://docs/storage/Users/currentUser/Music/MyAlbum/missing.mp3',
    ];
    await assert.rejects(() => pickerApi.openFileDialog(ctx, 1, 'folders'));
    assert.equal(openFds.size, 0);
    assert.deepEqual(new Set(fs.readdirSync(cacheRoot)), batchesBeforeFail);

    // Partial write failure on 2nd file in folder mode -> entire batchDir removed atomically.
    selectedUris = [
      'file://docs/storage/Users/currentUser/Music/MyAlbum/01%20song.mp3',
      'file://docs/storage/Users/currentUser/Music/MyAlbum/02%20song.mp3',
    ];
    failWriteOnMatch = '02 song.mp3';
    await assert.rejects(() => pickerApi.openFileDialog(ctx, 1, 'folders'), /EIO on write/);
    failWriteOnMatch = null;
    assert.equal(openFds.size, 0);
    assert.deepEqual(new Set(fs.readdirSync(cacheRoot)), batchesBeforeFail);

    // Partial write failure on 2nd file in file mode -> entire batchDir removed atomically.
    failWriteOnMatch = '02 song.mp3';
    await assert.rejects(() => pickerApi.openFileDialog(ctx, 10, 'files'), /EIO on write/);
    failWriteOnMatch = null;
    assert.equal(openFds.size, 0);
    assert.deepEqual(new Set(fs.readdirSync(cacheRoot)), batchesBeforeFail);

    // Destination closeSync error (e.g. ENOSPC on flush) -> rejects, deletes batchDir, leaks 0 FDs.
    selectedUris = ['file://docs/storage/Users/currentUser/Music/MyAlbum/01%20song.mp3'];
    failOnDestClose = true;
    await assert.rejects(() => pickerApi.openFileDialog(ctx, 1, 'files'), /ENOSPC on close/);
    failOnDestClose = false;
    assert.equal(openFds.size, 0);
    assert.deepEqual(new Set(fs.readdirSync(cacheRoot)), batchesBeforeFail);

    // (f) Concurrent pruneStagedCache never deletes an active in-flight batch.
    let pauseFirstCopy = null;
    let firstCopyPaused = null;
    const firstPausedPromise = new Promise((r) => { firstCopyPaused = r; });
    let hitOnce = false;
    readHook = async () => {
      if (!hitOnce) {
        hitOnce = true;
        firstCopyPaused();
        await new Promise((r) => { pauseFirstCopy = r; });
      }
    };
    selectedUris = ['file://docs/storage/Users/currentUser/Music/MyAlbum/01%20song.mp3'];
    const p1 = pickerApi.openFileDialog(ctx, 1, 'files');
    await firstPausedPromise;
    assert.equal(pickerApi.activeBatchDirs.size, 1);
    const activeDir = [...pickerApi.activeBatchDirs][0];
    // Backdate activeDir > 7 days so pruneStagedCache would delete it if not protected!
    fs.utimesSync(activeDir, oldTime, oldTime);
    selectedUris = ['file://docs/storage/Users/currentUser/Music/MyAlbum/02%20song.mp3'];
    const p2Result = await pickerApi.openFileDialog(ctx, 1, 'files');
    assert.equal(fs.existsSync(activeDir), true, 'active in-flight batch must survive concurrent prune');
    pauseFirstCopy();
    readHook = null;
    const p1Result = await p1;
    assert.equal(fs.readFileSync(p1Result[0], 'utf8'), 'track-one-bytes');
    assert.equal(fs.readFileSync(p2Result[0], 'utf8'), 'track-two-bytes');
    assert.equal(pickerApi.activeBatchDirs.size, 0);
    assert.equal(openFds.size, 0);

    // (g) Mobile files mode: uses FILE selectMode, returns own sandbox directly, stages external
    //     and cross-app URIs into sandbox cache without leaking own sandbox path for other bundle.
    selectedUris = [
      'file://com.example.app' + ownFile,
      'file://docs/storage/Users/currentUser/Music/MyAlbum/01%20song.mp3',
      'file://com.other.app' + ownFile,
    ];
    const mobileFiles = await pickerApi.openFileDialog(ctx, 500, 'files', ['Audio|.mp3']);
    assert.equal(lastSelectOptions.selectMode, 0);
    assert.equal(lastSelectOptions.maxSelectNumber, 500);
    assert.deepEqual(lastSelectOptions.fileSuffixFilters, ['Audio|.mp3']);
    assert.equal(mobileFiles.length, 3);
    assert.equal(mobileFiles[0], ownFile);
    assert.ok(mobileFiles[1].startsWith(path.join(sandboxCache, 'nsh-picked')));
    assert.equal(fs.readFileSync(mobileFiles[1], 'utf8'), 'track-one-bytes');
    assert.ok(mobileFiles[2].startsWith(path.join(sandboxCache, 'nsh-picked')));
    assert.notEqual(mobileFiles[2], ownFile);
    assert.equal(fs.readFileSync(mobileFiles[2], 'utf8'), 'track-one-bytes');
    assert.equal(openFds.size, 0);

    // (h) Desktop / 2-in-1 mode requires BOTH desktop deviceType and SysCap=true;
    //     never returns unreadable decodedPath when neither POSIX read nor openSync succeeds.
    deviceInfo.deviceType = '2in1';
    allowFolderSysCap = false;
    assert.equal(pickerApi.supportsFolderSelection(), false);

    allowFolderSysCap = true;
    assert.equal(pickerApi.supportsFolderSelection(), true);
    selectedUris = ['file://docs' + path.join(extRoot, 'MyAlbum')];
    const desktopFolder = await pickerApi.openFileDialog(ctx, 1, 'folders');
    assert.equal(lastSelectOptions.selectMode, 1);
    assert.deepEqual(desktopFolder, [path.join(extRoot, 'MyAlbum')]);

    selectedUris = [
      'file://docs' + extTrack1,
      'file://media/Audio/42/virtual.flac',
    ];
    const desktopFiles = await pickerApi.openFileDialog(ctx, 10, 'files', ['.mp3,.flac']);
    assert.equal(lastSelectOptions.selectMode, 0);
    assert.equal(lastSelectOptions.maxSelectNumber, 10);
    assert.equal(desktopFiles.length, 2);
    assert.equal(desktopFiles[0], extTrack1);
    assert.ok(desktopFiles[1].startsWith(path.join(sandboxCache, 'nsh-picked')));
    assert.equal(fs.readFileSync(desktopFiles[1], 'utf8'), 'track-two-bytes');
    assert.equal(openFds.size, 0);

    // Unreadable desktop URI must throw instead of returning an unusable decodedPath.
    selectedUris = ['file://docs/nonexistent/ghost.mp3'];
    await assert.rejects(() => pickerApi.openFileDialog(ctx, 1, 'files'));
    assert.equal(openFds.size, 0);

    // 3. NativeWebViews.ets: FileOpenFolderMode respects supportsFolderSelection() on API 26 phones
    //    and deduplicates/caps fileSuffixFilters at 100 items & 255 chars per suffix.
    const webSrc = fs.readFileSync('arkts/src/main/ets/features/NativeWebViews.ets', 'utf8');
    assert.equal(webSrc.includes('NativePicker'), false, 'NativeWebViews must remain independent of pruned NativePicker');
    const webPickBody = sliceBetween(
      webSrc,
      '  private async pickFiles(selector: FileSelectorParam): Promise<string[]> {',
      '  onLoadIntercept(',
    );
    let webSelectOpts = null;
    const WebStub = new Function(
      'canIUse', 'deviceInfo', 'picker', 'FileSelectorMode',
      stripTypeScriptTypes(
        supportsFnSrc + '\nclass WebStub {\n  closed = false;\n  context = { isActive: () => true };\n  webUIContext() { return { getHostContext: () => ({}) }; }\n' +
        webPickBody + '\n}',
      ) + '\nreturn WebStub;',
    )(
      (cap) => cap === 'SystemCapability.FileManagement.UserFileService.FolderSelection' && allowFolderSysCap,
      deviceInfo,
      {
        DocumentSelectMode: { FILE: 0, FOLDER: 1, MIXED: 2 },
        DocumentSelectOptions: class {},
        DocumentViewPicker: class {
          async select(opts) {
            webSelectOpts = opts;
            return ['file://docs/a'];
          }
        },
      },
      { FileOpenMode: 0, FileOpenMultipleMode: 1, FileOpenFolderMode: 2, FileSaveMode: 3 },
    );
    const webStub = new WebStub();

    // API 26 phone (deviceType='phone', SysCap=true): falls back to FILE mode with maxSelectNumber=500.
    deviceInfo.deviceType = 'phone';
    allowFolderSysCap = true;
    await webStub.pickFiles({ getMode: () => 2, getAcceptType: () => [] });
    assert.equal(webSelectOpts.selectMode, 0);
    assert.equal(webSelectOpts.maxSelectNumber, 500);

    // Desktop 2in1 (deviceType='2in1', SysCap=true): uses FOLDER mode and omits fileSuffixFilters.
    deviceInfo.deviceType = '2in1';
    await webStub.pickFiles({ getMode: () => 2, getAcceptType: () => ['.mp3'] });
    assert.equal(webSelectOpts.selectMode, 1);
    assert.equal(webSelectOpts.fileSuffixFilters, undefined);

    // File mode deduplicates, rejects > 255-char suffix, and caps at 100 items.
    const manyAccept = ['.mp3', '.mp3', '.' + 'x'.repeat(255)];
    for (let i = 0; i < 110; i++) {
      manyAccept.push('.e' + i);
    }
    await webStub.pickFiles({ getMode: () => 1, getAcceptType: () => manyAccept });
    assert.equal(webSelectOpts.fileSuffixFilters.length, 100);
    assert.equal(webSelectOpts.fileSuffixFilters[0], '.mp3');
    assert.equal(webSelectOpts.fileSuffixFilters[1], '.e0');
  } finally {
    fs.rmSync(tmpRoot, { recursive: true, force: true });
  }
})().catch((err) => {
  console.error(err);
  process.exit(1);
});
"#,
        );
    }

    #[test]
    fn arkts_native_location_contracts() {
        run_node_script(
            "NativeLocation.ets contract test",
            r#"
const fs = require('node:fs');
const assert = require('node:assert/strict');
const { stripTypeScriptTypes } = require('node:module');

(async () => {
  const src = fs.readFileSync('arkts/src/main/ets/features/NativeLocation.ets', 'utf8');
  assert.equal(src.includes('@hms.'), false, 'NativeLocation.ets must not import @hms.*');

  const stripped = stripTypeScriptTypes(
    src
      .replace(/^import\b[\s\S]*?;\s*$/gm, '')
      .replace(/export class NativeLocation implements LocationDriver/, 'class NativeLocation'),
  );
  const loadClass = (deps) => new Function(
    'abilityAccessCtrl', 'bundleManager', 'preferences', 'geoLocationManager', 'canIUse',
    stripped + '\nreturn NativeLocation;',
  )(deps.abilityAccessCtrl, deps.bundleManager, deps.preferences, deps.geoLocationManager, deps.canIUse);

  const PermissionStatus = { DENIED: -1, GRANTED: 0, NOT_DETERMINED: 1, INVALID: 2, RESTRICTED: 3 };
  const store = new Map();
  let flushes = 0;
  const makePrefs = () => ({
    getPreferencesSync: (_ctx, opts) => {
      assert.equal(opts.name, 'nsh-location');
      return {
        getSync: (k, def) => (store.has(k) ? store.get(k) : def),
        putSync: (k, v) => store.set(k, v),
        flush: async () => { flushes += 1; },
      };
    },
  });
  let switchListeners = [];
  const makeGeo = () => ({
    on: (ev, cb) => { assert.equal(ev, 'locationEnabledChange'); switchListeners.push(cb); },
    off: (ev, cb) => {
      assert.equal(ev, 'locationEnabledChange');
      switchListeners = switchListeners.filter((f) => f !== cb);
    },
  });

  // 1. Unavailable when SysCap is false.
  let reqDetails = [{ name: 'ohos.permission.APPROXIMATELY_LOCATION' }];
  let syscap = false;
  const NoSysCap = loadClass({
    abilityAccessCtrl: { PermissionStatus, createAtManager: () => { throw new Error('unexpected'); } },
    bundleManager: {
      BundleFlag: { GET_BUNDLE_INFO_WITH_REQUESTED_PERMISSION: 0x10 },
      getBundleInfoForSelfSync: () => ({ reqPermissionDetails: reqDetails }),
    },
    preferences: makePrefs(),
    geoLocationManager: makeGeo(),
    canIUse: (cap) => cap === 'SystemCapability.Location.Location.Core' && syscap,
  });
  const locNoSysCap = new NoSysCap({});
  assert.equal(locNoSysCap.isAvailable(), false);
  assert.equal(locNoSysCap.wasAsked(), false);
  assert.equal(locNoSysCap.queryStatus(), undefined);

  // 2. Unavailable when SysCap is true but manifest has no APPROXIMATELY_LOCATION
  //    (even if precise LOCATION alone is declared).
  syscap = true;
  reqDetails = [{ name: 'ohos.permission.LOCATION' }];
  const locPreciseOnly = new NoSysCap({});
  assert.equal(locPreciseOnly.isAvailable(), false);

  // 3. Available when declared (even in reverse order); requests APPROXIMATELY_LOCATION first,
  //    coalesces concurrent prompts, persists asked=true, and reports authoritative status.
  reqDetails = [
    { name: 'ohos.permission.LOCATION' },
    { name: 'ohos.permission.APPROXIMATELY_LOCATION' },
  ];
  let promptCalls = 0;
  let lastRequested = null;
  let releasePrompt = null;
  let nextAuthResults = [0, 0];
  let throwOnPrompt = false;
  let permOnCalls = 0;
  let permOffCalls = 0;
  const permListeners = new Set();
  const permStatusMap = new Map([
    ['ohos.permission.APPROXIMATELY_LOCATION', PermissionStatus.NOT_DETERMINED],
    ['ohos.permission.LOCATION', PermissionStatus.INVALID],
  ]);
  const LiveLocation = loadClass({
    abilityAccessCtrl: {
      PermissionStatus,
      createAtManager: () => ({
        getSelfPermissionStatus: (perm) => permStatusMap.get(perm) ?? PermissionStatus.INVALID,
        on: (event, perms, cb) => {
          if (event === 'selfPermissionStateChange' && perms.includes('ohos.permission.APPROXIMATELY_LOCATION')) {
            permOnCalls += 1;
            permListeners.add(cb);
          }
        },
        off: (event, perms, cb) => {
          if (event === 'selfPermissionStateChange' && perms.includes('ohos.permission.APPROXIMATELY_LOCATION')) {
            permOffCalls += 1;
            permListeners.delete(cb);
          }
        },
        requestPermissionsFromUser: (_ctx, perms) => {
          promptCalls += 1;
          lastRequested = perms;
          if (throwOnPrompt) {
            return Promise.reject(new Error('ability not in foreground'));
          }
          return new Promise((resolve) => {
            releasePrompt = () => resolve({ authResults: nextAuthResults });
          });
        },
      }),
    },
    bundleManager: {
      BundleFlag: { GET_BUNDLE_INFO_WITH_REQUESTED_PERMISSION: 0x10 },
      getBundleInfoForSelfSync: () => ({ reqPermissionDetails: reqDetails }),
    },
    preferences: makePrefs(),
    geoLocationManager: makeGeo(),
    canIUse: (cap) => cap === 'SystemCapability.Location.Location.Core',
  });
  const loc = new LiveLocation({});
  assert.equal(loc.isAvailable(), true);
  assert.equal(loc.wasAsked(), false);
  assert.equal(loc.queryStatus(), 'notDetermined');

  // Invalid authResults=[2, 2] must NOT set asked=true and reports prompted=false.
  nextAuthResults = [2, 2];
  const invalidReplies = [];
  const pInvalid = loc.requestPermission(10, (asked, prompted, status) => invalidReplies.push([asked, prompted, status]));
  releasePrompt();
  await pInvalid;
  assert.deepEqual(invalidReplies, [[false, false, 'notDetermined']]);
  assert.equal(loc.wasAsked(), false);
  assert.equal(store.has('asked'), false);

  // Thrown prompt reports prompted=false and preserves asked=false.
  throwOnPrompt = true;
  const thrownReplies = [];
  await loc.requestPermission(11, (asked, prompted, status) => thrownReplies.push([asked, prompted, status]));
  assert.deepEqual(thrownReplies, [[false, false, 'notDetermined']]);
  assert.equal(loc.wasAsked(), false);
  throwOnPrompt = false;

  // Normal grant coalesces concurrent calls and persists asked=true.
  promptCalls = 0;
  nextAuthResults = [0, 0];
  const replies = [];
  const p1 = loc.requestPermission(1, (asked, prompted, status) => replies.push([1, asked, prompted, status]));
  const p2 = loc.requestPermission(2, (asked, prompted, status) => replies.push([2, asked, prompted, status]));
  assert.equal(promptCalls, 1);
  assert.deepEqual(lastRequested, [
    'ohos.permission.APPROXIMATELY_LOCATION',
    'ohos.permission.LOCATION',
  ]);
  permStatusMap.set('ohos.permission.APPROXIMATELY_LOCATION', PermissionStatus.GRANTED);
  permStatusMap.set('ohos.permission.LOCATION', PermissionStatus.GRANTED);
  releasePrompt();
  await Promise.all([p1, p2]);
  assert.deepEqual(replies, [
    [1, true, true, 'granted'],
    [2, true, true, 'granted'],
  ]);
  assert.equal(loc.wasAsked(), true);
  assert.equal(store.get('asked'), true);
  assert.equal(flushes, 1);

  // 4. Authoritative NOT_DETERMINED ("Ask each time") overrides sticky asked=true.
  permStatusMap.set('ohos.permission.APPROXIMATELY_LOCATION', PermissionStatus.NOT_DETERMINED);
  const locReloaded = new LiveLocation({});
  assert.equal(locReloaded.wasAsked(), true);
  assert.equal(locReloaded.queryStatus(), 'notDetermined');
  assert.equal(locReloaded.wasAsked(), false);
  assert.equal(store.get('asked'), false);

  // 5. DENIED APPROXIMATELY_LOCATION reports "denied" even if LOCATION is NOT_DETERMINED.
  permStatusMap.set('ohos.permission.APPROXIMATELY_LOCATION', PermissionStatus.DENIED);
  permStatusMap.set('ohos.permission.LOCATION', PermissionStatus.NOT_DETERMINED);
  assert.equal(locReloaded.queryStatus(), 'denied');

  // 6. Post-prompt NOT_DETERMINED ("Ask each time") keeps asked=false without redundant flush.
  permStatusMap.set('ohos.permission.APPROXIMATELY_LOCATION', PermissionStatus.NOT_DETERMINED);
  const flushesBefore = flushes;
  nextAuthResults = [-1, -1];
  const askEachReplies = [];
  const pAskEach = locReloaded.requestPermission(12, (asked, prompted, status) =>
    askEachReplies.push([asked, prompted, status]),
  );
  releasePrompt();
  await pAskEach;
  assert.deepEqual(askEachReplies, [[false, true, 'notDetermined']]);
  assert.equal(locReloaded.wasAsked(), false);
  assert.equal(flushes, flushesBefore);

  // 7. Shared module-level selfPermissionStateChange listener across 2 windows (PC 2in1).
  const locWin2 = new LiveLocation({});
  const statusEvents1 = [];
  const statusEvents2 = [];
  locReloaded.observeStatusChange((s) => statusEvents1.push(s));
  locWin2.observeStatusChange((s) => statusEvents2.push(s));
  assert.equal(permOnCalls, 1, 'second window must share single selfPermissionStateChange listener');
  permStatusMap.set('ohos.permission.APPROXIMATELY_LOCATION', PermissionStatus.GRANTED);
  for (const cb of [...permListeners]) {
    cb({ permissionName: 'ohos.permission.APPROXIMATELY_LOCATION' });
  }
  assert.deepEqual(statusEvents1, ['granted']);
  assert.deepEqual(statusEvents2, ['granted']);

  // 8. locationEnabledChange subscription forwards updates and unsubscribes on close.
  const enabledEvents = [];
  locReloaded.observeEnabledChange((enabled) => enabledEvents.push(enabled));
  assert.equal(switchListeners.length, 1);
  switchListeners[0](false);
  switchListeners[0](true);
  assert.deepEqual(enabledEvents, [false, true]);
  locReloaded.close();
  assert.equal(switchListeners.length, 0);
  assert.equal(permOffCalls, 0, 'listener stays active while second window is alive');
  locWin2.close();
  assert.equal(permOffCalls, 1, 'listener unregisters once last window closes');

  // 6. Closing suppresses reply after in-flight prompt finishes.
  const locClosed = new LiveLocation({});
  const closedReplies = [];
  const p3 = locClosed.requestPermission(3, (asked, prompted) => closedReplies.push([asked, prompted]));
  locClosed.close();
  releasePrompt();
  await p3;
  assert.deepEqual(closedReplies, []);
})().catch((err) => {
  console.error(err);
  process.exit(1);
});
"#,
        );
    }

    #[test]
    fn arkts_native_camera_picker_and_permission_contracts() {
        run_node_script(
            "ArkTS NativeCamera contract test",
            r#"
const fs = require('node:fs');
const assert = require('node:assert/strict');
const { stripTypeScriptTypes } = require('node:module');

const src = fs.readFileSync('arkts/src/main/ets/features/NativeCamera.ets', 'utf8');
assert.equal(src.includes('@hms.'), false, 'NativeCamera.ets must not import @hms.*');
assert.equal(src.includes('@ohos.multimedia.cameraPicker'), true);

const body = src
  .replace(/^import[\s\S]*?;\n/gm, '')
  .replace(/^export \{[\s\S]*?;\n/gm, '')
  .replace(/^export function /gm, 'function ')
  .replace(/^export class /gm, 'class ');

let syscapCamera = true;
let bundleInfoImpl = () => ({ reqPermissionDetails: [], appInfo: { accessTokenId: 77 } });
let grantStatus = -1;
let requestPermissionImpl = async () => ({ authResults: [0] });
let requestPermissionCalls = 0;
let pickImpl = async () => ({ resultCode: 0, resultUri: 'file://app/cache/capture-1.jpg', mediaType: 'photo' });
let lastPickCall = null;
let openFds = new Set();
let nextFd = 10;
let openImpl = (target) => {
  const fd = nextFd++;
  openFds.add(fd);
  return { fd, target };
};
let statSize = 0;

const factory = new Function(
  'abilityAccessCtrl',
  'bundleManager',
  'fs',
  'fileUri',
  'camera',
  'cameraPicker',
  'canIUse',
  stripTypeScriptTypes(body) + '\nreturn { isCameraPickerAvailable, NativeCamera };',
);

const { isCameraPickerAvailable, NativeCamera } = factory(
  {
    GrantStatus: { PERMISSION_DENIED: -1, PERMISSION_GRANTED: 0 },
    createAtManager: () => ({
      checkAccessTokenSync: () => grantStatus,
      requestPermissionsFromUser: async (_ctx, perms) => {
        requestPermissionCalls += 1;
        assert.deepEqual(perms, ['ohos.permission.CAMERA']);
        return requestPermissionImpl();
      },
    }),
  },
  {
    BundleFlag: {
      GET_BUNDLE_INFO_WITH_APPLICATION: 0x01,
      GET_BUNDLE_INFO_WITH_REQUESTED_PERMISSION: 0x10,
    },
    getBundleInfoForSelfSync: (flags) => {
      assert.equal(flags, 0x11);
      return bundleInfoImpl();
    },
  },
  {
    OpenMode: { READ_ONLY: 0 },
    openSync: (target) => openImpl(target),
    closeSync: (file) => {
      openFds.delete(file.fd);
    },
    statSync: () => ({ size: statSize }),
  },
  {
    getUriFromPath: (p) => `file://com.example.app${p}`,
  },
  {
    CameraPosition: { CAMERA_POSITION_BACK: 1 },
  },
  {
    PickerMediaType: { PHOTO: 'photo' },
    pick: async (ctx, types, profile) => {
      lastPickCall = { ctx, types, profile };
      return pickImpl(ctx, types, profile);
    },
  },
  (cap) => cap === 'SystemCapability.Multimedia.Camera.Core' && syscapCamera,
);

(async () => {
  // 1. SysCap detection.
  syscapCamera = true;
  assert.equal(isCameraPickerAvailable(), true);
  syscapCamera = false;
  assert.equal(isCameraPickerAvailable(), false);

  const ctx = { tag: 'ability-ctx' };
  const driver = new NativeCamera(ctx);

  // 2. Undeclared CAMERA permission skips permission request, captures via resultUri, and closes fd.
  const events = [];
  await driver.takePhoto(1, '/cache/nsh-camera/capture-1.jpg', () => false, (ev) => {
    if (ev.file) {
      assert.equal(openFds.has(ev.file.fd), true, 'fd must remain open synchronously during reply');
    }
    events.push(ev);
  });
  assert.equal(requestPermissionCalls, 0);
  assert.deepEqual(lastPickCall.types, ['photo']);
  assert.equal(lastPickCall.profile.cameraPosition, 1);
  assert.equal(lastPickCall.profile.saveUri, 'file://com.example.app/cache/nsh-camera/capture-1.jpg');
  assert.equal(events.length, 1);
  assert.equal(events[0].phase, 'captured');
  assert.equal(events[0].file.name, 'photo.jpg');
  assert.equal(openFds.size, 0, 'fd must be closed in finally');

  // 3. Bundle permission query failure fails closed instead of silently proceeding.
  bundleInfoImpl = () => { throw { code: 17700001, message: 'bundle error' }; };
  lastPickCall = null;
  events.length = 0;
  await driver.takePhoto(2, '/cache/nsh-camera/capture-2.jpg', () => false, (ev) => events.push(ev));
  assert.equal(lastPickCall, null);
  assert.deepEqual(events, [{ phase: 'failed', error: '17700001: bundle error' }]);

  // 4. Declared CAMERA permission + already granted skips prompt.
  bundleInfoImpl = () => ({
    reqPermissionDetails: [{ name: 'ohos.permission.CAMERA' }],
    appInfo: { accessTokenId: 77 },
  });
  grantStatus = 0;
  events.length = 0;
  await driver.takePhoto(3, '/cache/nsh-camera/capture-3.jpg', () => false, (ev) => events.push(ev));
  assert.equal(requestPermissionCalls, 0);
  assert.equal(events[0].phase, 'captured');
  assert.equal(openFds.size, 0);

  // 5. Declared CAMERA permission: -1 -> denied, 2 or [] -> failed (never falsely denied).
  grantStatus = -1;
  requestPermissionImpl = async () => ({ authResults: [-1] });
  lastPickCall = null;
  events.length = 0;
  await driver.takePhoto(4, '/cache/nsh-camera/capture-4.jpg', () => false, (ev) => events.push(ev));
  assert.equal(requestPermissionCalls, 1);
  assert.equal(lastPickCall, null);
  assert.deepEqual(events, [{ phase: 'denied' }]);

  requestPermissionImpl = async () => ({ authResults: [2] });
  events.length = 0;
  await driver.takePhoto(5, '/cache/nsh-camera/capture-5.jpg', () => false, (ev) => events.push(ev));
  assert.equal(lastPickCall, null);
  assert.deepEqual(events, [{ phase: 'failed', error: 'camera permission request failed (code 2)' }]);

  requestPermissionImpl = async () => ({ authResults: [] });
  events.length = 0;
  await driver.takePhoto(6, '/cache/nsh-camera/capture-6.jpg', () => false, (ev) => events.push(ev));
  assert.equal(lastPickCall, null);
  assert.deepEqual(events, [{ phase: 'failed', error: 'camera permission request returned no result' }]);

  // 6. Pre-picker cancellation (dropped PhotoFuture during permission prompt) skips pick() and replies cancelled.
  requestPermissionImpl = async () => {
    driver.cancel(7);
    return { authResults: [0] };
  };
  lastPickCall = null;
  events.length = 0;
  await driver.takePhoto(7, '/cache/nsh-camera/capture-7.jpg', () => false, (ev) => events.push(ev));
  assert.equal(lastPickCall, null, 'pick() must not launch when cancelled during permission check');
  assert.deepEqual(events, [{ phase: 'cancelled' }]);

  // 7. In-flight cancellation during pick() skips file open and replies cancelled once picker finishes.
  bundleInfoImpl = () => ({ reqPermissionDetails: [], appInfo: { accessTokenId: 77 } });
  let openedDuringCancelled = false;
  const origOpenImpl = openImpl;
  openImpl = (target) => {
    openedDuringCancelled = true;
    return origOpenImpl(target);
  };
  pickImpl = async () => {
    driver.cancel(8);
    return { resultCode: 0, resultUri: 'file://app/cache/capture-8.jpg', mediaType: 'photo' };
  };
  events.length = 0;
  await driver.takePhoto(8, '/cache/nsh-camera/capture-8.jpg', () => false, (ev) => events.push(ev));
  assert.equal(openedDuringCancelled, false);
  assert.deepEqual(events, [{ phase: 'cancelled' }]);
  openImpl = origOpenImpl;

  // 8. Resolved PickerResult classification: -1 -> cancelled, 201 -> denied, 801 -> unavailable,
  //    positive error -> failed, null -> failed, 0 + empty uri + non-empty savePath -> captured,
  //    0 + empty uri + empty savePath -> cancelled.
  pickImpl = async () => null;
  events.length = 0;
  await driver.takePhoto(9, '/cache/nsh-camera/capture-9.jpg', () => false, (ev) => events.push(ev));
  assert.deepEqual(events, [{ phase: 'failed', error: 'camera picker returned no result' }]);

  pickImpl = async () => ({ resultCode: -1, resultUri: '', mediaType: 'photo' });
  events.length = 0;
  await driver.takePhoto(10, '/cache/nsh-camera/capture-10.jpg', () => false, (ev) => events.push(ev));
  assert.deepEqual(events, [{ phase: 'cancelled' }]);

  pickImpl = async () => ({ resultCode: 201, resultUri: '', mediaType: 'photo' });
  events.length = 0;
  await driver.takePhoto(11, '/cache/nsh-camera/capture-11.jpg', () => false, (ev) => events.push(ev));
  assert.deepEqual(events, [{ phase: 'denied' }]);

  pickImpl = async () => ({ resultCode: 801, resultUri: '', mediaType: 'photo' });
  events.length = 0;
  await driver.takePhoto(12, '/cache/nsh-camera/capture-12.jpg', () => false, (ev) => events.push(ev));
  assert.deepEqual(events, [{ phase: 'unavailable' }]);

  pickImpl = async () => ({ resultCode: 7400201, resultUri: '', mediaType: 'photo' });
  events.length = 0;
  await driver.takePhoto(13, '/cache/nsh-camera/capture-13.jpg', () => false, (ev) => events.push(ev));
  assert.deepEqual(events, [{ phase: 'failed', error: 'camera picker failed (code 7400201)' }]);

  // resultCode === 0 with empty resultUri recovers saved bytes from savePath when non-empty.
  pickImpl = async () => ({ resultCode: 0, resultUri: '', mediaType: 'photo' });
  statSize = 4096;
  events.length = 0;
  await driver.takePhoto(14, '/cache/nsh-camera/capture-14.jpg', () => false, (ev) => events.push(ev));
  assert.equal(events.length, 1);
  assert.equal(events[0].phase, 'captured');
  assert.ok(events[0].file);
  assert.equal(openFds.size, 0);

  // resultCode === 0 with empty resultUri and 0-byte savePath resolves as failed (real cancel is -1).
  statSize = 0;
  events.length = 0;
  await driver.takePhoto(15, '/cache/nsh-camera/capture-15.jpg', () => false, (ev) => events.push(ev));
  assert.deepEqual(events, [{ phase: 'failed', error: 'camera picker returned no photo output' }]);

  // 9. Opening resultUri failure must surface primaryError when savePath is still 0 bytes,
  //    and fall back to savePath only when savePath has written bytes.
  pickImpl = async () => ({ resultCode: 0, resultUri: 'file://other/unopenable.jpg', mediaType: 'photo' });
  openImpl = (target) => {
    if (target.startsWith('file://other')) {
      throw { code: 13900012, message: 'Permission denied' };
    }
    const fd = nextFd++;
    openFds.add(fd);
    return { fd, target };
  };
  statSize = 0;
  events.length = 0;
  await driver.takePhoto(16, '/cache/nsh-camera/capture-16.jpg', () => false, (ev) => events.push(ev));
  assert.deepEqual(events, [{ phase: 'failed', error: '13900012: Permission denied' }]);
  assert.equal(openFds.size, 0);

  statSize = 2048;
  events.length = 0;
  await driver.takePhoto(21, '/cache/nsh-camera/capture-21.jpg', () => false, (ev) => events.push(ev));
  assert.equal(events[0].phase, 'captured');
  assert.ok(events[0].file);
  assert.equal(openFds.size, 0);

  // 10. Rejected error code mapping: 201 -> denied, 801 -> unavailable, other -> failed.
  pickImpl = async () => { throw { code: 201, message: 'Permission denied' }; };
  events.length = 0;
  await driver.takePhoto(17, '/cache/nsh-camera/capture-17.jpg', () => false, (ev) => events.push(ev));
  assert.deepEqual(events, [{ phase: 'denied' }]);

  pickImpl = async () => { throw { code: 801, message: 'Capability not supported' }; };
  events.length = 0;
  await driver.takePhoto(18, '/cache/nsh-camera/capture-18.jpg', () => false, (ev) => events.push(ev));
  assert.deepEqual(events, [{ phase: 'unavailable' }]);

  pickImpl = async () => { throw { code: 7400201, message: 'Service fatal' }; };
  events.length = 0;
  await driver.takePhoto(19, '/cache/nsh-camera/capture-19.jpg', () => false, (ev) => events.push(ev));
  assert.deepEqual(events, [{ phase: 'failed', error: '7400201: Service fatal' }]);

  // 11. Closed driver suppresses late replies.
  pickImpl = async () => ({ resultCode: -1, resultUri: '', mediaType: 'photo' });
  driver.close();
  events.length = 0;
  await driver.takePhoto(20, '/cache/nsh-camera/capture-20.jpg', () => false, (ev) => events.push(ev));
  assert.deepEqual(events, []);
})().catch((err) => {
  console.error(err);
  process.exit(1);
});
"#,
        );
    }

    #[test]
    fn native_photos_arkts_contracts() {
        run_node_script(
            "NativePhotos.ets contract test",
            r#"
const fs = require('node:fs');
const assert = require('node:assert/strict');
const { stripTypeScriptTypes } = require('node:module');

const src = fs.readFileSync('arkts/src/main/ets/features/NativePhotos.ets', 'utf8');
assert.equal(src.includes('@hms.'), false, 'NativePhotos.ets must not import @hms.*');
assert.equal(src.includes('fs.openSync('), false, 'NativePhotos.ets must use async fs.open');

const hostSrc = fs.readFileSync('arkts/src/main/ets/core/NshHost.ets', 'utf8');
assert.ok(hostSrc.includes('command.kind === "photos-cancel"'), 'NshHost must dispatch photos-cancel');
assert.ok(hostSrc.includes('this.photos?.syncPermissionState()'), 'NshHost must sync photo permission on active');
assert.ok(hostSrc.includes('nshPhotosSyncState'), 'NshHost must wire nshPhotosSyncState');
assert.ok(hostSrc.includes('NSH photos thumbnail delivery:'), 'NshHost must have fallback delivery error handling for thumbnail');
assert.ok(hostSrc.includes('NSH photos load delivery:'), 'NshHost must have fallback delivery error handling for load');
assert.ok(hostSrc.includes('NSH photos recent delivery:'), 'NshHost must have fallback delivery error handling for recent');
assert.ok(hostSrc.includes('NSH photos access delivery:'), 'NshHost must have fallback delivery error handling for access');

const body = src
  .replace(/^import[\s\S]*?from\s+["'][^"']+["'];\s*$/gm, '')
  .replace(/export class NativePhotos\b/, 'class NativePhotos');
const stripped = stripTypeScriptTypes(body) + '\nreturn { NativePhotos };';
const loadModule = new Function(
  'abilityAccessCtrl',
  'bundleManager',
  'dataSharePredicates',
  'preferences',
  'fs',
  'image',
  'photoAccessHelper',
  'canIUse',
  stripped,
);

(async () => {
  let hasSysCap = true;
  let declaredPerms = ['ohos.permission.READ_IMAGEVIDEO'];
  const prefStore = new Map();
  let prefFlushes = 0;
  let requestPermCalls = 0;
  let nextAuthResults = [0];
  let pendingPermResolver = null;
  let selfPermStatus = 1; // NOT_DETERMINED
  let selfPermThrows = false;
  let registerShouldThrow = false;
  let registerCalls = [];
  let unregisterCalls = [];
  let permChangeListeners = [];
  let permOffCalls = 0;
  let helperReleases = 0;
  let openFds = new Set();
  let nextFd = 50;
  let pendingOpenHook = null;
  let lastFetchOptions = null;
  let fetchResultsQueue = [];
  let closedFetchResults = 0;

  const photoAccessHelper = {
    PhotoType: { IMAGE: 1, VIDEO: 2 },
    PhotoKeys: {
      URI: 'uri',
      PHOTO_TYPE: 'media_type',
      DISPLAY_NAME: 'display_name',
      DATE_ADDED: 'date_added',
      WIDTH: 'width',
      HEIGHT: 'height',
      ORIENTATION: 'orientation',
    },
    DefaultChangeUri: { DEFAULT_PHOTO_URI: 'file://media/Photo' },
    getPhotoAccessHelper: () => ({
      async getAssets(options) {
        lastFetchOptions = options;
        const next = fetchResultsQueue.shift();
        if (typeof next === 'function') {
          return await next(options);
        }
        if (next instanceof Error || (next && typeof next.code === 'number')) {
          throw next;
        }
        return next;
      },
      registerChange(uri, forChildUris, cb) {
        if (registerShouldThrow) {
          throw { code: 14000011, message: 'service busy' };
        }
        registerCalls.push({ uri, forChildUris, cb });
      },
      unRegisterChange(uri, cb) {
        unregisterCalls.push({ uri, cb });
      },
      async release() {
        helperReleases += 1;
      },
    }),
  };

  class DataSharePredicates {
    constructor() {
      this.ops = [];
    }
    equalTo(field, value) {
      this.ops.push(['equalTo', field, value]);
      return this;
    }
    orderByDesc(field) {
      this.ops.push(['orderByDesc', field]);
      return this;
    }
    limit(total, offset) {
      this.ops.push(['limit', total, offset]);
      return this;
    }
  }

  let packerCreations = 0;
  let packerReleases = 0;
  let packPayload = new Uint8Array([0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10]).buffer;
  const image = {
    createImagePacker: () => {
      packerCreations += 1;
      return {
        async packToData(_pm, opts) {
          assert.equal(opts.format, 'image/jpeg');
          assert.equal(opts.quality, 90);
          return packPayload;
        },
        async release() {
          packerReleases += 1;
        },
      };
    },
  };

  const mockFs = {
    OpenMode: { READ_ONLY: 0 },
    openSync() {
      throw new Error('openSync must not be called');
    },
    async open(uri, mode) {
      assert.equal(mode, 0);
      if (pendingOpenHook) {
        const hook = pendingOpenHook;
        pendingOpenHook = null;
        await hook();
      }
      const fd = nextFd++;
      openFds.add(fd);
      return { fd, uri };
    },
    async close(file) {
      const fd = typeof file === 'number' ? file : file.fd;
      assert.ok(openFds.has(fd), `double close of fd ${fd}`);
      openFds.delete(fd);
    },
    closeSync(file) {
      const fd = typeof file === 'number' ? file : file.fd;
      assert.ok(openFds.has(fd), `double closeSync of fd ${fd}`);
      openFds.delete(fd);
    },
  };

  const bundleManager = {
    BundleFlag: { GET_BUNDLE_INFO_WITH_REQUESTED_PERMISSION: 0x10 },
    getBundleInfoForSelfSync(flags) {
      assert.equal(flags, 0x10);
      return {
        reqPermissionDetails: declaredPerms.map((name) => ({ name })),
      };
    },
  };

  const preferences = {
    getPreferencesSync(_ctx, opts) {
      assert.equal(opts.name, 'nsh-photos');
      return {
        getSync(key, def) {
          return prefStore.has(key) ? prefStore.get(key) : def;
        },
        putSync(key, value) {
          prefStore.set(key, value);
        },
        async flush() {
          prefFlushes += 1;
        },
      };
    },
  };

  const abilityAccessCtrl = {
    PermissionStatus: {
      DENIED: -1,
      GRANTED: 0,
      NOT_DETERMINED: 1,
      INVALID: 2,
      RESTRICTED: 3,
    },
    PermissionStateChangeType: {
      PERMISSION_REVOKED_OPER: 0,
      PERMISSION_GRANTED_OPER: 1,
    },
    createAtManager: () => ({
      getSelfPermissionStatus(perm) {
        assert.equal(perm, 'ohos.permission.READ_IMAGEVIDEO');
        if (selfPermThrows) {
          throw { code: 12100007, message: 'service error' };
        }
        return selfPermStatus;
      },
      on(type, list, cb) {
        assert.equal(type, 'selfPermissionStateChange');
        assert.deepEqual(list, ['ohos.permission.READ_IMAGEVIDEO']);
        permChangeListeners.push(cb);
      },
      off(type, list, cb) {
        assert.equal(type, 'selfPermissionStateChange');
        assert.deepEqual(list, ['ohos.permission.READ_IMAGEVIDEO']);
        permOffCalls += 1;
        permChangeListeners = permChangeListeners.filter((item) => item !== cb);
      },
      async requestPermissionsFromUser(_ctx, list) {
        assert.deepEqual(list, ['ohos.permission.READ_IMAGEVIDEO']);
        requestPermCalls += 1;
        if (pendingPermResolver) {
          return await new Promise((resolve) => {
            const hook = pendingPermResolver;
            pendingPermResolver = null;
            hook(resolve);
          });
        }
        return { authResults: nextAuthResults };
      },
    }),
  };

  const { NativePhotos } = loadModule(
    abilityAccessCtrl,
    bundleManager,
    { DataSharePredicates },
    preferences,
    mockFs,
    image,
    photoAccessHelper,
    (cap) => cap === 'SystemCapability.FileManagement.PhotoAccessHelper.Core' && hasSysCap,
  );

  // 1. Availability checks SysCap, READ_IMAGEVIDEO declaration, and PermissionStatus.INVALID.
  declaredPerms = ['ohos.permission.INTERNET'];
  const unavailable = new NativePhotos({}, () => {}, () => {});
  assert.equal(unavailable.isAvailable(), false);
  assert.equal(unavailable.hasAsked(), false);

  declaredPerms = ['ohos.permission.READ_IMAGEVIDEO'];
  hasSysCap = false;
  assert.equal(new NativePhotos({}, () => {}, () => {}).isAvailable(), false);

  hasSysCap = true;
  selfPermStatus = 2; // INVALID
  assert.equal(new NativePhotos({}, () => {}, () => {}).isAvailable(), false);

  // Authoritative getSelfPermissionStatus overrides stale preferences.
  prefStore.set('asked', true);
  selfPermStatus = 1; // NOT_DETERMINED
  const resetSession = new NativePhotos({}, () => {}, () => {});
  assert.equal(resetSession.isAvailable(), true);
  assert.equal(resetSession.hasAsked(), false);
  resetSession.close();
  prefStore.clear();

  selfPermStatus = -1; // DENIED
  const deniedSession = new NativePhotos({}, () => {}, () => {});
  assert.equal(deniedSession.hasAsked(), true);
  deniedSession.close();

  selfPermStatus = 3; // RESTRICTED
  const restrictedSession = new NativePhotos({}, () => {}, () => {});
  assert.equal(restrictedSession.hasAsked(), true);
  restrictedSession.close();

  // Preferences fallback when getSelfPermissionStatus throws.
  prefStore.set('asked', true);
  selfPermThrows = true;
  const fallbackAsked = new NativePhotos({}, () => {}, () => {});
  assert.equal(fallbackAsked.hasAsked(), true);
  fallbackAsked.close();
  selfPermThrows = false;
  prefStore.clear();
  selfPermStatus = 1; // NOT_DETERMINED

  // 2. authResults=[2] (INVALID) and mid-dialog close must NOT persist asked=true.
  const invalidPrompt = new NativePhotos({}, () => {}, () => {});
  nextAuthResults = [2];
  let invalidPromptReply = null;
  await invalidPrompt.requestAccess((r) => { invalidPromptReply = r; });
  assert.equal(invalidPrompt.hasAsked(), false);
  assert.equal(prefStore.has('asked'), false);
  assert.deepEqual(invalidPromptReply, { granted: false, asked: false, observing: undefined });
  invalidPrompt.close();

  const closingPrompt = new NativePhotos({}, () => {}, () => {});
  let resolveClosedDialog = null;
  pendingPermResolver = (resolve) => { resolveClosedDialog = resolve; };
  let closedPromptReplied = false;
  const closedPromptTask = closingPrompt.requestAccess(() => { closedPromptReplied = true; });
  closingPrompt.close();
  resolveClosedDialog({ authResults: [-1] });
  await closedPromptTask;
  assert.equal(closedPromptReplied, false);
  assert.equal(prefStore.has('asked'), false, 'closed window must not persist asked=true');

  // 3. registerChange failure returns false so retry works; concurrent requestAccess coalesces.
  let changeEvents = 0;
  const syncEvents = [];
  const photos = new NativePhotos(
    {},
    () => { changeEvents += 1; },
    (asked, observing) => { syncEvents.push({ asked, observing }); },
  );
  assert.equal(photos.isAvailable(), true);
  assert.equal(photos.hasAsked(), false);

  registerShouldThrow = true;
  assert.equal(photos.observe(), false);
  assert.equal(registerCalls.length, 0);
  registerShouldThrow = false;

  nextAuthResults = [0];
  requestPermCalls = 0;
  prefFlushes = 0;
  const accessReplies = [];
  await Promise.all([
    photos.requestAccess((r) => accessReplies.push(r)),
    photos.requestAccess((r) => accessReplies.push(r)),
  ]);
  assert.equal(requestPermCalls, 1);
  assert.equal(prefStore.get('asked'), true);
  assert.equal(prefFlushes, 1);
  assert.equal(photos.hasAsked(), true);
  assert.deepEqual(accessReplies, [
    { granted: true, asked: true, observing: true },
    { granted: true, asked: true, observing: true },
  ]);
  assert.equal(registerCalls.length, 1);
  assert.equal(registerCalls[0].uri, 'file://media/Photo');
  assert.equal(registerCalls[0].forChildUris, true);
  // Idempotent observe does not double-register.
  assert.equal(photos.observe(), true);
  assert.equal(registerCalls.length, 1);
  registerCalls[0].cb({ type: 0, uris: [], extraUris: [] });
  assert.equal(changeEvents, 1);

  // 4. Process-wide singleton observer & shared selfPermissionStateChange listener across two windows (2in1).
  selfPermStatus = 0; // GRANTED
  const permOnBeforeWin2 = permChangeListeners.size;
  const syncEvents2 = [];
  const secondSession = new NativePhotos(
    {},
    () => {},
    (asked, observing) => { syncEvents2.push({ asked, observing }); },
  );
  assert.equal(permChangeListeners.size, permOnBeforeWin2, 'second window must not register duplicate selfPermissionStateChange');
  assert.equal(secondSession.observe(), true);
  assert.equal(registerCalls.length, 1, 'second window must not register duplicate DEFAULT_PHOTO_URI');
  assert.deepEqual(syncEvents.at(-1), { asked: undefined, observing: true });
  secondSession.close();
  assert.equal(permChangeListeners.size, permOnBeforeWin2, 'closing second window must keep shared listener alive for first window');

  // 5. External revocation + foreground grant reconciliation via selfPermissionStateChange & syncPermissionState.
  selfPermStatus = 1; // NOT_DETERMINED
  for (const listener of [...permChangeListeners]) {
    listener({
      change: abilityAccessCtrl.PermissionStateChangeType.PERMISSION_REVOKED_OPER,
      tokenID: 1,
      permissionName: 'ohos.permission.READ_IMAGEVIDEO',
    });
  }
  assert.equal(unregisterCalls.length, 1);
  assert.equal(photos.hasAsked(), false);
  assert.deepEqual(syncEvents.at(-1), { asked: false, observing: false });

  // External grant in Settings fires selfPermissionStateChange and restarts observation.
  selfPermStatus = 0; // GRANTED
  for (const listener of [...permChangeListeners]) {
    listener({
      change: abilityAccessCtrl.PermissionStateChangeType.PERMISSION_GRANTED_OPER,
      tokenID: 1,
      permissionName: 'ohos.permission.READ_IMAGEVIDEO',
    });
  }
  assert.equal(registerCalls.length, 2);
  assert.deepEqual(syncEvents.at(-1), { asked: undefined, observing: true });

  // Foreground syncPermissionState reconciles external revocation -> stopped observer + asked=true.
  selfPermStatus = -1; // DENIED
  photos.syncPermissionState();
  assert.equal(unregisterCalls.length, 2);
  assert.equal(photos.hasAsked(), true);
  assert.deepEqual(syncEvents.at(-1), { asked: true, observing: false });

  // Foreground syncPermissionState reconciles external grant -> restarts observer.
  selfPermStatus = 0; // GRANTED
  photos.syncPermissionState();
  assert.equal(registerCalls.length, 3);
  assert.deepEqual(syncEvents.at(-1), { asked: undefined, observing: true });

  // 6. recent() uses expected predicates/columns and always closes fetchResult.
  const makeFetchResult = (items) => ({
    getCount: () => items.length,
    getAllObjects: async () => items,
    getFirstObject: async () => items[0],
    close: () => { closedFetchResults += 1; },
  });
  fetchResultsQueue.push(
    makeFetchResult([
      {
        uri: 'file://media/Photo/1/IMG_001.jpg',
        photoType: 1,
        displayName: 'IMG_001.jpg',
        get: (k) => ({ width: 4032, height: 3024, orientation: 90 }[k]),
      },
    ]),
  );
  let recentReply = null;
  await photos.recent(10, 25, (r) => { recentReply = r; });
  assert.deepEqual(lastFetchOptions.fetchColumns, ['width', 'height', 'orientation']);
  assert.deepEqual(lastFetchOptions.predicates.ops, [
    ['equalTo', 'media_type', 1],
    ['orderByDesc', 'date_added'],
    ['limit', 25, 0],
  ]);
  assert.deepEqual(recentReply, {
    assets: [{ id: 'file://media/Photo/1/IMG_001.jpg', width: 4032, height: 3024, orientation: 90 }],
  });
  assert.equal(closedFetchResults, 1);

  // 7. thumbnail() primary path releases both pixelMap and packer in finally.
  let pixelMapReleases = 0;
  fetchResultsQueue.push(
    makeFetchResult([
      {
        uri: 'file://media/Photo/1/IMG_001.jpg',
        photoType: 1,
        displayName: 'IMG_001.jpg',
        async getThumbnail(size) {
          assert.deepEqual(size, { width: 256, height: 256 });
          return {
            async getImageInfo() { return { size: { width: 256, height: 192 } }; },
            async release() { pixelMapReleases += 1; },
          };
        },
      },
    ]),
  );
  let thumbReply = null;
  await photos.thumbnail(11, 'file://media/Photo/1/IMG_001.jpg', 256, (r) => { thumbReply = r; });
  assert.equal(thumbReply.name, 'IMG_001.jpg');
  assert.equal(thumbReply.width, 256);
  assert.equal(thumbReply.height, 192);
  assert.equal(thumbReply.bytes.length, 6);
  assert.equal(pixelMapReleases, 1);
  assert.equal(packerReleases, 1);
  assert.equal(closedFetchResults, 2);

  // 8. cancel(requestId) aborts in-flight thumbnail before packing/opening and still releases pixelMap.
  let resolveCancelledThumb = null;
  fetchResultsQueue.push(
    makeFetchResult([
      {
        uri: 'file://media/Photo/1/IMG_001.jpg',
        photoType: 1,
        displayName: 'IMG_001.jpg',
        async getThumbnail() {
          return await new Promise((resolve) => { resolveCancelledThumb = resolve; });
        },
      },
    ]),
  );
  const packerBeforeCancel = packerCreations;
  let cancelledThumbReplied = false;
  const cancelledThumbTask = photos.thumbnail(
    12,
    'file://media/Photo/1/IMG_001.jpg',
    256,
    () => { cancelledThumbReplied = true; },
  );
  while (resolveCancelledThumb === null) {
    await new Promise((r) => setTimeout(r, 0));
  }
  photos.cancel(12);
  resolveCancelledThumb({
    async getImageInfo() { throw new Error('getImageInfo must not run after cancel'); },
    async release() { pixelMapReleases += 1; },
  });
  await cancelledThumbTask;
  assert.equal(cancelledThumbReplied, false);
  assert.equal(packerCreations, packerBeforeCancel, 'packer must not be created for cancelled thumbnail');
  assert.equal(pixelMapReleases, 2, 'pixelMap must still be released on cancel');

  // 9. thumbnail() falls back to async fs.open/close fd when getThumbnail fails with non-permission error.
  fetchResultsQueue.push(
    makeFetchResult([
      {
        uri: 'file://media/Photo/2/IMG_002.heic',
        photoType: 1,
        displayName: 'IMG_002.heic',
        async getThumbnail() {
          throw { code: 14000011, message: 'thumbnail missing' };
        },
      },
    ]),
  );
  let fallbackFdAliveDuringReply = false;
  let fallbackReply = null;
  await photos.thumbnail(13, 'file://media/Photo/2/IMG_002.heic', 200, (r) => {
    fallbackReply = r;
    fallbackFdAliveDuringReply = openFds.has(r.fd);
  });
  assert.equal(fallbackFdAliveDuringReply, true);
  assert.equal(fallbackReply.name, 'IMG_002.heic');
  assert.equal(openFds.size, 0, 'fallback fd must be closed in finally');

  // 10. thumbnail() does NOT fall back on 201/13900012 permission error.
  fetchResultsQueue.push(
    makeFetchResult([
      {
        uri: 'file://media/Photo/3/IMG_003.jpg',
        photoType: 1,
        displayName: 'IMG_003.jpg',
        async getThumbnail() {
          throw { code: 13900012, message: 'Permission denied' };
        },
      },
    ]),
  );
  let deniedThumbReply = null;
  await photos.thumbnail(14, 'file://media/Photo/3/IMG_003.jpg', 200, (r) => { deniedThumbReply = r; });
  assert.equal(deniedThumbReply.errorCode, 13900012);
  assert.equal(deniedThumbReply.errorKind, 'denied');
  assert.equal(openFds.size, 0);

  // findImageAsset rejecting with plain BusinessError preserves code (201 -> denied).
  fetchResultsQueue.push({ code: 201, message: 'Permission denied' });
  let deniedFindReply = null;
  await photos.thumbnail(22, 'file://media/Photo/3/IMG_003.jpg', 256, (r) => { deniedFindReply = r; });
  assert.equal(deniedFindReply.errorCode, 201);
  assert.equal(deniedFindReply.errorKind, 'denied');

  // 11. load() returns not-found, supports async fs.open/close, and respects cancel() mid-open.
  fetchResultsQueue.push(makeFetchResult([]));
  let missingReply = null;
  await photos.load(15, 'file://media/Photo/999/missing.jpg', (r) => { missingReply = r; });
  assert.equal(missingReply.errorKind, 'not-found');

  fetchResultsQueue.push({ code: 13900020, message: 'Invalid argument' });
  let invalidIdReply = null;
  await photos.load(16, 'gone', (r) => { invalidIdReply = r; });
  assert.equal(invalidIdReply.errorKind, 'not-found');

  fetchResultsQueue.push(
    makeFetchResult([
      {
        uri: 'file://media/Photo/4/IMG_004.png',
        photoType: 1,
        displayName: 'IMG_004.png',
      },
    ]),
  );
  let loadFdAliveDuringReply = false;
  let loadReply = null;
  await photos.load(17, 'file://media/Photo/4/IMG_004.png', (r) => {
    loadReply = r;
    loadFdAliveDuringReply = openFds.has(r.fd);
  });
  assert.equal(loadFdAliveDuringReply, true);
  assert.equal(loadReply.name, 'IMG_004.png');
  assert.equal(openFds.size, 0, 'load fd must be closed in finally');

  // Cancel while fs.open is in flight suppresses reply and closes the opened fd.
  fetchResultsQueue.push(
    makeFetchResult([
      {
        uri: 'file://media/Photo/5/IMG_005.jpg',
        photoType: 1,
        displayName: 'IMG_005.jpg',
      },
    ]),
  );
  let releaseOpen = null;
  pendingOpenHook = () => new Promise((resolve) => { releaseOpen = resolve; });
  let cancelledLoadReplied = false;
  const cancelledLoadTask = photos.load(
    18,
    'file://media/Photo/5/IMG_005.jpg',
    () => { cancelledLoadReplied = true; },
  );
  while (releaseOpen === null) {
    await new Promise((r) => setTimeout(r, 0));
  }
  photos.cancel(18);
  releaseOpen();
  await cancelledLoadTask;
  assert.equal(cancelledLoadReplied, false);
  assert.equal(openFds.size, 0, 'cancelled load fd must be closed in finally');

  // 12. close() defers helper.release() until in-flight getAssets completes, unregisters observer
  //     and selfPermissionStateChange, and suppresses late callbacks.
  let resolveInFlightAssets = null;
  fetchResultsQueue.push(async () => await new Promise((resolve) => {
    resolveInFlightAssets = resolve;
  }));
  let lateRecentReplied = false;
  const inFlightRecent = photos.recent(19, 10, () => { lateRecentReplied = true; });
  while (resolveInFlightAssets === null) {
    await new Promise((r) => setTimeout(r, 0));
  }
  const releasesBeforeClose = helperReleases;
  const unregBeforeClose = unregisterCalls.length;
  const permOffBeforeClose = permOffCalls;
  photos.close();
  assert.equal(unregisterCalls.length, unregBeforeClose + 1);
  assert.equal(permOffCalls, permOffBeforeClose + 1);
  assert.equal(helperReleases, releasesBeforeClose, 'helper.release must wait for in-flight query');
  const fetchClosedBefore = closedFetchResults;
  resolveInFlightAssets(makeFetchResult([]));
  await inFlightRecent;
  assert.equal(lateRecentReplied, false);
  assert.equal(closedFetchResults, fetchClosedBefore + 1);
  assert.equal(helperReleases, releasesBeforeClose + 1, 'helper.release must run once in-flight query settles');
  registerCalls.at(-1).cb({ type: 0, uris: [], extraUris: [] });
  assert.equal(changeEvents, 1, 'late change callback after close must be ignored');
})().catch((err) => {
  console.error(err);
  process.exit(1);
});
"#,
        );
    }

    #[test]
    fn arkts_push_providers_and_native_push_contracts() {
        run_node_script(
            "ArkTS push providers and NativePush contracts",
            r#"
const fs = require('node:fs');
const assert = require('node:assert/strict');
const { stripTypeScriptTypes } = require('node:module');

const readEts = (rel) => fs.readFileSync('arkts/src/main/ets/' + rel + '.ets', 'utf8');
const stripImportsAndExports = (src) =>
  src
    .replace(/^import\s[\s\S]*?;\s*$/gm, '')
    .replace(/^export\s+\{[\s\S]*?\};\s*$/gm, '')
    .replace(/^export\s+(?=(?:async\s+)?(?:function|class|const|interface|type)\b)/gm, '');

(async () => {
  const typesSrc = readEts('providers/PlatformProviderTypes');
  const hmsSrc = readEts('providers/HmsPushProvider');
  const providersSrc = readEts('providers/PlatformProviders');
  const nativePushSrc = readEts('features/NativePush');

  // Verify HmsPushProvider uses a static import of `@hms.core.push.pushService`
  // (never `import(...)` or storing the namespace as an object, avoiding arkts-no-ns-as-obj).
  assert.ok(
    hmsSrc.includes('import pushService from "@hms.core.push.pushService";'),
    'HmsPushProvider must statically import pushService',
  );
  assert.equal(hmsSrc.includes('import("@hms.core.push.pushService")'), false);
  assert.equal(hmsSrc.includes('kit.default'), false);

  // 1. UnsupportedPushProvider: unavailable and rejects clearly on OpenHarmony.
  const UnsupportedPushProvider = new Function(
    stripTypeScriptTypes(stripImportsAndExports(typesSrc)) + '\nreturn UnsupportedPushProvider;',
  )();
  const unsupported = new UnsupportedPushProvider();
  assert.equal(unsupported.isAvailable(), false);
  await assert.rejects(
    () => unsupported.getToken(),
    /pushService is not supported on OpenHarmony/,
  );

  // 2. HmsPushProvider: SysCap check, synchronous onCreate registration, multi-ability
  //    ownership handoff (with 1000900005 tolerance), foreground local notification
  //    presentation, and off("tokenUpdate") cleanup.
  let syscapEnabled = false;
  let tokenResult = 'hms-token-112-chars';
  let tokenError = null;
  let duplicateOnSecondRegister = false;
  let publishReject = false;
  const pushCalls = [];
  const publishedNotifications = [];
  const tokenCallbacks = new Map();
  let activeDefaultCb = null;
  let activeBackgroundCb = null;
  const mockPushService = {
    getToken: async () => {
      pushCalls.push(['getToken']);
      if (tokenError) {
        throw tokenError;
      }
      return tokenResult;
    },
    on: (type, ability, cb) => {
      pushCalls.push(['on', type, ability.name]);
      tokenCallbacks.set(ability.name, cb);
    },
    off: (type, cb) => {
      let matched = false;
      for (const [k, v] of tokenCallbacks.entries()) {
        if (v === cb) {
          tokenCallbacks.delete(k);
          matched = true;
        }
      }
      pushCalls.push(['off', type, matched]);
    },
    receiveMessage: (pushType, ability, cb) => {
      pushCalls.push(['receiveMessage', pushType, ability.name]);
      if (duplicateOnSecondRegister) {
        const err = new Error('duplicate');
        err.code = 1000900005;
        throw err;
      }
      if (pushType === 'DEFAULT') {
        activeDefaultCb = cb;
      } else if (pushType === 'BACKGROUND') {
        activeBackgroundCb = cb;
      }
    },
  };
  const mockNotificationManager = {
    SlotType: { SERVICE_INFORMATION: 2, CONTENT_INFORMATION: 3, OTHER_TYPES: 0xffff },
    ContentType: { NOTIFICATION_CONTENT_BASIC_TEXT: 0 },
    publish: async (req) => {
      if (publishReject) {
        throw new Error('notification disabled');
      }
      publishedNotifications.push(req);
    },
  };

  const mockDeviceInfo = { sdkApiVersion: 23 };
  const mockWantAgent = {
    OperationType: { START_ABILITY: 2 },
    WantAgentFlags: { UPDATE_PRESENT_FLAG: 1 },
    getWantAgent: async (info) => ({ mockWantAgentFor: info.wants[0] }),
  };

  const { HmsPushProvider, extractHmsPushMessage } = new Function(
    'canIUse',
    'deviceInfo',
    'pushService',
    'notificationManager',
    'wantAgent',
    stripTypeScriptTypes(stripImportsAndExports(hmsSrc)) +
      '\nreturn { HmsPushProvider, extractHmsPushMessage };',
  )(
    (cap) => cap === 'SystemCapability.Push.PushService' && syscapEnabled,
    mockDeviceInfo,
    mockPushService,
    mockNotificationManager,
    mockWantAgent,
  );

  // Payload extraction covers HMS ALERT, title/body, unset notifyId (-1), and plain text.
  const alertJson = JSON.stringify({
    notification: { notifyId: 77, group: 'chat-a', title: 'Hello', body: 'World' },
    data: 'extra',
  });
  assert.deepEqual(extractHmsPushMessage({ type: 'ALERT', data: alertJson }), {
    id: '77',
    threadId: 'chat-a',
    title: 'Hello',
    body: 'World',
    payload: alertJson,
  });
  const imJson = JSON.stringify({ notification: { notifyId: -1 }, msgId: 'msg-9', threadId: 't-1' });
  assert.deepEqual(extractHmsPushMessage({ type: 'IM', data: imJson }), {
    id: 'msg-9',
    threadId: 't-1',
    title: undefined,
    body: undefined,
    payload: imJson,
  });
  assert.deepEqual(
    extractHmsPushMessage({ type: 'BACKGROUND', data: 'non-json-payload' }),
    { id: undefined, threadId: undefined, title: undefined, body: undefined, payload: 'non-json-payload' },
  );

  const hms = new HmsPushProvider();
  assert.equal(hms.isAvailable(), false);
  await assert.rejects(() => hms.getToken(), /pushService is not supported on this device/);
  const noopCleanup = hms.attachAbility({ name: 'EntryAbility' });
  noopCleanup();
  assert.equal(pushCalls.length, 0);

  syscapEnabled = true;
  assert.equal(hms.isAvailable(), true);
  assert.equal(await hms.getToken(), 'hms-token-112-chars');

  const received = [];
  let presentationToReturn = { banner: true, list: true, sound: true, badge: true };
  hms.setListener({
    onToken: (tok) => received.push(['token', tok]),
    onNotification: (msg) => {
      received.push(['notification', msg]);
      return presentationToReturn;
    },
    onBackground: (msg, done) => {
      received.push(['background', msg]);
      done('newData');
    },
  });
  const abilityA = {
    name: 'AbilityA',
    context: {
      abilityInfo: { bundleName: 'com.example.push', name: 'EntryAbility' },
      applicationInfo: { labelId: 1 },
      resourceManager: { getStringSync: () => 'TestApp' },
    },
  };
  const abilityB = { name: 'AbilityB' };

  // Synchronous registration during UIAbility.onCreate (no await needed!).
  const cleanupA = hms.attachAbility(abilityA);
  assert.deepEqual(pushCalls.slice(1), [
    ['on', 'tokenUpdate', 'AbilityA'],
    ['receiveMessage', 'DEFAULT', 'AbilityA'],
    ['receiveMessage', 'BACKGROUND', 'AbilityA'],
  ]);

  // Second ability attaches: registers its own tokenUpdate without redundant receiveMessage calls.
  const cleanupB = hms.attachAbility(abilityB);
  assert.deepEqual(pushCalls.slice(4), [['on', 'tokenUpdate', 'AbilityB']]);

  // Foreground notification with banner=true publishes via SERVICE_INFORMATION + badgeNumber + wantAgent,
  // and keeps title/body private (not exposed on public NshPushMessage).
  tokenCallbacks.get('AbilityA')('refreshed-token');
  activeDefaultCb({
    type: 'ALERT',
    data: JSON.stringify({ notification: { notifyId: 12, threadId: 'room-1', title: 'Hi', body: 'There' } }),
  });
  await new Promise((r) => setImmediate(r));
  assert.equal(received[1][1].title, undefined);
  assert.equal(received[1][1].body, undefined);
  assert.equal(publishedNotifications.length, 1);
  assert.equal(publishedNotifications[0].id, 12);
  assert.equal(publishedNotifications[0].label, '12');
  assert.equal(publishedNotifications[0].groupName, 'room-1');
  assert.equal(publishedNotifications[0].notificationSlotType, 2);
  assert.equal(publishedNotifications[0].badgeNumber, 1);
  assert.equal(publishedNotifications[0].notificationFlags, undefined);
  assert.deepEqual(publishedNotifications[0].content.normal, { title: 'Hi', text: 'There' });
  assert.deepEqual(publishedNotifications[0].wantAgent, {
    mockWantAgentFor: {
      bundleName: 'com.example.push',
      abilityName: 'EntryAbility',
      parameters: {
        'nsh.pushNotification': '12',
        'nsh.pushPayload': JSON.stringify({ notification: { notifyId: 12, threadId: 'room-1', title: 'Hi', body: 'There' } }),
      },
    },
  });

  // Banner with sound=false and badge=false sets notificationFlags on API 23+ and omits badgeNumber.
  presentationToReturn = { banner: true, list: true, sound: false, badge: false };
  activeDefaultCb({
    type: 'ALERT',
    data: JSON.stringify({ notification: { title: 'SilentBanner', body: 'No sound' } }),
  });
  await new Promise((r) => setImmediate(r));
  assert.equal(publishedNotifications.length, 2);
  assert.equal(publishedNotifications[1].notificationSlotType, 2);
  assert.equal(publishedNotifications[1].badgeNumber, undefined);
  assert.deepEqual(publishedNotifications[1].notificationFlags, {
    soundEnabled: 2,
    vibrationEnabled: 2,
  });

  // Title-only and body-only payloads populate both normal.title and normal.text (avoiding 401).
  presentationToReturn = { banner: true, list: true, sound: true, badge: true };
  activeDefaultCb({
    type: 'ALERT',
    data: JSON.stringify({ notification: { title: 'TitleOnly' } }),
  });
  activeDefaultCb({
    type: 'ALERT',
    data: JSON.stringify({ notification: { body: 'BodyOnly' } }),
  });
  await new Promise((r) => setImmediate(r));
  assert.equal(publishedNotifications.length, 4);
  assert.deepEqual(publishedNotifications[2].content.normal, { title: 'TitleOnly', text: ' ' });
  assert.deepEqual(publishedNotifications[3].content.normal, { title: 'TestApp', text: 'BodyOnly' });

  // Foreground notification with banner=false, list=true publishes via CONTENT_INFORMATION.
  presentationToReturn = { banner: false, list: true, sound: false, badge: false };
  activeDefaultCb({
    type: 'ALERT',
    data: JSON.stringify({ notification: { title: 'Quiet', body: 'List only' } }),
  });
  await new Promise((r) => setImmediate(r));
  assert.equal(publishedNotifications.length, 5);
  assert.equal(publishedNotifications[4].notificationSlotType, 3);
  assert.equal(publishedNotifications[4].badgeNumber, undefined);

  // Foreground notification with banner=false, list=false does NOT publish locally.
  presentationToReturn = { banner: false, list: false, sound: true, badge: true };
  activeDefaultCb({
    type: 'ALERT',
    data: JSON.stringify({ notification: { title: 'Suppressed', body: 'Hidden' } }),
  });
  await new Promise((r) => setImmediate(r));
  assert.equal(publishedNotifications.length, 5);

  // Destroying AbilityA transfers process receiver ownership to surviving AbilityB even when
  // HMS throws 1000900005 (duplicate registration) because the process callback remains active.
  const origWarn = console.warn;
  const warnings = [];
  console.warn = (...args) => warnings.push(args.join(' '));
  try {
    duplicateOnSecondRegister = true;
    cleanupA();
    assert.equal(warnings.length, 0, '1000900005 during owner handoff must be silent: ' + JSON.stringify(warnings));
    assert.equal(tokenCallbacks.has('AbilityA'), false);
    assert.equal(tokenCallbacks.has('AbilityB'), true);

    const beforeHandoff = received.length;
    presentationToReturn = { banner: false, list: false, sound: false, badge: false };
    activeDefaultCb({ type: 'ALERT', data: '{"afterHandoff":true}' });
    activeBackgroundCb({ type: 'BACKGROUND', data: '{"sync":2}' });
    assert.equal(received.length, beforeHandoff + 2); // surviving AbilityB still forwards DEFAULT & BACKGROUND

    // Publish failure logs warning cleanly without crashing.
    publishReject = true;
    presentationToReturn = { banner: true, list: true, sound: true, badge: true };
    activeDefaultCb({ type: 'ALERT', data: JSON.stringify({ notification: { title: 'Err', body: 'Test' } }) });
    await new Promise((r) => setImmediate(r));
    await new Promise((r) => setImmediate(r));
    assert.equal(warnings.length, 1);
    publishReject = false;

    // Destroying surviving AbilityB stops forwarding completely.
    const beforeOrphan = received.length;
    cleanupB();
    assert.equal(tokenCallbacks.size, 0);
    activeDefaultCb({ type: 'ALERT', data: '{"orphan":true}' });
    assert.equal(received.length, beforeOrphan);
  } finally {
    console.warn = origWarn;
  }

  // 3. PlatformProviders + NativePush: registerPlatformProviders({ push }), setListener retry
  //    after throw (F11), throwing isAvailable (F16), coalesced getToken & stale error
  //    suppression after onToken (F13), and process-wide background completions (F18).
  class StubProvider {}
  const providersApi = new Function(
    'HmsPushProvider',
    'HmsShareProvider',
    'HmsSpeechProvider',
    'HmsTrashProvider',
    'HmsTrayProvider',
    stripTypeScriptTypes(
      stripImportsAndExports(typesSrc) + '\n' + stripImportsAndExports(providersSrc),
    ) + '\nreturn { registerPlatformProviders, getPlatformProviders, UnsupportedPushProvider };',
  )(HmsPushProvider, StubProvider, StubProvider, StubProvider, StubProvider);

  assert.ok(providersApi.getPlatformProviders().push instanceof HmsPushProvider);

  const nativeEvents = [];
  let nextCompletionId = 100;
  let notificationPresentation = { banner: false, list: true, sound: false, badge: true };
  let returnCompletionId = true;
  const mockNativeMod = {
    nshPushEvent: (ev) => {
      nativeEvents.push(ev);
      if (ev.kind === 'notification') {
        return { ...notificationPresentation };
      }
      if (ev.kind === 'background') {
        return {
          banner: true,
          list: true,
          sound: true,
          badge: true,
          completionId: returnCompletionId ? nextCompletionId++ : undefined,
        };
      }
      return { banner: true, list: true, sound: true, badge: true };
    },
  };

  class MockAbilityLifecycleCallback {}
  const nativePushApi = new Function(
    'AbilityLifecycleCallback',
    'getPlatformProviders',
    'loadNativeModule',
    stripTypeScriptTypes(stripImportsAndExports(nativePushSrc)) +
      '\nreturn { NativePush, onPushAbilityCreate, completePushBackground };',
  )(MockAbilityLifecycleCallback, providersApi.getPlatformProviders, () => mockNativeMod);

  let boundListener = undefined;
  let setListenerThrowOnce = true;
  let attachCount = 0;
  let detachCount = 0;
  let customAvailable = true;
  let throwOnIsAvailable = false;
  let getTokenCalls = 0;
  let customTokenImpl = async () => 'custom-push-token-1';
  const customPush = {
    isAvailable: () => {
      if (throwOnIsAvailable) {
        throw new Error('provider availability check crashed');
      }
      return customAvailable;
    },
    getToken: async (ctx) => {
      getTokenCalls += 1;
      return customTokenImpl(ctx);
    },
    setListener: (listener) => {
      if (listener !== undefined && setListenerThrowOnce) {
        setListenerThrowOnce = false;
        throw new Error('transient setListener failure');
      }
      boundListener = listener;
    },
    attachAbility: (_ability) => {
      attachCount += 1;
      return () => {
        detachCount += 1;
      };
    },
  };
  providersApi.registerPlatformProviders({ push: customPush });
  assert.equal(providersApi.getPlatformProviders().push, customPush);

  const origWarn2 = console.warn;
  const nativePushWarnings = [];
  console.warn = (...args) => nativePushWarnings.push(args.join(' '));
  try {
    let registeredLifecycleListener = null;
    const ability = {
      id: 'entry',
      context: {
        getApplicationContext: () => ({
          on: (event, cb) => {
            if (event === 'abilityLifecycle') {
              registeredLifecycleListener = cb;
            }
          },
        }),
      },
    };
    // F11: first setListener throws -> listenerBoundProvider remains unset; next call retries & binds!
    nativePushApi.onPushAbilityCreate(ability);
    assert.equal(boundListener, undefined);
    assert.equal(attachCount, 1);
    assert.ok(registeredLifecycleListener !== null, 'onPushAbilityCreate must register abilityLifecycle listener');

    const pushDriver = new nativePushApi.NativePush({ abilityInfo: { name: 'EntryAbility' } });
    assert.ok(boundListener !== undefined, 'setListener should retry and succeed after initial throw');

    // (a) F13: overlapping register() calls coalesce into a single getToken() call.
    let resolveCoalesced = null;
    customTokenImpl = () => new Promise((r) => { resolveCoalesced = r; });
    const regA = pushDriver.register();
    const regB = pushDriver.register();
    assert.equal(regA, regB);
    assert.equal(getTokenCalls, 1);
    resolveCoalesced('custom-push-token-1');
    await regA;
    assert.deepEqual(nativeEvents[0], { kind: 'token', token: 'custom-push-token-1' });

    // (b) F13: stale getToken() failure is ignored if a valid onToken arrived after register() started.
    let rejectStale = null;
    customTokenImpl = () => new Promise((_r, rej) => { rejectStale = rej; });
    const regStale = pushDriver.register();
    boundListener.onToken('fresh-update-token');
    rejectStale(new Error('stale timeout'));
    await regStale;
    assert.deepEqual(nativeEvents[1], { kind: 'token', token: 'fresh-update-token' });
    assert.equal(nativeEvents.length, 2, 'stale error must not emit registration-error after fresh token');

    // (c) register() empty/whitespace token -> registration-error.
    customTokenImpl = async () => '   ';
    await pushDriver.register();
    assert.deepEqual(nativeEvents[2], {
      kind: 'registration-error',
      error: 'push provider returned an empty token',
    });

    // (d) register() BusinessError -> formatted "code: message".
    customTokenImpl = async () => {
      const err = new Error('Push rights are not activated.');
      err.code = 1000900012;
      throw err;
    };
    await pushDriver.register();
    assert.deepEqual(nativeEvents[3], {
      kind: 'registration-error',
      error: '1000900012: Push rights are not activated.',
    });

    // (e) F16: throwing isAvailable() emits registration-error instead of rejecting unhandled.
    throwOnIsAvailable = true;
    await pushDriver.register();
    throwOnIsAvailable = false;
    assert.deepEqual(nativeEvents[4], {
      kind: 'registration-error',
      error: 'provider availability check crashed',
    });

    // (f) Coalesced register() after mid-flight onToken still emits registration-error if getToken rejects.
    customAvailable = true;
    let rejectStuck = null;
    customTokenImpl = () => new Promise((_res, rej) => { rejectStuck = rej; });
    const regFirst = pushDriver.register();
    boundListener.onToken('mid-flight-token');
    const regCoalesced = pushDriver.register();
    rejectStuck({ code: 1000900010, message: 'retry failed' });
    await Promise.all([regFirst, regCoalesced]);
    assert.deepEqual(nativeEvents.at(-1), {
      kind: 'registration-error',
      error: '1000900010: retry failed',
    });

    // (g) register() when unavailable -> registration-error without calling getToken.
    const callsBefore = getTokenCalls;
    customAvailable = false;
    await pushDriver.register();
    assert.equal(getTokenCalls, callsBefore);
    assert.deepEqual(nativeEvents.at(-1), {
      kind: 'registration-error',
      error: 'push service is unavailable',
    });

    // (g) Foreground notification returns presentation decided by Rust.
    const pres = boundListener.onNotification({
      id: 'n-7',
      threadId: 'dm-4',
      payload: '{"title":"Ping"}',
    });
    assert.deepEqual(pres, { banner: false, list: true, sound: false, badge: true });

    // (h) F18: background completions stay process-wide across window close and still deliver real result.
    const bgResults = [];
    boundListener.onBackground({ threadId: 'sync-1', payload: '{"job":1}' }, (r) =>
      bgResults.push(r),
    );
    pushDriver.close();
    // Window closed while ability is still attached: setListener stays bound AND pending bg callback stays alive!
    assert.ok(boundListener !== undefined);
    assert.equal(bgResults.length, 0);
    nativePushApi.completePushBackground(100, 'newData');
    nativePushApi.completePushBackground(100, 'failed'); // idempotent
    assert.deepEqual(bgResults, ['newData']);

    // (i) Background delivery with no completionId completes immediately with "noData".
    returnCompletionId = false;
    boundListener.onBackground({ payload: '{"job":2}' }, (r) => bgResults.push(r));
    assert.deepEqual(bgResults, ['newData', 'noData']);
    returnCompletionId = true;

    // (j) Destroying the last attached ability via ApplicationContext lifecycle callback
    // detaches setListener once no NativePush instance remains.
    registeredLifecycleListener.onAbilityDestroy(ability);
    assert.equal(detachCount, 1);
    assert.equal(boundListener, undefined);

    // (k) Creating NativePush while push is available but no ability is attached logs a warning once.
    customAvailable = true;
    const warnsBefore = nativePushWarnings.length;
    const unattached = new nativePushApi.NativePush({ abilityInfo: { name: 'EmbedAbility' } });
    unattached.close();
    assert.equal(nativePushWarnings.length, warnsBefore + 1);
    assert.match(nativePushWarnings.at(-1), /onPushAbilityCreate/);
  } finally {
    console.warn = origWarn2;
  }
})().catch((err) => {
  console.error(err);
  process.exit(1);
});
"#,
        );
    }

    #[test]
    fn arkts_share_provider_and_native_share_contracts() {
        run_node_script(
            "ArkTS share provider and NativeShare contract test",
            r#"
const fs = require('node:fs');
const assert = require('node:assert/strict');
const { stripTypeScriptTypes } = require('node:module');

function stripImportsAndExports(src) {
  return src
    .replace(/^import\s+[\s\S]*?from\s+["'][^"']+["'];\s*$/gm, '')
    .replace(/^export\s+(?=(?:class|function|const|let|interface|type)\b)/gm, '');
}

(async () => {
  const hmsSrc = fs.readFileSync('arkts/src/main/ets/providers/HmsShareProvider.ets', 'utf8');
  const nativeShareSrc = fs.readFileSync('arkts/src/main/ets/features/NativeShare.ets', 'utf8');
  const hostSrc = fs.readFileSync('arkts/src/main/ets/core/NshHost.ets', 'utf8');

  const hmsExecutable = stripTypeScriptTypes(
    stripImportsAndExports(hmsSrc).replace(
      'await import("@hms.collaboration.systemShare")',
      'await loadSystemShare()',
    ),
  );
  const nativeShareExecutable = stripTypeScriptTypes(stripImportsAndExports(nativeShareSrc));
  const formatStart = hostSrc.indexOf('interface ShareErrorCarrier');
  const formatEnd = hostSrc.indexOf('interface HostPastedFileFdEntry');
  assert.ok(formatStart >= 0 && formatEnd > formatStart);
  const formatErrorExecutable = stripTypeScriptTypes(hostSrc.slice(formatStart, formatEnd));

  const deviceInfo = { sdkApiVersion: 20, deviceType: 'phone' };
  let hasShareCap = true;
  const canIUse = (cap) => cap === 'SystemCapability.Collaboration.SystemShare' && hasShareCap;
  const utdMap = new Map([
    ['.png', 'general.png'],
    ['.jpg', 'general.jpeg'],
    ['.mp4', 'general.mpeg-4'],
    ['.pdf', 'com.adobe.pdf'],
    ['.txt', 'general.plain-text'],
    ['.custompic', 'com.acme.custom-pic'],
    ['.empty', ''],
  ]);
  const uniformTypeDescriptor = {
    UniformDataType: {
      FILE: 'general.file',
      IMAGE: 'general.image',
      VIDEO: 'general.video',
      HYPERLINK: 'general.hyperlink',
      PLAIN_TEXT: 'general.plain-text',
    },
    getUniformDataTypeByFilenameExtension(ext) {
      if (ext === '.boom') {
        throw new Error('utd lookup error');
      }
      return utdMap.has(ext) ? utdMap.get(ext) : 'flex.unknown';
    },
    getTypeDescriptor(utd) {
      if (utd === 'general.png' || utd === 'general.jpeg' || utd === 'com.acme.custom-pic') {
        return { belongsTo: (t) => t === 'general.image' };
      }
      if (utd === 'general.mpeg-4') {
        return { belongsTo: (t) => t === 'general.video' };
      }
      return { belongsTo: () => false };
    },
  };
  const fileUri = { getUriFromPath: (p) => 'file://com.example.app' + p };

  let lastWindowImpl = async () => ({
    getWindowProperties: () => ({ windowRect: { left: 0, top: 0, width: 1920, height: 1080 } }),
  });
  const windowMod = { getLastWindow: (ctx) => lastWindowImpl(ctx) };

  let nextShowBehavior = null;
  const recordedShows = [];
  class FakeSharedData {
    constructor(first) {
      this.records = [first];
    }
    addRecord(rec) {
      this.records.push(rec);
    }
    getRecords() {
      return this.records;
    }
  }
  let nextOnError = null;
  let nextSyncShowError = null;
  class FakeShareController {
    constructor(data) {
      this.data = data;
      this.listeners = new Map();
    }
    on(event, cb) {
      if (nextOnError && event === 'dismiss') {
        const err = nextOnError;
        nextOnError = null;
        throw err;
      }
      this.listeners.set(event, cb);
    }
    off(event, cb) {
      if (this.listeners.get(event) === cb) {
        this.listeners.delete(event);
      }
    }
    show(ctx, options) {
      if (nextSyncShowError) {
        const err = nextSyncShowError;
        nextSyncShowError = null;
        throw err;
      }
      return (async () => {
        const entry = {
          records: this.data.getRecords(),
          options,
          controller: this,
        };
        recordedShows.push(entry);
        if (nextShowBehavior) {
          await nextShowBehavior(entry);
        }
      })();
    }
  }
  let importHook = null;
  const loadSystemShare = async () => {
    if (importHook) {
      await importHook();
    }
    return {
      default: {
        SharedData: FakeSharedData,
        ShareController: FakeShareController,
        SelectionMode: { SINGLE: 0, BATCH: 1 },
        SharePreviewMode: { DEFAULT: 0, DETAIL: 1 },
      },
    };
  };

  const HmsShareProvider = new Function(
    'uniformTypeDescriptor',
    'window',
    'deviceInfo',
    'fileUri',
    'canIUse',
    'loadSystemShare',
    hmsExecutable + '\nreturn HmsShareProvider;',
  )(uniformTypeDescriptor, windowMod, deviceInfo, fileUri, canIUse, loadSystemShare);

  let activeProvider = new HmsShareProvider();
  const NativeShare = new Function(
    'getPlatformProviders',
    nativeShareExecutable + '\nreturn NativeShare;',
  )(() => ({ share: activeProvider }));

  const formatShareError = new Function(formatErrorExecutable + '\nreturn formatShareError;')();

  // 1. Availability checks API >= 18 and SystemShare SysCap.
  assert.equal(activeProvider.isAvailable(), true);
  deviceInfo.sdkApiVersion = 17;
  assert.equal(activeProvider.isAvailable(), false);
  deviceInfo.sdkApiVersion = 20;
  hasShareCap = false;
  assert.equal(activeProvider.isAvailable(), false);
  hasShareCap = true;
  assert.equal(activeProvider.isAvailable(), true);

  const shareDriver = new NativeShare();
  const ctx = {
    windowStage: {
      getMainWindowSync: () => ({
        getWindowProperties: () => ({ windowRect: { left: 0, top: 0, width: 1200, height: 800 } }),
      }),
    },
  };

  // 2. Non-file link-only -> HYPERLINK, phone omits anchor when none provided, normalizes target name.
  nextShowBehavior = async (entry) => {
    entry.controller.listeners.get('shareCompleted')({
      targetAbilityInfo: { name: '  SystemShare_CopyToPasteboard  ' },
    });
  };
  const linkRes = await shareDriver.show(
    ctx,
    1,
    { op: 'share', uri: 'https://example.com', title: 'Example' },
    () => true,
  );
  assert.deepEqual(linkRes, {
    phase: 'shared',
    text: 'SystemShare_CopyToPasteboard',
    error: undefined,
  });
  assert.deepEqual(recordedShows.at(-1).records, [
    { utd: 'general.hyperlink', content: 'https://example.com', title: 'Example' },
  ]);
  assert.equal(recordedShows.at(-1).options.previewMode, 0);
  assert.equal(recordedShows.at(-1).options.selectionMode, 0);
  assert.equal(recordedShows.at(-1).options.anchor, undefined);

  // 3. Non-file text + URL -> PLAIN_TEXT with newline; empty targetAbilityInfo.name -> undefined.
  nextShowBehavior = async (entry) => {
    entry.controller.listeners.get('shareCompleted')({
      targetAbilityInfo: { name: '   ' },
    });
  };
  const textUrlRes = await shareDriver.show(
    ctx,
    2,
    { op: 'share', text: 'Check this', uri: 'https://example.com', title: 'Greeting' },
    () => true,
  );
  assert.equal(textUrlRes.phase, 'shared');
  assert.equal(textUrlRes.text, undefined);
  assert.deepEqual(recordedShows.at(-1).records, [
    { utd: 'general.plain-text', content: 'Check this\nhttps://example.com', title: 'Greeting' },
  ]);

  // 4. Visual media batch (uppercase extension + custom belongsTo UTD + video) -> DETAIL + BATCH.
  // Title and description attach ONLY to record 0 so large batches stay under HMS's 200 KB IPC cap.
  nextShowBehavior = async (entry) => {
    entry.controller.listeners.get('dismiss')();
  };
  const mediaRes = await shareDriver.show(
    ctx,
    3,
    {
      op: 'share',
      paths: ['/data/PHOTO.PNG', '/data/clip.mp4', '/data/art.custompic'],
      title: 'Trip',
      text: 'Album',
    },
    () => true,
    { x: 100.4, y: 200.6, width: 44.2, height: 32.8 },
  );
  assert.equal(mediaRes.phase, 'dismissed');
  const mediaCall = recordedShows.at(-1);
  assert.equal(mediaCall.options.selectionMode, 1);
  assert.equal(mediaCall.options.previewMode, 1);
  assert.deepEqual(mediaCall.options.anchor, {
    windowOffset: { x: 100, y: 201 },
    size: { width: 44, height: 33 },
  });
  assert.deepEqual(
    mediaCall.records.map((r) => [r.utd, r.uri, r.title, r.description]),
    [
      ['general.png', 'file://com.example.app/data/PHOTO.PNG', 'Trip', 'Album'],
      ['general.mpeg-4', 'file://com.example.app/data/clip.mp4', undefined, undefined],
      ['com.acme.custom-pic', 'file://com.example.app/data/art.custompic', undefined, undefined],
    ],
  );

  // 5. Mixed files + extensionless/dotfile/throwing UTD fallback -> general.file & DEFAULT preview.
  await shareDriver.show(
    ctx,
    4,
    {
      op: 'share',
      paths: [
        '/data/dir.v1/README',
        '/data/.hidden',
        '/data/trailing.',
        '/data/err.boom',
        '/data/doc.pdf',
      ],
    },
    () => true,
  );
  const mixedCall = recordedShows.at(-1);
  assert.equal(mixedCall.options.selectionMode, 1);
  assert.equal(mixedCall.options.previewMode, 0);
  assert.deepEqual(
    mixedCall.records.map((r) => r.utd),
    ['general.file', 'general.file', 'general.file', 'general.file', 'com.adobe.pdf'],
  );

  // 6. 2-in-1 and tablet center anchor fallback prefers windowStage.getMainWindowSync() FIRST
  //    (so a small child subwindow returned by getLastWindow does not skew the center), and
  //    falls back to window.getLastWindow when windowStage is unavailable.
  deviceInfo.deviceType = '2in1';
  lastWindowImpl = async () => ({
    getWindowProperties: () => ({ windowRect: { left: 0, top: 0, width: 300, height: 200 } }),
  });
  await shareDriver.show(ctx, 5, { op: 'share', text: 'Desktop share' }, () => true);
  assert.deepEqual(recordedShows.at(-1).options.anchor, {
    windowOffset: { x: 600, y: 400 },
    size: { width: 0, height: 0 },
  });

  deviceInfo.deviceType = 'tablet';
  lastWindowImpl = async () => ({
    getWindowProperties: () => ({ windowRect: { left: 0, top: 0, width: 1920, height: 1080 } }),
  });
  await shareDriver.show({}, 6, { op: 'share', text: 'Tablet share' }, () => true);
  assert.deepEqual(recordedShows.at(-1).options.anchor, {
    windowOffset: { x: 960, y: 540 },
    size: { width: 0, height: 0 },
  });
  deviceInfo.deviceType = 'phone';

  // 7. Mid-show cancellation via NativeShare.cancel(key) resolves dismissed and unregisters listeners.
  let openController = null;
  nextShowBehavior = async (entry) => {
    openController = entry.controller;
  };
  const pendingPromise = shareDriver.show(ctx, 7, { op: 'share', text: 'Wait' }, () => true);
  await new Promise((r) => setImmediate(r));
  assert.ok(openController && openController.listeners.size === 2);
  shareDriver.cancel(7);
  const cancelRes = await pendingPromise;
  assert.equal(cancelRes.phase, 'dismissed');
  assert.equal(openController.listeners.size, 0);

  // 8. Pre-show cancellation while awaiting dynamic import skips controller.show completely.
  const countBeforeCancelled = recordedShows.length;
  let alive = true;
  importHook = async () => { alive = false; };
  const preCancelRes = await shareDriver.show(
    ctx,
    8,
    { op: 'share', text: 'Cancelled early' },
    () => alive,
  );
  importHook = null;
  assert.equal(preCancelRes.phase, 'dismissed');
  assert.equal(recordedShows.length, countBeforeCancelled);

  // 9. Error propagation from controller.show rejection, synchronous throw in controller.on/show,
  //    and BusinessError formatting.
  nextShowBehavior = async () => {
    const err = new Error('IPC data is oversized');
    err.code = 1003702002;
    throw err;
  };
  await assert.rejects(
    () => shareDriver.show(ctx, 9, { op: 'share', text: 'Too big' }, () => true),
    /IPC data is oversized/,
  );
  nextShowBehavior = null;
  nextOnError = new Error('sync listener error');
  await assert.rejects(
    () => shareDriver.show(ctx, 91, { op: 'share', text: 'Listener throw' }, () => true),
    /sync listener error/,
  );
  nextSyncShowError = new Error('sync show error');
  await assert.rejects(
    () => shareDriver.show(ctx, 92, { op: 'share', text: 'Sync show throw' }, () => true),
    /sync show error/,
  );
  assert.equal(formatShareError({ code: 801, message: 'Capability not supported' }), '801: Capability not supported');
  assert.equal(formatShareError(new Error('plain failure')), 'plain failure');

  // 10. Custom provider override forwards anchor & error/code cleanly, and throwing cancel()
  //     callbacks never break NativeShare.cancel / NativeShare.close or `!live()` cleanup.
  const customCalls = [];
  activeProvider = {
    isAvailable: () => true,
    async show(_ctx, req, _live, onCancel) {
      customCalls.push(req);
      onCancel?.(() => {});
      return { phase: 'shared', text: 'custom.target' };
    },
  };
  const customRes = await shareDriver.show(
    ctx,
    10,
    { op: 'share', text: 'Custom', title: 'T' },
    () => true,
    { x: 10, y: 20, width: 30, height: 40 },
  );
  assert.deepEqual(customCalls[0].anchor, { x: 10, y: 20, width: 30, height: 40 });
  assert.equal(customRes.phase, 'shared');
  assert.equal(customRes.text, 'custom.target');

  let secondCancelRan = false;
  let settleThrowingA = null;
  let settleThrowingB = null;
  activeProvider = {
    isAvailable: () => true,
    show(_ctx, req, _live, onCancel) {
      return new Promise((resolve) => {
        if (req.text === 'throw-dead') {
          onCancel?.(() => { throw new Error('dead cancel threw'); });
          resolve({ phase: 'dismissed' });
          return;
        }
        if (req.text === 'throw-cancel') {
          settleThrowingA = resolve;
          onCancel?.(() => {
            resolve({ phase: 'dismissed' });
            throw new Error('cancel callback threw');
          });
          return;
        }
        settleThrowingB = resolve;
        onCancel?.(() => {
          secondCancelRan = true;
          resolve({ phase: 'dismissed' });
        });
      });
    },
  };
  const deadRes = await shareDriver.show(ctx, 11, { op: 'share', text: 'throw-dead' }, () => false);
  assert.equal(deadRes.phase, 'dismissed');

  const pThrowA = shareDriver.show(ctx, 12, { op: 'share', text: 'throw-cancel' }, () => true);
  shareDriver.cancel(12);
  assert.equal((await pThrowA).phase, 'dismissed');

  const pCloseA = shareDriver.show(ctx, 13, { op: 'share', text: 'throw-cancel' }, () => true);
  const pCloseB = shareDriver.show(ctx, 14, { op: 'share', text: 'clean-cancel' }, () => true);
  shareDriver.close();
  assert.equal(secondCancelRan, true);
  assert.equal((await pCloseA).phase, 'dismissed');
  assert.equal((await pCloseB).phase, 'dismissed');
  void settleThrowingA;
  void settleThrowingB;
})().catch((err) => {
  console.error(err);
  process.exit(1);
});
"#,
        );
    }

    #[test]
    fn location_service_uses_safe_ohos_location_binding_without_ffi_or_unsafe() {
        let loc_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/services/location");
        assert!(
            !loc_dir.join("ffi.rs").exists(),
            "src/services/location/ffi.rs must not exist; use ohos-location-binding"
        );

        let mod_rs = fs::read_to_string(loc_dir.join("mod.rs")).expect("read location/mod.rs");
        assert!(
            mod_rs.contains("ohos_location_binding"),
            "src/services/location/mod.rs must use ohos_location_binding"
        );

        for entry in fs::read_dir(&loc_dir).expect("read src/services/location") {
            let path = entry.expect("dir entry").path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
                continue;
            }
            let src = fs::read_to_string(&path).expect("read location rs file");
            for forbidden in [
                "unsafe",
                "extern \"C\"",
                "ohos_location_sys",
                "Arc::into_raw",
                "Arc::from_raw",
                "*mut ",
                "*const ",
            ] {
                assert!(
                    !src.contains(forbidden),
                    "{} must not contain `{forbidden}`",
                    path.display()
                );
            }
        }
    }

    #[test]
    fn camera_backend_uses_safe_ohos_camera_binding() {
        let camera_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/services/camera");
        assert!(
            !camera_dir.join("ffi.rs").exists(),
            "src/services/camera/ffi.rs must not exist; use ohos_camera_binding instead"
        );
        let mod_src =
            fs::read_to_string(camera_dir.join("mod.rs")).expect("read src/services/camera/mod.rs");
        assert!(
            mod_src.contains("ohos_camera_binding::supported_cameras"),
            "src/services/camera/mod.rs must query ohos_camera_binding::supported_cameras"
        );
        for entry in fs::read_dir(&camera_dir).expect("read src/services/camera") {
            let path = entry.expect("dir entry").path();
            if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
                let src = fs::read_to_string(&path).expect("read camera source file");
                assert!(
                    !src.contains("unsafe") && !src.contains("extern \"C\""),
                    "{} must not contain unsafe or extern \"C\"",
                    path.display()
                );
            }
        }
    }
}
