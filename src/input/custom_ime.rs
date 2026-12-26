//! Pure custom-view IME state transitions and multi-surface attachment slot
//! shared between the OHOS runtime and host-side unit tests.

use std::collections::VecDeque;

use nsh_core::NodeId;

const MAX_RECENT_ROUTES: usize = 16;

/// Largest exact 53-bit JavaScript safe integer (`Number.MAX_SAFE_INTEGER`)
/// used as the monotonic custom-IME attachment token ceiling.
pub(crate) const CUSTOM_IME_MAX_TOKEN: u64 = (1u64 << 53) - 1;

/// Validates a JavaScript `number` attachment token in `1..=2^53 - 1`.
pub(crate) fn decode_js_token(token: f64) -> Option<u64> {
    if !token.is_finite()
        || token.fract() != 0.0
        || token < 1.0
        || token > CUSTOM_IME_MAX_TOKEN as f64
    {
        return None;
    }
    Some(token as u64)
}

/// Active custom-view IMF attachment scoped to a single `NshSurface`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CustomImeAttachment {
    pub(crate) token: u64,
    pub(crate) surface_id: usize,
    pub(crate) node_id: NodeId,
    pub(crate) window_id: i32,
    pub(crate) show_keyboard: bool,
    pub(crate) rect: [i32; 4],
}

/// Wire command decision produced when updating [`CustomImeSlot`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CustomImeWireAction {
    None,
    Attach(CustomImeAttachment),
    Cursor(CustomImeAttachment),
}

/// Per-session custom-view IME ownership slot preventing one `NshSurface` from
/// detaching or hijacking another surface's active IMF session, with monotonic
/// attachment tokens so stale or cross-surface callbacks can never misroute.
pub(crate) struct CustomImeSlot<R> {
    next_token: u64,
    owner_surface: Option<(usize, R)>,
    active: Option<(CustomImeAttachment, R)>,
    recent_routes: VecDeque<(u64, R)>,
}

impl<R> Default for CustomImeSlot<R> {
    fn default() -> Self {
        Self {
            next_token: 0,
            owner_surface: None,
            active: None,
            recent_routes: VecDeque::new(),
        }
    }
}

impl<R> CustomImeSlot<R> {
    fn alloc_token(&mut self) -> u64 {
        self.next_token = if self.next_token >= CUSTOM_IME_MAX_TOKEN {
            1
        } else {
            self.next_token + 1
        };
        self.next_token
    }

    fn is_owner(&self, surface_id: usize) -> bool {
        self.owner_surface
            .as_ref()
            .is_none_or(|(owner_id, _)| *owner_id == surface_id)
    }

    pub(crate) fn claim_surface(
        &mut self,
        surface_id: usize,
        route: R,
    ) -> Option<(CustomImeAttachment, R)> {
        self.owner_surface = Some((surface_id, route));
        if self
            .active
            .as_ref()
            .is_some_and(|(cur, _)| cur.surface_id != surface_id)
        {
            self.active.take()
        } else {
            None
        }
    }

    pub(crate) fn release_surface(&mut self, surface_id: usize) {
        if self
            .owner_surface
            .as_ref()
            .is_some_and(|(id, _)| *id == surface_id)
        {
            self.owner_surface = None;
        }
    }

    pub(crate) fn can_own_main_window_focus(
        &self,
        surface_id: usize,
        is_route_eligible: impl FnOnce(&R) -> bool,
    ) -> bool {
        self.owner_surface
            .as_ref()
            .is_none_or(|(owner_id, owner_route)| {
                *owner_id == surface_id || !is_route_eligible(owner_route)
            })
    }

    pub(crate) fn is_attached(&self, surface_id: usize, node_id: NodeId) -> bool {
        self.is_owner(surface_id)
            && self
                .active
                .as_ref()
                .is_some_and(|(cur, _)| cur.surface_id == surface_id && cur.node_id == node_id)
    }

    pub(crate) fn is_token_active(&self, surface_id: usize, token: u64, node_id: NodeId) -> bool {
        token != 0
            && self.is_owner(surface_id)
            && self.active.as_ref().is_some_and(|(cur, _)| {
                cur.surface_id == surface_id && cur.token == token && cur.node_id == node_id
            })
    }

    pub(crate) fn show_token(&self, surface_id: usize, node_id: NodeId) -> Option<u64> {
        if !self.is_owner(surface_id) {
            return None;
        }
        self.active.as_ref().and_then(|(cur, _)| {
            (cur.surface_id == surface_id && cur.node_id == node_id && cur.show_keyboard)
                .then_some(cur.token)
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn attach(
        &mut self,
        surface_id: usize,
        node_id: NodeId,
        window_id: i32,
        show_keyboard: bool,
        rect: [i32; 4],
        route: R,
        is_route_eligible: impl FnOnce(&R) -> bool,
    ) -> (CustomImeWireAction, Option<(CustomImeAttachment, R)>)
    where
        R: Clone,
    {
        if let Some((owner_id, owner_route)) = self.owner_surface.as_ref()
            && *owner_id != surface_id
            && is_route_eligible(owner_route)
        {
            return (CustomImeWireAction::None, None);
        }
        self.owner_surface = Some((surface_id, route.clone()));
        if let Some((cur, cur_route)) = self.active.as_mut()
            && cur.surface_id == surface_id
            && cur.node_id == node_id
            && cur.window_id == window_id
            && cur.show_keyboard == show_keyboard
        {
            if cur.rect == rect {
                return (CustomImeWireAction::None, None);
            }
            cur.rect = rect;
            *cur_route = route;
            return (CustomImeWireAction::Cursor(*cur), None);
        }
        let displaced = self
            .active
            .take()
            .filter(|(prev, _)| prev.surface_id != surface_id);
        let token = self.alloc_token();
        let next = CustomImeAttachment {
            token,
            surface_id,
            node_id,
            window_id,
            show_keyboard,
            rect,
        };
        self.active = Some((next, route.clone()));
        if self.recent_routes.len() >= MAX_RECENT_ROUTES {
            self.recent_routes.pop_front();
        }
        self.recent_routes.push_back((token, route));
        (CustomImeWireAction::Attach(next), displaced)
    }

    pub(crate) fn detach(&mut self, surface_id: usize) -> bool {
        if self
            .active
            .as_ref()
            .is_some_and(|(cur, _)| cur.surface_id == surface_id)
        {
            self.active.take();
            true
        } else {
            false
        }
    }

    pub(crate) fn clear_if_token_matches(
        &mut self,
        surface_id: usize,
        token: u64,
        node_id: NodeId,
    ) -> bool {
        if token != 0
            && self.active.as_ref().is_some_and(|(cur, _)| {
                cur.surface_id == surface_id && cur.token == token && cur.node_id == node_id
            })
        {
            self.active.take();
            true
        } else {
            false
        }
    }

    pub(crate) fn active_route_for_token(&self, token: u64) -> Option<&R> {
        if token == 0 {
            return None;
        }
        self.active.as_ref().and_then(|(cur, route)| {
            (cur.token == token && self.is_owner(cur.surface_id)).then_some(route)
        })
    }

    pub(crate) fn route_for_token(&self, token: u64) -> Option<&R> {
        if token == 0 {
            return None;
        }
        if let Some((cur, route)) = self.active.as_ref()
            && cur.token == token
        {
            return Some(route);
        }
        self.recent_routes
            .iter()
            .rev()
            .find_map(|(t, route)| (*t == token).then_some(route))
    }

    pub(crate) fn clear(&mut self) {
        self.owner_surface.take();
        self.active.take();
        self.recent_routes.clear();
    }
}

/// Updates a native editor's composition ownership without disturbing custom-view
/// or another native editor's active composition. Returns whether `node_id` was
/// previously the composing native editor.
pub(crate) fn set_native_composing(
    native_composing: &mut Option<NodeId>,
    custom_ime_composing: Option<NodeId>,
    composing: &mut bool,
    node_id: NodeId,
    active: bool,
) -> bool {
    let was = *native_composing == Some(node_id);
    if active {
        *native_composing = Some(node_id);
    } else if was {
        *native_composing = None;
    }
    *composing = native_composing.is_some() || custom_ime_composing.is_some();
    was
}

/// Ends an active custom-view IME composition if it matches `expected` (or any
/// active custom composition when `expected` is `None`), returning the node ID
/// that must receive `CompositionChange { composing: false, text: "" }`.
pub(crate) fn end_composition(
    native_composing: Option<NodeId>,
    composing: &mut bool,
    custom_ime_composing: &mut Option<NodeId>,
    custom_ime_composing_token: &mut u64,
    custom_ime_preview: &mut String,
    expected: Option<NodeId>,
) -> Option<NodeId> {
    let matches = match (*custom_ime_composing, expected) {
        (Some(id), None) => Some(id),
        (Some(id), Some(want)) if id == want => Some(id),
        _ => None,
    };
    if matches.is_some() {
        *custom_ime_composing = None;
        *custom_ime_composing_token = 0;
        custom_ime_preview.clear();
        *composing = native_composing.is_some();
    }
    matches
}

/// Applies an incoming `"preview"` update, returning `Some(composing)` when a
/// `CompositionChange` event should be dispatched, or `None` for no-op updates
/// (empty preview while not composing, or identical repeated preview text).
#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_preview(
    native_composing: Option<NodeId>,
    composing: &mut bool,
    custom_ime_composing: &mut Option<NodeId>,
    custom_ime_composing_token: &mut u64,
    custom_ime_preview: &mut String,
    token: u64,
    focused_id: NodeId,
    text: &str,
) -> Option<bool> {
    if text.is_empty() {
        if *custom_ime_composing != Some(focused_id) {
            return None;
        }
        *custom_ime_composing = None;
        *custom_ime_composing_token = 0;
        custom_ime_preview.clear();
        *composing = native_composing.is_some();
        return Some(false);
    }
    if *custom_ime_composing == Some(focused_id)
        && *custom_ime_composing_token == token
        && custom_ime_preview == text
    {
        *composing = true;
        return None;
    }
    *custom_ime_composing = Some(focused_id);
    *custom_ime_composing_token = token;
    custom_ime_preview.clear();
    custom_ime_preview.push_str(text);
    *composing = true;
    Some(true)
}

/// Clears `custom_ime_dismissed` once keyboard focus leaves the dismissed node.
pub(crate) fn sync_dismissed(
    custom_ime_dismissed: &mut Option<NodeId>,
    focused_id: Option<NodeId>,
) {
    if custom_ime_dismissed.is_some_and(|dismissed| focused_id != Some(dismissed)) {
        *custom_ime_dismissed = None;
    }
}

/// Returns whether a mobile custom view's soft keyboard was explicitly dismissed
/// (e.g. via `keyboardDismissMode="onDrag"`) and must stay detached until explicit refocus.
pub(crate) fn is_dismissed_suppressed(
    is_desktop: bool,
    custom_ime_dismissed: Option<NodeId>,
    node_id: NodeId,
) -> bool {
    !is_desktop && custom_ime_dismissed == Some(node_id)
}

/// Maximum synthetic deletion keys dispatched synchronously per UI-thread turn.
pub(crate) const CUSTOM_IME_DELETE_CHUNK: i32 = 128;

/// Maximum synthetic deletion keys dispatched without observing a content
/// mutation in the focused custom editor's subtree (`custom_ime_content_rev`
/// advancing), still above 5,000 so large non-rendering listeners complete while
/// bounding stuck requests.
pub(crate) const CUSTOM_IME_DELETE_STAGNANT_LIMIT: i32 = 8_192;

/// Unconditional upper bound on synthetic deletion keys per single IMF delete
/// callback, guaranteeing bounded termination even if the target subtree keeps
/// mutating on every frame (e.g. a huge `i32::MAX` request).
pub(crate) const CUSTOM_IME_DELETE_HARD_MAX: i32 = 65_536;

/// Active chunked custom-IME deletion state for a single surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PendingCustomImeDelete {
    pub(crate) seq: u64,
    pub(crate) token: u64,
    pub(crate) node_id: NodeId,
    pub(crate) forward: bool,
    pub(crate) remaining: i32,
    pub(crate) last_content_rev: u64,
    pub(crate) stagnant_dispatched: i32,
    pub(crate) total_dispatched: i32,
}

/// Yields large custom-IME deletion counts across UI-thread ticks while
/// preserving exact FIFO ordering with subsequent IME events on the same token.
pub(crate) struct CustomImeDeleteController<E> {
    next_seq: u64,
    pending: Option<PendingCustomImeDelete>,
    queue_token: u64,
    drain_scheduled: bool,
    queue: VecDeque<E>,
}

impl<E> Default for CustomImeDeleteController<E> {
    fn default() -> Self {
        Self {
            next_seq: 0,
            pending: None,
            queue_token: 0,
            drain_scheduled: false,
            queue: VecDeque::new(),
        }
    }
}

impl<E> CustomImeDeleteController<E> {
    pub(crate) fn is_active(&self) -> bool {
        self.pending.is_some()
    }

    pub(crate) fn has_pending_seq(&self, seq: u64) -> bool {
        self.pending.is_some_and(|p| p.seq == seq)
    }

    pub(crate) fn active_node_id(&self) -> Option<NodeId> {
        self.pending.map(|p| p.node_id)
    }

    pub(crate) fn has_queued(&self) -> bool {
        !self.queue.is_empty()
    }

    pub(crate) fn peek_front(&self) -> Option<&E> {
        self.queue.front()
    }

    pub(crate) fn mark_drain_scheduled(&mut self) -> bool {
        if self.drain_scheduled {
            false
        } else {
            self.drain_scheduled = true;
            true
        }
    }

    pub(crate) fn begin_drain(&mut self) {
        self.drain_scheduled = false;
    }

    pub(crate) fn cancel(&mut self) {
        self.pending = None;
        self.queue_token = 0;
        self.drain_scheduled = false;
        self.queue.clear();
    }

    pub(crate) fn cancel_for_token(&mut self, token: u64) {
        if token != 0
            && (self.pending.is_some_and(|p| p.token == token)
                || (self.queue_token == token && !self.queue.is_empty()))
        {
            self.cancel();
        }
    }

    pub(crate) fn cancel_unless_token(&mut self, token: u64) {
        if self.pending.is_some_and(|p| p.token != token)
            || (self.queue_token != 0 && self.queue_token != token && !self.queue.is_empty())
        {
            self.cancel();
        }
    }

    /// Unconditionally appends `event` onto the FIFO queue for `token` (used
    /// when the current UI callback's delete budget is already exhausted).
    pub(crate) fn enqueue_for_token(&mut self, token: u64, event: E) {
        if token != 0 {
            self.queue_token = token;
            self.queue.push_back(event);
        }
    }

    /// Buffers `event` in FIFO order if a chunked delete is currently running
    /// for `token` (or if queued events for `token` are waiting to drain);
    /// otherwise returns `Some(event)` for immediate dispatch.
    pub(crate) fn enqueue_if_active_for(&mut self, token: u64, event: E) -> Option<E> {
        if token != 0
            && (self.pending.is_some_and(|p| p.token == token)
                || (self.queue_token == token && !self.queue.is_empty()))
        {
            self.queue_token = token;
            self.queue.push_back(event);
            None
        } else {
            Some(event)
        }
    }

    pub(crate) fn start_delete(
        &mut self,
        token: u64,
        node_id: NodeId,
        forward: bool,
        dispatched: i32,
        remaining: i32,
        content_rev: u64,
    ) -> Option<u64> {
        let dispatched = dispatched.max(0);
        if token == 0
            || remaining <= 0
            || dispatched >= CUSTOM_IME_DELETE_STAGNANT_LIMIT
            || dispatched >= CUSTOM_IME_DELETE_HARD_MAX
        {
            return None;
        }
        self.next_seq = self.next_seq.wrapping_add(1).max(1);
        let seq = self.next_seq;
        self.queue_token = token;
        self.pending = Some(PendingCustomImeDelete {
            seq,
            token,
            node_id,
            forward,
            remaining,
            last_content_rev: content_rev,
            stagnant_dispatched: dispatched,
            total_dispatched: dispatched,
        });
        Some(seq)
    }

    pub(crate) fn prepare_step(
        &mut self,
        seq: u64,
        content_rev: u64,
        max_chunk: i32,
    ) -> Option<(PendingCustomImeDelete, i32)> {
        if max_chunk <= 0 {
            return None;
        }
        let pending = self.pending.as_mut()?;
        if pending.seq != seq {
            return None;
        }
        if content_rev != pending.last_content_rev {
            pending.last_content_rev = content_rev;
            pending.stagnant_dispatched = 0;
        }
        if pending.remaining <= 0
            || pending.stagnant_dispatched >= CUSTOM_IME_DELETE_STAGNANT_LIMIT
            || pending.total_dispatched >= CUSTOM_IME_DELETE_HARD_MAX
        {
            self.pending = None;
            return None;
        }
        let stagnant_budget = CUSTOM_IME_DELETE_STAGNANT_LIMIT - pending.stagnant_dispatched;
        let hard_budget = CUSTOM_IME_DELETE_HARD_MAX - pending.total_dispatched;
        let chunk = pending
            .remaining
            .min(CUSTOM_IME_DELETE_CHUNK)
            .min(stagnant_budget)
            .min(hard_budget)
            .min(max_chunk);
        if chunk <= 0 {
            self.pending = None;
            return None;
        }
        Some((*pending, chunk))
    }

    pub(crate) fn finish_step(
        &mut self,
        seq: u64,
        dispatched: i32,
        stopped_early: bool,
    ) -> Option<u64> {
        let pending = self.pending.as_mut().filter(|p| p.seq == seq)?;
        let dispatched = dispatched.max(0);
        pending.remaining = (pending.remaining - dispatched).max(0);
        pending.stagnant_dispatched = pending.stagnant_dispatched.saturating_add(dispatched);
        pending.total_dispatched = pending.total_dispatched.saturating_add(dispatched);
        if stopped_early
            || pending.remaining <= 0
            || pending.stagnant_dispatched >= CUSTOM_IME_DELETE_STAGNANT_LIMIT
            || pending.total_dispatched >= CUSTOM_IME_DELETE_HARD_MAX
        {
            self.pending = None;
            return None;
        }
        Some(pending.seq)
    }

    pub(crate) fn pop_front(&mut self) -> Option<E> {
        let item = self.queue.pop_front();
        if self.queue.is_empty() && self.pending.is_none() {
            self.queue_token = 0;
        }
        item
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Harness {
        is_desktop: bool,
        focused: Option<NodeId>,
        composing: bool,
        native_composing: Option<NodeId>,
        custom_ime_composing: Option<NodeId>,
        custom_ime_composing_token: u64,
        custom_ime_preview: String,
        custom_ime_dismissed: Option<NodeId>,
        slot: CustomImeSlot<usize>,
        events: Vec<(NodeId, &'static str, String)>,
    }

    impl Harness {
        fn preview(&mut self, surface_id: usize, token: u64, node_id: NodeId, text: &str) {
            if !self.slot.is_token_active(surface_id, token, node_id)
                || is_dismissed_suppressed(self.is_desktop, self.custom_ime_dismissed, node_id)
            {
                return;
            }
            if let Some(active) = apply_preview(
                self.native_composing,
                &mut self.composing,
                &mut self.custom_ime_composing,
                &mut self.custom_ime_composing_token,
                &mut self.custom_ime_preview,
                token,
                node_id,
                text,
            ) {
                self.events.push((
                    node_id,
                    if active { "comp-on" } else { "comp-off" },
                    text.to_owned(),
                ));
            }
        }

        fn insert(&mut self, surface_id: usize, token: u64, node_id: NodeId, text: &str) {
            if !self.slot.is_token_active(surface_id, token, node_id)
                || is_dismissed_suppressed(self.is_desktop, self.custom_ime_dismissed, node_id)
            {
                return;
            }
            self.custom_ime_preview.clear();
            if !text.is_empty() {
                self.events.push((node_id, "text", text.to_owned()));
            }
            if let Some(ended) = end_composition(
                self.native_composing,
                &mut self.composing,
                &mut self.custom_ime_composing,
                &mut self.custom_ime_composing_token,
                &mut self.custom_ime_preview,
                Some(node_id),
            ) {
                self.events.push((ended, "comp-off", String::new()));
            }
        }

        fn finish_preview(&mut self, surface_id: usize, token: u64, node_id: NodeId, text: &str) {
            if !self.slot.is_token_active(surface_id, token, node_id)
                || is_dismissed_suppressed(self.is_desktop, self.custom_ime_dismissed, node_id)
            {
                return;
            }
            self.custom_ime_preview.clear();
            if !text.is_empty() && self.focused == Some(node_id) {
                self.events.push((node_id, "text", text.to_owned()));
            }
            if let Some(ended) = end_composition(
                self.native_composing,
                &mut self.composing,
                &mut self.custom_ime_composing,
                &mut self.custom_ime_composing_token,
                &mut self.custom_ime_preview,
                Some(node_id),
            ) {
                self.events.push((ended, "comp-off", String::new()));
            }
        }

        fn dismiss_keyboard(&mut self, surface_id: usize) -> bool {
            let Some(node_id) = self.focused else {
                return false;
            };
            if let Some(ended) = end_composition(
                self.native_composing,
                &mut self.composing,
                &mut self.custom_ime_composing,
                &mut self.custom_ime_composing_token,
                &mut self.custom_ime_preview,
                None,
            ) {
                self.events.push((ended, "comp-off", String::new()));
            }
            self.custom_ime_dismissed = Some(node_id);
            self.slot.detach(surface_id)
        }

        fn sync(&mut self, surface_id: usize) -> CustomImeWireAction {
            sync_dismissed(&mut self.custom_ime_dismissed, self.focused);
            let Some(node_id) = self.focused else {
                self.slot.detach(surface_id);
                return CustomImeWireAction::None;
            };
            if is_dismissed_suppressed(self.is_desktop, self.custom_ime_dismissed, node_id) {
                if let Some(ended) = end_composition(
                    self.native_composing,
                    &mut self.composing,
                    &mut self.custom_ime_composing,
                    &mut self.custom_ime_composing_token,
                    &mut self.custom_ime_preview,
                    None,
                ) {
                    self.events.push((ended, "comp-off", String::new()));
                }
                self.slot.detach(surface_id);
                return CustomImeWireAction::None;
            }
            self.slot
                .attach(
                    surface_id,
                    node_id,
                    7,
                    !self.is_desktop,
                    [10, 20, 1, 1],
                    surface_id,
                    |_| true,
                )
                .0
        }
    }

    #[test]
    fn insert_empty_and_non_empty_end_composition_and_deduplicate_preview() {
        let mut h = Harness {
            focused: Some(42),
            ..Default::default()
        };
        let CustomImeWireAction::Attach(att) = h.sync(1) else {
            panic!("expected attach");
        };
        // Empty preview while idle is ignored; identical duplicate preview is suppressed.
        h.preview(1, att.token, 42, "");
        h.preview(1, att.token, 42, "ni");
        h.preview(1, att.token, 42, "ni");
        assert!(h.composing);
        assert_eq!(h.custom_ime_composing, Some(42));
        assert_eq!(h.custom_ime_composing_token, att.token);

        // Non-empty insert commits and immediately ends composition.
        h.insert(1, att.token, 42, "你");
        assert!(!h.composing);
        assert_eq!(h.custom_ime_composing, None);
        assert_eq!(h.custom_ime_composing_token, 0);
        // Subsequent empty finish-preview does NOT double-commit.
        h.finish_preview(1, att.token, 42, "");
        assert_eq!(
            h.events,
            vec![
                (42, "comp-on", "ni".into()),
                (42, "text", "你".into()),
                (42, "comp-off", String::new()),
            ]
        );

        // Empty insert("") after preview ends composition without emitting TextInput,
        // and a following empty finish-preview does not resurrect old preview text.
        h.events.clear();
        h.preview(1, att.token, 42, "ni");
        h.insert(1, att.token, 42, "");
        h.finish_preview(1, att.token, 42, "");
        assert!(!h.composing);
        assert!(h.custom_ime_preview.is_empty());
        assert_eq!(
            h.events,
            vec![
                (42, "comp-on", "ni".into()),
                (42, "comp-off", String::new()),
            ]
        );
    }

    #[test]
    fn finish_preview_without_insert_commits_authoritative_text_then_ends_composition() {
        let mut h = Harness {
            focused: Some(42),
            ..Default::default()
        };
        let CustomImeWireAction::Attach(att) = h.sync(1) else {
            panic!("expected attach");
        };
        h.preview(1, att.token, 42, "nihao");
        h.finish_preview(1, att.token, 42, "nihao");
        assert!(!h.composing);
        assert_eq!(h.custom_ime_composing, None);
        assert!(h.custom_ime_preview.is_empty());
        assert_eq!(
            h.events,
            vec![
                (42, "comp-on", "nihao".into()),
                (42, "text", "nihao".into()),
                (42, "comp-off", String::new()),
            ]
        );
    }

    #[test]
    fn dismiss_keyboard_blocks_stale_queued_token_events_and_suppresses_reattach() {
        let mut h = Harness {
            is_desktop: false,
            focused: Some(42),
            ..Default::default()
        };
        let CustomImeWireAction::Attach(att) = h.sync(1) else {
            panic!("expected attach");
        };
        h.preview(1, att.token, 42, "ni");
        assert!(h.dismiss_keyboard(1));
        assert!(!h.composing);
        assert_eq!(h.custom_ime_dismissed, Some(42));
        assert!(!h.slot.is_attached(1, 42));

        // Stale queued callbacks carrying the detached token must NOT restart composition or commit.
        h.preview(1, att.token, 42, "nihao");
        h.finish_preview(1, att.token, 42, "nihao");
        h.insert(1, att.token, 42, "你");
        assert!(!h.composing);
        assert_eq!(
            h.events,
            vec![
                (42, "comp-on", "ni".into()),
                (42, "comp-off", String::new()),
            ]
        );

        // Subsequent mount batches during Scroll onDrag must NOT re-attach.
        assert_eq!(h.sync(1), CustomImeWireAction::None);
        assert!(!h.slot.is_attached(1, 42));

        // Explicit refocus clears suppression and allocates a fresh token.
        h.custom_ime_dismissed = None;
        let CustomImeWireAction::Attach(att2) = h.sync(1) else {
            panic!("expected fresh attach");
        };
        assert_ne!(att2.token, att.token);
        assert!(h.slot.is_token_active(1, att2.token, 42));
        assert!(!h.slot.is_token_active(1, att.token, 42));
    }

    #[test]
    fn cross_surface_colliding_node_ids_get_distinct_tokens_and_isolated_routing() {
        let mut slot: CustomImeSlot<usize> = CustomImeSlot::default();
        slot.claim_surface(1, 1);
        let (CustomImeWireAction::Attach(a), displaced_a) =
            slot.attach(1, 42, 7, true, [0, 0, 1, 1], 1, |_| true)
        else {
            panic!("expected attach for surface 1");
        };
        assert!(displaced_a.is_none());
        assert_eq!(slot.route_for_token(a.token), Some(&1));
        assert_eq!(slot.active_route_for_token(a.token), Some(&1));

        // Unrelated surface 2 detaching must NOT disturb surface 1's attachment or ownership.
        assert!(!slot.detach(2));
        assert!(slot.is_token_active(1, a.token, 42));

        // Rect change on same surface/node keeps the exact same token and displaces nobody.
        let (CustomImeWireAction::Cursor(a_moved), displaced_cursor) =
            slot.attach(1, 42, 7, true, [50, 80, 1, 1], 1, |_| true)
        else {
            panic!("expected cursor update");
        };
        assert!(displaced_cursor.is_none());
        assert_eq!(a_moved.token, a.token);
        assert_eq!(slot.show_token(1, 42), Some(a.token));

        // Surface 2 running an unrelated MountBatch without claiming ownership MUST NOT steal
        // Surface 1's custom IME slot while Surface 1 is still eligible!
        let (action_no_steal, displaced_no_steal) =
            slot.attach(2, 42, 7, true, [50, 80, 1, 1], 2, |_| true);
        assert_eq!(action_no_steal, CustomImeWireAction::None);
        assert!(displaced_no_steal.is_none());
        assert!(slot.is_token_active(1, a.token, 42));

        // Surface 2 synchronously claims focus ownership -> immediately displaces Surface 1's
        // active attachment even BEFORE Surface 2 attaches its own custom view (e.g. tapping a
        // button or native Input on Surface 2)!
        assert_eq!(slot.claim_surface(2, 2), Some((a_moved, 1)));
        assert!(!slot.is_token_active(1, a.token, 42));
        assert_eq!(slot.active_route_for_token(a.token), None);
        assert!(slot.can_own_main_window_focus(2, |_| true));
        assert!(!slot.can_own_main_window_focus(1, |_| true));
        assert!(slot.can_own_main_window_focus(1, |_| false));

        let (CustomImeWireAction::Attach(b), displaced_b) =
            slot.attach(2, 42, 7, true, [50, 80, 1, 1], 2, |_| true)
        else {
            panic!("expected fresh attach for surface 2");
        };
        assert!(displaced_b.is_none());
        assert_ne!(b.token, a.token);
        assert_eq!(slot.route_for_token(a.token), Some(&1));
        assert_eq!(slot.active_route_for_token(a.token), None);
        assert_eq!(slot.route_for_token(b.token), Some(&2));
        assert_eq!(slot.active_route_for_token(b.token), Some(&2));
        assert!(!slot.is_token_active(1, a.token, 42));
        assert!(slot.is_token_active(2, b.token, 42));

        // Displaced Surface 1 running an unrelated MountBatch cannot reclaim IME while Surface 2
        // owns the session — EVEN AFTER Surface 2 calls dismiss_keyboard (`detach(2)`) leaving
        // `active == None`, OR across main-window hide/minimize -> restore where Surface 2's
        // `detach(2)` ran without `release_surface(2)` and Surface 2 remains `attached && visible`!
        assert_eq!(
            slot.attach(1, 42, 7, true, [0, 0, 1, 1], 1, |_| true).0,
            CustomImeWireAction::None
        );
        assert!(slot.detach(2));
        assert!(!slot.is_attached(2, 42));
        assert!(!slot.can_own_main_window_focus(1, |_| true));
        assert!(slot.can_own_main_window_focus(2, |_| true));
        assert_eq!(
            slot.attach(1, 42, 7, true, [0, 0, 1, 1], 1, |_| true).0,
            CustomImeWireAction::None,
            "Surface 1 must not hijack empty slot while Surface 2 still owns focus after dismiss_keyboard or main-window hide"
        );
        // Surface 2 cleanly reattaches on restore without Surface 1 stealing ownership.
        let (CustomImeWireAction::Attach(b_restored), _) =
            slot.attach(2, 42, 7, true, [50, 80, 1, 1], 2, |_| true)
        else {
            panic!("expected Surface 2 to reattach cleanly on restore");
        };
        assert!(slot.is_token_active(2, b_restored.token, 42));

        // Once Surface 2 itself hides/detaches/closes (`release_surface(2)` + `detach(2)`),
        // Surface 1 CAN own focus again!
        slot.release_surface(2);
        assert!(slot.detach(2));
        assert!(slot.can_own_main_window_focus(1, |_| true));
        let (CustomImeWireAction::Attach(b2), _) =
            slot.attach(2, 42, 7, true, [50, 80, 1, 1], 2, |_| true)
        else {
            panic!("expected attach b2");
        };

        // Stale attach-failed for surface 1's token must NOT clear surface 2's active token.
        assert!(!slot.clear_if_token_matches(1, a.token, 42));
        assert!(!slot.clear_if_token_matches(2, a.token, 42));
        assert!(slot.is_token_active(2, b2.token, 42));

        // Matching attach-failed clears surface 2's slot, yet route_for_token still maps b2.token to surface 2.
        assert!(slot.clear_if_token_matches(2, b2.token, 42));
        assert!(!slot.is_attached(2, 42));
        assert_eq!(slot.route_for_token(b2.token), Some(&2));
        assert_eq!(slot.active_route_for_token(b2.token), None);

        // Same-node reattach on the SAME surface with changed show_keyboard allocates a fresh
        // Attach token without reporting cross-surface displacement.
        slot.claim_surface(1, 1);
        let (CustomImeWireAction::Attach(c1), d1) =
            slot.attach(1, 42, 7, true, [0, 0, 1, 1], 1, |_| true)
        else {
            panic!("expected attach c1");
        };
        assert!(d1.is_none());
        let (CustomImeWireAction::Attach(c2), d2) =
            slot.attach(1, 42, 7, false, [0, 0, 1, 1], 1, |_| true)
        else {
            panic!("expected re-attach c2 on show_keyboard change");
        };
        assert!(d2.is_none());
        assert_ne!(c1.token, c2.token);
        assert!(!slot.is_token_active(1, c1.token, 42));
        assert!(slot.is_token_active(1, c2.token, 42));
    }

    #[test]
    fn chunked_delete_preserves_fifo_order_and_bounds_stagnant_and_hard_max_requests() {
        // 1. deleteRight(4097) on a non-rendering counter listener delivers all 4,097 keys
        //    in <= 128-key chunks and delivers a subsequent insertText strictly AFTER deletion.
        let mut ctrl: CustomImeDeleteController<&'static str> =
            CustomImeDeleteController::default();
        let initial = 4097_i32.min(CUSTOM_IME_DELETE_CHUNK);
        let mut total_deleted = initial;
        let mut seq = ctrl
            .start_delete(7, 42, true, initial, 4097 - initial, 10)
            .expect("should schedule continuation");
        assert!(ctrl.is_active());
        assert!(ctrl.has_pending_seq(seq));
        assert_eq!(ctrl.active_node_id(), Some(42));
        // Incoming insertText while chunked delete is active is queued in FIFO order.
        assert_eq!(ctrl.enqueue_if_active_for(7, "insert-after-delete"), None);
        assert_eq!(ctrl.enqueue_if_active_for(7, "finish-after-insert"), None);
        assert!(ctrl.has_queued());
        assert_eq!(ctrl.peek_front(), Some(&"insert-after-delete"));
        // Stale token passed to enqueue_if_active_for must NOT cancel active token 7's delete!
        assert_eq!(ctrl.enqueue_if_active_for(999, "stale"), Some("stale"));
        assert!(ctrl.is_active());
        assert!(ctrl.has_queued());
        // Zero turn budget in prepare_step leaves pending intact for next UI callback!
        assert!(ctrl.prepare_step(seq, 10, 0).is_none());
        assert!(ctrl.has_pending_seq(seq));

        let mut log: Vec<&'static str> = Vec::new();
        while let Some((pending, chunk)) = ctrl.prepare_step(seq, 10, CUSTOM_IME_DELETE_CHUNK) {
            assert_eq!(pending.token, 7);
            assert!(pending.forward);
            assert!(chunk <= CUSTOM_IME_DELETE_CHUNK);
            total_deleted += chunk;
            match ctrl.finish_step(seq, chunk, false) {
                Some(next) => seq = next,
                None => break,
            }
        }
        assert_eq!(total_deleted, 4097);
        assert!(!ctrl.is_active());
        // Events arriving while queue is waiting for deferred drain remain queued in FIFO order!
        assert_eq!(ctrl.enqueue_if_active_for(7, "late-while-draining"), None);
        // mark_drain_scheduled deduplicates until begin_drain resets it.
        assert!(ctrl.mark_drain_scheduled());
        assert!(!ctrl.mark_drain_scheduled());
        ctrl.begin_drain();
        assert!(ctrl.mark_drain_scheduled());
        while let Some(ev) = ctrl.pop_front() {
            log.push(ev);
        }
        assert_eq!(
            log,
            vec![
                "insert-after-delete",
                "finish-after-insert",
                "late-while-draining"
            ]
        );

        // 2. deleteLeft(i32::MAX) without subtree content progress stops cleanly at STAGNANT_LIMIT.
        let initial_huge = CUSTOM_IME_DELETE_CHUNK;
        let mut huge_deleted = initial_huge;
        let mut seq = ctrl
            .start_delete(8, 42, false, initial_huge, i32::MAX - initial_huge, 10)
            .expect("should schedule huge delete");
        assert_eq!(ctrl.enqueue_if_active_for(8, "trailing-insert"), None);
        let mut steps = 0;
        while let Some((_, chunk)) = ctrl.prepare_step(seq, 10, CUSTOM_IME_DELETE_CHUNK) {
            assert!(chunk <= CUSTOM_IME_DELETE_CHUNK);
            huge_deleted += chunk;
            steps += 1;
            match ctrl.finish_step(seq, chunk, false) {
                Some(next) => seq = next,
                None => break,
            }
        }
        assert_eq!(huge_deleted, CUSTOM_IME_DELETE_STAGNANT_LIMIT);
        assert!(steps < 100);
        assert!(!ctrl.is_active());
        assert_eq!(ctrl.pop_front(), Some("trailing-insert"));

        // 3. When subtree content_rev advances, deletes exceed STAGNANT_LIMIT up to HARD_MAX
        //    (even an infinite i32::MAX request against a mutating subtree terminates at HARD_MAX!).
        let init = CUSTOM_IME_DELETE_CHUNK;
        let mut deleted_with_progress = init;
        let mut content_rev = 100u64;
        let mut seq = ctrl
            .start_delete(9, 42, false, init, i32::MAX - init, content_rev)
            .expect("should schedule");
        while let Some((_, chunk)) = ctrl.prepare_step(seq, content_rev, CUSTOM_IME_DELETE_CHUNK) {
            deleted_with_progress += chunk;
            content_rev = content_rev.wrapping_add(1);
            match ctrl.finish_step(seq, chunk, false) {
                Some(next) => seq = next,
                None => break,
            }
        }
        assert_eq!(deleted_with_progress, CUSTOM_IME_DELETE_HARD_MAX);
        assert!(!ctrl.is_active());

        // 4. Exhausted turn budget queues incoming deletes for token without exceeding 128/turn,
        //    and cancel_for_token drops both pending delete & queued events.
        ctrl.enqueue_for_token(10, "queued-delete-when-budget-0");
        assert_eq!(
            ctrl.enqueue_if_active_for(10, "insert-after-queued-delete"),
            None
        );
        ctrl.cancel_for_token(99);
        assert!(ctrl.has_queued());
        ctrl.cancel_for_token(10);
        assert!(!ctrl.has_queued());

        let seq10 = ctrl
            .start_delete(10, 42, false, 128, 1000, 1)
            .expect("should schedule");
        assert_eq!(ctrl.enqueue_if_active_for(10, "stale-insert"), None);
        ctrl.cancel_for_token(99);
        assert!(ctrl.is_active());
        ctrl.cancel_for_token(10);
        assert!(!ctrl.is_active());
        assert!(
            ctrl.prepare_step(seq10, 1, CUSTOM_IME_DELETE_CHUNK)
                .is_none()
        );
        assert_eq!(ctrl.pop_front(), None);
    }

    #[test]
    fn native_and_custom_composing_states_never_clobber_or_strand_each_other() {
        let mut composing = false;
        let mut native_composing: Option<NodeId> = None;
        let mut custom_composing: Option<NodeId> = None;
        let mut custom_token: u64 = 0;
        let mut custom_preview = String::new();

        // 1. Custom view 10 starts composing; unrelated native Input 20 calls insert_text/blur/retire.
        assert_eq!(
            apply_preview(
                native_composing,
                &mut composing,
                &mut custom_composing,
                &mut custom_token,
                &mut custom_preview,
                1,
                10,
                "ni",
            ),
            Some(true)
        );
        assert!(composing);
        assert!(!set_native_composing(
            &mut native_composing,
            custom_composing,
            &mut composing,
            20,
            false,
        ));
        assert!(
            composing,
            "unfocused native Input 20 must not clear custom view 10's composing"
        );

        // 2. Native Input 20 focuses (without composing), then custom view 10 ends composition.
        //    `composing` MUST become false (not stranded true because kb.input == Some(20)).
        assert_eq!(
            end_composition(
                native_composing,
                &mut composing,
                &mut custom_composing,
                &mut custom_token,
                &mut custom_preview,
                Some(10),
            ),
            Some(10)
        );
        assert!(!composing);

        // 3. Native Input 20 starts composing; unrelated native Input 21 retires; composing stays true.
        assert!(!set_native_composing(
            &mut native_composing,
            custom_composing,
            &mut composing,
            20,
            true,
        ));
        assert!(composing);
        assert!(!set_native_composing(
            &mut native_composing,
            custom_composing,
            &mut composing,
            21,
            false,
        ));
        assert!(composing);

        // 4. Native Input 20 blurs -> returns true and clears composing.
        assert!(set_native_composing(
            &mut native_composing,
            custom_composing,
            &mut composing,
            20,
            false,
        ));
        assert!(!composing);
        assert_eq!(native_composing, None);
    }

    #[test]
    fn custom_ime_tokens_stay_within_53_bit_js_safe_integers() {
        assert_eq!(decode_js_token(0.0), None);
        assert_eq!(decode_js_token(-1.0), None);
        assert_eq!(decode_js_token(1.5), None);
        assert_eq!(decode_js_token(f64::NAN), None);
        assert_eq!(decode_js_token(f64::INFINITY), None);
        assert_eq!(decode_js_token(1.0), Some(1));
        let above_u32 = (1u64 << 32) + 7;
        assert_eq!(decode_js_token(above_u32 as f64), Some(above_u32));
        assert_eq!(
            decode_js_token(CUSTOM_IME_MAX_TOKEN as f64),
            Some(CUSTOM_IME_MAX_TOKEN)
        );
        assert_eq!(decode_js_token((CUSTOM_IME_MAX_TOKEN + 1) as f64), None);

        let mut slot = CustomImeSlot::<usize> {
            next_token: u64::from(u32::MAX),
            ..Default::default()
        };
        let (action, _) = slot.attach(1, 10, 100, false, [0, 0, 1, 1], 1, |_| true);
        let CustomImeWireAction::Attach(att) = action else {
            panic!("expected attach");
        };
        assert_eq!(att.token, u64::from(u32::MAX) + 1);
        assert!(slot.is_token_active(1, att.token, 10));

        slot.next_token = CUSTOM_IME_MAX_TOKEN;
        let (wrapped, _) = slot.attach(1, 11, 100, false, [0, 0, 1, 1], 1, |_| true);
        let CustomImeWireAction::Attach(att2) = wrapped else {
            panic!("expected attach");
        };
        assert_eq!(att2.token, 1);
    }
}
