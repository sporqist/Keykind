# ReNeo 2.0 – Entwurf der Versionshinweise

> Entwurf für die erste Veröffentlichung der Rust-Version. Wird zum Text des Releases und zur Grundlage der
> überarbeiteten README, sobald die Rust-Version die D-Version ablöst.

ReNeo 2.0 ist von Grund auf neu geschrieben, in Rust. Das Tippen verhält sich wie in ReNeo 1.x (die Tastenlogik
wurde Schritt für Schritt übertragen und mit den alten Tests geprüft); neu sind Einrichtung, Oberfläche und
vieles drumherum.

## Einrichten

- **Setup statt ZIP-Datei** (Deutsch oder Englisch): installiert nach `C:\Program Files\ReNeo`, fragt nach der
  Layout-Familie (Neo, NeoQwertz, Bone, 3l, Noted) und startet ReNeo mit Windows – auch für Programme mit
  Administratorrechten und für alle Nutzer des PCs. Deinstallieren entfernt alles und fragt, ob die
  Einstellungen bleiben sollen. Die ZIP-Dateien gibt es weiterhin, z. B. für den Einsatz ohne Installation.
- **Ersteinrichtung**: Beim ersten Start führt ReNeo durch vier Schritte: Layout wählen, mit oder ohne
  Windows-Treiber, einrichten, ausprobieren.
- **Windows-Treiber direkt aus ReNeo**: Die Treiber des Neo-Projekts (kbdneo) werden mitgeliefert und lassen
  sich in den Einstellungen unter „Layouts“ installieren, prüfen und entfernen. Mit Treiber funktioniert Neo
  auch auf dem Anmeldebildschirm und in Spielen. ReNeo installiert nur, was mit den mitgelieferten Prüfsummen
  übereinstimmt, und entfernt nie einen Treiber, den es nicht selbst installiert hat.
- **Automatische Updates**, wie gewünscht einstellbar: nie, täglich, wöchentlich oder monatlich nachsehen; nur
  Bescheid sagen, herunterladen und fragen, beim nächsten Start oder sofort installieren. Angenommen werden nur
  Setups, deren Prüfsumme in der Veröffentlichung steht.
- **Windows auf ARM**: eigene ARM64-Version, inklusive ARM64-Treiber.

## Oberfläche

- **Einstellungsfenster** statt `config.json` von Hand (die Datei gibt es weiterhin): alle Optionen, sofort
  übernommen, mit Seiten für Layouts, Bildschirmtastatur, Tastenkürzel, Ausschlussliste, Einhandmodus,
  Sicherheit und Updates.
- **Tray**: neues Symbol, dunkle Menüs, und ein Klick öffnet ein Schnellmenü mit Ein-/Ausschalter,
  Layoutwahl, Bildschirmtastatur und Einhandmodus.
- **Bildschirmtastatur**, komplett neu:
  - Fingerzonen in Farbe, Markierung der Tasten e und n, hell und dunkel passend zu Windows
  - zeigt gedrückte Tasten, eine Trennlinie zwischen den Händen und den Einhandmodus
  - **Antippen**: mit Maus, Finger oder Stift tippen, auch mit mehreren Fingern gleichzeitig
  - **Ausweichen** (`M3+F2`): weicht dem Mauszeiger aus, damit sie nichts verdeckt
  - **Ortholinear**: Tasten in geraden Spalten
  - größer und kleiner per Knopf, merkt sich Position und Größe
  - Deckkraft einstellbar, auch wenn die Transparenzeffekte von Windows aus sind
  - Screenreader lesen die Tasten vor und können die Knöpfe bedienen
- Alle Texte auf Deutsch und Englisch, in Dateien, die man ohne Programmierkenntnisse übersetzen kann.

## Behoben

- ReNeo wurde beendet, wenn ein Laptop vom Netzteil auf Akku wechselte: Die Autostart-Aufgabe der alten
  Anleitung war so eingestellt. Das Setup richtet sie richtig ein.
- Nach Ruhezustand, Sperrbildschirm oder Remote-Desktop bleiben keine Tasten mehr „hängen“.
- ReNeo meldet sich, wenn es mit Administratorrechten aus einem Ordner läuft, den jedes Programm verändern kann.
- KOY nutzt jetzt den Windows-Treiber kbdkoy, wenn er installiert ist.

## Weiterhin

- Das Neo-Projekt und seine Treiber: <https://neo-layout.org>
- ReNeo bleibt freie Software unter der GNU General Public License 3.0, ohne Werbung, ohne Datensammlung.
