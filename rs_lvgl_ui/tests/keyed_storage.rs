//! Keep the descriptor allocation outside the reconciliation measurement.
mod common;
#[path = "workloads/meter.rs"]
mod meter;

use rs_lvgl_ui::prelude::*;
use std::cell::Cell;

const ROWS: usize = 99;

struct List(Cell<Option<View<()>>>);

impl App for List {
    type Action = ();

    fn update(&mut self, _: ()) {}

    fn view(&self, _: &Theme) -> View<()> {
        self.0.take().unwrap()
    }
}

fn rows(reverse: bool) -> View<()> {
    column((0..ROWS).map(|index| {
        let id = if reverse { ROWS - index - 1 } else { index };
        label(format!("Row {id}")).key(Key::Id(id as u64))
    }))
}

#[test]
fn repeated_reversal_keeps_native_objects_and_bounds_scratch_space() {
    let _guard = common::lock();
    let display = common::init();
    let mut ui = Ui::new(&display, common::theme()).unwrap();
    let app = List(Cell::new(Some(rows(false))));
    ui.mount(&app).unwrap();
    let root = common::app_root();
    let original: Vec<_> = (0..ROWS).map(|i| common::child(root, i as i32)).collect();
    // A full second mounted array exceeded the C3's largest free block.
    // Allow scratch indices and map entries, well below a full node per row.
    let budget = ROWS * size_of::<View<()>>() / 2;
    let before = meter::begin();
    let control = std::hint::black_box(vec![0u8; budget + 1]);
    assert!(meter::end(before).2 > budget);
    drop(control);
    let mut worst = 0;
    for step in 1..=24 {
        let reverse = step % 2 != 0;
        app.0.set(Some(rows(reverse)));
        let before = meter::begin();
        let result = ui.update(&app);
        let peak = meter::end(before).2;
        result.unwrap();
        worst = worst.max(peak);
        assert!(
            peak < budget,
            "step {step}: {peak} extra bytes, budget {budget}"
        );
        for (i, &obj) in original.iter().enumerate() {
            let pos = if reverse { ROWS - i - 1 } else { i };
            assert_eq!(common::child(root, pos as i32), obj);
        }
        assert_eq!(ui.stats().moved_nodes, step * (ROWS - 1) as u64);
        assert_eq!(ui.stats().created_nodes, (ROWS + 1) as u64);
        assert_eq!(ui.stats().deleted_nodes, 0);
    }
    println!("Peak extra Rust bytes across 24 reversals: {worst}");
    ui.unmount();
    assert_eq!(ui.stats().deleted_nodes, ui.stats().created_nodes);
}

#[cfg(feature = "components")]
#[test]
fn cached_window_grows_back_without_rematerializing_every_label() {
    let _guard = common::lock();
    let display = common::init();
    let mut ui = Ui::new(&display, common::theme()).unwrap();
    let cache = TextListCache::default();
    let heights =
        RowHeights::new(&std::array::from_fn::<_, 256, _>(|i| 18 + (i % 10) as i16)).unwrap();
    let build = |i| {
        virtual_text_list(256, |k| format!("L {k:03}"))
            .row_heights(&heights)
            .height(px(80))
            .overscan(2)
            .max_rows(10)
            .view_cached((i * 167) % 5530, &cache, 0, |_| ())
            .unwrap()
            .scrollbar_mode(ScrollbarMode::Off)
    };
    let app = List(Cell::new(Some(build(77))));
    ui.mount(&app).unwrap();
    let root = common::app_root();
    let expected = ui.snapshot().unwrap().pixels;
    let kept: Vec<_> = (0..9).map(|i| common::child(root, i)).collect();
    for _ in 0..3 {
        app.0.set(Some(build(76)));
        ui.update(&app).unwrap();
        assert_eq!(ui.stats().mounted_nodes, 10);
        app.0.set(Some(build(77)));
        let before = meter::begin();
        let result = ui.update(&app);
        let bytes = meter::end(before).1;
        println!("Cached window requested bytes: {bytes}");
        result.unwrap();
        assert!(
            bytes < 10 * size_of::<View<()>>(),
            "rebuilding a cached window requested {bytes} bytes"
        );
        assert_eq!(ui.stats().mounted_nodes, 12);
        for (i, &obj) in kept.iter().enumerate() {
            assert_eq!(common::child(root, i as i32), obj);
        }
        assert!(ui.snapshot().unwrap().pixels == expected);
    }
    ui.unmount();
    assert_eq!(ui.stats().created_nodes, ui.stats().deleted_nodes);
}

#[test]
fn mixed_key_cycles_keep_auto_order_and_reject_nonadjacent_duplicates() {
    let _guard = common::lock();
    let display = common::init();
    let mut ui = Ui::new(&display, common::theme()).unwrap();
    let make = |keys: [Key; 5]| column(keys.map(|key| label("row").key(key)));
    use Key::{Auto, Id, Named};
    let app = List(Cell::new(Some(make([
        Id(1),
        Auto,
        Named("1"),
        Auto,
        Id(2),
    ]))));
    ui.mount(&app).unwrap();
    let root = common::app_root();
    let original = [0, 1, 2, 3, 4].map(|i| common::child(root, i));
    app.0
        .set(Some(make([Named("1"), Id(2), Auto, Id(1), Auto])));
    ui.update(&app).unwrap();
    let expected = [2, 4, 1, 0, 3].map(|i| original[i]);
    for duplicate in [
        [Id(2), Auto, Named("1"), Id(1), Id(2)],
        [Named("1"), Auto, Id(1), Id(2), Named("1")],
    ] {
        app.0.set(Some(make(duplicate)));
        assert_eq!(ui.update(&app), Err(UiError::DuplicateKey));
        assert_eq!([0, 1, 2, 3, 4].map(|i| common::child(root, i)), expected);
    }
    // Same length, different key set. The retained identities still match.
    app.0
        .set(Some(make([Auto, Id(3), Id(2), Auto, Named("1")])));
    ui.update(&app).unwrap();
    assert_eq!(
        [0, 2, 3, 4].map(|i| common::child(root, i)),
        [1, 4, 3, 2].map(|i| original[i])
    );
    assert_eq!((ui.stats().created_nodes, ui.stats().deleted_nodes), (7, 1));
}
