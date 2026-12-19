import sys
from PIL import Image, ImageChops, ImageDraw, ImageFilter

USAGE = """usage:
  cutout.py measure <capture.png> <empty.png> <x> <y>
      prints the box of the menu around pixel x,y, by comparing with the same screen captured with no menu open.
      Pick x,y on plain menu background, away from text and separators. Where a submenu touches the menu,
      that side reports the outer edge, so read the submenu's inner edge from a zoomed crop instead.
  cutout.py compose <capture.png> <out.png> <shape>...
      shape: menu:x0,y0,x1,y1[,radius] (default radius 24, casts a shadow) or icon:x0,y0,x1,y1[,radius] (no shadow)
      boxes are inclusive pixels of the capture"""
SCALE = 4
OUTSIDE = 30
WINDOW = 12
RUN = 8


def measure(capture, empty, x, y):
    difference = ImageChops.difference(Image.open(capture).convert("RGB"), Image.open(empty).convert("RGB")).convert("L")
    width, height = difference.size

    def edge(dx, dy):
        cx, cy, seen, outside = x, y, [], 0
        while 0 <= cx < width and 0 <= cy < height and outside < RUN:
            value = difference.getpixel((cx, cy))
            outside = outside + 1 if value < OUTSIDE else 0
            seen.append(((cx, cy), value))
            cx, cy = cx + dx, cy + dy
        return max(seen[-(WINDOW + outside):len(seen) - outside], key=lambda item: item[1])[0]

    print(f"menu:{edge(-1, 0)[0]},{edge(0, -1)[1]},{edge(1, 0)[0]},{edge(0, 1)[1]}")


def parse(shape):
    kind, _, numbers = shape.partition(":")
    values = [float(n) for n in numbers.split(",")]
    radius = values[4] if len(values) > 4 else (24 if kind == "menu" else (values[3] - values[1]) / 2)
    return [int(v) for v in values[:4]], radius, kind == "menu"


def compose(capture, out, shapes, pad=48):
    image = Image.open(capture).convert("RGBA")
    left = min(box[0] for box, _, _ in shapes) - pad
    top = max(0, min(box[1] for box, _, _ in shapes) - pad)
    right = max(box[2] for box, _, _ in shapes) + pad + 1
    bottom = max(box[3] for box, _, _ in shapes) + pad + 1
    crop = image.crop((left, top, right, bottom))
    width, height = crop.size

    def mask(include):
        big = Image.new("L", (width * SCALE, height * SCALE), 0)
        draw = ImageDraw.Draw(big)
        for (x0, y0, x1, y1), radius, shadowed in shapes:
            if include(shadowed):
                draw.rounded_rectangle(
                    ((x0 - left) * SCALE, (y0 - top) * SCALE, (x1 - left + 1) * SCALE - 1, (y1 - top + 1) * SCALE - 1),
                    radius * SCALE,
                    fill=255,
                )
        return big.resize((width, height), Image.LANCZOS)

    shade = Image.new("L", (width, height), 0)
    shade.paste(mask(lambda shadowed: shadowed), (0, 10))
    canvas = Image.new("RGBA", (width, height), (0, 0, 0, 0))
    canvas.paste(Image.new("RGBA", (width, height), (0, 0, 0, 255)), (0, 0), shade.point(lambda v: v * 80 // 255).filter(ImageFilter.GaussianBlur(18)))
    crop.putalpha(mask(lambda shadowed: True))
    canvas.alpha_composite(crop)
    canvas.save(out, optimize=True)
    print(f"{out}: {width}x{height}")


match sys.argv[1:]:
    case ["measure", capture, empty, x, y]:
        measure(capture, empty, int(x), int(y))
    case ["compose", capture, out, *shapes] if shapes:
        compose(capture, out, [parse(shape) for shape in shapes])
    case _:
        sys.exit(USAGE)
