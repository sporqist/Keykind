//! User-visible texts in English and German.
//!
//! Ported from source/localization.d. Texts take positional arguments marked with `{}`.

use std::fmt::Display;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    English,
    #[default]
    German,
}

impl Language {
    /// Parses the "language" setting of config.json, case insensitive
    pub fn parse(name: &str) -> Option<Language> {
        match name.to_ascii_lowercase().as_str() {
            "english" => Some(Language::English),
            "german" => Some(Language::German),
            _ => None,
        }
    }

    /// Name of the Ctrl key on keyboards of the language
    pub fn ctrl_name(self) -> &'static str {
        match self {
            Language::English => "Ctrl",
            Language::German => "Strg",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Text {
    MenuDisable,
    MenuEnable,
    MenuReload,
    MenuChooseLayout,
    MenuQuit,
    MenuOsk,
    MenuOneHandedMode,
    MenuOpenSettings,
    MenuOpenLogFolder,
    MenuLayoutFromWindows,
    MenuDevelopmentVersion,

    TrayPaused,
    TrayResumeHint,
    TrayBypassed,
    TrayBlacklisted,
    TrayNoNeoLayout,
    TrayStandalone,
    TrayExtension,
    TrayMod4Lock,
    TrayOneHanded,
    TrayLogging,

    OskLayer,
    OskMod4Lock,
    OskClose,
    FingerPinky,
    FingerRing,
    FingerMiddle,
    FingerIndex,
    SpokenPinky,
    SpokenRing,
    SpokenMiddle,
    SpokenIndex,
    SpokenThumb,
    SpokenLeft,
    SpokenRight,
    SpokenHeld,
    KeyShift,
    KeyBackspace,
    KeyEnter,
    KeySpace,
    KeyTab,

    LogConsentTitle,
    LogConsent,

    WarningSecurity,
    WarningUnprotectedInstallation,

    ErrorInvalidHotkeyModifier,
    ErrorInvalidHotkeyKey,
    ErrorBlacklistMustContainWindowTitle,
    ErrorInvalidBlacklistPattern,
    ErrorInvalidSetting,
    ErrorOccurredWhileStarting,
    ErrorWhileInitializing,
    ErrorPathDoesNotExist,
    ErrorWhileParsing,
}

/// The text with `{}` replaced by the arguments in order
pub fn text(language: Language, id: Text, args: &[&dyn Display]) -> String {
    let template = template(language, id);
    let mut result = String::with_capacity(template.len() + 16);
    let mut args = args.iter();
    let mut parts = template.split("{}");
    if let Some(first) = parts.next() {
        result.push_str(first);
    }
    for part in parts {
        if let Some(arg) = args.next() {
            result.push_str(&arg.to_string());
        }
        result.push_str(part);
    }
    result
}

fn template(language: Language, id: Text) -> &'static str {
    use Language::{English as En, German as De};
    use Text::*;
    // "&" marks the access key of a menu item, "\t" separates the hotkey
    match (id, language) {
        (MenuDisable, En) => "&Deactivate\t{}",
        (MenuDisable, De) => "&Deaktivieren\t{}",
        (MenuEnable, En) => "&Activate\t{}",
        (MenuEnable, De) => "&Aktivieren\t{}",
        (MenuReload, En) => "&Reload",
        (MenuReload, De) => "Neu &laden",
        (MenuChooseLayout, En) => "&Layout",
        (MenuChooseLayout, De) => "&Tastaturlayout",
        (MenuQuit, En) => "&Quit",
        (MenuQuit, De) => "Beende&n",
        (MenuOsk, En) => "&On-Screen Keyboard\t{}",
        (MenuOsk, De) => "&Bildschirmtastatur\t{}",
        (MenuOneHandedMode, En) => "One-&Handed Mode\t{}",
        (MenuOneHandedMode, De) => "&Einhandmodus\t{}",
        (MenuOpenSettings, En) => "Open &settings (config.json)",
        (MenuOpenSettings, De) => "Ein&stellungen öffnen (config.json)",
        (MenuOpenLogFolder, En) => "Open log &folder",
        (MenuOpenLogFolder, De) => "&Protokollordner öffnen",
        (MenuLayoutFromWindows, En) => "Layout (selected in Windows)",
        (MenuLayoutFromWindows, De) => "Tastaturlayout (in Windows gewählt)",
        (MenuDevelopmentVersion, En) => "ReNeo (development build)",
        (MenuDevelopmentVersion, De) => "ReNeo (Entwicklungsversion)",

        (TrayPaused, En) => "paused",
        (TrayPaused, De) => "pausiert",
        (TrayResumeHint, En) => "{} to resume",
        (TrayResumeHint, De) => "{} zum Fortsetzen",
        (TrayBypassed, En) => "bypassed",
        (TrayBypassed, De) => "umgangen",
        (TrayBlacklisted, En) => "Window is on the blacklist",
        (TrayBlacklisted, De) => "Fenster steht auf der Ausschlussliste",
        (TrayNoNeoLayout, En) => "No Neo layout selected in Windows",
        (TrayNoNeoLayout, De) => "Kein Neo-Layout in Windows gewählt",
        (TrayStandalone, _) => "Standalone",
        (TrayExtension, En) => "Extension for {}",
        (TrayExtension, De) => "Erweiterung für {}",
        (TrayMod4Lock, En) => "Mod4 lock on",
        (TrayMod4Lock, De) => "Mod4-Lock aktiv",
        (TrayOneHanded, En) => "One-handed mode on",
        (TrayOneHanded, De) => "Einhandmodus aktiv",
        (TrayLogging, En) => "Writing log",
        (TrayLogging, De) => "Protokoll wird geschrieben",

        (OskLayer, En) => "Layer {}",
        (OskLayer, De) => "Ebene {}",
        (OskMod4Lock, _) => "Mod4-Lock",
        (OskClose, En) => "Close on-screen keyboard",
        (OskClose, De) => "Bildschirmtastatur schließen",
        (FingerPinky, En) => "Pinky",
        (FingerPinky, De) => "Kleiner F.",
        (FingerRing, _) => "Ring",
        (FingerMiddle, En) => "Middle",
        (FingerMiddle, De) => "Mittel",
        (FingerIndex, En) => "Index",
        (FingerIndex, De) => "Zeige",
        // Spoken by screen readers, so in full words
        (SpokenPinky, En) => "pinky",
        (SpokenPinky, De) => "kleiner Finger",
        (SpokenRing, En) => "ring finger",
        (SpokenRing, De) => "Ringfinger",
        (SpokenMiddle, En) => "middle finger",
        (SpokenMiddle, De) => "Mittelfinger",
        (SpokenIndex, En) => "index finger",
        (SpokenIndex, De) => "Zeigefinger",
        (SpokenThumb, En) => "thumbs",
        (SpokenThumb, De) => "Daumen",
        (SpokenLeft, En) => "left {}",
        (SpokenLeft, De) => "{} links",
        (SpokenRight, En) => "right {}",
        (SpokenRight, De) => "{} rechts",
        (SpokenHeld, En) => "held",
        (SpokenHeld, De) => "gehalten",
        (KeyShift, En) => "Shift",
        (KeyShift, De) => "Umschalt",
        (KeyBackspace, En) => "Backspace",
        (KeyBackspace, De) => "Rücktaste",
        (KeyEnter, En) => "Enter",
        (KeyEnter, De) => "Eingabe",
        (KeySpace, En) => "Space",
        (KeySpace, De) => "Leertaste",
        (KeyTab, En) => "Tab",
        (KeyTab, De) => "Tabulator",

        (LogConsentTitle, En) => "ReNeo debug version",
        (LogConsentTitle, De) => "ReNeo-Debugversion",
        (LogConsent, En) => concat!(
            "This is the debug version of ReNeo. It can write a diagnostic log for bug reports to:\n{}\n\n",
            "The log is meant to be safe to share: keys that produce text, typed characters, compose input and ",
            "window titles are replaced by placeholders. It still shows when and how many keys you pressed, ",
            "and which modifiers and special keys you used.\n\n",
            "Log files are deleted after {} days.\n\nWrite a log?",
        ),
        (LogConsent, De) => concat!(
            "Dies ist die Debugversion von ReNeo. Sie kann für Fehlerberichte ein Diagnoseprotokoll schreiben nach:\n{}\n\n",
            "Das Protokoll ist zum Teilen gedacht: Tasten, die Text erzeugen, getippte Zeichen, Compose-Eingaben und ",
            "Fenstertitel werden durch Platzhalter ersetzt. Es zeigt aber weiterhin, wann und wie viele Tasten du gedrückt hast ",
            "und welche Modifier und Sondertasten du benutzt hast.\n\n",
            "Protokolldateien werden nach {} Tagen gelöscht.\n\nProtokoll schreiben?",
        ),

        (WarningSecurity, En) => "ReNeo security warning",
        (WarningSecurity, De) => "ReNeo-Sicherheitswarnung",
        (WarningUnprotectedInstallation, En) => concat!(
            "ReNeo runs with administrator rights, but its files can be changed without administrator rights:\n{}\n\n",
            "Any program you run could replace ReNeo's files or layouts and gain administrator rights at your next logon.\n\n",
            "Move ReNeo to a folder that only administrators can change, e.g. C:\\Program Files\\ReNeo. ",
            "Your settings are then stored in %APPDATA%\\ReNeo.\n\n",
            "If you accept the risk, set \"warnUnprotectedInstallation\" to false in config.json.",
        ),
        (WarningUnprotectedInstallation, De) => concat!(
            "ReNeo läuft mit Administratorrechten, aber seine Dateien können ohne Administratorrechte verändert werden:\n{}\n\n",
            "Jedes Programm, das du startest, könnte ReNeos Dateien oder Layouts austauschen und bei der nächsten Anmeldung ",
            "Administratorrechte erlangen.\n\n",
            "Verschiebe ReNeo in einen Ordner, den nur Administratoren ändern können, z. B. C:\\Program Files\\ReNeo. ",
            "Deine Einstellungen liegen dann in %APPDATA%\\ReNeo.\n\n",
            "Wenn du das Risiko in Kauf nimmst, setze \"warnUnprotectedInstallation\" in config.json auf false.",
        ),

        (ErrorInvalidHotkeyModifier, En) => "Non-existent hotkey modifier '{}'. Possible values are Shift, Ctrl, Alt, Win.",
        (ErrorInvalidHotkeyModifier, De) => "Nicht existierender Hotkey-Modifier '{}'. Mögliche Werte sind Shift, Ctrl, Alt, Win.",
        (ErrorInvalidHotkeyKey, En) => "Unknown hotkey key '{}', e.g. Pause, F12 or A.",
        (ErrorInvalidHotkeyKey, De) => "Unbekannte Hotkey-Taste '{}', z. B. Pause, F12 oder A.",
        (ErrorBlacklistMustContainWindowTitle, En) => "Blacklist entries must contain \"windowTitle\".",
        (ErrorBlacklistMustContainWindowTitle, De) => "Blacklist-Einträge müssen \"windowTitle\" enthalten.",
        (ErrorInvalidBlacklistPattern, En) => "Invalid blacklist pattern '{}':\n{}",
        (ErrorInvalidBlacklistPattern, De) => "Ungültiges Blacklist-Muster '{}':\n{}",
        (ErrorInvalidSetting, En) => "Invalid setting \"{}\" in config.json.",
        (ErrorInvalidSetting, De) => "Ungültige Einstellung \"{}\" in config.json.",
        (ErrorOccurredWhileStarting, En) => "An error occurred while starting ReNeo:\n{}",
        (ErrorOccurredWhileStarting, De) => "Beim Starten von ReNeo ist ein Fehler aufgetreten:\n{}",
        (ErrorWhileInitializing, En) => "Error during initialization",
        (ErrorWhileInitializing, De) => "Fehler beim Initialisieren",
        (ErrorPathDoesNotExist, En) => "{} does not exist.",
        (ErrorPathDoesNotExist, De) => "{} existiert nicht.",
        (ErrorWhileParsing, En) => "Error while parsing {}.\n{}",
        (ErrorWhileParsing, De) => "Fehler beim Parsen von {}.\n{}",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LANGUAGES: [Language; 2] = [Language::English, Language::German];

    #[test]
    fn fills_in_arguments() {
        for language in LANGUAGES {
            let consent = text(language, Text::LogConsent, &[&r"C:\logs", &7]);
            assert!(consent.contains(r"C:\logs") && consent.contains('7') && !consent.contains("{}"), "{consent}");
        }
        assert_eq!(text(Language::English, Text::MenuReload, &[]), "&Reload");
        assert_eq!(text(Language::German, Text::TrayResumeHint, &[&"Shift+Pause"]), "Shift+Pause zum Fortsetzen");
        assert_eq!(Language::parse("German"), Some(Language::German));
        assert_eq!(Language::parse("klingon"), None);
    }

    #[test]
    fn menu_access_keys_are_unique() {
        for language in LANGUAGES {
            for toggle in [Text::MenuDisable, Text::MenuEnable] {
                let mut keys = Vec::new();
                for item in [
                    Text::MenuChooseLayout,
                    Text::MenuOsk,
                    Text::MenuOneHandedMode,
                    Text::MenuOpenSettings,
                    Text::MenuOpenLogFolder,
                    Text::MenuReload,
                    toggle,
                    Text::MenuQuit,
                ] {
                    let label = text(language, item, &[&"X"]);
                    let key = label.split_once('&').and_then(|(_, rest)| rest.chars().next()).expect(&label);
                    let key = key.to_lowercase().next().unwrap();
                    assert!(!keys.contains(&key), "{label}");
                    keys.push(key);
                }
            }
        }
    }
}
