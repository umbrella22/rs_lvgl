# rs_lvgl_ui

For the 0.17.0 API, see the
[migration guide](../docs/ui-api-migration.md) for changes since 0.13.0.
Initialize LVGL with `rs_lvgl::init()` on the UI thread before creating a display.

The [browser studio](https://umbrella22.github.io/rs_lvgl_website/en/studio.html) is built from a separately pinned website checkout. The native Studio in this source has eleven pages; deployment of its new depth pages to the website is separate. See the [site build instructions](https://github.com/umbrella22/rs_lvgl_website).


A declarative Rust UI layer for LVGL 9.6. The UI provides lazy composition,
semantic events, typed construction and explicit form bindings. See the
[composition guide](../docs/ui-composition.md) for conversion boundaries,
controlled-input behavior and runnable examples.

The
[repository README](https://github.com/umbrella22/rs_lvgl/blob/main/README.md) covers native dependencies and simulator setup.

Application code describes a screen as a `View<FanSettingsAction>` tree, updates one state
value through messages, and lets the layer create, update, reorder and delete
the native LVGL objects. LVGL remains the renderer, layout engine and animation
engine.

```text
platform event -> C callback -> EventQueue -> Ui::drain -> App::update
  -> App::view -> View tree -> reconciler -> LVGL objects
```

## Design rules

- One UI thread has exclusive access to LVGL.
- C event callbacks only enqueue messages; they never mutate the tree.
- `App::update` changes state; `App::view` is pure and returns a descriptor tree.
- The reconciler is the only code that creates, updates or deletes LVGL objects.
- `rs_lvgl_ui` never registers displays, input devices, timers or RTOS tasks.
- The crate is `no_std` and requires only `alloc`.

## Features

The runtime provides loaded resource handles, congestion policies, render
feedback and static text constructors. See the
[runtime guide](https://github.com/umbrella22/rs_lvgl/blob/main/docs/ui-runtime.md)
for `NativeObject` safety, resource contracts and effective
native configuration limits.

| Feature | Default | Meaning |
| --- | --- | --- |
| `alloc` | yes | Enables allocator support in the `rs_lvgl` dependency. Required on bare metal. |
| `simulator` | no | Host-only: enables LVGL's native SDL2 backend for the gallery. No Rust `sdl2` bindings are used. |
| `input-keypad` | no | Typed keypad driver, explicit per-UI focus groups and modal focus scopes. |
| `input-gridnav` | no | Spatial arrow navigation; includes `input-keypad`. |
| `capability-gallery` | no | Host demo feature set: simulator, grid navigation, Canvas, media, IME and CJK 16. |
| `leak-check` | no | Isolated host lifecycle harness; run through `scripts/check-ui-leaks.py` with its BUILTIN allocator configuration. |
| `diagnostics` | no | Structured node paths, stages and property identifiers through an optional sink. |
| `strict-properties` | no | Reject dedicated modifiers applied to the wrong widget kind, before native mutation. |
| `update-metrics` | no | Label-text writes, chart sample appends/full writes and full-sync counters. Draws, allocator calls and other setters are not counted. |
| `cost-static-text` | no | Acceptance-only static-text comparison mode; includes `update-metrics`. |

| `components` | yes | The `rs_lvgl_ui::components` module. Uses only the core widgets. |
| `widgets-all` | yes | The original widget set, including typed Canvas and raw list/menu/win; optional media/IME extensions are separate. |
| `widget-<name>` | original set via `widgets-all` | One widget and its typed constructor; QR/barcode/GIF/Lottie/Pinyin are opt-in. |
| `font-cjk-14`, `font-cjk-16` | no | Vendored Source Han Sans SC CJK fonts. |
| `fonts-vendored` | yes | Montserrat 12, 16, 28 and 48. |
| `font-montserrat-<size>` | via `fonts-vendored` | One Montserrat size (8–48, even sizes) and `Font::montserrat_<size>`. |

Target builds should use `--no-default-features --features alloc`
plus the widgets and fonts they use (see [Choosing widgets](#choosing-widgets)).

## Choosing widgets

The UI selects the native capabilities required by its widgets. The linked
provider takes the union of requests. For a reduced build disable defaults on
all direct dependencies, including `rs_lvgl` and `rs_lvgl_sys`. A raw consumer
with the `widgets-vendored` or `fonts-vendored` preset can add native symbols
without expanding the UI API. Application headers remain authoritative.

```toml
[dependencies.rs_lvgl_ui]
version = "0.17.0"
default-features = false
features = [
    "alloc", "components", "widget-slider", "widget-switch", "font-montserrat-20",
]
```

- Always available: `container`, `row`, `column`, `grid`, `label`, `button`, custom
  widgets, `raw` and `Font::montserrat_14`. Composite components require
  the `components` feature.
- Optional widgets: `animimage`, `arc`, `arclabel`, `bar`, `buttonmatrix`,
  `calendar`, `canvas`, `chart`, `checkbox`, `dropdown`, `image`, `imagebutton`,
  `keyboard`, `led`, `line`, `msgbox`, `roller`, `scale`, `slider`, `span`,
  `spinbox`, `spinner`, `switch`, `table`, `tabview`, `textarea`, `tileview`.
  Each `widget-<name>` enables its ordinary constructors in the crate root and
  `prelude`, their
  `WidgetKind` variant and the widget-specific modifiers (for example
  `View::placeholder` needs `widget-textarea`).
- LVGL dependencies are enabled automatically: `keyboard` brings in
  `buttonmatrix` and `textarea`, `calendar` brings in `buttonmatrix`, `slider`
  brings in `bar`, `spinbox` brings in `textarea`, `spinner` brings in `arc`, and
  `animimage`, `msgbox`, `canvas` and the raw `menu` and `win` bring in `image`.
  Dependencies are compiled in C but stay out of the typed API unless their own
  feature is enabled. The calendar header dropdown follows `widget-dropdown`.
- `Theme::title_font` uses Montserrat 28 when `font-montserrat-28` is enabled
  and falls back to Montserrat 14 otherwise.
- LVGL widgets that have no typed node (list, menu, win) are enabled
  through `rs_lvgl_sys/widget-<name>` when `widgets-all` is off.
- Cargo unifies features across the dependency graph: any crate that enables
  a widget, or keeps `rs_lvgl_ui`'s default features, turns it on for the whole
  build. Check `cargo tree -e features -i rs_lvgl_sys` when a widget is not being
  removed.
- The official widgets demo requests both vendored presets.
- Reduced builds keep compiler checks for unused unsafe blocks.

## Quick start

Use ordinary function constructors, `App::Action` and flat style modifiers.
The [style and action guide](../docs/ui-styles.md) defines initialization,
units, override order and theme behavior.

```rust
use rs_lvgl_ui::prelude::*;

#[derive(Clone)]
enum FanSettingsAction {
    SpeedChanged(i32),
}

struct Settings {
    speed: i32,
}

impl App for Settings {
    type Action = FanSettingsAction;

    fn update(&mut self, action: FanSettingsAction) {
        match action {
            FanSettingsAction::SpeedChanged(value) => self.speed = value,
        }
    }

    fn view(&self, theme: &Theme) -> View<FanSettingsAction> {
        column([
            label("Fan").font(theme.title_font).text_color(theme.text),
            slider(0, 100, self.speed)
                .key(Key::Named("speed"))
                .on_value_changed(FanSettingsAction::SpeedChanged),
        ])
        .gap(12)
    }
}
```

`FanSettingsAction` is this screen's action type. Its variants describe inputs,
not component fields or methods. `type Action = FanSettingsAction` fills the
framework's associated type; the enum may use any meaningful application name.
`View<FanSettingsAction>` describes a tree whose handlers produce those actions.
State lives in `Settings`, and `update` implements the changes.

The platform creates the display, mounts the UI and pumps it:

```rust
rs_lvgl::init();
let display = rs_lvgl::Display::register::<_, { 320 * 240 }>(320, 240, |_| {})?;
let mut ui = Ui::new(&display, Theme::dark())?;
let mut app = Settings { speed: 40 };
ui.mount(&app)?;

loop {
    rs_lvgl::tick_inc(tick);
    ui.timer_handler();
    ui.drain(&mut app, 32)?;
}
```

`drain` processes at most the requested number of messages, then calls `view`
once and reconciles the result. A drain that processed no message returns
without calling `view` (`DrainStats::reconciled == false`) unless
`Ui::mark_dirty` or `Ui::set_theme` requested a render, so it is cheap to call
on every frame. State that changes outside messages (a clock or sensor read in
`view`) must call `Ui::mark_dirty()` or `Ui::update(&app)`. `Ui::tick(elapsed_ms)` advances custom-widget
animation; call it from the render loop, outside `lv_timer_handler`.

## Child order and composition

`View<M>` is a description of a UI subtree. `Node<M>` is the backing type of
that alias; ordinary application and component functions return `View<M>`.
Constructing a view does not create native LVGL objects.

`column(children)` arranges children in the normal flex flow from top to bottom
in iteration order. It accepts arrays, vectors and iterators. Child sizes,
spacing and alignment determine the pixel positions. `row` also preserves
iteration order; `grid` uses each child's `.grid_cell(...)` for placement.

Named variables make a screen's sections visible, and ordinary functions share
structure or styling:

```rust
use rs_lvgl_ui::prelude::*;

fn page_title<M>(text: &str, theme: &Theme) -> View<M> {
    label(text).font(theme.title_font).text_color(theme.text)
}

fn settings_view(theme: &Theme) -> View<()> {
    let content = label("Notification preferences");
    let title = page_title("Settings", theme);
    column([title, content]).gap(12)
}
```

The title appears before the content because it comes first in the child
collection, even though it is constructed later. A helper returns a description
within the same view tree; it does not add independent state or a render cache.
Each parent takes its child values by move. Call the helper again to create a
view for another location.

Child order and identity are separate. Stable `Key::Named` or `Key::Id` values
identify dynamic children across inserts, removals and reorders. An array index
used as a key follows the position, so it does not identify a reordered item.

Use `.child_if(show, || view)` for lazy optional
children. Use `typed::...` to retain widget-specific compile-time checks through
styles and map; single children accept typed nodes and mixed arrays convert each
item with `.into_view()`. See [composition and forms](../docs/ui-composition.md).

## Semantics

- `Key::Auto` matches by position among `Auto` siblings. `Named` and `Id` match
  by value and preserve native object identity across inserts, removals and
  reorders. Keys must be unique among siblings. A key change on a node that is
  updated in place (the root or a tab page) replaces its native subtree, like a
  kind change.
- Reordering the same sibling keys reuses the mounted child vector. Budget
  extra memory for the incoming view, key lookups, permutation indices and
  native move planning. Inserting or removing keys can still require a second
  contiguous mounted vector. On small heaps, track the largest free block
  during updates alongside total free bytes.
- A passive node stores one optional handler pointer. The first handler
  allocates a set. Capturing closures can require additional allocations.
- Clone a reusable `Style` before passing it to multiple nodes. Common properties
  stay inline. Extended properties allocate on first use and use copy-on-write.
- Constructors initialize each view's embedded style. Use `.gap(12)`,
  `.padding(16)`, `.width(percent(100))`, `.height(content())`, `.grow(1)`,
  `.font(theme.title_font)` and `.text_color(theme.text)` directly on the view.
  Width/height and min/max constraints require `px(i16)`, `percent(u8)` or
  `content()`; there is no implicit unit for `.width(100)`. Spacing, padding,
  border widths and radii are pixel values. `gap` sets the main-axis spacing
  of rows/columns and both grid axes.
- A whole `Style` value is compared. `style()` sets nothing and
  inherits the LVGL widget class default, so sliders keep their track and
  buttons keep their surface. `Style::plain()` explicitly sets base appearance/layout values
  and is the base for plain containers and labels. Inherited text, arc, extended
  styles, offsets, floating and flex placement remain unset. It is not a
  complete reset. A label inherits text color and font from its container.
  Plain containers and the `Ui` root also drop LVGL's default-theme card style,
  so they start transparent and borderless. `.style(...)` merges the fields the
  supplied value sets over the current style. Flat modifiers and reusable
  patches compose in call order: the last explicit write to each property
  wins, including `0` and `false`. Unset fields keep earlier values or
  inheritance. Rust's `Style::default()` remains available for generic value
  construction; ordinary views do not need to call it.
- `background(color)` sets the color and an opaque fill; `background_opacity(opa)` sets only
  the opacity. `Style::surface(theme).merged(style().background_opacity(128))`
  keeps the surface color. Call `background_opacity` after `background` on the same value.
- `Theme` supplies application color/font tokens; it does not switch LVGL's
  native theme. `Style::accent(theme)` and the composite action buttons use
  flat surfaces with `shadow_width(0)` so a native light-theme shadow does not
  appear as a gray lower edge on dark backgrounds. Plain `button` and
  an unset style patch retain native defaults. For a custom flat button, set
  `shadow_width(0)`; for elevation, set the shadow width, color, opacity and
  offset explicitly after the preset.
- Theme properties are explicit values, not live bindings. For example,
  `.font(theme.title_font).text_color(theme.text)` reads the current tokens.
  `Style::title(theme)` is a reusable shorthand for those same values.
  `Ui::set_theme(new_theme)` requests a new `view` call on the next
  `mount`, `update` or `drain`; build theme-dependent values inside `view`.
  It does not switch LVGL's native theme or refresh an old cached `Style`.
- Messages must implement `Clone`; a click handler stores its message and clones
  it for each click. `on_text_changed` receives a borrowed `&str`; copy it if the
  message must retain the text.
- Handler families are independent: `on_click`, `on_value_changed`, `on_text_changed`
  and `on_event` can be combined on one node; repeating one builder replaces
  only that handler. Development semantic value handlers share and replace the
  numeric value-handler slot; text/click/generic handlers remain separate. Native callbacks are registered lazily and only for the
  event codes in use (`LV_EVENT_ALL` with `on_event` or input payload handlers);
  a node without handlers has no callbacks. Direct handlers see the node's own
  events. `on_bubbled_event` explicitly observes descendant events.
- Handlers do not change LVGL flags. Use `View::clickable(bool)` and
  `View::scrollable(bool)` to override the class defaults.
- Interactive values are controlled: slider, range endpoints, bar, arc, switch, checkbox,
  dropdown, roller, spinbox, textarea text and the active tab are compared
  with the native widget on every render, so the native widget always shows
  the value from `view`. A user change that the application ignores or clamps
  is reverted on the next render. Programmatic writes suppress the next native value event,
  preventing feedback loops.
- `grid(columns, rows, children)` takes `GridTrack` columns/rows and its child
  collection; children use `grid_cell` and
  `grid_align`. `tabview` takes one child per tab page and reports the
  active index through `on_value_changed`.
- `View::native_part_style(NativePart, Style)` styles a specific widget part (indicator,
  knob, scrollbar, selected, items, cursor) and restores class defaults when the
  part style is removed.
- `View::state_style(State, Style)` and `View::native_part_state_style(NativePart, State,
  Style)` style a widget while it is in a state (`State::PRESSED`,
  `CHECKED`, `FOCUSED`, `FOCUS_KEY`, `EDITED`, `HOVERED`, `DISABLED`, combined
  with `|`). LVGL switches between them natively; no message or render is
  involved. Object-wide fields (`hidden`, `disabled`, `gap`, `floating`,
  `justify_content`, `align_items`, `align_content`) only apply in the main style.
- `View::checked(bool)` controls `LV_STATE_CHECKED` on any widget, so a list
  row or a tab-like button can show `State::CHECKED` styles for the selected
  item. Switches and checkboxes keep their own checked value and ignore it.
- `View::map(f)` converts every message of a subtree. Components with their
  own message type are embedded with `component::view(&state).map(FanSettingsAction::Item)`.
  Object identity, keys and handlers are kept; `f` should be a pure conversion.
- `Style::floating(true)` takes a widget out of its parent's layout and
  scrolling; `Style::align` and `Style::offset(x, y)` then place it relative
  to the parent. Use it for badges, floating action buttons and backdrops.
- `flex_wrap(bool)` and `flex_reverse(bool)` independently select native Flex
  wrapping and reverse placement without changing child keys or descriptor order.
- `justify_content(FlexAlign)` places row/column children along the flow.
  `align_items(ItemAlign)` places children within their line, while
  `align_content(FlexAlign)` places lines within the container, including a single
  line. Each property merges and clears independently. ItemAlign accepts only
  Start/Center/End; FlexAlign additionally supports SpaceEvenly/Around/Between.
  These are LVGL main/cross/track placement contracts, with no implicit stretch.
- `thumb_style` / `thumb_state_style` target slider/switch thumbs.
  `progress_style` / `progress_state_style` target the filled region of sliders
  and progress bars. Typed modifiers reject unsupported widgets; erased misuse
  follows diagnostics/strict-properties. NativePart remains the raw selector
  escape. A later patch for the same part/state replaces the entire earlier
  patch; construct one patch when several fields must apply together.
- `App::overlay` (default `None`) returns a second tree mounted on the
  display's top layer, above the view. The overlay root fills the display and
  is not clickable, so input reaches the view except where an overlay widget is
  hit; add a full-size clickable backdrop to make an overlay modal. Returning
  `None` deletes the overlay tree. Both trees share the message queue, the
  `tick` walk and `stats`; keyboard ids resolve across both trees and should
  be unique across them.
- `rs_lvgl_ui::symbol` contains LVGL's built-in icon glyphs (`symbol::OK`,
  `symbol::CLOSE`, `symbol::LEFT`, ...) for label and button text. The default
  Montserrat fonts include them; custom fonts must embed them to render them.
- `keyboard(target)` binds to the textarea registered with
  `keyboard_id(target)`. `keyboard_id` values must be unique across the whole
  tree. A binding is applied only when its target changes, and a keyboard is
  unbound before its textarea is deleted. Textarea focus and keyboard Ready/Cancel events are
  delivered through `on_event`, so the application decides when to show or hide
  the keyboard.
- `ImageSource::rgb565(width, height, &'static [u8])` builds a safe static image
  descriptor; the mounted tree keeps it alive. `ImageSource::Text` and the unsafe
  `ImageSource::from_raw` descriptor path remain available; the raw variant
  wraps an opaque `RawImage`, so it can only be built through `from_raw`.
- Widgets: `container`, `row`, `column`, `grid`, `tabview`, `label`, `button`,
  `slider`, `range_slider`, `progress_bar`, `switch`, `image`, `checkbox`, `textarea`, `dropdown`,
  `arc`, `scale`, `chart`, `keyboard`, `roller`, `spinbox`, `spinner`, `led`,
  `line`, `button_matrix`, `table`, `tileview`, `message_box`, `calendar`, `spans`,
  `image_button`, `animated_image` and `arc_label`, plus `raw`/`custom` escape
  hatches. `WidgetKind` is `#[non_exhaustive]`.
- LVGL 9.6 deprecates `lv_list`, `lv_win` and `lv_menu` ("build ... from base
  widgets instead"), so they are not wrapped; build them from `column`, `row`,
  `button` and `label`. `canvas` retains an aligned native drawing buffer;
  custom widgets remain available for other rendering pipelines.
- `on_value_changed` values: roller → selected index (the real index in
  `RollerMode::Infinite`); spinbox → integer value; button matrix → pressed
  button index counted row by row, or `-1`; table → the selected cell packed
  as `(row << 16) | column`, decoded with `rs_lvgl_ui::table_cell`; tileview →
  active tile index (children order), reported when a swipe settles; calendar
  → the pressed date packed as `year * 10000 + month * 100 + day`, decoded
  with `CalendarDate::from_value`, or `-1` for day names and adjacent-month
  days; message box → clicked footer button index.
- `tileview(tiles, active)` takes one child per `Tile` (column, row and
  allowed `ScrollDirection`); `active` is controlled. Changing the tile layout
  recreates the tileview.
- `message_box(text)` is always inline (a child of its parent, never a modal
  on the top layer) and has no close button, because LVGL's close helper
  deletes the object behind the mounted tree. Hide it from the view instead.
  Children are placed below the text. Adding or removing the title, or
  changing the number of footer buttons, recreates the message box; texts are
  patched in place.
- `calendar(year, month)` shows a month without header controls; set
  `today` and `highlighted` dates explicitly. Events of the calendar's inner
  button matrix are reported by the calendar node.
- `spans` reuses native spans when the count is unchanged; a span's
  `color`/`font` of `None` inherits from the group.
- `image_button` and `animated_image` keep generated RGB565 descriptors
  and the frame pointer array alive for LVGL; animated images accept
  `1..=ANIMATED_IMAGE_MAX_FRAMES` frames and loop until `repeat` is set.
- `arc_label(text, radius, start_angle, angle_size)` draws text along an
  arc; `angle_size` must be within `0..=360`.
- `line` and `button_matrix` own the point buffer and the button
  map that LVGL reads without copying; a changed value installs the new buffer
  before the old one is freed.
- `Style` also supports per-side padding, text alignment, min/max sizes,
  `hidden`/`disabled` states, arc indicator color/width, `animation_duration`,
  `offset`, `floating`, `justify_content`, `align_items` and `align_content`.
- `Ui` is `!Send` and `!Sync`. Safe LVGL handles never escape the crate.

## Components

The default `components` feature adds `rs_lvgl_ui::components`, composite
components built from core widgets and custom nodes. They replace LVGL widgets that are
deprecated in v9.6 and removed in v10 (`lv_list`, `lv_win`, `lv_menu`) and add
overlay building blocks:

| Module | Kind | Purpose |
| --- | --- | --- |
| `virtual_text_list` | controlled offset | Fixed or indexed text with recycled, noninteractive labels |
| `virtual_list` | controlled offset | Fixed or indexed vertical rows, built only for the viewport and its overscan |
| `list` | stateless | `list`, `section` and `ListItem` rows with icon, text, detail or trailing node, chevron, pressed and selected styles |
| `panel` | stateless | `Panel`: title, header actions (`icon_button`) and a content area |
| `nav` | stateful | `NavState<P>` page stack, `NavMsg<P>`, `link` rows and a `view` with a back button |
| `file_explorer` | application-supplied entries | `FileEntry`, `view`; identities/messages separate from display names |
| `dialog` | stateless overlay | `Dialog`: modal card over a dimming backdrop, footer buttons, `on_dismiss` |
| `toast` | stateful overlay | `Toasts` queue with per-toast duration, `advance(elapsed_ms)` and a `view` |

Components follow the application's Elm-style split. Stateless builders
return `View<M>` that emit the application's own messages. Stateful
components keep a plain state struct in the application; `update` changes it
and `view` only reads it. Visibility is state too: a dialog is shown while
`App::overlay` returns it, and closing it is a message. Toasts expire when the
application calls `Toasts::advance`, for example from a tick message the
platform posts while toasts are visible. Combine several overlays with
`components::layers`. A component with its own message type embeds with
`View::map`.

Development slots accept typed nodes directly: ListItem `leading`, `content`
and `trailing` retain their keys, explicit styles and actions. Panel
`header_action` and `header_actions` append header widgets. Panel/Dialog `content` replaces the body and later
`child`/`children` append. Footer dialog actions are separate. See the
[slot contracts](../docs/ui-composition.md#component-inputs-and-slots).

See `examples/components.rs` for a settings app using these slots.

### Virtual lists

For a long list, keep the scroll position in the app and pass the latest
`ScrollOffset.y` back on render. A row builder can borrow the model.

```rust
use rs_lvgl_ui::prelude::*;

fn names(data: &[(u64, String)], y: i32) -> Result<View<ScrollOffset>, UiError> {
    virtual_list(data.len(), |i| {
        label(data[i].1.as_str()).key(Key::Id(data[i].0))
    })
    .item_height(24)
    .height(px(128))
    .overscan(2)
    .view(y, |offset| offset)
}
```

Use unique stable keys for reorderable data. Unkeyed rows use their index.
Each row has an absolutely positioned clipping container. With keypad
input enabled, focus a mounted widget by its explicit key. Jump and render
before focusing an off-window row. Off-window rows unmount, so keep edits
and selection in the model. The default buffer is two rows on each side.
Use a positive pixel viewport and leave padding, gap and the scroll handler
intact. For variable rows, replace `.item_height(24)` with
`.row_heights(&index)`. Build `RowHeights::new(&heights)?` outside the render
loop with one positive `i16` pixel height per row. Rebuild it when geometry
or order changes. Invalid dimensions, count mismatches and native coordinate
overflow return `UiError::InvalidProperty` before the first row is built.

Both list types accept `.max_rows(limit)`. This optional budget counts
visible and overscan rows, including partially visible rows. If exceeded,
`window_at`, `view` and `view_cached` return
`UiError::RowBudgetExceeded { required, limit }` before formatting or changing
the cache. The extent marker and any descendants of a row are separate.

Use `offset_for(index)?` on the configured builder to jump to a row. The
last page stops at the content boundary. For native scrolling alone,
`window_at(y)?` lets the app [skip redundant renders](../docs/ui-composition.md#scrolling-a-fixed-height-window).
Ordinary `column` and `list` still build all children.

### Read-only text rows

Use one clipped label per row when the list needs no per-row actions, focus
or state. The builder runs in index order. Native label addresses belong to
reusable slots and can represent different records after a scroll.

```rust
use rs_lvgl_ui::prelude::*;

fn lines(data: &[String], y: i32, font: &FontResource) -> Result<View<ScrollOffset>, UiError> {
    let list = virtual_text_list(data.len(), |i| data[i].as_str())
        .item_height(24)
        .height(px(128))
        .overscan(2)
        .view(y, |s| s)?;
    Ok(list.scrollbar_mode(ScrollbarMode::Off).font_resource(font.clone()))
}
```

For expensive row formatting, store one `TextListCache::default()` per list
in the app. Replace the `view` call with
`.view_cached(y, &self.lines_cache, self.lines_revision, |s| s)?`. A cache
hit skips the string builder. Advance the revision whenever the same index
can produce different text, including a sort or locale change. Call
`clear()` when unloading the data. Prefer `view` for frequent full changes
or disjoint jumps with long strings. See
[window reuse](../docs/ui-composition.md#reusing-formatted-lines).

The font override is optional. For repeated glyphs, create
`FontResource::cached_montserrat_14()?` once after LVGL initialization and
retain it in the app. It needs the built-in font, synchronous software
drawing and disabled native image caches. Budget 32 kerning pairs and 16
masks of up to 192 bytes each plus metadata. Use
`FontResource::montserrat_14_with_masks(n)` for 0 to 16 slots. Zero keeps
only the metric cache. Release the UI and all font
clones before deinitialization. Profile the actual character set to decide
whether the cache earns its RAM cost.

Cached text windows reuse private label slots when the number of visible
rows changes. Shrinking deletes surplus native labels immediately. The
mounted vector retains capacity for the largest recent window until that
list is replaced. Set `max_rows` to bound the window, including overscan.
See [PARTIAL buffer sizing](../docs/display.md#sizing-a-partial-buffer-for-scrolling)
to compare draw memory, task stack headroom and flush count.

For dedicated full-screen lists, see [retained scrolling](../docs/display.md#retained-scrolling)
for the separate display contract and memory budget.

For full-screen hardware scrolling, see the
[controller adapter](../docs/display.md#hardware-vertical-scrolling).
Run `cargo run --locked -p rs_lvgl_ui --example scroll_panel` to inspect
the transferred byte count during a scroll, a jump and a subsequent scroll.

### Binary fonts on ordinary filesystems

Register a normal LVGL file driver first. For a large trusted binary font,
use `GlyphLoading::OnDemand` to keep the file open and read glyph bitmaps
while drawing. `GlyphLoading::Eager` loads all bitmaps during construction.
Descriptors remain resident in either mode. Cache a handle outside the view
and pass clones to `.font_resource(...)`.

```rust
use core::ffi::CStr;
use rs_lvgl_ui::prelude::*;

// SAFETY: S is the application's registered ordinary file driver.
// This trusted binfont and driver remain available until UI teardown.
// Rendering is synchronous on the initialized LVGL thread.
let path = CStr::from_bytes_with_nul(b"S:/fonts/menu.bin\0").unwrap();
let font = unsafe { FontResource::from_binfont_file(path, GlyphLoading::OnDemand) }?;
let title: View<()> = label("中文显示").font_resource(font.clone());
```

Use trusted converter output and keep the filesystem stable. A missing
file returns `UiError::InvalidProperty`. Do not pass a MEMFS drive or an
extended path to this API. Native image caches must be off. Release the
UI and every clone before deinitializing LVGL or removing the driver.
The [host comparison](../scripts/check-ui-binfont.py) generates a test
binfont with `lv_font_conv` 1.5.3 and runs the isolated stdio test.
Pass `--font ../lvgl/tests/src/test_files/fonts/noto/NotoSansSC-Regular.ttf`
and `--converter /path/to/lv_font_conv`. No filesystem is enabled by default.

## Touch, keys and scrolling

Input payload handlers are available with every widget selection. They preserve
the existing payload-free `Event` enum and compose with the click/value/text
handlers and `View::map`:

| Handler | Message input |
| --- | --- |
| `on_key` | Full `u32` LVGL key code; NEXT/PREV are consumed by group navigation |
| `on_rotary` | Signed `i32` rotary delta |
| `on_gesture` | `GestureDirection::{Up, Down, Left, Right}`, once per directional event |
| `on_pointer` | `PointerEvent { event, x, y }` for native pointer press/click/release events, in display pixels |
| `on_long_press` | Stored message, cloned on LONG_PRESSED; excludes LONG_PRESSED_REPEAT |
| `on_scroll` | `ScrollOffset { x, y }`, actual offset in pixels on continuous SCROLL |
| `on_bubbled_event` | `&InputEvent` copied from the original descendant target |

Callbacks copy input data and enqueue messages. `App::update` still runs only
in `Ui::drain`. Closures must not block, panic, delete native objects or reenter
LVGL; a panic in an `extern "C"` callback aborts. The queue retains its existing
bounded, oldest-message-drop policy. Missing native key/rotary parameters and
pointer events without a pointer device do not fabricate typed payloads.

`event_bubble(bool)` enables LVGL propagation on a child; all intervening
children must propagate for an ancestor's `on_bubbled_event` to observe it.
Direct `on_click`, `on_value_changed` and `on_event` remain local, so a parent's
widget-specific value getter never reads a different child's widget type.
`gesture_bubble(bool)` follows LVGL's separate gesture target selection: when
the native target becomes an ancestor, that ancestor receives its own gesture.

`scroll_direction(ScrollDirection)`, `scroll_snap_x/y(ScrollSnap)`,
`scrollbar_mode(ScrollbarMode)`, `scroll_momentum(bool)` and
`scroll_elastic(bool)` override native settings. Unset modifiers leave the
existing setting unchanged; explicit false/None enum variants reset it.
`scroll_to(x, y)` controls the absolute pixel offset on every render after
layout. Values must fit LVGL's `LV_COORD_MIN..=LV_COORD_MAX` coordinate range;
invalid descriptors fail before native mutation. LVGL clips valid offsets to
the actual content bounds. Omitting `scroll_to` releases control. Programmatic
scrolls also emit `on_scroll`, so handlers should use the actual reported offset.

### Optional keypad and focus groups

Enable `input-keypad` on `rs_lvgl_ui` (or on `rs_lvgl` for the driver alone). It adds
Rust allocation support without changing default features or native headers.
`Ui::bind_keypad`, unsafe `Ui::bind_input` for platform keypad/encoder pointers,
or `Ui::enable_focus` activates one group per UI. The global default group is
unchanged. Merely enabling the feature does not focus touch-only screens.

After activation, managed interactive nodes join in view preorder followed by
overlay preorder. LVGL class defaults determine membership, with
`View::focusable(true/false)` overrides. Hidden/disabled nodes and descendants
of hidden/disabled containers are excluded. Opaque custom descendants and
implicit native children are not enrolled, except the managed Pinyin keyboard.
`View::modal(true)` restricts membership to a modal subtree; `Dialog::view` marks
its backdrop automatically. See [grid and modal focus](#grid-navigation-and-modal-focus).

`Ui::focus(Key)` requires a unique non-Auto key across both mounted trees.
Ambiguous or Auto keys return `UiError::InvalidProperty`; missing/ineligible
nodes or an inactive group return `false`. Sibling key identity rules are
unchanged. Reordering preserves a surviving focused object and encoder editing
mode; native reordering may emit focus events. An unchanged update emits none.
`Ui::set_editing(bool)` selects native encoder navigation/edit mode.

The following idle reader can be replaced with a nonblocking board poll.
`display` and the mounted `ui` come from the platform loop above:

```rust,ignore
use rs_lvgl::input_device::{key, Keypad, KeypadInputData};

let keypad = Keypad::register(
    || KeypadInputData::released(key::ENTER),
    &display,
)?;
ui.bind_keypad(&keypad)?;
ui.focus(Key::Named("save"))?;
```

Return `KeypadInputData::pressed(key)` on press and `released(key)` on release,
using the same key for both. `.and_continued()` requests another buffered read.
`key::NEXT/PREV` navigate focus, `key::ENTER` activates, `key::UP/DOWN/LEFT/RIGHT`
operate the focused widget, and `key::ESC/BACKSPACE/DEL/HOME/END` follow native
widget behavior. Other `u32` values pass through, including Unicode code points.
The reader is `'static` and typed separately from the legacy `InputDriver`
trait; the existing `Data` enum and other drivers are unchanged.

Native device deletion releases the reader once and makes `Keypad::raw()`
return `None`. Dropping a live `Keypad` deletes the device. Drop it before LVGL
deinitialization. `Ui::unmount` releases the focus group and detaches devices;
after remount, bind inputs or enable focus again. An unmounted UI can be dropped
after native teardown, preserving the existing lifecycle contract.

The native desktop example supports mouse activation, Tab/Enter navigation,
and scrolling (focus the list with Tab and use arrow keys):

```shell
cargo run -p rs_lvgl_ui --example input --features simulator,input-keypad
```

Set `INPUT_FRAMES` for a bounded run. The sample uses LVGL's native SDL keyboard;
the typed hardware reader is exercised by native integration tests.

## Styles, animation and screens

Additional `Style` fields apply to the same part/state selectors as existing
styles. Omitted fields inherit native/theme values; an explicit zero is retained.
They include `shadow_width/color/opacity/offset_x/offset_y/spread`,
`outline_width/color/opacity/offset`, `background_gradient_color/direction`, `background_gradient_start`,
`background_gradient_end`, both gradient stop opacities, `letter_spacing`,
`line_spacing`, `text_decoration`, `image_tint/opacity`,
`transform_scale_x/y`, `transform_rotation`, `transform_pivot_x/y`, and
`blend_mode`. Transform scales take `Scale`, e.g. `Scale::percent(150)`;
rotation takes `Angle::degrees(90)` or `Angle::tenths(455)`. Percent/ratio scales
round to the nearest native 1/256, with ties upward. Invalid native ranges reject
before mutation; image scales additionally reject zero. Spinner sweep angles
remain whole-degree u32 values, a separate control contract.

```rust
use rs_lvgl_ui::prelude::*;
let button: View<()> = button("Focus me")
    .outline_width(0)
    .transition(StyleTransition::new(
        &[TransitionProperty::OutlineWidth],
        150,
    ))
    .state_style(State::FOCUSED, style().outline_width(2));
```

`StyleTransition` retains its native property list and descriptor until detach
or deletion. `Animation::new(property, from, to, duration_ms)` supports `delay`,
`easing`, `repeat` and `reverse`; add it with `View::animate`.
The scalar constructor supports X/Y/Width/Height/Opacity. Rotation uses
`Animation::rotation(Angle, Angle, duration_ms)`; scaling uses
`Animation::scale_x/y(Scale, Scale, duration_ms)`. Multiple properties
and delays form a timeline. Unchanged descriptors preserve playback; a changed
descriptor restarts that property, and omission cancels it. Changing declarative
styles while animating the same property applies the style immediately; the next
animation tick writes the animated value. Animate floating children when flex/grid
layout would otherwise determine their position. Time values must fit LVGL's
signed animation clock. Native object deletion cancels animations before retained
Rust data is released.

`Screens<M>` manages native screen transitions with one `Ui` per page:

```rust,ignore
let mut screens = Screens::new(&display, Theme::dark())?;
screens.show(&app, ScreenTransition::immediate())?;
screens.show(&next_app, ScreenTransition::new(ScreenEffect::MoveLeft, 220))?;
// Bind inputs to current_mut() after each show.
screens.timer_handler(); // also collects outgoing pages after animation
screens.current_mut().unwrap().drain(&mut app, 64)?;
screens.unmount();
```

The controller retains outgoing pages, handles interrupted transitions and
restores the original screen on unmount. LVGL suspends input during transitions;
outgoing groups are detached and outgoing overlays hidden. Application state
remains outside the controller. A failed new mount preserves the current page.
The runtime rejects a second controller for a claimed display with `InvalidProperty`.
Unmount releases the claim; a later `show` must reacquire it. Do not load/delete its screens through
another controller or raw API. The display and original screen must remain live
until `unmount` or Drop. The capability gallery uses a pending destination to
avoid rerendering the outgoing page before `show`.

## Canvas and snapshots

`widget-canvas` adds `canvas(Canvas::new(width, height))`. Frames support
`background(color, opacity)` and ordered `DrawCommand::Pixel`, `Rect`, `Line`
and `Text`. Drawing clips at the canvas bounds; a single `Pixel` must be in bounds.
Dimensions, aligned native stride and arithmetic are checked before allocation.
The native draw buffer survives every draw task and object reference. Changed
frames redraw the existing object; resize replaces the buffer before releasing
the old one. No platform framebuffer pointer is required.

`Ui::snapshot()` returns an independent `Snapshot { width, height, pixels }`.
Pixels use packed RGBA8888, exactly `width * 4` bytes per row, and remain valid
after UI/native teardown. Capture includes extra draw bounds such as shadows;
top-layer overlays are excluded. Snapshot completion and buffer copying are
synchronous on the UI thread.

## Optional extensions and CJK

These extensions are separate from `widgets-all` and preserve its default native
configuration. Enable only the features needed by the application.

| Feature | Typed API | Native requirement / behavior |
| --- | --- | --- |
| `widget-qrcode` | `qrcode(QrCode::new(bytes, size))` | Canvas/image; length-delimited binary payload, including zero bytes |
| `widget-barcode` | `barcode(Barcode::new(text, height))` | Canvas/image; Raw Code128 preserves spaces; `BarcodeEncoding::Gs1` explicitly selects native GS1 conventions |
| `widget-gif` | `gif(Gif::new(bytes))` | Image + vendored GIF decoder; retained `Rc<[u8]>`, `paused` controls playback |
| `widget-lottie` | `lottie(Lottie::new(json, width, height))` | Canvas/image + vendored ThorVG C++14; checked parse/timing/render results; source or size changes recreate the widget |
| `widget-ime-pinyin` | `pinyin_keyboard(textarea_id, font)` | 26-key keyboard, buttonmatrix, textarea, bundled Pinyin dictionary |
| `font-cjk-14`, `font-cjk-16` | `Font::cjk_14()`, `Font::cjk_16()` | Vendored Source Han Sans SC CJK glyphs |

Lottie enables native vector graphics, matrix support and floating-point precise
coordinates. Its C/C++ compilation and target bindings use the same configuration;
this changes native types for the whole unified feature graph. Prebuilt providers
must match that configuration and are not certified by the host tests. See the
[native build reference](https://github.com/umbrella22/rs_lvgl/blob/main/rs_lvgl_sys/README.md#native-providers-and-extensions).

Native media decoding can reject data after descriptor validation. Such a mount
or update returns `InvalidProperty` and deletes the affected partial tree. Byte
lengths and the native encoded width are checked; identifiers and payloads are
never silently truncated or normalized. GIF data and Canvas/Lottie targets remain
retained until source replacement or native object deletion.

Pinyin binds to a textarea's `keyboard_id`. Removing the target unbinds the native
keyboard before deletion. Use a CJK font for the candidate strip and textarea.
LVGL shares candidate text buffers, so use one active Pinyin keyboard at a time.
FreeType/TinyTTF, ffmpeg/gstreamer and platform texture providers remain separate
integrations.

`components::file_explorer::view(theme, location, parent_message, entries)` composes
file navigation from core nodes. `FileEntry::file/directory(id, name, message)`
keeps display names separate from application identities. The application supplies
entries and performs I/O; this component adds no filesystem dependency.
With `input-keypad` and an explicitly enabled focus group, Tab visits each entry
and Enter emits its activation message. Focus follows entry identity across reorder.

## Grid navigation and modal focus

`input-gridnav` includes `input-keypad` and native GRIDNAV. Add
`View::grid_navigation(GridNavigation { rollover, scroll_first, axis })` to an
Obj, Row, Column or Grid. The direct children form the spatial navigation set;
only the container enters the Tab order. Arrow keys select eligible clickable
children, Enter activates them and Tab moves to the next group member. `Ui::focus`
can select a uniquely keyed direct child. Hidden, disabled and `focusable(false)`
children are excluded. Removing the modifier restores native flags and normal
preorder membership. Empty grids are excluded from the group.

Navigation is limited to direct children. Nested grid scopes, modal scopes inside
a grid, and Pinyin private keyboard targets inside a grid return `InvalidProperty`.
Place independent grids in sibling containers and dialogs in `App::overlay`.

With `input-keypad`, `View::modal(true)` restricts focus to the last visible,
enabled modal subtree in view-then-overlay preorder. Nested scopes restore the
previous scope and focus on close. Restoration uses mounted identity, including
auto-keyed nodes, and restores editing mode only if that identity remains eligible;
otherwise native group order supplies a fallback. Recreating a node with the same
key does not revive its previous identity. The marker traps keyboard/encoder focus;
pointer interception requires a backdrop. `Dialog::view` supplies both.

All focus behavior still requires input binding or `Ui::enable_focus()`.
Enabling features or constructing a modal/grid descriptor alone does not activate
focus on existing touch-only screens.

## Capability gallery

```shell
cargo run -p rs_lvgl_ui --example capabilities --features capability-gallery
```

The SDL window shows styles/motion, Canvas, QR/barcode, GIF/Lottie, CJK/Pinyin,
application-supplied file entries, modal focus and native page transitions.
Use Tab, arrows and Enter, or the mouse. The Snapshot action captures an owned
image in memory and reports its dimensions. Quit releases screens and input devices
before deleting the native display. `UI_FRAMES=900 UI_AUTORUN=1` runs a bounded
walkthrough with the same cleanup path. Closing the SDL title bar follows SDL's
native display-deletion path; the example avoids accessing stale UI handles.

## Lifecycle

Call `Ui::unmount()` before deleting the native display, before `rs_lvgl::deinit()`,
and before dropping the `Display` handle used to construct the `Ui`. Dropping a
`Ui` also deletes its root container, but it must not be the last live LVGL user
during display teardown. A display deletion requires all rendering and pending
flushes to finish first.

A reconcile error after validation (for example an LVGL allocation failure)
deletes the affected mounted tree. The next update recreates it from `App::view`.
Structural and range validation errors precede mutation; native media decoders
can return `InvalidProperty` after creation, with the same partial-tree cleanup.

## Raw escape

`raw` creates an opaque native subtree. The reconciler does not inspect or
reconcile its children, and its callbacks and deletion belong to the raw widget
implementation. The factory is `unsafe`; it must return a live direct child of
the supplied parent that LVGL deletes with the mounted subtree. A raw node has
no update hook and is never visited by `Ui::tick`.

## Control and chart depth

Use `range_slider`/`SliderRange`, textarea editing modifiers and `chart(ChartSpec)`
for the extended native paths. Charts support stable series, independent axes,
five presentations, cursors and immutable bounded history. The
[capability guide](../docs/ui-capability-depth.md) specifies validation, native
copying, history continuity, recovery, text units and construction costs.

## Custom widget lifecycle

`custom(widget, props)` mounts one native subtree. The `CustomWidget` associated
`Props` carries current application inputs; it is separate from animation time.

```rust
pub trait CustomWidget: 'static {
    type Props: 'static;
    fn validate(props: &Self::Props) -> Result<(), UiError>
        where Self: Sized { Ok(()) }
    fn create(&mut self, parent: &mut Obj<'_>, props: &Self::Props)
        -> Result<CustomObject, UiError>;
    fn apply_props(&mut self, object: &mut CustomObject, props: &Self::Props)
        -> Result<(), UiError>;
    fn tick(&mut self, object: &mut CustomObject, elapsed_ms: u32)
        -> Result<(), UiError> { Ok(()) }
    fn delete(&mut self, object: &mut CustomObject);
}
```

Validation is pure and precedes native mutation. Mount calls `create` and then
`apply_props`. The same key and concrete widget type retain the mounted instance
and receive every incoming Props value, including equal values. The unused new
widget instance drops. Key or concrete type changes replace the subtree.
`Ui::tick` invokes only `tick`; it does not rebuild views or apply properties.
A tick error stops the walk with the tree mounted.

`CustomObject::obj()` returns a hook-scoped borrowed Obj, `raw()` exposes its
native pointer, and `invalidate()` requests drawing. Hooks run on one UI thread,
mutate only their subtree and must not delete its root or reenter Ui. Native
callbacks enqueue messages through explicit node handlers and must not unwind.
A create error must clean up its own partial objects and has no delete hook.

Properties are separately boxed at stable addresses. A successful property apply
must retire native references to previous properties. A partial failure retains
both old and incoming properties until deletion. `delete` runs exactly once for
successful creation while the native root is live; widget and backing data remain
live through native deletion callbacks and drop afterwards. This also applies to
initial apply failure, later-sibling failure and unmount. Release external
registrations in the hook without releasing backing still referenced by C.

See the [custom property contract](../docs/ui-capability-depth.md#custom-properties-animation-and-deletion)
and [runnable depth recipe](../.agents/skills/rs-lvgl-ui/references/capability-depth.rs).
There is no old one-argument constructor or time-based `update` hook.

## API contracts

### Styles and actions

Use `.padding(12).gap(8).width(percent(100))` directly on a view. Use `style()`
for shared and part/state patches. Property getters use a `_value` suffix.
Application implementations declare `type Action = FanSettingsAction`, handle
an `action` in `update`, and return `View<FanSettingsAction>`. Style precedence,
theme semantics and memory boundaries are defined in
[the style and action guide](../docs/ui-styles.md).

### Function constructors

Import `rs_lvgl_ui::prelude::*`, or import the functions and types explicitly
from the crate root. Construct views with functions such as `label(text)` and
return `View<FanSettingsAction>`. `View<M>` is an alias of the `Node<M>`
descriptor, so modifiers, `.map`, keys and ownership retain their behavior.

Layouts accept their children directly: `row([first, second])`,
`column(items.iter().map(item_view))`, and `grid(columns, rows, children)`.
Use an empty array for an empty row or column. `.child` and `.children` remain
available for incremental assembly. `container()` remains a plain container, and
`tabview(tabs, active)` / `tileview(tiles, active)` use the existing child
builders for their pages. Optional functions keep their existing feature gates;
`raw(factory)` still requires `unsafe` and its documented lifetime obligations.

### Native values and validation

- `CustomObject::new` is `unsafe`. Wrap the call in `unsafe { .. }` and
  uphold its `# Safety` contract (return the handle from `create`; do not keep
  a second handle or the raw pointer past `delete`).
- `ImageSource::Raw` holds `RawImage`. Build raw
  sources with `ImageSource::from_raw`; read the pointer with
  `RawImage::as_ptr`.
- An idle `Ui::drain` does not reconcile unless the UI is dirty. Call
  `Ui::mark_dirty()` (or `Ui::update`) after changing state outside messages.
- Different event handlers coexist; setting the same handler replaces it.
- LVGL objects are clickable by default; use `View::clickable(false)` to opt out.
- Plain containers and the root have no implicit card style. Labels inherit
  text color and font. Apply `Style::surface(theme)` for a themed surface.
- `background_opacity` changes only the background opacity, and `background` sets an opaque
  fill. Write `.background(color).background_opacity(opa)` for a translucent color.
- Duplicate `keyboard_id` values anywhere in the tree and invalid part styles
  are rejected with `UiError::InvalidProperty`.
- `WidgetKind` is `#[non_exhaustive]`; matches need a `_` arm.
- Controlled values follow the native widget: a user change the application
  does not accept is reverted on the next render instead of persisting.
- `App::overlay` defaults to `None`; return an overlay tree for dialogs and
  toasts. An inherent method with the same name shadows ordinary method calls
  to the trait method.
- The `components` feature is on by default. Builds with
  `--no-default-features` must add it to keep `rs_lvgl_ui::components`.
- `--no-default-features` disables the optional widgets and the
  non-default fonts. Add `widgets-all` and `fonts-vendored` (or the individual
  `widget-<name>`/`font-montserrat-<size>` features) to select the required
  set. Without `font-montserrat-28`, `Font::montserrat_28` does not exist and
  the built-in themes use Montserrat 14 for titles.
- `Style::plain()` does not set `offset` or `floating`. An unset `floating`
  clears `LV_OBJ_FLAG_FLOATING` on mounted nodes; set it through
  `Style::floating` rather than through raw LVGL calls.

## Examples and tests

The [host validation guide](https://github.com/umbrella22/rs_lvgl/blob/main/docs/testing.md) describes the supported matrix,
native example audit and strict Rust/LVGL heap accounting. Run the leak harness
through `python3 scripts/check-ui-leaks.py`; running its opt-in test with the
default CLIB allocator fails because that allocator's monitor is unobservable.
This measurement covers repeated lifecycles after one declared priming cycle,
with explicit cleanup of LVGL's global radius-mask cache. Third-party libc/C++
allocations require separate instrumentation.

```sh
cargo run -p rs_lvgl_ui --example settings
GALLERY_FRAMES=300 cargo run -p rs_lvgl_ui --example gallery --features simulator
DEMO_FRAMES=240 cargo run -p rs_lvgl_ui --example widgets_demo --features simulator
COMPONENTS_FRAMES=240 cargo run -p rs_lvgl_ui --example components --features simulator
cargo test -p rs_lvgl_ui -- --test-threads=1
cargo check -p rs_lvgl_ui --no-default-features --features alloc
cargo check -p rs_lvgl_ui --no-default-features --features alloc,widget-slider
cargo check -p rs_lvgl_ui --target riscv32imafc-unknown-none-elf \
  --no-default-features --features alloc
```

Cross-compiling needs a RISC-V GCC and its newlib headers. `cc-rs` accepts a
toolchain whose prefix differs from the Rust target name through `CC_<target>`
and `AR_<target>` (with `-` replaced by `_`), and bindgen finds newlib headers
through `LVGL_SYSROOT`:

```sh
export CC_riscv32imafc_unknown_none_elf=riscv64-unknown-elf-gcc
export AR_riscv32imafc_unknown_none_elf=riscv64-unknown-elf-ar
export LVGL_SYSROOT="$(riscv64-unknown-elf-gcc -print-sysroot)"
```

Host tests use a memory display and run serially because LVGL owns global native
state. The gallery uses LVGL's native SDL2 backend, so SDL events are handled in
C and are unaffected by SDL2-compat/SDL3 event-code differences in the Rust
`sdl2` bindings. The crate has no Rust `sdl2` dependency at all. Set
`GALLERY_FRAMES` for a bounded, non-interactive smoke run.

Run the example audit from the repository root (Python 3 and SDL2 required):

```sh
python3 scripts/check-ui-examples.py --artifacts target/ui-audit
# Add --locked --offline when using an existing resolved lock and local cache.
# Headless Linux:
xvfb-run -a python3 scripts/check-ui-examples.py --artifacts target/ui-audit
```

This builds the focused examples and galleries, runs serial regressions against
their actual views, and performs bounded native runs, including every focused
example, each widgets-demo tab and the capability-gallery walkthrough. Tests check rendered focus rings on all four
sides, keyboard/modal focus restoration, pressed/disabled/checked behavior,
native pointer scrolling, keyed list identity, text keyboard binding, theme
changes, and queued updates during native window deletion. `images/` contains
PPM render diagnostics; focused examples also check content bounds and flat
button shadows in both themes.
`runs.json` and logs record each process result. Native
memory-display input tests and bounded SDL runs do not certify OS input delivery
or physical devices. The CI UI job runs these checks under Xvfb, tests combined
optional capabilities, and checks independent reduced feature selections.

The widgets demo updates LVGL's native theme alongside application tokens when
changing appearance or accent. Its retained raw calendar keeps native sizing
and inherits theme colors, so it follows later theme changes. Pointer-only
examples keep explicit keyboard focus disabled even when built with `input-keypad`.

SDL's title-bar close deletes the native display during event dispatch. The
examples detect that before draining queued UI updates and retain their existing
emergency exit without dropping stale Rust tree handles. Use Quit or a frame
limit to exercise normal unmount and resource teardown.

The `widgets_demo` example recreates LVGL's official widgets demo with typed
nodes and a raw calendar. The [component studio](https://github.com/umbrella22/rs_lvgl/blob/main/docs/component-studio.md)
lists widget coverage and interactions.

## Component studio

Run `cargo run -p rs_lvgl_ui --example studio --features showcase` for the complete
component studio. [Coverage and rendering](https://github.com/umbrella22/rs_lvgl/blob/main/docs/component-studio.md) lists its
eleven native pages and their acceptance checks.

## Source organization

The [source map](../docs/ui-source.md) describes the descriptor, runtime, native
widget and event modules, their shared helpers and the paths used to add or
maintain a widget. Public imports continue to come from the crate root or prelude.
