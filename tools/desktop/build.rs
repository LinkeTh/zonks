//! Tauri's build step: application context, the app manifest and
//! capabilities and, on Windows, the executable icons and manifests.
include!("src/command_names.rs");

fn main() {
    // The app manifest puts every app command under the ACL: only a window
    // a capability grants `allow-<command>` (`capabilities/`) may call it.
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("Tauri build step failed");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // Tauri links its generated resources into binaries only. The native
        // smoke example needs the same Common Controls v6 manifest, otherwise
        // Windows fails to load it with STATUS_ENTRYPOINT_NOT_FOUND (0xc0000139).
        let resource =
            std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("resource.rc");
        embed_resource::compile_for_examples(resource, embed_resource::NONE)
            .manifest_required()
            .expect("Cannot embed the Windows manifest in examples");
    }
}
