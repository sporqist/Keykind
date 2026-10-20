# Keykind 1.0 – Entwurf der Versionshinweise

> Entwurf für die erste Veröffentlichung der Rust-Version. Wird zum Text des Releases und zur Grundlage der
> überarbeiteten README, sobald die Rust-Version die D-Version ablöst.

Keykind 1.0 ist der Nachfolger von ReNeo, von Grund auf neu geschrieben, in Rust. Das Tippen verhält sich wie in
ReNeo 1.x (die Tastenlogik wurde Schritt für Schritt übertragen und mit den alten Tests geprüft); neu sind
Einrichtung, Oberfläche und vieles drumherum.

## Einrichten

- **Neuer Name**: Aus ReNeo wird Keykind. Das Setup ersetzt ein installiertes ReNeo 2.0 (Testversionen), beim
  ersten Start übernimmt Keykind die Einstellungen aus `%APPDATA%\ReNeo`; der alte Ordner bleibt unverändert.
- **Setup statt ZIP-Datei** (Deutsch oder Englisch): installiert nach `C:\Program Files\Keykind`, fragt nach der
  Layout-Familie (Neo, NeoQwertz, Bone, 3l, Noted) und startet Keykind mit Windows – auch für Programme mit
  Administratorrechten und für alle Nutzer des PCs. Deinstallieren entfernt alles und fragt, ob die
  Einstellungen bleiben sollen. Die ZIP-Dateien gibt es weiterhin, z. B. für den Einsatz ohne Installation.
- **Ersteinrichtung**: Beim ersten Start führt Keykind durch vier Schritte: Layout wählen, mit oder ohne
  Windows-Treiber, einrichten, ausprobieren.
- **Windows-Treiber direkt aus Keykind**: Die Treiber des Neo-Projekts (kbdneo) werden mitgeliefert und lassen
  sich in den Einstellungen unter „Layouts“ installieren, prüfen und entfernen. Mit Treiber funktioniert Neo
  auch auf dem Anmeldebildschirm und in Spielen. Keykind installiert nur, was mit den mitgelieferten Prüfsummen
  übereinstimmt, und entfernt nie einen Treiber, den es nicht selbst installiert hat.
- **Automatische Updates**, wie gewünscht einstellbar: nie, täglich, wöchentlich oder monatlich nachsehen; nur
  Bescheid sagen, herunterladen und fragen, beim nächsten Start oder sofort installieren. Angenommen werden nur
  Setups, deren Prüfsumme in der Veröffentlichung steht.
- **Windows auf ARM**: eigene ARM64-Version, inklusive ARM64-Treiber. Bisher nur gebaut, noch nicht auf
  ARM-Hardware getestet.
- Die Treiber werden reproduzierbar gebaut. Ein von Keykind installierter älterer Treiber wird deshalb als solcher
  erkannt, und die Seite „Layouts“ bietet „Aktualisieren“ an.

## Oberfläche

- **Einstellungsfenster** statt `config.json` von Hand (die Datei gibt es weiterhin): alle Optionen, sofort
  übernommen, mit Seiten für Layouts, Bildschirmtastatur, Tastenkürzel, Ausschlussliste, Einhandmodus,
  Sicherheit und Updates. Es öffnet sich fertig gezeichnet, ohne schwarzes Aufblitzen. Unter „Info“ lädt
  „config.json neu laden“ Änderungen, die von Hand gemacht wurden.
- **Schnellmenü statt Kontextmenü**: Jeder Klick auf das neue Tray-Symbol (links, rechts oder per Tastatur)
  öffnet ein Schnellmenü mit Ein-/Ausschalter, Layoutwahl, Bildschirmtastatur, Einhandmodus und Einstellungen.
  Liegt ein Update bereit, zeigt es eine Zeile zum Installieren. Das alte Kontextmenü gibt es nicht mehr. Das
  Schnellmenü erscheint ohne graues Aufblitzen, mit normalem Mauszeiger.
- **Bildschirmtastatur**, komplett neu:
  - Fingerzonen in Farbe, Markierung der Tasten e und n, hell und dunkel passend zu Windows
  - zeigt gedrückte Tasten, eine Trennlinie zwischen den Händen und den Einhandmodus
  - **Klickbar**: mit Maus, Finger oder Stift tippen, auch mit mehreren Fingern gleichzeitig
  - **Ausweichen** (`M3+F2`): weicht dem Mauszeiger aus, damit sie nichts verdeckt; der Knopf zeigt sein
    Tastenkürzel
  - **Click-through**: Klicks gehen durch die Tastatur an das Fenster darunter; mit gedrückter `Strg`-Taste
    lässt sie sich verschieben
  - **Ortholinear**: Tasten in geraden Spalten
  - größer und kleiner per Knopf, merkt sich Position und Größe
  - Deckkraft einstellbar, auch wenn die Transparenzeffekte von Windows aus sind
  - Screenreader lesen die Tasten vor und können die Knöpfe bedienen
- Alle Texte auf Deutsch und Englisch, in Dateien, die man ohne Programmierkenntnisse übersetzen kann.
- **Tastenverlauf** (Einstellungen › Sicherheit und Protokolle): Keykind merkt sich die Tastenanschläge der letzten
  Minuten im Arbeitsspeicher, ohne Buchstaben. Bei Fehlern wie einer hängenden Ebene lässt er sich speichern und
  einem Fehlerbericht beilegen. Auf die Festplatte kommt er nur auf Klick.

## Behoben

- ReNeo 1.x wurde beendet, wenn ein Laptop vom Netzteil auf Akku wechselte: Die Autostart-Aufgabe der alten
  Anleitung war so eingestellt. Das Setup richtet sie richtig ein.
- Nach Ruhezustand, Sperrbildschirm oder Remote-Desktop bleiben keine Tasten mehr „hängen“.
- Keykind meldet sich, wenn es mit Administratorrechten aus einem Ordner läuft, den jedes Programm verändern kann.
- KOY nutzt jetzt den Windows-Treiber kbdkoy, wenn er installiert ist.
- Es läuft nur noch ein Keykind pro Sitzung. Zwei gleichzeitig laufende Kopien setzen jede Taste doppelt um:
  Ebenen schalten sich scheinbar von selbst, Capslock wechselt.
- Die Bildschirmtastatur zeigt bei AltGr (Mod4) nicht mehr zusätzlich die linke Strg-Taste als gedrückt.
- Nach einem Update wird das heruntergeladene Setup gelöscht und dieselbe Version nicht noch einmal angeboten.

## Weiterhin

- Das Neo-Projekt und seine Treiber: <https://neo-layout.org>
- Keykind ist wie ReNeo freie Software unter der GNU General Public License 3.0, ohne Werbung, ohne Tracking. Die einzige
  Verbindung ins Internet ist die abschaltbare Suche nach Updates bei GitHub.
