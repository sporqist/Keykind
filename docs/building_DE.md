# Keykind bauen

[English](building.md) · [Zurück zur README](../README_DE.md)

Keykind ist in Rust geschrieben (Workspace mit vier Crates):

- `crates/keykind-core`: alles, was sich ohne Windows testen lässt: Layouts, Compose, Einstellungen, Texte (Fluent-Dateien in `locales/`) und die Tastenlogik.
- `crates/keykind-win`: `keykind.exe` mit Tastatur-Hook, Schnellmenü, Bildschirmtastatur (Direct2D), Treiberverwaltung und Updates.
- `crates/keykind-settings`: das Einstellungsfenster, WinUI 3 über Microsofts `windows-reactor`, als eigenes Programm.
- `crates/keykind-install-helper`: die Schritte des Installers, die Windows Installer nicht selbst kann. Steckt nur in der MSI.

Gebaut wird mit `cargo build`, getestet mit `cargo test`. Das Feature `file-log` baut die Debugversion `keykind_debug.exe`: Nach Nachfrage schreibt sie ein Protokoll, das gefahrlos in Fehlerberichten geteilt werden kann, weil getippter Text darin nur als Platzhalter steht. `cargo test -p keykind-win --features file-log` prüft das.

`scripts/package-rust.ps1 -Msi` baut die ZIP-Dateien und mit [WiX 7](https://wixtoolset.org/) (`dotnet tool install --global wix --version 7.0.0`) den Installer. `scripts/test-msi.ps1` installiert und entfernt ihn wirklich und läuft nur in der CI. Dazu baut `scripts/build-drivers.ps1` die Windows-Treiber, aus einem Checkout des [Neo-Repositorys](https://git.neo-layout.org/neo/neo-layout), angegeben mit `-NeoLayout <Pfad>` (Standard `../neo-layout`); dafür braucht es Visual Studio mit den C++-Werkzeugen für x64, x86 und ARM64. `scripts/get-neo-layout.ps1` legt diesen Checkout an, mit dem Commit aus `drivers/neo-layout.json`; `-Drivers <Pfad>` nimmt schon gebaute Treiber. Jedes Paket enthält die Treiber, und der Build bricht ab, wenn einer fehlt. Gleicher Quelltext und gleiche Compiler-Version ergeben gleiche Dateien; eine andere Compiler-Version ergibt andere Dateien mit demselben Layout.

Die ARM64-Version (`-Arch arm64`) wird bisher nur gebaut, nicht auf ARM-Hardware getestet.

Der Vorgänger, ReNeo in D, liegt auf dem Branch `modernize`. Kommentare wie „ported from source/app.d“ beziehen sich darauf.

## Release

Kommt ein Tag nach dem Schema `v*` im Repository an, baut eine GitHub Action ZIP-Dateien, Installer und `SHA256SUMS` und legt einen Release-Entwurf an, der dann von Hand freigegeben wird.
