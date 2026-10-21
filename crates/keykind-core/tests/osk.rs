mod common;

use common::{keysyms, repo_file};
use keykind_core::keys::Scancode;
use keykind_core::layout::{parse_layouts, Layout};
use keykind_core::localization::Language;
use std::collections::HashMap;

use keykind_core::osk::{contrast, scene, Appearance, Finger, HomeMark, Mark, Mirror, OskOptions, PressedKeys, Rgba, Scene, SceneInput, Shape};

fn layout(name: &str) -> Layout {
    let layouts = parse_layouts(&std::fs::read_to_string(repo_file("layouts.json")).unwrap(), &keysyms()).unwrap();
    layouts.into_iter().find(|layout| layout.name == name).unwrap()
}

/// The window's background without transparency (Mica's plain colour on Windows)
fn ground(appearance: Appearance) -> Rgba {
    if appearance == Appearance::Dark { Rgba::rgb(0x20, 0x20, 0x20) } else { Rgba::rgb(0xf3, 0xf3, 0xf3) }
}

fn render(layout: &Layout, layer: usize, capslock: bool, appearance: Appearance, options: &OskOptions) -> Scene {
    let input = SceneInput { layout: Some(layout), layer, capslock, appearance, ground: ground(appearance), language: Language::German, pressed: PressedKeys::default(), mirror: None };
    scene(&input, options)
}

fn key(scene: &Scene, code: u16) -> &keykind_core::osk::KeyView {
    scene.keys.iter().find(|key| key.scan == Scancode::new(code, false)).unwrap()
}

/// A colour with alpha, shown over an opaque background
fn over(color: Rgba, background: Rgba) -> Rgba {
    let mix = |c: f32, b: f32| c * color.a + b * (1.0 - color.a);
    Rgba { r: mix(color.r, background.r), g: mix(color.g, background.g), b: mix(color.b, background.b), a: 1.0 }
}

#[test]
fn oklch_conversion() {
    let red = Rgba::oklch(0.627_955, 0.257_683, 29.233_885);
    assert!((red.r - 1.0).abs() < 0.01 && red.g < 0.01 && red.b < 0.01, "{red:?}");
    let white = Rgba::oklch(1.0, 0.0, 0.0);
    assert!(white.r > 0.999 && white.g > 0.999 && white.b > 0.999, "{white:?}");
    assert_eq!(Rgba::oklch(0.0, 0.0, 0.0), Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 });
    assert!((contrast(Rgba::rgb(0, 0, 0), Rgba::rgb(255, 255, 255)) - 21.0).abs() < 0.01);
}

#[test]
fn neo_labels_layers_and_capslock() {
    let neo = layout("Neo");
    let options = OskOptions::default();
    let layer1 = render(&neo, 1, false, Appearance::Light, &options);
    assert_eq!(key(&layer1, 0x20).label, "a");
    assert_eq!(key(&layer1, 0x21).label, "e");
    assert_eq!(key(&layer1, 0x3A).label, "M3");
    assert_eq!(key(&layer1, 0x0E).label, "⌫");
    assert_eq!(layer1.keys.iter().filter(|k| k.shape == Shape::IsoReturn).count(), 1);
    // The Windows keys aren't part of the layout and aren't drawn
    assert!(!layer1.keys.iter().any(|k| k.scan == Scancode::new(0x5B, true)));
    // The numpad is hidden by default
    assert!(layer1.keys.iter().all(|k| k.x < 15.0));
    assert_eq!(layer1.width, 15.0);

    // Layer 3: Mod3 is held, its keys are highlighted
    let layer3 = render(&neo, 3, false, Appearance::Light, &options);
    assert_eq!(key(&layer3, 0x20).label, "{");
    assert!(key(&layer3, 0x3A).held && key(&layer3, 0x2B).held);
    assert!(!key(&layer3, 0x2A).held);

    // Capslock swaps layers 1 and 2 of letters only
    let caps = render(&neo, 1, true, Appearance::Light, &options);
    assert_eq!(key(&caps, 0x20).label, "A");
    assert_eq!(key(&caps, 0x02).label, "1");

    let with_numpad = render(&neo, 1, false, Appearance::Light, &OskOptions { numpad: true, ..options.clone() });
    assert_eq!(with_numpad.width, 20.0);
    assert!(with_numpad.keys.iter().any(|k| k.scan == Scancode::new(0x1C, true)));

    let three = render(&layout("3l"), 1, false, Appearance::Light, &OskOptions { three_modifier_names: true, ..options });
    assert!(three.keys.iter().any(|k| k.label == "Sym"));
}

#[test]
fn finger_zones_and_home_marks() {
    let neo = layout("Neo");
    let options = OskOptions::default();
    let scene = render(&neo, 1, false, Appearance::Light, &options);
    assert_eq!(key(&scene, 0x1E).finger, Some(Finger::Pinky));
    assert_eq!(key(&scene, 0x39).finger, Some(Finger::Thumb));
    assert_ne!(key(&scene, 0x1E).fill, key(&scene, 0x22).fill);
    // e and n carry the default mark, other keys none
    assert!(matches!(key(&scene, 0x21).mark, Some(Mark::Nub(_))));
    assert!(matches!(key(&scene, 0x24).mark, Some(Mark::Nub(_))));
    assert!(key(&scene, 0x22).mark.is_none());
    assert_eq!(scene.headers.len(), 8);

    let underline = render(&neo, 1, false, Appearance::Light, &OskOptions { home_mark: HomeMark::Underline, ..options.clone() });
    assert!(key(&underline, 0x21).underline && key(&underline, 0x21).mark.is_none());

    let plain = render(&neo, 1, false, Appearance::Light, &OskOptions { finger_zones: false, ..options });
    assert!(plain.headers.is_empty());
    assert_eq!(key(&plain, 0x1E).fill, key(&plain, 0x22).fill);
}

#[test]
fn labels_are_readable() {
    // Every label against its key, shown over the window's fallback background (Mica without transparency)
    let neo = layout("Neo");
    for (appearance, background) in [Appearance::Light, Appearance::Dark].map(|appearance| (appearance, ground(appearance))) {
        for finger_zones in [true, false] {
            for layer in 1..=6 {
                let options = OskOptions { finger_zones, ..OskOptions::default() };
                for key in render(&neo, layer, false, appearance, &options).keys {
                    let ratio = contrast(key.label_color, over(key.fill, background));
                    assert!(ratio >= 4.5, "{appearance:?} zones {finger_zones} layer {layer} key {}: {ratio:.2}", key.scan);
                }
            }
        }
    }
}

#[test]
fn pressed_keys_are_tinted_and_stay_readable() {
    let neo = layout("Neo");
    let mut pressed = PressedKeys::default();
    let u = Scancode::new(0x1E, false);
    assert!(pressed.set(u, true) && !pressed.set(u, true));
    assert!(pressed.contains(u) && !pressed.contains(Scancode::new(0x1E, true)));
    for appearance in [Appearance::Light, Appearance::Dark] {
        for finger_zones in [true, false] {
            let options = OskOptions { finger_zones, ..OskOptions::default() };
            let input = SceneInput { layout: Some(&neo), layer: 1, capslock: false, appearance, ground: ground(appearance), language: Language::German, pressed, mirror: None };
            let scene = scene(&input, &options);
            let key = key(&scene, 0x1E);
            assert!(key.pressed && key.border == scene.accent, "{appearance:?}");
            assert!(contrast(key.fill, key.label_color) >= 4.5, "{appearance:?} zones {finger_zones}: {:.2}", contrast(key.fill, key.label_color));
            assert!(!self::key(&scene, 0x1F).pressed);
        }
    }
    assert!(pressed.set(u, false) && pressed.is_empty());
}

#[test]
fn altgr_fake_ctrl_is_not_a_pressed_key() {
    // AltGr (Mod4 in Neo) arrives as a made-up LCtrl with scancode 0x21D, then right Alt
    let mut pressed = PressedKeys::default();
    assert!(!pressed.set(Scancode::new(0x21D, false), true));
    assert!(pressed.set(Scancode::new(0x38, true), true));
    assert!(!pressed.contains(Scancode::new(0x1D, false)));
    assert!(!pressed.set(Scancode::new(0x21D, false), false));
}

#[test]
fn mirroring_shows_the_mirror_image() {
    let neo = layout("Neo");
    let plain = render(&neo, 1, false, Appearance::Light, &OskOptions::default());
    let map = HashMap::from([(Scancode::new(0x1E, false), Scancode::new(0x25, false))]);
    let space = Scancode::new(0x39, false);
    let input = SceneInput {
        layout: Some(&neo),
        layer: 1,
        capslock: false,
        appearance: Appearance::Light,
        ground: ground(Appearance::Light),
        language: Language::German,
        pressed: PressedKeys::default(),
        mirror: Some(Mirror { key: space, map: &map }),
    };
    let mirrored = scene(&input, &OskOptions::default());
    assert_eq!(key(&mirrored, 0x1E).label, key(&plain, 0x25).label);
    assert_eq!(key(&mirrored, 0x1F).label, key(&plain, 0x1F).label);
    assert!(key(&mirrored, 0x39).held && !key(&plain, 0x39).held);
}

#[test]
fn split_line_runs_between_the_index_columns() {
    let scene = render(&layout("Neo"), 1, false, Appearance::Light, &OskOptions::default());
    // Between 6 and 7, T and Z, G and H, B and N: always right of a left-hand key and left of a right-hand key
    // Two points per row, from the number row down
    assert_eq!(scene.split.len(), 8);
    for (i, (row, left, right)) in [(0.0, 0x07, 0x08), (1.0, 0x14, 0x15), (2.0, 0x22, 0x23), (3.0, 0x30, 0x31)].into_iter().enumerate() {
        let (x, y) = scene.split[2 * i];
        assert_eq!(scene.split[2 * i + 1].0, x);
        assert!(y >= row && y < row + 0.2);
        let (l, r) = (key(&scene, left), key(&scene, right));
        assert!((l.x + l.w - x).abs() < 0.01 && (r.x - x).abs() < 0.01, "row {row}: {x}");
    }
}

#[test]
fn ortholinear_grid() {
    let neo = layout("Neo");
    for iso in [true, false] {
        let options = OskOptions { ortholinear: true, iso, ..OskOptions::default() };
        let scene = render(&neo, 1, false, Appearance::Light, &options);
        assert_eq!(scene.width, 14.0);
        // Rows 0 to 3 fill exactly 14 columns without overlaps (the 2-high return key counts in both rows). The bottom
        // row has gaps where the layout doesn't define a key (Windows keys), which aren't drawn.
        for row in 0..4 {
            let y = row as f32;
            let mut spans: Vec<(f32, f32)> = scene.keys.iter().filter(|k| k.y <= y && y < k.y + k.h).map(|k| (k.x, k.x + k.w)).collect();
            spans.sort_by(|a, b| a.0.total_cmp(&b.0));
            assert_eq!(spans.first().unwrap().0, 0.0, "row {row} iso {iso}");
            assert_eq!(spans.last().unwrap().1, 14.0, "row {row} iso {iso}");
            assert!(spans.windows(2).all(|w| (w[0].1 - w[1].0).abs() < 0.001), "row {row} iso {iso}: {spans:?}");
        }
        // Columns line up: the home keys e and n sit under 4 and 7, and number keys take their column's finger
        assert_eq!(key(&scene, 0x21).x, key(&scene, 0x05).x);
        assert_eq!(key(&scene, 0x24).x, key(&scene, 0x08).x);
        assert_eq!(key(&scene, 0x03).finger, Some(Finger::Ring));
        assert_eq!(key(&scene, 0x05).finger, Some(Finger::Index));
        assert!(scene.split.iter().all(|(x, _)| *x == 6.0));
    }
    let with_numpad = render(&neo, 1, false, Appearance::Light, &OskOptions { ortholinear: true, numpad: true, ..OskOptions::default() });
    assert_eq!(with_numpad.width, 19.0);
    assert!(with_numpad.keys.iter().all(|k| k.x + k.w <= 19.0));
}

#[test]
fn colours_blend_in_oklab() {
    let (black, white) = (Rgba::oklch(0.0, 0.0, 0.0), Rgba::oklch(1.0, 0.0, 0.0));
    // Halfway in OKLab is perceptual middle grey (about #636363), not the sRGB average (#808080, which looks light)
    let grey = black.mix(white, 0.5);
    assert!((grey.oklab().0 - 0.5).abs() < 0.001, "{grey:?}");
    assert!((grey.r - 0.389).abs() < 0.01 && (grey.r - grey.g).abs() < 0.001, "{grey:?}");
    // Hues stay saturated halfway between two colours of similar lightness
    let teal = Rgba::oklch(0.72, 0.12, 200.0);
    let red = Rgba::oklch(0.72, 0.12, 20.0);
    let (_, a, b) = teal.mix(red, 0.25).oklab();
    assert!(a.hypot(b) > 0.05);
    assert_eq!(teal.mix(red, 0.0).oklab().0, teal.oklab().0);
}
