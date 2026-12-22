use crate::display::DisplayError;
use crate::{sys, NativeObject};
use core::cell::{Cell, RefCell};
use core::convert::{TryFrom, TryInto};
#[cfg(feature = "nightly")]
use core::error::Error;
use core::fmt;
#[cfg(feature = "embedded_graphics")]
use embedded_graphics::pixelcolor::{Rgb565, Rgb888};

pub type LvResult<T> = Result<T, LvError>;

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug)]
pub enum LvError {
    InvalidReference,
    InvalidDuration,
    InvalidEvent,
    Uninitialized,
    LvOOMemory,
}

impl fmt::Display for LvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}",
            match self {
                LvError::InvalidEvent => "Unsupported parameterless event",
                LvError::InvalidDuration => "Duration must fit whole u32 milliseconds",
                LvError::InvalidReference => "Accessed invalid reference or ptr",
                LvError::Uninitialized => "LVGL uninitialized",
                LvError::LvOOMemory => "LVGL out of memory",
            }
        )
    }
}

#[cfg(feature = "nightly")]
impl Error for LvError {}

impl From<DisplayError> for LvError {
    fn from(err: DisplayError) -> Self {
        use LvError::*;
        match err {
            DisplayError::NotAvailable => Uninitialized,
            DisplayError::FailedToRegister => InvalidReference,
            DisplayError::NotRegistered => Uninitialized,
        }
    }
}

impl From<LvError> for DisplayError {
    fn from(err: LvError) -> Self {
        use DisplayError::*;
        match err {
            LvError::InvalidReference | LvError::InvalidDuration | LvError::InvalidEvent => {
                FailedToRegister
            }
            LvError::Uninitialized => NotAvailable,
            LvError::LvOOMemory => FailedToRegister,
        }
    }
}

#[derive(Copy, Clone, Default)]
pub struct Color {
    pub(crate) raw: rs_lvgl_sys::lv_color_t,
}

impl Color {
    pub fn from_rgb((r, g, b): (u8, u8, u8)) -> Self {
        let raw = unsafe { rs_lvgl_sys::lv_color_make(r, g, b) };
        Self { raw }
    }

    pub fn from_raw(raw: rs_lvgl_sys::lv_color_t) -> Self {
        Self { raw }
    }

    pub fn r(&self) -> u8 {
        self.raw.red
    }

    pub fn g(&self) -> u8 {
        self.raw.green
    }

    pub fn b(&self) -> u8 {
        self.raw.blue
    }
}

#[cfg(feature = "embedded_graphics")]
impl From<Color> for Rgb888 {
    fn from(color: Color) -> Self {
        Rgb888::new(color.r(), color.g(), color.b())
    }
}

#[cfg(feature = "embedded_graphics")]
impl From<Color> for Rgb565 {
    fn from(color: Color) -> Self {
        Rgb565::from(Rgb888::from(color))
    }
}

impl From<Color> for rs_lvgl_sys::lv_color_t {
    fn from(val: Color) -> Self {
        val.raw
    }
}

#[derive(Debug, Copy, Clone, Ord, PartialOrd, Eq, PartialEq)]
pub enum Event<T> {
    Pressed,
    Pressing,
    PressLost,
    ShortClicked,
    Clicked,
    LongPressed,
    LongPressedRepeat,
    Released,
    ValueChanged,
    DrawMain,
    DrawMainBegin,
    DrawMainEnd,
    DrawPost,
    DrawPostBegin,
    DrawPostEnd,
    Focused,
    Defocused,
    Pointer(PointerEvent),
    Special(T),
}

impl<S> TryFrom<rs_lvgl_sys::lv_event_code_t> for Event<S> {
    type Error = ();

    fn try_from(value: rs_lvgl_sys::lv_event_code_t) -> Result<Self, Self::Error> {
        match value {
            rs_lvgl_sys::lv_event_code_t_LV_EVENT_PRESSED => Ok(Event::Pressed),
            rs_lvgl_sys::lv_event_code_t_LV_EVENT_PRESSING => Ok(Event::Pressing),
            rs_lvgl_sys::lv_event_code_t_LV_EVENT_PRESS_LOST => Ok(Event::PressLost),
            rs_lvgl_sys::lv_event_code_t_LV_EVENT_SHORT_CLICKED => Ok(Event::ShortClicked),
            rs_lvgl_sys::lv_event_code_t_LV_EVENT_CLICKED => Ok(Event::Clicked),
            rs_lvgl_sys::lv_event_code_t_LV_EVENT_LONG_PRESSED => Ok(Event::LongPressed),
            rs_lvgl_sys::lv_event_code_t_LV_EVENT_LONG_PRESSED_REPEAT => {
                Ok(Event::LongPressedRepeat)
            }
            rs_lvgl_sys::lv_event_code_t_LV_EVENT_RELEASED => Ok(Event::Released),
            rs_lvgl_sys::lv_event_code_t_LV_EVENT_VALUE_CHANGED => Ok(Event::ValueChanged),
            rs_lvgl_sys::lv_event_code_t_LV_EVENT_DRAW_MAIN => Ok(Event::DrawMain),
            rs_lvgl_sys::lv_event_code_t_LV_EVENT_DRAW_MAIN_BEGIN => Ok(Event::DrawMainBegin),
            rs_lvgl_sys::lv_event_code_t_LV_EVENT_DRAW_MAIN_END => Ok(Event::DrawMainEnd),
            rs_lvgl_sys::lv_event_code_t_LV_EVENT_DRAW_POST => Ok(Event::DrawPost),
            rs_lvgl_sys::lv_event_code_t_LV_EVENT_DRAW_POST_BEGIN => Ok(Event::DrawPostBegin),
            rs_lvgl_sys::lv_event_code_t_LV_EVENT_DRAW_POST_END => Ok(Event::DrawPostEnd),
            rs_lvgl_sys::lv_event_code_t_LV_EVENT_FOCUSED => Ok(Event::Focused),
            rs_lvgl_sys::lv_event_code_t_LV_EVENT_DEFOCUSED => Ok(Event::Defocused),
            _ => Err(()),
        }
    }
}

impl<S> From<Event<S>> for rs_lvgl_sys::lv_event_code_t {
    fn from(event: Event<S>) -> Self {
        let native_event = match event {
            Event::Pressed => rs_lvgl_sys::lv_event_code_t_LV_EVENT_PRESSED,
            Event::Pressing => rs_lvgl_sys::lv_event_code_t_LV_EVENT_PRESSING,
            Event::PressLost => rs_lvgl_sys::lv_event_code_t_LV_EVENT_PRESS_LOST,
            Event::ShortClicked => rs_lvgl_sys::lv_event_code_t_LV_EVENT_SHORT_CLICKED,
            Event::Clicked => rs_lvgl_sys::lv_event_code_t_LV_EVENT_CLICKED,
            Event::LongPressed => rs_lvgl_sys::lv_event_code_t_LV_EVENT_LONG_PRESSED,
            Event::LongPressedRepeat => rs_lvgl_sys::lv_event_code_t_LV_EVENT_LONG_PRESSED_REPEAT,
            Event::Released => rs_lvgl_sys::lv_event_code_t_LV_EVENT_RELEASED,
            Event::ValueChanged => rs_lvgl_sys::lv_event_code_t_LV_EVENT_VALUE_CHANGED,
            Event::DrawMain => rs_lvgl_sys::lv_event_code_t_LV_EVENT_DRAW_MAIN,
            Event::DrawMainBegin => rs_lvgl_sys::lv_event_code_t_LV_EVENT_DRAW_MAIN_BEGIN,
            Event::DrawMainEnd => rs_lvgl_sys::lv_event_code_t_LV_EVENT_DRAW_MAIN_END,
            Event::DrawPost => rs_lvgl_sys::lv_event_code_t_LV_EVENT_DRAW_POST,
            Event::DrawPostBegin => rs_lvgl_sys::lv_event_code_t_LV_EVENT_DRAW_POST_BEGIN,
            Event::DrawPostEnd => rs_lvgl_sys::lv_event_code_t_LV_EVENT_DRAW_POST_END,
            Event::Focused => rs_lvgl_sys::lv_event_code_t_LV_EVENT_FOCUSED,
            Event::Defocused => rs_lvgl_sys::lv_event_code_t_LV_EVENT_DEFOCUSED,
            _ => rs_lvgl_sys::lv_event_code_t_LV_EVENT_CLICKED,
        };
        native_event as rs_lvgl_sys::lv_event_code_t
    }
}

#[derive(Debug, Copy, Clone, Ord, PartialOrd, Eq, PartialEq)]
pub enum PointerEvent {
    DragBegin,
    DragEnd,
    DragThrowBegin,
}

/// Single-threaded callback ownership shared by event and animation bridges.
pub(crate) struct Callback<F> {
    run: RefCell<F>,
    deleted: Cell<bool>,
}

impl<F> Callback<F> {
    pub(crate) fn new(run: F) -> crate::Box<Self> {
        crate::Box::new(Self {
            run: RefCell::new(run),
            deleted: Cell::new(false),
        })
    }

    /// # Safety
    /// `data` is a live raw Box from new. The native owner must call delete
    /// exactly once and stop dispatching after deletion.
    pub(crate) unsafe fn invoke(data: *mut Self, invoke: impl FnOnce(&mut F)) {
        let slot = unsafe { &*data };
        let Ok(mut run) = slot.run.try_borrow_mut() else {
            return;
        };
        invoke(&mut run);
        drop(run);
        if slot.deleted.get() {
            // SAFETY: delete transferred the last ownership to this invocation.
            unsafe { drop(crate::Box::from_raw(data)) };
        }
    }

    /// # Safety
    /// `data` must be the registration's unique live raw Box, as in invoke.
    pub(crate) unsafe fn delete(data: *mut Self) {
        let slot = unsafe { &*data };
        if slot.run.try_borrow_mut().is_err() {
            slot.deleted.set(true);
        } else {
            // SAFETY: no invocation owns the callback at this point.
            unsafe { drop(crate::Box::from_raw(data)) };
        }
    }
}

pub(crate) fn listen<S, F: FnMut(Event<S>) + 'static>(
    object: &impl NativeObject,
    callback: F,
) -> LvResult<()> {
    let data = crate::Box::into_raw(Callback::new(callback));
    // SAFETY: the same registration receives ordinary events and DELETE.
    // A failed installation has no native owner, so reclaim its box here.
    unsafe {
        if sys::lv_obj_add_event_cb(
            object.raw().as_ptr(),
            Some(event_callback::<S, F>),
            sys::lv_event_code_t_LV_EVENT_ALL,
            data.cast(),
        )
        .is_null()
        {
            drop(crate::Box::from_raw(data));
            return Err(LvError::LvOOMemory);
        }
    }
    Ok(())
}

unsafe extern "C" fn event_callback<S, F: FnMut(Event<S>)>(event: *mut sys::lv_event_t) {
    // SAFETY: listen installed this exact type for one target. A child's
    // bubbled event never owns the parent's callback.
    unsafe {
        if sys::lv_event_get_target_obj(event) != sys::lv_event_get_current_target_obj(event) {
            return;
        }
        let code = sys::lv_event_get_code(event);
        let data = sys::lv_event_get_user_data(event).cast::<Callback<F>>();
        if code == sys::lv_event_code_t_LV_EVENT_DELETE {
            // Unlink before running a capture destructor. Other DELETE
            // listeners may synchronously dispatch another event.
            sys::lv_obj_remove_event_cb_with_user_data(
                sys::lv_event_get_current_target_obj(event),
                Some(event_callback::<S, F>),
                data.cast(),
            );
            Callback::delete(data);
        } else if let Ok(code) = code.try_into() {
            Callback::invoke(data, |callback| callback(code));
        }
    }
}

pub enum Align {
    Center,
    TopLeft,
    TopMid,
    TopRight,
    BottomLeft,
    BottomMid,
    BottomRight,
    LeftMid,
    RightMid,
    OutTopLeft,
    OutTopMid,
    OutTopRight,
    OutBottomLeft,
    OutBottomMid,
    OutBottomRight,
    OutLeftTop,
    OutLeftMid,
    OutLeftBottom,
    OutRightTop,
    OutRightMid,
    OutRightBottom,
}

impl From<Align> for rs_lvgl_sys::lv_align_t {
    fn from(value: Align) -> Self {
        match value {
            Align::Center => rs_lvgl_sys::lv_align_t_LV_ALIGN_CENTER,
            Align::TopLeft => rs_lvgl_sys::lv_align_t_LV_ALIGN_TOP_LEFT,
            Align::TopMid => rs_lvgl_sys::lv_align_t_LV_ALIGN_TOP_MID,
            Align::TopRight => rs_lvgl_sys::lv_align_t_LV_ALIGN_TOP_RIGHT,
            Align::BottomLeft => rs_lvgl_sys::lv_align_t_LV_ALIGN_BOTTOM_LEFT,
            Align::BottomMid => rs_lvgl_sys::lv_align_t_LV_ALIGN_BOTTOM_MID,
            Align::BottomRight => rs_lvgl_sys::lv_align_t_LV_ALIGN_BOTTOM_RIGHT,
            Align::LeftMid => rs_lvgl_sys::lv_align_t_LV_ALIGN_LEFT_MID,
            Align::RightMid => rs_lvgl_sys::lv_align_t_LV_ALIGN_RIGHT_MID,
            Align::OutTopLeft => rs_lvgl_sys::lv_align_t_LV_ALIGN_OUT_TOP_LEFT,
            Align::OutTopMid => rs_lvgl_sys::lv_align_t_LV_ALIGN_OUT_TOP_MID,
            Align::OutTopRight => rs_lvgl_sys::lv_align_t_LV_ALIGN_OUT_TOP_RIGHT,
            Align::OutBottomLeft => rs_lvgl_sys::lv_align_t_LV_ALIGN_OUT_BOTTOM_LEFT,
            Align::OutBottomMid => rs_lvgl_sys::lv_align_t_LV_ALIGN_OUT_BOTTOM_MID,
            Align::OutBottomRight => rs_lvgl_sys::lv_align_t_LV_ALIGN_OUT_BOTTOM_RIGHT,
            Align::OutLeftTop => rs_lvgl_sys::lv_align_t_LV_ALIGN_OUT_LEFT_TOP,
            Align::OutLeftMid => rs_lvgl_sys::lv_align_t_LV_ALIGN_OUT_LEFT_MID,
            Align::OutLeftBottom => rs_lvgl_sys::lv_align_t_LV_ALIGN_OUT_LEFT_BOTTOM,
            Align::OutRightTop => rs_lvgl_sys::lv_align_t_LV_ALIGN_OUT_RIGHT_TOP,
            Align::OutRightMid => rs_lvgl_sys::lv_align_t_LV_ALIGN_OUT_RIGHT_MID,
            Align::OutRightBottom => rs_lvgl_sys::lv_align_t_LV_ALIGN_OUT_RIGHT_BOTTOM,
        }
    }
}

pub enum TextAlign {
    Auto,
    Center,
    Left,
    Right,
}

impl From<TextAlign> for rs_lvgl_sys::lv_text_align_t {
    fn from(value: TextAlign) -> Self {
        match value {
            TextAlign::Auto => rs_lvgl_sys::lv_text_align_t_LV_TEXT_ALIGN_AUTO,
            TextAlign::Center => rs_lvgl_sys::lv_text_align_t_LV_TEXT_ALIGN_CENTER,
            TextAlign::Left => rs_lvgl_sys::lv_text_align_t_LV_TEXT_ALIGN_LEFT,
            TextAlign::Right => rs_lvgl_sys::lv_text_align_t_LV_TEXT_ALIGN_RIGHT,
        }
    }
}

pub enum AnimationState {
    ON,
    OFF,
}

impl From<AnimationState> for bool {
    fn from(anim: AnimationState) -> Self {
        match anim {
            AnimationState::ON => true,
            AnimationState::OFF => false,
        }
    }
}

#[repr(u32)]
pub enum LabelLongMode {
    Wrap = rs_lvgl_sys::lv_label_long_mode_t_LV_LABEL_LONG_MODE_WRAP,
    Dots = rs_lvgl_sys::lv_label_long_mode_t_LV_LABEL_LONG_MODE_DOTS,
    Scroll = rs_lvgl_sys::lv_label_long_mode_t_LV_LABEL_LONG_MODE_SCROLL,
    ScrollCircular = rs_lvgl_sys::lv_label_long_mode_t_LV_LABEL_LONG_MODE_SCROLL_CIRCULAR,
    Clip = rs_lvgl_sys::lv_label_long_mode_t_LV_LABEL_LONG_MODE_CLIP,
}

impl From<LabelLongMode> for rs_lvgl_sys::lv_label_long_mode_t {
    fn from(value: LabelLongMode) -> Self {
        value as rs_lvgl_sys::lv_label_long_mode_t
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn color_properties_accessible() {
        let color = Color::from_rgb((206, 51, 255));

        assert_eq!(color.r(), 206);
        assert_eq!(color.g(), 51);
        assert_eq!(color.b(), 255);
    }
}

#[cfg(all(test, feature = "embedded_graphics"))]
mod color_conversion_tests {
    use super::*;
    use embedded_graphics::prelude::RgbColor;

    #[test]
    fn rgb565_conversion_scales_rgb888_channels() {
        let color = Rgb565::from(Color::from_rgb((128, 64, 32)));
        assert_eq!((color.r(), color.g(), color.b()), (16, 16, 4));
    }
}
