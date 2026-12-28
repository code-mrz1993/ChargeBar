fn main() {
    cc::Build::new()
        .file("src/cocoa_ui.m")
        .flag("-fobjc-arc")
        .flag("-O2")
        .flag("-Wall")
        .flag("-Wextra")
        .compile("cocoa_ui");

    println!("cargo:rustc-link-lib=framework=Cocoa");
    println!("cargo:rerun-if-changed=src/cocoa_ui.m");
}
