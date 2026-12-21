#[cfg(not(feature = "custom_allocator"))]
#[test]
fn startup_and_reinitialization_match_the_selected_mode() {
    // This test is the only LVGL user in its integration-test process. It
    // checks the native state before the first explicit call to init().
    unsafe {
        assert_eq!(
            rs_lvgl::sys::lv_is_initialized(),
            !cfg!(feature = "unsafe_no_autoinit"),
        );
    }

    for _ in 0..2 {
        rs_lvgl::init();
        rs_lvgl::init();
        // SAFETY: the display is used only in this initialized lifecycle.
        // No rendering, callbacks or native handles survive its deletion.
        unsafe {
            assert!(rs_lvgl::sys::lv_is_initialized());
            let display = rs_lvgl::sys::lv_display_create(16, 16);
            assert!(!display.is_null());
            rs_lvgl::sys::lv_display_delete(display);
            rs_lvgl::deinit();
            assert!(!rs_lvgl::sys::lv_is_initialized());
        }
    }
}
