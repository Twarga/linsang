fn main() {
    println!("cargo:rerun-if-changed=csrc/compat_math.c");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        cc::Build::new()
            .file("csrc/compat_math.c")
            .opt_level(2)
            .compile("linsang_compat_math");
        println!("cargo:rustc-link-arg-bin=linsangd=-Wl,--wrap=sinh");
        println!("cargo:rustc-link-arg-bin=linsangd=-Wl,--wrap=cosh");
    }
}
