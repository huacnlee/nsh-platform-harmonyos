//! Process logging for HarmonyOS: HiLog output (via `OH_LOG_PrintMsg`),
//! dev-client forwarding under `feature = "dev"`, and optional rolling
//! `app.log` inside `${dataDir}` for standalone non-development apps via
//! [`nsh_engine::logging`].
//!
//! Pure directory resolution, dev target filtering, HiLog sanitization and
//! UTF-8 chunking, panic formatting, and early-error routing live in [`core`]
//! so host tests exercise them directly without OHOS bindings.

mod core;

use std::{
    backtrace::{Backtrace, BacktraceStatus},
    ffi::{CStr, CString, c_char, c_int},
    path::PathBuf,
    sync::{
        Once,
        atomic::{AtomicBool, Ordering},
    },
};

pub(crate) use self::core::app_log_directory;

const HILOG_APP: u32 = 0;
const HILOG_DOMAIN: u32 = 0;
const HILOG_TAG: &CStr = c"nsh";

#[link(name = "hilog_ndk.z")]
unsafe extern "C" {
    /// Available since OpenHarmony API 18 (`MIN_API` is 20). Writes a literal
    /// message string without `printf` format-string interpretation.
    fn OH_LOG_PrintMsg(
        type_: u32,
        level: u32,
        domain: u32,
        tag: *const c_char,
        message: *const c_char,
    ) -> c_int;
}

/// Whether the process logger has been installed (NSH's or an app's own).
static READY: AtomicBool = AtomicBool::new(false);

/// Whether `nsh_engine::logging` installed its own file-logging panic hook
/// (which already captures `Backtrace::capture()` once before chaining here).
static FILE_PANIC_HOOK_ACTIVE: AtomicBool = AtomicBool::new(false);

fn ensure_hilog_options() {
    static OPTIONS: Once = Once::new();
    OPTIONS.call_once(|| {
        ohos_hilog_binding::set_global_options(ohos_hilog_binding::LogOptions {
            domain: HILOG_DOMAIN,
            tag: "nsh",
        });
    });
}

fn hilog_level(level: log::Level) -> u32 {
    match level {
        log::Level::Error => 6,
        log::Level::Warn => 5,
        log::Level::Info => 4,
        log::Level::Debug | log::Level::Trace => 3,
    }
}

fn write_hilog_text(level: log::Level, text: &str) {
    let sanitized = core::sanitize_hilog_text(text);
    let raw_level = hilog_level(level);
    for chunk in core::hilog_chunks(&sanitized, core::MAX_HILOG_BYTES) {
        let Ok(message) = CString::new(chunk) else {
            continue;
        };
        // SAFETY: `HILOG_TAG` and `message` are valid NUL-terminated strings,
        // and `OH_LOG_PrintMsg` treats `message` as literal text.
        unsafe {
            OH_LOG_PrintMsg(
                HILOG_APP,
                raw_level,
                HILOG_DOMAIN,
                HILOG_TAG.as_ptr(),
                message.as_ptr(),
            );
        }
    }
}

fn write_hilog_record(record: &log::Record<'_>) {
    let line = core::format_record(record.target(), *record.args());
    write_hilog_text(record.level(), &line);
}

/// Installs the direct-to-HiLog panic hook once without latching
/// `log::set_logger`.
///
/// Writing straight to `OH_LOG_PrintMsg` avoids re-entering the global `log`
/// facade or taking locks while unwinding. When `nsh_engine::logging` also
/// installs its rolling-file panic hook, this hook skips a second
/// `Backtrace::capture()` and still logs the panic summary to HiLog.
pub(crate) fn install_panic_hook() {
    static PANIC_HOOK: Once = Once::new();
    PANIC_HOOK.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let thread = std::thread::current();
            let captured = if FILE_PANIC_HOOK_ACTIVE.load(Ordering::Acquire) {
                None
            } else {
                let backtrace = Backtrace::capture();
                (backtrace.status() == BacktraceStatus::Captured).then(|| backtrace.to_string())
            };
            let text = core::format_panic_with_backtrace(
                thread.name(),
                info.location(),
                info.payload(),
                captured.as_deref(),
            );
            write_hilog_text(log::Level::Error, &format!("panic: {text}"));
            previous(info);
        }));
    });
}

/// Installs NSH's HarmonyOS logger once, unless the process (for example an
/// app's `#[native_module]`) has already installed its own `log::set_logger`.
///
/// Pass `Some(directory)` only for standalone non-development apps opting into
/// rolling `app.log` inside `${dataDir}`; pass `None` for dev hosts, embedded
/// hosts, and explicit `initLogging()` calls so `process.logFile` stays `null`.
pub(crate) fn install(directory: Option<PathBuf>) {
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| {
        install_panic_hook();
        ensure_hilog_options();
        let has_directory = directory.is_some();
        let rust_log_set = core::has_explicit_rust_log(std::env::var("RUST_LOG").ok().as_deref());
        let mut options = nsh_engine::logging::LogOptions::default();
        // Match desktop release filtering (`Warn`/`Error` + `js` `Info`, or
        // `RUST_LOG`) when writing rolling `app.log`. Without a file (dev
        // builds, embedded hosts, or explicit `initLogging()`), pass `Info`
        // and up by default while `record_allowed` preserves the dev target
        // filter unless `RUST_LOG` is explicitly set.
        options.development = cfg!(feature = "dev") || !has_directory;
        options.directory = directory;
        options.output = Some(Box::new(move |record| {
            if !core::record_allowed(
                cfg!(feature = "dev"),
                rust_log_set,
                record.level(),
                record.target(),
            ) {
                return;
            }
            #[cfg(feature = "dev")]
            crate::app::dev::forward_log(record);
            write_hilog_record(record);
        }));
        let installed = nsh_engine::logging::install(options);
        if installed && has_directory {
            FILE_PANIC_HOOK_ACTIVE.store(true, Ordering::Release);
        }
        READY.store(true, Ordering::Release);
    });
}

/// Logs an NSH error through the global logger once [`install`] has run, or
/// directly to HiLog before then.
pub(crate) fn write_error(target: &str, args: std::fmt::Arguments<'_>) {
    core::emit_error(
        READY.load(Ordering::Acquire),
        target,
        args,
        |target, args| log::error!(target: target, "{args}"),
        |line| write_hilog_text(log::Level::Error, &line),
    );
}

/// Logs an error of NSH's that may occur before the process logger is installed.
macro_rules! early_error {
    ($($arg:tt)+) => {
        $crate::app::logger::write_error(module_path!(), format_args!($($arg)+))
    };
}
pub(crate) use early_error;
