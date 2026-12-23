//! Retained property projection and structural replacement decisions.

use crate::custom::CustomWidgetKind;
use crate::node::{GridTrack, TextOverflow, WidgetKind};
use alloc::{borrow::Cow, vec::Vec};

pub(crate) enum LabelText {
    Owned(alloc::string::String),
    Static(&'static str),
    #[cfg(feature = "components")]
    Shared(crate::components::virtual_list::CachedText),
}

impl AsRef<str> for LabelText {
    fn as_ref(&self) -> &str {
        match self {
            Self::Owned(text) => text,
            Self::Static(text) => text,
            #[cfg(feature = "components")]
            Self::Shared(text) => text,
        }
    }
}

pub(crate) enum Props {
    #[cfg(feature = "widget-ime-pinyin")]
    PinyinKeyboard {
        target: u64,
        font: crate::Font,
    },
    #[cfg(feature = "widget-qrcode")]
    QrCode {
        code: crate::QrCode,
    },
    #[cfg(feature = "widget-barcode")]
    Barcode {
        code: crate::Barcode,
    },
    #[cfg(feature = "widget-gif")]
    Gif {
        animation: crate::Gif,
    },
    #[cfg(feature = "widget-lottie")]
    Lottie {
        animation: crate::Lottie,
    },

    #[cfg(feature = "widget-canvas")]
    Canvas {
        frame: crate::Canvas,
    },
    Container,
    Row,
    Column,
    Grid {
        columns: Vec<GridTrack>,
        rows: Vec<GridTrack>,
    },
    #[cfg(feature = "widget-tabview")]
    Tabview {
        tabs: Vec<alloc::string::String>,
        active: u32,
    },
    #[cfg(feature = "widget-keyboard")]
    Keyboard {
        target: u64,
    },
    Label {
        text: LabelText,
        text_overflow: TextOverflow,
    },
    Button {
        text: Cow<'static, str>,
    },
    #[cfg(feature = "widget-slider")]
    RangeSlider {
        min: i32,
        max: i32,
        range: crate::SliderRange,
    },
    #[cfg(feature = "widget-slider")]
    Slider {
        min: i32,
        max: i32,
        value: i32,
    },
    #[cfg(feature = "widget-bar")]
    ProgressBar {
        min: i32,
        max: i32,
        value: i32,
    },
    #[cfg(feature = "widget-switch")]
    Switch {
        checked: bool,
    },
    #[cfg(feature = "widget-image")]
    Image {
        source: crate::ImageSource,
        scale: crate::Scale,
    },
    #[cfg(feature = "widget-checkbox")]
    Checkbox {
        text: alloc::string::String,
        checked: bool,
    },
    #[cfg(feature = "widget-textarea")]
    Textarea {
        text: alloc::string::String,
        placeholder: alloc::string::String,
        one_line: bool,
        password: bool,
        options: Option<alloc::boxed::Box<crate::TextareaInputOptions>>,
    },
    #[cfg(feature = "widget-dropdown")]
    Dropdown {
        options: Vec<alloc::string::String>,
        selected: u32,
    },
    #[cfg(feature = "widget-arc")]
    Arc {
        min: i32,
        max: i32,
        value: i32,
    },
    #[cfg(feature = "widget-scale")]
    Scale {
        min: i32,
        max: i32,
        total_ticks: u32,
        major_tick_every: u32,
    },
    #[cfg(feature = "widget-chart")]
    Chart(alloc::boxed::Box<crate::ChartSpec>),
    #[cfg(feature = "widget-roller")]
    Roller {
        options: Vec<alloc::string::String>,
        selected: u32,
        visible_rows: u32,
        mode: crate::RollerMode,
    },
    #[cfg(feature = "widget-spinbox")]
    Spinbox {
        min: i32,
        max: i32,
        value: i32,
        digit_count: u32,
        decimal_pos: u32,
        step: u32,
    },
    #[cfg(feature = "widget-spinner")]
    Spinner {
        duration_ms: u32,
        arc_angle: u32,
    },
    #[cfg(feature = "widget-led")]
    Led {
        color: crate::Color,
        brightness: u8,
    },
    #[cfg(feature = "widget-line")]
    Line {
        points: Vec<(i32, i32)>,
    },
    #[cfg(feature = "widget-buttonmatrix")]
    ButtonMatrix {
        rows: Vec<Vec<alloc::string::String>>,
    },
    #[cfg(feature = "widget-table")]
    Table {
        cells: Vec<Vec<alloc::string::String>>,
        column_widths: Vec<i32>,
    },
    #[cfg(feature = "widget-tileview")]
    Tileview {
        tiles: Vec<crate::Tile>,
        active: u32,
    },
    #[cfg(feature = "widget-msgbox")]
    MessageBox {
        title: Option<alloc::string::String>,
        text: alloc::string::String,
        buttons: Vec<alloc::string::String>,
    },
    #[cfg(feature = "widget-calendar")]
    Calendar {
        year: u16,
        month: u8,
        today: Option<crate::CalendarDate>,
        highlighted: Vec<crate::CalendarDate>,
    },
    #[cfg(feature = "widget-span")]
    Spans {
        spans: Vec<crate::Span>,
    },
    #[cfg(feature = "widget-imagebutton")]
    ImageButton {
        released: crate::ImageSource,
        pressed: Option<crate::ImageSource>,
    },
    #[cfg(feature = "widget-animimage")]
    AnimatedImage {
        frames: Vec<crate::ImageSource>,
        duration_ms: u32,
        repeat: u32,
    },
    #[cfg(feature = "widget-arclabel")]
    ArcLabel {
        text: alloc::string::String,
        radius: u32,
        start_angle: i32,
        angle_size: i32,
    },
    Custom,
}

pub(crate) fn retain_static_text(props: &mut Props, text: Option<&'static str>) {
    if let Some(text) = text {
        match props {
            Props::Label {
                text: destination, ..
            } => *destination = LabelText::Static(text),
            Props::Button { text: destination } => *destination = Cow::Borrowed(text),
            _ => unreachable!("only label/button descriptors carry static text"),
        }
    }
}

/// Whether a kind change cannot be patched in place and the native subtree
/// must be recreated.
pub(crate) fn needs_recreate(old: &Props, new: &WidgetKind) -> bool {
    match (old, new) {
        #[cfg(feature = "widget-lottie")]
        (Props::Lottie { animation: old }, WidgetKind::Lottie { animation: new }) => old != new,
        #[cfg(feature = "widget-tabview")]
        (Props::Tabview { tabs: old, .. }, WidgetKind::Tabview { tabs: new, .. }) => {
            old.len() != new.len()
        }
        // Tiles are positioned when they are created.
        #[cfg(feature = "widget-tileview")]
        (Props::Tileview { tiles: old, .. }, WidgetKind::Tileview { tiles: new, .. }) => old != new,
        // LVGL can add a message box header and footer buttons but not
        // remove them.
        #[cfg(feature = "widget-msgbox")]
        (
            Props::MessageBox {
                title: old_title,
                buttons: old_buttons,
                ..
            },
            WidgetKind::MessageBox { title, buttons, .. },
        ) => old_title.is_some() != title.is_some() || old_buttons.len() != buttons.len(),
        _ => false,
    }
}

/// Move a descriptor's kind into retained props.
///
/// The custom factory, if any, is returned separately because the mounted
/// node owns it outside `Props`.
pub(crate) fn into_props(kind: WidgetKind) -> (Props, Option<CustomWidgetKind>) {
    let props = match kind {
        #[cfg(feature = "widget-ime-pinyin")]
        WidgetKind::PinyinKeyboard { target, font } => Props::PinyinKeyboard { target, font },
        #[cfg(feature = "widget-qrcode")]
        WidgetKind::QrCode { code } => Props::QrCode { code },
        #[cfg(feature = "widget-barcode")]
        WidgetKind::Barcode { code } => Props::Barcode { code },
        #[cfg(feature = "widget-gif")]
        WidgetKind::Gif { animation } => Props::Gif { animation },
        #[cfg(feature = "widget-lottie")]
        WidgetKind::Lottie { animation } => Props::Lottie { animation },

        #[cfg(feature = "widget-canvas")]
        WidgetKind::Canvas { frame } => Props::Canvas { frame },
        WidgetKind::Container => Props::Container,
        WidgetKind::Row => Props::Row,
        WidgetKind::Column => Props::Column,
        WidgetKind::Grid { columns, rows } => Props::Grid { columns, rows },
        #[cfg(feature = "widget-tabview")]
        WidgetKind::Tabview { tabs, active } => Props::Tabview { tabs, active },
        #[cfg(feature = "widget-keyboard")]
        WidgetKind::Keyboard { target } => Props::Keyboard { target },
        WidgetKind::Label {
            text,
            text_overflow,
        } => Props::Label {
            text: LabelText::Owned(text),
            text_overflow,
        },
        #[cfg(feature = "components")]
        WidgetKind::SharedLabel {
            text,
            text_overflow,
        } => Props::Label {
            text: LabelText::Shared(text),
            text_overflow,
        },
        WidgetKind::Button { text } => Props::Button { text: text.into() },
        #[cfg(feature = "widget-slider")]
        WidgetKind::RangeSlider { min, max, range } => Props::RangeSlider { min, max, range },
        #[cfg(feature = "widget-slider")]
        WidgetKind::Slider { min, max, value } => Props::Slider { min, max, value },
        #[cfg(feature = "widget-bar")]
        WidgetKind::ProgressBar { min, max, value } => Props::ProgressBar { min, max, value },
        #[cfg(feature = "widget-switch")]
        WidgetKind::Switch { checked } => Props::Switch { checked },
        #[cfg(feature = "widget-image")]
        WidgetKind::Image { source, scale } => Props::Image { source, scale },
        #[cfg(feature = "widget-checkbox")]
        WidgetKind::Checkbox { text, checked } => Props::Checkbox { text, checked },
        #[cfg(feature = "widget-textarea")]
        WidgetKind::Textarea {
            text,
            placeholder,
            one_line,
            password,
            input,
        } => Props::Textarea {
            text,
            placeholder,
            one_line,
            password,
            options: input,
        },
        #[cfg(feature = "widget-dropdown")]
        WidgetKind::Dropdown { options, selected } => Props::Dropdown { options, selected },
        #[cfg(feature = "widget-arc")]
        WidgetKind::Arc { min, max, value } => Props::Arc { min, max, value },
        #[cfg(feature = "widget-scale")]
        WidgetKind::Scale {
            min,
            max,
            total_ticks,
            major_tick_every,
        } => Props::Scale {
            min,
            max,
            total_ticks,
            major_tick_every,
        },
        #[cfg(feature = "widget-chart")]
        WidgetKind::Chart(spec) => Props::Chart(spec),
        #[cfg(feature = "widget-roller")]
        WidgetKind::Roller {
            options,
            selected,
            visible_rows,
            mode,
        } => Props::Roller {
            options,
            selected,
            visible_rows,
            mode,
        },
        #[cfg(feature = "widget-spinbox")]
        WidgetKind::Spinbox {
            min,
            max,
            value,
            digit_count,
            decimal_pos,
            step,
        } => Props::Spinbox {
            min,
            max,
            value,
            digit_count,
            decimal_pos,
            step,
        },
        #[cfg(feature = "widget-spinner")]
        WidgetKind::Spinner {
            duration_ms,
            arc_angle,
        } => Props::Spinner {
            duration_ms,
            arc_angle,
        },
        #[cfg(feature = "widget-led")]
        WidgetKind::Led { color, brightness } => Props::Led { color, brightness },
        #[cfg(feature = "widget-line")]
        WidgetKind::Line { points } => Props::Line { points },
        #[cfg(feature = "widget-buttonmatrix")]
        WidgetKind::ButtonMatrix { rows } => Props::ButtonMatrix { rows },
        #[cfg(feature = "widget-table")]
        WidgetKind::Table {
            cells,
            column_widths,
        } => Props::Table {
            cells,
            column_widths,
        },
        #[cfg(feature = "widget-tileview")]
        WidgetKind::Tileview { tiles, active } => Props::Tileview { tiles, active },
        #[cfg(feature = "widget-msgbox")]
        WidgetKind::MessageBox {
            title,
            text,
            buttons,
        } => Props::MessageBox {
            title,
            text,
            buttons,
        },
        #[cfg(feature = "widget-calendar")]
        WidgetKind::Calendar {
            year,
            month,
            today,
            highlighted,
        } => Props::Calendar {
            year,
            month,
            today,
            highlighted,
        },
        #[cfg(feature = "widget-span")]
        WidgetKind::Spans { spans } => Props::Spans { spans },
        #[cfg(feature = "widget-imagebutton")]
        WidgetKind::ImageButton { released, pressed } => Props::ImageButton { released, pressed },
        #[cfg(feature = "widget-animimage")]
        WidgetKind::AnimatedImage {
            frames,
            duration_ms,
            repeat,
        } => Props::AnimatedImage {
            frames,
            duration_ms,
            repeat,
        },
        #[cfg(feature = "widget-arclabel")]
        WidgetKind::ArcLabel {
            text,
            radius,
            start_angle,
            angle_size,
        } => Props::ArcLabel {
            text,
            radius,
            start_angle,
            angle_size,
        },
        WidgetKind::Custom(custom) => return (Props::Custom, Some(custom)),
    };
    (props, None)
}
