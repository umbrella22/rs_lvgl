use rs_lvgl::{
    transfer::{
        DirtySpans, PanelTransform, Rgb565Order, Rotation, Staging, TransferDriver, WindowOrder,
    },
    Area, DisplayConfigError as Error,
};

fn rect(x1: i32, y1: i32, x2: i32, y2: i32) -> Area {
    Area { x1, y1, x2, y2 }
}

#[test]
fn clockwise_strip_keeps_the_raster_clip_and_fits_two_driver_slots() {
    let panel = PanelTransform::new(320, 240, Rotation::Clockwise).unwrap();
    let strip = rect(0, 224, 319, 239);
    let data: Vec<_> = (0..5120u16).flat_map(u16::to_ne_bytes).collect();
    let mut windows = panel
        .rgb565_windows(&data, strip, 640, strip, 3840)
        .unwrap();
    let mut queue = Staging::new(Bus::default(), vec![0; 3840], Some(vec![0; 3840]));
    for expected in [rect(4, 0, 15, 319), rect(0, 0, 3, 319)] {
        let window = windows.next().unwrap();
        assert_eq!(window.panel_area(), expected);
        queue
            .send(expected, |slot| window.pack(slot, Rgb565Order::Swapped))
            .unwrap();
    }
    assert!(windows.next().is_none());
    queue.drain().unwrap();
    let (bus, _, _) = queue.into_idle().ok().unwrap();
    assert_eq!(bus.0.len(), 2);
    for (area, data) in bus.0 {
        let mut words = data.into_iter();
        for py in 0..320 {
            for px in area.x1..=area.x2 {
                let source = (15 - px) * 320 + py;
                assert_eq!(words.next(), Some((source as u16).swap_bytes()));
                assert_eq!(panel.logical_point(px, py), Some((py, 239 - px)));
            }
        }
        assert_eq!(words.next(), None);
    }
}

#[derive(Default)]
struct Bus(Vec<(Area, Vec<u16>)>);

impl TransferDriver for Bus {
    type Buffer = Vec<u16>;
    type Pending = (Area, Vec<u16>);
    type Error = Error;

    fn submit(&mut self, area: Area, buf: Vec<u16>) -> Result<Self::Pending, (Vec<u16>, Error)> {
        Ok((area, buf))
    }

    fn wait(&mut self, (area, buf): Self::Pending) -> Result<Vec<u16>, (Self::Pending, Error)> {
        let count = ((area.x2 - area.x1 + 1) * (area.y2 - area.y1 + 1)) as usize;
        self.0.push((area, buf[..count].to_vec()));
        Ok(buf)
    }
}

#[test]
fn all_crops_match_a_full_panel_rotation() {
    // Nonzero strip origin, unaligned storage, padded rows and no final padding.
    let src = rect(2, 1, 6, 4);
    let mut bytes = [0xee; 47];
    for y in 1..=4 {
        for x in 2..=6 {
            let i = 1 + (y - 1) * 12 + (x - 2) * 2;
            bytes[i..i + 2].copy_from_slice(&((y * 257 + x) as u16).to_ne_bytes());
        }
    }
    for rotation in [
        Rotation::None,
        Rotation::Clockwise,
        Rotation::HalfTurn,
        Rotation::CounterClockwise,
    ] {
        let panel = PanelTransform::new(8, 6, rotation).unwrap();
        // Rotate an independent, complete logical pixel grid as the oracle.
        let mut grid: Vec<Vec<_>> = (0..6).map(|y| (0..8).map(|x| (x, y)).collect()).collect();
        let turns = match rotation {
            Rotation::None => 0,
            Rotation::Clockwise => 1,
            Rotation::HalfTurn => 2,
            Rotation::CounterClockwise => 3,
        };
        for _ in 0..turns {
            grid = (0..grid[0].len())
                .map(|x| grid.iter().rev().map(|row| row[x]).collect())
                .collect();
        }
        for (py, row) in grid.iter().enumerate() {
            for (px, &point) in row.iter().enumerate() {
                assert_eq!(panel.logical_point(px as i32, py as i32), Some(point));
            }
        }
        for (x, y) in [
            (-1, 0),
            (0, -1),
            (grid[0].len() as i32, 0),
            (0, grid.len() as i32),
        ] {
            assert_eq!(panel.logical_point(x, y), None);
        }
        for left in 2..=6 {
            for right in left..=6 {
                for top in 1..=4 {
                    for bottom in top..=4 {
                        let crop = rect(left, top, right, bottom);
                        let width = (right - left + 1) as usize;
                        for cap in [width, 2 * width + 1, usize::MAX] {
                            let mut seen = [[false; 8]; 6];
                            for win in panel
                                .rgb565_windows(&bytes[1..], src, 12, crop, cap)
                                .unwrap()
                            {
                                let a = win.panel_area();
                                assert!(win.pixel_count() <= cap);
                                let mut swapped = [0xffff; 21];
                                let mut native = [0xffff; 21];
                                win.pack(&mut native, Rgb565Order::Native).unwrap();
                                win.pack(&mut swapped, Rgb565Order::Swapped).unwrap();
                                let mut n = 0;
                                for py in a.y1..=a.y2 {
                                    for px in a.x1..=a.x2 {
                                        let (x, y) = grid[py as usize][px as usize];
                                        let marked = &mut seen[y as usize][x as usize];
                                        assert!(!*marked);
                                        *marked = true;
                                        let expected = (y * 257 + x) as u16;
                                        assert_eq!(native[n], expected);
                                        assert_eq!(swapped[n], expected.swap_bytes());
                                        n += 1;
                                    }
                                }
                                assert_eq!(n, win.pixel_count());
                                assert!(native[n..]
                                    .iter()
                                    .chain(&swapped[n..])
                                    .all(|&v| v == 0xffff));
                            }
                            for y in 0..6 {
                                for x in 0..8 {
                                    assert_eq!(
                                        seen[y as usize][x as usize],
                                        (left..=right).contains(&x) && (top..=bottom).contains(&y)
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn split_damage_keeps_logical_order_and_source_offsets() {
    let mut dirty = DirtySpans::new();
    dirty.add(2..5).unwrap();
    dirty.add(7..8).unwrap();
    let panel = PanelTransform::new(8, 4, Rotation::Clockwise).unwrap();
    let src = rect(0, 0, 7, 3);
    let data: Vec<_> = (0..32u16).flat_map(u16::to_ne_bytes).collect();
    let mut out = vec![];
    for crop in dirty
        .windows(rect(2, 1, 7, 2), 1, WindowOrder::SmallerFirst)
        .unwrap()
    {
        for win in panel.rgb565_windows(&data, src, 16, crop, 6).unwrap() {
            let mut payload = vec![0; win.pixel_count()];
            win.pack(&mut payload, Rgb565Order::Native).unwrap();
            out.push((win.panel_area(), payload));
        }
    }
    assert_eq!(
        out,
        [
            (rect(1, 7, 2, 7), vec![23, 15]),
            (rect(1, 2, 2, 4), vec![18, 10, 19, 11, 20, 12])
        ]
    );
}

#[test]
fn invalid_geometry_and_short_buffers_fail_before_writing() {
    for (w, h) in [(0, 1), (1, 0), (-1, 1), (1, i32::MIN)] {
        assert!(PanelTransform::new(w, h, Rotation::None).is_err());
    }
    let panel = PanelTransform::new(8, 6, Rotation::Clockwise).unwrap();
    let src = rect(1, 1, 5, 3);
    let data = [0; 30];
    for invalid in [
        rect(2, 1, 1, 2),
        rect(1, 2, 2, 1),
        rect(-1, 0, 0, 0),
        rect(0, 0, 8, 5),
        rect(0, 0, 7, 6),
        rect(i32::MIN, 0, i32::MAX, 0),
    ] {
        assert!(panel.rgb565_windows(&data, invalid, 10, src, 5).is_err());
        assert!(panel.rgb565_windows(&data, src, 10, invalid, 5).is_err());
    }
    for crop in [
        rect(0, 1, 1, 1),
        rect(1, 0, 1, 1),
        rect(5, 3, 6, 3),
        rect(5, 3, 5, 4),
    ] {
        assert!(panel.rgb565_windows(&data, src, 10, crop, 5).is_err());
    }
    for stride in [0, 8, usize::MAX - 1, usize::MAX] {
        assert!(panel.rgb565_windows(&data, src, stride, src, 5).is_err());
    }
    for cap in [0, 4] {
        assert!(panel.rgb565_windows(&data, src, 10, src, cap).is_err());
    }
    assert!(panel.rgb565_windows(&data[..29], src, 10, src, 5).is_err());
    let mut dst = [0x1234; 14];
    let win = panel
        .rgb565_windows(&data, src, 10, src, 15)
        .unwrap()
        .next()
        .unwrap();
    assert_eq!(
        win.pack(&mut dst, Rgb565Order::Swapped),
        Err(Error::BufferTooSmall)
    );
    assert_eq!(dst, [0x1234; 14]);
}

#[test]
fn last_logical_pixel_and_large_stride_do_not_wrap() {
    let side = i32::MAX;
    let panel = PanelTransform::new(side, side, Rotation::Clockwise).unwrap();
    let last = rect(side - 1, side - 1, side - 1, side - 1);
    let bytes = [0xab, 0xcd];
    let win = panel
        .rgb565_windows(&bytes, last, usize::MAX - 1, last, usize::MAX)
        .unwrap()
        .next()
        .unwrap();
    assert_eq!(win.panel_area(), rect(0, side - 1, 0, side - 1));
    let mut word = [0];
    win.pack(&mut word, Rgb565Order::Native).unwrap();
    assert_eq!(word[0].to_ne_bytes(), bytes);
    assert_eq!(panel.logical_point(i32::MIN, i32::MAX), None);
    let two_rows = rect(0, 0, 0, 1);
    assert!(matches!(
        panel.rgb565_windows(&bytes, two_rows, usize::MAX - 1, two_rows, 2),
        Err(Error::BufferTooSmall)
    ));
    assert!(matches!(
        panel.rgb565_windows(&bytes, last, 3, last, 1),
        Err(Error::InvalidStride)
    ));
}
