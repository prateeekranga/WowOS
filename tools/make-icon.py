"""Draws the WowOS mark (an arched window on a blue tile) and writes icon.ico / icon.png."""
import sys
from PIL import Image, ImageDraw

out_dir = sys.argv[1]
S = 1024            # working size
U = S / 32.0        # one unit of the 32-unit design grid

def u(v):
    return v * U

# Tile with a vertical gradient, clipped to a rounded square.
top, bottom = (0x5A, 0xA2, 0xFF), (0x2A, 0x5F, 0xE6)
grad = Image.new("RGB", (1, S))
for y in range(S):
    t = min(max((y - u(2)) / u(28), 0.0), 1.0)
    grad.putpixel((0, y), tuple(round(a + (b - a) * t) for a, b in zip(top, bottom)))
grad = grad.resize((S, S))
mask = Image.new("L", (S, S), 0)
ImageDraw.Draw(mask).rounded_rectangle([u(2), u(2), u(30), u(30)], radius=u(7), fill=255)
tile = Image.new("RGBA", (S, S), (0, 0, 0, 0))
tile.paste(grad, (0, 0), mask)

d = ImageDraw.Draw(tile)
white = (255, 255, 255, 255)

def line(x1, y1, x2, y2, w):
    d.line([u(x1), u(y1), u(x2), u(y2)], fill=white, width=round(u(w)))
    r = u(w) / 2
    for x, y in ((x1, y1), (x2, y2)):
        d.ellipse([u(x) - r, u(y) - r, u(x) + r, u(y) + r], fill=white)

# The arch: two posts, a sill and a half-circle head.
w = 2.4
line(9.5, 24, 9.5, 14.2, w)
line(22.5, 24, 22.5, 14.2, w)
line(9.5, 24, 22.5, 24, w)
r_out, r_in = 6.5 + w / 2, 6.5 - w / 2
head = Image.new("L", (S, S), 0)
hd = ImageDraw.Draw(head)
hd.pieslice([u(16 - r_out), u(14.2 - r_out), u(16 + r_out), u(14.2 + r_out)], 180, 360, fill=255)
hd.ellipse([u(16 - r_in), u(14.2 - r_in), u(16 + r_in), u(14.2 + r_in)], fill=0)
tile.paste(Image.new("RGBA", (S, S), white), (0, 0), head)
# The glazing bars.
line(16, 7.8, 16, 24, 1.9)
line(9.5, 16.4, 22.5, 16.4, 1.9)

sizes = [256, 128, 64, 48, 32, 24, 16]
big = tile.resize((256, 256), Image.LANCZOS)
big.save(f"{out_dir}/icon.ico", sizes=[(s, s) for s in sizes])
tile.resize((512, 512), Image.LANCZOS).save(f"{out_dir}/icon.png")
print("wrote", out_dir)
