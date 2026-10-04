# ReNeo – English texts
#
# Format: https://projectfluent.org/fluent/guide/
# Each line is "id = text". Placeholders like { $hotkey } are filled in by the program and
# must be kept. In menus, "&" marks the access key (underlined letter); access keys must be
# unique within one menu.

## Tray menu

menu-disable = &Deactivate
menu-enable = &Activate
menu-reload = &Reload
menu-choose-layout = &Layout
menu-quit = &Quit
menu-osk = &On-Screen Keyboard
menu-one-handed-mode = One-&Handed Mode
menu-open-settings = Open &settings (config.json)
menu-open-log-folder = Open log &folder
menu-layout-from-windows = Layout (selected in Windows)
menu-development-version = ReNeo (development build)

## Tray icon tooltip

tray-paused = paused
tray-resume-hint = { $hotkey } to resume
tray-bypassed = bypassed
tray-blacklisted = Window is on the blacklist
tray-no-neo-layout = No Neo layout selected in Windows
tray-standalone = Standalone
tray-extension = Extension for { $driver }
tray-mod4-lock = Mod4 lock on
tray-one-handed = One-handed mode on
tray-logging = Writing log

## On-screen keyboard

osk-layer = Layer { $layer }
osk-mod4-lock = Mod4-Lock
osk-close = Close on-screen keyboard
# Column headers above the number row, keep them short
finger-pinky = Pinky
finger-ring = Ring
finger-middle = Middle
finger-index = Index

## For screen readers: these are read aloud, so write them out in full

spoken-pinky = pinky
spoken-ring = ring finger
spoken-middle = middle finger
spoken-index = index finger
spoken-thumb = thumbs
spoken-left = left { $finger }
spoken-right = right { $finger }
spoken-held = held
key-shift = Shift
key-backspace = Backspace
key-enter = Enter
key-space = Space
key-tab = Tab

## Debug version log

log-consent-title = ReNeo debug version
log-consent =
    This is the debug version of ReNeo. It can write a diagnostic log for bug reports to:
    { $folder }

    The log is meant to be safe to share: keys that produce text, typed characters, compose input and window titles are replaced by placeholders. It still shows when and how many keys you pressed, and which modifiers and special keys you used.

    Log files are deleted after { $days ->
        [one] one day
       *[other] { $days } days
    }.

    Write a log?

## Security

warning-security = ReNeo security warning
warning-unprotected-installation =
    ReNeo runs with administrator rights, but its files can be changed without administrator rights:
    { $path }

    Any program you run could replace ReNeo's files or layouts and gain administrator rights at your next logon.

    Move ReNeo to a folder that only administrators can change, e.g. C:\Program Files\ReNeo. Your settings are then stored in %APPDATA%\ReNeo.

    If you accept the risk, set "warnUnprotectedInstallation" to false in config.json.

## Error messages

error-invalid-hotkey-modifier = Non-existent hotkey modifier '{ $modifier }'. Possible values are Shift, Ctrl, Alt, Win.
error-invalid-hotkey-key = Unknown hotkey key '{ $key }', e.g. Pause, F12 or A.
error-blacklist-must-contain-window-title = Blacklist entries must contain "windowTitle".
error-invalid-blacklist-pattern =
    Invalid blacklist pattern '{ $pattern }':
    { $error }
error-invalid-setting = Invalid setting "{ $setting }" in config.json.
error-occurred-while-starting =
    An error occurred while starting ReNeo:
    { $error }
error-while-initializing = Error during initialization
error-path-does-not-exist = { $path } does not exist.
error-while-parsing =
    Error while parsing { $file }.
    { $error }

## Settings window
settings-title = ReNeo settings
nav-general = General
nav-layouts = Layouts
nav-osk = On-screen keyboard
nav-hotkeys = Hotkeys
nav-blacklist = Blacklist
nav-one-handed = One-handed mode
nav-security = Security and logs
nav-about = About
settings-load-failed = The settings could not be loaded
settings-refused = Not applied
settings-applied = Saved to { $path } and applied by ReNeo.
settings-saved-not-running = Saved to { $path }. ReNeo is not running, the changes apply at its next start.
settings-mode = Mode
settings-mode-standalone = Standalone: ReNeo replaces the Windows layout (e.g. QWERTZ)
settings-mode-extension = Extension: only together with a Neo driver like kbdneo
settings-layout = Keyboard layout
settings-layout-note = In standalone mode, also in the tray menu
settings-language = Language
settings-language-note = For menus, messages and this window
settings-mod4-lock = Mod4 lock
settings-mod4-lock-note = Both Mod4 keys together lock layer 4
settings-auto-numlock = Turn on NumLock automatically
settings-auto-numlock-note = Turn off on laptops with a numpad inside the letter keys
settings-filter-neo = Hide Neo modifiers from programs
settings-filter-neo-note = Fixes problems in Qt and GTK programs
settings-layouts-intro = ReNeo knows these layouts. Custom layouts go into layouts.json in the program folder.
settings-layout-driver = Extension for the Windows driver { $driver }
settings-layout-no-driver = Standalone mode only
settings-appearance = Appearance
settings-appearance-system = Like Windows
settings-appearance-light = Light
settings-appearance-dark = Dark
settings-finger-zones = Finger zones
settings-finger-zones-note = Colour keys by the finger that types them
settings-home-mark = Marker on e and n
settings-home-mark-note = The keys with the tactile bump
settings-home-mark-nub = Short bar
settings-home-mark-bar = Bar at the bottom
settings-home-mark-ring = Ring
settings-home-mark-underline = Underlined
settings-numpad = Numpad
settings-number-row = Number row
settings-keyboard-shape = Keyboard shape
settings-shape-iso = ISO (large Enter key)
settings-shape-ansi = ANSI
settings-modifier-names = Modifier names
settings-modifier-names-standard = M3 and M4
settings-modifier-names-three = Sym and Cur (for 3l)
settings-hotkeys-intro = Leave empty for no hotkey. Examples: Shift+Pause, Ctrl+Alt+F12. Mod3+F1 (on-screen keyboard) and Mod3+F10 (one-handed mode) always work.
settings-hotkey-activation = Activate and deactivate
settings-hotkey-osk = On-screen keyboard
settings-hotkey-one-handed = One-handed mode
settings-blacklist-intro = ReNeo is off in windows whose title matches one of these patterns. Patterns are regular expressions.
settings-blacklist-placeholder = e.g. ^Remote Desktop
settings-blacklist-add = Add
settings-blacklist-remove = Remove
settings-blacklist-empty = No entries
settings-one-handed-intro = Hold the space bar to mirror the keyboard, so one hand reaches all keys. Switch it on and off with Mod3+F10 or in the tray menu. The mirror key and the mapping are in config.json under "oneHandedMode".
settings-warn-unprotected = Warn about an unprotected installation
settings-warn-unprotected-note = When ReNeo runs with administrator rights from a folder any program can change
settings-log-retention = Keep logs (days)
settings-log-retention-note = Only the debug version writes logs, and only after asking
settings-open-config = Open config.json in an editor
settings-open-log-folder = Open log folder
settings-version = Version { $version }
settings-license = ReNeo is free software under the GNU General Public License 3.0.
settings-source = Source code on GitHub
settings-neo-website = Neo keyboard layouts
settings-runtime-missing =
    The settings window needs the Windows App Runtime 2.4. config.json is opened in an editor instead.

    { $error }
settings-dark-menus = Dark tray menus
settings-dark-menus-note = Follow Windows' dark mode

## Flyout
flyout-active = Active
flyout-layout = Keyboard layout
flyout-osk = On-screen keyboard
flyout-one-handed = One-handed mode
flyout-back = Back
flyout-settings = Settings
flyout-quit = Quit ReNeo
flyout-mod4-lock-off = Mod4 lock off
flyout-standalone = { $layout } · Standalone
flyout-extension = { $layout } · Extension
flyout-on = on
flyout-off = off
flyout-selected = selected
