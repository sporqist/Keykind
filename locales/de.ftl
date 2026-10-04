# ReNeo – deutsche Texte
#
# Format: https://projectfluent.org/fluent/guide/
# Jede Zeile "kennung = Text". Platzhalter wie { $hotkey } werden vom Programm gefüllt
# und müssen erhalten bleiben. "&" markiert im Menü die Zugriffstaste (unterstrichener Buchstabe);
# innerhalb eines Menüs muss jede Zugriffstaste eindeutig sein.

## Tray-Menü

menu-disable = &Deaktivieren
menu-enable = &Aktivieren
menu-reload = Neu &laden
menu-choose-layout = &Tastaturlayout
menu-quit = Beende&n
menu-osk = &Bildschirmtastatur
menu-one-handed-mode = &Einhandmodus
menu-open-settings = Ein&stellungen öffnen (config.json)
menu-open-log-folder = &Protokollordner öffnen
menu-layout-from-windows = Tastaturlayout (in Windows gewählt)
menu-development-version = ReNeo (Entwicklungsversion)

## Tooltip des Tray-Symbols

tray-paused = pausiert
tray-resume-hint = { $hotkey } zum Fortsetzen
tray-bypassed = umgangen
tray-blacklisted = Fenster steht auf der Ausschlussliste
tray-no-neo-layout = Kein Neo-Layout in Windows gewählt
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

log-consent-title = ReNeo-Debugversion
log-consent =
    Dies ist die Debugversion von ReNeo. Sie kann für Fehlerberichte ein Diagnoseprotokoll schreiben nach:
    { $folder }

    Das Protokoll ist zum Teilen gedacht: Tasten, die Text erzeugen, getippte Zeichen, Compose-Eingaben und Fenstertitel werden durch Platzhalter ersetzt. Es zeigt aber weiterhin, wann und wie viele Tasten du gedrückt hast und welche Modifier und Sondertasten du benutzt hast.

    Protokolldateien werden nach { $days ->
        [one] einem Tag
       *[other] { $days } Tagen
    } gelöscht.

    Protokoll schreiben?

## Sicherheit

warning-security = ReNeo-Sicherheitswarnung
warning-unprotected-installation =
    ReNeo läuft mit Administratorrechten, aber seine Dateien können ohne Administratorrechte verändert werden:
    { $path }

    Jedes Programm, das du startest, könnte ReNeos Dateien oder Layouts austauschen und bei der nächsten Anmeldung Administratorrechte erlangen.

    Verschiebe ReNeo in einen Ordner, den nur Administratoren ändern können, z. B. C:\Program Files\ReNeo. Deine Einstellungen liegen dann in %APPDATA%\ReNeo.

    Wenn du das Risiko in Kauf nimmst, setze "warnUnprotectedInstallation" in config.json auf false.

## Fehlermeldungen

error-invalid-hotkey-modifier = Nicht existierender Hotkey-Modifier '{ $modifier }'. Mögliche Werte sind Shift, Ctrl, Alt, Win.
error-invalid-hotkey-key = Unbekannte Hotkey-Taste '{ $key }', z. B. Pause, F12 oder A.
error-blacklist-must-contain-window-title = Blacklist-Einträge müssen "windowTitle" enthalten.
error-invalid-blacklist-pattern =
    Ungültiges Blacklist-Muster '{ $pattern }':
    { $error }
error-invalid-setting = Ungültige Einstellung "{ $setting }" in config.json.
error-occurred-while-starting =
    Beim Starten von ReNeo ist ein Fehler aufgetreten:
    { $error }
error-while-initializing = Fehler beim Initialisieren
error-path-does-not-exist = { $path } existiert nicht.
error-while-parsing =
    Fehler beim Parsen von { $file }.
    { $error }
