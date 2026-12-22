use crate::{support::Callback, sys, LvError};
use crate::{Box, LvResult, Obj, Widget};
use core::{ptr::NonNull, time::Duration};

#[repr(u32)]
pub enum AnimRepeatCount {
    Finite(u32),
    Infinite,
}

fn milliseconds(duration: Duration) -> LvResult<u32> {
    let millis = u32::try_from(duration.as_millis()).map_err(|_| LvError::InvalidDuration)?;
    if duration != Duration::from_millis(millis.into()) {
        return Err(LvError::InvalidDuration);
    }
    Ok(millis)
}

/// A pending animation owns its callback until LVGL accepts a copy.
/// Run and drop callbacks on the UI thread without unwinding through C.
pub struct Animation<F> {
    raw: Box<sys::lv_anim_t>,
    callback: Box<Callback<F>>,
}

impl<F: FnMut(&mut Obj, i32) + 'static> Animation<F> {
    pub fn new<'a>(
        target: &mut impl Widget<'a>,
        duration: Duration,
        start: i32,
        end: i32,
        animator: F,
    ) -> LvResult<Self> {
        let millis = milliseconds(duration)?;
        // SAFETY: LVGL initializes the descriptor. Its var must be the native
        // object, since object deletion cancels all animations with that var.
        let raw = unsafe {
            let mut inner = core::mem::MaybeUninit::<sys::lv_anim_t>::uninit();
            sys::lv_anim_init(inner.as_mut_ptr());
            let mut raw = Box::new(inner.assume_init());
            sys::lv_anim_set_duration(raw.as_mut(), millis);
            sys::lv_anim_set_values(raw.as_mut(), start, end);
            sys::lv_anim_set_var(raw.as_mut(), target.raw().as_ptr().cast());
            sys::lv_anim_set_custom_exec_cb(raw.as_mut(), Some(animator_trampoline::<F>));
            sys::lv_anim_set_deleted_cb(raw.as_mut(), Some(delete_animator::<F>));
            raw
        };
        Ok(Self {
            raw,
            callback: Callback::new(animator),
        })
    }

    pub fn start(self) -> LvResult<()> {
        let Self { mut raw, callback } = self;
        let data = Box::into_raw(callback);
        // SAFETY: lv_anim_start copies the descriptor. A null return means
        // no copy was created. A successful copy owns data, even on early apply.
        unsafe {
            sys::lv_anim_set_user_data(raw.as_mut(), data.cast());
            if sys::lv_anim_start(&*raw).is_null() {
                drop(Box::from_raw(data));
                return Err(LvError::LvOOMemory);
            }
        }
        Ok(())
    }

    pub fn set_delay(&mut self, delay: Duration) -> LvResult<()> {
        unsafe {
            rs_lvgl_sys::lv_anim_set_delay(self.raw.as_mut(), milliseconds(delay)?);
        }
        Ok(())
    }

    pub fn set_reverse_delay(&mut self, delay: Duration) -> LvResult<()> {
        (*self.raw.as_mut()).reverse_delay = milliseconds(delay)?;
        Ok(())
    }

    pub fn set_reverse_duration(&mut self, time: Duration) -> LvResult<()> {
        unsafe {
            rs_lvgl_sys::lv_anim_set_reverse_duration(self.raw.as_mut(), milliseconds(time)?);
        }
        Ok(())
    }

    pub fn set_repeat_delay(&mut self, delay: Duration) -> LvResult<()> {
        unsafe {
            rs_lvgl_sys::lv_anim_set_repeat_delay(self.raw.as_mut(), milliseconds(delay)?);
        }
        Ok(())
    }

    pub fn set_repeat_count(&mut self, count: AnimRepeatCount) {
        unsafe {
            rs_lvgl_sys::lv_anim_set_repeat_count(
                self.raw.as_mut(),
                match count {
                    AnimRepeatCount::Finite(c) => c,
                    AnimRepeatCount::Infinite => rs_lvgl_sys::LV_ANIM_REPEAT_INFINITE,
                },
            );
        }
    }

    pub fn set_early_apply(&mut self, apply: bool) {
        unsafe {
            rs_lvgl_sys::lv_anim_set_early_apply(self.raw.as_mut(), apply);
        }
    }
}

unsafe extern "C" fn animator_trampoline<F: FnMut(&mut Obj, i32)>(
    anim: *mut sys::lv_anim_t,
    val: i32,
) {
    // SAFETY: read both addresses before user code. A replacement animation
    // may synchronously delete anim while this callback is borrowed.
    unsafe {
        let data = sys::lv_anim_get_user_data(anim).cast::<Callback<F>>();
        let Some(ptr) = NonNull::new((*anim).var.cast()) else {
            return;
        };
        if let Some(mut obj) = Obj::from_raw(ptr) {
            Callback::invoke(data, |run| run(&mut obj, val));
        }
    }
}

unsafe extern "C" fn delete_animator<F>(anim: *mut sys::lv_anim_t) {
    // SAFETY: LVGL owns the box transferred by start until this deletion.
    unsafe {
        Callback::delete(sys::lv_anim_get_user_data(anim).cast::<Callback<F>>());
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::widgets::Button;
    use crate::Display;

    #[test]
    fn rejects_fractional_and_overflowing_milliseconds() {
        assert_eq!(
            milliseconds(Duration::from_micros(50)),
            Err(LvError::InvalidDuration)
        );
        assert_eq!(
            milliseconds(Duration::from_millis(1 << 32)),
            Err(LvError::InvalidDuration)
        );
    }

    #[test]
    fn anim_test() {
        crate::tests::initialize_test(true);
        let display = Display::default();
        let mut screen = display.get_scr_act().unwrap();
        let mut btn = Button::create(&mut screen).unwrap();
        let anim = Animation::new(&mut btn, Duration::from_millis(10), 0, 100, |_, _| {}).unwrap();
        anim.start().unwrap();
        let owned = std::rc::Rc::new(());
        let capture = owned.clone();
        let pending = Animation::new(&mut btn, Duration::from_millis(10), 0, 1, move |_, _| {
            let _ = &capture;
        })
        .unwrap();
        drop(pending);
        assert_eq!(std::rc::Rc::strong_count(&owned), 1);
        let capture = owned.clone();
        let running = Animation::new(&mut btn, Duration::from_millis(10), 0, 1, move |_, _| {
            let _ = &capture;
        })
        .unwrap();
        drop(btn);
        running.start().unwrap();
        assert_eq!(std::rc::Rc::strong_count(&owned), 2);
        // SAFETY: no handles, input or pending flushes remain in use.
        unsafe { display.delete() };
        assert_eq!(std::rc::Rc::strong_count(&owned), 1);
    }
}
