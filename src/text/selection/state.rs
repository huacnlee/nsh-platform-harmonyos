//! UI-owned selection state and menu generations, with no native handles.
use std::cell::{Cell, RefCell};

#[derive(Default)]
pub(crate) struct State {
    pub(crate) handles: Cell<[bool; 2]>,
    pub(crate) range: Cell<Option<(usize, usize)>>,
    pub(crate) menu: Cell<bool>,
    pub(crate) desktop: Cell<bool>,
    pub(crate) generation: Cell<u32>,
    pub(crate) geometry: RefCell<super::layout::Geometry>,
}
impl State {
    pub(crate) fn invalidate_menu(&self) {
        self.generation
            .set(self.generation.get().wrapping_add(1).max(1));
    }
    /// Lifting the long-press contact keeps the callbacks of its visible menu valid.
    pub(crate) fn open_menu(&self, selected: bool) -> bool {
        if !selected || self.menu.replace(true) {
            return false;
        }
        self.invalidate_menu();
        true
    }
}

/// What a deactivating node should do with its selection state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DeactivateAction {
    /// Highlighted child member only: clear its local highlight without
    /// disturbing the area's `SelectionModel`.
    ClearLocal,
    /// Selection owner inside a still-active selectable container: re-home the
    /// `selection_area` onto the container root so virtualized document
    /// selections survive scrolling an endpoint row out of view.
    RehomeToAreaRoot,
    /// Standalone owner or container itself deactivating: clear the whole
    /// selection.
    ClearAll,
}

pub(crate) fn deactivate_action(
    keep_anchor: bool,
    owns_area: bool,
    can_rehome_to_area_root: bool,
) -> DeactivateAction {
    if !owns_area {
        DeactivateAction::ClearLocal
    } else if keep_anchor && can_rehome_to_area_root {
        DeactivateAction::RehomeToAreaRoot
    } else {
        DeactivateAction::ClearAll
    }
}

/// Normalizes a desktop window ID so a `<Window>` hosted inside the main
/// application window compares equal to `ROOT_ID`.
pub(crate) fn normalize_desktop_window(
    window: nsh_core::NodeId,
    hosted_main_window: Option<nsh_core::NodeId>,
) -> nsh_core::NodeId {
    if hosted_main_window == Some(window) {
        nsh_core::ROOT_ID
    } else {
        window
    }
}

/// Returns whether a selection owner belongs to `target_window` and has an
/// active non-empty selection visible in the tree.
pub(crate) fn selection_matches_window(
    visible: bool,
    has_selection: bool,
    selection_window: nsh_core::NodeId,
    target_window: nsh_core::NodeId,
    hosted_main_window: Option<nsh_core::NodeId>,
) -> bool {
    visible
        && has_selection
        && normalize_desktop_window(selection_window, hosted_main_window)
            == normalize_desktop_window(target_window, hosted_main_window)
}

/// Resolves the active window and whether `focus_node` / `candidate_input`
/// belong to that active window so stale focus/input from another window cannot
/// steal desktop menu-bar or context-menu edit roles.
pub(crate) fn resolve_desktop_menu_window(
    context_target_window: Option<nsh_core::NodeId>,
    focused_subwindow: Option<nsh_core::NodeId>,
    main_window_focused: bool,
    focus_node_window: Option<nsh_core::NodeId>,
    candidate_input_window: Option<nsh_core::NodeId>,
    hosted_main_window: Option<nsh_core::NodeId>,
) -> (nsh_core::NodeId, bool, bool) {
    let active_window = context_target_window
        .or(focused_subwindow)
        .or_else(|| main_window_focused.then_some(nsh_core::ROOT_ID))
        .or(focus_node_window)
        .or(candidate_input_window)
        .unwrap_or(nsh_core::ROOT_ID);
    let norm_active = normalize_desktop_window(active_window, hosted_main_window);
    let focus_in_window = focus_node_window
        .is_some_and(|w| normalize_desktop_window(w, hosted_main_window) == norm_active);
    let input_in_window = candidate_input_window
        .is_some_and(|w| normalize_desktop_window(w, hosted_main_window) == norm_active);
    (active_window, focus_in_window, input_in_window)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_visible_menu_keeps_its_generation_until_dismissed_or_selection_changes() {
        let state = State::default();
        assert!(!state.open_menu(state.range.get().is_some()));
        state.range.set(Some((0, 5)));
        assert!(state.open_menu(state.range.get().is_some()));
        let shown = state.generation.get();
        assert!(!state.open_menu(state.range.get().is_some()));
        assert_eq!(state.generation.get(), shown);
        state.menu.set(false);
        assert!(state.open_menu(state.range.get().is_some()));
        assert_ne!(state.generation.get(), shown);
        let reopened = state.generation.get();
        state.invalidate_menu();
        assert_ne!(state.generation.get(), reopened);
        state.generation.set(u32::MAX);
        state.invalidate_menu();
        assert_eq!(state.generation.get(), 1);
    }

    #[test]
    fn selection_document_survives_unmounting_middle_and_endpoint_rows() {
        use nsh_core::{
            Bounds, Point, Points, Size,
            selection::{DocumentLine, SelectionDocument, SelectionModel, SelectionTexts},
        };
        use std::sync::Arc;

        struct DocTexts {
            doc: SelectionDocument,
            rows: Vec<(u64, u32, &'static str, f32)>,
        }
        impl SelectionTexts for DocTexts {
            fn len(&self) -> usize {
                self.rows.len()
            }
            fn content(&self, i: usize) -> &str {
                self.rows[i].2
            }
            fn frame(&self, i: usize) -> Bounds<Points> {
                Bounds::new(
                    Point::new(Points(0.0), Points(self.rows[i].3)),
                    Size::new(Points(200.0), Points(20.0)),
                )
            }
            fn offset_at(&self, i: usize, point: Point<Points>) -> u32 {
                let len = self.rows[i].2.encode_utf16().count() as u32;
                if point.x.0 <= 1.0 { 0 } else { len }
            }
            fn key(&self, i: usize) -> u64 {
                self.rows[i].0
            }
            fn document(&self) -> Option<SelectionDocument> {
                Some(self.doc.clone())
            }
            fn document_line(&self, i: usize) -> Option<u32> {
                Some(self.rows[i].1)
            }
        }

        let source: Arc<str> = Arc::from("alpha\nbeta\ngamma");
        let doc = SelectionDocument::new(
            vec![source],
            vec![
                DocumentLine {
                    id: 0,
                    key: 0,
                    source: 0,
                    start: 0,
                    end: 5,
                },
                DocumentLine {
                    id: 1,
                    key: 1,
                    source: 0,
                    start: 6,
                    end: 10,
                },
                DocumentLine {
                    id: 2,
                    key: 2,
                    source: 0,
                    start: 11,
                    end: 16,
                },
            ],
        );

        let all_rows = DocTexts {
            doc: doc.clone(),
            rows: vec![
                (101, 0, "alpha", 0.0),
                (102, 1, "beta", 20.0),
                (103, 2, "gamma", 40.0),
            ],
        };

        // Start selection on endpoint row 101 and drag across rows 102 and 103.
        let mut model = SelectionModel::new();
        model.press(&all_rows, Point::new(Points(0.0), Points(10.0)), 1, false);
        model.drag(&all_rows, Point::new(Points(150.0), Points(50.0)));
        assert!(!model.is_empty());
        assert_eq!(model.text(&all_rows), "alpha\nbeta\ngamma");

        // 1. Middle row 102 deactivates: it is a non-owner member -> ClearLocal only.
        assert_eq!(
            deactivate_action(false, false, true),
            DeactivateAction::ClearLocal
        );
        let without_middle = DocTexts {
            doc: doc.clone(),
            rows: vec![(101, 0, "alpha", 0.0), (103, 2, "gamma", 40.0)],
        };
        model.texts_changed(&without_middle);
        assert!(!model.is_empty());
        assert_eq!(model.text(&without_middle), "alpha\nbeta\ngamma");
        assert_eq!(model.ranges(&without_middle), vec![(0, 0..5), (1, 0..5)]);

        // 2. Endpoint owner row 101 deactivates while container stays active -> RehomeToAreaRoot.
        assert_eq!(
            deactivate_action(true, true, true),
            DeactivateAction::RehomeToAreaRoot
        );
        let without_endpoint = DocTexts {
            doc: doc.clone(),
            rows: vec![(103, 2, "gamma", 40.0)],
        };
        model.texts_changed(&without_endpoint);
        assert!(!model.is_empty());
        assert_eq!(model.text(&without_endpoint), "alpha\nbeta\ngamma");
        assert_eq!(model.ranges(&without_endpoint), vec![(0, 0..5)]);

        // 3. Pressed desktop anchor row (collapsed before 4px drag) still re-homes onto active container.
        assert_eq!(
            deactivate_action(true, true, true),
            DeactivateAction::RehomeToAreaRoot
        );

        // 4. Container itself deactivating -> ClearAll.
        assert_eq!(
            deactivate_action(true, true, false),
            DeactivateAction::ClearAll
        );
        // Non-retained empty owner deactivating -> ClearAll.
        assert_eq!(
            deactivate_action(false, true, true),
            DeactivateAction::ClearAll
        );

        // 5. Desktop single-click anchor survives row unmount when backed by SelectionDocument,
        //    so a subsequent Shift+Click or Shift+Right/Ctrl+A extends from the unmounted anchor!
        let mut anchored = SelectionModel::new();
        anchored.press(&all_rows, Point::new(Points(0.0), Points(10.0)), 1, false);
        assert!(anchored.is_empty());
        // Keyboard extend from collapsed anchor on mounted rows works (Shift+Right / Ctrl+A).
        assert!(anchored.extend(
            &all_rows,
            nsh_core::selection::Movement::Character,
            nsh_core::selection::Direction::Forward,
        ));
        assert!(!anchored.is_empty());
        assert_eq!(anchored.text(&all_rows), "a");
        // Reset back to collapsed single-click anchor on row 101, then unmount row 101
        // (re-homed onto container via selection_deactivate / retained-unlink selection_refresh).
        anchored.press(&all_rows, Point::new(Points(0.0), Points(10.0)), 1, false);
        assert!(anchored.is_empty());
        anchored.texts_changed(&without_endpoint);
        assert!(anchored.is_empty());
        // Shift+Click on remaining mounted row 103 extends from unmounted row 101 to row 103.
        anchored.press(
            &without_endpoint,
            Point::new(Points(150.0), Points(50.0)),
            1,
            true,
        );
        assert!(!anchored.is_empty());
        assert_eq!(anchored.text(&without_endpoint), "alpha\nbeta\ngamma");

        // 6. Plain (non-document) text replacement ("Hello" -> "Goodbye") invalidates a collapsed
        //    anchor back to SelectionModel::default() so has_selection_anchor() becomes false.
        struct PlainTexts(Vec<(u64, &'static str)>);
        impl SelectionTexts for PlainTexts {
            fn len(&self) -> usize {
                self.0.len()
            }
            fn content(&self, i: usize) -> &str {
                self.0[i].1
            }
            fn frame(&self, _i: usize) -> Bounds<Points> {
                Bounds::new(
                    Point::new(Points(0.0), Points(0.0)),
                    Size::new(Points(200.0), Points(20.0)),
                )
            }
            fn offset_at(&self, i: usize, point: Point<Points>) -> u32 {
                let len = self.0[i].1.encode_utf16().count() as u32;
                if point.x.0 <= 1.0 { 0 } else { len }
            }
            fn key(&self, i: usize) -> u64 {
                self.0[i].0
            }
        }
        let hello = PlainTexts(vec![(501, "Hello")]);
        let goodbye = PlainTexts(vec![(501, "Goodbye")]);
        let empty = PlainTexts(vec![]);
        let mut plain = SelectionModel::new();
        // Click at offset 5 ("Hello" prefix), then replace text with "Goodbye" -> anchor invalidated.
        plain.press(&hello, Point::new(Points(150.0), Points(10.0)), 1, false);
        assert!(plain.is_empty());
        assert_ne!(plain, SelectionModel::default());
        plain.texts_changed(&goodbye);
        assert_eq!(plain, SelectionModel::default());
        // Click at offset 0, then unmount node 501 without SelectionDocument -> anchor invalidated.
        plain.press(&hello, Point::new(Points(0.0), Points(10.0)), 1, false);
        assert_ne!(plain, SelectionModel::default());
        plain.texts_changed(&empty);
        assert_eq!(plain, SelectionModel::default());
    }

    #[test]
    fn shift_click_extend_drops_mut_borrow_before_wrapper_read() {
        // Mirrors `Node::selection_press(..., extend: true)` where `update_wrapper`
        // calls `has_selection()` -> `selection_area.borrow()` after updating the area.
        let area: RefCell<Option<u32>> = RefCell::new(Some(1));
        let updated = {
            let mut slot = area.borrow_mut();
            if let Some(val) = slot.as_mut() {
                *val += 1;
                true
            } else {
                false
            }
        };
        assert!(updated);
        // Would panic with BorrowError if `slot` were still alive.
        assert_eq!(*area.borrow(), Some(2));
    }

    #[test]
    fn desktop_selection_menu_and_edit_roles_ignore_other_window_selection_and_input() {
        const WIN_A: nsh_core::NodeId = 10;
        const WIN_B: nsh_core::NodeId = 20;

        // Selection in Window A must NOT enable Copy in Window B's context menu or MenuRole::Copy.
        assert!(!selection_matches_window(true, true, WIN_A, WIN_B, None));
        assert!(selection_matches_window(true, true, WIN_A, WIN_A, None));
        assert!(!selection_matches_window(false, true, WIN_B, WIN_B, None));
        assert!(!selection_matches_window(true, false, WIN_B, WIN_B, None));

        // Hosted main window normalizes to ROOT_ID.
        assert!(selection_matches_window(
            true,
            true,
            WIN_A,
            nsh_core::ROOT_ID,
            Some(WIN_A)
        ));
        assert!(!selection_matches_window(
            true,
            true,
            WIN_A,
            WIN_B,
            Some(WIN_A)
        ));

        // When Window B is active, stale saved_focus / saved_input from Window A are filtered out.
        assert_eq!(
            resolve_desktop_menu_window(None, Some(WIN_B), false, Some(WIN_A), Some(WIN_A), None),
            (WIN_B, false, false)
        );
        // When main window is active, stale subwindow focus/input from Window A are filtered out.
        assert_eq!(
            resolve_desktop_menu_window(None, None, true, Some(WIN_A), Some(WIN_A), None),
            (nsh_core::ROOT_ID, false, false)
        );
        // When Window B is active and owns focus/input, both pass through.
        assert_eq!(
            resolve_desktop_menu_window(None, Some(WIN_B), false, Some(WIN_B), Some(WIN_B), None),
            (WIN_B, true, true)
        );
        // Round-13 Finding #8: context menu opened on selection in subwindow B while popup
        // unfocused subwindow B (focused_subwindow == None) MUST resolve WIN_B instead of ROOT_ID,
        // regardless of main_window_focused!
        assert_eq!(
            resolve_desktop_menu_window(Some(WIN_B), None, false, None, None, None),
            (WIN_B, false, false)
        );
        assert_eq!(
            resolve_desktop_menu_window(
                Some(WIN_B),
                None,
                true,
                Some(nsh_core::ROOT_ID),
                None,
                None
            ),
            (WIN_B, false, false)
        );
    }
}
