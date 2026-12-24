# Keykind – Die Neo-Tastaturlayouts für Windows

[**Click here for English**](README.md)

Keykind bringt das [Neo-Tastaturlayout](https://neo-layout.org/), seine Verwandten und weitere Layouts auf Windows:

- **Neo-Familie:** Neo, NeoQwertz, Bone, Noted, KOY, AdNW, Mine, [VOU](https://www.maximilian-schillinger.de/vou-layout.html), [3l](https://github.com/jackrosenthal/threelayout)
- **Weitere Layouts:** Colemak, Colemak-DH (ANSI und ISO), Dvorak, Graphite, Canary, APTv3, Ergo-L
- **Weitere Layouts mit den Neo-Ebenen 3 bis 6:** Colemak, Colemak-DH (ANSI und ISO), Dvorak, Graphite, Canary, APTv3

Eigene Layouts kannst du in `layouts.json` ergänzen ([Anleitung](docs/layouts-json_DE.md)). Woher die weiteren Layouts stammen: [docs/layout-licences.md](docs/layout-licences.md) (Englisch).

Es gibt zwei Arten, Keykind zu nutzen:

1. **Nur Keykind** (*Standalone-Modus*): Keykind ersetzt die Tastendrücke deines normalen Layouts (meist QWERTZ) durch das gewählte Layout. Es muss nichts weiter installiert werden.
2. **Mit Windows-Treiber** (*Erweiterungsmodus*): Ein Neo-Treiber wie kbdneo übernimmt das Layout, Keykind ergänzt, was der Treiber allein nicht kann (Capslock, Steuertasten auf Ebene 4, Compose, …). Mit Treiber funktioniert Neo auch auf dem Anmeldebildschirm und in Spielen. Keykind bringt die Treiber mit und installiert sie auf Wunsch.

![Keykind Bildschirmtastatur Ebene 1](docs/osk_screenshot.png "Keykind Bildschirmtastatur")

## Installation

1. Das Setup `Keykind-Setup-<Version>.msi` von der [Release-Seite](https://github.com/sporqist/Keykind/releases/latest) herunterladen und starten.
2. Das Layout wählen (Neo, NeoQwertz, Bone, 3l oder Noted) und ob Keykind für den ganzen PC oder nur für dich ist. Für den ganzen PC startet es beim Anmelden mit Administratorrechten und funktioniert damit auch in Programmen, die als Administrator laufen; nur für dich braucht es keine Administratorrechte. Mehr dazu, auch zum Installieren ohne Rückfragen: [docs/install_DE.md](docs/install_DE.md).
3. Beim ersten Start führt Keykind in vier Schritten durch die Einrichtung: Layout, mit oder ohne Windows-Treiber, einrichten, ausprobieren.

Voraussetzung ist Windows 10 oder 11. Das Einstellungsfenster braucht die Windows App Runtime, die bei aktuellen Windows-Versionen dabei ist. Fehlt sie, öffnet sich stattdessen `config.json` im Editor.

**Ohne Installation:** Für jede Layout-Familie gibt es zusätzlich eine ZIP-Datei. Entpacken, `keykind.exe` starten und bei Bedarf [zum Autostart hinzufügen](docs/autostart.md). Soll Keykind dabei mit Administratorrechten laufen, unbedingt nach `C:\Program Files\Keykind` entpacken: Liegt ein Programm mit Administratorrechten in einem Ordner, den jedes Programm ändern kann, kann jedes Programm seine Dateien austauschen und so Administratorrechte erlangen. Keykind warnt in diesem Fall.

**Updates:** Keykind sieht selbst nach neuen Versionen, standardmäßig einmal pro Woche. In den Einstellungen unter „Updates“ wählst du, wie oft (nie, täglich, wöchentlich, monatlich) und was dann passiert: nur Bescheid sagen, herunterladen und fragen, beim nächsten Start oder sofort installieren. Angenommen wird nur ein Setup, dessen Prüfsumme in der Veröffentlichung steht.

**Deinstallation:** über „Apps“ in den Windows-Einstellungen. Das Deinstallationsprogramm fragt, ob deine Einstellungen bleiben sollen.

## Bedienung

**Schnellmenü:** Ein Klick auf das Keykind-Symbol im Infobereich der Taskleiste (links oder rechts, auch per Tastatur) öffnet das Schnellmenü: Schalter zum Ein- und Ausschalten mit seinem Tastenkürzel (Standard `Shift+Pause`), Layoutwahl, Bildschirmtastatur und Einhandmodus, aktive Ebene und Mod4-Lock, Einstellungen und Beenden, und eine Zeile, wenn ein Update bereitliegt. Ist Keykind pausiert, ist der Kopf gelb.

**Einstellungsfenster:** alle Optionen auf Seiten für Allgemeines, Layouts (mit den Windows-Treibern), Bildschirmtastatur, Tastenkürzel, Ausschlussliste, Einhandmodus, Sicherheit und Protokolle, Updates. Änderungen gelten sofort.

**Bildschirmtastatur** (`M3+F1` oder über das Schnellmenü): zeigt die aktive Ebene und gedrückte Tasten, Fingerzonen in Farbe, hell oder dunkel passend zu Windows. Du kannst darauf mit Maus, Finger oder Stift tippen, auch mit mehreren Fingern gleichzeitig. Sie kann dem Mauszeiger ausweichen (`M3+F2`) oder Klicks an das Fenster darunter durchlassen (zum Verschieben `Strg` gedrückt halten). ISO oder ANSI, ortholinear, mit oder ohne Zahlenreihe und Nummernblock, Größe und Deckkraft einstellbar. Screenreader lesen die Tasten vor und können die Knöpfe bedienen.

## Funktionen

- Capslock (beide Shift-Tasten) und Mod4-Lock (beide Mod4-Tasten)
- *Alle* toten Tasten und Compose-Kombinationen. Eigene lassen sich ergänzen: Alle `.module`-Dateien im Ordner `compose/` werden beim Start geladen.
- Spezial-Compose-Sequenzen
    - Unicode-Eingabe: `♫uu[codepoint hex]<space>` fügt Unicode-Zeichen ein. Beispiel: `♫uu1f574<space>` → 🕴
    - Römische Zahlen: `♫rn[zahl]<space>` für kleine Zahlen, `♫RN[zahl]<space>` für große Zahlen zwischen 1 und 3999. Beispiel: `♫rn1970<space>` → ⅿⅽⅿⅼⅹⅹ, `♫RN1970<space>` → ⅯⅭⅯⅬⅩⅩ
- Einhandmodus: Ist er an und wird die Leertaste gehalten, wird die Tastatur gespiegelt. Umschalten über das Schnellmenü oder `M3+F10`.
- Ausschlussliste: In Fenstern, deren Titel auf die Liste passt, schaltet sich Keykind aus (z. B. Remote-Desktop, [virtuelle Maschinen](docs/vm_DE.md), manche Spiele).

Zusätzlich zum Windows-Treiber:

- Steuertasten auf Ebene 4
- Ist das aktive Windows-Layout Neo-verwandt (`kbdneo.dll`, `kbdbone.dll`, `kbdgr2.dll`, `kbdkoy.dll`, …), wechselt Keykind automatisch in den Erweiterungsmodus. Zwischen Layouts lässt sich ganz normal wechseln.
- Bessere Zusammenarbeit mit Qt- und GTK-Programmen. Workaround für [diesen Fehler](https://git.neo-layout.org/neo/neo-layout/issues/510).
- Die Compose-Taste `M3+Tab` sendet keinen Tab mehr an das Programm. Workaround für [diesen Fehler](https://git.neo-layout.org/neo/neo-layout/issues/397).

## Datenschutz

Keykind enthält kein Tracking. Die einzige Verbindung ins Internet ist die Suche nach Updates bei GitHub; sie lässt sich in den Einstellungen abschalten. Dabei sieht GitHub, wie bei jedem Seitenaufruf, deine IP-Adresse.

Alles andere bleibt auf deinem PC:

- Die Debugversion `keykind_debug.exe` schreibt nach Nachfrage ein Protokoll nach `%LOCALAPPDATA%\Keykind\logs` und löscht es nach einigen Tagen (einstellbar). Tasten, die Text erzeugen, und Fenstertitel stehen darin nur als Platzhalter.
- Der **Tastenverlauf** (Einstellungen › Sicherheit und Protokolle) hält die Tastenanschläge der letzten Minuten im Arbeitsspeicher, ohne Buchstaben: nur Sondertasten, Zeitpunkte und die aktive Ebene. Er hilft bei Fehlern wie einer hängenden Ebene. Auf die Festplatte kommt er nur, wenn du auf „Speichern und öffnen“ klickst.

## Mehr

- [config.json](docs/config_DE.md): alle Optionen, um die Einstellungen von Hand zu bearbeiten
- [Layouts anpassen](docs/layouts-json_DE.md) in `layouts.json`
- [Virtuelle Maschinen und Remote Desktop](docs/vm_DE.md)
- [Keykind bauen](docs/building_DE.md)

# Lizenzen

Keykind steht unter der GNU General Public License Version 3 (siehe `COPYING`). Es baut auf [ReNeo](https://github.com/Rojetto/ReNeo) von Robert Heedt (Rojetto) auf, das ebenfalls unter der GNU General Public License Version 3 steht, und wird seit September 2026 unter [sporqist/Keykind](https://github.com/sporqist/Keykind) weiterentwickelt. Alle Änderungen sind in der Git-Historie dokumentiert.

Mitgelieferte Komponenten Dritter:

- die Windows-Treiber (kbdneo und Verwandte) aus dem [Neo-Projekt](https://neo-layout.org), GNU General Public License Version 3
- `keysymdef.h` aus dem X.Org-Projekt, Lizenzhinweis in der Datei
- `compose/en_US.module` aus dem X.Org-Projekt, weitere Compose-Module vom Neo-Projekt; davon sind `compose/lang.module` (IPA) und `compose/cyrillic.module` von aleχ, 2009, unter [CC BY-SA 3.0 DE](https://creativecommons.org/licenses/by-sa/3.0/de/) (Lizenzhinweise jeweils in den Dateien)
- Rust-Bibliotheken unter MIT, Apache-2.0, Unicode-3.0, Unlicense oder Zlib, darunter `windows`, `windows-reactor` (Microsoft), `serde`, `regex` und `fluent-bundle`. Jede Bibliothek steht mit ihrem Lizenztext in `THIRD-PARTY-LICENSES.html` neben `keykind.exe`
