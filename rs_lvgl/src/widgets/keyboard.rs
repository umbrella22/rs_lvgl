use crate::widgets::{Keyboard, Textarea};
use crate::NativeObject;

impl Keyboard<'_> {
    /// Associates a given `Textarea` to the keyboard.
    ///
    /// # Safety
    /// Keep the native textarea live until rebinding or keyboard deletion,
    /// including when deleting an ancestor or a different display.
    pub unsafe fn set_textarea(&mut self, textarea: &mut Textarea) {
        unsafe {
            rs_lvgl_sys::lv_keyboard_set_textarea(self.raw().as_ptr(), textarea.raw().as_ptr())
        }
    }
}
