//! Allocation-free helpers for display drivers. All policies are opt-in.
//!
//! Track damage before drawing, then split only the outgoing copy. A flush
//! alone cannot prove which pixels inside its area stayed unchanged. Finish
//! reading native rows before allowing LVGL to reuse them. Only a separate
//! driver-owned copy may remain pending after a synchronous flush.

mod damage;
mod rotation;
mod staging;
mod timing;

pub use damage::{DirtySpans, WindowOrder};
pub use rotation::{PanelTransform, Rgb565Order, Rgb565Window, Rotation};
pub use staging::{Staging, TransferDriver};
pub use timing::{FrameCounts, FrameStats};

use super::DisplayConfigError;

/// Copy one packed RGB565 row, reversing the two bytes of each pixel in memory.
///
/// Pass a row without padding (for example, from [`crate::FlushInfo::rows`]).
/// Use only if source and destination byte orders differ. An odd byte count
/// or a destination of the wrong length fails before any write.
#[inline]
pub fn copy_rgb565_swapped(src: &[u8], dst: &mut [u16]) -> Result<(), DisplayConfigError> {
    if src.len() != core::mem::size_of_val(dst) {
        return Err(DisplayConfigError::InvalidStride);
    }
    let pairs = dst.len() / 2;
    let mut start = 0;
    if let (Some(input), Some(output)) = (
        src.as_ptr().try_cast_aligned::<u32>(),
        dst.as_mut_ptr().try_cast_aligned::<u32>(),
    ) {
        // SAFETY: disjoint initialized integer slices, aligned above. All
        // u32 bit patterns are valid and each pair occupies four bytes.
        let (input, output) = unsafe {
            (
                core::slice::from_raw_parts(input, pairs),
                core::slice::from_raw_parts_mut(output, pairs),
            )
        };
        for (out, &v) in output.iter_mut().zip(input) {
            *out = ((v & 0x00ff00ff) << 8) | ((v >> 8) & 0x00ff00ff);
        }
        start = pairs * 2;
    }
    for (out, bytes) in dst[start..]
        .iter_mut()
        .zip(src[2 * start..].as_chunks::<2>().0)
    {
        *out = u16::from_ne_bytes([bytes[1], bytes[0]]);
    }
    Ok(())
}
