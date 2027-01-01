//! Restricted video loads check each redirect before requesting its target.

use std::{collections::HashMap, time::Duration};

use cookie_store::CookieStore;
use url::Url;

use crate::services::net::SystemProxy;

pub(super) fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .build()
        .into()
}

pub(super) fn fetch(
    agent: &ureq::Agent,
    access: &nsh_engine::Access,
    source: &str,
    proxy: &SystemProxy,
    is_live: impl Fn() -> bool,
) -> Result<(String, ureq::http::Response<ureq::Body>), String> {
    let mut url = source.to_owned();
    // Keep cookies local to this load and the origin that set them.
    let mut cookies = HashMap::<_, CookieStore>::new();
    for hop in 0..=20 {
        if !is_live() {
            return Err("video load was cancelled".into());
        }
        let at = Url::parse(&url).map_err(|e| e.to_string())?;
        let jar = cookies.entry(at.origin()).or_default();
        let header = jar
            .get_request_values(&at)
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join("; ");
        let mut request = agent.get(&url);
        if !header.is_empty() {
            request = request.header("Cookie", header);
        }
        let response = request
            .config()
            .proxy(proxy.for_url(&url))
            .build()
            .call()
            .map_err(|e| e.to_string())?;
        let status = response.status();
        if status.is_success() {
            return Ok((url, response));
        }
        if !matches!(status.as_u16(), 301 | 302 | 303 | 307 | 308) {
            return Err(format!("video HTTP status {}", status.as_u16()));
        }
        if hop == 20 {
            break;
        }
        let location = response
            .headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
            .ok_or("video redirect without a Location")?;
        url = access.media_redirect(&url, location)?;
        for value in response.headers().get_all("set-cookie") {
            if let Ok(raw) = value.to_str() {
                let _ = jar.parse(raw, &at);
            }
        }
    }
    Err("too many video redirects".into())
}

pub(super) fn is_playlist(url: &str, content_type: Option<&str>) -> bool {
    let path = url.split(['?', '#']).next().unwrap().to_ascii_lowercase();
    let mime = content_type
        .unwrap_or_default()
        .split(';')
        .next()
        .unwrap()
        .trim();
    path.ends_with(".m3u8")
        || path.ends_with(".m3u")
        || mime.eq_ignore_ascii_case("application/vnd.apple.mpegurl")
        || mime.eq_ignore_ascii_case("application/x-mpegurl")
        || mime.eq_ignore_ascii_case("audio/mpegurl")
        || mime.eq_ignore_ascii_case("audio/x-mpegurl")
}
