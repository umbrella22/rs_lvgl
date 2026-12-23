//! Replay ordered commands on one RGB565 scratch strip. Only this opaque six-zone scene can omit the root fill.
use super::{lv, paint, stamp as now, Cell, Damage, Frame};
#[cfg(not(target_os = "none"))]
use super::{RefCell, SCREEN};
use rs_lvgl::transfer::WindowOrder;

const WIDTH: usize = 240;
const BAND: usize = 16;
const CAPACITY: usize = WIDTH * BAND;

#[repr(align(16))]
pub(super) struct Scratch([u8; CAPACITY * 2]);

impl Default for Scratch {
    fn default() -> Self {
        Self([0; CAPACITY * 2])
    }
}

#[cfg(not(target_os = "none"))]
type Windows = RefCell<Vec<(i32, i32, usize, usize)>>;

impl Scratch {
    /// # Safety
    /// Run on the sole UI thread with a live idle display. The frame must
    /// have the direct synchronous backend installed. Never use this path
    /// for a transparent scene, transforms, or deferred draw tasks.
    pub(super) unsafe fn refresh(
        &mut self,
        frame: &Frame,
        disp: *mut lv::lv_display_t,
        damage: Option<&Damage>,
        small_first: bool,
        counts: &Cell<(u32, u32, u32)>,
        #[cfg(not(target_os = "none"))] windows: &Windows,
    ) {
        let mut io = 0;
        let mut pixels = 0;
        let mut transfers = 0;
        let mut render = |[x, y, w, h]: [i32; 4]| {
            let stride = (2 * w as usize + 3) & !3;
            let clip = paint::area([x, y, w, h]);
            let mut buf = lv::lv_draw_buf_t::default();
            let format = lv::lv_color_format_t_LV_COLOR_FORMAT_RGB565;
            assert!(stride * h as usize <= self.0.len());
            // SAFETY: aligned initialized storage covers every padded row.
            // No call retains the descriptor after this synchronous loop.
            assert_eq!(
                unsafe {
                    lv::lv_draw_buf_init(
                        &mut buf,
                        w as u32,
                        h as u32,
                        format,
                        stride as u32,
                        self.0.as_mut_ptr().cast(),
                        self.0.len() as u32,
                    )
                },
                lv::lv_result_t_LV_RESULT_OK
            );
            let mut layer = lv::lv_layer_t {
                draw_buf: &mut buf,
                display: disp,
                buf_area: clip,
                phy_clip_area: clip,
                _clip_area: clip,
                color_format: format,
                opa: 255,
                ..Default::default()
            };
            // SAFETY: the frame draws only through the immediate kernels.
            unsafe {
                paint::draw_layer(frame, &mut layer);
            }
            assert!(layer.draw_task_head.is_null());

            let start = now();
            let src = rs_lvgl::Area {
                x1: x,
                x2: x + w - 1,
                y1: y,
                y2: y + h - 1,
            };
            let a = frame.transfer_area(src);
            // These are outgoing copies of the same fully rendered AA clip.
            let spans = damage.and_then(|d| d.transfer_spans(a)).unwrap_or_default();
            let area = rs_lvgl::Area {
                x1: a.x1,
                x2: a.x2,
                y1: a.y1,
                y2: a.y2,
            };
            let order = if small_first {
                WindowOrder::SmallerFirst
            } else {
                WindowOrder::LeftFirst
            };
            let parts = spans.windows(area, 500, order).unwrap();
            #[cfg(feature = "tiled-transfer")]
            let parts = parts.flat_map(|part| {
                damage
                    .map_or([Some(part), None], |d| {
                        d.tiled_windows(part, 500, small_first)
                            .expect("on-panel transfer")
                    })
                    .into_iter()
                    .flatten()
            });
            for part in parts {
                let left = part.x1;
                let width = (part.x2 - left + 1) as usize;
                let lines = (part.y2 - part.y1 + 1) as usize;
                let offset = (left - x) as usize * 2;
                let rows = self
                    .0
                    .chunks_exact(stride)
                    .skip((part.y1 - y) as usize)
                    .take(lines)
                    .map(|row| &row[offset..offset + 2 * width]);
                assert!(width * lines <= CAPACITY);
                #[cfg(target_os = "none")]
                {
                    // SAFETY: the sole UI task acquires a free staging
                    // slot. Only that copy survives the call. The driver
                    // waits before submission and we drain on frame exit.
                    unsafe {
                        super::esp::send(left, part.y1, width, lines, rows, true);
                    }
                }
                #[cfg(not(target_os = "none"))]
                {
                    windows.borrow_mut().push((left, part.y1, width, lines));
                    SCREEN.with(|p| {
                        let mut p = p.borrow_mut();
                        for (dy, row) in rows.enumerate() {
                            let idx = ((part.y1 as usize + dy) * WIDTH + left as usize) * 2;
                            p[idx..idx + row.len()].copy_from_slice(row);
                        }
                    });
                }
                pixels += (width * lines) as u32;
                transfers += 1;
            }
            io += now().wrapping_sub(start);
        };
        match damage {
            Some(d) => d.tapes().for_each(render),
            None => {
                // Preserve the 16-line clip of the full LVGL reference.
                // Moving the clip boundary changes slanted AA edge pixels.
                for y in (0..320).step_by(BAND) {
                    render([0, y, 240, 16]);
                }
            }
        }
        #[cfg(target_os = "none")]
        {
            let t = now();
            super::esp::drain();
            io += now().wrapping_sub(t);
        }
        counts.set((io, pixels, transfers));
    }
}

// The C3 panel expects the high byte first. Keep an independent scalar
// reference so cropped and unaligned rows check the shared packed path.
#[cfg(any(test, target_os = "none"))]
pub(super) fn wire_row(src: &[u8], dst: &mut [u16], packed: bool) {
    if packed {
        rs_lvgl::transfer::copy_rgb565_swapped(src, dst).unwrap();
    } else {
        assert_eq!(src.len(), core::mem::size_of_val(dst));
        for (v, b) in dst.iter_mut().zip(src.chunks_exact(2)) {
            *v = u16::from_ne_bytes([b[0], b[1]]).swap_bytes();
        }
    }
}

#[test]
fn packed_matches_scalar_for_cropped_and_odd_rows() {
    let mut buf = Scratch::default();
    for (i, byte) in buf.0.iter_mut().enumerate() {
        *byte = (i * 71) as u8;
    }
    for w in 1..=240 {
        for x in 0..4 {
            let row = &buf.0[x..x + 2 * w];
            let mut expected = [0; 240];
            wire_row(row, &mut expected[..w], false);
            for offset in 0..2 {
                let mut dst = [0x1234; 243];
                wire_row(row, &mut dst[offset..offset + w], true);
                assert_eq!(dst[..offset], [0x1234; 1][..offset]);
                assert_eq!(dst[offset..offset + w], expected[..w]);
                assert_eq!(dst[offset + w], 0x1234);
            }
        }
    }
}

#[cfg(test)]
#[test]
fn coverage_tracks_clips_and_translations_without_caching_color() {
    // SAFETY: the host suite serializes LVGL. No display or task escapes this test.
    let runtime = unsafe { rs_lvgl::Lvgl::init() }.unwrap();
    let render = |mode, shape: [i32; 6], color, background| {
        let mut frame = Frame::default();
        frame.rect(42, 28, 156, 172, background);
        let [x, y, u, v, _, last] = shape;
        if last == 0 {
            frame.line(x, y, u, v, color);
        } else {
            frame.tri(shape, color);
        }
        let mut scratch = Scratch::default();
        let mut buf = lv::lv_draw_buf_t::default();
        let format = lv::lv_color_format_t_LV_COLOR_FORMAT_RGB565;
        let clip = paint::area([63, 57, 31, 16]);
        // SAFETY: 31 RGB565 pixels plus two padding bytes per row fit
        // in scratch. The two synchronous kernels use no display state.
        unsafe {
            assert_eq!(
                lv::lv_draw_buf_init(
                    &mut buf,
                    31,
                    16,
                    format,
                    64,
                    scratch.0.as_mut_ptr().cast(),
                    scratch.0.len() as u32,
                ),
                lv::lv_result_t_LV_RESULT_OK
            );
            let mut layer = lv::lv_layer_t {
                draw_buf: &mut buf,
                buf_area: clip,
                phy_clip_area: clip,
                _clip_area: clip,
                color_format: format,
                opa: 255,
                ..Default::default()
            };
            frame.set_replay(super::pfd_draw, mode);
            paint::draw_layer(&frame, &mut layer);
            assert!(layer.draw_task_head.is_null());
        }
        scratch.0
    };
    let mut counts = [0; 7];
    // SAFETY: pfd_counts writes seven unsigned counters on the sole UI thread.
    unsafe { super::pfd_counts(counts.as_mut_ptr()) };
    for dx in -12..=12 {
        for dy in -12..=12 {
            for (x, y, fg, bg) in [
                (75, 64, 0xfc2685, 0x074692),
                (76, 65, 0x00ff00, 0xfeaa05),
                (63, 57, 0xffffff, 0x000000),
                (94, 73, 0x0065fe, 0xffffff),
            ] {
                let reference = render(4, [x, y, x + dx, y + dy, 0, 0], fg, bg);
                for mode in [5, 6] {
                    assert_eq!(
                        reference,
                        render(mode, [x, y, x + dx, y + dy, 0, 0], fg, bg),
                        "mode={mode} origin={x},{y} delta={dx},{dy}"
                    );
                }
            }
        }
    }
    // Include a flat horizon, both slope signs and near-side fallbacks.
    for rise in -90..=90 {
        for end in [76, 96, 480] {
            let points = [-221, 64 - rise, 379, 64 + rise, 79, end];
            let reference = render(6, points, 0x854c1e, 0x146cc4);
            assert_eq!(
                reference,
                render(7, points, 0x854c1e, 0x146cc4),
                "rise={rise} end={end}"
            );
        }
    }
    // SAFETY: read and reset the same synchronous counters, then shut down
    // after dropping all layers. No callbacks or pending draws remain.
    unsafe {
        super::pfd_counts(counts.as_mut_ptr());
        runtime.shutdown();
    }
    assert_eq!(counts[2], 0);
    assert!(counts[5] > 0 && counts[6] > 0);
}
