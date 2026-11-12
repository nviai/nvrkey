//! Embeds the app icon in the exe. Only when building on Windows: a check from another OS has no
//! resource compiler and needs no icon.

fn main() {
    println!("cargo:rerun-if-changed=nvrkey.rc");
    println!("cargo:rerun-if-changed=../../assets/windows/nvrkey.ico");
    let target_windows = std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows");
    if target_windows && cfg!(windows) {
        embed_resource::compile("nvrkey.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("the icon resource compiles");
    }
}
