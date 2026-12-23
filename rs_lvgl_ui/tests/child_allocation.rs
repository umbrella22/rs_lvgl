//! Refuse one large Rust allocation in a prepared tree, after view construction.
mod common;

use rs_lvgl_ui::prelude::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

struct Limited;
thread_local! {
    static LIMIT: Cell<usize> = const { Cell::new(usize::MAX) };
}

// SAFETY: only the designated test thread can request a single null allocation.
// The guard uses constant-initialized, nonallocating TLS. All successful
// allocations and their original layouts are passed to System unchanged.
unsafe impl GlobalAlloc for Limited {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if LIMIT.get() <= layout.size() {
            LIMIT.set(usize::MAX);
            return core::ptr::null_mut();
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Limited = Limited;

struct List(usize);
impl App for List {
    type Action = ();

    fn update(&mut self, _: ()) {}

    fn view(&self, _: &Theme) -> View<()> {
        let tree = column((0..self.0).map(|_| label("row")));
        if self.0 == 99 {
            // Auto-keyed leaves have no validation maps. The large allocation
            // after returning this tree is the parent’s mounted child vector.
            LIMIT.set(99 * size_of::<View<()>>() / 2);
        }
        tree
    }
}

#[test]
fn failed_child_reservation_retires_the_old_tree_and_allows_remount() {
    let _guard = common::lock();
    let display = common::init();
    let mut ui = Ui::new(&display, common::theme()).unwrap();
    for old_rows in [0, 3] {
        if old_rows > 0 {
            ui.mount(&List(old_rows)).unwrap();
        }
        let result = ui.update(&List(99));
        assert_eq!(LIMIT.replace(usize::MAX), usize::MAX);
        assert_eq!(result, Err(UiError::Allocation));
        assert_eq!(ui.stats().mounted_nodes, 0);
        assert_eq!(ui.stats().created_nodes, ui.stats().deleted_nodes);
        // SAFETY: the UI host remains live after a rejected tree.
        let host = common::child(common::screen(), 0);
        assert_eq!(
            unsafe { rs_lvgl_sys::lv_obj_get_child_count(host.as_ptr()) },
            0
        );
        ui.update(&List(2)).unwrap();
        assert_eq!(ui.stats().mounted_nodes, 3);
        ui.unmount();
    }
}
