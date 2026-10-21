//! The first start's steps (approved design "Ersteinrichtung mit Treiber"): choose a layout, choose whether Neo runs
//! with the system's own driver, set it up, try it. The window shows each step with its platform's controls.

use crate::localization::Text;

/// The layout families offered on the first page, with a line about each
pub const FAMILIES: [(&str, Text); 4] = [("Neo", Text::OnbNeo), ("Bone", Text::OnbBone), ("NeoQwertz", Text::OnbNeoQwertz), ("Noted", Text::OnbNoted)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Layout,
    How,
    /// Saves the layout and installs the driver if wanted: the window starts that when going here from `How`
    Setup,
    Try,
}

impl Step {
    pub const COUNT: usize = 4;

    /// 1 to [`Step::COUNT`], for "Schritt 2 von 4"
    pub fn number(self) -> usize {
        match self {
            Step::Layout => 1,
            Step::How => 2,
            Step::Setup => 3,
            Step::Try => 4,
        }
    }

    pub fn next(self) -> Step {
        match self {
            Step::Layout => Step::How,
            Step::How => Step::Setup,
            Step::Setup | Step::Try => Step::Try,
        }
    }

    pub fn back(self) -> Step {
        match self {
            Step::Layout | Step::How => Step::Layout,
            Step::Setup => Step::How,
            Step::Try => Step::Setup,
        }
    }
}
