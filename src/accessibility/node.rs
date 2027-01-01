//! Native metadata on the same ArkUI nodes used for rendering and hit testing.
use std::rc::Rc;

use nsh_core::{
    Accessibility, AccessibilityRole as R, Checked, EventKind, EventPayload, PayloadValue,
};
use ohos_arkui_binding::{
    api::attribute_option::{AccessibilityState, AccessibilityValue},
    component::attribute::{ArkUICommonAttribute, ArkUIEvent},
    types::{attribute::ArkUINodeAttributeType as A, node_type::ArkUINodeType as K},
};

use crate::render::node::{Node, Result};

pub(crate) fn configure(owner: &Rc<Node>, old: &Accessibility, new: &Accessibility) -> Result<()> {
    owner.accessibility_state.configure(owner, new);
    let native = owner.native.borrow();
    if old.role != new.role {
        let role = match new.role {
            R::None => None,
            R::Button
            | R::ImageButton
            | R::KeyboardKey
            | R::Link
            | R::Menuitem
            | R::MenuItemCheckbox
            | R::MenuItemRadio
            | R::Option => Some(K::Button),
            R::Image => Some(K::Image),
            R::Search | R::Textbox => Some(K::TextInput),
            R::Adjustable | R::Scrollbar | R::Splitter => Some(K::Slider),
            R::Checkbox | R::Switch => Some(K::Checkbox),
            R::Radio => Some(K::Radio),
            R::Progressbar => Some(K::Progress),
            R::List | R::Listbox => Some(K::List),
            R::Grid => Some(K::Grid),
            _ => Some(K::Text),
        };
        if let Some(role) = role {
            native.set_u32_attribute(A::AccessibilityRole, role.into())?;
        } else {
            native.reset_attribute(A::AccessibilityRole)?;
        }
    }
    if old.state != new.state {
        let mut state = AccessibilityState::new()?;
        state.set_disabled(i32::from(new.state.disabled));
        state.set_selected(i32::from(new.state.selected));
        // Only set binary checked state for True/False; Checked::Mixed is
        // conveyed through the localized spoken value so the reader does not
        // announce "not checked" alongside "mixed".
        if let Some(checked) = new.state.checked
            && checked != Checked::Mixed
        {
            state.set_checked_state(i32::from(checked == Checked::True));
        }
        let result = native.set_accessibility_state(&state);
        state.dispose();
        result?;
    }
    drop(native);
    if old.value != new.value || old.state != new.state {
        apply_value(owner, new)?;
        if old.value != new.value
            && owner.take_a11y_step_if_matches(owner)
            && let Some(spoken) = crate::accessibility::value::spoken_value_for_locale(
                new,
                owner.spoken_locale().as_str(),
            )
            && !spoken.is_empty()
        {
            let _ = owner
                .host
                .accessibility_live(owner.dispatcher.clone(), spoken, true);
        }
    }
    if old.actions != new.actions {
        apply_actions(owner, new)?;
    }
    owner.ensure_wrapper()
}

pub(crate) fn sync_text_links(owner: &Rc<Node>) -> Result<()> {
    let spec = owner.accessibility_state.spec.borrow().clone();
    apply_actions(owner, &spec)
}

fn apply_actions(owner: &Rc<Node>, new: &Accessibility) -> Result<()> {
    let mut actions = new.actions.iter().fold(0u32, |mask, a| {
        mask | match a.name.as_ref() {
            "activate" => 1,
            "longpress" => 2,
            "cut" => 4,
            "copy" => 8,
            "paste" => 16,
            _ => 0,
        }
    });
    if actions & 1 == 0
        && !owner.interaction.mask().contains(EventKind::Press)
        && owner.single_pressable_text_link().is_some()
    {
        actions |= 1;
    }
    owner
        .native
        .borrow()
        .set_u32_attribute(A::AccessibilityActions, actions)?;
    if actions != 0 {
        let weak = Rc::downgrade(owner);
        owner
            .native
            .borrow_mut()
            .on_accessibility_actions(move |action| {
                if let Some(owner) = weak.upgrade() {
                    let name = match action {
                        1 => "activate",
                        2 => "longpress",
                        4 => "cut",
                        8 => "copy",
                        16 => "paste",
                        _ => return,
                    };
                    let registered = owner
                        .accessibility_state
                        .spec
                        .borrow()
                        .actions
                        .iter()
                        .any(|a| a.name.as_ref() == name);
                    if registered {
                        owner.emit(
                            EventKind::AccessibilityAction,
                            EventPayload::Map(vec![("actionName", PayloadValue::Str(name.into()))]),
                        );
                    } else if action == 1
                        && let Some(link_id) = owner.single_pressable_text_link()
                    {
                        owner
                            .control
                            .dispatch_event(link_id, EventKind::Press, EventPayload::None);
                    }
                }
            });
    }
    Ok(())
}

pub(crate) fn apply_value(owner: &Node, new: &Accessibility) -> Result<()> {
    let range = crate::accessibility::value::range_value(new);
    let spoken =
        crate::accessibility::value::spoken_value_for_locale(new, owner.spoken_locale().as_str());
    let native = owner.native.borrow();
    if range.is_some() || spoken.is_some() {
        let mut value = AccessibilityValue::new()?;
        if let Some((min, max, current)) = range {
            value.set_min(min);
            value.set_max(max);
            value.set_current(current);
        }
        let result = (|| {
            if let Some(text) = spoken {
                value.set_text(&text.replace('\0', "\u{fffd}"))?;
            }
            native.set_accessibility_value(&value)
        })();
        value.dispose();
        result?;
    } else {
        native.reset_attribute(A::AccessibilityValue)?;
    }
    Ok(())
}
