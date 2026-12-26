// How the surfaces that fade when they are closed do it, read from their source: a page cannot be drawn in these tests. When they do it is the core's
// (`src-tauri/src/goodbye.rs`), and the browser shows how it looks (`npm run dev`).

import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

const read = (path: string) => readFileSync(fileURLToPath(new URL(path, import.meta.url)), 'utf8').replace(/\r/g, '');
const PAGES = { Panel: read('panel/Panel.svelte'), Search: read('search/Search.svelte'), Grid: read('grid/Grid.svelte'), Quick: read('quick/Quick.svelte') };
const time = Number(/const TIME: Duration = Duration::from_millis\((\d+)\);/.exec(read('../../../src-tauri/src/goodbye.rs'))![1]);
/** The rules for a surface that is leaving, each with its selectors. */
const rules = (source: string) => [...source.matchAll(/((?:^ *[^\n{}/*]*\.leaving[^\n{}]*[,{]\n)+)([^}]*)\}/gm)].map((found) => ({ selector: found[1]!, text: found[2]!, at: found.index }));

describe('a surface that has been closed', () => {
  it('fades to nothing well within the time that the core leaves it', () => {
    for (const [name, source] of Object.entries(PAGES)) {
      const all = rules(source);
      expect(all.length, name).toBeGreaterThan(0);
      expect(all[0]!.text, name).toMatch(/opacity: 0;/);
      const times = all.flatMap(({ text }) => [...text.matchAll(/(?:opacity|transform) (\d*\.?\d+)s/g)].map((found) => Number(found[1]) * 1000));
      expect(times, name).toHaveLength(2);
      // The rest is for the message to get there and for the last picture to be drawn.
      for (const ms of times) expect(ms, name).toBeLessThanOrEqual(time - 40);
    }
  });

  it('has a rule that wins over each that it comes in with, on both kinds of glass', () => {
    for (const [name, source] of Object.entries(PAGES)) {
      const root = name === 'Grid' ? '.grid' : '.box';
      const [first] = rules(source);
      const entrance = Math.max(...[...source.matchAll(/^ *(\.[\w.]*\.visible(?: \.content)?) \{/gm)].map((found) => found.index));
      expect(first!.selector, name).toContain(`${root}.visible.leaving`);
      if (source.includes(`${root}.liquid.visible {`)) expect(first!.selector, name).toContain(`${root}.liquid.visible.leaving`);
      // Rules of the same weight: the later one wins.
      expect(first!.at, name).toBeGreaterThan(entrance);
    }
  });

  it('takes no key and no click any more, and is as new for the next time', () => {
    for (const [name, source] of Object.entries(PAGES)) {
      expect(source, name).toMatch(/visible, (?:follows, )?leaving,/);
      if (name === 'Quick') continue;
      const hide = /(?:hide\(\) \{|'panel:\/\/hide', \(\) => \{)([\s\S]*?)\n {6,8}\}/.exec(source)?.[1] ?? '';
      expect(hide, name).toContain('visible = false;');
      expect(hide, name).toContain('leaving = false;');
    }
    expect(PAGES.Quick).toContain("b.listen('quick://hide', reset),");
    expect(PAGES.Quick).toMatch(/function reset\(\) \{[^}]*visible, leaving\] = \[null, null, null, false, false\];/);
    // One that is opened while the one before fades does not take over its class, or it would not be seen.
    expect(PAGES.Quick).toMatch(/function show\(next: QuickShow\) \{\s*(?:\/\/[^\n]*\n\s*)*if \(leaving\) reset\(\);/);
    // One that was put away before it had appeared has nothing to fade, and what it was waiting for must not bring it up after all.
    expect(PAGES.Quick).toMatch(/b\.listen\('quick:\/\/leave', \(\) => \{\s*(?:\/\/[^\n]*\n\s*)*if \(!visible\) return reset\(\);/);
    for (const [name, source] of Object.entries(PAGES)) expect(source, name).toMatch(/^ +inert=\{leaving\}$/m);
    // What listens to the whole window hears of a key all the same: the panel stops it before what stands in it, and the grid does not answer it.
    expect(PAGES.Panel).toContain(' onkeydowncapture={(e) => leaving && e.stopImmediatePropagation()} onkeydown={onKey} />');
    expect(PAGES.Grid).toMatch(/function onKey\(e: KeyboardEvent\) \{\s*(?:\/\/[^\n]*\n\s*)*if \(leaving \|\|/);
  });

  it('goes as it was left: nothing new is drawn, asked for, said or heard', () => {
    // The overlays hold the state back in `overlay.ts`, which has its own test, and Quick Preview draws nothing of it. The panel does it itself.
    const panel = (event: string) => new RegExp(`'panel://${event}'[^{]*\\{([\\s\\S]*?)\\n      \\}\\)`).exec(PAGES.Panel)![1]!;
    expect(panel('leave')).toMatch(/leaving = true;\s*holdState\(\);/);
    // What has come meanwhile is taken in when nothing of the panel is there any more, or before the next one is drawn.
    expect(panel('hide')).toMatch(/current = null;[\s\S]*freeState\(\);/);
    const show = /async function show\(request: PanelShow\) \{([\s\S]*?)\n  \}/.exec(PAGES.Panel)![1]!;
    expect(show.indexOf('freeState();')).toBeGreaterThan(show.indexOf('request.token) return;'));
    expect(show.indexOf('freeState();')).toBeLessThan(show.indexOf('current = request;'));

    const leave = (source: string) => /\n        leave\(\) \{([\s\S]*?)\n        \}/.exec(source)![1]!;
    expect(leave(PAGES.Search)).toMatch(/leaving = true;[\s\S]*clearTimeout\(copyTimer\);\s*clearTimeout\(askTimer\);\s*say\.cancel\(\);/);
    expect(PAGES.Search).toMatch(/'search:\/\/files', \(payload\) => \{\s*if \(!leaving\) feed = answered\(feed, payload, query\);\s*\}/);
    expect(leave(PAGES.Grid)).toContain('say.cancel();');

    // A film is in a page of another site, which has to be told.
    expect(PAGES.Quick).toMatch(/leaving = true;\s*(?:\/\/[^\n]*\n\s*)*for \(const frame of frames\.values\(\)\) frame\.contentWindow\?\.postMessage\(\{ hush: true \}, '\*'\);/);
    const frame = read('quick/frame.html');
    expect(frame).toMatch(/if \(event\.source === parent && event\.data\?\.hush\) shown\.muted = true;/);
    // Not for a drawing, which makes no sound, and there before the film begins.
    expect(frame.indexOf('hush')).toBeGreaterThan(frame.indexOf('} else {'));
    expect(frame.indexOf('hush')).toBeLessThan(frame.indexOf('shown.src ='));
  });
});
