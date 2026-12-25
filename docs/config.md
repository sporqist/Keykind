# config.json

[Deutsch](config_DE.md) · [Back to the README](../README.md)

Most settings are in the settings window. They are stored in `config.json`, which you can also edit by hand: next to `keykind.exe`, or in `%APPDATA%\Keykind\config.json` when the program folder isn't writable (as with an installation to `C:\Program Files`). After editing it by hand: Settings › About › "Reload config.json".

`config.json` has the following options:

- `"standaloneMode"`:
    - `true` (default): the Windows layout (e.g. QWERTZ) is replaced with the chosen layout. If the Windows layout is already Neo-related, Keykind leaves it alone and switches to extension mode.
    - `false`: with a Neo-related Windows layout Keykind switches to extension mode, with any other layout it switches off.
- `"standaloneLayout"`: the layout for standalone mode. Can also be chosen in the quick menu. "Mine" is the order of April 2022, which the Windows driver has too; "Mine (bis 2022)" is the one before.
- `"settingsVersion"`: written by Keykind, so it brings older settings up to date only once. Don't change it.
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
- `"startAtSignIn"`: whether Keykind starts for your account when you sign in (`true` or `false`). `null`: whatever was picked in the installer. Only for the installed version; starting Keykind yourself always works.
- `"debugLogRetentionDays"`: after how many days logs of the debug version are deleted.
- `"filterNeoModifiers"`:
    - `true` (default): in extension mode, programs don't see M3 and M4. Workaround for [this bug](https://git.neo-layout.org/neo/neo-layout/issues/510).
    - `false`: programs see M3 and M4, e.g. to assign their own shortcuts to them.
- `"oneHandedMode"`:
    - `"mirrorKey"`: scancode of the mirror key, the space bar (`39`) by default.
    - `"mirrorMap"`: which key is mirrored to which, by scancode: `"[original key]": "[mirrored key]"`. May need adjusting for ergonomic or matrix keyboards.

Layouts themselves live in `layouts.json`: see [Customizing layouts](layouts-json.md).
