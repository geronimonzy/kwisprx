//! With `transcribe-cpp`, gathers the native libraries `kwisprx-engine` needs into
//! `<target>/<profile>/engine-lib`, under the names the loader asks for, for the installer.

use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let Some(libraries) = env::var_os("DEP_TRANSCRIBE_CPP_RUNTIME_DIR") else {
        return;
    };
    // In the app the libraries are in `Frameworks`; in a build directory, in `engine-lib`.
    if env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "macos") {
        for place in ["../Frameworks", "engine-lib"] {
            println!("cargo:rustc-link-arg=-Wl,-rpath,@executable_path/{place}");
        }
        // Tests run from `build/<package>/<hash>/out`. In the app this would lead out of it.
        if env::var("PROFILE").is_ok_and(|profile| profile == "debug") {
            println!("cargo:rustc-link-arg=-Wl,-rpath,@executable_path/../../../../engine-lib");
        }
    }
    let out = env::var_os("OUT_DIR").expect("cargo sets OUT_DIR");
    let Some(profile) = Path::new(&out)
        .ancestors()
        .find(|p| p.ends_with("build"))
        .and_then(Path::parent)
    else {
        panic!("cannot tell the profile directory from {out:?}");
    };
    let to = profile.join("engine-lib");
    let _ = fs::remove_dir_all(&to);
    fs::create_dir_all(&to).expect("engine-lib");
    for entry in fs::read_dir(libraries).expect("the built libraries") {
        let entry = entry.expect("a directory entry");
        let name = entry.file_name();
        let text = name.to_string_lossy();
        let link = entry.file_type().expect("a file type").is_symlink();
        // A SONAME is the versioned link; a backend module is a plain file.
        if text.ends_with(".dll")
            || text.ends_with(".dylib")
            || (text.contains(".so.") && link)
            || (text.ends_with(".so") && !link)
        {
            fs::copy(entry.path(), to.join(&name)).expect("copy a library");
        }
    }
}
