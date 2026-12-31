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
//!
//! HLS playlists (`*.m3u8` / `*.m3u`) in restricted-host apps still perform an
//! initial playlist redirect check before handing the resolved playlist URL to
//! `AVPlayer` so `AVPlayer` can resolve relative segment/variant paths against
//! the final playlist URL; consequently the playlist itself is requested twice
//! and subsequent segment/variant requests made directly by `AVPlayer` are not
//! mediated by the relay.

use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread::ThreadId,
    time::{Duration, Instant},
};

use ureq::unversioned::{
    resolver::DefaultResolver,
    transport::{
        Buffers, ConnectProxyConnector, ConnectionDetails, Connector, LazyBuffers, NextTimeout,
        RustlsConnector, TcpConnector, Transport, time as ureq_time,
    },
};

use crate::services::net::SystemProxy;

const MAX_REDIRECTS: usize = 20;
const MAX_REQUEST_HEADER_BYTES: usize = 16 * 1024;
const MAX_RESPONSE_HEADER_SCAN_BYTES: usize = 64 * 1024;
const MAX_PENDING_HANDSHAKES: usize = 64;
const MAX_ACTIVE_CONNECTIONS: usize = 16;
const STREAM_CHUNK_BYTES: usize = 16 * 1024;
const CLIENT_WATCH_SLICE: Duration = Duration::from_millis(150);
const HEADER_READ_TIMEOUT: Duration = Duration::from_secs(5);
const CANCEL_JOIN_TIMEOUT: Duration = Duration::from_millis(500);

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

fn cancelled_io_err() -> ureq::Error {
    ureq::Error::Io(io::Error::new(
        io::ErrorKind::BrokenPipe,
        "audio relay stream cancelled or client disconnected",
    ))
}

#[cfg(unix)]
fn client_disconnected(stream: &TcpStream) -> bool {
    use std::os::fd::AsRawFd;

    let mut scratch = [0u8; 256];
    loop {
        // SAFETY: valid owned fd and stack scratch buffer; non-blocking drain on
        // this single-request `Connection: close` socket consumes any trailing
        // unread client bytes so they cannot mask peer EOF, without mutating
        // `O_NONBLOCK`.
        let n = unsafe {
            libc::recv(
                stream.as_raw_fd(),
                scratch.as_mut_ptr().cast::<libc::c_void>(),
                scratch.len(),
                libc::MSG_DONTWAIT,
            )
        };
        if n == 0 {
            return true;
        }
        if n > 0 {
            continue;
        }
        let err = io::Error::last_os_error();
        if err.kind() == io::ErrorKind::Interrupted {
            continue;
        }
        return err.kind() != io::ErrorKind::WouldBlock;
    }
}

#[cfg(not(unix))]
fn client_disconnected(stream: &TcpStream) -> bool {
    let Ok(mut cloned) = stream.try_clone() else {
        return true;
    };
    let _ = cloned.set_nonblocking(true);
    let mut scratch = [0u8; 256];
    let disconnected = loop {
        match cloned.read(&mut scratch) {
            Ok(0) => break true,
            Ok(_) => continue,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(err) => break err.kind() != io::ErrorKind::WouldBlock,
        }
    };
    let _ = cloned.set_nonblocking(false);
    disconnected
}

struct WatchConnector {
    client: Option<TcpStream>,
    cancelled: Arc<AtomicBool>,
}

impl std::fmt::Debug for WatchConnector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WatchConnector").finish()
    }
}

impl<In: Transport> Connector<In> for WatchConnector {
    type Out = WatchTransport<In>;

    fn connect(
        &self,
        _details: &ConnectionDetails,
        chained: Option<In>,
    ) -> Result<Option<Self::Out>, ureq::Error> {
        if self.cancelled.load(Ordering::Acquire)
            || self.client.as_ref().is_some_and(client_disconnected)
        {
            return Err(cancelled_io_err());
        }
        let Some(inner) = chained else {
            return Ok(None);
        };
        let client = self.client.as_ref().and_then(|s| s.try_clone().ok());
        Ok(Some(WatchTransport {
            inner,
            client,
            cancelled: Arc::clone(&self.cancelled),
        }))
    }
}

struct WatchTransport<In: Transport> {
    inner: In,
    client: Option<TcpStream>,
    cancelled: Arc<AtomicBool>,
}

impl<In: Transport> std::fmt::Debug for WatchTransport<In> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WatchTransport").finish()
    }
}

impl<In: Transport> Transport for WatchTransport<In> {
    fn buffers(&mut self) -> &mut dyn Buffers {
        self.inner.buffers()
    }

    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), ureq::Error> {
        if self.cancelled.load(Ordering::Acquire)
            || self.client.as_ref().is_some_and(client_disconnected)
        {
            return Err(cancelled_io_err());
        }
        self.inner.transmit_output(amount, timeout)
    }

    fn maybe_await_input(&mut self, timeout: NextTimeout) -> Result<bool, ureq::Error> {
        if self.cancelled.load(Ordering::Acquire)
            || self.client.as_ref().is_some_and(client_disconnected)
        {
            return Err(cancelled_io_err());
        }
        if self.inner.buffers().can_use_input() {
            return Ok(true);
        }
        self.await_input(timeout)
    }

    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, ureq::Error> {
        let start = Instant::now();
        let total_budget = match timeout.after {
            ureq_time::Duration::Exact(d) => Some(d),
            ureq_time::Duration::NotHappening => None,
        };
        loop {
            if self.cancelled.load(Ordering::Acquire)
                || self.client.as_ref().is_some_and(client_disconnected)
            {
                return Err(cancelled_io_err());
            }
            let slice_dur = match total_budget {
                Some(budget) => {
                    let elapsed = start.elapsed();
                    if elapsed >= budget {
                        return Err(ureq::Error::Timeout(timeout.reason));
                    }
                    (budget - elapsed).min(CLIENT_WATCH_SLICE)
                }
                None => CLIENT_WATCH_SLICE,
            };
            let slice = NextTimeout {
                after: ureq_time::Duration::Exact(slice_dur),
                reason: timeout.reason,
                per_read: None,
                per_write: timeout.per_write,
            };
            match self.inner.await_input(slice) {
                Ok(progressed) => return Ok(progressed),
                Err(ureq::Error::Timeout(_)) => continue,
                Err(ureq::Error::Io(ref err))
                    if matches!(
                        err.kind(),
                        io::ErrorKind::TimedOut
                            | io::ErrorKind::WouldBlock
                            | io::ErrorKind::Interrupted
                    ) =>
                {
                    continue;
                }
                Err(err) => return Err(err),
            }
        }
    }

    fn is_open(&mut self) -> bool {
        !self.cancelled.load(Ordering::Acquire)
            && !self.client.as_ref().is_some_and(client_disconnected)
            && self.inner.is_open()
    }

    fn is_tls(&self) -> bool {
        self.inner.is_tls()
    }
}

struct IcyConnector {
    raw_compressed: Arc<AtomicBool>,
}

impl std::fmt::Debug for IcyConnector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IcyConnector").finish()
    }
}

impl<In: Transport> Connector<In> for IcyConnector {
    type Out = IcyTransport<In>;

    fn connect(
        &self,
        details: &ConnectionDetails,
        chained: Option<In>,
    ) -> Result<Option<Self::Out>, ureq::Error> {
        let Some(inner) = chained else {
            return Ok(None);
        };
        let buffers = LazyBuffers::new(
            details.config.input_buffer_size(),
            details.config.output_buffer_size(),
        );
        Ok(Some(IcyTransport {
            inner,
            buffers,
            raw_compressed: Arc::clone(&self.raw_compressed),
            head_checked: false,
            prefix_buf: [0u8; 4],
            prefix_len: 0,
            header_done: false,
            header_scan: Vec::new(),
        }))
    }
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
        return Some(pos);
    }
    buf.windows(2).position(|w| w == b"\n\n")
}

fn raw_headers_have_compressed_encoding(raw: &[u8]) -> bool {
    let text = String::from_utf8_lossy(raw);
    for line in text.split('\n').skip(1) {
        let line = line.trim_end_matches('\r');
        if let Some((name, val)) = line.split_once(':')
            && name.trim().eq_ignore_ascii_case("content-encoding")
            && val.split(',').any(|part| {
                let token = part.trim();
                !token.is_empty() && !token.eq_ignore_ascii_case("identity")
            })
        {
            return true;
        }
    }
    false
}

struct IcyTransport<In: Transport> {
    inner: In,
    buffers: LazyBuffers,
    raw_compressed: Arc<AtomicBool>,
    head_checked: bool,
    prefix_buf: [u8; 4],
    prefix_len: usize,
    header_done: bool,
    header_scan: Vec<u8>,
}

impl<In: Transport> std::fmt::Debug for IcyTransport<In> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IcyTransport")
            .field("head_checked", &self.head_checked)
            .field("header_done", &self.header_done)
            .finish()
    }
}

impl<In: Transport> IcyTransport<In> {
    fn observe_header_bytes(&mut self, bytes: &[u8]) {
        if self.header_done || bytes.is_empty() {
            return;
        }
        let room = MAX_RESPONSE_HEADER_SCAN_BYTES.saturating_sub(self.header_scan.len());
        let take = bytes.len().min(room);
        self.header_scan.extend_from_slice(&bytes[..take]);
        if let Some(end) = find_header_end(&self.header_scan) {
            if raw_headers_have_compressed_encoding(&self.header_scan[..end]) {
                self.raw_compressed.store(true, Ordering::Release);
            }
            self.header_done = true;
            self.header_scan = Vec::new();
        } else if self.header_scan.len() >= MAX_RESPONSE_HEADER_SCAN_BYTES {
            if raw_headers_have_compressed_encoding(&self.header_scan) {
                self.raw_compressed.store(true, Ordering::Release);
            }
            self.header_done = true;
            self.header_scan = Vec::new();
        }
    }

    fn drain_inner(&mut self) -> usize {
        let mut appended = 0usize;
        if !self.head_checked {
            let need = 4 - self.prefix_len;
            let take = {
                let src = self.inner.buffers().input();
                let n = need.min(src.len());
                self.prefix_buf[self.prefix_len..self.prefix_len + n].copy_from_slice(&src[..n]);
                n
            };
            if take > 0 {
                self.inner.buffers().input_consume(take);
                self.prefix_len += take;
            }
            if self.prefix_len < 4 {
                return 0;
            }
            let prefix = self.prefix_buf;
            let replacement: &[u8] = if &prefix == b"ICY " {
                b"HTTP/1.0 "
            } else {
                &prefix
            };
            let dst = self.buffers.input_append_buf();
            if dst.len() < replacement.len() {
                return 0;
            }
            dst[..replacement.len()].copy_from_slice(replacement);
            self.buffers.input_appended(replacement.len());
            self.observe_header_bytes(replacement);
            self.head_checked = true;
            appended += replacement.len();
        }
        let copied = {
            let src = self.inner.buffers().input();
            let dst = self.buffers.input_append_buf();
            let n = src.len().min(dst.len());
            if n > 0 {
                dst[..n].copy_from_slice(&src[..n]);
            }
            n
        };
        if copied > 0 {
            if !self.header_done {
                let src = self.inner.buffers().input();
                let slice = src[..copied].to_vec();
                self.observe_header_bytes(&slice);
            }
            self.inner.buffers().input_consume(copied);
            self.buffers.input_appended(copied);
            appended += copied;
        }
        appended
    }

    fn flush_prefix_on_eof(&mut self) -> usize {
        if self.head_checked || self.prefix_len == 0 {
            return 0;
        }
        let dst = self.buffers.input_append_buf();
        let n = self.prefix_len.min(dst.len());
        if n > 0 {
            dst[..n].copy_from_slice(&self.prefix_buf[..n]);
            self.buffers.input_appended(n);
            self.prefix_len = 0;
            self.head_checked = true;
            self.header_done = true;
            self.header_scan = Vec::new();
        }
        n
    }
}

impl<In: Transport> Transport for IcyTransport<In> {
    fn buffers(&mut self) -> &mut dyn Buffers {
        &mut self.buffers
    }

    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), ureq::Error> {
        // Each `IcyTransport` serves a single HTTP request/response (`max_idle_connections(0)`),
        // so `head_checked`/`header_done` intentionally do NOT reset here (preserving passthrough
        // if `ConnectProxyConnector` reuses the underlying transport for a TLS tunnel after `200`).
        let mut sent = 0usize;
        while sent < amount {
            let n = {
                let dst = self.inner.buffers().output();
                let n = (amount - sent).min(dst.len());
                dst[..n].copy_from_slice(&self.buffers.output()[sent..sent + n]);
                n
            };
            self.inner.transmit_output(n, timeout)?;
            sent += n;
        }
        Ok(())
    }

    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, ureq::Error> {
        loop {
            if self.drain_inner() > 0 {
                return Ok(true);
            }
            let free = self.buffers.input_append_buf().len();
            if free == 0 || (!self.head_checked && free < 9) {
                return Ok(false);
            }
            match self.inner.await_input(timeout) {
                Ok(true) => {
                    if self.drain_inner() > 0 {
                        return Ok(true);
                    }
                }
                Ok(false) => {
                    return Ok(self.flush_prefix_on_eof() > 0);
                }
                Err(err) => return Err(err),
            }
        }
    }

    fn is_open(&mut self) -> bool {
        self.inner.is_open()
    }

    fn is_tls(&self) -> bool {
        self.inner.is_tls()
    }
}

fn build_agent(
    client: Option<TcpStream>,
    cancelled: Arc<AtomicBool>,
    raw_compressed: Arc<AtomicBool>,
) -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .accept_encoding("identity")
        .max_idle_connections(0)
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .build();
    let connector =
        ().chain(ConnectProxyConnector::default())
            .chain(TcpConnector::default())
            .chain(WatchConnector { client, cancelled })
            .chain(RustlsConnector::default())
            .chain(IcyConnector { raw_compressed });
    ureq::Agent::with_parts(config, connector, DefaultResolver::default())
}

/// Resolves initial redirect hops of an HLS playlist URL on a cancellable
/// background thread so `AVPlayer` can open the final granted playlist URL and
/// resolve relative segment paths against it.
pub(crate) fn resolve_hls_playlist_url(
    access: &nsh_engine::Access,
    source: &str,
    proxy: &SystemProxy,
    cancelled: &Arc<AtomicBool>,
) -> Result<String, String> {
    if cancelled.load(Ordering::Acquire) {
        return Err("audio load was cancelled".into());
    }
    let agent = build_agent(
        None,
        Arc::clone(cancelled),
        Arc::new(AtomicBool::new(false)),
    );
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

struct ActiveSession {
    id: u64,
    client: TcpStream,
    agent: Option<ureq::Agent>,
}

#[derive(Default)]
struct Sessions {
    cancelled: bool,
    next_id: u64,
    entries: Vec<ActiveSession>,
    relay_threads: Vec<ThreadId>,
}

struct ThreadGuard {
    live_threads: Arc<(Mutex<usize>, Condvar)>,
    sessions: Arc<Mutex<Sessions>>,
    tid: ThreadId,
}

impl ThreadGuard {
    fn enter(live_threads: Arc<(Mutex<usize>, Condvar)>, sessions: Arc<Mutex<Sessions>>) -> Self {
        let tid = std::thread::current().id();
        sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .relay_threads
            .push(tid);
        Self {
            live_threads,
            sessions,
            tid,
        }
    }
}

impl Drop for ThreadGuard {
    fn drop(&mut self) {
        {
            let mut guard = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(pos) = guard.relay_threads.iter().position(|&id| id == self.tid) {
                guard.relay_threads.swap_remove(pos);
            }
        }
        let (lock, cvar) = &*self.live_threads;
        let mut count = lock.lock().unwrap_or_else(|e| e.into_inner());
        *count = count.saturating_sub(1);
        cvar.notify_all();
    }
}

struct SessionGuard {
    id: u64,
    sessions: Arc<Mutex<Sessions>>,
}

impl Drop for SessionGuard {
    fn drop(&mut self) {
        let mut guard = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(pos) = guard.entries.iter().position(|e| e.id == self.id) {
            guard.entries.swap_remove(pos);
        }
    }
}

struct SlotGuard(Arc<AtomicUsize>);

impl Drop for SlotGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

fn try_acquire_slot(counter: &Arc<AtomicUsize>, limit: usize) -> Option<SlotGuard> {
    counter
        .try_update(Ordering::AcqRel, Ordering::Acquire, |count| {
            (count < limit).then_some(count + 1)
        })
        .ok()
        .map(|_| SlotGuard(Arc::clone(counter)))
}

/// Per-player loopback HTTP relay that checks every redirect hop against
/// `access.media_redirect` on `AVPlayer`'s own request without requesting the
/// remote sound twice.
pub(crate) struct RestrictedAudioRelay {
    url: String,
    addr: SocketAddr,
    cancelled: Arc<AtomicBool>,
    sessions: Arc<Mutex<Sessions>>,
    live_threads: Arc<(Mutex<usize>, Condvar)>,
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
        let sessions = Arc::new(Mutex::new(Sessions::default()));
        let live_threads = Arc::new((Mutex::new(1usize), Condvar::new()));
        let resolved_target = Arc::new(Mutex::new(None::<ResolvedTarget>));
        let reported_error = Arc::new(AtomicBool::new(false));
        let pending_handshakes = Arc::new(AtomicUsize::new(0));
        let active_conns = Arc::new(AtomicUsize::new(0));
        let callback: RedirectErrorCallback = Arc::from(on_redirect_error);

        let loop_cancel = Arc::clone(&cancelled);
        let loop_sessions = Arc::clone(&sessions);
        let loop_threads = Arc::clone(&live_threads);
        let port = addr.port();
        let spawned = std::thread::Builder::new()
            .name(format!("nsh-ar-{port}"))
            .spawn(move || {
                let _relay_guard =
                    ThreadGuard::enter(Arc::clone(&loop_threads), Arc::clone(&loop_sessions));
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
                        let _ = stream.shutdown(Shutdown::Both);
                        break;
                    }
                    let Some(handshake_permit) =
                        try_acquire_slot(&pending_handshakes, MAX_PENDING_HANDSHAKES)
                    else {
                        let mut stream = stream;
                        let _ = write_simple_response(&mut stream, 503, "Service Unavailable");
                        continue;
                    };
                    let Ok(session_client) = stream.try_clone() else {
                        continue;
                    };
                    let session_id = {
                        let mut guard = loop_sessions.lock().unwrap_or_else(|e| e.into_inner());
                        if guard.cancelled {
                            let _ = stream.shutdown(Shutdown::Both);
                            break;
                        }
                        guard.next_id = guard.next_id.wrapping_add(1);
                        let id = guard.next_id;
                        guard.entries.push(ActiveSession {
                            id,
                            client: session_client,
                            agent: None,
                        });
                        id
                    };

                    {
                        let (lock, _) = &*loop_threads;
                        *lock.lock().unwrap_or_else(|e| e.into_inner()) += 1;
                    }
                    let conn_source = source.clone();
                    let conn_access = Arc::clone(&access);
                    let conn_proxy = proxy.clone();
                    let conn_prefix = Arc::clone(&expected_prefix);
                    let conn_cancel = Arc::clone(&loop_cancel);
                    let conn_sessions = Arc::clone(&loop_sessions);
                    let conn_threads = Arc::clone(&loop_threads);
                    let conn_resolved = Arc::clone(&resolved_target);
                    let conn_reported = Arc::clone(&reported_error);
                    let conn_callback = Arc::clone(&callback);
                    let conn_active = Arc::clone(&active_conns);
                    let spawned = std::thread::Builder::new()
                        .name(format!("nsh-ac-{port}"))
                        .spawn(move || {
                            let _thread_guard = ThreadGuard::enter(
                                Arc::clone(&conn_threads),
                                Arc::clone(&conn_sessions),
                            );
                            let _session_guard = SessionGuard {
                                id: session_id,
                                sessions: Arc::clone(&conn_sessions),
                            };
                            handle_connection(
                                stream,
                                session_id,
                                handshake_permit,
                                &conn_active,
                                &conn_source,
                                &conn_access,
                                &conn_proxy,
                                &conn_prefix,
                                &conn_cancel,
                                &conn_sessions,
                                &conn_resolved,
                                &conn_reported,
                                &conn_callback,
                            );
                        });
                    if spawned.is_err() {
                        {
                            let mut guard = loop_sessions.lock().unwrap_or_else(|e| e.into_inner());
                            if let Some(pos) = guard.entries.iter().position(|e| e.id == session_id)
                            {
                                guard.entries.swap_remove(pos);
                            }
                        }
                        let (lock, cvar) = &*loop_threads;
                        let mut count = lock.lock().unwrap_or_else(|e| e.into_inner());
                        *count = count.saturating_sub(1);
                        cvar.notify_all();
                    }
                }
            });
        if let Err(e) = spawned {
            let (lock, cvar) = &*live_threads;
            *lock.lock().unwrap_or_else(|e| e.into_inner()) = 0;
            cvar.notify_all();
            return Err(format!("failed to spawn audio relay thread: {e}"));
        }

        Ok(Self {
            url,
            addr,
            cancelled,
            sessions,
            live_threads,
        })
    }

    pub(crate) fn url(&self) -> &str {
        &self.url
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn live_thread_count(&self) -> usize {
        *self
            .live_threads
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn cancel(&self) {
        if self.cancelled.swap(true, Ordering::AcqRel) {
            return;
        }
        let current_tid = std::thread::current().id();
        let (to_shutdown, is_self_thread) = {
            let mut guard = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
            guard.cancelled = true;
            let is_self = guard.relay_threads.contains(&current_tid);
            let entries = std::mem::take(&mut guard.entries);
            (entries, is_self)
        };
        for mut session in to_shutdown {
            let _ = session.client.shutdown(Shutdown::Both);
            if let Some(agent) = session.agent.take() {
                agent.shutdown();
            }
        }
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(50));
        if !is_self_thread {
            let (lock, cvar) = &*self.live_threads;
            let count = lock.lock().unwrap_or_else(|e| e.into_inner());
            let _ = cvar.wait_timeout_while(count, CANCEL_JOIN_TIMEOUT, |c| *c > 0);
        }
    }
}

impl Drop for RestrictedAudioRelay {
    fn drop(&mut self) {
        self.cancel();
    }
}

pub(crate) struct ClientRequest {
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

pub(crate) fn read_client_request_with_timeout(
    stream: &mut TcpStream,
    cancelled: &AtomicBool,
    timeout: Duration,
) -> io::Result<Option<ClientRequest>> {
    let deadline = Instant::now() + timeout;
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    let header_end = loop {
        if cancelled.load(Ordering::Acquire) {
            return Ok(None);
        }
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "request headers timed out",
            ));
        };
        if remaining.is_zero() {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "request headers timed out",
            ));
        }
        let _ = stream.set_read_timeout(Some(remaining.min(CLIENT_WATCH_SLICE)));
        let n = match stream.read(&mut chunk) {
            Ok(0) => return Ok(None),
            Ok(n) => n,
            Err(err)
                if matches!(
                    err.kind(),
                    io::ErrorKind::WouldBlock
                        | io::ErrorKind::TimedOut
                        | io::ErrorKind::Interrupted
                ) =>
            {
                continue;
            }
            Err(err) => return Err(err),
        };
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
        408 => "Request Timeout",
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

fn should_forward_response_header(name: &str, omit_framing: bool) -> bool {
    if omit_framing
        && (name.eq_ignore_ascii_case("content-length")
            || name.eq_ignore_ascii_case("content-range"))
    {
        return false;
    }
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

fn has_compressed_content_encoding(headers: &ureq::http::HeaderMap) -> bool {
    headers
        .get_all("content-encoding")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .any(|enc| {
            enc.split(',').any(|part| {
                let token = part.trim();
                !token.is_empty() && !token.eq_ignore_ascii_case("identity")
            })
        })
}

#[allow(clippy::too_many_arguments)]
fn handle_connection(
    mut stream: TcpStream,
    session_id: u64,
    handshake_permit: SlotGuard,
    active_conns: &Arc<AtomicUsize>,
    source: &str,
    access: &nsh_engine::Access,
    proxy: &SystemProxy,
    expected_prefix: &str,
    cancelled: &Arc<AtomicBool>,
    sessions: &Arc<Mutex<Sessions>>,
    resolved_target: &Mutex<Option<ResolvedTarget>>,
    reported_error: &AtomicBool,
    on_redirect_error: &RedirectErrorCallback,
) {
    let request =
        match read_client_request_with_timeout(&mut stream, cancelled, HEADER_READ_TIMEOUT) {
            Ok(Some(req)) => req,
            Ok(None) => return,
            Err(err) if err.kind() == io::ErrorKind::Unsupported => {
                let _ = write_simple_response(&mut stream, 405, "Method Not Allowed");
                return;
            }
            Err(err) if err.kind() == io::ErrorKind::TimedOut => {
                let _ = write_simple_response(&mut stream, 408, "Request Timeout");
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
    drop(handshake_permit);

    let Some(_active_slot) = try_acquire_slot(active_conns, MAX_ACTIVE_CONNECTIONS) else {
        let _ = write_simple_response(&mut stream, 503, "Service Unavailable");
        return;
    };

    let watch_client = stream.try_clone().ok();
    let raw_compressed = Arc::new(AtomicBool::new(false));
    let agent = build_agent(
        watch_client,
        Arc::clone(cancelled),
        Arc::clone(&raw_compressed),
    );
    {
        let mut guard = sessions.lock().unwrap_or_else(|e| e.into_inner());
        if guard.cancelled {
            drop(guard);
            agent.shutdown();
            return;
        }
        if let Some(entry) = guard.entries.iter_mut().find(|e| e.id == session_id) {
            entry.agent = Some(agent.clone());
        }
    }

    let (mut current_url, mut cookie_host, mut cookies, mut failed_cached_url) =
        match resolved_target
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
        {
            Some(target) => {
                let redirected = (target.url != source).then(|| target.url.clone());
                (target.url, target.cookie_host, target.cookies, redirected)
            }
            None => (source.to_owned(), host_of(source), Vec::new(), None),
        };

    let mut hop = 0usize;
    while hop <= MAX_REDIRECTS {
        if cancelled.load(Ordering::Acquire) || client_disconnected(&stream) {
            return;
        }
        raw_compressed.store(false, Ordering::Release);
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
                if !cancelled.load(Ordering::Acquire) && !client_disconnected(&stream) {
                    let _ = write_simple_response(&mut stream, 502, "Bad Gateway");
                }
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
            hop += 1;
            continue;
        }

        if (400..500).contains(&status)
            && status != 416
            && let Some(failed_url) = failed_cached_url.take()
        {
            let replacement = {
                let mut guard = resolved_target.lock().unwrap_or_else(|e| e.into_inner());
                if guard.as_ref().is_some_and(|t| t.url == failed_url) {
                    *guard = None;
                    None
                } else {
                    guard.clone()
                }
            };
            if let Some(newer) = replacement {
                current_url = newer.url;
                cookie_host = newer.cookie_host;
                cookies = newer.cookies;
            } else {
                current_url = source.to_owned();
                cookie_host = host_of(&current_url);
                cookies.clear();
            }
            hop = 0;
            continue;
        }

        if (200..300).contains(&status) {
            let final_host = host_of(&current_url);
            if final_host != cookie_host {
                cookies.clear();
            }
            collect_same_host_cookies(&current_url, response.headers(), &mut cookies);
            if current_url != source || !cookies.is_empty() {
                *resolved_target.lock().unwrap_or_else(|e| e.into_inner()) = Some(ResolvedTarget {
                    url: current_url.clone(),
                    cookie_host: final_host,
                    cookies: cookies.clone(),
                });
            }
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

        // `ureq` strips `Content-Encoding` and `Content-Length` before returning
        // when it transparently decompresses `gzip`/`br`, leaving `Content-Range`
        // behind. `raw_compressed` records the pre-ureq wire header so compressed
        // framing is omitted while uncompressed chunked `206` preserves `Content-Range`.
        let omit_framing = raw_compressed.load(Ordering::Acquire)
            || has_compressed_content_encoding(response.headers());
        let mut head_out = format!("HTTP/1.1 {status} {}\r\n", status_reason(status));
        for (name, value) in response.headers() {
            let name_str = name.as_str();
            if !should_forward_response_header(name_str, omit_framing) {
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
            if cancelled.load(Ordering::Acquire) || client_disconnected(&stream) {
                return;
            }
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if cancelled.load(Ordering::Acquire) || stream.write_all(&buf[..n]).is_err() {
                        break;
                    }
                    let _ = stream.flush();
                }
                Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        let _ = stream.flush();
        return;
    }
}
