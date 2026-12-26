import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { wordsOf } from '../settings/table';
import type { WebEngine } from '../types';
import { MOST_WEB_ADDRESS, engineName, ownFallsBack, webAddressFits, webSearchUrl } from './engines';

interface Case {
  text: string;
  fits: boolean;
  why: string;
}
// The core reads the same file (`web_address_cases.json`) against its own copy of the rule.
const cases: Case[] = JSON.parse(readFileSync(fileURLToPath(new URL('../../../../crates/wowos-shell/src/web_address_cases.json', import.meta.url)), 'utf8'));

describe('webAddressFits', () => {
  it('judges every case of the table that the core is held to as it does', () => {
    expect(cases.length).toBeGreaterThanOrEqual(40);
    for (const { text, fits, why } of cases) expect(webAddressFits(text), `${JSON.stringify(text)}: ${why}`).toBe(fits);
  });

  it('is as long at the most as the core takes', () => {
    expect(MOST_WEB_ADDRESS).toBe(500);
    const source = readFileSync(fileURLToPath(new URL('../../../../crates/wowos-shell/src/model.rs', import.meta.url)), 'utf8');
    expect(source).toContain(`MOST_WEB_ADDRESS: usize = ${MOST_WEB_ADDRESS}`);
  });
});

describe('the engines', () => {
  it('has an address and a name for every word of the table but the person\'s own, and falls back to Bing for what it does not know', () => {
    for (const word of wordsOf('search.webEngine').filter((w) => w !== 'own')) {
      expect(webSearchUrl(word as WebEngine, 'a b&c'), word).toMatch(/^https:\/\/[^ ]+a%20b%26c$/);
      expect(engineName(word as WebEngine), word).toMatch(/^[A-Z]/);
    }
    expect(webSearchUrl('duckduckgo', 'a b&c')).toBe('https://duckduckgo.com/?q=a%20b%26c');
    expect(webSearchUrl('nothing' as WebEngine, 'x')).toBe(webSearchUrl('bing', 'x'));
  });

  it('searches with the person\'s own address, with what was typed put where %s is and nowhere else', () => {
    const own = 'https://search.example.org/find/%s?lang=en';
    expect(webSearchUrl('own', 'a b&c%s', own)).toBe('https://search.example.org/find/a%20b%26c%25s?lang=en');
    expect(engineName('own', own)).toBe('search.example.org');
    expect(engineName('own', 'https://www.example.org/?q=%s')).toBe('example.org');
    expect(ownFallsBack('own', own)).toBe(false);
  });

  it('searches with Bing, and says so, when the person\'s own engine has no address that fits', () => {
    for (const address of ['', 'http://example.org/?q=%s', 'https://example.org/', 'https://user@example.org/?q=%s']) {
      expect(webSearchUrl('own', 'cats', address), address).toBe(webSearchUrl('bing', 'cats'));
      expect(engineName('own', address), address).toBe('Bing');
      expect(ownFallsBack('own', address), address).toBe(true);
    }
    // Another engine is never "falling back", whatever address is kept.
    expect(ownFallsBack('google', '')).toBe(false);
    expect(webSearchUrl('google', 'cats', 'https://example.org/?q=%s')).toBe(webSearchUrl('google', 'cats'));
  });
});

describe('what never throws', () => {
  // The rule lets these through, and a browser's `new URL` refuses some of them: the name of the row is still the host as it was typed.
  const awkward = ['https://a.0x1/?q=%s', 'https://a.0xzz.0x1/?q=%s', 'https://[1]/?q=%s'];

  it('takes no address that `new URL` refuses for a number in hexadecimal at its end, and names a row by the host of the address as it stands', () => {
    expect(() => new URL('https://a.0xzz.0x1/')).toThrow();
    expect(webAddressFits('https://a.0xzz.0x1/?q=%s')).toBe(false);
    expect(engineName('own', 'https://a.0xzz.0x1/?q=%s')).toBe('Bing');
    expect(engineName('own', 'HTTPS://WWW.Example.COM:8443/s?q=%s')).toBe('example.com');
  });

  it('gives a name and an address for whatever stands in the settings, and the usual engine for a word or an address that is no good', () => {
    const addresses = [...awkward, 'https://example.com:99999/?q=%s', 'https://example.123/?q=%s', 'https://1.2.3.4.5/q=%s', 'https://999.999.999.999/%s', '', ' '];
    for (const address of [...addresses, null, undefined, 7, {}] as unknown as string[]) {
      for (const engine of ['own', 'bing', 'google', 'nothing', '__proto__', 'constructor', 'toString'] as WebEngine[]) {
        expect(() => engineName(engine, address), `${engine} ${String(address)}`).not.toThrow();
        expect(() => webSearchUrl(engine, 'cats', address), `${engine} ${String(address)}`).not.toThrow();
        expect(engineName(engine, address)).toMatch(/\S/);
        expect(webSearchUrl(engine, 'cats', address)).toMatch(/^https:\/\/[^ ]+$/);
      }
    }
    for (const word of ['__proto__', 'constructor', 'toString']) expect(engineName(word as WebEngine)).toBe('Bing');
  });

  it('writes a lone half of a pair as the replacement character, where `encodeURIComponent` throws', () => {
    expect(() => encodeURIComponent('a\ud800b')).toThrow();
    expect(webSearchUrl('bing', 'a\ud800b')).toBe('https://www.bing.com/search?q=a%EF%BF%BDb');
    expect(webSearchUrl('bing', '\udc00')).toBe('https://www.bing.com/search?q=%EF%BF%BD');
    // A whole pair is no lone half.
    expect(webSearchUrl('bing', '\ud83d\ude00')).toBe('https://www.bing.com/search?q=%F0%9F%98%80');
  });
});
