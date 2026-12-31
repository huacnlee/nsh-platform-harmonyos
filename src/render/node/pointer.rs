//! Focus, press dispatch and pointer payload coordinates.

use std::rc::Rc;

use nsh_core::{EventKind, EventMask, EventPayload, Points, ViewKind};

use super::{Node, Result, callback};
use crate::text::typography::NativeText;

impl Node {
    /// Whether this `Modal` node belongs to the main window's inline surface
    /// hierarchy: either the hosted main `<Window>` itself (`is_main_window_host`),
    /// or a transparent unopened `<Window>` portal container wrapping it (never
    /// a separate OS sub-window or a presented dialog/overlay modal).
    pub(crate) fn is_main_surface_modal(&self) -> bool {
        let Some(modal) = self.modal.borrow().as_ref().cloned() else {
            return false;
        };
        if modal.is_main_window_host() {
            return true;
        }
        if modal.is_desktop_window() || modal.is_visible() {
            return false;
        }
        self.children
            .borrow()
            .iter()
            .filter_map(std::rc::Weak::upgrade)
            .any(|child| child.is_main_surface_modal())
    }
    pub(crate) fn input_priority(&self) -> bool {
        self.sticky_z.get().is_some() || self.pinned.get() != (0.0, 0.0)
    }
    pub(crate) fn input_visible(&self) -> bool {
        if !self.active.get()
            || self.retained.get()
            || self.leaving.get()
            || self.backface_away.get()
            || self.style.borrow().hidden
            || !self.header_item_visible()
        {
            return false;
        }
        if self.screen.borrow().as_ref().is_some_and(|s| !s.is_top()) {
            return false;
        }
        true
    }
    pub(crate) fn visible_in_tree(&self) -> bool {
        self.input_visible()
            && self
                .parent_node
                .borrow()
                .upgrade()
                .is_none_or(|parent| parent.visible_in_tree())
    }
    /// Whether `self` or an ancestor up to (not crossing) a `Modal` boundary is disabled.
    ///
    /// A `Modal` itself may be disabled via its own `disabled` prop, but a disabled
    /// background `<View>` never disables content inside a nested `<Dialog>` / `<Modal>`.
    pub(crate) fn is_disabled(&self) -> bool {
        if self.interaction.is_disabled() {
            return true;
        }
        if self.kind == ViewKind::Modal {
            return false;
        }
        self.parent_node.borrow().upgrade().is_some_and(|parent| {
            crate::input::intercept::is_disabled_in_modal_scope(
                parent,
                |n| n.interaction.is_disabled(),
                |n| n.kind == ViewKind::Modal,
                |n| n.parent_node.borrow().upgrade(),
            )
        })
    }
    /// Refreshes native `<Input>` editors and wrappers inside `self`'s subtree
    /// (stopping at child `Modal` boundaries) after a `disabled` transition or
    /// reparent across a disabled boundary.
    pub(crate) fn refresh_disabled_subtree(self: &Rc<Self>) -> Result<()> {
        let mut stack: Vec<Rc<Node>> = vec![self.clone()];
        let mut is_root = true;
        while let Some(node) = stack.pop() {
            if !is_root && node.kind == ViewKind::Modal {
                continue;
            }
            is_root = false;
            let now_disabled = node.is_disabled();
            if node.applied_disabled.replace(now_disabled) == now_disabled {
                continue;
            }
            if let Some(input) = node.input.borrow().as_ref() {
                input.update();
            }
            if node.wrapper.borrow().is_some() {
                node.update_wrapper()?;
            }
            let children = node.children.borrow();
            for weak in children.iter() {
                if let Some(child) = weak.upgrade() {
                    stack.push(child);
                }
            }
        }
        Ok(())
    }
    pub(crate) fn emit(&self, event: EventKind, payload: EventPayload) {
        if self.leaving.get() && event != EventKind::Dismiss {
            return;
        }
        if self.active.get() || event == EventKind::Dismiss {
            if matches!(
                event,
                EventKind::Focus | EventKind::PressDown | EventKind::Press
            ) {
                self.host.activate(self.dispatcher.clone());
            }
            if matches!(event, EventKind::Focus | EventKind::Blur) {
                #[cfg(feature = "api-23")]
                if self.kind == ViewKind::Input && self.has_accessibility_provider() {
                    callback(|| {
                        self.accessibility_provider
                            .input_focus(event == EventKind::Focus)
                    });
                }
                if event == EventKind::Focus {
                    let _ = self.set_focused_text_link(None);
                    self.key_focus.replace(self.weak.clone());
                    if let Some(route) = self.dispatcher.upgrade() {
                        route.keyboard.lock().unwrap().custom_ime_attach_failed = None;
                        if crate::input::keyboard::is_surface_custom_ime_active(self, &route) {
                            let surface_id = crate::app::session::dispatcher_surface_id(&route);
                            self.host.claim_custom_ime_surface(surface_id, &route);
                        }
                    }
                } else if self.key_focus.borrow().ptr_eq(&self.weak) {
                    self.key_focus.replace(Default::default());
                }
                if matches!(self.kind, ViewKind::Input | ViewKind::Native)
                    && let Some(route) = self.dispatcher.upgrade()
                {
                    let input_changed = {
                        let mut keyboard = route.keyboard.lock().unwrap();
                        let prev = keyboard.input;
                        if event == EventKind::Focus {
                            keyboard.focused = Some(self.id);
                            if self.kind == ViewKind::Input {
                                keyboard.input = Some(self.id);
                            }
                        } else {
                            if keyboard.focused == Some(self.id) {
                                keyboard.focused = None;
                            }
                            if keyboard.input == Some(self.id) {
                                keyboard.input = None;
                            }
                        }
                        keyboard.input != prev
                    };
                    if input_changed {
                        route.send(crate::app::runtime::Message::InputFocusChanged);
                    }
                }
                callback(|| {
                    self.interaction.state(
                        self,
                        nsh_core::tailwind::state::FOCUSED,
                        event == EventKind::Focus,
                    )
                });
                self.sync_custom_ime();
            }
            if event == EventKind::Dismiss {
                self.clear_custom_ime_attach_failed();
                self.sync_custom_ime();
            }
            self.control.dispatch_event(self.id, event, payload);
        }
    }
    pub(crate) fn set_events(self: &Rc<Self>, events: EventMask) -> Result<()> {
        self.interaction.events(self, events)
    }
    #[cfg(feature = "api-23")]
    pub(crate) fn pressable_text_links(&self) -> Vec<(nsh_core::TextLink, Vec<[f32; 4]>)> {
        self.raster
            .borrow()
            .as_ref()
            .and_then(|layout| layout.0.downcast_ref::<NativeText>())
            .map(|raster| {
                raster
                    .links
                    .iter()
                    .filter(|(link, boxes)| {
                        link.events.contains(EventKind::Press) && !boxes.is_empty()
                    })
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }
    pub(crate) fn single_pressable_text_link(&self) -> Option<nsh_core::NodeId> {
        if self.kind != ViewKind::Text {
            return None;
        }
        let raster = self.raster.borrow();
        let native = raster.as_ref()?.0.downcast_ref::<NativeText>()?;
        let mut found = None;
        for (link, boxes) in &native.links {
            if link.events.contains(EventKind::Press) && !boxes.is_empty() {
                if found.is_some() {
                    return None;
                }
                found = Some(link.node);
            }
        }
        found
    }
    /// Splices visible inline child views' accessible labels into `source`
    /// in place of `\u{FFFC}` attachment placeholders (#7953).
    /// Matches `\u{FFFC}` placeholders against `self.children` *before* stripping
    /// hidden spans so a hidden span's attachment never shifts `child_idx`.
    pub(crate) fn spliced_spoken_text(&self, source: &nsh_core::AttributedText) -> String {
        let children: Vec<Rc<Node>> = self
            .children
            .borrow()
            .iter()
            .filter_map(std::rc::Weak::upgrade)
            .collect();
        let child_labels: Vec<Option<String>> = children
            .iter()
            .map(|child| {
                if child.style.borrow().hidden || child.accessibility_state.spec.borrow().hidden {
                    None
                } else {
                    let spoken = child.accessibility_state.label(child);
                    (!spoken.is_empty()).then_some(spoken)
                }
            })
            .collect();
        let label_refs: Vec<Option<&str>> = child_labels.iter().map(|s| s.as_deref()).collect();
        crate::accessibility::value::splice_spoken_text(source, &label_refs)
    }
    pub(crate) fn spoken_text(&self) -> Option<String> {
        let raster = self.raster.borrow();
        let native = raster.as_ref()?.0.downcast_ref::<NativeText>()?;
        if native.source.attachments.is_empty() {
            return Some(native.source.visible_text().into_owned());
        }
        Some(self.spliced_spoken_text(&native.source))
    }
    /// Scrolls ancestor `Scroller`s so `rect` (in `self`'s local coordinates) is visible.
    pub(crate) fn scroll_rect_into_view(
        self: &Rc<Self>,
        rect: crate::render::geometry::Rect,
    ) -> Result<()> {
        let frame = self.frame.get();
        let (mut rx, mut ry) = (frame.x + rect.x, frame.y + rect.y);
        let (rw, rh) = (rect.width.max(0.0), rect.height.max(0.0));
        let mut parent = self.parent_node.borrow().upgrade();
        for _ in 0..1024 {
            let Some(ancestor) = parent else {
                break;
            };
            if let Some(scroll) = ancestor.scroll.borrow().as_ref() {
                let (ox, oy) = scroll.nsh_offset();
                let (vw, vh) = scroll.current_viewport();
                let mut nx = ox;
                let mut ny = oy;
                if vw > 0.0 {
                    if rx < ox {
                        nx = rx;
                    } else if rx + rw > ox + vw {
                        nx = (rx + rw - vw).min(rx);
                    }
                }
                if vh > 0.0 {
                    if ry < oy {
                        ny = ry;
                    } else if ry + rh > oy + vh {
                        ny = (ry + rh - vh).min(ry);
                    }
                }
                if (nx - ox).abs() > 0.5 || (ny - oy).abs() > 0.5 {
                    scroll.command_to(nx.max(0.0), ny.max(0.0), false)?;
                }
                rx -= nx.max(0.0);
                ry -= ny.max(0.0);
            }
            let pf = ancestor.frame.get();
            rx += pf.x;
            ry += pf.y;
            parent = ancestor.parent_node.borrow().upgrade();
        }
        Ok(())
    }
    /// Returns direct children sorted in visual reading order for `Scroll` and
    /// `screen_order` containers, honoring `ViewProps.right_to_left` (#8612).
    pub(crate) fn children_in_reading_order(&self) -> Vec<Rc<Node>> {
        let mut kids: Vec<Rc<Node>> = self
            .children
            .borrow()
            .iter()
            .filter_map(std::rc::Weak::upgrade)
            .collect();
        if kids.len() < 2 {
            return kids;
        }
        let axis = if let Some(scroller) = self.scroll.borrow().as_ref() {
            Some(if scroller.is_horizontal() {
                nsh_core::geometry::Axis::Horizontal
            } else {
                nsh_core::geometry::Axis::Vertical
            })
        } else {
            self.interaction.screen_order()
        };
        let Some(axis) = axis else {
            return kids;
        };
        if self.interaction.right_to_left() && axis == nsh_core::geometry::Axis::Horizontal {
            nsh_core::scroll::reading_order(axis, &mut kids, |child| {
                let f = child.frame.get();
                nsh_core::Point::new(Points(-(f.x + f.width + 196_608.0)), Points(f.y))
            });
        } else {
            nsh_core::scroll::reading_order(axis, &mut kids, |child| {
                let f = child.frame.get();
                nsh_core::Point::new(Points(f.x), Points(f.y))
            });
        }
        kids
    }
    /// Implements `Command::EndPresses` (#9006): suppresses pending `Press` and
    /// `LongPress` across `self`'s subtree and clears `state::PRESSED` (and
    /// native editor press tracking), while letting `PressUp` still fire on lift.
    pub(crate) fn end_presses(self: &Rc<Self>) -> Result<()> {
        let mut stack = vec![self.clone()];
        while let Some(node) = stack.pop() {
            node.touches.borrow_mut().end_press_for(node.id);
            node.interaction
                .state(&node, nsh_core::tailwind::state::PRESSED, false)?;
            if let Some(input) = node.input.borrow().as_ref() {
                input.end_press();
            }
            for child in node
                .children
                .borrow()
                .iter()
                .filter_map(std::rc::Weak::upgrade)
            {
                stack.push(child);
            }
        }
        Ok(())
    }
    /// Blurs any focused node, input, WebView, or inline TextLink within `self`'s
    /// subtree (not crossing a `Modal` boundary, #7844).
    pub(crate) fn clear_focus_within(self: &Rc<Self>) -> Result<()> {
        let within = |candidate: &Node| -> bool {
            let mut cur = candidate.self_ref();
            while let Some(node) = cur {
                if node.id == self.id {
                    return true;
                }
                if node.kind == ViewKind::Modal {
                    return false;
                }
                cur = node.parent_node.borrow().upgrade();
            }
            false
        };
        if let Some((text_id, _)) = self.focused_text_link.get()
            && let Some(text_node) = self.node_by_id(text_id)
            && within(&text_node)
        {
            self.set_focused_text_link(None)?;
        }
        let focused = self.key_focus.borrow().upgrade();
        if let Some(focused) = focused
            && within(&focused)
        {
            if let Some(input) = focused.input.borrow().as_ref() {
                input.focus(false)?;
            } else if let Some(web) = focused.web.borrow().as_ref() {
                web.command(nsh_core::Command::Blur)?;
            } else {
                let _ = focused.interaction.command_focus(&focused, false)?;
            }
        }
        if let Some(route) = self.dispatcher.upgrade() {
            let (input_id, keyboard_focused_id) = {
                let kb = route.keyboard.lock().unwrap();
                (kb.input, kb.focused)
            };
            if let Some(input_id) = input_id
                && let Some(input_node) = self.node_by_id(input_id)
                && within(&input_node)
                && let Some(input) = input_node.input.borrow().as_ref()
            {
                input.focus(false)?;
            }
            if let Some(focused_id) = keyboard_focused_id
                && let Some(web_node) = self.node_by_id(focused_id)
                && within(&web_node)
                && let Some(web) = web_node.web.borrow().as_ref()
            {
                web.command(nsh_core::Command::Blur)?;
            }
        }
        Ok(())
    }
    pub(crate) fn text_listens(&self, event: EventKind) -> bool {
        self.raster
            .borrow()
            .as_ref()
            .and_then(|layout| layout.0.downcast_ref::<NativeText>())
            .is_some_and(|raster| {
                raster
                    .links
                    .iter()
                    .any(|(link, _)| link.events.contains(event))
            })
    }
    pub(crate) fn text_link_at(
        &self,
        event: EventKind,
        x: f32,
        y: f32,
    ) -> Option<nsh_core::NodeId> {
        let raster = self.raster.borrow();
        raster
            .as_ref()
            .and_then(|layout| layout.0.downcast_ref::<NativeText>())
            .and_then(|raster| {
                let content = self.content.get();
                let x = x - content.x;
                let y = y - content.y;
                raster
                    .links
                    .iter()
                    .filter(|(link, rects)| {
                        link.events.contains(event)
                            && rects
                                .iter()
                                .any(|r| x >= r[0] && x < r[2] && y >= r[1] && y < r[3])
                    })
                    .min_by_key(|(link, _)| link.end - link.start)
                    .map(|(link, _)| link.node)
            })
    }
    pub(crate) fn press(&self, event: EventKind, x: f32, y: f32) {
        let allowed = if event == EventKind::LongPress {
            self.touches.borrow().long_press_allowed(self.id)
        } else {
            self.touches.borrow().press_allowed(self.id)
        };
        if !allowed {
            return;
        }
        let target = self.text_link_at(event, x, y);
        let payload = self.press_payload(x, y);
        if let Some(id) = target {
            if self.active.get() {
                self.control.dispatch_event(id, event, payload);
            }
        } else if self.interaction.mask().contains(event) {
            self.emit(event, payload);
        }
    }
    pub(crate) fn pointer_positions(
        &self,
        x: f32,
        y: f32,
    ) -> (nsh_core::Point<Points>, nsh_core::Point<Points>) {
        let position = nsh_core::Point::new(Points(x), Points(y));
        let mut page_position = position;
        if self.id != nsh_core::ROOT_ID && self.kind != ViewKind::Modal {
            let mut top = self.parent_node.borrow().upgrade();
            while let Some(root) = top {
                if root.id == nsh_core::ROOT_ID || root.kind == ViewKind::Modal {
                    let mapped =
                        self.input_in_root(&root).ok().flatten().and_then(|matrix| {
                            crate::render::geometry::page_point(&matrix.0, (x, y))
                        });
                    if let Some((x, y)) = mapped {
                        page_position = nsh_core::Point::new(Points(x), Points(y));
                    } else if let (Ok(node), Ok(origin)) = (
                        self.mounted().borrow().layout_position_in_window(),
                        root.mounted().borrow().layout_position_in_window(),
                    ) {
                        let scale = self.effective_scale();
                        page_position = nsh_core::Point::new(
                            Points((node.x - origin.x) as f32 / scale + x),
                            Points((node.y - origin.y) as f32 / scale + y),
                        );
                    }
                    break;
                }
                top = root.parent_node.borrow().upgrade();
            }
        }
        (position, page_position)
    }
    pub(crate) fn press_payload(&self, x: f32, y: f32) -> EventPayload {
        let (position, page_position) = self.pointer_positions(x, y);
        EventPayload::Press(nsh_core::PressEvent {
            position,
            page_position,
            modifiers: self.host.modifiers(),
            clicks: self.touches.borrow().clicks(),
        })
    }
    pub(crate) fn mouse_payload(
        &self,
        x: f32,
        y: f32,
        button: Option<nsh_core::MouseButton>,
    ) -> EventPayload {
        let (position, page_position) = self.pointer_positions(x, y);
        EventPayload::Mouse(nsh_core::MouseEvent::new(
            position,
            page_position,
            self.host.modifiers(),
            button,
        ))
    }
    pub(crate) fn mouse_up_payload(
        &self,
        x: f32,
        y: f32,
        button: nsh_core::MouseButton,
    ) -> EventPayload {
        let (position, page_position) = self.pointer_positions(x, y);
        EventPayload::Mouse(nsh_core::MouseEvent::released(
            position,
            page_position,
            self.host.modifiers(),
            button,
        ))
    }
    pub(crate) fn wheel_payload(
        &self,
        x: f32,
        y: f32,
        delta: nsh_core::WheelDelta,
        modifiers: nsh_core::keymap::Modifiers,
    ) -> EventPayload {
        let (position, page_position) = self.pointer_positions(x, y);
        EventPayload::Wheel(nsh_core::WheelEvent::new(
            position,
            page_position,
            delta,
            modifiers,
        ))
    }
    pub(crate) fn pinch_payload(
        &self,
        x: f32,
        y: f32,
        delta: f32,
        phase: nsh_core::PinchPhase,
        modifiers: nsh_core::keymap::Modifiers,
    ) -> EventPayload {
        let (position, page_position) = self.pointer_positions(x, y);
        EventPayload::Pinch(nsh_core::PinchEvent::new(
            position,
            page_position,
            nsh_core::geometry::Percentage(delta),
            phase,
            modifiers,
        ))
    }
    pub(crate) fn context_menu_payload(&self, x: f32, y: f32) -> EventPayload {
        let (position, page_position) = self.pointer_positions(x, y);
        EventPayload::ContextMenu(nsh_core::ContextMenuEvent::new(
            position,
            page_position,
            self.host.modifiers(),
            Some(nsh_core::PointerType::Mouse),
        ))
    }
    pub(crate) fn press_feedback_allowed(&self) -> bool {
        if !self.touches.borrow().press_feedback_not_suppressed(self.id) {
            return false;
        }
        if self.kind == ViewKind::Input {
            return true;
        }
        let mut policy = self
            .scroll
            .borrow()
            .as_ref()
            .map(|scroll| scroll.keyboard_taps());
        let mut parent = self.parent_node.borrow().upgrade();
        while policy.is_none() {
            let Some(node) = parent else { break };
            if node.kind == ViewKind::Input {
                return true;
            }
            policy = node
                .scroll
                .borrow()
                .as_ref()
                .map(|scroll| scroll.keyboard_taps());
            parent = node.parent_node.borrow().upgrade();
        }
        policy != Some(nsh_core::KeyboardTaps::Never)
            || self.platform.get().keyboard_height.0 <= 0.0
            || self
                .dispatcher
                .upgrade()
                .is_none_or(|route| route.keyboard.lock().unwrap().input.is_none())
    }

    fn has_clip_path_in_chain(&self) -> bool {
        if self.style.borrow().clip_path().is_some() {
            return true;
        }
        if self.id == nsh_core::ROOT_ID || self.kind == ViewKind::Modal {
            return false;
        }
        let mut parent = self.parent_node.borrow().upgrade();
        while let Some(node) = parent {
            if node.style.borrow().clip_path().is_some() {
                return true;
            }
            if node.id == nsh_core::ROOT_ID || node.kind == ViewKind::Modal {
                break;
            }
            parent = node.parent_node.borrow().upgrade();
        }
        false
    }

    /// Returns whether node-local `(x, y)` in vp falls inside this node's and all ancestors' `clipPath`.
    pub(crate) fn hit_within_clip_path(&self, x: f32, y: f32) -> bool {
        if !self.has_clip_path_in_chain() {
            return true;
        }
        let check_node = |node: &Node, px: f32, py: f32| -> bool {
            let style = node.style.borrow();
            let Some(clip) = style.clip_path() else {
                return true;
            };
            let frame = node.frame.get();
            clip.contains(
                nsh_core::geometry::size(Points(frame.width), Points(frame.height)),
                nsh_core::geometry::point(Points(px), Points(py)),
            )
        };
        if !check_node(self, x, y) {
            return false;
        }
        if self.id == nsh_core::ROOT_ID || self.kind == ViewKind::Modal {
            return true;
        }
        let Some(first_parent) = self.parent_node.borrow().upgrade() else {
            return true;
        };
        let Ok(matrix) = self.input_to_parent(&first_parent) else {
            return false;
        };
        let Some(mut pt) = crate::render::geometry::page_point(&matrix.0, (x, y)) else {
            return false;
        };
        let mut current = first_parent;
        loop {
            if !check_node(&current, pt.0, pt.1) {
                return false;
            }
            if current.id == nsh_core::ROOT_ID || current.kind == ViewKind::Modal {
                return true;
            }
            let Some(next_parent) = current.parent_node.borrow().upgrade() else {
                return true;
            };
            let Ok(matrix) = current.input_to_parent(&next_parent) else {
                return false;
            };
            let Some(mapped) = crate::render::geometry::page_point(&matrix.0, pt) else {
                return false;
            };
            pt = mapped;
            current = next_parent;
        }
    }
}
