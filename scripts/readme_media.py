#!/usr/bin/env python3
"""Draws the pictures in README.md again, from the app itself.

    python3 scripts/readme_media.py            # needs Pillow (pip install pillow)

Runs `hepatis --snapshot` (built with `--features snapshot`) into a temporary
folder over a sample history: your history, pasteboard and menu bar are never
touched. The popup is see-through, as it is on screen; here it is laid on a
wallpaper with the rounded corners and shadow macOS gives it. Writes docs/media/.
"""

import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parent.parent
MEDIA = ROOT / "docs" / "media"
WALL = ((159, 216, 247), (215, 185, 255))


def wallpaper(width: int, height: int) -> Image.Image:
    """A diagonal gradient in the Corporis colours."""
    wall = Image.new("RGB", (width, height))
    draw = ImageDraw.Draw(wall)
    for y in range(height):
        t = y / max(height - 1, 1)
        draw.line([(0, y), (width, y)], fill=tuple(round(a + (b - a) * t) for a, b in zip(*WALL)))
    return wall


def on_desktop(window: Image.Image, margin: int = 90) -> Image.Image:
    """The window on a wallpaper, frosted behind, rounded, with a soft shadow."""
    window = window.convert("RGBA")
    w, h = window.size
    wall = wallpaper(w + 2 * margin, h + 2 * margin).convert("RGBA")
    mask = Image.new("L", (w, h), 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, w - 1, h - 1), radius=22, fill=255)
    shadow = Image.new("RGBA", wall.size, (0, 0, 0, 0))
    shadow.paste(Image.new("RGBA", (w, h), (0, 0, 0, 110)), (margin, margin + 18), mask)
    wall = Image.alpha_composite(wall, shadow.filter(ImageFilter.GaussianBlur(30)))
    frost = wall.crop((margin, margin, margin + w, margin + h)).filter(ImageFilter.GaussianBlur(24))
    frost = Image.alpha_composite(frost, Image.new("RGBA", (w, h), (246, 246, 248, 150)))
    frost = Image.alpha_composite(frost, window)
    wall.paste(frost, (margin, margin), mask)
    return wall.convert("RGB")


def half(image: Image.Image) -> Image.Image:
    return image.resize((image.width // 2, image.height // 2), Image.LANCZOS)


def main() -> int:
    MEDIA.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        subprocess.run(
            ["cargo", "run", "--release", "-q", "-p", "hepatis", "--features", "snapshot", "--", "--snapshot", tmp],
            cwd=ROOT,
            check=True,
        )
        drawn = Path(tmp)
        shots = {name: on_desktop(Image.open(drawn / f"{name}.png")) for name in ("popup", "search", "preview")}
        for name, image in shots.items():
            half(image).save(MEDIA / f"{name}.png", optimize=True)
        half(Image.open(drawn / "settings.png").convert("RGB")).save(MEDIA / "settings.png", optimize=True)
        # The same canvas for every frame: the widest, with the popup at its left.
        width = max(i.width for i in shots.values())
        height = max(i.height for i in shots.values())
        frames = []
        for name in ("popup", "search", "preview"):
            canvas = wallpaper(width, height)
            canvas.paste(shots[name], (0, 0))
            frames.append(half(canvas).resize((width * 3 // 8, height * 3 // 8), Image.LANCZOS))
        frames[0].save(MEDIA / "hepatis.gif", save_all=True, append_images=frames[1:], duration=1600, loop=0, optimize=True)
    print(f"README pictures in {MEDIA.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
