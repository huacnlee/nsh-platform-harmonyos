mod bridge;
pub use bridge::{ShareOutcome, ShareRequest, share};
mod ohos;
mod viewport;
#[path = "../media/web_evaluation.rs"]
mod web_evaluation;
pub use ohos::{OpenHarmonyApp, init_logging, launch, run_app};
mod access;
#[cfg(feature = "gpui-dev")]
mod agent;
mod animation;
mod app;
mod canvas;
mod chrome;
mod decor;
#[cfg(feature = "gpui-dev")]
pub mod dev;
mod events;
mod file_drop;
mod geom;
mod image;
mod input;
mod key_focus;
mod keymap;
mod keys;
mod mount;
mod native;
mod navigation;
mod render;
mod rt;
mod scroll;
mod selectable_view;
mod shader;
mod stats;
mod surface;
#[cfg(feature = "gpui-dev")]
mod synth;
mod system;
mod text;
mod text_input;
mod transition;
mod view;
mod window;

pub use gpui;
pub use nsh_base::{Theme, ThemeError};
pub use nsh_core::{
    desktop::WindowBackend,
    element::{AdaptiveColor, Color, Hsla, Rgba},
    platform::{Appearance, Locale},
};
pub use nsh_engine::{
    App, AppError, AppErrorKind, Bundle, ByteSize, CacheLocation, CacheOptions, CachePolicy,
    Limits, PackageInfo, Root,
};
/// Signed packages: verifying, unpacking and accepting them
/// (`docs/dev/signed-packages.md`), and what this host offers them
/// ([`host_profile`]).
#[cfg(feature = "js")]
pub use nsh_engine::{LoadedPackage, accept_package, load_package, package, verify_package};

#[cfg(feature = "js")]
pub use crate::app::host_profile;
#[cfg(feature = "gpui-dev")]
pub use crate::app::set_root;
pub use crate::{
    app::{
        AppOptions, AppSource, AppView, CloseRequest, WindowDisplay, open_app_window, set_ui_sets,
    },
    chrome::titlebar_options,
    image::AssetBase,
    native::{ComponentContext, ComponentFactory, Components, NativeComponent},
};
