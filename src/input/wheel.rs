//! Surface-wide wheel and touchpad-pinch arbitration built on `nsh_core::input::WheelLatch`,
//! `wheel_listener`, and `wheel_along`.

use nsh_core::{
    NodeId, PanActivation, PinchPhase, Point, Points, WheelDelta,
    input::{
        CrossScroll, CrossStep, ScrollShare, TOUCHPAD_IDLE, WHEEL_LATCH, WheelLatch, WheelStep,
        scroll_target, touchpad_target, wheel_along, wheel_listener,
    },
    keymap::Modifiers,
};

/// Normalized axis action mirroring ArkUI's `UIAxisEventAction`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AxisAction {
    None,
    Begin,
    Update,
    End,
    Cancel,
}

/// Deduplication key for a single native system axis event bubbling across
/// multiple ArkUI nodes in one surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AxisEventKey {
    pub(crate) time_ns: i64,
    pub(crate) source_type: i32,
    pub(crate) tool_type: i32,
    pub(crate) action: i32,
    pub(crate) vx_bits: u64,
    pub(crate) vy_bits: u64,
    pub(crate) pinch_bits: u64,
}

/// Snapshot of a single view in the innermost-first hit chain under the pointer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct AxisNode {
    pub(crate) id: NodeId,
    pub(crate) listens_wheel: bool,
    pub(crate) listens_pinch: bool,
    pub(crate) pan_activation: Option<PanActivation>,
    pub(crate) is_native_scroll: bool,
    pub(crate) native_scroll_scrolling: bool,
    pub(crate) native_scroll_zoomable: bool,
}

/// Inputs extracted from a single ArkUI `OnAxis` callback.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AxisInput {
    pub(crate) key: AxisEventKey,
    pub(crate) time_ms: f64,
    pub(crate) at: Point<Points>,
    pub(crate) action: AxisAction,
    pub(crate) is_mouse: bool,
    pub(crate) vx: f64,
    pub(crate) vy: f64,
    pub(crate) pinch_scale: Option<f32>,
    pub(crate) modifiers: Modifiers,
    pub(crate) scale: f32,
}

/// Event to dispatch for an arbitrated axis input.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum AxisDispatch {
    Wheel {
        target: NodeId,
        delta: WheelDelta,
    },
    Pinch {
        target: NodeId,
        delta: f32,
        phase: PinchPhase,
    },
}

/// Arbitration result for an ArkUI `OnAxis` callback.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct AxisOutcome {
    pub(crate) dispatch: Option<AxisDispatch>,
    /// Value to pass to `OH_ArkUI_AxisEvent_SetPropagation(propagate)`.
    /// Always explicitly applied because HarmonyOS defaults propagation to `false`.
    pub(crate) propagate: bool,
}

#[derive(Debug, Clone, Copy)]
struct NativeScrollLatch {
    horizontal: bool,
    last_ms: f64,
    in_gesture: bool,
}

/// Per-surface router that decides a unique wheel/pinch target and propagation
/// flag once per system axis event.
#[derive(Debug)]
pub(crate) struct AxisRouter {
    last_event: Option<(AxisEventKey, bool)>,
    wheel_latch: WheelLatch<NodeId>,
    pinch_latch: WheelLatch<NodeId>,
    active_pinch: Option<NodeId>,
    pinch_scale: f32,
    last_touchpad_wheel_ms: Option<f64>,
    native_scroll: Option<NativeScrollLatch>,
    wheel_scroll_latch: Option<(NodeId, bool, f64)>,
    touchpad_cross: Option<(NodeId, CrossScroll<NodeId>)>,
    last_cross_ms: Option<f64>,
}

/// Phase transitions and movement deltas produced by a touchpad `CrossScroll` step.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CrossRoute {
    pub(crate) started: Option<NodeId>,
    pub(crate) ended: Option<NodeId>,
    pub(crate) primary: NodeId,
    pub(crate) step: CrossStep<NodeId>,
}

impl Default for AxisRouter {
    fn default() -> Self {
        Self {
            last_event: None,
            wheel_latch: WheelLatch::default(),
            pinch_latch: WheelLatch::default(),
            active_pinch: None,
            pinch_scale: 1.0,
            last_touchpad_wheel_ms: None,
            native_scroll: None,
            wheel_scroll_latch: None,
            touchpad_cross: None,
            last_cross_ms: None,
        }
    }
}

impl AxisRouter {
    /// Resets active scroll/pinch latches (e.g. on a fresh touch down or surface reset).
    pub(crate) fn clear(&mut self) {
        self.wheel_latch.clear();
        self.pinch_latch.clear();
        self.active_pinch = None;
        self.pinch_scale = 1.0;
        self.last_touchpad_wheel_ms = None;
        self.native_scroll = None;
        self.wheel_scroll_latch = None;
        self.touchpad_cross = None;
        self.last_cross_ms = None;
        self.last_event = None;
    }

    /// Cancels any active wheel/touchpad/pinch state (e.g. when a modal alert opens),
    /// returning the active touchpad pinch target (if a `PinchPhase::End` should be
    /// emitted) and any active touchpad cross-scroll participants that must receive
    /// `wheel_drag_end()`.
    pub(crate) fn cancel_active(&mut self) -> (Option<NodeId>, Vec<NodeId>) {
        let pinch = self.active_pinch.take();
        let cross = self.finish_touchpad_cross();
        self.clear();
        (pinch, cross)
    }

    /// Ends any active `touchpad_cross` session and returns its participating
    /// scroller IDs (primary + optional joined cross-axis scroller) so callers
    /// can publish `ScrollDragEnd` / `ScrollEnd`.
    pub(crate) fn finish_touchpad_cross(&mut self) -> Vec<NodeId> {
        self.last_cross_ms = None;
        let Some((primary, cross)) = self.touchpad_cross.take() else {
            return Vec::new();
        };
        let mut ended = vec![primary];
        if let Some(&joined) = cross.joined()
            && joined != primary
        {
            ended.push(joined);
        }
        ended
    }

    /// Resets `touchpad_cross` on gesture boundaries (`Begin`, `End`, `Cancel`)
    /// or after `TOUCHPAD_IDLE` ms of inactivity — called *before* filtering zero
    /// `(vx, vy)` deltas so a new gesture never scrolls the previous view.
    pub(crate) fn reset_touchpad_cross_if_needed(
        &mut self,
        action: AxisAction,
        time_ms: f64,
    ) -> Vec<NodeId> {
        let reset = matches!(
            action,
            AxisAction::Begin | AxisAction::End | AxisAction::Cancel
        ) || self
            .last_cross_ms
            .is_some_and(|last| time_ms - last > TOUCHPAD_IDLE);
        if reset {
            self.finish_touchpad_cross()
        } else {
            Vec::new()
        }
    }

    /// Cleans up latches referencing a deleted node (`MountItem::Delete`, #8497),
    /// returning any surviving touchpad cross-scroll participants whose drag phase
    /// must now end.
    pub(crate) fn removed(&mut self, id: NodeId) -> Vec<NodeId> {
        self.wheel_latch.removed(|&v| v == id);
        self.pinch_latch.removed(|&v| v == id);
        if self.active_pinch == Some(id) {
            self.active_pinch = None;
        }
        if self.wheel_scroll_latch.is_some_and(|(lid, ..)| lid == id) {
            self.wheel_scroll_latch = None;
        }
        let mut ended = Vec::new();
        if let Some((tid, cross)) = self.touchpad_cross.as_mut() {
            if *tid == id {
                ended = self.finish_touchpad_cross();
                ended.retain(|&v| v != id);
            } else {
                cross.leave(|&v| v == id);
            }
        }
        ended
    }

    /// Resolves and latches the `Scroller` target for a discrete mouse wheel notch
    /// after JS `onWheel` listeners did not consume the event.
    pub(crate) fn resolve_mouse_scroll(
        &mut self,
        time_ms: f64,
        delta: Point<Points>,
        scrollers: Vec<NodeId>,
        axis: impl Fn(&NodeId) -> Option<bool>,
        takes: impl Fn(&NodeId) -> bool,
        is_alive: impl Fn(NodeId) -> bool,
    ) -> Option<NodeId> {
        let horizontal = delta.x.0.abs() > delta.y.0.abs();
        let latched = self
            .wheel_scroll_latch
            .filter(|&(id, h, last)| {
                h == horizontal && (0.0..=WHEEL_LATCH).contains(&(time_ms - last)) && is_alive(id)
            })
            .map(|(id, ..)| id);
        let target = latched.or_else(|| scroll_target(scrollers, delta.x, delta.y, axis, takes));
        if let Some(id) = target {
            self.wheel_scroll_latch = Some((id, horizontal, time_ms));
        } else {
            self.wheel_scroll_latch = None;
        }
        target
    }

    /// Routes a 2-finger touchpad scroll delta across perpendicular nested `Scroller`s
    /// using `nsh_core::input::touchpad_target` + `CrossScroll` (#7881).
    /// Returns `Some(CrossRoute)` when a cross-axis split is active; returns `None`
    /// when a single scroller alone should keep native ArkUI touchpad handling.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn route_touchpad_cross(
        &mut self,
        action: AxisAction,
        time_ms: f64,
        delta: Point<Points>,
        scrollers: Vec<NodeId>,
        axis: impl Fn(&NodeId) -> Option<bool> + Copy,
        takes: impl Fn(&NodeId, Point<Points>) -> bool + Copy,
        share: impl Fn(&NodeId) -> ScrollShare + Copy,
        is_alive: impl Fn(NodeId) -> bool,
    ) -> Option<CrossRoute> {
        if matches!(action, AxisAction::End | AxisAction::Cancel) {
            self.touchpad_cross = None;
            self.last_cross_ms = None;
            return None;
        }
        if matches!(action, AxisAction::Begin)
            || self
                .last_cross_ms
                .is_some_and(|last| time_ms - last > TOUCHPAD_IDLE)
            || self
                .touchpad_cross
                .as_ref()
                .is_some_and(|(id, _)| !is_alive(*id))
        {
            self.touchpad_cross = None;
            self.last_cross_ms = None;
        }
        let mut started = None;
        if self.touchpad_cross.is_none() {
            // Only engage software CrossScroll splitting when perpendicular scrollers
            // exist under the pointer; a single-axis scroller keeps native ArkUI inertia.
            let has_horizontal = scrollers.iter().any(|id| axis(id) == Some(true));
            let has_vertical = scrollers.iter().any(|id| axis(id) == Some(false));
            if !(has_horizontal && has_vertical) {
                return None;
            }
            let primary_pick = scroll_target(scrollers.clone(), delta.x, delta.y, axis, |id| {
                takes(id, delta)
            });
            let (target, cross) =
                touchpad_target(scrollers, primary_pick, delta, axis, takes, share)?;
            started = Some(target);
            self.touchpad_cross = Some((target, cross));
        }
        self.last_cross_ms = Some(time_ms);
        let (target, cross) = self.touchpad_cross.as_mut()?;
        let step = cross.step(delta, takes);
        let prev = *target;
        let ended = if let Some(turned) = step.turned {
            *target = turned;
            if started == Some(prev) {
                started = Some(turned);
                None
            } else {
                started = Some(turned);
                Some(prev)
            }
        } else {
            None
        };
        let primary = *target;
        Some(CrossRoute {
            started,
            ended,
            primary,
            step,
        })
    }

    /// Arbitrates a single ArkUI axis event against the innermost-first `chain`
    /// of hit views. Subsequent deliveries of the exact same `AxisEventKey`
    /// return the cached propagation decision without re-emitting an event.
    pub(crate) fn route(
        &mut self,
        input: AxisInput,
        chain: &[AxisNode],
        is_alive: impl Fn(&NodeId) -> bool,
    ) -> AxisOutcome {
        if let Some((last_key, propagate)) = self.last_event
            && last_key == input.key
        {
            return AxisOutcome {
                dispatch: None,
                propagate,
            };
        }

        let outcome = self.route_fresh(input, chain, is_alive);
        self.last_event = Some((input.key, outcome.propagate));
        outcome
    }

    fn route_fresh(
        &mut self,
        input: AxisInput,
        chain: &[AxisNode],
        is_alive: impl Fn(&NodeId) -> bool,
    ) -> AxisOutcome {
        // 1. Native touchpad pinch gesture.
        if let Some(pinch_scale) = input.pinch_scale {
            let (step, phase, delta) = match input.action {
                AxisAction::Begin => {
                    self.pinch_scale = pinch_scale;
                    (WheelStep::Begin, PinchPhase::Start, 0.0)
                }
                AxisAction::End | AxisAction::Cancel => {
                    let prev = std::mem::replace(&mut self.pinch_scale, 1.0);
                    let delta = if prev > 0.0 {
                        pinch_scale / prev - 1.0
                    } else {
                        0.0
                    };
                    (WheelStep::End, PinchPhase::End, delta)
                }
                _ => {
                    let prev = std::mem::replace(&mut self.pinch_scale, pinch_scale);
                    let delta = if prev > 0.0 {
                        pinch_scale / prev - 1.0
                    } else {
                        0.0
                    };
                    let step = if self.pinch_latch.in_gesture() {
                        WheelStep::Continue
                    } else {
                        WheelStep::Begin
                    };
                    (step, PinchPhase::Move, delta)
                }
            };
            let moved = delta != 0.0;
            let picked = self.pinch_latch.route(step, moved, false, is_alive, || {
                wheel_listener(
                    chain.iter().copied(),
                    |n| n.listens_pinch,
                    |n| n.native_scroll_zoomable,
                )
                .map(|(n, takes)| (n.id, takes))
            });
            return match picked {
                Some((target, takes)) => {
                    self.active_pinch = if phase == PinchPhase::End {
                        None
                    } else {
                        Some(target)
                    };
                    AxisOutcome {
                        dispatch: Some(AxisDispatch::Pinch {
                            target,
                            delta,
                            phase,
                        }),
                        propagate: !takes,
                    }
                }
                None => {
                    if phase == PinchPhase::End {
                        self.active_pinch = None;
                    }
                    AxisOutcome {
                        dispatch: None,
                        propagate: true,
                    }
                }
            };
        }

        // 2. Wheel or Ctrl+wheel.
        let delta_opt = crate::services::desktop::wheel_delta_from_axis(
            input.vx,
            input.vy,
            input.is_mouse,
            input.scale,
            input.modifiers.shift && !input.modifiers.ctrl,
        );
        let moved = delta_opt.is_some();
        let horizontal = delta_opt.is_some_and(|delta| match delta {
            WheelDelta::Lines(p) => p.x.abs() > p.y.abs(),
            WheelDelta::Points(p) => p.x.0.abs() > p.y.0.abs(),
        });

        let step = if input.is_mouse {
            // HarmonyOS wraps mouse wheel notches in Begin/Update/End; map mouse
            // events to `Discrete` so `WheelLatch` holds ownership across ticks.
            WheelStep::Discrete {
                horizontal,
                precise: false,
                time: input.time_ms,
            }
        } else {
            match input.action {
                AxisAction::Begin => {
                    self.last_touchpad_wheel_ms = Some(input.time_ms);
                    WheelStep::Begin
                }
                AxisAction::End | AxisAction::Cancel => {
                    self.last_touchpad_wheel_ms = None;
                    WheelStep::End
                }
                AxisAction::Update | AxisAction::None => {
                    if self.wheel_latch.in_gesture()
                        && self
                            .last_touchpad_wheel_ms
                            .is_some_and(|last| input.time_ms - last > TOUCHPAD_IDLE)
                    {
                        self.wheel_latch.clear();
                    }
                    self.last_touchpad_wheel_ms = Some(input.time_ms);
                    if self.wheel_latch.in_gesture() {
                        WheelStep::Continue
                    } else {
                        WheelStep::Discrete {
                            horizontal,
                            precise: true,
                            time: input.time_ms,
                        }
                    }
                }
            }
        };

        // Discrete mouse wheel notches retarget once the cursor moves >= 10vp
        // from where the current wheel run latched (#8497).
        if !matches!(step, WheelStep::Discrete { precise: true, .. })
            && self.wheel_latch.retarget(step, input.at)
        {
            self.native_scroll = None;
            self.wheel_scroll_latch = None;
        }

        // Check whether a native scroll view already owns this scroll sequence.
        let native_scrolling = self.is_native_scrolling(&input, chain, horizontal);

        // First try `onWheel` listeners (including Ctrl+wheel: upstream gives
        // `onWheel` priority over `onPinch` when a view handles wheel events).
        let wheel_picked = self
            .wheel_latch
            .route(step, moved, native_scrolling, &is_alive, || {
                wheel_listener(
                    chain.iter().copied(),
                    |n| {
                        n.listens_wheel
                            && wheel_along(n.pan_activation, horizontal, input.modifiers.ctrl)
                    },
                    |n| n.is_native_scroll,
                )
                .map(|(n, takes)| (n.id, takes))
            });

        let is_ctrl_mouse_zoom =
            input.is_mouse && input.modifiers.ctrl && input.vy.is_finite() && input.vy != 0.0;

        if let Some((target, takes)) = wheel_picked {
            if !takes {
                self.update_native_scroll_latch(&input, chain, horizontal);
            } else {
                self.native_scroll = None;
            }
            if let Some(delta) = delta_opt {
                return AxisOutcome {
                    dispatch: Some(AxisDispatch::Wheel { target, delta }),
                    propagate: !takes,
                };
            }
            return AxisOutcome {
                dispatch: None,
                propagate: !takes,
            };
        }

        // Fallback: Ctrl+wheel zooms via `onPinch` when no `onWheel` listener took it.
        if is_ctrl_mouse_zoom {
            let zoom_delta =
                crate::services::desktop::ctrl_wheel_pinch_delta((input.vy as f32) / 15.0);
            if zoom_delta != 0.0 {
                let pinch_step = WheelStep::Discrete {
                    horizontal: false,
                    precise: false,
                    time: input.time_ms,
                };
                if let Some((target, takes)) =
                    self.pinch_latch
                        .route(pinch_step, true, false, &is_alive, || {
                            wheel_listener(
                                chain.iter().copied(),
                                |n| n.listens_pinch,
                                |n| n.native_scroll_zoomable,
                            )
                            .map(|(n, takes)| (n.id, takes))
                        })
                {
                    return AxisOutcome {
                        dispatch: Some(AxisDispatch::Pinch {
                            target,
                            delta: zoom_delta,
                            phase: PinchPhase::Move,
                        }),
                        propagate: !takes,
                    };
                }
            }
        }

        self.update_native_scroll_latch(&input, chain, horizontal);
        AxisOutcome {
            dispatch: None,
            propagate: true,
        }
    }

    fn is_native_scrolling(
        &mut self,
        input: &AxisInput,
        chain: &[AxisNode],
        horizontal: bool,
    ) -> bool {
        if chain.iter().any(|n| n.native_scroll_scrolling) {
            return true;
        }
        let Some(latch) = self.native_scroll else {
            return false;
        };
        if input.is_mouse {
            if latch.horizontal == horizontal && input.time_ms - latch.last_ms <= WHEEL_LATCH {
                return true;
            }
            self.native_scroll = None;
            false
        } else {
            if latch.in_gesture && input.time_ms - latch.last_ms <= TOUCHPAD_IDLE {
                return true;
            }
            if !latch.in_gesture && input.time_ms - latch.last_ms <= WHEEL_LATCH {
                return true;
            }
            self.native_scroll = None;
            false
        }
    }

    fn update_native_scroll_latch(
        &mut self,
        input: &AxisInput,
        chain: &[AxisNode],
        horizontal: bool,
    ) {
        if !input.is_mouse && matches!(input.action, AxisAction::End | AxisAction::Cancel) {
            self.native_scroll = None;
            return;
        }
        if chain.iter().any(|n| n.is_native_scroll) {
            self.native_scroll = Some(NativeScrollLatch {
                horizontal,
                last_ms: input.time_ms,
                in_gesture: !input.is_mouse
                    && matches!(input.action, AxisAction::Begin | AxisAction::Update),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use nsh_core::Points;

    use super::*;

    fn key(t: i64, vx: f64, vy: f64) -> AxisEventKey {
        AxisEventKey {
            time_ns: t,
            source_type: 1,
            tool_type: 1,
            action: 2,
            vx_bits: vx.to_bits(),
            vy_bits: vy.to_bits(),
            pinch_bits: 0,
        }
    }

    fn node(id: NodeId) -> AxisNode {
        AxisNode {
            id,
            listens_wheel: false,
            listens_pinch: false,
            pan_activation: None,
            is_native_scroll: false,
            native_scroll_scrolling: false,
            native_scroll_zoomable: false,
        }
    }

    #[test]
    fn horizontal_timeline_inside_vertical_scroll_only_takes_horizontal_wheels() {
        let mut router = AxisRouter::default();
        let mut timeline = node(10);
        timeline.listens_wheel = true;
        timeline.pan_activation = Some(PanActivation::horizontal(Points(6.0), Points(8.0)));
        let mut page = node(2);
        page.is_native_scroll = true;
        let chain = [timeline, page];

        // Vertical wheel passes through to parent scroll (`propagate == true`, no Wheel dispatched).
        let vert = router.route(
            AxisInput {
                key: key(1, 0.0, 30.0),
                time_ms: 10.0,
                at: Point::default(),
                action: AxisAction::Update,
                is_mouse: true,
                vx: 0.0,
                vy: 30.0,
                pinch_scale: None,
                modifiers: Modifiers::default(),
                scale: 2.0,
            },
            &chain,
            |_| true,
        );
        assert_eq!(vert.dispatch, None);
        assert!(vert.propagate);

        // Horizontal wheel (later notch) is taken by the timeline (`propagate == false`).
        let horiz = router.route(
            AxisInput {
                key: key(2, 30.0, 0.0),
                time_ms: 300.0,
                at: Point::default(),
                action: AxisAction::Update,
                is_mouse: true,
                vx: 30.0,
                vy: 0.0,
                pinch_scale: None,
                modifiers: Modifiers::default(),
                scale: 2.0,
            },
            &chain,
            |_| true,
        );
        assert!(matches!(
            horiz.dispatch,
            Some(AxisDispatch::Wheel { target: 10, .. })
        ));
        assert!(!horiz.propagate);
    }

    #[test]
    fn ctrl_wheel_prefers_wheel_listener_and_falls_back_to_pinch() {
        let ctrl = Modifiers {
            ctrl: true,
            ..Modifiers::default()
        };
        let mut router = AxisRouter::default();

        // Both onWheel and onPinch present: onWheel gets Ctrl+wheel first.
        let mut both = node(5);
        both.listens_wheel = true;
        both.listens_pinch = true;
        let res = router.route(
            AxisInput {
                key: key(1, 0.0, -15.0),
                time_ms: 10.0,
                at: Point::default(),
                action: AxisAction::Update,
                is_mouse: true,
                vx: 0.0,
                vy: -15.0,
                pinch_scale: None,
                modifiers: ctrl,
                scale: 2.0,
            },
            &[both],
            |_| true,
        );
        assert!(matches!(
            res.dispatch,
            Some(AxisDispatch::Wheel { target: 5, .. })
        ));
        assert!(!res.propagate);

        // Only onPinch present: Ctrl+wheel synthesizes Pinch zoom.
        let mut pinch_only = node(6);
        pinch_only.listens_pinch = true;
        let res2 = router.route(
            AxisInput {
                key: key(2, 0.0, -15.0),
                time_ms: 400.0,
                at: Point::default(),
                action: AxisAction::Update,
                is_mouse: true,
                vx: 0.0,
                vy: -15.0,
                pinch_scale: None,
                modifiers: ctrl,
                scale: 2.0,
            },
            &[pinch_only],
            |_| true,
        );
        assert!(matches!(
            res2.dispatch,
            Some(AxisDispatch::Pinch {
                target: 6,
                phase: PinchPhase::Move,
                delta,
            }) if delta > 0.0
        ));
        assert!(!res2.propagate);
    }

    #[test]
    fn touchpad_gesture_stays_latched_when_crossing_sibling_and_releases_when_destroyed() {
        let mut router = AxisRouter::default();
        let mut a = node(10);
        a.listens_wheel = true;
        let mut b = node(20);
        b.listens_wheel = true;

        // Begin on A.
        let start = router.route(
            AxisInput {
                key: key(1, 10.0, 0.0),
                time_ms: 10.0,
                at: Point::default(),
                action: AxisAction::Begin,
                is_mouse: false,
                vx: 10.0,
                vy: 0.0,
                pinch_scale: None,
                modifiers: Modifiers::default(),
                scale: 2.0,
            },
            &[a],
            |_| true,
        );
        assert!(matches!(
            start.dispatch,
            Some(AxisDispatch::Wheel { target: 10, .. })
        ));
        assert!(!start.propagate);

        // Pointer drifts onto B mid-gesture: A still owns the gesture.
        let mid = router.route(
            AxisInput {
                key: key(2, 12.0, 0.0),
                time_ms: 26.0,
                at: Point::default(),
                action: AxisAction::Update,
                is_mouse: false,
                vx: 12.0,
                vy: 0.0,
                pinch_scale: None,
                modifiers: Modifiers::default(),
                scale: 2.0,
            },
            &[b],
            |_| true,
        );
        assert!(matches!(
            mid.dispatch,
            Some(AxisDispatch::Wheel { target: 10, .. })
        ));
        assert!(!mid.propagate);

        // Same system event bubbling to an ancestor is deduplicated without re-dispatch.
        let dup = router.route(
            AxisInput {
                key: key(2, 12.0, 0.0),
                time_ms: 26.0,
                at: Point::default(),
                action: AxisAction::Update,
                is_mouse: false,
                vx: 12.0,
                vy: 0.0,
                pinch_scale: None,
                modifiers: Modifiers::default(),
                scale: 2.0,
            },
            &[b],
            |_| true,
        );
        assert_eq!(dup.dispatch, None);
        assert!(!dup.propagate);

        // A is destroyed: gesture releases cleanly, never emits to dead A, and
        // the next listener under the pointer observes the rest of the gesture
        // (`propagate == true`, latched across non-listeners per nsh-core #8484).
        let after_destroy = router.route(
            AxisInput {
                key: key(3, 12.0, 0.0),
                time_ms: 42.0,
                at: Point::default(),
                action: AxisAction::Update,
                is_mouse: false,
                vx: 12.0,
                vy: 0.0,
                pinch_scale: None,
                modifiers: Modifiers::default(),
                scale: 2.0,
            },
            &[b],
            |&id| id != 10,
        );
        assert!(matches!(
            after_destroy.dispatch,
            Some(AxisDispatch::Wheel { target: 20, .. })
        ));
        assert!(after_destroy.propagate);

        // Moving onto a non-listener keeps observing on B while B is alive.
        let non_listener = node(30);
        let kept_observer = router.route(
            AxisInput {
                key: key(4, 12.0, 0.0),
                time_ms: 58.0,
                at: Point::default(),
                action: AxisAction::Update,
                is_mouse: false,
                vx: 12.0,
                vy: 0.0,
                pinch_scale: None,
                modifiers: Modifiers::default(),
                scale: 2.0,
            },
            &[non_listener],
            |&id| id != 10,
        );
        assert!(matches!(
            kept_observer.dispatch,
            Some(AxisDispatch::Wheel { target: 20, .. })
        ));
        assert!(kept_observer.propagate);

        // Once B is also gone, over a non-listener nothing is dispatched and propagation stays true.
        let after_empty = router.route(
            AxisInput {
                key: key(5, 12.0, 0.0),
                time_ms: 74.0,
                at: Point::default(),
                action: AxisAction::Update,
                is_mouse: false,
                vx: 12.0,
                vy: 0.0,
                pinch_scale: None,
                modifiers: Modifiers::default(),
                scale: 2.0,
            },
            &[non_listener],
            |&id| id != 10 && id != 20,
        );
        assert_eq!(after_empty.dispatch, None);
        assert!(after_empty.propagate);
    }

    #[test]
    fn active_native_scroll_prevents_inner_wheel_listener_from_hijacking() {
        let mut router = AxisRouter::default();
        let mut scroll = node(2);
        scroll.is_native_scroll = true;
        scroll.native_scroll_scrolling = true;
        let mut canvas = node(9);
        canvas.listens_wheel = true;

        let res = router.route(
            AxisInput {
                key: key(1, 0.0, 30.0),
                time_ms: 10.0,
                at: Point::default(),
                action: AxisAction::Update,
                is_mouse: true,
                vx: 0.0,
                vy: 30.0,
                pinch_scale: None,
                modifiers: Modifiers::default(),
                scale: 2.0,
            },
            &[canvas, scroll],
            |_| true,
        );
        // Canvas only observes; propagation stays true so Scroll keeps scrolling.
        assert!(matches!(
            res.dispatch,
            Some(AxisDispatch::Wheel { target: 9, .. })
        ));
        assert!(res.propagate);
    }

    #[test]
    fn discrete_wheel_retargets_after_pointer_moves_past_slop() {
        let mut router = AxisRouter::default();
        let mut a = node(10);
        a.listens_wheel = true;
        let mut b = node(20);
        b.listens_wheel = true;

        // First notch latches onto A at (10, 10).
        let first = router.route(
            AxisInput {
                key: key(1, 0.0, 15.0),
                time_ms: 10.0,
                at: Point::new(Points(10.0), Points(10.0)),
                action: AxisAction::Update,
                is_mouse: true,
                vx: 0.0,
                vy: 15.0,
                pinch_scale: None,
                modifiers: Modifiers::default(),
                scale: 2.0,
            },
            &[a],
            |_| true,
        );
        assert!(matches!(
            first.dispatch,
            Some(AxisDispatch::Wheel { target: 10, .. })
        ));

        // Moving 5vp stays latched to A even if B is under the pointer.
        let small_move = router.route(
            AxisInput {
                key: key(2, 0.0, 15.0),
                time_ms: 30.0,
                at: Point::new(Points(15.0), Points(10.0)),
                action: AxisAction::Update,
                is_mouse: true,
                vx: 0.0,
                vy: 15.0,
                pinch_scale: None,
                modifiers: Modifiers::default(),
                scale: 2.0,
            },
            &[b],
            |_| true,
        );
        assert!(matches!(
            small_move.dispatch,
            Some(AxisDispatch::Wheel { target: 10, .. })
        ));

        // Moving >= 10vp breaks latch and retargets B (#8497).
        let far_move = router.route(
            AxisInput {
                key: key(3, 0.0, 15.0),
                time_ms: 50.0,
                at: Point::new(Points(25.0), Points(10.0)),
                action: AxisAction::Update,
                is_mouse: true,
                vx: 0.0,
                vy: 15.0,
                pinch_scale: None,
                modifiers: Modifiers::default(),
                scale: 2.0,
            },
            &[b],
            |_| true,
        );
        assert!(matches!(
            far_move.dispatch,
            Some(AxisDispatch::Wheel { target: 20, .. })
        ));
    }

    #[test]
    fn cancel_active_and_removed_drain_touchpad_cross_participants() {
        let axis = |id: &NodeId| match *id {
            10 => Some(false), // vertical primary
            20 => Some(true),  // horizontal perpendicular ancestor
            _ => None,
        };
        let takes = |_: &NodeId, _: Point<Points>| true;
        let share = |_: &NodeId| ScrollShare::Axis;

        let mut router = AxisRouter::default();
        // Start vertical primary (10) and join horizontal cross scroller (20).
        let first = router.route_touchpad_cross(
            AxisAction::Begin,
            10.0,
            Point::new(Points(0.0), Points(20.0)),
            vec![10, 20],
            axis,
            takes,
            share,
            |_| true,
        );
        assert!(first.is_some());
        let joined = router.route_touchpad_cross(
            AxisAction::Update,
            20.0,
            Point::new(Points(24.0), Points(2.0)),
            vec![10, 20],
            axis,
            takes,
            share,
            |_| true,
        );
        assert!(joined.is_some());

        // Cancelling the router (e.g. alert opens) drains both participants.
        let (pinch, ended) = router.cancel_active();
        assert_eq!(pinch, None);
        assert_eq!(ended, vec![10, 20]);
        assert!(router.finish_touchpad_cross().is_empty());

        // Re-engage diagonal cross-scroll, then remove the primary scroller (10):
        // the surviving joined scroller (20) must be returned so its drag phase ends.
        let _ = router.route_touchpad_cross(
            AxisAction::Begin,
            100.0,
            Point::new(Points(0.0), Points(20.0)),
            vec![10, 20],
            axis,
            takes,
            share,
            |_| true,
        );
        let _ = router.route_touchpad_cross(
            AxisAction::Update,
            110.0,
            Point::new(Points(24.0), Points(2.0)),
            vec![10, 20],
            axis,
            takes,
            share,
            |_| true,
        );
        assert_eq!(router.removed(10), vec![20]);
        assert!(router.finish_touchpad_cross().is_empty());
    }
}
