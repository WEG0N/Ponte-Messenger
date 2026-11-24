//! O manifesto do Windows (Common Controls v6) precisa estar em **todos** os executáveis que linkam o Tauri,
//! inclusive os binários de teste: sem ele, o teste falha ao iniciar com `STATUS_ENTRYPOINT_NOT_FOUND` (0xc0000139).
//! Por isso o manifesto padrão do tauri-build (que só vai para os binários) é trocado pelo mesmo arquivo,
//! embutido pelo linker em todos os alvos.

fn main() {
    let attrs = tauri_build::Attributes::new()
        .windows_attributes(tauri_build::WindowsAttributes::new_without_app_manifest());
    if let Err(e) = tauri_build::try_build(attrs) {
        panic!("tauri-build falhou: {e:#}");
    }

    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let manifest =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("windows-app-manifest.xml");
        println!("cargo:rerun-if-changed={}", manifest.display());
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg=/MANIFESTINPUT:{}", manifest.display());
    }
}
