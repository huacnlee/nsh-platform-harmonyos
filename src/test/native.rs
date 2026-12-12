//! The real device's input, and conversion from surface points to screen pixels.

use super::device::Device;
use nsh_core::{
    NodeId,
    geometry::{Bounds, Point, Points, Size},
};
use nsh_dev::{
    DevServer,
    protocol::{SceneQuery, TestStep},
};
use nsh_testing::agent::{Key, Native, SystemName};
use serde::de::DeserializeOwned;
use std::{
    io::Cursor,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const ASK: Duration = Duration::from_secs(10);
const GEOMETRY_CACHE_TTL: Duration = Duration::from_millis(250);
/// HarmonyOS 2in1 SceneBoard intercepts OS pointer clicks within the outer ~5-6 vp
/// resize bezel of floating windows before ArkUI ever receives them.
const DESKTOP_RESIZE_BEZEL_VP: f32 = 6.0;

#[derive(Default)]
struct ClickClock {
    last_press_at: Option<Instant>,
    pending_overhead_ms: f64,
    last_uinput_ms: f64,
    press_step_start: Option<Instant>,
    step_settled_ms: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Geometry {
    pixels: [u32; 4],
    logical: [f32; 2],
    scale: f32,
}

impl Geometry {
    fn from_surface(pixels: [f32; 4], logical: [f32; 2]) -> Result<Self, String> {
        let [left, top, width, height] = pixels;
        if left < 0.0
            || top < 0.0
            || width <= 0.0
            || height <= 0.0
            || logical.iter().any(|v| !v.is_finite() || *v <= 0.0)
        {
            return Err("test surface has no usable screen rectangle".into());
        }
        let scale = width / logical[0];
        let vertical = height / logical[1];
        if !(0.25..=8.0).contains(&scale) || (scale - vertical).abs() > scale * 0.02 {
            return Err("surface changed size while reading device geometry".into());
        }
        Ok(Self {
            pixels: [
                left.round() as u32,
                top.round() as u32,
                width.round() as u32,
                height.round() as u32,
            ],
            logical,
            scale,
        })
    }

    fn point(self, point: Point<Points>) -> (i32, i32) {
        (
            (self.pixels[0] as f32 + point.x.0 * self.scale).round() as i32,
            (self.pixels[1] as f32 + point.y.0 * self.scale).round() as i32,
        )
    }
}

#[derive(Clone)]
pub(super) struct HdcNative {
    device: Arc<Device>,
    server: Arc<DevServer>,
    geometry: Arc<Mutex<Geometry>>,
    geometry_at: Arc<Mutex<Option<Instant>>>,
    target_window: Arc<Mutex<NodeId>>,
    is_desktop: Arc<Mutex<Option<bool>>>,
    held_touch: Arc<Mutex<Option<(i32, i32)>>>,
    click_clock: Arc<Mutex<ClickClock>>,
    recent_opening: Arc<Mutex<Option<(Instant, bool)>>>,
    error: Arc<Mutex<Option<String>>>,
    unanswered: Arc<Mutex<Option<String>>>,
}

impl HdcNative {
    pub(super) fn new(device: Arc<Device>, server: Arc<DevServer>) -> Self {
        Self {
            device,
            server,
            geometry: Arc::default(),
            geometry_at: Arc::default(),
            target_window: Arc::new(Mutex::new(nsh_core::ROOT_ID)),
            is_desktop: Arc::default(),
            held_touch: Arc::default(),
            click_clock: Arc::default(),
            recent_opening: Arc::default(),
            error: Arc::default(),
            unanswered: Arc::default(),
        }
    }

    pub(super) fn begin_press_step(&self) {
        let mut clock = self.click_clock.lock().unwrap_or_else(|e| e.into_inner());
        clock.press_step_start = Some(Instant::now());
        clock.step_settled_ms = 0.0;
    }

    pub(super) fn finish_press_step(&self) {
        let mut clock = self.click_clock.lock().unwrap_or_else(|e| e.into_inner());
        clock.press_step_start = None;
        clock.step_settled_ms = 0.0;
    }

    pub(super) fn refresh(&self) -> Result<(), String> {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            match self.read_geometry() {
                Ok(geometry) => {
                    *self.geometry.lock().unwrap_or_else(|e| e.into_inner()) = geometry;
                    *self.geometry_at.lock().unwrap_or_else(|e| e.into_inner()) =
                        Some(Instant::now());
                    return Ok(());
                }
                Err(error)
                    if Instant::now() >= deadline
                        || self
                            .device
                            .cancelled
                            .load(std::sync::atomic::Ordering::Acquire) =>
                {
                    return Err(error);
                }
                Err(_) => std::thread::sleep(Duration::from_millis(25)),
            }
        }
    }

    fn read_main_geometry(&self) -> Result<Geometry, String> {
        let geom: Option<([f32; 4], [f32; 2])> =
            self.ext_query(&format!("window_geom:{}", nsh_core::ROOT_ID))?;
        let (pixels, logical) = geom.ok_or("test surface is not laid out on screen")?;
        Geometry::from_surface(pixels, logical)
    }

    fn read_geometry(&self) -> Result<Geometry, String> {
        let target = *self.target_window.lock().unwrap_or_else(|e| e.into_inner());
        if target != nsh_core::ROOT_ID {
            let geom: Option<([f32; 4], [f32; 2])> =
                self.ext_query(&format!("window_geom:{target}"))?;
            let (pixels, logical) = geom.ok_or("target test window is not laid out on screen")?;
            return Geometry::from_surface(pixels, logical);
        }
        self.read_main_geometry()
    }

    fn ext_query<T: DeserializeOwned>(&self, spec: &str) -> Result<T, String> {
        if self
            .device
            .cancelled
            .load(std::sync::atomic::Ordering::Acquire)
        {
            return Err("test run interrupted".into());
        }
        let value = self.step(TestStep::Press {
            selector: format!("__nsh_test__:{spec}"),
        })?;
        serde_json::from_value(value).map_err(|e| format!("invalid native test reply: {e}"))
    }

    fn crop_screen(&self, geometry: Geometry) -> Result<Vec<u8>, String> {
        let bytes = self
            .device
            .artifact("png", &["uitest", "screenCap"])
            .map_err(|e| format!("{e:#}"))?;
        let image = image::load_from_memory(&bytes).map_err(|e| e.to_string())?;
        let [x, y, width, height] = geometry.pixels;
        if width == 0
            || height == 0
            || x.saturating_add(width) > image.width()
            || y.saturating_add(height) > image.height()
        {
            return Err("the test surface moved outside the captured screen".into());
        }
        let mut output = Cursor::new(Vec::new());
        image
            .crop_imm(x, y, width, height)
            .write_to(&mut output, image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        Ok(output.into_inner())
    }

    pub(super) fn take_error(&self) -> Option<String> {
        self.error.lock().unwrap_or_else(|e| e.into_inner()).take()
    }

    fn track<T: Default>(&self, result: Result<T, String>) -> T {
        match result {
            Ok(value) => value,
            Err(error) => {
                self.error
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get_or_insert(error);
                T::default()
            }
        }
    }

    fn step(&self, step: TestStep) -> Result<serde_json::Value, String> {
        let result = self.server.step(step, ASK);
        if let Err(error) = &result
            && (error.contains("did not take the step") || error == "the host left")
        {
            self.unanswered
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get_or_insert_with(|| error.clone());
        }
        result
    }

    fn query<T: DeserializeOwned>(&self, query: SceneQuery) -> Result<T, String> {
        if self
            .device
            .cancelled
            .load(std::sync::atomic::Ordering::Acquire)
        {
            return Err("test run interrupted".into());
        }
        let value = self.step(TestStep::Scene { query })?;
        serde_json::from_value(value).map_err(|e| format!("invalid native scene reply: {e}"))
    }

    fn geometry(&self) -> Geometry {
        if let Some(at) = *self.geometry_at.lock().unwrap_or_else(|e| e.into_inner())
            && at.elapsed() < GEOMETRY_CACHE_TTL
        {
            return *self.geometry.lock().unwrap_or_else(|e| e.into_inner());
        }
        if let Ok(geometry) = self.read_geometry() {
            *self.geometry.lock().unwrap_or_else(|e| e.into_inner()) = geometry;
            *self.geometry_at.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
            return geometry;
        }
        *self.geometry.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn invalidate_geometry(&self) {
        *self.geometry_at.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    fn record_rpc_overhead(&self, elapsed: Duration) {
        let mut clock = self.click_clock.lock().unwrap_or_else(|e| e.into_inner());
        if clock
            .last_press_at
            .is_some_and(|at| at.elapsed() < Duration::from_secs(2))
        {
            clock.pending_overhead_ms += elapsed.as_secs_f64() * 1000.0;
        }
    }

    fn shell(&self, args: &[&str]) -> Result<(), String> {
        self.device
            .shell(args)
            .map(|_| ())
            .map_err(|e| format!("{e:#}"))
    }

    fn press_at(&self, at: Point<Points>) -> Result<(), String> {
        let geom_start = Instant::now();
        let geometry = self.geometry();
        let geom_ms = geom_start.elapsed().as_secs_f64() * 1000.0;
        let desktop = self.mouse();
        let in_bezel = desktop
            && (at.x.0 < DESKTOP_RESIZE_BEZEL_VP
                || at.x.0 > geometry.logical[0] - DESKTOP_RESIZE_BEZEL_VP
                || at.y.0 > geometry.logical[1] - DESKTOP_RESIZE_BEZEL_VP);
        let adjust_ms = {
            let mut clock = self.click_clock.lock().unwrap_or_else(|e| e.into_inner());
            let pre_press_ms = clock
                .press_step_start
                .take()
                .map(|started| {
                    (started.elapsed().as_secs_f64() * 1000.0 - clock.step_settled_ms).max(0.0)
                })
                .unwrap_or(0.0);
            clock.step_settled_ms = 0.0;
            if clock
                .last_press_at
                .is_some_and(|at| at.elapsed() < Duration::from_secs(2))
            {
                let uinput_lead = if in_bezel {
                    0.0
                } else {
                    (clock.last_uinput_ms * 0.75).min(200.0)
                };
                let total = clock.pending_overhead_ms + pre_press_ms + geom_ms + uinput_lead;
                clock.pending_overhead_ms = 0.0;
                total
            } else {
                clock.pending_overhead_ms = 0.0;
                0.0
            }
        };
        if adjust_ms > 0.0 {
            let _ = self.ext_query::<serde_json::Value>(&format!("did_settle:{adjust_ms:.3}"));
        }
        let inject_start = Instant::now();
        let result = if in_bezel {
            let target = *self.target_window.lock().unwrap_or_else(|e| e.into_inner());
            self.ext_query::<serde_json::Value>(&format!(
                "press_bezel:{target},{},{}",
                at.x.0, at.y.0
            ))
            .map(drop)
        } else if desktop {
            let (x, y) = geometry.point(at);
            let (xs, ys) = (x.to_string(), y.to_string());
            self.shell(&[
                "uinput", "-M", "-m", &xs, &ys, &xs, &ys, "10", "--trace", "-c", "0",
            ])
        } else {
            let (x, y) = geometry.point(at);
            self.shell(&["uinput", "-T", "-c", &x.to_string(), &y.to_string()])
        };
        if result.is_ok() {
            let mut clock = self.click_clock.lock().unwrap_or_else(|e| e.into_inner());
            clock.last_press_at = Some(Instant::now());
            clock.pending_overhead_ms = 0.0;
            clock.last_uinput_ms = if in_bezel {
                0.0
            } else {
                inject_start.elapsed().as_secs_f64() * 1000.0
            };
        }
        result
    }

    fn bounds_query(&self, query: SceneQuery) -> Result<Option<Bounds<Points>>, String> {
        let bounds: Option<[f32; 4]> = self.query(query)?;
        Ok(bounds.map(|[x, y, w, h]| {
            Bounds::new(
                Point::new(Points(x), Points(y)),
                Size::new(Points(w), Points(h)),
            )
        }))
    }
}

impl Native for HdcNative {
    fn bounds(&self, id: NodeId) -> Option<Bounds<Points>> {
        let started = Instant::now();
        let target = *self.target_window.lock().unwrap_or_else(|e| e.into_inner());
        let out = if target != nsh_core::ROOT_ID {
            let b: Option<[f32; 4]> =
                self.track(self.ext_query(&format!("bounds_in:{target}:{id}")));
            b.map(|[x, y, w, h]| {
                Bounds::new(
                    Point::new(Points(x), Points(y)),
                    Size::new(Points(w), Points(h)),
                )
            })
        } else {
            self.track(self.bounds_query(SceneQuery::Bounds { id }))
        };
        self.record_rpc_overhead(started.elapsed());
        out
    }
    fn scroll_room(&self, id: NodeId, horizontal: bool) -> Option<(Points, Points)> {
        let flag = if horizontal { 1 } else { 0 };
        let room: Option<[f32; 2]> =
            self.track(self.ext_query(&format!("scroll_room:{id}:{flag}")));
        room.map(|[back, forward]| (Points(back), Points(forward)))
    }
    fn scroll_insets(&self, id: NodeId, horizontal: bool) -> (Points, Points) {
        let flag = if horizontal { 1 } else { 0 };
        let insets: [f32; 2] = self.track(self.ext_query(&format!("scroll_insets:{id}:{flag}")));
        (Points(insets[0]), Points(insets[1]))
    }
    fn target_window(&self, window: NodeId) -> Result<(), String> {
        if window != nsh_core::ROOT_ID {
            let geom: Option<([f32; 4], [f32; 2])> =
                self.ext_query(&format!("window_geom:{window}"))?;
            let (pixels, logical) = geom.ok_or("target window is not visible on screen")?;
            let parsed = Geometry::from_surface(pixels, logical)?;
            *self.target_window.lock().unwrap_or_else(|e| e.into_inner()) = window;
            *self.geometry.lock().unwrap_or_else(|e| e.into_inner()) = parsed;
            *self.geometry_at.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
            return Ok(());
        }
        *self.target_window.lock().unwrap_or_else(|e| e.into_inner()) = nsh_core::ROOT_ID;
        self.invalidate_geometry();
        let _ = self.geometry();
        Ok(())
    }
    fn window_state(
        &self,
        window: NodeId,
    ) -> Result<Option<nsh_core::desktop::WindowState>, String> {
        let id = if window == nsh_core::ROOT_ID {
            "main".to_owned()
        } else {
            window.to_string()
        };
        let value = self.step(TestStep::WindowState { id })?;
        decode_window_state_json(&value)
    }
    fn press_window_close(&self, window: NodeId) -> Result<(), String> {
        let id = if window == nsh_core::ROOT_ID {
            "main".to_owned()
        } else {
            window.to_string()
        };
        self.step(TestStep::PressWindowClose { id }).map(drop)
    }
    fn window_screenshot(&self, window: NodeId) -> Result<Vec<u8>, String> {
        if window == nsh_core::ROOT_ID {
            let logical: [f32; 2] = self.query(SceneQuery::Viewport)?;
            let pixels: Option<[f32; 4]> = self.query(SceneQuery::Bounds { id: u32::MAX })?;
            let pixels = pixels.ok_or("main window is not laid out on screen")?;
            let geom = Geometry::from_surface(pixels, logical)?;
            return self.crop_screen(geom);
        }
        let geom: Option<([f32; 4], [f32; 2])> =
            self.ext_query(&format!("window_geom:{window}"))?;
        let (pixels, logical) = geom.ok_or("window is not open on screen")?;
        self.crop_screen(Geometry::from_surface(pixels, logical)?)
    }
    fn mouse(&self) -> bool {
        let cached = *self.is_desktop.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(desktop) = cached {
            return desktop;
        }
        let desktop = self.ext_query::<bool>("is_desktop").unwrap_or(false);
        *self.is_desktop.lock().unwrap_or_else(|e| e.into_inner()) = Some(desktop);
        desktop
    }
    fn hover(&self, at: Point<Points>) -> Result<(), String> {
        let target = *self.target_window.lock().unwrap_or_else(|e| e.into_inner());
        self.step(TestStep::Hover {
            selector: format!("{target},{},{}", at.x.0, at.y.0),
        })
        .map(drop)
    }
    fn right_click(&self, at: Point<Points>) -> Result<(), String> {
        let target = *self.target_window.lock().unwrap_or_else(|e| e.into_inner());
        self.step(TestStep::RightClick {
            selector: format!("{target},{},{}", at.x.0, at.y.0),
        })
        .map(drop)
    }
    fn system_control(&self, name: SystemName<'_>) -> Option<Bounds<Points>> {
        let spec = match name {
            SystemName::TestId(id) => format!("sys_ctrl:id:{id}"),
            SystemName::Label(label) => format!("sys_ctrl:label:{label}"),
            _ => return None,
        };
        let bounds: Option<[f32; 4]> = self.track(self.ext_query(&spec));
        bounds.map(|[x, y, w, h]| {
            Bounds::new(
                Point::new(Points(x), Points(y)),
                Size::new(Points(w), Points(h)),
            )
        })
    }
    fn system_menu_open(&self) -> bool {
        let deadline = Instant::now() + Duration::from_millis(250);
        loop {
            let open = self
                .step(TestStep::Menu)
                .ok()
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if open || Instant::now() >= deadline {
                return open;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }
    fn choose_menu_item(&self, path: &[String]) -> Result<(), String> {
        let joined = path.join("\u{1f}");
        self.step(TestStep::ChooseMenuItem { label: joined })
            .map(drop)
    }
    fn close_menu(&self) -> Result<(), String> {
        self.step(TestStep::CloseMenu).map(drop)
    }
    fn drag_and_hold(
        &self,
        from: Point<Points>,
        to: Point<Points>,
        options: nsh_testing::DragOptions,
    ) -> Result<(), String> {
        let geometry = self.geometry();
        let min_x = geometry.pixels[0] as i32;
        let min_y = geometry.pixels[1] as i32;
        let max_x = (geometry.pixels[0] + geometry.pixels[2]).saturating_sub(1) as i32;
        let max_y = (geometry.pixels[1] + geometry.pixels[3]).saturating_sub(1) as i32;
        let clamp_pt = |pt: Point<Points>| -> (i32, i32) {
            let (px, py) = geometry.point(pt);
            (px.clamp(min_x, max_x), py.clamp(min_y, max_y))
        };
        let (sx, sy) = clamp_pt(from);
        let (ex, ey) = clamp_pt(to);
        let (sxs, sys) = (sx.to_string(), sy.to_string());
        // Use mouse button 0 + `--trace` (absolute screen coordinates; 2-arg `-m`
        // is a relative delta) so the pointer stays pressed across invocations
        // until `drop_at` releases button 0 (`uinput -T -m` always lifts).
        self.shell(&[
            "uinput", "-M", "-m", &sxs, &sys, &sxs, &sys, "10", "--trace", "-d", "0",
        ])?;
        *self.held_touch.lock().unwrap_or_else(|e| e.into_inner()) = Some((sx, sy));
        std::thread::sleep(options.hold.unwrap_or(nsh_testing::agent::LANDING));
        if (ex, ey) != (sx, sy) {
            if let Err(err) = self.shell(&[
                "uinput",
                "-M",
                "-m",
                &sx.to_string(),
                &sy.to_string(),
                &ex.to_string(),
                &ey.to_string(),
                "160",
                "--trace",
            ]) {
                let _ = self.shell(&["uinput", "-M", "-u", "0"]);
                *self.held_touch.lock().unwrap_or_else(|e| e.into_inner()) = None;
                return Err(err);
            }
            *self.held_touch.lock().unwrap_or_else(|e| e.into_inner()) = Some((ex, ey));
        }
        Ok(())
    }
    fn drop_at(&self, at: Point<Points>) -> Result<(), String> {
        let geometry = self.geometry();
        let (tx, ty) = geometry.point(at);
        let held = self
            .held_touch
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        if let Some((hx, hy)) = held
            && (hx, hy) != (tx, ty)
        {
            let _ = self.shell(&[
                "uinput",
                "-M",
                "-m",
                &hx.to_string(),
                &hy.to_string(),
                &tx.to_string(),
                &ty.to_string(),
                "32",
                "--trace",
            ]);
        }
        self.shell(&["uinput", "-M", "-u", "0"])
    }
    fn drop_files(&self, at: Point<Points>, uris: Vec<String>) -> Result<(), String> {
        let target = *self.target_window.lock().unwrap_or_else(|e| e.into_inner());
        self.step(TestStep::DropFiles {
            selector: format!("{target},{},{}", at.x.0, at.y.0),
            uris,
        })
        .map(drop)
    }
    fn opening(&self) -> bool {
        if let Some((at, opening)) = *self
            .recent_opening
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            && at.elapsed() < Duration::from_millis(5)
        {
            return opening;
        }
        self.ext_query::<bool>("opening").unwrap_or(false)
    }
    fn text_bounds(&self, id: NodeId, start: u32, end: u32) -> Option<Bounds<Points>> {
        let started = Instant::now();
        let out = self.track(self.bounds_query(SceneQuery::TextBounds { id, start, end }));
        self.record_rpc_overhead(started.elapsed());
        out
    }
    fn viewport(&self) -> Size<Points> {
        let [w, h] = self.geometry().logical;
        Size::new(Points(w), Points(h))
    }
    fn press(&self, at: Point<Points>) {
        self.track(self.press_at(at));
    }
    fn long_press(&self, at: Point<Points>, hold: Duration) {
        let (x, y) = self.geometry().point(at);
        let (x_s, y_s) = (x.to_string(), y.to_string());
        let result = if hold.as_millis() > 60_000 {
            Err("long presses over 60 seconds are unsupported".into())
        } else {
            self.shell(&[
                "uinput",
                "-T",
                "-d",
                &x_s,
                &y_s,
                "-i",
                &hold.as_millis().max(1).to_string(),
                "-u",
                &x_s,
                &y_s,
            ])
        };
        if result.is_err() {
            self.device.release_touch(x, y);
        }
        self.track(result);
    }
    fn scroll(&self, at: Point<Points>, delta: Point<Points>) {
        let geometry = self.geometry();
        let margin = if self.mouse() { 16.0 } else { 8.0 };
        let max_x = (geometry.logical[0] - margin).max(margin);
        let max_y = (geometry.logical[1] - margin).max(margin);
        let mut rem_x = delta.x.0;
        let mut rem_y = delta.y.0;
        const MAX_STROKES: usize = 16;
        for stroke in 0..MAX_STROKES {
            if rem_x.abs() < 1.0 && rem_y.abs() < 1.0 {
                break;
            }
            let end = Point::new(
                Points((at.x.0 - rem_x).clamp(margin, max_x)),
                Points((at.y.0 - rem_y).clamp(margin, max_y)),
            );
            let moved_x = at.x.0 - end.x.0;
            let moved_y = at.y.0 - end.y.0;
            if moved_x.abs() < 1.0 && moved_y.abs() < 1.0 {
                break;
            }
            rem_x -= moved_x;
            rem_y -= moved_y;
            let (x, y) = geometry.point(at);
            let (end_x, end_y) = geometry.point(end);
            let multi = stroke > 0 || rem_x.abs() >= 1.0 || rem_y.abs() >= 1.0;
            let keep = if multi { "60" } else { "120" };
            let smooth = if multi { "180" } else { "300" };
            let result = self.shell(&[
                "uinput",
                "-T",
                "-m",
                &x.to_string(),
                &y.to_string(),
                &end_x.to_string(),
                &end_y.to_string(),
                "-k",
                keep,
                smooth,
            ]);
            if result.is_err() {
                self.device.release_touch(end_x, end_y);
                self.track(result);
                return;
            }
        }
    }
    fn drag(
        &self,
        from: Point<Points>,
        to: Point<Points>,
        options: nsh_testing::DragOptions,
    ) -> Result<(), String> {
        nsh_testing::agent::refuse_custom_drag("drag", options)?;
        let geometry = self.geometry();
        let (x, y) = geometry.point(from);
        let (end_x, end_y) = geometry.point(to);
        let min_x = geometry.pixels[0] as i32;
        let min_y = geometry.pixels[1] as i32;
        let max_x = (geometry.pixels[0] + geometry.pixels[2]).saturating_sub(1) as i32;
        let max_y = (geometry.pixels[1] + geometry.pixels[3]).saturating_sub(1) as i32;
        let (x, y) = (x.clamp(min_x, max_x), y.clamp(min_y, max_y));
        let (end_x, end_y) = (end_x.clamp(min_x, max_x), end_y.clamp(min_y, max_y));
        let result = self.shell(&[
            "uinput",
            "-T",
            "-m",
            &x.to_string(),
            &y.to_string(),
            &end_x.to_string(),
            &end_y.to_string(),
            "-k",
            "80",
            "240",
        ]);
        if result.is_err() {
            self.device.release_touch(end_x, end_y);
        }
        self.track(result);
        Ok(())
    }
    fn type_text(&self, text: &str) {
        self.track(
            self.step(TestStep::Type {
                selector: String::new(),
                text: text.to_owned(),
            })
            .map(drop),
        );
    }
    fn compose(&self, text: &str) -> Result<(), String> {
        self.step(TestStep::Compose {
            selector: String::new(),
            text: text.to_owned(),
        })
        .map(drop)
    }
    fn key(&self, key: Key) {
        let name = match key {
            Key::Return => "return",
            Key::Backspace => "backspace",
            Key::SelectAll => "select-all",
        };
        self.track(
            self.step(TestStep::PressKey {
                keys: name.to_owned(),
            })
            .map(drop),
        );
    }
    fn press_keys(&self, keys: &str) -> Result<(), String> {
        let codes = key_codes(keys)?;
        let encoded = codes
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(",");
        self.step(TestStep::PressKey {
            keys: format!("codes:{encoded}"),
        })
        .map(drop)
    }
    fn hold_keys(&self, keys: &str, down: bool) -> Result<(), String> {
        validate_hold_modifiers(keys)?;
        self.step(TestStep::HoldKeys {
            keys: keys.to_owned(),
            down,
        })
        .map(drop)
    }
    fn focused(&self) -> Option<NodeId> {
        let text: Option<String> = self.track(self.query(SceneQuery::InputText { id: u32::MAX }));
        text.and_then(|s| s.parse().ok())
    }
    fn paste(&self, content: &nsh_core::PasteEvent) -> Result<(), String> {
        self.step(TestStep::Paste {
            selector: String::new(),
            text: content.text.clone(),
            html: content.html.clone(),
            files: content
                .files
                .iter()
                .map(|f| {
                    nsh_dev::protocol::TestFile::new(f.name.clone(), f.mime.clone(), f.data.clone())
                })
                .collect(),
            uris: content.uris.clone(),
        })
        .map(drop)
    }
    fn input_text(&self, id: NodeId) -> Option<String> {
        self.track(self.query(SceneQuery::InputText { id }))
    }
    fn back(&self) -> Result<(), String> {
        self.shell(&["uinput", "-K", "-d", "2", "-u", "2"])
    }
    fn answer_dialog(&self, button: Option<&str>) -> Result<(), String> {
        if button.is_none() {
            let _: Option<[f32; 2]> = self.query(SceneQuery::DialogPoint { button: None })?;
            return self.back();
        }
        let point: Option<[f32; 2]> = self.query(SceneQuery::DialogPoint {
            button: button.map(str::to_owned),
        })?;
        if let Some([x, y]) = point {
            return self.press_at(Point::new(Points(x), Points(y)));
        }
        // System AlertDialog/ActionSheet content belongs to ArkUI, outside the
        // surface. Resolve its actual accessible button, then inject real input.
        let bytes = self
            .device
            .artifact("json", &["uitest", "dumpLayout"])
            .map_err(|e| format!("{e:#}"))?;
        let tree = serde_json::from_slice(&bytes).map_err(|e| format!("invalid UI tree: {e}"))?;
        let [x, y] = dialog_button_point(&tree, button.unwrap())?;
        self.shell(&["uitest", "uiInput", "click", &x.to_string(), &y.to_string()])
    }
    fn did_settle(&self, elapsed: Duration) {
        let mut clock = self.click_clock.lock().unwrap_or_else(|e| e.into_inner());
        let ms = elapsed.as_secs_f64() * 1000.0;
        if clock.press_step_start.is_some() && ms > 0.0 {
            clock.step_settled_ms += ms;
        }
        if clock
            .last_press_at
            .is_some_and(|at| at.elapsed() < Duration::from_secs(2))
            && ms > 0.0
        {
            clock.pending_overhead_ms += ms;
        }
    }
    fn animating(&self) -> bool {
        match self.ext_query::<[bool; 2]>("changing") {
            Ok([animating, opening]) => {
                *self
                    .recent_opening
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), opening));
                animating
            }
            Err(error) => {
                *self
                    .recent_opening
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = None;
                self.track(Err(error))
            }
        }
    }
    fn screenshot(&self) -> Result<Vec<u8>, String> {
        self.invalidate_geometry();
        self.crop_screen(self.geometry())
    }
    fn resize(&self, width: Points, height: Points) -> Result<(), String> {
        if !self.mouse() {
            return Err(
                "ERR_NSH_TEST_UNSUPPORTED: a HarmonyOS test fills the device screen".into(),
            );
        }
        if !(width.0.is_finite() && height.0.is_finite() && width.0 > 0.0 && height.0 > 0.0) {
            return Err(format!("invalid viewport size: {}x{}", width.0, height.0));
        }
        let before = self.read_main_geometry().ok().map(|g| g.logical);
        self.step(TestStep::SetViewport {
            width: width.0,
            height: height.0,
        })?;
        let started = Instant::now();
        let deadline = started + Duration::from_millis(1500);
        let unchanged_deadline = started + Duration::from_millis(500);
        let mut last_changed: Option<[f32; 2]> = None;
        let mut stable_ticks: u8 = 0;
        let mut latest: Option<Geometry> = None;
        loop {
            if let Ok(geom) = self.read_main_geometry() {
                latest = Some(geom);
                let [w, h] = geom.logical;
                if (w - width.0).abs() <= 2.0 && (h - height.0).abs() <= 2.0 {
                    break;
                }
                let changed =
                    before.is_some_and(|[bw, bh]| (w - bw).abs() > 1.0 || (h - bh).abs() > 1.0);
                if changed {
                    if last_changed
                        .is_some_and(|[lw, lh]| (w - lw).abs() <= 0.5 && (h - lh).abs() <= 0.5)
                    {
                        stable_ticks = stable_ticks.saturating_add(1);
                        if stable_ticks >= 2 {
                            break;
                        }
                    } else {
                        last_changed = Some([w, h]);
                        stable_ticks = 0;
                    }
                } else if Instant::now() >= unchanged_deadline {
                    break;
                }
            }
            if Instant::now() >= deadline
                || self
                    .device
                    .cancelled
                    .load(std::sync::atomic::Ordering::Acquire)
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        if let Some(geom) = latest
            && *self.target_window.lock().unwrap_or_else(|e| e.into_inner()) == nsh_core::ROOT_ID
        {
            *self.geometry.lock().unwrap_or_else(|e| e.into_inner()) = geom;
            *self.geometry_at.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
        } else {
            self.invalidate_geometry();
        }
        Ok(())
    }
    fn set_dark(&self, dark: bool) -> Result<(), String> {
        self.step(TestStep::SetColorScheme { dark }).map(drop)
    }
    fn take_unanswered(&self) -> Option<String> {
        self.unanswered
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }
    fn quit(&self) {
        self.track(self.step(TestStep::Quit).map(drop));
    }
}

fn decode_window_state_json(
    value: &serde_json::Value,
) -> Result<Option<nsh_core::desktop::WindowState>, String> {
    if value.is_null() {
        return Ok(None);
    }
    let rect = |v: &serde_json::Value| -> Result<Bounds<Points>, String> {
        let x = v["x"].as_f64().ok_or("missing x")? as f32;
        let y = v["y"].as_f64().ok_or("missing y")? as f32;
        let w = v["width"].as_f64().ok_or("missing width")? as f32;
        let h = v["height"].as_f64().ok_or("missing height")? as f32;
        Ok(Bounds::new(
            Point::new(Points(x), Points(y)),
            Size::new(Points(w), Points(h)),
        ))
    };
    let mode = match value["mode"].as_str().unwrap_or("normal") {
        "maximized" => nsh_core::desktop::WindowMode::Maximized,
        "fullscreen" => nsh_core::desktop::WindowMode::FullScreen,
        _ => nsh_core::desktop::WindowMode::Normal,
    };
    let bounds = rect(&value["bounds"])?;
    let content_bounds = if value["contentBounds"].is_object() {
        rect(&value["contentBounds"])?
    } else {
        bounds
    };
    let normal_bounds = if value["normalBounds"].is_object() {
        rect(&value["normalBounds"])?
    } else {
        bounds
    };
    let placement = nsh_core::desktop::WindowPlacement::new(mode, normal_bounds);
    let mut state = nsh_core::desktop::WindowState::new(bounds, placement);
    state.content_bounds = content_bounds;
    state.minimized = value["minimized"].as_bool().unwrap_or(false);
    state.visible = value["visible"].as_bool().unwrap_or(true) && !state.minimized;
    state.focused = value["focused"].as_bool().unwrap_or(false) && state.visible;
    state.scale_factor = value["scaleFactor"]
        .as_f64()
        .map(|v| v as f32)
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(1.0);
    Ok(Some(state))
}

fn validate_hold_modifiers(keys: &str) -> Result<(), String> {
    let mut any = false;
    for part in keys.split('+') {
        match part.trim().to_ascii_lowercase().as_str() {
            "mod" | "ctrl" | "control" | "alt" | "option" | "shift" | "meta" | "cmd"
            | "command" | "super" => {
                any = true;
            }
            other => {
                return Err(format!(
                    "`{other}` is no modifier key: mod, shift, alt, ctrl or meta"
                ));
            }
        }
    }
    if !any {
        return Err("`` is no modifier key: mod, shift, alt, ctrl or meta".into());
    }
    Ok(())
}

fn key_codes(keys: &str) -> Result<Vec<u32>, String> {
    let mut result = Vec::new();
    for part in keys.to_ascii_lowercase().split('+') {
        let code = match part {
            "mod" | "ctrl" | "control" => 2072,
            "shift" => 2047,
            "alt" => 2045,
            "meta" | "super" => 2076,
            "enter" | "return" => 2054,
            "backspace" => 2055,
            "delete" => 2071,
            "escape" | "esc" => 2070,
            "tab" => 2049,
            "space" | " " => 2050,
            "up" | "arrowup" => 2012,
            "down" | "arrowdown" => 2013,
            "left" | "arrowleft" => 2014,
            "right" | "arrowright" => 2015,
            "pageup" => 2068,
            "pagedown" => 2069,
            "menu" | "contextmenu" => 2067,
            "home" => 2081,
            "end" => 2082,
            "comma" | "," => 2043,
            "period" | "." => 2044,
            "grave" | "`" => 2056,
            "minus" | "-" => 2057,
            "equal" | "equals" | "=" => 2058,
            "bracketleft" | "[" => 2059,
            "bracketright" | "]" => 2060,
            "backslash" | "\\" => 2061,
            "semicolon" | ";" => 2062,
            "quote" | "'" => 2063,
            "slash" | "/" => 2064,
            "numpaddivide" => 2111,
            "numpadmultiply" | "*" => 2112,
            "numpadsubtract" => 2113,
            "numpadadd" => 2114,
            "numpaddecimal" => 2115,
            "numpadcomma" => 2116,
            "numpadenter" => 2117,
            "numpadequal" => 2118,
            "f1" => 2090,
            "f2" => 2091,
            "f3" => 2092,
            "f4" => 2093,
            "f5" => 2094,
            "f6" => 2095,
            "f7" => 2096,
            "f8" => 2097,
            "f9" => 2098,
            "f10" => 2099,
            "f11" => 2100,
            "f12" => 2101,
            text if text.len() == 1 && text.as_bytes()[0].is_ascii_digit() => {
                2000 + (text.as_bytes()[0] - b'0') as u32
            }
            text if text.len() == 1 && text.as_bytes()[0].is_ascii_lowercase() => {
                2017 + (text.as_bytes()[0] - b'a') as u32
            }
            _ => return Err(format!("ERR_NSH_TEST_UNSUPPORTED: hardware key {part:?}")),
        };
        result.push(code);
    }
    if result.is_empty() || result.len() > 3 {
        return Err("UITest supports one to three simultaneous keys".into());
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn density_and_window_offsets_are_applied_once() {
        let geometry = Geometry::from_surface([0.0, 96.0, 1200.0, 2400.0], [400.0, 800.0]).unwrap();
        assert_eq!(
            geometry.point(Point::new(Points(10.0), Points(20.0))),
            (30, 156)
        );
        assert_eq!(geometry.pixels, [0, 96, 1200, 2400]);
        assert!(Geometry::from_surface([0.0, 96.0, 1200.0, 2400.0], [400.0, 900.0]).is_err());
    }
    #[test]
    fn invalid_surface_geometry_is_rejected() {
        assert!(Geometry::from_surface([0.0, 0.0, 0.0, 800.0], [400.0, 800.0]).is_err());
        assert!(Geometry::from_surface([-10.0, 0.0, 400.0, 800.0], [400.0, 800.0]).is_err());
    }
    #[test]
    fn unsupported_hardware_keys_are_reported() {
        assert_eq!(key_codes("mod+a").unwrap(), [2072, 2017]);
        assert_eq!(key_codes("Enter").unwrap(), [2054]);
        assert_eq!(key_codes("pageup").unwrap(), [2068]);
        assert_eq!(key_codes("pagedown").unwrap(), [2069]);
        assert_eq!(key_codes("menu").unwrap(), [2067]);
        assert_eq!(key_codes("0").unwrap(), [2000]);
        assert_eq!(key_codes("9").unwrap(), [2009]);
        assert_eq!(key_codes("f1").unwrap(), [2090]);
        assert_eq!(key_codes("f12").unwrap(), [2101]);
        assert_eq!(key_codes(".").unwrap(), [2044]);
        assert_eq!(key_codes("-").unwrap(), [2057]);
        assert!(key_codes("unknown").is_err());
        assert!(validate_hold_modifiers("shift").is_ok());
        assert!(validate_hold_modifiers("mod+shift+alt+meta").is_ok());
        let err = validate_hold_modifiers("shift+k").unwrap_err();
        assert!(err.contains("`k` is no modifier key"), "err={err}");
        assert!(validate_hold_modifiers("").is_err());
    }
}

/// Only match interactive descendants of a system dialog, never same-named page text.
fn dialog_button_point(tree: &serde_json::Value, label: &str) -> Result<[i32; 2], String> {
    fn has_label(node: &serde_json::Value, label: &str) -> bool {
        node["attributes"]["text"].as_str() == Some(label)
            || node["children"]
                .as_array()
                .is_some_and(|children| children.iter().any(|child| has_label(child, label)))
    }
    fn visit(node: &serde_json::Value, label: &str, dialog: bool, found: &mut Vec<String>) {
        let attrs = &node["attributes"];
        if attrs["visible"] == "false" || attrs["enabled"] == "false" {
            return;
        }
        let dialog_root = matches!(
            attrs["type"].as_str(),
            Some("Dialog" | "AlertDialog" | "ActionSheet" | "SheetPage" | "SheetWrapper")
        ) || attrs["id"].as_str() == Some("nsh-native-sheet");
        let dialog = dialog || dialog_root;
        if dialog
            && !dialog_root
            && attrs["clickable"] == "true"
            && has_label(node, label)
            && let Some(bounds) = attrs["bounds"].as_str()
        {
            found.push(bounds.to_owned());
            return;
        }
        if let Some(children) = node["children"].as_array() {
            for child in children {
                visit(child, label, dialog, found);
            }
        }
    }
    let mut found = Vec::new();
    visit(tree, label, false, &mut found);
    let [bounds] = found.as_slice() else {
        return Err(format!(
            "expected one visible system dialog button {label:?}, found {}",
            found.len()
        ));
    };
    let coordinates: Vec<i32> = bounds
        .split(['[', ']', ','])
        .filter(|part| !part.is_empty())
        .map(str::parse)
        .collect::<Result<_, _>>()
        .map_err(|_| "invalid system dialog button bounds")?;
    let [left, top, right, bottom] = coordinates.as_slice() else {
        return Err("invalid system dialog button bounds".into());
    };
    if *left < 0 || *top < 0 || right <= left || bottom <= top {
        return Err("system dialog button is not on screen".into());
    }
    Ok([left + (right - left) / 2, top + (bottom - top) / 2])
}

#[cfg(test)]
mod dialog_tests {
    use super::dialog_button_point;
    use serde_json::{Value, json};

    fn button(bounds: &str) -> Value {
        json!({"attributes": {"type": "Button", "clickable": "true", "bounds": bounds},
            "children": [{"attributes": {"type": "Text", "text": "关闭全部"}}]})
    }
    #[test]
    fn selects_system_button_in_screen_pixels_and_ignores_page_text() {
        let tree = json!({"children": [button("[0,0][20,20]"),
            {"attributes": {"type": "Dialog"}, "children": [button("[120,600][520,760]")]}]});
        assert_eq!(dialog_button_point(&tree, "关闭全部").unwrap(), [320, 680]);
        let sheet_tree = json!({"children": [button("[0,0][20,20]"),
            {"attributes": {"type": "SheetPage"}, "children": [button("[120,600][520,760]")]}]});
        assert_eq!(
            dialog_button_point(&sheet_tree, "关闭全部").unwrap(),
            [320, 680]
        );
        let tagged_sheet = json!({"children": [button("[0,0][20,20]"),
            {"attributes": {"type": "Column", "id": "nsh-native-sheet"}, "children": [button("[120,600][520,760]")]}]});
        assert_eq!(
            dialog_button_point(&tagged_sheet, "关闭全部").unwrap(),
            [320, 680]
        );
    }
    #[test]
    fn rejects_hidden_ambiguous_or_invalid_targets() {
        let mut tree = json!({"attributes": {"type": "Dialog", "visible": "false"}, "children": [button("[1,2][3,4]")]});
        assert!(dialog_button_point(&tree, "关闭全部").is_err());
        tree["attributes"]["visible"] = json!("true");
        tree["children"] = json!([button("[1,2][3,4]"), button("[1,2][3,4]")]);
        assert!(dialog_button_point(&tree, "关闭全部").is_err());
        tree["children"] = json!([button("[4,2][3,4]")]);
        assert!(dialog_button_point(&tree, "关闭全部").is_err());
        tree["children"] = json!([button("bad")]);
        assert!(dialog_button_point(&tree, "关闭全部").is_err());
    }
}
