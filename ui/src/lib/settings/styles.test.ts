// The six styles against the table of settings and the stand-in's rules: every value a style gives is one the core takes (the stand-in refuses what
// the core refuses, `judgeBatch`), the style that is "as it comes" is the table's own values, the wallpaper of each style is one the painter has,
// and the page can tell which style is in force and when none is.

import { describe, expect, it } from 'vitest';
import { LOOKS } from '../dock/looks';
import { defaultSettings } from '../mock/data';
import { judgeBatch, valueOf as settingValue } from '../mock/settings';
import { mockDesigns } from '../mock/wallpaper';
import { t } from '../strings';
import { entryOf } from './table';
import {
  designFor,
  changesFor,
  isStyle,
  LISTED,
  NAME_OF,
  pictureOf,
  SAY_OF,
  STYLE_NAMES,
  STYLES,
  styleOf,
  valuesOf,
  WALLPAPER_LISTED,
  type StyleName,
} from './styles';

const everyDesign = mockDesigns(true).map((design) => design.id);
/** As long as designs wait for the person's word: the four that were offered first, without the ones that some styles are drawn in. */
const offeredFirst = everyDesign.slice(0, 4);

/** What the stand-in makes of a style put in force over the usual settings. */
function applied(style: StyleName, also = false, offered: readonly string[] = offeredFirst) {
  return judgeBatch(defaultSettings(), changesFor(style, { also, offered }));
}

describe('the list of a style', () => {
  it('is the contract’s twenty-one settings, each once and each in the table', () => {
    expect(LISTED).toHaveLength(21);
    expect(new Set(LISTED).size).toBe(21);
    for (const name of LISTED) expect(entryOf(name), name).toBeDefined();
  });

  it('holds nothing that is the person’s own: no dock apps, folders, keys, addresses or start-up', () => {
    for (const name of [...LISTED, ...WALLPAPER_LISTED]) {
      const entry = entryOf(name)!;
      expect(['pins', 'text', 'chord', 'clock', 'list'], name).not.toContain(entry.type);
      expect(entry.reset, name).not.toBe(false);
      // The wallpaper never travels in a settings file (the tick of the style is the one way a style reaches it), whereas the list proper does.
      if ((WALLPAPER_LISTED as readonly string[]).includes(name)) expect(entry.carry, name).toBe(false);
      else expect(entry.carry, name).not.toBe(false);
    }
  });

  it('is set by every style, with nothing else besides it', () => {
    for (const style of STYLE_NAMES) {
      const changes = changesFor(style, { also: false, offered: offeredFirst });
      expect(changes.map((change) => change.path), style).toEqual([...LISTED]);
    }
  });
});

describe('the values of a style', () => {
  it('are all ones the table allows: a word of its words, a number in its range and on its step', () => {
    for (const style of STYLE_NAMES) {
      for (const [name, value] of Object.entries(valuesOf(style))) {
        const entry = entryOf(name)!;
        const where = `${style} ${name}`;
        switch (entry.type) {
          case 'yes':
            expect(typeof value, where).toBe('boolean');
            break;
          case 'word':
            expect(entry.words, where).toContain(value);
            break;
          case 'whole':
          case 'number': {
            expect(typeof value, where).toBe('number');
            const number = value as number;
            expect(number, where).toBeGreaterThanOrEqual(entry.min!);
            expect(number, where).toBeLessThanOrEqual(entry.max!);
            if (entry.step) expect(Math.abs((number - entry.min!) / entry.step - Math.round((number - entry.min!) / entry.step)), where).toBeLessThan(1e-9);
            if (entry.type === 'whole') expect(Number.isInteger(number), where).toBe(true);
            break;
          }
          default:
            throw new Error(`${where} is a ${entry.type}`);
        }
      }
    }
  });

  it('are taken by the stand-in, which refuses what the core refuses, with and without the wallpaper', () => {
    for (const style of STYLE_NAMES) {
      for (const also of [false, true]) {
        for (const offered of [offeredFirst, everyDesign]) {
          expect(() => applied(style, also, offered), `${style} ${also}`).not.toThrow();
        }
      }
    }
  });

  it('give As It Comes the usual value of every name, and no other style the same list', () => {
    for (const name of [...LISTED, ...WALLPAPER_LISTED]) {
      const value = (name.startsWith('wallpaper.') ? pictureOf('asItComes', everyDesign)! : valuesOf('asItComes'))[name as never];
      expect(value, name).toEqual(entryOf(name)!.default);
    }
    const lists = STYLE_NAMES.map((style) => JSON.stringify(valuesOf(style)));
    expect(new Set(lists).size).toBe(STYLE_NAMES.length);
  });

  it('give Quiet what can be seen at once, over the usual: no panel under the icons, a dock of 44, a graphite accent, and what it had (thin, a list, hides when covered, no magnification)', () => {
    const quiet = valuesOf('quiet');
    expect(quiet).toMatchObject({
      'dock.shelf': 'none',
      'dock.size': 44,
      'appearance.accent': 'graphite',
      'appearance.glass': 'thin',
      'hub.look': 'list',
      'dock.autoHide': 'covered',
      'dock.magnify': false,
    });
    const usualList = valuesOf('asItComes');
    expect(Object.keys(quiet).filter((name) => quiet[name as keyof typeof quiet] !== usualList[name as keyof typeof usualList]).sort()).toEqual(
      ['appearance.accent', 'appearance.glass', 'dock.autoHide', 'dock.magnify', 'dock.shelf', 'dock.size', 'hub.look'].sort(),
    );
  });

  it('give Clear Day the dock of the Capsule look', () => {
    const values = valuesOf('clearDay');
    expect(values['dock.shelf']).toBe(LOOKS.capsule.shelf);
    expect(values['dock.edgeGap']).toBe(LOOKS.capsule.edgeGap);
    expect(values['dock.roundness']).toBe(LOOKS.capsule.roundness);
    expect(values['dock.spacing']).toBe(LOOKS.capsule.spacing);
    expect(values['dock.glass']).toBe(LOOKS.capsule.glass);
  });

  it('name an accent the table has and, with the text turned to one side, a text that goes with it', () => {
    expect(valuesOf('ink')['appearance.text']).toBe('light');
    expect(valuesOf('paper')['appearance.text']).toBe('dark');
    expect(entryOf('appearance.accent')!.words).toEqual(expect.arrayContaining([valuesOf('ink')['appearance.accent'], valuesOf('paper')['appearance.accent']]));
  });
});

describe('the wallpaper of a style', () => {
  it('is one the painter has: a design with that set of colours, in the light or dark way it says', () => {
    for (const style of STYLE_NAMES) {
      const picture = STYLES[style].picture;
      if (picture === null || picture.source === 'windows') continue;
      const design = mockDesigns(true).find((one) => one.id === picture.design);
      expect(design, `${style} ${picture.design}`).toBeDefined();
      expect(design!.palettes.map((palette) => palette.id), `${style} ${picture.design}`).toContain(picture.palette);
      expect(entryOf('wallpaper.scheme')!.words).toContain(picture.scheme);
    }
  });

  it('is left alone by Large, whatever the tick says, and written whole by every other style with the tick', () => {
    expect(pictureOf('large', everyDesign)).toBeNull();
    expect(changesFor('large', { also: true, offered: everyDesign })).toHaveLength(LISTED.length);
    for (const style of STYLE_NAMES.filter((name) => name !== 'large')) {
      const paths = changesFor(style, { also: true, offered: everyDesign }).map((change) => change.path);
      expect(paths, style).toEqual([...LISTED, ...WALLPAPER_LISTED]);
    }
  });

  it('is never written without the tick', () => {
    for (const style of STYLE_NAMES) {
      const paths = changesFor(style, { also: false, offered: everyDesign }).map((change) => change.path);
      expect(paths.filter((path) => path.startsWith('wallpaper.')), style).toEqual([]);
    }
  });

  it('is drawn in the first design that is offered when its own is not, and in its own when it is', () => {
    expect(designFor('shallows', offeredFirst)).toBe(offeredFirst[0]);
    expect(designFor('night', offeredFirst)).toBe(offeredFirst[0]);
    expect(designFor('shallows', everyDesign)).toBe('shallows');
    expect(designFor('paper', offeredFirst)).toBe('paper');
    expect(designFor('night', [])).toBe('night');
    expect(pictureOf('clearDay', offeredFirst)!['wallpaper.design']).toBe(offeredFirst[0]);
    expect(pictureOf('clearDay', everyDesign)!['wallpaper.design']).toBe('shallows');
  });

  it('puts the usual hue under the colours of a style, and Windows’s own picture under As It Comes', () => {
    for (const style of STYLE_NAMES.filter((name) => name !== 'large')) expect(pictureOf(style, everyDesign)!['wallpaper.hue'], style).toBe(0);
    expect(pictureOf('asItComes', everyDesign)!['wallpaper.source']).toBe('windows');
    expect(pictureOf('ink', everyDesign)!['wallpaper.source']).toBe('drawn');
  });
});

describe('which style is in force', () => {
  it('is the usual one over the usual settings', () => {
    expect(styleOf(defaultSettings())).toBe('asItComes');
  });

  it('is each style once it has been put in force, with or without the wallpaper', () => {
    for (const style of STYLE_NAMES) {
      expect(styleOf(applied(style)), style).toBe(style);
      expect(styleOf(applied(style, true)), `${style} with the wallpaper`).toBe(style);
    }
  });

  it('is none once one value has been moved by hand, and the style again when it is put back', () => {
    for (const style of STYLE_NAMES) {
      const moved = judgeBatch(applied(style), [{ path: 'dock.size', value: 61 }]);
      expect(styleOf(moved), style).toBeNull();
      const back = judgeBatch(moved, [{ path: 'dock.size', value: valuesOf(style)['dock.size'] }]);
      expect(styleOf(back), style).toBe(style);
    }
  });

  it('does not look at the wallpaper: a picture chosen after the style leaves it where it was', () => {
    const changed = judgeBatch(applied('ink', true), [{ path: 'wallpaper.design', value: 'silk' }]);
    expect(styleOf(changed)).toBe('ink');
  });

  it('counts a setting that the core does not send as the usual one', () => {
    const settings = structuredClone(defaultSettings());
    delete (settings.dock as unknown as Record<string, unknown>).magnifyReach;
    expect(settingValue(settings, 'dock.magnifyReach')).toBeUndefined();
    expect(styleOf(settings)).toBe('asItComes');
  });
});

describe('the words of a style', () => {
  it('are all in the table of texts, and say something', () => {
    for (const style of STYLE_NAMES) {
      expect(t(NAME_OF[style]).length, style).toBeGreaterThan(2);
      expect(t(SAY_OF[style]), style).toContain(t(NAME_OF[style]));
    }
    expect(new Set(STYLE_NAMES.map((style) => t(NAME_OF[style]))).size).toBe(STYLE_NAMES.length);
  });

  it('are asked as words by a card and told apart from any other word', () => {
    for (const style of STYLE_NAMES) expect(isStyle(style)).toBe(true);
    expect(isStyle('capsule')).toBe(false);
    expect(isStyle('')).toBe(false);
  });

  it('send at most as many changes as one command may carry', () => {
    const most = Math.max(...STYLE_NAMES.map((style) => changesFor(style, { also: true, offered: everyDesign }).length));
    expect(most).toBeLessThanOrEqual(64);
    const [first] = changesFor('ink', { also: false, offered: [] });
    expect(first).toEqual({ path: 'appearance.material', value: entryOf('appearance.material')!.default });
  });
});
