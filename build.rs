fn main() {
    tauri_build::build();
    println!("cargo:rerun-if-changed=vendor/pawnio/PawnIOLib.dll");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let profile = out
        .ancestors()
        .find(|p| {
            p.file_name()
                .is_some_and(|v| v == "debug" || v == "release")
        })
        .unwrap();
    std::fs::copy("vendor/pawnio/PawnIOLib.dll", profile.join("PawnIOLib.dll")).unwrap();
}
