//! Pure NSH dialog and sheet presentation rules shared with host-side unit tests.

use nsh_core::{
    Color, DialogButton, DialogButtonStyle, ModalConfig, ModalPresentation, SheetDetent,
    color::Hsla,
};

/// Resolved ARGB theme colors for a custom-themed system alert or action sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DialogThemeColors {
    pub(crate) surface: Option<u32>,
    pub(crate) title: Option<u32>,
    pub(crate) message: Option<u32>,
    pub(crate) button: Option<u32>,
    pub(crate) destructive: Option<u32>,
}

/// The action Return/Enter chooses in an alert: the last `"default"` action
/// (`nsh_core::dialog_default_button`), never cancel or destructive.
pub(crate) fn default_button_index(buttons: &[DialogButton]) -> Option<usize> {
    nsh_core::dialog_default_button(buttons)
}

/// The button that receives initial keyboard focus in an alert without a text
/// field: the last `"default"` button, else the last `"cancel"` button, never
/// a `"destructive"` button.
pub(crate) fn initial_focus_button_index(buttons: &[DialogButton]) -> Option<usize> {
    default_button_index(buttons).or_else(|| {
        buttons
            .iter()
            .rposition(|button| button.style == DialogButtonStyle::Cancel)
    })
}

fn hsla_to_argb(hsla: Hsla) -> u32 {
    Color::from(hsla).0.rotate_right(8)
}

fn pick_token_hsla(tokens: &nsh_core::element::Tokens, names: &[&str], dark: bool) -> Option<Hsla> {
    names
        .iter()
        .find_map(|name| tokens.color(name))
        .map(|value| if dark { value.dark } else { value.light })
}

/// Resolves NSH dialog colors from the app's design tokens when the app has
/// customized its theme. Apps using the default NSH theme return `None` so
/// HarmonyOS keeps its native system dialog palette.
pub(crate) fn resolve_dialog_theme(
    tokens: Option<&nsh_core::element::Tokens>,
    dark: bool,
) -> Option<DialogThemeColors> {
    let tokens = tokens?;
    let themed = nsh_base::tokens_of(None).is_ok_and(|default| *tokens != default);
    if !themed {
        return None;
    }
    let surface_hsla = pick_token_hsla(tokens, &["popover", "card", "background"], dark);
    let title_hsla = pick_token_hsla(
        tokens,
        &["popover-foreground", "card-foreground", "foreground"],
        dark,
    );
    let message_hsla = pick_token_hsla(tokens, &["muted-foreground"], dark);
    let button_hsla = pick_token_hsla(tokens, &["primary"], dark).filter(|color| {
        // Keep system button accent if the theme's primary fails WCAG 3:1
        // against the alert surface (e.g. near-black primary on dark surface).
        surface_hsla.is_none_or(|surface| color.contrast_ratio(surface) >= 3.0)
    });
    let destructive_hsla = pick_token_hsla(tokens, &["destructive"], dark);
    let colors = DialogThemeColors {
        surface: surface_hsla.map(hsla_to_argb),
        title: title_hsla.map(hsla_to_argb),
        message: message_hsla.map(hsla_to_argb),
        button: button_hsla.map(hsla_to_argb),
        destructive: destructive_hsla.map(hsla_to_argb),
    };
    (colors.surface.is_some()
        || colors.title.is_some()
        || colors.message.is_some()
        || colors.button.is_some()
        || colors.destructive.is_some())
    .then_some(colors)
}

/// Computes the height of a [`SheetDetent`] in `room` (`screen - safe_top`) on
/// a window of height `screen`, matching `nsh-base`'s `Sheet` specification.
pub(crate) fn detent_height(detent: SheetDetent, room: f32, screen: f32) -> f32 {
    let room = room.max(0.0);
    let height = match detent {
        SheetDetent::Medium => screen * 0.5,
        SheetDetent::Large => room,
        SheetDetent::Height(h) => h.0,
        SheetDetent::Fraction(f) => room * f.0.clamp(0.0, 1.0),
    };
    height.clamp(0.0, room)
}

/// Resolves the `(width, height, undimmed)` presentation geometry of a native
/// `<Dialog>` / `<Modal>` in logical `vp`.
pub(crate) fn resolve_sheet_metrics(
    width: f32,
    height: f32,
    safe_top: f32,
    config: &ModalConfig,
) -> (f32, f32, bool) {
    match config.presentation {
        ModalPresentation::FullScreen => (width, height, true),
        ModalPresentation::PageSheet | ModalPresentation::FormSheet => {
            let max_w = if config.presentation == ModalPresentation::PageSheet {
                720.0
            } else {
                540.0
            };
            let target_w = width.min(max_w);
            if config.detents.is_empty() {
                let target_h = if config.presentation == ModalPresentation::PageSheet {
                    (height - safe_top - 24.0).max(0.0)
                } else {
                    (height - 32.0).clamp(0.0, 620.0)
                };
                return (target_w, target_h, false);
            }
            let room = (height - safe_top).max(0.0);
            let preferred = config
                .detent
                .or(config.default_detent)
                .filter(|d| config.detents.contains(d));
            let active = preferred.unwrap_or_else(|| {
                *config
                    .detents
                    .iter()
                    .min_by(|a, b| {
                        detent_height(**a, room, height)
                            .total_cmp(&detent_height(**b, room, height))
                    })
                    .expect("non-empty detents")
            });
            let active_h = detent_height(active, room, height);
            let undimmed = config
                .largest_undimmed_detent
                .filter(|d| config.detents.contains(d))
                .is_some_and(|limit| active_h <= detent_height(limit, room, height) + 0.5);
            (target_w, active_h, undimmed)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{
        element::{AdaptiveColor, Tokens},
        geometry::{Percentage, Points},
    };

    fn btn(text: &str, style: DialogButtonStyle) -> DialogButton {
        DialogButton {
            text: text.to_owned(),
            style,
        }
    }

    #[test]
    fn default_and_focus_button_indices_follow_nsh_spec() {
        // Last default button wins for both Return and initial focus.
        let buttons = vec![
            btn("Cancel", DialogButtonStyle::Cancel),
            btn("Draft", DialogButtonStyle::Default),
            btn("Save", DialogButtonStyle::Default),
        ];
        assert_eq!(default_button_index(&buttons), Some(2));
        assert_eq!(initial_focus_button_index(&buttons), Some(2));

        // Destructive-only + Cancel: Return chooses none; focus picks Cancel, never Destructive.
        let buttons = vec![
            btn("Cancel", DialogButtonStyle::Cancel),
            btn("Delete", DialogButtonStyle::Destructive),
        ];
        assert_eq!(default_button_index(&buttons), None);
        assert_eq!(initial_focus_button_index(&buttons), Some(0));

        // Default before Destructive: both pick Default.
        let buttons = vec![
            btn("Keep", DialogButtonStyle::Default),
            btn("Delete", DialogButtonStyle::Destructive),
        ];
        assert_eq!(default_button_index(&buttons), Some(0));
        assert_eq!(initial_focus_button_index(&buttons), Some(0));

        // Destructive only: neither Return nor initial focus auto-selects it.
        let buttons = vec![btn("Erase", DialogButtonStyle::Destructive)];
        assert_eq!(default_button_index(&buttons), None);
        assert_eq!(initial_focus_button_index(&buttons), None);
    }

    #[test]
    fn dialog_theme_ignores_default_tokens_and_applies_custom_theme() {
        let default = nsh_base::tokens_of(None).unwrap();
        assert_eq!(resolve_dialog_theme(Some(&default), false), None);
        assert_eq!(resolve_dialog_theme(Some(&default), true), None);
        assert_eq!(resolve_dialog_theme(None, false), None);

        let mut custom = Tokens::default();
        custom.set_color("popover", AdaptiveColor::rgb(0xffffff, 0x18181b));
        custom.set_color("popover-foreground", AdaptiveColor::rgb(0x111111, 0xfafafa));
        custom.set_color("muted-foreground", AdaptiveColor::rgb(0x666666, 0xa1a1aa));
        custom.set_color("primary", AdaptiveColor::rgb(0x2563eb, 0x60a5fa));
        custom.set_color("destructive", AdaptiveColor::rgb(0xdc2626, 0xf87171));

        let light = resolve_dialog_theme(Some(&custom), false).unwrap();
        assert_eq!(light.surface, Some(0xffffffff));
        assert_eq!(light.title, Some(0xff111111));
        assert_eq!(light.message, Some(0xff666666));
        assert_eq!(light.button, Some(0xff2563eb));
        assert_eq!(light.destructive, Some(0xffdc2626));

        let dark = resolve_dialog_theme(Some(&custom), true).unwrap();
        assert_eq!(dark.surface, Some(0xff18181b));
        assert_eq!(dark.title, Some(0xfffafafa));
        assert_eq!(dark.button, Some(0xff60a5fa));

        // Low-contrast primary on dark surface falls back to system accent.
        let mut low_contrast = Tokens::default();
        low_contrast.set_color("popover", AdaptiveColor::rgb(0xffffff, 0x111111));
        low_contrast.set_color("primary", AdaptiveColor::rgb(0x2563eb, 0x181818));
        let dark_low = resolve_dialog_theme(Some(&low_contrast), true).unwrap();
        assert_eq!(dark_low.button, None);
    }

    #[test]
    fn sheet_metrics_honor_detents_default_detent_and_undimmed_limit() {
        let mut cfg = ModalConfig {
            presentation: ModalPresentation::PageSheet,
            ..Default::default()
        };
        assert_eq!(
            resolve_sheet_metrics(390.0, 844.0, 44.0, &cfg),
            (390.0, 776.0, false)
        );

        cfg.detents = vec![SheetDetent::Medium, SheetDetent::Large];
        cfg.largest_undimmed_detent = Some(SheetDetent::Medium);
        // Without detent/default_detent, opens at smallest detent (Medium = 422), undimmed.
        assert_eq!(
            resolve_sheet_metrics(390.0, 844.0, 44.0, &cfg),
            (390.0, 422.0, true)
        );

        // Controlled detent Large exceeds undimmed limit -> dimmed.
        cfg.detent = Some(SheetDetent::Large);
        assert_eq!(
            resolve_sheet_metrics(390.0, 844.0, 44.0, &cfg),
            (390.0, 800.0, false)
        );

        // FormSheet clamps width to 540 and honors fraction/height detents.
        cfg.presentation = ModalPresentation::FormSheet;
        cfg.detents = vec![
            SheetDetent::Fraction(Percentage(0.3)),
            SheetDetent::Height(Points(500.0)),
        ];
        cfg.detent = None;
        cfg.default_detent = Some(SheetDetent::Height(Points(500.0)));
        cfg.largest_undimmed_detent = None;
        assert_eq!(
            resolve_sheet_metrics(800.0, 844.0, 44.0, &cfg),
            (540.0, 500.0, false)
        );

        // FullScreen ignores detents and remains undimmed (owns its own backdrop).
        cfg.presentation = ModalPresentation::FullScreen;
        assert_eq!(
            resolve_sheet_metrics(390.0, 844.0, 44.0, &cfg),
            (390.0, 844.0, true)
        );
    }
}
