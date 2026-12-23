//! Single UI-thread lifecycle control.
use crate::{functions, sys};
use core::{
    marker::PhantomData,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

static CLAIMED: AtomicBool = AtomicBool::new(false);
static DISPATCHING: AtomicBool = AtomicBool::new(false);

/// A startup or event loop operation could not be performed.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum RuntimeError {
    /// A controller or a lifecycle transition already owns the instance.
    Busy,
    /// A live instance must be attached to, never silently taken over.
    AlreadyInitialized,
    /// No live instance is available.
    Uninitialized,
    /// A timer callback attempted to recursively drive the event loop.
    Reentrant,
}

impl core::fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::Busy => "LVGL already claimed",
            Self::AlreadyInitialized => "LVGL already initialized",
            Self::Uninitialized => "LVGL not initialized",
            Self::Reentrant => "recursive LVGL timer dispatch",
        })
    }
}
impl core::error::Error for RuntimeError {}

// The platform must serialize native access even on targets with CAS. On
// load/store-only MCUs the single UI thread also serializes the flag update.
struct Guard(&'static AtomicBool);

impl Guard {
    fn take(flag: &'static AtomicBool, error: RuntimeError) -> Result<Self, RuntimeError> {
        #[cfg(target_has_atomic = "8")]
        flag.compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .map_err(|_| error)?;
        #[cfg(not(target_has_atomic = "8"))]
        {
            if flag.load(Ordering::Acquire) {
                return Err(error);
            }
            flag.store(true, Ordering::Relaxed);
        }
        Ok(Self(flag))
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Exclusive lifecycle controller on the UI thread. The default type owns
/// startup. An attached controller cannot shut down its host. Drop releases
/// the claim only. Native displays, aliases and callbacks remain live.
///
/// ```compile_fail,E0277
/// fn requires_send<T: Send>() {}
/// requires_send::<rs_lvgl::Lvgl>();
/// ```
/// ```compile_fail,E0599
/// fn stop(host: rs_lvgl::Lvgl<false>) { unsafe { host.shutdown() } }
/// ```
#[must_use = "keep the controller alive while driving the UI"]
pub struct Lvgl<const OWNED: bool = true> {
    _claim: Guard,
    _ui_thread: PhantomData<*mut ()>,
}

impl Lvgl {
    /// Start a fresh native instance. No native calls occur on a busy claim.
    ///
    /// # Safety
    /// The platform must be ready for LVGL, including its heap and clock.
    /// Serialize all wrapper, allocator and C operations on this UI thread
    /// for the entire native lifetime, even if this controller is dropped.
    pub unsafe fn init() -> Result<Self, RuntimeError> {
        let claim = Guard::take(&CLAIMED, RuntimeError::Busy)?;
        let _idle = Guard::take(&DISPATCHING, RuntimeError::Reentrant)?;
        if crate::is_initialized() {
            return Err(RuntimeError::AlreadyInitialized);
        }
        start();
        if !crate::is_initialized() {
            return Err(RuntimeError::Uninitialized);
        }
        Ok(Self {
            _claim: claim,
            _ui_thread: PhantomData,
        })
    }

    /// Borrow an instance already initialized by the platform.
    ///
    /// # Safety
    /// The host guarantees exclusive UI-thread access, a matching provider
    /// and configuration, and native validity through last use of all
    /// handles, callbacks and allocations. Stop any competing event pump.
    pub unsafe fn attach() -> Result<Lvgl<false>, RuntimeError> {
        let claim = Guard::take(&CLAIMED, RuntimeError::Busy)?;
        let _idle = Guard::take(&DISPATCHING, RuntimeError::Reentrant)?;
        if !crate::is_initialized() {
            return Err(RuntimeError::Uninitialized);
        }
        // A C host may have restarted between attachments.
        functions::reset_tick();
        Ok(Lvgl {
            _claim: claim,
            _ui_thread: PhantomData,
        })
    }

    /// Shut down the instance, retaining the claim through delete callbacks.
    ///
    /// # Safety
    /// Satisfy all quiescence, DMA, alias and resource obligations of
    /// [`crate::deinit`]. This must be the last use of the instance.
    pub unsafe fn shutdown(self) {
        // SAFETY: the caller guarantees all dependent work has ended.
        unsafe { stop() };
    }
}

impl<const OWNED: bool> Lvgl<OWNED> {
    /// Advance the clock from one elapsed time source and run ready timers.
    /// A rejected nested step does not consume any elapsed time.
    pub fn step(&mut self, elapsed: Duration) -> Result<u32, RuntimeError> {
        dispatch(elapsed, true)
    }
}

pub(crate) fn dispatch(elapsed: Duration, managed: bool) -> Result<u32, RuntimeError> {
    let _guard = Guard::take(&DISPATCHING, RuntimeError::Reentrant)?;
    if !managed && CLAIMED.load(Ordering::Acquire) {
        return Err(RuntimeError::Busy);
    }
    if !crate::is_initialized() {
        return Err(RuntimeError::Uninitialized);
    }
    if !elapsed.is_zero() {
        functions::tick_inc(elapsed);
    }
    // SAFETY: the single UI thread holds the timer guard across all callbacks.
    Ok(unsafe { sys::lv_timer_handler() })
}

fn start() {
    functions::reset_tick();
    // SAFETY: startup is serialized and the provider is stopped.
    unsafe { sys::lv_init() };
}

unsafe fn stop() {
    let _idle = Guard::take(&DISPATCHING, RuntimeError::Reentrant)
        .expect("finish timer dispatch before LVGL teardown");
    // SAFETY: callers ensure quiescence, no outstanding aliases and no reentry.
    unsafe { sys::lv_deinit() };
    functions::reset_tick();
}

pub(crate) fn start_platform() {
    let Ok(_claim) = Guard::take(&CLAIMED, RuntimeError::Busy) else {
        return;
    };
    if !crate::is_initialized() {
        start();
    }
}

pub(crate) unsafe fn stop_platform() {
    let _claim = Guard::take(&CLAIMED, RuntimeError::Busy)
        .expect("release the lifecycle controller before platform teardown");
    if crate::is_initialized() {
        // SAFETY: the caller has satisfied the platform teardown contract.
        unsafe { stop() };
    }
}
