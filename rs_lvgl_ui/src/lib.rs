//! Declarative, typed Rust UI layer for LVGL 9.6.
//!
//! `rs_lvgl_ui` adds a retained, declarative composition layer above the
//! imperative [`rs_lvgl`] crate. An application describes a screen as a
//! [`View`] tree, changes one application state value through messages,
//! and lets [`Ui`] create, update, reorder and delete the native LVGL objects.
//!
//! # Runtime rule
//!
//! One UI thread has exclusive access to LVGL. C event callbacks only enqueue
//! messages. [`App::update`] changes application state, [`App::view`] returns a
//! new descriptor tree, and the reconciler is the only code that mutates LVGL
//! objects:
//!
//! ```text
//! platform event -> callback -> EventQueue -> Ui::drain -> App::update
//!   -> App::view -> View tree -> reconciler -> LVGL objects
//! ```
//!
//! # Example
//!
//! ```
//! use rs_lvgl_ui::prelude::*;
//!
//! #[derive(Clone)]
//! enum CounterAction { Increment }
//!
//! struct Counter { value: u32 }
//!
//! impl App for Counter {
//!     type Action = CounterAction;
//!
//!     fn update(&mut self, _: CounterAction) {
//!         self.value += 1;
//!     }
//!
//!     fn view(&self, theme: &Theme) -> View<CounterAction> {
//!         column([
//!             label(format!("Count: {}", self.value))
//!                 .font(theme.title_font)
//!                 .text_color(theme.text),
//!             button("Add one")
//!                 .key(Key::Named("increment"))
//!                 .style(Style::accent(theme))
//!                 .on_click(CounterAction::Increment),
//!         ])
//!         .gap(12)
//!     }
//! }
//! ```
//!
//! `CounterAction` names this component's inputs. `App::Action` is the associated
//! type connecting that enum to the runtime; state fields and `update` define
//! the behavior. Views initialize their styles automatically. Flat modifiers
//! and reusable `style()` patches write the same explicit fields in call order.
//! Theme values are copied during `view`; `Ui::set_theme` requests a fresh view.
//!
//! # Feature and platform contract
//!
//! The crate is `no_std` and requires only `alloc`. It never registers displays,
//! input devices, timers or RTOS tasks. The platform supplies an initialized
//! LVGL instance and a [`rs_lvgl::Display`], calls [`Ui::timer_handler`] at its
//! chosen cadence, calls [`Ui::drain`] when input or external events arrive,
//! and calls [`Ui::tick`] from the render loop to advance custom widgets.
//! Call `rs_lvgl::init()` after the platform is ready and before creating a display.
//!
//! `Ui<M>` is neither `Send` nor `Sync`:
//!
//! ```compile_fail
//! fn require_send<T: Send>() {}
//! require_send::<rs_lvgl_ui::Ui<()>>();
//! ```
//!
//! # Lifecycle contract
//!
//! Call [`Ui::unmount`] before deleting the native display, before
//! `rs_lvgl::deinit`, and before dropping the [`rs_lvgl::Display`] used to create the
//! `Ui`. Dropping a `Ui` also deletes its root container; it must not be the
//! last live LVGL user during display teardown.

#![cfg_attr(not(test), no_std)]
#![deny(unsafe_op_in_unsafe_fn)]

extern crate alloc;

mod app;
pub mod binding;
pub use binding::{binding, Binding};
mod constructors;
pub use constructors::*;
#[cfg(feature = "components")]
pub mod components;
#[cfg(feature = "components")]
pub use components::retained_scroll::{
    PanelError, PanelScroll, RetainedScroll, ScrollDamage, ScrollPanel,
};
#[cfg(feature = "components")]
pub use components::virtual_list::{
    virtual_list, virtual_text_list, RowHeights, TextListCache, VirtualList,
};
#[cfg(feature = "widget-chart")]
mod chart;
#[cfg(feature = "widget-chart")]
mod chart_history;
mod custom;
#[cfg(feature = "widget-chart")]
pub use chart::{
    ChartAxes, ChartAxis, ChartCursor, ChartCursorDirection, ChartCursorTarget, ChartData,
    ChartRange, ChartSeries, ChartSpec, ChartType, ChartUpdateMode, ChartValue,
};
#[cfg(feature = "widget-textarea")]
mod text_options;
#[cfg(feature = "widget-textarea")]
pub use text_options::TextareaInputOptions;
#[cfg(feature = "widget-slider")]
mod range;
#[cfg(feature = "widget-slider")]
pub use range::SliderRange;
mod diagnostics;
mod events;
#[cfg(feature = "update-metrics")]
mod metrics;
mod resources;
pub mod typed;
pub use diagnostics::Property;
#[cfg(feature = "diagnostics")]
pub use diagnostics::{DiagnosticEvent, DiagnosticSink, DiagnosticStage, DiagnosticTree};
#[cfg(feature = "update-metrics")]
pub use metrics::{update_metrics, UpdateMetrics};
#[cfg(feature = "widget-image")]
pub use resources::ImageResource;
pub use resources::{resource_support, FontResource, GlyphLoading, ResourceError, ResourceSupport};
#[cfg(feature = "diagnostics")]
pub use widgets::KindTag as WidgetType;
#[cfg(feature = "input-keypad")]
mod focus;
#[cfg(feature = "input-gridnav")]
mod gridnav;
pub mod prelude;
#[cfg(feature = "input-gridnav")]
pub use gridnav::{GridNavigation, NavigationAxis};
mod extensions;
mod node;
mod reconciler;
mod scroll;
#[cfg(any(
    feature = "widget-qrcode",
    feature = "widget-barcode",
    feature = "widget-gif",
    feature = "widget-lottie"
))]
pub use extensions::*;
mod graphics;
pub use graphics::Snapshot;
#[cfg(feature = "widget-canvas")]
mod canvas;
#[cfg(feature = "widget-canvas")]
pub use canvas::{Canvas, DrawCommand};
mod screens;
pub use screens::{ScreenEffect, ScreenTransition, Screens};
pub mod symbol;
mod theme;
mod widgets;

pub use app::{App, DrainStats, RenderDecision, Ui, UiStats};
pub use custom::{CustomObject, CustomWidget, CustomWidgetKind};
pub use events::{Event, GestureDirection, InputEvent, PointerEvent, ScrollOffset};
pub use events::{PostOutcome, QueueOverflow, QueuePolicy, QueueStats};
pub use node::{
    table_cell, Align, CalendarDate, Color, EventHandler, FlexAlign, Font, GridAlign, GridCell,
    GridTrack, ImageSource, ItemAlign, Key, NativePart, Node, RawImage, RollerMode,
    ScrollDirection, Size, Span, State, TableCell, TextAlign, TextChangedHandler, TextOverflow,
    Tile, WidgetKind, ANIMATED_IMAGE_MAX_FRAMES, ANIMATION_REPEAT_INFINITE, SPINBOX_MAX_DIGITS,
    TABLE_MAX_CELLS_PER_AXIS,
};
pub use scroll::{ScrollSnap, ScrollbarMode};
mod animation;
pub use animation::{Animation, AnimationProperty, Easing, StyleTransition, TransitionProperty};
mod units;
pub use units::{Angle, Scale};
mod style_properties;
pub use style_properties::{BlendMode, GradientDirection, TextDecoration};
pub use theme::{Style, Theme};

/// A declarative view description returned by [`App::view`] and component functions.
///
/// [`Node`] is the backing descriptor type; `View` is an alias for that same type.
/// Use ordinary
/// constructors such as [`column()`], [`label()`] and [`button()`] to build views;
/// constructing a view does not create any native LVGL objects.
pub type View<M> = Node<M>;

// Re-exported so custom widgets can implement [`CustomWidget`] without adding
// a direct `rs_lvgl` dependency.
pub use rs_lvgl::{NativeObject, Obj};

use core::fmt;

/// Errors reported by the declarative UI layer.
///
/// Descriptor validation runs before the reconciler mutates the native tree.
/// Native media decoding can also report `InvalidProperty` during mount or
/// update. Native failures delete the affected partial subtree before returning.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum UiError {
    /// Two siblings use the same `Key::Named` or `Key::Id` value.
    DuplicateKey,
    /// A property cannot be represented safely or violates its range.
    InvalidProperty,
    /// Native allocation or a fallible Rust reservation failed.
    Allocation,
    /// The viewport and overscan exceed the configured list budget.
    RowBudgetExceeded { required: usize, limit: usize },
    /// A mutating `Ui` method was called while a reconcile was in progress.
    Reentrant,
    /// The display has no active screen.
    DisplayUnavailable,
}

impl fmt::Display for UiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            UiError::DuplicateKey => "duplicate sibling key",
            UiError::InvalidProperty => "invalid widget property",
            UiError::Allocation => "allocation failed",
            UiError::RowBudgetExceeded { required, limit } => {
                return write!(f, "list needs {required} buffered rows, limit is {limit}")
            }
            UiError::Reentrant => "reentrant UI mutation",
            UiError::DisplayUnavailable => "display has no active screen",
        };
        f.write_str(text)
    }
}

impl core::error::Error for UiError {}

#[cfg(feature = "widget-chart")]
pub use crate::chart_history::{
    ChartHistory, ChartHistoryError, ChartHistorySnapshot, ChartSample, ChartSampleKind,
};

/// Build a heterogeneous array of typed or erased children. Each expression
/// is evaluated once in source order. Erasure itself does not allocate.
///
/// ```
/// use rs_lvgl_ui::prelude::*;
/// let page: View<()> = column(views![typed::label("Title"), typed::button("Done"), label("Info")]);
/// ```
#[macro_export]
macro_rules! views {
    ($($child:expr),* $(,)?) => {
        [$( $crate::Node::into_view($child) ),*]
    };
}
