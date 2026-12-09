fn main() {
    println!("cargo:rerun-if-changed=.windows/winmd/Microsoft.WPRControl.winmd");
    println!("cargo:rerun-if-changed=build.rs");

    let args = [
        "--in",
        "default",
        ".windows/winmd/Microsoft.WPRControl.winmd",
        "--out",
        "src/bindings.rs",
        "--filter",
        "Microsoft.WPRControl",
        "--flat",
        "--reference",
        "windows,skip-root,Windows",
    ];

    let warnings = windows_bindgen::bindgen(args);
    if !warnings.is_empty() {
        eprintln!("windows-bindgen warnings: {warnings}");
    }

    // `windows-bindgen` 0.62 emits the pre-0.100 `windows_core::Type::from_abi`
    // path; that helper is the free `windows_core::imp::from_abi` in the 0.100
    // generation. Rewrite it so the bindings build against the 0.101 runtime.
    let path = "src/bindings.rs";
    let source = std::fs::read_to_string(path).expect("read generated bindings");
    std::fs::write(
        path,
        source.replace(
            "windows_core::Type::from_abi",
            "windows_core::imp::from_abi",
        ),
    )
    .expect("write generated bindings");
}
