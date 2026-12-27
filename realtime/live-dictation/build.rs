//! The app carries the version of the repository, not of its crate.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let file = std::path::Path::new("../../VERSION");
    let stated = std::fs::read_to_string(file)
        .ok()
        .map(|text| text.trim().to_owned())
        .filter(|version| !version.is_empty());
    if file.exists() {
        println!("cargo:rerun-if-changed={}", file.display());
    }
    let version =
        stated.unwrap_or_else(|| std::env::var("CARGO_PKG_VERSION").expect("cargo sets it"));
    println!("cargo:rustc-env=KWISPRX_VERSION={version}");
    // With `speech-core/transcribe-cpp` the tests are linked with its library, which
    // `speech-core` puts here.
    let is = |name: &str, value: &str| std::env::var(name).is_ok_and(|v| v == value);
    if is("CARGO_CFG_TARGET_OS", "macos") && is("PROFILE", "debug") {
        println!("cargo:rustc-link-arg=-Wl,-rpath,@executable_path/../../../../engine-lib");
    }
}
