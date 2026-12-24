"""Generates the icons in res/ (design "Ebenen, geschärft", colour scheme Petrol, chosen 2026-10-16): keykind.ico
(the program icon, also the tray icon's active state), the other tray states, the setup's small wizard image and the MSI's
backgrounds.

Three offset tiles are the layers; the light bar on the front tile is the home row. Colours are defined in OKLCH and
converted here. Every size is drawn on its own (8x supersampled) instead of scaling one image, so the small tray
sizes stay crisp. Requires Pillow. Run from the repository root:

    python res/generate_icons.py
"""

import math
from pathlib import Path

from PIL import Image, ImageDraw

SIZES = [16, 20, 24, 32, 40, 48, 64, 256]
SUPERSAMPLE = 8
OUT = Path(__file__).parent

# Petrol: back, middle and front tile, the home-row bar, and the Mod4 lock badge
PETROL = [(0.82, 0.08, 190), (0.66, 0.11, 200), (0.48, 0.10, 212)]
BAR = (0.97, 0.01, 200)
LOCK = (0.74, 0.16, 60)

# Tiles in a 64x64 grid, back to front, and the bar on the front tile
TILES = [(24, 4), (14, 14), (4, 24)]
TILE, RADIUS = 36, 9
HOME_BAR = (13, 48, 31, 53)


def oklch(l, c, h, alpha=255):
    """OKLCH to 8-bit sRGB, clipped to the sRGB gamut"""
    a, b = c * math.cos(math.radians(h)), c * math.sin(math.radians(h))
    l_, m_, s_ = l + 0.3963377774 * a + 0.2158037573 * b, l - 0.1055613458 * a - 0.0638541728 * b, l - 0.0894841775 * a - 1.2914855480 * b
    lms = (l_ ** 3, m_ ** 3, s_ ** 3)
    linear = (
        4.0767416621 * lms[0] - 3.3077115913 * lms[1] + 0.2309699292 * lms[2],
        -1.2684380046 * lms[0] + 2.6097574011 * lms[1] - 0.3413193965 * lms[2],
        -0.0041960863 * lms[0] - 0.7034186147 * lms[1] + 1.7076147010 * lms[2],
    )

    def encode(x):
        x = min(max(x, 0.0), 1.0)
        return round(255 * (12.92 * x if x <= 0.0031308 else 1.055 * x ** (1 / 2.4) - 0.055))

    return tuple(encode(x) for x in linear) + (alpha,)


def draw_icon(size, state):
    """state: active, paused, bypassed or lock"""
    canvas = size * SUPERSAMPLE
    unit = canvas / 64
    image = Image.new("RGBA", (canvas, canvas), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)

    for (x, y), (l, c, h) in zip(TILES, PETROL):
        box = [x * unit, y * unit, (x + TILE) * unit, (y + TILE) * unit]
        if state == "paused":
            # The same lightness steps without colour: readable on light and dark taskbars
            draw.rounded_rectangle(box, radius=RADIUS * unit, fill=oklch(l, 0, h))
        elif state == "bypassed":
            # Outlines only: keys pass through unchanged. Earlier tiles are cut away under later ones.
            draw.rounded_rectangle(box, radius=RADIUS * unit, fill=(0, 0, 0, 0), outline=oklch(0.62, 0.11, 205), width=round(4.5 * unit))
        else:
            draw.rounded_rectangle(box, radius=RADIUS * unit, fill=oklch(l, c, h))

    if state != "bypassed":
        x0, y0, x1, y1 = HOME_BAR
        draw.rounded_rectangle([x0 * unit, y0 * unit, x1 * unit, y1 * unit], radius=2.5 * unit, fill=oklch(*BAR))

    if state == "lock":
        # Transparent ring around the badge, so it reads on any taskbar colour
        cx = cy = 50 * unit
        ring, badge = 15 * unit, 11 * unit
        draw.ellipse([cx - ring, cy - ring, cx + ring, cy + ring], fill=(0, 0, 0, 0))
        draw.ellipse([cx - badge, cy - badge, cx + badge, cy + badge], fill=oklch(*LOCK))

    return image.resize((size, size), Image.LANCZOS)


def main():
    for state, name in [("active", "keykind"), ("paused", "tray_paused"),
                        ("bypassed", "tray_bypassed"), ("lock", "tray_lock")]:
        images = [draw_icon(size, state) for size in SIZES]
        largest = images[-1]
        largest.save(OUT / f"{name}.ico", format="ICO", sizes=[(s, s) for s in SIZES], append_images=images[:-1])
        print(f"{name}.ico: {SIZES}")
        if state == "active":
            # The setup shows the icon at the top right of every page, at 100 % and 200 %
            for px in (64, 128):
                draw_icon(px, state).save(OUT / f"setup_small_{px}.png")
    msi_images()


def msi_images():
    """The white backgrounds of the MSI's pages (sizes from WixUI): the first and last page with the icon at the left,
    the pages between with a small one at the right of the strip at the top"""
    for name, size, icon, place in [("dialog", (493, 312), 96, (42, 40)), ("banner", (493, 58), 40, (440, 9))]:
        image = Image.new("RGB", size, "white")
        tile = draw_icon(icon, "active")
        image.paste(tile, place, tile)
        image.save(OUT.parent / "installer" / "msi" / f"{name}.bmp")


if __name__ == "__main__":
    main()
