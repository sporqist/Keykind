# Keykind – The Neo keyboard layout family on Windows

[**Hier klicken für Deutsch**](README_DE.md)

Keykind brings the [Neo keyboard layout](https://neo-layout.org/), its relatives and other layouts to Windows:

- **Neo family:** Neo, NeoQwertz, Bone, Noted, KOY, AdNW, Mine, [VOU](https://www.maximilian-schillinger.de/vou-layout.html), [3l](https://github.com/jackrosenthal/threelayout)
- **Other layouts:** Colemak, Colemak-DH (ANSI and ISO), Dvorak, Graphite, Canary, APTv3, Ergo-L
- **Other layouts with Neo's layers 3 to 6:** Colemak, Colemak-DH (ANSI and ISO), Dvorak, Graphite, Canary, APTv3

You can add more in `layouts.json` ([guide](docs/layouts-json.md)). Where the other layouts come from: [docs/layout-licences.md](docs/layout-licences.md).

There are two ways to use Keykind:

1. **Keykind only** (*standalone mode*): Keykind replaces the key presses of your normal layout (usually QWERTZ or QWERTY) with the chosen layout. Nothing else needs to be installed.
2. **With the Windows driver** (*extension mode*): a Neo driver such as kbdneo provides the layout, and Keykind adds what the driver can't do on its own (Capslock, navigation keys on layer 4, compose, ...). With the driver, Neo also works on the sign-in screen and in games. Keykind ships the drivers and installs them if you want.

![Keykind on-screen keyboard layer 1](docs/osk_screenshot.png "Keykind on-screen keyboard")

## Installation

1. Download `Keykind-Setup-<version>.msi` from the [releases page](https://github.com/sporqist/Keykind/releases/latest) and run it.
2. Choose the layout (Neo, NeoQwertz, Bone, 3l or Noted) and whether Keykind is for the whole PC or only for you. For the whole PC it starts with administrator rights at sign-in, so it also works in programs that run as administrator; only for you, it needs no administrator. More, also for silent installs: [docs/install.md](docs/install.md).
3. On the first start, Keykind guides you through four steps: layout, with or without the Windows driver, setup, try it out.

Keykind needs Windows 10 or 11. The settings window needs the Windows App Runtime, which current Windows versions include. Without it, `config.json` opens in an editor instead.

**Without installing:** there is also a ZIP file for each layout family. Unpack it, start `keykind.exe` and [add it to autostart](docs/autostart.md) if you like. If Keykind should run with administrator rights, unpack it to `C:\Program Files\Keykind`: when a program with administrator rights lives in a folder that any program can change, any program can replace its files and gain administrator rights that way. Keykind warns you in that case.

**Updates:** Keykind looks for new versions by itself, once a week by default. Under "Updates" in the settings you choose how often (never, daily, weekly, monthly) and what happens then: only tell you, download and ask, install at the next start, or install right away. Keykind only accepts a setup whose checksum is listed in the release.

**Uninstalling:** through "Apps" in the Windows settings. The uninstaller asks whether to keep your settings.

## Using Keykind

**Quick menu:** a click on the Keykind icon in the notification area of the taskbar (left or right click, or with the keyboard) opens the quick menu: a switch to turn Keykind on and off with its hotkey (`Shift+Pause` by default), layout choice, on-screen keyboard and one-handed mode, the active layer and Mod4 lock, settings and quit, and a line when an update is ready. While Keykind is paused, the header is yellow.

**Settings window:** all options, on pages for General, Layouts (with the Windows drivers), On-screen keyboard, Hotkeys, Blacklist, One-handed mode, Security and logs, Updates. Changes apply right away.

**On-screen keyboard** (`M3+F1` or from the quick menu): shows the active layer and pressed keys, finger zones in colour, light or dark to match Windows. You can type on it with the mouse, a finger or a pen, also with several fingers at once. It can move out of the mouse pointer's way (`M3+F2`) or let clicks go through to the window below (hold `Ctrl` to move it). ISO or ANSI, ortholinear, with or without number row and numpad, adjustable size and opacity. Screen readers read the keys aloud and can use the buttons.

## Features

- Capslock (both Shift keys) and Mod4 lock (both Mod4 keys)
- *All* dead keys and compose combinations. You can add your own: all `.module` files in the `compose/` folder are loaded at startup.
- Special compose sequences
    - Unicode input: `♫uu[codepoint hex]<space>` inserts a Unicode character. Example: `♫uu1f574<space>` → 🕴
    - Roman numerals: `♫rn[number]<space>` for lowercase, `♫RN[number]<space>` for uppercase numerals between 1 and 3999. Example: `♫rn1970<space>` → ⅿⅽⅿⅼⅹⅹ, `♫RN1970<space>` → ⅯⅭⅯⅬⅩⅩ
- One-handed mode: when it's on and the space bar is held, the keyboard is mirrored. Toggle it from the quick menu or with `M3+F10`.
- Blacklist: Keykind switches off in windows whose title matches the list (e.g. remote desktop, [virtual machines](docs/vm.md), some games).

In addition to the Windows driver:

- navigation keys on layer 4
- when the active Windows layout is Neo-related (`kbdneo.dll`, `kbdbone.dll`, `kbdgr2.dll`, `kbdkoy.dll`, ...), Keykind switches to extension mode by itself. Switching between layouts works as usual.
- better compatibility with Qt and GTK programs. Workaround for [this bug](https://git.neo-layout.org/neo/neo-layout/issues/510).
- the compose key `M3+Tab` no longer sends a Tab to the program. Workaround for [this bug](https://git.neo-layout.org/neo/neo-layout/issues/397).

## Privacy

Keykind contains no tracking. Its only connection to the internet is the update check at GitHub, which you can turn off in the settings. As with any page request, GitHub sees your IP address.

Everything else stays on your PC:

- The debug version `keykind_debug.exe` asks before it writes a log to `%LOCALAPPDATA%\Keykind\logs` and deletes it after a few days (adjustable). Keys that type text and window titles only appear as placeholders in it.
- The **key record** (Settings › Security and logs) keeps the key presses of the last few minutes in memory, without letters: only special keys, timing and the active layer. It helps with glitches like a layer that stays on. It is only written to disk when you click "Save and open".

## More

- [config.json](docs/config.md): every option, for editing the settings by hand
- [Customizing layouts](docs/layouts-json.md) in `layouts.json`
- [Virtual machines and remote desktop](docs/vm.md)
- [Building Keykind](docs/building.md)

# Licenses

Keykind is licensed under the GNU General Public License version 3 (see `COPYING`). It builds on [ReNeo](https://github.com/Rojetto/ReNeo) by Robert Heedt (Rojetto), also licensed under the GNU General Public License version 3, and has been developed further at [sporqist/Keykind](https://github.com/sporqist/Keykind) since September 2026. All changes are documented in the Git history.

Bundled third-party components:

- the Windows drivers (kbdneo and relatives) from the [Neo project](https://neo-layout.org), GNU General Public License version 3
- `keysymdef.h` from the X.Org project, license notice in the file
- `compose/en_US.module` from the X.Org project, more compose modules from the Neo project; of these, `compose/lang.module` (IPA) and `compose/cyrillic.module` are by aleχ, 2009, under [CC BY-SA 3.0 DE](https://creativecommons.org/licenses/by-sa/3.0/de/) (license notices in the files)
- Rust libraries under MIT, Apache-2.0, Unicode-3.0, Unlicense or Zlib, among them `windows`, `windows-reactor` (Microsoft), `serde`, `regex` and `fluent-bundle`. Every library with its license text is listed in `THIRD-PARTY-LICENSES.html` next to `keykind.exe`
