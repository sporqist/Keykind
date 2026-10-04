mod common;

use common::{keysyms, repo_file};
use reneo_core::keys::Scancode;
use reneo_core::layout::{parse_layouts, Layout};
use reneo_core::localization::Language;
use reneo_core::osk::{contrast, scene, Appearance, Finger, HomeMark, Mark, OskOptions, Rgba, Scene, SceneInput, Shape};

fn layout(name: &str) -> Layout {
    let layouts = parse_layouts(&std::fs::read_to_string(repo_file("layouts.json")).unwrap(), &keysyms()).unwrap();
    layouts.into_iter().find(|layout| layout.name == name).unwrap()
}

fn render(layout: &Layout, layer: usize, capslock: bool, appearance: Appearance, options: &OskOptions) -> Scene {
    let input = SceneInput { layout: Some(layout), layer, capslock, appearance, language: Language::German };
    scene(&input, options)
}

fn key<'a>(scene: &'a Scene, code: u16) -> &'a reneo_core::osk::KeyView {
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
    for (appearance, background) in [(Appearance::Light, Rgba::rgb(0xf3, 0xf3, 0xf3)), (Appearance::Dark, Rgba::rgb(0x20, 0x20, 0x20))] {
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
