"""Draws the background of the Mac disk image's window (660 x 400 pt): a light ground and an
arrow from Mirador to Applications. Light whatever the Mac's appearance: with a background
picture, Finder writes the names under the icons in black, Dark Mode or not.

Run by hand when the layout changes (needs Pillow); the PNGs are kept in the repository:
    python3 scripts/release/disk-image-background.py apps/macos/Resources/DiskImage
The icon positions must match scripts/release/dmg-settings.py.
"""

import sys
from pathlib import Path

from PIL import Image, ImageDraw

WIDTH, HEIGHT = 660, 400
APP_X, APPLICATIONS_X, ICONS_Y = 170, 490, 190
TOP, BOTTOM = (250, 250, 251), (238, 238, 241)
ARROW = (168, 168, 174)


def draw(scale: int) -> Image.Image:
    # Drawn four times larger, then reduced: smooth edges.
    s = scale * 4
    image = Image.new("RGB", (WIDTH * s, HEIGHT * s))
    pixels = ImageDraw.Draw(image)
    for y in range(HEIGHT * s):
        t = y / (HEIGHT * s - 1)
        color = tuple(round(a + (b - a) * t) for a, b in zip(TOP, BOTTOM))
        pixels.line([(0, y), (WIDTH * s, y)], fill=color)
    start, end, y = (APP_X + 92) * s, (APPLICATIONS_X - 92) * s, ICONS_Y * s
    width = round(2.5 * s)
    pixels.line([(start, y), (end, y)], fill=ARROW, width=width)
    head = 11 * s
    for dy in (-head, head):
        pixels.line([(end - head, y + dy), (end, y)], fill=ARROW, width=width)
    for x, cy in ((start, y), (end, y), (end - head, y - head), (end - head, y + head)):
        r = width / 2
        pixels.ellipse([x - r, cy - r, x + r, cy + r], fill=ARROW)
    return image.resize((WIDTH * scale, HEIGHT * scale), Image.LANCZOS)


if __name__ == "__main__":
    folder = Path(sys.argv[1])
    draw(1).save(folder / "background.png", optimize=True)
    draw(2).save(folder / "background@2x.png", optimize=True)
