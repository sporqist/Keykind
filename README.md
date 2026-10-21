# Keykind – The Neo keyboard layout family on Windows

[**Hier klicken für Deutsch**](README_DE.md)

Keykind brings the [Neo keyboard layout](https://neo-layout.org/) and its relatives (Bone, NeoQwertz, KOY, AdNW, Mine, Noted, VOU, 3l) to Windows. There are two ways to use it:

1. **Keykind only** (*standalone mode*): Keykind replaces the key presses of your normal layout (usually QWERTZ or QWERTY) with the chosen Neo layout. Nothing else needs to be installed.
2. **With the Windows driver** (*extension mode*): a Neo driver such as kbdneo provides the layout, and Keykind adds what the driver can't do on its own (Capslock, navigation keys on layer 4, compose, ...). With the driver, Neo also works on the sign-in screen and in games. Keykind ships the drivers and installs them if you want.

![Keykind on-screen keyboard layer 1](docs/osk_screenshot.png "Keykind on-screen keyboard")

## Installation

1. Download `Keykind-Setup-<version>.exe` from the [releases page](https://github.com/sporqist/Keykind/releases/latest) and run it.
2. Choose the layout family (Neo, NeoQwertz, Bone, 3l or Noted). The setup installs to `C:\Program Files\Keykind` and starts Keykind with Windows, with administrator rights, so it also works in programs that run as administrator.
3. On the first start, Keykind guides you through four steps: layout, with or without the Windows driver, setup, try it out.

Keykind needs Windows 10 or 11. The settings window needs the Windows App Runtime, which current Windows versions include. Without it, `config.json` opens in an editor instead.

**Without installing:** there is also a ZIP file for each layout family. Unpack it, start `keykind.exe` and [add it to autostart](docs/autostart.md) if you like. If Keykind should run with administrator rights, unpack it to `C:\Program Files\Keykind`: when a program with administrator rights lives in a folder that any program can change, any program can replace its files and gain administrator rights that way. Keykind warns you in that case.

**Updates:** Keykind looks for new versions by itself, once a week by default. Under "Updates" in the settings you choose how often (never, daily, weekly, monthly) and what happens then: only tell you, download and ask, install at the next start, or install right away. Keykind only accepts a setup whose checksum is listed in the release.

**Uninstalling:** through "Apps" in the Windows settings. The uninstaller asks whether to keep your settings.

## Using Keykind

**Quick menu:** a click on the Keykind icon in the notification area of the taskbar (left or right click, or with the keyboard) opens the quick menu:

- a switch to turn Keykind on and off, with its hotkey below (`Shift+Pause` by default). While Keykind is paused, the header is yellow.
- layout choice, on-screen keyboard and one-handed mode
- the active layer and Mod4 lock
- settings and quit
- a line when an update is ready

**Settings window:** all options, on pages for General, Layouts (with the Windows drivers), On-screen keyboard, Hotkeys, Blacklist, One-handed mode, Security and logs, Updates. Changes apply right away.

**On-screen keyboard** (`M3+F1` or from the quick menu):

- shows the active layer and pressed keys, finger zones in colour, light or dark to match Windows
- **Tap to type**: type with the mouse, a finger or a pen, also with several fingers at once
- **Move away** (`M3+F2`): moves out of the mouse pointer's way so it doesn't cover anything
- **Click-through**: clicks go through the keyboard to the window below. Hold `Ctrl` to move it.
- adjustable opacity, also when Windows' transparency effects are off
- ISO or ANSI, ortholinear (straight columns), with or without number row and numpad
- larger and smaller with buttons; position and size are kept
- screen readers read the keys aloud and can use the buttons

## Features

- Layouts *Neo*, *Bone*, *NeoQwertz*, *Mine*, *AdNW*, *KOY*, [*VOU*](https://www.maximilian-schillinger.de/vou-layout.html), [*3l*](https://github.com/jackrosenthal/threelayout), *Noted*; more can be added in `layouts.json`
- Capslock (both Shift keys) and Mod4 lock (both Mod4 keys)
- *All* dead keys and compose combinations. You can add your own: all `.module` files in the `compose/` folder are loaded at startup.
- Special compose sequences
    - Unicode input: `♫uu[codepoint hex]<space>` inserts a Unicode character. Example: `♫uu1f574<space>` → 🕴
    - Roman numerals: `♫rn[number]<space>` for lowercase, `♫RN[number]<space>` for uppercase numerals between 1 and 3999. Example: `♫rn1970<space>` → ⅿⅽⅿⅼⅹⅹ, `♫RN1970<space>` → ⅯⅭⅯⅬⅩⅩ
- One-handed mode: when it's on and the space bar is held, the keyboard is mirrored. Toggle it from the quick menu or with `M3+F10`.
- Blacklist: Keykind switches off in windows whose title matches the list (e.g. remote desktop, virtual machines, some games).

In addition to the Windows driver:

- navigation keys on layer 4
- when the active Windows layout is Neo-related (`kbdneo.dll`, `kbdbone.dll`, `kbdgr2.dll`, `kbdkoy.dll`, ...), Keykind switches to extension mode by itself. Switching between layouts works as usual.
- better compatibility with Qt and GTK programs. Workaround for [this bug](https://git.neo-layout.org/neo/neo-layout/issues/510).
- the compose key `M3+Tab` no longer sends a Tab to the program. Workaround for [this bug](https://git.neo-layout.org/neo/neo-layout/issues/397).

## Privacy

Keykind contains no tracking. Its only connection to the internet is the update check at GitHub, which you can turn off in the settings. As with any page request, GitHub sees your IP address.

Everything else stays on your PC:

- `keykind.exe` writes no log. The debug version `keykind_debug.exe` asks before it writes one to `%LOCALAPPDATA%\Keykind\logs` and deletes it after a few days (adjustable). Keys that type text and window titles only appear as placeholders in it.
- The **key record** (Settings › Security and logs) keeps the key presses of the last few minutes in memory, without letters: only special keys, timing and the active layer. It helps with glitches like a layer that stays on. It is only written to disk when you click "Save and open".

## Configuration

Most settings are in the settings window. They are stored in `config.json`, which you can also edit by hand: next to `keykind.exe`, or in `%APPDATA%\Keykind\config.json` when the program folder isn't writable (as with an installation to `C:\Program Files`). After editing it by hand: Settings › About › "Reload config.json".

`config.json` has the following options:

- `"standaloneMode"`:
    - `true` (default): the Windows layout (e.g. QWERTZ) is replaced with the chosen Neo layout. If the Windows layout is already Neo-related, Keykind leaves it alone and switches to extension mode.
    - `false`: with a Neo-related Windows layout Keykind switches to extension mode, with any other layout it switches off.
- `"standaloneLayout"`: the layout for standalone mode. Can also be chosen in the quick menu.
- `"language"`: `"german"` or `"english"`.
- `"updates"`:
    - `"check"`: `"never"`, `"daily"`, `"weekly"` (default) or `"monthly"`
    - `"action"`: `"notify"`, `"download"` (default: download and ask), `"installAtNextStart"` or `"installNow"`
- `"osk"` (on-screen keyboard):
    - `"numpad"`, `"numberRow"`: show the numpad and the number row
    - `"theme"`: `"ColorClassic"` or `"ColorGreen"` show finger zones, `"Grey"` and `"NeoBlue"` don't
    - `"appearance"`: `"system"` (default, like Windows), `"light"` or `"dark"`
    - `"layout"`: `"iso"` or `"ansi"`
    - `"ortholinear"`: keys in straight columns
    - `"opacity"`: from `0.2` to `1.0`
    - `"homeMark"`: marking of the e and n keys: `"bar"`, `"nub"`, `"ring"` or `"underline"`
    - `"modifierNames"`: `"standard"` (M3, M4, ...) or `"three"` (Sym, Cur)
- `"hotkeys"`: hotkeys such as `"Ctrl+Alt+F5"`, `"Shift+Alt+Key_A"` or `"Win+A"`. Allowed modifiers are `Shift`, `Ctrl`, `Alt`, `Win`. `null` means no hotkey.
    - `"toggleActivation"`: turn Keykind on and off
    - `"toggleOSK"`: open and close the on-screen keyboard. `M3+F1` always works as well.
    - `"toggleOskEvade"`: make the on-screen keyboard move away. `M3+F2` always works as well.
    - `"toggleOneHandedMode"`: one-handed mode. `M3+F10` always works as well.
- `"blacklist"`: each entry is a regular expression for the window title. Example for windows with "emacs" or "Virtual Machine Manager" in the title:
```
"blacklist": [
    { "windowTitle": "emacs" },
    { "windowTitle": "Virtual Machine Manager" }
]
```
- `"autoNumlock"`: turn Numlock on automatically. Keep it `true` for keyboards with a real numpad; on laptops with a numpad layer on the main keys it can be turned off with `false`.
- `"enableMod4Lock"`: allow Mod4 lock with `LM4+RM4`. Can be turned off to avoid switching it on by accident.
- `"warnUnprotectedInstallation"`: warn when Keykind runs with administrator rights but its files can be changed without them.
- `"debugLogRetentionDays"`: after how many days logs of the debug version are deleted.
- `"filterNeoModifiers"`:
    - `true` (default): in extension mode, programs don't see M3 and M4. Workaround for [this bug](https://git.neo-layout.org/neo/neo-layout/issues/510).
    - `false`: programs see M3 and M4, e.g. to assign their own shortcuts to them.
- `"oneHandedMode"`:
    - `"mirrorKey"`: scancode of the mirror key, the space bar (`39`) by default.
    - `"mirrorMap"`: which key is mirrored to which, by scancode: `"[original key]": "[mirrored key]"`. May need adjusting for ergonomic or matrix keyboards.

### Customizing layouts

Layouts can be changed and added in `layouts.json`. Each entry has these parameters:

- `"name"`: the layout's name as shown in the menu.
- `"dllName"` (optional): name of the matching driver DLL, if there is one.
- `"modifiers"`: scancodes of all modifiers, including the normal Windows modifiers. A `+` at the end sets the extended bit, e.g. `36+` for right Shift. Possible modifiers are `LShift`, `LCtrl`, `LAlt`, `LMod3`, `LMod4` (each also on the right) and `Mod5` to `Mod9`.
- `"layers"`: the modifier combination of each layer. Layers are checked in order; the first one that matches applies.
- `"capslockableKeys"`: scancodes affected by Capslock, usually all letters including "äöüß".
- `"map"`: the layout itself, an array per scancode with one entry per layer:
    - `"keysym"`: the key's X11 keysym, from `keysymdef.h` or as `U1234` for Unicode characters. Used for compose.
    - **Either** `"vk"`: a Windows virtual key, only for navigation and control keys.
    - **Or** `"char"`: the character the key types.
    - `"label"` (optional): label on the on-screen keyboard, otherwise `"char"` is shown.
    - `"mods"` (optional, only with `"vk"`): modifiers to press (`true`) or release (`false`). Example: `"mods": {"LCtrl": true, "LAlt": true}`. Possible are `LShift`, `RShift`, `LCtrl`, `RCtrl`, `LAlt`.

A workflow that works well for a new layout:

1. Copy an existing layout and rename it.
2. Reorder the lines of the letter keys (from scancode `0C`) so they read from top left to bottom right in keyboard order.
3. With block selection, copy the scancodes of an existing layout over the (now misordered) scancodes of the new one.
4. With block selection, copy layers 3 and 4 of an existing layout over layers 3 and 4 of the new one.
5. Adjust `modifiers` and `capslockableKeys` if needed.

This keeps layers 3 and 4 in place while the other layers follow the new letter arrangement.

This regex helps align the columns: `"[\dA-Fa-f]+\+?": *\[(\{.*?\}, *){5}\{`

# Virtual machines and remote desktop

As soon as operating systems run "inside" each other, alternative layouts almost always get tricky. VM programs and remote desktop clients behave differently, so there is no universal solution, only a basic rule and a few tested setups.

Basic rule: the *innermost* system handles the alternative layout, all outer systems run QWERTZ. For VMs that means QWERTZ on the host and the matching Neo driver in the guest; for remote desktop, QWERTZ locally and a Neo driver on the remote system.

If a program works better without Keykind, put it on the blacklist; Keykind then switches off there automatically.

## WSL with VcXsrv as X server

Use QWERTZ in Windows (without Keykind), then set the Neo layout in X11. For Neo the command is `setxkbmap de neo`; other layouts may need a matching xkbmap installed first.

## VirtualBox

Use QWERTZ on the host, then install a Neo driver (e.g. Keykind) in the guest.

## [Remote Desktop Manager](https://remotedesktopmanager.com/)

Here Keykind in standalone mode on the local system with QWERTZ on the remote system seems to work. At least letters and (non-Unicode) special characters arrive correctly.

# For developers

## Building

Keykind is written in Rust (a workspace of three crates):

- `crates/keykind-core`: everything that can be tested without Windows: layouts, compose, settings, texts (Fluent files in `locales/`) and the key handling logic.
- `crates/keykind-win`: `keykind.exe` with the keyboard hook, quick menu, on-screen keyboard (Direct2D), driver management and updates.
- `crates/keykind-settings`: the settings window, WinUI 3 through Microsoft's `windows-reactor`, as a separate program.

Build with `cargo build`, test with `cargo test`. The `file-log` feature builds the debug version `keykind_debug.exe`: after asking, it writes a log that can be shared safely in bug reports, because typed text only appears as placeholders. `cargo test -p keykind-win --features file-log` checks this.

`scripts/package-rust.ps1 -Installer` builds the ZIP files and, with [Inno Setup](https://jrsoftware.org/isinfo.php) (`iscc` on the PATH), the setup. With `-NeoLayout <path>` to a checkout of the [Neo repository](https://git.neo-layout.org/neo/neo-layout), `scripts/build-drivers.ps1` builds the Windows drivers too; this needs Visual Studio with the C++ tools for x64, x86 and ARM64. The drivers are built reproducibly: the same source gives the same files.

The ARM64 version (`-Arch arm64`) is built but not yet tested on ARM hardware.

The D version (`source/`) is the predecessor and serves as the reference for key handling behaviour.

## Release

When a tag matching `v*` reaches the repository, a GitHub Action builds the ZIP files, setups and `SHA256SUMS` and creates a draft release, which is then published by hand.

# Licenses

Keykind is licensed under the GNU General Public License version 3 (see `COPYING`). It builds on [ReNeo](https://github.com/Rojetto/ReNeo) by Robert Heedt (Rojetto), also licensed under the GNU General Public License version 3, and has been developed further at [sporqist/Keykind](https://github.com/sporqist/Keykind) since September 2026. All changes are documented in the Git history.

Bundled third-party components:

- the Windows drivers (kbdneo and relatives) from the [Neo project](https://neo-layout.org), GNU General Public License version 3
- `keysymdef.h` from the X.Org project, license notice in the file
- `compose/en_US.module` from the X.Org project, more compose modules from the Neo project; `compose/klingon*.module` by Dennis Heidsiek under CC-BY-SA 3.0 DE (license notices in the files)
- Rust libraries under MIT, Apache-2.0, Unicode-3.0 or Unlicense, among them `windows`, `windows-reactor` (Microsoft), `serde`, `regex` and `fluent-bundle`. Every library with its license text is listed in `THIRD-PARTY-LICENSES.html` next to `keykind.exe`
