import { describe, expect, it } from 'vitest';
import { COVER, HEADER, ICON, INSET, PLAYER, TEXT_PAD, factsOf, fileSize, layoutQuick, notesOf, patienceFor, saidBy, shapeOf } from './quick';
import type { QuickShow } from './types';

const ROOM = { width: 1536, height: 836 };

function show(part: Partial<QuickShow> = {}): QuickShow {
  return {
    token: 1,
    name: 'file',
    count: 1,
    icon: 'ext:',
    kind: 'other',
    typeName: '',
    size: null,
    modified: null,
    items: null,
    here: true,
    locked: false,
    reading: false,
    opens: true,
    app: null,
    pixels: null,
    picture: null,
    frame: null,
    grows: false,
    text: null,
    more: false,
    scheme: 'dark',
    material: 'liquid',
    step: 'standard',
    room: ROOM,
    ...part,
  };
}

const picture = (width: number, height: number) => show({ kind: 'picture', picture: { url: 'x', width, height } });
const film = show({ kind: 'video', frame: 'x' });
const text = (words: string) => show({ kind: 'text', text: words });

describe('in what way a file is shown', () => {
  it('is told by what there is of it', () => {
    expect(shapeOf(picture(1, 1))).toBe('picture');
    expect(shapeOf(film)).toBe('frame');
    expect(shapeOf(show({ kind: 'drawing', frame: 'x' }))).toBe('frame');
    expect(shapeOf(show({ kind: 'sound', frame: 'x', picture: { url: 'x', width: 1, height: 1 } }))).toBe('sound');
    expect(shapeOf(show({ kind: 'pdf', frame: 'x' }))).toBe('pages');
    expect(shapeOf(text('words'))).toBe('text');
    expect(shapeOf(show({ kind: 'folder' }))).toBe('card');
  });

  it('is a card when what is in it cannot be shown, or there is nothing in it', () => {
    expect(shapeOf(show({ kind: 'video' }))).toBe('card');
    expect(shapeOf(text(''))).toBe('card');
    expect(shapeOf(show({ kind: 'pdf', picture: { url: 'x', width: 1, height: 1 } }))).toBe('picture');
  });
});

describe('how large the window is', () => {
  const room = { width: ROOM.width - 40 - INSET * 2, height: ROOM.height - 40 - HEADER - INSET };

  it('is as large as a picture needs it, which is never enlarged', () => {
    expect(layoutQuick(picture(800, 400), null, 1, null)).toEqual({ width: 800 + INSET * 2, height: 400 + HEADER + INSET, content: { width: 800, height: 400 } });
    const small = layoutQuick(picture(16, 16), null, 1, null);
    expect(small.content).toEqual({ width: 16, height: 16 });
    expect(small.width).toBeGreaterThan(400);
  });

  it('makes a picture smaller that would not fit', () => {
    const wide = layoutQuick(picture(3000, 500), null, 1, null);
    expect(wide.content!.width).toBe(room.width);
    expect(wide.width).toBe(ROOM.width - 40);
    const high = layoutQuick(picture(500, 3000), null, 1, null);
    expect(high.content!.height).toBe(room.height);
    expect(high.height).toBe(ROOM.height - 40);
    expect(high.content!.width / high.content!.height).toBeCloseTo(500 / 3000, 2);
  });

  it('draws a film with one of its pixels for each of the display, but large enough for its buttons', () => {
    expect(layoutQuick(film, { width: 1000, height: 500 }, 1.25, null).content).toEqual({ width: 800, height: 400 });
    expect(layoutQuick(film, { width: 320, height: 240 }, 1, null).content).toEqual({ width: 480, height: 360 });
    expect(layoutQuick(film, { width: 7680, height: 4320 }, 1, null).content!.height).toBe(room.height);
    // Until it has said how large it is.
    expect(layoutQuick(film, null, 1, null).content).toEqual({ width: 640, height: 360 });
  });

  it('draws a moving picture as it is, and one made of lines large', () => {
    const gif = show({ kind: 'drawing', frame: 'x' });
    expect(layoutQuick(gif, { width: 100, height: 50 }, 1, null).content).toEqual({ width: 100, height: 50 });
    const svg = { ...gif, grows: true };
    const icon = layoutQuick(svg, { width: 24, height: 24 }, 1.5, null).content!;
    expect(icon.width).toBe(icon.height);
    expect(icon.height).toBe(Math.round(room.height * 0.75));
    expect(layoutQuick(svg, { width: 0, height: 0 }, 1, null).content).toEqual(icon);
    // One that is larger than that already is not made smaller, unless it does not fit.
    expect(layoutQuick(svg, { width: 1400, height: 100 }, 1, null).content).toEqual({ width: 1400, height: 100 });
  });

  it('is as high as a text is long, up to the height of the display', () => {
    const height = (words: number | null) => layoutQuick(text('words'), words === null ? null : { width: 0, height: words }, 1, null).height;
    expect(height(380)).toBe(HEADER + INSET + TEXT_PAD * 2 + 380);
    expect(height(90_000)).toBe(ROOM.height - 40);
    // A note of one line still has a window, and so has a text that has not been measured yet.
    expect(height(19)).toBeGreaterThan(HEADER + INSET + TEXT_PAD * 2 + 19);
    expect(height(null)).toBe(height(19));
  });

  it('has room for the cover of a sound, and for its icon when it has none', () => {
    const sound = show({ kind: 'sound', frame: 'x' });
    const bare = layoutQuick(sound, null, 1, null);
    const covered = layoutQuick({ ...sound, picture: { url: 'x', width: 300, height: 300 } }, null, 1, null);
    expect(bare.height).toBeGreaterThanOrEqual(HEADER + ICON + PLAYER + INSET);
    expect(covered.height - bare.height).toBeLessThanOrEqual(COVER - ICON);
    expect(covered.height).toBeGreaterThan(HEADER + COVER + PLAYER);
    expect(covered.content).toBeNull();
  });

  it('grows while it goes from file to file, and does not become smaller', () => {
    const large = layoutQuick(picture(1000, 600), null, 1, null);
    const next = layoutQuick(picture(200, 100), null, 1, large);
    expect([next.width, next.height]).toEqual([large.width, large.height]);
    expect(next.content).toEqual({ width: 200, height: 100 });
    expect(layoutQuick(picture(1200, 300), null, 1, large)).toMatchObject({ width: 1200 + INSET * 2, height: large.height });
  });

  it('never is larger than its display', () => {
    const small = { width: 300, height: 180 };
    for (const one of [picture(800, 400), film, text('words'), show({ kind: 'pdf', frame: 'x' }), show()]) {
      const { width, height } = layoutQuick({ ...one, room: small }, null, 1, { width: 900, height: 900 });
      expect(width).toBeLessThanOrEqual(small.width);
      expect(height).toBeLessThanOrEqual(small.height);
      expect(width).toBeGreaterThan(0);
    }
  });
});

describe('what is said about a file', () => {
  it('says its size as File Explorer does', () => {
    const size = (bytes: number | null) => fileSize(bytes, 'en-US');
    expect([size(0), size(1), size(999)]).toEqual(['0 bytes', '1 byte', '999 bytes']);
    expect([size(1000), size(1536), size(1024 * 999)]).toEqual(['0.977 KB', '1.5 KB', '999 KB']);
    expect([size(1024 * 1000), size(1_258_291), size(5 * 1024 ** 3), size(3 * 1024 ** 5)]).toEqual(['0.977 MB', '1.2 MB', '5 GB', '3,070 TB']);
    expect([size(null), size(Number.NaN), size(-1)]).toEqual(['', '', '']);
    expect(fileSize(1_258_291, 'de-DE')).toBe('1,2 MB');
  });

  it('says what there is to say, and nothing in place of the rest', () => {
    const facts = (part: Partial<QuickShow>, natural: { width: number; height: number } | null = null) => factsOf(show(part), natural, 'en-US');
    expect(facts({ typeName: 'JPG File', size: 2048, pixels: [4000, 3000] })).toEqual(['JPG File', '2 KB', '4,000 × 3,000']);
    expect(facts({ typeName: 'File folder', items: 0 })).toEqual(['File folder', 'Empty']);
    expect(facts({ typeName: 'File folder', items: 1 })).toEqual(['File folder', '1 item']);
    expect(facts({ typeName: 'File folder', items: 1200, count: 3 })).toEqual(['3 selected', 'File folder', '1,200 items']);
    expect(facts({})).toEqual([]);
    // What the frame has said of a film. A drawing that is sharp at any size has none, and neither has a sound.
    expect(facts({ kind: 'video' }, { width: 1920, height: 1080 })).toEqual(['1,920 × 1,080']);
    expect(facts({ grows: true }, { width: 24, height: 24 })).toEqual([]);
    expect(facts({ kind: 'sound' }, { width: 0, height: 0 })).toEqual([]);
  });

  it('says why there is nothing more to see', () => {
    const day = Date.UTC(2026, 11, 24, 12) / 1000;
    expect(notesOf(show({ modified: day }), 'en-US')).toEqual(['Modified Dec 24, 2026']);
    expect(notesOf(show({ here: false }), 'en-US')).toHaveLength(1);
    expect(notesOf(show({ locked: true }), 'en-US')).toEqual(['Locked with a password. Open it to enter the password.']);
    expect(notesOf(text(''), 'en-US')).toEqual(['This file is empty']);
    expect(notesOf({ ...text(''), reading: true }, 'en-US')).toEqual([]);
  });
});

describe('what a frame may say', () => {
  it('is how large the file is, or that it cannot be shown', () => {
    expect(saidBy({ width: 1920, height: 1080 })).toEqual({ width: 1920, height: 1080 });
    expect(saidBy({ width: 0, height: 0 })).toEqual({ width: 0, height: 0 });
    expect(saidBy({ failed: true })).toBe('failed');
  });

  it('is nothing else', () => {
    const others = [null, undefined, 'failed', 3, {}, { failed: 1 }, { width: '5', height: 5 }, { width: -1, height: 5 }, { width: Number.NaN, height: 5 }, { width: 5 }, { width: 1e9, height: 5 }];
    for (const other of others) expect(saidBy(other), JSON.stringify(other)).toBeNull();
  });
});

describe('how long the page waits before it shows something', () => {
  it('waits for a picture and a film, a moment for what is still being read, and not at all for the rest', () => {
    expect(patienceFor(text('words'))).toBe(0);
    expect(patienceFor(show())).toBe(0);
    expect(patienceFor(picture(1, 1))).toBeGreaterThan(1000);
    expect(patienceFor(film)).toBeGreaterThan(1000);
    expect(patienceFor(show({ reading: true }))).toBe(250);
  });
});
