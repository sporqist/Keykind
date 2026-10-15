//! Rules per keyboard: the "keyboards" section of config.json (reneo-docs keyboards/SPEC.md).
//!
//! ```json
//! "keyboards": {
//!   "unknown": "keykind",
//!   "devices": [
//!     { "name": "Aurora Corne", "match": { "vid": "8D1D", "pid": "343A" }, "rule": { "readAs": "00020409" } },
//!     { "name": "Daimon Scriptor", "match": { "vid": "1D50", "pid": "615E", "product": "Daimon Scriptor" }, "rule": "keykind", "layout": "Bone" }
//!   ]
//! }
//! ```
//!
//! The section is optional; without it every keyboard gets Neo through Keykind, as before.

use serde_json::Value;

/// What Keykind does with a keyboard's keystrokes
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Rule {
    /// "Neo durch Keykind": normal processing
    #[default]
    Keykind,
    /// "Unverändert durchlassen": Keykind leaves the keyboard alone
    Passthrough,
    /// "Lesen als": the keyboard is read with this Windows layout (layout ID like "00020409")
    ReadAs(String),
}

/// ANSI or ISO, for the on-screen keyboard
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shape {
    /// Detected: ISO once the ISO key was pressed, else Windows' key count
    #[default]
    Auto,
    Ansi,
    Iso,
}

/// How a rule recognises its keyboard. Every given field must match; empty fields match anything.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Match {
    pub vid: Option<u16>,
    pub pid: Option<u16>,
    /// Product name the device reports, compared without case
    pub product: Option<String>,
    pub serial: Option<String>,
    /// Exact Windows device path (expert option: changes with the USB port, never matches on another PC)
    pub path: Option<String>,
}

/// What Keykind knows about a connected keyboard
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceInfo {
    pub vid: Option<u16>,
    pub pid: Option<u16>,
    pub product: Option<String>,
    pub serial: Option<String>,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyboardRule {
    pub name: String,
    pub matcher: Match,
    pub rule: Rule,
    /// Keykind layout for this keyboard (by name), `None` for the active one
    pub layout: Option<String>,
    pub shape: Shape,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyboardRules {
    /// For keyboards no rule matches
    pub unknown: Rule,
    pub devices: Vec<KeyboardRule>,
}

impl Match {
    pub fn matches(&self, device: &DeviceInfo) -> bool {
        let same = |a: &Option<String>, b: &Option<String>| a.as_ref().is_none_or(|a| b.as_ref().is_some_and(|b| a.eq_ignore_ascii_case(b)));
        self.vid.is_none_or(|v| device.vid == Some(v))
            && self.pid.is_none_or(|p| device.pid == Some(p))
            && same(&self.product, &device.product)
            && same(&self.serial, &device.serial)
            && self.path.as_ref().is_none_or(|p| p.eq_ignore_ascii_case(&device.path))
            // A rule that names nothing would catch every keyboard
            && *self != Match::default()
    }

    /// More specific rules win: a path beats a serial number beats a product name beats IDs alone
    fn specificity(&self) -> u8 {
        u8::from(self.path.is_some()) * 8 + u8::from(self.serial.is_some()) * 4 + u8::from(self.product.is_some()) * 2 + u8::from(self.vid.is_some() || self.pid.is_some())
    }
}

impl KeyboardRules {
    /// The rule for a device: the most specific matching one, first in the list on a tie
    pub fn find(&self, device: &DeviceInfo) -> Option<&KeyboardRule> {
        self.devices.iter().filter(|r| r.matcher.matches(device)).fold(None, |best: Option<&KeyboardRule>, r| match best {
            Some(b) if b.matcher.specificity() >= r.matcher.specificity() => Some(b),
            _ => Some(r),
        })
    }

    pub fn rule(&self, device: &DeviceInfo) -> &Rule {
        self.find(device).map_or(&self.unknown, |r| &r.rule)
    }
}

/// Parses the section; `path` names the setting in errors ("keyboards/devices/0/rule")
pub fn parse(json: Option<&Value>, invalid: &dyn Fn(&str) -> String) -> Result<KeyboardRules, String> {
    let Some(json) = json else { return Ok(KeyboardRules::default()) };
    let unknown = match json.get("unknown") {
        None => Rule::Keykind,
        Some(value) => rule(value).ok_or_else(|| invalid("keyboards/unknown"))?,
    };
    let mut devices = Vec::new();
    for (i, entry) in json.get("devices").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default().iter().enumerate() {
        let at = |key: &str| format!("keyboards/devices/{i}/{key}");
        let m = entry.get("match").ok_or_else(|| invalid(&at("match")))?;
        let text = |key: &str| m.get(key).and_then(Value::as_str).map(str::to_string);
        let id = |key: &str| -> Result<Option<u16>, String> {
            match m.get(key) {
                None => Ok(None),
                Some(v) => v.as_str().and_then(|s| u16::from_str_radix(s, 16).ok()).map(Some).ok_or_else(|| invalid(&at(&format!("match/{key}")))),
            }
        };
        let matcher = Match { vid: id("vid")?, pid: id("pid")?, product: text("product"), serial: text("serial"), path: text("path") };
        if matcher == Match::default() {
            return Err(invalid(&at("match")));
        }
        let shape = match entry.get("shape").and_then(Value::as_str).map(str::to_ascii_lowercase).as_deref() {
            None | Some("auto") => Shape::Auto,
            Some("ansi") => Shape::Ansi,
            Some("iso") => Shape::Iso,
            Some(_) => return Err(invalid(&at("shape"))),
        };
        devices.push(KeyboardRule {
            name: entry.get("name").and_then(Value::as_str).unwrap_or_default().to_string(),
            matcher,
            rule: match entry.get("rule") {
                None => Rule::Keykind,
                Some(value) => rule(value).ok_or_else(|| invalid(&at("rule")))?,
            },
            layout: entry.get("layout").and_then(Value::as_str).map(str::to_string),
            shape,
        });
    }
    Ok(KeyboardRules { unknown, devices })
}

fn rule(value: &Value) -> Option<Rule> {
    if let Some(name) = value.as_str() {
        return match name.to_ascii_lowercase().as_str() {
            // "reneo": the name until Keykind was renamed from ReNeo, still in older config.json files
            "keykind" | "reneo" => Some(Rule::Keykind),
            "passthrough" => Some(Rule::Passthrough),
            _ => None,
        };
    }
    let klid = value.get("readAs")?.as_str()?;
    (klid.len() == 8 && klid.chars().all(|c| c.is_ascii_hexdigit())).then(|| Rule::ReadAs(klid.to_ascii_uppercase()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rules() -> KeyboardRules {
        let section = json!({
            "unknown": "keykind",
            "devices": [
                { "name": "Corne", "match": { "vid": "8D1D", "pid": "343A" }, "rule": { "readAs": "00020409" } },
                // "reneo": the old name of the "keykind" rule
                { "name": "Scriptor", "match": { "vid": "1D50", "pid": "615E", "product": "Daimon Scriptor" }, "rule": "reneo", "layout": "Bone", "shape": "ansi" },
                { "name": "Work Corne", "match": { "vid": "8D1D", "pid": "343A", "serial": "B2" }, "rule": "passthrough" }
            ]
        });
        parse(Some(&section), &|path| format!("invalid {path}")).unwrap()
    }

    fn device(vid: u16, pid: u16, product: &str, serial: Option<&str>) -> DeviceInfo {
        DeviceInfo { vid: Some(vid), pid: Some(pid), product: Some(product.into()), serial: serial.map(Into::into), path: r"\\?\HID#X".into() }
    }

    #[test]
    fn finds_the_most_specific_rule() {
        let rules = rules();
        assert_eq!(rules.rule(&device(0x8D1D, 0x343A, "Aurora Corne rev1", None)), &Rule::ReadAs("00020409".into()));
        // The second Corne, told apart by its serial number
        assert_eq!(rules.rule(&device(0x8D1D, 0x343A, "Aurora Corne rev1", Some("b2"))), &Rule::Passthrough);
        // Generic ZMK IDs: the product name decides
        let scriptor = rules.find(&device(0x1D50, 0x615E, "daimon scriptor", None)).unwrap();
        assert_eq!((scriptor.layout.as_deref(), scriptor.shape), (Some("Bone"), Shape::Ansi));
        assert!(rules.find(&device(0x1D50, 0x615E, "Some other ZMK board", None)).is_none());
        // The laptop: no IDs, the rule for unknown keyboards
        assert_eq!(rules.rule(&DeviceInfo { path: r"\\?\ACPI#MSFT0001#4".into(), ..DeviceInfo::default() }), &Rule::Keykind);
    }

    #[test]
    fn section_is_optional_and_errors_name_the_setting() {
        let invalid = |path: &str| format!("invalid {path}");
        assert_eq!(parse(None, &invalid).unwrap(), KeyboardRules::default());
        let bad = |section: Value| parse(Some(&section), &invalid).unwrap_err();
        assert_eq!(bad(json!({ "unknown": "maybe" })), "invalid keyboards/unknown");
        assert_eq!(bad(json!({ "devices": [{ "match": {} }] })), "invalid keyboards/devices/0/match");
        assert_eq!(bad(json!({ "devices": [{ "match": { "vid": "XYZ1" } }] })), "invalid keyboards/devices/0/match/vid");
        assert_eq!(bad(json!({ "devices": [{ "match": { "vid": "1" }, "rule": { "readAs": "US" } }] })), "invalid keyboards/devices/0/rule");
        assert_eq!(bad(json!({ "devices": [{ "match": { "vid": "1" }, "shape": "round" }] })), "invalid keyboards/devices/0/shape");
    }
}
