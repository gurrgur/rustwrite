# rustwrite

A Rust implementation of DirectWrite for Linux, with a FreeType interposer
that routes glyph rendering through rustwrite.

## Build

```sh
cargo build --release
```

Builds `target/release/libdwritecore.so`. To use it with wintype, set
`DWRITECORE_IMPL_PATH` to the library’s absolute path.

## Chromium on Linux

Chromium 159 defaults to Fontations for system fonts, even when linked to
system FreeType. Select FreeType and preload rustwrite's interposer:

```sh
cargo build --release -p rustwrite-ft
interposer/rustwrite-run chromium --enable-features=FontDataServiceLinux:typeface/Freetype
```

Quit existing Chromium processes first, or pass `--user-data-dir` with a
separate profile. This changes rendering for system fonts only; downloaded
web fonts still bypass the interposer.

## Relationship to the reference implementation

Pixel matching is calibrated against the stock Office Android `libdwritecore`
build that wintype vendors. That binary is used only as a test oracle; it is
not linked, loaded or shipped by this crate. The oracle tests are opt-in:

```sh
RUSTWRITE_ORACLE=/path/to/libdwritecore.so cargo test --test abi -- --ignored
```
