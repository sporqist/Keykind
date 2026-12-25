# Building Keykind

[Deutsch](building_DE.md) · [Back to the README](../README.md)

Keykind is written in Rust (a workspace of four crates):

- `crates/keykind-core`: everything that can be tested without Windows: layouts, compose, settings, texts (Fluent files in `locales/`) and the key handling logic.
- `crates/keykind-win`: `keykind.exe` with the keyboard hook, quick menu, on-screen keyboard (Direct2D), driver management and updates.
- `crates/keykind-settings`: the settings window, WinUI 3 through Microsoft's `windows-reactor`, as a separate program.
- `crates/keykind-install-helper`: the steps of the installer that Windows Installer can't do itself. Only inside the MSI.

Build with `cargo build`, test with `cargo test`. The `file-log` feature builds the debug version `keykind_debug.exe`: after asking, it writes a log that can be shared safely in bug reports, because typed text only appears as placeholders. `cargo test -p keykind-win --features file-log` checks this.

`scripts/package-rust.ps1 -Msi` builds the ZIP files and, with [WiX 7](https://wixtoolset.org/) (`dotnet tool install --global wix --version 7.0.0`), the installer. `scripts/test-msi.ps1` installs and removes it for real and only runs in CI. It also builds the Windows drivers with `scripts/build-drivers.ps1`, from a checkout of the [Neo repository](https://git.neo-layout.org/neo/neo-layout) given with `-NeoLayout <path>` (default `../neo-layout`); this needs Visual Studio with the C++ tools for x64, x86 and ARM64. `scripts/get-neo-layout.ps1` makes that checkout, at the commit in `drivers/neo-layout.json`; `-Drivers <path>` takes drivers that are built already. Every package contains the drivers, and the build stops if one is missing. The same source and the same compiler version give the same files; another compiler version gives different files with the same layout.

The ARM64 version (`-Arch arm64`) is built but not yet tested on ARM hardware.

The predecessor, ReNeo in D, is on the branch `modernize`. Comments such as "ported from source/app.d" refer to it.

## Release

When a tag matching `v*` reaches the repository, a GitHub Action builds the ZIP files, installers and `SHA256SUMS` and creates a draft release, which is then published by hand.
