//! Rust bindings for vendored LVGL 9.6.1. Call [`init`] on the UI thread before
//! creating native resources. All native operations and destructors must run
//! on that thread. Display and object handles borrow native state.
//!
//! ```compile_fail,E0373
//! fn register(b: &mut rs_lvgl::widgets::Button<'_>) {
//!     let text = String::from("local");
//!     b.on_event(|_| { std::hint::black_box(&text); }).unwrap();
//! }
//! ```
//!
//! ```compile_fail,E0597
//! fn retain(label: &mut rs_lvgl::widgets::Label<'_>) {
//!     let bytes = vec![b'x', 0];
//!     label.set_text_static(cstr_core::CStr::from_bytes_with_nul(&bytes).unwrap());
//! }
//! ```
//!
//! # Generated pointer APIs
//!
//! Methods that pass raw pointers to LVGL require an `unsafe` call. Their
//! callers must satisfy the corresponding C API's memory and lifetime rules.
//!
//! ```compile_fail,E0133
//! fn invalid_safe_call(label: &mut rs_lvgl::widgets::Label<'_>) {
//!     label.get_letter_pos(0, core::ptr::null_mut());
//! }
//! ```
//!
#![cfg_attr(not(test), no_std)]
#![cfg_attr(feature = "nightly", feature(cfg_accessible))]
#![cfg_attr(feature = "nightly", feature(error_in_core))]

pub use rs_lvgl_sys as sys;

#[macro_use]
extern crate bitflags;

#[macro_use]
mod lv_core;

#[cfg(feature = "alloc")]
extern crate alloc;

mod allocator;
#[cfg(feature = "lvgl_alloc")]
pub use allocator::LvglAlloc;

// In alloc mode the application selects the allocator. In the core-only
// path our private Box uses LVGL storage and runs the Rust destructor first.
#[cfg(feature = "lvgl_alloc")]
use alloc::boxed::Box;
#[cfg(not(feature = "lvgl_alloc"))]
pub(crate) mod mem;
#[cfg(not(feature = "lvgl_alloc"))]
use crate::mem::Box;

#[cfg(not(feature = "embedded_graphics"))]
pub mod point;

#[cfg(not(feature = "embedded_graphics"))]
use crate::point::Point;

#[cfg(feature = "embedded_graphics")]
use embedded_graphics::geometry::Point;

pub use crate::lv_core::*;
pub use display::*;
pub use functions::*;
pub use support::*;

mod display;
mod functions;
mod support;

pub mod font;
pub mod input_device;
pub mod misc;
pub mod widgets;
#[cfg(lv_use_canvas)]
pub use widgets::CanvasBuffer;

#[cfg(feature = "rust_timer")]
pub mod timer;

/// Initialize LVGL after platform startup. Call on the single UI thread.
/// Repeated calls in the same native lifecycle have no effect.
pub fn init() {
    // SAFETY: the platform serializes LVGL initialization and use.
    unsafe {
        if !is_initialized() {
            sys::lv_init();
        }
    }
}

/// Query the linked native instance, including initialization by C code.
pub fn is_initialized() -> bool {
    // SAFETY: native initialization state can be inspected before startup.
    unsafe { sys::lv_is_initialized() }
}

/// Uninitializes LVGL. Make sure to reinitialize LVGL with `init()` before
/// accessing its functionality
///
/// # Safety
///
/// All rendering, asynchronous draw workers, GPU/DMA work and pending flushes
/// must finish first; no LVGL callback may be in progress. Destructors and
/// deletion callbacks must not reenter LVGL to use objects being torn down,
/// refresh displays, or recursively delete displays or call `deinit`.
/// After calling, ensure existing LVGL-related values are not accessed even if
/// LVGL is reinitialized, including through their destructors.
/// All loaded native font resources and their clones must also be released.
pub unsafe fn deinit() {
    unsafe {
        if is_initialized() {
            rs_lvgl_sys::lv_deinit();
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::display::Display;

    pub(crate) fn initialize_test(buf: bool) {
        unsafe { crate::deinit() };
        crate::init();
        if buf {
            const REFRESH_BUFFER_SIZE: usize = 240 * 240 / 10;
            let display = Display::register::<_, REFRESH_BUFFER_SIZE>(240, 240, |_| {}).unwrap();
            core::mem::forget(display);
        }
    }
}
