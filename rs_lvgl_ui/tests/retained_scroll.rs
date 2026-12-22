#![cfg(all(feature = "components", feature = "alloc"))]
mod common;
use rs_lvgl::{ColorFormat, PixelBuffer};
use rs_lvgl_ui::prelude::*;

struct Page {
    y: i32,
    revision: u64,
    overlay: bool,
}
impl App for Page {
    type Action = ScrollOffset;
    fn update(&mut self, s: ScrollOffset) {
        self.y = s.y;
    }
    fn view(&self, _: &Theme) -> View<ScrollOffset> {
        virtual_text_list(1000, |i| format!("{} {i}", self.revision))
            .height(px(64))
            .item_height(16)
            .view(self.y, |s| s)
            .unwrap()
            .scrollbar_mode(ScrollbarMode::Off)
    }
    fn overlay(&self, _: &Theme) -> Option<View<ScrollOffset>> {
        self.overlay
            .then(|| label("overlay").background(Color::rgb(90, 20, 180)))
    }
}

fn frames(fmt: ColorFormat, partial: bool) -> Vec<Vec<u8>> {
    const W: usize = 63;
    let buffer = PixelBuffer::Owned(vec![0; 192 * 4].into_boxed_slice());
    let (display, mut surface) = RetainedScroll::register(W as u16, 64, fmt, buffer).unwrap();
    let mut ui = Ui::new(&display, Theme::dark()).unwrap();
    let mut page = Page {
        y: 0,
        revision: 0,
        overlay: false,
    };
    let mut out = vec![];
    let mut panel = vec![0; W * 64 * fmt.bytes_per_pixel()];
    let stride = W * fmt.bytes_per_pixel();
    for (i, y) in [
        0, 8, 16, 41, 40, 39, 39, 39, 101, 300, 290, 288, 286, 284, 282, 280, 2000, 2008, 2009,
    ]
    .into_iter()
    .enumerate()
    {
        page.y = y;
        if i == 7 {
            page.revision += 1;
        }
        page.overlay = i == 10;
        if i == 13 {
            surface.invalidate();
        }
        if i == 17 {
            // SAFETY: queue a native repaint outside the exposed band on
            // the same live screen. The transaction must preserve it.
            unsafe {
                let screen = rs_lvgl_sys::lv_display_get_screen_active(display.raw().as_ptr());
                rs_lvgl_sys::lv_obj_invalidate(screen);
            }
        }
        if i == 15 {
            // SAFETY: the dedicated display and screen remain live. Even a
            // failed update must restore invalidation and discard reuse.
            unsafe {
                assert_eq!(
                    surface.refresh(&display, || Err(UiError::InvalidProperty)),
                    Err(UiError::InvalidProperty)
                );
                assert!(rs_lvgl_sys::lv_display_is_invalidation_enabled(
                    display.raw().as_ptr()
                ));
            }
        }
        // SAFETY: dedicated synchronous display. The only change within a
        // revision is vertical translation. Overlays force full frames.
        let change = unsafe {
            surface.refresh(&display, || {
                ui.update(&page)?;
                Ok((partial && !page.overlay).then_some((page.y, page.revision)))
            })
        }
        .unwrap();
        let expected = if partial {
            [
                64, 8, 8, 25, 1, 1, 0, 64, 62, 64, 64, 64, 2, 64, 2, 64, 64, 64, 1,
            ][i]
        } else {
            64
        };
        assert_eq!(change.rendered_pixels, W * expected, "step {i}");
        assert_eq!(change.rows.len(), expected);
        if i == 1 && partial {
            assert_eq!(change.flushes, 2);
        }
        let offset = change.shift_y.unsigned_abs() as usize * stride;
        if change.shift_y < 0 {
            panel.copy_within(offset.., 0);
        } else if change.shift_y > 0 {
            panel.copy_within(..(64 * stride - offset), offset);
        }
        let range = change.rows.start * stride..change.rows.end * stride;
        panel[range.clone()].copy_from_slice(&surface.pixels()[range]);
        assert!(panel == *surface.pixels(), "present step {i}");
        out.push(panel.clone());
    }
    drop(ui);
    // SAFETY: synchronous callbacks have returned and the UI is gone.
    unsafe {
        display.delete();
    }
    out
}
#[test]
fn retained_frames_equal_full_refresh_in_both_directions() {
    let _lock = common::lock();
    rs_lvgl::init();
    for format in [ColorFormat::Rgb888, ColorFormat::Rgb565] {
        let full = frames(format, false);
        let partial = frames(format, true);
        for (i, (a, b)) in full.iter().zip(partial).enumerate() {
            assert!(
                *a == b,
                "{format:?} step {i} mismatch at {:?}",
                a.iter().zip(&b).position(|(a, b)| a != b)
            );
        }
    }
    // SAFETY: all test displays were explicitly deleted.
    unsafe {
        rs_lvgl::deinit();
    }
}

struct RamPanel {
    stride: usize,
    bytes: Vec<u8>,
    top: usize,
    writes: Vec<(usize, usize)>,
    fail: std::rc::Rc<std::cell::Cell<Option<usize>>>,
}
impl RamPanel {
    fn checkpoint(&self) -> Result<(), usize> {
        if let Some(n) = self.fail.take() {
            if n == 0 {
                return Err(self.top);
            }
            self.fail.set(Some(n - 1));
        }
        Ok(())
    }
    fn visible(&self) -> Vec<u8> {
        let mut frame = self.bytes.clone();
        frame.rotate_left(self.stride * self.top);
        frame
    }
}
impl ScrollPanel for RamPanel {
    type Error = usize;
    fn write_rows(&mut self, first: u16, bytes: &[u8]) -> Result<(), usize> {
        self.checkpoint()?;
        let pos = first as usize * self.stride;
        assert!(!bytes.is_empty() && bytes.len() % self.stride == 0);
        self.bytes[pos..pos + bytes.len()].copy_from_slice(bytes);
        self.writes.push((first.into(), bytes.len() / self.stride));
        Ok(())
    }
    fn set_start_row(&mut self, first: u16) -> Result<(), usize> {
        self.checkpoint()?;
        self.top = first.into();
        Ok(())
    }
}

#[test]
fn physical_rows_wrap_in_both_directions_and_resync_after_failure() {
    let _lock = common::lock();
    rs_lvgl::init();
    let steps = [
        0, 8, 57, 70, 55, 55, 63, 63, 74, 82, 90, 98, 106, 1400, 1399, 1398, 1455, 1468, 1469,
    ];
    for format in [
        ColorFormat::Rgb565,
        ColorFormat::Rgb888,
        ColorFormat::Rgb565Swapped,
    ] {
        let stride = 63 * format.bytes_per_pixel();
        let mut expected = Vec::new();
        for reference in [true, false] {
            let fail = std::rc::Rc::new(std::cell::Cell::new(None));
            let panel = RamPanel {
                stride,
                bytes: vec![0; stride * 64],
                top: 0,
                writes: vec![],
                fail: fail.clone(),
            };
            let buffer = PixelBuffer::Owned(vec![0; stride * 16].into_boxed_slice());
            let (display, mut surface) =
                PanelScroll::register(63, 64, format, buffer, panel).unwrap();
            let mut ui = Ui::new(&display, Theme::dark()).unwrap();
            for (i, y) in steps.into_iter().enumerate() {
                let page = Page {
                    y,
                    revision: u64::from(i >= 7),
                    overlay: i == 14,
                };
                let before = surface.panel().writes.len();
                if !reference && matches!(i, 8 | 10 | 17) {
                    fail.set(Some(if i == 8 { 0 } else { 1 }));
                }
                if !reference && i == 12 {
                    // SAFETY: request additional damage on this live display.
                    unsafe {
                        rs_lvgl_sys::lv_obj_invalidate(rs_lvgl_sys::lv_display_get_screen_active(
                            display.raw().as_ptr(),
                        ));
                    }
                }
                // SAFETY: private live display with synchronous RAM panel and
                // no animations or fixed content on translated frames.
                let damage = unsafe {
                    surface.refresh(&display, || {
                        ui.update(&page)?;
                        Ok((!reference && !page.overlay).then_some((y, page.revision)))
                    })
                };
                if !reference && matches!(i, 8 | 10 | 17) {
                    assert!(matches!(damage, Err(PanelError::Transfer(_))));
                    if i == 17 {
                        assert_eq!(&surface.panel().writes[before..], [(57, 7)]);
                    }
                    continue;
                }
                let damage = damage.unwrap();
                let controller = surface.panel();
                let writes = &controller.writes[before..];
                let rows: Vec<_> = writes.iter().flat_map(|&(y, n)| y..y + n).collect();
                if reference {
                    assert_eq!(rows, (0..64).collect::<Vec<_>>());
                    expected.push(surface.panel().visible());
                } else {
                    assert!(
                        surface.panel().visible() == expected[i],
                        "{format:?}, step {i}"
                    );
                    assert_eq!(writes.iter().map(|w| w.1).sum::<usize>(), damage.rows.len());
                    match i {
                        1 => assert_eq!(writes, [(0, 8)]),
                        3 => assert_eq!(writes, [(57, 7), (0, 6)]),
                        4 => assert_eq!(writes, [(55, 9), (0, 6)]),
                        5 => assert!(writes.is_empty()),
                        7 | 9 | 11 | 12 | 13 | 14 | 15 | 18 => {
                            assert_eq!(rows.len(), 64);
                            assert_eq!(
                                rows,
                                (controller.top..controller.top + 64)
                                    .map(|i| i % 64)
                                    .collect::<Vec<_>>()
                            );
                        }
                        _ => {}
                    }
                }
            }
            drop(ui);
            // SAFETY: all transfers have returned and UI resources are gone.
            unsafe {
                display.delete();
            }
        }
    }
    // SAFETY: all test displays were deleted synchronously.
    unsafe {
        rs_lvgl::deinit();
    }
}

#[test]
fn streaming_panel_matches_packed_frames_across_geometries() {
    let _lock = common::lock();
    rs_lvgl::init();
    for (w, h) in [
        (63u16, 64u16),
        (128, 128),
        (240, 240),
        (320, 240),
        (480, 320),
    ] {
        for fmt in [
            ColorFormat::Rgb565,
            ColorFormat::Rgb888,
            ColorFormat::Rgb565Swapped,
        ] {
            let stride = w as usize * fmt.bytes_per_pixel();
            let buffer = || PixelBuffer::Owned(vec![0; stride * 7].into_boxed_slice());
            let (display, mut packed) = RetainedScroll::register(w, h, fmt, buffer()).unwrap();
            let paint = |display: &rs_lvgl::Display| {
                // SAFETY: active screen belongs to this live, synchronous display.
                unsafe {
                    let obj = rs_lvgl_sys::lv_display_get_screen_active(display.raw().as_ptr());
                    rs_lvgl_sys::lv_obj_set_style_bg_color(
                        obj,
                        rs_lvgl_sys::lv_color_hex(0x128A57),
                        0,
                    );
                }
            };
            paint(&display);
            // SAFETY: dedicated test display and synchronous refresh.
            unsafe {
                packed.refresh(&display, || Ok(None)).unwrap();
                display.delete();
            }
            let panel = RamPanel {
                stride,
                bytes: vec![0; stride * h as usize],
                top: 0,
                writes: vec![],
                fail: Default::default(),
            };
            let (display, mut surface) = PanelScroll::register(w, h, fmt, buffer(), panel).unwrap();
            paint(&display);
            // SAFETY: uniform background permits translation. A narrow queued
            // update must be repainted even when the requested offset is stable.
            unsafe {
                surface.refresh(&display, || Ok(Some((0, 0)))).unwrap();
                assert_eq!(surface.panel().visible().as_slice(), &*packed.pixels());
                surface.refresh(&display, || Ok(Some((9, 0)))).unwrap();
                let area = rs_lvgl_sys::lv_area_t {
                    x1: 2,
                    x2: 5,
                    y1: 7,
                    y2: 10,
                };
                rs_lvgl_sys::lv_obj_invalidate_area(
                    rs_lvgl_sys::lv_display_get_screen_active(display.raw().as_ptr()),
                    &area,
                );
                let damage = surface.refresh(&display, || Ok(Some((9, 0)))).unwrap();
                assert_eq!(damage.rows, 0..h as usize);
                let panel = surface.into_panel();
                assert_eq!(panel.visible().as_slice(), &*packed.pixels());
                assert!(panel.writes.iter().all(|&(_, rows)| rows <= 7));
                display.delete();
            }
        }
    }
    // SAFETY: all displays deleted after their last synchronous transfer.
    unsafe {
        rs_lvgl::deinit();
    }
}
