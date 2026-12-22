use super::{BufferStatus, Data, InputDriver, InputState};
use crate::LvResult;
use crate::Point;
use core::ptr::NonNull;

#[derive(Debug, Copy, Clone, Ord, PartialOrd, Eq, PartialEq)]
pub enum PointerInputData {
    Touch(Point),
    Key(u32),
}

impl PointerInputData {
    pub fn pressed(self) -> InputState {
        InputState::Pressed(Data::Pointer(self))
    }

    pub fn released(self) -> InputState {
        InputState::Released(Data::Pointer(self))
    }
}

pub struct Pointer {
    descriptor: NonNull<rs_lvgl_sys::lv_indev_t>,
}

// SAFETY: registration owns the descriptor until this handle is dropped.
unsafe impl InputDriver<Pointer> for Pointer {
    fn register<F>(handler: F, display: &crate::Display) -> LvResult<Self>
    where
        F: Fn() -> BufferStatus + 'static,
    {
        // SAFETY: read_input::<F> borrows exactly the F registered here.
        let descriptor = unsafe {
            super::register_reader(
                handler,
                display,
                rs_lvgl_sys::lv_indev_type_t_LV_INDEV_TYPE_POINTER,
                Some(read_input::<F>),
            )?
        };
        Ok(Self { descriptor })
    }

    fn get_descriptor(&self) -> Option<*mut rs_lvgl_sys::lv_indev_t> {
        Some(self.descriptor.as_ptr())
    }
}

impl Pointer {
    /// Set the software input sampling period independently of display refresh.
    /// Only nonzero whole milliseconds representable by u32 are accepted.
    pub fn set_read_period(
        &mut self,
        period: core::time::Duration,
    ) -> Result<(), crate::PeriodError> {
        // SAFETY: the concrete device retains its registered native descriptor.
        unsafe { crate::display::set_input_period(self.descriptor.as_ptr(), period) }
    }

    pub fn read_period(&self) -> Result<core::time::Duration, crate::PeriodError> {
        // SAFETY: native deletion follows this device's lifetime contract.
        unsafe { crate::display::input_period(self.descriptor.as_ptr()) }
    }
}

impl Drop for Pointer {
    fn drop(&mut self) {
        // SAFETY: this is the unique owner of the live device.
        unsafe { super::retire_device(self.descriptor) };
    }
}

/// # Safety
/// LVGL provides a live registered device and writable sample for this call.
unsafe extern "C" fn read_input<F>(
    indev: *mut rs_lvgl_sys::lv_indev_t,
    data: *mut rs_lvgl_sys::lv_indev_data_t,
) where
    F: Fn() -> BufferStatus + 'static,
{
    let user_data = unsafe { rs_lvgl_sys::lv_indev_get_user_data(indev) };
    if user_data.is_null() {
        return;
    }
    // SAFETY: even self-removal defers native deletion until after this read.
    let user_closure = unsafe { &*user_data.cast::<F>() };
    let info = user_closure();
    unsafe {
        (*data).continue_reading = match info {
            BufferStatus::Once(b) => {
                fill_pointer_data(data, b);
                false
            }
            BufferStatus::Buffered(b) => {
                fill_pointer_data(data, b);
                true
            }
        }
    }
}

unsafe fn fill_pointer_data(data: *mut rs_lvgl_sys::lv_indev_data_t, state: InputState) {
    match state {
        InputState::Pressed(d) => {
            match d {
                Data::Pointer(PointerInputData::Touch(point)) => {
                    (*data).point.x = point.x as i32;
                    (*data).point.y = point.y as i32;
                }
                Data::Pointer(PointerInputData::Key(_)) => {}
                _ => panic!("Non-pointer data returned from pointer device!"),
            }
            (*data).state = rs_lvgl_sys::lv_indev_state_t_LV_INDEV_STATE_PRESSED;
        }
        InputState::Released(d) => {
            match d {
                Data::Pointer(PointerInputData::Touch(point)) => {
                    (*data).point.x = point.x as i32;
                    (*data).point.y = point.y as i32;
                }
                Data::Pointer(PointerInputData::Key(_)) => {}
                _ => panic!("Non-pointer data returned from pointer device!"),
            }
            (*data).state = rs_lvgl_sys::lv_indev_state_t_LV_INDEV_STATE_RELEASED;
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::Display;

    #[test]
    fn pointer_input_device() {
        crate::tests::initialize_test(true);
        let display = Display::default();

        fn read_touchpad_device() -> BufferStatus {
            PointerInputData::Touch(Point::new(120, 23))
                .pressed()
                .once()
        }

        let _touch_screen = Pointer::register(read_touchpad_device, &display).unwrap();
    }
}
