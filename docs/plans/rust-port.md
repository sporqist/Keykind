# Rust port

**Status: in-flight** (started 2026-09-30)

ReNeo is ported from D to Rust. The Rust version has been the daily driver since 2026-10-05; on 2026-12-24 the D
version was removed from this branch. It stays on the branch `modernize`, where `source/` paths below point.
On 2026-10-15 the Rust version was renamed to Keykind (crates `keykind-*`, `keykind.exe`); the D version stays ReNeo.

Both versions read the same data files: `layouts.json`, `compose/*.module` / `*.remove`, `keysymdef.h`,
`config.json`. The D implementation and its tests (`source/tests.d`) are the behavioural reference: when the
two disagree and the plan doesn't say otherwise, the D behaviour wins.

## Crates

- `crates/keykind-core`: everything that can be tested without Windows. Keysyms, layouts, compose, settings
  (config.json), texts (Fluent files in `locales/`, compiled in; translators edit those, e.g. through Weblate), and
  the key handling engine as a state machine: physical key events in, output actions out. Platform queries
  (native layout lookups, Capslock state) go through the `Platform` trait so tests can fake them.
- `crates/keykind-win`: the Windows side. Keyboard hook thread, input injection, layout detection, tray, OSK,
  config, logging. Uses `windows` 0.62. The hook runs on its own thread (`hook.rs`), which owns the engine; the
  UI thread (`app.rs`: tray, menu, hotkeys) sends it commands, gets posted notices, and reads what it shows from
  atomics. The `file-log` feature builds the debug version shipped with releases (D's `debug-log` build type).
  `build.rs` links the tracked `res/keykind.res` (icons, manifest).

## Invariants

- **The hook path doesn't allocate, block or panic.** (Debug builds and `file-log` builds format log lines in the
  hook, like the D version; release builds compile logging out.) Windows silently removes low-level hooks that exceed
  `LowLevelHooksTimeout`. The engine works on pre-sized buffers; anything slow (OSK redraw, tray updates,
  config writes) is posted to the UI thread.
- **Injected input passes untouched.** Like the D version, the hook ignores all injected events: Keykind's own, and
  those of other programs (e.g. a password manager's auto-type), which must not be remapped. Keykind's own events
  additionally carry a marker in `dwExtraInfo`, so logs can tell them apart.
- **Logs never contain typed text.** Same rule as the D version's `debugWritelnPrivate`, see the D
  `source/logging.d`. Tested with `cargo test -p keykind-win --features file-log`.
- **License: GPL-3.0**, like the D version. Every dependency must be GPL-3.0 compatible.

## Standing rules

- GPL-3.0 and dependencies compatible with it only. Keykind is never sold.
- Colours Keykind defines itself (OSK, icons, website, finger zones) are written in OKLCH. Colours of the platform
  (accent, backgrounds, text, Acrylic and Mica tints) come from the platform at run time and are never copied. One
  exception (pick S3 A, 2026-12-24): values the platform has no interface for are measured once and stored with the
  system version they came from. Accent, light or dark, high contrast and fonts always stay live.
- Plain, human wording in every text (canvas thread 62161282): say what happens, no system phrasing, no filler.
- UI proposals go on the canvas (link under "Streams") first; decisions are picked on the review page.

## Deliberate deviations from the D version

- Native layout tables are built once per input locale (`native.rs`) instead of calling `VkKeyScanEx` and
  `ToUnicodeEx` on every key press. `ToUnicodeEx` gets the flag that keeps the keyboard state, so dead keys need no
  second call.
- Characters that need Ctrl alone (control characters such as U+007F from Ctrl+Backspace) are sent as Unicode: the
  D version sent the key without Ctrl, which produced the wrong character.
- Layout driver names are compared ignoring case (the registry has e.g. `KBDGR.DLL`).
- The driver name lookup activates the input locale only for the hook thread, not the whole process.
- Window titles for the blacklist are read with `InternalGetWindowText`, which never sends a message to a possibly
  hanging window. Blacklist patterns use the `regex` crate (linear time) instead of D's `std.regex`.
- Hotkeys also accept letters and digits ("Win+A"); D only accepted names of its `VKEY` enum.
- config.json keeps the key order of config.default.json when it's written back.
- The quick menu is built from the hook's status each time it opens, instead of patching item texts.
- OSK: the light accent for held modifiers is #057a8c instead of the design's #06889c (white labels need 4.5:1).
  The numpad is hidden by default (config.default.json, shared with D). "osk" gains optional "appearance" and
  "homeMark"; "theme" keeps its D values, the coloured ones mean finger zones.

## UI

Decided 2026-10-04: native UI on every platform, never imitate the platform. Changed 2026-10-21 (review picks U1
and U4, reneo-docs `process/decisions.md`): the quick menu and the Linux UI get Keykind's own design, the same on every
OS, because a native WinUI quick menu would cost ~67 MB more memory. Runde 5
(2026-10-21): everything gets the own design, the settings window too (V1), drawn by our own code: shared controls,
layout and AccessKit tree, one small painter and window glue per OS (V2). The WinUI settings window ships until the
new one passes screen-reader and keyboard tests; then the Windows App Runtime dependency goes. Runde 7 (2026-10-21,
X1 A, X2 B): the user wrote "the current flip up menu is beautiful the way it is. I'd love to get a native look on
all os's." Every window except the OSK keeps Keykind's own layout and drawing code but takes each system's look
(material, font, colours, corner radii, switch shape), from a table of look values measured on that system. Windows
keeps today's quick menu. This replaces Runde 5's "same design on every OS". Runde 6: the system's material where it
has one, solid on Linux (W1 B); the system's title bar and frame for the settings window (W2 A); Wayland first, X11
later (W3 B); our own screen-reader checklist before WinUI goes (W4 A). Spec: reneo-docs `ui/SPEC.md`. Open: how
the standing rule on platform colours fits look values measured per system (`ui/SPEC.md` §12).

- **Windows:** the OSK is Win32 + Direct2D, since there is no native keyboard control. Its frameless window draws its
  own bar with smaller, larger, close and mode buttons; it keeps that bar (pick U6) and Keykind's teal for held keys
  (pick U5). The settings window is WinUI 3 through Microsoft's `windows-reactor` (a preview, pinned to an exact
  version). `keykind-settings/src/reveal.rs` works around WinUI showing a black window before its first frame; drop
  it once windows-rs #4530 / microsoft-ui-xaml#10259 are fixed.
- **Quick menu (tray flyout):** drawn with Direct2D in the Windows look (`keykind-win/src/flyout.rs`). It moves onto
  the shared UI layer unchanged in look and motion (X1); on macOS and Linux the same menu takes that system's look.
- **macOS:** the shared UI layer with AppKit window glue, the system title bar and blur; not specced in detail yet.
- **Linux:** the shared UI layer with its own Wayland glue, solid backgrounds, look values measured on GNOME and KDE;
  X11 after Wayland (W3 B). Typing: Keykind installs layout files by default, and an optional background service
  ("full mode") adds every feature (pick U3). Research: reneo-docs `linux/research-2026-10-21.md`.

What a UI shows is plain Rust in `keykind-core`, so every platform's UI reuses it: OSK labels and colours (the
platform passes in its own background), and the settings window's model and description (`keykind_core::settings`:
which settings exist, their keys, choices and ranges, the pages and the first start's steps). The settings window is
its own program: the key handling process never loads the WinUI runtime, and a crash there can't affect typing.

It needs the Windows App Runtime, which does not come with Windows: the installer checks for it and links
Microsoft's download (`installer/keykind.iss`), and without it the settings open as config.json in an editor.
Keykind uses the runtime framework-dependent instead of bundling it. Whether that keeps GPL-3.0's system library
exception applicable is open: the exception covers libraries that come with the operating system, and a runtime
downloaded separately may not count as one. So no public packages with the WinUI settings window (2026-12-24): CI
doesn't upload them, and the first release waits for Keykind's own settings window or a clear answer.

Known port task for macOS and Linux: the engine, layouts.json and the OSK use Windows set-1 scancodes as key codes
and Windows virtual-key codes as layout actions, and the output is `SendInput` batches. They stay the canonical
internal codes (layouts.json is shared with the D version); each platform needs mapping tables to its own key codes
and its own output, with Windows quirks (AltGr's fake LCtrl, shortcuts through the Windows layout) behind `Platform`
or flags.

## Streams

| ID | Scope | Status |
|---|---|---|
| port/01 | Workspace, this plan, CI job | landed |
| port/02 | Keysyms, layouts (loading and validation) | landed |
| port/03 | Compose: parser, tree, special modes | landed |
| port/04 | Engine: layers, modifiers, locks, Capslock, numpad fake shift, one-handed mode, forced modifiers | landed |
| port/05 | keykind-win: hook thread, injector, native layout tables, layout detection, watchdog, session recovery | landed |
| port/06 | Config (incl. `%APPDATA%` fallback), window blacklist, redacted logging, elevation check, DLL hardening (`SetDefaultDllDirectories`), localization | landed |
| port/07 | Tray: icon A states, native menu, tooltip, global hotkeys (`RegisterHotKey`), reload, open settings / log folder | landed |
| port/08 | Parity gate: all ported tests pass, one to two weeks of daily use, then Rust replaces D. Release ZIPs via `scripts/package-rust.ps1` (`Keykind_*.zip`; CI builds them but doesn't upload them, see "UI") | D removed 2026-12-24, no release yet |
| ui/01 | OSK, native per platform: Win32 + Direct2D (Mica, light/dark from Windows, finger zones, UI Automation per key, short layer fade) | landed |
| ui/02 | Settings window `crates/keykind-settings`: WinUI 3 via windows-reactor, separate process, changes applied right away | landed |
| ui/03 | Tray quick menu (flyout design B; every click opens it, the old tray menu is gone). Imitated with Direct2D, to move to native UI (see "UI") | landed |
| ui/04 | Auto-update (check, download, install; updates page) | landed |
| ui/05+ | Keyboards page (per-keyboard rules), more layouts and layer modules, learning mode, layout guide (specs in reneo-docs) | specced, not started |
| ui/mac | macOS: AppKit, input, OSK, tray, permissions, packaging | not specced |
| ui/linux | Linux: native toolkit, input (Wayland and X11), OSK window, tray, packaging (research: reneo-docs `linux/research-2026-10-21.md`) | not specced |
| ui/icon | A proper new program icon (today the tray tile, design A, stands in: res/keykind.ico). References in the Neo repository's `grafik/logos` (CC-BY-SA 3.0, attribution required): a gradient from Neo teal #06889c (our accent's origin) to #4aa44a with the white wordmark as one flowing line, matching icons for Bone and NeoQwertz. Ours should nod to that look without passing as the official Neo icon; the family icons could appear in the layout list, credited | not started |

Designs: [ReNeo UI designs](https://claude.ai/artifact/Nj2wCtn5fpKUXZLveUTv4g) (approved: icon A, quick menu B,
OSK Fluent light/dark with finger zones and numpad toggle, settings window, update notification).
