//! Fixed or indexed variable-height, vertically scrolling lists with a bounded set of mounted rows.

use crate::{
    container, custom, percent, px, CustomObject, CustomWidget, Key, NativeObject, Obj,
    ScrollDirection, ScrollOffset, Size, UiError, View,
};
use alloc::{rc::Rc, string::String, vec::Vec};
use core::cell::Cell;
use core::ptr::NonNull;
use rs_lvgl_sys as sys;

/// Build rows synchronously from the application model. The closure may borrow
/// data. Supply positive pixel heights and call `view` with the
/// current scroll position and an action mapper.
///
/// ```
/// use rs_lvgl_ui::prelude::*;
/// let rows = ["Wi-Fi", "Bluetooth", "Display"];
/// let view: View<ScrollOffset> = virtual_list(rows.len(), |i| label(rows[i]))
///     .item_height(32)
///     .height(px(64))
///     .overscan(1)
///     .view(0, |offset| offset)
///     .unwrap();
/// ```
pub fn virtual_list<M, F: FnMut(usize) -> View<M>>(count: usize, row: F) -> VirtualList<F> {
    VirtualList::new(count, row)
}

/// A list of noninteractive text. Each native label clips its
/// own text. Use [`virtual_list`] for focus, actions or per-row styling.
///
/// ```
/// use rs_lvgl_ui::prelude::*;
/// let rows = ["One", "Two", "Three"];
/// let view: View<ScrollOffset> = virtual_text_list(rows.len(), |i| rows[i])
///     .height(px(48)).item_height(24).view(0, |s| s).unwrap();
/// ```
pub fn virtual_text_list<T: Into<String>, F: FnMut(usize) -> T>(
    count: usize,
    row: F,
) -> VirtualList<F, true> {
    VirtualList::new(count, row)
}

/// Reusable prefix offsets for variable-height rows. Construct once per
/// geometry change, outside `App::view`. Cloning shares the index. The index
/// costs four bytes per row plus one sentinel and allocation overhead.
#[derive(Clone, Debug)]
pub struct RowHeights(Rc<Vec<i32>>);

impl RowHeights {
    /// Each height must be positive. The total must fit an LVGL coordinate.
    pub fn new(heights: &[i16]) -> Result<Self, UiError> {
        if heights.len() > sys::LV_COORD_MAX as usize {
            return Err(UiError::InvalidProperty);
        }
        let mut offsets = Vec::new();
        offsets
            .try_reserve_exact(heights.len() + 1)
            .map_err(|_| UiError::Allocation)?;
        let mut y = 0i32;
        offsets.push(y);
        for &height in heights {
            if height <= 0 {
                return Err(UiError::InvalidProperty);
            }
            y = y
                .checked_add(i32::from(height))
                .filter(|v| *v <= sys::LV_COORD_MAX as i32)
                .ok_or(UiError::InvalidProperty)?;
            offsets.push(y);
        }
        Ok(Self(Rc::new(offsets)))
    }
}

enum Heights {
    Fixed(i16),
    Indexed(RowHeights),
}

impl Heights {
    // Only called with a validated extent and index.
    fn row(&self, index: usize) -> (i32, i16) {
        match self {
            Self::Fixed(step) => ((index * *step as usize) as i32, *step),
            Self::Indexed(RowHeights(offsets)) => {
                let y = offsets[index];
                (y, (offsets[index + 1] - y) as i16)
            }
        }
    }
}

/// Configuration for [`virtual_list`] and [`virtual_text_list`]. Only the
/// buffered window is mounted. Keep persistent state in the application.
pub struct VirtualList<F, const TEXT: bool = false> {
    count: usize,
    row: F,
    heights: Heights,
    max_rows: usize,
    height: Size,
    overscan: usize,
}

impl<F, const TEXT: bool> VirtualList<F, TEXT> {
    fn new(count: usize, row: F) -> Self {
        Self {
            count,
            row,
            heights: Heights::Fixed(0),
            max_rows: usize::MAX,
            height: Size::Content,
            overscan: 2,
        }
    }

    /// Set the fixed height in pixels of each row.
    pub fn item_height(mut self, pixels: i16) -> Self {
        self.heights = Heights::Fixed(pixels);
        self
    }

    /// Use one precomputed height per row. The last height setting wins.
    /// Scrolling uses two binary searches and builds only the buffered rows.
    pub fn row_heights(mut self, heights: &RowHeights) -> Self {
        self.heights = Heights::Indexed(heights.clone());
        self
    }

    /// Reject a buffered window larger than this limit, including overscan,
    /// before formatting any rows or touching the cache. Zero permits empty
    /// lists only. The extent marker does not count towards the limit.
    pub fn max_rows(mut self, limit: usize) -> Self {
        self.max_rows = limit;
        self
    }

    /// Set the viewport height. Only a positive [`Size::Px`] is supported.
    pub fn height(mut self, height: Size) -> Self {
        self.height = height;
        self
    }

    /// Keep this many additional rows on each side. Defaults to two.
    pub fn overscan(mut self, rows: usize) -> Self {
        self.overscan = rows;
        self
    }

    /// Position an item at the top, stopping at the bottom of the content.
    /// Returns [`UiError::InvalidProperty`] for an invalid index or geometry.
    pub fn offset_for(&self, index: usize) -> Result<i32, UiError> {
        let (extent, viewport) = self.geometry()?;
        if index >= self.count {
            return Err(UiError::InvalidProperty);
        }
        Ok((self.heights.row(index).0 as usize).min(extent.saturating_sub(viewport)) as i32)
    }

    fn geometry(&self) -> Result<(usize, usize), UiError> {
        let Size::Px(viewport) = self.height else {
            return Err(UiError::InvalidProperty);
        };
        if viewport <= 0 {
            return Err(UiError::InvalidProperty);
        }
        let extent = match &self.heights {
            Heights::Fixed(step) if *step > 0 => self
                .count
                .checked_mul(*step as usize)
                .filter(|&v| v <= sys::LV_COORD_MAX as usize)
                .ok_or(UiError::InvalidProperty)?,
            Heights::Indexed(RowHeights(offsets)) if offsets.len() - 1 == self.count => {
                offsets[self.count] as usize
            }
            _ => return Err(UiError::InvalidProperty),
        };
        Ok((extent, viewport as usize))
    }

    /// Return the buffered index range without constructing any rows.
    /// For native scroll events alone, [`crate::RenderDecision::Skip`] is
    /// sufficient when this range stays the same and no other view content
    /// depends on the offset. Programmatic jumps still require a render.
    pub fn window_at(&self, y: i32) -> Result<core::ops::Range<usize>, UiError> {
        self.window(y).map(|(_, _, range)| range)
    }

    fn window(&self, y: i32) -> Result<(usize, usize, core::ops::Range<usize>), UiError> {
        let (extent, viewport) = self.geometry()?;
        let max = sys::LV_COORD_MAX as i32;
        if !(-max..=max).contains(&y) {
            return Err(UiError::InvalidProperty);
        }
        let y = (y.max(0) as usize).min(extent.saturating_sub(viewport));
        let (first, after_last) = match &self.heights {
            Heights::Fixed(step) => (y / *step as usize, (y + viewport).div_ceil(*step as usize)),
            Heights::Indexed(RowHeights(offsets)) => {
                // Both intervals are half-open. A row ending at the top or
                // starting at the bottom does not intersect the viewport.
                let first = offsets[1..].partition_point(|&end| end as usize <= y);
                let end =
                    offsets[..self.count].partition_point(|&start| (start as usize) < y + viewport);
                (first, end)
            }
        };
        let start = first.saturating_sub(self.overscan);
        let end = after_last.saturating_add(self.overscan).min(self.count);
        if end - start > self.max_rows {
            return Err(UiError::RowBudgetExceeded {
                required: end - start,
                limit: self.max_rows,
            });
        }
        Ok((extent, y, start..end))
    }

    fn viewport<M>(
        &self,
        y: i32,
        on_scroll: impl FnMut(ScrollOffset) -> M + 'static,
        compact: bool,
    ) -> Result<(View<M>, core::ops::Range<usize>), UiError> {
        let (extent, y, window) = self.window(y)?;
        // A non-interactive marker supplies the full native scroll range.
        // Keep it first so new rows append in native order during forward
        // scrolling. The keyed clips stay at absolute content coordinates.
        let mut list = container()
            .width(percent(100))
            .height(self.height)
            .scrollable(true)
            .scroll_direction(ScrollDirection::VERTICAL)
            .scroll_elastic(false)
            .on_scroll(on_scroll);
        list.interaction.placement =
            crate::scroll::Placement::Viewport(ScrollOffset { x: 0, y: y as i32 });
        list.children
            .reserve_exact(if compact { 1 } else { window.len() + 1 });
        list.children.push(custom(Extent::default(), extent as i32));
        Ok((list, window))
    }
}

impl<F> VirtualList<F> {
    /// Build a controlled scroll viewport. Feed the latest scroll event's
    /// `y` back on the next render. The offset clips to the content bounds.
    /// The original key identifies the row, falling back to its index.
    /// Use unique explicit keys when data can move. Invalid geometry or
    /// out-of-range native coordinates fail before calling the row builder.
    pub fn view<M>(
        mut self,
        y: i32,
        on_scroll: impl FnMut(ScrollOffset) -> M + 'static,
    ) -> Result<View<M>, UiError>
    where
        F: FnMut(usize) -> View<M>,
    {
        let (mut list, window) = self.viewport(y, on_scroll, false)?;
        for index in window {
            let (top, height) = self.heights.row(index);
            let row = (self.row)(index);
            let key = match row.key {
                Key::Auto => Key::Id(index as u64),
                explicit => explicit,
            };
            let mut clip = container()
                .key(key)
                .width(percent(100))
                .height(px(height))
                .scrollable(false)
                .clickable(false)
                .child(row);
            clip.interaction.placement = crate::scroll::Placement::Row(top);
            list.children.push(clip);
        }
        Ok(list)
    }
}

/// Private representation of an immutable snapshot row.
#[doc(hidden)]
#[derive(Clone)]
pub struct CachedText(TextStorage);

const INLINE_BYTES: usize = 14;

#[derive(Clone)]
enum TextStorage {
    Short { len: u8, bytes: [u8; INLINE_BYTES] },
    Long(Rc<str>),
}

impl CachedText {
    fn new(text: String) -> Self {
        if text.len() > INLINE_BYTES {
            // Share one exact-size allocation across snapshots. A formatter
            // may have reserved substantially more than the string length.
            return Self(TextStorage::Long(Rc::from(text)));
        }
        let mut bytes = [0; INLINE_BYTES];
        bytes[..text.len()].copy_from_slice(text.as_bytes());
        Self(TextStorage::Short {
            len: text.len() as u8,
            bytes,
        })
    }

    pub(crate) fn unchanged(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (TextStorage::Long(a), TextStorage::Long(b)) => Rc::ptr_eq(a, b),
            (TextStorage::Short { .. }, TextStorage::Short { .. }) => **self == **other,
            _ => false,
        }
    }
}

impl core::ops::Deref for CachedText {
    type Target = str;
    fn deref(&self) -> &str {
        match &self.0 {
            TextStorage::Short { len, bytes } => {
                core::str::from_utf8(&bytes[..*len as usize]).expect("complete UTF-8 string")
            }
            TextStorage::Long(text) => text,
        }
    }
}

/// One buffered window of immutable text, owned by the application.
///
/// Keep a separate cache for each list. Only the most recent window is
/// retained here. Existing views and mounted labels keep their own references.
#[derive(Default)]
pub struct TextListCache {
    window: Cell<Option<TextWindow>>,
}

#[derive(Default)]
struct TextWindow {
    revision: u64,
    start: usize,
    rows: Vec<Option<CachedText>>,
}

impl TextWindow {
    fn advance(&mut self, window: &core::ops::Range<usize>, revision: u64) {
        // Keep the overlap in index order. Backward scrolling opens slots
        // at the front, forward scrolling drops the departing prefix.
        if revision != self.revision || window.is_empty() {
            self.rows.clear();
        }
        let drop_front = window.start.saturating_sub(self.start).min(self.rows.len());
        self.rows.drain(..drop_front);
        let leading = self.start.saturating_sub(window.start).min(window.len());
        self.rows.truncate(window.len() - leading);
        self.rows.resize_with(window.len(), || None);
        self.rows.rotate_right(leading);
        if self.rows.capacity() > window.len().saturating_mul(2) {
            self.rows.shrink_to_fit();
        }
        self.start = window.start;
        self.revision = revision;
    }
}

impl TextListCache {
    /// Forget the window, for example when unloading a data source.
    pub fn clear(&self) {
        self.window.set(None);
    }
}

impl<F> VirtualList<F, true> {
    /// Build a text viewport at the last reported scroll offset. Text inherits
    /// the viewport font and color. Long lines are clipped without scrolling.
    pub fn view<M, T: Into<String>>(
        self,
        y: i32,
        on_scroll: impl FnMut(ScrollOffset) -> M + 'static,
    ) -> Result<View<M>, UiError>
    where
        F: FnMut(usize) -> T,
    {
        self.text_view(y, on_scroll, None)
    }

    /// Format only indices missing from the previous buffered window.
    /// Increment `revision` whenever data, ordering or formatting changes.
    /// At a fixed revision the same index must always yield the same text.
    /// Use [`Self::view`] if the builder has side effects or reads untracked state.
    ///
    /// ```
    /// use rs_lvgl_ui::prelude::*;
    /// let cache = TextListCache::default();
    /// let rows: View<ScrollOffset> = virtual_text_list(10_000, |i| format!("Item {i}"))
    ///     .item_height(24).height(px(128))
    ///     .view_cached(8, &cache, 0, |s| s).unwrap();
    /// ```
    pub fn view_cached<M, T: Into<String>>(
        self,
        y: i32,
        cache: &TextListCache,
        revision: u64,
        on_scroll: impl FnMut(ScrollOffset) -> M + 'static,
    ) -> Result<View<M>, UiError>
    where
        F: FnMut(usize) -> T,
    {
        self.text_view(y, on_scroll, Some((cache, revision)))
    }

    fn text_view<M, T: Into<String>>(
        mut self,
        y: i32,
        on_scroll: impl FnMut(ScrollOffset) -> M + 'static,
        cached: Option<(&TextListCache, u64)>,
    ) -> Result<View<M>, UiError>
    where
        F: FnMut(usize) -> T,
    {
        let (mut list, window) = self.viewport(y, on_scroll, cached.is_some())?;
        let slots = window.len();
        let first = window.start;
        if let Some((cache, revision)) = cached {
            // Keep the snapshot independent of cache eviction and of other
            // views built before this one is reconciled.
            let mut next = cache.window.take().unwrap_or_default();
            next.advance(&window, revision);
            let mut rows = Vec::with_capacity(slots);
            for (index, slot) in window.zip(&mut next.rows) {
                let text = slot.get_or_insert_with(|| CachedText::new((self.row)(index).into()));
                let (top, height) = self.heights.row(index);
                rows.push((top, height, text.clone()));
            }
            cache.window.set(Some(next));
            if slots > 1 {
                rows.rotate_right(first % slots);
            }
            list.text_rows = Some(TextRows(rows.into_boxed_slice()));
            return Ok(list);
        }
        for index in window {
            let label = crate::label((self.row)(index)).text_overflow(crate::TextOverflow::Clip);
            let (top, height) = self.heights.row(index);
            list.children.push(position(label, height, top));
        }
        if slots > 1 {
            // The extent marker is the first auto-keyed child.
            list.children[1..].rotate_right(first % slots);
        }
        Ok(list)
    }
}

fn position<M>(label: View<M>, height: i16, y: i32) -> View<M> {
    let mut row = label
        .width(percent(100))
        .height(px(height))
        .clickable(false)
        .scrollable(false);
    row.interaction.placement = crate::scroll::Placement::Row(y);
    row
}

// Compact immutable descriptors for the private, non-interactive label slots.
// Only the extent and explicit user children need full nodes in a cached view.
pub(crate) struct TextRows(pub(crate) alloc::boxed::Box<[(i32, i16, CachedText)]>);

impl TextRows {
    pub(crate) fn has_nul(&self) -> bool {
        self.0
            .iter()
            .any(|(_, _, text)| text.as_bytes().contains(&0))
    }

    pub(crate) fn label<M>(height: i16, y: i32, text: CachedText) -> View<M> {
        position(
            View::new(crate::WidgetKind::SharedLabel {
                text,
                text_overflow: crate::TextOverflow::Clip,
            }),
            height,
            y,
        )
    }

    pub(crate) fn labels<M>(self) -> impl Iterator<Item = View<M>> {
        self.0
            .into_vec()
            .into_iter()
            .map(|(y, height, text)| Self::label(height, y, text))
    }
}

// The extent can exceed Size::Px's i16 range. Use LVGL's native coordinate
// width without enlarging the style on every ordinary view in the tree.
#[derive(Default)]
struct Extent(Option<i32>);

impl CustomWidget for Extent {
    type Props = i32;

    fn create(&mut self, parent: &mut Obj<'_>, _: &i32) -> Result<CustomObject, UiError> {
        // SAFETY: LVGL creates a fresh direct child. Only the mounted entry
        // owns it. There are no callbacks or native resources to retain.
        unsafe {
            let obj = NonNull::new(sys::lv_obj_create(parent.raw().as_ptr()))
                .ok_or(UiError::Allocation)?;
            sys::lv_obj_remove_style_all(obj.as_ptr());
            // Hidden objects do not contribute to scroll bounds. Zero
            // layered opacity skips drawing while preserving the extent.
            sys::lv_obj_set_style_opa_layered(obj.as_ptr(), 0, 0);
            sys::lv_obj_set_width(obj.as_ptr(), 1);
            sys::lv_obj_set_clickable(obj.as_ptr(), false);
            sys::lv_obj_set_scrollable(obj.as_ptr(), false);
            Ok(CustomObject::from_raw_checked(obj))
        }
    }

    fn apply_props(&mut self, object: &mut CustomObject, height: &i32) -> Result<(), UiError> {
        if self.0 != Some(*height) {
            // SAFETY: geometry bounds the extent by LV_COORD_MAX.
            unsafe { sys::lv_obj_set_height(object.raw().as_ptr(), *height) };
            self.0 = Some(*height);
        }
        Ok(())
    }
    fn delete(&mut self, _: &mut CustomObject) {}
}
