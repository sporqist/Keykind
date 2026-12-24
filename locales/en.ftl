# Keykind – English texts
#
# Format: https://projectfluent.org/fluent/guide/
# Each line is "id = text". Placeholders like { $hotkey } are filled in by the program and
# must be kept. In menus, "&" marks the access key (underlined letter); access keys must be
# unique within one menu.

## Tray menu

menu-osk = &On-Screen Keyboard
menu-development-version = Keykind (development build)

## Tray icon tooltip

tray-paused = paused
tray-resume-hint = { $hotkey } to resume
tray-bypassed = not active right now
tray-blacklisted = Off in this window (exclusion list)
tray-no-neo-layout = No Neo layout is set in Windows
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

log-consent-title = Keykind debug version
log-consent =
    This is the debug version of Keykind. It can write a diagnostic log for bug reports to:
    { $folder }

    The log is meant to be safe to share: keys that produce text, typed characters, compose input and window titles are replaced by placeholders. It still shows when and how many keys you pressed, and which modifiers and special keys you used.

    Log files are deleted after { $days ->
        [one] one day
       *[other] { $days } days
    }.

    Write a log?

## Security

warning-security = Keykind security warning
warning-unprotected-installation =
    Keykind runs with administrator rights, but its files can be changed without administrator rights:
    { $path }

    Any program you run could replace Keykind's files or layouts and gain administrator rights at your next logon.

    Move Keykind to a folder that only administrators can change, e.g. C:\Program Files\Keykind. Your settings are then stored in %APPDATA%\Keykind.

    If you accept the risk, set "warnUnprotectedInstallation" to false in config.json.

## Error messages

error-invalid-hotkey-modifier = Unknown modifier '{ $modifier }' in a shortcut. Possible are Shift, Ctrl, Alt and Win.
error-invalid-hotkey-key = Unknown key '{ $key }' in a shortcut. Examples: Pause, F12 or A.
error-blacklist-must-contain-window-title = Every entry of the exclusion list needs a window title ("windowTitle").
error-invalid-blacklist-pattern =
    This exclusion list pattern is invalid: '{ $pattern }'
    { $error }
error-invalid-setting = The setting "{ $setting }" in config.json has an invalid value.
error-occurred-while-starting =
    Keykind couldn't start:
    { $error }
error-while-initializing = Keykind couldn't start
reneo-still-running =
    ReNeo is still running. Keykind is ReNeo's new name and replaces it.
    Quit ReNeo in its tray menu, then start Keykind again.
error-path-does-not-exist = { $path } wasn't found.
error-while-parsing =
    { $file } couldn't be read.
    { $error }

## Settings window
settings-title = Keykind settings
nav-general = General
nav-layouts = Layouts
nav-osk = On-screen keyboard
nav-hotkeys = Hotkeys
nav-blacklist = Blacklist
nav-one-handed = One-handed mode
nav-security = Advanced
nav-about = About
settings-load-failed = The settings could not be loaded
settings-refused = Not saved
settings-applied = Saved and active right away.
settings-saved-not-running = Saved. Keykind isn't running right now, the change applies from its next start.
settings-mode = Mode
settings-mode-standalone = Standalone: Keykind replaces the Windows layout (e.g. QWERTZ)
settings-mode-extension = Extension: only together with a Neo driver like kbdneo
settings-layout = Keyboard layout
settings-layout-note = In standalone mode, also in the tray menu
settings-language = Language
settings-language-note = For menus, messages and this window
settings-mod4-lock = Mod4 lock
settings-mod4-lock-note = Both Mod4 keys together lock layer 4
settings-start-at-sign-in = Start Keykind when I sign in
settings-start-at-sign-in-note = Only for your account
settings-auto-numlock = Turn on NumLock automatically
settings-auto-numlock-note = Turn off on laptops with a numpad inside the letter keys
settings-filter-neo = Hide Mod3 and Mod4 from programs
settings-filter-neo-note = Helps when Qt or GTK programs get the wrong characters
settings-layouts-intro = Keykind knows these layouts. You can add your own in user-layouts.json, in the same folder as your settings (config.json).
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
settings-hotkeys-intro = Leave empty if you don't want a shortcut. Examples: Shift+Pause, Ctrl+Alt+F12. Mod3+F1 (on-screen keyboard), Mod3+F2 (on-screen keyboard moves away) and Mod3+F10 (one-handed mode) always work.
settings-hotkey-activation = Activate and deactivate
settings-hotkey-osk = On-screen keyboard
settings-hotkey-one-handed = One-handed mode
settings-blacklist-intro = Keykind switches off in windows whose title matches one of these patterns. The patterns are regular expressions.
settings-blacklist-placeholder = e.g. ^Remote Desktop
settings-blacklist-add = Add
settings-blacklist-remove = Remove
settings-blacklist-empty = No entries
settings-one-handed-intro = Hold the space bar to mirror the keyboard, so one hand reaches all keys. Switch it on and off with Mod3+F10 or in the tray menu. The mirror key and the mapping are in config.json under "oneHandedMode".
settings-warn-unprotected = Warn about an unprotected installation
settings-warn-unprotected-note = Warns when Keykind runs with administrator rights from a folder any program can change
settings-log-retention = Keep logs (days)
settings-log-retention-note = Only the debug version writes logs, and only after asking
settings-open-config = Open config.json in an editor
settings-open-log-folder = Open log folder
settings-version = Version { $version }
settings-license = Keykind is free software under the GNU General Public License 3.0. It builds on ReNeo by Robert Heedt.
settings-source = Source code on GitHub
settings-neo-website = Neo keyboard layouts
settings-runtime-missing =
    The settings window needs the Windows App Runtime 2.4, which is missing. config.json opens in an editor instead.

    { $error }

## Flyout
flyout-layout = Keyboard layout
flyout-osk = On-screen keyboard
flyout-one-handed = One-handed mode
flyout-back = Back
flyout-settings = Settings
flyout-quit = Quit
flyout-mod4-lock-off = Mod4 lock off
flyout-on = on
flyout-off = off
flyout-selected = selected
flyout-switch-on = On
flyout-switch-off = Off
flyout-toggle-hint = On/off: { $hotkey }
flyout-next-layout = Switch to the next layout
flyout-choose-layout = Choose keyboard layout
flyout-mod4-lock-on = Mod4 lock on
flyout-group-neo = Neo family
flyout-group-other = Other layouts
flyout-group-own = Own layouts
flyout-search = Search layouts
flyout-no-match = No layout found
flyout-expanded = expanded
flyout-collapsed = collapsed
settings-ortholinear = Ortholinear
settings-ortholinear-note = Keys in straight columns instead of staggered, like on ortholinear keyboards
osk-smaller = Make the on-screen keyboard smaller
osk-larger = Make the on-screen keyboard larger
osk-interactive = Tap to type
settings-hotkey-osk-evade = On-screen keyboard moves away
osk-evade = Move away
driver-intro = With its Windows driver, a layout becomes a real Windows layout: it then also works on the sign-in screen, in games and in programs running as administrator. Keykind adds what the driver can't do. Drivers from the Neo project (GPL-3.0).
driver-current = selected
layout-own = your own layout
driver-file = Driver { $file }
driver-none-available = Runs through Keykind only, there is no Windows driver for this layout
driver-state-active = Driver active
driver-state-installed = Driver installed
driver-state-none = no driver
driver-state-unavailable = no driver available
driver-state-other = not installed by Keykind
driver-state-leftover = leftovers of an earlier install
driver-state-problem = problem found
driver-install = Install driver
driver-replace = Replace with Keykind's version
driver-remove = Remove
driver-check-files = Files
driver-check-registered = Registered in Windows
driver-check-list = In your language list
driver-check-active = Active now
driver-files-ok = 64 and 32 bit
driver-files-other = a different version than Keykind's
driver-files-missing32 = 32-bit file missing: older programs type QWERTZ
driver-files-missing = driver file missing
driver-registered-as = as “{ $name }”
driver-not-registered = not registered
driver-in-list = Win+Space
driver-not-in-list = not in the list
driver-active = Keykind complements the driver
driver-not-active = not selected
driver-fix-files = Restore files
driver-fix-register = Register
driver-fix-list = Add
driver-installed = Installed. Sign out once so programs that are already running see the driver.
driver-removed = Removed. After you next sign out, the driver is gone completely.
driver-failed = That didn't work
driver-unknown = The driver status couldn't be read
driver-not-shipped = This Keykind package has no driver files. Keykind still types the layout itself while it runs.
onb-title = Set up Keykind
onb-step = Step { $step } of { $count }
onb-welcome = Welcome to Keykind
onb-welcome-text = Which layout do you want to type? You can change it any time later.
onb-neo = In its current form since 2010
onb-bone = Neo family, different letter positions
onb-neoqwertz = Letters like QWERTZ, plus Neo's layers 3 to 6
onb-noted = Newer variant for German and English
onb-more-layouts = More layouts like AdNW, KOY, Mine, VOU and 3l are in the settings later.
onb-how = How should Neo run?
onb-with-driver = With the Windows driver (recommended)
onb-with-driver-text = Neo works everywhere: on the sign-in screen, in games and in programs running as administrator.
onb-with-driver-note = Asks for administrator rights once. Sign out once afterwards.
onb-only-keykind = Keykind only
onb-only-keykind-text = Ready right away, no restart. On the sign-in screen you keep typing QWERTZ.
onb-only-keykind-note = You can install the driver later in the settings.
onb-setup = Setting up Keykind
onb-setup-text = This only takes a moment.
onb-saved = Layout saved
onb-driver-running = Installing the driver, Windows asks for administrator rights …
onb-driver-done = Driver installed and added to the language list
onb-applied = Keykind applies the settings
onb-retry = Try again
onb-without-driver = Continue without driver
onb-try = Try it out
onb-try-text = Type something here. Mod3+F1 shows the on-screen keyboard if you're looking for a key.
onb-try-field = Test field
onb-sign-out-note = Sign out once so the driver also works in programs that are already running.
onb-sign-out-later = Sign out later
onb-sign-out-now = Sign out now
onb-next = Next
onb-back = Back
onb-done = Done
update-available = Keykind { $version } is here
update-ready = The update is ready. Keykind restarts to install it.
update-click-to-install = Click here to install it now.
update-later = Later
update-whats-new = What's new?
update-see-news = Click here to see what's new.
update-at-next-start = The update is installed the next time Keykind starts.
update-failed = The update couldn't be installed: { $error }
nav-updates = Updates
settings-update-check = Look for updates
settings-update-check-note = Keykind only asks GitHub for the newest version. Nothing about you is sent.
settings-check-never = Never
settings-check-daily = Daily
settings-check-weekly = Weekly
settings-check-monthly = Monthly
settings-update-action = New versions
settings-update-action-note = Only updates from the Keykind project are accepted, checked against their checksum
settings-set-by-administrator = Set by your administrator
settings-action-notify = Just let me know
settings-action-download = Download and ask first
settings-action-next-start = Install at the next start
settings-action-now = Install right away
settings-check-now = Check now
settings-checking = Checking …
update-latest = You have the newest version ({ $version })
update-no-release = No version has been published yet
update-development = Development version: it doesn't update itself
update-last-check =
    last checked { $hours ->
        [0] just now
        [one] an hour ago
       *[other] { $hours } hours ago
    }
update-never-checked = not checked yet
update-install-now = Install now
flyout-update = Keykind { $version } is ready
settings-reload = Reload config.json
settings-osk-opacity = Opacity
settings-osk-opacity-note = How much the on-screen keyboard covers what's behind it. Works even with Windows' transparency effects turned off.
osk-click-through = Click-through
osk-click-through-hint = Hold Ctrl to move
driver-files-older = an older version from Keykind
driver-update-files = Update
settings-key-record = Key record
settings-key-record-note = Keykind keeps the key presses of the last few minutes in memory, without letters: only special keys, timing and the active layer. It helps with glitches like a layer that stays on. It's only saved when you click here.
settings-key-record-save = Save and open
settings-gpu-render = Draw the on-screen keyboard and the quick menu with the graphics card
settings-gpu-render-note = Normally Keykind draws them with the processor: it looks the same and needs about 30 MB less memory. Turn this on if the on-screen keyboard stutters on a very slow device.
own-layouts-broken = Your own layouts couldn't be loaded. For now Keykind starts with the shipped ones only. Problem: { $error }
own-layouts-open-file = Open the file to fix it
