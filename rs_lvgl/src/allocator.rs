//! Aligned LVGL allocations. Always release the original LVGL pointer.
use core::{alloc::Layout, mem, ptr};

pub(crate) fn allocate(layout: Layout) -> *mut u8 {
    if !crate::is_initialized() {
        return ptr::null_mut();
    }
    let header = mem::size_of::<*mut u8>();
    let Some(size) = layout
        .size()
        .max(1)
        .checked_add(header + (layout.align() - 1))
        .filter(|size| *size <= isize::MAX as usize)
    else {
        return ptr::null_mut();
    };
    // SAFETY: reserve a pointer-sized header before the aligned payload.
    // Padding can move the start forward by at most align - 1 bytes.
    unsafe {
        let base = crate::sys::lv_malloc(size as cty::size_t).cast::<u8>();
        if base.is_null() {
            return base;
        }
        let start = base.add(header);
        let aligned = start.add(start.align_offset(layout.align()));
        aligned.sub(header).cast::<*mut u8>().write_unaligned(base);
        aligned
    }
}

/// # Safety
/// Pass a live allocation returned by allocate exactly once, before deinit.
pub(crate) unsafe fn release(ptr: *mut u8) {
    unsafe {
        let base = ptr
            .sub(mem::size_of::<*mut u8>())
            .cast::<*mut u8>()
            .read_unaligned();
        crate::sys::lv_free(base.cast());
    }
}

/// Optional application-installed allocator. Enabling the feature never
/// overrides the final application's global allocator.
#[cfg(feature = "lvgl_alloc")]
pub struct LvglAlloc(());

#[cfg(feature = "lvgl_alloc")]
impl LvglAlloc {
    /// # Safety
    /// The application must serialize all allocations and native operations,
    /// initialize LVGL before the first allocation, and keep LVGL running
    /// through the last deallocation. An allocator that calls back into Rust
    /// allocation would recurse. Do not install on platforms with early heap use.
    pub const unsafe fn new() -> Self {
        Self(())
    }
}

// SAFETY: construction requires a serialized native heap with a sufficient
// lifetime. A null result represents failure, including before initialization.
#[cfg(feature = "lvgl_alloc")]
unsafe impl core::alloc::GlobalAlloc for LvglAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        allocate(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, _layout: Layout) {
        unsafe { release(ptr) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_overaligned_and_zero_sized_payloads() {
        crate::tests::initialize_test(false);
        for size in [0, 1, 256] {
            let layout = Layout::from_size_align(size, 256).unwrap();
            let p = allocate(layout);
            assert!(!p.is_null());
            assert_eq!(p.align_offset(256), 0);
            // SAFETY: one matching free in the same lifecycle.
            unsafe { release(p) };
        }
    }
}
