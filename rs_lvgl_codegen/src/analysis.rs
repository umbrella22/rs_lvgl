//! Retention policy is a property of an operation, independent of C constness.
#[derive(PartialEq, Eq)]
pub(crate) enum StringPolicy {
    Copy,
    Static,
    Unsafe,
}

impl StringPolicy {
    pub(crate) fn of(function: &str) -> Self {
        match function {
            "lv_label_set_text"
            | "lv_checkbox_set_text"
            | "lv_arclabel_set_text"
            | "lv_textarea_set_text"
            | "lv_textarea_set_accepted_chars"
            | "lv_textarea_set_placeholder_text"
            | "lv_textarea_add_text"
            | "lv_dropdown_set_text"
            | "lv_dropdown_set_options"
            | "lv_dropdown_get_option_index"
            | "lv_roller_set_options"
            | "lv_table_set_cell_value" => Self::Copy,
            "lv_label_set_text_static"
            | "lv_checkbox_set_text_static"
            | "lv_arclabel_set_text_static"
            | "lv_dropdown_set_text_static"
            | "lv_dropdown_set_options_static"
            | "lv_textarea_set_accepted_chars_static"
            | "lv_menu_set_page_title_static"
            | "lv_spangroup_set_span_text_static"
            | "lv_textarea_set_insert_replace" => Self::Static,
            _ => Self::Unsafe,
        }
    }
}

pub(crate) fn is_char(ty: &syn::Type) -> bool {
    matches!(ty, syn::Type::Path(t) if t.qself.is_none() && t.path.segments.len() == 2
        && t.path.segments[0].ident == "cty" && t.path.segments[1].ident == "c_char")
}

pub(crate) fn handwritten(widget: &str, method: &str) -> bool {
    match widget {
        "label" => matches!(method, "set_long_mode" | "get_long_mode"),
        "keyboard" => method == "set_textarea",
        "table" => matches!(method, "set_selected_cell" | "get_selected_cell"),
        "bar" | "slider" | "arc" => {
            matches!(
                method,
                "set_value"
                    | "set_range"
                    | "set_mode"
                    | "get_value"
                    | "get_min_value"
                    | "get_max_value"
                    | "get_mode"
            ) || match widget {
                "arc" => matches!(
                    method,
                    "set_start_angle"
                        | "set_end_angle"
                        | "set_angles"
                        | "set_bg_start_angle"
                        | "set_bg_end_angle"
                        | "set_bg_angles"
                        | "set_rotation"
                        | "set_change_rate"
                        | "set_knob_offset"
                        | "get_angle_start"
                        | "get_angle_end"
                        | "get_bg_angle_start"
                        | "get_bg_angle_end"
                        | "get_rotation"
                        | "get_knob_offset"
                        | "get_change_rate"
                ),
                _ => {
                    matches!(method, "set_orientation" | "get_orientation")
                        || widget == "slider" && method == "get_left_value"
                }
            }
        }
        _ => false,
    }
}
