//! Integration and contract unit tests for Stage 2A NSH 0.12.0 upgrade:
//! context menus, scroll/wheel/touchpad/fades, file drag-and-drop, animations
//! (`FrameFrom`) & pill radii & `Cursor::VerticalText` & GPU `onError`,
//! input/keyboard/selection/`MouseRest`, and accessibility/RTL reading order.

use std::cell::Cell;

use nsh_core::{
    AccessibilityRole, Bounds, EventMask, FadingEdge, FileContents, FrameCarry, MouseEvent, Point,
    Points, Size,
    geometry::Axis,
    input::{ScrollShare, file_drag_moved},
    keymap::Modifiers,
    scroll::{
        reading_order,
        wheel_glide::{Glide, Notches},
    },
    selection::{Reach, SelectionModel, SelectionTexts, expand_hit_frame},
    transition::CarriedFrames,
};

use super::{
    accessibility_value,
    geometry::{Rect, Size as GeoSize, clamp_border_radii},
    scroll_motion::visible_fades,
    transition::Live,
    wheel::{AxisAction, AxisDispatch, AxisEventKey, AxisInput, AxisNode, AxisRouter},
};

fn axis_key(t: i64, vx: f64, vy: f64) -> AxisEventKey {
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

fn axis_node(id: u32) -> AxisNode {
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
fn rtl_mirrored_list_fading_edge_keeps_lengths_and_ramps_on_their_screen_sides() {
    let fade = FadingEdge {
        start: Points(60.0),
        end: Points(10.0),
    };
    // Offset 0 in a mirrored RTL horizontal list is at the right end:
    // left screen edge fades over 60vp at full strength; right edge is invisible.
    let [left0, right0] = visible_fades(fade, 200.0, 500.0, 0.0, true).unwrap();
    assert_eq!((left0.length, left0.strength), (Points(60.0), 1.0));
    assert!(!right0.is_visible());

    // Offset 5vp from the right end: right screen edge ramps to 5 / 10 = 0.5 with length 10.
    let [left5, right5] = visible_fades(fade, 200.0, 500.0, 5.0, true).unwrap();
    assert_eq!((left5.length, left5.strength), (Points(60.0), 1.0));
    assert_eq!((right5.length, right5.strength), (Points(10.0), 0.5));

    // Offset 300vp (at left end): right edge is full 10vp; left edge is invisible.
    let [left300, right300] = visible_fades(fade, 200.0, 500.0, 300.0, true).unwrap();
    assert!(!left300.is_visible());
    assert_eq!((right300.length, right300.strength), (Points(10.0), 1.0));
}

#[test]
fn wheel_router_retarget_removed_cancel_and_diagonal_touchpad_cross_scroll() {
    let mut router = AxisRouter::default();

    // 1. Touchpad pinch cancel returns active target when an alert opens (#9020).
    let mut zoom_view = axis_node(7);
    zoom_view.listens_pinch = true;
    let _begin = router.route(
        AxisInput {
            key: axis_key(1, 0.0, 0.0),
            time_ms: 10.0,
            at: Point::new(Points(50.0), Points(50.0)),
            action: AxisAction::Begin,
            is_mouse: false,
            vx: 0.0,
            vy: 0.0,
            pinch_scale: Some(1.0),
            modifiers: Modifiers::default(),
            scale: 2.0,
        },
        &[zoom_view],
        |_| true,
    );
    let started = router.route(
        AxisInput {
            key: axis_key(2, 0.0, 0.0),
            time_ms: 20.0,
            at: Point::new(Points(50.0), Points(50.0)),
            action: AxisAction::Update,
            is_mouse: false,
            vx: 0.0,
            vy: 0.0,
            pinch_scale: Some(1.15),
            modifiers: Modifiers::default(),
            scale: 2.0,
        },
        &[zoom_view],
        |_| true,
    );
    assert!(matches!(
        started.dispatch,
        Some(AxisDispatch::Pinch { target: 7, .. })
    ));
    assert_eq!(router.cancel_active(), (Some(7), Vec::new()));
    assert_eq!(router.cancel_active(), (None, Vec::new()));

    // 2. Discrete mouse scroll latch + removal cleanup (#8497).
    let picked = router.resolve_mouse_scroll(
        100.0,
        Point::new(Points(0.0), Points(1.0)),
        vec![10, 20],
        |&id| Some(id == 10), // 10 horizontal, 20 vertical
        |&id| id == 20,
        |_| true,
    );
    assert_eq!(picked, Some(20));
    router.removed(20);
    let repicked = router.resolve_mouse_scroll(
        120.0,
        Point::new(Points(0.0), Points(1.0)),
        vec![10],
        |&id| Some(id == 10),
        |&id| id == 10,
        |id| id != 20,
    );
    assert_eq!(repicked, Some(10));

    // 3. Diagonal 2-finger touchpad scrolling splits (dx, dy) across perpendicular
    // nested scrollers (#7881), while a single-axis scroller alone returns None.
    let single_only = router.route_touchpad_cross(
        AxisAction::Begin,
        500.0,
        Point::new(Points(0.0), Points(12.0)),
        vec![20],
        |_| Some(false),
        |_, _| true,
        |_| ScrollShare::Axis,
        |_| true,
    );
    assert!(single_only.is_none());

    // Nested horizontal (10) inside vertical (20): diagonal delta splits cleanly.
    let route1 = router
        .route_touchpad_cross(
            AxisAction::Begin,
            510.0,
            Point::new(Points(12.0), Points(10.0)),
            vec![10, 20],
            |&id| Some(id == 10),
            |_, _| true,
            |_| ScrollShare::Axis,
            |_| true,
        )
        .expect("perpendicular scrollers should activate CrossScroll");
    assert_eq!(route1.primary, 10);
    assert_eq!(route1.started, Some(10));
    assert_eq!(route1.ended, None);
    assert!(route1.step.own.x.0 > 0.0);
    assert_eq!(route1.step.own.y.0, 0.0);
    let (across_id, across_delta) = route1.step.across.expect("vertical outer scroller joins");
    assert_eq!(across_id, 20);
    assert!(across_delta.y.0 > 0.0);
    assert_eq!(across_delta.x.0, 0.0);

    // Zero-delta End/Begin/idle resets touchpad_cross and reports all participating scrollers.
    let ended = router.reset_touchpad_cross_if_needed(AxisAction::End, 520.0);
    assert_eq!(ended, vec![10, 20]);
    assert!(
        router
            .reset_touchpad_cross_if_needed(AxisAction::Update, 530.0)
            .is_empty()
    );
}

#[test]
fn wheel_glide_smooth_retarget_and_ballistic_momentum_converge() {
    let start = Point::new(Points(0.0), Points(0.0));
    let target1 = Point::new(Points(0.0), Points(80.0));
    let glide = Glide::new(start, target1, 100.0);
    assert!(glide.end() > 100.0);
    let mid = glide.value(target1, 150.0);
    assert!(mid.y.0 > 0.0 && mid.y.0 < 80.0);
    let target2 = Point::new(Points(0.0), Points(160.0));
    let retargeted = glide.retargeted(target1, target2, 150.0);
    let done = retargeted.value(target2, retargeted.end() + 1.0);
    assert!((done.y.0 - 160.0).abs() < 0.05);

    // Ballistic momentum notch moves part immediately and settles cleanly within limits.
    let stop = |from: Point<Points>, d: Point<Points>| {
        Point::new(
            Points((from.x.0 + d.x.0).clamp(0.0, 500.0)),
            Points((from.y.0 + d.y.0).clamp(0.0, 500.0)),
        )
    };
    let (m_glide, m_target) = Glide::notch(
        None,
        start,
        Point::new(Points(0.0), Points(60.0)),
        Notches::new(1.0, 200.0),
        200.0,
        stop,
    );
    assert!(m_target.y.0 >= 60.0 - 0.1);
    let immediate = m_glide.value(m_target, 200.0);
    assert!(immediate.y.0 > 0.0);
    let settled = m_glide.value(m_target, m_glide.end() + 1.0);
    assert!((settled.y.0 - m_target.y.0).abs() < 0.5);
}

#[test]
fn carried_frames_resume_interrupted_shared_element_motion() {
    let mut source_live = Live::default();
    let anim = nsh_core::LayoutAnimation {
        update: Some(nsh_core::LayoutTransition::new(
            nsh_core::LayoutCurve::EaseOut,
            300.0,
        )),
        ..Default::default()
    };
    let moving = source_live.frame(
        Rect {
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 100.0,
        },
        Rect {
            x: 200.0,
            y: 100.0,
            width: 100.0,
            height: 100.0,
        },
        Some(&anim),
    );
    assert!(moving);

    let mut carried = CarriedFrames::default();
    let mid_shown = Bounds::new(
        Point::new(Points(80.0), Points(40.0)),
        Size::new(Points(100.0), Points(100.0)),
    );
    carried.carry(
        42,
        FrameCarry {
            side: None,
            rates: [1.0; 4],
        },
        mid_shown,
        Some(source_live.inner()),
    );

    let taken = carried.take(42).expect("carried frame for target node 42");
    assert!(carried.take(42).is_none());

    let start_rect = Rect {
        x: 200.0,
        y: 100.0,
        width: 100.0,
        height: 100.0,
    };
    let shown = taken.shown(Bounds::from(start_rect));
    assert!((shown.origin.x.0 - 80.0).abs() < 0.01);
    assert!((shown.origin.y.0 - 40.0).abs() < 0.01);

    let mut dest_live = Live::default();
    dest_live.resume_frame(taken, start_rect);
    assert_eq!(dest_live.frame_target(), Some(start_rect));
}

#[test]
fn border_radii_css_proportional_fit_and_pill_pixel_snap() {
    // Asymmetric single corner scales to full box height (`16`), not half (`8`).
    assert_eq!(
        clamp_border_radii(
            [24.0, 0.0, 0.0, 0.0],
            GeoSize::new(40.0, 16.0),
            Some((80, 32)),
            2.0
        ),
        [16.0, 0.0, 0.0, 0.0]
    );
    // Overlapping corners on narrow box scale proportionally by CSS Backgrounds 3 §4.5.
    assert_eq!(
        clamp_border_radii(
            [15.0, 9.0, 0.0, 0.0],
            GeoSize::new(20.0, 40.0),
            Some((40, 80)),
            2.0,
        ),
        [12.5, 7.5, 0.0, 0.0]
    );
    // Pill on fractional DPI snaps seamlessly to physical pixel half-extent.
    assert_eq!(
        clamp_border_radii([999.0; 4], GeoSize::new(26.0, 26.0), Some((33, 33)), 1.25),
        [13.2; 4]
    );
}

#[test]
fn file_drag_over_deduplication_and_file_contents_modifiers() {
    let slot = Cell::new(None);
    let mods = Modifiers {
        shift: true,
        ..Default::default()
    };
    let ev1 = MouseEvent::new(
        Point::new(Points(10.0), Points(20.0)),
        Point::new(Points(110.0), Points(220.0)),
        Modifiers::default(),
        None,
    );
    assert!(file_drag_moved(&slot, ev1));
    assert!(!file_drag_moved(&slot, ev1));

    // Modifier change at the same point still triggers FileDragOver.
    let ev2 = MouseEvent::new(
        Point::new(Points(10.0), Points(20.0)),
        Point::new(Points(110.0), Points(220.0)),
        mods,
        None,
    );
    assert!(file_drag_moved(&slot, ev2));

    let contents = FileContents::new(Vec::new(), Vec::new(), None)
        .with_uris(vec!["file:///tmp/a.txt".into()])
        .with_modifiers(mods);
    assert_eq!(contents.modifiers, mods);
}

#[test]
fn selection_hit_frame_margins_reach_all_and_first_move_event_mask() {
    let frame = Bounds::new(
        Point::new(Points(20.0), Points(10.0)),
        Size::new(Points(100.0), Points(20.0)),
    );
    let expanded = expand_hit_frame(frame, (Points(8.0), Points(12.0)));
    assert_eq!(expanded.origin.x, Points(12.0));
    assert_eq!(expanded.size.width, Points(120.0));

    struct DummyTexts;
    impl SelectionTexts for DummyTexts {
        fn len(&self) -> usize {
            1
        }
        fn content(&self, _i: usize) -> &str {
            "Hello world"
        }
        fn frame(&self, _i: usize) -> Bounds<Points> {
            Bounds::new(Point::default(), Size::new(Points(100.0), Points(20.0)))
        }
        fn offset_at(&self, _i: usize, _point: Point<Points>) -> u32 {
            0
        }
    }
    let mut model = SelectionModel::new();
    assert!(model.select_all(&DummyTexts));
    assert_eq!(model.reach(), Some(Reach::All));

    let mut mask = EventMask::default();
    assert!(!mask.first_move());
    mask.set_first_move(true);
    assert!(mask.first_move());
}

#[test]
fn accessibility_splitter_role_and_rtl_reading_order() {
    assert_eq!(
        accessibility_value::role_str(AccessibilityRole::Splitter),
        "slider"
    );

    // Horizontal RTL reading order sorts rightmost item first (matches `children_in_reading_order`).
    let mut items = vec![
        ("left", 0.0_f32, 80.0_f32),
        ("middle", 100.0, 80.0),
        ("right", 200.0, 80.0),
    ];
    reading_order(Axis::Horizontal, &mut items, |&(_, x, w)| {
        Point::new(Points(-(x + w + 196_608.0)), Points(0.0))
    });
    let names: Vec<_> = items.into_iter().map(|(n, ..)| n).collect();
    assert_eq!(names, ["right", "middle", "left"]);
}

#[test]
fn arkts_upgrade_012_mobile_menus_editors_views_and_cursor_contracts() {
    let script = r#"
const fs = require('node:fs');
const assert = require('node:assert/strict');
const { stripTypeScriptTypes } = require('node:module');

const readEts = (rel) => fs.readFileSync('arkts/src/main/ets/' + rel + '.ets', 'utf8');
function sliceBetween(src, from, until) {
  const a = src.indexOf(from);
  const b = src.indexOf(until, a + from.length);
  assert.ok(a >= 0 && b > a, 'Missing marker: ' + from + ' .. ' + until);
  return src.slice(a, b);
}

// 1. NativeMobileMenus.ets: closeOnSelect=false emits selectOpen, keeps popup open, and refreshOpenPopup updates content.
const mobileSrc = readEts('core/NativeMobileMenus');
assert.ok(mobileSrc.includes('closeOnSelect?: boolean'), 'MobileMenuItemWire must declare closeOnSelect');
assert.ok(mobileSrc.includes('wire.closeOnSelect !== false'), 'closeOnSelect must default to true');
const MobileMenuClass = new Function('Placement', 'ComponentContent', 'wrapBuilder', 'mobileMenuBuilder', 'visibleLevelEntries',
  stripTypeScriptTypes(
    'class MobileMenu {\n' +
    sliceBetween(mobileSrc, '  protected openPopup(', '  setColorMode(') +
    sliceBetween(mobileSrc.slice(mobileSrc.indexOf('export class NativeContextMenu')), '  protected anchorFrameNode()', '  private parsePoint(') +
    '\n}'
  ) + '\nreturn MobileMenu;'
)(
  { BottomLeft: 0 },
  class FakeContent {
    constructor(_ui, _b, params) { this.params = params; this.updates = []; }
    update(next) { this.params = next; this.updates.push(next); }
    dispose() { this.disposed = true; }
  },
  (fn) => fn,
  () => {},
  (items) => items,
);

const emitted = [];
let closeCalls = 0;
const menu = Object.assign(new MobileMenuClass(), {
  ui: {
    getPromptAction: () => ({
      openMenu: () => Promise.resolve(),
      closeMenu: () => { closeCalls += 1; return Promise.resolve(); },
    }),
  },
  context: { emit: (name, data) => emitted.push([name, data]) },
  node: { getUniqueId: () => 42 },
  closed: false,
  disabled: false,
  colorMode: 0,
  generation: 0,
  isOpenRequested: true,
  closingLeases: new Set(),
  items: [
    { id: 'pin', label: 'Pin', disabled: false, destructive: false, closeOnSelect: false, items: [], inline: false, singleSelection: false },
    { id: 'del', label: 'Delete', disabled: false, destructive: true, closeOnSelect: true, items: [], inline: false, singleSelection: false },
  ],
});

assert.equal(menu.openPopup(), true);
menu.lease.opened = true;
// Choosing closeOnSelect=false emits selectOpen, keeps popup open, and does not close.
assert.equal(menu.testChooseItem(['Pin']), null);
assert.deepEqual(emitted, [['selectOpen', 'pin']]);
assert.equal(menu.testIsOpen(), true);
assert.equal(menu.isOpenRequested, true);
assert.equal(closeCalls, 0);

// Live prop refresh updates ComponentContent in place.
menu.items = [
  { id: 'pin', label: 'Unpin', disabled: false, destructive: false, closeOnSelect: false, items: [], inline: false, singleSelection: false },
];
menu.refreshOpenPopup();
assert.equal(menu.lease.content.updates.length, 1);
assert.equal(menu.lease.content.params.items[0].label, 'Unpin');
assert.equal(menu.testIsOpen(), true);

// Emptying items while open closes the popup.
menu.items = [];
menu.refreshOpenPopup();
assert.equal(menu.lease, undefined);

// 2. NativeEditors.ets: ascii-capable keyboard, decoupled disabled, lineHeight, endPress,
//    same-batch enable+focus (#7963), and testClipboard isolation (#14).
const edSrc = readEts('features/NativeEditors');
assert.ok(edSrc.includes('["ascii-capable", InputType.Normal]'), 'inputTypes must map ascii-capable');
assert.ok(edSrc.includes('["ascii-capable", TextAreaType.NORMAL]'), 'areaTypes must map ascii-capable');
assert.ok(edSrc.includes('.enabled(s.disabled !== true)'), 'EditorModifier must bind enabled to s.disabled');
assert.ok(edSrc.includes('.focusable(s.disabled !== true)'), 'EditorModifier must bind focusable to s.disabled');
assert.ok(edSrc.includes('area.lineHeight(s.lineHeight && s.lineHeight > 0 ? s.lineHeight : undefined)'), 'TextArea must apply lineHeight');
assert.ok(edSrc.includes('command.kind === "endPress"'), 'EditorEntry.command must support endPress');
assert.ok(edSrc.includes('const enabledNow = wasDisabled && this.settings.disabled !== true;'), 'NativeEditors must defer focus on disabled->enabled transition');
assert.ok(edSrc.includes('this.settings.testClipboard === true'), 'NativeEditors must route copy/cut/paste through Rust when testClipboard is active');

const CanEditClass = new Function(
  stripTypeScriptTypes('class Ed {\n' + sliceBetween(edSrc, '  canEdit(): boolean {', '  private planEdit(') + '\n}') + '\nreturn Ed;'
)();
const edA11yDisabledOnly = Object.assign(new CanEditClass(), {
  updating: false,
  settings: { editable: true, disabled: false, accessibility: { disabled: true } },
});
assert.equal(edA11yDisabledOnly.canEdit(), true, 'accessibilityState.disabled alone must not block editing (#7963)');
const edActuallyDisabled = Object.assign(new CanEditClass(), {
  updating: false,
  settings: { editable: true, disabled: true, accessibility: { disabled: false } },
});
assert.equal(edActuallyDisabled.canEdit(), false, 'ViewProps.disabled must block editing (#7857)');

// 3. NativeViews.ets & NativeMenus.ets: selection menu icons, separators, enabled, destructive, slider role, and icon pruning.
const viewsSrc = readEts('core/NativeViews');
assert.ok(viewsSrc.includes('["slider", AccessibilityRoleType.SLIDER]'), 'NativeViews must support slider role for Splitter');
assert.ok(viewsSrc.includes('resolveMenuIcon(item.icon, this.colorMode)'), 'ViewMenuContent must render icons');
assert.ok(viewsSrc.includes('item.kind === "separator"'), 'ViewMenuContent must render separators');
assert.ok(viewsSrc.includes('this.pruneMenuIcons(menu, colorMode)'), 'NativeViews must prune stale menu icon PixelMaps on menu update');
assert.ok(viewsSrc.includes('this.releaseMenuIcons()'), 'NativeViews must release menu icon PixelMaps when closing menu');

// 4. NshHost.ets: vertical-text horizontal I-beam custom cursor with TEXT_CURSOR fallback and ArkTS-valid CustomCursor interface.
const hostSrc = readEts('core/NshHost');
assert.ok(hostSrc.includes('interface CustomCursor'), 'NshHost must use a named interface for ArkTS strictness');
assert.ok(hostSrc.includes('if (name === "vertical-text")'), 'NshHost must handle vertical-text cursor');
assert.ok(hostSrc.includes('pointer.setCustomCursorSync('), 'NshHost must apply custom horizontal I-beam cursor');
assert.ok(hostSrc.includes('pointer.PointerStyle.TEXT_CURSOR'), 'NshHost must fall back to TEXT_CURSOR');
"#;

    let output = std::process::Command::new("node")
        .arg("-e")
        .arg(script)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("run node for Stage 2A ArkTS contract tests");
    assert!(
        output.status.success(),
        "Stage 2A ArkTS contract test failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}

#[test]
fn splice_spoken_text_preserves_attachment_indices_across_hidden_spans() {
    use nsh_core::{AttributedText, Points, ResolvedTextStyle, TextAttachment, TextSpan};

    // Layout: "A " + [hidden "\u{FFFC} hidden "] + [visible "\u{FFFC}"] + " B"
    // Index 0..2: "A " (visible)
    // Index 2..11: "\u{FFFC} hidden " (hidden, attachment #0 at index 2)
    // Index 11..12: "\u{FFFC}" (visible, attachment #1 at index 11)
    // Index 12..14: " B" (visible)
    let text = "A \u{FFFC} hidden \u{FFFC} B";
    let hidden_style = ResolvedTextStyle {
        hidden: true,
        ..Default::default()
    };
    let source = AttributedText {
        text: text.into(),
        spans: vec![
            TextSpan {
                start: 0,
                end: 2,
                style: ResolvedTextStyle::default(),
            },
            TextSpan {
                start: 2,
                end: 11,
                style: hidden_style,
            },
            TextSpan {
                start: 11,
                end: 14,
                style: ResolvedTextStyle::default(),
            },
        ],
        attachments: vec![
            TextAttachment {
                index: 2,
                width: Points(12.0),
                height: Points(12.0),
            },
            TextAttachment {
                index: 11,
                width: Points(12.0),
                height: Points(12.0),
            },
        ],
        ..Default::default()
    };

    // Child 0 belongs to the hidden attachment and must be skipped WITHOUT shifting Child 1.
    let spoken = crate::accessibility_value::splice_spoken_text(
        &source,
        &[Some("HiddenBadge"), Some("VisibleBadge")],
    );
    assert_eq!(spoken, "A VisibleBadge B");
}

#[test]
fn ancestor_disabled_propagates_to_descendant_inputs_and_stops_at_modal_boundary() {
    #[derive(Clone, Copy)]
    struct NodeSpec {
        parent: Option<usize>,
        disabled: bool,
        modal: bool,
    }

    // Tree:
    // 0: root View (enabled)
    // 1: region View (disabled) -> parent 0
    // 2: wrapper View (enabled) -> parent 1
    // 3: region Input (enabled) -> parent 2
    // 4: open Dialog Modal (enabled) -> parent 1
    // 5: dialog Input (enabled) -> parent 4
    // 6: disabled Dialog Modal (disabled) -> parent 0
    // 7: disabled dialog Input (enabled) -> parent 6
    // 8: direct disabled Input (disabled) -> parent 0
    let tree = [
        NodeSpec {
            parent: None,
            disabled: false,
            modal: false,
        },
        NodeSpec {
            parent: Some(0),
            disabled: true,
            modal: false,
        },
        NodeSpec {
            parent: Some(1),
            disabled: false,
            modal: false,
        },
        NodeSpec {
            parent: Some(2),
            disabled: false,
            modal: false,
        },
        NodeSpec {
            parent: Some(1),
            disabled: false,
            modal: true,
        },
        NodeSpec {
            parent: Some(4),
            disabled: false,
            modal: false,
        },
        NodeSpec {
            parent: Some(0),
            disabled: true,
            modal: true,
        },
        NodeSpec {
            parent: Some(6),
            disabled: false,
            modal: false,
        },
        NodeSpec {
            parent: Some(0),
            disabled: true,
            modal: false,
        },
    ];
    let check = |idx: usize| {
        crate::input_intercept::is_disabled_in_modal_scope(
            idx,
            |&i| tree[i].disabled,
            |&i| tree[i].modal,
            |&i| tree[i].parent,
        )
    };

    assert!(!check(0), "enabled root must not be disabled");
    assert!(check(1), "disabled region view must be disabled");
    assert!(
        check(3),
        "<View disabled><View><Input /></View></View> must disable descendant Input"
    );
    assert!(
        !check(4),
        "<Dialog open> inside <View disabled> must not inherit background disabled"
    );
    assert!(
        !check(5),
        "<Input> inside <View disabled><Dialog open><Input /></Dialog></View> must stay enabled"
    );
    assert!(
        check(6) && check(7),
        "<Dialog disabled><Input /></Dialog> must disable the modal and its children"
    );
    assert!(check(8), "<Input disabled /> must be disabled");

    // Verify native editor, Interaction::props, and MountItem::Insert use ancestor-aware
    // `is_disabled()` and `refresh_disabled_subtree()`.
    let editor_rs =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/input/editor.rs"))
            .unwrap();
    assert!(editor_rs.contains("let disabled = owner.is_disabled();"));
    let events_rs =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/input/events.rs"))
            .unwrap();
    assert!(events_rs.contains("owner.refresh_disabled_subtree()?;"));
    let mount_rs =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/render/mount.rs"))
            .unwrap();
    assert!(mount_rs.contains("Self::attribute(node.refresh_disabled_subtree());"));
}
