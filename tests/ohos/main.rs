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
