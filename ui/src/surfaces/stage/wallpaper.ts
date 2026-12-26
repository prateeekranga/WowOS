import { seeded } from '../../lib/mock/glass';
import type { ChosenSet } from '../../lib/mock/wallpaper';
import type { Scheme } from '../../lib/types';

// A stand-in desktop picture for the browser preview, drawn in code so the project ships no
// photograph. The real shell uses whatever wallpaper the person has set in Windows, or, while they have
// chosen one of WowOS's designs, the picture of the painter: the stage draws a simple one in the style of
// that design from the colours of the set that was chosen (`designs` below). It is a stand-in, not the painter.

interface Look {
  sky: [string, string, string];
  glows: [x: number, y: number, radius: number, colour: string, strength: number][];
  ribbons: [from: string, to: string][];
  blend: GlobalCompositeOperation;
}

const looks: Record<Scheme, Look> = {
  dark: {
    sky: ['#070b24', '#161a52', '#341a55'],
    glows: [
      [0.16, 0.22, 0.5, '#2a6bff', 0.6],
      [0.8, 0.16, 0.46, '#8a3cf0', 0.55],
      [0.62, 0.92, 0.55, '#ff4f7b', 0.5],
      [0.08, 0.95, 0.42, '#12c7b4', 0.45],
      [0.98, 0.7, 0.36, '#ffae45', 0.4],
    ],
    ribbons: [
      ['#3b82ff', '#b04dff'],
      ['#ff5c8a', '#ffb347'],
      ['#19d3c5', '#3b82ff'],
    ],
    blend: 'screen',
  },
  light: {
    sky: ['#bfe0ff', '#dcd6ff', '#ffe1cf'],
    glows: [
      [0.14, 0.2, 0.5, '#ffffff', 0.7],
      [0.82, 0.18, 0.46, '#c7b4ff', 0.6],
      [0.6, 0.94, 0.55, '#ffb7c8', 0.6],
      [0.06, 0.96, 0.42, '#a5f0e4', 0.55],
      [0.98, 0.68, 0.36, '#ffd9a0', 0.55],
    ],
    ribbons: [
      ['#7fb2ff', '#c9a3ff'],
      ['#ff9db8', '#ffd08a'],
      ['#8ce8dd', '#8fb8ff'],
    ],
    blend: 'source-over',
  },
};

/**
 * Draws the picture over `w` by `h` pixels. With `chosen` it is a design of WowOS's in the colours of its set, in the same seed the same picture;
 * without it, the stand-in's own picture, which is what it has always drawn.
 */
export function paintWallpaper(ctx: CanvasRenderingContext2D, w: number, h: number, scheme: Scheme, chosen?: ChosenSet): void {
  if (chosen) {
    ctx.save();
    ctx.globalCompositeOperation = 'source-over';
    ctx.globalAlpha = 1;
    designs[chosen.design](ctx, w, h, chosen.colours, seeded(chosen.seed * 2654435761 + 1), chosen.scheme);
    ctx.restore();
    return;
  }
  const look = looks[scheme];
  ctx.save();
  ctx.globalCompositeOperation = 'source-over';
  ctx.globalAlpha = 1;

  const sky = ctx.createLinearGradient(0, 0, w * 0.35, h);
  sky.addColorStop(0, look.sky[0]);
  sky.addColorStop(0.55, look.sky[1]);
  sky.addColorStop(1, look.sky[2]);
  ctx.fillStyle = sky;
  ctx.fillRect(0, 0, w, h);

  // Large soft lights.
  ctx.globalCompositeOperation = look.blend;
  const reach = Math.max(w, h);
  for (const [x, y, radius, colour, strength] of look.glows) {
    const glow = ctx.createRadialGradient(x * w, y * h, 0, x * w, y * h, radius * reach);
    glow.addColorStop(0, colour);
    glow.addColorStop(1, `${colour}00`);
    ctx.globalAlpha = strength;
    ctx.fillStyle = glow;
    ctx.fillRect(0, 0, w, h);
  }

  // Three slow waves crossing the lower half.
  look.ribbons.forEach(([from, to], k) => {
    const base = h * (0.56 + k * 0.11);
    const swing = h * (0.085 - k * 0.012);
    const turns = 0.85 + k * 0.28;
    const phase = 0.9 + k * 1.7;
    const fill = ctx.createLinearGradient(0, 0, w, 0);
    fill.addColorStop(0, from);
    fill.addColorStop(1, to);
    ctx.beginPath();
    ctx.moveTo(0, h);
    for (let x = 0; x <= w; x += Math.max(4, w / 240)) {
      const u = x / w;
      ctx.lineTo(x, base + Math.sin(u * Math.PI * 2 * turns + phase) * swing + Math.sin(u * 9 + k) * swing * 0.12);
    }
    ctx.lineTo(w, h);
    ctx.closePath();
    ctx.globalAlpha = scheme === 'dark' ? 0.26 : 0.4;
    ctx.fillStyle = fill;
    ctx.fill();
  });

  ctx.restore();
}

/** What a design draws with: the canvas and its size, the five colours of the set, a run of chance for the seed, and the scheme. */
type Design = (ctx: CanvasRenderingContext2D, w: number, h: number, colours: string[], chance: () => number, scheme: Scheme) => void;

const channels = (hex: string): [number, number, number] => [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16)) as [number, number, number];
/** A colour with some transparency, written as CSS. */
const faded = (hex: string, alpha: number): string => `rgb(${channels(hex).join(' ')} / ${alpha})`;
/** The colour between two, `part` of the way to the second, written as `#rrggbb` again so that it can be mixed once more. */
function mixed(from: string, to: string, part: number): string {
  const [a, b] = [channels(from), channels(to)];
  return `#${a.map((c, at) => Math.round(c + (b[at]! - c) * part).toString(16).padStart(2, '0')).join('')}`;
}
const between = (chance: () => number, low: number, high: number) => low + chance() * (high - low);

/** Soft fields of colour: a ground, and large veils laid over it at places that the seed chooses. */
const haze: Design = (ctx, w, h, c, chance) => {
  ctx.fillStyle = c[0]!;
  ctx.fillRect(0, 0, w, h);
  const reach = Math.max(w, h);
  for (let veil = 0; veil < 9; veil++) {
    const [x, y, radius] = [between(chance, -0.1, 1.1) * w, between(chance, -0.1, 1.1) * h, between(chance, 0.3, 0.62) * reach];
    const colour = c[1 + (veil % 4)]!;
    const field = ctx.createRadialGradient(x, y, 0, x, y, radius);
    field.addColorStop(0, faded(colour, 0.9));
    field.addColorStop(0.55, faded(colour, 0.38));
    field.addColorStop(1, faded(colour, 0));
    ctx.fillStyle = field;
    ctx.fillRect(0, 0, w, h);
  }
};

/** Layered hills in mist under a glowing sky: from the sky and its glow, the far ridge and the near one, and the mist between. */
const ridges: Design = (ctx, w, h, c, chance, scheme) => {
  const sky = ctx.createLinearGradient(0, 0, 0, h * 0.72);
  sky.addColorStop(0, c[0]!);
  sky.addColorStop(1, c[1]!);
  ctx.fillStyle = sky;
  ctx.fillRect(0, 0, w, h);
  const [sunX, sunY] = [between(chance, 0.25, 0.75) * w, h * 0.5];
  const sun = ctx.createRadialGradient(sunX, sunY, 0, sunX, sunY, h * 0.5);
  sun.addColorStop(0, scheme === 'dark' ? faded(c[1]!, 0.75) : 'rgb(255 255 255 / 0.7)');
  sun.addColorStop(1, faded(c[1]!, 0));
  ctx.fillStyle = sun;
  ctx.fillRect(0, 0, w, h);
  const layers = 5;
  for (let layer = 0; layer < layers; layer++) {
    const depth = layer / (layers - 1);
    const base = h * (0.52 + depth * 0.32);
    const waves = [0, 1, 2].map((octave) => ({ turns: (1.2 + octave * 1.7) * between(chance, 0.8, 1.25), phase: chance() * 6.3, size: h * 0.075 * 0.5 ** octave * (1 - depth * 0.4) }));
    const ground = mixed(c[2]!, c[3]!, depth);
    const fill = ctx.createLinearGradient(0, base - h * 0.12, 0, base + h * 0.3);
    fill.addColorStop(0, mixed(ground, c[4]!, 0.55 * (1 - depth)));
    fill.addColorStop(1, ground);
    ctx.fillStyle = fill;
    ctx.beginPath();
    ctx.moveTo(0, h);
    for (let x = 0; x <= w + 4; x += 4) {
      const u = x / w;
      ctx.lineTo(x, base - waves.reduce((sum, { turns, phase, size }) => sum + Math.sin(u * Math.PI * 2 * turns + phase) * size, 0));
    }
    ctx.lineTo(w, h);
    ctx.closePath();
    ctx.fill();
  }
};

/** Folded cloth in one colour, lit from the side: a height made of a few waves, shaded by how steeply it rises, in the five tones from shadow to light. */
const silk: Design = (ctx, w, h, c, chance) => {
  const [cols, rows] = [Math.max(2, Math.ceil(w / 4)), Math.max(2, Math.ceil(h / 4))];
  const waves = Array.from({ length: 5 }, (_, at) => {
    const angle = between(chance, 0.15, 0.75) + (at % 2) * 0.5;
    return { fx: Math.cos(angle) * between(chance, 1.1, 3.3), fy: Math.sin(angle) * between(chance, 1.1, 3.3), phase: chance() * 6.3, size: 0.55 ** at };
  });
  const tones = c.map(channels);
  const small = ctx.createImageData(cols, rows);
  for (let y = 0; y < rows; y++) {
    for (let x = 0; x < cols; x++) {
      const [u, v] = [x / cols, (y / rows) * (h / w)];
      // The slope along the way the light goes: the sum of the waves' own slopes, as it needs no more than the waves.
      let slope = 0;
      for (const { fx, fy, phase, size } of waves) slope += Math.cos((u * fx + v * fy) * Math.PI * 2 + phase) * fx * size;
      const lit = 0.5 + 0.5 * Math.tanh(slope * 0.5);
      const at = Math.min(tones.length - 1.001, lit * (tones.length - 1));
      const [low, part] = [Math.floor(at), at - Math.floor(at)];
      const [a, b] = [tones[low]!, tones[low + 1]!];
      const out = (y * cols + x) * 4;
      for (let k = 0; k < 3; k++) small.data[out + k] = a[k]! + (b[k]! - a[k]!) * part;
      small.data[out + 3] = 255;
    }
  }
  // Made small and stretched over the canvas from its own corner: cloth is smooth, and a full-size height would be the dearest part of the stage.
  ctx.putImageData(small, 0, 0);
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = 'high';
  ctx.drawImage(ctx.canvas, 0, 0, cols, rows, 0, 0, w, h);
};

/** Sheets of coloured paper laid over each other, each with its soft shadow: the back one fills the picture, and the others come in over it from below. */
const paper: Design = (ctx, w, h, c, chance, scheme) => {
  ctx.fillStyle = c[4]!;
  ctx.fillRect(0, 0, w, h);
  ctx.shadowColor = scheme === 'dark' ? 'rgb(0 0 0 / 0.55)' : 'rgb(40 30 60 / 0.3)';
  ctx.shadowBlur = h * 0.035;
  ctx.shadowOffsetY = -h * 0.012;
  for (let sheet = 3; sheet >= 0; sheet--) {
    const edge = h * (0.82 - sheet * 0.17);
    const waves = [0, 1].map((octave) => ({ turns: (0.7 + octave * 1.3) * between(chance, 0.8, 1.3), phase: chance() * 6.3, size: h * 0.06 * 0.5 ** octave }));
    ctx.fillStyle = c[sheet]!;
    ctx.beginPath();
    ctx.moveTo(-8, h + 8);
    for (let x = -8; x <= w + 8; x += 4) {
      ctx.lineTo(x, edge + waves.reduce((sum, { turns, phase, size }) => sum + Math.sin((x / w) * Math.PI * 2 * turns + phase) * size, 0));
    }
    ctx.lineTo(w + 8, h + 8);
    ctx.closePath();
    ctx.fill();
  }
  ctx.shadowColor = 'transparent';
  ctx.shadowBlur = 0;
  ctx.shadowOffsetY = 0;
};

/**
 * The four later designs have no drawing of their own on the stage, which is only a sketch: each takes the nearest of the first four in the colours of its
 * own set (ribbons fold like silk, a clear night is a sky over hills, shallows are soft like haze, sands lie in layers like paper).
 */
const designs: Record<ChosenSet['design'], Design> = { haze, ridges, silk, paper, ribbons: silk, night: ridges, shallows: haze, sands: paper };

/** Average brightness of a canvas, 0 (black) to 1 (white). */
export function brightness(canvas: HTMLCanvasElement): number {
  const ctx = canvas.getContext('2d', { willReadFrequently: true });
  if (!ctx || canvas.width === 0 || canvas.height === 0) return 0;
  const { data } = ctx.getImageData(0, 0, canvas.width, canvas.height);
  let sum = 0;
  for (let i = 0; i < data.length; i += 4) {
    sum += 0.2126 * data[i]! + 0.7152 * data[i + 1]! + 0.0722 * data[i + 2]!;
  }
  return sum / (data.length / 4) / 255;
}
