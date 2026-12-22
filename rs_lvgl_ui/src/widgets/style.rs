//! Native local styles and selector restoration.

use super::KindTag;
use crate::node::{NativePart, Selector, Size};
use crate::theme::{
    Style, STYLE_ALIGN, STYLE_ALIGN_CONTENT, STYLE_ALIGN_ITEMS, STYLE_ANIM_DURATION, STYLE_BG,
    STYLE_BG_OPA, STYLE_BORDER, STYLE_DISABLED, STYLE_FG, STYLE_FLOATING, STYLE_FONT, STYLE_GAP,
    STYLE_GROW, STYLE_HEIGHT, STYLE_HIDDEN, STYLE_JUSTIFY_CONTENT, STYLE_MAX_HEIGHT,
    STYLE_MAX_WIDTH, STYLE_MIN_HEIGHT, STYLE_MIN_WIDTH, STYLE_OFFSET, STYLE_OPACITY,
    STYLE_PAD_BOTTOM, STYLE_PAD_LEFT, STYLE_PAD_RIGHT, STYLE_PAD_TOP, STYLE_RADIUS,
    STYLE_SHADOW_WIDTH, STYLE_TEXT_ALIGN, STYLE_WIDTH,
};
use core::ptr::NonNull;
use rs_lvgl_sys::lv_obj_t;

const REMOVE_PROPS: [(u32, u32); 30] = [
    (
        STYLE_SHADOW_WIDTH,
        rs_lvgl_sys::_lv_style_id_t_LV_STYLE_SHADOW_WIDTH,
    ),
    (STYLE_BG, rs_lvgl_sys::_lv_style_id_t_LV_STYLE_BG_COLOR),
    (STYLE_BG_OPA, rs_lvgl_sys::_lv_style_id_t_LV_STYLE_BG_OPA),
    (
        STYLE_BORDER,
        rs_lvgl_sys::_lv_style_id_t_LV_STYLE_BORDER_COLOR,
    ),
    (
        STYLE_BORDER,
        rs_lvgl_sys::_lv_style_id_t_LV_STYLE_BORDER_WIDTH,
    ),
    (STYLE_RADIUS, rs_lvgl_sys::_lv_style_id_t_LV_STYLE_RADIUS),
    (STYLE_PAD_TOP, rs_lvgl_sys::_lv_style_id_t_LV_STYLE_PAD_TOP),
    (
        STYLE_PAD_BOTTOM,
        rs_lvgl_sys::_lv_style_id_t_LV_STYLE_PAD_BOTTOM,
    ),
    (
        STYLE_PAD_LEFT,
        rs_lvgl_sys::_lv_style_id_t_LV_STYLE_PAD_LEFT,
    ),
    (
        STYLE_PAD_RIGHT,
        rs_lvgl_sys::_lv_style_id_t_LV_STYLE_PAD_RIGHT,
    ),
    (STYLE_GAP, rs_lvgl_sys::_lv_style_id_t_LV_STYLE_PAD_ROW),
    (STYLE_GAP, rs_lvgl_sys::_lv_style_id_t_LV_STYLE_PAD_COLUMN),
    (STYLE_WIDTH, rs_lvgl_sys::_lv_style_id_t_LV_STYLE_WIDTH),
    (STYLE_HEIGHT, rs_lvgl_sys::_lv_style_id_t_LV_STYLE_HEIGHT),
    (
        STYLE_MAX_WIDTH,
        rs_lvgl_sys::_lv_style_id_t_LV_STYLE_MAX_WIDTH,
    ),
    (
        STYLE_MAX_HEIGHT,
        rs_lvgl_sys::_lv_style_id_t_LV_STYLE_MAX_HEIGHT,
    ),
    (
        STYLE_MIN_WIDTH,
        rs_lvgl_sys::_lv_style_id_t_LV_STYLE_MIN_WIDTH,
    ),
    (
        STYLE_MIN_HEIGHT,
        rs_lvgl_sys::_lv_style_id_t_LV_STYLE_MIN_HEIGHT,
    ),
    (
        STYLE_TEXT_ALIGN,
        rs_lvgl_sys::_lv_style_id_t_LV_STYLE_TEXT_ALIGN,
    ),
    (STYLE_GROW, rs_lvgl_sys::_lv_style_id_t_LV_STYLE_FLEX_GROW),
    (STYLE_ALIGN, rs_lvgl_sys::_lv_style_id_t_LV_STYLE_ALIGN),
    (STYLE_OPACITY, rs_lvgl_sys::_lv_style_id_t_LV_STYLE_OPA),
    (STYLE_FG, rs_lvgl_sys::_lv_style_id_t_LV_STYLE_TEXT_COLOR),
    (STYLE_FONT, rs_lvgl_sys::_lv_style_id_t_LV_STYLE_TEXT_FONT),
    (
        STYLE_ANIM_DURATION,
        rs_lvgl_sys::_lv_style_id_t_LV_STYLE_ANIM_DURATION,
    ),
    (STYLE_OFFSET, rs_lvgl_sys::_lv_style_id_t_LV_STYLE_X),
    (STYLE_OFFSET, rs_lvgl_sys::_lv_style_id_t_LV_STYLE_Y),
    // Removing the flex placement restores `FlexAlign::Start`, the value the
    // containers are created with.
    (
        STYLE_JUSTIFY_CONTENT,
        rs_lvgl_sys::_lv_style_id_t_LV_STYLE_FLEX_MAIN_PLACE,
    ),
    (
        STYLE_ALIGN_ITEMS,
        rs_lvgl_sys::_lv_style_id_t_LV_STYLE_FLEX_CROSS_PLACE,
    ),
    (
        STYLE_ALIGN_CONTENT,
        rs_lvgl_sys::_lv_style_id_t_LV_STYLE_FLEX_TRACK_PLACE,
    ),
];

/// Apply a resolved style to the main part as local properties.
///
/// Local properties are removed first so that resetting a field restores the
/// widget class default (for example a slider's track) instead of overriding it
/// with a neutral value.
pub(crate) fn apply_style(obj: NonNull<lv_obj_t>, style: &Style, tag: KindTag) {
    apply_style_selector(obj, style, tag, 0, None);
}

pub(crate) fn apply_style_for_selector(
    obj: NonNull<lv_obj_t>,
    style: &Style,
    tag: KindTag,
    selector: Selector,
) {
    apply_style_selector(obj, style, tag, selector.to_raw(), None);
}

pub(crate) fn clear_selector_style(obj: NonNull<lv_obj_t>, selector: Selector) {
    let part = selector.part;
    let selector = selector.to_raw();
    crate::style_properties::ExtendedStyle::clear(obj, selector);
    // SAFETY: `obj` is a live object; every property id belongs to LVGL's
    // built-in style property set.
    unsafe {
        for (_, prop) in REMOVE_PROPS {
            rs_lvgl_sys::lv_obj_remove_local_style_prop(
                obj.as_ptr(),
                prop as rs_lvgl_sys::lv_style_prop_t,
                selector,
            );
        }
        if part == NativePart::Indicator {
            rs_lvgl_sys::lv_obj_remove_local_style_prop(
                obj.as_ptr(),
                rs_lvgl_sys::_lv_style_id_t_LV_STYLE_ARC_COLOR as rs_lvgl_sys::lv_style_prop_t,
                selector,
            );
            rs_lvgl_sys::lv_obj_remove_local_style_prop(
                obj.as_ptr(),
                rs_lvgl_sys::_lv_style_id_t_LV_STYLE_ARC_WIDTH as rs_lvgl_sys::lv_style_prop_t,
                selector,
            );
        }
    }
}

pub(crate) fn apply_style_selector(
    obj: NonNull<lv_obj_t>,
    style: &Style,
    tag: KindTag,
    selector: rs_lvgl_sys::lv_style_selector_t,
    old: Option<&Style>,
) {
    use crate::style_properties::ExtendedStyle;
    if let Some(previous) = old {
        if previous.extended != style.extended {
            ExtendedStyle::patch(
                obj,
                selector,
                previous.extended.as_deref(),
                style.extended.as_deref(),
            );
        }
    } else {
        ExtendedStyle::clear(obj, selector);
        if let Some(extended) = &style.extended {
            extended.apply(obj, selector);
        }
    }

    // Presence matters even for explicit zero. A missing prior style requests
    // full restoration (mount, shared/local switch or overlapping selectors).
    macro_rules! write {
        ($flag:ident, $field:ident) => {
            style.is_set($flag)
                && old.is_none_or(|before| !before.is_set($flag) || before.$field != style.$field)
        };
    }
    // SAFETY: the reconciler supplies a live native object and a valid selector.
    unsafe {
        for (flag, prop) in REMOVE_PROPS {
            if let Some(previous) = old {
                if !previous.is_set(flag) || style.is_set(flag) {
                    continue;
                }
            }
            rs_lvgl_sys::lv_obj_remove_local_style_prop(
                obj.as_ptr(),
                prop as rs_lvgl_sys::lv_style_prop_t,
                selector,
            );
        }

        if write!(STYLE_BG, bg) {
            rs_lvgl_sys::lv_obj_set_style_bg_color(obj.as_ptr(), style.bg.to_raw(), selector);
        }
        if write!(STYLE_BG_OPA, bg_opa) {
            rs_lvgl_sys::lv_obj_set_style_bg_opa(obj.as_ptr(), style.bg_opa, selector);
        }
        if write!(STYLE_FG, fg) {
            rs_lvgl_sys::lv_obj_set_style_text_color(obj.as_ptr(), style.fg.to_raw(), selector);
        }
        if write!(STYLE_FONT, font) {
            rs_lvgl_sys::lv_obj_set_style_text_font(obj.as_ptr(), style.font.0, selector);
        }
        if write!(STYLE_BORDER, border) {
            rs_lvgl_sys::lv_obj_set_style_border_color(
                obj.as_ptr(),
                style.border.to_raw(),
                selector,
            );
        }
        if write!(STYLE_BORDER, border_width) {
            rs_lvgl_sys::lv_obj_set_style_border_width(
                obj.as_ptr(),
                style.border_width as i32,
                selector,
            );
        }
        if write!(STYLE_SHADOW_WIDTH, shadow_width) {
            rs_lvgl_sys::lv_obj_set_style_shadow_width(
                obj.as_ptr(),
                i32::from(style.shadow_width),
                selector,
            );
        }
        if write!(STYLE_RADIUS, radius) {
            rs_lvgl_sys::lv_obj_set_style_radius(obj.as_ptr(), style.radius as i32, selector);
        }
        if write!(STYLE_PAD_LEFT, pad_left) {
            rs_lvgl_sys::lv_obj_set_style_pad_left(obj.as_ptr(), style.pad_left as i32, selector);
        }
        if write!(STYLE_PAD_RIGHT, pad_right) {
            rs_lvgl_sys::lv_obj_set_style_pad_right(obj.as_ptr(), style.pad_right as i32, selector);
        }
        if write!(STYLE_PAD_TOP, pad_top) {
            rs_lvgl_sys::lv_obj_set_style_pad_top(obj.as_ptr(), style.pad_top as i32, selector);
        }
        if write!(STYLE_PAD_BOTTOM, pad_bottom) {
            rs_lvgl_sys::lv_obj_set_style_pad_bottom(
                obj.as_ptr(),
                style.pad_bottom as i32,
                selector,
            );
        }
        if write!(STYLE_WIDTH, width) {
            set_size(obj, style.width, true, selector);
        }
        if write!(STYLE_HEIGHT, height) {
            set_size(obj, style.height, false, selector);
        }
        if write!(STYLE_MAX_WIDTH, max_width) && (old.is_some() || style.max_width != Size::Content)
        {
            set_bound(obj, style.max_width, true, true, selector);
        }
        if write!(STYLE_MAX_HEIGHT, max_height)
            && (old.is_some() || style.max_height != Size::Content)
        {
            set_bound(obj, style.max_height, false, true, selector);
        }
        if write!(STYLE_MIN_WIDTH, min_width) && (old.is_some() || style.min_width != Size::Content)
        {
            set_bound(obj, style.min_width, true, false, selector);
        }
        if write!(STYLE_MIN_HEIGHT, min_height)
            && (old.is_some() || style.min_height != Size::Content)
        {
            set_bound(obj, style.min_height, false, false, selector);
        }
        if write!(STYLE_TEXT_ALIGN, text_align) {
            rs_lvgl_sys::lv_obj_set_style_text_align(
                obj.as_ptr(),
                style.text_align.to_raw(),
                selector,
            );
        }
        if write!(STYLE_ANIM_DURATION, animation_duration) {
            rs_lvgl_sys::lv_obj_set_style_anim_duration(
                obj.as_ptr(),
                style.animation_duration,
                selector,
            );
        }
        if write!(STYLE_GROW, flex_grow) {
            rs_lvgl_sys::lv_obj_set_style_flex_grow(obj.as_ptr(), style.flex_grow, selector);
        }
        if write!(STYLE_ALIGN, align) {
            rs_lvgl_sys::lv_obj_set_style_align(obj.as_ptr(), style.align.to_raw(), selector);
        }
        if write!(STYLE_OPACITY, opacity) {
            rs_lvgl_sys::lv_obj_set_style_opa(obj.as_ptr(), style.opacity, selector);
        }
        if write!(STYLE_OFFSET, offset_x) {
            rs_lvgl_sys::lv_obj_set_style_x(obj.as_ptr(), style.offset_x as i32, selector);
        }
        if write!(STYLE_OFFSET, offset_y) {
            rs_lvgl_sys::lv_obj_set_style_y(obj.as_ptr(), style.offset_y as i32, selector);
        }

        // Object-wide state and layout properties only make sense on the main
        // part; a part style must not change the whole widget's visibility or
        // container layout.
        if selector == 0 {
            // Mounted nodes are never floating by class default, so an unset
            // field clears the flag.
            if old.is_none_or(|before| before.floating != style.floating) {
                rs_lvgl_sys::lv_obj_set_floating(
                    obj.as_ptr(),
                    style.is_set(STYLE_FLOATING) && style.floating,
                );
            }
            if write!(STYLE_HIDDEN, hidden) {
                rs_lvgl_sys::lv_obj_set_hidden(obj.as_ptr(), style.hidden);
            }
            if write!(STYLE_DISABLED, disabled) {
                if style.disabled {
                    rs_lvgl_sys::lv_obj_add_state(
                        obj.as_ptr(),
                        rs_lvgl_sys::lv_state_t_LV_STATE_DISABLED,
                    );
                } else {
                    rs_lvgl_sys::lv_obj_remove_state(
                        obj.as_ptr(),
                        rs_lvgl_sys::lv_state_t_LV_STATE_DISABLED,
                    );
                }
            }
            #[cfg(feature = "widget-textarea")]
            if tag == KindTag::Textarea
                && !style.is_set(STYLE_HEIGHT)
                && rs_lvgl_sys::lv_textarea_get_one_line(obj.as_ptr())
            {
                rs_lvgl_sys::lv_obj_set_height(obj.as_ptr(), LV_SIZE_CONTENT);
            }
            if matches!(tag, KindTag::Row | KindTag::Column) {
                if write!(STYLE_JUSTIFY_CONTENT, flex_main) {
                    rs_lvgl_sys::lv_obj_set_style_flex_main_place(
                        obj.as_ptr(),
                        style.flex_main.to_raw(),
                        0,
                    );
                }
                if write!(STYLE_ALIGN_ITEMS, flex_cross) {
                    rs_lvgl_sys::lv_obj_set_style_flex_cross_place(
                        obj.as_ptr(),
                        style.flex_cross.to_raw(),
                        0,
                    );
                }
                if write!(STYLE_ALIGN_CONTENT, flex_track) {
                    rs_lvgl_sys::lv_obj_set_style_flex_track_place(
                        obj.as_ptr(),
                        style.flex_track.to_raw(),
                        0,
                    );
                }
            }
            if write!(STYLE_GAP, gap) {
                match tag {
                    KindTag::Row => {
                        rs_lvgl_sys::lv_obj_set_style_pad_column(obj.as_ptr(), style.gap as i32, 0);
                    }
                    KindTag::Column => {
                        rs_lvgl_sys::lv_obj_set_style_pad_row(obj.as_ptr(), style.gap as i32, 0);
                    }
                    KindTag::Grid => {
                        rs_lvgl_sys::lv_obj_set_style_pad_row(obj.as_ptr(), style.gap as i32, 0);
                        rs_lvgl_sys::lv_obj_set_style_pad_column(obj.as_ptr(), style.gap as i32, 0);
                    }
                    _ => {}
                }
            }
        }

        #[cfg(feature = "widget-arc")]
        if tag == KindTag::Arc
            && (selector == 0 || selector == rs_lvgl_sys::lv_part_t_LV_PART_INDICATOR)
        {
            rs_lvgl_sys::lv_obj_remove_local_style_prop(
                obj.as_ptr(),
                rs_lvgl_sys::_lv_style_id_t_LV_STYLE_ARC_COLOR as rs_lvgl_sys::lv_style_prop_t,
                rs_lvgl_sys::lv_part_t_LV_PART_INDICATOR,
            );
            rs_lvgl_sys::lv_obj_remove_local_style_prop(
                obj.as_ptr(),
                rs_lvgl_sys::_lv_style_id_t_LV_STYLE_ARC_WIDTH as rs_lvgl_sys::lv_style_prop_t,
                rs_lvgl_sys::lv_part_t_LV_PART_INDICATOR,
            );
            if style.is_set(crate::theme::STYLE_ARC_COLOR) {
                rs_lvgl_sys::lv_obj_set_style_arc_color(
                    obj.as_ptr(),
                    style.arc_color.to_raw(),
                    rs_lvgl_sys::lv_part_t_LV_PART_INDICATOR,
                );
            }
            if style.is_set(crate::theme::STYLE_ARC_WIDTH) {
                rs_lvgl_sys::lv_obj_set_style_arc_width(
                    obj.as_ptr(),
                    style.arc_width as i32,
                    rs_lvgl_sys::lv_part_t_LV_PART_INDICATOR,
                );
            }
        }
    }
}

/// `LV_SIZE_CONTENT` is a C macro; LVGL encodes it as a special coordinate.
const LV_SIZE_CONTENT: i32 = 0x3fff_ffff;

fn size_value(size: Size) -> Option<i32> {
    match size {
        Size::Px(value) => Some(value as i32),
        Size::Percent(percent) => {
            // SAFETY: `lv_pct` is a pure coordinate conversion helper.
            Some(unsafe { rs_lvgl_sys::lv_pct(percent as i32) })
        }
        Size::Content => None,
    }
}

fn set_size(
    obj: NonNull<lv_obj_t>,
    size: Size,
    horizontal: bool,
    selector: rs_lvgl_sys::lv_style_selector_t,
) {
    let value = size_value(size).unwrap_or(LV_SIZE_CONTENT);
    // SAFETY: `obj` is a live object.
    unsafe {
        if horizontal {
            rs_lvgl_sys::lv_obj_set_style_width(obj.as_ptr(), value, selector);
        } else {
            rs_lvgl_sys::lv_obj_set_style_height(obj.as_ptr(), value, selector);
        }
    }
}

fn set_bound(
    obj: NonNull<lv_obj_t>,
    size: Size,
    horizontal: bool,
    maximum: bool,
    selector: rs_lvgl_sys::lv_style_selector_t,
) {
    let Some(value) = size_value(size) else {
        // Content removes a previous explicit bound even though its field is set.
        let prop = match (horizontal, maximum) {
            (true, true) => rs_lvgl_sys::_lv_style_id_t_LV_STYLE_MAX_WIDTH,
            (false, true) => rs_lvgl_sys::_lv_style_id_t_LV_STYLE_MAX_HEIGHT,
            (true, false) => rs_lvgl_sys::_lv_style_id_t_LV_STYLE_MIN_WIDTH,
            (false, false) => rs_lvgl_sys::_lv_style_id_t_LV_STYLE_MIN_HEIGHT,
        };
        // SAFETY: the bound belongs to this live object's selector.
        unsafe { rs_lvgl_sys::lv_obj_remove_local_style_prop(obj.as_ptr(), prop as _, selector) };
        return;
    };
    // SAFETY: `obj` is a live object.
    unsafe {
        match (horizontal, maximum) {
            (true, true) => rs_lvgl_sys::lv_obj_set_style_max_width(obj.as_ptr(), value, selector),
            (false, true) => {
                rs_lvgl_sys::lv_obj_set_style_max_height(obj.as_ptr(), value, selector)
            }
            (true, false) => rs_lvgl_sys::lv_obj_set_style_min_width(obj.as_ptr(), value, selector),
            (false, false) => {
                rs_lvgl_sys::lv_obj_set_style_min_height(obj.as_ptr(), value, selector)
            }
        }
    }
}
