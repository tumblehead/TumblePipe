"""Flatten the flipbook PNGs (they carry alpha) over a grey backdrop."""
import sys

from PIL import Image

for p in sys.argv[1:]:
    im = Image.open(p)
    print(p, im.mode, im.size, im.getpixel((im.width // 2, im.height // 2)), im.getpixel((10, 10)))
    if im.mode == "RGBA" and not p.endswith("_flat.png"):
        bg = Image.new("RGBA", im.size, (60, 60, 70, 255))
        bg.alpha_composite(im)
        bg.convert("RGB").save(p.replace(".png", "_flat.png"))
