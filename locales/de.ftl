# Keykind – deutsche Texte
#
# Format: https://projectfluent.org/fluent/guide/
# Jede Zeile "kennung = Text". Platzhalter wie { $hotkey } werden vom Programm gefüllt
# und müssen erhalten bleiben. "&" markiert im Menü die Zugriffstaste (unterstrichener Buchstabe);
# innerhalb eines Menüs muss jede Zugriffstaste eindeutig sein.

## Tray-Menü

menu-osk = &Bildschirmtastatur
menu-development-version = Keykind (Entwicklungsversion)

## Tooltip des Tray-Symbols

tray-paused = pausiert
tray-resume-hint = { $hotkey } zum Fortsetzen
tray-bypassed = gerade nicht aktiv
tray-blacklisted = In diesem Fenster ausgeschaltet (Ausschlussliste)
tray-no-neo-layout = In Windows ist kein Neo-Layout eingestellt
tray-standalone = Standalone
tray-extension = Erweiterung für { $driver }
tray-mod4-lock = Mod4-Lock aktiv
tray-one-handed = Einhandmodus aktiv
tray-logging = Protokoll wird geschrieben

## Bildschirmtastatur

osk-layer = Ebene { $layer }
osk-mod4-lock = Mod4-Lock
osk-close = Bildschirmtastatur schließen
# Spaltenüberschriften über der Zahlenreihe, kurz halten
finger-pinky = Kleiner F.
finger-ring = Ring
finger-middle = Mittel
finger-index = Zeige

## Für Screenreader: werden vorgelesen, daher ausgeschrieben

spoken-pinky = kleiner Finger
spoken-ring = Ringfinger
spoken-middle = Mittelfinger
spoken-index = Zeigefinger
spoken-thumb = Daumen
spoken-left = { $finger } links
spoken-right = { $finger } rechts
spoken-held = gehalten
key-shift = Umschalt
key-backspace = Rücktaste
key-enter = Eingabe
key-space = Leertaste
key-tab = Tabulator

## Protokoll der Debugversion

log-consent-title = Keykind-Debugversion
log-consent =
    Dies ist die Debugversion von Keykind. Sie kann für Fehlerberichte ein Diagnoseprotokoll schreiben nach:
    { $folder }

    Das Protokoll ist zum Teilen gedacht: Tasten, die Text erzeugen, getippte Zeichen, Compose-Eingaben und Fenstertitel werden durch Platzhalter ersetzt. Es zeigt aber weiterhin, wann und wie viele Tasten du gedrückt hast und welche Modifier und Sondertasten du benutzt hast.

    Protokolldateien werden nach { $days ->
        [one] einem Tag
       *[other] { $days } Tagen
    } gelöscht.

    Protokoll schreiben?

## Sicherheit

warning-security = Keykind-Sicherheitswarnung
warning-unprotected-installation =
    Keykind läuft mit Administratorrechten, aber seine Dateien können ohne Administratorrechte verändert werden:
    { $path }

    Jedes Programm, das du startest, könnte Keykinds Dateien oder Layouts austauschen und bei der nächsten Anmeldung Administratorrechte erlangen.

    Verschiebe Keykind in einen Ordner, den nur Administratoren ändern können, z. B. C:\Program Files\Keykind. Deine Einstellungen liegen dann in %APPDATA%\Keykind.

    Wenn du das Risiko in Kauf nimmst, setze "warnUnprotectedInstallation" in config.json auf false.

## Fehlermeldungen

error-invalid-hotkey-modifier = Unbekannte Zusatztaste '{ $modifier }' im Tastenkürzel. Möglich sind Shift, Ctrl, Alt und Win.
error-invalid-hotkey-key = Unbekannte Taste '{ $key }' im Tastenkürzel. Beispiele: Pause, F12 oder A.
error-blacklist-must-contain-window-title = Jeder Eintrag der Ausschlussliste braucht einen Fenstertitel ("windowTitle").
error-invalid-blacklist-pattern =
    Dieses Muster der Ausschlussliste ist ungültig: '{ $pattern }'
    { $error }
error-invalid-setting = Die Einstellung "{ $setting }" in config.json hat einen ungültigen Wert.
error-occurred-while-starting =
    Keykind konnte nicht starten:
    { $error }
error-while-initializing = Keykind konnte nicht starten
reneo-still-running =
    ReNeo läuft noch. Keykind ist der neue Name von ReNeo und ersetzt es.
    Beende ReNeo in seinem Tray-Menü und starte Keykind dann noch einmal.
error-path-does-not-exist = { $path } wurde nicht gefunden.
error-while-parsing =
    { $file } konnte nicht gelesen werden.
    { $error }

## Einstellungsfenster
settings-title = Keykind – Einstellungen
nav-general = Allgemein
nav-layouts = Layouts
nav-osk = Bildschirmtastatur
nav-hotkeys = Tastenkürzel
nav-blacklist = Ausschlussliste
nav-one-handed = Einhandmodus
nav-security = Erweitert
nav-about = Info
settings-load-failed = Einstellungen konnten nicht geladen werden
settings-refused = Nicht gespeichert
settings-applied = Gespeichert und sofort aktiv.
settings-saved-not-running = Gespeichert. Keykind läuft gerade nicht, die Änderung gilt ab dem nächsten Start.
settings-mode = Modus
settings-mode-standalone = Standalone: Keykind ersetzt das Windows-Layout (z. B. QWERTZ)
settings-mode-extension = Erweiterung: nur zusammen mit einem Neo-Treiber wie kbdneo
settings-layout = Tastaturlayout
settings-layout-note = Im Standalone-Modus, auch über das Tray-Menü wählbar
settings-language = Sprache
settings-language-note = Für Menüs, Meldungen und dieses Fenster
settings-mod4-lock = Mod4-Lock
settings-mod4-lock-note = Beide Mod4-Tasten zusammen schalten Ebene 4 fest
settings-start-at-sign-in = Keykind beim Anmelden starten
settings-start-at-sign-in-note = Nur für dein Konto
settings-auto-numlock = NumLock automatisch einschalten
settings-auto-numlock-note = Bei Laptops mit Ziffernblock im Buchstabenfeld ausschalten
settings-filter-neo = Mod3 und Mod4 vor Programmen verbergen
settings-filter-neo-note = Hilft, wenn Qt- oder GTK-Programme falsche Zeichen bekommen
settings-layouts-intro = Keykind kennt diese Layouts. Eigene Layouts kannst du in user-layouts.json ergänzen. Die Datei liegt im selben Ordner wie deine Einstellungen (config.json).
settings-layout-driver = Erweiterung für den Windows-Treiber { $driver }
settings-layout-no-driver = Nur im Standalone-Modus
settings-appearance = Darstellung
settings-appearance-system = Wie Windows
settings-appearance-light = Hell
settings-appearance-dark = Dunkel
settings-finger-zones = Fingerzonen
settings-finger-zones-note = Tasten nach dem Finger einfärben, der sie tippt
settings-home-mark = Markierung von e und n
settings-home-mark-note = Die Tasten mit der fühlbaren Erhebung
settings-home-mark-nub = Kurzer Steg
settings-home-mark-bar = Leiste unten
settings-home-mark-ring = Rahmen
settings-home-mark-underline = Unterstrichen
settings-numpad = Ziffernblock
settings-number-row = Zahlenreihe
settings-keyboard-shape = Tastaturform
settings-shape-iso = ISO (große Eingabetaste)
settings-shape-ansi = ANSI
settings-modifier-names = Namen der Modifier
settings-modifier-names-standard = M3 und M4
settings-modifier-names-three = Sym und Cur (für 3l)
settings-hotkeys-intro = Leer lassen, wenn du kein Tastenkürzel möchtest. Beispiele: Shift+Pause, Ctrl+Alt+F12. Mod3+F1 (Bildschirmtastatur), Mod3+F2 (Bildschirmtastatur ausweichen lassen) und Mod3+F10 (Einhandmodus) funktionieren immer.
settings-hotkey-activation = Aktivieren und Deaktivieren
settings-hotkey-osk = Bildschirmtastatur
settings-hotkey-one-handed = Einhandmodus
settings-blacklist-intro = In Fenstern, deren Titel zu einem dieser Muster passt, schaltet sich Keykind aus. Die Muster sind reguläre Ausdrücke.
settings-blacklist-placeholder = z. B. ^Remotedesktop
settings-blacklist-add = Hinzufügen
settings-blacklist-remove = Entfernen
settings-blacklist-empty = Keine Einträge
settings-one-handed-intro = Halte die Leertaste, um die Tastatur zu spiegeln: so erreicht eine Hand alle Tasten. Ein- und ausschalten mit Mod3+F10 oder im Tray-Menü. Spiegeltaste und Zuordnung stehen in config.json unter "oneHandedMode".
settings-warn-unprotected = Vor ungeschützter Installation warnen
settings-warn-unprotected-note = Warnt, wenn Keykind mit Administratorrechten aus einem Ordner läuft, den jedes Programm verändern kann
settings-log-retention = Protokolle aufbewahren (Tage)
settings-log-retention-note = Nur die Debugversion schreibt Protokolle, und nur nach Rückfrage
settings-open-config = config.json im Editor öffnen
settings-open-log-folder = Protokollordner öffnen
settings-version = Version { $version }
settings-license = Keykind ist freie Software unter der GNU General Public License 3.0. Es baut auf ReNeo von Robert Heedt auf.
settings-source = Quellcode auf GitHub
settings-neo-website = Neo-Tastaturbelegungen
settings-runtime-missing =
    Für das Einstellungsfenster fehlt die Windows App Runtime 2.4. Deshalb öffnet sich stattdessen config.json im Editor.

    { $error }

## Flyout
flyout-layout = Tastaturlayout
flyout-osk = Bildschirmtastatur
flyout-one-handed = Einhandmodus
flyout-back = Zurück
flyout-settings = Einstellungen
flyout-quit = Beenden
flyout-mod4-lock-off = Mod4-Lock aus
flyout-on = an
flyout-off = aus
flyout-selected = ausgewählt
flyout-switch-on = An
flyout-switch-off = Aus
flyout-toggle-hint = Ein/Aus: { $hotkey }
flyout-next-layout = Zum nächsten Layout wechseln
flyout-choose-layout = Tastaturlayout wählen
flyout-mod4-lock-on = Mod4-Lock an
flyout-group-neo = Neo-Familie
flyout-group-other = Andere Layouts
flyout-group-own = Eigene Layouts
flyout-search = Layout suchen
flyout-no-match = Kein Layout gefunden
flyout-expanded = aufgeklappt
flyout-collapsed = zugeklappt
settings-ortholinear = Ortholinear
settings-ortholinear-note = Tasten in geraden Spalten statt versetzt, wie auf ortholinearen Tastaturen
osk-smaller = Bildschirmtastatur verkleinern
osk-larger = Bildschirmtastatur vergrößern
osk-interactive = Klickbar
settings-hotkey-osk-evade = Bildschirmtastatur ausweichen lassen
osk-evade = Ausweichen
driver-intro = Mit Windows-Treiber wird ein Layout zu einem echten Windows-Layout: es funktioniert dann auch auf dem Anmeldebildschirm, in Spielen und in Programmen mit Administratorrechten. Keykind ergänzt, was der Treiber nicht kann. Treiber aus dem Neo-Projekt (GPL-3.0).
driver-current = gerade gewählt
layout-own = eigenes Layout
driver-file = Treiber { $file }
driver-none-available = Läuft nur über Keykind, für dieses Layout gibt es keinen Windows-Treiber
driver-state-active = Treiber aktiv
driver-state-installed = Treiber installiert
driver-state-none = ohne Treiber
driver-state-unavailable = kein Treiber verfügbar
driver-state-other = nicht von Keykind installiert
driver-state-leftover = Reste einer früheren Installation
driver-state-problem = Problem gefunden
driver-install = Treiber installieren
driver-replace = Durch Keykinds Version ersetzen
driver-remove = Entfernen
driver-check-files = Dateien
driver-check-registered = In Windows registriert
driver-check-list = In deiner Sprachliste
driver-check-active = Gerade aktiv
driver-files-ok = 64 und 32 Bit
driver-files-other = eine andere Version als Keykinds
driver-files-missing32 = 32-Bit-Datei fehlt: ältere Programme tippen QWERTZ
driver-files-missing = Treiberdatei fehlt
driver-registered-as = als „{ $name }“
driver-not-registered = nicht registriert
driver-in-list = Win+Leertaste
driver-not-in-list = nicht in der Liste
driver-active = Keykind ergänzt den Treiber
driver-not-active = nicht eingestellt
driver-fix-files = Dateien ergänzen
driver-fix-register = Registrieren
driver-fix-list = Hinzufügen
driver-installed = Installiert. Damit Programme, die schon laufen, den Treiber sehen, melde dich einmal ab.
driver-removed = Entfernt. Nach dem nächsten Abmelden ist der Treiber ganz weg.
driver-failed = Das hat nicht geklappt
driver-unknown = Der Treiberstatus konnte nicht gelesen werden
driver-not-shipped = Dieses Keykind-Paket enthält keine Treiberdateien. Keykind tippt das Layout trotzdem selbst, solange es läuft.
onb-title = Keykind einrichten
onb-step = Schritt { $step } von { $count }
onb-welcome = Willkommen bei Keykind
onb-welcome-text = Welches Layout möchtest du tippen? Du kannst es später jederzeit ändern.
onb-neo = In der heutigen Form seit 2010
onb-bone = Neo-Familie, andere Buchstabenbelegung
onb-neoqwertz = Buchstaben wie QWERTZ, dazu Neos Ebenen 3 bis 6
onb-noted = Neuere Variante für Deutsch und Englisch
onb-more-layouts = Weitere Layouts wie AdNW, KOY, Mine, VOU und 3l findest du später in den Einstellungen.
onb-how = Wie soll Neo laufen?
onb-with-driver = Mit Windows-Treiber (empfohlen)
onb-with-driver-text = Neo funktioniert überall: auf dem Anmeldebildschirm, in Spielen und in Programmen mit Administratorrechten.
onb-with-driver-note = Fragt einmal nach Administratorrechten. Danach einmal abmelden.
onb-only-keykind = Nur Keykind
onb-only-keykind-text = Sofort startklar, ohne Neustart. Auf dem Anmeldebildschirm tippst du weiter QWERTZ.
onb-only-keykind-note = Den Treiber kannst du später in den Einstellungen nachinstallieren.
onb-setup = Keykind wird eingerichtet
onb-setup-text = Das dauert nur einen Moment.
onb-saved = Layout gespeichert
onb-driver-running = Treiber wird installiert, Windows fragt nach Administratorrechten …
onb-driver-done = Treiber installiert und zur Sprachliste hinzugefügt
onb-applied = Keykind übernimmt die Einstellungen
onb-retry = Nochmal versuchen
onb-without-driver = Ohne Treiber weiter
onb-try = Probier es aus
onb-try-text = Tipp hier etwas. Mit Mod3+F1 siehst du die Bildschirmtastatur, falls du eine Taste suchst.
onb-try-field = Testfeld
onb-sign-out-note = Damit der Treiber auch in Programmen greift, die schon laufen, melde dich einmal ab.
onb-sign-out-later = Später abmelden
onb-sign-out-now = Jetzt abmelden
onb-next = Weiter
onb-back = Zurück
onb-done = Fertig
update-available = Keykind { $version } ist da
update-ready = Das Update ist bereit. Keykind startet zum Installieren neu.
update-click-to-install = Klicke hier, um es jetzt zu installieren.
update-later = Später
update-whats-new = Was ist neu?
update-see-news = Klicke hier, um zu sehen, was neu ist.
update-at-next-start = Das Update wird beim nächsten Start installiert.
update-failed = Das Update konnte nicht installiert werden: { $error }
nav-updates = Updates
settings-update-check = Nach Updates suchen
settings-update-check-note = Keykind fragt dafür nur GitHub nach der neuesten Version. Über dich wird nichts gesendet.
settings-check-never = Nie
settings-check-daily = Täglich
settings-check-weekly = Wöchentlich
settings-check-monthly = Monatlich
settings-update-action = Neue Versionen
settings-update-action-note = Es werden nur Updates des Keykind-Projekts angenommen, geprüft mit ihrer Prüfsumme
settings-set-by-administrator = Von der Administration festgelegt
settings-action-notify = Nur Bescheid sagen
settings-action-download = Herunterladen und vorher fragen
settings-action-next-start = Beim nächsten Start installieren
settings-action-now = Sofort installieren
settings-check-now = Jetzt nachsehen
settings-checking = Sehe nach …
update-latest = Du hast die neueste Version ({ $version })
update-no-release = Es ist noch keine Version veröffentlicht
update-development = Entwicklungsversion: sie aktualisiert sich nicht selbst
update-last-check =
    zuletzt nachgesehen { $hours ->
        [0] gerade eben
        [one] vor einer Stunde
       *[other] vor { $hours } Stunden
    }
update-never-checked = noch nicht nachgesehen
update-install-now = Jetzt installieren
flyout-update = Keykind { $version } ist bereit
settings-reload = config.json neu laden
settings-osk-opacity = Deckkraft
settings-osk-opacity-note = Wie stark die Bildschirmtastatur verdeckt, was hinter ihr liegt. Funktioniert auch, wenn die Transparenzeffekte von Windows ausgeschaltet sind.
osk-click-through = Durchklicken
osk-click-through-hint = Strg halten zum Verschieben
driver-files-older = eine ältere Version von Keykind
driver-update-files = Aktualisieren
settings-key-record = Tastenverlauf
settings-key-record-note = Keykind merkt sich die Tastenanschläge der letzten Minuten, ohne Buchstaben: nur Sondertasten, Zeitpunkte und die aktive Ebene. Das hilft bei Fehlern wie einer Ebene, die hängen bleibt. Gespeichert wird nur, wenn du hier klickst.
settings-key-record-save = Speichern und öffnen
settings-gpu-render = Bildschirmtastatur und Schnellmenü mit der Grafikkarte zeichnen
settings-gpu-render-note = Normalerweise zeichnet Keykind sie mit dem Prozessor: Das sieht gleich aus und braucht rund 30 MB weniger Arbeitsspeicher. Einschalten, falls die Bildschirmtastatur auf einem sehr langsamen Gerät ruckelt.
own-layouts-broken = Deine eigenen Layouts konnten nicht geladen werden. Keykind startet vorerst nur mit den mitgelieferten. Problem: { $error }
own-layouts-open-file = Datei zum Reparieren öffnen
