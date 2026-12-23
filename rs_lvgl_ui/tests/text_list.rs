#![cfg(feature = "components")]
mod common;
use rs_lvgl_ui::prelude::*;

#[derive(Default)]
struct Page {
    y: i32,
    text: bool,
    n: usize,
    changed: bool,
    font: Option<FontResource>,
}
impl App for Page {
    type Action = ScrollOffset;
    fn update(&mut self, s: ScrollOffset) {
        self.y = s.y;
    }
    fn view(&self, _: &Theme) -> View<ScrollOffset> {
        let value = |i| {
            if self.changed {
                format!("AV{i}")
            } else {
                format!("R{i}")
            }
        };
        let view = if self.text {
            virtual_text_list(self.n, value)
                .item_height(20)
                .height(px(60))
                .overscan(1)
                .view(self.y, |s| s)
        } else {
            virtual_list(self.n, |i| label(value(i)))
                .item_height(20)
                .height(px(60))
                .overscan(1)
                .view(self.y, |s| s)
        }
        .unwrap()
        .scrollbar_mode(ScrollbarMode::Off);
        if let Some(f) = &self.font {
            view.font_resource(f.clone())
        } else {
            view
        }
    }
}
#[test]
fn one_label_per_row_preserves_regular_list_pixels() {
    let _lock = common::lock();
    let display = common::init();
    let mut ui = Ui::new(&display, Theme::dark()).unwrap();
    let mut page = Page {
        n: 10000,
        ..Page::default()
    };
    let mut expected = Vec::new();
    for text in [false, true] {
        page.text = text;
        for (index, y) in [0, 4, 20, 41, 43, 88, 12345, 199940, 160, 0]
            .into_iter()
            .enumerate()
        {
            page.y = y;
            ui.update(&page).unwrap();
            let pixels = ui.snapshot().unwrap().pixels;
            if text {
                assert!(pixels == expected[index], "offset {y}");
            } else {
                expected.push(pixels);
            }
            if y == 41 {
                assert_eq!(ui.stats().mounted_nodes, if text { 8 } else { 14 });
            }
        }
        ui.unmount();
    }
    assert_eq!(ui.stats().created_nodes, ui.stats().deleted_nodes);
}

#[test]
fn cached_font_preserves_kerning_masks_and_replacement() {
    struct Glyphs(Option<FontResource>, usize);
    impl App for Glyphs {
        type Action = ();
        fn update(&mut self, _: ()) {}
        fn view(&self, _: &Theme) -> View<()> {
            let s = [
                "AVAVA",
                "AxVTo",
                "012345",
                "67989",
                "Zz!?",
                "WWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWW",
                "\tW",
                "世界",
                "íÅgg",
                "W.M",
                "   ",
            ][self.1];
            let row = label(s).font(Font::montserrat_14());
            if let Some(font) = &self.0 {
                row.font_resource(font.clone())
            } else {
                row
            }
        }
    }
    let _lock = common::lock();
    let display = common::init();
    let mut ui = Ui::new(&display, Theme::dark()).unwrap();
    let mut frames = Vec::new();
    assert!(matches!(
        FontResource::montserrat_14_with_masks(17),
        Err(UiError::InvalidProperty)
    ));
    for pass in 0..8 {
        let font = match pass {
            0 | 7 => None,
            1 => Some(FontResource::cached_montserrat_14().unwrap()),
            _ => Some(FontResource::montserrat_14_with_masks([0, 1, 3, 8, 16][pass - 2]).unwrap()),
        };
        for i in 0..30 {
            ui.update(&Glyphs(font.clone(), i % 11)).unwrap();
            let pixels = ui.snapshot().unwrap().pixels;
            if pass == 0 {
                frames.push(pixels);
            } else {
                assert!(pixels == frames[i], "pass {pass} sample {i}");
            }
        }
    }
    ui.unmount();
}

#[test]
fn equal_windows_recycle_text_labels_and_clear_stale_text() {
    let _lock = common::lock();
    let display = common::init();
    let mut ui = Ui::new(&display, Theme::dark()).unwrap();
    let mut page = Page {
        n: 10000,
        y: 41,
        text: true,
        ..Page::default()
    };
    ui.mount(&page).unwrap();
    let root = common::app_root();
    let addresses: Vec<_> = (1..=6).map(|i| common::child(root, i)).collect();
    let before = ui.stats();
    for y in [61, 81, 41, 179901, 15901] {
        page.y = y;
        page.changed = !page.changed;
        ui.update(&page).unwrap();
        let stats = ui.stats();
        assert_eq!(stats.created_nodes, before.created_nodes);
        assert_eq!(stats.deleted_nodes, before.deleted_nodes);
        assert_eq!(stats.moved_nodes, before.moved_nodes);
        for (i, &obj) in addresses.iter().enumerate() {
            assert_eq!(obj, common::child(root, i as i32 + 1));
            // SAFETY: the mounted label and its LVGL-owned text remain live.
            unsafe {
                let idx = rs_lvgl_sys::lv_obj_get_style_y(obj.as_ptr(), 0) / 20;
                let text = std::ffi::CStr::from_ptr(rs_lvgl_sys::lv_label_get_text(obj.as_ptr()));
                let expected = if page.changed {
                    format!("AV{idx}")
                } else {
                    format!("R{idx}")
                };
                assert_eq!(text.to_bytes(), expected.as_bytes());
            }
        }
    }
    page.n = 0;
    ui.update(&page).unwrap();
    assert_eq!(ui.stats().mounted_nodes, 2);
    ui.unmount();
    assert_eq!(ui.stats().created_nodes, ui.stats().deleted_nodes);
}

#[test]
fn cached_rows_build_only_entering_indices() {
    let cache = TextListCache::default();
    let mut built = Vec::new();
    for (y, rev, n, expected) in [
        (41, 0, 10000, vec![1, 2, 3, 4, 5, 6]),
        (61, 0, 10000, vec![7]),
        (61, 0, 10000, vec![]),
        (21, 0, 10000, vec![0, 1]),
        (21, 1, 10000, vec![0, 1, 2, 3, 4, 5]),
        (199940, 1, 10000, vec![9996, 9997, 9998, 9999]),
        (0, 1, 0, vec![]),
        (0, 1, 3, vec![0, 1, 2]),
    ] {
        built.clear();
        let _view = virtual_text_list(n, |i| {
            built.push(i);
            format!("{rev}-{i}")
        })
        .item_height(20)
        .height(px(60))
        .overscan(1)
        .view_cached(y, &cache, rev, |s| s)
        .unwrap();
        assert_eq!(built, expected, "y={y}");
    }
}

#[test]
fn cached_text_survives_eviction_and_matches_fresh_frames() {
    struct Held(core::cell::RefCell<Option<View<ScrollOffset>>>);
    impl App for Held {
        type Action = ScrollOffset;
        fn update(&mut self, _: ScrollOffset) {}
        fn view(&self, _: &Theme) -> View<ScrollOffset> {
            self.0.take().unwrap()
        }
    }
    let _lock = common::lock();
    let display = common::init();
    let mut ui = Ui::new(&display, Theme::dark()).unwrap();
    let cache = TextListCache::default();
    let build = |y, rev, cached| {
        let list = virtual_text_list(10000, |i| format!("{rev}-{i}"))
            .item_height(20)
            .height(px(60))
            .overscan(1);
        let node = if cached {
            list.view_cached(y, &cache, rev, |s| s)
        } else {
            list.view(y, |s| s)
        }
        .unwrap()
        .scrollbar_mode(ScrollbarMode::Off);
        Held(core::cell::RefCell::new(Some(node)))
    };
    let steps = [(41, 0), (61, 0), (61, 1), (21, 1), (199940, 1), (0, 2)];
    let mut expected = vec![];
    for (y, rev) in steps {
        ui.update(&build(y, rev, false)).unwrap();
        expected.push(ui.snapshot().unwrap().pixels);
    }
    ui.unmount();
    // Materialize every view before mounting any of them. A cache hit
    // must not borrow from the previous view or a mutable slot.
    let held = steps.map(|(y, rev)| build(y, rev, true));
    cache.clear();
    for (i, app) in held.iter().enumerate() {
        ui.update(app).unwrap();
        assert!(ui.snapshot().unwrap().pixels == expected[i], "step {i}");
    }
    let before = ui.snapshot().unwrap().pixels;
    let bad = virtual_text_list(1, |_| "a\0b")
        .item_height(20)
        .height(px(60))
        .view_cached(0, &cache, 3, |s| s)
        .unwrap();
    assert!(matches!(
        ui.update(&Held(core::cell::RefCell::new(Some(bad)))),
        Err(UiError::InvalidProperty)
    ));
    assert!(ui.snapshot().unwrap().pixels == before);
    ui.update(&build(0, 4, true)).unwrap();
    ui.unmount();
    assert_eq!(ui.stats().created_nodes, ui.stats().deleted_nodes);
}

#[test]
fn invalid_geometry_does_not_evict_and_clear_forces_rebuild() {
    let cache = TextListCache::default();
    let calls = core::cell::Cell::new(0);
    let build = |h| {
        virtual_text_list(10000, |_| {
            calls.set(calls.get() + 1);
            "line"
        })
        .item_height(h)
        .height(px(60))
        .overscan(1)
        .view_cached(41, &cache, 0, |s| s)
    };
    build(20).unwrap();
    assert_eq!(calls.get(), 6);
    assert!(matches!(build(0), Err(UiError::InvalidProperty)));
    build(20).unwrap();
    assert_eq!(calls.get(), 6);
    cache.clear();
    build(20).unwrap();
    assert_eq!(calls.get(), 12);
}

#[test]
fn cached_window_resizes_build_only_the_set_difference() {
    let cache = TextListCache::default();
    let mut previous = 0..0;
    for (y, height, extra) in [
        (94, 60, 1),
        (94, 150, 4),
        (80, 21, 1),
        (40, 80, 2),
        (24, 41, 0),
        (0, 40, 0),
        (0, 40, 0),
        (400, 20, 1),
        (60, 60, 1),
    ] {
        let mut built = vec![];
        let list = virtual_text_list(10000, |i| {
            built.push(i);
            format!("Line {i}")
        })
        .item_height(20)
        .height(px(height))
        .overscan(extra);
        let window = list.window_at(y).unwrap();
        let _view = list.view_cached(y, &cache, 0, |s| s).unwrap();
        assert_eq!(
            built,
            window
                .clone()
                .filter(|i| !previous.contains(i))
                .collect::<Vec<_>>()
        );
        previous = window;
    }
}

#[test]
fn compact_rows_follow_geometry_mapping_and_extra_children() {
    struct Screen {
        cache: TextListCache,
        compact: bool,
        y: i32,
        height: i16,
        extra: bool,
    }
    impl App for Screen {
        type Action = i32;
        fn update(&mut self, y: i32) {
            self.y = y;
        }
        fn view(&self, _: &Theme) -> View<i32> {
            let list = virtual_text_list(10_000, |i| format!("Row {i}"))
                .height(px(72))
                .item_height(self.height)
                .overscan(1);
            let view = if self.compact {
                list.view_cached(self.y, &self.cache, 0, |s| s)
            } else {
                list.view(self.y, |s| s)
            }
            .unwrap()
            .map(|s| s.y);
            view.child_if(self.extra, || label("tail").key(Key::Named("tail")))
        }
    }
    let _guard = common::lock();
    let display = common::init();
    let mut ui = Ui::new(&display, Theme::dark()).unwrap();
    let mut page = Screen {
        cache: Default::default(),
        compact: false,
        y: 0,
        height: 18,
        extra: false,
    };
    let mut frames = Vec::new();
    for compact in [false, true] {
        page.compact = compact;
        for (i, (y, h, extra)) in [
            (72, 18, false),
            (90, 18, false),
            (18000, 18, false),
            (37, 19, false),
            (37, 19, true),
            (18, 19, false),
            (0, 24, false),
        ]
        .into_iter()
        .enumerate()
        {
            page.y = y;
            page.height = h;
            page.extra = extra;
            ui.update(&page).unwrap();
            let pixels = ui.snapshot().unwrap().pixels;
            if compact {
                assert!(pixels == frames[i], "frame {i}");
            } else {
                frames.push(pixels);
            }
        }
        ui.unmount();
        assert_eq!(ui.stats().created_nodes, ui.stats().deleted_nodes);
    }
}

#[test]
fn over_budget_does_not_evict_indexed_text_or_format_a_row() {
    let heights = RowHeights::new(&[15, 25, 19, 32, 15]).unwrap();
    let cache = TextListCache::default();
    let calls = core::cell::Cell::new(0);
    let build = |y, max| {
        virtual_text_list(5, |i| {
            calls.set(calls.get() + 1);
            if i % 2 == 0 {
                "短文本"
            } else {
                "a long string beyond inline capacity"
            }
        })
        .row_heights(&heights)
        .height(px(40))
        .overscan(0)
        .max_rows(max)
        .view_cached(y, &cache, 0, |s| s)
    };
    build(0, 2).unwrap();
    assert!(matches!(
        build(40, 1),
        Err(UiError::RowBudgetExceeded {
            required: 2,
            limit: 1
        })
    ));
    build(0, 2).unwrap();
    assert_eq!(calls.get(), 2);
}

#[test]
fn cached_variable_rows_match_uncached_after_slot_and_height_changes() {
    struct Lines {
        heights: RowHeights,
        y: i32,
        cache: Option<TextListCache>,
    }
    impl App for Lines {
        type Action = ScrollOffset;
        fn update(&mut self, _: ScrollOffset) {}
        fn view(&self, _: &Theme) -> View<ScrollOffset> {
            let list = virtual_text_list(8, |i| match i % 3 {
                0 => format!("{i}1234567890123"),
                1 => format!("{i}12345678901234"),
                _ => format!("Row {i}"),
            })
            .row_heights(&self.heights)
            .height(px(56))
            .overscan(0);
            match &self.cache {
                Some(cache) => list.view_cached(self.y, cache, 1, |s| s),
                None => list.view(self.y, |s| s),
            }
            .unwrap()
            .scrollbar_mode(ScrollbarMode::Off)
        }
    }
    let _lock = common::lock();
    let display = common::init();
    let mut ui = Ui::new(&display, Theme::dark()).unwrap();
    let mut lines = Lines {
        heights: RowHeights::new(&[22, 34, 29, 27, 18, 38, 24, 32]).unwrap(),
        y: 0,
        cache: None,
    };
    let mut frames = Vec::new();
    for cached in [false, true] {
        lines.cache = cached.then(TextListCache::default);
        for (i, y) in [0, 56, 112, 168, 153, 44, 22, 1, 0].into_iter().enumerate() {
            lines.y = y;
            ui.update(&lines).unwrap();
            let pixels = ui.snapshot().unwrap().pixels;
            if cached {
                assert!(pixels == frames[i], "offset {y}");
            } else {
                frames.push(pixels);
            }
        }
        ui.unmount();
    }
}
