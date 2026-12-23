# rs_lvgl_codegen

Build-time generation of Rust widget wrappers for `rs_lvgl`. The generator reads
bindgen source from the selected `rs_lvgl_sys` configuration and emits wrappers
for enabled widgets. Generated pointer-taking methods retain their unsafe API
boundary. This crate does not render UI or provide a second native LVGL provider.

The wrapper requires the linked target's `DEP_LVGL_BINDINGS` and capability
metadata. Edit generator or native inputs instead of `OUT_DIR/generated.rs`.
`CodeGen::from` parses syn 3 syntax. `generate()` returns a `Generation` with `tokens`,
`omissions` and the sorted target widget `inventory`. The build writes
`OUT_DIR/widget-api.txt` with native signatures, generated declarations,
handwritten markers and reasons for omissions. Run
`python3 scripts/check-widget-api.py` at the workspace root. Inspect any
diff before accepting new default and core baselines with `--write`. The wrapper build reports unsupported widget signatures
in `OUT_DIR/omitted-methods.txt`. C variadics are omitted. Audited copying
setters borrow a C string for the call. Retaining setters require static
storage and unreviewed string arguments require unsafe calls.

```sh
cargo test -p rs_lvgl_codegen
```

See the [workspace README](https://github.com/umbrella22/rs_lvgl/blob/main/README.md) for package roles and setup.
