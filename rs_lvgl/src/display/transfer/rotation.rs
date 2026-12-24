use super::copy_rgb565_swapped;
use crate::{Area, DisplayConfigError as Error};

/// Rotation applied to logical pixels on their way to the physical panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rotation {
    None,
    Clockwise,
    HalfTurn,
    CounterClockwise,
}

/// Byte order in the staging buffer relative to native RGB565 words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rgb565Order {
    Native,
    Swapped,
}

/// Maps an already rendered logical display to a zero-based panel. This
/// does not change the LVGL display, its invalidation or its raster clip.
#[derive(Clone, Copy, Debug)]
pub struct PanelTransform {
    width: i32,
    height: i32,
    rotation: Rotation,
}

impl PanelTransform {
    /// Supply positive logical dimensions **before** rotation.
    pub fn new(width: i32, height: i32, rotation: Rotation) -> Result<Self, Error> {
        if width <= 0 || height <= 0 || usize::try_from(width.max(height)).is_err() {
            return Err(Error::InvalidDimensions);
        }
        Ok(Self {
            width,
            height,
            rotation,
        })
    }

    /// Map a physical panel pixel back to logical coordinates, for example
    /// after touch calibration. Out-of-panel samples return None.
    pub fn logical_point(self, x: i32, y: i32) -> Option<(i32, i32)> {
        let (w, h) = match self.rotation {
            Rotation::None | Rotation::HalfTurn => (self.width, self.height),
            Rotation::Clockwise | Rotation::CounterClockwise => (self.height, self.width),
        };
        if !(0..w).contains(&x) || !(0..h).contains(&y) {
            return None;
        }
        Some(match self.rotation {
            Rotation::None => (x, y),
            Rotation::Clockwise => (y, w - 1 - x),
            Rotation::HalfTurn => (w - 1 - x, h - 1 - y),
            Rotation::CounterClockwise => (h - 1 - y, x),
        })
    }

    fn map_area(self, a: Area) -> Area {
        let right = self.width - 1;
        let bottom = self.height - 1;
        match self.rotation {
            Rotation::None => a,
            Rotation::Clockwise => Area {
                x1: bottom - a.y2,
                y1: a.x1,
                x2: bottom - a.y1,
                y2: a.x2,
            },
            Rotation::HalfTurn => Area {
                x1: right - a.x2,
                y1: bottom - a.y2,
                x2: right - a.x1,
                y2: bottom - a.y1,
            },
            Rotation::CounterClockwise => Area {
                x1: a.y1,
                y1: right - a.x2,
                x2: a.y2,
                y2: right - a.x1,
            },
        }
    }

    /// Split an inclusive logical crop into top-to-bottom groups of whole
    /// source rows. Each packed window fits in capacity_pixels RGB565 words.
    ///
    /// The first byte of `data` belongs to the top-left pixel of `source`,
    /// which may be a partial strip or a full framebuffer. Stride is in
    /// bytes and must be even. The slice itself may be unaligned. No
    /// trailing padding is required on the last row. Both areas
    /// must be nonempty, with crop inside source and source inside the
    /// logical display. Reject incomplete storage, invalid geometry, or
    /// capacity below one cropped row before returning any windows.
    ///
    /// Use the result after [super::DirtySpans::windows], without changing
    /// the raster clip. Pack all windows before the source may be reused.
    ///
    /// ```
    /// use rs_lvgl::{Area, transfer::{PanelTransform, Rgb565Order, Rotation}};
    /// let panel = PanelTransform::new(3, 2, Rotation::Clockwise)?;
    /// let full = Area { x1: 0, y1: 0, x2: 2, y2: 1 };
    /// let data = [1, 2, 3, 4, 5, 6, 0, 0, 7, 8, 9, 10, 11, 12];
    /// let mut slot = [0; 6];
    /// let mut windows = panel.rgb565_windows(&data, full, 8, full, slot.len())?;
    /// let window = windows.next().unwrap();
    /// window.pack(&mut slot, Rgb565Order::Swapped)?;
    /// assert_eq!(slot.map(u16::to_ne_bytes), [[8,7],[2,1],[10,9],[4,3],[12,11],[6,5]]);
    /// assert_eq!(panel.logical_point(0, 0), Some((0, 1)));
    /// # Ok::<(), rs_lvgl::DisplayConfigError>(())
    /// ```
    pub fn rgb565_windows<'a>(
        self,
        data: &'a [u8],
        source: Area,
        stride_bytes: usize,
        crop: Area,
        capacity_pixels: usize,
    ) -> Result<impl Iterator<Item = Rgb565Window<'a>>, Error> {
        if source.x1 < 0
            || source.y1 < 0
            || source.x2 >= self.width
            || source.y2 >= self.height
            || crop.x1 < source.x1
            || crop.y1 < source.y1
            || crop.x2 > source.x2
            || crop.y2 > source.y2
            || crop.x1 > crop.x2
            || crop.y1 > crop.y2
        {
            return Err(Error::InvalidDimensions);
        }

        // Containment proves every difference below is nonnegative. Validate
        // the last row once so every cropped byte offset is bounded by data.
        let row_bytes = ((source.x2 - source.x1 + 1) as usize)
            .checked_mul(2)
            .ok_or(Error::InvalidStride)?;
        if stride_bytes < row_bytes || !stride_bytes.is_multiple_of(2) {
            return Err(Error::InvalidStride);
        }
        let needed = ((source.y2 - source.y1) as usize)
            .checked_mul(stride_bytes)
            .and_then(|offset| offset.checked_add(row_bytes))
            .ok_or(Error::BufferTooSmall)?;
        if needed > data.len() {
            return Err(Error::BufferTooSmall);
        }
        let width = (crop.x2 - crop.x1 + 1) as usize;
        let rows = (capacity_pixels / width).min((crop.y2 - crop.y1 + 1) as usize);
        if rows == 0 {
            return Err(Error::BufferTooSmall);
        }
        let left = (crop.x1 - source.x1) as usize * 2;
        Ok((crop.y1..=crop.y2).step_by(rows).map(move |y1| {
            let height = rows.min((crop.y2 - y1 + 1) as usize);
            let start = (y1 - source.y1) as usize * stride_bytes + left;
            let end = start + (height - 1) * stride_bytes + width * 2;
            let logical = Area {
                y1,
                y2: y1 + height as i32 - 1,
                ..crop
            };
            Rgb565Window {
                panel: self.map_area(logical),
                rotation: self.rotation,
                data: &data[start..end],
                stride_bytes,
                width,
                height,
            }
        }))
    }
}

/// A validated source view and the matching physical submission rectangle.
/// Only the separate packed copy may remain in flight after a flush.
#[derive(Debug)]
pub struct Rgb565Window<'a> {
    panel: Area,
    rotation: Rotation,
    data: &'a [u8],
    stride_bytes: usize,
    width: usize,
    height: usize,
}

impl Rgb565Window<'_> {
    /// Inclusive physical coordinates for [super::Staging::send].
    pub fn panel_area(&self) -> Area {
        self.panel
    }

    /// Number of packed words to submit, excluding any unused slot tail.
    pub fn pixel_count(&self) -> usize {
        self.width * self.height
    }

    /// Pack panel rows directly into the start of an idle driver slot.
    /// The tail is untouched. A short destination fails before any writes.
    pub fn pack(&self, dst: &mut [u16], order: Rgb565Order) -> Result<(), Error> {
        let dst = dst
            .get_mut(..self.pixel_count())
            .ok_or(Error::BufferTooSmall)?;
        let rows = self
            .data
            .chunks(self.stride_bytes)
            .map(|row| &row[..self.width * 2]);
        for (y, row) in rows.enumerate() {
            let words = row.as_chunks::<2>().0.iter().map(|&bytes| match order {
                Rgb565Order::Native => u16::from_ne_bytes(bytes),
                Rgb565Order::Swapped => u16::from_ne_bytes(bytes).swap_bytes(),
            });
            match self.rotation {
                Rotation::None => {
                    let start = y * self.width;
                    let out = &mut dst[start..start + self.width];
                    if order == Rgb565Order::Swapped {
                        copy_rgb565_swapped(row, out)?;
                    } else {
                        for (dest, value) in out.iter_mut().zip(words) {
                            *dest = value;
                        }
                    }
                }
                Rotation::HalfTurn => {
                    let start = (self.height - 1 - y) * self.width;
                    for (dest, value) in dst[start..start + self.width].iter_mut().rev().zip(words)
                    {
                        *dest = value;
                    }
                }
                Rotation::Clockwise => {
                    for (x, value) in words.enumerate() {
                        dst[x * self.height + (self.height - 1 - y)] = value;
                    }
                }
                Rotation::CounterClockwise => {
                    for (x, value) in words.enumerate() {
                        dst[(self.width - 1 - x) * self.height + y] = value;
                    }
                }
            }
        }
        Ok(())
    }
}
