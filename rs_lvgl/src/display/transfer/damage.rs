use super::super::{Area, DisplayConfigError};
use core::ops::Range;

/// Submission order for two disjoint windows of equal height.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WindowOrder {
    LeftFirst,
    /// Leave the larger transfer available to overlap subsequent rendering.
    /// Equal widths keep left-to-right order.
    SmallerFirst,
}

type Span = (i32, i32);
const EMPTY: Span = (i32::MAX, i32::MIN);

/// A bounded, conservative union of horizontal damage in one row band.
///
/// Include every changed column across the entire band, including erasures
/// and antialiasing. Overlapping and touching spans join. A third island
/// absorbs the smaller gap (left on ties). The result can depend on insertion
/// order, but no dirty column is discarded. Reset for each band and frame.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DirtySpans(Span, Span);

impl Default for DirtySpans {
    fn default() -> Self {
        Self::new()
    }
}

impl DirtySpans {
    /// Empty band. No allocation or display initialization is needed.
    pub const fn new() -> Self {
        Self(EMPTY, EMPTY)
    }

    /// Add a half-open column range. Empty ranges do nothing. Reversed
    /// ranges return an error without changing the band.
    pub fn add(&mut self, columns: Range<i32>) -> Result<(), DisplayConfigError> {
        if columns.start > columns.end {
            return Err(DisplayConfigError::InvalidDimensions);
        }
        if columns.is_empty() {
            return Ok(());
        }
        let mut c = (columns.start, columns.end);
        let Self(mut a, mut b) = *self;
        if c.0 < a.0 {
            core::mem::swap(&mut c, &mut a);
        }
        if c.0 < b.0 {
            core::mem::swap(&mut c, &mut b);
        }
        if b != EMPTY {
            if c != EMPTY {
                // Overlap is a zero-cost merge. A containing span can
                // bridge both gaps, so check the remaining pair below.
                if b.0 > a.1 && (c.0 <= b.1 || b.0.abs_diff(a.1) > c.0.abs_diff(b.1)) {
                    b.1 = b.1.max(c.1);
                } else {
                    a.1 = a.1.max(b.1);
                    b = c;
                }
            }
            if b.0 <= a.1 {
                a.1 = a.1.max(b.1);
                b = EMPTY;
            }
        }
        *self = Self(a, b);
        Ok(())
    }

    /// Up to two disjoint half-open ranges, ordered from left to right.
    pub fn ranges(&self) -> impl Iterator<Item = Range<i32>> {
        [self.0, self.1]
            .into_iter()
            .filter_map(|(l, r)| (l < r).then_some(l..r))
    }

    /// Split an inclusive transfer area only at a known interior gap saving
    /// at least `min_pixels` pixels. Otherwise send the entire requested
    /// area, even for an empty band. Use [Self::ranges] to skip empty bands.
    ///
    /// The caller supplies a valid, already rendered area in this band.
    /// Never pass a band from a different frame or use a gap across bands.
    pub fn windows(
        &self,
        area: Area,
        min_pixels: u32,
        order: WindowOrder,
    ) -> Result<impl Iterator<Item = Area>, DisplayConfigError> {
        if area.x1 > area.x2 || area.y1 > area.y2 {
            return Err(DisplayConfigError::InvalidDimensions);
        }
        let Self((_, end), (start, _)) = *self;
        let mut parts = [Some(area), None];
        if self.1 != EMPTY && area.x1 < end && start <= area.x2 {
            let rows = u64::from(area.y1.abs_diff(area.y2)) + 1;
            if u64::from(end.abs_diff(start)) * rows >= u64::from(min_pixels) {
                let left = Area {
                    x2: end - 1,
                    ..area
                };
                let right = Area { x1: start, ..area };
                parts = [Some(left), Some(right)];
                if order == WindowOrder::SmallerFirst
                    && left.x2.abs_diff(left.x1) > right.x2.abs_diff(right.x1)
                {
                    parts.swap(0, 1);
                }
            }
        }
        Ok(parts.into_iter().flatten())
    }
}
