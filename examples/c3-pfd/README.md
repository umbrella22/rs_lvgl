# C3 flight display comparison

This simulated primary flight display has two producers. The
[native Rust renderer](native/src/native.rs) runs independently of the
[TSX project](tsx/README.md). Both use the same LVGL drawing commands,
fonts, RGB565 pixels and 240 × 320 viewport. No sensor input is required.
The sources and independent Cargo locks live outside build directories.

See the [C3 results and remaining costs](PERFORMANCE.md).

## Shared display helpers

The current example uses [rs_lvgl transfer helpers](../../docs/display.md)
for the two-span damage bands, outgoing window order and packed RGB565
copy. The 500-pixel split threshold, 16-row bands, opaque zones and
antialiasing clips belong to this scene. The ESP-IDF driver continues
to own its DMA staging slots, fences and timers. Other drivers can use
the independent Rust staging protocol. The recorded device results
predate extraction of the shared helpers.

### Optional tiled transfer experiment

After the combined host setup below, run this from the example directory.
Use the same static TSX export and run one replay at a time.

```sh
mkdir -p board/out
export CARGO_TARGET_DIR="$PWD/native/target"
export LVGL_EXTRA_C_DIR="$PWD/board/raster"
cargo test --manifest-path native/Cargo.toml --release --locked --offline \
  --features tiled-transfer --lib -- --test-threads=1
(cd board && cargo run --release --locked --offline --features tiled-transfer) > tiled.log
```

Compare the ordered WIRE rectangles with the default host.log by mode,
scene and step. Sum width × height and count the windows separately.
Use only a matching build's log for device validation. The feature affects
outgoing copies after drawing. It leaves the display driver, rendering
clips and forced refreshes unchanged. See the [cost model](PERFORMANCE.md#tiled-transfer-experiment).

## Host checks

Run these commands here with the repository's native C and bindgen
prerequisites. The first command runs the native-only offscreen check.

```sh
cargo run --manifest-path native/Cargo.toml --release --locked
```

For the combined check use sibling EmbedTypescript and EmbedScope
checkouts. Build the EmbedTS compiler as described in the TSX guide.
Export once to a fresh board/app. The verification script uses cached
dependencies, so populate the cache first if needed.

```sh
bash tsx/export.sh
cargo fetch --manifest-path board/Cargo.toml --locked
bash verify.sh > host.log
```

The native check compares command lists and incremental frames against
full redraws. Set PFD_REFERENCE to an existing directory of ref-K-I
images to also compare against an earlier run on the same host.
The combined check compiles the [strip backend](board/raster/strip.c)
with the same provider via LVGL_EXTRA_C_DIR. It writes raw host-endian
reference images in board/out and compares TSX and all native variants
pixel for pixel. Run checks
serially. STEP rows contain build and refresh times in nanoseconds and
ordered flush rectangles for the three historical native reference modes.
WIRE records the actual seven board modes and transfer order. The two
time fields are producer and total microseconds. BACKEND reports direct
commands, cached digit labels, rejected direct commands (must be zero),
cached Montserrat 16 captions, local line calls, coverage hits and
coverage misses per batch. Each TSX pass must also emit
the same ordered commands as its native counterpart.
VISITS counts the commands inspected by the native reference draw
callback during that refresh. HOST rows use microseconds. Run the
index and damage unit tests with
`cargo test --manifest-path native/Cargo.toml --locked --release --lib -- --test-threads=1`.

Run the row conversion, line and ground coverage tests from here with
`LVGL_EXTRA_C_DIR="$PWD/board/raster" cargo test --manifest-path board/Cargo.toml --locked --release --lib -- --test-threads=1`.

## C3 build

The [panel driver](board/main/panel.c) targets the LCKFB ESP32-C3 with
an ST7789 on SPI2 at 20 MHz. The board uses a single
480-byte row to keep an idle LVGL display alive for layer and font
state. An unexpected screen refresh on the device fails the test. The
actual renderer uses one 7,680-byte scratch strip on the UI task stack
and two statically reserved 7,680-byte DMA staging buffers. Single-slot
controls use only the first buffer. The host reference display
retains a 16-row buffer for matching antialiasing boundaries.

Activate ESP-IDF 6.1.1 with the RISC-V GCC tools. Install the Rust
riscv32imc-unknown-none-elf target and use a local board/target
directory for Cargo. After export,
build from board with the following commands.

```sh
export LVGL_EXTRA_C_DIR="$PWD/raster"
export CC_riscv32imc_unknown_none_elf=riscv32-esp-elf-gcc
export AR_riscv32imc_unknown_none_elf=riscv32-esp-elf-ar
export LVGL_SYSROOT="$(riscv32-esp-elf-gcc -print-sysroot)"
cargo build --release --locked --offline --lib --features tsx --target riscv32imc-unknown-none-elf
idf.py -B idf -DIDF_TARGET=esp32c3 build
```

These commands only build. Check the device's existing app partition
and preserve its bootloader, partition table and data when deploying.

## Reading a run

Each boot runs seven profiled passes (0–6), then repeats them in
forward and reverse order with lighter instrumentation. Each pass has six 48-step batches in order
(cruise, aerobatics, warning, wireframe, hold and forced full cruise).
Step zero is full and hold changes only at steps 12, 24 and 36. The
[planner](native/src/damage.rs) uses the original P3 clip for slants.
All modes retain the original raster clip and use overlapped DMA,
aligned packed byte swaps and numeric A8 masks
for Montserrat 10 and 18. The Montserrat 16 caption atlas, early line
rejection and bounded square fills are enabled throughout. Mode numbers
are local to this experiment.

| Mode | Producer | Change relative to the named control |
| --- | --- | --- |
| 0 | Rust | Small window first, cached short lines, one staging slot |
| 1 | Rust | Mode 0 with alternating staging slots |
| 2 | Rust | Mode 1 with a specialized ground mask |
| 3 | TSX | Retained panels and rates, single slot, uncached short lines |
| 4 | TSX | Mode 3 with the same short-line cache as mode 0 |
| 5 | TSX | Mode 4 with alternating staging slots |
| 6 | TSX | Mode 5 with the ground mask, same backend as mode 2 |

All modes send identical ordered windows. Modes 3–6 submit identical
TSX commands. The planner tracks two horizontal spans per 16-row band
before widening the raster clip. It omits an interior gap only when
doing so saves at least 500 pixels. Multi-band tape transfers stay whole.
With one staging slot the driver waits for the previous DMA transfer
before conversion. With two slots, conversion and any payload CRC can
overlap that transfer. Both wait before issuing the next panel command.
There is at most one transfer in flight.
No previous full image is stored on the C3.

The [scratch renderer](board/strips.rs) runs only with six opaque zones,
a single owner and no pending LVGL draw tasks. The display remains alive.
Each strip uses a padded stride and the original antialiasing clip.
Only the DMA staging copy can outlive a strip. The final transfer drains
before timing ends, boot polling or teardown. The bus column counts
blocking submission and wait time, excluding overlapped rendering.

The [C experiment](board/raster/strip.c) depends on the LVGL 9.6.1
private task layout and one synchronous software draw unit. No pointers
to local descriptors escape the direct calls.
The local line path uses LVGL's half-plane masks for opaque one-pixel
strokes. It keeps the original AA clip. The 64-entry cache holds up to
84 coverage bytes per entry plus a 12-byte key with delta and relative
clip. Coverage is blended onto the current background using the current
color. The cache resets after each benchmark batch. All images include
the static cache, including when running a control. Timing slot 1
measures local lines. For the oversized ground triangle, modes 2 and 6 use
one LVGL antialiased edge mask only when both side edges clear the
entire clip with a conservative margin. Horizontal horizons and
ineligible edges keep the previous path. Compare slots 3 and 7 together
for the specialized and remaining software triangles.

The A8 digit banks handle one to four digits in Montserrat 10 and 18.
The Montserrat 16 atlas also covers signs, decimal points, G and degrees.
Only the built-in fonts and fixed caption alphabet are eligible.
Each glyph keeps separate advances for each following character.
Resolve the complete caption before blending it. Any unsupported
label follows the normal LVGL path.
After profiled mode 0 a bus control repeats the final full-width bottom
strip 20 times at the same coordinates without drawing or CRC. After
both light passes through the matrix the first live TSX frame drains
and the board prints PFD_DONE TSX_LIVE. The demo continues with mode 6.

Capture the entire 115200 baud UART run and analyze from board with
`python3 analyze.py UART_LOG ../host.log`. The analyzer requires all
CRC-protected records. Profiled batches carry ordered payload CRCs
for comparison with host pixels and emit EmbedScope Metrics as hex
after SCOPE. See samples.csv and summary.csv in out. The light batches
disable pixel CRC, primitive timers and phase stamps. They retain
frame timing through drain, transfer counts, cache bookkeeping and
RTOS pacing. Compare their pixel counts and window counts to the same
host reference. See light.csv and cadence.csv. The board transmits
three copies of each batch after measurement.

The [TSX adapter](board/ts.rs) timestamps each submitted panel background.
Setup ends at the first emitted background or at frame completion if
the list is empty. A zone lasts until the next emitted background or
the end of command production. Missing zones have zero duration.
The last phase slot counts submitted commands before host reuse.
The analyzer checks phase totals against build time and compares all
six update counts and the command count to host SUBMIT records.
Planning includes restoring any retained commands. See the
[negotiation and retention rules](tsx/README.md).

Both summaries exclude step zero. Profiled work includes command generation, damage
planning, screen or scratch rendering and flush including byte conversion,
CRC and SPI drain. Completion rate uses adjacent completion timestamps
within each scene, including pacing and excluding reporting. A 33,333 µs
work budget is the 30 Hz target. An unchanged step can complete without
sending any pixels. Hold has only three changed steps per batch.
Use changed_us for those steps, never loop_hz as the hold refresh rate.
Primitive and software-kernel times are inclusive,
overlap and include instrumentation overhead. Do not sum them. A payload
CRC validates submitted bytes, not panel scanout or optical quality.

## Offline traffic estimate

Run `python3 traffic.py ../host.log --penalty 350` from board after
verification. [The model](board/traffic.py) compares consecutive full
mode 5 reference images. It excludes the first step and empty transfers.
It reports actual changed pixels, scheduled pixels and windows, a single
tight crop per window, then the cheaper of horizontal and vertical
slices within each window. The objective is pixels plus a fixed penalty
per window. At 20 MHz RGB565, 350 pixel times correspond to 280 µs.
This is a sensitivity parameter. The model does not simulate DMA overlap,
compute cost, panel timing or the memory needed to retain frames.

## Enter the ROM downloader from a running demo

This development firmware listens on the C3's local UART0 at 115200 baud.
Close any serial monitor first. In the ESP-IDF Python environment with
pyserial and esptool 5, run from this example directory, with PORT set
to the specific board's serial device.

```sh
python3 board/enter_boot.py "$PORT" --check
python3 board/enter_boot.py "$PORT"
esptool --chip esp32c3 -p "$PORT" --before no-reset --after no-reset --no-stub flash-id
```

The first command checks the listener without confirming a restart.
The second confirms a fresh ticket and asks the application to restart.
The third probes ROM without requesting a hardware reset and leaves it
in download mode. Only a successful ROM probe confirms entry. If the
confirmation times out, check ROM before deciding whether to retry.

To leave ROM without flashing, run the following command with the same
port. It releases the BOOT strap before pulsing EN and checks for
PFD_START. The normal benchmark runs before TSX resumes.

```sh
python3 board/enter_boot.py "$PORT" --run
```

None of these commands writes flash. On the tested LCKFB board with
a USB-UART bridge, deasserting DTR and RTS in sequence at port open
could reset the MCU. The handshake keeps pyserial's default line states.
Only the initial query may retry. Confirmation is sent once. During
acceptance, using esptool 5.7.0 with `--after hard-reset` alone left the
device in ROM. The explicit reset sequence above restored the application.

The [listener](board/main/download.c) checks the RX FIFO after the
last panel transfer drains. It accepts only a complete LF-ended
request followed by a matching confirmation within three seconds.
The handshake rejects stray input. Anyone with console access can request
a restart. Keep this feature confined to a trusted development console.
The request sets a volatile ESP32-C3 boot selection bit. No persistent
setting, custom bootloader or eFuse change is involved. If the application
is halted, the port is unavailable or ROM cannot be reached, use physical
BOOT and RESET. A ROM downloader cannot run the application's commands.

For host checks, run `python3 -B -m unittest discover -s tests` from
board and compile `tests/boot_command.c` with a C11 compiler and
assertions enabled. The serial command tests do not access any hardware.
