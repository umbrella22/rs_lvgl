//! Loaded, immutable resources for synchronous software rendering without image
//! caches. Native cache/renderer reconfiguration while resources are mounted is
//! outside this contract. All native operations remain on the UI thread.
use alloc::{boxed::Box, rc::Rc};
use core::{fmt, ptr::NonNull};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResourceError {
    InvalidLayout,
    UnsupportedConfiguration,
}

impl fmt::Display for ResourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidLayout => "invalid loaded image layout",
            Self::UnsupportedConfiguration => {
                "loaded resource is unsupported by the effective native drawing/cache configuration"
            }
        })
    }
}

/// Capability of the effective compiled native configuration. Runtime changes
/// through raw LVGL APIs must also preserve these constraints.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ResourceSupport {
    pub synchronous_software: bool,
    pub image_caches_disabled: bool,
}

impl ResourceSupport {
    pub const fn supported(self) -> bool {
        self.synchronous_software && self.image_caches_disabled
    }
}

pub fn resource_support() -> ResourceSupport {
    // SAFETY: this shim reads compile-time constants and requires no LVGL state.
    let bits = unsafe { rs_lvgl_sys::lv_rs_loaded_resource_support() };
    ResourceSupport {
        synchronous_software: bits & 1 != 0,
        image_caches_disabled: bits & 2 != 0,
    }
}

pub(crate) fn validate_support() -> Result<(), crate::UiError> {
    if resource_support().supported() {
        Ok(())
    } else {
        Err(crate::UiError::InvalidProperty)
    }
}

#[cfg(feature = "widget-image")]
struct ImageData {
    descriptor: rs_lvgl_sys::lv_image_dsc_t,
    _pixels: Rc<[u8]>,
}

/// A stable native pixel descriptor and shared immutable pixels. Clones share the
/// allocation; a mounted node retains a clone independently of App::view.
#[cfg(feature = "widget-image")]
#[derive(Clone)]
pub struct ImageResource(Rc<ImageData>);

#[cfg(feature = "widget-image")]
impl ImageResource {
    /// Accept already loaded RGB565 rows. `stride` is bytes per row, including
    /// padding; the slice contains exactly `stride * height` bytes. Data and
    /// stride must satisfy the effective native alignment configuration.
    pub fn rgb565(
        width: u16,
        height: u16,
        stride: u32,
        pixels: Rc<[u8]>,
    ) -> Result<Self, ResourceError> {
        if rs_lvgl_sys::LV_DRAW_SW_SUPPORT_RGB565 == 0 {
            return Err(ResourceError::UnsupportedConfiguration);
        }
        Self::from_pixels(width, height, stride, pixels, rs_lvgl::ColorFormat::Rgb565)
    }

    /// Accept native RGB888 bytes (B,G,R) with an explicit byte stride.
    /// Pixels and the stable descriptor are shared across clones and native users.
    pub fn rgb888(
        width: u16,
        height: u16,
        stride: u32,
        pixels: Rc<[u8]>,
    ) -> Result<Self, ResourceError> {
        if rs_lvgl_sys::LV_DRAW_SW_SUPPORT_RGB888 == 0 {
            return Err(ResourceError::UnsupportedConfiguration);
        }
        Self::from_pixels(width, height, stride, pixels, rs_lvgl::ColorFormat::Rgb888)
    }

    fn from_pixels(
        width: u16,
        height: u16,
        stride: u32,
        pixels: Rc<[u8]>,
        format: rs_lvgl::ColorFormat,
    ) -> Result<Self, ResourceError> {
        if !resource_support().supported() {
            return Err(ResourceError::UnsupportedConfiguration);
        }
        let bytes = (stride as usize)
            .checked_mul(height as usize)
            .ok_or(ResourceError::InvalidLayout)?;
        let alignment = rs_lvgl_sys::LV_DRAW_BUF_ALIGN as usize;
        let row_alignment = rs_lvgl_sys::LV_DRAW_BUF_STRIDE_ALIGN as u32;
        if width == 0
            || height == 0
            || stride < u32::from(width) * format.bytes_per_pixel() as u32
            || stride > u16::MAX as u32
            || (format == rs_lvgl::ColorFormat::Rgb565 && !stride.is_multiple_of(2))
            || row_alignment == 0
            || !stride.is_multiple_of(row_alignment)
            || alignment == 0
            || !pixels.as_ptr().addr().is_multiple_of(alignment)
            || pixels.len() != bytes
            || bytes > u32::MAX as usize
        {
            return Err(ResourceError::InvalidLayout);
        }
        let mut descriptor = rs_lvgl_sys::lv_image_dsc_t::default();
        descriptor
            .header
            .set_magic(rs_lvgl_sys::LV_IMAGE_HEADER_MAGIC);
        descriptor.header.set_cf(format.to_raw());
        descriptor.header.set_w(u32::from(width));
        descriptor.header.set_h(u32::from(height));
        descriptor.header.set_stride(stride);
        descriptor.data_size = bytes as u32;
        descriptor.data = pixels.as_ptr();
        Ok(Self(Rc::new(ImageData {
            descriptor,
            _pixels: pixels,
        })))
    }

    /// Non-owning descriptor pointer. Native users must retain a clone until
    /// all use finishes; passing this pointer to C remains an unsafe operation.
    pub fn as_ptr(&self) -> *const rs_lvgl_sys::lv_image_dsc_t {
        &self.0.descriptor
    }
}

#[cfg(feature = "widget-image")]
impl PartialEq for ImageResource {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}
#[cfg(feature = "widget-image")]
impl Eq for ImageResource {}
#[cfg(feature = "widget-image")]
impl fmt::Debug for ImageResource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("ImageResource")
            .field(&self.as_ptr())
            .finish()
    }
}

struct FontData {
    raw: NonNull<rs_lvgl_sys::lv_font_t>,
    destroy: unsafe extern "C" fn(*mut rs_lvgl_sys::lv_font_t),
    _backing: Box<dyn core::any::Any>,
}

impl Drop for FontData {
    fn drop(&mut self) {
        // SAFETY: from_raw_owned transferred the descriptor with its matching
        // destructor. Rc releases it once, while _backing is still alive.
        unsafe { (self.destroy)(self.raw.as_ptr()) };
    }
}

/// When to read bitmaps from a trusted LVGL binary font file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlyphLoading {
    /// Read the complete font before returning.
    Eager,
    /// Retain the open file and read bitmaps synchronously during rendering.
    OnDemand,
}

/// A loaded native font with a matching destructor and retained backing data.
/// Font and Theme are Copy. This resource is Clone and thread-local.
#[derive(Clone)]
pub struct FontResource(Rc<FontData>);

impl FontResource {
    /// Load a trusted binary font using an ordinary LVGL filesystem path.
    /// The driver must already be registered. A missing file or a rejected
    /// font returns `UiError::InvalidProperty`. This never changes the
    /// requested loading mode. Descriptors are resident in both modes.
    ///
    /// # Safety
    /// Call on the serialized LVGL thread with a trusted, compatible binfont.
    /// Use an ordinary file driver accepting C strings, never MEMFS or an
    /// extended-path driver. Its callbacks must not unwind or reenter LVGL.
    /// Keep the driver and file contents stable and readable through the
    /// last on-demand font user. Only use synchronous software rendering.
    /// Release all resources and mounted clones before native deinitialization.
    pub unsafe fn from_binfont_file(
        path: &core::ffi::CStr,
        loading: GlyphLoading,
    ) -> Result<Self, crate::UiError> {
        if !rs_lvgl::is_initialized() {
            return Err(crate::UiError::DisplayUnavailable);
        }
        validate_support()?;
        if path.to_bytes().is_empty() {
            return Err(crate::UiError::InvalidProperty);
        }
        let path = alloc::ffi::CString::from(path);
        let descriptor = rs_lvgl_sys::lv_binfont_dsc_t {
            path: path.as_ptr().cast(),
            buffer: core::ptr::null(),
            buffer_size: 0,
            dynamic_glyph_load: loading == GlyphLoading::OnDemand,
        };
        // SAFETY: the driver receives an owned, terminated ordinary path.
        // LVGL consumes the descriptor synchronously and owns the file on
        // success. The matching destructor closes it before dropping path.
        unsafe {
            let raw = NonNull::new(rs_lvgl_sys::lv_binfont_create_ex(&descriptor))
                .ok_or(crate::UiError::InvalidProperty)?;
            Ok(Self::from_raw_owned(
                raw,
                path,
                rs_lvgl_sys::lv_binfont_destroy,
            ))
        }
    }

    /// Cache 32 kerning pairs and 16 decoded masks for the built-in
    /// Montserrat 14 font. Clone once per consumer, outside the view loop.
    /// Large glyphs and raw bitmap requests use the original font decoder.
    /// Requires initialized LVGL and synchronous software rendering on the
    /// UI thread. Drop all clones before native deinitialization.
    pub fn cached_montserrat_14() -> Result<Self, crate::UiError> {
        Self::montserrat_14_with_masks(16)
    }

    /// Select 0 to 16 decoded glyph slots while retaining 32 metric pairs.
    /// Each slot stores 192 bytes of mask data plus native metadata. Zero
    /// disables mask caching. Larger values return `UiError::InvalidProperty`.
    /// The same synchronous UI thread and lifetime rules as
    /// [`Self::cached_montserrat_14`] apply.
    pub fn montserrat_14_with_masks(mask_count: u8) -> Result<Self, crate::UiError> {
        if mask_count > 16 {
            return Err(crate::UiError::InvalidProperty);
        }
        if !rs_lvgl::is_initialized() {
            return Err(crate::UiError::DisplayUnavailable);
        }
        validate_support()?;
        // SAFETY: the shim allocates one owned descriptor and private cache.
        // Its tables are static. The Rc retains the cache through native
        // deletion and invokes only the matching LVGL destructor.
        unsafe {
            let raw = NonNull::new(rs_lvgl_sys::lv_rs_cached_montserrat_14_create(mask_count))
                .ok_or(crate::UiError::Allocation)?;
            Ok(Self::from_raw_owned(
                raw,
                (),
                rs_lvgl_sys::lv_rs_cached_montserrat_14_destroy,
            ))
        }
    }

    /// Transfer an already loaded native font and its backing data.
    ///
    /// # Safety
    /// `raw` must be a live initialized font on this UI thread, with valid
    /// callbacks/tables for every glyph it can expose. `backing` must retain all
    /// non-static data those callbacks or tables use at stable addresses. The
    /// caller transfers sole destruction responsibility: aliases must neither
    /// free nor invalidate it. `destroy` must match its native allocator/loader,
    /// release exactly that font, and never unwind or reenter UI operations.
    /// The backing value's destructor must not unwind or reenter UI either.
    /// For a binfont, use lv_binfont_destroy and retain its buffer when required
    /// by its loading mode. Release all resource clones before native deinit.
    /// No binary parser or filesystem driver is implied by this adapter.
    pub unsafe fn from_raw_owned<T: 'static>(
        raw: NonNull<rs_lvgl_sys::lv_font_t>,
        backing: T,
        destroy: unsafe extern "C" fn(*mut rs_lvgl_sys::lv_font_t),
    ) -> Self {
        Self(Rc::new(FontData {
            raw,
            destroy,
            _backing: Box::new(backing),
        }))
    }

    pub fn as_ptr(&self) -> *const rs_lvgl_sys::lv_font_t {
        self.0.raw.as_ptr()
    }
}
impl PartialEq for FontResource {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for FontResource {}
impl fmt::Debug for FontResource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("FontResource").field(&self.as_ptr()).finish()
    }
}
