use rs_lvgl::{
    transfer::{
        copy_rgb565_swapped, DirtySpans, FrameStats, Staging, TransferDriver, WindowOrder::*,
    },
    Area, ColorFormat, DisplayBuffers, DisplayBuilder, PixelBuffer,
};
use std::{cell::RefCell, num::NonZeroU32, rc::Rc};

const AREA: Area = Area {
    x1: -10,
    x2: 8,
    y1: 4,
    y2: 6,
};

#[test]
fn split_only_at_interior_gaps_and_never_discard_damage() {
    let mut band = DirtySpans::new();
    assert_eq!(band.ranges().count(), 0);
    assert!(band.windows(Area { y2: 3, ..AREA }, 0, LeftFirst).is_err());
    band.add(6..9).unwrap();
    band.add(-10..-1).unwrap();
    let before = band;
    band.add(0..0).unwrap();
    assert!(band.add(std::ops::Range { start: 4, end: 3 }).is_err());
    assert_eq!(band, before);
    let windows = |a, t, o| band.windows(a, t, o).unwrap().collect::<Vec<_>>();
    let left = Area { x2: -2, ..AREA };
    let right = Area { x1: 6, ..AREA };
    assert_eq!(windows(AREA, 21, LeftFirst), [left, right]);
    assert_eq!(windows(AREA, 21, SmallerFirst), [right, left]);
    assert_eq!(windows(AREA, 22, LeftFirst), [AREA]);
    assert_eq!(windows(left, 0, LeftFirst), [left]);
    let one = Area {
        x1: 0,
        x2: 0,
        ..AREA
    };
    assert_eq!(windows(one, 0, LeftFirst), [one]);
    let spans = [-10..-8, -8..-6, -7..-5, -9..9, 0..1, 2..3, 6..9];
    for a in &spans {
        for b in &spans {
            for c in &spans {
                for d in &spans {
                    let mut s = DirtySpans::default();
                    for x in [a, b, c, d] {
                        s.add(x.clone()).unwrap();
                    }
                    let ranges = s.ranges().collect::<Vec<_>>();
                    assert!(ranges.len() <= 2 && ranges.windows(2).all(|p| p[0].end < p[1].start));
                    for x in [a, b, c, d] {
                        assert!(ranges.iter().any(|r| r.start <= x.start && r.end >= x.end));
                        assert!(s
                            .windows(AREA, 1, SmallerFirst)
                            .unwrap()
                            .any(|r| r.x1 <= x.start && r.x2 >= x.end - 1));
                    }
                }
            }
        }
    }
}

#[test]
fn extreme_coordinates_and_thresholds() {
    let mut band = DirtySpans::new();
    band.add(i32::MIN..i32::MIN + 1).unwrap();
    band.add(5..6).unwrap();
    band.add(i32::MAX - 1..i32::MAX).unwrap();
    let area = Area {
        x1: i32::MIN,
        y1: i32::MIN,
        x2: i32::MAX,
        y2: i32::MAX,
    };
    let v = band
        .windows(area, u32::MAX, LeftFirst)
        .unwrap()
        .collect::<Vec<_>>();
    assert_eq!(
        v,
        [
            Area {
                x2: i32::MIN,
                ..area
            },
            Area { x1: 5, ..area }
        ]
    );
}

#[test]
fn swap_only_the_requested_pixels() {
    let bytes: Vec<_> = (0..=255).collect();
    for offset in 0..4 {
        for width in 0..=126 {
            let src = &bytes[offset..offset + 2 * width];
            for start in 1..3 {
                let mut dst = [0x5555; 130];
                copy_rgb565_swapped(src, &mut dst[start..start + width]).unwrap();
                for (pixel, b) in dst[start..].iter().zip(src.as_chunks::<2>().0) {
                    assert_eq!(pixel.to_ne_bytes(), [b[1], b[0]]);
                }
                assert_eq!(dst[start - 1], 0x5555);
                assert_eq!(dst[start + width], 0x5555);
            }
        }
    }
    let mut dst = [123, 456];
    for len in [0, 2, 3, 5, 6] {
        assert!(copy_rgb565_swapped(&bytes[..len], &mut dst).is_err());
        assert_eq!(dst, [123, 456]);
    }
}

#[derive(Default)]
struct Driver {
    events: Rc<RefCell<Vec<u8>>>,
    retry_wait: bool,
    retry_send: bool,
}
impl TransferDriver for Driver {
    type Buffer = u8;
    type Pending = u8;
    type Error = &'static str;
    fn submit(&mut self, _: Area, b: u8) -> Result<u8, (u8, Self::Error)> {
        self.events.borrow_mut().push(b + 10);
        if std::mem::take(&mut self.retry_send) {
            Err((b, "send"))
        } else {
            Ok(b)
        }
    }
    fn wait(&mut self, b: u8) -> Result<u8, (u8, Self::Error)> {
        self.events.borrow_mut().push(b + 20);
        if std::mem::take(&mut self.retry_wait) {
            Err((b, "wait"))
        } else {
            Ok(b)
        }
    }
}

#[test]
fn only_a_free_slot_can_overlap_the_preceding_transfer() {
    for (second, expected) in [
        (None, [1, 11, 21, 1, 11, 21, 1, 11, 21]),
        (Some(2), [1, 11, 2, 21, 12, 1, 22, 11, 21]),
    ] {
        let driver = Driver::default();
        let events = driver.events.clone();
        let mut queue = Staging::new(driver, 1, second);
        for _ in 0..3 {
            queue
                .send(AREA, |slot| {
                    events.borrow_mut().push(*slot);
                    Ok(())
                })
                .unwrap();
        }
        let mut queue = queue.into_idle().err().unwrap();
        queue.drain().unwrap();
        queue.drain().unwrap();
        assert_eq!(events.borrow().as_slice(), expected);
        let (_, a, b) = queue.into_idle().ok().unwrap();
        assert_eq!(
            (a, b),
            if second.is_some() {
                (2, Some(1))
            } else {
                (1, None)
            }
        );
    }
}

#[test]
fn rendering_and_staging_overlap_at_different_boundaries() {
    use std::cell::Cell;

    // Logical ticks only. No sleeping or dependence on a particular display.
    struct Bus<'a>(&'a Cell<u32>);

    impl TransferDriver for Bus<'_> {
        type Buffer = u32;
        type Pending = (u32, u32);
        type Error = ();

        fn submit(&mut self, _: Area, duration: u32) -> Result<Self::Pending, (u32, ())> {
            Ok((duration, self.0.get() + duration))
        }

        fn wait(&mut self, pending: Self::Pending) -> Result<u32, (Self::Pending, ())> {
            let (duration, ready) = pending;
            self.0.set(self.0.get().max(ready));
            Ok(duration)
        }
    }

    let run = |second, immediate| {
        let clock = Cell::new(0);
        let mut queue = Staging::new(Bus(&clock), 0, second);
        for (draw, pack, transfer) in [(1, 2, 9), (5, 2, 4), (7, 1, 6)] {
            // Rendering uses independent scratch space, even with one slot.
            clock.set(clock.get() + draw);
            queue
                .send(AREA, |slot| {
                    clock.set(clock.get() + pack);
                    *slot = transfer;
                    Ok(())
                })
                .unwrap();
            if immediate {
                queue.drain().unwrap();
            }
        }
        queue.drain().unwrap();
        clock.get()
    };

    // Immediate retirement adds every duration. A single staging slot
    // hides 5 + 4 ticks. A second also hides 2 ticks of the second pack.
    assert_eq!(run(Some(0), true), 37);
    assert_eq!(run(None, false), 28);
    assert_eq!(run(Some(0), false), 26);
}

#[test]
fn failure_never_exposes_a_pending_slot_or_submits_stale_data() {
    let mut queue = Staging::new(
        Driver {
            retry_wait: true,
            retry_send: true,
            ..Default::default()
        },
        1,
        Some(2),
    );
    assert_eq!(queue.send(AREA, |_| Ok(())), Err("send"));
    queue
        .send(AREA, |b| {
            assert_eq!(*b, 1);
            Ok(())
        })
        .unwrap();
    assert_eq!(
        queue.send(AREA, |b| {
            assert_eq!(*b, 2);
            Err("prepare")
        }),
        Err("prepare")
    );
    assert_eq!(
        queue.send(AREA, |b| {
            assert_eq!(*b, 2);
            Ok(())
        }),
        Err("wait")
    );
    queue
        .send(AREA, |b| {
            assert_eq!(*b, 2);
            Ok(())
        })
        .unwrap();
    queue.drain().unwrap();
    let (driver, a, b) = queue.into_idle().ok().unwrap();
    assert_eq!((a, b), (1, Some(2)));
    assert_eq!(driver.events.borrow().as_slice(), [11, 11, 21, 21, 12, 22]);
    let mut single = Staging::new(
        Driver {
            retry_wait: true,
            ..Default::default()
        },
        1,
        None,
    );
    single.send(AREA, |_| Ok(())).unwrap();
    assert_eq!(single.send(AREA, |_| panic!("still busy")), Err("wait"));
    single.drain().unwrap();
}

#[test]
fn timing_counts_changed_completions_and_handles_clock_wrap() {
    let mut s = FrameStats::default();
    let budget = NonZeroU32::new(10).unwrap();
    assert!(s.record(u32::MAX - 4, 5, 50, 2, budget));
    assert!(s.record(6, 7, 0, 0, budget));
    assert!(s.record(12, 23, 1, 1, budget));
    assert!(s.record(25, 33, 5, 3, budget));
    let c = *s.counts();
    assert_eq!((c.frames, c.idle, c.missed, c.late), (3, 1, 1, 1));
    assert_eq!(
        (c.work_us, c.elapsed_us, c.pixels, c.windows),
        (29, 28, 56, 6)
    );
    assert!(!s.record(30, 35, 1, 1, budget));
    assert!(!s.record(34, 35, 0, 1, budget));
    assert!(!s.record(34, 35, 1, 0, budget));
    assert_eq!(*s.counts(), c);
}

#[derive(Default)]
struct Panel(Vec<(Area, Vec<u16>)>);
impl TransferDriver for Panel {
    type Buffer = Box<[u16]>;
    type Pending = (Area, Box<[u16]>);
    type Error = rs_lvgl::DisplayConfigError;
    fn submit(
        &mut self,
        area: Area,
        b: Self::Buffer,
    ) -> Result<Self::Pending, (Self::Buffer, Self::Error)> {
        Ok((area, b))
    }
    fn wait(
        &mut self,
        (area, b): Self::Pending,
    ) -> Result<Self::Buffer, (Self::Pending, Self::Error)> {
        let pixels = ((area.x2 - area.x1 + 1) * (area.y2 - area.y1 + 1)) as usize;
        self.0.push((area, b[..pixels].to_vec()));
        Ok(b)
    }
}

#[test]
fn native_partial_copies_before_reuse_and_drains_the_last_window() {
    // SAFETY: serialized test, sole UI owner, initialized heap.
    let runtime = unsafe { rs_lvgl::Lvgl::init() }.unwrap();
    let slot = || vec![0; 35].into_boxed_slice();
    let queue = Rc::new(RefCell::new(Staging::new(
        Panel::default(),
        slot(),
        Some(slot()),
    )));
    let q = queue.clone();
    let failed = Rc::new(std::cell::Cell::new(false));
    let failure = failed.clone();
    let display = DisplayBuilder::new(7, 5)
        .color_format(ColorFormat::Rgb565)
        .buffers(DisplayBuffers::Single(PixelBuffer::Static(Box::leak(
            vec![0; 32].into_boxed_slice(),
        ))))
        .build(move |flush| {
            let result = q.borrow_mut().send(flush.area, |dst| {
                // SAFETY: copy active rows during the synchronous flush only.
                // No LVGL reentry, padding, or native references retained.
                for (row, out) in unsafe { flush.rows() }.zip(dst.as_chunks_mut::<7>().0) {
                    copy_rgb565_swapped(row, out)?;
                }
                Ok(())
            });
            if result.is_err() {
                failure.set(true);
            }
        })
        .unwrap();
    // SAFETY: live display with no outstanding native loans. The queue
    // owns separate storage and is drained before teardown.
    unsafe {
        let raw = display.raw().as_ptr();
        let screen = rs_lvgl::sys::lv_display_get_screen_active(raw);
        rs_lvgl::sys::lv_obj_set_style_bg_color(screen, rs_lvgl::sys::lv_color_make(255, 0, 0), 0);
        rs_lvgl::sys::lv_obj_set_style_bg_opa(screen, 255, 0);
        rs_lvgl::sys::lv_refr_now(raw);
        queue.borrow_mut().drain().unwrap();
        display.delete();
        runtime.shutdown();
    }
    assert!(!failed.get());
    let (panel, _, _) = Rc::try_unwrap(queue)
        .ok()
        .unwrap()
        .into_inner()
        .into_idle()
        .ok()
        .unwrap();
    assert!(panel.0.len() > 1);
    let mut y = 0;
    for (area, bytes) in panel.0 {
        assert_eq!((area.x1, area.x2, area.y1), (0, 6, y));
        assert!(bytes.iter().all(|p| p.swap_bytes() == 0xf800));
        y = area.y2 + 1;
    }
    assert_eq!(y, 5);
}
