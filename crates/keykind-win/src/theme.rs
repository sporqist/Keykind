//! Windows appearance settings the tray flyout follows: transparency effects and the accent colour, from the
//! documented `Windows.UI.ViewManagement.UISettings`. The flyout reads them again on WM_SETTINGCHANGE and
//! WM_DWMCOLORIZATIONCOLORCHANGED, so no change events are needed here.

use windows::UI::ViewManagement::{UIColorType, UISettings};

thread_local! {
    /// Created once per thread: the flyout asks on every frame while it slides
    static SETTINGS: Option<UISettings> = UISettings::new().ok();
}

/// Are transparency effects on? (Windows setting "Transparency effects".) When they're off, Windows draws Acrylic as
/// a plain grey that is brighter than the taskbar, so the flyout paints its own background instead.
pub fn transparency_enabled() -> bool {
    SETTINGS.with(|settings| settings.as_ref().and_then(|settings| settings.AdvancedEffectsEnabled().ok())).unwrap_or(true)
}

/// The shades of the user's Windows accent colour, from the lightest to the darkest. `None` when they can't be read.
pub fn accent_palette() -> Option<crate::flyout::AccentShades> {
    use keykind_core::osk::Rgba;
    SETTINGS.with(|settings| {
        let settings = settings.as_ref()?;
        let shade = |kind: UIColorType| settings.GetColorValue(kind).ok().map(|c| Rgba::rgb(c.R, c.G, c.B));
        Some(crate::flyout::AccentShades {
            light3: shade(UIColorType::AccentLight3)?,
            light2: shade(UIColorType::AccentLight2)?,
            light1: shade(UIColorType::AccentLight1)?,
            accent: shade(UIColorType::Accent)?,
            dark1: shade(UIColorType::AccentDark1)?,
            dark2: shade(UIColorType::AccentDark2)?,
            dark3: shade(UIColorType::AccentDark3)?,
        })
    })
}
