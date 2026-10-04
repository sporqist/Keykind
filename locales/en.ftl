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
