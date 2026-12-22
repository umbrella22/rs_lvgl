mod common;

use rs_lvgl_ui::prelude::*;
use std::ffi::CString;

#[test]
fn unavailable_file_fails_without_installing_a_font() {
    let _lock = common::lock();
    let missing = CString::new("").unwrap();
    // SAFETY: no native users survive. The empty path never reaches a driver.
    unsafe {
        rs_lvgl::deinit();
        assert_eq!(
            FontResource::from_binfont_file(&missing, GlyphLoading::OnDemand).unwrap_err(),
            UiError::DisplayUnavailable
        );
        rs_lvgl::init();
        for mode in [GlyphLoading::Eager, GlyphLoading::OnDemand] {
            assert_eq!(
                FontResource::from_binfont_file(&missing, mode).unwrap_err(),
                UiError::InvalidProperty
            );
        }
        rs_lvgl::deinit();
    }
}

// Run via scripts/check-ui-binfont.py with the dedicated host configuration.
#[test]
#[ignore = "requires a generated trusted CJK binfont, S: stdio and BUILTIN allocator"]
fn chinese_file_matches_eager_and_releases_heap() {
    struct Page(FontResource, usize);
    const TEXT: [&str; 4] = ["中文显示", "列表滚动", "页面测试", "按需加载"];
    impl App for Page {
        type Action = ();
        fn update(&mut self, _: ()) {}
        fn view(&self, _: &Theme) -> View<()> {
            label(TEXT[self.1]).font_resource(self.0.clone())
        }
    }
    fn used() -> (usize, usize) {
        let mut m = rs_lvgl_sys::lv_mem_monitor_t::default();
        // SAFETY: serialized native test with initialized built-in allocator.
        unsafe { rs_lvgl_sys::lv_mem_monitor(&mut m) };
        assert!(m.total_size > 0);
        ((m.total_size - m.free_size) as usize, m.used_cnt as usize)
    }
    let _lock = common::lock();
    let file = std::env::var("RS_LVGL_TEST_FONT").unwrap();
    let path = CString::new(format!("S:{file}")).unwrap();
    let display = common::init();
    let missing = CString::new(format!("S:{file}.missing")).unwrap();
    // SAFETY: the dedicated host fixture provides the ordinary stdio driver.
    for mode in [GlyphLoading::Eager, GlyphLoading::OnDemand] {
        let err = unsafe { FontResource::from_binfont_file(&missing, mode) }.unwrap_err();
        assert_eq!(err, UiError::InvalidProperty);
    }
    let mut ui = Ui::new(&display, Theme::dark()).unwrap();
    let mut reference = Vec::new();
    let mut eager = 0;
    let mut steady = None;
    for pass in 0..8 {
        let mode = if pass % 2 == 0 {
            GlyphLoading::Eager
        } else {
            GlyphLoading::OnDemand
        };
        let start = used();
        let now = std::time::Instant::now();
        // SAFETY: the harness owns the trusted generated file, stable
        // stdio driver and display until the last mounted use.
        let font = unsafe { FontResource::from_binfont_file(&path, mode) }.unwrap();
        let load = now.elapsed();
        let bytes = used().0 - start.0;
        assert!(bytes > 0);
        if pass % 2 == 0 {
            eager = bytes;
        } else {
            assert!(bytes < eager);
        }
        for c in TEXT.iter().flat_map(|s| s.chars()) {
            // SAFETY: the cloned handle owns the live font during lookup.
            unsafe {
                let mut glyph = core::mem::zeroed();
                assert!(rs_lvgl_sys::lv_font_get_glyph_dsc(
                    font.as_ptr(),
                    &mut glyph,
                    c as u32,
                    0
                ));
                assert!(glyph.box_w > 0 && glyph.box_h > 0);
            }
        }
        let mut time = std::time::Duration::ZERO;
        for j in 0..40 {
            let i = j % TEXT.len();
            let now = std::time::Instant::now();
            ui.update(&Page(font.clone(), i)).unwrap();
            let pixels = ui.snapshot().unwrap().pixels;
            time += now.elapsed();
            if pass == 0 && j < TEXT.len() {
                reference.push(pixels);
            } else {
                assert!(pixels == reference[i], "pass={pass}, row={i}");
            }
        }
        drop(font);
        assert!(ui.snapshot().unwrap().pixels == reference[3]);
        ui.unmount();
        if let Some(previous) = steady {
            assert_eq!(used(), previous);
        }
        steady = Some(used());
        println!(
            "FONT mode={mode:?} bytes={bytes} load_us={} frames40_us={}",
            load.as_micros(),
            time.as_micros()
        );
    }
    assert!(reference.windows(2).all(|pair| pair[0] != pair[1]));
    drop(ui);
    // SAFETY: the synchronous UI, glyphs and file owners have retired.
    unsafe {
        display.delete();
        rs_lvgl::deinit();
    }
}
