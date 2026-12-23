//! NSH on HarmonyOS with a build-time choice of renderer.
#![cfg(target_env = "ohos")]
#![cfg_attr(
    feature = "gpui",
    allow(
        clippy::missing_const_for_thread_local,
        reason = "OHOS TLS expansion also warns on const initializers"
    )
)]

#[cfg(all(feature = "arkui", feature = "gpui"))]
compile_error!("select one renderer; for GPUI use default-features = false and gpui");
#[cfg(not(any(feature = "arkui", feature = "gpui")))]
compile_error!("select arkui or gpui");

/// Platform identity stays the same across renderer choices.
pub const PLATFORM: &str = "harmonyos";
mod hap;
mod linked;
pub use linked::LinkedApp;

#[cfg(feature = "arkui")]
mod accessibility;
#[cfg(feature = "arkui")]
mod app;
#[cfg(feature = "arkui")]
mod extensions;
#[cfg(feature = "arkui")]
mod input;
#[cfg(feature = "arkui")]
mod interop;
#[cfg(feature = "arkui")]
mod media;
#[cfg(feature = "arkui")]
mod navigation;
#[cfg(feature = "arkui")]
mod render;
#[cfg(feature = "arkui")]
mod scroll;
mod services;
#[cfg(feature = "arkui")]
mod text;
#[path = "media/web_wire.rs"]
mod web_wire;

/// The N-API bindings exposed to `nshm` crates using [`run_on_ui_thread`].
#[cfg(feature = "arkui")]
pub use napi_ohos;

#[cfg(feature = "arkui")]
pub use app::{
    NshCacheOptions, NshCapabilities, NshEnvironment, NshOptions, NshPackage, NshPackageInfo,
    NshReservedRegion, NshScrollHandle, NshSurface, NshTrust, get_capabilities, init_logging,
};
#[cfg(feature = "arkui")]
pub use extensions::{
    AbilityError, AbilityResult, AbilityWantEvent, AbilityWantKind, ExtensionError, UiThread, Want,
    WantObserverGuard, ability, cache_dir, files_dir, launch_want, on_ability_want, prepare_image,
    prepare_image_bytes, run_on_ui_thread,
};
#[cfg(feature = "arkui")]
pub use interop::{
    GpuSurfaceHost, GpuSurfaceOptions, GpuSurfaceProperty, GpuSurfaceRenderer, NshNativeProperty,
    has_gpu_surface, register_gpu_surface, register_gpu_surface_with_options,
    unregister_gpu_surface,
};

#[cfg(feature = "arkui")]
static UI_SETS: std::sync::RwLock<Vec<nsh_core::element::Registry>> =
    std::sync::RwLock::new(Vec::new());

/// Adds the app's Rust UI sets to `nsh/base` for subsequently created surfaces.
/// Call this before loading a module that imports those sets.
#[cfg(feature = "arkui")]
pub fn set_ui_sets(sets: Vec<nsh_core::element::Registry>) {
    *UI_SETS.write().unwrap_or_else(|error| error.into_inner()) = sets;
}

#[cfg(feature = "arkui")]
fn ui_sets() -> Vec<nsh_core::element::Registry> {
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

#[cfg(all(feature = "gpui", not(feature = "arkui")))]
include!("gpui/exports.rs");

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
        #[cfg(feature = "arkui")]
        std::hint::black_box(crate::app::get_capabilities as *const ());
    }
}
