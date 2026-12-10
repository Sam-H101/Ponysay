#!/usr/bin/env python3
"""Generate the original ponies and foxes shipped in ponies/.

The art is drawn from simple shapes on a pixel canvas and written out as
.pony files using half-block characters (two pixels per character cell).
Ponies get their colours, mane, tail, kind and markings from a seeded random
generator, so running this again reproduces the same files.

    python3 dev/gen-critters.py            # rewrite ponies/*.pony for these critters
    python3 dev/gen-critters.py --preview out.png   # also draw a contact sheet (needs Pillow)
"""
import colorsys
import math
import random
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SEED = 20261209


# ---------------------------------------------------------------- canvas --

class Canvas:
    def __init__(self, w, h):
        self.w, self.h = w, h
        self.px = [[None] * w for _ in range(h)]

    def put(self, x, y, c, only=None):
        if 0 <= x < self.w and 0 <= y < self.h:
            if only is None or self.px[y][x] in only:
                self.px[y][x] = c

    def ellipse(self, cx, cy, rx, ry, c, only=None, angle=0.0):
        ca, sa = math.cos(angle), math.sin(angle)
        r = int(max(rx, ry)) + 2
        for y in range(int(cy) - r, int(cy) + r + 1):
            for x in range(int(cx) - r, int(cx) + r + 1):
                dx, dy = x - cx, y - cy
                u, v = dx * ca + dy * sa, -dx * sa + dy * ca
                if (u / (rx + 0.35)) ** 2 + (v / (ry + 0.35)) ** 2 <= 1.0:
                    self.put(x, y, c, only)

    def poly(self, pts, c, only=None):
        ys = [p[1] for p in pts]
        for y in range(int(min(ys)), int(max(ys)) + 1):
            xs = []
            for (x1, y1), (x2, y2) in zip(pts, pts[1:] + pts[:1]):
                if y1 == y2:
                    continue
                if min(y1, y2) <= y + 0.5 < max(y1, y2):
                    xs.append(x1 + (y + 0.5 - y1) * (x2 - x1) / (y2 - y1))
            xs.sort()
            for a, b in zip(xs[::2], xs[1::2]):
                for x in range(int(math.ceil(a - 0.5)), int(math.floor(b - 0.5)) + 1):
                    self.put(x, y, c, only)

    def rect(self, x1, y1, x2, y2, c, only=None):
        for y in range(y1, y2 + 1):
            for x in range(x1, x2 + 1):
                self.put(x, y, c, only)

    def outline(self, shade):
        """Darken every filled pixel that touches empty space."""
        edge = []
        for y in range(self.h):
            for x in range(self.w):
                if self.px[y][x] is None:
                    continue
                for nx, ny in ((x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)):
                    if not (0 <= nx < self.w and 0 <= ny < self.h) or self.px[ny][nx] is None:
                        edge.append((x, y))
                        break
        for x, y in edge:
            self.px[y][x] = shade(self.px[y][x])

    def crop(self):
        rows = [y for y in range(self.h) if any(self.px[y])]
        cols = [x for x in range(self.w) if any(self.px[y][x] for y in range(self.h))]
        top, bottom, left, right = rows[0] & ~1, rows[-1] | 1, cols[0], cols[-1]
        return [row[left:right + 1] for row in self.px[top:bottom + 1]]


def darker(c, k=0.68):
    return tuple(int(v * k) for v in c)


def hsv(h, s, v):
    return tuple(int(round(x * 255)) for x in colorsys.hsv_to_rgb(h % 1.0, s, v))


# ------------------------------------------------------------ pony files --

LEVELS = [0, 95, 135, 175, 215, 255]


def xterm(c):
    """Nearest colour in the fixed part of the xterm 256-colour palette."""
    best, best_d = 16, 1e9
    for n in range(16, 256):
        if n >= 232:
            rgb = (8 + 10 * (n - 232),) * 3
        else:
            m = n - 16
            rgb = (LEVELS[m // 36], LEVELS[m // 6 % 6], LEVELS[m % 6])
        d = sum((a - b) ** 2 for a, b in zip(c, rgb))
        if d < best_d:
            best, best_d = n, d
    return best


def to_pony(pixels, meta, indent=4, link_rows=3):
    """Encode a pixel grid as the text of a .pony file."""
    lines = []
    for y in range(0, len(pixels), 2):
        top, bottom = pixels[y], pixels[y + 1]
        out, fg, bg = "", None, None
        for t, b in zip(top, bottom):
            if t is None and b is None:
                ch, want_fg, want_bg = " ", fg, None
            elif b is None:
                ch, want_fg, want_bg = "▀", xterm(t), None
            elif t is None:
                ch, want_fg, want_bg = "▄", xterm(b), None
            elif xterm(t) == xterm(b):
                ch, want_fg, want_bg = "█", xterm(t), None
            else:
                ch, want_fg, want_bg = "▄", xterm(b), xterm(t)
            codes = []
            if want_bg != bg:
                codes.append("49" if want_bg is None else f"48;5;{want_bg}")
                bg = want_bg
            if want_fg != fg:
                codes.append(f"38;5;{want_fg}")
                fg = want_fg
            if codes:
                out += "\033[" + ";".join(codes) + "m"
            out += ch
        lines.append(" " * indent + out.rstrip(" ") + "\033[0m")
    head = ["$balloon5$"] + [" " * (2 + i) + "$\\$" for i in range(link_rows)]
    meta = dict(meta, **{
        "BALLOON TOP": str(1 + link_rows), "BALLOON BOTTOM": "0",
        "WIDTH": str(indent + len(pixels[0])), "HEIGHT": str(1 + link_rows + len(lines)),
    })
    info = "\n".join(f"{k}: {v}" for k, v in sorted(meta.items()))
    return "$$$\n" + info + "\n\n$$$\n" + "\n".join(head + lines) + "\n"


# ------------------------------------------------------------------ pony --

PONY_NAMES = ["bramble", "tansy", "pebble", "nimbus", "sorrel", "juniper",
              "thistle", "quillon", "marlow", "larkin", "dapplewick", "oskar"]

COAT_WORDS = [(0.00, "red"), (0.07, "chestnut"), (0.12, "gold"), (0.20, "olive"), (0.36, "green"),
              (0.50, "teal"), (0.60, "blue"), (0.74, "violet"), (0.86, "plum"), (0.95, "rose")]


def colour_word(h, s, v):
    if s < 0.18:
        return "white" if v > 0.85 else "grey" if v > 0.4 else "black"
    return min(COAT_WORDS + [(1.0, "red")], key=lambda p: abs(p[0] - h))[1]


def draw_pony(rng):
    c = Canvas(66, 50)
    # Palette: mostly natural horse coats, sometimes a pastel.
    if rng.random() < 0.55:
        h, s, v = rng.choice([(0.07, 0.62, 0.62), (0.09, 0.45, 0.82), (0.11, 0.25, 0.93), (0.06, 0.7, 0.35),
                              (0.0, 0.0, 0.92), (0.0, 0.0, 0.55), (0.08, 0.3, 0.25), (0.10, 0.55, 0.95)])
    else:
        h, s, v = rng.random(), rng.uniform(0.3, 0.55), rng.uniform(0.75, 0.95)
    coat = hsv(h, s, v)
    far = darker(coat, 0.82)                      # legs on the far side
    mh = (h + rng.choice([0.0, 0.5, 0.33, 0.66, 0.1])) % 1.0
    ms, mv = rng.uniform(0.35, 0.8), rng.uniform(0.25, 0.95)
    if rng.random() < 0.3:
        ms = 0.05
    mane = hsv(mh, ms, mv)
    streak = hsv(mh + rng.choice([0.08, 0.5, -0.1]), min(1, ms + 0.15), min(1, mv + 0.25)) if rng.random() < 0.5 else None
    white = (245, 243, 238)
    hoof = darker(coat, 0.4) if v > 0.4 else (70, 62, 58)
    kind = rng.choice(["earth", "earth", "unicorn", "pegasus"])
    mane_style = rng.choice(["flowing", "short", "spiky"])
    tail_style = rng.choice(["long", "bushy", "short"])
    socks = rng.random() < 0.4
    blaze = rng.random() < 0.4
    spots = rng.random() < 0.3

    # Tail first so the body overlaps its root.
    if tail_style == "long":
        c.ellipse(55, 25, 4, 5, mane); c.ellipse(57, 32, 3.5, 7, mane); c.ellipse(58, 40, 2.5, 5, mane)
        if streak: c.ellipse(57.5, 33, 1.2, 8, streak, only=[mane])
    elif tail_style == "bushy":
        c.ellipse(56, 26, 5, 6, mane); c.ellipse(58, 33, 5, 6, mane)
        if streak: c.ellipse(58, 31, 2, 6, streak, only=[mane])
    else:
        c.ellipse(55, 24, 3.5, 4, mane); c.ellipse(56.5, 28, 2.5, 4, mane)

    # Far legs, then body, then near legs.
    c.rect(31, 30, 34, 45, far); c.rect(49, 30, 52, 45, far)
    c.rect(31, 44, 34, 45, hoof); c.rect(49, 44, 52, 45, hoof)
    c.ellipse(39, 26, 15, 8, coat)
    c.ellipse(49, 25, 6.5, 8, coat)                                   # haunch
    c.poly([(24, 24), (34, 19), (27, 9), (18, 12)], coat)            # neck
    c.ellipse(28, 24, 6, 7, coat)                                     # chest
    c.rect(26, 30, 29, 46, coat); c.rect(44, 31, 47, 46, coat)
    if socks:
        c.rect(26, 40, 29, 46, white); c.rect(44, 40, 47, 46, white)
    c.rect(26, 45, 29, 46, hoof); c.rect(44, 45, 47, 46, hoof)

    # Head.
    c.poly([(21, 7), (24, 1), (26, 8)], coat)                         # ear
    c.ellipse(19, 11, 6.5, 5.5, coat)
    c.ellipse(12, 15, 5.5, 3.8, coat, angle=0.45)                     # muzzle
    if blaze:
        c.poly([(15, 6), (18, 6), (12, 16), (9, 15)], white, only=[coat])
    c.rect(16, 10, 17, 11, (40, 34, 36)); c.put(16, 10, (250, 250, 250))  # eye
    c.put(8, 15, darker(coat, 0.45))                                  # nostril

    if spots:
        for _ in range(rng.randint(3, 6)):
            c.ellipse(rng.uniform(32, 50), rng.uniform(21, 30), rng.uniform(1.5, 3.5), rng.uniform(1.2, 2.5), white, only=[coat])

    if kind == "unicorn":
        horn = hsv(0.13, 0.25, 1.0)
        c.poly([(15, 7), (18, 6), (11, -1)], horn)
        c.poly([(15, 7), (18, 6), (12, 0)], horn)
    if kind == "pegasus":
        wing = tuple(min(255, int(v_ * 1.12) + 10) for v_ in coat)
        c.ellipse(41, 20, 9, 4, wing, angle=-0.45)
        c.ellipse(45, 15, 8, 3, wing, angle=-0.6)
        c.ellipse(48, 11, 6, 2.2, wing, angle=-0.75)
        c.ellipse(36, 23, 5, 3.5, wing)

    # Mane on top of everything.
    if mane_style == "flowing":
        c.ellipse(22, 5, 3.5, 3, mane)
        for i, (x, y) in enumerate([(25, 8), (27, 11), (29, 14), (31, 17), (32, 20)]):
            c.ellipse(x, y, 3.2, 3.6 + i * 0.3, mane)
        c.ellipse(31, 24, 2.5, 4, mane)
        if streak:
            for x, y in [(26, 9), (28, 13), (30, 17), (31.5, 22)]:
                c.ellipse(x, y, 1.1, 3, streak, only=[mane])
    elif mane_style == "short":
        c.ellipse(21.5, 5.5, 3, 2.5, mane)
        for x, y in [(25, 8), (27.5, 11), (30, 14.5), (32, 17.5)]:
            c.ellipse(x, y, 2.4, 2.4, mane)
        if streak:
            c.ellipse(27.5, 11, 1, 1.5, streak, only=[mane]); c.ellipse(21, 5.5, 1, 1.2, streak, only=[mane])
    else:
        for x, y in [(21, 6), (24, 8), (26.5, 11), (29, 14), (31.5, 17)]:
            c.poly([(x - 2.5, y + 1.5), (x + 3.5, y - 6), (x + 2.5, y + 2.5)], mane)
        if streak:
            for x, y in [(24, 8), (29, 14)]:
                c.poly([(x - 1, y + 1), (x + 3.2, y - 5), (x + 1.5, y + 1.5)], streak, only=[mane])

    c.outline(darker)
    info = {
        "COAT": colour_word(h, s, v), "MANE": colour_word(mh, ms, mv), "KIND": kind,
        "MARKINGS": ", ".join(n for n, on in (("socks", socks), ("blaze", blaze), ("spots", spots)) if on) or "none",
    }
    return c.crop(), info


# ------------------------------------------------------------------- fox --

FOXES = {
    #  name        fur              belly/tip        legs/ear tips    ear scale, description
    "redfox":    ((214, 104, 36),  (248, 244, 236), (52, 40, 40),    1.0, "Red fox"),
    "arcticfox": ((238, 242, 246), (255, 255, 255), (196, 204, 214), 0.8, "Arctic fox"),
    "silverfox": ((72, 76, 84),    (232, 234, 238), (30, 30, 34),    1.0, "Silver fox"),
    "fennecfox": ((232, 200, 150), (252, 244, 226), (196, 160, 112), 1.7, "Fennec fox"),
}


def draw_fox(fur, pale, dark, ear, sitting=False):
    c = Canvas(70, 44)
    far = darker(fur, 0.82)
    oy = 8                                         # room above for tall ears
    if sitting:
        # Tail lying along the ground behind an upright body.
        c.ellipse(47, 31.5 + oy, 9, 3, fur); c.ellipse(56, 31 + oy, 3.5, 2.6, pale)
        c.ellipse(34, 22 + oy, 7, 10, fur, angle=0.25)             # torso
        c.ellipse(38, 28 + oy, 7, 6, fur)                           # haunch
        c.ellipse(29, 22 + oy, 3.5, 7, pale, only=[fur], angle=0.2)  # chest
        c.rect(27, 24 + oy, 29, 34 + oy, fur); c.rect(27, 30 + oy, 29, 34 + oy, dark)
        c.rect(31, 26 + oy, 33, 34 + oy, far); c.rect(31, 31 + oy, 33, 34 + oy, dark)
        c.rect(36, 32 + oy, 42, 34 + oy, dark)                      # hind paw
        hx, hy = 26, 10 + oy
    else:
        # Tail.
        c.ellipse(49, 21 + oy, 6, 3.4, fur, angle=-0.35); c.ellipse(55, 17 + oy, 6, 4, fur, angle=-0.5)
        c.ellipse(60, 13 + oy, 3.5, 3, pale, angle=-0.5)
        # Far legs, body, near legs.
        c.rect(28, 25 + oy, 30, 36 + oy, far); c.rect(42, 25 + oy, 44, 36 + oy, far)
        c.rect(28, 31 + oy, 30, 36 + oy, darker(dark, 0.9)); c.rect(42, 31 + oy, 44, 36 + oy, darker(dark, 0.9))
        c.ellipse(33, 21.5 + oy, 11, 5.5, fur)
        c.ellipse(42, 21.5 + oy, 5, 6, fur)                         # haunch
        c.ellipse(24, 20 + oy, 5, 6, fur)                           # shoulder / neck
        c.ellipse(23, 23 + oy, 3.5, 4.5, pale, only=[fur])          # chest
        c.ellipse(33, 26 + oy, 8, 1.6, pale, only=[fur])            # belly
        c.rect(24, 25 + oy, 26, 36 + oy, fur); c.rect(38, 25 + oy, 40, 36 + oy, fur)
        c.rect(24, 31 + oy, 26, 36 + oy, dark); c.rect(38, 31 + oy, 40, 36 + oy, dark)
        hx, hy = 17, 14 + oy

    # Head: ears, skull, tapering snout.
    for ex in (hx - 3, hx + 3):
        tip = hy - 4 - 6 * ear
        c.poly([(ex - 3.5, hy - 2), (ex - 0.5, tip), (ex + 1.5, tip), (ex + 4.5, hy - 2)], fur)
        c.poly([(ex - 1, hy - 3), (ex, tip + 2.5), (ex + 1, tip + 2.5), (ex + 2, hy - 3)], dark, only=[fur])
    c.ellipse(hx, hy, 6, 5, fur)
    c.poly([(hx - 4, hy - 2), (hx - 13, hy + 3), (hx - 12, hy + 4), (hx - 2, hy + 5)], fur)
    c.poly([(hx - 5, hy + 2), (hx - 12, hy + 3.2), (hx - 12, hy + 4), (hx - 1, hy + 5), (hx + 3, hy + 3)], pale, only=[fur])
    c.ellipse(hx + 2, hy + 3, 3, 2.2, pale, only=[fur])              # cheek
    c.rect(hx - 14, hy + 2, hx - 13, hy + 3, (36, 30, 32))           # nose
    c.rect(hx - 3, hy - 1, hx - 2, hy, (36, 30, 32)); c.put(hx - 3, hy - 1, (250, 250, 250))
    c.outline(lambda col: darker(col, 0.8))
    return c.crop()


# ------------------------------------------------------------------ main --

def build():
    rng = random.Random(SEED)
    critters = {}
    for name in PONY_NAMES:
        pixels, info = draw_pony(rng)
        info.update({"NAME": name.capitalize(), "GROUP": "original", "FREE": "yes",
                     "SOURCE": "generated by dev/gen-critters.py", "DISPLAY": "full, left"})
        critters[name] = (pixels, info)
    for name, (fur, pale, dark, ear, label) in FOXES.items():
        for suffix, sitting in (("", False), ("sitting", True)):
            pose = "sit" if sitting else "stand"
            critters[name + suffix] = (draw_fox(fur, pale, dark, ear, sitting), {
                "NAME": label, "KIND": "fox", "GROUP": "original, fox", "FREE": "yes", "POSE": pose,
                "SOURCE": "generated by dev/gen-critters.py", "DISPLAY": "full, left"})
    return critters


def preview(critters, path, scale=5):
    from PIL import Image
    cols = 4
    cw = max(len(p[0]) for p, _ in critters.values()) + 4
    ch = max(len(p) for p, _ in critters.values()) + 4
    rows = -(-len(critters) // cols)
    img = Image.new("RGB", (cols * cw, rows * ch), (24, 24, 28))
    for i, (pixels, _) in enumerate(critters.values()):
        ox, oy = (i % cols) * cw + 2, (i // cols) * ch + 2
        for y, row in enumerate(pixels):
            for x, c in enumerate(row):
                if c is not None:
                    n = xterm(c)
                    m = n - 16
                    rgb = (8 + 10 * (n - 232),) * 3 if n >= 232 else (LEVELS[m // 36], LEVELS[m // 6 % 6], LEVELS[m % 6])
                    img.putpixel((ox + x, oy + y), rgb)
    img.resize((img.width * scale, img.height * scale), Image.NEAREST).save(path)


if __name__ == "__main__":
    critters = build()
    if "--preview" in sys.argv:
        preview(critters, sys.argv[sys.argv.index("--preview") + 1])
    if "--dry-run" not in sys.argv:
        for name, (pixels, info) in critters.items():
            path = ROOT / "ponies" / f"{name}.pony"
            # Never replace a pony that this script did not draw.
            if path.exists() and info["SOURCE"] not in path.read_text(encoding="utf-8", errors="replace"):
                sys.exit(f"{path} already exists and is not generated; pick another name")
            path.write_text(to_pony(pixels, info), encoding="utf-8")
        print(f"wrote {len(critters)} files to {ROOT / 'ponies'}")
