//! GPU views (`MountItem::GpuView`): app-authored `wgpu` renderers
//! (`nsh_gpu::GpuRenderer`) run on a surface-owned render thread and present
//! premultiplied RGBA frames under the view's children, clipped to its rounded
//! corners.
//!
//! Pure geometry/pixel helpers compile on host targets for unit tests; the
//! OHOS `wgpu` runtime is gated behind the optional `gpu` Cargo feature.

#[cfg(any(not(target_env = "ohos"), feature = "gpu"))]
mod helpers {
    use nsh_core::Rgba;

    /// Maximum pixel dimension of a rendered GPU view frame on either axis.
    pub(crate) const MAX_GPU_SIDE: u32 = 4096;

    /// `wgpu` texture-to-buffer copy row alignment in bytes.
    pub(crate) const COPY_BYTES_PER_ROW_ALIGNMENT: u32 = 256;

    /// Computes the pixel dimensions and effective scale for a GPU view of
    /// `width × height` vp at display `scale`, clamping the longest side to
    /// [`MAX_GPU_SIDE`].
    pub(crate) fn target_pixels(width: f32, height: f32, scale: f32) -> ((u32, u32), f32) {
        if !width.is_finite() || !height.is_finite() || !scale.is_finite() {
            return ((0, 0), 0.0);
        }
        let scale = scale.max(0.0);
        if width <= 0.0 || height <= 0.0 || scale <= 0.0 {
            return ((0, 0), scale);
        }
        let mut effective_scale = scale;
        let max_side = width.max(height) * effective_scale;
        if max_side > MAX_GPU_SIDE as f32 {
            effective_scale *= MAX_GPU_SIDE as f32 / max_side;
        }
        let px_w = (width * effective_scale).round().max(0.0) as u32;
        let px_h = (height * effective_scale).round().max(0.0) as u32;
        if px_w == 0 || px_h == 0 {
            return ((0, 0), effective_scale);
        }
        ((px_w, px_h), effective_scale)
    }

    /// Returns the 256-byte-aligned row stride in bytes for an RGBA8 image of `width` pixels.
    pub(crate) fn aligned_stride(width: u32) -> u32 {
        let raw = width.saturating_mul(4);
        raw.div_ceil(COPY_BYTES_PER_ROW_ALIGNMENT)
            .saturating_mul(COPY_BYTES_PER_ROW_ALIGNMENT)
    }

    /// Copies `height` rows of `width * 4` RGBA bytes from `src` (row step `stride`)
    /// into tightly packed `dst` (`width * height * 4` bytes).
    pub(crate) fn copy_strided_rgba(
        src: &[u8],
        width: u32,
        height: u32,
        stride: u32,
        dst: &mut [u8],
    ) -> bool {
        let row_bytes = (width as usize).saturating_mul(4);
        let stride = stride as usize;
        let height = height as usize;
        let expected_dst = row_bytes.saturating_mul(height);
        if row_bytes == 0 || height == 0 || stride < row_bytes || dst.len() != expected_dst {
            return false;
        }
        let needed_src = if height == 1 {
            row_bytes
        } else {
            stride.saturating_mul(height - 1).saturating_add(row_bytes)
        };
        if src.len() < needed_src {
            return false;
        }
        if stride == row_bytes {
            dst.copy_from_slice(&src[..expected_dst]);
            return true;
        }
        for row in 0..height {
            let src_start = row * stride;
            let dst_start = row * row_bytes;
            dst[dst_start..dst_start + row_bytes]
                .copy_from_slice(&src[src_start..src_start + row_bytes]);
        }
        true
    }

    /// Converts an animator color (`0xAARRGGBB`) to NSH's normalized `Rgba`.
    pub(crate) fn argb_to_rgba(argb: u32) -> Rgba {
        nsh_core::color::rgba(argb.rotate_left(8))
    }
}

#[cfg(all(target_env = "ohos", feature = "gpu"))]
use helpers::{aligned_stride, argb_to_rgba, copy_strided_rgba, target_pixels};

#[cfg(all(target_env = "ohos", not(feature = "gpu")))]
mod runtime {
    use std::{rc::Rc, sync::Arc};

    use nsh_core::{JsonValue, NodeId, animation::AnimatedPropValue, gpu::GpuSource};

    use crate::{
        app::{frame_rate::FrameRate, runtime::Dispatcher},
        render::node::{Node, Result},
    };

    /// No-op GPU view coordinator when built without the `gpu` feature.
    pub(crate) struct GpuViews;

    impl GpuViews {
        pub(crate) fn new(_dispatcher: std::sync::Weak<Dispatcher>, _rate: Arc<FrameRate>) -> Self {
            Self
        }

        pub(crate) fn set(&self, _owner: &Rc<Node>, source: Option<GpuSource>) -> Result<()> {
            if source.is_some() {
                static WARNED: std::sync::atomic::AtomicBool =
                    std::sync::atomic::AtomicBool::new(false);
                if !WARNED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                    log::warn!(
                        "nsh: GpuView requires the `gpu` feature on nsh-platform-harmonyos; \
                         rendering container children only"
                    );
                }
            }
            Ok(())
        }

        pub(crate) fn contains(&self, _id: NodeId) -> bool {
            false
        }

        pub(crate) fn set_props(
            &self,
            _id: NodeId,
            _props: &[(Arc<str>, Option<JsonValue>)],
        ) -> bool {
            false
        }

        pub(crate) fn set_animated(
            &self,
            _id: NodeId,
            _name: &str,
            _value: AnimatedPropValue,
        ) -> bool {
            false
        }

        pub(crate) fn remove(&self, _id: NodeId) {}

        pub(crate) fn reveal(&self) {}

        pub(crate) fn frame(&self) -> Result<bool> {
            Ok(false)
        }

        pub(crate) fn collect(&self) -> Result<()> {
            Ok(())
        }

        pub(crate) fn close(&self) -> Result<()> {
            Ok(())
        }
    }
}

#[cfg(all(target_env = "ohos", feature = "gpu"))]
mod runtime {
    use std::{
        cell::RefCell,
        ffi::c_void,
        future::Future,
        marker::PhantomData,
        pin::pin,
        rc::{Rc, Weak},
        sync::{
            Arc, Mutex, PoisonError,
            atomic::{AtomicBool, AtomicU8, Ordering},
            mpsc,
        },
        task::{Context, Poll, Waker},
        time::Instant,
    };

    use khronos_egl as egl;
    use nsh_core::{
        EventKind, EventPayload, JsonValue, NodeId, Rgba, animation::AnimatedPropValue,
        gpu::GpuSource,
    };
    use nsh_gpu::{GpuContext, GpuEvent, GpuFrame, GpuFrameParts, GpuRenderer, wgpu};
    use ohos_drawing_binding::{Bitmap, BitmapFormat};
    use rustc_hash::FxHashMap;

    use super::{aligned_stride, argb_to_rgba, copy_strided_rgba, target_pixels};
    use crate::{
        app::{
            frame_rate::{FrameRate, Vote},
            runtime::{Dispatcher, Message},
        },
        render::node::{Node, Result},
    };

    fn block_on<F: Future>(future: F) -> F::Output {
        let mut future = pin!(future);
        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);
        loop {
            if let Poll::Ready(output) = future.as_mut().poll(&mut cx) {
                return output;
            }
            std::thread::yield_now();
        }
    }

    /// Minimal thread-confined EGL 1.5 / GLES 3.x pbuffer context for the
    /// `wgpu` GLES fallback. Never calls `eglTerminate` on the shared
    /// `EGL_DEFAULT_DISPLAY` so ArkUI Rosen and the GLES shader compositor
    /// keep their contexts intact.
    struct EglContext {
        egl: egl::Instance<egl::Static>,
        display: egl::Display,
        context: egl::Context,
        surface: egl::Surface,
        _not_send: PhantomData<Rc<()>>,
    }

    impl EglContext {
        fn new() -> Option<Self> {
            let egl = egl::Instance::new(egl::Static);
            if egl.bind_api(egl::OPENGL_ES_API).is_err() {
                return None;
            }
            // SAFETY: EGL_DEFAULT_DISPLAY is the platform's default display sentinel.
            let display = unsafe { egl.get_display(egl::DEFAULT_DISPLAY) }?;
            egl.initialize(display).ok()?;
            let choose = |renderable| {
                egl.choose_first_config(
                    display,
                    &[
                        egl::SURFACE_TYPE,
                        egl::PBUFFER_BIT,
                        egl::RENDERABLE_TYPE,
                        renderable,
                        egl::RED_SIZE,
                        8,
                        egl::GREEN_SIZE,
                        8,
                        egl::BLUE_SIZE,
                        8,
                        egl::ALPHA_SIZE,
                        8,
                        egl::NONE,
                    ],
                )
                .ok()
                .flatten()
            };
            // EGL_OPENGL_ES3_BIT_KHR (0x0040), falling back to ES2 bit when needed.
            let config = choose(0x0040).or_else(|| choose(egl::OPENGL_ES2_BIT))?;
            let surface = egl
                .create_pbuffer_surface(
                    display,
                    config,
                    &[egl::WIDTH, 1, egl::HEIGHT, 1, egl::NONE],
                )
                .ok()?;
            let mut context = None;
            for minor in [2, 1, 0] {
                if let Ok(ctx) = egl.create_context(
                    display,
                    config,
                    None,
                    &[
                        egl::CONTEXT_MAJOR_VERSION,
                        3,
                        egl::CONTEXT_MINOR_VERSION,
                        minor,
                        egl::NONE,
                    ],
                ) {
                    context = Some(ctx);
                    break;
                }
            }
            let Some(context) = context else {
                let _ = egl.destroy_surface(display, surface);
                return None;
            };
            if egl
                .make_current(display, Some(surface), Some(surface), Some(context))
                .is_err()
            {
                let _ = egl.destroy_context(display, context);
                let _ = egl.destroy_surface(display, surface);
                return None;
            }
            Some(Self {
                egl,
                display,
                context,
                surface,
                _not_send: PhantomData,
            })
        }

        fn proc_address(&self, name: &str) -> *const c_void {
            self.egl
                .get_proc_address(name)
                .map_or(std::ptr::null(), |f| f as *const c_void)
        }
    }

    impl Drop for EglContext {
        fn drop(&mut self) {
            let _ = self.egl.make_current(self.display, None, None, None);
            let _ = self.egl.destroy_surface(self.display, self.surface);
            let _ = self.egl.destroy_context(self.display, self.context);
            // Do NOT terminate `self.display`: `EGL_DEFAULT_DISPLAY` is shared
            // with ArkUI Rosen and the GLES shader compositor.
        }
    }

    /// GPU device owned exclusively by the `nsh-gpu-views` render thread.
    /// Declaration order guarantees `device` and `queue` drop BEFORE `_egl`
    /// while the EGL context is still current on this thread.
    struct Device {
        device: wgpu::Device,
        queue: wgpu::Queue,
        _egl: Option<EglContext>,
    }

    fn request_device(adapter: &wgpu::Adapter, egl: Option<EglContext>) -> Option<Device> {
        let descriptor = wgpu::DeviceDescriptor {
            label: Some("nsh GPU views"),
            required_features: adapter.features() - wgpu::Features::all_experimental_mask(),
            required_limits: adapter.limits(),
            ..Default::default()
        };
        match block_on(adapter.request_device(&descriptor)) {
            Ok((device, queue)) => {
                device.on_uncaptured_error(Arc::new(|err: wgpu::Error| {
                    log::warn!("OHOS GPU views: {err}");
                }));
                log::info!("OHOS GPU views: {:?}", adapter.get_info());
                Some(Device {
                    device,
                    queue,
                    _egl: egl,
                })
            }
            Err(err) => {
                log::warn!(
                    "OHOS GPU views: request_device failed on {:?} ({err})",
                    adapter.get_info().backend
                );
                None
            }
        }
    }

    /// Opens a native HarmonyOS Vulkan device via `libvulkan.so` (`ash::Entry::load()`
    /// in `wgpu 29` tries `libvulkan.so.1`, which is absent on OHOS).
    fn open_vulkan_device() -> Option<Device> {
        // SAFETY: loads the system Vulkan loader shared library if available.
        let entry = match unsafe { ash::Entry::load_from("libvulkan.so") } {
            Ok(entry) => entry,
            Err(err) => {
                log::debug!("OHOS GPU views: libvulkan.so unavailable ({err})");
                return None;
            }
        };
        // SAFETY: `entry` was loaded from `libvulkan.so`.
        let instance_api_version = match unsafe { entry.try_enumerate_instance_version() } {
            Ok(Some(version)) => version,
            Ok(None) => ash::vk::API_VERSION_1_0,
            Err(err) => {
                log::debug!("OHOS GPU views: vkEnumerateInstanceVersion failed ({err})");
                return None;
            }
        };
        let flags = wgpu::InstanceFlags::empty().with_env();
        let extensions = match wgpu::hal::vulkan::Instance::desired_extensions(
            &entry,
            instance_api_version,
            flags,
        ) {
            Ok(ext) => ext,
            Err(err) => {
                log::debug!("OHOS GPU views: Vulkan extension query failed ({err})");
                return None;
            }
        };
        let api_version = if instance_api_version < ash::vk::API_VERSION_1_1 {
            ash::vk::API_VERSION_1_0
        } else {
            ash::vk::API_VERSION_1_3
        };
        let app_info = ash::vk::ApplicationInfo::default()
            .application_name(c"nsh-gpu-views")
            .application_version(1)
            .engine_name(c"wgpu-hal")
            .engine_version(2)
            .api_version(api_version);
        let ext_ptrs: Vec<*const std::ffi::c_char> =
            extensions.iter().map(|ext| ext.as_ptr()).collect();
        let create_info = ash::vk::InstanceCreateInfo::default()
            .application_info(&app_info)
            .enabled_extension_names(&ext_ptrs);
        // SAFETY: `create_info` references stack-local `app_info` and `ext_ptrs` for this call.
        let raw_instance = match unsafe { entry.create_instance(&create_info, None) } {
            Ok(inst) => inst,
            Err(err) => {
                log::debug!("OHOS GPU views: vkCreateInstance failed ({err})");
                return None;
            }
        };
        // SAFETY: `raw_instance` was created from `entry` with `extensions` and `api_version`;
        // `drop_callback` is `None` so `wgpu-hal` owns destroying `raw_instance`.
        let hal_instance = match unsafe {
            wgpu::hal::vulkan::Instance::from_raw(
                entry,
                raw_instance,
                instance_api_version,
                0,
                None,
                extensions,
                flags,
                wgpu::MemoryBudgetThresholds::default(),
                false,
                None,
            )
        } {
            Ok(inst) => inst,
            Err(err) => {
                log::debug!("OHOS GPU views: wgpu-hal Vulkan init failed ({err})");
                return None;
            }
        };
        // SAFETY: `hal_instance` is a valid `wgpu_hal::vulkan::Instance`.
        let instance = unsafe { wgpu::Instance::from_hal::<wgpu::hal::api::Vulkan>(hal_instance) };
        let adapter = match block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        })) {
            Ok(adapter) => adapter,
            Err(err) => {
                log::debug!("OHOS GPU views: no Vulkan adapter ({err})");
                return None;
            }
        };
        request_device(&adapter, None)
    }

    /// Opens an OpenGL ES 3.x fallback device on a thread-local EGL pbuffer context.
    fn open_gles_device() -> Option<Device> {
        let egl = EglContext::new()?;
        // SAFETY: `egl`'s OpenGL ES 3.x context is current on this render thread
        // and stays current until all returned `wgpu` objects drop before `egl`.
        let exposed = unsafe {
            wgpu::hal::gles::Adapter::new_external(
                |name| egl.proc_address(name),
                wgpu::GlBackendOptions::default(),
            )
        }?;
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::empty(),
            flags: wgpu::InstanceFlags::empty().with_env(),
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        // SAFETY: `exposed` is a valid `wgpu_hal::gles::Adapter` created on this thread.
        let adapter = unsafe { instance.create_adapter_from_hal::<wgpu::hal::api::Gles>(exposed) };
        request_device(&adapter, Some(egl))
    }

    fn open_device() -> Option<Device> {
        if let Some(device) = open_vulkan_device() {
            return Some(device);
        }
        if let Some(device) = open_gles_device() {
            return Some(device);
        }
        log::warn!("OHOS GPU views: no Vulkan or OpenGL ES adapter available; they draw nothing");
        None
    }

    mod slot_state {
        pub(super) const IDLE: u8 = 0;
        pub(super) const MAPPING: u8 = 1;
        pub(super) const MAPPED: u8 = 2;
        pub(super) const FAILED: u8 = 3;
    }

    struct ReadbackSlot {
        buffer: wgpu::Buffer,
        state: Arc<AtomicU8>,
        serial: u64,
    }

    struct ReadbackTarget {
        width: u32,
        height: u32,
        stride: u32,
        _texture: wgpu::Texture,
        view: wgpu::TextureView,
        slots: [ReadbackSlot; 2],
        next_serial: u64,
        collected_serial: u64,
    }

    impl ReadbackTarget {
        const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

        fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
            let stride = aligned_stride(width);
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("nsh GPU view target"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: Self::FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let byte_len = u64::from(stride) * u64::from(height);
            let make_slot = |idx: usize| ReadbackSlot {
                buffer: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(if idx == 0 {
                        "nsh GPU view readback 0"
                    } else {
                        "nsh GPU view readback 1"
                    }),
                    size: byte_len,
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }),
                state: Arc::new(AtomicU8::new(slot_state::IDLE)),
                serial: 0,
            };
            Self {
                width,
                height,
                stride,
                _texture: texture,
                view,
                slots: [make_slot(0), make_slot(1)],
                next_serial: 0,
                collected_serial: 0,
            }
        }

        fn has_pending(&self) -> bool {
            self.slots
                .iter()
                .any(|slot| slot.state.load(Ordering::Acquire) == slot_state::MAPPING)
        }

        fn free_slot(&mut self) -> Option<usize> {
            for (i, slot) in self.slots.iter().enumerate() {
                match slot.state.load(Ordering::Acquire) {
                    slot_state::IDLE => return Some(i),
                    slot_state::FAILED => {
                        slot.state.store(slot_state::IDLE, Ordering::Release);
                        return Some(i);
                    }
                    _ => {}
                }
            }
            None
        }

        fn collect(&mut self) -> Option<ReadyFrame> {
            let mut newest: Option<usize> = None;
            for (i, slot) in self.slots.iter().enumerate() {
                match slot.state.load(Ordering::Acquire) {
                    slot_state::MAPPED
                        if newest.is_none_or(|n| self.slots[n].serial < slot.serial) =>
                    {
                        newest = Some(i);
                    }
                    slot_state::FAILED => slot.state.store(slot_state::IDLE, Ordering::Release),
                    _ => {}
                }
            }
            let idx = newest?;
            let chosen_serial = self.slots[idx].serial;
            let frame = if chosen_serial > self.collected_serial {
                let mapped = self.slots[idx].buffer.slice(..).get_mapped_range();
                let mut pixels = vec![0u8; (self.width as usize) * (self.height as usize) * 4];
                let copied =
                    copy_strided_rgba(&mapped, self.width, self.height, self.stride, &mut pixels);
                drop(mapped);
                if copied {
                    self.collected_serial = chosen_serial;
                    Some(ReadyFrame {
                        width: self.width,
                        height: self.height,
                        pixels,
                    })
                } else {
                    None
                }
            } else {
                None
            };
            for slot in &self.slots {
                if slot.serial <= chosen_serial
                    && slot.state.load(Ordering::Acquire) == slot_state::MAPPED
                {
                    slot.buffer.unmap();
                    slot.state.store(slot_state::IDLE, Ordering::Release);
                }
            }
            frame
        }
    }

    struct ReadyFrame {
        width: u32,
        height: u32,
        pixels: Vec<u8>,
    }

    enum FrameUpdate {
        Frame(ReadyFrame),
        Clear,
    }

    #[derive(Default)]
    struct Shared {
        due: AtomicBool,
        hidden: AtomicBool,
        pending_readback: AtomicBool,
    }

    #[derive(Default)]
    struct Outbox {
        frames: FxHashMap<NodeId, FrameUpdate>,
        events: Vec<(NodeId, Arc<str>, JsonValue)>,
    }

    enum Command {
        Set(NodeId, Arc<Shared>, Option<GpuSource>),
        Props(NodeId, Vec<(Arc<str>, Option<JsonValue>)>),
        Number(NodeId, Arc<str>, f64),
        Color(NodeId, Arc<str>, Rgba),
        Size(NodeId, (u32, u32), f32),
        Remove(NodeId),
        Frame,
    }

    struct RenderView {
        shared: Arc<Shared>,
        renderer: Option<Box<dyn GpuRenderer>>,
        prepared: bool,
        made: Instant,
        pixels: (u32, u32),
        scale: f32,
        dirty: bool,
        has_presented: bool,
        target: Option<ReadbackTarget>,
    }

    impl RenderView {
        fn update_flags(&self) {
            let due = self.renderer.is_some()
                && (self.dirty || self.renderer.as_ref().is_some_and(|r| r.animating()));
            self.shared.due.store(due, Ordering::Release);
            let pending = self
                .target
                .as_ref()
                .is_some_and(ReadbackTarget::has_pending);
            self.shared
                .pending_readback
                .store(pending, Ordering::Release);
        }
    }

    fn has_area((w, h): (u32, u32)) -> bool {
        w > 0 && h > 0
    }

    fn run_worker(
        rx: mpsc::Receiver<Command>,
        outbox: Arc<Mutex<Outbox>>,
        dispatcher: std::sync::Weak<Dispatcher>,
    ) {
        let device = open_device();
        let mut views: FxHashMap<NodeId, RenderView> = FxHashMap::default();
        while let Ok(first) = rx.recv() {
            let mut want_frame = false;
            for command in std::iter::once(first).chain(rx.try_iter()) {
                want_frame |= apply_command(&mut views, device.as_ref(), command, &outbox);
            }
            let Some(device) = device.as_ref() else {
                for view in views.values() {
                    view.shared.due.store(false, Ordering::Release);
                    view.shared.pending_readback.store(false, Ordering::Release);
                }
                continue;
            };
            if !want_frame {
                continue;
            }
            let mut woke = false;
            let _ = device.device.poll(wgpu::PollType::Poll);
            woke |= collect_all(&mut views, &outbox);
            let mut submitted_any = false;
            let mut events = Vec::new();
            for (&id, view) in &mut views {
                if render_view(device, id, view, &outbox, |ev| {
                    events.push((id, ev.name, ev.data));
                }) {
                    submitted_any = true;
                }
            }
            if submitted_any {
                let _ = device.device.poll(wgpu::PollType::Poll);
                woke |= collect_all(&mut views, &outbox);
            }
            for view in views.values() {
                view.update_flags();
            }
            if !events.is_empty() {
                outbox
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .events
                    .extend(events);
                woke = true;
            }
            if woke && let Some(route) = dispatcher.upgrade() {
                route.send(Message::Gpu);
            }
        }
        // Drop all renderers, textures, and buffers BEFORE `device` (and `_egl`).
        views.clear();
        drop(device);
    }

    fn collect_all(views: &mut FxHashMap<NodeId, RenderView>, outbox: &Mutex<Outbox>) -> bool {
        let mut ready = Vec::new();
        for (&id, view) in views.iter_mut() {
            if let Some(target) = view.target.as_mut()
                && let Some(frame) = target.collect()
            {
                view.has_presented = true;
                ready.push((id, FrameUpdate::Frame(frame)));
            }
        }
        if ready.is_empty() {
            return false;
        }
        let mut guard = outbox.lock().unwrap_or_else(PoisonError::into_inner);
        for (id, update) in ready {
            guard.frames.insert(id, update);
        }
        true
    }

    fn apply_command(
        views: &mut FxHashMap<NodeId, RenderView>,
        device: Option<&Device>,
        command: Command,
        outbox: &Mutex<Outbox>,
    ) -> bool {
        match command {
            Command::Set(id, shared, source) => {
                let renderer = source.as_ref().and_then(|s| {
                    let made = nsh_gpu::make_renderer(s);
                    if made.is_none() {
                        log::warn!("OHOS GPU views: view {id}'s renderer is no GPU renderer");
                    }
                    made
                });
                let view = views.entry(id).or_insert_with(|| RenderView {
                    shared,
                    renderer: None,
                    prepared: false,
                    made: Instant::now(),
                    pixels: (0, 0),
                    scale: 1.0,
                    dirty: true,
                    has_presented: false,
                    target: None,
                });
                view.renderer = renderer;
                view.prepared = false;
                view.made = Instant::now();
                view.dirty = true;
                if view.renderer.is_none() {
                    view.target = None;
                    if view.has_presented {
                        view.has_presented = false;
                        outbox
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .frames
                            .insert(id, FrameUpdate::Clear);
                    }
                } else if let (Some(device), Some(renderer)) = (device, view.renderer.as_mut()) {
                    renderer.prepare(&GpuContext::new(&device.device, &device.queue));
                    view.prepared = true;
                }
                view.update_flags();
            }
            Command::Props(id, props) => {
                if let Some(view) = views.get_mut(&id) {
                    if let Some(renderer) = view.renderer.as_mut() {
                        for (name, value) in &props {
                            renderer.set_prop(name, value.as_ref());
                        }
                    }
                    view.dirty = true;
                    view.update_flags();
                }
            }
            Command::Number(id, name, value) => {
                if let Some(view) = views.get_mut(&id) {
                    if let Some(renderer) = view.renderer.as_mut() {
                        renderer.set_animated_number(&name, value);
                    }
                    view.dirty = true;
                    view.update_flags();
                }
            }
            Command::Color(id, name, color) => {
                if let Some(view) = views.get_mut(&id) {
                    if let Some(renderer) = view.renderer.as_mut() {
                        renderer.set_animated_color(&name, color);
                    }
                    view.dirty = true;
                    view.update_flags();
                }
            }
            Command::Size(id, pixels, scale) => {
                if let Some(view) = views.get_mut(&id) {
                    view.pixels = pixels;
                    view.scale = scale;
                    view.dirty = true;
                    view.update_flags();
                    if !has_area(pixels) {
                        view.target = None;
                        if view.has_presented {
                            view.has_presented = false;
                            outbox
                                .lock()
                                .unwrap_or_else(PoisonError::into_inner)
                                .frames
                                .insert(id, FrameUpdate::Clear);
                            return true;
                        }
                    }
                }
            }
            Command::Remove(id) => {
                views.remove(&id);
                outbox
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .frames
                    .remove(&id);
            }
            Command::Frame => return true,
        }
        false
    }

    fn render_view(
        device: &Device,
        id: NodeId,
        view: &mut RenderView,
        outbox: &Mutex<Outbox>,
        mut emit: impl FnMut(GpuEvent),
    ) -> bool {
        if !has_area(view.pixels) {
            if view.dirty {
                view.target = None;
                view.dirty = false;
                if view.has_presented {
                    view.has_presented = false;
                    outbox
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .frames
                        .insert(id, FrameUpdate::Clear);
                }
            }
            return false;
        }
        let Some(renderer) = view.renderer.as_mut() else {
            return false;
        };
        if !view.prepared {
            renderer.prepare(&GpuContext::new(&device.device, &device.queue));
            view.prepared = true;
        }
        if (!view.dirty && !renderer.animating()) || view.shared.hidden.load(Ordering::Acquire) {
            return false;
        }
        let (width, height) = view.pixels;
        let target = match view.target.as_mut() {
            Some(existing) if existing.width == width && existing.height == height => existing,
            _ => view
                .target
                .insert(ReadbackTarget::new(&device.device, width, height)),
        };
        let Some(slot_idx) = target.free_slot() else {
            return false;
        };
        let mut encoder = device
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("nsh GPU view"),
            });
        let mut events = Vec::new();
        renderer.render(&mut GpuFrame::new(GpuFrameParts::new(
            &device.device,
            &device.queue,
            &target.view,
            ReadbackTarget::FORMAT,
            (width, height),
            view.scale,
            view.made.elapsed(),
            &mut encoder,
            &mut events,
        )));
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &target._texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &target.slots[slot_idx].buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(target.stride),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        device.queue.submit([encoder.finish()]);
        target.next_serial = target.next_serial.wrapping_add(1);
        let slot = &mut target.slots[slot_idx];
        slot.serial = target.next_serial;
        slot.state.store(slot_state::MAPPING, Ordering::Release);
        let flag = slot.state.clone();
        slot.buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |res| {
                let next = if res.is_ok() {
                    slot_state::MAPPED
                } else {
                    slot_state::FAILED
                };
                flag.store(next, Ordering::Release);
            });
        for event in events {
            emit(event);
        }
        view.dirty = false;
        true
    }

    struct WorkerHandle {
        tx: mpsc::Sender<Command>,
        thread: Option<std::thread::JoinHandle<()>>,
    }

    impl Drop for WorkerHandle {
        fn drop(&mut self) {
            let (tx, _) = mpsc::channel();
            drop(std::mem::replace(&mut self.tx, tx));
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }

    struct UiView {
        owner: Weak<Node>,
        shared: Arc<Shared>,
        pixels: (u32, u32),
        scale: f32,
    }

    impl UiView {
        fn wants_frame(&self) -> bool {
            let needs_render = self.shared.due.load(Ordering::Acquire)
                && !self.shared.hidden.load(Ordering::Acquire)
                && has_area(self.pixels);
            needs_render || self.shared.pending_readback.load(Ordering::Acquire)
        }
    }

    /// Surface-level coordinator for all mounted `MountItem::GpuView` nodes on the UI thread.
    pub(crate) struct GpuViews {
        dispatcher: std::sync::Weak<Dispatcher>,
        outbox: Arc<Mutex<Outbox>>,
        worker: RefCell<Option<WorkerHandle>>,
        views: RefCell<FxHashMap<NodeId, UiView>>,
        vote: RefCell<Vote>,
    }

    impl GpuViews {
        pub(crate) fn new(dispatcher: std::sync::Weak<Dispatcher>, rate: Arc<FrameRate>) -> Self {
            Self {
                dispatcher,
                outbox: Arc::default(),
                worker: RefCell::default(),
                views: RefCell::default(),
                vote: RefCell::new(rate.vote()),
            }
        }

        fn send(&self, command: Command) {
            let mut slot = self.worker.borrow_mut();
            let worker = slot.get_or_insert_with(|| {
                let (tx, rx) = mpsc::channel();
                let outbox = self.outbox.clone();
                let dispatcher = self.dispatcher.clone();
                let thread = std::thread::Builder::new()
                    .name("nsh-gpu-views".into())
                    .spawn(move || run_worker(rx, outbox, dispatcher))
                    .map_err(|err| {
                        log::warn!("OHOS GPU views: failed to spawn render thread ({err})");
                    })
                    .ok();
                WorkerHandle { tx, thread }
            });
            let _ = worker.tx.send(command);
        }

        pub(crate) fn set(&self, owner: &Rc<Node>, source: Option<GpuSource>) -> Result<()> {
            let id = owner.id;
            let shared = {
                let mut views = self.views.borrow_mut();
                let entry = views.entry(id).or_insert_with(|| UiView {
                    owner: Rc::downgrade(owner),
                    shared: Arc::default(),
                    pixels: (0, 0),
                    scale: 0.0,
                });
                entry.owner = Rc::downgrade(owner);
                entry.shared.due.store(source.is_some(), Ordering::Release);
                entry.shared.clone()
            };
            owner.gpu_view.set(source.is_some());
            if source.is_some() {
                if owner.batch_created.get() {
                    owner.paint_deferred.set(true);
                } else {
                    owner.enable_drawing()?;
                }
            } else {
                owner.gpu_bitmap.borrow_mut().take();
                owner.invalidate_paint()?;
                if owner.scene_active() {
                    owner.invalidate_scene();
                }
            }
            owner.invalidate_composites();
            self.send(Command::Set(id, shared, source));
            owner.animator.request_frame();
            Ok(())
        }

        pub(crate) fn contains(&self, id: NodeId) -> bool {
            self.views.borrow().contains_key(&id)
        }

        pub(crate) fn set_props(
            &self,
            id: NodeId,
            props: &[(Arc<str>, Option<JsonValue>)],
        ) -> bool {
            let owner = {
                let views = self.views.borrow();
                let Some(view) = views.get(&id) else {
                    return false;
                };
                if !props.is_empty() {
                    view.shared.due.store(true, Ordering::Release);
                }
                view.owner.upgrade()
            };
            if !props.is_empty() {
                self.send(Command::Props(id, props.to_vec()));
                if let Some(node) = owner {
                    node.animator.request_frame();
                }
            }
            true
        }

        pub(crate) fn set_animated(
            &self,
            id: NodeId,
            name: &str,
            value: AnimatedPropValue,
        ) -> bool {
            let owner = {
                let views = self.views.borrow();
                let Some(view) = views.get(&id) else {
                    return false;
                };
                view.shared.due.store(true, Ordering::Release);
                view.owner.upgrade()
            };
            let command = match value {
                AnimatedPropValue::Number(n) => Command::Number(id, name.into(), n),
                AnimatedPropValue::Color(argb) => {
                    Command::Color(id, name.into(), argb_to_rgba(argb))
                }
                _ => return true,
            };
            self.send(command);
            if let Some(node) = owner {
                node.animator.request_frame();
            }
            true
        }

        pub(crate) fn remove(&self, id: NodeId) {
            if let Some(view) = self.views.borrow_mut().remove(&id) {
                if let Some(owner) = view.owner.upgrade() {
                    owner.gpu_view.set(false);
                    owner.gpu_bitmap.borrow_mut().take();
                }
                if self.worker.borrow().is_some() {
                    self.send(Command::Remove(id));
                }
            }
        }

        pub(crate) fn reveal(&self) {
            if self.views.borrow().is_empty() {
                return;
            }
            let any_visible_due = self.sync_views();
            if any_visible_due && let Some(route) = self.dispatcher.upgrade() {
                route.request_frame();
            }
        }

        fn sync_views(&self) -> bool {
            let mut size_updates = Vec::new();
            let mut wants = false;
            let mut views = self.views.borrow_mut();
            views.retain(|&id, view| {
                let Some(node) = view.owner.upgrade() else {
                    return false;
                };
                let frame = node.frame.get();
                let scale = node.scale.get();
                let (pixels, effective_scale) = target_pixels(frame.width, frame.height, scale);
                if view.pixels != pixels || (view.scale - effective_scale).abs() > f32::EPSILON {
                    view.pixels = pixels;
                    view.scale = effective_scale;
                    view.shared.due.store(true, Ordering::Release);
                    size_updates.push((id, pixels, effective_scale));
                }
                let hidden = !node.paint_visible()
                    || node.in_culled_subtree.get()
                    || !crate::render::shader::in_sight(&node);
                view.shared.hidden.store(hidden, Ordering::Release);
                wants |= view.wants_frame();
                true
            });
            drop(views);
            for (id, pixels, scale) in size_updates {
                self.send(Command::Size(id, pixels, scale));
            }
            wants
        }

        pub(crate) fn frame(&self) -> Result<bool> {
            if self.views.borrow().is_empty() {
                self.update_vote(false);
                return Ok(false);
            }
            let wants = self.sync_views();
            self.collect()?;
            if wants {
                self.send(Command::Frame);
            }
            let keep_ticking = wants || self.views.borrow().values().any(UiView::wants_frame);
            self.update_vote(keep_ticking);
            Ok(keep_ticking)
        }

        pub(crate) fn collect(&self) -> Result<()> {
            let (frames, events) = {
                let mut guard = self.outbox.lock().unwrap_or_else(PoisonError::into_inner);
                (
                    std::mem::take(&mut guard.frames),
                    std::mem::take(&mut guard.events),
                )
            };
            let mut control = None;
            for (id, update) in frames {
                let owner = self.views.borrow().get(&id).and_then(|v| v.owner.upgrade());
                let Some(node) = owner else {
                    continue;
                };
                match update {
                    FrameUpdate::Frame(frame) => {
                        let mut bitmap =
                            Bitmap::new(frame.width, frame.height, BitmapFormat::default());
                        let dst = bitmap.pixels_mut();
                        if dst.len() == frame.pixels.len() {
                            dst.copy_from_slice(&frame.pixels);
                            *node.gpu_bitmap.borrow_mut() = Some(bitmap);
                            if !node.batch_created.get() {
                                node.enable_drawing()?;
                            }
                            node.invalidate_paint()?;
                            if node.scene_active() {
                                node.invalidate_scene();
                            }
                        }
                    }
                    FrameUpdate::Clear => {
                        if node.gpu_bitmap.borrow_mut().take().is_some() {
                            node.invalidate_paint()?;
                            if node.scene_active() {
                                node.invalidate_scene();
                            }
                        }
                    }
                }
            }
            if !events.is_empty() {
                for (id, name, data) in events {
                    let ctrl = control.get_or_insert_with(|| {
                        self.views
                            .borrow()
                            .values()
                            .find_map(|v| v.owner.upgrade().map(|n| n.control.clone()))
                    });
                    if let Some(ctrl) = ctrl.as_ref() {
                        ctrl.dispatch_event(
                            id,
                            EventKind::NativeEvent,
                            EventPayload::Native { name, data },
                        );
                    }
                }
            }
            let keep_ticking = self.views.borrow().values().any(UiView::wants_frame);
            self.update_vote(keep_ticking);
            Ok(())
        }

        pub(crate) fn close(&self) -> Result<()> {
            self.update_vote(false);
            for view in self.views.borrow_mut().drain() {
                if let Some(owner) = view.1.owner.upgrade() {
                    owner.gpu_view.set(false);
                    owner.gpu_bitmap.borrow_mut().take();
                }
            }
            // Drops `WorkerHandle`, closing the channel and joining the render thread.
            self.worker.borrow_mut().take();
            let mut guard = self.outbox.lock().unwrap_or_else(PoisonError::into_inner);
            guard.frames.clear();
            guard.events.clear();
            Ok(())
        }

        fn update_vote(&self, active: bool) {
            if self.vote.borrow_mut().update(active)
                && let Some(route) = self.dispatcher.upgrade()
            {
                route.request_frame();
            }
        }
    }
}

#[cfg(target_env = "ohos")]
pub(crate) use runtime::GpuViews;

#[cfg(test)]
mod tests {
    use super::helpers::*;

    #[test]
    fn target_pixels_clamps_to_max_side_and_rejects_empty_or_non_finite() {
        assert_eq!(target_pixels(0.0, 100.0, 2.0), ((0, 0), 2.0));
        assert_eq!(target_pixels(100.0, -5.0, 2.0), ((0, 0), 2.0));
        assert_eq!(target_pixels(f32::NAN, 100.0, 2.0), ((0, 0), 0.0));
        assert_eq!(target_pixels(200.0, 100.0, 2.0), ((400, 200), 2.0));

        let ((w, h), eff_scale) = target_pixels(3000.0, 1500.0, 2.0);
        assert_eq!((w, h), (MAX_GPU_SIDE, MAX_GPU_SIDE / 2));
        assert!((eff_scale - (MAX_GPU_SIDE as f32 / 3000.0)).abs() < 1e-4);
    }

    #[test]
    fn aligned_stride_rounds_up_to_256_bytes() {
        assert_eq!(aligned_stride(0), 0);
        assert_eq!(aligned_stride(1), 256);
        assert_eq!(aligned_stride(64), 256);
        assert_eq!(aligned_stride(65), 512);
    }

    #[test]
    fn copy_strided_rgba_unpacks_padded_rows_and_tight_rows() {
        // 2x2 image (row_bytes = 8) packed in 256-byte stride
        let stride = aligned_stride(2) as usize;
        let mut src = vec![0xAAu8; stride * 2];
        src[0..8].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
        src[stride..stride + 8].copy_from_slice(&[9, 10, 11, 12, 13, 14, 15, 16]);
        let mut dst = vec![0u8; 16];
        assert!(copy_strided_rgba(&src, 2, 2, stride as u32, &mut dst));
        assert_eq!(
            dst,
            vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]
        );

        // Tight stride fast-path
        let tight = vec![10, 20, 30, 40, 50, 60, 70, 80];
        let mut tight_dst = vec![0u8; 8];
        assert!(copy_strided_rgba(&tight, 2, 1, 8, &mut tight_dst));
        assert_eq!(tight_dst, tight);

        // Rejects undersized destination
        let mut too_small = vec![0u8; 4];
        assert!(!copy_strided_rgba(
            &src,
            2,
            2,
            stride as u32,
            &mut too_small
        ));
    }

    #[test]
    fn argb_to_rgba_converts_channel_order() {
        let red = argb_to_rgba(0xFF_FF_00_00);
        assert!((red.r - 1.0).abs() < 1e-5);
        assert!(red.g.abs() < 1e-5);
        assert!(red.b.abs() < 1e-5);
        assert!((red.a - 1.0).abs() < 1e-5);

        let semi_blue = argb_to_rgba(0x80_00_00_FF);
        assert!(semi_blue.r.abs() < 1e-5);
        assert!((semi_blue.b - 1.0).abs() < 1e-5);
        assert!((semi_blue.a - (128.0 / 255.0)).abs() < 1e-3);
    }
}
