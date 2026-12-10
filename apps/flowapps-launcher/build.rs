//! Windows only: embed the app icon and version info (VERSIONINFO) into `flowapps-launcher.exe`.
//!
//! On every other target this does nothing. A missing resource compiler is a warning, so a
//! cross-compile from macOS or Linux still links, unless `FLOWAPPS_LAUNCHER_REQUIRE_WINRES=1` (set
//! by the release packaging) turns it into an error.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../assets/app-icon/flowapps-launcher.ico");
    println!("cargo:rerun-if-env-changed=FLOWAPPS_LAUNCHER_REQUIRE_WINRES");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // The exe's own imports come only from System32 (`LOAD_LIBRARY_SEARCH_SYSTEM32`), never its
    // folder: a per-user install's folder is writable by the person's programs. Checked on
    // Windows 11 with a planted `version.dll`. It doesn't cover DLLs that system DLLs load later,
    // which is why elevated work runs in `flowapps-launcher-helper` instead.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("../../assets/app-icon/flowapps-launcher.ico")
        .set("ProductName", "FlowApps")
        .set("FileDescription", "FlowApps")
        .set("CompanyName", "Learning Machines LLC")
        .set("LegalCopyright", "Copyright (c) the FlowApps authors. MIT OR Apache-2.0.")
        .set("OriginalFilename", "flowapps-launcher.exe")
        .set("InternalName", "flowapps-launcher");
    if let Err(e) = res.compile() {
        if std::env::var_os("FLOWAPPS_LAUNCHER_REQUIRE_WINRES").is_some() {
            println!("cargo:warning=embedding Windows resources failed: {e}");
            std::process::exit(1);
        }
        println!("cargo:warning=flowapps-launcher.exe built without icon/version resources: {e}");
    }
}
