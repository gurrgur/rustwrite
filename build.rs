fn main() {
    println!("cargo:rerun-if-changed=src/ftshim.c");
    println!("cargo:rustc-check-cfg=cfg(rw_freetype)");
    match pkg_config::probe_library("freetype2") {
        Ok(lib) => {
            let mut build = cc::Build::new();
            build.file("src/ftshim.c").warnings(false);
            for path in &lib.include_paths {
                build.include(path);
            }
            build.compile("rwft");
            println!("cargo:rustc-cfg=rw_freetype");
        }
        Err(e) => {
            println!("cargo:warning=FreeType not found ({e}); glyphs stay unhinted");
        }
    }
}
