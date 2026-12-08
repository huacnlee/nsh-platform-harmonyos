//! Geometry helpers for keeping a focused input clear of the software keyboard.

/// Clearance kept between a focused input's bottom edge and the top of the
/// software keyboard (in surface vp), matching the iOS backend.
pub(crate) const KEYBOARD_MARGIN_VP: f32 = 12.0;

/// Minimum pan difference (in vp) before updating the container's translation.
pub(crate) const PAN_EPSILON_VP: f32 = 0.5;

/// Extra bottom inset needed on a scroll view whose bottom edge sits at
/// `scroll_bottom` when the software keyboard top is at `keyboard_top`.
pub(crate) fn scroll_keyboard_inset(scroll_bottom: f32, keyboard_top: f32) -> f32 {
    if !scroll_bottom.is_finite() || !keyboard_top.is_finite() {
        return 0.0;
    }
    (scroll_bottom - keyboard_top).max(0.0)
}

/// Vertical scroll delta (positive scrolls down to move content up) needed so
/// `[input_top, input_bottom]` sits within `[visible_top, visible_bottom]`
/// with `margin` clearance.
pub(crate) fn scroll_reveal_delta(
    visible_top: f32,
    visible_bottom: f32,
    input_top: f32,
    input_bottom: f32,
    margin: f32,
) -> f32 {
    if !visible_top.is_finite()
        || !visible_bottom.is_finite()
        || !input_top.is_finite()
        || !input_bottom.is_finite()
        || !margin.is_finite()
    {
        return 0.0;
    }
    let visible_height = visible_bottom - visible_top;
    if visible_height <= 0.0 || input_bottom <= input_top {
        return 0.0;
    }
    let margin = margin.max(0.0);
    let target_top = input_top - margin;
    let target_bottom = input_bottom + margin;
    if target_top >= visible_top && target_bottom <= visible_bottom {
        return 0.0;
    }
    if target_bottom - target_top > visible_height {
        // Input plus margins is taller than the visible band: bring the top
        // edge in if scrolled above, else scroll down without pushing the top
        // edge past `visible_top`.
        if input_top < visible_top {
            input_top - visible_top
        } else if input_bottom > visible_bottom {
            (input_bottom - visible_bottom).min(input_top - visible_top)
        } else {
            0.0
        }
    } else if target_bottom > visible_bottom {
        target_bottom - visible_bottom
    } else {
        target_top - visible_top
    }
}

/// Upward pan distance (in vp) needed for a focused input outside any scroll
/// view whose unpanned bottom edge sits at `unpanned_input_bottom`.
pub(crate) fn pan_shift(
    unpanned_input_bottom: f32,
    keyboard_top: f32,
    keyboard_height: f32,
    margin: f32,
) -> f32 {
    if !unpanned_input_bottom.is_finite()
        || !keyboard_top.is_finite()
        || !keyboard_height.is_finite()
        || !margin.is_finite()
        || keyboard_height <= 0.0
    {
        return 0.0;
    }
    (unpanned_input_bottom + margin.max(0.0) - keyboard_top).clamp(0.0, keyboard_height)
}

/// Returns whether a container's pan translation should be updated from
/// `current_shift` to `next_shift`.
pub(crate) fn should_update_pan(current_shift: f32, next_shift: f32) -> bool {
    (current_shift - next_shift).abs() > PAN_EPSILON_VP
        || (next_shift == 0.0 && current_shift != 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scroll_inset_measures_only_covered_bottom_band() {
        assert_eq!(scroll_keyboard_inset(820.0, 490.0), 330.0);
        assert_eq!(scroll_keyboard_inset(450.0, 490.0), 0.0);
        assert_eq!(scroll_keyboard_inset(490.0, 490.0), 0.0);
        assert_eq!(scroll_keyboard_inset(f32::NAN, 490.0), 0.0);
    }

    #[test]
    fn scroll_reveal_delta_scrolls_covered_bottom_input_above_keyboard() {
        // Issue #68 reproducer: <View height=700 /><OtpInput height=48 /> inside Scroll
        assert_eq!(
            scroll_reveal_delta(0.0, 490.0, 700.0, 748.0, KEYBOARD_MARGIN_VP),
            270.0
        );
        // Partially covered by keyboard
        assert_eq!(
            scroll_reveal_delta(0.0, 490.0, 460.0, 508.0, KEYBOARD_MARGIN_VP),
            30.0
        );
    }

    #[test]
    fn scroll_reveal_delta_preserves_visible_input_and_reveals_top_overflow() {
        // Already clear of top and keyboard with margin
        assert_eq!(
            scroll_reveal_delta(0.0, 490.0, 100.0, 148.0, KEYBOARD_MARGIN_VP),
            0.0
        );
        // Scrolled past the top edge of the scroll view
        assert_eq!(
            scroll_reveal_delta(0.0, 490.0, -80.0, -32.0, KEYBOARD_MARGIN_VP),
            -92.0
        );
    }

    #[test]
    fn scroll_reveal_delta_clamps_tall_multiline_inputs_without_hiding_top() {
        // Input taller than visible area: scrolls down only until its top meets visible_top
        assert_eq!(
            scroll_reveal_delta(0.0, 490.0, 50.0, 700.0, KEYBOARD_MARGIN_VP),
            50.0
        );
        // Tall input already above top: scrolls back up to visible_top
        assert_eq!(
            scroll_reveal_delta(0.0, 490.0, -40.0, 610.0, KEYBOARD_MARGIN_VP),
            -40.0
        );
        // Degenerate or invisible scroll band
        assert_eq!(
            scroll_reveal_delta(500.0, 490.0, 700.0, 748.0, KEYBOARD_MARGIN_VP),
            0.0
        );
    }

    #[test]
    fn pan_shift_clamps_to_keyboard_height_and_handles_clear_inputs() {
        // Input clear of keyboard
        assert_eq!(pan_shift(400.0, 490.0, 330.0, KEYBOARD_MARGIN_VP), 0.0);
        // Input partially covered
        assert_eq!(pan_shift(740.0, 490.0, 330.0, KEYBOARD_MARGIN_VP), 262.0);
        // Input at very bottom: never pans more than keyboard_height
        assert_eq!(pan_shift(820.0, 490.0, 330.0, KEYBOARD_MARGIN_VP), 330.0);
        // Keyboard hidden
        assert_eq!(pan_shift(820.0, 820.0, 0.0, KEYBOARD_MARGIN_VP), 0.0);
    }

    #[test]
    fn should_update_pan_always_allows_exact_reset_to_zero() {
        assert!(!should_update_pan(100.0, 100.3));
        assert!(should_update_pan(100.0, 101.0));
        assert!(should_update_pan(0.2, 0.0));
        assert!(!should_update_pan(0.0, 0.0));
    }
}
