fn main() {
    // Vosk is linked from the prebuilt import library shipped in lib/windows/amd64.
    // The search path is set here (not in a binary crate) so that every binary
    // depending on jarvis-core (app, gui, cli) can link against it.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        let lib_path = std::path::Path::new(&manifest_dir)
            .join("..")
            .join("..")
            .join("lib")
            .join("windows")
            .join("amd64");

        println!("cargo:rustc-link-search=native={}", lib_path.display());
    }
    println!("cargo:rerun-if-changed=build.rs");
}
