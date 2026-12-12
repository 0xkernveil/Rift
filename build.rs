fn main() {
    println!("cargo:rerun-if-changed=native");
    cc::Build::new()
        .files(["native/App.m", "native/Desktop.m"])
        .flag("-fobjc-arc")
        .flag("-fblocks")
        .compile("rift_native");
    for framework in [
        "AppKit",
        "Foundation",
        "QuartzCore",
        "CoreGraphics",
        "Security",
    ] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }
}
