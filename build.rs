fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    if std::env::var("PROFILE").as_deref() == Ok("release") {
        let windows =
            tauri_build::WindowsAttributes::new().app_manifest(include_str!("app.manifest"));
        tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows))
            .expect("Falha ao configurar o aplicativo Windows");
    } else {
        tauri_build::build();
    }
    println!("cargo:rerun-if-changed=vendor/pawnio/PawnIOLib.dll");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let profile = out
        .ancestors()
        .find(|p| {
            p.file_name()
                .is_some_and(|v| v == "debug" || v == "release")
        })
        .unwrap();
    let library = include_bytes!("vendor/pawnio/PawnIOLib.dll");
    let destination = profile.join("PawnIOLib.dll");
    // A running portable instance can hold the DLL open. An identical copy
    // already satisfies the build; do not try to overwrite the loaded file.
    if std::fs::read(&destination).ok().as_deref() != Some(library.as_slice()) {
        std::fs::copy("vendor/pawnio/PawnIOLib.dll", destination).unwrap();
    }
}
