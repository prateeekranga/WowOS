import frame from '../../surfaces/quick/frame.html?raw';
import type { Pane, QuickKind, QuickShow, Scheme } from '../types';

// The files of the stand-in's File Explorer, for Quick Preview in the browser: all made up. They stand for those that Search and the
// newest files list as well. The real core reads the file and asks
// Windows for a picture of it (`src-tauri/src/quick.rs`). These come in the shape that it sends: one of each kind, and some that are not
// as one would like them. The frames are the real ones, with the file inside instead of behind an address.

/** What is sent of a file. What is the same for all of them is added by the stand-in core. */
export type MockFound = Omit<QuickShow, keyof Pane | 'token' | 'room'>;

interface Sample {
  name: string;
  kind: QuickKind;
  typeName: string;
  size?: number;
  items?: number;
  count?: number;
  app?: string;
  ageDays?: number;
  /** It is only in the cloud. */
  away?: boolean;
  /** It asks for a password. */
  locked?: boolean;
  /** Opening it would run it. */
  runs?: boolean;
  text?: string;
  more?: boolean;
  pixels?: [number, number];
  /** What Windows would draw of it: how large, and what. */
  picture?: { width: number; height: number; art: string };
  /** What the frame puts into its element, as script: a film from a canvas, or an address. */
  frame?: string;
}

const svg = (width: number, height: number, art: string) =>
  `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 300 200" preserveAspectRatio="xMidYMid slice">${art}</svg>`)}`;

const SEA =
  '<defs><linearGradient id="a" x2="0" y2="1"><stop stop-color="#20305e"/><stop offset=".62" stop-color="#e8875f"/><stop offset=".64" stop-color="#4a3a63"/><stop offset="1" stop-color="#141a33"/></linearGradient></defs>' +
  '<path fill="url(#a)" d="M-600-600h1500v1400H-600z"/><circle cx="196" cy="112" r="13" fill="#ffe3b0"/><path fill="#1a2140" d="M20 126l34-30 22 16 26-26 40 40z"/><path stroke="#ffd9a8" stroke-opacity=".5" stroke-width="1.4" d="M178 134h36M170 141h52M184 148h26"/>';
const PAPER =
  '<path fill="#fff" d="M-600-600h1500v1400H-600z"/><path stroke="#30405f" stroke-width="7" d="M104 34h66"/><path stroke="#b9c0cf" stroke-width="3" d="M104 56h92M104 66h92M104 76h78M104 94h92M104 104h86M104 114h92M104 124h52"/>';
const SIGN =
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48"><path fill="#4d7cfe" d="M24 3l19 11v20L24 45 5 34V14z"/><path fill="none" stroke="#fff" stroke-width="3" stroke-linecap="round" stroke-linejoin="round" d="M15 25l7 7 12-15"/></svg>';
const FERN = `<rect width="300" height="200" fill="#12333a"/><g fill="none" stroke="#7fd6a8" stroke-width="3" stroke-linecap="round">${[0, 1, 2, 3, 4, 5]
  .map((n) => `<path d="M150 ${180 - n * 26}q${40 - n * 4}-6 ${60 - n * 8}-${30 - n * 2}M150 ${180 - n * 26}q-${40 - n * 4}-6 -${60 - n * 8}-${30 - n * 2}"/>`)
  .join('')}<path d="M150 194V34"/></g>`;

/** Three seconds of silence. */
function silence(): string {
  const samples = 24_000;
  const bytes = new Uint8Array(44 + samples).fill(128, 44);
  const view = new DataView(bytes.buffer);
  const words = (at: number, text: string) => [...text].forEach((letter, i) => view.setUint8(at + i, letter.charCodeAt(0)));
  words(0, 'RIFF');
  view.setUint32(4, 36 + samples, true);
  words(8, 'WAVEfmt ');
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, 1, true);
  view.setUint32(24, 8000, true);
  view.setUint32(28, 8000, true);
  view.setUint16(32, 1, true);
  view.setUint16(34, 8, true);
  words(36, 'data');
  view.setUint32(40, samples, true);
  return `data:audio/wav;base64,${btoa(Array.from(bytes, (byte) => String.fromCharCode(byte)).join(''))}`;
}

/** One page of paper with a few words on it. */
function page(...lines: string[]): string {
  const words = `BT /F1 26 Tf 72 740 Td 0 -34 TD ${lines.map((line) => `(${line}) Tj T*`).join(' ')} ET`;
  const parts = [
    '<< /Type /Catalog /Pages 2 0 R >>',
    '<< /Type /Pages /Kids [3 0 R] /Count 1 >>',
    '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>',
    `<< /Length ${words.length} >>\nstream\n${words}\nendstream`,
    '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>',
  ];
  let file = '%PDF-1.4\n';
  const places = parts.map((part, i) => {
    const at = file.length;
    file += `${i + 1} 0 obj\n${part}\nendobj\n`;
    return at;
  });
  const start = file.length;
  file += `xref\n0 ${parts.length + 1}\n0000000000 65535 f \n${places.map((at) => `${String(at).padStart(10, '0')} 00000 n \n`).join('')}`;
  return `data:application/pdf;base64,${btoa(`${file}trailer\n<< /Size ${parts.length + 1} /Root 1 0 R >>\nstartxref\n${start}\n%%EOF`)}`;
}

/** A ball that rolls to and fro, filmed as it goes. */
const FILM = `shown.srcObject = (() => {
  const canvas = Object.assign(document.createElement('canvas'), { width: 1280, height: 720 });
  const pen = canvas.getContext('2d');
  let time = 0;
  setInterval(() => {
    time += 0.05;
    pen.fillStyle = '#1b2447';
    pen.fillRect(0, 0, 1280, 720);
    pen.fillStyle = '#0e142b';
    pen.fillRect(0, 520, 1280, 200);
    pen.fillStyle = '#ffb35c';
    pen.beginPath();
    pen.arc(640 + 460 * Math.sin(time), 450, 70, 0, 7);
    pen.fill();
  }, 40);
  return canvas.captureStream();
})()`;
const source = (address: string) => `shown.src = ${JSON.stringify(address)}`;

const CODE = Array.from({ length: 400 }, (_, i) =>
  i % 9 === 0 ? '' : `${'    '.repeat(i % 4)}${['let total = 0;', 'for (const row of rows) {', 'total += row.price * row.count;', '}'][i % 4]}${i % 27 === 5 ? ` // ${'a remark that goes on and on, '.repeat(6)}` : ''}`,
).join('\n');

const LETTER = `Dear Mara,

the harbour was already full when we came in last night, so we lie at the outer wall. In the morning the
ferries make everything sway a little, and the coffee with it.

We leave again on Thursday if the wind turns. Until then there is time for the long walk to the lighthouse.

Yours, Jon`;

const SAMPLES: Sample[] = [
  { name: 'Letter.txt', kind: 'text', typeName: 'Text Document', size: LETTER.length, app: 'Notes', ageDays: 2, text: LETTER },
  { name: 'Harbour at dusk.jpg', kind: 'picture', typeName: 'JPG File', size: 4_410_112, app: 'Photos', ageDays: 9, pixels: [6000, 4000], picture: { width: 1920, height: 1280, art: SEA } },
  { name: 'Lighthouse.jpg', kind: 'picture', typeName: 'JPG File', size: 2_097_152, app: 'Photos', ageDays: 9, pixels: [3000, 5000], picture: { width: 768, height: 1280, art: SEA } },
  { name: 'Table of trains.xlsx', kind: 'other', typeName: 'Worksheet', size: 48_300, app: 'Tables', ageDays: 30 },
  { name: 'Boarding pass.pdf', kind: 'pdf', typeName: 'PDF Document', size: 183_000, app: 'Browser', ageDays: 4, picture: { width: 620, height: 877, art: PAPER }, frame: page('Boarding pass', 'Harbour line, outer wall', 'Thursday, 07:40') },
  { name: 'Bank statement.pdf', kind: 'pdf', typeName: 'PDF Document', size: 96_400, app: 'Browser', ageDays: 21, locked: true },
  { name: 'Sign.svg', kind: 'drawing', typeName: 'SVG Document', size: 312, app: 'Browser', ageDays: 80, frame: source(`data:image/svg+xml,${encodeURIComponent(SIGN)}`) },
  { name: 'Fern.webp', kind: 'drawing', typeName: 'WEBP File', size: 86_020, app: 'Photos', ageDays: 80, frame: source(svg(900, 600, FERN)) },
  { name: 'Evening walk.mp4', kind: 'video', typeName: 'MP4 File', size: 731_906_048, app: 'Films', ageDays: 1, picture: { width: 1280, height: 720, art: SEA }, frame: FILM },
  // Of this one only the sound could be played.
  { name: 'Old tape.mkv', kind: 'video', typeName: 'MKV File', size: 1_610_612_736, app: 'Films', ageDays: 900, picture: { width: 720, height: 576, art: SEA }, frame: source(silence()) },
  { name: 'Demo recording.mp3', kind: 'sound', typeName: 'MP3 File', size: 5_033_165, app: 'Music', ageDays: 12, frame: source(silence()) },
  { name: 'Slow song.flac', kind: 'sound', typeName: 'FLAC File', size: 31_457_280, app: 'Music', ageDays: 12, picture: { width: 500, height: 500, art: SEA }, frame: source(silence()) },
  { name: 'Letters', kind: 'folder', typeName: 'File folder', items: 1204, ageDays: 3 },
  { name: 'Annual report with all of its appendices, second draft, reviewed by everyone who had a word to say.docx', kind: 'other', typeName: 'Document', size: 1_258_291, app: 'A word processor with a long name', ageDays: 6, picture: { width: 620, height: 877, art: PAPER } },
  { name: 'totals.js', kind: 'text', typeName: 'JavaScript File', size: 1_900_000, app: 'Code', ageDays: 0, text: CODE, more: true },
  { name: 'To do.txt', kind: 'text', typeName: 'Text Document', size: 0, app: 'Notes', ageDays: 0, text: '' },
  { name: 'Reader setup.exe', kind: 'other', typeName: 'Application', size: 64_487_424, ageDays: 5, runs: true },
  { name: 'Summer.mov', kind: 'video', typeName: 'MOV File', size: 912_680_550, app: 'Films', ageDays: 200, away: true },
  { name: 'pixel.png', kind: 'picture', typeName: 'PNG File', size: 1, app: 'Photos', ageDays: 700, pixels: [32, 32], picture: { width: 32, height: 32, art: SEA } },
  { name: '\u0635\u0648\u0631\u0629.jpg', kind: 'picture', typeName: 'JPG File', size: 990_000, app: 'Photos', count: 3, ageDays: 40, pixels: [2400, 800], picture: { width: 1920, height: 640, art: SEA } },
  { name: 'invoice\u202Etxt.exe', kind: 'other', typeName: 'Application', size: 12_000, ageDays: 3, runs: true },
  { name: 'theme-icons-2.4.1-source.zip', kind: 'other', typeName: 'ZIP File', size: 3_670_016, app: 'File Manager', ageDays: 8 },
];

/** How many files there are to go through. */
export const MOCK_FILES = SAMPLES.length;

/** Which of these files stands for one that a page lists: the one of that name, or one of its kind. */
export function mockLike(name: string, folder: boolean): number {
  const ending = (of: string) => /\.\w+$/.exec(of)?.[0].toLowerCase();
  const like = [
    (sample: Sample) => sample.name === name,
    (sample: Sample) => (folder ? sample.kind === 'folder' : ending(name) !== undefined && ending(sample.name) === ending(name)),
  ].map((fits) => SAMPLES.findIndex(fits));
  return like.find((at) => at >= 0) ?? SAMPLES.length - 1;
}

const DAY = 86_400;

function iconOf(name: string, kind: QuickKind): string {
  const ext = name.slice(name.lastIndexOf('.') + 1).toLowerCase();
  return kind === 'folder' ? 'folder' : /^[a-z0-9]{1,20}$/.test(ext) ? `ext:${ext}` : 'ext:';
}

/** The frame that shows this file: the real page, which has the file in it, because it cannot ask for one. */
function frameOf({ kind, frame: put }: Sample, scheme: Scheme): string | null {
  if (!put) return null;
  // The engine has a page of its own for these.
  if (kind === 'pdf') return `${put}#toolbar=0&navpanes=0`;
  const told = frame.replace("location.search.slice(1).split('&')", JSON.stringify([kind, scheme])).replace("shown.src = location.pathname.replace(/\\/frame$/, '')", () => put);
  return `data:text/html;charset=utf-8,${encodeURIComponent(told)}`;
}

/**
 * What the core sends of file `at`, and what it sends a moment later where it has to read the file first. `itself`: the web engine may
 * show the file itself. `name`: that of the file for which it stands.
 */
export function mockFound(at: number, scheme: Scheme, itself: boolean, name = SAMPLES[at]!.name): MockFound[] {
  const sample = SAMPLES[at]!;
  const { kind, typeName, picture } = sample;
  const here = sample.away !== true;
  const locked = sample.locked === true;
  const shown = here && itself ? frameOf(sample, scheme) : null;
  const first: MockFound = {
    name,
    count: sample.count ?? 1,
    icon: iconOf(name, kind),
    kind,
    typeName,
    size: sample.size ?? null,
    modified: sample.ageDays === undefined ? null : Math.floor(Date.now() / 1000 - sample.ageDays * DAY),
    items: sample.items ?? null,
    here,
    locked,
    reading: here && !locked && kind !== 'folder' && (shown === null || kind === 'sound'),
    opens: sample.runs !== true,
    app: sample.app ?? null,
    pixels: null,
    picture: null,
    frame: null,
    grows: shown !== null && sample.name.endsWith('.svg'),
    text: null,
    more: false,
  };
  if (!first.reading) return [{ ...first, frame: shown }];
  const drawn = picture ? { url: svg(picture.width, picture.height, picture.art), width: picture.width, height: picture.height } : null;
  return [first, { ...first, reading: false, frame: shown, picture: drawn, pixels: sample.pixels ?? null, text: sample.text ?? null, more: sample.more === true }];
}
