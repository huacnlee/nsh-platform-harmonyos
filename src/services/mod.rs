#[cfg(feature = "arkui")]
pub(crate) mod assets;
#[cfg(feature = "arkui")]
pub(crate) mod audio;
#[cfg_attr(not(feature = "clipboard"), path = "clipboard_stub.rs")]
#[cfg(feature = "arkui")]
pub(crate) mod clipboard;
#[cfg(feature = "arkui")]
pub(crate) mod desktop;
#[cfg(feature = "arkui")]
pub(crate) mod dialogs;
pub(crate) mod executor;
#[cfg(all(feature = "gpui", not(feature = "arkui")))]
#[path = "desktop/menu_wire.rs"]
pub(crate) mod menu_wire;
pub(crate) mod net;
#[cfg(feature = "arkui")]
pub(crate) mod network_monitor;
pub(crate) mod speech;
#[cfg(feature = "arkui")]
pub(crate) mod system;
#[path = "desktop/tray_icon.rs"]
pub(crate) mod tray_icon;
