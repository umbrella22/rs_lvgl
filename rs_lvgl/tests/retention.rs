//! Serialized native event lifetime and alias regression.
use rs_lvgl::{event_send, sys, widgets::Button, Display, Event, NativeObject};
use std::{cell::Cell, rc::Rc};

#[test]
fn repeated_registration_keeps_object_data_and_releases_each_capture() {
    rs_lvgl::init();
    let display = Display::register::<_, 1024>(32, 32, |_| {}).unwrap();
    let first = Rc::new(Cell::new(0));
    let second = Rc::new(Cell::new(0));
    let mut marker = 42u8;
    let data = core::ptr::addr_of_mut!(marker).cast();
    {
        let mut parent = Button::new().unwrap();
        let raw = parent.raw().as_ptr();
        // SAFETY: the marker outlives the display and is never dereferenced by C.
        unsafe { sys::lv_obj_set_user_data(raw, data) };
        let count = first.clone();
        parent
            .on_event(move |event| {
                if event == Event::Clicked {
                    count.set(count.get() + 1);
                    if count.get() == 1 {
                        // SAFETY: the synchronous nested event runs on this live button.
                        unsafe {
                            sys::lv_obj_send_event(
                                raw,
                                sys::lv_event_code_t_LV_EVENT_CLICKED,
                                core::ptr::null_mut(),
                            );
                        }
                    }
                }
            })
            .unwrap();
        let count = second.clone();
        parent
            .on_event(move |event| {
                if event == Event::Clicked {
                    count.set(count.get() + 1);
                }
            })
            .unwrap();
        // SAFETY: the parent is live and owned by the display.
        assert_eq!(unsafe { sys::lv_obj_get_user_data(raw) }, data);
        assert_eq!(
            event_send(&mut parent, Event::DrawMain),
            Err(rs_lvgl::LvError::InvalidEvent)
        );
        event_send(&mut parent, Event::Clicked).unwrap();
        let mut child = Button::create(&parent).unwrap();
        // SAFETY: both objects are live members of this display.
        unsafe { sys::lv_obj_set_event_bubble(child.raw().as_ptr(), true) };
        event_send(&mut child, Event::Clicked).unwrap();
        assert_eq!((first.get(), second.get()), (1, 2));
    }
    // SAFETY: no use of the display, widgets or callbacks follows deletion.
    unsafe { display.delete() };
    assert_eq!(Rc::strong_count(&first), 1);
    assert_eq!(Rc::strong_count(&second), 1);
}

#[test]
fn deletion_during_dispatch_defers_capture_drop_until_return() {
    rs_lvgl::init();
    let display = Display::register::<_, 1024>(32, 32, |_| {}).unwrap();
    let mut button = Button::new().unwrap();
    let raw = button.raw().as_ptr();
    let marker = Rc::new(Cell::new(false));
    let capture = marker.clone();
    button
        .on_event(move |event| {
            if event == Event::Clicked {
                // SAFETY: LVGL supports deleting the current event target. There
                // are no other users and dispatch will never reuse the handle.
                unsafe { sys::lv_obj_delete(raw) };
                capture.set(true);
            }
        })
        .unwrap();
    event_send(&mut button, Event::Clicked).unwrap();
    assert!(marker.get());
    assert_eq!(Rc::strong_count(&marker), 1);
    // SAFETY: all callbacks have returned and there are no pending flushes.
    unsafe { display.delete() };
}

#[test]
fn dropping_the_active_input_handle_retires_its_reader_after_dispatch() {
    use rs_lvgl::input_device::{
        Encoder, EncoderInputData, InputDriver, Pointer, PointerInputData,
    };
    use std::cell::RefCell;

    rs_lvgl::init();
    let display = Display::register::<_, 1024>(32, 32, |_| {}).unwrap();
    macro_rules! check_reader {
        ($driver:ty, $sample:expr, $raw:expr) => {{
            let slot = Rc::new(RefCell::new(None::<$driver>));
            let captured = slot.clone();
            let reader = <$driver>::register(
                move || {
                    drop(captured.borrow_mut().take());
                    $sample
                },
                &display,
            )
            .unwrap();
            let raw = $raw(&reader);
            slot.replace(Some(reader));
            // SAFETY: registered on this display. LVGL retains the device
            // through the synchronous read, even when the handle is dropped.
            unsafe { sys::lv_indev_read(raw) };
            assert!(slot.borrow().is_none());
            assert_eq!(Rc::strong_count(&slot), 2);
            rs_lvgl::timer_handler();
            assert_eq!(Rc::strong_count(&slot), 1);
        }};
    }
    check_reader!(
        Pointer,
        PointerInputData::Key(0).released().once(),
        |device: &Pointer| device.get_descriptor().unwrap()
    );
    check_reader!(
        Encoder,
        EncoderInputData::Press.released().once(),
        |device: &Encoder| device.get_descriptor().unwrap()
    );
    #[cfg(feature = "input-keypad")]
    {
        use rs_lvgl::input_device::{Keypad, KeypadInputData};
        check_reader!(Keypad, KeypadInputData::released(0), |device: &Keypad| {
            device.raw().unwrap().as_ptr()
        });
    }
    // SAFETY: all reads have returned and every reader has been reclaimed.
    unsafe { display.delete() };
}
