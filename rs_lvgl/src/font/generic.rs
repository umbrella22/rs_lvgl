use crate::Box;

/// An LVGL font. Can be applied to styles using `set_text_font()`.
pub struct Font {
    inner: Box<rs_lvgl_sys::lv_font_t>,
}

impl Font {
    pub(crate) fn as_ptr(&self) -> *const rs_lvgl_sys::lv_font_t {
        &*self.inner
    }

    /// Creates a `Font` from a given `lv_font_t`.
    /// # Safety
    /// The `lv_font_t` must have been well-defined in the C code which
    /// constructs it. All referenced data and callbacks must remain valid for
    /// the entire native use of the font, including any retained style.
    pub unsafe fn new_raw(raw: rs_lvgl_sys::lv_font_t) -> Self {
        Font {
            inner: Box::new(raw),
        }
    }
}
