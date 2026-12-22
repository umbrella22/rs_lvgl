mod common;

use rs_lvgl_sys as sys;
use rs_lvgl_ui::prelude::*;
use std::sync::atomic::{AtomicUsize, Ordering};

static LAYOUT: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" fn count_change(_: *mut sys::lv_event_t) {
    LAYOUT.fetch_add(1, Ordering::Relaxed);
}

struct Page(u8);

impl App for Page {
    type Action = ();
    fn update(&mut self, _: ()) {}
    fn view(&self, _: &Theme) -> View<()> {
        let base = container()
            .width(px(46))
            .height(px(32))
            .padding(if self.0 == 2 { 4 } else { 2 })
            .background(Color::rgb(self.0, 40, 90))
            .child(label("abc"));
        if self.0 < 3 {
            base.max_width(px(42))
                .letter_spacing(1)
                .state_style(State::PRESSED, style().padding(6).outline_width(3))
        } else {
            base.max_width(content())
        }
    }
}

#[test]
fn color_edits_do_not_resubmit_layout_and_removals_restore_defaults() {
    let _lock = common::lock();
    let display = common::init();
    let mut ui = Ui::new(&display, Theme::dark()).unwrap();
    ui.mount(&Page(0)).unwrap();
    let root = common::app_root().as_ptr();
    // SAFETY: a live mounted object owns this stateless, non-unwinding callback.
    unsafe {
        assert!(!sys::lv_obj_add_event_cb(
            root,
            Some(count_change),
            sys::lv_event_code_t_LV_EVENT_STYLE_CHANGED,
            core::ptr::null_mut()
        )
        .is_null());
    }
    LAYOUT.store(0, Ordering::Relaxed);
    ui.update(&Page(1)).unwrap();
    assert_eq!(LAYOUT.load(Ordering::Relaxed), 0);
    // SAFETY: compatible updates preserve this mounted root.
    unsafe {
        assert_eq!(sys::lv_obj_get_style_bg_color(root, 0).red, 1);
        ui.update(&Page(2)).unwrap();
        assert!(LAYOUT.load(Ordering::Relaxed) > 0);
        assert_eq!(sys::lv_obj_get_style_pad_left(root, 0), 4);
        sys::lv_obj_add_state(root, sys::lv_state_t_LV_STATE_PRESSED);
        assert_eq!(sys::lv_obj_get_style_pad_left(root, 0), 6);
        ui.update(&Page(3)).unwrap();
        assert_eq!(root, common::app_root().as_ptr());
        assert_eq!(sys::lv_obj_get_style_pad_left(root, 0), 2);
        assert_eq!(sys::lv_obj_get_style_outline_width(root, 0), 0);
        assert_eq!(sys::lv_obj_get_style_text_letter_space(root, 0), 0);
        sys::lv_obj_update_layout(root);
        assert_eq!(sys::lv_obj_get_width(root), 46);
    }
}

#[test]
fn changing_selector_transitions_replaces_the_retained_descriptor() {
    struct Motion(bool);
    impl App for Motion {
        type Action = ();
        fn update(&mut self, _: ()) {}
        fn view(&self, _: &Theme) -> View<()> {
            let mut patch = style().outline_width(3);
            if self.0 {
                patch = patch.transition(StyleTransition::new(
                    &[TransitionProperty::OutlineWidth],
                    80,
                ));
            }
            container()
                .width(px(40))
                .height(px(30))
                .state_style(State::PRESSED, patch)
        }
    }
    let _lock = common::lock();
    let display = common::init();
    let mut ui = Ui::new(&display, common::theme()).unwrap();
    ui.mount(&Motion(false)).unwrap();
    let root = common::app_root().as_ptr();
    for enabled in [true, false, true, false] {
        ui.update(&Motion(enabled)).unwrap();
        // SAFETY: the selector and output are valid for this live object.
        unsafe {
            let mut value = sys::lv_style_value_t { num: 0 };
            let found = sys::lv_obj_get_local_style_prop(
                root,
                sys::_lv_style_id_t_LV_STYLE_TRANSITION as _,
                &mut value,
                sys::lv_state_t_LV_STATE_PRESSED as _,
            );
            assert_eq!(found == sys::lv_style_res_t_LV_STYLE_RES_FOUND, enabled);
        }
    }
}

#[test]
fn removing_explicit_button_flags_restores_interaction() {
    struct ButtonPage(bool);
    impl App for ButtonPage {
        type Action = ();
        fn update(&mut self, _: ()) {}
        fn view(&self, _: &Theme) -> View<()> {
            let view = button("Save");
            if self.0 {
                view.hidden(true).disabled(true)
            } else {
                view
            }
        }
    }
    let _lock = common::lock();
    let display = common::init();
    let mut ui = Ui::new(&display, common::theme()).unwrap();
    ui.mount(&ButtonPage(false)).unwrap();
    let root = common::app_root().as_ptr();
    for enabled in [true, false] {
        ui.update(&ButtonPage(enabled)).unwrap();
        assert_eq!(root, common::app_root().as_ptr());
        // SAFETY: the same live button remains mounted.
        unsafe {
            assert_eq!(sys::lv_obj_is_hidden(root), enabled);
            assert_eq!(
                sys::lv_obj_has_state(root, sys::lv_state_t_LV_STATE_DISABLED),
                enabled
            );
        }
    }
}
