//! Run a 10,000-row text model against a synchronous mock panel.
//! A physical controller would issue address-window and scroll-start commands.
use rs_lvgl::{ColorFormat, PixelBuffer};
use rs_lvgl_ui::prelude::*;

#[derive(Default)]
struct Panel {
    transferred: usize,
    origin: u16,
}

impl ScrollPanel for Panel {
    type Error = core::convert::Infallible;

    fn write_rows(&mut self, _first: u16, pixels: &[u8]) -> Result<(), Self::Error> {
        self.transferred += pixels.len();
        Ok(())
    }

    fn set_start_row(&mut self, first: u16) -> Result<(), Self::Error> {
        self.origin = first;
        Ok(())
    }
}

struct Page {
    y: i32,
    lines: TextListCache,
    font: FontResource,
}

impl App for Page {
    type Action = ScrollOffset;
    fn update(&mut self, offset: ScrollOffset) {
        self.y = offset.y;
    }

    fn view(&self, _: &Theme) -> View<ScrollOffset> {
        virtual_text_list(10_000, |i| format!("Item {i:05}"))
            .height(px(128))
            .item_height(24)
            .overscan(2)
            .view_cached(self.y, &self.lines, 0, |s| s)
            .unwrap()
            .scrollbar_mode(ScrollbarMode::Off)
            .font_resource(self.font.clone())
    }
}

fn main() {
    rs_lvgl::init();
    let buffer = PixelBuffer::Owned(vec![0; 128 * 2 * 16].into_boxed_slice());
    let (display, mut surface) =
        PanelScroll::register(128, 128, ColorFormat::Rgb565, buffer, Panel::default()).unwrap();
    {
        let mut ui = Ui::new(&display, Theme::dark()).unwrap();
        let mut page = Page {
            y: 0,
            lines: TextListCache::default(),
            font: FontResource::montserrat_14_with_masks(4).unwrap(),
        };
        for y in [0, 8, 16, 24, 2400, 2408] {
            page.y = y;
            let before = surface.panel().transferred;
            // SAFETY: this is the only writer to the dedicated, synchronous
            // display. These offsets are in range and the content is immutable.
            let damage = unsafe {
                surface.refresh(&display, || {
                    ui.update(&page)?;
                    Ok(Some((y, 0)))
                })
            }
            .unwrap();
            let bytes = surface.panel().transferred - before;
            assert_eq!(bytes, damage.rows.len() * 128 * 2);
            println!(
                "offset={y} origin={} payload={bytes}",
                surface.panel().origin
            );
        }
        ui.unmount();
    }
    // SAFETY: synchronous writes finished and all mounted users have retired.
    unsafe {
        display.delete();
        rs_lvgl::deinit();
    }
}
