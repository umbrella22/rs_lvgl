//! Style/transition replacement while font resources remain retained.

use super::MountedNode;
use crate::node::{NativePart, Selector, State};
use crate::widgets::{self, KindTag};
use crate::Style;
use alloc::vec::Vec;
use core::ptr::NonNull;
use rs_lvgl_sys::lv_obj_t;

fn uses_shared_style(tag: KindTag, style: &Style, parts: &[(Selector, Style)]) -> bool {
    // A part override can itself target the default main selector.
    tag == KindTag::Label && parts.is_empty() && *style == Style::plain()
}

pub(super) fn apply_main_style(
    obj: NonNull<lv_obj_t>,
    tag: KindTag,
    style: &Style,
    parts: &[(Selector, Style)],
) {
    if !uses_shared_style(tag, style, parts) {
        widgets::apply_style(obj, style, tag);
        return;
    }

    // Local properties take precedence over a shared style, including those
    // left by a previous view or supplied by a native theme.
    widgets::clear_selector_style(obj, Selector::new(NativePart::Main, State::DEFAULT));
    // SAFETY: the label is live. The native constant and its property table
    // have static storage. Object flags are independent of style properties.
    unsafe {
        let label = obj.as_ptr();
        rs_lvgl_sys::lv_obj_add_style(label, rs_lvgl_sys::lv_rs_plain_label_style(), 0);
        rs_lvgl_sys::lv_obj_set_floating(label, false);
        rs_lvgl_sys::lv_obj_set_hidden(label, false);
        rs_lvgl_sys::lv_obj_remove_state(label, rs_lvgl_sys::lv_state_t_LV_STATE_DISABLED);
    }
}

// A transition retains descriptors, and repeated selectors are ordered
// replacements. Preserve the full clear/reinstall path for these cases.
fn independent(style: &Style, parts: &[(Selector, Style)]) -> bool {
    style.transition.is_none()
        && parts.iter().enumerate().all(|(i, (selector, patch))| {
            selector.to_raw() != 0
                && patch.transition.is_none()
                && !parts[..i].iter().any(|(other, _)| other == selector)
        })
}

fn patch_parts(
    obj: NonNull<lv_obj_t>,
    tag: KindTag,
    old: &[(Selector, Style)],
    new: &[(Selector, Style)],
) {
    for (selector, _) in old {
        if !new.iter().any(|(key, _)| key == selector) {
            widgets::clear_selector_style(obj, *selector);
        }
    }
    for (selector, patch) in new {
        let previous = old
            .iter()
            .find(|(key, _)| key == selector)
            .map(|(_, style)| style);
        if previous != Some(patch) {
            widgets::apply_style_selector(obj, patch, tag, selector.to_raw(), previous);
        }
    }
}

/// Patch independent local styles or restore selectors with coupled state.
pub(super) fn update_styles<M: Clone + 'static>(
    mounted: &mut MountedNode<M>,
    style: Style,
    part_styles: Vec<(Selector, Style)>,
    font_resource: Option<crate::FontResource>,
) {
    let tag = mounted.tag;
    if tag == KindTag::Custom {
        mounted.style = style;
        mounted.part_styles = part_styles;
        return;
    }
    let part_styles_changed = part_styles != mounted.part_styles;
    let styles_changed = style != mounted.style || part_styles_changed;
    // Arc colors also target the indicator. A one-line textarea can own
    // its height. These widgets cannot be treated as independent selectors.
    let coupled = match tag {
        #[cfg(feature = "widget-arc")]
        KindTag::Arc => true,
        #[cfg(feature = "widget-textarea")]
        KindTag::Textarea => true,
        _ => false,
    };
    if styles_changed {
        // Hidden and disabled live on the object, outside LVGL's style table.
        // Release previously asserted flags even on a full selector reinstall.
        // SAFETY: the same live object owns both the old and new styles.
        unsafe {
            if mounted.style.is_hidden() && !style.is_set(crate::theme::STYLE_HIDDEN) {
                rs_lvgl_sys::lv_obj_set_hidden(mounted.obj.as_ptr(), false);
            }
            if mounted.style.is_disabled() && !style.is_set(crate::theme::STYLE_DISABLED) {
                rs_lvgl_sys::lv_obj_remove_state(
                    mounted.obj.as_ptr(),
                    rs_lvgl_sys::lv_state_t_LV_STATE_DISABLED,
                );
            }
        }
        if !coupled
            && !uses_shared_style(tag, &mounted.style, &mounted.part_styles)
            && !uses_shared_style(tag, &style, &part_styles)
            && independent(&mounted.style, &mounted.part_styles)
            && independent(&style, &part_styles)
        {
            if mounted.style != style {
                widgets::apply_style_selector(mounted.obj, &style, tag, 0, Some(&mounted.style));
            }
            if part_styles_changed {
                patch_parts(mounted.obj, tag, &mounted.part_styles, &part_styles);
            }
        } else {
            crate::animation::clear_transitions(mounted.obj, &mut mounted.transitions);
            if uses_shared_style(tag, &mounted.style, &mounted.part_styles) {
                // SAFETY: detach only the constant installed on this live label.
                unsafe {
                    rs_lvgl_sys::lv_obj_remove_style(
                        mounted.obj.as_ptr(),
                        rs_lvgl_sys::lv_rs_plain_label_style(),
                        0,
                    );
                }
            }
            apply_main_style(mounted.obj, tag, &style, &part_styles);
            if part_styles_changed || !part_styles.is_empty() {
                for part in [
                    NativePart::Scrollbar,
                    NativePart::Indicator,
                    NativePart::Knob,
                    NativePart::Selected,
                    NativePart::Items,
                    NativePart::Cursor,
                ] {
                    widgets::clear_selector_style(mounted.obj, Selector::new(part, State::DEFAULT));
                }
                // State styles live on their own selectors, including the main part.
                for (selector, _) in &mounted.part_styles {
                    if selector.state != State::DEFAULT {
                        widgets::clear_selector_style(mounted.obj, *selector);
                    }
                }
                for (selector, native_part_style) in &part_styles {
                    widgets::apply_style_for_selector(
                        mounted.obj,
                        native_part_style,
                        tag,
                        *selector,
                    );
                }
            }
            mounted.transitions =
                crate::animation::install_transitions(mounted.obj, &style, &part_styles);
        }
        mounted.part_styles = part_styles;
    }
    if (font_resource != mounted.font_resource || styles_changed)
        && (font_resource.is_some() || mounted.font_resource.is_some())
    {
        apply_resource_font(mounted.obj, &style, font_resource.as_ref());
    }
    mounted.font_resource = font_resource;
    mounted.style = style;
}

pub(super) fn apply_resource_font(
    obj: NonNull<lv_obj_t>,
    style: &Style,
    font: Option<&crate::FontResource>,
) {
    // SAFETY: the caller retains old and new font resources during assignment;
    // obj is live and rendering is synchronous under validate_support.
    unsafe {
        if let Some(font) = font {
            rs_lvgl_sys::lv_obj_set_style_text_font(obj.as_ptr(), font.as_ptr(), 0);
        } else if style.is_set(crate::theme::STYLE_FONT) {
            rs_lvgl_sys::lv_obj_set_style_text_font(obj.as_ptr(), style.font.0, 0);
        } else {
            rs_lvgl_sys::lv_obj_remove_local_style_prop(
                obj.as_ptr(),
                rs_lvgl_sys::_lv_style_id_t_LV_STYLE_TEXT_FONT as _,
                0,
            );
        }
    }
}
