use super::super::Area;

/// An owned transfer protocol for a single serialized display driver.
///
/// Use small movable handles to stable storage. The driver owns alignment,
/// cache maintenance, device limits, cancellation, and the validity of any
/// raw pointers. It must be sound to drop or forget a pending token and
/// driver, including during unwinding. For example, a token can own a HAL
/// transfer of static memory. Do not start DMA into a movable inline array.
/// No callback may unwind through LVGL.
pub trait TransferDriver {
    type Buffer;
    type Pending;
    type Error;

    /// Take ownership until completion. A rejected submission must return
    /// an idle buffer. Validate the area and payload before starting I/O.
    fn submit(
        &mut self,
        area: Area,
        buffer: Self::Buffer,
    ) -> Result<Self::Pending, (Self::Buffer, Self::Error)>;

    /// Finish or cancel the transfer before returning a writable buffer.
    /// On failure retain ownership in a token that can be waited on again.
    fn wait(
        &mut self,
        pending: Self::Pending,
    ) -> Result<Self::Buffer, (Self::Pending, Self::Error)>;
}

type Idle<D> = (
    D,
    <D as TransferDriver>::Buffer,
    Option<<D as TransferDriver>::Buffer>,
);

/// One or two caller-supplied staging buffers with at most one pending transfer.
///
/// This is independent of LVGL's draw buffers. With two slots, prepare the
/// next payload while the preceding transfer runs. Always [drain](Self::drain)
/// at the end of a frame and before teardown. Dropping this object does not
/// call `wait`. The driver and its token must handle abandoned work safely.
#[must_use]
pub struct Staging<D: TransferDriver> {
    next: Option<D::Buffer>,
    spare: Option<D::Buffer>,
    pending: Option<D::Pending>,
    driver: D,
}

impl<D: TransferDriver> Staging<D> {
    /// Supply a second buffer to overlap preparation with I/O.
    pub fn new(driver: D, first: D::Buffer, second: Option<D::Buffer>) -> Self {
        Self {
            next: Some(first),
            spare: second,
            pending: None,
            driver,
        }
    }

    /// Prepare and submit one window. The previous transfer always retires
    /// before submission. With one slot it also retires before preparation.
    ///
    /// On any error this window was not submitted. A failed wait or a
    /// preparation error may leave the previous token pending. Drain it
    /// before teardown. A retry prepares the window again.
    pub fn send(
        &mut self,
        area: Area,
        prepare: impl FnOnce(&mut D::Buffer) -> Result<(), D::Error>,
    ) -> Result<(), D::Error> {
        if self.next.is_none() {
            self.drain()?;
        }
        prepare(self.next.as_mut().expect("idle staging slot"))?;
        self.drain()?;
        let buffer = self.next.take().expect("prepared staging slot");
        match self.driver.submit(area, buffer) {
            Ok(token) => {
                self.pending = Some(token);
                self.next = self.spare.take();
                Ok(())
            }
            Err((buffer, err)) => {
                self.next = Some(buffer);
                Err(err)
            }
        }
    }

    /// Wait for the last submitted window. No-op when already idle.
    pub fn drain(&mut self) -> Result<(), D::Error> {
        if let Some(token) = self.pending.take() {
            match self.driver.wait(token) {
                Ok(buffer) => {
                    if self.next.is_none() {
                        self.next = Some(buffer);
                    } else {
                        self.spare = Some(buffer);
                    }
                }
                Err((token, err)) => {
                    self.pending = Some(token);
                    return Err(err);
                }
            }
        }
        Ok(())
    }

    /// Reclaim the driver and buffers in rotation order after a successful
    /// drain. If still pending, return the unchanged queue without waiting.
    pub fn into_idle(self) -> Result<Idle<D>, Self> {
        if self.pending.is_some() {
            return Err(self);
        }
        Ok((
            self.driver,
            self.next.expect("idle staging slot"),
            self.spare,
        ))
    }
}
