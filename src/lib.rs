//! NSH on HarmonyOS and OpenHarmony: ArkUI native views, one engine per
//! `NshSurface`, in a standard UIAbility host. A platform built outside NSH
//! on its extension points (NSH's `docs/dev/platforms.md`): apps see it as
//! `platform.name === "harmonyos"` on `platform.os === "android"`.
//! Each rendering surface owns one engine and ArkUI tree.
//!
//! The engine lays out text off the UI thread and transfers owned native drawing
//! commands with selection geometry. Native views
//! consume one mount batch per wake, with no per-node ArkTS calls.
#![cfg(target_env = "ohos")]

mod accessibility;
mod app;
mod extensions;
mod input;
mod interop;
mod linked;
mod media;
mod navigation;
mod render;
mod scroll;
mod services;
mod text;

/// The platform's name: `Environment::platform`, `platform.name` in apps
/// and `--target` on the command line.
pub const PLATFORM: &str = "harmonyos";

/// The N-API bindings exposed to `nshm` crates using [`run_on_ui_thread`].
pub use napi_ohos;

pub use app::{
    NshCacheOptions, NshCapabilities, NshEnvironment, NshOptions, NshPackage, NshPackageInfo,
    NshReservedRegion, NshScrollHandle, NshSurface, NshTrust, get_capabilities, init_logging,
};
pub use extensions::{
    AbilityError, AbilityResult, AbilityWantEvent, AbilityWantKind, ExtensionError, UiThread, Want,
    WantObserverGuard, ability, cache_dir, files_dir, launch_want, on_ability_want, prepare_image,
    prepare_image_bytes, run_on_ui_thread,
};
pub use interop::{
    GpuSurfaceHost, GpuSurfaceOptions, GpuSurfaceProperty, GpuSurfaceRenderer, NshNativeProperty,
    has_gpu_surface, register_gpu_surface, register_gpu_surface_with_options,
    unregister_gpu_surface,
};
pub use linked::LinkedApp;

static UI_SETS: std::sync::RwLock<Vec<nsh_core::element::Registry>> =
    std::sync::RwLock::new(Vec::new());

/// Cached result of the first `crate::linked::ui_sets()` call when invoked
/// before the first engine starts (for example during `host_profile` checks or
/// dev-server registration), consumed by the first engine so app
/// `#[native_module]` registration does not run twice on startup.
#[cfg(any(feature = "js", feature = "dev"))]
static FIRST_LINKED_SETS: std::sync::Mutex<Option<Vec<nsh_core::element::Registry>>> =
    std::sync::Mutex::new(None);

/// Adds the app's Rust UI sets to `nsh/base` for subsequently created surfaces.
/// Call this before loading a module that imports those sets.
pub fn set_ui_sets(sets: Vec<nsh_core::element::Registry>) {
    *UI_SETS.write().unwrap_or_else(|error| error.into_inner()) = sets;
}

fn ui_sets() -> Vec<nsh_core::element::Registry> {
    #[cfg(any(feature = "js", feature = "dev"))]
    let mut sets = FIRST_LINKED_SETS
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .take()
        .unwrap_or_else(crate::linked::ui_sets);
    #[cfg(not(any(feature = "js", feature = "dev")))]
    let mut sets = crate::linked::ui_sets();
    sets.extend(
        UI_SETS
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .iter()
            .cloned(),
    );
    sets
}

/// Inspects the app's UI sets before an engine starts, caching the linked sets
/// for the first [`ui_sets`] call so `#[native_module]` registration runs once.
#[cfg(any(feature = "js", feature = "dev"))]
fn peek_ui_sets() -> Vec<nsh_core::element::Registry> {
    let mut sets = {
        let cached = FIRST_LINKED_SETS
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(existing) = cached.as_ref() {
            existing.clone()
        } else {
            // Drop the lock while running user `#[native_module]` code to
            // avoid deadlocks on re-entrant calls.
            drop(cached);
            let built = crate::linked::ui_sets();
            let mut cached = FIRST_LINKED_SETS
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if let Some(existing) = cached.as_ref() {
                existing.clone()
            } else {
                *cached = Some(built.clone());
                built
            }
        }
    };
    sets.extend(
        UI_SETS
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .iter()
            .cloned(),
    );
    sets
}

#[doc(hidden)]
pub mod __private {
    pub use nsh_base::parts;

    /// `nsh/base`'s full UI set, for a TSX app's runner.
    pub fn nsh_base_registry() -> nsh_core::element::Registry {
        nsh_base::registry()
    }

    /// Selected parts of `nsh/base`, for a pruned TSX runner.
    pub fn nsh_base_registry_of(parts: &[nsh_base::parts::Part]) -> nsh_core::element::Registry {
        nsh_base::registry_of(parts.iter().copied())
    }

    /// `nsh/base`'s core part followed by a Rust app's own crate UI sets, so
    /// unused `nsh/base` components are dead-stripped by LTO.
    pub fn rust_ui_sets(
        app_sets: fn() -> Vec<nsh_core::element::Registry>,
    ) -> Vec<nsh_core::element::Registry> {
        let mut sets = vec![nsh_base::registry_of([
            nsh_base::parts::core as nsh_base::parts::Part
        ])];
        sets.extend(app_sets());
        sets
    }

    /// Referenced by the runner so the linker keeps this library's objects
    /// and their N-API registrations.
    #[inline(never)]
    pub fn link() {
        std::hint::black_box(crate::app::get_capabilities as *const ());
    }
}
