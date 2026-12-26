// The page Appearance and its small desktop, drawn with `svelte/server` (no screen, no `$effect`): what a card stands for, what the page does while
// Windows has transparency off, what the disc of the wallpaper says when the picture has no colour, and that the words of the rows of the menu bar
// and the dock that speak of this page are true. How it looks is seen in a browser; this holds what it says and does not draw wrong.

import { render } from 'svelte/server';
import { afterEach, describe, expect, it } from 'vitest';
import { paneStyle } from '../../lib/glass/steps';
import { initialState } from '../../lib/mock/data';
import { judgeBatch } from '../../lib/mock/settings';
import { findPlaces } from '../../lib/settings/find';
import { placeOf, placesOn } from '../../lib/settings/places';
import { changesFor, NAME_OF, SAY_OF, STYLE_NAMES, valuesOf } from '../../lib/settings/styles';
import { shell } from '../../lib/state.svelte';
import { t } from '../../lib/strings';
import type { AppInfo, GlassStep, Material, Scheme, ShellState } from '../../lib/types';
import Mini from './art/Mini.svelte';
import Appearance from './pages/Appearance.svelte';
import Foot from './parts/Foot.svelte';

afterEach(() => {
  shell.s = null;
});

function page(change: (s: ShellState) => void = () => {}): string {
  const s = initialState();
  change(s);
  shell.s = s;
  return render(Appearance, { props: { s, info: null } }).body;
}

const mini = (material: Material, step: GlassStep, scheme: Scheme, theme: Scheme = 'dark') =>
  render(Mini, { props: { material, step, schemes: { bar: scheme, menu: scheme, shelf: scheme }, theme } }).body;

/** The attributes of each tag with this name, as an object, in the order they come. */
function tags(html: string, name: string): Record<string, string>[] {
  return [...html.matchAll(new RegExp(`<${name}\\b([^>]*)>`, 'g'))].map((m) =>
    Object.fromEntries([...m[1]!.matchAll(/([\w:-]+)="([^"]*)"/g)].map((a) => [a[1]!, a[2]!])),
  );
}

describe('the page', () => {
  it('has a row for every setting it chooses', () => {
    const rows = placesOn('appearance');
    const body = page();
    const chosen = ['appearance.material', 'appearance.glass', 'appearance.accent', 'appearance.text', 'appearance.appIcons', 'appearance.motion'];
    for (const name of chosen) {
      expect(rows, name).toContain(name);
      expect(body, name).toContain(`data-at="${name}"`);
    }
  });

  it('puts the two kinds of glass first, Liquid before Frosted, then the five strengths, in the order of the table', () => {
    const body = page();
    const at = (word: string) => body.indexOf(`>${word}</span>`);
    expect(at('Liquid')).toBeGreaterThan(-1);
    expect(at('Liquid')).toBeLessThan(at('Frosted'));
    expect(at('Frosted')).toBeLessThan(at('Clear'));
    const order = ['Clear', 'Thin', 'Standard', 'Dense', 'Solid'].map(at);
    expect(order).toEqual([...order].sort((a, b) => a - b));
    expect(at('Solid')).toBeLessThan(at('Accent color') === -1 ? body.length : body.indexOf('Accent color'));
  });

  it('draws a small desktop in each of the sixteen cards (six styles and ten choices of glass and colors), and each of them has its own ids, so that no card borrows the glass of another', () => {
    const body = page();
    const minis = tags(body, 'svg').filter((svg) => svg.viewBox === '0 0 100 70');
    expect(minis).toHaveLength(16);
    const named = ['linearGradient', 'clipPath', 'filter', 'mask', 'g'].flatMap((name) => tags(body, name));
    const ids = named.map((one) => one.id).filter(Boolean);
    expect(ids.length).toBeGreaterThan(60);
    expect(new Set(ids).size).toBe(ids.length);
  });

  it('defines the filters of the glass once for the whole page, and every small desktop refers to one of them and draws none of its own', () => {
    const body = page();
    const defined = tags(body, 'filter').map((one) => one.id!);
    expect(defined.length).toBeGreaterThan(0);
    expect(new Set(defined).size).toBe(defined.length);
    // Sixteen desktops with three pieces of glass each would have drawn up to forty-eight of their own.
    expect(defined.length).toBeLessThan(30);
    const used = [...body.matchAll(/filter="url\(#([^)]+)\)"/g)].map((m) => m[1]!);
    expect(used.length).toBeGreaterThan(defined.length);
    for (const id of new Set(used)) expect(defined, id).toContain(id);
  });

  it('draws the colours that Windows and the wallpaper have now in their discs, and the Windows accent in the row of Windows', () => {
    const body = page((s) => {
      s.appearance.windowsAccent = '#0078d4';
      s.appearance.wallpaperAccent = '#c9507f';
    });
    expect(body).toMatch(/class="disc[^"]*"[^>]*style="background-color: #0078d4/);
    expect(body).toMatch(/class="disc[^"]*"[^>]*style="background-color: #c9507f/);
    expect(body).toContain('style="background: #0078d4;"');
    expect(body).not.toMatch(/class="none[ "]/);
    expect(body).toContain(t('appearance.accent.note'));
  });

  it('says so in the disc and the note when the wallpaper has no colour, and has no colour in the disc', () => {
    const body = page((s) => {
      s.appearance.wallpaperAccent = null;
    });
    expect(body).toMatch(/class="none[ "]/);
    expect(body).toContain(t('appearance.accent.none'));
    expect(body).not.toContain(t('appearance.accent.note'));
    expect(body.match(/class="disc plain[^"]*"/g)).toHaveLength(1);
  });

  it('says what Windows says about animations now', () => {
    expect(page()).toContain(t('appearance.motion.on'));
    expect(page((s) => (s.appearance.windowsReduceMotion = true))).toContain(t('appearance.motion.off'));
  });

  it('says in the row of Windows whether Windows has animations, and not that they are off because the person chose fewer', () => {
    const value = (body: string) => /data-at="windows\.motion"[\s\S]*?<span class="value[^"]*">([^<]*)</.exec(body)?.[1];
    expect(value(page())).toBe(t('hub.on'));
    const fewer = (s: ShellState) => {
      s.settings.appearance.motion = 'fewer';
      s.appearance.reduceMotion = true;
    };
    expect(value(page(fewer))).toBe(t('hub.on'));
    expect(value(page((s) => (s.appearance.windowsReduceMotion = s.appearance.reduceMotion = true)))).toBe(t('hub.off'));
  });

  it('keeps the choice of the person over the choice in force: the card that is checked is the setting, not what the core made of it', () => {
    const body = page((s) => {
      s.settings.appearance.glass = 'dense';
      s.settings.appearance.material = 'frosted';
      s.settings.appearance.accent = 'teal';
      s.settings.appearance.text = 'dark';
      s.appearance.accent = '#123456';
    });
    const checked = [...body.matchAll(/aria-checked="true"[^>]*>[\s\S]*?<span class="name[^"]*">([^<]*)<\/span>/g)].map((m) => m[1]);
    expect(checked).toEqual(expect.arrayContaining(['Frosted', 'Dense', 'Teal', 'Dark']));
  });
});

describe('while Windows has transparency off', () => {
  const off = (s: ShellState) => {
    s.appearance.reduceTransparency = true;
  };

  it('cannot choose a strength: its cards are in a fieldset that is disabled, which disables every button in it, and it says why', () => {
    const body = page(off);
    expect(body).toMatch(/<fieldset class="steps[^"]*" role="none" disabled/);
    expect(body).toContain(t('appearance.strength.off'));
    expect(body).not.toContain(t('appearance.strength.note'));
    // The kind of glass says so too, since nothing it does can be seen.
    expect(body).toContain(t('appearance.material.off'));
    expect(body).not.toContain(t('appearance.material.note'));
  });

  it('offers a button that opens the page of Windows where transparency is switched on again, in a row of its own', () => {
    const body = page(off);
    expect(body.match(/data-at="windows\.transparencyOff"/g)).toHaveLength(1);
    expect(body).toContain(t('appearance.transparencyOff.title'));
  });

  it('is as it was while Windows has transparency on: the strength can be chosen, the note says what it does, and there is no such button', () => {
    const body = page();
    expect(body).not.toMatch(/<fieldset[^>]*disabled/);
    expect(body).toContain(t('appearance.strength.note'));
    expect(body).toContain(t('appearance.material.note'));
    expect(body).not.toContain('windows.transparencyOff');
  });

  it('leaves the kind of glass and the rest to the person: only the strength is switched off', () => {
    const body = page(off);
    const before = body.slice(0, body.indexOf('<fieldset'));
    expect(before).toContain('data-at="appearance.material"');
    expect(body.slice(body.indexOf('</fieldset>'))).toContain('data-at="appearance.accent"');
  });
});

describe('the rows of the menu bar and the dock that speak of this page', () => {
  it('name the row and the page as they are: Strength, on Appearance', () => {
    const strength = t(placeOf('appearance.glass')!.title);
    const pageName = t('settings.appearance');
    for (const name of ['bar.glass', 'dock.glass']) {
      const note = t(placeOf(name)!.note as 'settings.barGlass.note');
      expect(note, name).toContain(strength);
      expect(note, name).toContain(pageName);
      expect(note, name).toContain(t('settings.glass.same'));
    }
  });

  it('is told of "Same as everything" only where the choice is there', () => {
    expect(Object.keys(placeOf('appearance.glass')!.choices!)).not.toContain('same');
    expect(Object.keys(placeOf('bar.glass')!.choices!)).toContain('same');
  });
});

describe('finding the rows', () => {
  const found = (text: string, change: (s: ShellState) => void = () => {}) => {
    const s = initialState();
    change(s);
    return findPlaces(text, s, null).map((one) => one.name);
  };

  it.each([
    ['liquid glass', 'appearance.material'],
    ['frosted', 'appearance.material'],
    ['make it see through', 'appearance.glass'],
    ['glass strength', 'appearance.glass'],
    ['accent color', 'appearance.accent'],
    ['change the accent to green', 'appearance.accent'],
    ['teal', 'appearance.accent'],
    ['light text on glass', 'appearance.text'],
    ['animations', 'appearance.motion'],
    ['reduce motion', 'appearance.motion'],
  ])('answers "%s" with the row %s among the first three', (text, name) => {
    expect(found(text).slice(0, 3), text).toContain(name);
  });

  it('puts the row of WowOS before the row of Windows where both are about the accent', () => {
    expect(found('accent color')[0]).toBe('appearance.accent');
  });

  it('finds the button for transparency only while Windows has it off', () => {
    expect(found('turn on transparency')).not.toContain('windows.transparencyOff');
    expect(found('turn on transparency', (s) => (s.appearance.reduceTransparency = true))).toContain('windows.transparencyOff');
  });
});

describe('the small desktop', () => {
  const pieces = (html: string) => tags(html, 'g').filter((g) => g['data-scheme'] !== undefined);

  it('has three pieces of glass, each in the scheme it is given, with the tints of the table for that step, kind and surface', () => {
    for (const material of ['liquid', 'frosted'] as const) {
      for (const step of ['clear', 'thin', 'standard', 'dense'] as const) {
        for (const scheme of ['dark', 'light'] as const) {
          const found = pieces(mini(material, step, scheme));
          expect(found, `${material} ${step} ${scheme}`).toHaveLength(3);
          for (const piece of found) {
            expect(piece['data-scheme']).toBe(scheme);
            expect(piece['data-material']).toBe(material);
            expect(piece['data-glass']).toBe(step);
            // The attribute is HTML: `/` is written as it is, `&` would be written as `&amp;`.
            const style = paneStyle({ scheme, material, step });
            for (const [name, value] of Object.entries(style)) expect(piece.style, `${material} ${step} ${scheme} ${name}`).toContain(`${name}:${value}`);
          }
        }
      }
    }
  });

  it('has the numbers that make liquid glass what it is: the tint of its step, and, for frosted, today\'s', () => {
    const liquid = pieces(mini('liquid', 'standard', 'dark')).map((piece) => piece.style);
    expect(liquid[1]).toContain('--panel-tint:rgb(34 37 45 / 0.46)');
    const frosted = pieces(mini('frosted', 'standard', 'dark')).map((piece) => piece.style);
    expect(frosted[1]).toContain('--panel-tint:rgb(34 37 45 / 0.84)');
    expect(frosted[0]).toContain('--bar-tint:rgb(24 27 34 / 0.64)');
    expect(frosted[2]).toContain('--glass-tint:rgb(24 27 34 / 0.44)');
  });

  it('blurs the picture under frosted glass hard and under liquid glass hardly at all, and bends the rim of liquid glass only', () => {
    const frosted = mini('frosted', 'standard', 'dark');
    const liquid = mini('liquid', 'standard', 'dark');
    expect(tags(frosted, 'feGaussianBlur').every((blur) => Number(blur.stdDeviation) > 2)).toBe(true);
    expect(tags(liquid, 'feGaussianBlur').every((blur) => Number(blur.stdDeviation) < 0.5)).toBe(true);
    expect(tags(frosted, 'mask')).toHaveLength(0);
    // The menu and the shelf have an edge that bends; the bar, which is only a strip along the top, has none.
    expect(tags(liquid, 'mask')).toHaveLength(2);
    expect(tags(liquid, 'feColorMatrix').some((m) => m.type === 'saturate' && m.values === '1.18')).toBe(true);
    expect(tags(frosted, 'feColorMatrix').some((m) => m.type === 'saturate')).toBe(false);
  });

  it('holds the picture under the glass to the limit where the table has one: clear and thin of both kinds, and liquid at every step but solid', () => {
    const matrices = (html: string) => tags(html, 'feColorMatrix').filter((m) => m.type === 'matrix').length;
    expect(matrices(mini('liquid', 'clear', 'dark'))).toBe(3);
    expect(matrices(mini('frosted', 'clear', 'dark'))).toBe(3);
    expect(matrices(mini('liquid', 'standard', 'light'))).toBe(3);
    // Frosted at the usual strength and denser is never held: its picture is as it always was.
    expect(matrices(mini('frosted', 'standard', 'dark'))).toBe(0);
    expect(matrices(mini('frosted', 'dense', 'light'))).toBe(0);
  });

  it('brings the bright parts down on dark glass and the dark parts up on light glass', () => {
    const scales = (html: string) => tags(html, 'feColorMatrix').filter((m) => m.type === 'matrix').map((m) => m.values!.split(/\s+/).map(Number));
    for (const [scale, , , , lift] of scales(mini('liquid', 'clear', 'dark'))) {
      expect(scale).toBeLessThan(1);
      expect(lift).toBe(0);
    }
    const light = scales(mini('liquid', 'clear', 'light', 'light'));
    for (const [scale, , , , lift] of light) {
      expect(lift).toBeGreaterThanOrEqual(0);
      expect(scale! + lift!).toBeCloseTo(1, 6);
    }
    // The menu lies over waves that are darker than light glass at this step lets through, so it is lifted.
    expect(light.some(([, , , , lift]) => lift! > 0)).toBe(true);
  });

  it('draws solid glass flat: no picture under it, no filter, the solid colours of its scheme', () => {
    const body = mini('liquid', 'solid', 'dark');
    expect(tags(body, 'filter')).toHaveLength(0);
    expect(tags(body, 'mask')).toHaveLength(0);
    expect(body).toMatch(/class="panel-solid[ "]/);
    expect(body).toMatch(/class="glass-solid[ "]/);
    expect(body).not.toContain('tint-panel');
    // A kind of glass means nothing when it is solid, so the glass of the two is the same (the chosen row keeps the light that liquid glass gives it).
    const flat = (html: string) => tags(html, 'rect').map(({ style: _light, ...rest }) => rest);
    expect(flat(mini('frosted', 'solid', 'dark'))).toEqual(flat(mini('liquid', 'solid', 'dark')));
  });

  it('puts the wallpaper of the page behind it and its chosen row in the accent, whichever glass it is: the page is dark by night and light by day', () => {
    expect(mini('liquid', 'standard', 'dark', 'dark')).toContain('#1b1236');
    expect(mini('liquid', 'standard', 'dark', 'light')).toContain('#f7f9fd');
    for (const theme of ['dark', 'light'] as const) {
      const body = mini('liquid', 'standard', 'dark', theme);
      expect(body).toMatch(/class="chosen[ "]/);
      expect(body).toMatch(/class="on-accent[ "]/);
    }
  });

  it('writes no colour of the accent itself: it comes from the tokens that app.css makes for the scheme of each piece', () => {
    expect(mini('liquid', 'standard', 'dark')).not.toMatch(/#2a6fe0/i);
  });
});

describe('the styles at the top of the page', () => {
  /** The cards of the style row, in order, each with its name and whether it is the one checked. */
  const cards = (body: string) => {
    const row = body.slice(body.indexOf('data-at="appearance.styles"'), body.indexOf('data-at="appearance.styleWallpaper"'));
    return [...row.matchAll(/aria-checked="(true|false)"[\s\S]*?<span class="name[^"]*">([^<]*)<\/span>/g)].map((m) => ({ name: m[2]!, on: m[1] === 'true' }));
  };

  /** The page with a style in force, or with it and then one value moved by hand. */
  const styled = (style: (typeof STYLE_NAMES)[number], hand: [string, unknown][] = []) =>
    page((s) => {
      s.settings = judgeBatch(s.settings, [...changesFor(style, { also: false, offered: [] }), ...hand.map(([path, value]) => ({ path, value }))]);
    });

  it('stand before everything else on the page, in the order of the styles, then the tick and the Undo of the style', () => {
    const body = page();
    const at = (name: string) => body.indexOf(`data-at="${name}"`);
    expect(at('appearance.styles')).toBeGreaterThan(-1);
    expect(at('appearance.styles')).toBeLessThan(at('appearance.styleWallpaper'));
    expect(at('appearance.styleWallpaper')).toBeLessThan(at('appearance.styleUndo'));
    expect(at('appearance.styleUndo')).toBeLessThan(at('appearance.material'));
    expect(cards(body).map((card) => card.name)).toEqual(['As It Comes', 'Clear Day', 'Ink', 'Paper', 'Quiet', 'Large']);
  });

  it('has a row for each of the three places the index has for them, and for no place the index does not have', () => {
    for (const name of ['appearance.styles', 'appearance.styleWallpaper', 'appearance.styleUndo']) {
      expect(placesOn('appearance'), name).toContain(name);
      expect(page().match(new RegExp(`data-at="${name}"`, 'g')), name).toHaveLength(1);
    }
  });

  it('checks As It Comes over the usual settings, and each style once it is in force', () => {
    expect(cards(page()).filter((card) => card.on).map((card) => card.name)).toEqual(['As It Comes']);
    for (const style of STYLE_NAMES) {
      const on = cards(styled(style)).filter((card) => card.on);
      expect(on, style).toHaveLength(1);
      expect(on[0]!.name, style).toBe(t(NAME_OF[style]));
    }
  });

  it('checks none once a value of the list has been moved, and still the style when only the wallpaper was', () => {
    expect(cards(styled('ink', [['dock.size', 61]])).filter((card) => card.on)).toEqual([]);
    expect(cards(styled('ink', [['wallpaper.design', 'silk']])).filter((card) => card.on).map((card) => card.name)).toEqual(['Ink']);
  });

  it('says what each card is for a screen reader, in the same words whatever is checked', () => {
    const body = page();
    for (const style of STYLE_NAMES) expect(body).toContain(t(SAY_OF[style]));
  });

  it('starts with the tick for the wallpaper off, and with Undo off while there is nothing to take back', () => {
    const body = page();
    expect(body).toMatch(/data-at="appearance.styleWallpaper"[\s\S]*?role="switch" aria-checked="false"/);
    expect(body).toMatch(/id="row-appearance-styleUndo-do"[^>]*disabled/);
  });

  it('turns Undo on while the core has a style to take back, and not for a reset or a file', () => {
    const undoOf = (what: 'style' | 'reset' | 'file') => {
      const s = initialState();
      shell.s = s;
      const info = { undo: { what, names: ['dock.size'] } } as AppInfo;
      return render(Appearance, { props: { s, info } }).body;
    };
    expect(undoOf('style')).not.toMatch(/id="row-appearance-styleUndo-do"[^>]*disabled/);
    expect(undoOf('reset')).toMatch(/id="row-appearance-styleUndo-do"[^>]*disabled/);
    expect(undoOf('file')).toMatch(/id="row-appearance-styleUndo-do"[^>]*disabled/);
  });

  it('draws each card from its own values: the style that has a bigger dock draws a bigger one', () => {
    const body = page();
    const row = body.slice(body.indexOf('data-at="appearance.styles"'), body.indexOf('data-at="appearance.styleWallpaper"'));
    expect(valuesOf('large')['dock.size']).toBeGreaterThan(valuesOf('asItComes')['dock.size'] as number);
    expect(row.match(/<svg[^>]*viewBox="0 0 100 70"/g)).toHaveLength(6);
  });
});

describe('the foot of the page, where a style has an Undo of its own', () => {
  const foot = (page: 'appearance' | 'dock', what: 'style' | 'reset' | 'file') => {
    const s = initialState();
    const info = { undo: { what, names: ['dock.size'] } } as AppInfo;
    return render(Foot, { props: { page, s, info } }).body;
  };

  it('does not offer a second Undo on Appearance for a style, since the cards have one', () => {
    expect(foot('appearance', 'style')).not.toContain(t('settings.style.was'));
    expect(foot('appearance', 'style')).not.toContain(t('settings.undo'));
  });

  it('offers Undo for a style on every other page, saying that a style was applied', () => {
    const body = foot('dock', 'style');
    expect(body).toContain(t('settings.style.was'));
    expect(body).toContain(t('settings.undo'));
  });

  it('keeps its own Undo on Appearance for a reset and for a file, which the cards know nothing of', () => {
    expect(foot('appearance', 'reset')).toContain(t('settings.undo'));
    expect(foot('appearance', 'file')).toContain(t('settings.file.was'));
  });
});

describe('the small desktop of a whole style', () => {
  const styled = (props: Record<string, unknown>) =>
    render(Mini, { props: { material: 'liquid', step: 'standard', schemes: { bar: 'dark', menu: 'dark', shelf: 'dark' }, theme: 'dark', ...props } }).body;
  const pieces = (html: string) => tags(html, 'g').filter((g) => g['data-scheme'] !== undefined);

  it('is the usual desktop when it is given none of the rest: three pieces of glass, all of the same strength', () => {
    const found = pieces(styled({}));
    expect(found).toHaveLength(3);
    expect(found.every((piece) => piece['data-glass'] === 'standard')).toBe(true);
  });

  it('draws the menu bar in two pieces, as long as the menus and as long as the symbols, when it is the rounded one', () => {
    expect(pieces(styled({ bar: { look: 'rounded', height: 28 } }))).toHaveLength(4);
    expect(pieces(styled({ bar: { look: 'full', height: 28 } }))).toHaveLength(3);
  });

  it('draws no shelf for the dock that has none, and keeps the icons', () => {
    const bare = styled({ dock: { size: 48, shelf: 'none', edgeGap: 6, roundness: 32, spacing: 1 } });
    expect(pieces(bare)).toHaveLength(2);
    expect(bare).toContain('#e8484c');
  });

  it('gives a piece a strength of its own and leaves the others at the strength of the card', () => {
    const found = pieces(styled({ steps: { shelf: 'thin' } }));
    expect(found.map((piece) => piece['data-glass'])).toEqual(['standard', 'standard', 'thin']);
  });

  it('puts the accent of a style on the drawing as the four tokens, and none when it has no accent of its own', () => {
    const accents = { dark: { colour: '#aabbcc', text: '#001122' }, light: { colour: '#112233', text: '#ffeedd' } };
    const style = tags(styled({ accents }), 'svg')[0]!.style!;
    expect(style).toContain('--accent-dark: #aabbcc');
    expect(style).toContain('--accent-fg-light: #ffeedd');
    expect(tags(styled({}), 'svg')[0]!.style).toBeUndefined();
  });

  it('makes a bigger dock bigger and a taller bar taller, in the same drawing', () => {
    const width = (html: string) => Number(/<rect class="tint-shelf[^"]*"[^>]*width="([\d.]+)"/.exec(html)?.[1]);
    const small = styled({ dock: { size: 32, shelf: 'free', edgeGap: 6, roundness: 32, spacing: 1 } });
    const large = styled({ dock: { size: 72, shelf: 'free', edgeGap: 6, roundness: 32, spacing: 1 } });
    expect(width(large)).toBeGreaterThan(width(small));
    const high = (html: string) => Number(/<rect class="tint-bar[^"]*"[^>]*height="([\d.]+)"/.exec(html)?.[1]);
    expect(high(styled({ bar: { look: 'full', height: 34 } }))).toBeGreaterThan(high(styled({ bar: { look: 'full', height: 28 } })));
  });
});
