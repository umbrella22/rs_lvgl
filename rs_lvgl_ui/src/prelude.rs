//! Common types and ordinary constructors for declarative UI code.
//!
//! ```
//! use rs_lvgl_ui::prelude::*;
//!
//! let view: View<()> = column([
//!     label("Hello"),
//!     row([button("Save").on_click(())]),
//! ]);
//! ```
//!
//! Optional constructors and types follow the crate's feature selection. An
//! import from this module does not enable an optional widget or font.

#[cfg(feature = "components")]
pub use crate::components;
pub use crate::constructors::*;
pub use crate::typed;
pub use crate::views;
#[cfg(feature = "widget-gif")]
pub use crate::Gif;
#[cfg(feature = "widget-image")]
pub use crate::ImageResource;
#[cfg(feature = "widget-lottie")]
pub use crate::Lottie;
#[cfg(feature = "widget-qrcode")]
pub use crate::QrCode;
pub use crate::RenderDecision;
pub use crate::{binding, Binding};
pub use crate::{resource_support, FontResource, GlyphLoading, ResourceError, ResourceSupport};
pub use crate::{
    symbol, table_cell, Align, Angle, Animation, AnimationProperty, App, BlendMode, CalendarDate,
    Color, CustomObject, CustomWidget, CustomWidgetKind, DrainStats, Easing, Event, FlexAlign,
    Font, GestureDirection, GradientDirection, GridAlign, GridCell, GridTrack, ImageSource,
    InputEvent, ItemAlign, Key, NativeObject, NativePart, Obj, PointerEvent, RawImage, RollerMode,
    Scale, ScreenEffect, ScreenTransition, Screens, ScrollDirection, ScrollOffset, ScrollSnap,
    ScrollbarMode, Size, Snapshot, Span, State, Style, StyleTransition, TableCell, TextAlign,
    TextDecoration, TextOverflow, Theme, Tile, TransitionProperty, Ui, UiError, UiStats, View,
    ANIMATED_IMAGE_MAX_FRAMES, ANIMATION_REPEAT_INFINITE, SPINBOX_MAX_DIGITS,
    TABLE_MAX_CELLS_PER_AXIS,
};
#[cfg(feature = "components")]
pub use crate::{
    virtual_list, virtual_text_list, PanelError, PanelScroll, RetainedScroll, RowHeights,
    ScrollDamage, ScrollPanel, TextListCache, VirtualList,
};
#[cfg(feature = "widget-barcode")]
pub use crate::{Barcode, BarcodeEncoding};
#[cfg(feature = "widget-canvas")]
pub use crate::{Canvas, DrawCommand};
#[cfg(feature = "input-gridnav")]
pub use crate::{GridNavigation, NavigationAxis};
pub use crate::{PostOutcome, QueueOverflow, QueuePolicy, QueueStats};

#[cfg(feature = "widget-slider")]
pub use crate::SliderRange;

#[cfg(feature = "widget-chart")]
pub use crate::{
    ChartAxes, ChartAxis, ChartCursor, ChartCursorDirection, ChartCursorTarget, ChartData,
    ChartRange, ChartSeries, ChartSpec, ChartType, ChartUpdateMode, ChartValue,
};

#[cfg(feature = "widget-chart")]
pub use crate::chart_history::{
    ChartHistory, ChartHistoryError, ChartHistorySnapshot, ChartSample, ChartSampleKind,
};

#[cfg(feature = "widget-textarea")]
pub use crate::TextareaInputOptions;
