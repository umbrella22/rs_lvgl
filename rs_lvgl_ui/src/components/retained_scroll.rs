//! Synchronous partial drawing for a dedicated full-screen scrolling surface.
use crate::UiError;
use alloc::{rc::Rc, vec::Vec};
use core::{
    cell::{Cell, Ref, RefCell},
    ops::Range,
    ptr::NonNull,
};
use rs_lvgl::{
    ColorFormat, Display, DisplayBuffers, DisplayBuilder, DisplayConfigError, FlushInfo,
    PixelBuffer,
};
use rs_lvgl_sys as sys;

/// Presentation instructions relative to the last successful frame.
#[derive(Debug, PartialEq, Eq)]
pub struct ScrollDamage {
    /// Move existing pixels by this many rows (negative moves up).
    pub shift_y: i32,
    /// After the move, replace these full-width rows from the retained frame.
    pub rows: Range<usize>,
    /// Total pixels received from LVGL, including any extra queued damage.
    pub rendered_pixels: usize,
    /// Number of synchronous LVGL flushes.
    pub flushes: usize,
}

struct Shadow {
    origin: usize,
    pixels: Vec<u8>,
    presenting: bool,
    narrow: bool,
    covered: Vec<u8>,
    rendered: usize,
    flushes: usize,
}

struct Target {
    width: usize,
    height: usize,
    format: ColorFormat,
    shadow: RefCell<Shadow>,
    previous: Cell<Option<(i32, u64)>>,
    failed: Cell<bool>,
}

impl Target {
    fn capture(&self, info: &FlushInfo, send: &mut impl FnMut(&FlushInfo, usize)) {
        // Any independent refresh breaks the translation chain.
        self.previous.set(None);
        let a = info.area;
        let Ok(mut dst) = self.shadow.try_borrow_mut() else {
            self.failed.set(true);
            return;
        };
        if info.format() != self.format
            || a.x1 < 0
            || a.y1 < 0
            || a.x2 < a.x1
            || a.y2 < a.y1
            || a.x2 as usize >= self.width
            || a.y2 as usize >= self.height
        {
            self.failed.set(true);
            return;
        }
        let bpp = self.format.bytes_per_pixel();
        let width = (a.x2 - a.x1 + 1) as usize;
        let first = a.y1 as usize;
        let end = a.y2 as usize + 1;
        if width == self.width {
            dst.covered[first..end].fill(1);
        } else {
            dst.narrow = true;
        }
        if !dst.pixels.is_empty() {
            // SAFETY: initialized PARTIAL storage is stable until this flush returns.
            for (i, row) in unsafe { info.rows() }.enumerate() {
                let start = ((first + i) * self.width + a.x1 as usize) * bpp;
                dst.pixels[start..start + row.len()].copy_from_slice(row);
            }
        } else if dst.presenting && width == self.width {
            send(info, (dst.origin + first) % self.height);
        }
        dst.rendered = dst
            .rendered
            .saturating_add(width * (a.y2 - a.y1 + 1) as usize);
        dst.flushes = dst.flushes.saturating_add(1);
    }
}

/// A packed, full-screen shadow for a synchronous PARTIAL display. The
/// application owns the returned display and its native deletion. Dropping
/// the adapter does not implicitly delete that display.
///
/// A backend with hardware scrolling may apply [`ScrollDamage`] in order.
/// Other displays should present the full [`Self::pixels`] after each change.
pub struct RetainedScroll {
    target: Rc<Target>,
    display: NonNull<sys::lv_display_t>,
}

impl RetainedScroll {
    /// Register one native display. Supply an initialized PARTIAL draw
    /// buffer in addition to the packed shadow allocated here.
    pub fn register(
        width: u16,
        height: u16,
        format: ColorFormat,
        buffer: PixelBuffer,
    ) -> Result<(Display, Self), DisplayConfigError> {
        Self::register_inner(width, height, format, buffer, true, |_, _| {})
    }

    fn register_inner(
        width: u16,
        height: u16,
        format: ColorFormat,
        buffer: PixelBuffer,
        packed: bool,
        mut send: impl FnMut(&FlushInfo, usize) + 'static,
    ) -> Result<(Display, Self), DisplayConfigError> {
        if width == 0 || height == 0 {
            return Err(DisplayConfigError::InvalidDimensions);
        }
        let stride = usize::from(width) * format.bytes_per_pixel();
        let bytes = stride
            .checked_mul(usize::from(height))
            .filter(|&v| v <= isize::MAX as usize && stride <= u16::MAX as usize)
            .ok_or(DisplayConfigError::InvalidDimensions)?;
        if buffer.len() < stride {
            return Err(DisplayConfigError::BufferTooSmall);
        }
        let bytes = if packed { bytes } else { 0 };
        let mut pixels = Vec::new();
        pixels
            .try_reserve_exact(bytes)
            .map_err(|_| DisplayConfigError::NativeAllocation)?;
        pixels.resize(bytes, 0);
        let target = Rc::new(Target {
            width: width.into(),
            height: height.into(),
            format,
            previous: Cell::new(None),
            failed: Cell::new(false),
            shadow: RefCell::new(Shadow {
                origin: 0,
                presenting: false,
                narrow: false,
                pixels,
                covered: alloc::vec![0;usize::from(height)],
                rendered: 0,
                flushes: 0,
            }),
        });
        let out = target.clone();
        let display = DisplayBuilder::new(width.into(), height.into())
            .color_format(format)
            .buffers(DisplayBuffers::Single(buffer))
            .build(move |info| out.capture(info, &mut send))?;
        let raw = display.raw();
        Ok((
            display,
            Self {
                target,
                display: raw,
            },
        ))
    }

    /// Packed native bytes in row order, valid for presentation after a
    /// successful refresh. Release the borrow before any LVGL rendering.
    pub fn pixels(&self) -> Ref<'_, [u8]> {
        Ref::map(self.target.shadow.borrow(), |frame| frame.pixels.as_slice())
    }

    /// Force a full frame next time, for example after a failed transfer.
    pub fn invalidate(&mut self) {
        self.target.previous.set(None);
    }

    /// Run the UI update and refresh synchronously. Return the actual scroll
    /// y and a content revision from the closure. Equal revisions promise
    /// that all overlapping pixels are an exact vertical translation.
    /// Change the revision on edits, reordering, theme or geometry changes.
    /// Return `None` for overlays, animations, fixed decorations, scrollbars
    /// or any frame without this guarantee. The next frame is also full.
    ///
    /// # Safety
    /// Use only on the serialized LVGL thread with the live, unmodified
    /// display from [`Self::register`], its original geometry and synchronous
    /// renderer. Keep its screen, timer and callback alive throughout. Do not
    /// reenter rendering, run timers, change invalidation settings or destroy
    /// native resources from the closure. Perform the complete UI mutation
    /// here. No other actor may mutate the display during this operation.
    pub unsafe fn refresh(
        &mut self,
        display: &Display,
        update: impl FnOnce() -> Result<Option<(i32, u64)>, UiError>,
    ) -> Result<ScrollDamage, UiError> {
        // SAFETY: the caller guarantees exclusive, synchronous rendering.
        unsafe { self.render(display, update, false) }
    }

    // SAFETY: same display contract as refresh. Only PanelScroll uses a ring.
    unsafe fn render(
        &mut self,
        display: &Display,
        update: impl FnOnce() -> Result<Option<(i32, u64)>, UiError>,
        circular: bool,
    ) -> Result<ScrollDamage, UiError> {
        let t = &self.target;
        let prev = t.previous.take();
        if display.raw() != self.display {
            return Err(UiError::DisplayUnavailable);
        }
        let raw = self.display.as_ptr();
        // SAFETY: the caller supplies a dedicated live display and active screen.
        let screen = unsafe { sys::lv_display_get_screen_active(raw) };
        let timer = unsafe { sys::lv_display_get_refr_timer(raw) };
        if timer.is_null()
            || screen.is_null()
            || !unsafe { sys::lv_display_is_invalidation_enabled(raw) }
        {
            return Err(UiError::DisplayUnavailable);
        }
        // Only suppress damage generated by this transaction. Do not clear
        // pre-existing damage or touch any other display.
        let next = {
            // SAFETY: paired on all exits by the guard, including errors.
            unsafe { sys::lv_display_enable_invalidation(raw, false) };
            let _guard = RestoreInvalidation(raw);
            let result = update()?;
            // SAFETY: settle layout before asking LVGL to draw the exposed pixels.
            unsafe { sys::lv_obj_update_layout(screen) };
            result
        };
        let shift = match (prev, next) {
            (Some((old, v)), Some((y, w))) if v == w => old
                .checked_sub(y)
                .filter(|dy| dy.unsigned_abs() < t.height as u32),
            _ => None,
        };
        let rows = match shift {
            Some(d) if d < 0 => t.height - d.unsigned_abs() as usize..t.height,
            Some(d) => 0..d as usize,
            None => 0..t.height,
        };
        {
            let mut dst = t
                .shadow
                .try_borrow_mut()
                .map_err(|_| UiError::DisplayUnavailable)?;
            dst.narrow = false;
            dst.presenting = circular;
            dst.rendered = 0;
            dst.flushes = 0;
            dst.covered.fill(0);
            t.failed.set(false);
            if circular {
                dst.origin = shift.map_or(0, |dy| {
                    (dst.origin as i32 - dy).rem_euclid(t.height as i32) as usize
                });
            } else if let Some(d) = shift {
                let bytes = d.unsigned_abs() as usize * t.width * t.format.bytes_per_pixel();
                let len = dst.pixels.len();
                if d < 0 {
                    dst.pixels.copy_within(bytes.., 0);
                } else if d > 0 {
                    dst.pixels.copy_within(..len - bytes, bytes);
                }
            }
        }
        if !rows.is_empty() {
            let area = sys::lv_area_t {
                x1: 0,
                y1: rows.start as i32,
                x2: t.width as i32 - 1,
                y2: rows.end as i32 - 1,
            };
            // SAFETY: the area is nonempty and inside the active screen.
            unsafe { sys::lv_obj_invalidate_area(screen, &area) };
        }
        // SAFETY: no shadow borrow survives into the synchronous callback.
        // Drive only this display. lv_refr_now also advances global animations.
        unsafe { sys::lv_display_refr_timer(timer) };
        // The panel accepts whole rows. A narrow queued invalidation may
        // include new content outside the strip. Redraw the entire screen
        // once, without running the application update a second time.
        let retry = {
            let dst = t.shadow.borrow();
            circular
                && (dst.narrow
                    || (dst.rendered != rows.len() * t.width && dst.covered.contains(&0)))
        };
        if retry {
            {
                let mut dst = t.shadow.borrow_mut();
                dst.narrow = false;
                dst.covered.fill(0);
            }
            // SAFETY: same exclusive renderer and live screen as above.
            unsafe {
                sys::lv_obj_invalidate(screen);
                sys::lv_display_refr_timer(timer);
            }
        }
        let mut dst = t.shadow.borrow_mut();
        dst.presenting = false;
        let extra = retry || dst.rendered != rows.len() * t.width;
        let required = if circular && extra {
            0..t.height
        } else {
            rows.clone()
        };
        if t.failed.get() || (circular && dst.narrow) || dst.covered[required].contains(&0) {
            return Err(UiError::DisplayUnavailable);
        }
        t.previous.set(next);
        Ok(ScrollDamage {
            shift_y: if extra { 0 } else { shift.unwrap_or(0) },
            rows: if extra { 0..t.height } else { rows },
            rendered_pixels: dst.rendered,
            flushes: dst.flushes,
        })
    }
}

/// A synchronous, full-height scrolling display controller. Row addresses
/// refer to physical display RAM, independent of the current scroll start.
/// Configure the panel's dimensions, row order, pixel format and scrolling
/// region before registration. Complete each transfer before returning.
pub trait ScrollPanel {
    type Error;

    /// Write complete, tightly packed native rows without wrapping.
    fn write_rows(&mut self, first: u16, pixels: &[u8]) -> Result<(), Self::Error>;

    /// Make this physical row the first visible row, wrapping at the bottom.
    fn set_start_row(&mut self, first: u16) -> Result<(), Self::Error>;
}

/// The failing stage of a synchronous panel refresh.
#[derive(Debug, PartialEq, Eq)]
pub enum PanelError<E> {
    Ui(UiError),
    Transfer(E),
}

struct Transfer<P: ScrollPanel> {
    panel: P,
    error: Option<P::Error>,
}

impl<P: ScrollPanel> Transfer<P> {
    fn send(&mut self, info: &FlushInfo, first: usize, height: usize) {
        if self.error.is_some() {
            return;
        }
        let stride = info.area.x2 as usize + 1;
        let bytes = stride * info.format().bytes_per_pixel();
        let rows = (info.area.y2 - info.area.y1 + 1) as usize;
        let head = rows.min(height - first);
        // SAFETY: PARTIAL buffers start at the dirty area. The synchronous
        // controller finishes reading before LVGL can reuse the buffer.
        let result = if info.stride() == bytes {
            let pixels = unsafe { info.buffer().as_bytes() };
            self.panel
                .write_rows(first as u16, &pixels[..head * bytes])
                .and_then(|()| {
                    if head < rows {
                        self.panel
                            .write_rows(0, &pixels[head * bytes..rows * bytes])
                    } else {
                        Ok(())
                    }
                })
        } else {
            // SAFETY: same lifetime, excluding native alignment padding.
            unsafe { info.rows() }
                .enumerate()
                .try_for_each(|(i, row)| self.panel.write_rows(((first + i) % height) as u16, row))
        };
        self.error = result.err();
    }
}

/// Stream complete rows from a PARTIAL draw buffer to a synchronous panel.
/// The panel retains the pixels. Only coverage metadata scales with height.
/// Use [`RetainedScroll`] when the application needs a packed framebuffer.
pub struct PanelScroll<P: ScrollPanel> {
    surface: RetainedScroll,
    transfer: Rc<RefCell<Transfer<P>>>,
}

impl<P: ScrollPanel + 'static> PanelScroll<P> {
    /// Register a dedicated PARTIAL display. Explicitly delete the returned
    /// display after UI teardown. The callback holds only a weak reference.
    pub fn register(
        width: u16,
        height: u16,
        format: ColorFormat,
        buffer: PixelBuffer,
        panel: P,
    ) -> Result<(Display, Self), DisplayConfigError> {
        let transfer = Rc::new(RefCell::new(Transfer { panel, error: None }));
        let weak = Rc::downgrade(&transfer);
        let (display, surface) = RetainedScroll::register_inner(
            width,
            height,
            format,
            buffer,
            false,
            move |info, first| {
                if let Some(slot) = weak.upgrade() {
                    slot.borrow_mut().send(info, first, height.into());
                }
            },
        )?;
        Ok((display, Self { surface, transfer }))
    }

    /// Inspect the controller between synchronous refreshes.
    pub fn panel(&self) -> Ref<'_, P> {
        Ref::map(self.transfer.borrow(), |t| &t.panel)
    }

    /// Recover the controller. The caller still owns native display teardown.
    pub fn into_panel(self) -> P {
        // The display has no strong reference outside synchronous flushes.
        Rc::into_inner(self.transfer).unwrap().into_inner().panel
    }

    /// Request a full frame after external loss of panel contents.
    pub fn invalidate(&mut self) {
        self.surface.invalidate();
    }

    /// Render and present the frame. Return the actual offset and content
    /// revision, or `None` to disable reuse as in [`RetainedScroll::refresh`].
    /// Damage is in logical screen coordinates. A failed transfer invalidates
    /// the chain, so the next refresh rewrites all rows and the start address.
    ///
    /// # Safety
    /// Uphold all [`RetainedScroll::refresh`] conditions. The driver must not
    /// unwind, reenter LVGL, destroy resources or retain borrowed bytes. Synchronize
    /// with scanout in the driver when the panel requires it.
    pub unsafe fn refresh(
        &mut self,
        display: &Display,
        update: impl FnOnce() -> Result<Option<(i32, u64)>, UiError>,
    ) -> Result<ScrollDamage, PanelError<P::Error>> {
        // A forgotten inspection guard must not cause a callback panic.
        self.transfer
            .try_borrow_mut()
            .map_err(|_| PanelError::Ui(UiError::DisplayUnavailable))?;
        // SAFETY: caller guarantees synchronous, non-reentrant transfers.
        let result = unsafe { self.surface.render(display, update, true) };
        let t = &self.surface.target;
        let next = t.previous.take();
        let mut transfer = self.transfer.borrow_mut();
        if let Some(error) = transfer.error.take() {
            return Err(PanelError::Transfer(error));
        }
        let damage = result.map_err(PanelError::Ui)?;
        if damage.rows.len() == t.height || damage.shift_y != 0 {
            transfer
                .panel
                .set_start_row(t.shadow.borrow().origin as u16)
                .map_err(PanelError::Transfer)?;
        }
        t.previous.set(next);
        Ok(damage)
    }
}

struct RestoreInvalidation(*mut sys::lv_display_t);
impl Drop for RestoreInvalidation {
    fn drop(&mut self) {
        // SAFETY: refresh holds the caller's lifetime guarantee for this scope.
        unsafe { sys::lv_display_enable_invalidation(self.0, true) };
    }
}
