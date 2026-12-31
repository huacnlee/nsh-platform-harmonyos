//! Single-request loopback HTTP relay and HLS redirect resolver for restricted
//! `AudioPlayer` playback (#8991).
//!
//! When an app restricts outbound network hosts (`restricts_hosts(access)`),
//! `AVPlayer` cannot follow HTTP redirects directly because native media stacks
//! bypass Rust capability checks. Instead of issuing a pre-flight request that
//! would double-fetch single-use audio URLs, non-HLS sounds and live streams
//! open immediately through a per-player localhost relay that checks every
//! `301|302|303|307|308` hop via `access.media_redirect` on `AVPlayer`'s own
//! single request.

use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

use crate::services::net::SystemProxy;

const MAX_REDIRECTS: usize = 20;
const MAX_REQUEST_HEADER_BYTES: usize = 16 * 1024;
const MAX_ACTIVE_CONNECTIONS: usize = 16;
const STREAM_CHUNK_BYTES: usize = 16 * 1024;

/// Returns whether `url` has an explicit HLS playlist file extension (`.m3u8`
/// or `.m3u`). Non-`.m3u8` URLs serving HLS playlists are handled via
/// `is_hls_content_type` on the response.
pub(crate) fn is_hls_playlist_url(url: &str) -> bool {
    let without_fragment = url.split('#').next().unwrap_or(url);
    let path = without_fragment
        .split('?')
        .next()
        .unwrap_or(without_fragment);
    let lower_path = path.to_ascii_lowercase();
    lower_path.ends_with(".m3u8") || lower_path.ends_with(".m3u")
}

/// Returns whether an HTTP `Content-Type` header identifies an HLS playlist.
pub(crate) fn is_hls_content_type(content_type: Option<&str>) -> bool {
    let Some(ct) = content_type else {
        return false;
    };
    let mime = ct.split(';').next().unwrap_or(ct).trim();
    mime.eq_ignore_ascii_case("application/vnd.apple.mpegurl")
        || mime.eq_ignore_ascii_case("application/x-mpegurl")
        || mime.eq_ignore_ascii_case("audio/mpegurl")
        || mime.eq_ignore_ascii_case("audio/x-mpegurl")
}

fn build_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .build()
        .into()
}

/// Resolves initial redirect hops of an HLS playlist URL on a cancellable
/// background thread so `AVPlayer` can open the final granted playlist URL and
/// resolve relative segment paths against it.
pub(crate) fn resolve_hls_playlist_url(
    access: &nsh_engine::Access,
    source: &str,
    proxy: &SystemProxy,
    cancelled: &AtomicBool,
) -> Result<String, String> {
    if cancelled.load(Ordering::Acquire) {
        return Err("audio load was cancelled".into());
    }
    let agent = build_agent();
    let mut current_url = source.to_owned();
    let mut use_range = true;
    let mut hop = 0usize;
    while hop <= MAX_REDIRECTS {
        if cancelled.load(Ordering::Acquire) {
            return Err("audio load was cancelled".into());
        }
        let mut req = agent.get(&current_url);
        if use_range {
            req = req.header("Range", "bytes=0-0");
        }
        let response = req
            .config()
            .proxy(proxy.for_url(&current_url))
            .build()
            .call()
            .map_err(|e| e.to_string())?;
        let status = response.status().as_u16();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            if hop == MAX_REDIRECTS {
                return Err("too many audio redirects".into());
            }
            let location = response
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| "audio redirect without a Location".to_owned())?;
            current_url = access
                .media_redirect(&current_url, location)
                .map_err(|_| "audio redirect is not granted by capabilities".to_owned())?;
            hop += 1;
            continue;
        }
        if use_range && matches!(status, 400 | 405 | 416 | 501) {
            use_range = false;
            continue;
        }
        if !(200..300).contains(&status) {
            return Err(format!("audio HTTP status {status}"));
        }
        return Ok(current_url);
    }
    Err("no audio response".into())
}

/// Per-player loopback HTTP relay that checks every redirect hop against
/// `access.media_redirect` on `AVPlayer`'s own request without requesting the
/// remote sound twice.
pub(crate) struct RestrictedAudioRelay {
    url: String,
    addr: SocketAddr,
    cancelled: Arc<AtomicBool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RelayCookie {
    pub(crate) name: String,
    pub(crate) value: String,
    pub(crate) secure_only: bool,
}

#[derive(Clone, Debug)]
struct ResolvedTarget {
    url: String,
    cookie_host: Option<String>,
    cookies: Vec<RelayCookie>,
}

type RedirectErrorCallback = Arc<dyn Fn(String) + Send + Sync>;

impl RestrictedAudioRelay {
    pub(crate) fn start(
        source: String,
        access: Arc<nsh_engine::Access>,
        proxy: SystemProxy,
        on_redirect_error: Box<dyn Fn(String) + Send + Sync>,
    ) -> Result<Self, String> {
        let mut token_bytes = [0u8; 16];
        getrandom::fill(&mut token_bytes)
            .map_err(|_| "CSPRNG unavailable for audio relay token".to_owned())?;
        let mut token = String::with_capacity(32);
        for b in token_bytes {
            use std::fmt::Write as _;
            let _ = write!(&mut token, "{b:02x}");
        }
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .map_err(|e| format!("failed to bind audio relay: {e}"))?;
        let addr = listener
            .local_addr()
            .map_err(|e| format!("failed to read audio relay address: {e}"))?;
        let url = format!("http://127.0.0.1:{}/{token}/audio", addr.port());
        let expected_prefix = Arc::<str>::from(format!("/{token}/"));
        let cancelled = Arc::new(AtomicBool::new(false));
        let resolved_target = Arc::new(Mutex::new(None::<ResolvedTarget>));
        let reported_error = Arc::new(AtomicBool::new(false));
        let active_conns = Arc::new(AtomicUsize::new(0));
        let callback: RedirectErrorCallback = Arc::from(on_redirect_error);

        let loop_cancel = Arc::clone(&cancelled);
        std::thread::Builder::new()
            .name("nsh-audio-relay".into())
            .spawn(move || {
                for incoming in listener.incoming() {
                    if loop_cancel.load(Ordering::Acquire) {
                        break;
                    }
                    let Ok(stream) = incoming else {
                        if loop_cancel.load(Ordering::Acquire) {
                            break;
                        }
                        continue;
                    };
                    if loop_cancel.load(Ordering::Acquire) {
                        break;
                    }
                    let prev = active_conns.fetch_add(1, Ordering::AcqRel);
                    if prev >= MAX_ACTIVE_CONNECTIONS {
                        active_conns.fetch_sub(1, Ordering::AcqRel);
                        let mut stream = stream;
                        let _ = write_simple_response(&mut stream, 503, "Service Unavailable");
                        continue;
                    }
                    let conn_source = source.clone();
                    let conn_access = Arc::clone(&access);
                    let conn_proxy = proxy.clone();
                    let conn_prefix = Arc::clone(&expected_prefix);
                    let conn_cancel = Arc::clone(&loop_cancel);
                    let conn_resolved = Arc::clone(&resolved_target);
                    let conn_reported = Arc::clone(&reported_error);
                    let conn_callback = Arc::clone(&callback);
                    let conn_counter = Arc::clone(&active_conns);
                    let spawned = std::thread::Builder::new()
                        .name("nsh-audio-conn".into())
                        .spawn(move || {
                            handle_connection(
                                stream,
                                &conn_source,
                                &conn_access,
                                &conn_proxy,
                                &conn_prefix,
                                &conn_cancel,
                                &conn_resolved,
                                &conn_reported,
                                &conn_callback,
                            );
                            conn_counter.fetch_sub(1, Ordering::AcqRel);
                        });
                    if spawned.is_err() {
                        active_conns.fetch_sub(1, Ordering::AcqRel);
                    }
                }
            })
            .map_err(|e| format!("failed to spawn audio relay thread: {e}"))?;

        Ok(Self {
            url,
            addr,
            cancelled,
        })
    }

    pub(crate) fn url(&self) -> &str {
        &self.url
    }

    pub(crate) fn cancel(&self) {
        if !self.cancelled.swap(true, Ordering::AcqRel) {
            let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(50));
        }
    }
}

impl Drop for RestrictedAudioRelay {
    fn drop(&mut self) {
        self.cancel();
    }
}

struct ClientRequest {
    is_head: bool,
    target: String,
    forwarded_headers: Vec<(String, String)>,
}

fn constant_time_prefix(target: &str, prefix: &str) -> bool {
    let t = target.as_bytes();
    let p = prefix.as_bytes();
    if t.len() < p.len() {
        return false;
    }
    let mut diff = 0u8;
    for i in 0..p.len() {
        diff |= t[i] ^ p[i];
    }
    diff == 0
}

fn read_client_request(stream: &mut TcpStream) -> io::Result<Option<ClientRequest>> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    let header_end = loop {
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            return Ok(None);
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        if buf.len() > MAX_REQUEST_HEADER_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "request headers too large",
            ));
        }
    };
    let head = std::str::from_utf8(&buf[..header_end])
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "non-UTF-8 request headers"))?;
    let mut lines = head.split("\r\n");
    let Some(request_line) = lines.next() else {
        return Ok(None);
    };
    let mut parts = request_line.split_whitespace();
    let (Some(method), Some(target), Some(_version)) = (parts.next(), parts.next(), parts.next())
    else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "malformed request line",
        ));
    };
    let is_head = if method == "GET" {
        false
    } else if method == "HEAD" {
        true
    } else {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "unsupported HTTP method",
        ));
    };
    let mut forwarded_headers = Vec::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            let trimmed_name = name.trim();
            let trimmed_value = value.trim();
            if trimmed_name.eq_ignore_ascii_case("range")
                || trimmed_name.eq_ignore_ascii_case("if-range")
                || trimmed_name.eq_ignore_ascii_case("icy-metadata")
                || trimmed_name.eq_ignore_ascii_case("accept")
            {
                forwarded_headers.push((trimmed_name.to_owned(), trimmed_value.to_owned()));
            }
        }
    }
    Ok(Some(ClientRequest {
        is_head,
        target: target.to_owned(),
        forwarded_headers,
    }))
}

fn host_of(url: &str) -> Option<String> {
    nsh_core::access::parse_url(url).map(|p| p.host.to_ascii_lowercase())
}

pub(crate) fn parse_set_cookie(current_url: &str, raw: &str) -> Option<RelayCookie> {
    let mut parts = raw.split(';');
    let pair = parts.next()?.trim();
    let (name, val) = pair.split_once('=')?;
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let secure_only = current_url.starts_with("https://")
        || parts.any(|attr| attr.trim().eq_ignore_ascii_case("secure"));
    Some(RelayCookie {
        name: name.to_owned(),
        value: val.trim().to_owned(),
        secure_only,
    })
}

pub(crate) fn format_cookie_header(
    current_url: &str,
    cookie_host: Option<&str>,
    cookies: &[RelayCookie],
) -> Option<String> {
    if cookies.is_empty() {
        return None;
    }
    let target_host = host_of(current_url)?;
    if cookie_host != Some(target_host.as_str()) {
        return None;
    }
    let is_https = current_url.starts_with("https://");
    let pairs: Vec<String> = cookies
        .iter()
        .filter(|c| !c.secure_only || is_https)
        .map(|c| format!("{}={}", c.name, c.value))
        .collect();
    (!pairs.is_empty()).then(|| pairs.join("; "))
}

fn collect_same_host_cookies(
    current_url: &str,
    headers: &ureq::http::HeaderMap,
    cookies: &mut Vec<RelayCookie>,
) {
    for value in headers.get_all("set-cookie") {
        let Ok(raw) = value.to_str() else {
            continue;
        };
        let Some(cookie) = parse_set_cookie(current_url, raw) else {
            continue;
        };
        if let Some(existing) = cookies.iter_mut().find(|c| c.name == cookie.name) {
            *existing = cookie;
        } else {
            cookies.push(cookie);
        }
    }
}

fn report_redirect_error_once(
    reported: &AtomicBool,
    callback: &RedirectErrorCallback,
    message: String,
) {
    if !reported.swap(true, Ordering::AcqRel) {
        callback(message);
    }
}

fn status_reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        206 => "Partial Content",
        302 => "Found",
        304 => "Not Modified",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        416 => "Range Not Satisfiable",
        500 => "Internal Server Error",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        _ => "Response",
    }
}

fn write_simple_response(stream: &mut TcpStream, status: u16, reason: &str) -> io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status} {reason}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )?;
    stream.flush()
}

fn should_forward_response_header(name: &str) -> bool {
    name.eq_ignore_ascii_case("content-type")
        || name.eq_ignore_ascii_case("content-length")
        || name.eq_ignore_ascii_case("content-range")
        || name.eq_ignore_ascii_case("accept-ranges")
        || name.eq_ignore_ascii_case("etag")
        || name.eq_ignore_ascii_case("last-modified")
        || name.eq_ignore_ascii_case("cache-control")
        || name
            .get(..4)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("icy-"))
}

#[allow(clippy::too_many_arguments)]
fn handle_connection(
    mut stream: TcpStream,
    source: &str,
    access: &nsh_engine::Access,
    proxy: &SystemProxy,
    expected_prefix: &str,
    cancelled: &AtomicBool,
    resolved_target: &Mutex<Option<ResolvedTarget>>,
    reported_error: &AtomicBool,
    on_redirect_error: &RedirectErrorCallback,
) {
    let request = match read_client_request(&mut stream) {
        Ok(Some(req)) => req,
        Ok(None) => return,
        Err(err) if err.kind() == io::ErrorKind::Unsupported => {
            let _ = write_simple_response(&mut stream, 405, "Method Not Allowed");
            return;
        }
        Err(_) => {
            let _ = write_simple_response(&mut stream, 400, "Bad Request");
            return;
        }
    };
    if !constant_time_prefix(&request.target, expected_prefix) {
        let _ = write_simple_response(&mut stream, 403, "Forbidden");
        return;
    }

    let agent = build_agent();
    let (mut current_url, mut cookie_host, mut cookies) = match resolved_target
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
    {
        Some(target) => (target.url, target.cookie_host, target.cookies),
        None => (source.to_owned(), host_of(source), Vec::new()),
    };

    for hop in 0..=MAX_REDIRECTS {
        if cancelled.load(Ordering::Acquire) {
            return;
        }
        let cookie_header = format_cookie_header(&current_url, cookie_host.as_deref(), &cookies);
        let response = if request.is_head {
            let mut req = agent.head(&current_url);
            for (name, value) in &request.forwarded_headers {
                req = req.header(name.as_str(), value.as_str());
            }
            if let Some(header) = cookie_header.as_deref() {
                req = req.header("Cookie", header);
            }
            req.config()
                .proxy(proxy.for_url(&current_url))
                .build()
                .call()
        } else {
            let mut req = agent.get(&current_url);
            for (name, value) in &request.forwarded_headers {
                req = req.header(name.as_str(), value.as_str());
            }
            if let Some(header) = cookie_header.as_deref() {
                req = req.header("Cookie", header);
            }
            req.config()
                .proxy(proxy.for_url(&current_url))
                .build()
                .call()
        };

        let response = match response {
            Ok(resp) => resp,
            Err(_) => {
                let _ = write_simple_response(&mut stream, 502, "Bad Gateway");
                return;
            }
        };

        let status = response.status().as_u16();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            if hop == MAX_REDIRECTS {
                report_redirect_error_once(
                    reported_error,
                    on_redirect_error,
                    "too many audio redirects".into(),
                );
                let _ = write_simple_response(&mut stream, 403, "Forbidden");
                return;
            }
            let Some(location) = response
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
            else {
                let _ = write_simple_response(&mut stream, 502, "Bad Gateway");
                return;
            };
            let next_url = match access.media_redirect(&current_url, location) {
                Ok(url) => url,
                Err(_) => {
                    report_redirect_error_once(
                        reported_error,
                        on_redirect_error,
                        "audio redirect is not granted by capabilities".into(),
                    );
                    let _ = write_simple_response(&mut stream, 403, "Forbidden");
                    return;
                }
            };
            let next_host = host_of(&next_url);
            if next_host == host_of(&current_url) {
                collect_same_host_cookies(&current_url, response.headers(), &mut cookies);
                cookie_host = next_host;
            } else {
                cookies.clear();
                cookie_host = next_host;
            }
            current_url = next_url;
            continue;
        }

        if (200..300).contains(&status) {
            let final_host = host_of(&current_url);
            if final_host != cookie_host {
                cookies.clear();
            }
            collect_same_host_cookies(&current_url, response.headers(), &mut cookies);
            *resolved_target.lock().unwrap_or_else(|e| e.into_inner()) = Some(ResolvedTarget {
                url: current_url.clone(),
                cookie_host: final_host,
                cookies: cookies.clone(),
            });
        }

        let content_type = response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok());
        if is_hls_content_type(content_type)
            && !current_url.contains('\r')
            && !current_url.contains('\n')
        {
            let _ = write!(
                stream,
                "HTTP/1.1 302 Found\r\nLocation: {current_url}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            let _ = stream.flush();
            return;
        }

        let mut head_out = format!("HTTP/1.1 {status} {}\r\n", status_reason(status));
        for (name, value) in response.headers() {
            let name_str = name.as_str();
            if !should_forward_response_header(name_str) {
                continue;
            }
            let Ok(val_str) = value.to_str() else {
                continue;
            };
            if val_str.contains('\r') || val_str.contains('\n') {
                continue;
            }
            head_out.push_str(name_str);
            head_out.push_str(": ");
            head_out.push_str(val_str);
            head_out.push_str("\r\n");
        }
        head_out.push_str("Connection: close\r\n\r\n");
        if stream.write_all(head_out.as_bytes()).is_err() || stream.flush().is_err() {
            return;
        }
        if request.is_head {
            return;
        }
        let mut reader = response.into_body().into_reader();
        let mut buf = [0u8; STREAM_CHUNK_BYTES];
        loop {
            if cancelled.load(Ordering::Acquire) {
                return;
            }
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if cancelled.load(Ordering::Acquire) || stream.write_all(&buf[..n]).is_err() {
                        break;
                    }
                }
                Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        let _ = stream.flush();
        return;
    }
}
