//! Links the resources (res/keykind.rc: program and tray icons, manifest with DPI awareness; the old ReNeo D build
//! includes the same file through res/reneo.rc). The compiled res/keykind.res is tracked, so no resource compiler is
//! needed to build.

use std::path::Path;

fn main() {
    let res = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../res/keykind.res");
    println!("cargo:rerun-if-changed={}", res.display());
    // Version shown in the tray menu, set by the release workflow
    println!("cargo:rerun-if-env-changed=KEYKIND_VERSION");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // link.exe takes .res files as input
        println!("cargo:rustc-link-arg-bins={}", res.display());
    }
}
