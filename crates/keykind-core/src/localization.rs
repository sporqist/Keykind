//! User-visible texts, from the Fluent files `locales/de.ftl` and `locales/en.ftl`.
//!
//! Translators edit those plain text files (format: <https://projectfluent.org/fluent/guide/>); they are compiled
//! into the program. Code refers to texts by [`Text`] and passes placeholder values in the order of the message's
//! variables, see [`message`]. A message missing in German falls back to English.

use std::fmt::Display;
use std::sync::OnceLock;

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource};
use unic_langid::LanguageIdentifier;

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
    MenuOsk,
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
    ReneoStillRunning,
    ErrorPathDoesNotExist,
    ErrorWhileParsing,
    SettingsTitle,
    NavGeneral,
    NavLayouts,
    NavOsk,
    NavHotkeys,
    NavBlacklist,
    NavOneHanded,
    NavSecurity,
    NavAbout,
    SettingsLoadFailed,
    SettingsRefused,
    SettingsApplied,
    SettingsSavedNotRunning,
    SettingsMode,
    SettingsModeStandalone,
    SettingsModeExtension,
    SettingsLayout,
    SettingsLayoutNote,
    SettingsLanguage,
    SettingsLanguageNote,
    SettingsMod4Lock,
    SettingsMod4LockNote,
    SettingsStartAtSignIn,
    SettingsStartAtSignInNote,
    SettingsAutoNumlock,
    SettingsAutoNumlockNote,
    SettingsFilterNeo,
    SettingsFilterNeoNote,
    SettingsLayoutsIntro,
    SettingsLayoutDriver,
    SettingsLayoutNoDriver,
    SettingsAppearance,
    SettingsAppearanceSystem,
    SettingsAppearanceLight,
    SettingsAppearanceDark,
    SettingsFingerZones,
    SettingsFingerZonesNote,
    SettingsHomeMark,
    SettingsHomeMarkNote,
    SettingsHomeMarkNub,
    SettingsHomeMarkBar,
    SettingsHomeMarkRing,
    SettingsHomeMarkUnderline,
    SettingsNumpad,
    SettingsNumberRow,
    SettingsKeyboardShape,
    SettingsShapeIso,
    SettingsShapeAnsi,
    SettingsModifierNames,
    SettingsModifierNamesStandard,
    SettingsModifierNamesThree,
    SettingsHotkeysIntro,
    SettingsHotkeyActivation,
    SettingsHotkeyOsk,
    SettingsHotkeyOneHanded,
    SettingsBlacklistIntro,
    SettingsBlacklistPlaceholder,
    SettingsBlacklistAdd,
    SettingsBlacklistRemove,
    SettingsBlacklistEmpty,
    SettingsOneHandedIntro,
    SettingsWarnUnprotected,
    SettingsWarnUnprotectedNote,
    SettingsLogRetention,
    SettingsLogRetentionNote,
    SettingsOpenConfig,
    SettingsOpenLogFolder,
    SettingsVersion,
    SettingsLicense,
    SettingsSource,
    SettingsNeoWebsite,
    SettingsRuntimeMissing,
    FlyoutLayout,
    FlyoutOsk,
    FlyoutOneHanded,
    FlyoutBack,
    FlyoutSettings,
    FlyoutQuit,
    FlyoutMod4LockOff,
    FlyoutOn,
    FlyoutOff,
    FlyoutSelected,
    FlyoutSwitchOn,
    FlyoutSwitchOff,
    FlyoutToggleHint,
    FlyoutNextLayout,
    FlyoutChooseLayout,
    FlyoutMod4LockOn,
    FlyoutGroupNeo,
    FlyoutGroupOther,
    FlyoutGroupOwn,
    FlyoutSearch,
    FlyoutNoMatch,
    FlyoutExpanded,
    FlyoutCollapsed,
    SettingsOrtholinear,
    SettingsOrtholinearNote,
    OskSmaller,
    OskLarger,
    OskInteractive,
    SettingsHotkeyOskEvade,
    OskEvade,
    DriverIntro,
    DriverCurrent,
    LayoutOwn,
    DriverFile,
    DriverNoneAvailable,
    DriverStateActive,
    DriverStateInstalled,
    DriverStateNone,
    DriverStateUnavailable,
    DriverStateOther,
    DriverStateLeftover,
    DriverStateProblem,
    DriverInstall,
    DriverReplace,
    DriverRemove,
    DriverCheckFiles,
    DriverCheckRegistered,
    DriverCheckList,
    DriverCheckActive,
    DriverFilesOk,
    DriverFilesOther,
    DriverFilesMissing32,
    DriverFilesMissing,
    DriverRegisteredAs,
    DriverNotRegistered,
    DriverInList,
    DriverNotInList,
    DriverActive,
    DriverNotActive,
    DriverFixFiles,
    DriverFixRegister,
    DriverFixList,
    DriverInstalled,
    DriverRemoved,
    DriverFailed,
    DriverUnknown,
    DriverNotShipped,
    OnbTitle,
    OnbStep,
    OnbWelcome,
    OnbWelcomeText,
    OnbNeo,
    OnbBone,
    OnbNeoQwertz,
    OnbNoted,
    OnbMoreLayouts,
    OnbHow,
    OnbWithDriver,
    OnbWithDriverText,
    OnbWithDriverNote,
    OnbOnlyKeykind,
    OnbOnlyKeykindText,
    OnbOnlyKeykindNote,
    OnbSetup,
    OnbSetupText,
    OnbSaved,
    OnbDriverRunning,
    OnbDriverDone,
    OnbApplied,
    OnbRetry,
    OnbWithoutDriver,
    OnbTry,
    OnbTryText,
    OnbTryField,
    OnbSignOutNote,
    OnbSignOutLater,
    OnbSignOutNow,
    OnbNext,
    OnbBack,
    OnbDone,
    UpdateAvailable,
    UpdateReady,
    UpdateSeeNews,
    UpdateAtNextStart,
    UpdateFailed,
    NavUpdates,
    SettingsUpdateCheck,
    SettingsUpdateCheckNote,
    SettingsCheckNever,
    SettingsCheckDaily,
    SettingsCheckWeekly,
    SettingsCheckMonthly,
    SettingsUpdateAction,
    SettingsUpdateActionNote,
    SettingsSetByAdministrator,
    SettingsActionNotify,
    SettingsActionDownload,
    SettingsActionNextStart,
    SettingsActionNow,
    SettingsCheckNow,
    SettingsChecking,
    UpdateLatest,
    UpdateNoRelease,
    UpdateDevelopment,
    UpdateLastCheck,
    UpdateNeverChecked,
    UpdateInstallNow,
    FlyoutUpdate,
    SettingsReload,
    SettingsOskOpacity,
    SettingsOskOpacityNote,
    OskClickThrough,
    OskClickThroughHint,
    DriverFilesOlder,
    DriverUpdateFiles,
    SettingsKeyRecord,
    SettingsKeyRecordNote,
    SettingsKeyRecordSave,
    SettingsGpuRender,
    SettingsGpuRenderNote,
    OwnLayoutsBroken,
    OwnLayoutsOpenFile,
    UpdateClickToInstall,
    UpdateLater,
    UpdateWhatsNew,
}

impl Text {
    pub const ALL: [Text; 263] = [Text::MenuOsk, Text::MenuDevelopmentVersion, Text::TrayPaused, Text::TrayResumeHint, Text::TrayBypassed, Text::TrayBlacklisted, Text::TrayNoNeoLayout, Text::TrayStandalone, Text::TrayExtension, Text::TrayMod4Lock, Text::TrayOneHanded, Text::TrayLogging, Text::OskLayer, Text::OskMod4Lock, Text::OskClose, Text::FingerPinky, Text::FingerRing, Text::FingerMiddle, Text::FingerIndex, Text::SpokenPinky, Text::SpokenRing, Text::SpokenMiddle, Text::SpokenIndex, Text::SpokenThumb, Text::SpokenLeft, Text::SpokenRight, Text::SpokenHeld, Text::KeyShift, Text::KeyBackspace, Text::KeyEnter, Text::KeySpace, Text::KeyTab, Text::LogConsentTitle, Text::LogConsent, Text::WarningSecurity, Text::WarningUnprotectedInstallation, Text::ErrorInvalidHotkeyModifier, Text::ErrorInvalidHotkeyKey, Text::ErrorBlacklistMustContainWindowTitle, Text::ErrorInvalidBlacklistPattern, Text::ErrorInvalidSetting, Text::ErrorOccurredWhileStarting, Text::ErrorWhileInitializing, Text::ReneoStillRunning, Text::ErrorPathDoesNotExist, Text::ErrorWhileParsing, Text::SettingsTitle, Text::NavGeneral, Text::NavLayouts, Text::NavOsk, Text::NavHotkeys, Text::NavBlacklist, Text::NavOneHanded, Text::NavSecurity, Text::NavAbout, Text::SettingsLoadFailed, Text::SettingsRefused, Text::SettingsApplied, Text::SettingsSavedNotRunning, Text::SettingsMode, Text::SettingsModeStandalone, Text::SettingsModeExtension, Text::SettingsLayout, Text::SettingsLayoutNote, Text::SettingsLanguage, Text::SettingsLanguageNote, Text::SettingsMod4Lock, Text::SettingsMod4LockNote, Text::SettingsStartAtSignIn, Text::SettingsStartAtSignInNote, Text::SettingsAutoNumlock, Text::SettingsAutoNumlockNote, Text::SettingsFilterNeo, Text::SettingsFilterNeoNote, Text::SettingsLayoutsIntro, Text::SettingsLayoutDriver, Text::SettingsLayoutNoDriver, Text::SettingsAppearance, Text::SettingsAppearanceSystem, Text::SettingsAppearanceLight, Text::SettingsAppearanceDark, Text::SettingsFingerZones, Text::SettingsFingerZonesNote, Text::SettingsHomeMark, Text::SettingsHomeMarkNote, Text::SettingsHomeMarkNub, Text::SettingsHomeMarkBar, Text::SettingsHomeMarkRing, Text::SettingsHomeMarkUnderline, Text::SettingsNumpad, Text::SettingsNumberRow, Text::SettingsKeyboardShape, Text::SettingsShapeIso, Text::SettingsShapeAnsi, Text::SettingsModifierNames, Text::SettingsModifierNamesStandard, Text::SettingsModifierNamesThree, Text::SettingsHotkeysIntro, Text::SettingsHotkeyActivation, Text::SettingsHotkeyOsk, Text::SettingsHotkeyOneHanded, Text::SettingsBlacklistIntro, Text::SettingsBlacklistPlaceholder, Text::SettingsBlacklistAdd, Text::SettingsBlacklistRemove, Text::SettingsBlacklistEmpty, Text::SettingsOneHandedIntro, Text::SettingsWarnUnprotected, Text::SettingsWarnUnprotectedNote, Text::SettingsLogRetention, Text::SettingsLogRetentionNote, Text::SettingsOpenConfig, Text::SettingsOpenLogFolder, Text::SettingsVersion, Text::SettingsLicense, Text::SettingsSource, Text::SettingsNeoWebsite, Text::SettingsRuntimeMissing, Text::FlyoutLayout, Text::FlyoutOsk, Text::FlyoutOneHanded, Text::FlyoutBack, Text::FlyoutSettings, Text::FlyoutQuit, Text::FlyoutMod4LockOff, Text::FlyoutOn, Text::FlyoutOff, Text::FlyoutSelected, Text::FlyoutSwitchOn, Text::FlyoutSwitchOff, Text::FlyoutToggleHint, Text::FlyoutNextLayout, Text::FlyoutChooseLayout, Text::FlyoutMod4LockOn, Text::FlyoutGroupNeo, Text::FlyoutGroupOther, Text::FlyoutGroupOwn, Text::FlyoutSearch, Text::FlyoutNoMatch, Text::FlyoutExpanded, Text::FlyoutCollapsed, Text::SettingsOrtholinear, Text::SettingsOrtholinearNote, Text::OskSmaller, Text::OskLarger, Text::OskInteractive, Text::SettingsHotkeyOskEvade, Text::OskEvade, Text::DriverIntro, Text::DriverCurrent, Text::LayoutOwn, Text::DriverFile, Text::DriverNoneAvailable, Text::DriverStateActive, Text::DriverStateInstalled, Text::DriverStateNone, Text::DriverStateUnavailable, Text::DriverStateOther, Text::DriverStateLeftover, Text::DriverStateProblem, Text::DriverInstall, Text::DriverReplace, Text::DriverRemove, Text::DriverCheckFiles, Text::DriverCheckRegistered, Text::DriverCheckList, Text::DriverCheckActive, Text::DriverFilesOk, Text::DriverFilesOther, Text::DriverFilesMissing32, Text::DriverFilesMissing, Text::DriverRegisteredAs, Text::DriverNotRegistered, Text::DriverInList, Text::DriverNotInList, Text::DriverActive, Text::DriverNotActive, Text::DriverFixFiles, Text::DriverFixRegister, Text::DriverFixList, Text::DriverInstalled, Text::DriverRemoved, Text::DriverFailed, Text::DriverUnknown, Text::OnbTitle, Text::OnbStep, Text::OnbWelcome, Text::OnbWelcomeText, Text::OnbNeo, Text::OnbBone, Text::OnbNeoQwertz, Text::OnbNoted, Text::OnbMoreLayouts, Text::OnbHow, Text::OnbWithDriver, Text::OnbWithDriverText, Text::OnbWithDriverNote, Text::OnbOnlyKeykind, Text::OnbOnlyKeykindText, Text::OnbOnlyKeykindNote, Text::OnbSetup, Text::OnbSetupText, Text::OnbSaved, Text::OnbDriverRunning, Text::OnbDriverDone, Text::OnbApplied, Text::OnbRetry, Text::OnbWithoutDriver, Text::OnbTry, Text::OnbTryText, Text::OnbTryField, Text::OnbSignOutNote, Text::OnbSignOutLater, Text::OnbSignOutNow, Text::OnbNext, Text::OnbBack, Text::OnbDone, Text::UpdateAvailable, Text::UpdateReady, Text::UpdateSeeNews, Text::UpdateAtNextStart, Text::UpdateFailed, Text::NavUpdates, Text::SettingsUpdateCheck, Text::SettingsUpdateCheckNote, Text::SettingsCheckNever, Text::SettingsCheckDaily, Text::SettingsCheckWeekly, Text::SettingsCheckMonthly, Text::SettingsUpdateAction, Text::SettingsUpdateActionNote, Text::SettingsSetByAdministrator, Text::SettingsActionNotify, Text::SettingsActionDownload, Text::SettingsActionNextStart, Text::SettingsActionNow, Text::SettingsCheckNow, Text::SettingsChecking, Text::UpdateLatest, Text::UpdateNoRelease, Text::UpdateDevelopment, Text::UpdateLastCheck, Text::UpdateNeverChecked, Text::UpdateInstallNow, Text::FlyoutUpdate, Text::SettingsReload, Text::SettingsOskOpacity, Text::SettingsOskOpacityNote, Text::OskClickThrough, Text::OskClickThroughHint, Text::DriverFilesOlder, Text::DriverUpdateFiles, Text::SettingsKeyRecord, Text::SettingsKeyRecordNote, Text::SettingsKeyRecordSave, Text::SettingsGpuRender, Text::SettingsGpuRenderNote, Text::OwnLayoutsBroken, Text::OwnLayoutsOpenFile, Text::UpdateClickToInstall, Text::UpdateLater, Text::UpdateWhatsNew, Text::DriverNotShipped];
}

/// The message ID in the Fluent files and the names of its variables, in the order `text` takes their values
pub fn message(id: Text) -> (&'static str, &'static [&'static str]) {
    match id {
        Text::MenuOsk => ("menu-osk", &[]),
        Text::MenuDevelopmentVersion => ("menu-development-version", &[]),
        Text::TrayPaused => ("tray-paused", &[]),
        Text::TrayResumeHint => ("tray-resume-hint", &["hotkey"]),
        Text::TrayBypassed => ("tray-bypassed", &[]),
        Text::TrayBlacklisted => ("tray-blacklisted", &[]),
        Text::TrayNoNeoLayout => ("tray-no-neo-layout", &[]),
        Text::TrayStandalone => ("tray-standalone", &[]),
        Text::TrayExtension => ("tray-extension", &["driver"]),
        Text::TrayMod4Lock => ("tray-mod4-lock", &[]),
        Text::TrayOneHanded => ("tray-one-handed", &[]),
        Text::TrayLogging => ("tray-logging", &[]),
        Text::OskLayer => ("osk-layer", &["layer"]),
        Text::OskMod4Lock => ("osk-mod4-lock", &[]),
        Text::OskClose => ("osk-close", &[]),
        Text::FingerPinky => ("finger-pinky", &[]),
        Text::FingerRing => ("finger-ring", &[]),
        Text::FingerMiddle => ("finger-middle", &[]),
        Text::FingerIndex => ("finger-index", &[]),
        Text::SpokenPinky => ("spoken-pinky", &[]),
        Text::SpokenRing => ("spoken-ring", &[]),
        Text::SpokenMiddle => ("spoken-middle", &[]),
        Text::SpokenIndex => ("spoken-index", &[]),
        Text::SpokenThumb => ("spoken-thumb", &[]),
        Text::SpokenLeft => ("spoken-left", &["finger"]),
        Text::SpokenRight => ("spoken-right", &["finger"]),
        Text::SpokenHeld => ("spoken-held", &[]),
        Text::KeyShift => ("key-shift", &[]),
        Text::KeyBackspace => ("key-backspace", &[]),
        Text::KeyEnter => ("key-enter", &[]),
        Text::KeySpace => ("key-space", &[]),
        Text::KeyTab => ("key-tab", &[]),
        Text::LogConsentTitle => ("log-consent-title", &[]),
        Text::LogConsent => ("log-consent", &["folder", "days"]),
        Text::WarningSecurity => ("warning-security", &[]),
        Text::WarningUnprotectedInstallation => ("warning-unprotected-installation", &["path"]),
        Text::ErrorInvalidHotkeyModifier => ("error-invalid-hotkey-modifier", &["modifier"]),
        Text::ErrorInvalidHotkeyKey => ("error-invalid-hotkey-key", &["key"]),
        Text::ErrorBlacklistMustContainWindowTitle => ("error-blacklist-must-contain-window-title", &[]),
        Text::ErrorInvalidBlacklistPattern => ("error-invalid-blacklist-pattern", &["pattern", "error"]),
        Text::ErrorInvalidSetting => ("error-invalid-setting", &["setting"]),
        Text::ErrorOccurredWhileStarting => ("error-occurred-while-starting", &["error"]),
        Text::ErrorWhileInitializing => ("error-while-initializing", &[]),
        Text::ReneoStillRunning => ("reneo-still-running", &[]),
        Text::ErrorPathDoesNotExist => ("error-path-does-not-exist", &["path"]),
        Text::ErrorWhileParsing => ("error-while-parsing", &["file", "error"]),
        Text::SettingsTitle => ("settings-title", &[]),
        Text::NavGeneral => ("nav-general", &[]),
        Text::NavLayouts => ("nav-layouts", &[]),
        Text::NavOsk => ("nav-osk", &[]),
        Text::NavHotkeys => ("nav-hotkeys", &[]),
        Text::NavBlacklist => ("nav-blacklist", &[]),
        Text::NavOneHanded => ("nav-one-handed", &[]),
        Text::NavSecurity => ("nav-security", &[]),
        Text::NavAbout => ("nav-about", &[]),
        Text::SettingsLoadFailed => ("settings-load-failed", &[]),
        Text::SettingsRefused => ("settings-refused", &[]),
        Text::SettingsApplied => ("settings-applied", &["path"]),
        Text::SettingsSavedNotRunning => ("settings-saved-not-running", &["path"]),
        Text::SettingsMode => ("settings-mode", &[]),
        Text::SettingsModeStandalone => ("settings-mode-standalone", &[]),
        Text::SettingsModeExtension => ("settings-mode-extension", &[]),
        Text::SettingsLayout => ("settings-layout", &[]),
        Text::SettingsLayoutNote => ("settings-layout-note", &[]),
        Text::SettingsLanguage => ("settings-language", &[]),
        Text::SettingsLanguageNote => ("settings-language-note", &[]),
        Text::SettingsMod4Lock => ("settings-mod4-lock", &[]),
        Text::SettingsMod4LockNote => ("settings-mod4-lock-note", &[]),
        Text::SettingsStartAtSignIn => ("settings-start-at-sign-in", &[]),
        Text::SettingsStartAtSignInNote => ("settings-start-at-sign-in-note", &[]),
        Text::SettingsAutoNumlock => ("settings-auto-numlock", &[]),
        Text::SettingsAutoNumlockNote => ("settings-auto-numlock-note", &[]),
        Text::SettingsFilterNeo => ("settings-filter-neo", &[]),
        Text::SettingsFilterNeoNote => ("settings-filter-neo-note", &[]),
        Text::SettingsLayoutsIntro => ("settings-layouts-intro", &[]),
        Text::SettingsLayoutDriver => ("settings-layout-driver", &["driver"]),
        Text::SettingsLayoutNoDriver => ("settings-layout-no-driver", &[]),
        Text::SettingsAppearance => ("settings-appearance", &[]),
        Text::SettingsAppearanceSystem => ("settings-appearance-system", &[]),
        Text::SettingsAppearanceLight => ("settings-appearance-light", &[]),
        Text::SettingsAppearanceDark => ("settings-appearance-dark", &[]),
        Text::SettingsFingerZones => ("settings-finger-zones", &[]),
        Text::SettingsFingerZonesNote => ("settings-finger-zones-note", &[]),
        Text::SettingsHomeMark => ("settings-home-mark", &[]),
        Text::SettingsHomeMarkNote => ("settings-home-mark-note", &[]),
        Text::SettingsHomeMarkNub => ("settings-home-mark-nub", &[]),
        Text::SettingsHomeMarkBar => ("settings-home-mark-bar", &[]),
        Text::SettingsHomeMarkRing => ("settings-home-mark-ring", &[]),
        Text::SettingsHomeMarkUnderline => ("settings-home-mark-underline", &[]),
        Text::SettingsNumpad => ("settings-numpad", &[]),
        Text::SettingsNumberRow => ("settings-number-row", &[]),
        Text::SettingsKeyboardShape => ("settings-keyboard-shape", &[]),
        Text::SettingsShapeIso => ("settings-shape-iso", &[]),
        Text::SettingsShapeAnsi => ("settings-shape-ansi", &[]),
        Text::SettingsModifierNames => ("settings-modifier-names", &[]),
        Text::SettingsModifierNamesStandard => ("settings-modifier-names-standard", &[]),
        Text::SettingsModifierNamesThree => ("settings-modifier-names-three", &[]),
        Text::SettingsHotkeysIntro => ("settings-hotkeys-intro", &[]),
        Text::SettingsHotkeyActivation => ("settings-hotkey-activation", &[]),
        Text::SettingsHotkeyOsk => ("settings-hotkey-osk", &[]),
        Text::SettingsHotkeyOneHanded => ("settings-hotkey-one-handed", &[]),
        Text::SettingsBlacklistIntro => ("settings-blacklist-intro", &[]),
        Text::SettingsBlacklistPlaceholder => ("settings-blacklist-placeholder", &[]),
        Text::SettingsBlacklistAdd => ("settings-blacklist-add", &[]),
        Text::SettingsBlacklistRemove => ("settings-blacklist-remove", &[]),
        Text::SettingsBlacklistEmpty => ("settings-blacklist-empty", &[]),
        Text::SettingsOneHandedIntro => ("settings-one-handed-intro", &[]),
        Text::SettingsWarnUnprotected => ("settings-warn-unprotected", &[]),
        Text::SettingsWarnUnprotectedNote => ("settings-warn-unprotected-note", &[]),
        Text::SettingsLogRetention => ("settings-log-retention", &[]),
        Text::SettingsLogRetentionNote => ("settings-log-retention-note", &[]),
        Text::SettingsOpenConfig => ("settings-open-config", &[]),
        Text::SettingsOpenLogFolder => ("settings-open-log-folder", &[]),
        Text::SettingsVersion => ("settings-version", &["version"]),
        Text::SettingsLicense => ("settings-license", &[]),
        Text::SettingsSource => ("settings-source", &[]),
        Text::SettingsNeoWebsite => ("settings-neo-website", &[]),
        Text::SettingsRuntimeMissing => ("settings-runtime-missing", &["error"]),
        Text::FlyoutLayout => ("flyout-layout", &[]),
        Text::FlyoutOsk => ("flyout-osk", &[]),
        Text::FlyoutOneHanded => ("flyout-one-handed", &[]),
        Text::FlyoutBack => ("flyout-back", &[]),
        Text::FlyoutSettings => ("flyout-settings", &[]),
        Text::FlyoutQuit => ("flyout-quit", &[]),
        Text::FlyoutMod4LockOff => ("flyout-mod4-lock-off", &[]),
        Text::FlyoutOn => ("flyout-on", &[]),
        Text::FlyoutOff => ("flyout-off", &[]),
        Text::FlyoutSelected => ("flyout-selected", &[]),
        Text::FlyoutSwitchOn => ("flyout-switch-on", &[]),
        Text::FlyoutSwitchOff => ("flyout-switch-off", &[]),
        Text::FlyoutToggleHint => ("flyout-toggle-hint", &["hotkey"]),
        Text::FlyoutNextLayout => ("flyout-next-layout", &[]),
        Text::FlyoutChooseLayout => ("flyout-choose-layout", &[]),
        Text::FlyoutMod4LockOn => ("flyout-mod4-lock-on", &[]),
        Text::FlyoutGroupNeo => ("flyout-group-neo", &[]),
        Text::FlyoutGroupOther => ("flyout-group-other", &[]),
        Text::FlyoutGroupOwn => ("flyout-group-own", &[]),
        Text::FlyoutSearch => ("flyout-search", &[]),
        Text::FlyoutNoMatch => ("flyout-no-match", &[]),
        Text::FlyoutExpanded => ("flyout-expanded", &[]),
        Text::FlyoutCollapsed => ("flyout-collapsed", &[]),
        Text::SettingsOrtholinear => ("settings-ortholinear", &[]),
        Text::SettingsOrtholinearNote => ("settings-ortholinear-note", &[]),
        Text::OskSmaller => ("osk-smaller", &[]),
        Text::OskLarger => ("osk-larger", &[]),
        Text::OskInteractive => ("osk-interactive", &[]),
        Text::SettingsHotkeyOskEvade => ("settings-hotkey-osk-evade", &[]),
        Text::OskEvade => ("osk-evade", &[]),
        Text::DriverIntro => ("driver-intro", &[]),
        Text::DriverCurrent => ("driver-current", &[]),
        Text::LayoutOwn => ("layout-own", &[]),
        Text::DriverFile => ("driver-file", &["file"]),
        Text::DriverNoneAvailable => ("driver-none-available", &[]),
        Text::DriverStateActive => ("driver-state-active", &[]),
        Text::DriverStateInstalled => ("driver-state-installed", &[]),
        Text::DriverStateNone => ("driver-state-none", &[]),
        Text::DriverStateUnavailable => ("driver-state-unavailable", &[]),
        Text::DriverStateOther => ("driver-state-other", &[]),
        Text::DriverStateLeftover => ("driver-state-leftover", &[]),
        Text::DriverStateProblem => ("driver-state-problem", &[]),
        Text::DriverInstall => ("driver-install", &[]),
        Text::DriverReplace => ("driver-replace", &[]),
        Text::DriverRemove => ("driver-remove", &[]),
        Text::DriverCheckFiles => ("driver-check-files", &[]),
        Text::DriverCheckRegistered => ("driver-check-registered", &[]),
        Text::DriverCheckList => ("driver-check-list", &[]),
        Text::DriverCheckActive => ("driver-check-active", &[]),
        Text::DriverFilesOk => ("driver-files-ok", &[]),
        Text::DriverFilesOther => ("driver-files-other", &[]),
        Text::DriverFilesMissing32 => ("driver-files-missing32", &[]),
        Text::DriverFilesMissing => ("driver-files-missing", &[]),
        Text::DriverRegisteredAs => ("driver-registered-as", &["name"]),
        Text::DriverNotRegistered => ("driver-not-registered", &[]),
        Text::DriverInList => ("driver-in-list", &[]),
        Text::DriverNotInList => ("driver-not-in-list", &[]),
        Text::DriverActive => ("driver-active", &[]),
        Text::DriverNotActive => ("driver-not-active", &[]),
        Text::DriverFixFiles => ("driver-fix-files", &[]),
        Text::DriverFixRegister => ("driver-fix-register", &[]),
        Text::DriverFixList => ("driver-fix-list", &[]),
        Text::DriverInstalled => ("driver-installed", &[]),
        Text::DriverRemoved => ("driver-removed", &[]),
        Text::DriverFailed => ("driver-failed", &[]),
        Text::DriverUnknown => ("driver-unknown", &[]),
        Text::DriverNotShipped => ("driver-not-shipped", &[]),
        Text::OnbTitle => ("onb-title", &[]),
        Text::OnbStep => ("onb-step", &["step", "count"]),
        Text::OnbWelcome => ("onb-welcome", &[]),
        Text::OnbWelcomeText => ("onb-welcome-text", &[]),
        Text::OnbNeo => ("onb-neo", &[]),
        Text::OnbBone => ("onb-bone", &[]),
        Text::OnbNeoQwertz => ("onb-neoqwertz", &[]),
        Text::OnbNoted => ("onb-noted", &[]),
        Text::OnbMoreLayouts => ("onb-more-layouts", &[]),
        Text::OnbHow => ("onb-how", &[]),
        Text::OnbWithDriver => ("onb-with-driver", &[]),
        Text::OnbWithDriverText => ("onb-with-driver-text", &[]),
        Text::OnbWithDriverNote => ("onb-with-driver-note", &[]),
        Text::OnbOnlyKeykind => ("onb-only-keykind", &[]),
        Text::OnbOnlyKeykindText => ("onb-only-keykind-text", &[]),
        Text::OnbOnlyKeykindNote => ("onb-only-keykind-note", &[]),
        Text::OnbSetup => ("onb-setup", &[]),
        Text::OnbSetupText => ("onb-setup-text", &[]),
        Text::OnbSaved => ("onb-saved", &[]),
        Text::OnbDriverRunning => ("onb-driver-running", &[]),
        Text::OnbDriverDone => ("onb-driver-done", &[]),
        Text::OnbApplied => ("onb-applied", &[]),
        Text::OnbRetry => ("onb-retry", &[]),
        Text::OnbWithoutDriver => ("onb-without-driver", &[]),
        Text::OnbTry => ("onb-try", &[]),
        Text::OnbTryText => ("onb-try-text", &[]),
        Text::OnbTryField => ("onb-try-field", &[]),
        Text::OnbSignOutNote => ("onb-sign-out-note", &[]),
        Text::OnbSignOutLater => ("onb-sign-out-later", &[]),
        Text::OnbSignOutNow => ("onb-sign-out-now", &[]),
        Text::OnbNext => ("onb-next", &[]),
        Text::OnbBack => ("onb-back", &[]),
        Text::OnbDone => ("onb-done", &[]),
        Text::UpdateAvailable => ("update-available", &["version"]),
        Text::UpdateReady => ("update-ready", &[]),
        Text::UpdateSeeNews => ("update-see-news", &[]),
        Text::UpdateAtNextStart => ("update-at-next-start", &[]),
        Text::UpdateFailed => ("update-failed", &["error"]),
        Text::NavUpdates => ("nav-updates", &[]),
        Text::SettingsUpdateCheck => ("settings-update-check", &[]),
        Text::SettingsUpdateCheckNote => ("settings-update-check-note", &[]),
        Text::SettingsCheckNever => ("settings-check-never", &[]),
        Text::SettingsCheckDaily => ("settings-check-daily", &[]),
        Text::SettingsCheckWeekly => ("settings-check-weekly", &[]),
        Text::SettingsCheckMonthly => ("settings-check-monthly", &[]),
        Text::SettingsUpdateAction => ("settings-update-action", &[]),
        Text::SettingsUpdateActionNote => ("settings-update-action-note", &[]),
        Text::SettingsSetByAdministrator => ("settings-set-by-administrator", &[]),
        Text::SettingsActionNotify => ("settings-action-notify", &[]),
        Text::SettingsActionDownload => ("settings-action-download", &[]),
        Text::SettingsActionNextStart => ("settings-action-next-start", &[]),
        Text::SettingsActionNow => ("settings-action-now", &[]),
        Text::SettingsCheckNow => ("settings-check-now", &[]),
        Text::SettingsChecking => ("settings-checking", &[]),
        Text::UpdateLatest => ("update-latest", &["version"]),
        Text::UpdateNoRelease => ("update-no-release", &[]),
        Text::UpdateDevelopment => ("update-development", &[]),
        Text::UpdateLastCheck => ("update-last-check", &["hours"]),
        Text::UpdateNeverChecked => ("update-never-checked", &[]),
        Text::UpdateInstallNow => ("update-install-now", &[]),
        Text::FlyoutUpdate => ("flyout-update", &["version"]),
        Text::SettingsReload => ("settings-reload", &[]),
        Text::SettingsOskOpacity => ("settings-osk-opacity", &[]),
        Text::SettingsOskOpacityNote => ("settings-osk-opacity-note", &[]),
        Text::OskClickThrough => ("osk-click-through", &[]),
        Text::OskClickThroughHint => ("osk-click-through-hint", &[]),
        Text::DriverFilesOlder => ("driver-files-older", &[]),
        Text::DriverUpdateFiles => ("driver-update-files", &[]),
        Text::SettingsKeyRecord => ("settings-key-record", &[]),
        Text::SettingsKeyRecordNote => ("settings-key-record-note", &[]),
        Text::SettingsKeyRecordSave => ("settings-key-record-save", &[]),
        Text::SettingsGpuRender => ("settings-gpu-render", &[]),
        Text::SettingsGpuRenderNote => ("settings-gpu-render-note", &[]),
        Text::OwnLayoutsBroken => ("own-layouts-broken", &["error"]),
        Text::OwnLayoutsOpenFile => ("own-layouts-open-file", &[]),
        Text::UpdateClickToInstall => ("update-click-to-install", &[]),
        Text::UpdateLater => ("update-later", &[]),
        Text::UpdateWhatsNew => ("update-whats-new", &[]),
    }
}

const GERMAN: &str = include_str!("../../../locales/de.ftl");
const ENGLISH: &str = include_str!("../../../locales/en.ftl");

struct Bundles {
    german: FluentBundle<FluentResource>,
    english: FluentBundle<FluentResource>,
}

fn bundles() -> &'static Bundles {
    static BUNDLES: OnceLock<Bundles> = OnceLock::new();
    BUNDLES.get_or_init(|| Bundles { german: bundle("de", GERMAN), english: bundle("en", ENGLISH) })
}

fn bundle(locale: &str, source: &str) -> FluentBundle<FluentResource> {
    // A syntax error only drops the broken message, the others stay usable (the tests catch both)
    let resource = FluentResource::try_new(source.to_string()).unwrap_or_else(|(resource, _)| resource);
    let language: LanguageIdentifier = locale.parse().unwrap_or_default();
    let mut bundle = FluentBundle::new_concurrent(vec![language]);
    // No invisible direction marks around placeholders: the texts end up in menus, tooltips and dialogs
    bundle.set_use_isolating(false);
    let _ = bundle.add_resource(resource);
    bundle
}

/// The text in the language, with the values filled in. Whole numbers are passed as numbers, so plural rules apply.
pub fn text(language: Language, id: Text, args: &[&dyn Display]) -> String {
    let (key, names) = message(id);
    let mut values = FluentArgs::new();
    for (name, value) in names.iter().zip(args) {
        let value = value.to_string();
        match value.parse::<i64>() {
            Ok(number) => values.set(*name, number),
            Err(_) => values.set(*name, value),
        }
    }
    let bundles = bundles();
    let order = match language {
        Language::German => [&bundles.german, &bundles.english],
        Language::English => [&bundles.english, &bundles.english],
    };
    for bundle in order {
        if let Some(pattern) = bundle.get_message(key).and_then(|message| message.value()) {
            let mut errors = Vec::new();
            return bundle.format_pattern(pattern, Some(&values), &mut errors).into_owned();
        }
    }
    key.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LANGUAGES: [Language; 2] = [Language::English, Language::German];

    #[test]
    fn fills_in_arguments() {
        for language in LANGUAGES {
            let consent = text(language, Text::LogConsent, &[&r"C:\logs", &7]);
            assert!(consent.contains(r"C:\logs") && consent.contains('7') && !consent.contains('{'), "{consent}");
        }
        assert_eq!(text(Language::English, Text::FlyoutUpdate, &[&"1.0.1"]), "Keykind 1.0.1 is ready");
        assert_eq!(text(Language::German, Text::TrayResumeHint, &[&"Shift+Pause"]), "Shift+Pause zum Fortsetzen");
        assert_eq!(Language::parse("German"), Some(Language::German));
        assert_eq!(Language::parse("klingon"), None);
    }

    #[test]
    fn every_message_exists_and_formats() {
        for language in LANGUAGES {
            let bundle = match language {
                Language::German => &bundles().german,
                Language::English => &bundles().english,
            };
            for id in Text::ALL {
                let (key, names) = message(id);
                let pattern = bundle.get_message(key).and_then(|m| m.value()).unwrap_or_else(|| panic!("{language:?}: {key} missing"));
                let mut values = FluentArgs::new();
                for name in names {
                    values.set(*name, "x");
                }
                let mut errors = Vec::new();
                let formatted = bundle.format_pattern(pattern, Some(&values), &mut errors);
                assert!(errors.is_empty(), "{language:?} {key}: {errors:?}");
                assert!(!formatted.contains('{'), "{language:?} {key}: {formatted}");
            }
        }
    }

    #[test]
    fn files_parse_and_have_no_unknown_messages() {
        let known: Vec<&str> = Text::ALL.iter().map(|id| message(*id).0).collect();
        for (name, source) in [("de.ftl", GERMAN), ("en.ftl", ENGLISH)] {
            let resource = FluentResource::try_new(source.to_string()).unwrap_or_else(|(_, errors)| panic!("{name}: {errors:?}"));
            for entry in resource.entries() {
                if let fluent_syntax::ast::Entry::Message(message) = entry {
                    assert!(known.contains(&message.id.name), "{name}: unused message {}", message.id.name);
                }
            }
        }
    }

    #[test]
    fn plurals_and_paragraphs() {
        assert!(text(Language::German, Text::LogConsent, &[&r"C:\logs", &1]).contains("nach einem Tag gelöscht"));
        assert!(text(Language::German, Text::LogConsent, &[&r"C:\logs", &7]).contains("nach 7 Tagen gelöscht"));
        assert!(text(Language::English, Text::LogConsent, &[&r"C:\logs", &1]).contains("after one day"));
        // Blank lines separate paragraphs, the file's indentation is gone
        assert!(text(Language::English, Text::LogConsent, &[&r"C:\logs", &7]).contains("logs\n\nThe log"));
        assert_eq!(text(Language::English, Text::OskLayer, &[&3]), "Layer 3");
        assert_eq!(text(Language::German, Text::SpokenLeft, &[&"Zeigefinger"]), "Zeigefinger links");
    }
}
