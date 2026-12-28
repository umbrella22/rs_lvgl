# Changelog

## 0.19.1 — 2026-12-28

- Collect initial positions for large sibling reorders with indexed LVGL
  reads and a sorted lookup table. Reuse the existing move planner's
  scratch space. Stable lists skip the table, and unmanaged siblings
  fall back to individual lookups. Native moves still use live positions.
- Convert only dirty RGB888 rows to RGBA in the browser Studio example.
  The public display callback contract and vendored LVGL are unchanged.
- All four crates remain compatible with a single 0.19.x native provider.

## 0.19.0 — 2026-12-27

- Raise the minimum Rust version to 1.101 across all four crates. Install
  the matching Rust targets before rebuilding firmware. The public widget
  API and vendored LVGL 9.6.1 remain unchanged.
- Update all four crates together. Use a single `rs_lvgl_sys` 0.19.x
  provider when linking native adapters. See the [migration guide](https://github.com/umbrella22/rs_lvgl/blob/v0.19.0/docs/ui-api-migration.md#from-018).
- Replace the unmaintained `paste` macro dependency with `pastey`.
- Use checked pointer casts for aligned RGB565 transfers. Unaligned rows
  retain the byte-wise path. Check image stride and allocation alignment
  with the standard library.

## 0.18.0 — 2026-12-24

- Upgrade all four crates together. Native adapters must use one
  `rs_lvgl_sys` 0.18.x provider. See the [migration guide](https://github.com/umbrella22/rs_lvgl/blob/v0.18.0/docs/ui-api-migration.md).

- Add opt-in [RGB565 panel transforms](https://github.com/umbrella22/rs_lvgl/blob/v0.18.0/docs/display.md#rotating-rgb565-transfers)
  to `rs_lvgl::transfer`. Split cropped rows by slot capacity, pack rotated
  pixels with optional byte swapping, and map touch coordinates back to the
  logical display. Existing drivers need no changes.
- Move the ESP32-C3 flight display, native reference and sensor host to
  [EmbedTypescript](https://github.com/umbrella22/EmbedTypescript/tree/main/examples/c3-pfd).
  Re-export the TSX app there using the matching source compiler and SDK.
- Add a host-only RGB565 partial flush probe for LVGL 9.6 and a separate
  upstream LVGL 10 checkout. The Rust provider remains on LVGL 9.6.1.

## 0.17.0 — 2026-12-23

See the [migration guide](https://github.com/umbrella22/rs_lvgl/blob/v0.17.0/docs/ui-api-migration.md) for the cumulative changes since 0.13.0.

### Breaking changes

- Require Rust 1.88. Make the primary display, LVGL and UI errors
  non-exhaustive and implement `core::error::Error` on stable Rust.
  Remove the UI `nightly` feature.
- Return `Generation` from codegen. Keep parsing types internal and compare
  the default and core widget inventories in CI.
- Require startup before tick updates and native group or style construction.
  Reset fractional ticks at lifecycle boundaries and reject recursive dispatch.
- Change the private label payload used by virtual text rows. Use the list
  constructors instead of constructing `WidgetKind::SharedLabel` directly.

### Added

- Add an opt-in `tiled-transfer` experiment to the C3 PFD example.
  It sends fewer pixels but completed fewer frames per second in the
  [C3 comparison](https://github.com/umbrella22/rs_lvgl/blob/v0.17.0/examples/c3-pfd/PERFORMANCE.md#tiled-transfer-experiment).
  The default transfer policy stays unchanged.
- Plan up to two outgoing windows per band, copy byte-swapped RGB565
  rows, stage one or two driver buffers and track frame completion with
  the opt-in [transfer helpers](https://github.com/umbrella22/rs_lvgl/blob/v0.17.0/docs/display.md#planning-and-staging-panel-transfers).
- Claim the UI loop with `Lvgl::init` or `Lvgl::attach`. Only an owning
  controller exposes unsafe shutdown.
- Mix typed and erased children with `views!`.
- Index variable-height rows with `RowHeights`, limit buffered windows with
  `max_rows` and store short cached lines inline.

### Fixed

- Reuse mounted storage when sibling keys are permuted. This removes the
  second full child-vector allocation that could exhaust contiguous heap
  during repeated reversals. Report failed mounted child reservations as
  `UiError::Allocation`. Other allocations can still fail independently.
- Reuse cached text slots across viewport size and row height changes,
  creating or deleting only the difference in the buffered row count.

## 0.13.0 — 2026-12-22

Upgrade all four crates together. This release combines the 0.10–0.13 changes.

### Breaking changes

- Stop exporting libc string functions from `rs_lvgl_sys`. This resolves
  duplicate definitions with ESP-IDF's optimized string routines. Freestanding
  applications must supply any C runtime functions their builds reference.
- Require explicit LVGL startup. Remove constructor initialization, obsolete
  feature switches and implicit global allocator installation. Return unit
  from `timer::update_clock`.
- Select vendored widgets and fonts through additive presets. Generate wrappers
  from linked target metadata only and report unsupported native signatures.
- Require owned callback captures, persistent static arguments and explicit
  unsafe access to unaudited retained pointers. Object listeners receive the
  event alone. Synthetic events and animation startup return checked results.
- Use cloneable UI styles with copy-on-write extended properties. Allocate
  handlers only on demand. Remove `Handlers` and `Panel::action`.

See the [migration guide](docs/ui-api-migration.md) for changes since 0.9.0.

### Changed

- Stop enabling bindgen's unused prettyplease formatter to avoid mismatched
  syn versions when updating an application lockfile.
- Stream partial draw buffers to synchronous scrolling panels without a
  full shadow. Repaint after incomplete row coverage or transfer errors.
- Store compact virtual text windows and update changed slots directly.
  Single value, text and scroll callbacks no longer need a full handler set
  during view construction.
- Allow 0 to 16 decoded masks in the built-in Montserrat 14 cache.
- Update only changed local style properties on independent selectors.
  Preserve full replacement for transitions and coupled widget styles.
- Add `PanelScroll` for synchronous hardware vertical scrolling, with
  physical row writes and full resynchronization after transfer errors.
- Load trusted binary fonts through `FontResource::from_binfont_file`
  using eager or on-demand glyph reads on ordinary LVGL file drivers.
- Allow `virtual_text_list` to reuse formatted lines across overlapping
  windows with `TextListCache` and `view_cached`. The application controls
  the content revision. The ordinary builder still visits every buffered row.
- Add `virtual_text_list` with recycled labels for read-only rows and an
  optional `FontResource::cached_montserrat_14` for synchronous drawing.
  Add `RetainedScroll` for dedicated full-screen vertical scrolling with a
  packed shadow and explicit full-frame fallback.
- Add `virtual_list` under `components` for fixed-height rows with a controlled
  scroll offset, configurable overscan and checked window and jump queries.
  Position keyed rows directly and keep a single native extent marker.
  Internal clipping containers do not compete with row widgets for focus.
- Share an immutable native style across plain labels without part or state
  selectors. Native integrations should read effective style values for
  these defaults, since they no longer occupy per-object local properties.

### Fixed

- Pair ThorVG compression buffers with the LVGL allocator on growth and
  destruction. This also fixes compilation with Emscripten 7.
- Restore visibility and interaction when removing explicit hidden or
  disabled style overrides from a retained widget.
- Preserve native child order when keyed siblings move across retained items
  in both directions. Check stable sibling order by index and skip move
  planning when inserts or removals already leave children in order.

## 0.9.0 — 2026-12-21

### Security

- Update the vendored provider to LVGL 9.6.1, including upstream fixes for
  GIF decoding (GHSA-727h-pcmp-4wh2), cached memory-mapped reads
  (GHSA-j4m6-rm4m-6j95), indexed binary image decoding
  (GHSA-7v3h-5xf7-w737) and binary font loading (GHSA-ppfh-jjp4-qwpr).

### Fixed

- Resolve the current Lottie playback animation through the LVGL API when
  loading a checked source. Reject an absent or deleted animation safely.

### Changed

- Update the native build and wrapper generation toolchain to bindgen 0.73,
  syn 3 and ctor 1, along with compatible dependency updates. Preserve
  automatic and explicit initialization and no_std support.
- Commit workspace and registry example Cargo lockfiles for reproducible CI
  builds. Refresh the EmbedScope example to the released rs_lvgl 0.8.1.

### Compatibility

- The upstream font text descriptor `lv_font_fmt_txt_dsc_t` gains
  `glyph_bitmap_len`. Raw Rust struct literals must initialize the field
  (`0` retains the historical behavior for static C font arrays).
  Compile custom fonts and native code against the updated headers.
- Direct users of `rs_lvgl_codegen::LvType::from` must pass a `syn::Type`
  from syn 3. Update any direct syn dependency used at that boundary.
- Align all four rs_lvgl crate dependencies to 0.9.0. The ordinary widget
  wrappers and display/UI contracts retain their existing API. See the
  [migration guide](docs/ui-api-migration.md).

## 0.8.1 — 2026-11-19

### Changed

- Pair the opt-in EmbedScope example with the released EmbedScope 0.6.0 SDK and
  Inspector. The example supplies a semantic tree, a controlled brightness
  slider, and preview evidence from completed frames.
- Verify the standalone registry consumer and the feature-off executable in CI.
  The example defaults to diagnostics off.
- Add an ESP32-S31 acceptance runbook for Dango OS, including capture lifetime,
  USB reconnect and restoration of the original firmware.

## 0.8.0 — 2026-11-12

### Added

- Add opt-in RGB888/RGB565/swapped byte-buffer display registration, independent
  render mode/buffer count, validated native alignment/stride/capacity, flush
  metadata and an explicit unsafe asynchronous backend/wait contract.
- Add device-selected invalidation column/row granularity before native drawing
  and DIRECT buffer synchronization, including clipped edge groups and checked
  PARTIAL row capacity.
- Add runtime display and concrete input period settings with native readback,
  static/shared RGB888 image sources and retained native RGB888/RGB565 Canvas
  buffers. Existing declarative Canvas remains ARGB8888.
- Add a memory-display example, native/compile-fail contract checks, padded-stride
  fixtures and display/image/Canvas workloads in the dual-heap acceptance suite.
- Add `timer_handler()`, which runs LVGL's ready timers like `task_handler()` and
  returns the milliseconds until the next one is due, with `NO_TIMER_READY` for
  the case where every timer is paused.

### Fixed

- Keep the `rust_timer` clock advancing past about 49.7 days of uptime.
  `timer::update_clock` now wraps elapsed milliseconds with LVGL's `u32` tick
  instead of returning an error once they exceed `u32::MAX`, which stopped the
  native tick.
- Carry the sub-millisecond part of each `tick_inc` period into the next call.
  It was dropped, so loops reporting measured elapsed time ran the LVGL clock
  slow, and periods below one millisecond never advanced it.
- Allocate `DrawBuffer` directly in its heap block. Unoptimized builds first
  built the whole buffer on the caller's stack, which overflowed small stacks
  during `Display::register` and `register_raw`.

### Compatibility

- `tick_inc` now requires 32-bit atomic load and store on the target, and
  expects a single tick source because the carried remainder is not updated
  with a compare-and-swap.
- `timer::update_clock` keeps its `Result<(), TryFromIntError>` signature but no
  longer returns an error. Callers that used the error to detect uptime beyond
  `u32::MAX` milliseconds must track that themselves.
- `ImageSource` gains a `Rgb888` variant; external exhaustive matches must cover it
  when upgrading to 0.8.0. Static-image layouts with unrepresentable native
  stride are rejected before mutation. Existing display registration, native
  defaults and handle-drop/native-delete behavior are preserved.
- Automatic pacing, panel VRR and display safe-area layout remain research only.

## 0.7.0 — 2026-11-07

### Breaking changes

- Replace chart construction with `chart(ChartSpec)` and stable `ChartSeries`
  descriptors for axes, presentations, cursors and owned samples/history. Remove
  the old constructor signature and series field layout without adapters.
- Replace custom widgets with associated `Props`, pure validation and distinct
  `apply_props`/`tick` hooks; use `custom(widget, props)`. Retain widget/Props backing
  through native deletion, including partial failure.
- Add an opaque optional input-settings field to the Textarea descriptor variant.
  Manual enum consumers must migrate; builders configure the payload.

### Added

- Add independent Flex wrapping/reversal, controlled two-ended sliders and typed
  range bindings/events. Add textarea input filters, optional character limits,
  scalar cursor positions and pointer-placement controls while preserving complete
  authoritative model assignment.
- Add bounded immutable chart snapshots with overlap-verified appends and full
  recovery after discontinuity/remount, five chart forms and independent axes.
- Add native Control depth and Chart depth Studio pages, a property-driven custom
  gauge, external API controls and unpacked-package native consumer validation.
- Add representative host workload/history experiments and complete routine CI
  correctness modes with corruption, clock and allocation controls.

### Changed

- Store optional textarea editing settings only in the Textarea payload. Comparable
  host fixtures recover eight bytes per View descriptor without extra allocations.
  This is a storage measurement, not a device frame-rate claim. Default features
  and native provider inputs remain unchanged. All four crates advance to 0.7.0;
  see the [migration guide](docs/ui-api-migration.md).

## 0.6.0 — 2026-11-06

### Breaking changes

- Unify declarative constructor, typed marker, scroll/overflow/placement, animation
  and style names. Remove replaced paths without aliases. Ordinary plain views
  no longer repeat their automatic base style; `Style::plain()` retains explicit
  base-patch behavior. See the [migration guide](docs/ui-api-migration.md).
- Require `Scale` and `Angle` for transform/image scale and rotation, with checked
  native ranges and explicit rounding; add typed rotation/scale animation endpoints.
- Replace coupled flex alignment with independent `justify_content`, `align_items`
  and `align_content`. Preserve floating layout and parent-scroll exclusion.
- Expose native selectors as `NativePart`/`native_part_style`; add capability-checked
  thumb/progress styles for their supported widgets and label text overflow.


### Fixed

- Preserve native circular slider/switch thumbs in the API clarity examples.
  Scale the transform sample equally on both axes around its center and reserve
  its rotated drawing bounds. Reserve full slider endpoint clearance and fit
  the standalone skill controls within a 320 × 240 display. Native contour
  comparisons cover both themes,
  control sizes, values and states, with deliberate distortion controls.

## 0.5.0 — 2026-11-06

### Added

- Add lazy `child_if`, semantic bool/optional-index/cell/date callbacks and
  ListItem leading/content slots, Panel header actions, and Panel/Dialog body
  replacement/append composition.
- Add optional `typed::...` constructors with compile-time widget capabilities,
  explicit `.into_view()` boundaries, and `binding(current, action_mapper)` for
  numeric, toggle and text controls. Existing erased constructors remain.
- Add external no_std API controls, native rejected-input correction coverage,
  conditional/slot lifecycle workloads and comparable form-construction costs.
  Update examples, composition guidance and source-aware skills together.

### Fixed

- Derive handwritten Flex/Grid API availability from the effective linked target
  configuration, including headers that disable either or both layouts.
- Decode legacy packed table cells with unsigned axes, preserving valid rows
  above 32767 while retaining reserved-axis absence sentinels.
- Reserve native knob and focus-outline drawing space in nested form examples
  and the settings footer; check complete native ink at slider endpoints.


## 0.4.0 — 2026-11-05

### Breaking changes

- Rename `rs_lvgl_ui::App::Msg` to `App::Action`, without a compatibility member.
  Implement applications with `type Action = ComponentAction`, use
  `Self::Action` in projections and `App<Action = ComponentAction>` in bounds.
  Examples use component-specific action types and `action` parameters. See
  [application action types](docs/ui-styles.md#application-action-type).
- Rename `rs_lvgl_ui::Style` builders `bg`, `bg_opacity`, `fg`, `pad`,
  `pad_left/right/top/bottom` and `flex_grow` to `background`,
  `background_opacity`, `text_color`, `padding`, `padding_left/right/top/bottom`
  and `grow`, without compatibility aliases. Conflicting getters use
  `background_value`, `background_opacity_value`, `text_color_value`,
  `padding_left/right/top/bottom_value` and `grow_value`. See
  [style contracts](docs/ui-styles.md).

### Added

- Add flat layout/appearance modifiers to views, `px`/`percent`/`content` size
  helpers and `style()` for reusable unset patches. Constructors own style
  initialization; modifiers preserve explicit-field precedence, inheritance
  and existing part/state behavior without adding descriptor storage.
- Add an independent, default-disabled EmbedScope example using the published
  0.1.0 SDK and rs_lvgl 0.3.1. It exposes real native tree, display capture,
  pointer input, logs and metrics over loopback TCP, with process
  acceptance coverage and documented debug/release feature selection.

## 0.3.1 — 2026-11-02

### Changed

- Organize `rs_lvgl_ui` descriptors, constructors, themes, runtime, reconciliation,
  events and native widget adapters into functional modules. Share internal
  message adapters, validation, checked-state writes and event suppression while
  preserving the public API, feature gates and native behavior. Add a source map
  for library maintenance.

## 0.3.0 — 2026-11-01

### Breaking changes

- Make `NativeObject` an unsafe trait. External implementations must guarantee
  valid native object lifetimes and UI-thread access; migrate through a reviewed
  `unsafe impl`. Expand `Widget::from_raw` safety requirements. This does not add
  automatic object/display deletion or certify every existing FFI wrapper.

### Added

- Add explicit bounded queue outcomes, rejection/eviction policies, caller-defined
  tail merging and native-handler outcome observers without changing `Ui::post`.
- Add optional `diagnostics` path metadata and opt-in `strict-properties` checking
  for wrong-kind modifiers, preserving metadata through message mapping.
- Retain loaded RGB565 images and native font resources across mount, replacement,
  failure cleanup and unmount. Admission checks the effective synchronous software
  renderer configuration with image/header caches disabled. Font import remains
  an unsafe transfer requiring a matching destructor and stable backing data.
- Add defaulted `App::update_with_render` feedback, borrowed static label/button
  constructors and a stable-child-order reconciliation path. Add an isolated
  update-cost harness for cumulative Rust allocations, peak bytes and label setters.

### Documentation

- Document [runtime/resource contracts and migration](docs/ui-runtime.md),
  configuration limits and the validation/measurement entrypoints.
- Move the bilingual website, browser studio and playground to the independent
  [rs_lvgl_website](https://github.com/umbrella22/rs_lvgl_website) repository.
  Publish through its own GitHub Pages workflow at
  [the new documentation address](https://umbrella22.github.io/rs_lvgl_website/),
  with a pinned library source revision for native and WebAssembly builds.
  Update README, testing, studio and future release links.

### Fixed

- Detect failed native image source installation before releasing the previous
  descriptor/data. Decoder rejection now returns `InvalidProperty` and cleans the
  failed subtree; native string-allocation failure preserves prior data until
  cleanup. Loaded RGB565 images reject configurations that disable RGB565 drawing.

## 0.2.0 — 2026-10-27

### Breaking changes

- Replace associated `Node::...` UI constructors with ordinary functions exported
  from the crate root and `prelude`. `row(children)`, `column(children)` and
  `grid(columns, rows, children)` accept child collections directly. Existing
  view modifiers and incremental `.child`/`.children` composition remain available.
- Export `View<M>` as the descriptor alias used by `App` and composite components.
  Migrate `Node::button("Save")` to `button("Save")`, and import
  `rs_lvgl_ui::prelude::*` for the common functions and types.

### Documentation

- Publish bilingual Rspress guides on GitHub Pages, with crates.io installation,
  embedded device integration, feature selection and application lifecycle guides.
  Add documentation, quickstart, component preview and playground links to both
  READMEs.
- Add a WebAssembly component preview built from the desktop studio's Rust/LVGL
  views, with nine categories, pointer and keyboard input, media and animation.
- Add an editable code/preview playground that runs supported Rust UI code on
  static hosting through a precompiled interpreter and real LVGL. Include stateful
  controls, source diagnostics, execution limits and last-successful previews.
- Provide optional local Rust compilation for complete applications. Document
  the browser syntax boundary and keep compiler settings in the full playground.
- Pair shared Rust examples with native renders, and explain state, message flow,
  native builds and capabilities using interactive diagrams that follow the site
  theme. Add responsive navigation, resizable playground panes and source copying.
- Validate translated pages, static links, deployment subpaths and generated
  example/runtime identities in CI before deploying GitHub Pages.

## 0.1.0

- Rust bindings for LVGL 9.6, with raw, widget, code-generation and declarative UI crates.
- Typed components, message-driven state, themes, keyed reconciliation, input and animation.
- Optional Canvas, QR/barcodes, GIF, Lottie, Pinyin input and CJK fonts.
- Component studio and focused declarative examples using the native SDL2 simulator.
- Application-supplied LVGL configuration, custom C sources and fonts.
- Native integration, resource lifecycle and Rust/LVGL heap checks.
- English and Chinese entry documentation, plus installable AI coding skills.
- Tagged crates.io releases for all four crates, with packaged and registry consumer checks.
