// Stand-in app icons for the browser preview. Real icons come from the user's installed apps;
// these are simple original drawings so the preview does not ship anyone else's artwork.

import type { AppIcons } from '../types';
import { FILE_MANAGER } from './data';

interface Recipe {
  from: string;
  to: string;
  /** SVG drawn in white on a 128 x 128 canvas. */
  glyph: string;
}

const stroke = 'fill="none" stroke="#fff" stroke-width="7" stroke-linecap="round" stroke-linejoin="round"';

const recipes: Record<string, Recipe> = {
  files: {
    from: '#5ab0ff',
    to: '#1f6fe0',
    glyph: `<path ${stroke} d="M36 50v36a6 6 0 0 0 6 6h44a6 6 0 0 0 6-6V56a6 6 0 0 0-6-6H66l-8-10H42a6 6 0 0 0-6 6z"/>`,
  },
  browser: {
    from: '#58d6c3',
    to: '#1a8fa8',
    glyph: `<circle ${stroke} cx="64" cy="64" r="28"/><path ${stroke} d="M36 64h56M64 36c-14 16-14 40 0 56M64 36c14 16 14 40 0 56"/>`,
  },
  mail: {
    from: '#7aa7ff',
    to: '#3b55e6',
    glyph: `<rect ${stroke} x="34" y="44" width="60" height="42" rx="7"/><path ${stroke} d="M37 49l27 21 27-21"/>`,
  },
  music: {
    from: '#ff7a8c',
    to: '#e0325c',
    glyph: `<path ${stroke} d="M54 84V46l32-8v38"/><circle ${stroke} cx="46" cy="85" r="8"/><circle ${stroke} cx="78" cy="77" r="8"/>`,
  },
  terminal: {
    from: '#4a5260',
    to: '#1d222b',
    glyph: `<path ${stroke} d="M42 50l16 14-16 14M66 80h20"/>`,
  },
  code: {
    from: '#55b9f3',
    to: '#2467d6',
    glyph: `<path ${stroke} d="M52 46L34 64l18 18M76 46l18 18-18 18"/>`,
  },
  notes: {
    from: '#ffd866',
    to: '#f2a21b',
    glyph: `<path ${stroke} d="M42 46h44M42 64h44M42 82h26"/>`,
  },
  calendar: {
    from: '#ff8f6b',
    to: '#e8492f',
    glyph: `<rect ${stroke} x="36" y="42" width="56" height="50" rx="8"/><path ${stroke} d="M36 58h56M50 34v14M78 34v14"/>`,
  },
  photos: {
    from: '#b58cff',
    to: '#6a45e0',
    glyph: `<rect ${stroke} x="34" y="40" width="60" height="48" rx="8"/><path ${stroke} d="M38 82l18-20 12 12 8-8 14 16"/><circle cx="78" cy="54" r="5" fill="#fff"/>`,
  },
  chat: {
    from: '#6fe08a',
    to: '#1fa655',
    glyph: `<path ${stroke} d="M38 46a8 8 0 0 1 8-8h36a8 8 0 0 1 8 8v24a8 8 0 0 1-8 8H60L46 90V78a8 8 0 0 1-8-8z"/>`,
  },
  settings: {
    from: '#a9b1bd',
    to: '#5e6775',
    glyph: `<circle ${stroke} cx="64" cy="64" r="10"/><circle ${stroke} cx="64" cy="64" r="26" stroke-dasharray="11 9.4"/>`,
  },
  store: {
    from: '#59c2ff',
    to: '#2b7df0',
    glyph: `<path ${stroke} d="M40 52h48l-4 38H44z"/><path ${stroke} d="M52 52v-4a12 12 0 0 1 24 0v4"/>`,
  },
  // The program's own drawing (`GRID_SVG` in icons.rs), twice as large: the ground of our mark, and its arched window in the middle of eight squares.
  grid: {
    from: '#5aa2ff',
    to: '#2a5fe6',
    glyph:
      [28, 54, 80]
        .flatMap((y) => [28, 54, 80].map((x) => (x === 54 && y === 54 ? '' : `<rect x="${x}" y="${y}" width="20" height="20" rx="6" fill="#fff" fill-opacity=".78"/>`)))
        .join('') + '<path fill="#fff" d="M54 73.4V62.6a10 10 0 0 1 20 0v10.8a2 2 0 0 1-2 2H56a2 2 0 0 1-2-2z"/>',
  },
  downloads: {
    from: '#74c7ff',
    to: '#3b8bea',
    glyph: `<path ${stroke} d="M64 38v36M48 60l16 16 16-16M40 90h48"/>`,
  },
  bin: {
    from: '#c3cad5',
    to: '#7d8797',
    glyph: `<path ${stroke} d="M40 48h48M54 48v-6h20v6M46 48l4 42h28l4-42M58 60v20M70 60v20"/>`,
  },
};

const fallback: Recipe = {
  from: '#9aa4b2',
  to: '#596273',
  glyph: `<rect ${stroke} x="42" y="42" width="44" height="44" rx="10"/>`,
};

// What Search draws for a file or a folder found by name: the core's keys are `folder` and `ext:<ending>`
// (one picture for the whole type, never of the file), so the stand-in has one for each. A folder that is kept
// in the dock has its id for a key, and most of them look the same in Windows too.
const folder: Recipe = {
  from: '#ffd36a',
  to: '#f0a52a',
  glyph: `<path ${stroke} d="M36 50v34a6 6 0 0 0 6 6h44a6 6 0 0 0 6-6V56a6 6 0 0 0-6-6H66l-8-9H42a6 6 0 0 0-6 6z"/>`,
};
const sheet: Recipe = {
  from: '#c9d3e3',
  to: '#8794ad',
  glyph: `<path ${stroke} d="M46 38h24l14 14v34a4 4 0 0 1-4 4H46a4 4 0 0 1-4-4V42a4 4 0 0 1 4-4zM70 38v14h14M52 66h24M52 78h24"/>`,
};

/**
 * A picture of what is in a file, which the real core has Windows make. The stand-in's word for one says how wide and how high it is
 * drawn, in hundredths of the room for it, and which one it is: a page with writing when it is higher than wide, else a view.
 */
function filePicture(word: string, size: number): string {
  const [w, h] = [word.slice(0, 2), word.slice(2, 4)].map((part) => Math.max(1, Math.round((Number.parseInt(part, 16) / 100) * size))) as [number, number];
  const n = Number.parseInt(word.slice(4), 16);
  const hue = (n * 67) % 360;
  const inside =
    h > w
      ? `<rect width="100" height="100" fill="#fdfdfb"/><rect x="14" y="10" width="44" height="7" fill="hsl(${hue} 55% 45%)"/>` +
        [26, 34, 42, 50, 58, 66, 74].map((y, i) => `<rect x="14" y="${y}" width="${72 - ((i * 13 + n * 7) % 30)}" height="3" fill="#b9bec8"/>`).join('')
      : `<rect width="100" height="100" fill="hsl(${hue} 70% 78%)"/><circle cx="${20 + ((n * 23) % 60)}" cy="28" r="10" fill="#fff6d8"/>` +
        `<path d="M0 62l24-20 22 18 20-26 34 30v36H0z" fill="hsl(${(hue + 40) % 360} 42% 52%)"/><path d="M0 80q30-16 56-2t44-4v26H0z" fill="hsl(${(hue + 70) % 360} 44% 36%)"/>`;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 100 100" preserveAspectRatio="none">${inside}</svg>`;
}

/** The dock's own pictures, which the real core never puts on a tile: only an app has two looks. */
const own = new Set(['files', 'grid', 'downloads', 'bin']);

/** Whether the real core would draw this key as an app, which is what the look says something about. */
export function isApp(key: string): boolean {
  return !own.has(key) && !/^folder(?::|$)/.test(key) && !key.startsWith('ext:') && !key.startsWith('file:');
}

const cache = new Map<string, string>();

/**
 * `size` is how large it is wanted, in device pixels. Only the picture of a file is made to measure. `look` is the person's choice of how an app is
 * drawn: `shape` is on a tile, as the stand-in has always drawn them, and `plain` is the bare drawing with no tile, larger and in its colour.
 */
export function mockIconUrl(key: string, size = 64, look: AppIcons = 'shape'): string {
  const word = /^file:([0-9a-f]{16})$/.exec(key)?.[1];
  if (word) return `data:image/svg+xml,${encodeURIComponent(filePicture(word, size))}`;
  const bare = look === 'plain' && isApp(key);
  const kept = bare ? `bare:${key}` : key;
  const hit = cache.get(kept);
  if (hit) return hit;
  const r = recipes[key === FILE_MANAGER ? 'files' : key] ?? (/^folder(?::|$)/.test(key) ? folder : key.startsWith('ext:') ? sheet : fallback);
  const svg = bare
    ? `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><g transform="translate(64 64) scale(1.45) translate(-64 -64)">${r.glyph.replaceAll('#fff', r.to)}</g></svg>`
    : `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128">` +
      `<defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1">` +
      `<stop offset="0" stop-color="${r.from}"/><stop offset="1" stop-color="${r.to}"/></linearGradient></defs>` +
      `<rect x="8" y="8" width="112" height="112" rx="27" fill="url(#g)"/>` +
      `<rect x="8.75" y="8.75" width="110.5" height="110.5" rx="26.25" fill="none" stroke="#fff" stroke-opacity=".28" stroke-width="1.5"/>` +
      r.glyph +
      `</svg>`;
  const url = `data:image/svg+xml,${encodeURIComponent(svg)}`;
  cache.set(kept, url);
  return url;
}
