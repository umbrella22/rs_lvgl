# rs_lvgl

rs_lvgl 0.19.0 requires Rust 1.101 or later. See the [migration guide](docs/ui-api-migration.md).
After platform clocks and memory are ready, call `rs_lvgl::init()` on the UI
thread before creating native resources. For an exclusive event loop, use
`Lvgl::init` or `Lvgl::attach` and drive timers with `step`. See the
[memory display example](rs_lvgl/examples/byte_display.rs).

**English** · [简体中文](https://github.com/umbrella22/rs_lvgl/blob/main/README.zh.md)

[Documentation](https://umbrella22.github.io/rs_lvgl_website/en/) · [Getting started](https://umbrella22.github.io/rs_lvgl_website/en/guide/getting-started.html) · [Component preview](https://umbrella22.github.io/rs_lvgl_website/en/studio.html) · [Playground](https://umbrella22.github.io/rs_lvgl_website/en/playground.html)

Rust bindings and declarative UI for [LVGL](https://lvgl.io/) 9.6.

Use LVGL widgets directly from Rust, or build screens with `rs_lvgl_ui` and
update them through messages. Run your interface on the desktop with SDL2,
then connect it to your device's display and input drivers.

![rs_lvgl component studio](https://raw.githubusercontent.com/umbrella22/rs_lvgl/main/docs/images/studio-overview.png)

## Six-screen embedded showcase

The EmbedTypescript six-page demo runs on a 160 MHz ESP32-C3 with
`rs_lvgl` 0.17 and LVGL 9.6.1. Tilt the board to move the horizon or
steer the EVA dashboard. Tap BOOT after startup to switch pages.

![Flight instrument, EVA dashboard, simulated patient monitor, solar power, smart home and 3D printer](https://raw.githubusercontent.com/umbrella22/rs_lvgl/main/docs/images/c3-six-screen-gallery.png)

The montage combines six host-rendered RGB565 frames. The board displays
one page at a time on a 240 × 320 ST7789 over 20 MHz SPI. Each result
below covers a separate 120-frame run including pacing and DMA completion.
These measurements use the demo's original driver and vary with input.

| Page | Completed FPS |
| --- | ---: |
| Flight | 29.32 |
| Home | 25.17 |
| Solar | 23.69 |
| Monitor | 25.05 |
| Printer | 21.42 |
| EVA | 23.75 |

The demo keeps its 16-row raster clip intact and splits only the outgoing
pixels to fit the driver's buffers. The [RGB565 transfer guide](docs/display.md#rotating-rgb565-transfers)
shows how to apply this technique with `transfer::PanelTransform` and `Staging`.

## Run the scrolling example

`cargo run --locked -p rs_lvgl_ui --example scroll_panel` uses a 10,000-row
model and prints the transferred bytes for a simulated RGB565 controller.
The [display guide](docs/display.md#hardware-vertical-scrolling) describes
the synchronous driver contract.

## Try the demo

The [component preview](https://umbrella22.github.io/rs_lvgl_website/en/studio.html) runs
the same Rust/LVGL views in WebAssembly, including input and animations. In the
[playground](https://umbrella22.github.io/rs_lvgl_website/en/playground.html), edit an
example and interact with the result directly in your browser.

The component studio includes controls, charts, text input, layouts, media,
and navigation, with light and dark themes.
[Browse the gallery](https://github.com/umbrella22/rs_lvgl/blob/main/docs/component-studio.md) or explore the
[smaller examples](https://github.com/umbrella22/rs_lvgl/blob/main/examples/README.md).

You'll need Rust, a C/C++ compiler, libclang, SDL2, and pkg-config.

```sh
# Debian / Ubuntu
sudo apt-get install build-essential clang libclang-dev pkg-config libsdl2-dev

# macOS, with Xcode Command Line Tools installed
brew install sdl2 pkg-config
```

From the repository root:

```sh
cargo run -p rs_lvgl_ui --example studio --features showcase
```

## Use in your project

| Crate | Purpose |
| --- | --- |
| [`rs_lvgl_ui`](https://github.com/umbrella22/rs_lvgl/blob/main/rs_lvgl_ui/README.md) | Declarative screens, typed events, themes, and reusable components |
| [`rs_lvgl`](https://github.com/umbrella22/rs_lvgl/tree/main/rs_lvgl) | Rust wrappers for widgets, displays, input, styles, and timers |
| [`rs_lvgl_sys`](https://github.com/umbrella22/rs_lvgl/blob/main/rs_lvgl_sys/README.md) | Raw LVGL bindings, native configuration, custom C sources, and fonts |
| [`rs_lvgl_codegen`](https://github.com/umbrella22/rs_lvgl/blob/main/rs_lvgl_codegen/README.md) | Widget wrapper generation used by the build |

Add both crates to your application’s Cargo.toml.

```toml
[dependencies]
rs_lvgl = { version = "0.19.0", default-features = false, features = ["alloc"] }
rs_lvgl_ui = "0.19.0"
```

`rs_lvgl` and `rs_lvgl_ui` support `no_std`. Embedded applications using the UI
layer need an allocator and platform-specific display and input drivers.

The [runtime contracts](https://github.com/umbrella22/rs_lvgl/blob/main/docs/ui-runtime.md)
cover `NativeObject` safety, loaded resources, and native configuration.

## Define a screen

An `App` holds your state. Its `view` builds a `View<CounterAction>` with ordinary
functions; input sends messages
to `update`. `Ui` applies those changes to the LVGL widgets.

`CounterAction` is the counter's own
action enum; `type Action = CounterAction` connects it to the framework.
State stays in `Counter`, and `update` implements each action.

```rust
use rs_lvgl_ui::prelude::*;

#[derive(Clone)]
enum CounterAction {
    Increment,
}

struct Counter {
    value: u32,
}

impl App for Counter {
    type Action = CounterAction;

    fn update(&mut self, _: CounterAction) {
        self.value += 1;
    }

    fn view(&self, theme: &Theme) -> View<CounterAction> {
        column([
            label(format!("Count: {}", self.value))
                .font(theme.title_font)
                .text_color(theme.text),
            button("Add one")
                .key(Key::Named("increment"))
                .style(Style::accent(theme))
                .on_click(CounterAction::Increment),
        ])
        .gap(12)
    }
}
```

See the [complete counter example](https://github.com/umbrella22/rs_lvgl/blob/main/.agents/skills/rs-lvgl-ui/references/counter.rs)
for display setup and the event loop, or the [UI guide](https://github.com/umbrella22/rs_lvgl/blob/main/rs_lvgl_ui/README.md)
for layouts, styling, and events.

## Composition and forms

The UI layer provides lazy children, semantic events, component slots,
`typed::...` construction and explicit form bindings. The
[composition guide](docs/ui-composition.md) covers typed conversion, controlled
input and reusable content. Ordinary root/prelude constructors remain available.

## Choose widgets and fonts

For a small build, disable defaults on each direct dependency. The native
provider combines the widgets and fonts requested by all consumers.

```toml
[dependencies.rs_lvgl_ui]
version = "0.19.0"
default-features = false
features = [
    "alloc", "components", "widget-slider", "widget-switch", "font-montserrat-16"
]
```

Labels, buttons, and row, column, and grid layouts are always available.
QR codes, barcodes, GIF, Lottie, Pinyin input, and CJK fonts are optional.
See [feature selection](https://github.com/umbrella22/rs_lvgl/blob/main/rs_lvgl_ui/README.md#choosing-widgets) for the full list.

## Documentation

The [display guide](docs/display.md) covers RGB888 byte buffers,
render modes, asynchronous flush contracts and device-specific scheduling periods.

For optional remote UI inspection, see the [EmbedScope application example](examples/embedscope/README.md)
and [debugging guide](https://umbrella22.github.io/rs_lvgl_website/en/guide/embedscope.html).
The application explicitly selects diagnostics; release optimization does not turn
an enabled feature off. Library defaults do not start a diagnostic endpoint.

The guides and GitHub Pages deployment are maintained in [rs_lvgl_website](https://github.com/umbrella22/rs_lvgl_website).

- [Usage guide (Chinese)](https://umbrella22.github.io/rs_lvgl_website/) · [English](https://umbrella22.github.io/rs_lvgl_website/en/) — installation, declarative UI, components, input, native integration and development checks.
- [UI guide](https://github.com/umbrella22/rs_lvgl/blob/main/rs_lvgl_ui/README.md) — components, state, styling, and input.
- [Native integration](https://github.com/umbrella22/rs_lvgl/blob/main/rs_lvgl_sys/README.md) — `lv_conf.h`, custom C sources, and fonts.
- [Testing](https://github.com/umbrella22/rs_lvgl/blob/main/docs/testing.md) — test commands and simulator checks.
- [Changelog](https://github.com/umbrella22/rs_lvgl/blob/main/CHANGELOG.md).

## AI coding assistants

The included `rs-lvgl-ui` and `rs-lvgl-native` skills target this checkout, with runnable
examples and integration guidance for coding assistants. Install them with:

```sh
python3 scripts/install-skills.py --dest ~/.agents/skills
```

See [skill setup](https://github.com/umbrella22/rs_lvgl/blob/main/docs/ai-skills.md) for project-local installation and usage.

## License

Rust code is licensed under [MIT](https://github.com/umbrella22/rs_lvgl/blob/main/LICENSE), with credits to Rafael Carício,
Nia Espera, and the other contributors to the original bindings. LVGL, ThorVG,
and other bundled dependencies retain their own licenses.
