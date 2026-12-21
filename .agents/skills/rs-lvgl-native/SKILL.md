---
name: rs-lvgl-native
description: Integrate or diagnose rs_lvgl_sys 0.9.0 with application lv_conf.h, custom C sources and fonts, feature projection and native rebuilds. Use for this vendored LVGL 9.6 provider, not as an external prebuilt LVGL or lightvgl-sys integration recipe.
---

# LVGL Rust Native Integration

## Identify the provider

Locate the resolved `rs_lvgl_sys` source and Cargo feature graph. This skill targets
the rs_lvgl 0.9.0 vendored LVGL 9.6.1 provider in `umbrella22/rs_lvgl`; other crates with
similar names have different configuration and ABI contracts. The source inputs
are `rs_lvgl_sys/build.rs`, `build_support/inputs.rs`, `vendor/include-9.6/lv_conf.h`
and `shims/`. Generated `bindings.rs` belongs to `OUT_DIR` and is not an edit target.
Recompile custom font inputs against LVGL 9.6.1; raw font descriptor literals
include `glyph_bitmap_len` (`0` retains the historical static-array behavior).

The build always compiles vendored LVGL. Do not add a second provider from an SDK,
assume a matching version proves ABI compatibility, or silently fall back from a
requested provider. External prebuilt linkage needs a separate design.

## Choose the narrow integration

For raw C calls, depend only on `rs_lvgl_sys`. Add `rs_lvgl` for imperative wrappers or
`rs_lvgl_ui` for typed composition only when the application needs them. Check whether
the checkout implementation is available through the chosen dependency; verify the
selected rs_lvgl release before using its UI API.

Use [the application-input recipe](references/application-inputs.md) when supplying
a configuration, C source or font. The header is authoritative. Cargo's explicit
widget/font/extension capabilities must agree with it; `minimal-config` does not
subtract capabilities from an application-owned header. Without an application
header, preserve the current vendored configuration and additive feature behavior.

## Trace configuration across the build

C compilation, target bindgen and the Rust public API must use the same effective
header, defines, alignment and target ABI. `rs_lvgl_sys` is both a normal and a build
dependency of `rs_lvgl`; those feature sets can differ. The wrapper generator must use
`DEP_LVGL_BINDINGS` and capability metadata from the linked normal dependency,
not a host build artifact found by scanning target directories.

Version 0.6.0 publishes `DEP_LVGL_LAYOUTS` from effective preprocessed target
macros. Its handwritten Flex/Grid wrappers follow that metadata independently.
Verify the resolved source and consumer header when disabling either layout.
The declarative UI uses Flex/Grid and requires their supported configuration.

Cargo watches application headers, transitive includes, extra C directories and
configuration environment inputs. Generated headers remain in their own `OUT_DIR`
and must not become new watched inputs. Rebuild tests need changed inputs and
same-directory recovery, not just a clean successful compilation.

For custom C functions, keep the unsafe boundary and document validity, retention
and callback unwinding. For fonts, use complete LVGL 9.6 descriptors with valid
static tables and callbacks; `Font::from_raw` cannot validate those obligations.
Native allocations must be released by their matching allocator. Default CLIB
monitor zeros do not establish leak freedom.

## Optional EmbedScope adapter

For host diagnostics, download the matching CLI ZIP or Inspector from [EmbedScope Releases](https://github.com/umbrella22/EmbedScope/releases/latest). Add the CLI directory to PATH. Cargo installation is an alternative when Rust is already installed.

Use default `escope-lvgl` with an application `TreeSource` to expose the application's
rs_lvgl 0.8 objects. When using `escope-lvgl 0.6/native`, inspect the resolved
Rust dependencies and match the application's `rs_lvgl_sys` 0.8 provider, source
and configuration. Matching version text does not unify path and
registry sources. Release diagnostic resources before UI-thread teardown.

Own the default-disabled `embedscope` feature in the application, gating optional dependencies, initialization, transport and buffers. `rs_lvgl_ui/diagnostics` supplies events only. `--release --features embedscope` retains diagnostics; production omits the application feature and verifies normal/build dependency graphs, final artifacts and installed device interfaces. Closing a Session is resource cleanup, not compile-time removal. See the [debugging guide](https://umbrella22.github.io/rs_lvgl_website/en/guide/embedscope.html).

## Validate the actual consumer

In this repository:

```sh
cargo test -p rs_lvgl_sys --test build_script -- --test-threads=1
python3 scripts/check-native-inputs.py
python3 scripts/check-layout-config.py
```

The native runner needs Python 3.12+, a native C compiler, libclang, Cargo and POSIX
process groups. It runs raw and typed consumers, private/transitive header edits,
C/font changes, conflicts, interruption/recovery, output isolation and an unpacked
crate. For lifecycle changes, also run the isolated double-heap suite through
`python3 scripts/check-ui-leaks.py`.

For a downstream project, verify its actual header, toolchain, native symbols and
feature graph. Use a dedicated target directory for experiments. Inspect runner
configuration before cross-target execution; hardware flashing, publishing and
remote changes require their own authorization. Keep dependency/tool absence,
compile success, native execution and physical-target acceptance distinct.
