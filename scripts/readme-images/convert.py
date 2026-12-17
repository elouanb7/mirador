"""Turns the previews drawn by `run.sh` into the README's pictures (WebP: a 256-color PNG loses
the orange and the green).

    python3 convert.py <previews> <docs/images>
"""

import sys
from pathlib import Path

from PIL import Image

# The README shows them at most this wide, on a screen at 2x.
WIDTH = 1800

# The open notch, without the empty desk under it.
NOTCH = (0, 0, 1520, 1290)

PICTURES = {
    "notch-dark": ("notch-expanded.png", NOTCH),
    "notch-light": ("notch-light-expanded.png", NOTCH),
    "overview-light": ("window-overview-light.png", None),
    "overview-dark": ("window-overview-dark.png", None),
    "chat-light": ("window-chat-thread-light.png", None),
    "chat-dark": ("window-chat-thread-dark.png", None),
    "review-light": ("review-window-light.png", None),
    "review-dark": ("review-window-dark.png", None),
    "open-work-light": ("wrapup-light.png", None),
    "open-work-dark": ("wrapup-dark.png", None),
    "detached-light": ("window-detached-light.png", None),
    "detached-dark": ("window-detached-dark.png", None),
    "activity-light": ("recap-week-light.png", None),
    "activity-dark": ("recap-week-dark.png", None),
}


def main() -> None:
    previews, images = Path(sys.argv[1]), Path(sys.argv[2])
    images.mkdir(parents=True, exist_ok=True)
    for name, (source, crop) in PICTURES.items():
        picture = Image.open(previews / source).convert("RGB")
        if crop:
            picture = picture.crop(crop)
        elif picture.width > WIDTH:
            picture = picture.resize((WIDTH, round(picture.height * WIDTH / picture.width)), Image.LANCZOS)
        target = images / f"{name}.webp"
        picture.save(target, "WEBP", quality=90, method=6)
        print(f"{target.name}: {picture.width}x{picture.height}, {target.stat().st_size // 1024} KB")


if __name__ == "__main__":
    main()
