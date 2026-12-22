use crate::{sys, Box, LvError, LvResult};
use core::ptr::NonNull;

#[derive(Debug, Copy, Clone, Ord, PartialOrd, Eq, PartialEq)]
pub enum Data {
    Pointer(PointerInputData),
    Encoder(EncoderInputData),
}

#[derive(Debug, Copy, Clone, Ord, PartialOrd, Eq, PartialEq)]
pub enum InputState {
    Pressed(Data),
    Released(Data),
}

impl InputState {
    pub fn once(self) -> BufferStatus {
        BufferStatus::Once(self)
    }

    pub fn and_continued(self) -> BufferStatus {
        BufferStatus::Buffered(self)
    }
}

#[derive(Debug, Copy, Clone, Ord, PartialOrd, Eq, PartialEq)]
pub enum BufferStatus {
    Once(InputState),
    Buffered(InputState),
}

/// A registered input device on the LVGL thread.
///
/// # Safety
/// Every descriptor returned by `get_descriptor` must belong to a live LVGL
/// input device throughout the borrow. Safe callers can pass it to a group.
/// Detach callbacks before dropping their backing data. Native deletion and
/// reader destructors must never run during a read or unwind through C.
pub unsafe trait InputDriver<D> {
    fn register<F>(handler: F, display: &crate::Display) -> LvResult<D>
    where
        F: Fn() -> BufferStatus + 'static;

    fn get_descriptor(&self) -> Option<*mut rs_lvgl_sys::lv_indev_t>;
}

/// Create a device whose native DELETE event owns the reader allocation.
///
/// # Safety
/// The read callback must accept the registered device type and access the
/// user data only as a shared reference to F during the call.
unsafe fn register_reader<F: 'static>(
    handler: F,
    display: &crate::Display,
    kind: sys::lv_indev_type_t,
    read: sys::lv_indev_read_cb_t,
) -> LvResult<NonNull<sys::lv_indev_t>> {
    let reader = Box::new(handler);
    // SAFETY: registration is synchronous on the UI thread. Install cleanup
    // before publishing the read callback, or roll back both allocations.
    unsafe {
        let device = NonNull::new(sys::lv_indev_create()).ok_or(LvError::LvOOMemory)?;
        let raw = device.as_ptr();
        let data = Box::into_raw(reader);
        if sys::lv_indev_get_read_timer(raw).is_null()
            || sys::lv_indev_add_event_cb(
                raw,
                Some(delete_reader::<F>),
                sys::lv_event_code_t_LV_EVENT_DELETE,
                data.cast(),
            )
            .is_null()
        {
            sys::lv_indev_delete(raw);
            drop(Box::from_raw(data));
            return Err(LvError::LvOOMemory);
        }
        sys::lv_indev_set_display(raw, display.disp.as_ptr());
        sys::lv_indev_set_type(raw, kind);
        sys::lv_indev_set_user_data(raw, data.cast());
        sys::lv_indev_set_read_cb(raw, read);
        Ok(device)
    }
}

/// # Safety
/// The native DELETE event carries the unique registration for this F.
unsafe extern "C" fn delete_reader<F>(event: *mut sys::lv_event_t) {
    // SAFETY: each device fires DELETE once after its final read.
    unsafe {
        drop(Box::from_raw(
            sys::lv_event_get_user_data(event).cast::<F>(),
        ))
    };
}

/// # Safety
/// The handle owns a live device and its original LVGL read timer.
unsafe fn retire_device(device: NonNull<sys::lv_indev_t>) {
    let raw = device.as_ptr();
    // SAFETY: lv_indev_read keeps using the device after the Rust reader
    // returns, including while dispatching widget events. Its existing timer
    // owns the device pointer as user data. LVGL permits timer self-deletion.
    unsafe {
        sys::lv_indev_set_read_cb(raw, None);
        if sys::lv_indev_active() == raw {
            let timer = sys::lv_indev_get_read_timer(raw);
            sys::lv_timer_set_cb(timer, Some(delete_after_read));
            sys::lv_timer_set_period(timer, 1);
            sys::lv_timer_ready(timer);
            sys::lv_timer_resume(timer);
        } else {
            sys::lv_indev_delete(raw);
        }
    }
}

/// # Safety
/// Only installed on the retired device's own read timer. Native device
/// deletion also destroys this timer, including during LVGL teardown.
unsafe extern "C" fn delete_after_read(timer: *mut sys::lv_timer_t) {
    // SAFETY: the serialized LVGL timer loop cannot reenter a running read.
    unsafe { sys::lv_indev_delete(sys::lv_timer_get_user_data(timer).cast()) };
}

mod encoder;
#[cfg(feature = "input-keypad")]
mod keypad;
mod pointer;

pub use encoder::*;
#[cfg(feature = "input-keypad")]
pub use keypad::*;
pub use pointer::*;
