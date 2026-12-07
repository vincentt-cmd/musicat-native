"""Draws the dithered cat behind Musicat's welcome screen, as Musicat Desktop's sign-in page does.

The cat (assets/musicat/cat.png) is drawn large, at 0.42 alpha with a soft white glow, into a grid
of 3-point cells. Each cell becomes a dot where its brightness clears a 4x4 Bayer threshold, and
the picture fades out over its right 45%. It writes a dark variant (light dots) and a light one
(dark dots) at twice the size, so the dots stay sharp on high-density screens.

    python scripts/musicat-welcome-art.py
"""

from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parent.parent / "assets" / "musicat"
# The panel the art is drawn for, in points, and the cell each dot sits in.
WIDTH, HEIGHT, CELL, SCALE = 600, 900, 3, 2
BAYER = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]]
VARIANTS = {"welcome-dark.png": (255, 255, 255, 56), "welcome-light.png": (0, 0, 0, 41)}


def brightness(cols: int, rows: int) -> Image.Image:
    """The cat in grey on black at one pixel per cell, with its glow."""
    cat = Image.open(ROOT / "cat.png").convert("RGBA")
    side = round(rows * 1.1)
    x, y = round((cols - side) * 0.3), round(rows - side * 0.925)
    cat = cat.resize((side, side), Image.LANCZOS)
    alpha = cat.getchannel("A")

    canvas = Image.new("L", (cols, rows), 0)
    # the glow: the cat's outline blurred, white at 0.25 under the 0.42 the cat is drawn at
    glow = Image.new("L", (cols, rows), 0)
    glow.paste(alpha, (x, y))
    glow = glow.filter(ImageFilter.GaussianBlur(12)).point(lambda v: round(v * 0.25 * 0.42))
    canvas = ImageChops.add(canvas, glow)
    # the cat itself, its red channel as the brightness, at 0.42
    lum = cat.getchannel("R").point(lambda v: round(v * 0.42))
    layer = Image.new("L", (cols, rows), 0)
    layer.paste(lum, (x, y), alpha)
    mask = Image.new("L", (cols, rows), 0)
    mask.paste(alpha, (x, y))
    return Image.composite(layer, canvas, mask.point(lambda v: 255 if v > 127 else v * 2))


def main() -> None:
    cols, rows = WIDTH // CELL, HEIGHT // CELL
    lum = brightness(cols, rows).load()
    cell, dot = CELL * SCALE, CELL * SCALE - SCALE
    for name, colour in VARIANTS.items():
        art = Image.new("RGBA", (WIDTH * SCALE, HEIGHT * SCALE), (0, 0, 0, 0))
        draw = ImageDraw.Draw(art)
        for row in range(rows):
            for col in range(cols):
                if lum[col, row] / 255 > (BAYER[row & 3][col & 3] + 0.5) / 16:
                    left, top = col * cell, row * cell
                    draw.rectangle((left, top, left + dot, top + dot), fill=colour)
        # fade out to the right: whole up to 55% of the width, gone at the edge
        fade = Image.new("L", art.size, 255)
        start = round(art.width * 0.55)
        for column in range(start, art.width):
            level = round(255 * (1 - (column - start) / (art.width - start)))
            fade.paste(level, (column, 0, column + 1, art.height))
        art.putalpha(ImageChops.multiply(art.getchannel("A"), fade))
        art.save(ROOT / name, optimize=True)
        print(name, art.size, (ROOT / name).stat().st_size, "bytes")


if __name__ == "__main__":
    main()
