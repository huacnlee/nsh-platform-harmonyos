//! Pure multi-session photos registry, error mapping, access-state resolution,
//! and EXIF orientation dimension normalization shared by the HarmonyOS runtime
//! and host tests.

use std::{
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll, Waker},
};

use nsh_core::geometry::{DevicePixels, Size};
use rustc_hash::FxHashMap;

/// Normalized photo library access states matching `nsh_extra::photos::Access`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PhotosAccessState {
    Full,
    NotDetermined,
    Denied,
    Unavailable,
}

/// Resolves the current photo library access state from session availability
/// (`READ_IMAGEVIDEO` declared + PhotoAccessHelper SysCap), native AccessToken
/// grant (`OH_AT_CheckSelfPermission`), and persisted prompt history (`asked`).
pub(crate) fn resolve_access_state(
    session_available: bool,
    has_permission: bool,
    asked: bool,
) -> PhotosAccessState {
    if !session_available {
        return PhotosAccessState::Unavailable;
    }
    if has_permission {
        return PhotosAccessState::Full;
    }
    if asked {
        PhotosAccessState::Denied
    } else {
        PhotosAccessState::NotDetermined
    }
}

/// Normalized photo library errors matching `nsh_extra::photos::PhotosError`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PhotosErrorKind {
    Denied(String),
    NotFound(String),
    Unavailable(String),
    NoSpace(String),
    Failed(String),
}

impl PhotosErrorKind {
    /// Maps HarmonyOS `BusinessError.code` and wire kind names to a normalized
    /// `PhotosErrorKind`.
    ///
    /// - `201` (Permission denied) and `13900012` (MediaLibrary / FS EACCES) -> `Denied`
    /// - `13900002` (FS ENOENT) or `"not-found"` -> `NotFound`
    /// - `13900025` (FS ENOSPC) or `"enospc"` -> `NoSpace`
    /// - `801` (Capability not supported) or `"unavailable"` -> `Unavailable`
    pub(crate) fn from_wire(
        code: Option<i32>,
        kind: Option<&str>,
        message: Option<&str>,
        default_message: &str,
    ) -> Self {
        let msg = message
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(default_message)
            .to_owned();
        if let Some(code) = code {
            match code {
                201 | 13_900_012 => return Self::Denied(msg),
                13_900_002 => return Self::NotFound(msg),
                13_900_025 => return Self::NoSpace(msg),
                801 => return Self::Unavailable(msg),
                _ => {}
            }
        }
        match kind.map(str::trim) {
            Some("denied" | "not-allowed") => Self::Denied(msg),
            Some("not-found") => Self::NotFound(msg),
            Some("enospc") => Self::NoSpace(msg),
            Some("unavailable") => Self::Unavailable(msg),
            _ => Self::Failed(msg),
        }
    }
}

/// Returns whether a `PhotoKeys.ORIENTATION` value swaps width and height.
///
/// OpenHarmony documents `PhotoKeys.ORIENTATION` in degrees (`0`, `90`, `180`,
/// `270`), while some codecs / EXIF sources report TIFF orientation tags
/// (`1..=8`, where `5..=8` transpose axes). Both representations are handled
/// unambiguously because `5..=8` never overlaps multiples of `90`.
pub(crate) fn orientation_swaps_axes(orientation: i32) -> bool {
    if matches!(orientation, 5..=8) {
        return true;
    }
    matches!(orientation.rem_euclid(360), 90 | 270)
}

/// Returns display pixel dimensions `(width, height)` with non-negative clamping
/// and axis-swapping EXIF / degree orientation applied.
pub(crate) fn normalize_asset_dimensions(width: i32, height: i32, orientation: i32) -> (i32, i32) {
    let w = width.max(0);
    let h = height.max(0);
    if orientation_swaps_axes(orientation) {
        (h, w)
    } else {
        (w, h)
    }
}

/// Raw asset metadata reported across N-API by `NativePhotos.ets`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RawAsset {
    pub(crate) id: String,
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) orientation: i32,
}

/// Normalizes a raw wire asset into `(id, Size<DevicePixels>)`, dropping empty IDs.
pub(crate) fn normalize_asset(raw: RawAsset) -> Option<(String, Size<DevicePixels>)> {
    if raw.id.is_empty() {
        return None;
    }
    let (w, h) = normalize_asset_dimensions(raw.width, raw.height, raw.orientation);
    Some((raw.id, Size::new(DevicePixels(w), DevicePixels(h))))
}

/// Checks whether a packed thumbnail's reported pixel dimensions are positive
/// and already within `max_dimension` on both axes.
pub(crate) fn thumbnail_within_bounds(
    width: Option<i32>,
    height: Option<i32>,
    max_dimension: i32,
) -> Option<(i32, i32)> {
    let w = width.filter(|&v| v > 0)?;
    let h = height.filter(|&v| v > 0)?;
    let max = max_dimension.max(1);
    (w <= max && h <= max).then_some((w, h))
}

/// Read-only memory-mapped file backing an `nsh_core::ImageData` without heap copies
/// (`#8722`). Dropping the mapping unmaps the region and lets the OS reclaim the
/// unlinked temp inode.
#[cfg(unix)]
pub(crate) struct MappedFile {
    ptr: std::ptr::NonNull<std::ffi::c_void>,
    len: usize,
}

// SAFETY: `MappedFile` maps an unlinked, immutable file with `PROT_READ | MAP_PRIVATE`.
#[cfg(unix)]
unsafe impl Send for MappedFile {}
// SAFETY: `MappedFile` exposes only shared immutable slices `&[u8]`.
#[cfg(unix)]
unsafe impl Sync for MappedFile {}

#[cfg(unix)]
impl MappedFile {
    pub(crate) fn from_file(file: &std::fs::File, len: usize) -> std::io::Result<Self> {
        use std::os::fd::AsRawFd as _;
        if len == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "cannot mmap empty file",
            ));
        }
        // SAFETY: `file` is a valid open descriptor of at least `len` bytes;
        // `PROT_READ` + `MAP_PRIVATE` never mutates the underlying inode.
        let addr = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                len,
                libc::PROT_READ,
                libc::MAP_PRIVATE,
                file.as_raw_fd(),
                0,
            )
        };
        if addr == libc::MAP_FAILED {
            return Err(std::io::Error::last_os_error());
        }
        let ptr = std::ptr::NonNull::new(addr).ok_or_else(std::io::Error::last_os_error)?;
        Ok(Self { ptr, len })
    }
}

#[cfg(unix)]
impl AsRef<[u8]> for MappedFile {
    fn as_ref(&self) -> &[u8] {
        // SAFETY: `ptr` points to a valid read-only mapping of `len` bytes for `self`'s lifetime.
        unsafe { std::slice::from_raw_parts(self.ptr.as_ptr().cast::<u8>(), self.len) }
    }
}

#[cfg(unix)]
impl Drop for MappedFile {
    fn drop(&mut self) {
        // SAFETY: `ptr` and `len` came directly from a successful `libc::mmap` call.
        unsafe {
            let _ = libc::munmap(self.ptr.as_ptr(), self.len);
        }
    }
}

/// Streams a picked video descriptor into an immediately-unlinked temp file in
/// `dir` (in 64 KiB chunks) and wraps it in a read-only `mmap`-backed `ImageData`
/// (or empty `Vec<u8>` for 0-byte files). Maps `ENOSPC` to `PhotosErrorKind::NoSpace`.
/// Returns `Ok(None)` when `cancelled` becomes `true`.
#[cfg(unix)]
pub(crate) fn copy_and_map_picked_video(
    reader: &mut (impl std::io::Read + std::io::Seek),
    dir: &std::path::Path,
    cancelled: &std::sync::atomic::AtomicBool,
) -> Result<Option<nsh_core::ImageData>, PhotosErrorKind> {
    use std::{
        fs::OpenOptions,
        io::{SeekFrom, Write as _},
        os::unix::fs::OpenOptionsExt as _,
        sync::atomic::Ordering,
    };

    const CHUNK: usize = 64 * 1024;

    let map_io = |err: std::io::Error| -> PhotosErrorKind {
        if err.raw_os_error() == Some(libc::ENOSPC) {
            PhotosErrorKind::NoSpace(format!("no space left on device: {err}"))
        } else {
            PhotosErrorKind::Failed(format!("the video cannot be read: {err}"))
        }
    };

    if cancelled.load(Ordering::Acquire) {
        return Ok(None);
    }
    // Reset any non-zero offset inherited via a duplicated open file description
    // (e.g. after ArkTS metadata extraction); ignore ESPIPE for non-seekable streams.
    match reader.seek(SeekFrom::Start(0)) {
        Ok(_) => {}
        Err(err) if err.raw_os_error() == Some(libc::ESPIPE) => {}
        Err(err) => return Err(map_io(err)),
    }
    std::fs::create_dir_all(dir).map_err(map_io)?;
    let mut rand_bytes = [0u8; 8];
    let _ = getrandom::fill(&mut rand_bytes);
    let path = dir.join(format!("video-{:016x}.tmp", u64::from_le_bytes(rand_bytes)));
    let mut temp = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .map_err(map_io)?;
    // Unlink immediately so the temp inode is automatically reclaimed when `temp`
    // and its `MappedFile` drop, even if the process terminates unexpectedly.
    let _ = std::fs::remove_file(&path);

    let mut buf = [0u8; CHUNK];
    let mut total: usize = 0;
    loop {
        if cancelled.load(Ordering::Acquire) {
            return Ok(None);
        }
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(map_io(err)),
        };
        temp.write_all(&buf[..n]).map_err(map_io)?;
        total = total
            .checked_add(n)
            .ok_or_else(|| PhotosErrorKind::Failed("the video is too large to map".into()))?;
    }
    if cancelled.load(Ordering::Acquire) {
        return Ok(None);
    }
    if total == 0 {
        return Ok(Some(nsh_core::ImageData::new(Vec::<u8>::new())));
    }
    let mapped = MappedFile::from_file(&temp, total).map_err(map_io)?;
    Ok(Some(nsh_core::ImageData::new(mapped)))
}

struct OnceState<T> {
    value: Option<T>,
    closed: bool,
    waker: Option<Waker>,
}

pub(crate) struct OnceSender<T>(Arc<Mutex<OnceState<T>>>);

impl<T> OnceSender<T> {
    pub(crate) fn send(self, value: T) {
        let waker = {
            let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
            s.value = Some(value);
            s.waker.take()
        };
        if let Some(w) = waker {
            w.wake();
        }
    }
}

impl<T> Drop for OnceSender<T> {
    fn drop(&mut self) {
        let waker = {
            let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
            if s.value.is_none() {
                s.closed = true;
                s.waker.take()
            } else {
                None
            }
        };
        if let Some(w) = waker {
            w.wake();
        }
    }
}

pub(crate) struct OnceFuture<T> {
    state: Arc<Mutex<OnceState<T>>>,
    on_closed: Option<fn() -> T>,
}

impl<T> Unpin for OnceFuture<T> {}

impl<T> OnceFuture<T> {
    pub(crate) fn channel(on_closed: fn() -> T) -> (OnceSender<T>, Self) {
        let state = Arc::new(Mutex::new(OnceState {
            value: None,
            closed: false,
            waker: None,
        }));
        (
            OnceSender(state.clone()),
            Self {
                state,
                on_closed: Some(on_closed),
            },
        )
    }
}

impl<T> Future for OnceFuture<T> {
    type Output = T;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(v) = s.value.take() {
            return Poll::Ready(v);
        }
        if s.closed {
            drop(s);
            return Poll::Ready(self
                .on_closed
                .take()
                .expect("OnceFuture polled after completion")(
            ));
        }
        s.waker = Some(cx.waker().clone());
        Poll::Pending
    }
}

/// Future wrapper that invokes `on_cancel` if dropped before resolving.
pub(crate) struct CancellableFuture<T, C: FnOnce()> {
    inner: OnceFuture<T>,
    on_cancel: Option<C>,
}

impl<T, C: FnOnce()> Unpin for CancellableFuture<T, C> {}

impl<T, C: FnOnce()> CancellableFuture<T, C> {
    pub(crate) fn new(inner: OnceFuture<T>, on_cancel: C) -> Self {
        Self {
            inner,
            on_cancel: Some(on_cancel),
        }
    }
}

impl<T, C: FnOnce()> Future for CancellableFuture<T, C> {
    type Output = T;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let result = Pin::new(&mut self.inner).poll(cx);
        if result.is_ready() {
            self.on_cancel = None;
        }
        result
    }
}

impl<T, C: FnOnce()> Drop for CancellableFuture<T, C> {
    fn drop(&mut self) {
        if let Some(cancel) = self.on_cancel.take() {
            cancel();
        }
    }
}

/// Pure multi-session photo request & observer registry shared by the OHOS
/// runtime and host tests.
pub(crate) struct PhotosRegistry<T> {
    next_id: u32,
    pending: FxHashMap<u32, (u32, T)>,
    observed_session: Option<u32>,
}

impl<T> Default for PhotosRegistry<T> {
    fn default() -> Self {
        Self {
            next_id: 1,
            pending: FxHashMap::default(),
            observed_session: None,
        }
    }
}

impl<T> PhotosRegistry<T> {
    pub(crate) fn insert(&mut self, host_session_id: u32, entry: T) -> Option<u32> {
        for _ in 0..1024 {
            let id = self.next_id;
            self.next_id = self.next_id.wrapping_add(1).max(1);
            if let std::collections::hash_map::Entry::Vacant(slot) = self.pending.entry(id) {
                slot.insert((host_session_id, entry));
                return Some(id);
            }
        }
        None
    }

    pub(crate) fn take(&mut self, request_id: u32) -> Option<T> {
        self.pending.remove(&request_id).map(|(_, value)| value)
    }

    /// Removes and returns `request_id` only if it is owned by `host_session_id`
    /// and satisfies `predicate`, leaving mismatched entries untouched.
    pub(crate) fn take_matching(
        &mut self,
        host_session_id: u32,
        request_id: u32,
        predicate: impl FnOnce(&T) -> bool,
    ) -> Option<T> {
        let matches = self
            .pending
            .get(&request_id)
            .is_some_and(|(sid, value)| *sid == host_session_id && predicate(value));
        if matches {
            self.pending.remove(&request_id).map(|(_, value)| value)
        } else {
            None
        }
    }

    /// Claims process-wide library change observation for `host_session_id` if
    /// no session is currently observing. Returns `true` when the caller should
    /// instruct `host_session_id` to register its MediaLibrary observer.
    pub(crate) fn claim_observer(&mut self, host_session_id: u32) -> bool {
        if self.observed_session.is_none() {
            self.observed_session = Some(host_session_id);
            true
        } else {
            false
        }
    }

    /// Records `host_session_id` as the active observer owner when ArkTS confirms
    /// registration (e.g. after `requestPermissionsFromUser` or `selfPermissionStateChange`).
    pub(crate) fn set_observer(&mut self, host_session_id: u32) {
        self.observed_session = Some(host_session_id);
    }

    /// Releases the observer claim if owned by `host_session_id` (e.g., when
    /// sending the `"photos-observe"` host command failed).
    pub(crate) fn release_observer(&mut self, host_session_id: u32) {
        if self.observed_session == Some(host_session_id) {
            self.observed_session = None;
        }
    }

    #[cfg(test)]
    pub(crate) fn observed_session(&self) -> Option<u32> {
        self.observed_session
    }

    /// Drains all in-flight requests owned by `host_session_id` and clears the
    /// observer claim if that session owned it. Returns `(drained, was_observing)`.
    pub(crate) fn close_host_session(&mut self, host_session_id: u32) -> (Vec<T>, bool) {
        let keys: Vec<u32> = self
            .pending
            .iter()
            .filter_map(|(&id, (sid, _))| (*sid == host_session_id).then_some(id))
            .collect();
        let drained = keys
            .into_iter()
            .filter_map(|id| self.pending.remove(&id).map(|(_, v)| v))
            .collect();
        let was_observing = if self.observed_session == Some(host_session_id) {
            self.observed_session = None;
            true
        } else {
            false
        };
        (drained, was_observing)
    }

    #[cfg(test)]
    pub(crate) fn active_count(&self) -> usize {
        self.pending.len()
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::atomic::{AtomicBool, AtomicUsize, Ordering},
        task::{Wake, Waker},
    };

    use super::*;

    struct CounterWake(AtomicUsize);
    impl Wake for CounterWake {
        fn wake(self: Arc<Self>) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn maps_harmonyos_error_codes_and_wire_kinds() {
        assert_eq!(
            PhotosErrorKind::from_wire(Some(201), None, Some("permission denied"), "fallback"),
            PhotosErrorKind::Denied("permission denied".into())
        );
        assert_eq!(
            PhotosErrorKind::from_wire(Some(13_900_012), None, Some("eacces"), "fallback"),
            PhotosErrorKind::Denied("eacces".into())
        );
        assert_eq!(
            PhotosErrorKind::from_wire(Some(13_900_002), None, None, "missing"),
            PhotosErrorKind::NotFound("missing".into())
        );
        assert_eq!(
            PhotosErrorKind::from_wire(Some(801), None, Some("unsupported"), "fallback"),
            PhotosErrorKind::Unavailable("unsupported".into())
        );
        assert_eq!(
            PhotosErrorKind::from_wire(None, Some("not-found"), Some("gone"), "fallback"),
            PhotosErrorKind::NotFound("gone".into())
        );
        assert_eq!(
            PhotosErrorKind::from_wire(None, Some("unavailable"), Some(""), "no library"),
            PhotosErrorKind::Unavailable("no library".into())
        );
        assert_eq!(
            PhotosErrorKind::from_wire(None, Some("denied"), Some("refused"), "fallback"),
            PhotosErrorKind::Denied("refused".into())
        );
        assert_eq!(
            PhotosErrorKind::from_wire(Some(14_000_011), Some("failed"), Some("inner"), "fallback"),
            PhotosErrorKind::Failed("inner".into())
        );
    }

    #[test]
    fn resolves_access_state_from_availability_permission_and_asked() {
        assert_eq!(
            resolve_access_state(false, false, false),
            PhotosAccessState::Unavailable
        );
        assert_eq!(
            resolve_access_state(false, true, true),
            PhotosAccessState::Unavailable
        );
        assert_eq!(
            resolve_access_state(true, true, false),
            PhotosAccessState::Full
        );
        assert_eq!(
            resolve_access_state(true, true, true),
            PhotosAccessState::Full
        );
        assert_eq!(
            resolve_access_state(true, false, false),
            PhotosAccessState::NotDetermined
        );
        assert_eq!(
            resolve_access_state(true, false, true),
            PhotosAccessState::Denied
        );
    }

    #[test]
    fn normalizes_exif_degree_and_tag_orientations_and_filters_empty_ids() {
        for upright in [0, 1, 2, 3, 4, 180, 360, -180] {
            assert!(
                !orientation_swaps_axes(upright),
                "orientation {upright} must not swap"
            );
            assert_eq!(
                normalize_asset_dimensions(4000, 3000, upright),
                (4000, 3000)
            );
        }
        for rotated in [5, 6, 7, 8, 90, 270, -90, -270, 450] {
            assert!(
                orientation_swaps_axes(rotated),
                "orientation {rotated} must swap"
            );
            assert_eq!(
                normalize_asset_dimensions(4000, 3000, rotated),
                (3000, 4000)
            );
        }
        assert_eq!(normalize_asset_dimensions(-10, 500, 90), (500, 0));

        assert_eq!(
            normalize_asset(RawAsset {
                id: "file://media/Photo/1/IMG_1.jpg".into(),
                width: 4032,
                height: 3024,
                orientation: 90,
            }),
            Some((
                "file://media/Photo/1/IMG_1.jpg".into(),
                Size::new(DevicePixels(3024), DevicePixels(4032)),
            ))
        );
        assert_eq!(
            normalize_asset(RawAsset {
                id: String::new(),
                width: 100,
                height: 100,
                orientation: 0,
            }),
            None
        );
    }

    #[test]
    fn thumbnail_bounds_check_rejects_oversized_or_missing_dimensions() {
        assert_eq!(
            thumbnail_within_bounds(Some(256), Some(192), 256),
            Some((256, 192))
        );
        assert_eq!(thumbnail_within_bounds(Some(257), Some(192), 256), None);
        assert_eq!(thumbnail_within_bounds(Some(192), Some(300), 256), None);
        assert_eq!(thumbnail_within_bounds(Some(0), Some(128), 256), None);
        assert_eq!(thumbnail_within_bounds(None, Some(128), 256), None);
    }

    #[test]
    fn registry_isolates_sessions_hands_off_observer_and_cancels_dropped_futures() {
        let mut reg = PhotosRegistry::default();
        assert!(reg.claim_observer(10));
        assert!(!reg.claim_observer(20));
        assert_eq!(reg.observed_session(), Some(10));

        let (tx_a, mut fut_a) = OnceFuture::<Result<u32, &'static str>>::channel(|| Err("closed"));
        let (tx_b, mut fut_b) = OnceFuture::<Result<u32, &'static str>>::channel(|| Err("closed"));
        let id_a = reg.insert(10, tx_a).unwrap();
        let id_b = reg.insert(20, tx_b).unwrap();
        assert_eq!(reg.active_count(), 2);

        let (drained, was_observing) = reg.close_host_session(10);
        assert!(was_observing);
        assert_eq!(drained.len(), 1);
        assert_eq!(reg.observed_session(), None);
        assert_eq!(reg.active_count(), 1);
        drop(drained);

        let waker_hits = Arc::new(CounterWake(AtomicUsize::new(0)));
        let waker = Waker::from(waker_hits.clone());
        let mut cx = Context::from_waker(&waker);
        assert_eq!(
            Pin::new(&mut fut_a).poll(&mut cx),
            Poll::Ready(Err("closed"))
        );
        assert_eq!(Pin::new(&mut fut_b).poll(&mut cx), Poll::Pending);

        // Surviving session 20 can now claim observation and still receives its reply.
        assert!(reg.claim_observer(20));
        // Wrong session id or wrong predicate must NOT steal or drop session 20's entry.
        assert!(reg.take_matching(10, id_b, |_| true).is_none());
        assert!(reg.take_matching(20, id_b, |_| false).is_none());
        assert_eq!(reg.active_count(), 1);
        reg.take_matching(20, id_b, |_| true).unwrap().send(Ok(99));
        assert_eq!(Pin::new(&mut fut_b).poll(&mut cx), Poll::Ready(Ok(99)));
        assert!(reg.take(id_a).is_none());

        // Release observer allows retry / re-claim; set_observer records ArkTS-initiated owner.
        reg.release_observer(10); // wrong owner is a no-op
        assert_eq!(reg.observed_session(), Some(20));
        reg.release_observer(20);
        assert_eq!(reg.observed_session(), None);
        reg.set_observer(30);
        assert_eq!(reg.observed_session(), Some(30));
        reg.set_observer(40); // ArkTS confirms authoritative observer owner across windows
        assert_eq!(reg.observed_session(), Some(40));
        let (_, was_observing_40) = reg.close_host_session(40);
        assert!(was_observing_40);
        assert_eq!(reg.observed_session(), None);

        // Dropping a pending CancellableFuture triggers its cancellation hook once;
        // resolving a future suppresses the cancellation hook.
        let cancelled = Arc::new(AtomicBool::new(false));
        let flag = cancelled.clone();
        let (_tx_c, inner_c) = OnceFuture::<u32>::channel(|| 0);
        let fut_c = CancellableFuture::new(inner_c, move || {
            flag.store(true, Ordering::SeqCst);
        });
        drop(fut_c);
        assert!(cancelled.load(Ordering::SeqCst));

        let cancelled_after_ready = Arc::new(AtomicBool::new(false));
        let flag2 = cancelled_after_ready.clone();
        let (tx_d, inner_d) = OnceFuture::<u32>::channel(|| 0);
        let mut fut_d = CancellableFuture::new(inner_d, move || {
            flag2.store(true, Ordering::SeqCst);
        });
        tx_d.send(7);
        assert_eq!(Pin::new(&mut fut_d).poll(&mut cx), Poll::Ready(7));
        drop(fut_d);
        assert!(!cancelled_after_ready.load(Ordering::SeqCst));
    }
}
