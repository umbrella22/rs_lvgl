# Migrating from 0.13.0 to 0.19.1

This guide covers the cumulative 0.14–0.19 changes. Use Rust 1.101 or newer.
Upgrade all direct dependencies on the four crates together. Include any
adapters with a direct `rs_lvgl_sys` dependency. An adapter pinned to 0.18
needs a compatible release or a source update. A Cargo patch alone cannot
satisfy an incompatible version range.

```toml
[dependencies]
rs_lvgl = { version = "0.19.1", default-features = false, features = ["alloc"] }
rs_lvgl_ui = { version = "0.19.1", default-features = false, features = ["alloc", "components"] }
```

Inspect `cargo tree -e features -i rs_lvgl_sys`
for a single linked provider with the intended native capabilities. Existing
additive presets and explicit configuration headers are unchanged. For native
inspection use `escope-lvgl` 0.9 with the `native` feature and a single
`rs_lvgl_sys` 0.19.x provider. An application-defined `TreeSource` can
keep the adapter's native feature disabled.

## From 0.18

Install Rust 1.101 or newer, add your firmware target to that toolchain and
rebuild after updating the four crates. The native provider still bundles
LVGL 9.6.1. Widget calls and display configuration stay the same.
If you need Rust 1.88, stay on rs_lvgl 0.18 and escope-lvgl 0.8 together.

## From 0.17

Upgrade direct crate and adapter versions together. Existing display
drivers can keep their output format. To move software rotation out of
a driver, use [PanelTransform](display.md#rotating-rgb565-transfers) and
disable the previous rotation and byte swap for that path. Preserve the
original raster clip. The C3 example now lives in EmbedTypescript under
`examples/c3-pfd`. Export it with the matching SDK and compiler.

## Choose one event loop

Existing platform loops can keep `rs_lvgl::init()`, one clock source and
`timer_handler()`. Call init on the UI thread after preparing clocks and
memory. `Group::default`, native `Style::default`, `tick_inc` and
`timer::update_clock` panic if called before startup. Fractional ticks reset
on a new Rust lifecycle and on attachment to an existing host.

For exclusive dispatch, choose unsafe `Lvgl::init()` for a stopped instance
or unsafe `Lvgl::attach()` for one started by the host. Serialize all native
access and destructors on one thread. Stop competing pumps first. Neither
controller can move to another thread. Keep it alive and call `step` once
per iteration, then drain UI messages. Pass zero elapsed time if your
platform already supplies the clock.

```rust
use core::time::Duration;
use rs_lvgl::{Lvgl, RuntimeError};

pub fn pump<const OWNED: bool>(
    controller: &mut Lvgl<OWNED>,
    elapsed: Duration,
) -> Result<u32, RuntimeError> {
    controller.step(elapsed)
}
```

A second claim returns `Busy`. Starting an already live, unclaimed instance
returns `AlreadyInitialized`. Attaching to a stopped instance returns
`Uninitialized`. Recursive dispatch returns `Reentrant` before consuming
elapsed time. The free `try_timer_handler()` exposes these dispatch errors.
The free and UI `timer_handler()` return zero on recursive dispatch and
`NO_TIMER_READY` when stopped or claimed. Keep the platform loop for
`Screens::timer_handler`, which also collects retiring pages.

Dropping a controller only releases its claim. Dropping a display handle
leaves native state alive. Unmount UI trees, finish callbacks and outstanding
flushes, DMA and GPU work, release resources and retire all aliases before
unsafe deletion or shutdown. Only the owning controller exposes
`unsafe { controller.shutdown() }`. An attached host owns teardown. Release
any claim before calling platform `deinit`. See the
[complete display example](../rs_lvgl/examples/byte_display.rs).

## Update error matches and typed children

Remove `rs_lvgl_ui/nightly`. Stable Rust now provides `core::error::Error`
for `LvError`, `DisplayError`, `DisplayConfigError`, `PeriodError` and
`UiError`. Add a fallback arm in downstream matches on these non-exhaustive
enums. The separate native nightly font feature is unchanged.

Use `views!` to erase mixed children after widget-specific checks. It
evaluates each expression once and returns an array. Individual
`.into_view()` calls still work.

```rust
use rs_lvgl_ui::prelude::*;

pub fn actions() -> View<()> {
    column(views![typed::label("Account"), typed::button("Save"), label("Ready")])
}
```

## Budget long lists

Fixed-height lists can keep `.item_height(n)`. With `components`, build a
`RowHeights::new(&heights)?` index once per geometry change and pass it
to `.row_heights(&index)` for variable rows. Use one positive pixel height
per record. Reordering records requires a matching index. A window includes
partially visible rows and overscan. Set `.max_rows(n)` to reject a larger
window before calling the row builder or touching the text cache. Handle
`UiError::RowBudgetExceeded { required, limit }` by changing the geometry
or the budget. The limit counts rows only.

Use `virtual_text_list` instead of constructing `WidgetKind::SharedLabel`
directly. Its payload now holds short UTF-8 lines inline. Continue advancing
the cache revision when data, order or formatting changes. See
[window reuse](ui-composition.md#reusing-formatted-lines).

## Update generator integrations

Replace tuple destructuring of `CodeGen::generate()` with field access on
`Generation` using `.tokens`, `.omissions` and `.inventory`. The internal
`Rusty`, `WrapperError`, `WrapperResult`, `LvWidget`, `LvFunc`, `LvArg`
and `LvType` are private. Replace `get_widgets`, `get_function_names` and
`load_func_defs` with the widget inventory for coverage checks. For a full
function list, inspect the linked target's bindgen output directly.

The build emits `OUT_DIR/widget-api.txt` and `OUT_DIR/omitted-methods.txt`.
The inventory records native widget signatures and either generated Rust
declarations, a handwritten marker or an omission reason. Handwritten Rust
signatures and non-widget APIs are outside this comparison. Run
`python3 scripts/check-widget-api.py` on the bundled configuration and review
the diff before regenerating baselines. Use
`python3 scripts/check-ui-api.py --locked` for consumer compile checks.
