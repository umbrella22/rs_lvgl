#![no_std]
#![allow(non_snake_case)]
#![allow(non_camel_case_types)]
#![allow(non_upper_case_globals)]
#![allow(clippy::too_many_arguments)]
#![allow(clippy::redundant_static_lifetimes)]

include!(concat!(env!("OUT_DIR"), "/bindings.rs"));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lvgl_string_comparisons_respect_bounds_and_unsigned_bytes() {
        let short = c"ab";
        let long = c"abc";
        // SAFETY: all strings are live, NUL-terminated and read-only.
        unsafe {
            for n in 0..=2 {
                assert_eq!(lv_strncmp(short.as_ptr(), long.as_ptr(), n), 0);
            }
            for n in 3..=4 {
                assert!(lv_strncmp(short.as_ptr(), long.as_ptr(), n) < 0);
                assert!(lv_strncmp(long.as_ptr(), short.as_ptr(), n) > 0);
            }
            assert!(lv_strcmp(short.as_ptr(), long.as_ptr()) < 0);
            assert!(lv_strcmp(long.as_ptr(), short.as_ptr()) > 0);
            assert!(lv_strcmp(c"\xff".as_ptr(), c"\x7f".as_ptr()) > 0);
        }
    }

    /// LVGL 9 sanity: lv_init succeeds and a created display reports the
    /// requested resolution through the real (non-NULL) display path.
    #[test]
    fn basic_sanity_check() {
        unsafe {
            lv_init();

            let disp = lv_display_create(320, 240);
            assert!(!disp.is_null());
            assert_eq!(lv_display_get_horizontal_resolution(disp), 320);
            assert_eq!(lv_display_get_vertical_resolution(disp), 240);
            lv_display_delete(disp);
            assert!(lv_display_get_default().is_null());
        }
    }
}
