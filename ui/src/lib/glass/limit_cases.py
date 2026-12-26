"""Writes crates/wowos-shell/src/glass_limit_cases.json: python -I limit_cases.py <that file> [<glass_steps.json>]

The cases that hold the limit of the glass (limit.ts in the pages, glass_steps.rs in the core) to the same whole numbers. They are made from the
definition below, but not with the arithmetic of the pages or the core: every sum here is done in exact decimal numbers with 60 digits, and a case
whose result lies within a millionth of the edge of a whole number, or whose pixel lies within a ten-millionth of the limit, is left out. So no
machine, no language and no way of writing `x ** 2.4` can give another answer than the one in the file.

The definition, for one pixel (r, g, b) of the picture, with `grey` the red, green and blue of the tint added with the weights of WCAG
luminance (dark) or luma (light), and `limit = (hold - alpha * grey) / (1 - alpha) / 255`:
  dark: have = the luminance of the pixel written as sRGB again; above the limit when have > limit; each channel becomes floor(c * limit / have).
  light: luma = (0.299 r + 0.587 g + 0.114 b) / 255; below the limit when luma < limit; part = (limit - luma) / (1 - luma);
         each channel becomes ceil(c + (255 - c) * part), but not more than 255.
Pixels that are not beyond the limit stay as they are. No limit at all (dark: limit of 1 or more; light: limit of 0 or less) leaves every pixel as it is.
"""
import json, pathlib, random, sys
from decimal import Decimal as D, getcontext

getcontext().prec = 60
HERE = pathlib.Path(__file__).resolve().parent
OUT = pathlib.Path(sys.argv[1]).resolve()
STEPS = pathlib.Path(sys.argv[2]) if len(sys.argv) > 2 else HERE.parents[3] / 'crates' / 'wowos-shell' / 'src' / 'glass_steps.json'

WCAG = (D('0.2126'), D('0.7152'), D('0.0722'))
LUMA = (D('0.299'), D('0.587'), D('0.114'))
EDGE = D('1e-6')   # How near to a whole number a result may be before the case is left out.
NEAR = D('1e-7')   # How near to the limit a pixel may be before the case is left out.


def lin(c):
    s = D(c) / 255
    return s / D('12.92') if s <= D('0.04045') else ((s + D('0.055')) / D('1.055')) ** D('2.4')


def enc(y):
    return y * D('12.92') if y <= D('0.0031308') else D('1.055') * y ** (1 / D('2.4')) - D('0.055')


def limit_of(scheme, tint, alpha, hold):
    """The limit from 0 to 1, or None when there is none."""
    weights = WCAG if scheme == 'dark' else LUMA
    grey = sum(D(t) * w for t, w in zip(tint, weights))
    limit = (D(hold) - D(alpha) * grey) / (1 - D(alpha)) / 255
    if scheme == 'dark':
        return None if limit >= 1 else max(limit, D(0))
    return None if limit <= 0 else min(limit, D(1))


def apart(x):
    """How far x is from the nearest whole number."""
    return abs(x - x.to_integral_value())


class Ambiguous(Exception):
    pass


def held(scheme, tint, alpha, hold, pixel):
    """The pixel after the limit, in exact numbers. Raises Ambiguous where a float could round the other way."""
    limit = limit_of(scheme, tint, alpha, hold)
    if limit is None:
        return list(pixel)
    if scheme == 'dark':
        have = enc(sum(w * lin(c) for w, c in zip(WCAG, pixel)))
        if abs(have - limit) < NEAR:
            raise Ambiguous('on the limit')
        if have <= limit:
            return list(pixel)
        k = limit / have
        out = []
        for c in pixel:
            v = c * k
            # A channel of 0, or a limit of 0, gives 0 in any arithmetic.
            if c and k and apart(v) < EDGE:
                raise Ambiguous('on a whole number')
            out.append(int(v.to_integral_value(rounding='ROUND_FLOOR')))
        return out
    luma = sum(w * c for w, c in zip(LUMA, pixel)) / 255
    if abs(luma - limit) < NEAR:
        raise Ambiguous('on the limit')
    if luma >= limit:
        return list(pixel)
    part = (limit - luma) / (1 - luma)
    out = []
    for c in pixel:
        v = c + (255 - c) * part
        # A channel of 255 stays 255 in any arithmetic.
        if c < 255 and apart(v) < EDGE:
            raise Ambiguous('on a whole number')
        out.append(min(255, int(v.to_integral_value(rounding='ROUND_CEILING'))))
    return out


table = json.loads(STEPS.read_text(encoding='utf-8'))
cases, left_out = [], 0


def add(name, scheme, tint, alpha, hold, pixel):
    global left_out
    try:
        out = held(scheme, tint, alpha, hold, pixel)
    except Ambiguous:
        left_out += 1
        return False
    cases.append({'name': name, 'scheme': scheme, 'tint': list(tint), 'alpha': alpha, 'hold': hold, 'in': list(pixel), 'out': out})
    return True


CUBE = [(r, g, b) for r in (0, 255) for g in (0, 255) for b in (0, 255)]
rng = random.Random(2026)


def row(kind, scheme, surface, step):
    """One held row of the table: (tint, alpha, hold)."""
    tint = table['tints'][scheme][surface]
    alpha, hold = table['steps'][kind][scheme][surface][step]
    assert hold is not None, (kind, scheme, surface, step)
    return tint, alpha, hold


def grey_cases(label, scheme, tint, alpha, hold):
    """Greys just below and just above the limit, where the decision is made: the pixel stays, or is brought down (or up) to the limit."""
    limit = limit_of(scheme, tint, alpha, hold)
    at = int((limit * 255).to_integral_value(rounding='ROUND_FLOOR'))
    for v in (at - 1, at, at + 1, at + 10):
        add(f'{label}: grey {v} against a limit of {float(limit * 255):.2f}', scheme, tint, alpha, hold, (v, v, v))


# 1. The corners of the colour cube, on four held steps of the table that between them have both kinds of glass, both schemes and all three
#    surfaces. Black and white are among them: the pixels where nothing happens, and where the most does.
for kind, scheme, surface, step in (('liquid', 'dark', 'bar', 'clear'), ('liquid', 'light', 'panel', 'standard'), ('frosted', 'dark', 'panel', 'thin'), ('frosted', 'light', 'shelf', 'clear')):
    tint, alpha, hold = row(kind, scheme, surface, step)
    for pixel in CUBE:
        add(f'{kind} {scheme} {surface} {step}: corner {pixel}', scheme, tint, alpha, hold, pixel)

# 2. Greys just below and above the limit, on six held steps.
for kind, scheme, surface, step in (('liquid', 'dark', 'bar', 'clear'), ('liquid', 'dark', 'shelf', 'standard'), ('liquid', 'light', 'panel', 'clear'),
                                    ('liquid', 'light', 'shelf', 'dense'), ('frosted', 'dark', 'bar', 'clear'), ('frosted', 'light', 'bar', 'thin')):
    grey_cases(f'{kind} {scheme} {surface} {step}', scheme, *row(kind, scheme, surface, step))

# 3. Colours that a wallpaper is likely to have, and some chosen at random, on steps of every surface.
for label, pixel in (('saturated red', (230, 20, 20)), ('bright yellow', (250, 230, 10)), ('pale pink', (250, 205, 215)), ('deep blue', (20, 30, 160))):
    for kind, scheme, surface, step in (('liquid', 'dark', 'bar', 'clear'), ('liquid', 'light', 'panel', 'clear'), ('frosted', 'dark', 'panel', 'clear')):
        add(f'{kind} {scheme} {surface} {step}: {label}', scheme, *row(kind, scheme, surface, step), pixel)
for kind, scheme, surface, step in (('liquid', 'dark', 'shelf', 'dense'), ('liquid', 'light', 'bar', 'dense'), ('frosted', 'light', 'panel', 'thin'), ('frosted', 'dark', 'shelf', 'clear')):
    for _ in range(2):
        pixel = tuple(rng.randrange(256) for _ in range(3))
        add(f'{kind} {scheme} {surface} {step}: random colour {pixel}', scheme, *row(kind, scheme, surface, step), pixel)

# 4. Tints and strengths that are not in the table, so that the formula is held and not only these rows: a grey tint, a strong one, one that
#    leaves nothing to limit, and one that limits everything.
FREE = (
    ('dark', (10, 20, 30), 0.5, 100),
    ('dark', (0, 0, 0), 0.1, 60),
    ('dark', (255, 255, 255), 0.3, 200),
    ('dark', (24, 27, 34), 0.25, 255),   # The hold is above everything the tint and the picture can reach: no limit.
    ('dark', (24, 27, 34), 0.2, 5),      # The tint alone is brighter than the hold: the limit is zero and every pixel goes black.
    ('light', (250, 251, 253), 0.1, 90),
    ('light', (200, 200, 200), 0.5, 220),
    ('light', (250, 251, 253), 0.3, 5),  # The hold is below the tint's own grey: no limit.
)
for scheme, tint, alpha, hold in FREE:
    for pixel in ((255, 255, 255), (200, 60, 90), (17, 230, 140)):
        add(f'free {scheme} tint {tint} alpha {alpha} hold {hold}: {pixel}', scheme, tint, alpha, hold, pixel)

# The same name twice would hide a case that was meant: make every one different.
seen = {}
for case in cases:
    n = seen.get(case['name'], 0)
    seen[case['name']] = n + 1
    if n:
        case['name'] += f' (again {n})'

line = lambda c: '  ' + json.dumps(c, ensure_ascii=False, separators=(', ', ': '))
OUT.write_text('[\n' + ',\n'.join(line(c) for c in cases) + '\n]\n', encoding='utf-8', newline='\n')
changed = sum(1 for c in cases if c['in'] != c['out'])
print(f'{len(cases)} cases written to {OUT} ({changed} change the pixel, {len(cases) - changed} leave it); {left_out} left out as too near an edge')
