# rustwrite

A from-scratch Rust implementation of the DirectWrite surface used by
[wintype](../wintype), producing a drop-in `libdwritecore.so` for Linux.

The first slice covers the path wintype's FreeType interposer uses:

- `DWriteCoreCreateFactory` / `DWriteCreateFactory` through `IDWriteFactory5`
- font file references, the local and in-memory font file loaders, and streams
- `IDWriteFontFace` metrics, cmap lookup, design metrics, outlines, and the
  rendering-mode recommendation
- `IDWriteRenderingParams` and `IDWriteGlyphRunAnalysis`
- a scanline coverage rasterizer for grayscale and ClearType alpha textures

Text layout, shaping, system font collections and font fallback are the next
slices. They are stubbed rather than faked.

## Build

```sh
cargo build --release
```

The result is `target/release/libdwritecore.so`. It exports the same five
symbols as wintype's shim:

```text
DWriteCoreCreateFactory
DWriteCreateFactory
DWriteCoreSetFeatureStagingCallback
DWrite10Velocity_SetFeatureStagingCallback
DWriteCoreShimGetLastLoadError
```

Point `DWRITECORE_IMPL_PATH` or `LD_LIBRARY_PATH` at it, or install it in place
of the stock file, to run wintype against it.

## Relationship to the reference implementation

Pixel matching is calibrated against the stock Office Android `libdwritecore`
build that wintype vendors. That binary is used only as a test oracle; it is
not linked, loaded or shipped by this crate. The oracle test is opt-in:

```sh
RUSTWRITE_ORACLE=/path/to/libdwritecore.so cargo test --test oracle -- --ignored
```
