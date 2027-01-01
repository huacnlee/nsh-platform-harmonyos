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
const MobileMenuClass = new Function('Placement', 'ThemeColorMode', 'BlurStyle', 'resolvePopupSurfaceColor', 'ComponentContent', 'wrapBuilder', 'mobileMenuBuilder', 'visibleLevelEntries',
  stripTypeScriptTypes(
    'class MobileMenu {\n' +
    sliceBetween(mobileSrc, '  protected openPopup(', '  setColorMode(') +
    sliceBetween(mobileSrc.slice(mobileSrc.indexOf('export class NativeContextMenu')), '  protected anchorFrameNode()', '  private parsePoint(') +
    '\n}'
  ) + '\nreturn MobileMenu;'
)(
  { BottomLeft: 0 },
  { SYSTEM: 0, LIGHT: 1, DARK: 2 },
  { COMPONENT_ULTRA_THICK: 1 },
  (_ui, cm) => (cm === 2 ? '#e62c2c2e' : '#f2ffffff'),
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
let openPopupOpts = null;
const menu = Object.assign(new MobileMenuClass(), {
  ui: {
    getPromptAction: () => ({
      openPopup: (_c, _t, opts) => { openPopupOpts = opts; return Promise.resolve(); },
      updatePopup: () => Promise.resolve(),
      closePopup: () => { closeCalls += 1; return Promise.resolve(); },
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
assert.equal(openPopupOpts.mask, true, 'mobile menu popup must use transparent outside-dismiss mask');
assert.equal(openPopupOpts.autoCancel, true, 'mobile menu popup must dismiss on outside tap');
assert.equal(openPopupOpts.enableArrow, false);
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
    let mut tree = vec![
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
    // Append a deep 256-level chain under disabled node 3, then a Modal boundary, then another
    // 128 levels below that Modal to verify O(1) top-down invariance across deep trees.
    let mut prev = 3usize;
    for _ in 0..256 {
        let idx = tree.len();
        tree.push(NodeSpec {
            parent: Some(prev),
            disabled: false,
            modal: false,
        });
        prev = idx;
    }
    let deep_disabled_leaf = prev;
    let deep_modal = tree.len();
    tree.push(NodeSpec {
        parent: Some(deep_disabled_leaf),
        disabled: false,
        modal: true,
    });
    prev = deep_modal;
    for _ in 0..128 {
        let idx = tree.len();
        tree.push(NodeSpec {
            parent: Some(prev),
            disabled: false,
            modal: false,
        });
        prev = idx;
    }
    let deep_modal_leaf = prev;

    // Top-down propagation computing each node's `applied_disabled` in O(1) from only its
    // immediate parent's `applied_disabled`.
    let mut applied = vec![false; tree.len()];
    for (idx, spec) in tree.iter().enumerate() {
        let parent_disabled = spec.parent.is_some_and(|p| applied[p]);
        applied[idx] =
            crate::input_intercept::effective_disabled(spec.disabled, spec.modal, parent_disabled);
    }

    assert!(!applied[0], "enabled root must not be disabled");
    assert!(applied[1], "disabled region view must be disabled");
    assert!(
        applied[3],
        "<View disabled><View><Input /></View></View> must disable descendant Input"
    );
    assert!(
        applied[deep_disabled_leaf],
        "deep descendant under disabled ancestor must remain disabled via O(1) top-down propagation"
    );
    assert!(
        !applied[4],
        "<Dialog open> inside <View disabled> must not inherit background disabled"
    );
    assert!(
        !applied[5],
        "<Input> inside <View disabled><Dialog open><Input /></Dialog></View> must stay enabled"
    );
    assert!(
        !applied[deep_modal] && !applied[deep_modal_leaf],
        "deep modal boundary and its descendants must stay enabled under disabled ancestor"
    );
    assert!(
        applied[6] && applied[7],
        "<Dialog disabled><Input /></Dialog> must disable the modal and its children"
    );
    assert!(applied[8], "<Input disabled /> must be disabled");

    // Verify native editor, Interaction::props, Node::is_disabled (O(1) parent lookup),
    // MountItem::Insert, and deferred-removal frame() unlink all maintain top-down
    // `applied_disabled` invariance.
    let editor_rs =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/input/editor.rs"))
            .unwrap();
    assert!(editor_rs.contains("let disabled = owner.is_disabled();"));
    let events_rs =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/input/events.rs"))
            .unwrap();
    assert!(events_rs.contains("owner.is_disabled() != owner.applied_disabled.get()"));
    assert!(events_rs.contains("owner.refresh_disabled_subtree()?;"));
    let pointer_rs = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/render/node/pointer.rs"
    ))
    .unwrap();
    assert!(pointer_rs.contains("parent.applied_disabled.get()"));
    assert!(pointer_rs.contains("crate::input::intercept::effective_disabled("));
    assert!(pointer_rs.contains("node.applied_disabled.replace(now_disabled) == now_disabled"));
    assert!(pointer_rs.contains("native.source.attachments.is_empty()"));
    let mount_rs =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/render/mount.rs"))
            .unwrap();
    assert!(mount_rs.contains("node.is_disabled() != node.applied_disabled.get()"));
    assert!(mount_rs.contains("Self::attribute(node.refresh_disabled_subtree());"));
    assert!(mount_rs.contains("node.refresh_disabled_subtree()?;"));
    assert!(mount_rs.contains("raster.source.attachments.is_empty()"));
    assert!(mount_rs.contains("scroll.has_software_wheel()"));
    assert!(mount_rs.contains("let _ = scroll.host_stop_scrolling();"));
    let layout_rs = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/render/node/layout.rs"
    ))
    .unwrap();
    assert!(layout_rs.contains("if self.needs_border_radius_clamp()"));
    let scroll_rs = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/scroll/controller.rs"
    ))
    .unwrap();
    assert!(scroll_rs.contains("pub(crate) fn takes_mouse_wheel(&self) -> bool"));
    assert!(scroll_rs.contains("if notches.is_some() && !self.takes_mouse_wheel()"));
    assert!(scroll_rs.contains("const WHEEL_IDLE_MS: f64 = 150.0;"));
    assert!(scroll_rs.contains("EventKind::ScrollEnd"));
    assert!(scroll_rs.contains("if self.phases.get() != [0; 2] || self.has_software_wheel()"));
    let wheel_drag_begin_fn = scroll_rs
        .split("pub(crate) fn wheel_drag_begin(")
        .nth(1)
        .and_then(|rest| rest.split("pub(crate) fn wheel_drag_end(").next())
        .expect("wheel_drag_begin function");
    assert!(
        wheel_drag_begin_fn.contains("self.cancel_wheel_glide();"),
        "wheel_drag_begin must cancel pending software mouse-wheel glide/deadline"
    );
    let command_to_fn = scroll_rs
        .split("pub(crate) fn command_to(")
        .nth(1)
        .and_then(|rest| rest.split("pub(crate) fn ").next())
        .expect("command_to function");
    assert!(
        command_to_fn.contains("self.wheel_glide.borrow_mut().take();")
            && !command_to_fn.contains("cancel_wheel_glide")
            && command_to_fn.contains(
                "self.to(x, y, start_animated)?;\n        if start_animated && self.phases.get() != [0; 2] {\n            self.wheel_idle_deadline.set(None);"
            ),
        "command_to must stop active wheel_glide, clear wheel_idle_deadline only when native animated scroll actually started (phases != [0; 2]), and preserve it for non-animated/no-op scrollTo"
    );
    let command_started_fn = scroll_rs
        .split("fn command_started(")
        .nth(1)
        .and_then(|rest| rest.split("fn did_scroll(").next())
        .expect("command_started function");
    assert!(
        command_started_fn.contains("self.wheel_idle_deadline.set(None);"),
        "command_started must clear pending software wheel_idle_deadline when native animation takes over"
    );
}

#[test]
fn deferred_editor_teardown_queues_remove_and_never_crashes_on_idle() {
    // 1. Rust side: `UiContext::editor_remove` must pass `mount_can_be_deferred = true`
    //    to `retire_unattached` so unattached below-viewport editors still queue their
    //    `target_id` into `batch.remove_editors` while the host is active.
    let arkui_rs =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/render/arkui.rs"))
            .unwrap();
    let editor_remove_fn = arkui_rs
        .split("pub(crate) fn editor_remove(")
        .nth(1)
        .and_then(|rest| rest.split("pub(crate) fn web_update(").next())
        .expect("editor_remove function");
    assert!(
        editor_remove_fn.contains("self.retire_unattached(target, true)"),
        "editor_remove must retain unattached deferred targets so ArkTS receives remove_editors"
    );
    assert!(editor_remove_fn.contains("pending.remove_editors.push(id)"));

    // 2. ArkTS side: execute real `EditorEntry.dispose` and `NativeEditors.schedule` in Node.
    let script = r#"
const assert = require('node:assert/strict');
const fs = require('node:fs');
const { stripTypeScriptTypes } = require('node:module');

const edSrc = fs.readFileSync('arkts/src/main/ets/features/NativeEditors.ets', 'utf8');

// Extract EditorEntry.create body
const createStart = edSrc.indexOf('  create(): void {');
const createEnd = edSrc.indexOf('\n  update(settings: EditorSettings): void {', createStart);
assert.ok(createStart >= 0 && createEnd > createStart);
const createMethod = edSrc.slice(createStart, createEnd);

// Extract EditorEntry.dispose body
const disposeStart = edSrc.indexOf('  dispose(cleanup: NshRuntimeContext = this.context): void {');
const disposeEnd = edSrc.indexOf('\nfunction retryQuarantinedEditors(', disposeStart);
assert.ok(disposeStart >= 0 && disposeEnd > disposeStart);
const disposeMethod = edSrc.slice(disposeStart, disposeEnd).replace(/\n\}\s*$/, '');

// Extract NativeEditors.schedule body
const schedStart = edSrc.indexOf('  private schedule(context: NshRuntimeContext): void {');
const schedEnd = edSrc.indexOf('  private entries: Map<number, EditorEntry>', schedStart);
assert.ok(schedStart >= 0 && schedEnd > schedStart);
const schedMethod = edSrc.slice(schedStart, schedEnd).replace('  private schedule(', '  schedule(');

const harness = stripTypeScriptTypes(`
const quarantinedEditors = new Set();
const activeEditorsByContext = new Map();
const editorContent = () => {};
const wrapBuilder = (fn) => fn;
class EditorBuildCallback {
  constructor(build) { this.build = build; }
  onIdle(timeLeft) { this.build(timeLeft); }
}
class TestEntry {
  constructor(targetId, attached, retireOk, opts = {}) {
    this.settings = { targetId };
    this.attached = attached;
    this.retired = false;
    this.disposed = false;
    this.closed = false;
    this.updating = false;
    this.sdkBusy = false;
    this.disposePending = false;
    this.released = 0;
    this.retireCalls = 0;
    this.releasedWhileRetired = null;
    this.node = {
      build: () => {},
      getFrameNode: () => ({ id: targetId }),
    };
    this.context = {
      isActive: () => true,
      attachNativeNode: opts.attachNativeNode ?? (() => false),
      retireNativeNode: opts.retireNativeNode ?? (() => { this.retireCalls += 1; return retireOk; }),
    };
  }
  autoFocus() {}
  clearMenuInteraction() {}
  release() {
    this.released += 1;
    this.releasedWhileRetired = this.retired;
    this.disposed = true;
  }
${createMethod}
${disposeMethod}
}
class TestEditors {
  constructor(failId) {
    this.pending = new Map();
    this.scheduled = false;
    this.created = [];
    this.failId = failId;
  }
  create(state, _context) {
    this.pending.delete(state.targetId);
    if (state.targetId === this.failId) {
      throw new Error('Native editor target is no longer live');
    }
    this.created.push(state.targetId);
  }
${schedMethod}
}
`) + '\nreturn { TestEntry, TestEditors, quarantinedEditors };';

const warnings = [];
const mod = new Function('console', harness)({ warn: (m) => warnings.push(String(m)) });

// (a) Unattached entry whose target was already retired/dropped disposes cleanly without throwing or quarantining.
const unattached = new mod.TestEntry(101, false, false);
assert.doesNotThrow(() => unattached.dispose());
assert.equal(unattached.retired, false);
assert.equal(unattached.released, 1);
assert.equal(unattached.retireCalls, 1);
assert.equal(mod.quarantinedEditors.has(unattached), false);

// (b) Attached entry whose retirement is rejected STILL throws and quarantines to protect live ArkUI ownership.
const attached = new mod.TestEntry(102, true, false);
assert.throws(() => attached.dispose(), /Native editor retirement was rejected/);
assert.equal(attached.retired, false);
assert.equal(attached.released, 0);
assert.equal(mod.quarantinedEditors.has(attached), true);

// (c) Reentrant remove during attachNativeNode (Busy on first retire, succeeds after attach returns true):
//     create() must retry retireNativeNode after attachNativeNode completes and retire BEFORE release().
let attachBusy = false;
let rustAttached = false;
const events = [];
const reentrant = new mod.TestEntry(103, false, false, {
  attachNativeNode: () => {
    attachBusy = true;
    events.push('attach-start');
    // Simulate reentrant NativeEditors.remove([103]) arriving mid-attach.
    reentrant.dispose();
    rustAttached = true;
    attachBusy = false;
    events.push('attach-end');
    return true;
  },
  retireNativeNode: () => {
    reentrant.retireCalls += 1;
    if (attachBusy) {
      events.push('retire-busy');
      return false;
    }
    events.push('retire-ok');
    rustAttached = false;
    return true;
  },
});
assert.throws(() => reentrant.create(), /Native editor target is no longer live/);
assert.equal(rustAttached, false, 'attached FrameNode must be retired before BuilderNode release');
assert.equal(reentrant.retired, true);
assert.equal(reentrant.released, 1);
assert.equal(reentrant.releasedWhileRetired, true);
assert.equal(mod.quarantinedEditors.has(reentrant), false);
assert.deepEqual(events, ['attach-start', 'retire-busy', 'attach-end', 'retire-ok']);

// (d) NativeEditors.schedule catches a failing stale deferred editor in onIdle, warns, and proceeds to the next.
const editors = new mod.TestEditors(201);
editors.pending.set(201, { targetId: 201 });
editors.pending.set(202, { targetId: 202 });
let postedCallback = null;
const ctx = {
  isActive: () => true,
  getUIContext: () => ({ postFrameCallback: (cb) => { postedCallback = cb; } }),
};
editors.schedule(ctx);
assert.ok(postedCallback !== null);
assert.doesNotThrow(() => postedCallback.onIdle(10_000_000));
assert.deepEqual(editors.created, [202]);
assert.equal(editors.pending.size, 0);
assert.ok(warnings.some((w) => w.includes('Deferred editor 201 creation skipped')));
"#;

    let output = std::process::Command::new("node")
        .arg("-e")
        .arg(script)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("run node for deferred editor teardown test");
    assert!(
        output.status.success(),
        "deferred editor teardown Node test failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}

#[test]
fn phone_mobile_menus_and_selection_menu_avoid_arkui_menuitem_auto_dismiss_and_handle_select_all() {
    let script = r#"
const assert = require('node:assert/strict');
const fs = require('node:fs');
const { stripTypeScriptTypes } = require('node:module');

function sliceBetween(src, from, until) {
  const a = src.indexOf(from);
  const b = src.indexOf(until, a + from.length);
  assert.ok(a >= 0 && b > a, 'Missing marker: ' + from + ' .. ' + until);
  return src.slice(a, b);
}

// 1. NativeMobileMenus.ets: MobileMenuSubView must not use ArkUI Menu/MenuItem/MenuItemGroup,
//    and BaseMobileMenu must present via promptAction.openPopup (never promptAction.openMenu,
//    whose implicit MenuWrapper auto-dismisses on any internal Row click), use reactive
//    @Computed/@Monitor state instead of pass-by-value @Builder helpers, encode unambiguous
//    JSON ForEach row keys (including svgKey), and enforce authoritative submenu IDs.
const mobileSrc = fs.readFileSync('arkts/src/main/ets/core/NativeMobileMenus.ets', 'utf8');
assert.equal(mobileSrc.includes('.openMenu('), false, 'NativeMobileMenus must use openPopup, never auto-dismissing openMenu');
const subViewSrc = sliceBetween(mobileSrc, 'struct MobileMenuSubView {', '@Builder\nfunction mobileMenuBuilder(');
assert.equal(/\bMenu\s*\(/.test(subViewSrc), false, 'MobileMenuSubView must not call Menu()');
assert.equal(/\bMenuItem\s*\(/.test(subViewSrc), false, 'MobileMenuSubView must not call MenuItem()');
assert.equal(/\bMenuItemGroup\s*\(/.test(subViewSrc), false, 'MobileMenuSubView must not call MenuItemGroup()');
assert.ok(subViewSrc.includes('@Computed\n  get resolvedLevel('), 'MobileMenuSubView must compute resolvedLevel reactively');
assert.ok(subViewSrc.includes('@Computed\n  get menuRows('), 'MobileMenuSubView must compute menuRows reactively');
assert.ok(subViewSrc.includes('@Monitor("items")'), 'MobileMenuSubView must normalize subPath on items updates');
assert.equal(subViewSrc.includes('@Builder'), false, 'MobileMenuSubView must not hide ForEach inside pass-by-value @Builder');

const helpersSrc = sliceBetween(
  mobileSrc,
  'function flattenMenuGroups(',
  'function resolveMenuIconFilter(',
);
const { resolveMenuLevel, buildMobileMenuRows, estimateMobileMenuWidth } = new Function(
  stripTypeScriptTypes(helpersSrc) +
  '\nreturn { resolveMenuLevel, buildMobileMenuRows, estimateMobileMenuWidth };'
)();

const makeItems = (pinChecked, sortAz, includeSub = true) => {
  const list = [
    { id: 'pin', label: pinChecked ? 'Unpin' : 'Pin', svgKey: pinChecked ? '<svg id="b"/>' : '<svg id="a"/>', svgPixelMap: {}, checked: pinChecked, disabled: false, destructive: false, closeOnSelect: false, items: [], inline: false, singleSelection: false },
    {
      id: 'sort',
      label: 'Sort',
      disabled: false,
      destructive: false,
      closeOnSelect: true,
      inline: true,
      singleSelection: true,
      items: [
        { id: 'az', label: 'A-Z', checked: sortAz, disabled: false, destructive: false, closeOnSelect: false, items: [], inline: false, singleSelection: false },
        { id: 'za', label: 'Z-A', checked: !sortAz, disabled: false, destructive: false, closeOnSelect: false, items: [], inline: false, singleSelection: false },
      ],
    },
  ];
  if (includeSub) {
    list.push({
      id: 'more',
      label: 'More',
      disabled: false,
      destructive: false,
      closeOnSelect: true,
      inline: false,
      singleSelection: true,
      items: [
        { id: 'opt1', label: 'Opt 1', checked: sortAz, disabled: false, destructive: false, closeOnSelect: false, items: [], inline: false, singleSelection: false },
        { id: 'opt2', label: 'Opt 2', checked: !sortAz, disabled: false, destructive: false, closeOnSelect: false, items: [], inline: false, singleSelection: false },
      ],
    });
  }
  return list;
};

const rootBefore = buildMobileMenuRows(resolveMenuLevel('Actions', makeItems(false, true), false, []));
const rootAfter = buildMobileMenuRows(resolveMenuLevel('Actions', makeItems(true, false), false, []));
const pinBefore = rootBefore.find((r) => r.kind === 'item' && r.item.id === 'pin');
const pinAfter = rootAfter.find((r) => r.kind === 'item' && r.item.id === 'pin');
assert.notEqual(pinBefore.key, pinAfter.key, 'flat row key must change when checked/label changes');
const azBefore = rootBefore.find((r) => r.kind === 'item' && r.item.id === 'az');
const azAfter = rootAfter.find((r) => r.kind === 'item' && r.item.id === 'az');
assert.notEqual(azBefore.key, azAfter.key, 'flat row key must change when radio checked changes');

// Swapping SVG content while keeping label/id/pixelMap-presence identical must change key.
const svgA = buildMobileMenuRows(resolveMenuLevel(undefined, [
  { id: 'ico', label: 'Same', svgKey: '<svg>1</svg>', svgPixelMap: {}, disabled: false, destructive: false, closeOnSelect: false, items: [], inline: false, singleSelection: false },
], false, []));
const svgB = buildMobileMenuRows(resolveMenuLevel(undefined, [
  { id: 'ico', label: 'Same', svgKey: '<svg>2</svg>', svgPixelMap: {}, disabled: false, destructive: false, closeOnSelect: false, items: [], inline: false, singleSelection: false },
], false, []));
assert.notEqual(svgA[0].key, svgB[0].key, 'swapping SVG markup must produce a distinct row key');

// Colon-bearing id/label pairs must not collide in JSON-encoded keys.
const colonRows = buildMobileMenuRows(resolveMenuLevel(undefined, [
  { id: 'a:b', label: 'c', disabled: false, destructive: false, closeOnSelect: true, items: [], inline: false, singleSelection: false },
  { id: 'a', label: 'b:c', disabled: false, destructive: false, closeOnSelect: true, items: [], inline: false, singleSelection: false },
], false, []));
assert.notEqual(
  JSON.parse(colonRows[0].key)[4],
  JSON.parse(colonRows[1].key)[4],
  'JSON row key must prevent delimiter collisions',
);

// Submenu drill-down stays on submenu across live updates, never rebinds removed named ID by label.
const subPath = [{ id: 'more', label: 'More', index: 3 }];
const subBefore = resolveMenuLevel('Actions', makeItems(false, true, true), false, subPath);
assert.equal(subBefore.activePath.length, 1);
assert.equal(subBefore.backLabel, 'More');
assert.equal(subBefore.singleSelection, true);
const subRowsBefore = buildMobileMenuRows(subBefore);
assert.equal(subRowsBefore[0].kind, 'back');
const subAfter = resolveMenuLevel('Actions', makeItems(false, false, true), false, subPath);
const subRowsAfter = buildMobileMenuRows(subAfter);
assert.notEqual(
  subRowsBefore.find((r) => r.item && r.item.id === 'opt1').key,
  subRowsAfter.find((r) => r.item && r.item.id === 'opt1').key,
);
const subRemoved = resolveMenuLevel('Actions', makeItems(false, false, false), false, subPath);
assert.equal(subRemoved.activePath.length, 0, 'removed submenu must cleanly fall back to root');

const subDifferentIdSameLabel = resolveMenuLevel('Actions', [
  {
    id: 'other-more',
    label: 'More',
    disabled: false,
    destructive: false,
    closeOnSelect: true,
    inline: false,
    singleSelection: false,
    items: [
      { id: 'x', label: 'X', disabled: false, destructive: false, closeOnSelect: true, items: [], inline: false, singleSelection: false },
    ],
  },
], false, subPath);
assert.equal(
  subDifferentIdSameLabel.activePath.length,
  0,
  'removed named submenu ID must not silently rebind to a different submenu sharing its label',
);

// Anonymous submenus sharing the same label across two inline sections ("Alpha" vs "Beta")
// must stay bound to their own section when rows are prepended or inserted, and truncate when ambiguous.
const anonItem = (id, label, items = [], inline = false) => ({
  id,
  label,
  disabled: false,
  destructive: false,
  closeOnSelect: true,
  items,
  inline,
  singleSelection: false,
});
const makeTwoSectionMenu = (prependUndo, insertInsideBeta) => {
  const list = [];
  if (prependUndo) list.push(anonItem('undo', 'Undo'));
  list.push(anonItem('Alpha', 'Alpha', [anonItem('', 'More', [anonItem('AlphaChoice', 'Pin')])], true));
  const betaChildren = [];
  if (insertInsideBeta) betaChildren.push(anonItem('added', 'Added'));
  betaChildren.push(anonItem('', 'More', [anonItem('BetaChoice', 'Pin')]));
  list.push(anonItem('Beta', 'Beta', betaChildren, true));
  return list;
};
const initialTwoRows = buildMobileMenuRows(resolveMenuLevel('Which', makeTwoSectionMenu(false, false), false, []));
const betaMoreRow = initialTwoRows.filter((r) => r.kind === 'item' && r.label === 'More')[1];
assert.ok(betaMoreRow && betaMoreRow.sectionKey.includes('Beta'));
const betaStep = [{ id: '', label: 'More', index: betaMoreRow.stepIndex, sectionKey: betaMoreRow.sectionKey }];
const betaAfterPrepend = resolveMenuLevel('Which', makeTwoSectionMenu(true, false), false, betaStep);
assert.equal(betaAfterPrepend.activePath.length, 1);
assert.equal(betaAfterPrepend.items[0].id, 'BetaChoice', 'prepending row above sections must not jump Beta->More to Alpha->More');
const betaAfterInsert = resolveMenuLevel('Which', makeTwoSectionMenu(false, true), false, betaStep);
assert.equal(betaAfterInsert.activePath.length, 1);
assert.equal(betaAfterInsert.items[0].id, 'BetaChoice', 'inserting row inside Beta must keep Beta->More bound');
const ambiguousSameSection = resolveMenuLevel('Which', [
  anonItem('Beta', 'Beta', [
    anonItem('', 'More', [anonItem('B1', 'One')]),
    anonItem('', 'More', [anonItem('B2', 'Two')]),
  ], true),
], false, betaStep);
assert.equal(ambiguousSameSection.activePath.length, 0, 'ambiguous duplicate anonymous submenus in same section must truncate to parent');

// resolvePopupSurfaceColor resolves system dark mode when ThemeColorMode.SYSTEM is active.
const tabBarSrc = fs.readFileSync('arkts/src/main/ets/core/NativeTabBar.ets', 'utf8');
const surfaceColorStart = tabBarSrc.indexOf('export function resolvePopupSurfaceColor(');
const surfaceColorEnd = tabBarSrc.indexOf('export function rasterizeSvgPixelMap(', surfaceColorStart);
assert.ok(surfaceColorStart >= 0 && surfaceColorEnd > surfaceColorStart);
const resolvePopupSurfaceColor = new Function(
  'ThemeColorMode',
  'resourceManager',
  stripTypeScriptTypes(
    tabBarSrc.slice(surfaceColorStart, surfaceColorEnd).replace('export function ', 'function ')
  ) + '\nreturn resolvePopupSurfaceColor;'
)({ SYSTEM: 0, LIGHT: 1, DARK: 2 }, { ColorMode: { DARK: 0, LIGHT: 1 } });
const fakeUiWithSysMode = (sysMode) => ({
  getHostContext: () => ({ resourceManager: { getConfigurationSync: () => ({ colorMode: sysMode }) } }),
});
assert.equal(resolvePopupSurfaceColor(fakeUiWithSysMode(0), 0), '#e62c2c2e', 'SYSTEM in dark mode must use dark popup surface');
assert.equal(resolvePopupSurfaceColor(fakeUiWithSysMode(1), 0), '#f2ffffff', 'SYSTEM in light mode must use light popup surface');
assert.equal(resolvePopupSurfaceColor(fakeUiWithSysMode(1), 2), '#e62c2c2e', 'explicit DARK must use dark popup surface');
assert.equal(resolvePopupSurfaceColor(fakeUiWithSysMode(0), 1), '#f2ffffff', 'explicit LIGHT must use light popup surface');

const w = estimateMobileMenuWidth(subBefore);
assert.ok(w >= 188 && w <= 320, 'menu width must stay clamped to [188, 320]');

// 2. NativeViews.ets: ViewMenuContent must not use Menu/MenuItem/MenuItemGroup,
//    must keep .focusable(false) + MENU_ITEM accessibility role, and ViewEntry must present
//    the floating selection toolbar via non-modal openPopup (mask:false, autoCancel:false,
//    focusable:false) so outside taps (e.g. buttons & selection handles) pass through cleanly,
//    while handling appeared/disappeared, frame.isAttached, in-place updatePopup, closing race,
//    103303 recovery, and single ComponentContent disposal.
const viewsSrc = fs.readFileSync('arkts/src/main/ets/core/NativeViews.ets', 'utf8');
const viewMenuSrc = sliceBetween(viewsSrc, 'struct ViewMenuContent {', '@Builder\nfunction menuContent(');
assert.equal(/\bMenu\s*\(/.test(viewMenuSrc), false, 'ViewMenuContent must not call Menu()');
assert.equal(/\bMenuItem\s*\(/.test(viewMenuSrc), false, 'ViewMenuContent must not call MenuItem()');
assert.equal(/\bMenuItemGroup\s*\(/.test(viewMenuSrc), false, 'ViewMenuContent must not call MenuItemGroup()');
assert.ok(viewMenuSrc.includes('.accessibilityRole(AccessibilityRoleType.MENU_ITEM)'));
assert.ok(viewMenuSrc.includes('.focusable(false)'));
assert.ok(viewsSrc.includes('.onDisAppear((): void => {\n    params.entry.disappeared();'));

const ViewMenuRuntime = new Function(
  'ThemeColorMode',
  'Placement',
  'BlurStyle',
  'DismissReason',
  'resolvePopupSurfaceColor',
  'ComponentContent',
  'wrapBuilder',
  'menuContent',
  stripTypeScriptTypes(
    'class ViewMenuHost {\n' +
    sliceBetween(viewsSrc, '  appeared(): void {', '  focusLeafAppeared(): void {') +
    sliceBetween(viewsSrc, '  private syncMenu(): void {', '  dispose(') +
    '\n}'
  ) + '\nreturn ViewMenuHost;'
)(
  { SYSTEM: 0, LIGHT: 1, DARK: 2 },
  { TopLeft: 0 },
  { COMPONENT_ULTRA_THICK: 1 },
  { PRESS_BACK: 0, TOUCH_OUTSIDE: 1 },
  resolvePopupSurfaceColor,
  class FakeMenuContent {
    constructor(_ui, _b, params) { this.params = params; this.updates = []; this.disposeCount = 0; }
    update(next) { this.params = next; this.updates.push(next); }
    dispose() { this.disposeCount += 1; }
  },
  (fn) => fn,
  () => {},
);

(async () => {
  const flush = () => new Promise((r) => setTimeout(r, 0));

  const openCalls = [];
  const updatePopupCalls = [];
  const closeCalls = [];
  const viewActions = [];
  let frameAttached = false;
  let nextUpdateError = null;
  let hostColorMode = 1;

  const host = Object.assign(new ViewMenuRuntime(), {
    closed: false,
    appearedReady: false,
    focusPending: false,
    focusLeafReady: false,
    menuLease: undefined,
    state: { settings: { targetId: 9, menu: { generation: 1, visible: true, x: 10, y: 20, items: [{ kind: 'action', name: 'select-all', label: 'Select All', enabled: true }] } } },
    get settings() { return this.state.settings; },
    context: {
      isActive: () => true,
      colorMode: () => hostColorMode,
      viewAction: (e) => { viewActions.push(e); return true; },
    },
    menus: {
      retire: (_lease, opening, closeFn, disposeFn) => {
        opening.then(closeFn).finally(disposeFn);
      },
    },
    pruneMenuIcons: () => {},
    releaseMenuIcons: () => {},
    focusTargetNode: () => ({ getUniqueId: () => 77, isAttached: () => frameAttached }),
    node: { getFrameNode: () => ({ getUniqueId: () => 77, isAttached: () => frameAttached }) },
    viewId: () => 'nsh-view-9',
    viewUIContext: () => ({
      getFocusController: () => ({ requestFocus: () => {} }),
      getPromptAction: () => ({
        openPopup: (content, target, opts) => { openCalls.push({ content, target, opts }); return Promise.resolve(); },
        updatePopup: (content, opts, partial) => {
          updatePopupCalls.push({ content, opts, partial });
          if (nextUpdateError) {
            const err = nextUpdateError;
            nextUpdateError = null;
            return Promise.reject(err);
          }
          return Promise.resolve();
        },
        closePopup: (content) => { closeCalls.push(content); return Promise.resolve(); },
      }),
    }),
  });

  // 1) Before appeared(), syncMenu() defers openPopup.
  host.syncMenu();
  assert.equal(openCalls.length, 0, 'openPopup must not run before appeared()');

  // 2) While frame.isAttached() is false, openPopup is skipped cleanly.
  host.appeared();
  assert.equal(openCalls.length, 0, 'detached frame must not call openPopup');

  // 3) Once frame is attached, appeared() opens a non-modal floating popup once.
  frameAttached = true;
  host.appeared();
  assert.equal(openCalls.length, 1, 'appeared() must open pending selection popup');
  assert.equal(openCalls[0].opts.mask, false, 'selection popup must be non-modal (mask:false)');
  assert.equal(openCalls[0].opts.autoCancel, false, 'selection popup must not intercept outside taps');
  assert.equal(openCalls[0].opts.focusable, false, 'selection popup must not steal wrapper focus');
  assert.equal(host.menuLease.generation, 1);

  // 4) SelectAll bumps generation (1 -> 2) and shifts anchor (10,20 -> 4,12): updates in-place.
  host.state.settings.menu = {
    generation: 2,
    visible: true,
    x: 4,
    y: 12,
    items: [
      { kind: 'action', name: 'copy', label: 'Copy', enabled: true },
      { kind: 'action', name: 'select-all', label: 'Select All', enabled: false },
    ],
  };
  host.syncMenu();
  assert.equal(openCalls.length, 1, 'in-place update must not reopen popup');
  assert.equal(closeCalls.length, 0, 'in-place update must not close popup');
  assert.equal(host.menuLease.generation, 2);
  assert.equal(host.menuLease.content.updates.length, 1);
  assert.equal(host.action('copy', 'menu', 2), true);
  assert.equal(viewActions[viewActions.length - 1].action, 'copy');
  await flush();
  assert.equal(updatePopupCalls.length, 1, 'moved popup must call promptAction.updatePopup');
  assert.deepEqual(updatePopupCalls[0].opts.offset, { x: 4, y: 12 });
  assert.equal(updatePopupCalls[0].partial, true);
  assert.equal(host.menuLease.appliedX, 4);
  assert.equal(host.menuLease.appliedY, 12);

  // 4b) Theme switch (LIGHT -> DARK) without moving (x, y) must still update popupColor via updatePopup.
  hostColorMode = 2;
  host.syncMenu();
  await flush();
  assert.equal(updatePopupCalls.length, 2, 'theme change without anchor move must call updatePopup');
  assert.equal(updatePopupCalls[1].opts.popupColor, '#e62c2c2e');
  hostColorMode = 1;

  // 5) onWillDismiss PRESS_BACK marks closing; same-generation anchor refresh during exit animation
  //    MUST NOT reopen the popup, while a newer generation (gen 3) still opens cleanly.
  let dismissedByTouch = false;
  openCalls[0].opts.onWillDismiss({ reason: 1, dismiss: () => { dismissedByTouch = true; } });
  assert.equal(dismissedByTouch, false, 'TOUCH_OUTSIDE must not dismiss selection popup');
  let dismissedByBack = false;
  const gen2Content = openCalls[0].content;
  openCalls[0].opts.onWillDismiss({ reason: 0, dismiss: () => { dismissedByBack = true; } });
  assert.equal(dismissedByBack, true, 'PRESS_BACK must dismiss selection popup');
  // Same-generation refresh (e.g. layout/scroll shift before onStateChange arrives) must be ignored.
  host.state.settings.menu = {
    generation: 2,
    visible: true,
    x: 8,
    y: 16,
    items: [{ kind: 'action', name: 'copy', label: 'Copy', enabled: true }],
  };
  host.syncMenu();
  assert.equal(openCalls.length, 1, 'same-generation refresh during Back dismissal must not reopen popup');
  assert.equal(gen2Content.disposeCount, 0, 'closing lease must stay until onStateChange completes');
  // Now a genuinely newer generation (gen 3) replaces the closing gen 2 lease cleanly.
  host.state.settings.menu = {
    generation: 3,
    visible: true,
    x: 20,
    y: 30,
    items: [{ kind: 'action', name: 'copy', label: 'Copy', enabled: true }],
  };
  host.syncMenu();
  assert.equal(openCalls.length, 2, 'gen 3 must open a fresh popup when gen 2 is closing');
  assert.equal(host.menuLease.generation, 3);
  const gen3Lease = host.menuLease;
  const actionsBeforeOldDisappear = viewActions.length;
  openCalls[0].opts.onStateChange({ isVisible: false });
  await flush();
  assert.equal(host.menuLease, gen3Lease, 'old onStateChange must not clear active gen 3 lease');
  assert.equal(viewActions.length, actionsBeforeOldDisappear, 'old gen 2 dismiss must be ignored while gen 3 is active');
  assert.equal(gen2Content.disposeCount, 1, 'gen 2 ComponentContent must be disposed exactly once');

  // 6) updatePopup 103303 error (popup missing) must retire stale lease and cleanly reopen at new coords.
  nextUpdateError = { code: 103303, message: 'popup does not exist' };
  const gen3Content = openCalls[1].content;
  host.state.settings.menu = {
    generation: 4,
    visible: true,
    x: 50,
    y: 60,
    items: [{ kind: 'action', name: 'copy', label: 'Copy', enabled: true }],
  };
  host.syncMenu();
  await flush();
  assert.equal(openCalls.length, 3, '103303 updatePopup failure must reopen popup');
  assert.equal(gen3Content.disposeCount, 1, 'stale gen 3 content must be disposed on 103303 recovery');
  assert.equal(host.menuLease.appliedX, 50);
  assert.equal(host.menuLease.appliedY, 60);

  // 7) Normal dismissal via onStateChange({ isVisible: false }) disposes ComponentContent once and emits menu-dismiss for gen 4.
  const gen4Content = openCalls[2].content;
  openCalls[2].opts.onStateChange({ isVisible: false });
  await flush();
  assert.equal(host.menuLease, undefined);
  assert.equal(gen4Content.disposeCount, 1, 'dismissed ComponentContent must be disposed once');
  assert.equal(viewActions[viewActions.length - 1].kind, 'menu-dismiss');
  assert.equal(viewActions[viewActions.length - 1].generation, 4);

  // 8) disappeared() resets appearedReady and retires active popup; syncMenu() waits for next appeared().
  host.state.settings.menu = {
    generation: 5,
    visible: true,
    x: 1,
    y: 2,
    items: [{ kind: 'action', name: 'copy', label: 'Copy', enabled: true }],
  };
  host.syncMenu();
  assert.equal(openCalls.length, 4);
  const gen5Content = openCalls[3].content;
  host.disappeared();
  await flush();
  assert.equal(host.menuLease, undefined);
  assert.equal(gen5Content.disposeCount, 1);
  host.syncMenu();
  assert.equal(openCalls.length, 4, 'syncMenu after disappeared() must defer until next appeared()');
})().catch((err) => {
  console.error(err);
  process.exit(1);
});
"#;

    let output = std::process::Command::new("node")
        .arg("-e")
        .arg(script)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("run node for phone menu & selection fixes");
    assert!(
        output.status.success(),
        "phone menu & selection contract test failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}
