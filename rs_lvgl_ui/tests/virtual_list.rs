#![cfg(feature = "components")]
mod common;

use rs_lvgl_sys as sys;
use rs_lvgl_ui::prelude::*;
use std::cell::RefCell;

#[derive(Clone)]
enum Msg {
    Scroll(ScrollOffset),
    Click(usize),
}

#[derive(Default)]
struct Page {
    count: usize,
    y: i32,
    built: RefCell<Vec<usize>>,
    clicked: Option<usize>,
    eager: bool,
}

fn item(i: usize) -> View<Msg> {
    label(format!("R{i}"))
        .key(Key::Id(i as u64))
        .on_click(Msg::Click(i))
}

impl App for Page {
    type Action = Msg;
    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Scroll(offset) => self.y = offset.y,
            Msg::Click(i) => self.clicked = Some(i),
        }
    }
    fn view(&self, _: &Theme) -> View<Msg> {
        if self.eager {
            return column((0..self.count).map(|i| item(i).height(px(20))))
                .height(px(60))
                .width(percent(100))
                .scrollable(true)
                .scroll_direction(ScrollDirection::VERTICAL)
                .scroll_to(0, self.y)
                .scrollbar_mode(ScrollbarMode::Off);
        }
        self.built.borrow_mut().clear();
        virtual_list(self.count, |i| {
            self.built.borrow_mut().push(i);
            item(i)
        })
        .item_height(20)
        .height(px(60))
        .overscan(1)
        .view(self.y, Msg::Scroll)
        .unwrap()
        .scrollbar_mode(ScrollbarMode::Off)
    }
}

#[test]
fn native_scroll_reuses_visible_rows_and_routes_clicks_beyond_i16() {
    let _lock = common::lock();
    let display = common::init();
    let mut ui = Ui::new(&display, Theme::dark()).unwrap();
    let mut page = Page {
        count: 10_000,
        ..Page::default()
    };
    ui.mount(&page).unwrap();
    assert_eq!(*page.built.borrow(), [0, 1, 2, 3]);
    let root = common::app_root();
    // SAFETY: the root is a live viewport with four buffered rows.
    unsafe {
        assert_eq!(sys::lv_obj_get_child_count(root.as_ptr()), 5);
        assert_eq!(sys::lv_obj_get_style_layout(root.as_ptr(), 0), 0);
        let extent = common::child(root, 0);
        assert_eq!(sys::lv_obj_get_style_opa_layered(extent.as_ptr(), 0), 0);
    }
    let row2 = common::child(root, 3);
    // SAFETY: the registered display and the same list root remain mounted.
    unsafe {
        assert_eq!(sys::lv_obj_get_scroll_bottom(root.as_ptr()), 199_940);
        sys::lv_obj_scroll_to_y(root.as_ptr(), 41, false);
        assert_eq!(ui.drain(&mut page, 32).unwrap().dropped, 0);
        assert_eq!(page.y, 41);
        assert_eq!(*page.built.borrow(), [1, 2, 3, 4, 5, 6]);
        assert_eq!(common::child(root, 2), row2);
        sys::lv_obj_scroll_to_y(root.as_ptr(), 199_940, false);
        ui.drain(&mut page, 32).unwrap();
        assert_eq!(*page.built.borrow(), [9996, 9997, 9998, 9999]);
        assert_eq!(sys::lv_obj_get_scroll_y(root.as_ptr()), 199_940);
        assert_eq!(sys::lv_obj_get_scroll_bottom(root.as_ptr()), 0);
        let last = common::child(common::child(root, 4), 0);
        sys::lv_obj_send_event(
            last.as_ptr(),
            sys::lv_event_code_t_LV_EVENT_CLICKED,
            core::ptr::null_mut(),
        );
        ui.drain(&mut page, 32).unwrap();
        assert_eq!(page.clicked, Some(9999));
        page.count = 2;
        ui.update(&page).unwrap();
        assert_eq!(*page.built.borrow(), [0, 1]);
        assert_eq!(sys::lv_obj_get_scroll_y(root.as_ptr()), 0);
        page.count = 0;
        ui.update(&page).unwrap();
        assert!(page.built.borrow().is_empty());
        assert_eq!(sys::lv_obj_get_child_count(root.as_ptr()), 1);
    }
    ui.unmount();
    assert_eq!(ui.stats().created_nodes, ui.stats().deleted_nodes);
}

#[test]
fn rejects_invalid_dimensions_before_building_and_clips_last_page() {
    let fail = |_| -> View<()> { panic!("unexpected row") };
    for (n, h, viewport, y) in [
        (usize::MAX, 32, px(64), 0),
        (30_000_000, 20, px(64), 0),
        (12, 0, px(64), 0),
        (4, -1, px(64), 0),
        (5, 32, percent(80), 0),
        (3, 10, px(0), 0),
        (3, 32, px(64), i32::MAX),
    ] {
        assert!(matches!(
            virtual_list(n, fail)
                .item_height(h)
                .height(viewport)
                .view(y, |_| ()),
            Err(UiError::InvalidProperty)
        ));
    }
    let list = virtual_list(10_000, fail).item_height(32).height(px(240));
    assert_eq!(list.window_at(0), Ok(0..10));
    assert_eq!(list.window_at(33), Ok(0..11));
    assert_eq!(list.window_at(319_760), Ok(9990..10000));
    assert_eq!(list.offset_for(0), Ok(0));
    assert_eq!(list.offset_for(9_999), Ok(319_760));
    assert_eq!(list.offset_for(10_000), Err(UiError::InvalidProperty));
}

#[test]
fn matches_eager_pixels_across_partial_rows_and_jumps() {
    let _lock = common::lock();
    let display = common::init();
    let mut ui = Ui::new(&display, Theme::dark()).unwrap();
    let mut page = Page {
        count: 18,
        ..Page::default()
    };
    let offsets = [0, 1, 19, 20, 43, 180, 300, 47, 0];
    let mut frames = Vec::new();
    for eager in [true, false] {
        page.eager = eager;
        for (i, y) in offsets.into_iter().enumerate() {
            page.y = y;
            ui.update(&page).unwrap();
            let frame = ui.snapshot().unwrap();
            if eager {
                frames.push(frame.pixels);
            } else {
                assert!(frames[i] == frame.pixels, "offset {y}");
            }
        }
        ui.unmount();
    }
}

#[test]
fn native_scroll_can_skip_unchanged_windows_and_keys_follow_reorders() {
    struct Rows {
        ids: [usize; 6],
        y: i32,
        builds: std::cell::Cell<usize>,
        clicked: Option<usize>,
    }
    impl App for Rows {
        type Action = Msg;
        fn update(&mut self, msg: Msg) {
            match msg {
                Msg::Scroll(offset) => self.y = offset.y,
                Msg::Click(i) => self.clicked = Some(i),
            }
        }
        fn update_with_render(&mut self, msg: Msg) -> RenderDecision {
            let list = virtual_list(self.ids.len(), item)
                .item_height(20)
                .height(px(55))
                .overscan(0);
            let previous = list.window_at(self.y).unwrap();
            let scroll = matches!(msg, Msg::Scroll(_));
            self.update(msg);
            if scroll && previous == list.window_at(self.y).unwrap() {
                RenderDecision::Skip
            } else {
                RenderDecision::Reconcile
            }
        }
        fn view(&self, _: &Theme) -> View<Msg> {
            virtual_list(self.ids.len(), |i| {
                self.builds.set(self.builds.get() + 1);
                item(self.ids[i])
            })
            .item_height(20)
            .height(px(55))
            .overscan(0)
            .view(self.y, Msg::Scroll)
            .unwrap()
        }
    }
    let _lock = common::lock();
    let display = common::init();
    let mut ui = Ui::new(&display, common::theme()).unwrap();
    let mut rows = Rows {
        ids: [1, 2, 3, 4, 5, 6],
        y: 0,
        builds: Default::default(),
        clicked: None,
    };
    ui.mount(&rows).unwrap();
    let root = common::app_root();
    let first = common::child(root, 1);
    assert_eq!(rows.builds.get(), 3);
    // SAFETY: the mounted root remains live across native scrolls.
    unsafe { sys::lv_obj_scroll_to_y(root.as_ptr(), 4, false) };
    ui.drain(&mut rows, 16).unwrap();
    assert_eq!((rows.y, rows.builds.get()), (4, 3));
    unsafe { sys::lv_obj_scroll_to_y(root.as_ptr(), 6, false) };
    ui.drain(&mut rows, 16).unwrap();
    assert_eq!((rows.y, rows.builds.get()), (6, 7));
    rows.ids.swap(0, 2);
    ui.update(&rows).unwrap();
    let moved = common::child(root, 3);
    assert_eq!(moved, first);
    // SAFETY: keyed clips retain their objects and change absolute position.
    unsafe {
        assert_eq!(sys::lv_obj_get_style_y(moved.as_ptr(), 0), 40);
        assert_eq!(
            sys::lv_obj_get_style_y(common::child(root, 1).as_ptr(), 0),
            0
        );
    }
    // SAFETY: the moved row and its label are still mounted.
    unsafe {
        sys::lv_obj_send_event(
            common::child(moved, 0).as_ptr(),
            sys::lv_event_code_t_LV_EVENT_CLICKED,
            core::ptr::null_mut(),
        );
    }
    ui.drain(&mut rows, 16).unwrap();
    assert_eq!(rows.clicked, Some(1));
}

#[cfg(feature = "input-keypad")]
#[test]
fn focus_resolves_the_row_widget_without_matching_its_clip() {
    struct Keys(i32);
    impl App for Keys {
        type Action = ScrollOffset;
        fn update(&mut self, msg: ScrollOffset) {
            self.0 = msg.y;
        }
        fn view(&self, _: &Theme) -> View<ScrollOffset> {
            virtual_list(100, |i| {
                button(format!("B{i}"))
                    .key(Key::Id(i as u64))
                    .height(px(20))
            })
            .item_height(20)
            .height(px(60))
            .overscan(1)
            .view(self.0, |s| s)
            .unwrap()
        }
    }
    let _lock = common::lock();
    let display = common::init();
    let mut ui = Ui::new(&display, common::theme()).unwrap();
    ui.enable_focus().unwrap();
    ui.mount(&Keys(0)).unwrap();
    assert_eq!(ui.focus(Key::Id(2)), Ok(true));
    ui.update(&Keys(40)).unwrap();
    assert_eq!(ui.focus(Key::Id(2)), Ok(true));
    assert_eq!(ui.focus(Key::Id(0)), Ok(false));
}

#[test]
fn indexed_windows_match_a_linear_oracle_and_fail_before_building() {
    let heights = [15i16, 33, 8, 40, 17, 1, 26];
    let index = RowHeights::new(&heights).unwrap();
    let fail = |_| -> View<()> { panic!("unexpected row builder call") };
    let list = || {
        virtual_list(heights.len(), fail)
            .row_heights(&index)
            .height(px(32))
    };
    let mut starts = vec![0i32];
    for height in heights {
        starts.push(starts.last().unwrap() + i32::from(height));
    }
    let bottom = starts[heights.len()] - 32;
    for (i, top) in starts[..heights.len()].iter().enumerate() {
        assert_eq!(list().offset_for(i), Ok((*top).min(bottom)));
    }
    for y in -5..=bottom + 5 {
        let top = y.clamp(0, bottom);
        let first = (0..heights.len()).find(|&i| starts[i + 1] > top).unwrap();
        let end = (0..heights.len())
            .find(|&i| starts[i] >= top + 32)
            .unwrap_or(heights.len());
        for n in 0..=3 {
            assert_eq!(
                list().overscan(n).window_at(y),
                Ok(first.saturating_sub(n)..(end + n).min(heights.len()))
            );
        }
    }
    assert!(matches!(
        list().overscan(1).max_rows(2).view(0, |_| ()),
        Err(UiError::RowBudgetExceeded {
            required: 3,
            limit: 2
        })
    ));
    assert_eq!(
        RowHeights::new(&[1, 0]).unwrap_err(),
        UiError::InvalidProperty
    );
    assert_eq!(
        RowHeights::new(&[-1]).unwrap_err(),
        UiError::InvalidProperty
    );
    assert_eq!(
        virtual_list(1, fail)
            .row_heights(&index)
            .height(px(10))
            .window_at(0),
        Err(UiError::InvalidProperty)
    );
    let empty = RowHeights::new(&[]).unwrap();
    assert_eq!(
        virtual_list(0, fail)
            .row_heights(&empty)
            .height(px(10))
            .max_rows(0)
            .window_at(0),
        Ok(0..0)
    );
}

#[test]
fn variable_height_rows_match_eager_frames() {
    const HEIGHTS: [i16; 8] = [21, 32, 19, 40, 24, 18, 36, 22];
    struct Mixed {
        index: RowHeights,
        y: i32,
        eager: bool,
    }
    impl App for Mixed {
        type Action = Msg;
        fn update(&mut self, _: Msg) {}
        fn view(&self, _: &Theme) -> View<Msg> {
            if self.eager {
                column(
                    HEIGHTS
                        .iter()
                        .enumerate()
                        .map(|(i, &h)| item(i).height(px(h))),
                )
                .height(px(60))
                .width(percent(100))
                .scrollable(true)
                .scroll_direction(ScrollDirection::VERTICAL)
                .scroll_to(0, self.y)
                .scrollbar_mode(ScrollbarMode::Off)
            } else {
                virtual_list(HEIGHTS.len(), item)
                    .height(px(60))
                    .row_heights(&self.index)
                    .overscan(1)
                    .view(self.y, Msg::Scroll)
                    .unwrap()
                    .scrollbar_mode(ScrollbarMode::Off)
            }
        }
    }
    let _lock = common::lock();
    let display = common::init();
    let mut ui = Ui::new(&display, Theme::dark()).unwrap();
    let mut app = Mixed {
        index: RowHeights::new(&HEIGHTS).unwrap(),
        y: 0,
        eager: true,
    };
    let mut frames = Vec::new();
    for eager in [true, false] {
        app.eager = eager;
        for (i, y) in [0, 1, 21, 52, 72, 152, 60, 0].into_iter().enumerate() {
            app.y = y;
            ui.update(&app).unwrap();
            let pixels = ui.snapshot().unwrap().pixels;
            if eager {
                frames.push(pixels);
            } else {
                assert!(pixels == frames[i], "offset {y}");
            }
        }
        ui.unmount();
    }
}
