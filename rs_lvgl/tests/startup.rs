#[test]
fn startup_requires_explicit_initialization_in_every_lifecycle() {
    // This test is the only LVGL user in its integration-test process. It
    // checks the native state before the first explicit call to init().
    assert!(!rs_lvgl::is_initialized());
    assert!(matches!(
        rs_lvgl::Display::register::<_, 64>(8, 8, |_| {}),
        Err(rs_lvgl::DisplayError::NotAvailable)
    ));
    assert!(!rs_lvgl::is_initialized());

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
