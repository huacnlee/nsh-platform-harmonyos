//! Pure WebView security, origin, CORS, script-bridge, and navigation policy
//! helpers shared between `webview.rs` and host unit tests.

use nsh_core::web_resource::{AppPage, WebUrlScheme, reader_origin};
use nsh_engine::Access;

/// Returns whether `url` uses the `javascript:` scheme (trimmed of leading
/// ASCII whitespace/controls, ignoring ASCII tab/CR/LF inside the scheme,
/// case-insensitive) (`#8758`).
pub(crate) fn is_script_address(url: &str) -> bool {
    let trimmed = url.trim_start_matches(|c: char| c.is_ascii_control() || c.is_ascii_whitespace());
    let mut scheme = String::with_capacity(11);
    for byte in trimmed.bytes() {
        if matches!(byte, b'\t' | b'\r' | b'\n') {
            continue;
        }
        if byte == b':' {
            return scheme.eq_ignore_ascii_case("javascript");
        }
        if scheme.len() >= 10 {
            return false;
        }
        scheme.push(byte as char);
    }
    false
}

/// Generates a 128-bit CSPRNG lowercase hex token for a WebView route's native
/// JS bridge (`#8307`).
pub(crate) fn new_bridge_token() -> Result<String, getrandom::Error> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes)?;
    let mut out = String::with_capacity(32);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    Ok(out)
}

/// Builds the top-frame-only document-start script that seals `window.__nshNative`
/// behind `bridge_token`, deletes `window.__nshNative`, and wraps any
/// `injectedJavaScriptBeforeContentLoaded` in `window === window.top` (`#8307`, `#7451`).
pub(crate) fn build_document_start_script(
    bridge_token: &str,
    injected_before: Option<&str>,
) -> String {
    let bridge = format!(
        "if(window===window.top&&!('__nshBridged' in window)){{\
         Object.defineProperty(window,'__nshBridged',{{value:null}});\
         (()=>{{const bridge=window.__nshNative;delete window.__nshNative;if(!bridge)return;\
         const apply=Reflect.apply,send=bridge.postMessage,evalDone=bridge.evalResult,text=String,token='{bridge_token}';\
         window.nsh={{postMessage(d){{apply(send,bridge,[token,text(d)]);}}}};\
         Object.defineProperty(window,'__nshEvalDone',{{value:(k,e)=>apply(evalDone,bridge,[token,text(k),text(e)])}});\
         }})();}}"
    );
    match injected_before {
        Some(script) if !script.is_empty() => {
            format!("{bridge}\nif(window===window.top){{\n{script}\n}}")
        }
        _ => bridge,
    }
}

/// Returns the normalized `http(s)://host[:non_default_port]` site of `url`,
/// or `None` for non-HTTP(S) URLs (`#8334`).
pub(crate) fn site_of(url: &str) -> Option<String> {
    let origin = origin_of(url)?;
    if origin.starts_with("http://") || origin.starts_with("https://") {
        Some(origin)
    } else {
        None
    }
}

/// Returns the normalized `scheme://host[:port]` origin of `url`, or `None` for
/// opaque/schemeless URLs (`about:blank`, `data:`, empty) (`#8307`).
pub(crate) fn origin_of(url: &str) -> Option<String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return None;
    }
    let origin = reader_origin(trimmed);
    if origin == "null" || origin.ends_with("://") {
        None
    } else {
        Some(origin)
    }
}

/// Returns the `Access-Control-Allow-Origin` header value for a custom-scheme or
/// `nsh-asset://` subresource requested by `current_page_url`, or `None` when
/// the current page URL is empty/unknown (`#8456`).
pub(crate) fn cors_origin_for_page(current_page_url: &str) -> Option<String> {
    let trimmed = current_page_url.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(reader_origin(trimmed))
}

/// Whether `origin` is permitted to capture camera/microphone media inside a
/// WebView showing `current_page_url` (`#8307`).
pub(crate) fn may_capture_origin(
    access: &Access,
    origin: Option<&str>,
    current_page_url: &str,
    app_page: &AppPage,
    allow_origin: Option<&nsh_core::access::WebOrigin>,
    allow_navigation: Option<&nsh_core::access::WebHosts>,
) -> bool {
    let Some(origin) = origin.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    if is_script_address(origin) {
        return false;
    }
    if access.allows_webview_in(origin, allow_origin, allow_navigation) {
        return true;
    }
    if app_page.allows(Some(access), origin) {
        return true;
    }
    if origin.starts_with("nsh-asset://")
        && current_page_url.starts_with("nsh-asset://")
        && access.allows_webviews()
    {
        return true;
    }
    if let (Some(req_origin), Some(page_origin)) = (origin_of(origin), origin_of(current_page_url))
        && req_origin == page_origin
    {
        let is_http = req_origin.starts_with("http://") || req_origin.starts_with("https://");
        return !is_http || access.allows_webview_in(origin, allow_origin, None);
    }
    false
}

/// Whether top-level navigation to `url` is allowed for this WebView
/// (`#8758`, `#7556`).
pub(crate) fn allows_navigation(
    access: &Access,
    url: &str,
    app_page: &AppPage,
    allow_origin: Option<&nsh_core::access::WebOrigin>,
    allow_navigation: Option<&nsh_core::access::WebHosts>,
) -> bool {
    if is_script_address(url) {
        return false;
    }
    // ArkWeb represents loadData's already-authorized inline HTML as a data
    // URL in onLoadIntercept. It is not an additional network capability.
    if app_page.allows(Some(access), url) {
        return true;
    }
    (access.allows_webviews()
        && (url.is_empty()
            || url == "about:blank"
            || url == "about:srcdoc"
            || url.starts_with("data:text/html;")
            || url.starts_with("nsh-asset://app/")))
        || access.allows_webview_in(url, allow_origin, allow_navigation)
}

/// Whether the app itself may load `url` via `src` or `Command::Load`
/// (before `AppPage` updates to the opened scheme) (`#8758`, `#7556`).
pub(crate) fn allows_app_load(
    access: &Access,
    url: &str,
    schemes: &[WebUrlScheme],
    allow_origin: Option<&nsh_core::access::WebOrigin>,
    allow_navigation: Option<&nsh_core::access::WebHosts>,
) -> bool {
    if is_script_address(url) || !access.allows_webviews() {
        return false;
    }
    url.starts_with("asset:/")
        || nsh_core::web_resource::served_scheme(url, schemes).is_some()
        || access.allows_webview_in(url, allow_origin, allow_navigation)
}
