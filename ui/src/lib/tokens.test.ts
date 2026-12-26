import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { Stylesheet, parseRules, readStylesheet } from './tokens';

const css = `
/* A comment with { braces } and a --fake: token; */
:root { --a: 1px; --b: var(--a); --c: var(--missing, var(--a)); --accent: #2a6fe0; }
[data-scheme='dark'], [data-scheme='dark'] .inner { --fg: white; --a: 2px; }
[data-material='liquid'] [data-scheme='dark'] { --fg: rgb(255 255 255 / 0.8); }
[data-material='liquid'][data-scheme='dark']
{
  --tile: 0.075;
}
@media (forced-colors: active) {
  :root, [data-scheme] { --fg: CanvasText; }
  button:focus-visible { outline: 3px solid Highlight; }
}
:root { --late: var(--a, 9px); --loop: var(--loop); --text: 'a{b}'; }
`;

describe('parseRules', () => {
  it('finds every rule with its selectors and the at-rules it stands in', () => {
    const rules = parseRules(css);
    expect(rules.map((r) => r.selectors.join(' | '))).toEqual([
      ':root',
      "[data-scheme='dark'] | [data-scheme='dark'] .inner",
      "[data-material='liquid'] [data-scheme='dark']",
      "[data-material='liquid'][data-scheme='dark']",
      ':root | [data-scheme]',
      'button:focus-visible',
      ':root',
    ]);
    expect(rules[4]!.within).toEqual(['@media (forced-colors: active)']);
    expect(rules[0]!.within).toEqual([]);
  });

  it('leaves what is in a comment alone, and a brace in a string', () => {
    const sheet = new Stylesheet(css);
    expect(sheet.tokens(':root')['--fake']).toBeUndefined();
    expect(sheet.tokens(':root')['--text']).toBe("'a{b}'");
  });
});

describe('Stylesheet.tokens', () => {
  const sheet = new Stylesheet(css);

  it('reads the rules of one selector, every one that has it, the later over the earlier', () => {
    expect(sheet.tokens(':root')).toMatchObject({ '--a': '1px', '--late': 'var(--a, 9px)' });
    expect(sheet.tokens("[data-scheme='dark'] .inner")).toEqual({ '--fg': 'white', '--a': '2px' });
  });

  it('finds a further selector however it is broken over lines and spaces', () => {
    expect(sheet.tokens("[data-material='liquid'][data-scheme='dark']")).toEqual({ '--tile': '0.075' });
    expect(sheet.tokens("[data-material='liquid']   [data-scheme='dark']")).toEqual({ '--fg': 'rgb(255 255 255 / 0.8)' });
  });

  it('keeps what stands inside an at-rule apart, until it is asked for', () => {
    expect(sheet.tokens(':root')['--fg']).toBeUndefined();
    expect(sheet.tokens(':root', '@media (forced-colors: active)')).toEqual({ '--fg': 'CanvasText' });
    expect(sheet.tokens('[data-scheme]', '@media  (forced-colors: active)')).toEqual({ '--fg': 'CanvasText' });
  });

  it('answers nothing for a selector that is not there', () => {
    expect(sheet.tokens('.nothing')).toEqual({});
  });
});

describe('Cascade', () => {
  const sheet = new Stylesheet(css);

  it('lets a later selector win, and says so for a token it does not hold', () => {
    const dark = sheet.cascade(':root', "[data-scheme='dark']");
    expect(dark.raw('--a')).toBe('2px');
    expect(dark.raw('--fg')).toBe('white');
    expect(dark.raw('--nothing')).toBeUndefined();
    expect(sheet.cascade(':root').raw('--a')).toBe('1px');
  });

  it('puts in what var(--x) comes to in this cascade, not in the rule that wrote it', () => {
    expect(sheet.cascade(':root').text('--b')).toBe('1px');
    expect(sheet.cascade(':root', "[data-scheme='dark']").text('--b')).toBe('2px');
  });

  it('uses the fallback of var(--x, fallback) only when --x has no value, and the fallback may use var() too', () => {
    expect(sheet.cascade(':root').text('--c')).toBe('1px');
    expect(sheet.cascade(':root').text('--late')).toBe('1px');
    const bare = new Stylesheet(':root { --one: var(--none, 3px); --two: calc(var(--none, 1px) + var(--other, 2px)); }').cascade(':root');
    expect(bare.text('--one')).toBe('3px');
    expect(bare.text('--two')).toBe('calc(1px + 2px)');
  });

  it('throws for a token without a value and for one that goes round in a circle, and `find` is the quiet way to ask', () => {
    const root = sheet.cascade(':root');
    expect(() => root.text('--nothing')).toThrow(/no value/);
    expect(() => root.text('--loop')).toThrow(/circle/);
    expect(root.find('--nothing')).toBeUndefined();
    expect(new Stylesheet(':root { --x: var(--y); }').cascade(':root').find('--x')).toBeUndefined();
  });
});

describe('readStylesheet', () => {
  it('reads app.css, whose accent is the one the contrast test relies on', () => {
    const root = readStylesheet(fileURLToPath(new URL('../app.css', import.meta.url))).tokens(':root');
    expect(root['--accent']).toBe('#2a6fe0');
  });
});
