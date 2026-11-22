fn main() {
    println!("cargo:rerun-if-changed=src/ftshim.c");
    println!("cargo:rustc-check-cfg=cfg(rw_freetype)");
    // FreeType is only a comparison backend for development (RW_HINT=ft and
    // the interpreter cross-checks). Shipped builds never link it: the
    // FreeType interposer lives in the same process as FreeType and must
    // not call into it.
    if std::env::var_os("CARGO_FEATURE_FT_COMPARE").is_none() {
        return;
    }
    let lib = pkg_config::probe_library("freetype2").expect("ft-compare needs FreeType");
    let mut build = cc::Build::new();
    build.file("src/ftshim.c").warnings(false);
    for path in &lib.include_paths {
        build.include(path);
    }
    build.compile("rwft");
    println!("cargo:rustc-cfg=rw_freetype");
}
