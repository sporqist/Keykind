# Keykind – Die Neo-Tastaturlayouts für Windows

[**Click here for English**](README_EN.md)

Keykind bringt das [Neo-Tastaturlayout](https://neo-layout.org/) und seine Verwandten (Bone, NeoQwertz, KOY, AdNW, Mine, Noted, VOU, 3l) auf Windows. Es gibt zwei Arten, Keykind zu nutzen:

1. **Nur Keykind** (*Standalone-Modus*): Keykind ersetzt die Tastendrücke deines normalen Layouts (meist QWERTZ) durch das gewählte Neo-Layout. Es muss nichts weiter installiert werden.
2. **Mit Windows-Treiber** (*Erweiterungsmodus*): Ein Neo-Treiber wie kbdneo übernimmt das Layout, Keykind ergänzt, was der Treiber allein nicht kann (Capslock, Steuertasten auf Ebene 4, Compose, …). Mit Treiber funktioniert Neo auch auf dem Anmeldebildschirm und in Spielen. Keykind bringt die Treiber mit und installiert sie auf Wunsch.

![Keykind Bildschirmtastatur Ebene 1](docs/osk_screenshot.png "Keykind Bildschirmtastatur")

## Installation

1. Das Setup `Keykind-Setup-<Version>.exe` von der [Release-Seite](https://github.com/sporqist/Keykind/releases/latest) herunterladen und starten.
2. Layout-Familie wählen (Neo, NeoQwertz, Bone, 3l oder Noted). Das Setup installiert nach `C:\Program Files\Keykind` und startet Keykind mit Windows, mit Administratorrechten, damit es auch in Programmen mit Administratorrechten funktioniert.
3. Beim ersten Start führt Keykind in vier Schritten durch die Einrichtung: Layout, mit oder ohne Windows-Treiber, einrichten, ausprobieren.

Voraussetzung ist Windows 10 oder 11. Das Einstellungsfenster braucht die Windows App Runtime, die bei aktuellen Windows-Versionen dabei ist. Fehlt sie, öffnet sich stattdessen `config.json` im Editor.

**Ohne Installation:** Für jede Layout-Familie gibt es zusätzlich eine ZIP-Datei. Entpacken, `keykind.exe` starten und bei Bedarf [zum Autostart hinzufügen](docs/autostart.md). Soll Keykind dabei mit Administratorrechten laufen, unbedingt nach `C:\Program Files\Keykind` entpacken: Liegt ein Programm mit Administratorrechten in einem Ordner, den jedes Programm ändern kann, kann jedes Programm seine Dateien austauschen und so Administratorrechte erlangen. Keykind warnt in diesem Fall.

**Updates:** Keykind sieht selbst nach neuen Versionen, standardmäßig einmal pro Woche. In den Einstellungen unter „Updates“ lässt sich wählen, wie oft (nie, täglich, wöchentlich, monatlich) und was dann passiert: nur Bescheid sagen, herunterladen und fragen, beim nächsten Start oder sofort installieren. Angenommen wird nur ein Setup, dessen Prüfsumme in der Veröffentlichung steht.

**Deinstallation:** über „Apps“ in den Windows-Einstellungen. Das Deinstallationsprogramm fragt, ob deine Einstellungen bleiben sollen.

## Bedienung

**Schnellmenü:** Ein Klick auf das Keykind-Symbol im Infobereich der Taskleiste (links oder rechts, auch per Tastatur) öffnet das Schnellmenü:

- Schalter zum Ein- und Ausschalten, darunter das Tastenkürzel dafür (Standard `Shift+Pause`). Ist Keykind pausiert, ist der Kopf gelb.
- Layoutwahl, Bildschirmtastatur und Einhandmodus
- aktive Ebene und Mod4-Lock
- Einstellungen und Beenden
- eine Zeile, wenn ein Update bereitliegt

**Einstellungsfenster:** alle Optionen auf Seiten für Allgemeines, Layouts (mit den Windows-Treibern), Bildschirmtastatur, Tastenkürzel, Ausschlussliste, Einhandmodus, Sicherheit und Protokolle, Updates. Änderungen gelten sofort.

**Bildschirmtastatur** (`M3+F1` oder über das Schnellmenü):

- zeigt die aktive Ebene und gedrückte Tasten, Fingerzonen in Farbe, hell oder dunkel passend zu Windows
- **Klickbar**: mit Maus, Finger oder Stift tippen, auch mit mehreren Fingern gleichzeitig
- **Ausweichen** (`M3+F2`): weicht dem Mauszeiger aus, damit sie nichts verdeckt
- **Click-through**: Klicks gehen durch die Tastatur hindurch an das Fenster darunter. Zum Verschieben `Strg` gedrückt halten.
- Deckkraft einstellbar, auch wenn die Transparenzeffekte von Windows aus sind
- ISO oder ANSI, ortholinear (gerade Spalten), mit oder ohne Zahlenreihe und Nummernblock
- größer und kleiner per Knopf; Position und Größe bleiben erhalten
- Screenreader lesen die Tasten vor und können die Knöpfe bedienen

## Funktionen

- Layouts *Neo*, *Bone*, *NeoQwertz*, *Mine*, *AdNW*, *KOY*, [*VOU*](https://www.maximilian-schillinger.de/vou-layout.html), [*3l*](https://github.com/jackrosenthal/threelayout), *Noted*; weitere lassen sich in `layouts.json` ergänzen
- Capslock (beide Shift-Tasten) und Mod4-Lock (beide Mod4-Tasten)
- *Alle* toten Tasten und Compose-Kombinationen. Eigene lassen sich ergänzen: Alle `.module`-Dateien im Ordner `compose/` werden beim Start geladen.
- Spezial-Compose-Sequenzen
    - Unicode-Eingabe: `♫uu[codepoint hex]<space>` fügt Unicode-Zeichen ein. Beispiel: `♫uu1f574<space>` → 🕴
    - Römische Zahlen: `♫rn[zahl]<space>` für kleine Zahlen, `♫RN[zahl]<space>` für große Zahlen zwischen 1 und 3999. Beispiel: `♫rn1970<space>` → ⅿⅽⅿⅼⅹⅹ, `♫RN1970<space>` → ⅯⅭⅯⅬⅩⅩ
- Einhandmodus: Ist er an und wird die Leertaste gehalten, wird die Tastatur gespiegelt. Umschalten über das Schnellmenü oder `M3+F10`.
- Ausschlussliste: In Fenstern, deren Titel auf die Liste passt, schaltet sich Keykind aus (z. B. Remote-Desktop, virtuelle Maschinen, manche Spiele).

Zusätzlich zum Windows-Treiber:

- Steuertasten auf Ebene 4
- Ist das aktive Windows-Layout Neo-verwandt (`kbdneo.dll`, `kbdbone.dll`, `kbdgr2.dll`, `kbdkoy.dll`, …), wechselt Keykind automatisch in den Erweiterungsmodus. Zwischen Layouts lässt sich ganz normal wechseln.
- Bessere Zusammenarbeit mit Qt- und GTK-Programmen. Workaround für [diesen Fehler](https://git.neo-layout.org/neo/neo-layout/issues/510).
- Die Compose-Taste `M3+Tab` sendet keinen Tab mehr an das Programm. Workaround für [diesen Fehler](https://git.neo-layout.org/neo/neo-layout/issues/397).

## Datenschutz

Keykind enthält kein Tracking. Die einzige Verbindung ins Internet ist die Suche nach Updates bei GitHub; sie lässt sich in den Einstellungen abschalten. Dabei sieht GitHub, wie bei jedem Seitenaufruf, deine IP-Adresse.

Alles andere bleibt auf deinem PC:

- `keykind.exe` schreibt kein Protokoll. Die Debugversion `keykind_debug.exe` schreibt erst nach Nachfrage eines nach `%LOCALAPPDATA%\Keykind\logs` und löscht es nach einigen Tagen (einstellbar). Tasten, die Text erzeugen, und Fenstertitel stehen darin nur als Platzhalter.
- Der **Tastenverlauf** (Einstellungen › Sicherheit und Protokolle) hält die Tastenanschläge der letzten Minuten im Arbeitsspeicher, ohne Buchstaben: nur Sondertasten, Zeitpunkte und die aktive Ebene. Er hilft bei Fehlern wie einer hängenden Ebene. Auf die Festplatte kommt er nur, wenn du auf „Speichern und öffnen“ klickst.

## Konfiguration

Die meisten Einstellungen gibt es im Einstellungsfenster. Sie landen in `config.json`, die sich auch von Hand bearbeiten lässt: neben `keykind.exe`, oder in `%APPDATA%\Keykind\config.json`, wenn der Programmordner nicht beschreibbar ist (wie bei der Installation nach `C:\Program Files`). Nach einer Änderung von Hand: Einstellungen › Info › „config.json neu laden“.

`config.json` hat folgende Optionen:

- `"standaloneMode"`:
    - `true` (Standard): Das Windows-Layout (z. B. QWERTZ) wird durch das gewählte Neo-Layout ersetzt. Ist das Windows-Layout bereits Neo-verwandt, verändert Keykind es nicht und schaltet in den Erweiterungsmodus.
    - `false`: Bei einem Neo-verwandten Windows-Layout schaltet Keykind in den Erweiterungsmodus, bei allen anderen schaltet es sich aus.
- `"standaloneLayout"`: Layout für den Standalone-Modus. Auch im Schnellmenü wählbar.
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
- `"debugLogRetentionDays"`: nach wie vielen Tagen Protokolle der Debugversion gelöscht werden.
- `"filterNeoModifiers"`:
    - `true` (Standard): Im Erweiterungsmodus bekommen Programme von M3 und M4 nichts mit. Workaround für [diesen Fehler](https://git.neo-layout.org/neo/neo-layout/issues/510).
    - `false`: Programme sehen M3 und M4, z. B. um ihnen eigene Kürzel zuzuweisen.
- `"oneHandedMode"`:
    - `"mirrorKey"`: Scancode der Spiegeltaste, Standard ist die Leertaste (`39`).
    - `"mirrorMap"`: welche Taste auf welche gespiegelt wird, nach Scancode: `"[Originaltaste]": "[Spiegeltaste]"`. Für ergonomische oder Matrixtastaturen eventuell anzupassen.

### Layouts anpassen

In `layouts.json` lassen sich Layouts anpassen und hinzufügen. Jeder Eintrag hat folgende Parameter:

- `"name"`: Name des Layouts, wie er im Menü erscheint.
- `"dllName"` (optional): Name der zugehörigen Treiber-DLL, falls es eine gibt.
- `"modifiers"`: Scancodes aller Modifier, auch der normalen Windows-Modifier. Mit `+` am Ende wird das Extended-Bit gesetzt, zum Beispiel `36+` für die rechte Shift-Taste. Mögliche Modifier sind `LShift`, `LCtrl`, `LAlt`, `LMod3`, `LMod4` (jeweils auch rechts) sowie `Mod5` bis `Mod9`.
- `"layers"`: Modifier-Kombinationen für jede Ebene. Die Ebenen werden nacheinander geprüft, die erste passende gilt.
- `"capslockableKeys"`: Scancodes, die von Capslock beeinflusst werden, typischerweise alle Buchstaben inklusive „äöüß“.
- `"map"`: das eigentliche Layout, ein Array pro Scancode mit einem Eintrag pro Ebene:
    - `"keysym"`: X11-Keysym der Taste, aus `keysymdef.h` oder in der Form `U1234` für Unicode-Zeichen. Wird für Compose gebraucht.
    - **Entweder** `"vk"`: Windows Virtual Key, nur für Steuertasten.
    - **Oder** `"char"`: das Zeichen, das die Taste erzeugt.
    - `"label"` (optional): Beschriftung für die Bildschirmtastatur, sonst gilt `"char"`.
    - `"mods"` (optional, nur bei `"vk"`): Modifier, die gedrückt (`true`) oder losgelassen (`false`) werden sollen. Beispiel: `"mods": {"LCtrl": true, "LAlt": true}`. Möglich sind `LShift`, `RShift`, `LCtrl`, `RCtrl`, `LAlt`.

Bewährter Ablauf für ein neues Layout:

1. Bestehendes Layout kopieren und umbenennen.
2. Die Zeilen der Buchstabentasten (ab Scancode `0C`) so ordnen, dass sie von oben links nach unten rechts in der Reihenfolge der Tastatur stehen.
3. Mit Blockauswahl die Scancodes eines bestehenden Layouts kopieren und die (jetzt falsch geordneten) Scancodes des neuen Layouts überschreiben.
4. Mit Blockauswahl Ebenen 3 und 4 eines bestehenden Layouts kopieren und Ebenen 3 und 4 des neuen Layouts überschreiben.
5. `modifiers` und `capslockableKeys` bei Bedarf anpassen.

So bleiben Ebenen 3 und 4 an ihrer Stelle, und die anderen Ebenen folgen der neuen Buchstabenanordnung.

Diese Regex hilft beim Ausrichten der Spalten: `"[\dA-Fa-f]+\+?": *\[(\{.*?\}, *){5}\{`

# Virtuelle Maschinen und Remote Desktop

Sobald mehrere Betriebssysteme „ineinander“ laufen, wird es mit alternativen Layouts fast immer haarig. VM-Programme und Remote-Desktop-Clients verhalten sich unterschiedlich, deshalb gibt es keine universelle Lösung, sondern eine Grundregel und ein paar erprobte Einstellungen.

Grundregel: Das *innerste* System übernimmt das Alternativlayout, alle äußeren Systeme laufen mit QWERTZ. Bei VMs heißt das QWERTZ im Wirt und den passenden Neo-Treiber im Gast, bei Remote Desktop QWERTZ lokal und einen Neo-Treiber im entfernten System.

Funktioniert ein Programm ohne Keykind besser, gehört es auf die Ausschlussliste; dann schaltet sich Keykind dort automatisch aus.

## WSL mit VcXsrv als X-Server

In Windows QWERTZ (ohne Keykind), dann das Neo-Layout in X11 einstellen. Für Neo lautet der Befehl `setxkbmap de neo`, für andere Layouts muss eventuell noch eine passende xkbmap installiert werden.

## VirtualBox

Im Wirtssystem QWERTZ einstellen, dann einen Neo-Treiber (z. B. Keykind) im Gastsystem installieren.

## [Remote Desktop Manager](https://remotedesktopmanager.com/)

Hier geht offenbar auch Keykind im Standalone-Modus auf dem lokalen System mit QWERTZ auf dem entfernten System. Zumindest Buchstaben und (Nicht-Unicode-)Sonderzeichen kommen dann richtig an.

# Für Entwickler

## Bauen

Keykind ist in Rust geschrieben (Workspace mit drei Crates):

- `crates/keykind-core`: alles, was sich ohne Windows testen lässt: Layouts, Compose, Einstellungen, Texte (Fluent-Dateien in `locales/`) und die Tastenlogik.
- `crates/keykind-win`: `keykind.exe` mit Tastatur-Hook, Schnellmenü, Bildschirmtastatur (Direct2D), Treiberverwaltung und Updates.
- `crates/keykind-settings`: das Einstellungsfenster, WinUI 3 über Microsofts `windows-reactor`, als eigenes Programm.

Gebaut wird mit `cargo build`, getestet mit `cargo test`. Das Feature `file-log` baut die Debugversion `keykind_debug.exe`: Nach Nachfrage schreibt sie ein Protokoll, das gefahrlos in Fehlerberichten geteilt werden kann, weil getippter Text darin nur als Platzhalter steht. `cargo test -p keykind-win --features file-log` prüft das.

`scripts/package-rust.ps1 -Installer` baut die ZIP-Dateien und mit [Inno Setup](https://jrsoftware.org/isinfo.php) (`iscc` im PATH) das Setup. Mit `-NeoLayout <Pfad>` zu einem Checkout des [Neo-Repositorys](https://git.neo-layout.org/neo/neo-layout) baut `scripts/build-drivers.ps1` die Windows-Treiber mit; dafür braucht es Visual Studio mit den C++-Werkzeugen für x64, x86 und ARM64. Die Treiber werden reproduzierbar gebaut, gleicher Quelltext ergibt gleiche Dateien.

Die ARM64-Version (`-Arch arm64`) wird bisher nur gebaut, nicht auf ARM-Hardware getestet.

Die Version in D (`source/`) ist die Vorgängerin und dient als Referenz für das Tastenverhalten.

## Release

Kommt ein Tag nach dem Schema `v*` im Repository an, baut eine GitHub Action ZIP-Dateien, Setups und `SHA256SUMS` und legt einen Release-Entwurf an, der dann von Hand freigegeben wird.

# Lizenzen

Keykind steht unter der GNU General Public License Version 3 (siehe `COPYING`). Es baut auf [ReNeo](https://github.com/Rojetto/ReNeo) von Robert Heedt (Rojetto) auf, das ebenfalls unter der GNU General Public License Version 3 steht, und wird seit September 2026 unter [sporqist/Keykind](https://github.com/sporqist/Keykind) weiterentwickelt. Alle Änderungen sind in der Git-Historie dokumentiert.

Mitgelieferte Komponenten Dritter:

- die Windows-Treiber (kbdneo und Verwandte) aus dem [Neo-Projekt](https://neo-layout.org), GNU General Public License Version 3
- `keysymdef.h` aus dem X.Org-Projekt, Lizenzhinweis in der Datei
- `compose/en_US.module` aus dem X.Org-Projekt, weitere Compose-Module vom Neo-Projekt; `compose/klingon*.module` von Dennis Heidsiek unter CC-BY-SA 3.0 DE (Lizenzhinweise jeweils in den Dateien)
- direkt genutzte Rust-Bibliotheken, jeweils unter MIT oder Apache-2.0 (ihre eigenen Abhängigkeiten stehen in `Cargo.lock`): `windows`, `windows-core`, `windows-numerics`, `windows-reactor` (Microsoft), `serde`, `serde_json`, `regex`, `fluent-bundle`, `unic-langid`
