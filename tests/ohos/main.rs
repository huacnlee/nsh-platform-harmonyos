//! Host-side checks for OHOS geometry, motion and native ownership protocols.

extern crate self as ohos_arkui_binding;
use native_ownership::{common, component, event, render, types};
mod native_ownership;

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
  const Editor = new Function(
    'closePastedFilesFds',
    'activeEditorsByContext',
    'isDesktopMenuOpen',
    'EditorEvent',
    'startClipboardRead',
    stripTypeScriptTypes(
      sliceBetween(edSrc, 'function digitsOnly(', 'function inputType(') +
      sliceBetween(edSrc, 'const SINK_PAD_LEN', 'class EditorEvent') +
      'class Editor {\n' +
      sliceBetween(edSrc, '  private isDesktopSink(', '  isImeCursorSink(): boolean {') +
      sliceBetween(edSrc, '  update(settings: EditorSettings): void {', '  displayText(): string {') +
      sliceBetween(edSrc, '  private planEdit(', '  private planReplace(') +
      sliceBetween(edSrc, '  willInsert(value: InsertValue): boolean {', '  handleMouse(event: MouseEvent): void {') +
      sliceBetween(edSrc, '  private resetMobileRichForPaste(): void {', '  private pasteFromShortcut(): void {') +
      sliceBetween(edSrc, '  paste(text: string, event: PasteEvent): void {', '  selection(start: number, end: number): void {') +
      sliceBetween(edSrc, '  change(text: string, preview?: PreviewText): void {', '  submit(event?: SubmitEvent): void {') +
      sliceBetween(edSrc, '  private stopEditingAndForceBlur(): void {', '  appeared(): void {') +
      sliceBetween(edSrc, '  command(command: EditorCommand): void {', '  deleteBackward(): void {') +
      '\n}'
    ) + '\nreturn { Editor, SINK_PAD, SINK_BYTE_LIMIT, SINK_CONTEXT_BYTES, splitSinkUnits, utf8Tail };'
  )(
    noop,
    new Map(),
    () => false,
    class MockEditorEvent {
      constructor(_entry, kind, text, start, end) {
        this.kind = kind;
        this.text = text;
        this.start = start;
        this.end = end;
      }
    },
    () => globalThis.__mockClipboardRead?.(),
  );
  const edEvents = [];
  const editor = Object.assign(new Editor.Editor(), {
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
  const changeIdx = edEvents.findIndex((e) => e[0] === 'change' && e[1] === 'ab中');
  const compEndIdx = edEvents.findIndex(
    (e) => e[0] === 'composition' && e[1] === '' && e[2] === 3 && e[3] === 3,
  );
  assert.ok(changeIdx >= 0 && compEndIdx > changeIdx, 'committed change must precede composition end');

  // 1b. Hidden editor sink (isSink() === true) NSH 0.11 composition ordering, desktop vs mobile
  //     RichEditor context, grapheme segmentation, pad-subtracted composition offsets, and Terminal clear_input.
  const makeSink = (overrides = {}) => {
    const events = [];
    const sink = Object.assign(new Editor.Editor(), {
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: true, scrollbarVisible: false, editActions: true, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
      context: {}, closed: false, attached: true, focused: true, updating: false, count: 0,
      preview: '', previewStart: Editor.SINK_PAD.length, testComposing: false,
      text: Editor.SINK_PAD, padLen: Editor.SINK_PAD.length, rustText: '', committedRustText: '',
      terminalSentText: '', mobileParaPrefix: '', awaitingMobileRichRefill: false,
      rustEmptied: '', undoWipedSnapshot: '',
      applyingPaste: false, pasteQueue: Promise.resolve(), nextPasteToken: 0,
      sinkSelStart: undefined, sinkSelEnd: undefined, blurForced: false, menuInteracting: false,
      focusGen: 0, heldBlurGen: undefined, caretIndex: -1,
      selStart: Editor.SINK_PAD.length, selEnd: Editor.SINK_PAD.length, imeCursorKey: '', revealCaret: false,
      line: { clearPreviewText: noop, stopEditing: noop }, area: { clearPreviewText: noop, stopEditing: noop },
      userContextVersion: 0, canEdit: () => true, isSink: () => true, pushUndoState: noop,
      refresh: noop, scheduleSize: noop, applyEditorSelection: noop, closeEditMenu: noop,
      displayText: function() { return this.text; },
      emit: (...args) => events.push(args),
      ...overrides,
    });
    if (overrides.committedRustText !== undefined && overrides.terminalSentText === undefined) {
      sink.terminalSentText = overrides.committedRustText;
    }
    return { sink, events };
  };

  // (a) Desktop RichEditor sink commitComposition with newline: change('中\n') -> composition('', 0, 0) -> change('').
  {
    const { sink, events } = makeSink();
    sink.preview = '中\n';
    sink.commitComposition(false);
    assert.deepEqual(events, [
      ['change', '中\n'],
      ['composition', '', 0, 0],
      ['change', ''],
    ]);
  }
  // (b) Normal Editor sink exceeding SINK_BYTE_LIMIT during sinkChange: change(big) -> composition('', 0, 0) -> change('').
  {
    const { sink, events } = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: true, scrollbarVisible: true, editActions: false },
    });
    const big = 'a'.repeat(Editor.SINK_BYTE_LIMIT + 10);
    sink.sinkChange(Editor.SINK_PAD + big, '', 64, true, false);
    assert.deepEqual(events, [
      ['change', big],
      ['composition', '', 0, 0],
      ['change', ''],
    ]);
    assert.equal(sink.text, Editor.SINK_PAD, 'post-reset sink must reset text to SINK_PAD');
  }
  // (c) Sink diff deleting past rustText while ending composition: change('') -> composition('', 0, 0) -> Backspace -> change('中').
  {
    const { sink, events } = makeSink({
      text: Editor.SINK_PAD + 'ab',
      rustText: 'a',
      committedRustText: 'a',
    });
    sink.sinkChange(Editor.SINK_PAD.slice(0, -1) + '中', '', 63, true, false);
    assert.deepEqual(events, [
      ['change', ''],
      ['composition', '', 0, 0],
      ['key', 'Backspace'],
      ['key', 'Backspace'],
      ['change', '中'],
    ]);
  }
  // (d) Sink undo sentinel matches STRICTLY prevFullText + undoWipedSnapshot after pure delete-to-doc-start
  //     (WeChat swipe-up delete -> undo chip); literal IME insertion of 32, 64, or 70 U+200B chars must NEVER
  //     trigger undo — even right after wiping "hello" and receiving an empty controlled update!
  {
    const { sink, events } = makeSink({
      text: Editor.SINK_PAD + 'hello',
      rustText: 'hello',
      committedRustText: 'hello',
    });
    sink.sinkChange('', '', 0, false, false);
    assert.deepEqual(events, [
      ['change', ''],
      ['delete-to-doc-start'],
    ]);
    assert.equal(sink.undoWipedSnapshot, Editor.SINK_PAD + 'hello');
    assert.equal(sink.text, Editor.SINK_PAD);
    // Empty controlled update right after delete-to-doc-start preserves undoWipedSnapshot.
    sink.update({ ...sink.settings, text: '', count: 0 });
    assert.equal(sink.undoWipedSnapshot, Editor.SINK_PAD + 'hello');
    events.length = 0;
    sink.sinkChange(Editor.SINK_PAD + Editor.SINK_PAD + 'hello', '', 64, true, false);
    assert.deepEqual(events, [
      ['composition', '', 0, 0],
      ['undo'],
    ]);
    assert.equal(sink.undoWipedSnapshot, '');
  }
  // Exact Finding #9 reproduction: "hello" -> delete-to-doc-start -> update("") -> inserting 32, 64, or 70 U+200B
  // chars emits literal change(zws) with ZERO spurious undo!
  for (const len of [32, 64, 70]) {
    const { sink, events } = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: true, scrollbarVisible: true, editActions: false, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
      text: Editor.SINK_PAD + 'hello',
      rustText: 'hello',
      committedRustText: 'hello',
    });
    sink.change('');
    sink.update({ ...sink.settings, text: '', count: 0 });
    events.length = 0;
    const zws = '\u200b'.repeat(len);
    assert.equal(sink.willInsert({ insertOffset: 64, insertValue: zws }), true);
    sink.change(Editor.SINK_PAD + zws);
    assert.deepEqual(events, [['change', zws]]);
    assert.equal(sink.rustText, zws);
    assert.equal(sink.undoWipedSnapshot, '');
  }
  // Empty-sink wipe (only SINK_PAD in native buffer): exact P + P WITHOUT willInsert triggers undo,
  // while willInsert(64 U+200B) + change(P + P) and wiping P + 6 U+200B then willInsert(70 U+200B) emit literal changes!
  {
    const { sink, events } = makeSink({
      text: Editor.SINK_PAD,
      rustText: '',
      committedRustText: '',
    });
    sink.sinkChange('', '', 0, false, false);
    assert.equal(sink.undoWipedSnapshot, Editor.SINK_PAD);
    events.length = 0;
    sink.sinkChange(Editor.SINK_PAD + Editor.SINK_PAD, '', 64, false, false);
    assert.deepEqual(events, [['undo']]);
    assert.equal(sink.undoWipedSnapshot, '');
  }
  // Round-13 Finding #3: deferred empty post-wipe ack update({ text: '', count: 2 })
  // advances sink.count while preserving undoWipedSnapshot so system undo still fires!
  {
    const { sink, events } = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: true, scrollbarVisible: true, editActions: false, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
      text: Editor.SINK_PAD.slice(1) + 'x',
      padLen: Editor.SINK_PAD.length - 1,
      rustText: 'x',
      committedRustText: 'x',
    });
    sink.change('');
    assert.equal(sink.undoWipedSnapshot, Editor.SINK_PAD.slice(1) + 'x');
    sink.update({ ...sink.settings, text: '', count: 2 });
    assert.equal(sink.count, 2);
    assert.equal(sink.undoWipedSnapshot, Editor.SINK_PAD.slice(1) + 'x');
    events.length = 0;
    sink.change(Editor.SINK_PAD + Editor.SINK_PAD.slice(1) + 'x');
    assert.deepEqual(events, [['undo']]);
    assert.equal(sink.undoWipedSnapshot, '');
  }
  {
    const { sink, events } = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: true, scrollbarVisible: true, editActions: false, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
      text: Editor.SINK_PAD,
      rustText: '',
      committedRustText: '',
    });
    sink.change('');
    sink.update({ ...sink.settings, text: '', count: 0 });
    events.length = 0;
    const zws64 = '\u200b'.repeat(64);
    assert.equal(sink.willInsert({ insertOffset: 64, insertValue: zws64 }), true);
    sink.change(Editor.SINK_PAD + zws64);
    assert.deepEqual(events, [['change', zws64]]);
    assert.equal(sink.rustText, zws64);
    assert.equal(sink.undoWipedSnapshot, '');
  }
  {
    const { sink, events } = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: true, scrollbarVisible: true, editActions: false, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
      text: Editor.SINK_PAD + '\u200b'.repeat(6),
      rustText: '\u200b'.repeat(6),
      committedRustText: '\u200b'.repeat(6),
    });
    sink.change('');
    sink.update({ ...sink.settings, text: '', count: 0 });
    events.length = 0;
    const zws70 = '\u200b'.repeat(70);
    assert.equal(sink.willInsert({ insertOffset: 64, insertValue: zws70 }), true);
    sink.change(Editor.SINK_PAD + zws70);
    assert.deepEqual(events, [['change', zws70]]);
    assert.equal(sink.rustText, zws70);
    assert.equal(sink.undoWipedSnapshot, '');
  }
  {
    const { sink, events } = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: true, scrollbarVisible: true, editActions: false },
    });
    const zws32 = '\u200b'.repeat(32);
    assert.equal(sink.willInsert({ insertOffset: 64, insertValue: zws32 }), true);
    sink.change(Editor.SINK_PAD + zws32);
    assert.deepEqual(events, [['change', zws32]]);
    assert.equal(sink.rustText, zws32);

    const s64 = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: true, scrollbarVisible: true, editActions: false },
    });
    const zws64 = '\u200b'.repeat(64);
    assert.equal(s64.sink.willInsert({ insertOffset: 64, insertValue: zws64 }), true);
    s64.sink.change(Editor.SINK_PAD + zws64);
    assert.deepEqual(s64.events, [['change', zws64]]);
    assert.equal(s64.sink.rustText, zws64);
  }
  // (e) Desktop RichEditor inline replacement keeps sink text without change('');
  //     pure deletion of ALREADY-COMMITTED text resets with change('');
  //     pure shortening of UNCOMMITTED composed text ('cat' -> 'ca' from empty committedRustText) does NOT reset!
  {
    const { sink, events } = makeSink({
      text: Editor.SINK_PAD + 'teh',
      rustText: 'teh',
      committedRustText: 'teh',
    });
    sink.sinkChange(Editor.SINK_PAD + 'the', '', 65, true, false);
    assert.deepEqual(events, [
      ['change', 'the'],
      ['composition', '', 1, 1],
    ]);
    assert.equal(sink.rustText, 'the');
    assert.equal(sink.committedRustText, 'the');
  }
  {
    const { sink, events } = makeSink({
      text: Editor.SINK_PAD + 'the',
      rustText: 'the',
      committedRustText: 'the',
    });
    sink.sinkChange(Editor.SINK_PAD + 'th', '', 66, true, false);
    assert.deepEqual(events, [
      ['change', 'th'],
      ['composition', '', 2, 2],
      ['change', ''],
    ]);
    assert.equal(sink.rustText, '');
    assert.equal(sink.committedRustText, '');
    assert.equal(sink.text, Editor.SINK_PAD);
  }
  {
    const { sink, events } = makeSink();
    sink.sinkChange(Editor.SINK_PAD + 'cat', 'n', 67, false, true);
    assert.equal(sink.rustText, 'cat');
    assert.equal(sink.committedRustText, '');
    events.length = 0;
    sink.sinkChange(Editor.SINK_PAD + 'ca', '', 66, true, false);
    assert.deepEqual(events, [
      ['change', 'ca'],
      ['composition', '', 2, 2],
    ]);
    assert.equal(sink.rustText, 'ca');
    assert.equal(sink.committedRustText, 'ca');
  }
  // (e2) Mobile RichEditor (desktop: false): NEVER emits synthetic change('') on >256 bytes,
  //      newline, or pure Backspace; retains 'cat\nxy' (holds(context) === true) while emptying on
  //      trailing '\n'; refills 128-byte chunks cleanly when deleting across the 128-byte boundary!
  {
    const { sink, events } = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
    });
    const big = 'a'.repeat(Editor.SINK_BYTE_LIMIT + 1);
    sink.sinkChange(Editor.SINK_PAD + big, '', 64 + big.length, false, false);
    assert.deepEqual(events, [['change', big]]);
    assert.equal(sink.rustText, 'a'.repeat(Editor.SINK_CONTEXT_BYTES));
    assert.equal(sink.committedRustText, 'a'.repeat(Editor.SINK_CONTEXT_BYTES));
    assert.equal(sink.mobileParaPrefix, 'a'.repeat(Editor.SINK_BYTE_LIMIT + 1 - Editor.SINK_CONTEXT_BYTES));
    // Same-text engine confirmation frame after refill MUST preserve mobileParaPrefix!
    sink.update({ ...sink.settings, text: 'a'.repeat(Editor.SINK_CONTEXT_BYTES), count: 0 });
    assert.equal(sink.mobileParaPrefix, 'a'.repeat(Editor.SINK_BYTE_LIMIT + 1 - Editor.SINK_CONTEXT_BYTES));
    assert.equal(sink.text, Editor.SINK_PAD + 'a'.repeat(Editor.SINK_CONTEXT_BYTES));
    // Delete 1 char from 257 (sink.text was synced to 128 'a's): Rust Sink::holds(context) is TRUE
    // because context.ends_with(127 'a's), so Rust retains 127 'a's and typing 'b' appends 'b'!
    events.length = 0;
    sink.sinkChange(Editor.SINK_PAD + 'a'.repeat(Editor.SINK_CONTEXT_BYTES - 1), '', 64 + Editor.SINK_CONTEXT_BYTES - 1, false, false);
    assert.deepEqual(events, [['change', 'a'.repeat(Editor.SINK_CONTEXT_BYTES - 1)]]);
    assert.equal(sink.rustText, 'a'.repeat(Editor.SINK_CONTEXT_BYTES - 1));
    assert.equal(sink.mobileParaPrefix, 'a'.repeat(Editor.SINK_BYTE_LIMIT + 1 - Editor.SINK_CONTEXT_BYTES));
    events.length = 0;
    sink.sinkChange(Editor.SINK_PAD + 'a'.repeat(Editor.SINK_CONTEXT_BYTES - 1) + 'b', '', 64 + Editor.SINK_CONTEXT_BYTES, false, false);
    assert.deepEqual(events, [['change', 'a'.repeat(Editor.SINK_CONTEXT_BYTES - 1) + 'b']]);
    assert.equal(sink.rustText, 'a'.repeat(Editor.SINK_CONTEXT_BYTES - 1) + 'b');
  }
  {
    const { sink, events } = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
    });
    const big = 'a'.repeat(Editor.SINK_BYTE_LIMIT + 1);
    sink.sinkChange(Editor.SINK_PAD + big, '', 64 + big.length, false, false);
    // Delete 129 chars directly from 257 (257 -> 128): change('') drains 128, change(127 'a's) deletes 1 more;
    // Sink::holds(128 'a's) is TRUE for 127 'a's (mobileParaPrefix = 'a'), so typing 'b' sends 127 'a's + 'b'!
    events.length = 0;
    sink.sinkChange(Editor.SINK_PAD + 'a'.repeat(Editor.SINK_CONTEXT_BYTES), '', 64 + Editor.SINK_CONTEXT_BYTES, false, false);
    assert.deepEqual(events, [
      ['change', ''],
      ['change', 'a'.repeat(Editor.SINK_CONTEXT_BYTES - 1)],
    ]);
    assert.equal(sink.rustText, 'a'.repeat(Editor.SINK_CONTEXT_BYTES - 1));
    assert.equal(sink.mobileParaPrefix, 'a');
    events.length = 0;
    sink.sinkChange(Editor.SINK_PAD + 'a'.repeat(Editor.SINK_CONTEXT_BYTES) + 'b', '', 64 + Editor.SINK_CONTEXT_BYTES + 1, false, false);
    assert.deepEqual(events, [['change', 'a'.repeat(Editor.SINK_CONTEXT_BYTES - 1) + 'b']]);
  }
  {
    // Multi-chunk 385-char deletion (256 chars in one frame) emits two consecutive change('') events!
    const { sink, events } = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
    });
    const huge = 'a'.repeat(385);
    sink.sinkChange(Editor.SINK_PAD + huge, '', 64 + huge.length, false, false);
    assert.equal(sink.rustText, 'a'.repeat(128));
    assert.equal(sink.mobileParaPrefix, 'a'.repeat(257));
    events.length = 0;
    sink.sinkChange(Editor.SINK_PAD + 'a'.repeat(129), '', 64 + 129, false, false);
    assert.deepEqual(events, [
      ['change', ''],
      ['change', ''],
    ]);
    assert.equal(sink.rustText, 'a'.repeat(128));
    assert.equal(sink.mobileParaPrefix, 'a');
  }
  {
    const { sink, events } = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true },
      text: Editor.SINK_PAD + 'cat',
      rustText: 'cat',
      committedRustText: 'cat',
    });
    sink.sinkChange(Editor.SINK_PAD + 'ca', '', 66, false, false);
    assert.deepEqual(events, [['change', 'ca']]);
    assert.equal(sink.rustText, 'ca');
    events.length = 0;
    // Multiline without trailing '\n' and <= 256 bytes: holds('xy') === true -> retains 'ca\nxy'!
    sink.sinkChange(Editor.SINK_PAD + 'ca\nxy', '', 69, false, false);
    assert.deepEqual(events, [['change', 'ca\nxy']]);
    assert.equal(sink.rustText, 'ca\nxy');
    assert.equal(sink.committedRustText, 'ca\nxy');
    // Trailing '\n' makes context === '' -> holds('') is false -> empties rustText!
    events.length = 0;
    sink.sinkChange(Editor.SINK_PAD + 'ca\nxy\n', '', 70, false, false);
    assert.deepEqual(events, [['change', 'ca\nxy\n']]);
    assert.equal(sink.rustText, '');
    assert.equal(sink.committedRustText, '');
    assert.equal(sink.text, Editor.SINK_PAD);
    // (e2b) Mobile RichEditor whole-word autocorrect ('i' -> 'I') after controlled update announces
    //       sink-replace(0, 1, 'I') BEFORE change('I') in both non-composing and composing modes!
    {
      const { sink, events } = makeSink({
        settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
      });
      sink.update({ ...sink.settings, text: 'i', count: 0 });
      sink.sinkChange(Editor.SINK_PAD + 'I', '', 65, false, false);
      assert.deepEqual(events, [
        ['sink-replace', 'I', 0, 1],
        ['change', 'I'],
      ]);
      assert.equal(sink.rustText, 'I');
    }
    {
      const { sink, events } = makeSink({
        settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
      });
      sink.update({ ...sink.settings, text: 'i', count: 0 });
      sink.sinkChange(Editor.SINK_PAD + 'i', 'x', 65, false, true);
      sink.sinkChange(Editor.SINK_PAD + 'I', 'y', 65, true, true);
      events.length = 0;
      sink.sinkChange(Editor.SINK_PAD + 'I', '', 65, true, false);
      assert.deepEqual(events, [
        ['change', 'i'],
        ['composition', '', 1, 1],
        ['sink-replace', 'I', 0, 1],
        ['change', 'I'],
      ]);
      assert.equal(sink.rustText, 'I');
    }
    // Mobile RichEditor shared-prefix replacement ('cat' -> 'cut', protecting against 'cu' in sink.emptied)
    // announces sink-replace('ut', 1, 3) before change('cut') in both non-composing and composing modes,
    // while scalar-prefix emoji replacement ('A👍🏽' -> 'A👍') still uses tryCommitScalarCollision!
    {
      const { sink, events } = makeSink({
        settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
      });
      sink.update({ ...sink.settings, text: 'cat', count: 0 });
      sink.sinkChange(Editor.SINK_PAD + 'cut', '', 67, false, false);
      assert.deepEqual(events, [
        ['sink-replace', 'ut', 1, 3],
        ['change', 'cut'],
      ]);
      assert.equal(sink.rustText, 'cut');
    }
    {
      const { sink, events } = makeSink({
        settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
      });
      sink.update({ ...sink.settings, text: 'cat', count: 0 });
      sink.sinkChange(Editor.SINK_PAD + 'cat', 'x', 67, false, true);
      sink.sinkChange(Editor.SINK_PAD + 'cut', 'y', 67, true, true);
      events.length = 0;
      sink.sinkChange(Editor.SINK_PAD + 'cut', '', 67, true, false);
      assert.deepEqual(events, [
        ['change', 'cat'],
        ['composition', '', 3, 3],
        ['sink-replace', 'ut', 1, 3],
        ['change', 'cut'],
      ]);
      assert.equal(sink.rustText, 'cut');
    }
    {
      const { sink, events } = makeSink({
        settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
      });
      sink.update({ ...sink.settings, text: 'A👍🏽', count: 0 });
      sink.sinkChange(Editor.SINK_PAD + 'A👍', '', 67, false, false);
      assert.deepEqual(events, [
        ['change', 'A'],
        ['change', 'A👍'],
      ]);
      assert.equal(sink.rustText, 'A👍');
    }
    // (e2c) Mobile RichEditor deletion beyond controlled 128-'a' context on a 129-'a' paragraph
    //       (mobileParaPrefix === '') emits change('') + key('Backspace') (and sink-append('a') when
    //       also inserting, accepting advanced count from Rust's post-refill update!); bisected
    //       emoji/ZWJ graphemes across the 128-byte refill boundary delete as whole clusters both
    //       immediately AND after an intervening controlled update!
    {
      const { sink, events } = makeSink({
        settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
      });
      sink.update({ ...sink.settings, text: 'a'.repeat(128), count: 0 });
      sink.sinkChange(Editor.SINK_PAD.slice(0, -1), '', 63, false, false);
      assert.deepEqual(events, [
        ['change', ''],
        ['key', 'Backspace'],
      ]);
    }
    {
      const { sink, events } = makeSink({
        settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
      });
      sink.update({ ...sink.settings, text: 'b'.repeat(128), count: 0 });
      sink.sinkChange(Editor.SINK_PAD.slice(0, -1) + 'a', '', 64, false, false);
      assert.deepEqual(events, [
        ['change', ''],
        ['key', 'Backspace'],
        ['sink-append', 'a'],
      ]);
      // Engine drains AppendAfterRefill -> bumps count to 1 and sends update('aZa', count=1).
      sink.update({ ...sink.settings, text: 'aZa', count: 1 });
      assert.equal(sink.count, 1);
      assert.equal(sink.rustText, 'aZa');
      assert.equal(sink.committedRustText, 'aZa');
      assert.equal(sink.text, Editor.SINK_PAD + 'aZa');
    }
    {
      const { sink, events } = makeSink({
        settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
      });
      const para = 'a'.repeat(130) + '👍🏽' + 'b'.repeat(124);
      sink.sinkChange(Editor.SINK_PAD + para, '', 64 + para.length, false, false);
      assert.equal(sink.rustText, '\u{1f3fd}' + 'b'.repeat(124));
      assert.equal(sink.mobileParaPrefix, 'a'.repeat(130) + '👍');
      events.length = 0;
      sink.sinkChange(Editor.SINK_PAD + 'a'.repeat(129), '', 64 + 129, false, false);
      assert.deepEqual(events, [
        ['change', ''],
        ['change', 'a'.repeat(127)],
      ]);
      assert.equal(sink.mobileParaPrefix, 'aa');
      assert.equal(sink.rustText, 'a'.repeat(127));
    }
    {
      const { sink, events } = makeSink({
        settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
      });
      const para = 'a'.repeat(130) + '👨‍👩‍👧' + 'b'.repeat(114);
      sink.sinkChange(Editor.SINK_PAD + para, '', 64 + para.length, false, false);
      assert.equal(sink.rustText, '\u200d👩\u200d👧' + 'b'.repeat(114));
      assert.equal(sink.mobileParaPrefix, 'a'.repeat(130) + '👨');
      events.length = 0;
      sink.sinkChange(Editor.SINK_PAD + 'a'.repeat(129), '', 64 + 129, false, false);
      assert.deepEqual(events, [
        ['change', ''],
        ['change', 'a'.repeat(127)],
      ]);
      assert.equal(sink.mobileParaPrefix, 'aa');
      assert.equal(sink.rustText, 'a'.repeat(127));
    }
    // Exact Finding #5 reproduction: bisected ZWJ cluster WITH intervening controlled update(rustText)!
    {
      const { sink, events } = makeSink({
        settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
      });
      const para = 'a'.repeat(130) + '👨‍👩‍👧' + 'b'.repeat(114);
      sink.change(Editor.SINK_PAD + para);
      sink.update({ ...sink.settings, text: sink.rustText, count: sink.count });
      events.length = 0;
      sink.change(Editor.SINK_PAD);
      assert.deepEqual(events, [['change', '']]);
      assert.equal(sink.mobileParaPrefix, 'aa');
      assert.equal(sink.rustText, 'a'.repeat(128));
      assert.equal(sink.mobileParaPrefix.length + sink.rustText.length, 130);
    }
    // Round-12 Finding #2: bisected regional-indicator flags ('🇺🇸🇨🇦') WITH intervening controlled update:
    // deleting '🇨🇦' + 'b'*116 retains '🇺🇸' intact (no mis-pairing of '🇸🇨' and no orphaned '🇸')!
    {
      const { sink, events } = makeSink({
        settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
      });
      const para = 'a'.repeat(130) + '🇺🇸🇨🇦' + 'b'.repeat(116);
      sink.change(Editor.SINK_PAD + para);
      assert.equal(sink.rustText, '🇸🇨🇦' + 'b'.repeat(116));
      assert.equal(sink.mobileParaPrefix, 'a'.repeat(130) + '🇺');
      sink.update({ ...sink.settings, text: sink.rustText, count: sink.count });
      events.length = 0;
      sink.change(Editor.SINK_PAD + '🇸');
      assert.deepEqual(events, [['change', '🇸']]);
      assert.equal(sink.mobileParaPrefix + sink.rustText, 'a'.repeat(130) + '🇺🇸');
    }
    {
      const { sink, events } = makeSink({
        settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
      });
      const para = 'a'.repeat(130) + '🇺🇸🇨🇦' + 'b'.repeat(116);
      sink.change(Editor.SINK_PAD + para);
      const oldLen = sink.rustText.length;
      sink.update({ ...sink.settings, text: sink.rustText, count: sink.count });
      events.length = 0;
      sink.change(Editor.SINK_PAD + '🇸X');
      assert.deepEqual(events, [
        ['sink-replace', 'X', 2, oldLen],
        ['change', '🇸X'],
      ]);
      assert.equal(sink.mobileParaPrefix + sink.rustText, 'a'.repeat(130) + '🇺🇸X');
    }
    // Round-13 #1 + Round-14 #1: pure-append fast path preserves bisected prefix across consecutive
    // extensions ('🇸' -> '🇸\u0301' -> '🇸\u0301\u0308'), AND suffix-aware effectivePrefix handles
    // consecutive mid-cluster replacements ('🇸\u0301' -> '🇸\u0302' -> '🇸\u0303' and family emoji
    // '\u200d👩\u200d👧' -> '\u200d👩🏻\u200d👧' -> '\u200d👩🏼\u200d👧') with no intervening update!
    {
      const { sink, events } = makeSink({
        settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
      });
      const para = 'a'.repeat(130) + '🇺🇸🇨🇦' + 'b'.repeat(116);
      sink.change(Editor.SINK_PAD + para);
      sink.update({ ...sink.settings, text: sink.rustText, count: sink.count });
      sink.change(Editor.SINK_PAD + '🇸');
      events.length = 0;
      sink.change(Editor.SINK_PAD + '🇸\u0301');
      assert.deepEqual(events, [['change', '🇸\u0301']]);
      assert.equal(sink.mobileParaPrefix + sink.rustText, 'a'.repeat(130) + '🇺🇸\u0301');
      events.length = 0;
      sink.change(Editor.SINK_PAD + '🇸\u0301\u0308');
      assert.deepEqual(events, [['change', '🇸\u0301\u0308']]);
      assert.equal(sink.mobileParaPrefix + sink.rustText, 'a'.repeat(130) + '🇺🇸\u0301\u0308');
    }
    {
      const { sink, events } = makeSink({
        settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
      });
      const para = 'a'.repeat(130) + '🇺🇸🇨🇦' + 'b'.repeat(116);
      sink.change(Editor.SINK_PAD + para);
      sink.update({ ...sink.settings, text: sink.rustText, count: sink.count });
      sink.change(Editor.SINK_PAD + '🇸');
      sink.change(Editor.SINK_PAD + '🇸\u0301');
      events.length = 0;
      sink.change(Editor.SINK_PAD + '🇸\u0302');
      assert.deepEqual(events, [
        ['change', ''],
        ['change', 'a'.repeat(128) + '🇺🇸\u0302'],
      ]);
      assert.equal(sink.mobileParaPrefix + sink.rustText, 'a'.repeat(130) + '🇺🇸\u0302');
      events.length = 0;
      sink.change(Editor.SINK_PAD + '🇸\u0303');
      assert.deepEqual(events, [
        ['change', 'a'.repeat(128)],
        ['change', 'a'.repeat(128) + '🇺🇸\u0303'],
      ]);
      assert.equal(sink.mobileParaPrefix + sink.rustText, 'a'.repeat(130) + '🇺🇸\u0303');
    }
    {
      const { sink, events } = makeSink({
        settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
      });
      const para = 'a'.repeat(130) + '👨‍👩‍👧' + 'b'.repeat(114);
      sink.change(Editor.SINK_PAD + para);
      sink.update({ ...sink.settings, text: sink.rustText, count: sink.count });
      sink.change(Editor.SINK_PAD + '\u200d👩\u200d👧');
      events.length = 0;
      sink.change(Editor.SINK_PAD + '\u200d👩🏻\u200d👧');
      assert.deepEqual(events, [
        ['change', ''],
        ['change', 'a'.repeat(128) + '👨\u200d👩🏻\u200d👧'],
      ]);
      assert.equal(sink.mobileParaPrefix + sink.rustText, 'a'.repeat(130) + '👨\u200d👩🏻\u200d👧');
      events.length = 0;
      sink.change(Editor.SINK_PAD + '\u200d👩🏼\u200d👧');
      assert.deepEqual(events, [
        ['change', 'a'.repeat(128)],
        ['change', 'a'.repeat(128) + '👨\u200d👩🏼\u200d👧'],
      ]);
      assert.equal(sink.mobileParaPrefix + sink.rustText, 'a'.repeat(130) + '👨\u200d👩🏼\u200d👧');
    }
    // Round-14 Finding #2: unknown bisected prefix (mobileParaPrefix === ''):
    // both 2-step ('🇸' + 'b'*124 -> '🇸' -> '🇸\u0301') and 1-step ('🇸' + 'b'*124 -> '🇸\u0301')
    // preserve '🇸' and its unknown '🇺' prefix with ZERO empty change('')!
    {
      const { sink, events } = makeSink({
        settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
      });
      sink.update({ ...sink.settings, text: '🇸' + 'b'.repeat(124), count: 0 });
      sink.change(Editor.SINK_PAD + '🇸');
      events.length = 0;
      sink.change(Editor.SINK_PAD + '🇸\u0301');
      assert.deepEqual(events, [['change', '🇸\u0301']]);
      assert.equal(sink.rustText, '🇸\u0301');
    }
    {
      const { sink, events } = makeSink({
        settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
      });
      sink.update({ ...sink.settings, text: '🇸' + 'b'.repeat(124), count: 0 });
      events.length = 0;
      sink.change(Editor.SINK_PAD + '🇸\u0301');
      assert.deepEqual(events, [
        ['change', '🇸'],
        ['change', '🇸\u0301'],
      ]);
      assert.equal(sink.rustText, '🇸\u0301');
    }
    // Round-14 Finding #3: emptying Mobile RichEditor into unknown pre-context ('change(PAD)')
    // arms awaitingMobileRichRefill so immediately typing 'a' ('change(PAD + "a")') emits
    // ['change', ''], ['sink-append', 'a'] instead of ['change', 'a']!
    {
      const { sink, events } = makeSink({
        settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
      });
      sink.update({ ...sink.settings, text: 'd'.repeat(128), count: 0 });
      events.length = 0;
      sink.change(Editor.SINK_PAD);
      sink.change(Editor.SINK_PAD + 'a');
      assert.deepEqual(events, [
        ['change', ''],
        ['sink-append', 'a'],
      ]);
      assert.equal(sink.rustText, 'a');
    }
    // Round-13 Finding #2: Mobile RichEditor emptying sink into unknown pre-context ('👍👍🏽' + 'b'*120
    // -> controlled '👍🏽' + 'b'*120 -> delete 'b's -> '👍🏽' -> '👍') emits change('') + sink-append('👍')
    // instead of change('👍'), so Rust's refilled '👍' is preserved ('👍👍')!
    {
      const { sink, events } = makeSink({
        settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
      });
      sink.update({ ...sink.settings, text: '👍🏽' + 'b'.repeat(120), count: 0 });
      sink.change(Editor.SINK_PAD + '👍🏽');
      events.length = 0;
      sink.change(Editor.SINK_PAD + '👍');
      assert.deepEqual(events, [
        ['change', ''],
        ['sink-append', '👍'],
      ]);
      assert.equal(sink.rustText, '👍');
    }
    // Round-14 Findings #5 & #6: ArkTS asynchronous paste synchronously emits ['paste-wait', '', token]
    // into Rust's PendingSinkQueue (blocking hardware Backspace & subsequent edits in FIFO order),
    // resets Mobile RichEditor so typing 'f' before paste resolves emits ['sink-append', 'f']
    // ('foo' + 'f' -> 'foof'), and resolves with ['paste', 'foo', token]!
    {
      const liveEvents = [];
      let resolvePaste;
      globalThis.__mockClipboardRead = () => new Promise((r) => { resolvePaste = r; });
      try {
        const { sink } = makeSink({
          settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
          context: {
            isActive: () => true,
            editorEvent: (_id, ev) => {
              liveEvents.push([ev.kind, ev.text, ev.start]);
              return { accepted: true, count: liveEvents.length };
            },
          },
        });
        delete sink.emit; // Exercise real EditorEntry.emit + paste + enqueuePaste!
        sink.change(Editor.SINK_PAD.slice(0, -1));
        sink.paste('', { preventDefault: noop });
        sink.change(Editor.SINK_PAD + 'f');
        assert.deepEqual(liveEvents, [
          ['key', 'Backspace', 0],
          ['paste-wait', '', 1],
          ['sink-append', 'f', 0],
        ]);
        resolvePaste({ text: 'foo' });
        await sink.pasteQueue;
        assert.deepEqual(liveEvents, [
          ['key', 'Backspace', 0],
          ['paste-wait', '', 1],
          ['sink-append', 'f', 0],
          ['paste', 'foo', 1],
        ]);
      } finally {
        delete globalThis.__mockClipboardRead;
      }
    }
    // Round-12 Finding #1 static guard: src/input/editor.rs must never hold `self.state.borrow_mut()`
    // across an `if let` block where `self.update()` re-borrows `self.state`.
    {
      const editorRs = fs.readFileSync('src/input/editor.rs', 'utf8');
      assert.equal(
        /if\s+let\s+[^=\n]*=\s*self\.state\.borrow_mut\(\)/.test(editorRs),
        false,
        'if let scrutinee temporary keeps RefMut alive across then-branch!',
      );
    }
  }
  // (e3) Same-count update(settings) during active composition MUST NOT promote committedRustText.
  {
    const { sink, events } = makeSink();
    sink.sinkChange(Editor.SINK_PAD + 'cat', 'n', 67, false, true);
    sink.preview = 'n';
    sink.update({ ...sink.settings, text: 'cat', count: 0 });
    assert.equal(sink.committedRustText, '', 'layout/style refresh during composition must not promote committedRustText');
    sink.preview = '';
    events.length = 0;
    sink.sinkChange(Editor.SINK_PAD + 'ca', '', 66, true, false);
    assert.deepEqual(events, [
      ['change', 'ca'],
      ['composition', '', 2, 2],
    ]);
  }
  // (e4) Desktop RichEditor same-text composition end after shortening committed text ('cat' -> 'ca'):
  //      emits composition('') + change('') and resets rustText='', so next Backspace emits key('Backspace')!
  {
    const { sink, events } = makeSink();
    sink.sinkChange(Editor.SINK_PAD + 'cat', '', 67, false, false);
    sink.sinkChange(Editor.SINK_PAD + 'cat', 'i', 67, false, true);
    events.length = 0;
    sink.sinkChange(Editor.SINK_PAD + 'ca', 'j', 66, true, true);
    assert.deepEqual(events, [
      ['change', 'ca'],
      ['composition', 'j', 2, 3],
    ]);
    assert.equal(sink.committedRustText, 'cat');
    assert.equal(sink.rustText, 'ca');
    events.length = 0;
    sink.sinkChange(Editor.SINK_PAD + 'ca', '', 66, true, false);
    assert.deepEqual(events, [
      ['composition', '', 2, 2],
      ['change', ''],
    ]);
    assert.equal(sink.rustText, '');
    assert.equal(sink.text, Editor.SINK_PAD);
    events.length = 0;
    sink.sinkChange(Editor.SINK_PAD.slice(0, -1), '', 63, false, false);
    assert.deepEqual(events, [['key', 'Backspace']]);
  }
  // (f) Post-buffer-reset replacement (k === 0, deleted > 0, inserted.length > 0):
  //     composition('') MUST precede Backspace -> change(inserted) because nsh-base
  //     (Editor/RichEditor/Terminal) ignores Backspace while composing === true.
  {
    const { sink, events } = makeSink({
      text: Editor.SINK_PAD + 'a',
      rustText: '',
      rustEmptied: '',
    });
    sink.sinkChange(Editor.SINK_PAD + '中', '', 64, true, false);
    assert.deepEqual(events, [
      ['composition', '', 0, 0],
      ['key', 'Backspace'],
      ['change', '中'],
    ]);
    assert.equal(sink.rustText, '中');
  }
  // (f2) Full UAX #29 grapheme segmentation (GB9b Prepend, GB9c InCB 'क्ष', emoji '👍🏽', ZWJ '👩‍💻', RI '🇺🇸', Tamil 'கி'),
  //      and scalar-prefix split for Editor ('A👍🏽' -> 'A👍', 'Aक्ष' -> 'Aक्') AND RichEditor ('A👍🏽' -> 'A👍')!
  {
    assert.deepEqual(Editor.splitSinkUnits('👍🏽👩‍💻🇺🇸கி\u0600aAक्ष', false), [
      '👍🏽', '👩‍💻', '🇺🇸', 'கி', '\u0600a', 'A', 'क्ष',
    ]);
    assert.deepEqual(Editor.splitSinkUnits('क\u094d\u200dष', false), ['क\u094d\u200dष']);
    assert.deepEqual(Editor.splitSinkUnits('क\u094d\u200cष', false), ['क\u094d\u200c', 'ष']);
    assert.deepEqual(Editor.splitSinkUnits('क\u093eகிAक्ष', true), ['क', '\u093e', 'க', 'ி', 'A', 'क', '\u094d', 'ष']);
    assert.deepEqual(Editor.splitSinkUnits('👍🏽', true), ['👍🏽']);
    const { sink, events } = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: true, scrollbarVisible: true, editActions: false },
      text: Editor.SINK_PAD + '👍🏽',
      rustText: '',
      rustEmptied: '',
    });
    sink.sinkChange(Editor.SINK_PAD + '中', '', 64, false, false);
    assert.deepEqual(events, [
      ['key', 'Backspace'],
      ['change', '中'],
    ]);
  }
  {
    const { sink, events } = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: true, scrollbarVisible: true, editActions: false },
      text: Editor.SINK_PAD + 'A👍🏽',
      rustText: 'A👍🏽',
      committedRustText: 'A👍🏽',
    });
    sink.sinkChange(Editor.SINK_PAD + 'A👍', '', 67, false, false);
    assert.deepEqual(events, [
      ['change', 'A'],
      ['change', 'A👍'],
    ]);
    assert.equal(sink.rustText, 'A👍');
  }
  {
    // GB9c Indic conjunct ('Aक्ष' -> 'Aक्') splits in Editor, while RichEditor deletes 'ष' by code point.
    const { sink, events } = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: true, scrollbarVisible: true, editActions: false },
      text: Editor.SINK_PAD + 'Aक्ष',
      rustText: 'Aक्ष',
      committedRustText: 'Aक्ष',
    });
    sink.sinkChange(Editor.SINK_PAD + 'Aक्', '', 67, false, false);
    assert.deepEqual(events, [
      ['change', 'A'],
      ['change', 'Aक्'],
    ]);
    assert.equal(sink.rustText, 'Aक्');

    const rich = makeSink({
      text: Editor.SINK_PAD + 'Aक्ष',
      rustText: 'Aक्ष',
      committedRustText: 'Aक्ष',
    });
    rich.sink.sinkChange(Editor.SINK_PAD + 'Aक्', '', 67, false, false);
    assert.deepEqual(rich.events, [
      ['change', 'Aक्'],
      ['change', ''],
    ]);
  }
  {
    // Desktop RichEditor emoji scalar collision ('A👍🏽' -> 'A👍') emits change('A') -> change('') -> change('👍').
    const { sink, events } = makeSink({
      text: Editor.SINK_PAD + 'A👍🏽',
      rustText: 'A👍🏽',
      committedRustText: 'A👍🏽',
    });
    sink.sinkChange(Editor.SINK_PAD + 'A👍', '', 67, false, false);
    assert.deepEqual(events, [
      ['change', 'A'],
      ['change', ''],
      ['change', '👍'],
    ]);
    assert.equal(sink.rustText, '👍');
  }
  // (f3) Leading \u200b padding is subtracted from composition offset, and testCompose + insertText
  //      keep sink.text synced with rustText (`type("cat")` -> Left -> `compose("中")` -> `type("x")`).
  {
    const { sink, events } = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: true, scrollbarVisible: true, editActions: false },
      text: Editor.SINK_PAD + 'cat',
      rustText: '',
      rustEmptied: 'cat',
    });
    sink.sinkChange(Editor.SINK_PAD + 'cat', 'zh', 66, false, true);
    assert.deepEqual(events, [['composition', 'zh', 2, 4]]);
    assert.equal(sink.rustEmptied, '');
  }
  {
    const { sink, events } = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: true, scrollbarVisible: true, editActions: false, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
    });
    sink.insertText('cat');
    assert.equal(sink.text, Editor.SINK_PAD + 'cat');
    sink.update({ ...sink.settings, text: '', count: 0 });
    assert.equal(sink.rustEmptied, 'cat');
    events.length = 0;
    sink.testCompose('中');
    assert.deepEqual(events, [['composition', '中', 3, 4]]);
    events.length = 0;
    sink.insertText('x');
    assert.deepEqual(events, [
      ['change', 'cat中'],
      ['composition', '', 3, 3],
      ['change', 'cat中x'],
    ]);
  }
  // (f4) Controlled update(settings) with non-empty text ('cat') syncs sink.text to SINK_PAD + 'cat',
  //      so subsequent testCompose('ni') -> testCompose('nih') -> commitComposition() report exact offsets (3,5),(3,6),(3,3).
  {
    const { sink, events } = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: true, scrollbarVisible: true, editActions: false, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
    });
    sink.update({ ...sink.settings, text: 'cat', count: 0 });
    assert.equal(sink.text, Editor.SINK_PAD + 'cat');
    assert.equal(sink.padLen, Editor.SINK_PAD.length);
    sink.testCompose('ni');
    sink.testCompose('nih');
    sink.commitComposition(false);
    assert.deepEqual(events, [
      ['composition', 'ni', 3, 5],
      ['composition', 'nih', 3, 6],
      ['change', 'catnih'],
      ['composition', '', 3, 3],
    ]);
  }
  // (f5) Literal U+200B in user text is preserved (neither stripped nor misread as system undo),
  //      while delete-to-doc-start and pure-pad undo still work cleanly!
  {
    const { sink, events } = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: true, scrollbarVisible: true, editActions: false },
    });
    sink.sinkChange(Editor.SINK_PAD + 'a\u200bb', '', 67, false, false);
    assert.deepEqual(events, [['change', 'a\u200bb']]);
    assert.equal(sink.rustText, 'a\u200bb');

    const s2 = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: true, scrollbarVisible: true, editActions: false },
    });
    s2.sink.sinkChange(Editor.SINK_PAD + 'one', '', 67, false, false);
    s2.events.length = 0;
    const zws32 = '\u200b'.repeat(32);
    s2.sink.sinkChange(Editor.SINK_PAD + 'one' + zws32 + 'two', '', 67 + 35, false, false);
    assert.deepEqual(s2.events, [['change', 'one' + zws32 + 'two']]);

    // Pasting 32 U+200B + 'two' directly into an empty sink must NOT trigger system undo!
    const s3 = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: true, scrollbarVisible: true, editActions: false },
    });
    s3.sink.sinkChange(Editor.SINK_PAD + zws32 + 'two', '', 64 + 35, false, false);
    assert.deepEqual(s3.events, [['change', zws32 + 'two']]);
    assert.equal(s3.sink.padLen, Editor.SINK_PAD.length);
  }
  // (g) >256-byte text arriving WITH active composition (Call 1) then replacing last char on
  //     commit (Call 2): Call 1 starts composition BEFORE change(old) and defers the >256-byte
  //     reset while composing, so Call 2 hits deleted < k (zero Backspaces) and flushes change('')
  //     strictly AFTER composition('')!
  {
    const { sink, events } = makeSink();
    const old = 'a'.repeat(Editor.SINK_BYTE_LIMIT + 1);
    sink.sinkChange(Editor.SINK_PAD + old, 'zh', 321, false, true);
    assert.deepEqual(events, [
      ['composition', 'zh', 257, 259],
      ['change', old],
    ]);
    assert.equal(sink.rustText, old);

    events.length = 0;
    const replaced = old.slice(0, -1) + '中';
    sink.sinkChange(Editor.SINK_PAD + replaced, '', 320, true, false);
    assert.deepEqual(events, [
      ['change', replaced],
      ['composition', '', 256, 256],
      ['change', ''],
    ]);
    assert.equal(sink.rustText, '');
    assert.equal(sink.text, Editor.SINK_PAD);
  }
  // (h) Cancelling composition without text change after a deferred >256-byte buffer reset
  //     flushes change('') strictly AFTER composition('') and resets sink.text to SINK_PAD.
  {
    const { sink, events } = makeSink();
    const old = 'a'.repeat(Editor.SINK_BYTE_LIMIT + 1);
    sink.sinkChange(Editor.SINK_PAD + old, 'zh', 321, false, true);
    events.length = 0;
    sink.sinkChange(Editor.SINK_PAD + old, '', 321, true, false);
    assert.deepEqual(events, [
      ['composition', '', 257, 257],
      ['change', ''],
    ]);
    assert.equal(sink.rustText, '');
    assert.equal(sink.text, Editor.SINK_PAD);
  }
  // (i) 4-step 256 -> preview('n') -> 257+preview('ni') -> composed replacement in Editor sink:
  //     Step 3 keeps composition active (NO synthetic intermediate composition('')), deferring
  //     the >256-byte reset until Step 4 ends composition and flushes change('') cleanly!
  {
    const { sink, events } = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: true, scrollbarVisible: true, editActions: false },
    });
    const a256 = 'a'.repeat(Editor.SINK_BYTE_LIMIT);
    sink.sinkChange(Editor.SINK_PAD + a256, '', 320, false, false);
    assert.equal(sink.rustText, a256);
    sink.sinkChange(Editor.SINK_PAD + a256, 'n', 320, false, true);
    events.length = 0;
    const a257 = a256 + 'a';
    sink.sinkChange(Editor.SINK_PAD + a257, 'ni', 321, true, true);
    assert.deepEqual(events, [
      ['change', a257],
      ['composition', 'ni', 257, 259],
    ]);
    assert.equal(sink.rustText, a257);
    events.length = 0;
    sink.sinkChange(Editor.SINK_PAD + a256 + '中', '', 320, true, false);
    assert.deepEqual(events, [
      ['change', a256 + '中'],
      ['composition', '', 256, 256],
      ['change', ''],
    ]);
    assert.equal(sink.rustText, '');
    assert.equal(sink.text, Editor.SINK_PAD);
  }
  // (j) Terminal sink (multiline: false): NO 256-byte change('') reset; partial commit while
  //     composition continues emits NO synthetic composition(''); pure prefix deletion AND
  //     inline replacement break composition BEFORE change(kept); clear_input() emits change('').
  {
    const { sink, events } = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: false, desktop: true, scrollbarVisible: false, editActions: false },
    });
    const longCmd = 'x'.repeat(Editor.SINK_BYTE_LIMIT + 44);
    sink.sinkChange(Editor.SINK_PAD + longCmd, '', 64 + longCmd.length, false, false);
    assert.deepEqual(events, [['change', longCmd]]);
    assert.equal(sink.rustText, longCmd);
  }
  {
    const { sink, events } = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: false, desktop: true, scrollbarVisible: false, editActions: false },
    });
    // Partial commit '你' while continuing preview 'hao': NO intermediate composition('')!
    sink.sinkChange(Editor.SINK_PAD + '你', 'hao', 65, true, true);
    assert.deepEqual(events, [
      ['change', '你'],
      ['composition', 'hao', 1, 4],
    ]);
  }
  {
    // Exact nsh-base Terminal SinkText model (src/term/mod.rs:254-318) in BOTH buffered
    // (sendComposing=false) and live (sendComposing=true) modes.
    const replayTerminal = (events, initial, live) => {
      let sent = initial;
      let composing = false;
      let composedFrom = 0;
      let pending = null;
      const out = Array.from(initial);
      const emitBytes = (s) => {
        for (const ch of Array.from(s)) {
          if (ch === '\x7f') out.pop();
          else out.push(ch);
        }
      };
      const common = (a, b) => {
        const ac = Array.from(a);
        const bc = Array.from(b);
        let n = 0;
        while (n < ac.length && n < bc.length && ac[n] === bc[n]) n++;
        return n;
      };
      const commit = (text) => {
        if (text.length < sent.length && sent.startsWith(text)) {
          const erase = Array.from(sent).length - Array.from(text).length;
          emitBytes('\x7f'.repeat(erase));
        } else {
          const n = common(sent, text);
          const added = Array.from(text).slice(n).join('');
          if (added.length > 0) emitBytes(added);
        }
        sent = text;
      };
      const rewrite = (text) => {
        const ac = Array.from(sent);
        const bc = Array.from(text);
        const shared = common(sent, text);
        const keep = Math.max(shared, Math.min(composedFrom, ac.length));
        const erase = ac.length - keep;
        if (erase > 0) emitBytes('\x7f'.repeat(erase));
        const added = bc.slice(keep).join('');
        if (added.length > 0) emitBytes(added);
        sent = text;
      };
      for (const ev of events) {
        if (ev[0] === 'change') {
          if (!composing) commit(ev[1]);
          else if (live) rewrite(ev[1]);
          else pending = ev[1];
        } else if (ev[0] === 'composition') {
          const nextComp = ev[1].length > 0;
          if (nextComp && !composing) {
            composedFrom = Array.from(sent).length;
            pending = null;
          } else if (!nextComp && composing) {
            const held = pending;
            pending = null;
            if (!live && held !== null) commit(held);
          }
          composing = nextComp;
        }
      }
      return out.join('');
    };

    // (j1) 'cat' -> preview 'n' -> 'ca' + preview 'ni' -> commit 'ca': yields 'ca' in BOTH modes!
    {
      const { sink, events } = makeSink({
        settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: false, desktop: true, scrollbarVisible: false, editActions: false },
        text: Editor.SINK_PAD + 'cat',
        rustText: 'cat',
        committedRustText: 'cat',
      });
      sink.change(Editor.SINK_PAD + 'cat', { value: 'n', offset: 67 });
      sink.change(Editor.SINK_PAD + 'ca', { value: 'ni', offset: 66 });
      assert.equal(sink.rustText, 'ca');
      assert.equal(sink.committedRustText, 'cat');
      assert.equal(sink.terminalSentText, 'cat');
      sink.change(Editor.SINK_PAD + 'ca');
      assert.equal(replayTerminal(events, 'cat', false), 'ca');
      assert.equal(replayTerminal(events, 'cat', true), 'ca');
    }
    // (j2) 'cat' -> 'cats' + preview 'n' -> 'ca' + preview 'ni' -> commit 'ca': yields 'ca' in BOTH modes!
    {
      const { sink, events } = makeSink({
        settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: false, desktop: true, scrollbarVisible: false, editActions: false },
        text: Editor.SINK_PAD + 'cat',
        rustText: 'cat',
        committedRustText: 'cat',
      });
      sink.change(Editor.SINK_PAD + 'cats', { value: 'n', offset: 68 });
      sink.change(Editor.SINK_PAD + 'ca', { value: 'ni', offset: 66 });
      sink.change(Editor.SINK_PAD + 'ca');
      assert.equal(replayTerminal(events, 'cat', false), 'ca');
      assert.equal(replayTerminal(events, 'cat', true), 'ca');
    }
    // (j3) 'cat' -> 'car' + preview 'ni' -> commit 'car': yields 'car' in BOTH modes!
    {
      const { sink, events } = makeSink({
        settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: false, desktop: true, scrollbarVisible: false, editActions: false },
        text: Editor.SINK_PAD + 'cat',
        rustText: 'cat',
        committedRustText: 'cat',
      });
      sink.change(Editor.SINK_PAD + 'car', { value: 'ni', offset: 67 });
      sink.change(Editor.SINK_PAD + 'car');
      assert.equal(replayTerminal(events, 'cat', false), 'car');
      assert.equal(replayTerminal(events, 'cat', true), 'car');
    }
    // (j4) ('a','x') -> ('b','y') -> commit 'b': yields 'b' in BOTH modes!
    {
      const { sink, events } = makeSink({
        settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: false, desktop: true, scrollbarVisible: false, editActions: false },
        text: Editor.SINK_PAD + 'a',
        rustText: 'a',
        committedRustText: 'a',
      });
      sink.change(Editor.SINK_PAD + 'a', { value: 'x', offset: 65 });
      sink.change(Editor.SINK_PAD + 'b', { value: 'y', offset: 65 });
      sink.change(Editor.SINK_PAD + 'b');
      assert.equal(replayTerminal(events, 'a', false), 'b');
      assert.equal(replayTerminal(events, 'a', true), 'b');
    }
    // (j5) command({ kind: 'blur' }) reconciles active sink composition BEFORE emitting 'blur':
    //      Terminal ('cat' -> 'car' + preview 'ni' -> blur) yields 'car' in BOTH modes;
    //      Editor ('A👍🏽' -> 'A👍' + preview 'x' -> blur) splits into change('A') -> composition('') -> change('A👍') -> blur!
    {
      const liveEvents = [];
      const { sink } = makeSink({
        settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: false, desktop: true, scrollbarVisible: false, editActions: false, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
        text: Editor.SINK_PAD + 'cat',
        rustText: 'cat',
        committedRustText: 'cat',
        context: {
          isActive: () => true,
          editorEvent: (_id, ev) => {
            liveEvents.push([ev.kind, ev.text, ev.start, ev.end]);
            return { accepted: true, count: liveEvents.length };
          },
        },
      });
      delete sink.emit; // Exercise the REAL EditorEntry.emit + stopEditingAndForceBlur!
      sink.change(Editor.SINK_PAD + 'car', { value: 'ni', offset: 67 });
      sink.command({ kind: 'blur' });
      assert.equal(liveEvents[liveEvents.length - 1][0], 'blur');
      assert.equal(replayTerminal(liveEvents, 'cat', false), 'car');
      assert.equal(replayTerminal(liveEvents, 'cat', true), 'car');
    }
    {
      const liveEvents = [];
      const { sink } = makeSink({
        settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: true, scrollbarVisible: true, editActions: false, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
        text: Editor.SINK_PAD + 'A👍🏽',
        rustText: 'A👍🏽',
        committedRustText: 'A👍🏽',
        context: {
          isActive: () => true,
          editorEvent: (_id, ev) => {
            liveEvents.push([ev.kind, ev.text, ev.start, ev.end]);
            return { accepted: true, count: liveEvents.length };
          },
        },
      });
      delete sink.emit; // Exercise the REAL EditorEntry.emit + stopEditingAndForceBlur!
      sink.change(Editor.SINK_PAD + 'A👍', { value: 'x', offset: 67 });
      liveEvents.length = 0;
      sink.command({ kind: 'blur' });
      assert.deepEqual(liveEvents, [
        ['change', 'A', 0, 0],
        ['composition', '', 3, 3],
        ['change', 'A👍', 0, 0],
        ['blur', '', 0, 0],
      ]);
    }
    // (j6) Finding #1: composition empties local rustText ('cat' -> preview 'p' -> P + preview 'q')
    //      and then commits P63 + 'X' (deleted = 1, k = 0):
    //      - Terminal erases 'cat' via commitTerminalSink('') BEFORE Backspace + 'X' in BOTH modes!
    //      - Mobile RichEditor flushes held '' via composition('') and refills from mobileParaPrefix!
    {
      const { sink, events } = makeSink({
        settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: false, desktop: true, scrollbarVisible: false, editActions: false },
        text: Editor.SINK_PAD + 'cat',
        rustText: 'cat',
        committedRustText: 'cat',
      });
      sink.change(Editor.SINK_PAD + 'cat', { value: 'p', offset: 67 });
      sink.change(Editor.SINK_PAD, { value: 'q', offset: 64 });
      assert.equal(sink.rustText, '');
      assert.equal(sink.committedRustText, 'cat');
      assert.equal(sink.terminalSentText, 'cat');
      sink.change(Editor.SINK_PAD.slice(0, -1) + 'X');
      // replayTerminal handles 'change'/'composition'; track Backspace too (1 extra backspace before 'cat').
      const replayWithKeys = (evs, initial, live) => {
        let sent = initial;
        let composing = false;
        let composedFrom = 0;
        let pending = null;
        const out = Array.from(initial);
        const emitBytes = (s) => {
          for (const ch of Array.from(s)) {
            if (ch === '\x7f') out.pop();
            else out.push(ch);
          }
        };
        const common = (a, b) => {
          const ac = Array.from(a);
          const bc = Array.from(b);
          let n = 0;
          while (n < ac.length && n < bc.length && ac[n] === bc[n]) n++;
          return n;
        };
        const commit = (text) => {
          if (text.length < sent.length && sent.startsWith(text)) {
            emitBytes('\x7f'.repeat(Array.from(sent).length - Array.from(text).length));
          } else {
            const added = Array.from(text).slice(common(sent, text)).join('');
            if (added.length > 0) emitBytes(added);
          }
          sent = text;
        };
        const rewrite = (text) => {
          const ac = Array.from(sent);
          const bc = Array.from(text);
          const keep = Math.max(common(sent, text), Math.min(composedFrom, ac.length));
          if (ac.length > keep) emitBytes('\x7f'.repeat(ac.length - keep));
          const added = bc.slice(keep).join('');
          if (added.length > 0) emitBytes(added);
          sent = text;
        };
        for (const ev of evs) {
          if (ev[0] === 'change') {
            if (!composing) commit(ev[1]);
            else if (live) rewrite(ev[1]);
            else pending = ev[1];
          } else if (ev[0] === 'composition') {
            const nextComp = ev[1].length > 0;
            if (nextComp && !composing) {
              composedFrom = Array.from(sent).length;
              pending = null;
            } else if (!nextComp && composing) {
              const held = pending;
              pending = null;
              if (!live && held !== null) commit(held);
            }
            composing = nextComp;
          } else if (ev[0] === 'key' && ev[1] === 'Backspace' && !composing) {
            emitBytes('\x7f');
          }
        }
        return out.join('');
      };
      assert.equal(replayWithKeys(events, 'cat', false), 'X');
      assert.equal(replayWithKeys(events, 'cat', true), 'X');
      assert.equal(sink.rustText, 'X');
      assert.equal(sink.terminalSentText, 'X');
    }
    {
      const { sink, events } = makeSink({
        settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true },
        text: Editor.SINK_PAD + 'cat',
        rustText: 'cat',
        committedRustText: 'cat',
      });
      sink.change(Editor.SINK_PAD + 'cat', { value: 'p', offset: 67 });
      sink.change(Editor.SINK_PAD, { value: 'q', offset: 64 });
      events.length = 0;
      sink.change(Editor.SINK_PAD.slice(0, -1) + 'X');
      assert.deepEqual(events, [
        ['composition', '', 0, 0],
        ['key', 'Backspace'],
        ['sink-append', 'X'],
      ]);
      assert.equal(sink.rustText, 'X');
    }
    {
      const { sink, events } = makeSink({
        settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true },
        text: Editor.SINK_PAD + 'cat',
        rustText: 'cat',
        committedRustText: 'cat',
        mobileParaPrefix: 'hello',
      });
      sink.change(Editor.SINK_PAD + 'cat', { value: 'p', offset: 67 });
      sink.change(Editor.SINK_PAD, { value: 'q', offset: 64 });
      events.length = 0;
      sink.change(Editor.SINK_PAD.slice(0, -1) + 'X');
      assert.deepEqual(events, [
        ['composition', '', 0, 0],
        ['sink-replace', 'X', 4, 5],
        ['change', 'hellX'],
      ]);
      assert.equal(sink.rustText, 'hellX');
      assert.equal(sink.mobileParaPrefix, '');
    }
  }
  {
    const { sink, events } = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: false, desktop: true, scrollbarVisible: false, editActions: false },
      text: Editor.SINK_PAD + 'cat',
      rustText: 'cat',
      committedRustText: 'cat',
    });
    sink.sinkChange(Editor.SINK_PAD + 'car', '', 67, false, false);
    assert.deepEqual(events, [
      ['change', 'ca'],
      ['change', 'car'],
    ]);
    assert.equal(sink.rustText, 'car');
  }
  {
    const { sink, events } = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: false, desktop: true, scrollbarVisible: false, editActions: false },
      text: Editor.SINK_PAD + 'cat',
      rustText: 'cat',
      committedRustText: 'cat',
    });
    sink.sinkChange(Editor.SINK_PAD + 'car', '', 67, true, false);
    assert.deepEqual(events, [
      ['composition', '', 3, 3],
      ['change', 'ca'],
      ['change', 'car'],
    ]);
    assert.equal(sink.rustText, 'car');
  }
  {
    const { sink, events } = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: false, desktop: true, scrollbarVisible: false, editActions: false },
      text: Editor.SINK_PAD + 'ls -la',
      rustText: 'ls -la',
      committedRustText: 'ls -la',
    });
    sink.command({ kind: 'selection', start: 0, end: 6 });
    sink.command({ kind: 'insert', text: '' });
    assert.deepEqual(events, [['change', '']]);
    assert.equal(sink.rustText, '');
    assert.equal(sink.committedRustText, '');
    assert.equal(sink.text, Editor.SINK_PAD);
  }
  // (k) Round-15 Fix #1: Mobile RichEditor Celia Pinyin IME composition right after emptying/pasting
  //     must NOT emit provisional change(sent) while awaitingMobileRichRefill && committedRustText === '';
  //     on commit or blur, emits composition('', ...) FIRST, then sink-append!
  //     And resetMobileRichForPaste() commits any active preview before resetting.
  {
    const { sink, events } = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true },
      text: Editor.SINK_PAD + 'cat',
      rustText: 'cat',
      committedRustText: 'cat',
    });
    sink.change(Editor.SINK_PAD);
    assert.equal(sink.awaitingMobileRichRefill, true);
    assert.equal(sink.committedRustText, '');
    events.length = 0;

    // Start Pinyin preview 'ni' without committing text yet.
    sink.change(Editor.SINK_PAD, { value: 'ni', offset: 64 });
    assert.deepEqual(events, [['composition', 'ni', 0, 2]]);
    // Partial commit '你' while continuing preview 'h': still NO provisional change('你')!
    sink.change(Editor.SINK_PAD + '你', { value: 'h', offset: 65 });
    assert.deepEqual(events, [
      ['composition', 'ni', 0, 2],
      ['composition', 'h', 1, 2],
    ]);
    assert.equal(sink.rustText, '你');
    assert.equal(sink.committedRustText, '');
    // Final commit '你好': composition('') precedes sink-append('你好').
    sink.change(Editor.SINK_PAD + '你好');
    assert.deepEqual(events, [
      ['composition', 'ni', 0, 2],
      ['composition', 'h', 1, 2],
      ['composition', '', 0, 0],
      ['sink-append', '你好'],
    ]);
    assert.equal(sink.rustText, '你好');
    assert.equal(sink.committedRustText, '你好');
  }
  // (k2) Round-16 Fix #1: if emitEnd()/finishCompositionOnce() synchronously flushes a deferred
  //      controlled refill ('foo') into EditorEntry.update (clearing awaitingMobileRichRefill),
  //      BOTH commit and blur emit change('foo' + pendingAppend) instead of losing pendingAppend!
  {
    const { sink, events } = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
      text: Editor.SINK_PAD + 'cat',
      rustText: 'cat',
      committedRustText: 'cat',
    });
    sink.change(Editor.SINK_PAD);
    sink.change(Editor.SINK_PAD + '你', { value: 'h', offset: 65 });
    events.length = 0;
    const origEmit = sink.emit;
    sink.emit = (...args) => {
      origEmit(...args);
      if (args[0] === 'composition' && args[1] === '') {
        sink.update({ ...sink.settings, text: 'foo', count: sink.count });
      }
    };
    sink.change(Editor.SINK_PAD + '你好');
    assert.deepEqual(events, [
      ['composition', '', 0, 0],
      ['change', 'foo你好'],
    ]);
    assert.equal(sink.rustText, 'foo你好');
    assert.equal(sink.committedRustText, 'foo你好');
    assert.equal(sink.awaitingMobileRichRefill, false);
  }
  {
    const liveEvents = [];
    const { sink } = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
      text: Editor.SINK_PAD + 'cat',
      rustText: 'cat',
      committedRustText: 'cat',
      context: {
        isActive: () => true,
        editorEvent: (_id, ev) => {
          liveEvents.push([ev.kind, ev.text, ev.start, ev.end]);
          if (ev.kind === 'composition' && ev.text === '') {
            sink.update({ ...sink.settings, text: 'foo', count: sink.count });
          }
          return { accepted: true, count: liveEvents.length };
        },
      },
    });
    delete sink.emit;
    sink.change(Editor.SINK_PAD);
    sink.change(Editor.SINK_PAD + '你', { value: 'h', offset: 65 });
    liveEvents.length = 0;
    sink.command({ kind: 'blur' });
    assert.deepEqual(liveEvents, [
      ['composition', '', 1, 1],
      ['change', 'foo你', 0, 0],
      ['blur', '', 0, 0],
    ]);
    assert.equal(sink.rustText, 'foo你');
    assert.equal(sink.committedRustText, 'foo你');
  }
  {
    const liveEvents = [];
    const { sink } = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true, targetId: 1, secure: false, reportPaste: true, hitTest: 3, color: 0, caretColor: 0, count: 0 },
      text: Editor.SINK_PAD + 'cat',
      rustText: 'cat',
      committedRustText: 'cat',
      context: {
        isActive: () => true,
        editorEvent: (_id, ev) => {
          liveEvents.push([ev.kind, ev.text, ev.start, ev.end]);
          return { accepted: true, count: liveEvents.length };
        },
      },
    });
    delete sink.emit;
    sink.change(Editor.SINK_PAD);
    sink.change(Editor.SINK_PAD + '你', { value: 'h', offset: 65 });
    liveEvents.length = 0;
    sink.command({ kind: 'blur' });
    assert.deepEqual(liveEvents, [
      ['composition', '', 1, 1],
      ['sink-append', '你', 0, 0],
      ['blur', '', 0, 0],
    ]);
  }
  {
    const { sink, events } = makeSink({
      settings: { maxLength: 0, keyboard: 'text', editable: true, multiline: true, desktop: false, scrollbarVisible: false, editActions: true },
      text: Editor.SINK_PAD + 'a',
      rustText: 'a',
      committedRustText: 'a',
    });
    sink.change(Editor.SINK_PAD + 'a', { value: 'ni', offset: 65 });
    events.length = 0;
    sink.resetMobileRichForPaste();
    assert.ok(
      events.some((e) => e[0] === 'composition' && e[1] === ''),
      'resetMobileRichForPaste must commit active preview first',
    );
    assert.equal(sink.preview, '');
    assert.equal(sink.rustText, '');
    assert.equal(sink.committedRustText, '');
    assert.equal(sink.awaitingMobileRichRefill, true);
  }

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
  //    preview is a no-op; deleteLeft(0) is a no-op; deleteRight(5000) is untruncated.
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
    [1, 42, 'delete-right', '', 5000],
    [1, 42, 'delete-left', '', 0x7fffffff],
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

  // 5. Re-attaching after native editor blurs, then detaching while attach() is in flight,
  //    releases the newly attached IMF session cleanly once the promise resolves.
  ime.setNativeEditorFocused(false);
  ime.execute(JSON.stringify({
    op: 'attach', token: 5, nodeId: 99, windowId: 700, showKeyboard: true,
    left: 10, top: 20, width: 1, height: 1,
  }));
  assert.equal(attachCalls.length, 3);
  assert.equal(attachCalls[2].showKeyboard, true);
  ime.execute(JSON.stringify({ op: 'detach', abandon: false }));
  assert.equal(detachCalls, 1);
  pendingAttachResolve();
  await Promise.resolve();
  assert.equal(detachCalls, 2);
  assert.equal(listeners.size, 0);

  // 6. Rejected attach(), synchronously throwing attach(), and post-attach listener failure
  //    all clean up state and emit "attach-failed".
  emitted.length = 0;
  ime.execute(JSON.stringify({
    op: 'attach', token: 6, nodeId: 55, windowId: 700, showKeyboard: true,
    left: 0, top: 0, width: 1, height: 1,
  }));
  pendingAttachReject(new Error('imf busy'));
  await Promise.resolve();
  await Promise.resolve();
  assert.equal(listeners.size, 0);
  assert.deepEqual(emitted, [[6, 55, 'attach-failed', '', 0]]);

  emitted.length = 0;
  syncAttachThrow = true;
  ime.execute(JSON.stringify({
    op: 'attach', token: 7, nodeId: 56, windowId: 700, showKeyboard: true,
    left: 0, top: 0, width: 1, height: 1,
  }));
  syncAttachThrow = false;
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
}
