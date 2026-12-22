# Migrating from 0.9.0 to 0.13.0

This is the single migration guide for the cumulative 0.10–0.13 changes.
All four local crates use 0.13.0. Until publication, use one
checkout for all four crates and regenerate the application lockfile deliberately.
A registry dependency on 0.9.0 selects the previously published API.

The native build uses bindgen with runtime libclang and rustfmt output.
If another build dependency enables bindgen's optional prettyplease formatter,
check the resolved versions with `cargo tree -e features -i bindgen`. For
bindgen 0.73.2, prettyplease 0.2 uses syn 2 and prettyplease 0.3 uses syn 3.
Mismatched pairs can produce a `ParseQuote` error before LVGL builds.

The independent EmbedScope
example targets the published 0.8 series. For 0.13 use the application
TreeSource path and keep the SDK native provider disabled.

### Generated method coverage

The build reports skipped signatures in `OUT_DIR/omitted-methods.txt`.
For C variadic formatters, format text in Rust and use a plain setter.
Pointer arrays and retained image or chart data need explicit ownership.
The UI retains button maps, image sources and animation frames in
[widget state](../rs_lvgl_ui/src/widgets/retained.rs). Opaque user data,
untyped symbols and unaudited returned pointers remain raw operations.
The omission list describes the generator only. Handwritten adapters and
the linked native features determine what an application can use.

## Select the native capabilities

For an application next to this repository, start with the following dependencies.
Adjust the relative paths to match your checkout.

```toml
[dependencies]
rs_lvgl = { path = "../lv_binding_rust/rs_lvgl", default-features = false, features = ["alloc"] }
rs_lvgl_ui = { path = "../lv_binding_rust/rs_lvgl_ui", default-features = false, features = ["alloc", "widget-slider"] }
```

| Previous setting | Action |
| --- | --- |
| `rs_lvgl_sys/minimal-config` | Remove it. Disable defaults on every dependency that would enable a preset. Add individual widgets and fonts as needed. |
| Vendored defaults | `rs_lvgl_sys` and `rs_lvgl` default to `widgets-vendored` and `fonts-vendored`. Each is independently selectable. The core keeps label, button and Montserrat 14. The official widgets demo adds both presets. |
| UI defaults | The UI requests its own widget and font features. A direct raw dependency can add native widgets without exposing their typed UI constructors. |
| `unsafe_no_autoinit` or `no-autoinit` | Remove both. Explicit startup applies on every platform. |
| `drivers`, `custom_timer`, `use-vendored-config`, raw `rust_timer` | Remove these switches. Choose `sdl` for the SDL backend, `rs_lvgl/rust_timer` for a Rust clock, or supply ticks with `tick_inc`. The bundled header is selected when no application header is supplied. |
| `custom_allocator` | Remove this switch. Unsafe teardown is available in every build and requires all native resources to have finished using the heap. |
| `lvgl_alloc` | The application owns global allocator selection. This feature uses Rust boxes and exposes `rs_lvgl::LvglAlloc`. Read its unsafe constructor contract before installing one. |

Cargo combines capabilities for the same resolved native provider. Check
`cargo tree -e features -i rs_lvgl_sys` in your application. An explicit
`LVGL_CONFIG_PATH` remains authoritative. Enable requested features and
native prerequisites in the header. See the [native guide](../rs_lvgl_sys/README.md).

## Link the platform C runtime

`rs_lvgl_sys` no longer defines the unprefixed C string symbols. On ESP-IDF,
remove any `CONFIG_LIBC_OPTIMIZED_MISALIGNED_ACCESS=n` workaround used to
avoid duplicate definitions of `strcmp`, `strcpy`, `strncmp` and `strncpy`.
Rebuild the Rust archive and relink the firmware.

For freestanding targets, check the final link for unresolved C runtime
calls from the compiler, optional libraries and application sources. Provide
the required functions in the platform runtime. LVGL's built-in string
backend implements `lv_str*` functions. It does not supply a general libc.

## Start and stop on one UI thread

Initialize clocks and the application heap first. Call `rs_lvgl::init()` before
allocating native styles, registering displays or creating widgets. Repeating
the call in one lifecycle is allowed. `is_initialized()` observes the linked
LVGL instance. Handle `DisplayConfigError::Uninitialized` in exhaustive matches.
An explicitly installed LVGL allocator requires serialized allocation and a
live heap from first allocation through last free. Keep the platform allocator
if Rust can allocate before startup or after native teardown.

```rust
use rs_lvgl::{widgets::Button, Display, Event, LvResult};

fn setup() -> LvResult<Display> {
    rs_lvgl::init();
    let display = Display::register::<_, 1024>(32, 32, |_| {})?;
    let mut button = Button::new()?;
    let mut clicks = 0u32;
    button.on_event(move |event| {
        if event == Event::Clicked {
            clicks = clicks.saturating_add(1);
        }
    })?;
    Ok(display)
}
```

Dropping a display handle leaves the native display alive. Unmount UI trees
and finish callbacks, pending flushes and DMA/GPU work before unsafe deletion
or deinitialization. Retire every alias and release resources before teardown.
Never reuse native handles across initialization cycles. See the
[display contract](display.md).

## Migrate imperative wrappers

- `Obj::create` and generated constructors borrow a parent by shared reference.
  `new()` uses the active screen directly. LVGL owns the native object.
- `on_event(move |event| ...)` receives only the event. Each registration owns
  its own capture until native deletion. Child events and reentry into the
  same listener are skipped. Other listeners still run. Leave object user data
  to the application. Pointer and encoder readers also require owned or
  `'static` captures. Callbacks and capture destructors must never unwind.
  Custom `InputDriver` implementations now require `unsafe impl` and must
  guarantee live descriptors. Remove `set_descriptor` and matches on the
  retired `LvError::AlreadyInUse`. Normally drop devices outside their read
  callbacks. Dropping a handle during its active read detaches the reader and
  defers native deletion to the device timer or teardown. Keep servicing
  timers. Never delete an active device through the raw API.
- Handle `event_send`'s result. Parameterless click, short click, long press,
  long press repeat and value change are supported. Other codes return
  `LvError::InvalidEvent`. Use the raw API with the required event data if needed.
- Use `set_text` for temporary strings. Retaining static setters such as
  `set_text_static` require `&'static CStr`. Raw buffer, callback pointer and
  unaudited string methods require the documented unsafe contracts.
  `Keyboard::set_textarea` requires the target to stay live until rebinding
  or keyboard deletion. Message-box close operations can invalidate descendants.
- A native `rs_lvgl::style::Style` owns its font and native property storage.
  It cannot be shallow-cloned. Use static storage for `Widget::add_style`
  and grid descriptors. Replace `CoordDesc::from_values(tracks, true)` with
  `CoordDesc::grid(tracks)`. Avoid attaching temporary styles or leaking a new
  allocation on each frame. Prefer UI patches for dynamic styling.
- Native `Animation<F>` owns the pending closure. Keep its target alive through
  `start()?`. The running animation uses the native object address and releases
  its capture on deletion. Durations and delays must be whole milliseconds
  representable by `u32`. Handle `LvError::InvalidDuration`.
- `timer::update_clock(&clock)` returns unit. Remove `?` and `.unwrap()` at
  call sites. Long uptime still wraps at the native counter boundary.

## Migrate declarative views

Use ordinary constructors for heterogeneous arrays. Use typed constructors
where a widget-specific modifier should be checked at compile time. Both build
the same descriptor. A single `.child(...)` accepts a typed node directly.
Explicit `.into_view()` is needed when mixing different typed nodes in a Rust
array, before the array reaches the constructor.

```rust
use rs_lvgl_ui::{column, style, typed, View};

fn settings() -> View<u8> {
    let accent = style().padding(4).shadow_width(2);
    column([])
        .child(typed::label("Settings").style(accent.clone()))
        .child(typed::button("Apply").style(accent).on_click(1))
}
```

- `rs_lvgl_ui::Style` implements `Clone` and no longer implements `Copy`.
  Clone before reuse. Common properties remain inline. Extended properties share
  a lazily allocated block until a write requires a private copy.
- Replace the obsolete `Handlers<M>` enum and `ValueChangedHandler<M>` alias with the appropriate `on_*` methods.
  Passive nodes store one optional pointer. The first handler allocates the
  handler set. Capturing closures may allocate separately.
- Replace `Panel::action` with `Panel::header_action`.
- An update can still rebuild an entire view. Verify peak usage and allocation
  counts on representative workloads. Descriptor layout alone cannot predict
  stack usage or heap fragmentation on a device.

## Build integrations and checks

The wrapper consumes only linked target metadata. Remove uses of
`rs_lvgl_sys::_bindgen_raw_src()`. Direct generator integrations can call
`CodeGen::from(&bindings)?.generate()` for tokens and sorted omissions.
The wrapper writes `OUT_DIR/omitted-methods.txt` and reports its location
when a candidate method cannot be generated. Inspect names and reasons when
updating native inputs. Handwritten methods and non-widget functions are
outside that report.

```sh
cargo test --workspace --locked -- --test-threads=1
cargo check -p rs_lvgl_ui --locked --examples --features showcase,rust_timer
python3 scripts/check-ui-api.py --locked
python3 scripts/check-ui-leaks.py --locked
python3 scripts/check-ui-costs.py --locked
```
