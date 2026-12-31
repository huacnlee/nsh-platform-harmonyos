//! Optional provider metadata for semantic leaves, without hiding native widget trees.
use std::{
    cell::{Cell, RefCell},
    ffi::CStr,
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

use nsh_core::{Accessibility, Checked, EventKind, EventPayload, PayloadValue, ViewKind};
use ohos_accessibility_binding::{
    AccessibilityError as E, AccessibleRect, ActionArguments, ActionType as A, ElementInfo,
    ElementInfoList, EventInfo, EventType, FocusMoveDirection, FocusType, ProviderCallbacks,
    RangeInfo, SearchMode,
};
use ohos_arkui_binding::{
    component::{accessibility::NodeAccessibility, attribute::ArkUICommonAttribute},
    types::{attribute::ArkUINodeAttributeType as Attribute, view::AccessibilityMode},
};

use super::action_descriptions::ActionDescriptions;
use crate::render::node::{Error, Node, Result};

static NEXT_INSTANCE: AtomicU64 = AtomicU64::new(1);
#[derive(Clone)]
struct VirtualLink {
    node_id: nsh_core::NodeId,
    text: String,
    local_rect: [f32; 4],
    bounds: AccessibleRect,
    focused: bool,
}

#[derive(Default)]
struct Snapshot {
    spec: Accessibility,
    label: String,
    locale: String,
    bounds: AccessibleRect,
    lines: Vec<AccessibleRect>,
    links: Vec<VirtualLink>,
    visible: bool,
    focused: bool,
    editor: Option<Editor>,
    actions: Vec<(A, &'static CStr)>,
}
#[derive(Clone, Copy)]
struct Editor {
    selection: (i32, i32),
    focused: bool,
    editable: bool,
    secure: bool,
}
#[derive(Default)]
pub(crate) struct State {
    instance: Cell<u64>,
    suppressed: Cell<bool>,
    registration: RefCell<Option<NodeAccessibility>>,
    snapshot: Arc<Mutex<Snapshot>>,
}
impl State {
    pub(crate) fn hides_native_children(&self) -> bool {
        self.registration.borrow().is_some()
    }
    pub(crate) fn clear(&self) {
        self.registration.borrow_mut().take();
    }
    pub(crate) fn configure(&self, owner: &Rc<Node>) -> Result<()> {
        let existing = self.registration.borrow().is_some();
        let was_providing = self.suppressed.get();
        let spec = owner.accessibility_state.spec.borrow();
        let editor = super::value::document_selection(&spec).and_then(|selection| {
            let input = owner.input.borrow();
            let input = input.as_ref()?;
            Some(Editor {
                selection,
                focused: input.is_focused(),
                editable: input.is_editable(),
                secure: input.is_secure(),
            })
        });
        let multi_link_text = owner.kind == ViewKind::Text
            && !owner.interaction.mask().contains(EventKind::Press)
            && owner.pressable_text_links().len() > 1;
        let needs_provider = if owner.kind == ViewKind::Input {
            editor.is_some()
        } else {
            multi_link_text
                || super::value::range_value(&spec).is_some()
                || spec
                    .actions
                    .iter()
                    .any(|action| matches!(action.name.as_ref(), "increment" | "decrement"))
        };
        let semantic_leaf =
            owner.children.borrow().is_empty() || spec.accessible == Some(true) || multi_link_text;
        let eligible = !owner.wrapper_owns_semantics()
            && semantic_leaf
            && !spec.hidden
            && spec.accessible != Some(false)
            && !matches!(
                owner.kind,
                ViewKind::Scroll | ViewKind::WebView | ViewKind::Video | ViewKind::Native
            )
            && needs_provider;
        if !eligible {
            self.clear();
            if self.suppressed.get() && !owner.wrapper_owns_semantics() {
                // Restore native metadata when the virtual leaf retires.
                crate::accessibility::node::configure(owner, &Accessibility::default(), &spec)?;
                owner.interaction.label(owner, spec.label.clone())?;
                let mode = if spec.hidden {
                    AccessibilityMode::DisabledForDescendants
                } else {
                    match spec.accessible {
                        Some(true) => AccessibilityMode::Enabled,
                        Some(false) => AccessibilityMode::Disabled,
                        None => AccessibilityMode::Auto,
                    }
                };
                let native = owner.native.borrow();
                native.set_i32_attribute(Attribute::AccessibilityMode, mode.into())?;
                native.set_bool_attribute(
                    Attribute::AccessibilityGroup,
                    spec.accessible == Some(true),
                )?;
                self.suppressed.set(false);
            }
            if was_providing {
                for child in owner
                    .children
                    .borrow()
                    .iter()
                    .filter_map(std::rc::Weak::upgrade)
                {
                    child.accessibility_state.changed(&child);
                }
            }
            return Ok(());
        }
        self.update_snapshot(owner, &spec, editor)?;
        drop(spec);
        if self.registration.borrow().is_none() {
            if self.instance.get() == 0 {
                self.instance.set(
                    NEXT_INSTANCE
                        .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
                        .map_err(|_| Error::Unsupported("exhausted accessibility generations"))?,
                );
            }
            let registration = NodeAccessibility::new(
                &owner.native,
                &format!("nsh-access-{}", self.instance.get()),
                Callbacks {
                    snapshot: self.snapshot.clone(),
                    control: owner.control.clone(),
                    node: owner.id,
                    dispatcher: owner.dispatcher.clone(),
                    last_a11y_step: owner.last_a11y_step.clone(),
                },
            )?;
            *self.registration.borrow_mut() = Some(registration);
        }
        // The virtual root is structural. Grouping the host would merge that
        // root with its content and prevent a reader from traversing it.
        owner
            .native
            .borrow()
            .set_bool_attribute(Attribute::AccessibilityGroup, false)?;
        // Keep the host as the native traversal anchor; its semantic text and
        // role belong only to the virtual element below.
        owner.native.borrow().set_i32_attribute(
            Attribute::AccessibilityMode,
            AccessibilityMode::Enabled.into(),
        )?;
        {
            let native = owner.native.borrow();
            native.reset_attribute(Attribute::AccessibilityRole)?;
            native.reset_attribute(Attribute::AccessibilityValue)?;
            native.set_string_attribute(Attribute::AccessibilityText, "")?;
            native.set_string_attribute(Attribute::AccessibilityDescription, "")?;
        }
        self.suppressed.set(true);
        if !was_providing {
            for child in owner
                .children
                .borrow()
                .iter()
                .filter_map(std::rc::Weak::upgrade)
            {
                child.accessibility_state.changed(&child);
            }
        }
        if existing {
            self.send_event(EventType::PageContentUpdate)?;
        }
        Ok(())
    }
    pub(crate) fn input_focus(&self, focused: bool) -> Result<()> {
        if let Some(editor) = self.snapshot.lock().unwrap().editor.as_mut() {
            editor.focused = focused;
        }
        self.send_event(EventType::FocusNodeUpdate)
    }
    pub(crate) fn send_event(&self, event_type: EventType) -> Result<()> {
        self.send_event_for(1, event_type)
    }
    pub(crate) fn send_event_for(&self, element_id: i32, event_type: EventType) -> Result<()> {
        let registration = self.registration.borrow();
        let Some(registration) = registration.as_ref() else {
            return Ok(());
        };
        let mut element = ElementInfo::new()?;
        {
            let snapshot = self.snapshot.lock().unwrap();
            if element_id >= 2 {
                if ((element_id - 2) as usize) >= snapshot.links.len() {
                    return Ok(());
                }
                snapshot.link(element_id, &mut element)?;
            } else {
                snapshot.fill(&mut element)?;
            }
        }
        let mut event = EventInfo::new()?;
        event
            .set_event_type(event_type)?
            .set_element_info(&element)?;
        if event_type == EventType::RequestAccessibilityFocus {
            event.set_request_focus_id(element_id)?;
        }
        registration.send_event(&event);
        Ok(())
    }
    pub(crate) fn bounds(&self, owner: &Node) -> Result<()> {
        if self.registration.borrow().is_none() {
            return Ok(());
        }
        let geometry = Geometry::read(owner);
        self.snapshot.lock().unwrap().set_geometry(geometry);
        Ok(())
    }
    fn update_snapshot(
        &self,
        owner: &Node,
        spec: &Accessibility,
        editor: Option<Editor>,
    ) -> Result<()> {
        // Read ArkUI on the UI thread before locking. A provider query must
        // see the selection offsets and its line boxes from the same update.
        let geometry = Geometry::read(owner);
        let label = owner.accessibility_state.label(owner);
        let locale = owner.spoken_locale().to_string();
        let visible = owner.visible_in_tree();
        let mut actions = Snapshot::actions(spec)?;
        if editor.is_some() && !actions.iter().any(|(kind, _)| *kind == A::Click) {
            actions.push((A::Click, c"focus editor"));
        }
        let links = build_virtual_links(owner, &geometry);
        let mut snapshot = self.snapshot.lock().unwrap();
        let prev_focused_links: rustc_hash::FxHashSet<nsh_core::NodeId> = snapshot
            .links
            .iter()
            .filter(|l| l.focused)
            .map(|l| l.node_id)
            .collect();
        snapshot.spec = spec.clone();
        snapshot.label = label;
        snapshot.locale = locale;
        snapshot.visible = visible;
        snapshot.editor = editor;
        snapshot.actions = actions;
        snapshot.links = links
            .into_iter()
            .map(|mut l| {
                l.focused = prev_focused_links.contains(&l.node_id);
                l
            })
            .collect();
        snapshot.set_geometry(geometry);
        Ok(())
    }
}

struct Geometry {
    bounds: AccessibleRect,
    sink: Option<(i32, i32)>,
    scale: f32,
}

impl Geometry {
    fn read(owner: &Node) -> Self {
        // The one-point keyboard sink follows the caret. Its parent is the
        // editor viewport, which remains the focus target for any selection.
        let parent = if owner.kind == ViewKind::Input {
            owner.parent_node.borrow().upgrade()
        } else {
            None
        };
        let viewport = parent.as_deref().unwrap_or(owner);
        let frame = viewport.frame.get();
        let scale = viewport.scale.get();
        let origin = viewport.native.borrow().layout_position_in_screen().ok();
        // A position-only update can run before ArkUI publishes the new
        // screen position. Use the same local pixels as the layout pass.
        let sink = parent.as_ref().and(origin.as_ref()).map(|pos| {
            let offset = owner.pixel_bounds();
            (
                pos.x.saturating_add(offset.x),
                pos.y.saturating_add(offset.y),
            )
        });
        let (left, top) = origin.map_or((0, 0), |pos| (pos.x, pos.y));
        Self {
            bounds: AccessibleRect {
                left,
                top,
                right: left.saturating_add((frame.width * scale).round() as i32),
                bottom: top.saturating_add((frame.height * scale).round() as i32),
            },
            sink,
            scale,
        }
    }
}

fn build_virtual_links(owner: &Node, geometry: &Geometry) -> Vec<VirtualLink> {
    if owner.kind != ViewKind::Text || owner.interaction.mask().contains(EventKind::Press) {
        return Vec::new();
    }
    let raster = owner.raster.borrow();
    let Some(native) = raster.as_ref().and_then(|layout| {
        layout
            .0
            .downcast_ref::<crate::text::typography::NativeText>()
    }) else {
        return Vec::new();
    };
    let pressable: Vec<_> = native
        .links
        .iter()
        .filter(|(link, rects)| link.events.contains(EventKind::Press) && !rects.is_empty())
        .collect();
    if pressable.len() <= 1 {
        return Vec::new();
    }
    let utf16: Vec<u16> = native.text.encode_utf16().collect();
    let content = owner.content.get();
    let scale = geometry.scale;
    let mut out = Vec::with_capacity(pressable.len());
    for (link, rects) in pressable {
        let Some([l, t, r, b]) = rects.iter().fold(None::<[f32; 4]>, |acc, r| {
            Some(match acc {
                Some([l, t, ri, b]) => [l.min(r[0]), t.min(r[1]), ri.max(r[2]), b.max(r[3])],
                None => *r,
            })
        }) else {
            continue;
        };
        let start = (link.start as usize).min(utf16.len());
        let end = (link.end as usize).min(utf16.len()).max(start);
        let text = String::from_utf16_lossy(&utf16[start..end]);
        let local_rect = [content.x + l, content.y + t, content.x + r, content.y + b];
        let bounds = project_link_rect(local_rect, geometry.bounds, scale);
        out.push(VirtualLink {
            node_id: link.node,
            text,
            local_rect,
            bounds,
            focused: false,
        });
    }
    out
}

fn project_link_rect(local_rect: [f32; 4], origin: AccessibleRect, scale: f32) -> AccessibleRect {
    AccessibleRect {
        left: origin
            .left
            .saturating_add((local_rect[0] * scale).round() as i32),
        top: origin
            .top
            .saturating_add((local_rect[1] * scale).round() as i32),
        right: origin
            .left
            .saturating_add((local_rect[2] * scale).round() as i32),
        bottom: origin
            .top
            .saturating_add((local_rect[3] * scale).round() as i32),
    }
}

struct Callbacks {
    snapshot: Arc<Mutex<Snapshot>>,
    control: nsh_engine::EngineControl,
    node: nsh_core::NodeId,
    dispatcher: std::sync::Weak<crate::app::runtime::Dispatcher>,
    last_a11y_step: Arc<Mutex<Option<(nsh_core::NodeId, std::time::Instant)>>>,
}
impl Snapshot {
    fn set_geometry(
        &mut self,
        Geometry {
            bounds,
            sink,
            scale,
        }: Geometry,
    ) {
        self.bounds = bounds;
        for link in &mut self.links {
            link.bounds = project_link_rect(link.local_rect, bounds, scale);
        }
        self.lines.clear();
        let (Some(sink), Some(editor), Some(value)) = (sink, self.editor, &self.spec.value) else {
            return;
        };
        let caret = editor.selection.0 == editor.selection.1;
        let viewport = [bounds.left, bounds.top, bounds.right, bounds.bottom];
        for &line in value.text_selection_rects.iter() {
            if let Some([left, top, right, bottom]) =
                super::selection::screen_line(line, sink, scale, viewport, caret)
            {
                self.lines.push(AccessibleRect {
                    left,
                    top,
                    right,
                    bottom,
                });
            }
        }
    }
    fn root(&self, element: &mut ElementInfo<'_>) -> ohos_accessibility_binding::Result<()> {
        element
            .set_element_id(0)?
            .set_parent_id(-2_100_000)?
            .set_component_type("root")?
            .set_enabled(true)?
            .set_focusable(false)?
            .set_accessibility_group(false)?
            .set_accessibility_level("no")?
            .set_screen_rect(self.bounds)?
            .set_visible(self.visible)?
            .set_child_node_ids(&[1])?;
        Ok(())
    }
    fn actions(spec: &Accessibility) -> Result<Vec<(A, &'static CStr)>> {
        let mut actions = vec![
            (A::GainAccessibilityFocus, c"accessibility focus"),
            (A::ClearAccessibilityFocus, c"clear accessibility focus"),
        ];
        let mut dynamic = Vec::new();
        for action in &spec.actions {
            let (kind, name) = match action.name.as_ref() {
                "activate" => (A::Click, c"activate"),
                "longpress" => (A::LongClick, c"longpress"),
                "increment" => (A::ScrollForward, c"increment"),
                "decrement" => (A::ScrollBackward, c"decrement"),
                "copy" => (A::Copy, c"copy"),
                "cut" => (A::Cut, c"cut"),
                "paste" => (A::Paste, c"paste"),
                _ => continue,
            };
            if let Some(label) = action.label.as_deref() {
                dynamic.push((actions.len(), label));
            }
            actions.push((kind, name));
        }
        if !dynamic.is_empty() {
            let labels: Vec<_> = dynamic.iter().map(|(_, label)| *label).collect();
            match ActionDescriptions::intern(&labels) {
                Ok(labels) => {
                    for ((index, _), label) in dynamic.into_iter().zip(labels) {
                        actions[index].1 = label;
                    }
                }
                Err(error) => {
                    log::warn!("OHOS accessibility action labels: {error:?}; using action names")
                }
            }
        }
        Ok(actions)
    }
    fn child_count(&self) -> usize {
        if !self.links.is_empty() {
            self.links.len()
        } else {
            self.lines.len()
        }
    }
    fn document(&self) -> Option<&str> {
        let editor = self.editor?;
        if editor.secure {
            return None;
        }
        self.spec.value.as_ref()?.text.as_deref()
    }
    fn link(
        &self,
        id: i32,
        element: &mut ElementInfo<'_>,
    ) -> ohos_accessibility_binding::Result<()> {
        let link = self.links.get((id - 2) as usize).ok_or(E::BadParameter)?;
        element
            .set_element_id(id)?
            .set_parent_id(1)?
            .set_component_type("link")?
            .set_accessibility_text(&link.text.replace('\0', "\u{fffd}"))?
            .set_screen_rect(link.bounds)?
            .set_visible(self.visible)?
            .set_enabled(!self.spec.state.disabled)?
            .set_focusable(true)?
            .set_clickable(true)?
            .set_accessibility_level("yes")?
            .set_accessibility_focused(link.focused)?
            .set_operation_actions(&[
                (A::GainAccessibilityFocus, c"accessibility focus"),
                (A::ClearAccessibilityFocus, c"clear accessibility focus"),
                (A::Click, c"activate"),
            ])?;
        Ok(())
    }
    // Geometry only. The editor retains the document, UTF-16 offsets,
    // focus and actions. A caret is unselected and has no text of its own.
    fn line(
        &self,
        id: i32,
        element: &mut ElementInfo<'_>,
    ) -> ohos_accessibility_binding::Result<()> {
        let rect = self.lines.get((id - 2) as usize).ok_or(E::BadParameter)?;
        element
            .set_element_id(id)?
            .set_parent_id(1)?
            .set_component_type("Span")?
            .set_screen_rect(*rect)?
            .set_visible(self.visible)?
            .set_enabled(!self.spec.state.disabled)?
            .set_selected(self.editor.is_some_and(|e| e.selection.0 != e.selection.1))?
            .set_focusable(false)?
            .set_clickable(false)?
            .set_accessibility_level("no")?;
        Ok(())
    }
    fn fill(&self, element: &mut ElementInfo<'_>) -> ohos_accessibility_binding::Result<()> {
        let component = match crate::accessibility::value::role_str(self.spec.role) {
            _ if self.editor.is_some() => "TextArea",
            "" => "text",
            role => role,
        };
        // Keep the editable contents identical to the document whose UTF-16
        // offsets we report, masking secure password fields as bullets (#8802).
        let contents = if let Some(editor) = self.editor {
            element
                .set_editable(editor.editable)?
                .set_focused(editor.focused)?
                .set_selected_text_start(editor.selection.0)?
                .set_selected_text_end(editor.selection.1)?;
            if editor.secure {
                let len = self
                    .spec
                    .value
                    .as_ref()
                    .and_then(|v| v.text.as_deref())
                    .map_or(0, |s| s.chars().count());
                "•".repeat(len)
            } else {
                self.document()
                    .unwrap_or_default()
                    .replace('\0', "\u{fffd}")
            }
        } else {
            super::value::spoken_value_for_locale(&self.spec, &self.locale)
                .unwrap_or_default()
                .replace('\0', "\u{fffd}")
        };
        let binary_checked = matches!(
            self.spec.state.checked,
            Some(Checked::True | Checked::False)
        );
        element
            .set_element_id(1)?
            .set_parent_id(0)?
            .set_component_type(component)?
            .set_accessibility_text(&self.label.replace('\0', "\u{fffd}"))?
            .set_accessibility_description(
                &self
                    .spec
                    .help_text(None)
                    .unwrap_or_default()
                    .replace('\0', "\u{fffd}"),
            )?
            .set_contents(&contents)?
            .set_screen_rect(self.bounds)?
            .set_checkable(binary_checked)?
            .set_checked(self.spec.state.checked == Some(Checked::True))?
            .set_selected(self.spec.state.selected)?
            .set_enabled(!self.spec.state.disabled)?
            .set_visible(self.visible)?
            .set_focusable(true)?
            .set_accessibility_group(false)?
            .set_scrollable(
                self.spec
                    .actions
                    .iter()
                    .any(|action| matches!(action.name.as_ref(), "increment" | "decrement")),
            )?
            .set_accessibility_level("yes")?
            .set_accessibility_focused(self.focused)?
            .set_operation_actions(&self.actions)?;
        let count = self.child_count();
        if count > 0 {
            let children: Vec<_> = (2..count as i64 + 2).collect();
            element.set_child_node_ids(&children)?;
        }
        if let Some(value) = &self.spec.value
            && let (Some(min), Some(max), Some(now)) = (value.min, value.max, value.now)
            && min.is_finite()
            && max.is_finite()
            && now.is_finite()
            && max >= min
        {
            element.set_range_info(RangeInfo {
                min: min as f64,
                max: max as f64,
                current: now.clamp(min, max) as f64,
            })?;
        }
        Ok(())
    }
}
impl ProviderCallbacks for Callbacks {
    fn find_node_infos_by_id(
        &self,
        id: i64,
        mode: SearchMode,
        _request: i32,
        elements: &mut ElementInfoList<'_>,
    ) -> ohos_accessibility_binding::Result<()> {
        let state = self.snapshot.lock().map_err(|_| E::LockPoisoned)?;
        let query = super::selection::Prefetch {
            parents: mode.contains(SearchMode::PREDECESSORS),
            siblings: mode.contains(SearchMode::SIBLINGS),
            children: mode.contains(SearchMode::CHILDREN),
            recursive: mode.contains(SearchMode::RECURSIVE_CHILDREN),
        };
        for node in query
            .nodes(id, state.child_count())
            .ok_or(E::BadParameter)?
        {
            let mut element = elements.add()?;
            match node {
                0 => state.root(&mut element)?,
                1 => state.fill(&mut element)?,
                child if !state.links.is_empty() => state.link(child, &mut element)?,
                line => state.line(line, &mut element)?,
            }
        }
        Ok(())
    }
    fn find_node_infos_by_text(
        &self,
        id: i64,
        text: &CStr,
        _request: i32,
        elements: &mut ElementInfoList<'_>,
    ) -> ohos_accessibility_binding::Result<()> {
        let state = self.snapshot.lock().map_err(|_| E::LockPoisoned)?;
        let query = text.to_str().map_err(|_| E::BadParameter)?;
        if matches!(id, -1..=1)
            && (state.label.contains(query)
                || state.document().is_some_and(|doc| doc.contains(query)))
        {
            state.fill(&mut elements.add()?)?;
        }
        if !state.links.is_empty() {
            for (idx, link) in state.links.iter().enumerate() {
                let child_id = (idx + 2) as i32;
                if (matches!(id, -1..=1) || id == i64::from(child_id)) && link.text.contains(query)
                {
                    state.link(child_id, &mut elements.add()?)?;
                }
            }
        }
        Ok(())
    }
    fn find_focused_node(
        &self,
        id: i64,
        kind: FocusType,
        _request: i32,
        element: &mut ElementInfo<'_>,
    ) -> ohos_accessibility_binding::Result<()> {
        let state = self.snapshot.lock().map_err(|_| E::LockPoisoned)?;
        if kind == FocusType::Accessibility
            && !state.links.is_empty()
            && let Some((idx, _)) = state.links.iter().enumerate().find(|(_, l)| l.focused)
        {
            let child_id = (idx + 2) as i32;
            if matches!(id, -1..=1) || id == i64::from(child_id) {
                return state.link(child_id, element);
            }
        }
        if !matches!(id, -1..=1) {
            return Err(E::BadParameter);
        }
        let focused = match kind {
            FocusType::Accessibility => state.focused,
            FocusType::Input => state.editor.is_some_and(|editor| editor.focused),
            _ => false,
        };
        if !focused {
            return Err(E::Failed);
        }
        state.fill(element)
    }
    fn find_next_focus_node(
        &self,
        id: i64,
        direction: FocusMoveDirection,
        _request: i32,
        element: &mut ElementInfo<'_>,
    ) -> ohos_accessibility_binding::Result<()> {
        if direction == FocusMoveDirection::Invalid {
            return Err(E::Failed);
        }
        let state = self.snapshot.lock().map_err(|_| E::LockPoisoned)?;
        if !state.links.is_empty() {
            let backwards = matches!(
                direction,
                FocusMoveDirection::Backward | FocusMoveDirection::Up | FocusMoveDirection::Left
            );
            let max_id = 1 + state.links.len() as i64;
            let next = match (id, backwards) {
                (-1 | 0, false) => Some(1),
                (-1 | 0, true) => Some(max_id),
                (cur, false) if (1..max_id).contains(&cur) => Some(cur + 1),
                (cur, true) if (2..=max_id).contains(&cur) => Some(cur - 1),
                _ => None,
            };
            return match next {
                Some(1) => state.fill(element),
                Some(child) => state.link(child as i32, element),
                None => Err(E::Failed),
            };
        }
        // This provider has one focusable element. A query from it must
        // leave the provider rather than cycle back to itself.
        if !matches!(id, -1 | 0) {
            return Err(E::Failed);
        }
        state.fill(element)
    }
    fn execute_action(
        &self,
        id: i64,
        action: A,
        _args: &ActionArguments<'_>,
        _request: i32,
    ) -> ohos_accessibility_binding::Result<()> {
        let mut state = self.snapshot.lock().map_err(|_| E::LockPoisoned)?;
        if state.spec.state.disabled || !state.visible {
            return Err(E::Failed);
        }
        if id >= 2 && !state.links.is_empty() {
            let idx = (id - 2) as usize;
            if idx >= state.links.len() {
                return Err(E::BadParameter);
            }
            match action {
                A::GainAccessibilityFocus => {
                    state.focused = false;
                    for (i, link) in state.links.iter_mut().enumerate() {
                        link.focused = i == idx;
                    }
                    drop(state);
                    self.event(id as i32, EventType::AccessibilityFocused);
                    return Ok(());
                }
                A::ClearAccessibilityFocus => {
                    state.links[idx].focused = false;
                    drop(state);
                    self.event(id as i32, EventType::AccessibilityFocusCleared);
                    return Ok(());
                }
                A::Click => {
                    let link_node = state.links[idx].node_id;
                    drop(state);
                    self.control
                        .dispatch_event(link_node, EventKind::Press, EventPayload::None);
                    return Ok(());
                }
                _ => return Err(E::Unsupported),
            }
        }
        if id != 1 {
            return Err(E::BadParameter);
        }
        match action {
            A::GainAccessibilityFocus => {
                state.focused = true;
                for link in &mut state.links {
                    link.focused = false;
                }
                drop(state);
                self.event(1, EventType::AccessibilityFocused);
                return Ok(());
            }
            A::ClearAccessibilityFocus => {
                state.focused = false;
                drop(state);
                self.event(1, EventType::AccessibilityFocusCleared);
                return Ok(());
            }
            _ => {}
        }
        let name = match action {
            A::Click => "activate",
            A::LongClick => "longpress",
            A::ScrollForward => "increment",
            A::ScrollBackward => "decrement",
            A::Copy => "copy",
            A::Cut => "cut",
            A::Paste => "paste",
            _ => return Err(E::Unsupported),
        };
        if !state.spec.actions.iter().any(|a| a.name.as_ref() == name) {
            if action == A::Click && state.editor.is_some() {
                drop(state);
                let route = self.dispatcher.upgrade().ok_or(E::Failed)?;
                route.send(crate::app::runtime::Message::AccessibilityEditorFocus(
                    self.node,
                ));
                return Ok(());
            }
            return Err(E::Unsupported);
        }
        if matches!(name, "increment" | "decrement")
            && let Ok(mut guard) = self.last_a11y_step.lock()
        {
            *guard = Some((self.node, std::time::Instant::now()));
        }
        drop(state);
        self.control.dispatch_event(
            self.node,
            EventKind::AccessibilityAction,
            EventPayload::Map(vec![("actionName", PayloadValue::Str(name.into()))]),
        );
        Ok(())
    }
    fn clear_focused_node(&self) -> ohos_accessibility_binding::Result<()> {
        let mut state = self.snapshot.lock().map_err(|_| E::LockPoisoned)?;
        state.focused = false;
        for link in &mut state.links {
            link.focused = false;
        }
        Ok(())
    }
    fn cursor_position(&self, id: i64, _request: i32) -> ohos_accessibility_binding::Result<i32> {
        if id != 1 {
            return Err(E::BadParameter);
        }
        let state = self.snapshot.lock().map_err(|_| E::LockPoisoned)?;
        Ok(state.editor.map_or(0, |editor| editor.selection.1))
    }
}
impl Callbacks {
    fn event(&self, element_id: i32, event: EventType) {
        if let Some(route) = self.dispatcher.upgrade() {
            route.send(crate::app::runtime::Message::AccessibilityEvent(
                self.node, element_id, event,
            ));
        }
    }
}
