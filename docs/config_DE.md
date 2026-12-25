# config.json

[English](config.md) · [Zurück zur README](../README_DE.md)

Die meisten Einstellungen gibt es im Einstellungsfenster. Sie landen in `config.json`, die du auch von Hand bearbeiten kannst: neben `keykind.exe`, oder in `%APPDATA%\Keykind\config.json`, wenn der Programmordner nicht beschreibbar ist (wie bei der Installation nach `C:\Program Files`). Nach einer Änderung von Hand: Einstellungen › Info › „config.json neu laden“.

`config.json` hat folgende Optionen:

- `"standaloneMode"`:
    - `true` (Standard): Das Windows-Layout (z. B. QWERTZ) wird durch das gewählte Layout ersetzt. Ist das Windows-Layout bereits Neo-verwandt, verändert Keykind es nicht und schaltet in den Erweiterungsmodus.
    - `false`: Bei einem Neo-verwandten Windows-Layout schaltet Keykind in den Erweiterungsmodus, bei allen anderen schaltet es sich aus.
- `"standaloneLayout"`: Layout für den Standalone-Modus. Auch im Schnellmenü wählbar. „Mine“ ist die Anordnung von April 2022, die auch der Windows-Treiber hat; „Mine (bis 2022)“ ist die davor.
- `"settingsVersion"`: schreibt Keykind selbst, damit es ältere Einstellungen nur einmal anpasst. Nicht ändern.
- `"language"`: `"german"` oder `"english"`.
- `"updates"`:
    - `"check"`: `"never"`, `"daily"`, `"weekly"` (Standard) oder `"monthly"`
    - `"action"`: `"notify"`, `"download"` (Standard: herunterladen und fragen), `"installAtNextStart"` oder `"installNow"`
- `"osk"` (Bildschirmtastatur):
    - `"numpad"`, `"numberRow"`: Nummernblock und Zahlenreihe zeigen
    - `"theme"`: `"ColorClassic"` oder `"ColorGreen"` zeigen Fingerzonen, `"Grey"` und `"NeoBlue"` nicht
    - `"appearance"`: `"system"` (Standard, wie Windows), `"light"` oder `"dark"`
    - `"layout"`: `"iso"` oder `"ansi"`
    - `"ortholinear"`: Tasten in geraden Spalten
    - `"opacity"`: Deckkraft von `0.2` bis `1.0`
    - `"homeMark"`: Markierung der Tasten e und n: `"bar"`, `"nub"`, `"ring"` oder `"underline"`
    - `"modifierNames"`: `"standard"` (M3, M4, …) oder `"three"` (Sym, Cur)
- `"hotkeys"`: Tastenkürzel, z. B. `"Ctrl+Alt+F5"`, `"Shift+Alt+Key_A"` oder `"Win+A"`. Erlaubte Modifier sind `Shift`, `Ctrl`, `Alt`, `Win`. `null` bedeutet: kein Kürzel.
    - `"toggleActivation"`: Keykind ein- und ausschalten
    - `"toggleOSK"`: Bildschirmtastatur öffnen und schließen. `M3+F1` funktioniert immer zusätzlich.
    - `"toggleOskEvade"`: Ausweichen der Bildschirmtastatur. `M3+F2` funktioniert immer zusätzlich.
    - `"toggleOneHandedMode"`: Einhandmodus. `M3+F10` funktioniert immer zusätzlich.
- `"blacklist"`: Ausschlussliste. Jeder Eintrag ist ein regulärer Ausdruck für den Fenstertitel. Beispiel für Fenster mit „emacs“ oder „Virtual Machine Manager“ im Titel:
```
"blacklist": [
    { "windowTitle": "emacs" },
    { "windowTitle": "Virtual Machine Manager" }
]
```
- `"autoNumlock"`: Numlock automatisch einschalten. Bei Tastaturen mit echtem Nummernblock für beste Kompatibilität `true` lassen; bei Laptops mit Nummernblock-Ebene auf dem Hauptfeld lässt es sich mit `false` abschalten.
- `"enableMod4Lock"`: Mod4-Lock mit `LM4+RM4` erlauben. Lässt sich abschalten, um versehentliches Einschalten zu vermeiden.
- `"warnUnprotectedInstallation"`: warnen, wenn Keykind mit Administratorrechten läuft, seine Dateien aber ohne Administratorrechte verändert werden können.
- `"startAtSignIn"`: ob Keykind für dein Konto beim Anmelden startet (`true` oder `false`). `null`: wie im Installer gewählt. Nur bei der installierten Version; selbst starten kannst du Keykind immer.
- `"debugLogRetentionDays"`: nach wie vielen Tagen Protokolle der Debugversion gelöscht werden.
- `"filterNeoModifiers"`:
    - `true` (Standard): Im Erweiterungsmodus bekommen Programme von M3 und M4 nichts mit. Workaround für [diesen Fehler](https://git.neo-layout.org/neo/neo-layout/issues/510).
    - `false`: Programme sehen M3 und M4, z. B. um ihnen eigene Kürzel zuzuweisen.
- `"oneHandedMode"`:
    - `"mirrorKey"`: Scancode der Spiegeltaste, Standard ist die Leertaste (`39`).
    - `"mirrorMap"`: welche Taste auf welche gespiegelt wird, nach Scancode: `"[Originaltaste]": "[Spiegeltaste]"`. Für ergonomische oder Matrixtastaturen eventuell anzupassen.

Die Layouts selbst stehen in `layouts.json`: siehe [Layouts anpassen](layouts-json_DE.md).
