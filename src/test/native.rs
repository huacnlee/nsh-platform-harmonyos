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
    target_window: Arc<Mutex<NodeId>>,
    is_desktop: Arc<Mutex<Option<bool>>>,
    held_touch: Arc<Mutex<Option<(i32, i32)>>>,
    error: Arc<Mutex<Option<String>>>,
    unanswered: Arc<Mutex<Option<String>>>,
}

impl HdcNative {
    pub(super) fn new(device: Arc<Device>, server: Arc<DevServer>) -> Self {
        Self {
            device,
            server,
            geometry: Arc::default(),
            target_window: Arc::new(Mutex::new(nsh_core::ROOT_ID)),
            is_desktop: Arc::default(),
            held_touch: Arc::default(),
            error: Arc::default(),
            unanswered: Arc::default(),
        }
    }

    pub(super) fn refresh(&self) -> Result<(), String> {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            match self.read_geometry() {
                Ok(geometry) => {
                    *self.geometry.lock().unwrap_or_else(|e| e.into_inner()) = geometry;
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

    fn read_geometry(&self) -> Result<Geometry, String> {
        let target = *self.target_window.lock().unwrap_or_else(|e| e.into_inner());
        if target != nsh_core::ROOT_ID {
            let geom: Option<([f32; 4], [f32; 2])> =
                self.ext_query(&format!("window_geom:{target}"))?;
            let (pixels, logical) = geom.ok_or("target test window is not laid out on screen")?;
            return Geometry::from_surface(pixels, logical);
        }
        let logical: [f32; 2] = self.query(SceneQuery::Viewport)?;
        let pixels: Option<[f32; 4]> = self.query(SceneQuery::Bounds { id: u32::MAX })?;
        let pixels = pixels.ok_or("test surface is not laid out on screen")?;
        Geometry::from_surface(pixels, logical)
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
        if let Ok(geometry) = self.read_geometry() {
            *self.geometry.lock().unwrap_or_else(|e| e.into_inner()) = geometry;
            return geometry;
        }
        *self.geometry.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn shell(&self, args: &[&str]) -> Result<(), String> {
        self.device
            .shell(args)
            .map(|_| ())
            .map_err(|e| format!("{e:#}"))
    }

    fn press_at(&self, at: Point<Points>) -> Result<(), String> {
        let (x, y) = self.geometry().point(at);
        self.shell(&["uinput", "-T", "-c", &x.to_string(), &y.to_string()])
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

    fn keys(&self, codes: &[u32]) -> Result<(), String> {
        let mut args = vec!["uinput".to_owned(), "-K".to_owned()];
        for code in codes {
            args.push("-d".into());
            args.push(code.to_string());
        }
        for code in codes.iter().rev() {
            args.push("-u".into());
            args.push(code.to_string());
        }
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        self.shell(&refs)
    }
}

impl Native for HdcNative {
    fn bounds(&self, id: NodeId) -> Option<Bounds<Points>> {
        let target = *self.target_window.lock().unwrap_or_else(|e| e.into_inner());
        if target != nsh_core::ROOT_ID {
            let b: Option<[f32; 4]> =
                self.track(self.ext_query(&format!("bounds_in:{target}:{id}")));
            return b.map(|[x, y, w, h]| {
                Bounds::new(
                    Point::new(Points(x), Points(y)),
                    Size::new(Points(w), Points(h)),
                )
            });
        }
        self.track(self.bounds_query(SceneQuery::Bounds { id }))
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
            return Ok(());
        }
        *self.target_window.lock().unwrap_or_else(|e| e.into_inner()) = nsh_core::ROOT_ID;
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
        let (x, y) = self.geometry().point(at);
        self.shell(&["uinput", "-M", "-m", &x.to_string(), &y.to_string()])
    }
    fn right_click(&self, at: Point<Points>) -> Result<(), String> {
        let (x, y) = self.geometry().point(at);
        self.shell(&[
            "uinput",
            "-M",
            "-m",
            &x.to_string(),
            &y.to_string(),
            "-c",
            "1",
        ])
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
        // Use mouse button 0 + `--trace` so the pointer stays pressed across
        // invocations until `drop_at` releases button 0 (`uinput -T -m` always lifts).
        self.shell(&[
            "uinput",
            "-M",
            "-m",
            &sx.to_string(),
            &sy.to_string(),
            "-d",
            "0",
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
        self.ext_query::<bool>("opening").unwrap_or(false)
    }
    fn text_bounds(&self, id: NodeId, start: u32, end: u32) -> Option<Bounds<Points>> {
        self.track(self.bounds_query(SceneQuery::TextBounds { id, start, end }))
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
        let end = Point::new(
            Points((at.x.0 - delta.x.0).clamp(8.0, (geometry.logical[0] - 8.0).max(8.0))),
            Points((at.y.0 - delta.y.0).clamp(8.0, (geometry.logical[1] - 8.0).max(8.0))),
        );
        let (x, y) = geometry.point(at);
        let (end_x, end_y) = geometry.point(end);
        let result = self.shell(&[
            "uinput",
            "-T",
            "-m",
            &x.to_string(),
            &y.to_string(),
            &end_x.to_string(),
            &end_y.to_string(),
            "-k",
            "120",
            "300",
        ]);
        if result.is_err() {
            self.device.release_touch(end_x, end_y);
        }
        self.track(result);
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
        self.keys(&codes)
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
    fn animating(&self) -> bool {
        self.track(self.query(SceneQuery::Animating))
    }
    fn screenshot(&self) -> Result<Vec<u8>, String> {
        self.crop_screen(self.geometry())
    }
    fn resize(&self, _: Points, _: Points) -> Result<(), String> {
        Err("ERR_NSH_TEST_UNSUPPORTED: a HarmonyOS test fills the device screen".into())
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
        assert_eq!(key_codes("0").unwrap(), [2000]);
        assert_eq!(key_codes("9").unwrap(), [2009]);
        assert_eq!(key_codes("f1").unwrap(), [2090]);
        assert_eq!(key_codes("f12").unwrap(), [2101]);
        assert_eq!(key_codes(".").unwrap(), [2044]);
        assert_eq!(key_codes("-").unwrap(), [2057]);
        assert!(key_codes("unknown").is_err());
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
