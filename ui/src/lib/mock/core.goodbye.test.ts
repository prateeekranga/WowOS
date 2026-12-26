// What is closed fades for a moment before its window goes, as in the real core (`src-tauri/src/goodbye.rs`), so that it can be looked at in a browser.

import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { afterAll, beforeAll, beforeEach, describe, expect, it } from 'vitest';
import { MOCK_CHANNEL, type MockMessage } from '../bridge/mock';
import type { QuickShow, StatePatch, SurfaceName } from '../types';
import { startMockCore, type MockCore, type MockHost } from './core';

let core: MockCore;
let page: BroadcastChannel;
let nextId = 1;
const waiting = new Map<number, (value: unknown) => void>();
/** What the pages were told about coming and going, and what the stage was, in order. */
let told: string[] = [];
/** Whether the pages have a reading of the processor and the memory. */
let reads = false;
/** The number of what Quick Preview was told last. */
let file = 0;
const DESK = { x: 0, y: 28, width: 1536, height: 850 };

const host: MockHost = {
  showPanel: () => null,
  hidePanel: () => void told.push('panel gone'),
  screen: () => ({ width: 1536, height: 960, dock: { x: 0, y: 820, width: 1536, height: 140 } }),
  showPreviews: () => null,
  windowRect: () => DESK,
  workArea: () => DESK,
  showQuick: (quick) => {
    if (!quick) told.push('quick gone');
    return null;
  },
  showOverview: () => undefined,
  openSurface: () => undefined,
  showSurface: () => undefined,
  backdropFor: () => null,
  closeSurface: (name) => void told.push(`${name} gone`),
  themeChanged: () => undefined,
  fileWords: () => undefined,
};

beforeAll(() => {
  core = startMockCore(host);
  page = new BroadcastChannel(MOCK_CHANNEL);
  page.onmessage = (e: MessageEvent<MockMessage>) => {
    const m = e.data;
    if (m.t === 'result') waiting.get(m.id)?.(m.value);
    if (m.t !== 'event') return;
    if (m.event === 'quick://show') file = (m.payload as QuickShow).token;
    if (/^(panel|surface|quick):\/\/(show|leave|closed)$/.test(m.event)) told.push(`${m.to} ${m.event.split('//')[1]}`);
    const status = m.event === 'shell://state' ? (m.payload as StatePatch).status : undefined;
    if (status && reads && !status.load) told.push('readings gone');
    if (status) reads = !!status.load;
  };
});
afterAll(() => page.close());

function ask<T = unknown>(command: string, args: Record<string, unknown> = {}, from: SurfaceName = 'bar'): Promise<T> {
  const id = nextId++;
  return new Promise((resolve) => {
    waiting.set(id, resolve as (value: unknown) => void);
    page.postMessage({ t: 'invoke', id, from, command, args } satisfies MockMessage);
  });
}
/** Until this has been told, for four seconds at most: a computer that is busy is late with its timers. */
async function until(last: string): Promise<void> {
  for (let tries = 0; tries < 400 && !told.includes(last); tries++) await new Promise((resolve) => setTimeout(resolve, 10));
}
/** Longer than a goodbye takes. */
const over = () => new Promise((resolve) => setTimeout(resolve, 300));
const ANCHOR = { rect: { x: 900, y: 0, width: 48, height: 28 }, side: 'below', align: 'center' };
/** A panel that is on screen, by its token. */
async function panel(): Promise<number> {
  const token = await ask<number>('open_panel', { request: { kind: 'today' }, anchor: ANCHOR });
  await ask('panel_ready', { token, width: 300, height: 400, pad: 24 }, 'panel');
  return token;
}
async function overlay(name: 'search' | 'grid'): Promise<void> {
  await ask('surface_loaded', {}, name);
  await ask('open_surface', { name });
  await ask('surface_ready', {}, name);
}

describe('what is closed', () => {
  const calm = (reduceMotion: boolean) => core.patch({ appearance: { ...core.state.appearance, reduceMotion } });
  beforeEach(async () => {
    calm(false);
    await ask('close_panel');
    for (const name of ['search', 'grid']) await ask('close_surface', { name }, name as SurfaceName);
    await over();
    told = [];
  });

  it('takes as long as the real core gives it', () => {
    const read = (path: string) => readFileSync(fileURLToPath(new URL(path, import.meta.url)), 'utf8');
    const real = /const TIME: Duration = Duration::from_millis\((\d+)\);/.exec(read('../../../../src-tauri/src/goodbye.rs'))?.[1];
    expect(/const GOODBYE_MS = (\d+);/.exec(read('core.ts'))?.[1]).toBe(real);
  });

  it('is over for whoever opened it at once, and fades before its window goes', async () => {
    await panel();
    await ask('close_panel');
    expect(told).toEqual(['panel show', 'panel leave', 'bar closed']);
    await until('panel gone');
    expect(told.at(-1)).toBe('panel gone');
    told = [];
    await overlay('search');
    await ask('close_surface', { name: 'search' }, 'search');
    expect(told).toEqual(['search show', 'search leave']);
    await until('search gone');
    expect(told.at(-1)).toBe('search gone');
  });

  it('keeps its window when it is asked for again meanwhile', async () => {
    await panel();
    await ask('close_panel');
    await panel();
    told = [];
    await over();
    expect(told).toEqual([]);
    // The second panel goes when the grid is asked for, and that is a goodbye as well.
    await overlay('grid');
    await until('panel gone');
    expect(told).toEqual(['panel leave', 'bar closed', 'grid show', 'panel gone']);
    await ask('close_surface', { name: 'grid' }, 'grid');
    await ask('open_surface', { name: 'grid' });
    told = [];
    await over();
    expect(told).toEqual([]);
    await ask('surface_ready', {}, 'grid');
    await ask('close_surface', { name: 'grid' }, 'grid');
    await until('grid gone');
    expect(told).toEqual(['grid leave', 'grid gone']);
  });

  it('is put away when it is closed again before it could be drawn', async () => {
    for (const name of ['search', 'grid'] as const) {
      await overlay(name);
      await ask('close_surface', { name }, name);
      await ask('open_surface', { name });
      told = [];
      await ask('open_surface', { name });
      expect(told, name).toEqual([`${name} gone`]);
      // The end of the first goodbye has nothing to do any more.
      await over();
      expect(told, name).toEqual([`${name} gone`]);
      // And it is as closed as it says.
      told = [];
      await overlay(name);
      await ask('close_surface', { name }, name);
      await until(`${name} gone`);
      expect(told, name).toEqual([`${name} show`, `${name} leave`, `${name} gone`]);
      told = [];
    }
  });

  it('gives its window to the panel that takes its place, and only the new one is drawn', async () => {
    await panel();
    await panel();
    expect(told).toEqual(['panel show', 'bar closed', 'panel show']);
    // The window is up already, so the new one fades as well, also when it is closed before it has been drawn.
    await ask('open_panel', { request: { kind: 'today' }, anchor: ANCHOR });
    told = [];
    await ask('close_panel');
    expect(told).toEqual(['panel leave', 'bar closed']);
    await until('panel gone');
  });

  it('knows that it has been closed before its readings are let go of', async () => {
    const token = await ask<number>('open_panel', { request: { kind: 'hub' }, anchor: ANCHOR });
    await ask('panel_ready', { token, width: 300, height: 400, pad: 24 }, 'panel');
    await ask('watch_load', { on: true }, 'panel');
    expect(reads).toBe(true);
    told = [];
    await ask('close_panel');
    expect(told).toEqual(['panel leave', 'readings gone', 'bar closed']);
  });

  it('is the same with Quick Preview, which stays when another file is shown meanwhile', async () => {
    const quick = () => told.filter((line) => line === 'quick leave' || line === 'quick gone');
    const preview = async () => {
      core.explorerKey('space');
      // It is told what it shows twice, and a page that answers to the first may be too late.
      while (!(await ask('quick_ready', { token: file, width: 800, height: 600, pad: 28 }, 'quick')));
    };
    await preview();
    core.explorerKey('escape');
    await until('quick gone');
    expect(quick()).toEqual(['quick leave', 'quick gone']);
    await preview();
    told = [];
    core.explorerKey('escape');
    core.explorerKey('space');
    await over();
    expect(quick()).toEqual(['quick leave']);
    // That one has not been drawn yet, so it has nothing to fade.
    core.explorerKey('escape');
    await until('quick gone');
    expect(quick()).toEqual(['quick leave', 'quick gone']);
  });

  it('goes at once when another surface takes its place, when it had not appeared yet, and when there are to be fewer animations', async () => {
    await ask('surface_loaded', {}, 'grid');
    await overlay('search');
    await ask('open_surface', { name: 'grid' });
    expect(told).toEqual(['search show', 'search gone', 'grid show']);
    await ask('surface_ready', {}, 'grid');
    told = [];
    await ask('open_panel', { request: { kind: 'today' }, anchor: ANCHOR });
    await ask('close_panel');
    expect(told).toEqual(['panel show', 'panel gone', 'bar closed']);
    told = [];
    calm(true);
    await panel();
    await ask('close_panel');
    await ask('close_surface', { name: 'grid' }, 'grid');
    expect(told).toEqual(['panel show', 'panel gone', 'bar closed', 'grid gone']);
  });
});
