mod common;

use rs_lvgl_sys as sys;
use rs_lvgl_ui::prelude::*;

#[derive(Clone, Copy)]
enum Variant {
    Plain,
    Local,
    Custom,
}

impl App for Variant {
    type Action = ();
    fn update(&mut self, _: ()) {}
    fn view(&self, theme: &Theme) -> View<()> {
        let first = label("First").key(Key::Id(1));
        let first = match self {
            Self::Plain => first,
            // The inactive selector keeps the original local style path.
            Self::Local => first.state_style(State::PRESSED, style().padding(5)),
            Self::Custom => first.padding(2).background(theme.accent).width(px(56)),
        };
        column([first, label("Second").key(Key::Id(2))])
            .text_color(theme.text)
            .font(theme.body_font)
            .width(px(64))
            .height(px(64))
    }
}

// Include values that are invisible in a transparent label snapshot.
fn defaults(label: core::ptr::NonNull<sys::lv_obj_t>) -> [i32; 17] {
    let obj = label.as_ptr();
    let rgb = |c: sys::lv_color_t| i32::from_be_bytes([0, c.red, c.green, c.blue]);
    // SAFETY: the caller just captured the mounted label and completed layout.
    unsafe {
        [
            sys::lv_obj_get_width(obj),
            sys::lv_obj_get_height(obj),
            sys::lv_obj_get_style_width(obj, 0),
            sys::lv_obj_get_style_height(obj, 0),
            sys::lv_obj_get_style_pad_left(obj, 0),
            sys::lv_obj_get_style_pad_right(obj, 0),
            sys::lv_obj_get_style_pad_top(obj, 0),
            sys::lv_obj_get_style_pad_bottom(obj, 0),
            sys::lv_obj_get_style_border_width(obj, 0),
            rgb(sys::lv_obj_get_style_border_color(obj, 0)),
            sys::lv_obj_get_style_radius(obj, 0),
            i32::from(sys::lv_obj_get_style_bg_opa(obj, 0)),
            rgb(sys::lv_obj_get_style_bg_color(obj, 0)),
            i32::from(sys::lv_obj_get_style_opa(obj, 0)),
            sys::lv_obj_get_style_align(obj, 0) as i32,
            sys::lv_obj_get_style_anim_duration(obj, 0) as i32,
            sys::lv_obj_get_style_flex_grow(obj, 0) as i32,
        ]
    }
}

fn local_padding(label: core::ptr::NonNull<sys::lv_obj_t>) -> Option<i32> {
    let mut value = sys::lv_style_value_t { num: 0 };
    // SAFETY: the mounted label is live and padding is a numeric property.
    unsafe {
        let result = sys::lv_obj_get_local_style_prop(
            label.as_ptr(),
            sys::_lv_style_id_t_LV_STYLE_PAD_LEFT as _,
            &mut value,
            0,
        );
        (result == sys::lv_style_res_t_LV_STYLE_RES_FOUND).then(|| value.num)
    }
}

#[test]
fn plain_labels_share_defaults_and_restore_local_overrides() {
    let _guard = common::lock();
    for _ in 0..2 {
        let display = common::init();
        let mut ui = Ui::new(&display, Theme::dark()).unwrap();
        ui.mount(&Variant::Plain).unwrap();
        let first = common::child(common::app_root(), 0);
        let second = common::child(common::app_root(), 1);
        let mut previous = None;
        for theme in [Theme::dark(), Theme::light()] {
            ui.set_theme(theme);
            ui.update(&Variant::Plain).unwrap();
            let plain = ui.snapshot().unwrap();
            let digest = plain.pixels.iter().fold(0xcbf29ce484222325u64, |h, b| {
                (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
            });
            println!("plain {digest:016x}");
            assert_ne!(previous, Some(digest));
            previous = Some(digest);
            let local = local_padding(first);
            let expected = defaults(first);
            ui.update(&Variant::Local).unwrap();
            let control = ui.snapshot().unwrap();
            assert_eq!(plain.pixels, control.pixels);
            assert_eq!(defaults(first), expected);
            assert_eq!(local_padding(first), Some(0));
            // SAFETY: the label stays mounted on this UI thread.
            unsafe {
                sys::lv_obj_add_state(first.as_ptr(), sys::lv_state_t_LV_STATE_PRESSED);
                assert_eq!(sys::lv_obj_get_style_pad_left(first.as_ptr(), 0), 5);
                sys::lv_obj_remove_state(first.as_ptr(), sys::lv_state_t_LV_STATE_PRESSED);
            }
            ui.update(&Variant::Custom).unwrap();
            assert_eq!(local_padding(first), Some(2));
            assert_ne!(ui.snapshot().unwrap().pixels, plain.pixels);
            ui.update(&Variant::Plain).unwrap();
            assert_eq!(common::child(common::app_root(), 0), first);
            assert_eq!(common::child(common::app_root(), 1), second);
            assert_eq!(ui.snapshot().unwrap().pixels, plain.pixels);
            assert_eq!(
                local, None,
                "plain padding should come from the shared style"
            );
            assert_eq!(defaults(first), expected);
            assert_eq!(local_padding(first), None);
            assert_eq!(local_padding(second), None);
        }
        ui.unmount();
        assert_eq!(ui.stats().created_nodes, ui.stats().deleted_nodes);
        drop(ui);
        // SAFETY: all synchronous snapshots are complete and the UI is gone.
        unsafe { display.delete() };
    }
}
