static NATIVE: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn startup_requires_explicit_initialization_in_every_lifecycle() {
    let _lock = NATIVE.lock().unwrap();
    assert!(!rs_lvgl::is_initialized());
    assert!(matches!(
        rs_lvgl::Display::register::<_, 64>(8, 8, |_| {}),
        Err(rs_lvgl::DisplayError::NotAvailable)
    ));
    assert!(!rs_lvgl::is_initialized());

    assert!(std::panic::catch_unwind(rs_lvgl::group::Group::default).is_err());
    assert!(std::panic::catch_unwind(rs_lvgl::style::Style::default).is_err());
    assert!(std::panic::catch_unwind(|| rs_lvgl::tick_inc(core::time::Duration::ZERO)).is_err());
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

#[test]
fn fractional_ticks_do_not_cross_lifecycles() {
    let _lock = NATIVE.lock().unwrap();
    use core::time::Duration;
    // SAFETY: these two cycles have no native objects or pending work.
    unsafe {
        rs_lvgl::deinit();
        rs_lvgl::init();
        rs_lvgl::tick_inc(Duration::from_micros(500));
        rs_lvgl::deinit();
        rs_lvgl::init();
        let before = rs_lvgl::sys::lv_tick_get();
        rs_lvgl::tick_inc(Duration::from_micros(500));
        let elapsed = rs_lvgl::sys::lv_tick_elaps(before);
        rs_lvgl::deinit();
        assert_eq!(elapsed, 0);
    }
}

#[test]
fn exclusive_controller_and_host_attachment() {
    let _lock = NATIVE.lock().unwrap();
    use core::{
        sync::atomic::{AtomicBool, Ordering},
        time::Duration,
    };
    use rs_lvgl::{sys, Lvgl, RuntimeError};
    static REJECTED: AtomicBool = AtomicBool::new(false);
    unsafe extern "C" fn nested(_: *mut sys::lv_timer_t) {
        REJECTED.store(
            rs_lvgl::try_timer_handler() == Err(RuntimeError::Reentrant),
            Ordering::Relaxed,
        );
    }
    // SAFETY: one thread owns this test process's native state. No resource
    // escapes a cycle, the callback never unwinds and the timer is retired.
    unsafe {
        rs_lvgl::deinit();
        assert_eq!(
            rs_lvgl::try_timer_handler(),
            Err(RuntimeError::Uninitialized)
        );
        assert_eq!(Lvgl::attach().err(), Some(RuntimeError::Uninitialized));
        let mut owner = Lvgl::init().unwrap();
        assert_eq!(Lvgl::init().err(), Some(RuntimeError::Busy));
        assert_eq!(Lvgl::attach().err(), Some(RuntimeError::Busy));
        assert_eq!(rs_lvgl::try_timer_handler(), Err(RuntimeError::Busy));
        let timer = sys::lv_timer_create(Some(nested), 1, core::ptr::null_mut());
        assert!(!timer.is_null());
        owner.step(Duration::from_millis(2)).unwrap();
        assert!(REJECTED.load(Ordering::Relaxed));
        sys::lv_timer_delete(timer);
        owner.shutdown();
        assert!(!rs_lvgl::is_initialized());
        sys::lv_init();
        assert_eq!(Lvgl::init().err(), Some(RuntimeError::AlreadyInitialized));
        let host = Lvgl::attach().unwrap();
        assert_eq!(Lvgl::attach().err(), Some(RuntimeError::Busy));
        drop(host);
        assert!(sys::lv_is_initialized());
        sys::lv_deinit();
        let owner = Lvgl::init().unwrap();
        drop(owner);
        assert!(rs_lvgl::is_initialized());
        rs_lvgl::deinit();
    }
}
