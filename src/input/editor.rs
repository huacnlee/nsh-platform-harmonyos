//! ArkTS-owned API-20 editors; native edit counts reject stale controlled values.
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

use nsh_core::{
    EventKind, EventPayload, InputConfig, KeyboardType, PayloadValue, ReturnKeyType,
    SubmitBehavior, TextAlign,
};
use ohos_arkui_binding::{
    api::node_custom_event::NodeCustomEvent, component::attribute::ArkUICommonAttribute,
    types::view::HitTestMode,
};

pub(crate) use crate::interop::sdk::EditorEvent;
use crate::{
    input::editor_state::{self, State},
    interop::{
        attachment::NativeAttachment,
        sdk::{EditorAccessibility, EditorCommand, EditorRoute, EditorSettings},
    },
    render::{
        geometry::Rect,
        node::{Error, Node, Result, callback},
    },
    text::typography::argb,
};

pub(crate) struct Input {
    owner: Weak<Node>,
    target: RefCell<Option<NativeAttachment>>,
    route: RefCell<Option<EditorRoute>>,
    weak: Weak<Self>,
    config: RefCell<InputConfig>,
    state: RefCell<State>,
    published_value: RefCell<(String, u32)>,
    refilled_text: RefCell<Option<String>>,
    active_refill_prefix: RefCell<Option<String>>,
    pending_ui_sync: Cell<bool>,
    content: Cell<Rect>,
    closed: Cell<bool>,
    hit_test: Cell<u32>,
}
impl Input {
    #[cfg(feature = "dev")]
    pub(crate) fn test_text(&self) -> String {
        self.state.borrow().text.clone()
    }
    #[cfg(any(feature = "dev", feature = "api-23"))]
    pub(crate) fn is_focused(&self) -> bool {
        self.state.borrow().is_focused()
    }
    #[cfg(feature = "dev")]
    pub(crate) fn test_type(&self, text: &str) {
        if let Some(owner) = self.owner.upgrade().filter(|_| !self.closed.get())
            && let Some(target_id) = self.target_id()
        {
            owner.editor_command(EditorCommand {
                target_id,
                kind: "type".into(),
                text: Some(text.to_owned()),
                ..Default::default()
            });
        }
    }
    #[cfg(feature = "dev")]
    pub(crate) fn test_compose(&self, text: &str) {
        if let Some(owner) = self.owner.upgrade().filter(|_| !self.closed.get())
            && let Some(target_id) = self.target_id()
        {
            owner.editor_command(EditorCommand {
                target_id,
                kind: "compose".into(),
                text: Some(text.to_owned()),
                ..Default::default()
            });
        }
    }
    pub(crate) fn passes_key(&self, stroke: Option<&nsh_core::keymap::Keystroke>) -> bool {
        let config = self.config.borrow();
        nsh_core::keyboard::input_passes_key(
            stroke,
            config.multiline && !config.secure,
            self.is_composing(),
        )
    }
    pub(crate) fn is_composing(&self) -> bool {
        self.state.borrow().is_composing()
    }
    #[cfg(feature = "dev")]
    pub(crate) fn test_key(&self, kind: &str) {
        if kind == "return" && self.is_composing() {
            return;
        }
        if let Some(owner) = self.owner.upgrade().filter(|_| !self.closed.get())
            && let Some(route) = owner.dispatcher.upgrade()
        {
            use nsh_core::keymap::{Key, Keystroke, Modifiers};
            let stroke = match kind {
                "return" => Some(Keystroke {
                    key: Key::Enter,
                    modifiers: Modifiers::default(),
                }),
                "backspace" => Some(Keystroke {
                    key: Key::Backspace,
                    modifiers: Modifiers::default(),
                }),
                "select-all" => Some(Keystroke {
                    key: Key::Char('a'),
                    modifiers: Modifiers {
                        ctrl: true,
                        ..Modifiers::default()
                    },
                }),
                _ => None,
            };
            if let Some(stroke) = stroke {
                let matched = {
                    let snapshot = route.keyboard.lock().unwrap();
                    snapshot.map.find_in(
                        snapshot.keymap_window(owner.key_window_id()),
                        stroke,
                        true,
                        false,
                    )
                };
                if let Some(id) = matched.fired() {
                    owner.control.dispatch_event(
                        nsh_core::ROOT_ID,
                        EventKind::KeyCommand,
                        EventPayload::Value(PayloadValue::Number(id as f64)),
                    );
                }
                if matched.consumed() {
                    return;
                }
            }
        }
        let command =
            if kind == "return" && self.config.borrow().submit() == SubmitBehavior::Newline {
                "return-newline"
            } else {
                kind
            };
        self.command(command, 0, 0);
    }
    /// Delivers a hardware key stroke that was not consumed by keymaps or shortcuts
    /// to this focused native input during `nsh test`.
    #[cfg(feature = "dev")]
    pub(crate) fn test_key_unconsumed(
        &self,
        key_code: u32,
        ctrl: bool,
        alt: bool,
        shift: bool,
        cmd: bool,
    ) {
        if self.closed.get() {
            return;
        }
        if ctrl && !alt && !cmd {
            match (key_code, shift) {
                (2017, false) => self.command("select-all", 0, 0),
                (2019, false) => self.command("copy", 0, 0),
                (2038, false) => {
                    let _ = self.request_clipboard_paste_for_test();
                }
                (2040, false) => self.command("cut", 0, 0),
                (2041, false) => self.command("redo", 0, 0),
                (2042, false) => self.command("undo", 0, 0),
                (2042, true) => self.command("redo", 0, 0),
                _ => {}
            }
            return;
        }
        if ctrl || alt || cmd {
            return;
        }
        match key_code {
            2054 | 2119 => {
                if self.is_composing() {
                    return;
                }
                let newline = (shift && self.config.borrow().multiline)
                    || self.config.borrow().submit() == SubmitBehavior::Newline;
                self.command(if newline { "return-newline" } else { "return" }, 0, 0);
            }
            2055 => self.command("backspace", 0, 0),
            code => {
                if let Some(ch) = printable_key_char(code, shift) {
                    self.test_type(&ch.to_string());
                }
            }
        }
    }
    #[cfg(feature = "dev")]
    pub(crate) fn test_paste(&self, content: nsh_core::PasteEvent) -> Result<()> {
        if let Some(owner) = self.owner.upgrade().filter(|_| !self.closed.get()) {
            let text = content.text.clone();
            let report_only =
                self.config.borrow().paste_behavior == nsh_core::PasteBehavior::Report;
            owner.emit(EventKind::Paste, EventPayload::Paste(Box::new(content)));
            if !report_only && self.config.borrow().editable && !text.is_empty() {
                self.insert_text(text)?;
            }
        }
        Ok(())
    }
    pub(crate) fn new(owner: Weak<Node>) -> Result<Rc<Self>> {
        let node = owner.upgrade().ok_or(Error::InvalidNode(0))?;
        let target = NativeAttachment::new(&node.native)?;
        let input = Rc::new_cyclic(|weak| Self {
            owner,
            target: RefCell::new(Some(target)),
            route: RefCell::default(),
            weak: weak.clone(),
            config: RefCell::new(InputConfig::default()),
            state: RefCell::default(),
            published_value: RefCell::new((String::new(), 0)),
            refilled_text: RefCell::new(None),
            active_refill_prefix: RefCell::new(None),
            pending_ui_sync: Cell::new(false),
            content: Cell::new(Rect::default()),
            closed: Cell::new(false),
            hit_test: Cell::new(i32::from(HitTestMode::Default) as u32),
        });
        input.listen();
        Ok(input)
    }
    pub(crate) fn is_editable(&self) -> bool {
        !self.closed.get() && self.config.borrow().editable
    }

    fn target_id(&self) -> Option<u32> {
        self.target.borrow().as_ref().map(NativeAttachment::id)
    }
    fn with_child<T>(
        &self,
        f: impl FnOnce(&ohos_arkui_binding::common::node::ArkUINode) -> T,
    ) -> Result<Option<T>> {
        if self.route.borrow().is_none()
            || !self
                .owner
                .upgrade()
                .is_some_and(|owner| owner.host.check().is_ok())
        {
            return Ok(None);
        }
        self.target
            .borrow()
            .as_ref()
            .map_or(Ok(None), |target| Ok(target.with_child(f)?))
    }
    fn listen(&self) {
        *self.route.borrow_mut() = self
            .target_id()
            .map(|id| EditorRoute::new(id, self.weak.clone()));
    }
    pub(crate) fn native_event(
        &self,
        mut event: EditorEvent,
        pasted_files: editor_state::PastedFilesPayload,
    ) -> Result<u32> {
        if self.closed.get() {
            return Ok(self.state.borrow().count);
        }
        if event.kind == "change" {
            if !self.config.borrow().editable {
                return Ok(self.state.borrow().count);
            }
            let allow_repeat_empty = self.is_ime_cursor_sink();
            let defer_change = allow_repeat_empty
                && self.owner.upgrade().is_some_and(|owner| {
                    owner.dispatcher.upgrade().is_some_and(|route| {
                        route
                            .keyboard
                            .lock()
                            .unwrap()
                            .sink_queue
                            .has_pending(owner.id)
                    })
                });
            if !defer_change {
                let changed = self
                    .state
                    .borrow_mut()
                    .changed_with(event.text.clone(), allow_repeat_empty);
                let Some(count) = changed else {
                    return Ok(self.state.borrow().count);
                };
                if allow_repeat_empty {
                    *self.refilled_text.borrow_mut() = None;
                }
                self.sync_published_from_state();
                event.count = count;
            }
        }
        self.event(event, pasted_files)?;
        Ok(self.state.borrow().count)
    }
    pub(crate) fn native_key_event(&self, event: crate::interop::sdk::EditorKeyEvent) -> bool {
        if self.closed.get() {
            return false;
        }
        let Some(owner) = self.owner.upgrade() else {
            return false;
        };
        let Some(route) = owner.dispatcher.upgrade() else {
            return false;
        };
        let surface = owner.key_surface_root();
        owner.host.editor_key_event(&event, &route, &surface)
    }
    pub(crate) fn paste_edit_gen(&self) -> u64 {
        self.state.borrow().edit_gen
    }
    pub(crate) fn plan_insert(
        &self,
        current: &str,
        start: u32,
        end: u32,
        inserted: &str,
        normalize_paste: bool,
    ) -> editor_state::PlannedEdit {
        let config = self.config.borrow();
        let multiline = config.multiline && !config.secure;
        let digits_only = config.keyboard == KeyboardType::Number;
        editor_state::plan_insert(
            current,
            start,
            end,
            inserted,
            config.max_length,
            multiline,
            normalize_paste,
            digits_only,
        )
    }
    pub(crate) fn plan_replace(
        &self,
        previous: &str,
        candidate: &str,
    ) -> editor_state::PlannedEdit {
        let config = self.config.borrow();
        let multiline = config.multiline && !config.secure;
        let digits_only = config.keyboard == KeyboardType::Number;
        editor_state::plan_replace(
            previous,
            candidate,
            config.max_length,
            multiline,
            digits_only,
        )
    }
    pub(crate) fn is_ime_cursor_sink(&self) -> bool {
        let config = self.config.borrow();
        !config.secure
            && config.paste_behavior == nsh_core::PasteBehavior::Report
            && self.hit_test.get() == i32::from(HitTestMode::None) as u32
            && config.caret_hidden
            && argb(config.style.color) == 0
    }
    pub(crate) fn select_all(&self) -> Result<()> {
        self.command("select-all", 0, 0);
        Ok(())
    }
    pub(crate) fn menu_action(&self, action: &str) {
        self.command(action, 0, 0);
    }
    pub(crate) fn frame_moved(&self) {
        if !self.closed.get() && self.state.borrow().is_focused() && self.is_ime_cursor_sink() {
            self.command("cursor", 0, 0);
        }
    }
    pub(crate) fn request_clipboard_paste(&self) -> Result<()> {
        let deferred = self.is_ime_cursor_sink()
            && self.owner.upgrade().is_some_and(|owner| {
                owner.dispatcher.upgrade().is_some_and(|route| {
                    let mut snapshot = route.keyboard.lock().unwrap();
                    if snapshot.sink_queue.has_pending(owner.id) {
                        snapshot
                            .sink_queue
                            .push(editor_state::PendingSinkOp::ClipboardPaste { node: owner.id });
                        true
                    } else {
                        false
                    }
                })
            });
        if deferred {
            return Ok(());
        }
        self.paste_from_clipboard()
    }
    #[cfg(feature = "dev")]
    pub(crate) fn request_clipboard_paste_for_test(&self) -> Result<()> {
        let deferred = self.is_ime_cursor_sink()
            && self.owner.upgrade().is_some_and(|owner| {
                owner.dispatcher.upgrade().is_some_and(|route| {
                    let mut snapshot = route.keyboard.lock().unwrap();
                    if snapshot.sink_queue.has_pending(owner.id) {
                        snapshot.sink_queue.push(
                            editor_state::PendingSinkOp::ClipboardPasteForTest { node: owner.id },
                        );
                        true
                    } else {
                        false
                    }
                })
            });
        if deferred {
            return Ok(());
        }
        self.paste_from_clipboard_for_test()
    }
    pub(crate) fn paste_from_clipboard(&self) -> Result<()> {
        let Some(owner) = self.owner.upgrade().filter(|_| !self.closed.get()) else {
            return Ok(());
        };
        let (report_only, paste_max_size) = {
            let config = self.config.borrow();
            (
                config.paste_behavior == nsh_core::PasteBehavior::Report,
                config.paste_max_size,
            )
        };
        let paste_id = if self.is_ime_cursor_sink()
            && let Some(route) = owner.dispatcher.upgrade()
        {
            route
                .keyboard
                .lock()
                .unwrap()
                .sink_queue
                .arm_clipboard_paste(owner.id)
        } else {
            0
        };
        let result = owner.host.system.paste_to_input(
            &owner.host,
            owner.dispatcher.clone(),
            owner.id,
            report_only,
            paste_max_size,
            self.paste_edit_gen(),
            paste_id,
        );
        if let Err(err) = result {
            if paste_id != 0
                && let Some(route) = owner.dispatcher.upgrade()
            {
                route
                    .keyboard
                    .lock()
                    .unwrap()
                    .sink_queue
                    .take_clipboard_paste(owner.id, paste_id);
            }
            return Err(err.into());
        }
        Ok(())
    }
    #[cfg(feature = "dev")]
    pub(crate) fn paste_from_clipboard_for_test(&self) -> Result<()> {
        let Some(owner) = self.owner.upgrade().filter(|_| !self.closed.get()) else {
            return Ok(());
        };
        let (report_only, paste_max_size) = {
            let config = self.config.borrow();
            (
                config.paste_behavior == nsh_core::PasteBehavior::Report,
                config.paste_max_size,
            )
        };
        let paste_id = if self.is_ime_cursor_sink()
            && let Some(route) = owner.dispatcher.upgrade()
        {
            route
                .keyboard
                .lock()
                .unwrap()
                .sink_queue
                .arm_clipboard_paste(owner.id)
        } else {
            0
        };
        let result = owner.host.system.paste_to_input_for_test(
            &owner.host,
            owner.dispatcher.clone(),
            owner.id,
            report_only,
            paste_max_size,
            self.paste_edit_gen(),
            paste_id,
        );
        if let Err(err) = result {
            if paste_id != 0
                && let Some(route) = owner.dispatcher.upgrade()
            {
                route
                    .keyboard
                    .lock()
                    .unwrap()
                    .sink_queue
                    .take_clipboard_paste(owner.id, paste_id);
            }
            return Err(err.into());
        }
        Ok(())
    }
    fn event(
        &self,
        event: EditorEvent,
        mut pasted_files: editor_state::PastedFilesPayload,
    ) -> Result<()> {
        let Some(owner) = self.owner.upgrade().filter(|_| !self.closed.get()) else {
            return Ok(());
        };
        owner.invalidate_composites();
        match event.kind.as_str() {
            "paste-wait" if self.is_ime_cursor_sink() && event.start > 0 => {
                if let Some(route) = owner.dispatcher.upgrade() {
                    route.keyboard.lock().unwrap().sink_queue.push(
                        editor_state::PendingSinkOp::AwaitArkTsPaste {
                            node: owner.id,
                            token: event.start,
                        },
                    );
                }
            }
            "paste-cancel" if self.is_ime_cursor_sink() && event.start > 0 => {
                if let Some(route) = owner.dispatcher.upgrade() {
                    let (removed, node_pending, any_pending) = {
                        let mut snapshot = route.keyboard.lock().unwrap();
                        let removed = snapshot
                            .sink_queue
                            .cancel_arkts_paste(owner.id, event.start);
                        (
                            removed,
                            snapshot.sink_queue.has_pending(owner.id),
                            snapshot.sink_queue.has_any_pending(),
                        )
                    };
                    if removed {
                        if any_pending {
                            route.send(crate::app::runtime::Message::DrainPendingSinkOps(0));
                        }
                        if !node_pending {
                            self.flush_deferred_ui_sync();
                        }
                    }
                }
            }
            "paste" => {
                let mut paste = Some(Box::new(build_paste_event(
                    event.text,
                    event.html,
                    event.files,
                    pasted_files.take(),
                    event.image,
                    event
                        .image_too_large
                        .filter(|v| v.is_finite() && *v > 0.0)
                        .map(|v| v.round() as u64),
                    self.config.borrow().paste_max_size,
                )));
                if self.is_ime_cursor_sink() && event.start > 0 {
                    if let Some(route) = owner.dispatcher.upgrade()
                        && let Some(event_box) = paste.take()
                    {
                        let resolved = route
                            .keyboard
                            .lock()
                            .unwrap()
                            .sink_queue
                            .resolve_arkts_paste(
                                owner.id,
                                event.start,
                                editor_state::PendingSinkOp::Paste {
                                    node: owner.id,
                                    event: event_box,
                                },
                            );
                        if resolved {
                            route.send(crate::app::runtime::Message::DrainPendingSinkOps(0));
                        }
                    }
                    return owner.flush_arkui();
                }
                let deferred = self.is_ime_cursor_sink()
                    && owner.dispatcher.upgrade().is_some_and(|route| {
                        let mut snapshot = route.keyboard.lock().unwrap();
                        if snapshot.sink_queue.has_pending(owner.id) {
                            if let Some(event) = paste.take() {
                                snapshot
                                    .sink_queue
                                    .push(editor_state::PendingSinkOp::Paste {
                                        node: owner.id,
                                        event,
                                    });
                            }
                            true
                        } else {
                            false
                        }
                    });
                if !deferred && let Some(event) = paste {
                    self.clear_active_refill_prefix();
                    owner.emit(EventKind::Paste, EventPayload::Paste(event));
                }
            }
            "edit-action" => {
                if self.is_ime_cursor_sink() && event.text == "paste" && event.start > 0 {
                    if let Some(route) = owner.dispatcher.upgrade() {
                        let resolved = route
                            .keyboard
                            .lock()
                            .unwrap()
                            .sink_queue
                            .resolve_arkts_paste(
                                owner.id,
                                event.start,
                                editor_state::PendingSinkOp::ClipboardPaste { node: owner.id },
                            );
                        if resolved {
                            route.send(crate::app::runtime::Message::DrainPendingSinkOps(0));
                        }
                    }
                    return owner.flush_arkui();
                }
                let deferred = self.is_ime_cursor_sink()
                    && owner.dispatcher.upgrade().is_some_and(|route| {
                        let mut snapshot = route.keyboard.lock().unwrap();
                        if snapshot.sink_queue.has_pending(owner.id) {
                            if event.text == "paste" {
                                snapshot.sink_queue.push(
                                    editor_state::PendingSinkOp::ClipboardPaste { node: owner.id },
                                );
                            } else {
                                snapshot
                                    .sink_queue
                                    .push(editor_state::PendingSinkOp::EditAction {
                                        node: owner.id,
                                        action: event.text.clone(),
                                    });
                            }
                            true
                        } else {
                            false
                        }
                    });
                if !deferred {
                    if event.text == "paste" {
                        self.paste_from_clipboard()?;
                    } else {
                        owner.emit(
                            EventKind::EditAction,
                            EventPayload::Map(vec![("action", PayloadValue::Str(event.text))]),
                        );
                    }
                }
            }
            "caret" => {
                let content = self.content.get();
                owner.emit(
                    EventKind::CaretMove,
                    EventPayload::caret(nsh_core::Bounds::new(
                        nsh_core::Point::new(
                            nsh_core::Points(content.x + event.x as f32),
                            nsh_core::Points(content.y + event.y as f32),
                        ),
                        nsh_core::Size::new(
                            nsh_core::Points(event.width as f32),
                            nsh_core::Points(event.height as f32),
                        ),
                    )),
                );
            }
            "composition" => {
                let composing = !event.text.is_empty();
                let was_composing = self.is_composing();
                let is_sink = self.is_ime_cursor_sink();
                let mut defer_composition = false;
                let mut fence_to_schedule: Option<u64> = None;
                if let Some(route) = owner.dispatcher.upgrade() {
                    let mut snapshot = route.keyboard.lock().unwrap();
                    if is_sink && snapshot.sink_queue.has_pending(owner.id) {
                        snapshot
                            .sink_queue
                            .push(editor_state::PendingSinkOp::Composition {
                                node: owner.id,
                                composing,
                                text: event.text.clone(),
                                start: event.start,
                                end: event.end,
                            });
                        defer_composition = true;
                    } else {
                        snapshot.set_native_composing(owner.id, composing);
                        if is_sink {
                            if !composing && was_composing {
                                let seq = snapshot.sink_queue.next_fence();
                                snapshot.sink_queue.arm_keymap_fence(owner.id, seq);
                                fence_to_schedule = Some(seq);
                            } else if composing {
                                snapshot.sink_queue.clear_keymap_fence_for(owner.id);
                            }
                        }
                    }
                }
                if !defer_composition {
                    self.state.borrow_mut().selection = (event.start, event.end);
                    if !is_sink {
                        let shown = composing.then(|| {
                            let base = &self.state.borrow().text;
                            let at = nsh_core::text_edit::utf16_to_byte(base, event.start);
                            let mut full = String::with_capacity(base.len() + event.text.len());
                            full.push_str(&base[..at]);
                            full.push_str(&event.text);
                            full.push_str(&base[at..]);
                            full
                        });
                        owner.control.input_composing(owner.id, shown);
                    }
                    owner.emit(
                        EventKind::CompositionChange,
                        EventPayload::Map(vec![
                            ("composing", PayloadValue::Bool(composing)),
                            ("text", PayloadValue::Str(event.text)),
                            ("start", PayloadValue::Number(event.start as f64)),
                            ("end", PayloadValue::Number(event.end as f64)),
                        ]),
                    );
                    if let Some(seq) = fence_to_schedule {
                        schedule_sink_fence(&owner, seq);
                    }
                    let flushed = self.state.borrow_mut().composition(composing);
                    if flushed {
                        self.flush_deferred_ui_sync();
                    }
                }
            }
            "scroll" => {
                if self.config.borrow().report_scroll {
                    let content = self.content.get();
                    owner.control.input_scroll(
                        owner.id,
                        nsh_core::Point::new(
                            nsh_core::Points(event.x as f32),
                            nsh_core::Points(event.y as f32),
                        ),
                        nsh_core::Size::new(
                            nsh_core::Points(event.width as f32),
                            nsh_core::Points(event.height as f32),
                        ),
                        nsh_core::Size::new(
                            nsh_core::Points(content.width),
                            nsh_core::Points(content.height),
                        ),
                    );
                }
            }
            "change" => {
                let deferred = self.is_ime_cursor_sink()
                    && owner.dispatcher.upgrade().is_some_and(|route| {
                        let mut snapshot = route.keyboard.lock().unwrap();
                        if snapshot.sink_queue.has_pending(owner.id) {
                            snapshot
                                .sink_queue
                                .push(editor_state::PendingSinkOp::Change {
                                    node: owner.id,
                                    text: event.text.clone(),
                                });
                            true
                        } else {
                            false
                        }
                    });
                if !deferred {
                    {
                        let mut state = self.state.borrow_mut();
                        state.text = event.text.clone();
                        state.count = event.count;
                    }
                    owner.emit(
                        EventKind::ChangeText,
                        EventPayload::Text {
                            text: event.text,
                            count: event.count,
                        },
                    );
                }
            }
            "sink-replace"
                if self.is_ime_cursor_sink()
                    && !event.text.is_empty()
                    && event.start < event.end =>
            {
                let deferred = owner.dispatcher.upgrade().is_some_and(|route| {
                    let mut snapshot = route.keyboard.lock().unwrap();
                    if snapshot.sink_queue.has_pending(owner.id) {
                        snapshot
                            .sink_queue
                            .push(editor_state::PendingSinkOp::SinkReplace {
                                node: owner.id,
                                key: event.text.clone(),
                                start: event.start,
                                end: event.end,
                            });
                        true
                    } else {
                        false
                    }
                });
                if !deferred {
                    owner.emit(
                        EventKind::KeyPress,
                        EventPayload::Map(vec![
                            ("key", PayloadValue::Str(event.text)),
                            ("start", PayloadValue::Number(event.start as f64)),
                            ("end", PayloadValue::Number(event.end as f64)),
                        ]),
                    );
                }
            }
            "sink-append" if self.is_ime_cursor_sink() && !event.text.is_empty() => {
                if let Some(route) = owner.dispatcher.upgrade() {
                    let seq = {
                        let mut snapshot = route.keyboard.lock().unwrap();
                        let seq = snapshot.sink_queue.next_fence();
                        snapshot
                            .sink_queue
                            .push(editor_state::PendingSinkOp::AppendAfterRefill {
                                node: owner.id,
                                text: event.text,
                                min_fence: seq,
                            });
                        seq
                    };
                    schedule_sink_fence(&owner, seq);
                } else {
                    let next = format!("{}{}", self.state.borrow().text, event.text);
                    editor_state::commit_deferred_sink_change(&self.state, next, |text, count| {
                        owner.emit(EventKind::ChangeText, EventPayload::Text { text, count });
                        self.flush_deferred_ui_sync();
                    });
                }
            }
            "focus" => {
                let deferred = self.is_ime_cursor_sink()
                    && owner.dispatcher.upgrade().is_some_and(|route| {
                        let mut snapshot = route.keyboard.lock().unwrap();
                        if snapshot.sink_queue.has_any_pending() {
                            snapshot
                                .sink_queue
                                .push(editor_state::PendingSinkOp::Focus { node: owner.id });
                            true
                        } else {
                            false
                        }
                    });
                if deferred {
                    return Ok(());
                }
                if !self.state.borrow_mut().focus(true) {
                    return Ok(());
                }
                owner.clear_text_selection()?;
                owner.emit(EventKind::Focus, EventPayload::None);
            }
            "press" => {
                owner
                    .control
                    .set_input_modality(nsh_core::platform::InputModality::Pointer);
                if owner.interaction.mask().contains(EventKind::Press) {
                    let content = self.content.get();
                    owner.press(
                        EventKind::Press,
                        content.x + event.x as f32,
                        content.y + event.y as f32,
                    );
                }
            }
            "blur" => {
                let is_sink = self.is_ime_cursor_sink();
                let deferred_blur = is_sink
                    && owner.dispatcher.upgrade().is_some_and(|route| {
                        let mut snapshot = route.keyboard.lock().unwrap();
                        if snapshot.sink_queue.has_any_pending() {
                            snapshot
                                .sink_queue
                                .push(editor_state::PendingSinkOp::Blur { node: owner.id });
                            true
                        } else {
                            false
                        }
                    });
                if deferred_blur {
                    return Ok(());
                }
                self.clear_active_refill_prefix();
                let was_composing = self.is_composing();
                let end = self.state.borrow().selection.1;
                let had_composing = if let Some(route) = owner.dispatcher.upgrade() {
                    let mut snapshot = route.keyboard.lock().unwrap();
                    snapshot.sink_queue.clear_keymap_fence_for(owner.id);
                    snapshot.set_native_composing(owner.id, false)
                } else {
                    false
                };
                if was_composing || had_composing {
                    owner.control.input_composing(owner.id, None);
                    owner.emit(
                        EventKind::CompositionChange,
                        EventPayload::Map(vec![
                            ("composing", PayloadValue::Bool(false)),
                            ("text", PayloadValue::Str(String::new())),
                            ("start", PayloadValue::Number(end as f64)),
                            ("end", PayloadValue::Number(end as f64)),
                        ]),
                    );
                }
                let flushed = self.state.borrow_mut().composition(false);
                if flushed {
                    self.flush_deferred_ui_sync();
                }
                if self.state.borrow_mut().focus(false) {
                    owner.emit(EventKind::Blur, EventPayload::None);
                }
            }
            "submit" => {
                let newline = self.config.borrow().submit() == SubmitBehavior::Newline;
                let deferred = self.is_ime_cursor_sink()
                    && owner.dispatcher.upgrade().is_some_and(|route| {
                        let mut snapshot = route.keyboard.lock().unwrap();
                        if snapshot.sink_queue.has_pending(owner.id) {
                            snapshot
                                .sink_queue
                                .push(editor_state::PendingSinkOp::Submit {
                                    node: owner.id,
                                    newline,
                                });
                            true
                        } else {
                            false
                        }
                    });
                if !deferred {
                    let (text, count) = {
                        let state = self.state.borrow();
                        (state.text.clone(), state.count)
                    };
                    if !newline {
                        self.key(&owner, "Enter");
                    }
                    owner.emit(EventKind::SubmitEditing, EventPayload::Text { text, count });
                }
            }
            "selection" => {
                self.state.borrow_mut().selection = (event.start, event.end);
                owner.emit(
                    EventKind::SelectionChange,
                    EventPayload::Map(vec![
                        ("start", PayloadValue::Number(event.start as f64)),
                        ("end", PayloadValue::Number(event.end as f64)),
                    ]),
                );
            }
            "size" => owner.emit(
                EventKind::ContentSizeChange,
                EventPayload::Map(vec![
                    ("width", PayloadValue::Number(event.width)),
                    ("height", PayloadValue::Number(event.height)),
                ]),
            ),
            "key"
                if event.text == "Backspace"
                    || event.text == "Delete"
                    || event.text == "Enter"
                    || event.text.chars().count() == 1 =>
            {
                if owner.platform.get().os.is_desktop() {
                    owner
                        .control
                        .set_input_modality(nsh_core::platform::InputModality::Keyboard);
                }
                if event.text == "Backspace" && self.is_ime_cursor_sink() {
                    let action = if let Some(route) = owner.dispatcher.upgrade() {
                        let mut snapshot = route.keyboard.lock().unwrap();
                        let window = owner.key_window_id();
                        let keymap_window = snapshot.keymap_window(window);
                        let awaiting = snapshot.sink_queue.is_awaiting_keymap(owner.id);
                        let has_pending = snapshot.sink_queue.has_pending(owner.id);
                        let routed = editor_state::route_sink_backspace(
                            &snapshot.map,
                            keymap_window,
                            awaiting,
                            has_pending,
                        );
                        if routed == editor_state::SinkBackspaceRoute::Defer {
                            snapshot
                                .sink_queue
                                .push(editor_state::PendingSinkOp::Backspace {
                                    node: owner.id,
                                    window,
                                });
                        }
                        routed
                    } else {
                        editor_state::SinkBackspaceRoute::KeyPress
                    };
                    match action {
                        editor_state::SinkBackspaceRoute::Command(id) => {
                            owner.control.dispatch_event(
                                nsh_core::ROOT_ID,
                                EventKind::KeyCommand,
                                EventPayload::Value(PayloadValue::Number(id as f64)),
                            );
                        }
                        editor_state::SinkBackspaceRoute::Defer => {}
                        editor_state::SinkBackspaceRoute::KeyPress => self.key(&owner, "Backspace"),
                    }
                } else {
                    let deferred = self.is_ime_cursor_sink()
                        && owner.dispatcher.upgrade().is_some_and(|route| {
                            let mut snapshot = route.keyboard.lock().unwrap();
                            if snapshot.sink_queue.has_pending(owner.id) {
                                snapshot.sink_queue.push(editor_state::PendingSinkOp::Key {
                                    node: owner.id,
                                    key: event.text.clone(),
                                });
                                true
                            } else {
                                false
                            }
                        });
                    if !deferred {
                        self.key(&owner, &event.text);
                    }
                }
            }
            "delete-to-doc-start" => {
                if let Some(route) = owner.dispatcher.upgrade() {
                    use nsh_core::keymap::{Key, Keystroke, Modifiers};
                    let window = owner.key_window_id();
                    let (deferred, select_id, delete_id) = {
                        let mut snapshot = route.keyboard.lock().unwrap();
                        if self.is_ime_cursor_sink()
                            && (snapshot.sink_queue.has_pending(owner.id)
                                || snapshot.sink_queue.is_awaiting_keymap(owner.id))
                        {
                            snapshot.sink_queue.push(
                                editor_state::PendingSinkOp::DeleteToDocStart {
                                    node: owner.id,
                                    window,
                                },
                            );
                            (true, None, None)
                        } else {
                            let keymap_window = snapshot.keymap_window(window);
                            let select = snapshot.map.find_in(
                                keymap_window,
                                Keystroke {
                                    key: Key::Home,
                                    modifiers: Modifiers {
                                        ctrl: true,
                                        shift: true,
                                        ..Modifiers::default()
                                    },
                                },
                                true,
                                false,
                            );
                            let delete = snapshot.map.find_in(
                                keymap_window,
                                Keystroke {
                                    key: Key::Backspace,
                                    modifiers: Modifiers::default(),
                                },
                                true,
                                false,
                            );
                            (false, select.fired(), delete.fired())
                        }
                    };
                    if !deferred && let Some(id) = select_id {
                        owner.control.dispatch_event(
                            nsh_core::ROOT_ID,
                            EventKind::KeyCommand,
                            EventPayload::Value(PayloadValue::Number(id as f64)),
                        );
                        if let Some(del) = delete_id {
                            owner.control.dispatch_event(
                                nsh_core::ROOT_ID,
                                EventKind::KeyCommand,
                                EventPayload::Value(PayloadValue::Number(del as f64)),
                            );
                        } else {
                            self.key(&owner, "Backspace");
                        }
                    }
                }
            }
            "undo" => {
                if let Some(route) = owner.dispatcher.upgrade() {
                    use nsh_core::keymap::{Key, Keystroke, Modifiers};
                    let window = owner.key_window_id();
                    let (deferred, matched_id) = {
                        let mut snapshot = route.keyboard.lock().unwrap();
                        if self.is_ime_cursor_sink()
                            && (snapshot.sink_queue.has_pending(owner.id)
                                || snapshot.sink_queue.is_awaiting_keymap(owner.id))
                        {
                            snapshot.sink_queue.push(editor_state::PendingSinkOp::Undo {
                                node: owner.id,
                                window,
                            });
                            (true, None)
                        } else {
                            let matched = snapshot.map.find_in(
                                snapshot.keymap_window(window),
                                Keystroke {
                                    key: Key::Char('z'),
                                    modifiers: Modifiers {
                                        ctrl: true,
                                        ..Modifiers::default()
                                    },
                                },
                                true,
                                false,
                            );
                            (false, matched.fired())
                        }
                    };
                    if !deferred && let Some(id) = matched_id {
                        owner.control.dispatch_event(
                            nsh_core::ROOT_ID,
                            EventKind::KeyCommand,
                            EventPayload::Value(PayloadValue::Number(id as f64)),
                        );
                    }
                }
            }
            _ => {}
        }
        owner.flush_arkui()
    }
    fn key(&self, owner: &Node, key: &str) {
        owner.emit(
            EventKind::KeyPress,
            EventPayload::Map(vec![("key", PayloadValue::Str(key.into()))]),
        );
    }
    pub(crate) fn configure(self: &Rc<Self>, config: InputConfig) -> Result<()> {
        let replace = {
            let previous = self.config.borrow();
            let cleared_custom_font = editor_font_family(previous.style.font_family).is_some()
                && editor_font_family(config.style.font_family).is_none();
            config.multiline != previous.multiline
                || config.secure != previous.secure
                || cleared_custom_font
        };
        if replace {
            self.retire()?;
            let Some(owner) = self.owner.upgrade() else {
                return Ok(());
            };
            let target = NativeAttachment::new(&owner.native)?;
            *self.target.borrow_mut() = Some(target);
            self.listen();
        }
        *self.config.borrow_mut() = config;
        self.update();
        if let Some(owner) = self.owner.upgrade() {
            if owner.has_accessibility_provider() {
                owner.accessibility_state.changed(&owner);
            }
            owner.interaction.events(&owner, owner.interaction.mask())?;
        }
        Ok(())
    }
    // Use the committed NSH layout: ArkUI has not measured newly attached children
    // during their first mount. Keep a half-viewport of editors ahead of a drag.
    pub(crate) fn below_viewport(&self) -> bool {
        let Some(mut node) = self.owner.upgrade() else {
            return false;
        };
        let mut top = 0.0;
        while let Some(parent) = { node.parent_node.borrow().upgrade() } {
            if !node.style.borrow().transform.is_identity()
                || node
                    .live
                    .borrow()
                    .as_ref()
                    .is_some_and(|live| live.changes_layout_or_transform())
            {
                return false;
            }
            top += node.frame.get().y;
            if let Some(scroll) = parent.scroll.borrow().as_ref() {
                let height = parent.frame.get().height;
                return height > 0.0
                    && scroll.scale() == 1.0
                    && top - scroll.nsh_offset().1 > height * 1.5;
            }
            node = parent;
        }
        false
    }

    fn sync_published_from_state(&self) {
        let next = {
            let state = self.state.borrow();
            (state.text.clone(), state.count)
        };
        *self.published_value.borrow_mut() = next;
        self.pending_ui_sync.set(false);
    }
    pub(crate) fn flush_deferred_ui_sync(&self) {
        self.sync_published_from_state();
        self.update();
    }

    pub(crate) fn update(&self) {
        let Some(owner) = self.owner.upgrade().filter(|_| !self.closed.get()) else {
            return;
        };
        if owner.host.check().is_err() {
            return;
        }
        let Some(target_id) = self.target_id() else {
            return;
        };
        if self.is_ime_cursor_sink()
            && owner.dispatcher.upgrade().is_some_and(|route| {
                route
                    .keyboard
                    .lock()
                    .unwrap()
                    .sink_queue
                    .has_pending(owner.id)
            })
        {
            self.pending_ui_sync.set(true);
            return;
        }
        self.sync_published_from_state();
        let (published_text, published_count) = self.published_value.borrow().clone();
        let config = self.config.borrow();
        let accessibility = owner.accessibility_state.spec.borrow();
        let keyboard = if config.secure {
            if config.keyboard == KeyboardType::Number {
                "number-password"
            } else {
                "password"
            }
        } else {
            match config.keyboard {
                KeyboardType::Number => "number",
                KeyboardType::Decimal
                | KeyboardType::Numeric
                | KeyboardType::NumbersAndPunctuation => "decimal",
                KeyboardType::Phone => "phone",
                KeyboardType::Email => "email",
                KeyboardType::Url => "url",
                _ => "normal",
            }
        };
        let enter = match config.return_key {
            ReturnKeyType::Go => "go",
            ReturnKeyType::Next => "next",
            ReturnKeyType::Search => "search",
            ReturnKeyType::Send => "send",
            _ if config.submit() == SubmitBehavior::Newline => "newline",
            _ => "done",
        };
        let hint = content_type(config.auto_fill);
        let selection = config
            .selection_color
            .unwrap_or(nsh_core::Color(0x3388ff55));
        let window_id = {
            let win = owner.key_window_id();
            (win != nsh_core::ROOT_ID).then_some(win)
        };
        let (auto_correct, capitalize) = super::editor_state::resolve_input_typing_flags(&config);
        let font_feature = super::editor_state::format_font_features(
            config.style.font_feature_settings,
            config.style.font_variant,
        );
        owner.editor_update(EditorSettings {
            below_viewport: false,
            desktop: owner.platform.get().os.is_desktop(),
            accessibility: Some(EditorAccessibility {
                label: accessibility.label.as_deref().unwrap_or("").to_owned(),
                hint: accessibility.help_text(None).unwrap_or_default(),
                state_description: crate::accessibility::value::spoken_value_for_locale(
                    &accessibility,
                    owner.spoken_locale().as_str(),
                )
                .unwrap_or_default(),
                api23: cfg!(feature = "api-23"),
                hidden: accessibility.hidden || owner.has_accessibility_provider(),
                accessible: accessibility.accessible,
                disabled: accessibility.state.disabled,
            }),
            target_id,
            window_id,
            multiline: config.multiline && !config.secure,
            secure: config.secure,
            text: published_text,
            count: published_count,
            width: self.content.get().width as f64,
            height: self.content.get().height as f64,
            placeholder: config.placeholder.clone(),
            font_size: config.style.font_size.0 as f64,
            font_weight: config.style.font_weight as u32,
            font_family: editor_font_family(config.style.font_family),
            font_feature,
            letter_spacing: config.style.letter_spacing.0 as f64,
            italic: config.style.italic,
            color: argb(config.style.color),
            placeholder_color: argb(config.placeholder_color.unwrap_or(config.style.color)),
            caret_color: argb(if config.caret_hidden {
                nsh_core::Color::TRANSPARENT
            } else {
                config
                    .caret_color
                    .or(config.selection_color)
                    .unwrap_or(config.style.color)
            }),
            selection_color: argb(selection),
            editable: config.editable,
            auto_correct,
            report_paste: config.paste_behavior == nsh_core::PasteBehavior::Report,
            listens_paste: owner.interaction.mask().contains(EventKind::Paste),
            paste_max_size: config.paste_max_size.map(|m| m as f64),
            edit_actions: Some(owner.interaction.mask().contains(EventKind::EditAction)),
            select_text_on_focus: config.select_text_on_focus,
            scrollbar_visible: config.scrollbar_visible,
            hit_test: self.hit_test.get(),
            align: match config.align {
                TextAlign::Center => 1,
                TextAlign::Right => 2,
                _ => 0,
            },
            rtl: config.rtl,
            capitalize,
            keyboard: keyboard.to_owned(),
            enter_key: enter.to_owned(),
            blur_on_submit: config.submit() == SubmitBehavior::BlurAndSubmit,
            max_length: config.max_length,
            auto_fill: config.auto_fill != nsh_core::AutoFill::Off,
            content_type: hint.map(str::to_owned),
            auto_focus: config.auto_focus,
        });
    }
    pub(crate) fn active_refill_prefix(&self) -> Option<String> {
        self.active_refill_prefix.borrow().clone()
    }
    pub(crate) fn active_refill_prefix_utf16_len(&self) -> u32 {
        self.active_refill_prefix
            .borrow()
            .as_deref()
            .map_or(0, |p| p.encode_utf16().count() as u32)
    }
    pub(crate) fn clear_active_refill_prefix(&self) {
        *self.active_refill_prefix.borrow_mut() = None;
    }
    pub(crate) fn take_pending_ui_sync(&self) -> bool {
        self.pending_ui_sync.replace(false)
    }
    pub(crate) fn value(&self, text: String, count: u32) -> Result<bool> {
        let mut state = self.state.borrow_mut();
        if state.is_stale(count) {
            return Ok(false);
        }
        if self.is_ime_cursor_sink() {
            *self.refilled_text.borrow_mut() = Some(text.clone());
        }
        let changed = state.controlled(text, count);
        drop(state);
        let defer_ui_sync = self.is_ime_cursor_sink()
            && self.owner.upgrade().is_some_and(|owner| {
                owner.dispatcher.upgrade().is_some_and(|route| {
                    route
                        .keyboard
                        .lock()
                        .unwrap()
                        .sink_queue
                        .has_pending(owner.id)
                })
            });
        if !defer_ui_sync {
            *self.active_refill_prefix.borrow_mut() = None;
            self.sync_published_from_state();
        }
        if changed {
            if defer_ui_sync {
                self.pending_ui_sync.set(true);
            } else {
                self.update();
            }
        }
        Ok(true)
    }
    pub(crate) fn drain_append_after_refill(&self, text: String, sync_ui: bool) {
        let Some(owner) = self.owner.upgrade().filter(|_| !self.closed.get()) else {
            return;
        };
        let prefix = editor_state::commit_append_after_refill(
            &self.state,
            &self.refilled_text,
            &text,
            |next, count| {
                owner.emit(
                    EventKind::ChangeText,
                    EventPayload::Text { text: next, count },
                );
                if sync_ui {
                    self.sync_published_from_state();
                    self.update();
                    let _ = owner.flush_arkui();
                } else {
                    self.pending_ui_sync.set(false);
                }
            },
        );
        *self.active_refill_prefix.borrow_mut() =
            (!prefix.is_empty() && !sync_ui).then_some(prefix);
    }
    pub(crate) fn drain_change(&self, text: String, sync_ui: bool) {
        let Some(owner) = self.owner.upgrade().filter(|_| !self.closed.get()) else {
            return;
        };
        editor_state::commit_deferred_sink_change(&self.state, text, |text, count| {
            *self.refilled_text.borrow_mut() = None;
            owner.emit(EventKind::ChangeText, EventPayload::Text { text, count });
            if sync_ui {
                *self.active_refill_prefix.borrow_mut() = None;
                self.sync_published_from_state();
                self.update();
                let _ = owner.flush_arkui();
            } else {
                self.pending_ui_sync.set(false);
            }
        });
    }
    pub(crate) fn drain_submit(&self, newline: bool) {
        let Some(owner) = self.owner.upgrade().filter(|_| !self.closed.get()) else {
            return;
        };
        let (text, count) = {
            let state = self.state.borrow();
            (state.text.clone(), state.count)
        };
        if !newline {
            self.key(&owner, "Enter");
        }
        owner.emit(EventKind::SubmitEditing, EventPayload::Text { text, count });
    }
    pub(crate) fn drain_focus(&self) {
        let Some(owner) = self.owner.upgrade().filter(|_| !self.closed.get()) else {
            return;
        };
        if !self.state.borrow_mut().focus(true) {
            return;
        }
        let mut fence_to_schedule: Option<u64> = None;
        if self.is_ime_cursor_sink()
            && let Some(route) = owner.dispatcher.upgrade()
        {
            let mut snapshot = route.keyboard.lock().unwrap();
            let seq = snapshot.sink_queue.next_fence();
            snapshot.sink_queue.arm_keymap_fence(owner.id, seq);
            fence_to_schedule = Some(seq);
        }
        let _ = owner.clear_text_selection();
        owner.emit(EventKind::Focus, EventPayload::None);
        if let Some(seq) = fence_to_schedule {
            schedule_sink_fence(&owner, seq);
        }
    }
    pub(crate) fn drain_composition(&self, composing: bool, text: String, start: u32, end: u32) {
        let Some(owner) = self.owner.upgrade().filter(|_| !self.closed.get()) else {
            return;
        };
        let was_composing = self.is_composing();
        self.state.borrow_mut().selection = (start, end);
        let mut fence_to_schedule: Option<u64> = None;
        if let Some(route) = owner.dispatcher.upgrade() {
            let mut snapshot = route.keyboard.lock().unwrap();
            snapshot.set_native_composing(owner.id, composing);
            if self.is_ime_cursor_sink() {
                if !composing && was_composing {
                    let seq = snapshot.sink_queue.next_fence();
                    snapshot.sink_queue.arm_keymap_fence(owner.id, seq);
                    fence_to_schedule = Some(seq);
                } else if composing {
                    snapshot.sink_queue.clear_keymap_fence_for(owner.id);
                }
            }
        }
        owner.emit(
            EventKind::CompositionChange,
            EventPayload::Map(vec![
                ("composing", PayloadValue::Bool(composing)),
                ("text", PayloadValue::Str(text)),
                ("start", PayloadValue::Number(start as f64)),
                ("end", PayloadValue::Number(end as f64)),
            ]),
        );
        if let Some(seq) = fence_to_schedule {
            schedule_sink_fence(&owner, seq);
        }
        let flushed = self.state.borrow_mut().composition(composing);
        if flushed {
            self.flush_deferred_ui_sync();
            let _ = owner.flush_arkui();
        }
    }
    pub(crate) fn drain_blur(&self) {
        let Some(owner) = self.owner.upgrade().filter(|_| !self.closed.get()) else {
            return;
        };
        self.clear_active_refill_prefix();
        let was_composing = self.is_composing();
        let end = self.state.borrow().selection.1;
        let had_composing = owner.dispatcher.upgrade().is_some_and(|route| {
            let mut snapshot = route.keyboard.lock().unwrap();
            snapshot.sink_queue.clear_keymap_fence_for(owner.id);
            snapshot.set_native_composing(owner.id, false)
        });
        if was_composing || had_composing {
            owner.control.input_composing(owner.id, None);
            owner.emit(
                EventKind::CompositionChange,
                EventPayload::Map(vec![
                    ("composing", PayloadValue::Bool(false)),
                    ("text", PayloadValue::Str(String::new())),
                    ("start", PayloadValue::Number(end as f64)),
                    ("end", PayloadValue::Number(end as f64)),
                ]),
            );
        }
        let flushed = self.state.borrow_mut().composition(false);
        if flushed {
            self.flush_deferred_ui_sync();
        }
        if self.state.borrow_mut().focus(false) {
            owner.emit(EventKind::Blur, EventPayload::None);
        }
        let _ = owner.flush_arkui();
    }
    pub(crate) fn content(&self, content: Rect) -> Result<()> {
        if self.content.replace(content) != content {
            self.update();
        }
        Ok(())
    }
    pub(crate) fn context(&self, ready: bool) {
        callback(|| {
            if ready {
                let Some(owner) = self.owner.upgrade() else {
                    return Ok(());
                };
                if self.route.borrow().is_none() {
                    let fresh = NativeAttachment::new(&owner.native)?;
                    if let Some(old) = self.target.replace(Some(fresh)) {
                        owner.editor_remove(old);
                    }
                    self.listen();
                }
                self.update();
            } else {
                self.route.borrow_mut().take();
                self.clear_active_refill_prefix();
                self.pending_ui_sync.set(false);
                let was_composing = self.is_composing();
                let end = self.state.borrow().selection.1;
                let _ = self.state.borrow_mut().composition(false);
                if let Some(owner) = self.owner.upgrade() {
                    let had_native = if let Some(route) = owner.dispatcher.upgrade() {
                        let (had_native, drain_remaining) = {
                            let mut snapshot = route.keyboard.lock().unwrap();
                            snapshot.sink_queue.clear_node(owner.id);
                            let had = snapshot.set_native_composing(owner.id, false);
                            (had, snapshot.sink_queue.has_any_pending())
                        };
                        if drain_remaining {
                            route.send(crate::app::runtime::Message::DrainPendingSinkOps(0));
                        }
                        had_native
                    } else {
                        false
                    };
                    owner.control.input_composing(owner.id, None);
                    if was_composing || had_native {
                        owner.emit(
                            EventKind::CompositionChange,
                            EventPayload::Map(vec![
                                ("composing", PayloadValue::Bool(false)),
                                ("text", PayloadValue::Str(String::new())),
                                ("start", PayloadValue::Number(end as f64)),
                                ("end", PayloadValue::Number(end as f64)),
                            ]),
                        );
                    }
                }
                // SDK lifecycle cleanup retires its borrowed edge before releasing its BuilderNode.
                // Keep this target until that cleanup or a later replacement batch acknowledges it.
                let blurred = self.state.borrow_mut().focus(false);
                if blurred && let Some(owner) = self.owner.upgrade() {
                    owner.emit(EventKind::Blur, EventPayload::None);
                }
            }
            Ok(())
        });
    }
    pub(crate) fn accessibility_target_id(&self) -> Option<u32> {
        self.target_id()
    }
    pub(crate) fn accessibility_id(&self) -> Result<Option<i32>> {
        use ohos_arkui_binding::types::attribute::ArkUINodeAttributeType as A;
        self.with_child(|node| node.i32_attribute(A::AccessibilityId, 0))?
            .transpose()
            .map_err(Into::into)
    }
    pub(crate) fn measure(&self, event: &NodeCustomEvent) -> Result<()> {
        self.with_child(|node| crate::render::layout::ChildMeasure::new(event).child(node))?
            .transpose()?;
        Ok(())
    }
    pub(crate) fn layout(&self, event: &NodeCustomEvent, scale: f32) -> Result<()> {
        let content = self.content.get();
        self.with_child(|node| {
            event.layout_child(
                node,
                (content.x * scale).round() as i32,
                (content.y * scale).round() as i32,
            )
        })?
        .transpose()?;
        Ok(())
    }
    fn command(&self, kind: &str, start: u32, end: u32) {
        if let Some(owner) = self.owner.upgrade().filter(|_| !self.closed.get())
            && let Some(target_id) = self.target_id()
        {
            owner.editor_command(EditorCommand {
                target_id,
                kind: kind.into(),
                start,
                end,
                ..Default::default()
            });
        }
    }
    pub(crate) fn scroll_to(&self, x: f32, y: f32, animated: bool) {
        if let Some(owner) = self.owner.upgrade().filter(|_| !self.closed.get())
            && let Some(target_id) = self.target_id()
        {
            owner.editor_command(EditorCommand {
                target_id,
                kind: "scroll".into(),
                x: x.max(0.0) as f64,
                y: y.max(0.0) as f64,
                animated,
                ..Default::default()
            });
        }
    }
    pub(crate) fn focus(&self, focused: bool) -> Result<()> {
        self.command(if focused { "focus" } else { "blur" }, 0, 0);
        Ok(())
    }
    pub(crate) fn end_composition_for_focus_transfer(&self) {
        let Some(owner) = self.owner.upgrade().filter(|_| !self.closed.get()) else {
            return;
        };
        let was_composing = self.is_composing();
        let end = self.state.borrow().selection.1;
        let had_native = owner.dispatcher.upgrade().is_some_and(|route| {
            route
                .keyboard
                .lock()
                .unwrap()
                .set_native_composing(owner.id, false)
        });
        if was_composing || had_native {
            owner.control.input_composing(owner.id, None);
            owner.emit(
                EventKind::CompositionChange,
                EventPayload::Map(vec![
                    ("composing", PayloadValue::Bool(false)),
                    ("text", PayloadValue::Str(String::new())),
                    ("start", PayloadValue::Number(end as f64)),
                    ("end", PayloadValue::Number(end as f64)),
                ]),
            );
        }
        let flushed = self.state.borrow_mut().composition(false);
        if flushed {
            self.flush_deferred_ui_sync();
        }
    }
    pub(crate) fn selection(&self, start: u32, end: u32) -> Result<()> {
        let (start, end) = editor_state::selection(&self.state.borrow().text, start, end);
        self.command("selection", start as u32, end as u32);
        Ok(())
    }
    pub(crate) fn insert_text(&self, text: String) -> Result<()> {
        self.insert_text_kind("insert", text)
    }
    pub(crate) fn commit_composition(&self) -> Result<()> {
        let discard_composed = u32::from(self.state.borrow().has_fresh_deferred());
        self.command("commit-composition", discard_composed, 0);
        Ok(())
    }
    fn insert_text_kind(&self, kind: &str, text: String) -> Result<()> {
        if let Some(owner) = self.owner.upgrade().filter(|_| !self.closed.get())
            && let Some(target_id) = self.target_id()
        {
            if let Some(route) = owner.dispatcher.upgrade() {
                route
                    .keyboard
                    .lock()
                    .unwrap()
                    .set_native_composing(owner.id, false);
            }
            owner.control.input_composing(owner.id, None);
            let flushed = self.state.borrow_mut().composition(false);
            if flushed {
                self.flush_deferred_ui_sync();
            }
            owner.editor_command(EditorCommand {
                target_id,
                kind: kind.into(),
                text: Some(text),
                ..Default::default()
            });
        }
        Ok(())
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn complete_paste(
        &self,
        text: String,
        html: Option<String>,
        files: Option<String>,
        mut pasted_files: editor_state::PastedFilesPayload,
        image: Option<String>,
        image_too_large: Option<u64>,
        _report_only: bool,
        expected_edit_gen: u64,
        from_fenced_queue: bool,
    ) -> Result<()> {
        let Some(owner) = self.owner.upgrade().filter(|_| !self.closed.get()) else {
            return Ok(());
        };
        // Reject stale async clipboard completions if the editor's text changed
        // or another input took focus while reading the clipboard.
        if !from_fenced_queue && self.state.borrow().edit_gen != expected_edit_gen {
            return Ok(());
        }
        if let Some(route) = owner.dispatcher.upgrade()
            && let Some(active_input) = route.keyboard.lock().unwrap().input
            && active_input != owner.id
        {
            return Ok(());
        }
        let (report_only, editable, paste_max_size) = {
            let config = self.config.borrow();
            (
                config.paste_behavior == nsh_core::PasteBehavior::Report,
                config.editable,
                config.paste_max_size,
            )
        };
        let mut paste = Some(Box::new(build_paste_event(
            text.clone(),
            html,
            files,
            pasted_files.take(),
            image,
            image_too_large,
            paste_max_size,
        )));
        let deferred = !from_fenced_queue
            && report_only
            && self.is_ime_cursor_sink()
            && owner.dispatcher.upgrade().is_some_and(|route| {
                let mut snapshot = route.keyboard.lock().unwrap();
                if snapshot.sink_queue.has_pending(owner.id) {
                    if let Some(event) = paste.take() {
                        snapshot
                            .sink_queue
                            .push(editor_state::PendingSinkOp::Paste {
                                node: owner.id,
                                event,
                            });
                    }
                    true
                } else {
                    false
                }
            });
        if !deferred {
            self.clear_active_refill_prefix();
            if let Some(event) = paste {
                owner.emit(EventKind::Paste, EventPayload::Paste(event));
            }
            if from_fenced_queue && let Some(route) = owner.dispatcher.upgrade() {
                let seq = {
                    let mut snapshot = route.keyboard.lock().unwrap();
                    if snapshot.sink_queue.has_append_for_node(owner.id) {
                        let seq = snapshot.sink_queue.next_fence();
                        snapshot
                            .sink_queue
                            .bump_append_fence_for_node(owner.id, seq);
                        Some(seq)
                    } else {
                        None
                    }
                };
                if let Some(seq) = seq {
                    schedule_sink_fence(&owner, seq);
                }
            }
            if !report_only && editable && !text.is_empty() {
                self.insert_text_kind("paste-insert", text)?;
            }
        }
        Ok(())
    }
    pub(crate) fn open_edit_menu(
        &self,
        bounds: nsh_core::Bounds<nsh_core::Points>,
        actions: Vec<nsh_core::EditAction>,
    ) -> Result<()> {
        if let Some(owner) = self.owner.upgrade().filter(|_| !self.closed.get())
            && let Some(target_id) = self.target_id()
        {
            let mut surface = owner.clone();
            loop {
                let Some(parent) = surface.parent_node.borrow().upgrade() else {
                    break;
                };
                surface = parent;
            }
            let scale = owner.effective_scale();
            let (origin_x, origin_y) = surface
                .native
                .borrow()
                .layout_position_in_window()
                .map(|pos| {
                    (
                        pos.x as f64 / f64::from(scale),
                        pos.y as f64 / f64::from(scale),
                    )
                })
                .unwrap_or((0.0, 0.0));
            owner.editor_command(EditorCommand {
                target_id,
                kind: "open-edit-menu".into(),
                x: origin_x + f64::from(bounds.origin.x.0),
                y: origin_y + f64::from(bounds.origin.y.0),
                width: f64::from(bounds.size.width.0),
                height: f64::from(bounds.size.height.0),
                actions: Some(
                    actions
                        .into_iter()
                        .filter_map(|a| match a {
                            nsh_core::EditAction::Cut => Some("cut".to_owned()),
                            nsh_core::EditAction::Copy => Some("copy".to_owned()),
                            nsh_core::EditAction::Paste => Some("paste".to_owned()),
                            nsh_core::EditAction::SelectAll => Some("selectAll".to_owned()),
                            _ => None,
                        })
                        .collect(),
                ),
                ..Default::default()
            });
        }
        Ok(())
    }
    pub(crate) fn close_edit_menu(&self) -> Result<()> {
        self.command("close-edit-menu", 0, 0);
        Ok(())
    }
    pub(crate) fn hit_test(&self, mode: HitTestMode) -> Result<()> {
        if self.hit_test.replace(i32::from(mode) as u32) != i32::from(mode) as u32 {
            self.update();
        }
        Ok(())
    }
    fn retire(&self) -> Result<()> {
        self.route.borrow_mut().take();
        self.clear_active_refill_prefix();
        self.pending_ui_sync.set(false);
        let was_composing = self.is_composing();
        let end = self.state.borrow().selection.1;
        let _ = self.state.borrow_mut().composition(false);
        if let Some(owner) = self.owner.upgrade() {
            let had_native = if let Some(route) = owner.dispatcher.upgrade() {
                let (had_native, drain_remaining) = {
                    let mut snapshot = route.keyboard.lock().unwrap();
                    snapshot.sink_queue.clear_node(owner.id);
                    let had = snapshot.set_native_composing(owner.id, false);
                    (had, snapshot.sink_queue.has_any_pending())
                };
                if drain_remaining {
                    route.send(crate::app::runtime::Message::DrainPendingSinkOps(0));
                }
                had_native
            } else {
                false
            };
            if was_composing || had_native {
                owner.control.input_composing(owner.id, None);
                owner.emit(
                    EventKind::CompositionChange,
                    EventPayload::Map(vec![
                        ("composing", PayloadValue::Bool(false)),
                        ("text", PayloadValue::Str(String::new())),
                        ("start", PayloadValue::Number(end as f64)),
                        ("end", PayloadValue::Number(end as f64)),
                    ]),
                );
            }
            // The pending batch retains the old target until SDK retirement is acknowledged.
            let old = self.target.borrow_mut().take();
            if let Some(old) = old {
                owner.editor_remove(old);
            }
            if self.state.borrow_mut().focus(false) {
                owner.emit(EventKind::Blur, EventPayload::None);
            }
        }
        Ok(())
    }
    pub(crate) fn close(&self) -> Result<()> {
        self.closed.set(true);
        self.retire()
    }
    pub(crate) fn suspend(&self) -> Result<()> {
        self.focus(false)
    }
}

fn schedule_sink_fence(owner: &Node, seq: u64) {
    let weak_route = owner.dispatcher.clone();
    owner.control.flush(move |_| {
        if let Some(route) = weak_route.upgrade()
            && route.live.load(std::sync::atomic::Ordering::Acquire)
        {
            route.send(crate::app::runtime::Message::DrainPendingSinkOps(seq));
        }
    });
}

fn build_paste_event(
    text: String,
    html: Option<String>,
    files: Option<String>,
    pasted_files: Option<String>,
    image: Option<String>,
    image_too_large: Option<u64>,
    paste_max_size: Option<u64>,
) -> nsh_core::PasteEvent {
    let mut paste = nsh_core::PasteEvent::new(text);
    paste.html = html.unwrap_or_default();
    if let Some(files) = files {
        paste.uris = files
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
    }
    super::editor_state::populate_pasted_files(&mut paste, pasted_files.as_deref(), paste_max_size);
    if let Some(image) = image {
        let encoded = image
            .strip_prefix("data:image/png;base64,")
            .or_else(|| image.split_once(";base64,").map(|(_, b64)| b64))
            .unwrap_or(image.as_str());
        if let Ok(bytes) =
            base64::Engine::decode(&base64::engine::general_purpose::STANDARD, encoded.trim())
            && !bytes.is_empty()
        {
            if paste_max_size.is_some_and(|max| bytes.len() as u64 > max) {
                paste.too_large.push(nsh_core::PastedFile::too_large(
                    "image.png",
                    "image/png",
                    bytes.len() as u64,
                ));
            } else {
                paste.files.push(nsh_core::PastedFile::image(bytes));
            }
        }
    } else if let Some(len) = image_too_large.filter(|&len| len > 0) {
        paste.too_large.push(nsh_core::PastedFile::too_large(
            "image.png",
            "image/png",
            len,
        ));
    }
    paste
}

fn content_type(fill: nsh_core::AutoFill) -> Option<&'static str> {
    use nsh_core::AutoFill as F;
    match fill {
        F::Username => Some("username"),
        F::Password => Some("password"),
        F::NewPassword => Some("new-password"),
        F::Email => Some("email"),
        F::Tel => Some("tel"),
        F::Name | F::CreditCardName => Some("name"),
        F::GivenName => Some("given-name"),
        F::FamilyName => Some("family-name"),
        F::Nickname => Some("nickname"),
        F::StreetAddress | F::AddressLine1 => Some("street-address"),
        F::AddressLine2 => Some("address-line2"),
        F::City => Some("city"),
        F::Region => Some("region"),
        F::Country => Some("country"),
        F::CreditCardNumber => Some("credit-card"),
        _ => None,
    }
}

fn editor_font_family(family: Option<nsh_core::FontFamily>) -> Option<String> {
    let family = family?.name();
    let list = crate::text::fonts::families(&family);
    (!list.is_empty()).then(|| list.join(","))
}

#[cfg(feature = "dev")]
fn printable_key_char(code: u32, shift: bool) -> Option<char> {
    let (plain, shifted) = match code {
        2000 => ('0', ')'),
        2001 => ('1', '!'),
        2002 => ('2', '@'),
        2003 => ('3', '#'),
        2004 => ('4', '$'),
        2005 => ('5', '%'),
        2006 => ('6', '^'),
        2007 => ('7', '&'),
        2008 => ('8', '*'),
        2009 => ('9', '('),
        2017..=2042 => {
            let base = (b'a' + (code - 2017) as u8) as char;
            (base, base.to_ascii_uppercase())
        }
        2043 => (',', '<'),
        2044 => ('.', '>'),
        2050 => (' ', ' '),
        2056 => ('`', '~'),
        2057 => ('-', '_'),
        2058 => ('=', '+'),
        2059 => ('[', '{'),
        2060 => (']', '}'),
        2061 => ('\\', '|'),
        2062 => (';', ':'),
        2063 => ('\'', '"'),
        2064 => ('/', '?'),
        2103..=2112 => {
            let digit = (b'0' + (code - 2103) as u8) as char;
            (digit, digit)
        }
        2113 => ('/', '/'),
        2114 => ('*', '*'),
        2115 => ('-', '-'),
        2116 => ('+', '+'),
        2117 => ('.', '.'),
        2118 => (',', ','),
        2120 => ('=', '='),
        2121 => ('(', '('),
        2122 => (')', ')'),
        _ => return None,
    };
    Some(if shift { shifted } else { plain })
}
