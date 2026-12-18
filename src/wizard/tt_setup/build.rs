//! Embeds `tt_setup.manifest` in the Windows executable, so Windows runs
//! `tt_setup.exe` as the user who started it. Without a manifest, Windows'
//! installer detection reads "setup" in the name as an installer and asks for
//! administrator rights: a non-admin start fails with "The requested
//! operation requires elevation" (os error 740). That hit the hook and this
//! crate's own `cargo test`, whose test binary is `tt_setup-<hash>.exe`.
//!
//! MSVC's linker only; Linux and macOS have no such check, and the Windows
//! builds use MSVC (`.ci/build_wizard.py`).

fn main() {
    println!("cargo:rerun-if-changed=tt_setup.manifest");
    let windows = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    let msvc = std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    if windows && msvc {
        let dir = std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR");
        let manifest = std::path::Path::new(&dir).join("tt_setup.manifest");
        // `-bins` covers the test build of the binary too.
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}", manifest.display());
        // The file already says asInvoker; stop the linker adding its own.
        println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:NO");
    }
}
