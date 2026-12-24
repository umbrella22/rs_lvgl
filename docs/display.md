# Configurable displays and RGB888

The display API registers displays with initialized byte buffers, an explicit
native color format and a render mode. Device integrations select buffering and
software periods from their bandwidth, rendering time and memory budget. No fixed
frame rate is guaranteed. Existing `Display::register` remains synchronous RGB888
with a single PARTIAL buffer; `register_raw` follows the native default format.

## Register storage

```rust,no_run
use core::time::Duration;
use rs_lvgl::{ColorFormat, DisplayBuffers, DisplayBuilder, PixelBuffer, RenderMode};

# fn main() -> Result<(), rs_lvgl::DisplayConfigError> {
rs_lvgl::init();
let mut display = DisplayBuilder::new(480, 480)
    .color_format(ColorFormat::Rgb888)
    .render_mode(RenderMode::Direct)
    .invalidation_alignment(4, 1)
    .stride(1440)
    .buffers(DisplayBuffers::Double {
        front: PixelBuffer::Owned(vec![0; 1440 * 480].into_boxed_slice()),
        back: PixelBuffer::Owned(vec![0; 1440 * 480].into_boxed_slice()),
    })
    .build(|flush| {
        // Inspect area, actual stride, format and origin here. Reading native
        // bytes or passing them to a panel driver retains an unsafe boundary.
        let _ = (flush.area, flush.stride(), flush.origin(), flush.is_last());
    })?;
display.set_refresh_period(Duration::from_millis(33)).unwrap();
# Ok(())
# }
```

Owned buffers require `rs_lvgl/alloc` and use the application's Rust allocator.
`PixelBuffer::Static` accepts an initialized `&'static mut [u8]`, including storage
from an application-specific PSRAM allocator. Registration checks address alignment
against the native draw handler. It never adjusts a pointer into the allocation or
assumes that a byte allocation is suitably aligned. DMA suitability, cache maintenance
and access capabilities remain device-driver requirements.

Dimensions and stride fit the native draw-buffer header. DIRECT/FULL need a full
screen in each buffer. PARTIAL uses complete rows from the common capacity of its
buffers, up to the display height. Extra storage can remain unused. LVGL reshapes
PARTIAL buffers for each dirty region and can change its row stride: consult every
`FlushInfo`. DIRECT/FULL retain an explicit configured stride.

The runnable [memory-display example](../rs_lvgl/examples/byte_display.rs) exercises
padded RGB888 rows without a physical display:

```sh
cargo run -p rs_lvgl --example byte_display --features alloc
```

## Sizing a PARTIAL buffer for scrolling

Start with a row budget. For a full-width dirty area, the usable row count
is the buffer capacity in bytes divided by the aligned full-width stride,
rounded down. Multiply that stride by the desired row count with checked
arithmetic. Include the second buffer in the RAM budget if using two.
With a 128 × 128 viewport and no row padding, a full redraw costs the following.

| Rows per chunk | Pixels | RGB888 bytes | RGB565 bytes | Flushes |
| ---: | ---: | ---: | ---: | ---: |
| 4 | 512 | 1,536 | 1,024 | 32 |
| 16 | 2,048 | 6,144 | 4,096 | 8 |
| 32 | 4,096 | 12,288 | 8,192 | 4 |

LVGL can invalidate the entire scroll viewport even when only a few pixels
move. Small chunks repeat object traversal, clipping and drawing work.
For a scrolling UI, try 16 and 32 rows at the same color depth before
changing pixel formats. Check available RAM, actual flush areas and the
p95 time from input through refresh. Preserve partial edge rows and compare
reconstructed frames across capacities. RGB565 changes color precision.

For byte-oriented drivers, use `DisplayBuilder` with initialized storage and
consume `FlushInfo::rows()` under its safety contract. Increasing the const
capacity of `Display::register` also increases its temporary
`DisplayRefresh<N>` color array. Measure stack headroom on the actual UI task.
A larger buffer cannot by itself make LVGL redraw only the newly exposed strip.

For example, changing a 128-pixel-wide RGB888 buffer from 4 to 32 rows
adds 10,752 bytes per buffer before allocator overhead. Check the largest
contiguous allocation available after display registration and during a
list update. Include incoming descriptors, mounted children and native
objects in the same budget when they share an allocator. Keep the smaller
buffer if the measured input-to-refresh gain does not justify the loss of
heap or task stack headroom.

## Planning and staging panel transfers

The optional [transfer module](../rs_lvgl/src/display/transfer/mod.rs)
works without a heap or a hardware clock. Existing displays keep their
current behavior. Use only the pieces a driver needs.

1. Collect all changed columns in a `DirtySpans` per row band. Include
   both old and new bounds when something moves. Use half-open Rust
   ranges for columns and inclusive LVGL coordinates for `Area`.
2. Render with the original clip. Call `windows` on the outgoing area
   only when the band covers all its rows. Include antialiasing margins.
   Without an independent damage record, send the entire flush.
3. Copy active rows into driver storage before returning a synchronous
   callback. Use `copy_rgb565_swapped` only when the wire order differs.
   Pass exactly one row of pixels, excluding padding. Recompute the
   offset from the active origin and stride for each window.
4. Finish the last transfer before recording completion or tearing down.
   Retain the existing native wait contract for direct DMA from LVGL.

For example, the middle four columns below are unchanged over three
rows. A threshold of 12 pixels allows splitting. A threshold of 13
keeps the original window. Tune this threshold for the tradeoff between
command cost and pixels saved.

```rust
use rs_lvgl::{Area, transfer::{DirtySpans, WindowOrder}};

let mut band = DirtySpans::new();
band.add(0..8).unwrap();
band.add(12..14).unwrap();
let area = Area { x1: 0, y1: 10, x2: 13, y2: 12 };
let mut windows = band.windows(area, 12, WindowOrder::SmallerFirst).unwrap();
assert_eq!(windows.next(), Some(Area { x1: 12, ..area }));
assert_eq!(windows.next(), Some(Area { x2: 7, ..area }));
assert_eq!(windows.next(), None);
```

`Staging::new(driver, first, second)` owns one or two driver buffer
handles. With two, `send` prepares an idle slot while the previous
transfer runs. It waits before starting the next transaction. With
one, it waits before preparing the slot. Keep handles small and backing
addresses stable. Supply `None` to avoid the extra allocation. These
slots are independent of LVGL's own draw buffers.

Measure overlap with the same inputs, ordered windows and payloads.
Compare immediate `drain()` after each send against normal staging, then
compare one slot with two. Always drain the final window before stopping
the clock. With independent scratch storage, rendering the next strip
can overlap a transfer even with one slot. A second slot also allows
packing that strip before the previous transfer finishes. With only one
window, neither can hide the final wait behind another strip.

The [logical-clock test](../rs_lvgl/tests/transfer.rs) takes 37 ticks with
immediate retirement, 28 with one slot and 26 with two. These synthetic
durations illustrate the two boundaries. To measure a driver, record
preparation, submission and blocking time separately. Faster CPU work
can expose a longer wait. Compare total time through the last drain
before attributing a gain to a particular stage.

A `TransferDriver` consumes an idle handle and returns a pending token.
A failed submit must give the idle handle back. A failed wait returns
the token so the caller can retry `drain` without exposing busy storage.
After an error, stop submitting, drain or cancel safely, and invalidate
unsent content before resuming. The driver must handle abandoned tokens
safely even if the queue is dropped or forgotten. The library cannot
prove physical completion, cache coherency or DMA suitability. The
[native integration test](../rs_lvgl/tests/transfer.rs) demonstrates
the protocol with an in-memory panel.

For low-overhead sampling, use `FrameStats::default()` and call
`record(start_us, done_us, pixels, windows, budget_us)` once per step
with wrapping microsecond timestamps and a nonzero budget. Count
actual panel windows. Idle steps increment only the idle counter.
After at least two changed frames, divide the number of intervals by
elapsed seconds to estimate completed frames per second.
Work misses exclude pacing. Late intervals include pacing and idle gaps.
Reset between unrelated scenes. These timings do not measure scanout.

### Rotating RGB565 transfers

Use [`PanelTransform`](../rs_lvgl/src/display/transfer/rotation.rs) when
the driver needs software rotation. Give it the logical width and height
before rotation. If the controller already rotates the image, use
`Rotation::None` for packing. Apply any panel offsets in the driver.

Keep the raster clip fixed. Changing a clip to fit a smaller transfer
buffer can change antialiased edges. For example, a 320 × 16 strip fits
in two transfers of 12 and 4 logical rows with a 3,840-pixel slot.
Clockwise rotation turns these into 12 × 320 and 4 × 320 panel windows.
Each window is packed in panel row order, directly into the idle slot.

```rust
use rs_lvgl::{Area, DisplayConfigError, transfer::{
    PanelTransform, Rgb565Order, Rotation, Staging, TransferDriver,
}};

fn send_strip<D>(queue: &mut Staging<D>, bytes: &[u8]) -> Result<(), DisplayConfigError>
where
    D: TransferDriver<Error = DisplayConfigError>,
    D::Buffer: AsMut<[u16]>,
{
    let panel = PanelTransform::new(320, 240, Rotation::Clockwise)?;
    let source = Area { x1: 0, y1: 224, x2: 319, y2: 239 };
    for win in panel.rgb565_windows(bytes, source, 640, source, 3840)? {
        queue.send(win.panel_area(), |slot| {
            win.pack(slot.as_mut(), Rgb565Order::Swapped)
        })?;
    }
    Ok(())
}
```

The first byte must correspond to the source's top-left pixel. For a
PARTIAL flush use its active strip and actual byte stride. For a full
framebuffer use the full source area and the dirty rectangle as the crop.
With independent damage tracking, pass each `DirtySpans::windows` result
as a crop of that same source. Use an even stride and the smallest slot
capacity in pixels. Each slot must hold at least one cropped logical row.
Only copy initialized RGB565 data within the original borrow lifetime.

Use `Rgb565Order::Native` if the wire path already handles byte order.
Submit exactly `win.pixel_count()` words, even for the last, shorter
window. The driver can derive that length from the inclusive panel area.
Drain the queue on frame exit and before teardown, including after errors.
For touch, subtract panel offsets after calibration and call
`panel.logical_point(x, y)` to reverse the same rotation. Ignore `None`.
The [pixel tests](../rs_lvgl/tests/rotated_transfer.rs) exercise all four
directions with cropped, padded input and both byte orders.

## Retained scrolling

With `rs_lvgl_ui/components`, `RetainedScroll::register` returns a dedicated
synchronous PARTIAL display and a packed shadow. Budget an additional
`width * height * bytes_per_pixel` bytes plus one coverage byte per row and
control data. At 128 × 128, RGB888 needs 49,152 shadow bytes in addition to
the draw buffer. For an 8-pixel scroll, the adapter moves 46,080 bytes and
requests 1,024 pixels from LVGL.

```rust
// Within a function returning Result<_, UiError>, after registration.
// SAFETY: the original display is live, private and synchronous. No timers,
// nested rendering, teardown or screen replacement occur in this update.
// The full viewport translates vertically with no fixed decorations.
let damage = unsafe {
    surface.refresh(&display, || {
        ui.update(&app)?;
        Ok(Some((actual_scroll_y, content_revision)))
    })?
};
let frame = surface.pixels();
// Present frame now. Drop the borrow before rendering again.
```

Run **all** mutations for this frame inside the closure, including native
scrolling and message draining. Supply the actual clamped offset. Keep the
revision unchanged only if every overlapping pixel translates exactly.
Advance it on data, theme, font or geometry changes. Return `Ok(None)` when
an overlay, scrollbar, animation, header or uncertain content breaks the
guarantee. First frames, jumps of at least one screen, errors on the preceding
update and resuming after `None` require a full redraw. The adapter drives
only this display's refresh timer. It preserves queued native damage and
leaves global animation scheduling to the application.

A scrolling backend can shift its previous frame by `damage.shift_y` and
write `damage.rows` from the new frame. Present the entire shadow on a
backend without scroll support. After a transfer failure call
`surface.invalidate()` before the next refresh. Never overlap a borrowed
shadow with drawing or DMA. Delete the native display explicitly after
all work and UI teardown. This adapter does not measure panel throughput.

### Hardware vertical scrolling

For a controller with a full-height circular display RAM region, implement
`rs_lvgl_ui::ScrollPanel`. Configure the orientation, native color format
and row address mapping in the driver. `write_rows` receives a physical
start row and one or more complete, tightly packed rows. `set_start_row`
sets an absolute physical scanout origin. Each contiguous flush splits at a wrap. Padded buffers are sent one row at a time. The
origin changes only after the driver has accepted all writes. Both calls
must complete synchronously. Handle any tear synchronization in the driver.

```rust
use rs_lvgl::{ColorFormat, Display, DisplayConfigError, PixelBuffer};
use rs_lvgl_ui::{PanelScroll, ScrollPanel};

fn attach<P: ScrollPanel + 'static>(panel: P, buffer: PixelBuffer)
    -> Result<(Display, PanelScroll<P>), DisplayConfigError>
{
    PanelScroll::register(128, 128, ColorFormat::Rgb888, buffer, panel)
}
```

Use the same exclusive update and translation contract as `RetainedScroll`.
`PanelScroll::refresh` also presents the frame. `PanelError::Ui` reports
render failures and `PanelError::Transfer` returns the driver error. After a
partial failure the next frame rewrites all rows and resets the origin.
Use `invalidate()` after an external panel reset. Normal 8 px shifts on a
128 × 128 RGB888 panel write 3,072 bytes and move no overlapping shadow
data. This path uses the supplied partial draw buffer and a coverage byte
per row. It allocates no second frame. Extra queued damage that cannot be
sent as complete rows triggers one full repaint. The callback holds a weak
reference to the controller. Release the guard from `panel()` before rendering.
The driver must never unwind or call into LVGL during transfers.
See the [runnable example](../rs_lvgl_ui/examples/scroll_panel.rs).
Use the packed path if the controller cannot address physical rows independently
or the UI needs a fixed header. See the
[RAM controller test](../rs_lvgl_ui/tests/retained_scroll.rs) for wrapping
and fault recovery.

## Comparing native engines

Run `python3 scripts/check-lvgl-scroll.py --upstream ../lvgl --artifacts target/lvgl-ab`
from the workspace root with a trusted LVGL checkout, Python 3.10+ and a
host C11 compiler. Each engine builds in isolation. The probe alternates
process order and checks frame hashes before summarizing medians. It
measures a synchronous RGB888 RAM display. Layout stress moves all rows,
while the pool rotates ten labels over a 10,000-row extent. Neither test
measures physical panel speed or Rust ABI compatibility.

### RGB565 partial flush across LVGL versions

Run `python3 scripts/check-display-port.py --upstream ../lvgl` with a trusted
LVGL 10 checkout. The [host fixture](../scripts/fixtures/lvgl_display_port.c)
builds the vendored 9.6 and external 10 sources separately using their
software defaults with four-byte stride alignment. A 13 × 7 display uses
three padded rows of storage. Each color must reach all 91 pixels in three
flushes, with the last marker on the final row. On 10 the second repaint uses
a draw-buffer callback, maps a local read view and unmaps before signaling
completion. The third repaint uses the raw callback again.

This probes the C interface only. The Rust provider remains pinned to 9.6.
For a future port, keep command selection independent of native tasks.
The [upstream migration guide](https://lvgl.io/docs/open/changelog/migration-v10)
describes the removal of draw tasks and the opaque buffer interface.
Check buffer registration results, read the mapped stride and respect the
mapping lifetime. Drawing completion, LVGL flush completion and retirement
of a driver-owned DMA copy are separate events. On 10 call
`lv_display_wait_flush` outside both flush callbacks and interrupt context.
A synchronous RAM test cannot establish device completion or Rust ABI compatibility.

## Invalidation granularity

`DisplayBuilder::invalidation_alignment(columns, rows)` configures logical pixel
granularity, with `(1, 1)` as the default. The device selects the values; a panel
requiring four-column transfer windows can select `(4, 1)`. Both counts must be
nonzero. Zero returns `DisplayConfigError::InvalidInvalidationAlignment` before
native registration. Granularity does not set buffer address alignment, byte
stride, panel registers or content safe areas.

The native `LV_EVENT_INVALIDATE_AREA` hook expands real invalidations outward
on a zero-origin grid and clips at logical display edges. LVGL saves that area
before drawing, joining invalidations and retaining DIRECT synchronization damage.
For example, columns 9..9 on an 11-column display with granularity 4 become 8..10.
The clipped final group can contain fewer pixels than the configured granularity;
the driver must support that boundary or choose compatible display geometry.
FULL mode continues to render the entire display; native LVGL bypasses its
invalidation event in that mode.

PARTIAL buffers must hold at least `min(rows, display_height)` complete full-width
rows at the configured stride. Otherwise registration returns `BufferTooSmall`.
Each native chunk uses complete row groups, with a shorter final group allowed
at the clipped bottom edge. Pinned LVGL also uses INVALIDATE_AREA for synthetic
row-capacity probes during rendering. The event handler fits those probes downward
within available storage, using native RENDER_START/RENDER_READY to distinguish
them from real invalidations. It does not expand a probe beyond its capacity.
Non-power-of-two granularities and counts exceeding the display dimensions are
supported without overflowing coordinate arithmetic.

Alignment state and its event hook follow native display lifetime. Dropping a
handle preserves the setting; native deletion/deinit retires the hook and releases
state once. The setting is immutable after registration. Raw native calls must
preserve its invalidation/render event handling and dimensions; additional native
event handlers must not invalidate during render-start/render-ready processing or
change an already aligned region outside its grid/bounds. Quiesce and recreate
the registration when changing granularity.

An existing PARTIAL port can continue copying into an initialized full shadow and
expanding transfer damage there: the extra pixels come from persistent shadow
storage protected by its DMA lease. That integration does not require this new
setting or a migration to DIRECT. A future DIRECT integration must handle any
required expansion before native invalidation/drawing/synchronization, and transfer
only rendered dirty rows. Expanding a flush-only view does not establish those
bytes' rendering/completion guarantees.

## Pixel order and dirty regions

`ColorFormat::Rgb888` maps to LVGL's 24-bit B,G,R memory layout. Red is `00 00 FF`;
blue is `FF 00 00`. RGB565 uses native little-endian 16-bit storage on current
little-endian targets; RGB565_SWAPPED uses big-endian byte storage. These layouts
are independent of a panel's RGB/BGR register configuration.

`FlushInfo` describes the native pointer, initialized capacity, actual stride,
dirty area, buffer origin and final-chunk marker. PARTIAL data starts at the chunk
origin; DIRECT/FULL data starts at the full framebuffer origin. A dirty rectangle
at (20,30) in DIRECT therefore does not start at byte zero. `rows()` yields only
dirty pixels, excluding padding, but requires an unsafe call. No safe native slice
is provided by `Display::active_buffer`; it returns `BufferInfo` metadata.

Native byte views are valid only while the allocation remains registered and no
renderer, writer or teardown can run. They must not survive synchronous callback
return or async completion. Do not reenter LVGL while holding them. Pointers stored
outside the callback do not extend validity.

## Asynchronous backends and deletion

`build` automatically signals flush-ready after its synchronous callback returns.
`unsafe build_async(flush, wait)` installs the native wait hook. `flush` can start a
device transfer and return; `wait` must finish or cancel the prior transfer before
returning. LVGL then permits reuse. The wait must not depend on a task blocked by
the same UI thread. A timeout/error still has to quiesce hardware before return;
the library cannot infer whether DMA is done.

```text
render A -> submit A -> render B -> wait A -> submit B -> ...
                    A remains immutable until completion
```

`Display::flush_ready` remains unsafe because early completion permits native
reuse of a buffer still read by hardware. Interrupt/executor synchronization is
specific to the platform. All callbacks run on the serialized native UI context;
they and their destructors must not unwind, reenter LVGL or delete/reconfigure the
display. Raw native APIs must preserve registered state and buffer descriptors.
Changing builder-managed dimensions, rotation, format, user data, buffers or
callbacks requires quiescing and recreating the registration; mutating those
fields through raw APIs is outside this builder contract.

Dropping a Display handle preserves registration, buffers, backend captures,
aliases and implicitly created widgets. Native deletion/deinit releases backend
state and buffers once. Finish all render, GPU/DMA and flush work and retire
aliases/widgets/inputs before unsafe deletion. Runtime buffer replacement is not
part of the builder interface; quiesce and recreate when changing layouts.

## Partial updates and frame ownership

Each flush describes its own native layout. Buffer capacity is not the number of
pixel bytes to send: it can include padding, unused rows and pixels outside the
dirty rectangle. For RGB888, transfer only `area_width * 3` bytes per dirty row,
advancing by that flush's actual stride between source rows.

| Mode | Data pointer and origin | Stride | Completion protects |
| --- | --- | --- | --- |
| PARTIAL | chunk buffer; origin is the dirty chunk's top-left | recalculated by native LVGL for each chunk width | the submitted chunk until transfer completion |
| DIRECT | full framebuffer; origin is its display offset | configured full-row stride | the submitted dirty rows; the whole frame is complete only at the last region |
| FULL | full framebuffer; origin is its display offset | configured full-row stride | the submitted full frame |

For example, a display initially configured with 40 bytes per row can produce a
three-pixel-wide PARTIAL RGB888 flush with 9-byte rows, or 16-byte rows when the
native stride alignment is 8. Its pointer starts at that chunk, even if its screen
coordinates are `(1, 1)`. Copying into a full shadow uses the shadow's own stride:

```text
source row = flush.data + row * flush.stride
shadow row = shadow.data + (flush.area.y1 + row) * shadow.stride
             + flush.area.x1 * 3
copy flush.area.width * 3 bytes
```

This example assumes a zero-offset logical display; apply the same coordinate
transform used by the device when the display has a nonzero physical offset.
`unsafe FlushInfo::rows()` performs the native source-row addressing. Preserve
each reported dirty rectangle for the downstream plane. Native LVGL can already
join invalidations, so a backend cannot recover finer damage from the pixel data.
`is_last()` marks the final region of the native render batch, not completion of
panel DMA or optical presentation.

A PARTIAL-to-shadow integration can use synchronous `build`: copy every dirty row
into a device-owned shadow, then let the callback return and release the native
chunk. Once the batch is complete, lease that shadow to the display plane for all
its DMA blocks. Prevent further flushes into the leased shadow until the plane
releases it. This includes explicit `lv_refr_now` calls as well as timer-handler
rendering. Native chunk completion and the shadow's DMA lease are separate
lifetimes. The library does not manage the downstream shadow, screen generation,
damage queue, dropped-job recovery or its lease.

The asynchronous registration accepts ordinary blocking callbacks, not Rust
`async` closures or a Future. A wait callback must complete or cancel the pending
transfer independently of the blocked UI call. A DMA task that needs the same
cooperative executor to make progress cannot be waited on by spinning or blocking
inside that executor. Retain the existing device-owned shadow lease/guard, or use
a backend whose completion can progress independently. There is no safe generic
`FrameLease` or Future-to-LVGL adapter in this API.

Completion can also be signalled explicitly with `unsafe Display::flush_ready`
after the device has retired the current transfer. Dispatch completion onto the
serialized UI context unless the platform supplies a valid stronger contract.
After explicit ready, native LVGL skips the wait callback for that transfer. The
last submission can remain pending after a refresh call returns; neither a final
callback nor handle drop automatically waits for it. Quiesce it before deletion.
`active_buffer()` can already describe the next draw buffer after a swap; use the
pointer and metadata from the submitted `FlushInfo` for the in-flight transfer.

### DIRECT double-buffer synchronization

Native LVGL retains the preceding frame's dirty regions. Before rendering the next
frame, it waits for the previous transfer and copies the portions needed to make
the new draw buffer current, excluding areas that will be redrawn. This native
synchronization provides pixel preservation; it adds copying and waiting costs.
Two independent downstream shadow buffers do not receive this synchronization.

Within a DIRECT frame, LVGL flushes individual dirty regions using the same buffer
pointer and swaps buffers only after the last region. It can draw the next dirty
region before waiting for the preceding region's transfer. An intermediate flush
therefore protects its dirty rows, not every byte in the full framebuffer. DMA
must read those rows only. If a backend needs a complete-frame submission, it can
collect damage without starting DMA on intermediate callbacks and submit after
`is_last()`, preserving the native wait/completion contract for any actual transfer.
PARTIAL chunks must be copied before reuse when collecting a whole batch.

Do not hold a Rust `&[u8]` over native rendering or queue `&FlushInfo` for another
task. Raw metadata does not extend allocation validity or establish cross-core
ownership, cache coherency or synchronization. The backend owns those proofs.

## Images and native Canvas

`ImageSource::rgb888` accepts static packed B,G,R bytes;
`rgb888_with_stride` accepts padded rows. Data is exactly `stride * height` bytes.
The mounted tree retains each generated descriptor through native use.
`ImageResource::rgb888(width, height, stride, Rc<[u8]>)` accepts shared loaded data,
retaining its existing synchronous-software/no-image-cache and alignment rules.

With the native canvas capability, `rs_lvgl::CanvasBuffer::new` validates static or
owned RGB888/RGB565 data and `rs_lvgl::widgets::Canvas::attach_buffer` retains its
draw descriptor and pixels. Attachment requires synchronous software drawing and
disabled image caches; unsupported configurations return an error. Replacement
switches native descriptors before releasing the prior allocation. Native deletion
callbacks must not draw or reuse a Canvas being deleted. Editable swapped Canvas
is rejected because native set-pixel/fill operations lack parity. Display output
can still use RGB565_SWAPPED.

`rs_lvgl_ui::Canvas` continues to use ARGB8888 for declarative drawing and opacity.
RGB888 has no alpha channel; opaque buffers do not replace that contract.

## Periods and device policy

`Display::{set_refresh_period,refresh_period}` and concrete
`Pointer`/`Encoder`/`Keypad` `set_read_period`/`read_period` use nonzero whole
milliseconds within u32. Fractional milliseconds, zero, overflow and absent native
timers return errors; invalid input preserves the old period. The native provider's
small read-only timer shim supplies actual period readback.

The refresh period controls software scheduling, not physical panel scan-out.
LVGL already pauses refresh when no dirty work remains (unless performance
monitoring requires it). A resumed 1000 ms timer can delay the next paint; lowering
input/global-handler cadence to 1 Hz also delays wakeup. Device runtimes should
evaluate event-driven wake and actual content deadlines before adding a governor.
Automatic pacing, panel VRR and irregular-screen safe areas are not implemented.

For 480×480 RGB888, one full frame is 691,200 bytes. Four-line SDR QSPI at 40 MHz
has a 34.56 ms pixel-transfer floor; at 80 MHz it has a 17.28 ms floor. Commands,
synchronization and rendering add costs. Double buffering overlaps work without
raising bus capacity. Partial-update and full-screen workloads need separate budgets.

## Validation and compatibility

Run `python3 scripts/check-display-contracts.py --locked` for native layout/lifecycle
tests, a padded-stride configuration and external no_std API controls. Development
acceptance uses `--repeat-lifecycle 3` on unchanged inputs. Run the existing dual-heap
suite for retained display/Canvas/image resources. These checks do not certify a
physical panel, DMA engine, actual frame rate, scan-rate control or safe-area UX.

Initialize LVGL before display registration. Oversized image strides that
cannot fit the native header are rejected before mutation. Use a single
linked provider. The wrapper consumes its target bindings and layout metadata
directly. See the [migration guide](ui-api-migration.md) for dependency setup.

### Timer loop

`timer_handler()` runs ready native timers and returns milliseconds until the
next timer is due. `NO_TIMER_READY` means all native timers are paused. A platform
loop must also wake for input or work that readies a timer. The return value is a
software scheduling hint; it does not change the physical panel's scan rate.
`task_handler()` preserves the same behavior while discarding that hint.

`tick_inc` carries fractional milliseconds across calls and requires 32-bit atomic
load/store plus a single tick source. Do not feed a custom tick callback and
`tick_inc` as competing clocks. With `rust_timer`, `update_clock` wraps at the
native `u32` millisecond boundary and returns unit. Applications must track
absolute uptime themselves. See the [migration guide](ui-api-migration.md)
for compatibility details. Automatic pacing and safe-area layout remain research.
