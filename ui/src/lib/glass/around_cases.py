"""Writes crates/wowos-shell/src/glass_around_cases.json: python -I around_cases.py <that file> [<glass_steps.json>]

The cases that hold the colour from around (around.ts and limit.ts in the pages, glass_around.rs and glass_steps.rs in the core) to the same whole
numbers. They lie beside `glass_limit_cases.json`, which holds a pixel whose surroundings are not known. As there, nothing here is done with the
arithmetic of the pages or the core: the means and the places are fractions, the greys are decimal numbers with 60 digits, and a case that lies too near
the edge of a whole number is left out (the core reads a grey between two numbers it has, which is right to within a millionth of it).

`means`: a small picture (a ground and boxes on it), how many means it has, and some of them: at (column, row), red, green, blue, grey.
  The longer side has min(40, its pixels) of them, the shorter round(40 * short / long). Cell i of n covers the pixels from floor(i * side / n) on.
  A pixel weighs 256 - floor(max(0, bright - 128) * 227 / 128), where bright = floor((54 r + 183 g + 19 b) / 256). Each mean is made with its
  neighbours, 1 2 1 across and down, the edge repeated, and rounded to the nearest whole number; the grey is that of the three rounded channels.
`cuts`: a part of such a picture as shares of it, the size of what is cut from it, and what lies around some of its pixels: the place on the cells is
  (start + (at + 1/2) * length / count) * cells - 1/2, not beyond the first and the last, and between two of them the weight is a whole number of 256ths.
`pixels`: one pixel, what lies around it, the glass, and what the pixel becomes; the sums are written out at the top of glass_steps.rs.
"""
import json, pathlib, random, sys
from decimal import Decimal as D, getcontext
from fractions import Fraction as F

getcontext().prec = 60
HERE = pathlib.Path(__file__).resolve().parent
OUT = pathlib.Path(sys.argv[1]).resolve()
STEPS = pathlib.Path(sys.argv[2]) if len(sys.argv) > 2 else HERE.parents[3] / 'crates' / 'wowos-shell' / 'src' / 'glass_steps.json'

WCAG = (D('0.2126'), D('0.7152'), D('0.0722'))
LUMA = (D('0.299'), D('0.587'), D('0.114'))
TOE = D('0.055')
EDGE = D('1e-3')   # How near to a whole number a channel may be before the case is left out: the core's quick greys are right to a millionth.
NEAR = D('1e-5')   # How near to the limit a pixel may be.


class Ambiguous(Exception):
    pass


def lin(c):
    s = D(c) / 255
    return s / D('12.92') if s <= D('0.04045') else ((s + TOE) / D('1.055')) ** D('2.4')


def enc(y):
    return y * D('12.92') if y <= D('0.0031308') else D('1.055') * y ** (1 / D('2.4')) - TOE


def grey(rgb):
    return enc(sum(w * lin(c) for w, c in zip(WCAG, rgb)))


def whole(x, edge=EDGE):
    """x rounded down, unless it lies on the edge."""
    if abs(x - x.to_integral_value()) < edge:
        raise Ambiguous
    return int(x.to_integral_value(rounding='ROUND_FLOOR'))


# ---- the means
def colour_at(picture, x, y):
    found = picture['ground']
    for bx, by, bw, bh, *rgb in picture['boxes']:
        if bx <= x < bx + bw and by <= y < by + bh:
            found = rgb
    return found


def means(picture):
    width, height = picture['width'], picture['height']
    long, short = max(width, height), min(width, height)
    more = min(40, long)
    fewer = min(max((F(40 * short, long) + F(1, 2)).__floor__(), 1), short)
    columns, rows = (more, fewer) if width >= height else (fewer, more)
    sums = {}
    for row in range(rows):
        for column in range(columns):
            total = [0, 0, 0, 0]
            for y in range(row * height // rows, (row + 1) * height // rows):
                for x in range(column * width // columns, (column + 1) * width // columns):
                    r, g, b = colour_at(picture, x, y)
                    weight = 256 - max(0, (54 * r + 183 * g + 19 * b) // 256 - 128) * 227 // 128
                    for i, c in enumerate((r, g, b, 1)):
                        total[i] += c * weight
            sums[column, row] = total
    cells = {}
    for row in range(rows):
        for column in range(columns):
            total = [0, 0, 0, 0]
            for dy, down in ((-1, 1), (0, 2), (1, 1)):
                for dx, across in ((-1, 1), (0, 2), (1, 1)):
                    at = sums[min(max(column + dx, 0), columns - 1), min(max(row + dy, 0), rows - 1)]
                    for i in range(4):
                        total[i] += at[i] * down * across
            rgb = [(F(total[i], total[3]) + F(1, 2)).__floor__() for i in range(3)]
            cells[column, row] = rgb + [whole(grey(rgb) * 255 + D('0.5'), D('1e-9')) if any(rgb) else 0]
    return columns, rows, cells


def around(columns, rows, cells, part, size, at):
    """What lies around the pixel `at` of a cut of `size` that shows `part`."""
    where = []
    for start, length, count, cell, n in ((F(part[0]), F(part[2]), size[0], at[0], columns), (F(part[1]), F(part[3]), size[1], at[1], rows)):
        place = min(max((start + (cell + F(1, 2)) * length / count) * n - F(1, 2), F(0)), F(n - 1))
        first = place.__floor__()
        share = (place - first) * 256 + F(1, 2)
        if share.denominator == 1 and share != F(1, 2) or abs(share - round(share)) < F(1, 10 ** 7) and share.denominator != 1:
            raise Ambiguous
        where.append((first, min(first + 1, n - 1), share.__floor__()))
    (l, r, tx), (t, b, ty) = where
    return [((cells[l, t][i] * (256 - tx) + cells[r, t][i] * tx) * (256 - ty) + (cells[l, b][i] * (256 - tx) + cells[r, b][i] * tx) * ty + 32768) // 65536 for i in range(4)]


# ---- one pixel
def limit_of(scheme, tint, alpha, hold):
    weights = WCAG if scheme == 'dark' else LUMA
    limit = (D(hold) - D(alpha) * sum(D(t) * w for t, w in zip(tint, weights))) / (1 - D(alpha)) / 255
    if scheme == 'dark':
        return None if limit >= 1 else max(limit, D(0))
    return None if limit <= 0 else min(limit, D(1))


def scaled(limit, pixel):
    """The pixel scaled down to the limit, as dark glass holds it where nothing is known of what lies around."""
    have = grey(pixel)
    if abs(have - limit) < D('1e-9'):
        raise Ambiguous
    if have <= limit:
        return list(pixel)
    return [whole(c * limit / have, D('1e-6')) if c and limit else 0 for c in pixel]


def held(scheme, tint, alpha, hold, pixel, near):
    limit = limit_of(scheme, tint, alpha, hold)
    if limit is None:
        return list(pixel)
    if scheme == 'light':
        luma = sum(w * c for w, c in zip(LUMA, pixel)) / 255
        if abs(luma - limit) < D('1e-7'):
            raise Ambiguous
        if luma >= limit:
            return list(pixel)
        part = (limit - luma) / (1 - luma)
        return [c if c == 255 else min(255, whole(c + (255 - c) * part, D('1e-6')) + 1) for c in pixel]
    if limit == 0:
        return scaled(limit, pixel)
    have = grey(pixel)
    if abs(have - limit) < NEAR:
        raise Ambiguous
    if have < limit:
        return list(pixel)
    over, lies = have / limit - 1, D(near[3]) / 255 / limit
    part = min(4 * over, D(1)) * min(lies, D(1))
    mixed = [c + (a - c) * part for c, a in zip(map(D, pixel), map(D, near))]
    top = max(mixed)
    deep = min(over, max(lies - 1, D(0)), D(2)) / 2
    rich = [c * (1 - deep * (1 - c / top)) for c in mixed]
    # A whole number needs no rounding and is the same everywhere; one half on the way to the next is not.
    near_whole = [int(c) if c == c.to_integral_value() else whole(c + D('0.5'), D('1e-6')) for c in rich]
    k = (limit + TOE) / (grey(near_whole) + TOE)
    out = []
    for c in rich:
        v = (c + 255 * TOE) * k - 255 * TOE
        out.append(0 if v <= -EDGE else 255 if v >= 255 + EDGE else whole(v))
    return scaled(limit, out) if grey(out) > limit else out


table = json.loads(STEPS.read_text(encoding='utf-8'))
rng = random.Random(2027)
left_out = 0

PICTURES = [
    {'name': 'a pale sun in an orange glow over dark hills', 'width': 96, 'height': 60, 'ground': [70, 40, 80],
     'boxes': [[16, 6, 48, 34, 224, 140, 84], [36, 16, 9, 9, 255, 236, 200], [0, 40, 96, 20, 24, 12, 40]]},
    {'name': 'a cloud on a blue sky, on a display that stands upright', 'width': 45, 'height': 83, 'ground': [60, 120, 200],
     'boxes': [[4, 20, 36, 30, 252, 252, 252], [30, 60, 5, 5, 250, 250, 250]]},
    {'name': 'fewer pixels than means', 'width': 7, 'height': 4, 'ground': [10, 20, 30], 'boxes': [[2, 1, 3, 2, 255, 255, 255], [6, 0, 1, 4, 200, 30, 90]]},
    {'name': 'a line one pixel high', 'width': 130, 'height': 1, 'ground': [128, 128, 128], 'boxes': [[50, 0, 40, 1, 0, 255, 0]]},
]
out = {'means': [], 'cuts': [], 'pixels': []}
grids = []
for picture in PICTURES:
    columns, rows, cells = means(picture)
    grids.append((columns, rows, cells))
    chosen = sorted(cells) if len(cells) <= 40 else sorted({(0, 0), (columns - 1, 0), (0, rows - 1), (columns - 1, rows - 1), *(rng.choice(sorted(cells)) for _ in range(20))})
    out['means'].append({**picture, 'columns': columns, 'rows': rows, 'cells': [[c, r, *cells[c, r]] for c, r in chosen]})
for n, part, size in ((0, (0, 0, 1, 1), (31, 19)), (0, (0.25, 0.125, 0.5, 0.375), (23, 17)), (0, (-0.125, 0.75, 1.25, 0.5), (13, 9)), (1, (0, 0, 1, 1), (17, 29)), (1, (0.0625, 0.21875, 0.875, 0.0625), (40, 3)),
                      (2, (0, 0, 1, 1), (21, 9)), (3, (0.375, 0, 0.5, 1), (11, 3))):
    seen, tries = [], 0
    while len(seen) < 8 and tries < 200:
        tries += 1
        at = (rng.randrange(size[0]), rng.randrange(size[1]))
        try:
            found = [*at, *around(*grids[n], part, size, at)]
        except Ambiguous:
            left_out += 1
            continue
        if found not in seen:
            seen.append(found)
    out['cuts'].append({'picture': n, 'part': list(part), 'size': list(size), 'at': sorted(seen)})


def add(name, scheme, tint, alpha, hold, pixel, near):
    global left_out
    try:
        became = held(scheme, tint, alpha, hold, pixel, near)
    except Ambiguous:
        left_out += 1
        return
    out['pixels'].append({'name': name, 'scheme': scheme, 'tint': list(tint), 'alpha': alpha, 'hold': hold, 'in': list(pixel), 'around': list(near), 'out': became})


def with_grey(rgb):
    return [*rgb, int((grey(rgb) * 255 + D('0.5')).to_integral_value(rounding='ROUND_FLOOR')) if any(rgb) else 0]


def row(kind, scheme, surface, step):
    alpha, hold = table['steps'][kind][scheme][surface][step]
    assert hold is not None, (kind, scheme, surface, step)
    return table['tints'][scheme][surface], alpha, hold


PLACES = (
    ('a pale sun in an orange glow', (255, 236, 200), (224, 140, 84)), ('a pale sun over a violet dusk', (255, 226, 190), (150, 84, 110)),
    ('the middle of a white cloud', (252, 252, 252), (252, 252, 252)), ('the rim of a white cloud', (250, 251, 252), (150, 180, 220)),
    ('blue sky beside a cloud', (90, 150, 220), (170, 195, 230)), ('a white star on a black sky', (255, 255, 255), (6, 9, 20)),
    ('a pale lilac all over', (200, 186, 232), (202, 188, 233)), ('a pale lilac all over, again', (214, 190, 226), (210, 188, 229)), ('green leaves', (150, 250, 60), (110, 210, 50)),
    ('a red as strong as it can be', (255, 40, 30), (240, 60, 40)), ('yellow on black', (250, 210, 40), (0, 0, 0)), ('a dark hill', (40, 20, 60), (224, 140, 84)),
)
HELD = (('liquid', 'dark', 'bar', 'standard'), ('liquid', 'dark', 'panel', 'standard'), ('liquid', 'dark', 'shelf', 'standard'), ('liquid', 'dark', 'panel', 'clear'), ('frosted', 'dark', 'panel', 'thin'))
for label, pixel, near in PLACES:
    for kind, scheme, surface, step in HELD:
        add(f'{kind} {scheme} {surface} {step}: {label}', scheme, *row(kind, scheme, surface, step), pixel, with_grey(near))
# The App Grid at its lighter darkness, light glass (which does not ask what lies around), no limit, and a limit of nothing.
grid = table['grid']['less']
for label, pixel, near in PLACES[:6]:
    add(f'grid less: {label}', 'dark', table['tints']['dark']['panel'], grid['top'], grid['limit'], pixel, with_grey(near))
    add(f'liquid light panel standard: {label}', 'light', *row('liquid', 'light', 'panel', 'standard'), tuple(255 - c for c in pixel), with_grey(near))
    add(f'free, no limit: {label}', 'dark', (24, 27, 34), 0.25, 255, pixel, with_grey(near))
    add(f'free, a limit of nothing: {label}', 'dark', (24, 27, 34), 0.2, 5, pixel, with_grey(near))
# Greys just below and above the limit, where the decision is made, among something bright and something dark.
for kind, scheme, surface, step in HELD[:3]:
    made = row(kind, scheme, surface, step)
    at = int(limit_of(scheme, *made) * 255)
    for v in (at - 1, at, at + 1, at + 2, at + 12, at + 40):
        for near in ((230, 150, 90), (20, 30, 60)):
            add(f'{kind} {scheme} {surface} {step}: grey {v} against a limit of {float(limit_of(scheme, *made) * 255):.2f} among {near}', scheme, *made, (v, v, v), with_grey(near))
# And by chance.
for n in range(60):
    kind, scheme, surface, step = HELD[n % len(HELD)]
    pixel = tuple(min(255, rng.randrange(256) + 60) for _ in range(3))
    near = tuple(rng.randrange(256) for _ in range(3))
    add(f'{kind} {scheme} {surface} {step}: by chance {n}', scheme, *row(kind, scheme, surface, step), pixel, with_grey(near))

line = lambda c: '    ' + json.dumps(c, ensure_ascii=False, separators=(', ', ': '))
OUT.write_text('{\n' + ',\n'.join(f'  "{k}": [\n' + ',\n'.join(line(c) for c in v) + '\n  ]' for k, v in out.items()) + '\n}\n', encoding='utf-8', newline='\n')
changed = sum(1 for c in out['pixels'] if c['in'] != c['out'])
assert len({c['name'] for c in out['pixels']}) == len(out['pixels'])
print(f"{len(out['means'])} pictures, {len(out['cuts'])} cuts, {len(out['pixels'])} pixels ({changed} change) written to {OUT}; {left_out} left out as too near an edge")
