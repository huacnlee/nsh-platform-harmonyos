//! Native geometry and system-control bridges for the computer-side test agent.
//! Selectors come from the model; positions come from the views that have actually been mounted.

use super::Mounter;
use nsh_dev::protocol::{SceneQuery, TestStep};
use serde_json::{Value, json};

const MENU_PATH_SEP: char = '\u{1f}';
type WindowGeometry = ([f32; 4], [f32; 2]);

impl Mounter {
    fn focused_input(&self) -> Option<(std::rc::Rc<crate::input::editor::Input>, u32)> {
        self.nodes.values().find_map(|node| {
            let input = node.input.borrow().as_ref()?.clone();
            input.is_focused().then_some((input, node.id))
        })
    }

    pub(crate) fn test_type(&self, text: &str) -> Result<(), String> {
        if let Some((input, _)) = self.focused_input() {
            input.test_type(text);
            self.flush_arkui().map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub(crate) fn test_compose(&self, text: &str) -> Result<(), String> {
        let Some((input, _)) = self.focused_input() else {
            return Err("no input has the focus".into());
        };
        input.test_compose(text);
        self.flush_arkui().map_err(|e| e.to_string())?;
        Ok(())
    }

    pub(crate) fn test_key(&self, kind: &str) -> Result<(), String> {
        if let Some((input, _)) = self.focused_input() {
            input.test_key(kind);
            self.flush_arkui().map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub(crate) fn test_paste(&self, content: nsh_core::PasteEvent) -> Result<(), String> {
        if let Some((input, _)) = self.focused_input() {
            input.test_paste(content).map_err(|e| e.to_string())?;
            self.flush_arkui().map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub(crate) fn test_step(&mut self, step: TestStep) -> Result<Value, String> {
        match step {
            TestStep::Menu => Ok(json!(self.test_mobile_menu_open())),
            TestStep::ChooseMenuItem { label } => {
                let path: Vec<String> = if label.contains(MENU_PATH_SEP) {
                    label.split(MENU_PATH_SEP).map(str::to_owned).collect()
                } else if label.contains(" > ") {
                    label.split(" > ").map(str::to_owned).collect()
                } else {
                    vec![label]
                };
                self.test_choose_menu_item(&path)?;
                Ok(Value::Null)
            }
            TestStep::CloseMenu => {
                self.test_close_menu()?;
                Ok(Value::Null)
            }
            TestStep::WindowState { id } => {
                let window_id: u32 = if id == "main" {
                    nsh_core::ROOT_ID
                } else {
                    id.parse()
                        .map_err(|_| format!("invalid window id {id:?}"))?
                };
                let state = self.test_window_state(window_id)?;
                Ok(encode_window_state_json(state.as_ref()))
            }
            TestStep::PressWindowClose { id } => {
                let window_id: u32 = if id == "main" {
                    nsh_core::ROOT_ID
                } else {
                    id.parse()
                        .map_err(|_| format!("invalid window id {id:?}"))?
                };
                self.test_press_window_close(window_id)?;
                Ok(Value::Null)
            }
            TestStep::DropFiles { selector, uris } => {
                let coords: Vec<f32> = selector
                    .split(',')
                    .filter_map(|p| p.trim().parse::<f32>().ok())
                    .collect();
                let [window_raw, x, y] = coords.as_slice() else {
                    return Err("invalid drop coordinates".into());
                };
                self.test_drop_files(*window_raw as u32, *x, *y, uris)?;
                Ok(Value::Null)
            }
            TestStep::Press { selector } if selector.starts_with("__nsh_test__:") => {
                self.test_extension_query(&selector["__nsh_test__:".len()..])
            }
            _ => Err("this surface answers scene queries; test input is injected by hdc".into()),
        }
    }

    fn test_extension_query(&self, spec: &str) -> Result<Value, String> {
        if spec == "is_desktop" {
            return Ok(json!(self.platform.get().os.is_desktop()));
        }
        if spec == "opening" {
            return Ok(json!(self.test_opening()));
        }
        if let Some(rest) = spec.strip_prefix("window_geom:") {
            let window: u32 = rest
                .parse()
                .map_err(|_| format!("invalid window id {rest:?}"))?;
            return Ok(json!(self.test_window_geometry(window)?));
        }
        if let Some(rest) = spec.strip_prefix("bounds_in:") {
            let mut parts = rest.splitn(2, ':');
            let window: u32 = parts
                .next()
                .and_then(|s| s.parse().ok())
                .ok_or("invalid window id")?;
            let id: u32 = parts
                .next()
                .and_then(|s| s.parse().ok())
                .ok_or("invalid node id")?;
            return Ok(json!(self.test_bounds_in_window(window, id)));
        }
        if let Some(rest) = spec.strip_prefix("scroll_room:") {
            let mut parts = rest.splitn(2, ':');
            let id: u32 = parts
                .next()
                .and_then(|s| s.parse().ok())
                .ok_or("invalid scroll id")?;
            let horizontal = parts.next() == Some("1");
            let room = self
                .node(id)
                .ok()
                .and_then(|n| n.scroll.borrow().as_ref()?.test_scroll_room(horizontal));
            return Ok(json!(room));
        }
        if let Some(rest) = spec.strip_prefix("scroll_insets:") {
            let mut parts = rest.splitn(2, ':');
            let id: u32 = parts
                .next()
                .and_then(|s| s.parse().ok())
                .ok_or("invalid scroll id")?;
            let horizontal = parts.next() == Some("1");
            return Ok(json!(self.test_scroll_insets(id, horizontal)));
        }
        if let Some(rest) = spec.strip_prefix("sys_ctrl:id:") {
            return Ok(json!(self.test_system_control(Some(rest), None)));
        }
        if let Some(rest) = spec.strip_prefix("sys_ctrl:label:") {
            return Ok(json!(self.test_system_control(None, Some(rest))));
        }
        Err(format!("unknown test extension query: {spec}"))
    }

    fn test_mobile_menu_open(&self) -> bool {
        self.nodes.values().any(|node| {
            node.component
                .borrow()
                .as_ref()
                .is_some_and(|comp| comp.test_menu_open())
        })
    }

    fn test_choose_menu_item(&mut self, path: &[String]) -> Result<(), String> {
        for node in self.nodes.values() {
            let outcome = node
                .component
                .borrow()
                .as_ref()
                .and_then(|comp| comp.test_choose_menu_item(path));
            if let Some(result) = outcome {
                return result;
            }
        }
        if self.desktop.popup_open {
            let (id, role) = crate::services::desktop::find_wire_menu_item_by_path(
                &self.desktop.popup_items,
                path,
            )?;
            self.desktop.popup_open = false;
            self.desktop.popup_items.clear();
            let _ = self
                .host
                .desktop_command(&crate::services::desktop::WireCommand::ClosePopupMenu);
            self.desktop_menu_action(id, role)
                .map_err(|e| e.to_string())?;
            return Ok(());
        }
        Err("no context menu is open".into())
    }

    fn test_close_menu(&mut self) -> Result<(), String> {
        for node in self.nodes.values() {
            let closed = node
                .component
                .borrow()
                .as_ref()
                .is_some_and(|comp| comp.test_close_menu());
            if closed {
                return Ok(());
            }
        }
        if self.desktop.popup_open {
            self.desktop.popup_open = false;
            self.desktop.popup_items.clear();
            let _ = self
                .host
                .desktop_command(&crate::services::desktop::WireCommand::ClosePopupMenu);
            let (kind, payload) = crate::services::desktop::menu_closed_payload();
            self.control
                .dispatch_event(nsh_core::ROOT_ID, kind, payload);
            return Ok(());
        }
        Err("no context menu is open".into())
    }

    fn test_system_control(&self, test_id: Option<&str>, label: Option<&str>) -> Option<[f32; 4]> {
        for node in self.nodes.values() {
            if node.pending_delete.get() || !node.visible_in_tree() {
                continue;
            }
            let matches = {
                let comp_ref = node.component.borrow();
                let Some(comp) = comp_ref.as_ref() else {
                    continue;
                };
                if comp.component_name() != nsh_core::platform::MENU_BUTTON_COMPONENT
                    || comp.is_disabled()
                {
                    continue;
                }
                if let Some(expected_label) = label {
                    comp.accessibility_label().as_deref() == Some(expected_label)
                } else if let Some(expected_id) = test_id {
                    let mut found = node.interaction.test_id().as_deref() == Some(expected_id);
                    let mut parent = node.parent_node.borrow().upgrade();
                    while !found && let Some(anc) = parent {
                        if anc.interaction.test_id().as_deref() == Some(expected_id) {
                            found = true;
                            break;
                        }
                        parent = anc.parent_node.borrow().upgrade();
                    }
                    found
                } else {
                    false
                }
            };
            if matches && let Some(bounds) = self.test_bounds(node.id) {
                return Some(bounds);
            }
        }
        None
    }

    fn test_scroll_insets(&self, id: u32, horizontal: bool) -> [f32; 2] {
        let Ok(node) = self.node(id) else {
            return [0.0, 0.0];
        };
        let Some(scroll) = node.scroll.borrow().as_ref().cloned() else {
            return [0.0, 0.0];
        };
        let [mut start, end] = scroll.test_scroll_insets(horizontal);
        if !horizontal && !self.platform.get().os.is_desktop() {
            let mut parent = node.parent_node.borrow().upgrade();
            while let Some(anc) = parent {
                if let Some(screen) = anc.screen.borrow().as_ref() {
                    let cfg = screen.config.borrow();
                    if cfg.header_visible && cfg.header_transparent {
                        let header_h = 52.0 + anc.safe_area_overlap().top.0;
                        start = start.max(header_h);
                    }
                    break;
                }
                parent = anc.parent_node.borrow().upgrade();
            }
        }
        [start, end]
    }

    fn test_opening(&self) -> bool {
        self.nodes.values().any(|node| {
            node.modal
                .borrow()
                .as_ref()
                .is_some_and(|m| m.test_desktop_opening())
        })
    }

    fn test_window_state(
        &self,
        window: u32,
    ) -> Result<Option<nsh_core::desktop::WindowState>, String> {
        if !self.platform.get().os.is_desktop() {
            return Err("this platform runs in mobile mode without desktop window state".into());
        }
        if window == nsh_core::ROOT_ID || self.desktop.hosted_main_window == Some(window) {
            if self.desktop.main_window_parked {
                return Ok(None);
            }
            return Ok(self.platform.get().window_state);
        }
        let Ok(node) = self.node(window) else {
            return Ok(None);
        };
        let modal = node.modal.borrow();
        Ok(modal.as_ref().and_then(|m| m.test_desktop_window_state()))
    }

    fn test_press_window_close(&mut self, window: u32) -> Result<(), String> {
        if !self.platform.get().os.is_desktop() {
            return Err("this platform runs in mobile mode without window close buttons".into());
        }
        if window == nsh_core::ROOT_ID || self.desktop.hosted_main_window == Some(window) {
            return self
                .desktop_event(crate::services::desktop::DesktopEvent::ClosePress(
                    nsh_core::desktop::CloseReason::CloseButton,
                ))
                .map_err(|e| e.to_string());
        }
        let node = self
            .node(window)
            .map_err(|_| "window is not open".to_owned())?;
        let modal = node
            .modal
            .borrow()
            .as_ref()
            .cloned()
            .ok_or_else(|| "window is not open".to_owned())?;
        modal.test_press_desktop_close()
    }

    fn test_window_geometry(&self, window: u32) -> Result<Option<WindowGeometry>, String> {
        if window == nsh_core::ROOT_ID || self.desktop.hosted_main_window == Some(window) {
            let pixels = self.main_surface_pixel_bounds();
            let logical = self.node(nsh_core::ROOT_ID).ok().and_then(|root| {
                let frame = root.frame.get();
                (frame.width > 0.0 && frame.height > 0.0).then_some([frame.width, frame.height])
            });
            return Ok(pixels.zip(logical));
        }
        if !self.platform.get().os.is_desktop() {
            return Err(
                "this platform's test agent acts in the main window only: views in windows of the app's own cannot be reached yet"
                    .into(),
            );
        }
        let Ok(node) = self.node(window) else {
            return Err("target window is not open".into());
        };
        let modal = node
            .modal
            .borrow()
            .as_ref()
            .cloned()
            .ok_or_else(|| "target window is not open".to_owned())?;
        if !modal.is_desktop_window() {
            return Err("target node is not a window".into());
        }
        Ok(modal.test_sub_window_screen_geometry())
    }

    fn test_drop_files(
        &self,
        window: u32,
        x: f32,
        y: f32,
        uris: Vec<String>,
    ) -> Result<(), String> {
        let root_id = if window == nsh_core::ROOT_ID {
            self.desktop.hosted_main_window.unwrap_or(nsh_core::ROOT_ID)
        } else {
            window
        };
        let root = self
            .node(root_id)
            .or_else(|_| self.node(nsh_core::ROOT_ID))
            .map_err(|e| e.to_string())?;
        let Some(target) = find_file_drop_target(root, root, x, y) else {
            return Err("no view there listens to `onFileDrop`".into());
        };
        let page_position = nsh_core::Point::new(nsh_core::Points(x), nsh_core::Points(y));
        let mut links = Vec::new();
        let mut file_uris = Vec::new();
        for uri in uris {
            if let Some(link) = nsh_core::platform::web_link(&uri) {
                links.push(link);
            } else {
                file_uris.push(uri);
            }
        }
        let payload = if links.is_empty() {
            nsh_core::EventPayload::FileDropAt {
                uris: file_uris,
                page_position,
            }
        } else {
            nsh_core::EventPayload::FileContents(Box::new(
                nsh_core::FileContents::new(Vec::new(), Vec::new(), Some(page_position))
                    .with_uris(file_uris)
                    .with_links(links),
            ))
        };
        target.emit(nsh_core::EventKind::FileDrop, payload);
        Ok(())
    }

    fn main_surface_pixel_bounds(&self) -> Option<[f32; 4]> {
        let root = self.node(nsh_core::ROOT_ID).ok()?;
        let frame = root.frame.get();
        if frame.width <= 0.0 || frame.height <= 0.0 {
            return None;
        }
        let env = self.platform.get();
        if !crate::input::intercept::desktop_surface_ready_for_input(
            env.os.is_desktop(),
            env.window_state,
            self.desktop.main_window_activated.get(),
        ) {
            return None;
        }
        if env
            .window_state
            .is_some_and(|state| state.visible && state.focused)
        {
            self.desktop.main_window_activated.set(true);
        }
        let origin = self
            .mount
            .parent
            .upgrade()
            .and_then(|parent| parent.borrow().layout_position_in_screen().ok())
            .or_else(|| root.mounted().borrow().layout_position_in_screen().ok())?;
        let scale = self.scale.get();
        let inset = self.desktop.menu_bar_inset.get();
        Some([
            origin.x as f32,
            origin.y as f32 + inset * scale,
            frame.width * scale,
            frame.height * scale,
        ])
    }

    pub(crate) fn test_query(&self, query: SceneQuery) -> Result<Value, String> {
        match query {
            SceneQuery::Viewport => {
                let size = self.node(nsh_core::ROOT_ID).ok().and_then(|root| {
                    let frame = root.frame.get();
                    (frame.width > 0.0 && frame.height > 0.0).then_some([frame.width, frame.height])
                });
                Ok(json!(size))
            }
            SceneQuery::Bounds { id: u32::MAX } => Ok(json!(self.main_surface_pixel_bounds())),
            SceneQuery::Bounds { id } => Ok(json!(self.test_bounds(id))),
            SceneQuery::TextBounds { id, start, end } => {
                let bounds = (|| {
                    let node = self.node(id).ok()?;
                    let layout = node.raster.borrow();
                    let text = layout
                        .as_ref()?
                        .0
                        .downcast_ref::<crate::text::typography::NativeText>()?;
                    let region = text
                        .selection_layout(&self.context.fonts)
                        .and_then(|selection| {
                            selection
                                .rectangles(selection.clusters(start..end))
                                .next()
                                .map(|r| r.bounds)
                        })
                        .or_else(|| {
                            text.links
                                .iter()
                                .find(|(link, _)| link.start <= start && link.end >= end)
                                .and_then(|(_, boxes)| boxes.first().copied())
                        })?;
                    self.test_rect(id, region)
                })();
                Ok(json!(bounds))
            }
            SceneQuery::InputText { id: u32::MAX } => {
                Ok(json!(self.focused_input().map(|(_, id)| id.to_string())))
            }
            SceneQuery::InputText { id } => {
                Ok(json!(self.node(id).ok().and_then(|node| {
                    node.input.borrow().as_ref().map(|input| input.test_text())
                })))
            }
            SceneQuery::Animating => Ok(json!(
                self.animator.test_animating()
                    || self.keyboard_pan_animating()
                    || self.dialogs.animating()
                    || self.shaders.animating()
                    || self.leaving_nodes.get() > 0
                    || self.nodes.values().any(|node| node
                        .scroll
                        .borrow()
                        .as_ref()
                        .is_some_and(|scroll| scroll.test_animating())
                        || node
                            .screen
                            .borrow()
                            .as_ref()
                            .is_some_and(|screen| screen.test_animating())
                        || node
                            .modal
                            .borrow()
                            .as_ref()
                            .is_some_and(|modal| modal.test_animating())
                        || node
                            .component
                            .borrow()
                            .as_ref()
                            .is_some_and(|comp| comp.test_menu_animating()))
            )),
            SceneQuery::DialogPoint { button } => {
                Ok(json!(self.dialogs.test_point(button.as_deref())?))
            }
            _ => Err("this query belongs to the test model".into()),
        }
    }

    fn test_bounds(&self, id: u32) -> Option<[f32; 4]> {
        self.test_bounds_in_window(nsh_core::ROOT_ID, id)
    }

    fn test_bounds_in_window(&self, window: u32, id: u32) -> Option<[f32; 4]> {
        let node = self.node(id).ok()?;
        if node.pending_delete.get() || node.desired_visibility() != 0 {
            return None;
        }
        let frame = node.frame.get();
        self.test_rect_in_window(window, id, [0.0, 0.0, frame.width, frame.height])
    }

    fn test_rect(&self, id: u32, rect: [f32; 4]) -> Option<[f32; 4]> {
        self.test_rect_in_window(nsh_core::ROOT_ID, id, rect)
    }

    fn test_rect_in_window(&self, window: u32, id: u32, rect: [f32; 4]) -> Option<[f32; 4]> {
        let node = self.node(id).ok()?;
        let target_root = if window == nsh_core::ROOT_ID {
            self.node(nsh_core::ROOT_ID).ok()?
        } else {
            self.node(window).ok()?
        };
        let mut plane = node.clone();
        while plane.id != target_root.id
            && plane.id != nsh_core::ROOT_ID
            && plane.kind != nsh_core::ViewKind::Modal
        {
            let parent = plane.parent_node.borrow().upgrade()?;
            plane = parent;
        }
        let mut matrix = node.input_in_root(&plane).ok()??;
        let plane_transform = plane.input_transform.get();
        if plane_transform != nsh_core::Matrix::IDENTITY {
            matrix = matrix.mul(&plane_transform);
        }
        if plane.id != target_root.id && plane.kind == nsh_core::ViewKind::Modal {
            let position = plane.mounted().borrow().layout_position_in_screen().ok()?;
            let origin = target_root
                .mounted()
                .borrow()
                .layout_position_in_screen()
                .ok()?;
            let scale = node.effective_scale();
            use nsh_core::{Matrix, TransformKind};
            matrix = matrix
                .mul(&Matrix::of(
                    TransformKind::TranslateX,
                    (position.x - origin.x) as f64 / scale as f64,
                ))
                .mul(&Matrix::of(
                    TransformKind::TranslateY,
                    (position.y - origin.y) as f64 / scale as f64,
                ));
        }
        let [x, y, right, bottom] = crate::render::composition::geometry::Bounds(rect)
            .transformed(matrix)?
            .0;
        Some([x, y, right - x, bottom - y])
    }
}

fn find_file_drop_target(
    node: &std::rc::Rc<crate::render::node::Node>,
    plane: &std::rc::Rc<crate::render::node::Node>,
    x: f32,
    y: f32,
) -> Option<std::rc::Rc<crate::render::node::Node>> {
    if node.pending_delete.get() || !node.visible_in_tree() {
        return None;
    }
    let children: Vec<_> = node
        .children
        .borrow()
        .iter()
        .filter_map(std::rc::Weak::upgrade)
        .collect();
    for child in children.into_iter().rev() {
        if child.kind == nsh_core::ViewKind::Modal
            && !child
                .modal
                .borrow()
                .as_ref()
                .is_some_and(|m| m.is_main_window_host())
        {
            continue;
        }
        if let Some(found) = find_file_drop_target(&child, plane, x, y) {
            return Some(found);
        }
    }
    if !node
        .interaction
        .mask()
        .contains(nsh_core::EventKind::FileDrop)
    {
        return None;
    }
    let matrix = node.input_in_root(plane).ok()??;
    let frame = node.frame.get();
    let [left, top, right, bottom] =
        crate::render::composition::geometry::Bounds([0.0, 0.0, frame.width, frame.height])
            .transformed(matrix)?
            .0;
    (x >= left && x <= right && y >= top && y <= bottom).then(|| node.clone())
}

fn encode_window_state_json(state: Option<&nsh_core::desktop::WindowState>) -> Value {
    let Some(s) = state else {
        return Value::Null;
    };
    let mode = match s.mode {
        nsh_core::desktop::WindowMode::Maximized => "maximized",
        nsh_core::desktop::WindowMode::FullScreen => "fullscreen",
        _ => "normal",
    };
    let rect = |b: nsh_core::Bounds<nsh_core::Points>| {
        json!({
            "x": b.origin.x.0,
            "y": b.origin.y.0,
            "width": b.size.width.0,
            "height": b.size.height.0,
        })
    };
    json!({
        "mode": mode,
        "minimized": s.minimized,
        "visible": s.visible,
        "focused": s.focused,
        "bounds": rect(s.bounds),
        "contentBounds": rect(s.content_bounds),
        "normalBounds": rect(s.placement.bounds),
        "scaleFactor": s.scale_factor,
    })
}
