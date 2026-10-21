//! What the on-screen keyboard shows: key shapes, colours and labels for a layout, layer and appearance.
//!
//! Pure data, drawn by a platform renderer (Direct2D on Windows). Geometry and labels follow the D version's
//! `drawOsk` (source/osk.d); the look is the approved Fluent design with generated OKLCH finger zones. All colours are defined in OKLCH
//! and blended in OKLab. Positions are
//! in key units: a normal key is 1×1, the keyboard is 15 (or 20 with numpad) units wide.

use std::collections::HashMap;

use crate::keys::{ModKind, Scancode};
use crate::layout::Layout;
use crate::localization::Language;

// ─── Settings ──────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Appearance {
    Light,
    Dark,
}

/// How the home keys with the tactile bump (e and n in Neo) stand out from their finger zone
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HomeMark {
    /// A bar along the bottom edge
    Bar,
    /// A short bar like the bump on the physical key
    #[default]
    Nub,
    /// A ring in a stronger tone of the zone's colour
    Ring,
    /// The label underlined
    Underline,
}

impl HomeMark {
    pub fn parse(name: &str) -> Option<HomeMark> {
        match name.to_ascii_lowercase().as_str() {
            "bar" => Some(HomeMark::Bar),
            "nub" => Some(HomeMark::Nub),
            "ring" => Some(HomeMark::Ring),
            "underline" => Some(HomeMark::Underline),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct OskOptions {
    pub numpad: bool,
    pub number_row: bool,
    /// ISO (big return key, extra key left of Y) or ANSI
    pub iso: bool,
    /// Keys in straight columns, like on ortholinear keyboards, instead of the usual row stagger
    pub ortholinear: bool,
    /// "Sym"/"Cur" instead of "M3"/"M4" (for the 3l layout)
    pub three_modifier_names: bool,
    pub finger_zones: bool,
    pub home_mark: HomeMark,
    /// Generated finger zone palette: hue of the pinky zone, hue step per finger, chroma
    pub zone_hue: f32,
    pub zone_hue_step: f32,
    pub zone_chroma: f32,
}

impl Default for OskOptions {
    fn default() -> Self {
        OskOptions {
            numpad: false,
            number_row: true,
            iso: true,
            ortholinear: false,
            three_modifier_names: false,
            finger_zones: true,
            home_mark: HomeMark::Nub,
            zone_hue: 20.0,
            zone_hue_step: 62.0,
            zone_chroma: 0.12,
        }
    }
}

// ─── Colours ───────────────────────────────────────────────────────────────────

/// sRGB colour, components 0 to 1, not premultiplied
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    /// From sRGB bytes. Keykind defines its colours with [`Rgba::oklch`]; this is for known sRGB values (tests, contrast
    /// references).
    pub const fn rgb(r: u8, g: u8, b: u8) -> Rgba {
        Rgba { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: 1.0 }
    }

    pub const fn with_alpha(self, a: f32) -> Rgba {
        Rgba { a, ..self }
    }

    /// From OKLCH (lightness 0 to 1, chroma, hue in degrees), clipped to the sRGB gamut
    pub fn oklch(lightness: f32, chroma: f32, hue: f32) -> Rgba {
        let (a, b) = (chroma * hue.to_radians().cos(), chroma * hue.to_radians().sin());
        let l = (lightness + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
        let m = (lightness - 0.105_561_35 * a - 0.063_854_17 * b).powi(3);
        let s = (lightness - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
        let encode = |linear: f32| {
            let c = linear.clamp(0.0, 1.0);
            if c <= 0.003_130_8 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
        };
        Rgba {
            r: encode(4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s),
            g: encode(-1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s),
            b: encode(-0.004_196_086 * l - 0.703_418_6 * m + 1.707_614_7 * s),
            a: 1.0,
        }
    }

    /// The colour as it appears over an opaque `ground`
    pub fn opaque(self, ground: Rgba) -> Rgba {
        let over = |c: f32, g: f32| c * self.a + g * (1.0 - self.a);
        Rgba { r: over(self.r, ground.r), g: over(self.g, ground.g), b: over(self.b, ground.b), a: 1.0 }
    }

    /// To OKLab: lightness and the two colour axes
    pub fn oklab(self) -> (f32, f32, f32) {
        let linear = |c: f32| if c <= 0.040_45 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
        let (r, g, b) = (linear(self.r), linear(self.g), linear(self.b));
        let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
        let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
        let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
        (
            0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
            1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
            0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
        )
    }

    /// Blends towards `other` by `t` (0 to 1) in OKLab, so the steps look even and hues don't turn grey halfway
    pub fn mix(self, other: Rgba, t: f32) -> Rgba {
        let ((l1, a1, b1), (l2, a2, b2)) = (self.oklab(), other.oklab());
        let lerp = |x: f32, y: f32| x + (y - x) * t;
        let (l, a, b) = (lerp(l1, l2), lerp(a1, a2), lerp(b1, b2));
        let mixed = Rgba::oklch(l, a.hypot(b), b.atan2(a).to_degrees());
        Rgba { a: lerp(self.a, other.a), ..mixed }
    }

    /// WCAG relative luminance, for contrast checks
    pub fn luminance(self) -> f32 {
        let linear = |c: f32| if c <= 0.040_45 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
        0.2126 * linear(self.r) + 0.7152 * linear(self.g) + 0.0722 * linear(self.b)
    }
}

/// WCAG contrast ratio of two opaque colours
pub fn contrast(a: Rgba, b: Rgba) -> f32 {
    let (la, lb) = (a.luminance(), b.luminance());
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Fluent accent used for held modifiers (Keykind teal). The light one is a little darker than the design's #06889c,
/// which gives white labels only 4.2:1.
fn accent(dark: bool) -> Rgba {
    if dark { Rgba::oklch(0.754, 0.1152, 208.77) } else { Rgba::oklch(0.5326, 0.0921, 212.73) }
}

// ─── Pressed keys ──────────────────────────────────────────────────────────────

/// The physical keys held down right now, as a bitset over all scancodes (code and extended bit)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PressedKeys(pub [u64; 8]);

impl PressedKeys {
    fn bit(scan: Scancode) -> (usize, u64) {
        let index = usize::from(scan.code & 0xFF) | (usize::from(scan.extended) << 8);
        (index / 64, 1 << (index % 64))
    }

    pub fn contains(&self, scan: Scancode) -> bool {
        let (word, mask) = Self::bit(scan);
        self.0[word] & mask != 0
    }

    /// Marks the key as down or up; returns whether that changed anything. Scancodes above 0xFF are keys Windows makes
    /// up, not physical ones (AltGr sends a fake LCtrl with 0x21D first), and are ignored: they'd light up left Ctrl.
    pub fn set(&mut self, scan: Scancode, down: bool) -> bool {
        if scan.code > 0xFF {
            return false;
        }
        let (word, mask) = Self::bit(scan);
        let before = self.0[word];
        if down {
            self.0[word] |= mask;
        } else {
            self.0[word] &= !mask;
        }
        self.0[word] != before
    }

    pub fn is_empty(&self) -> bool {
        self.0.iter().all(|word| *word == 0)
    }
}

// ─── Scene ─────────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finger {
    Pinky,
    Ring,
    Middle,
    Index,
    Thumb,
}

impl Finger {
    /// Position in the generated palette, from pinky to index
    fn step(self) -> f32 {
        match self {
            Finger::Pinky => 0.0,
            Finger::Ring => 1.0,
            Finger::Middle => 2.0,
            Finger::Index | Finger::Thumb => 3.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Rect,
    /// The ISO return key, spanning two rows: an upper part 1.5 units wide, a lower part 1.25 units wide
    IsoReturn,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    /// A bar of the given colour along the bottom edge
    Bar(Rgba),
    /// A short bar near the bottom edge
    Nub(Rgba),
    /// An inner ring
    Ring(Rgba),
}

#[derive(Clone, Debug, PartialEq)]
pub struct KeyView {
    pub scan: Scancode,
    /// Outer bounds in key units, before padding
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub shape: Shape,
    pub fill: Rgba,
    pub border: Rgba,
    pub label: String,
    pub label_color: Rgba,
    pub underline: bool,
    pub mark: Option<Mark>,
    /// A modifier of the current layer is held with this key
    pub held: bool,
    /// The key is held down right now
    pub pressed: bool,
    /// For screen readers: the finger, if the key belongs to a finger zone
    pub finger: Option<Finger>,
}

/// A finger name above the number row, in the zone's colour
#[derive(Clone, Debug, PartialEq)]
pub struct Header {
    pub x: f32,
    pub w: f32,
    pub finger: Finger,
    pub text_color: Rgba,
    pub bar: Rgba,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    /// Width and height of the keys area in key units
    pub width: f32,
    pub height: f32,
    pub keys: Vec<KeyView>,
    /// Shown above the keys area when finger zones are on
    pub headers: Vec<Header>,
    /// A thin line between the left and right hand's keys, through the gaps next to the index finger columns: points
    /// in key units, from top to bottom
    pub split: Vec<(f32, f32)>,
    pub text: Rgba,
    pub accent: Rgba,
    pub accent_text: Rgba,
}

/// Gap between keys and corner radius, in key units
pub const PADDING: f32 = 0.05;
pub const CORNER_RADIUS: f32 = 0.16;

/// What to show: `layer` is the engine's OSK layer (Capslock not applied), `capslock` swaps layers 1 and 2 of
/// capslockable keys, like the D version
pub struct SceneInput<'a> {
    pub layout: Option<&'a Layout>,
    pub layer: usize,
    pub capslock: bool,
    pub appearance: Appearance,
    /// The opaque colour behind the keys. It comes from the platform (on Windows, the plain colour Mica falls back to)
    pub ground: Rgba,
    pub language: Language,
    pub pressed: PressedKeys,
    /// One-handed mode while the mirror key is held: each key shows what its mirror image types, and the mirror key
    /// is shown as held
    pub mirror: Option<Mirror<'a>>,
}

#[derive(Clone, Copy)]
pub struct Mirror<'a> {
    pub key: Scancode,
    pub map: &'a HashMap<Scancode, Scancode>,
}

pub fn scene(input: &SceneInput, options: &OskOptions) -> Scene {
    let dark = input.appearance == Appearance::Dark;
    let text = if dark { Rgba::oklch(0.9702, 0.0, 0.0) } else { Rgba::oklch(0.2178, 0.0, 0.0) };
    let (accent, accent_text) = if dark { (accent(true), Rgba::oklch(0.2241, 0.0265, 208.21)) } else { (accent(false), Rgba::oklch(1.0, 0.0, 0.0)) };
    let held_kinds = held_kinds(input);

    let mut keys = Vec::with_capacity(80);
    for &(x, y, w, h, code, extended, shape) in &geometry(options) {
        let scan = Scancode::new(code, extended);
        let Some(mut label) = label(input, options, scan) else { continue };
        let mirror_key = input.mirror.is_some_and(|mirror| mirror.key == scan);
        if let Some(mirrored) = input.mirror.and_then(|mirror| mirror.map.get(&scan)) {
            label = self::label(input, options, *mirrored).unwrap_or_default();
        }
        let finger = finger_on(options, scan);
        let home = matches!(code, 0x21 | 0x24) && !extended;
        let is_modifier = input.layout.is_some_and(|layout| layout.modifiers.contains_key(&scan));
        let held = mirror_key || input.layout.and_then(|layout| layout.modifiers.get(&scan)).is_some_and(|m| held_kinds.contains(&m.kind));
        let pressed = input.pressed.contains(scan);

        let mut key = KeyView {
            scan,
            x,
            y,
            w,
            h,
            shape,
            fill: Rgba::oklch(1.0, 0.0, 0.0).with_alpha(0.92),
            border: Rgba::oklch(0.0, 0.0, 0.0).with_alpha(0.08),
            label,
            label_color: text,
            underline: false,
            mark: None,
            held,
            pressed,
            finger,
        };
        if held {
            key.fill = accent;
            key.border = accent;
            key.label_color = accent_text;
        } else if options.finger_zones && finger.is_some() && !is_modifier {
            let finger = finger.unwrap_or(Finger::Thumb);
            key.fill = zone(options, finger, dark, 0.0);
            key.border = if dark { Rgba::oklch(1.0, 0.0, 0.0).with_alpha(0.08) } else { Rgba::oklch(0.0, 0.0, 0.0).with_alpha(0.10) };
            key.label_color = if dark { Rgba::oklch(0.9761, 0.0, 0.0) } else { Rgba::oklch(0.1913, 0.0, 0.0) };
            if home {
                let mark = if dark { Rgba::oklch(1.0, 0.0, 0.0).with_alpha(0.7) } else { Rgba::oklch(0.0, 0.0, 0.0).with_alpha(0.55) };
                match options.home_mark {
                    HomeMark::Bar => key.mark = Some(Mark::Bar(mark)),
                    HomeMark::Nub => key.mark = Some(Mark::Nub(mark)),
                    HomeMark::Ring => key.mark = Some(Mark::Ring(zone(options, finger, dark, if dark { -0.22 } else { 0.26 }))),
                    HomeMark::Underline => key.underline = true,
                }
            }
        } else {
            let other = is_modifier || finger.is_none();
            key.fill = match (dark, other) {
                (false, false) => Rgba::oklch(1.0, 0.0, 0.0).with_alpha(0.92),
                (false, true) => Rgba::oklch(1.0, 0.0, 0.0).with_alpha(0.55),
                (true, false) => Rgba::oklch(1.0, 0.0, 0.0).with_alpha(0.11),
                (true, true) => Rgba::oklch(1.0, 0.0, 0.0).with_alpha(0.05),
            };
            if dark {
                key.border = Rgba::oklch(1.0, 0.0, 0.0).with_alpha(0.08);
            }
        }
        if pressed && !held {
            // Tinted towards the accent, with an accent border, so it reads as "down" on every finger zone colour
            key.fill = key.fill.opaque(input.ground).mix(accent, if dark { 0.45 } else { 0.35 });
            key.border = accent;
            key.label_color = if contrast(key.fill, text) >= 4.5 { text } else { accent_text };
        }
        keys.push(key);
    }

    let mut headers = Vec::new();
    if options.finger_zones && options.number_row {
        // Staggered: the number row sits a little left of the letters. Ortholinear: one column per finger.
        let columns = if options.ortholinear {
            [
                (Finger::Pinky, 0.0, 2.0),
                (Finger::Ring, 2.0, 3.0),
                (Finger::Middle, 3.0, 4.0),
                (Finger::Index, 4.0, 6.0),
                (Finger::Index, 6.0, 8.0),
                (Finger::Middle, 8.0, 9.0),
                (Finger::Ring, 9.0, 10.0),
                (Finger::Pinky, 10.0, 13.0),
            ]
        } else {
            [
            (Finger::Pinky, 0.0, 3.0),
            (Finger::Ring, 3.0, 4.0),
            (Finger::Middle, 4.0, 5.0),
            (Finger::Index, 5.0, 7.0),
            (Finger::Index, 7.0, 9.0),
            (Finger::Middle, 9.0, 10.0),
            (Finger::Ring, 10.0, 11.0),
            (Finger::Pinky, 11.0, 13.0),
            ]
        };
        for (finger, from, to) in columns {
            let hue = zone_hue(options, finger);
            headers.push(Header {
                x: from,
                w: to - from,
                finger,
                text_color: if dark { Rgba::oklch(0.88, 0.06, hue) } else { Rgba::oklch(0.40, 0.09, hue) },
                bar: zone(options, finger, dark, if dark { -0.08 } else { 0.08 }),
            });
        }
    }

    Scene { width: keys_width(options), height: 5.0, keys, headers, split: split(options), text, accent, accent_text }
}

/// Width of the keys area in key units: 15 staggered, 14 ortholinear, plus 5 for the numpad
pub fn keys_width(options: &OskOptions) -> f32 {
    let main = if options.ortholinear { 14.0 } else { 15.0 };
    if options.numpad { main + 5.0 } else { main }
}

/// Where the left hand's keys end in each row: after 6, T, G and B (the right index finger starts at 7, Z, H, N)
fn split(options: &OskOptions) -> Vec<(f32, f32)> {
    let rows: &[(f32, f32)] = match (options.ortholinear, options.number_row) {
        // Ortholinear: a straight line between the sixth and seventh column
        (true, true) => &[(0.0, 6.0), (1.0, 6.0), (2.0, 6.0), (3.0, 6.0)],
        (true, false) => &[(1.0, 6.0), (2.0, 6.0), (3.0, 6.0)],
        (false, true) => &[(0.0, 7.0), (1.0, 6.5), (2.0, 6.75), (3.0, 7.25)],
        (false, false) => &[(1.0, 6.5), (2.0, 6.75), (3.0, 7.25)],
    };
    let mut points = Vec::with_capacity(rows.len() * 2);
    for &(y, x) in rows {
        points.push((x, y));
        points.push((x, y + 1.0));
    }
    // Stop a little short of the outer edges
    if let Some(first) = points.first_mut() {
        first.1 += 0.15;
    }
    if let Some(last) = points.last_mut() {
        last.1 -= 0.15;
    }
    points
}



/// Modifier kinds held on the layer: those the layer requires
fn held_kinds(input: &SceneInput) -> Vec<ModKind> {
    let Some(layout) = input.layout else { return Vec::new() };
    let Some(requirement) = input.layer.checked_sub(1).and_then(|i| layout.layers.get(i)) else { return Vec::new() };
    requirement.iter().filter(|(_, held)| *held).map(|(kind, _)| *kind).collect()
}

fn zone_hue(options: &OskOptions, finger: Finger) -> f32 {
    (options.zone_hue + finger.step() * options.zone_hue_step) % 360.0
}

/// Finger zone colour: evenly spaced hues, and lightness stepping from pinky to index, so the zones differ in
/// lightness too. `darker` shifts the lightness for marks and header bars.
fn zone(options: &OskOptions, finger: Finger, dark: bool, darker: f32) -> Rgba {
    if finger == Finger::Thumb {
        return if dark { Rgba::oklch(0.40, 0.01, options.zone_hue) } else { Rgba::oklch(0.88, 0.01, options.zone_hue) };
    }
    let step = finger.step();
    let lightness = if dark { 0.36 + step * 0.04 } else { 0.90 - step * 0.05 };
    Rgba::oklch(lightness - darker, options.zone_chroma, zone_hue(options, finger))
}

/// Is the key typed with the left hand? (For finger zone keys, as used for screen readers)
pub fn left_hand(scan: Scancode) -> bool {
    !scan.extended && matches!(scan.code, 0x29 | 0x02..=0x07 | 0x10..=0x14 | 0x1E..=0x22 | 0x56 | 0x2C..=0x30)
}

/// The finger for a key on this keyboard shape. Ortholinear keyboards put the number row straight above the letters,
/// so there its keys belong to the finger of their column.
fn finger_on(options: &OskOptions, scan: Scancode) -> Option<Finger> {
    if options.ortholinear && !scan.extended && (0x02..=0x0D).contains(&scan.code) {
        return Some(match scan.code - 0x01 {
            1 | 10..=12 => Finger::Pinky,
            2 | 9 => Finger::Ring,
            3 | 8 => Finger::Middle,
            _ => Finger::Index,
        });
    }
    finger(scan)
}

fn finger(scan: Scancode) -> Option<Finger> {
    if scan.extended {
        return None;
    }
    Some(match scan.code {
        0x29 | 0x02 | 0x03 | 0x0C | 0x0D | 0x10 | 0x19 | 0x1A | 0x1B | 0x1E | 0x27 | 0x28 | 0x2B | 0x2C | 0x35 | 0x56 => Finger::Pinky,
        0x04 | 0x0B | 0x11 | 0x18 | 0x1F | 0x26 | 0x2D | 0x34 => Finger::Ring,
        0x05 | 0x0A | 0x12 | 0x17 | 0x20 | 0x25 | 0x2E | 0x33 => Finger::Middle,
        0x06..=0x09 | 0x13..=0x16 | 0x21..=0x24 | 0x2F..=0x32 => Finger::Index,
        0x39 => Finger::Thumb,
        _ => return None,
    })
}

/// Label of a key on the layer, `None` for keys the layout doesn't know (they aren't drawn)
fn label(input: &SceneInput, options: &OskOptions, scan: Scancode) -> Option<String> {
    let layout = input.layout?;
    if let Some(entry) = layout.map.get(&scan) {
        let mut layer = input.layer;
        if input.capslock && entry.capslockable {
            layer = match layer {
                1 => 2,
                2 => 1,
                other => other,
            };
        }
        return entry.layers.get(layer.checked_sub(1)?).map(|key| key.label.clone());
    }
    if let Some(modifier) = layout.modifiers.get(&scan) {
        let three = options.three_modifier_names;
        return Some(
            match modifier.kind {
                ModKind::Shift => "⇧",
                ModKind::Ctrl => input.language.ctrl_name(),
                ModKind::Alt => "Alt",
                ModKind::Mod3 if three => "Sym",
                ModKind::Mod3 => "M3",
                ModKind::Mod4 if three => "Cur",
                ModKind::Mod4 => "M4",
                ModKind::Mod5 => "M5",
                ModKind::Mod6 => "M6",
                ModKind::Mod7 => "M7",
                ModKind::Mod8 => "M8",
                ModKind::Mod9 => "M9",
            }
            .to_string(),
        );
    }
    match (scan.code, scan.extended) {
        (0x0E, false) => Some("⌫".to_string()),
        (0x1C, _) => Some("↩".to_string()),
        _ => None,
    }
}

type KeySpec = (f32, f32, f32, f32, u16, bool, Shape);

/// Key positions as in the D version's `drawOsk`, or a 14 column grid for ortholinear keyboards
fn geometry(options: &OskOptions) -> Vec<KeySpec> {
    let r = Shape::Rect;
    let mut keys: Vec<KeySpec> = if options.ortholinear { ortholinear_geometry(options) } else { staggered_geometry(options) };
    if options.numpad {
        // Right of the main block with one unit of space
        let x = keys_width(options) - 4.0;
        let numpad: [KeySpec; 17] = [
            (0.0, 0.0, 1.0, 1.0, 0x45, true, r),
            (1.0, 0.0, 1.0, 1.0, 0x35, true, r),
            (2.0, 0.0, 1.0, 1.0, 0x37, false, r),
            (3.0, 0.0, 1.0, 1.0, 0x4A, false, r),
            (0.0, 1.0, 1.0, 1.0, 0x47, false, r),
            (1.0, 1.0, 1.0, 1.0, 0x48, false, r),
            (2.0, 1.0, 1.0, 1.0, 0x49, false, r),
            (0.0, 2.0, 1.0, 1.0, 0x4B, false, r),
            (1.0, 2.0, 1.0, 1.0, 0x4C, false, r),
            (2.0, 2.0, 1.0, 1.0, 0x4D, false, r),
            (0.0, 3.0, 1.0, 1.0, 0x4F, false, r),
            (1.0, 3.0, 1.0, 1.0, 0x50, false, r),
            (2.0, 3.0, 1.0, 1.0, 0x51, false, r),
            (0.0, 4.0, 2.0, 1.0, 0x52, false, r),
            (2.0, 4.0, 1.0, 1.0, 0x53, false, r),
            (3.0, 1.0, 1.0, 2.0, 0x4E, false, r),
            (3.0, 3.0, 1.0, 2.0, 0x1C, true, r),
        ];
        keys.extend(numpad.into_iter().map(|(dx, y, w, h, code, extended, shape)| (x + dx, y, w, h, code, extended, shape)));
    }
    keys
}

/// 14 columns: an outer column on each side, the letters in between, every finger in a straight column
fn ortholinear_geometry(options: &OskOptions) -> Vec<KeySpec> {
    let r = Shape::Rect;
    let mut keys: Vec<KeySpec> = Vec::with_capacity(70);
    let row = |keys: &mut Vec<KeySpec>, y: f32, first: f32, codes: std::ops::RangeInclusive<u16>| {
        for (i, code) in codes.enumerate() {
            keys.push((first + i as f32, y, 1.0, 1.0, code, false, r));
        }
    };
    if options.number_row {
        keys.push((0.0, 0.0, 1.0, 1.0, 0x29, false, r));
        row(&mut keys, 0.0, 1.0, 0x02..=0x0D);
        keys.push((13.0, 0.0, 1.0, 1.0, 0x0E, false, r));
    }
    keys.push((0.0, 1.0, 1.0, 1.0, 0x0F, false, r));
    row(&mut keys, 1.0, 1.0, 0x10..=0x1B);
    keys.push((0.0, 2.0, 1.0, 1.0, 0x3A, false, r));
    row(&mut keys, 2.0, 1.0, 0x1E..=0x28);
    if options.iso {
        keys.push((12.0, 2.0, 1.0, 1.0, 0x2B, false, r));
        keys.push((13.0, 1.0, 1.0, 2.0, 0x1C, false, r));
    } else {
        keys.push((13.0, 1.0, 1.0, 1.0, 0x2B, false, r));
        keys.push((12.0, 2.0, 2.0, 1.0, 0x1C, false, r));
    }
    keys.push((0.0, 3.0, 1.0, 1.0, 0x2A, false, r));
    row(&mut keys, 3.0, 1.0, 0x2C..=0x35);
    keys.push((11.0, 3.0, 3.0, 1.0, 0x36, true, r));
    // Bottom row: the ISO key left of Y (Neo's left Mod4) moves to the bottom left corner
    if options.iso {
        keys.extend([(0.0, 4.0, 1.0, 1.0, 0x56, false, r), (1.0, 4.0, 1.0, 1.0, 0x1D, false, r), (2.0, 4.0, 1.0, 1.0, 0x5B, true, r)]);
    } else {
        keys.extend([(0.0, 4.0, 1.0, 1.0, 0x1D, false, r), (1.0, 4.0, 2.0, 1.0, 0x5B, true, r)]);
    }
    keys.extend([
        (3.0, 4.0, 1.0, 1.0, 0x38, false, r),
        (4.0, 4.0, 6.0, 1.0, 0x39, false, r),
        (10.0, 4.0, 1.0, 1.0, 0x38, true, r),
        (11.0, 4.0, 1.0, 1.0, 0x5C, true, r),
        (12.0, 4.0, 2.0, 1.0, 0x1D, true, r),
    ]);
    keys
}

fn staggered_geometry(options: &OskOptions) -> Vec<KeySpec> {
    let r = Shape::Rect;
    let mut keys: Vec<KeySpec> = Vec::with_capacity(90);
    if options.number_row {
        keys.push((0.0, 0.0, 1.0, 1.0, 0x29, false, r));
        for (i, code) in (0x02..=0x0D).enumerate() {
            keys.push((1.0 + i as f32, 0.0, 1.0, 1.0, code, false, r));
        }
        keys.push((13.0, 0.0, 2.0, 1.0, 0x0E, false, r));
    }
    keys.push((0.0, 1.0, 1.5, 1.0, 0x0F, false, r));
    for (i, code) in (0x10..=0x1B).enumerate() {
        keys.push((1.5 + i as f32, 1.0, 1.0, 1.0, code, false, r));
    }
    if options.iso {
        keys.push((12.75, 2.0, 1.0, 1.0, 0x2B, false, r));
        keys.push((13.5, 1.0, 1.5, 2.0, 0x1C, false, Shape::IsoReturn));
    } else {
        keys.push((13.5, 1.0, 1.5, 1.0, 0x2B, false, r));
        keys.push((12.75, 2.0, 2.25, 1.0, 0x1C, false, r));
    }
    keys.push((0.0, 2.0, 1.75, 1.0, 0x3A, false, r));
    for (i, code) in (0x1E..=0x28).enumerate() {
        keys.push((1.75 + i as f32, 2.0, 1.0, 1.0, code, false, r));
    }
    if options.iso {
        keys.push((0.0, 3.0, 1.25, 1.0, 0x2A, false, r));
        keys.push((1.25, 3.0, 1.0, 1.0, 0x56, false, r));
    } else {
        keys.push((0.0, 3.0, 2.25, 1.0, 0x2A, false, r));
    }
    for (i, code) in (0x2C..=0x35).enumerate() {
        keys.push((2.25 + i as f32, 3.0, 1.0, 1.0, code, false, r));
    }
    keys.extend([
        (12.25, 3.0, 2.75, 1.0, 0x36, true, r),
        (0.0, 4.0, 1.25, 1.0, 0x1D, false, r),
        (1.25, 4.0, 1.25, 1.0, 0x5B, true, r),
        (2.5, 4.0, 1.25, 1.0, 0x38, false, r),
        (3.75, 4.0, 6.25, 1.0, 0x39, false, r),
        (10.0, 4.0, 1.25, 1.0, 0x38, true, r),
        (11.25, 4.0, 1.25, 1.0, 0x5C, true, r),
        (13.75, 4.0, 1.25, 1.0, 0x1D, true, r),
    ]);
    keys
}
