//! Pure, host-testable logging helpers for HarmonyOS: `${dataDir}` rolling
//! log path resolution, `dev` target filtering, HiLog sanitization and UTF-8
//! chunking, panic formatting, and pre-install error routing.

use std::{
    any::Any,
    borrow::Cow,
    panic::Location,
    path::{Path, PathBuf},
};

/// Maximum byte length per HiLog write, leaving headroom under OpenHarmony
/// HiLog's 4096-byte cap for tag/header/NUL framing.
pub(crate) const MAX_HILOG_BYTES: usize = 3500;

/// Resolves the rolling log directory
/// (`<files_dir>/nsh/<app_dir_name(app_id)>/logs`, inside `${dataDir}`) for
/// standalone non-development runs.
///
/// Returns `None` when file logging is not opted in, in `dev` builds (`nsh dev`
/// and `nsh test` keep `process.logFile === null`), or when `files_dir` is
/// empty, relative, or contains an interior NUL byte.
pub(crate) fn app_log_directory(
    enable_log_file: bool,
    development: bool,
    files_dir: &Path,
    app_id: Option<&str>,
) -> Option<PathBuf> {
    if !enable_log_file || development {
        return None;
    }
    let raw = files_dir.as_os_str().as_encoded_bytes();
    if raw.is_empty() || raw.contains(&0) || !files_dir.is_absolute() {
        return None;
    }
    Some(
        files_dir
            .join("nsh")
            .join(nsh_engine::app_dir_name(app_id))
            .join("logs"),
    )
}

/// Whether `RUST_LOG` carries an explicit non-empty filter expression.
pub(crate) fn has_explicit_rust_log(value: Option<&str>) -> bool {
    value.is_some_and(|v| !v.trim().is_empty())
}

/// Whether a record that passed `nsh_engine::logging`'s filter should be
/// emitted on HarmonyOS.
///
/// In `dev` builds without an explicit `RUST_LOG`, third-party crate `INFO`
/// records are suppressed so `ureq`, `rustls`, etc. do not flood the `nsh dev`
/// terminal or HiLog.
pub(crate) fn record_allowed(
    development: bool,
    rust_log_set: bool,
    level: log::Level,
    target: &str,
) -> bool {
    !development
        || rust_log_set
        || target.starts_with("nsh")
        || target == "js"
        || level <= log::Level::Warn
}

/// Formats one log record line for HiLog (`<target>: <message>`).
pub(crate) fn format_record(target: &str, args: std::fmt::Arguments<'_>) -> String {
    format!("{target}: {args}")
}

/// Replaces interior NUL bytes with spaces so `CString` conversion for HiLog
/// never fails or panics.
pub(crate) fn sanitize_hilog_text(text: &str) -> Cow<'_, str> {
    if text.contains('\0') {
        Cow::Owned(text.replace('\0', " "))
    } else {
        Cow::Borrowed(text)
    }
}

/// Iterator yielding UTF-8-safe chunks of at most `max_bytes` bytes (preferring
/// newline boundaries when splitting multi-line output such as backtraces).
pub(crate) struct HilogChunks<'a> {
    remaining: &'a str,
    max_bytes: usize,
}

impl<'a> Iterator for HilogChunks<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<Self::Item> {
        if self.remaining.is_empty() {
            return None;
        }
        if self.remaining.len() <= self.max_bytes {
            let chunk = self.remaining;
            self.remaining = "";
            return Some(chunk);
        }
        let mut end = self.max_bytes.min(self.remaining.len());
        while end > 0 && !self.remaining.is_char_boundary(end) {
            end -= 1;
        }
        if end == 0 {
            // `max_bytes` is smaller than the first UTF-8 scalar; advance by
            // one scalar so iteration always terminates.
            end = self
                .remaining
                .chars()
                .next()
                .map_or(self.remaining.len(), char::len_utf8);
            let (chunk, rest) = self.remaining.split_at(end);
            self.remaining = rest;
            return Some(chunk);
        }
        if let Some(nl) = self.remaining[..end].rfind('\n').filter(|&nl| nl > 0) {
            let chunk = &self.remaining[..nl];
            self.remaining = &self.remaining[nl + 1..];
            return Some(chunk);
        }
        let (chunk, rest) = self.remaining.split_at(end);
        self.remaining = rest;
        Some(chunk)
    }
}

/// Splits `text` into UTF-8-safe chunks bounded by `max_bytes` bytes.
pub(crate) fn hilog_chunks(text: &str, max_bytes: usize) -> HilogChunks<'_> {
    HilogChunks {
        remaining: text,
        max_bytes,
    }
}

/// Formats a panic as Rust's default hook prints it:
/// `thread '<name>' panicked at <file>:<line>:<column>:\n<message>`.
fn format_panic(
    thread: Option<&str>,
    location: Option<&Location<'_>>,
    payload: &(dyn Any + Send),
) -> String {
    let message = payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("Box<dyn Any>");
    let thread = thread.unwrap_or("<unnamed>");
    match location {
        Some(at) => format!(
            "thread '{thread}' panicked at {}:{}:{}:\n{message}",
            at.file(),
            at.line(),
            at.column()
        ),
        None => format!("thread '{thread}' panicked:\n{message}"),
    }
}

/// Formats a panic together with an optional captured backtrace.
pub(crate) fn format_panic_with_backtrace(
    thread: Option<&str>,
    location: Option<&Location<'_>>,
    payload: &(dyn Any + Send),
    backtrace: Option<&str>,
) -> String {
    let mut text = format_panic(thread, location, payload);
    if let Some(bt) = backtrace.filter(|bt| !bt.trim().is_empty()) {
        text.push_str("\nstack backtrace:\n");
        text.push_str(bt);
    }
    text.trim_end().to_owned()
}

/// Routes an early error through `via_logger` once the process logger is
/// installed, or formats `<target>: <args>` and passes it to `direct` before
/// installation.
pub(crate) fn emit_error(
    ready: bool,
    target: &str,
    args: std::fmt::Arguments<'_>,
    via_logger: impl FnOnce(&str, std::fmt::Arguments<'_>),
    direct: impl FnOnce(String),
) {
    if ready {
        via_logger(target, args);
    } else {
        direct(format_record(target, args));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_log_directory_sits_inside_app_data_dir_for_standalone_release() {
        let files_dir = Path::new("/data/storage/el2/base/haps/entry/files");
        assert_eq!(
            app_log_directory(true, false, files_dir, Some("com.example.demo")),
            Some(PathBuf::from(
                "/data/storage/el2/base/haps/entry/files/nsh/com.example.demo/logs"
            ))
        );
        let fallback_name = nsh_engine::app_dir_name(None);
        assert_eq!(
            app_log_directory(true, false, files_dir, None),
            Some(files_dir.join("nsh").join(fallback_name).join("logs"))
        );
    }

    #[test]
    fn app_log_directory_rejects_disabled_dev_empty_relative_and_nul_paths() {
        let valid = Path::new("/data/storage/el2/base/haps/entry/files");
        assert_eq!(
            app_log_directory(false, false, valid, Some("com.example.demo")),
            None
        );
        assert_eq!(
            app_log_directory(true, true, valid, Some("com.example.demo")),
            None
        );
        assert_eq!(
            app_log_directory(true, false, Path::new(""), Some("com.example.demo")),
            None
        );
        assert_eq!(
            app_log_directory(true, false, Path::new("files"), Some("com.example.demo")),
            None
        );
        assert_eq!(
            app_log_directory(true, false, Path::new("./files"), Some("com.example.demo")),
            None
        );
        assert_eq!(
            app_log_directory(
                true,
                false,
                Path::new("/data/bad\0path"),
                Some("com.example.demo")
            ),
            None
        );
    }

    #[test]
    fn dev_target_filter_suppresses_third_party_info_unless_rust_log_is_set() {
        assert!(!has_explicit_rust_log(None));
        assert!(!has_explicit_rust_log(Some("")));
        assert!(!has_explicit_rust_log(Some("   ")));
        assert!(has_explicit_rust_log(Some("info")));
        assert!(has_explicit_rust_log(Some("ureq=debug")));

        // Dev mode without RUST_LOG: allow nsh*, js, and Warn/Error.
        assert!(record_allowed(true, false, log::Level::Info, "nsh"));
        assert!(record_allowed(
            true,
            false,
            log::Level::Info,
            "nsh_platform_harmonyos::app"
        ));
        assert!(record_allowed(true, false, log::Level::Info, "js"));
        assert!(record_allowed(true, false, log::Level::Warn, "ureq::pool"));
        assert!(record_allowed(
            true,
            false,
            log::Level::Error,
            "rustls::conn"
        ));
        assert!(!record_allowed(true, false, log::Level::Info, "ureq::pool"));
        assert!(!record_allowed(
            true,
            false,
            log::Level::Info,
            "rustls::conn"
        ));
        assert!(!record_allowed(
            true,
            false,
            log::Level::Info,
            "tungstenite::protocol"
        ));

        // Dev mode with explicit RUST_LOG: defer filtering to env_filter.
        assert!(record_allowed(true, true, log::Level::Info, "ureq::pool"));
        assert!(record_allowed(
            true,
            true,
            log::Level::Debug,
            "rustls::conn"
        ));

        // Non-dev mode: always passes through what nsh_engine::logging selected.
        assert!(record_allowed(false, false, log::Level::Info, "ureq::pool"));
    }

    #[test]
    fn format_record_includes_target_and_message() {
        let count = 42;
        assert_eq!(
            format_record("nsh::app", format_args!("loaded {count} items")),
            "nsh::app: loaded 42 items"
        );
    }

    #[test]
    fn sanitize_hilog_text_replaces_nul_and_preserves_percent_verbatim() {
        let clean = "https://example.com/a%20b %s %n %{public}s 100%";
        let sanitized = sanitize_hilog_text(clean);
        assert!(matches!(sanitized, Cow::Borrowed(_)));
        assert_eq!(sanitized.as_ref(), clean);

        let with_nul = "hello\0%s\0world";
        let sanitized = sanitize_hilog_text(with_nul);
        assert!(matches!(sanitized, Cow::Owned(_)));
        assert_eq!(sanitized.as_ref(), "hello %s world");
    }

    #[test]
    fn hilog_chunks_respects_utf8_boundaries_and_prefers_newlines() {
        assert!(hilog_chunks("", 16).next().is_none());
        assert_eq!(
            hilog_chunks("line1\nline2", 64).collect::<Vec<_>>(),
            vec!["line1\nline2"]
        );

        // Multi-byte UTF-8 (4-byte emoji + 3-byte CJK) never splits mid-scalar.
        let utf8 = "😀😀😀汉字汉字";
        let chunks: Vec<_> = hilog_chunks(utf8, 10).collect();
        assert!(chunks.iter().all(|chunk| chunk.len() <= 10), "{chunks:?}");
        assert_eq!(chunks.concat(), utf8);

        // Multi-line backtrace splits on newline boundaries.
        let trace = "frame 0: alpha\nframe 1: beta\nframe 2: gamma";
        let chunks: Vec<_> = hilog_chunks(trace, 20).collect();
        assert_eq!(
            chunks,
            vec!["frame 0: alpha", "frame 1: beta", "frame 2: gamma"]
        );

        // Leading single newline hits the `nl > 0` guard and splits at `max_bytes`.
        let leading_nl = "\nabcdef";
        let chunks: Vec<_> = hilog_chunks(leading_nl, 4).collect();
        assert_eq!(chunks, vec!["\nabc", "def"]);
        assert_eq!(chunks.concat(), leading_nl);

        // Consecutive leading newlines split at the second `\n` without empty chunks.
        let double_nl = "\n\nabcdef";
        let chunks: Vec<_> = hilog_chunks(double_nl, 4).collect();
        assert_eq!(chunks, vec!["\n", "abcd", "ef"]);
        assert!(chunks.iter().all(|chunk| !chunk.is_empty()), "{chunks:?}");
        assert!(chunks.iter().all(|chunk| chunk.len() <= 4), "{chunks:?}");

        // Defensive: max_bytes smaller than one 4-byte scalar still terminates.
        let tiny: Vec<_> = hilog_chunks("😀x", 2).collect();
        assert_eq!(tiny, vec!["😀", "x"]);
    }

    #[test]
    fn format_panic_matches_rust_layout_with_and_without_backtrace() {
        let loc = Location::caller();
        let expected_loc = format!("{}:{}:{}", loc.file(), loc.line(), loc.column());
        let str_payload: Box<dyn Any + Send> = Box::new("boom\0%n");
        assert_eq!(
            format_panic_with_backtrace(Some("nsh-engine"), Some(loc), str_payload.as_ref(), None),
            format!("thread 'nsh-engine' panicked at {expected_loc}:\nboom\0%n")
        );

        let owned_payload: Box<dyn Any + Send> = Box::new(String::from("no surface"));
        assert_eq!(
            format_panic_with_backtrace(
                None,
                None,
                owned_payload.as_ref(),
                Some("   0: foo\n   1: bar\n"),
            ),
            "thread '<unnamed>' panicked:\nno surface\nstack backtrace:\n   0: foo\n   1: bar"
        );

        let other_payload: Box<dyn Any + Send> = Box::new(123_u32);
        assert_eq!(
            format_panic_with_backtrace(Some("main"), None, other_payload.as_ref(), Some("   ")),
            "thread 'main' panicked:\nBox<dyn Any>"
        );
    }

    #[test]
    fn emit_error_routes_purely_based_on_ready_flag() {
        let mut logged = Vec::new();
        let mut direct = Vec::new();
        emit_error(
            false,
            "nsh::boot",
            format_args!("early failure"),
            |target, args| logged.push(format!("{target}: {args}")),
            |line| direct.push(line),
        );
        assert!(logged.is_empty());
        assert_eq!(direct, ["nsh::boot: early failure"]);

        emit_error(
            true,
            "nsh::boot",
            format_args!("late failure"),
            |target, args| logged.push(format!("{target}: {args}")),
            |line| direct.push(line),
        );
        assert_eq!(logged, ["nsh::boot: late failure"]);
        assert_eq!(direct, ["nsh::boot: early failure"]);
    }
}
