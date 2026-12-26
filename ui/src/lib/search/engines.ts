// The places Search can send a web search to, and the rule for the address of one's own. The core holds the rule for the address as well
// (`web_address_fits` in `crates/wowos-shell/src/settings.rs`), and `web_address_cases.json` holds both languages to it.

import type { WebEngine } from '../types';

/** The longest address of one's own engine, in characters: `MOST_WEB_ADDRESS` of the core. */
export const MOST_WEB_ADDRESS = 500;

/** The names of a host that are the four numbers of an IPv4 address: each a whole number up to 255, written without a leading zero (010 is 8 to some programs). */
const isIpv4 = (names: string[]): boolean => names.length === 4 && names.every((name) => /^(?:0|[1-9][0-9]{0,2})$/.test(name) && Number(name) <= 255);

/**
 * Whether `text` may be the address of the person's own web search (`settings::web_address_fits`): empty, or an `https` address without spaces
 * or control characters, whose host (and port) is made of names of letters, digits and hyphens with at least one dot and no user name, in
 * which `%s` stands once behind the host, and every other percent sign starts an escape. A port is a number from 1 to 65535. A host whose last name
 * is a number, in digits or in hexadecimal, is one to a browser, so it must be an IPv4 address of four right numbers: `example.123`, `1.2.3` and
 * `example.0x1` would be other hosts than they look, or none.
 */
export function webAddressFits(text: string): boolean {
  if (typeof text !== 'string') return false;
  if (text === '') return true;
  if ([...text].length > MOST_WEB_ADDRESS || /[\p{Cc}\p{White_Space}]/u.test(text) || /%(?!s|[0-9A-Fa-f]{2})/.test(text)) return false;
  if (!/^https:\/\//i.test(text)) return false;
  const rest = text.slice(8);
  const cut = rest.search(/[/?#]/);
  const authority = cut < 0 ? rest : rest.slice(0, cut);
  const behind = cut < 0 ? '' : rest.slice(cut);
  const colon = authority.indexOf(':');
  const host = colon < 0 ? authority : authority.slice(0, colon);
  const port = colon < 0 ? null : authority.slice(colon + 1);
  const portFits = port === null || (/^[0-9]{1,5}$/.test(port) && Number(port) >= 1 && Number(port) <= 65535);
  const names = host.split('.');
  const namesFit = names.length > 1 && names.every((name) => /^[A-Za-z0-9-]+$/.test(name)) && (!/^(?:[0-9]+|0x[0-9a-f]*)$/i.test(names[names.length - 1]!) || isIpv4(names));
  return portFits && namesFit && behind.split('%s').length === 2;
}

/** The engines that have an address of ours, with the name a person knows them by (names of products, which are not translated) and where a search goes. */
const engines: Record<Exclude<WebEngine, 'own'>, { name: string; url: string }> = {
  bing: { name: 'Bing', url: 'https://www.bing.com/search?q=' },
  google: { name: 'Google', url: 'https://www.google.com/search?q=' },
  duckduckgo: { name: 'DuckDuckGo', url: 'https://duckduckgo.com/?q=' },
  brave: { name: 'Brave', url: 'https://search.brave.com/search?q=' },
  ecosia: { name: 'Ecosia', url: 'https://www.ecosia.org/search?q=' },
  startpage: { name: 'Startpage', url: 'https://www.startpage.com/do/search?query=' },
};

/** The engine used when none is known, or when the person's own has no address that fits. */
const FALLBACK = engines.bing;

/** The engine a word stands for: Bing for a word that is not one of ours (the person's own engine has no entry here), whatever stands in the settings. */
const known = (engine: string): { name: string; url: string } => (Object.hasOwn(engines, engine) ? engines[engine as keyof typeof engines] : FALLBACK);

/** The address of the person's own engine, when that is the engine and it can be used. */
const ownAddress = (engine: WebEngine, address: string): string | null =>
  engine === 'own' && typeof address === 'string' && address !== '' && webAddressFits(address) ? address : null;

/** Whether the person asked for their own engine and cannot have it, because there is no address that fits: Bing is used, and the row says so. */
export const ownFallsBack = (engine: WebEngine, address: string): boolean => engine === 'own' && ownAddress(engine, address) === null;

/**
 * The name of the engine for a row: the host of the person's own address, which is what they would know it by. Never throws: the host is read from the
 * text of an address that fits (`new URL` could refuse one that does), and a row that cannot be named is Bing's.
 */
export function engineName(engine: WebEngine, address = ''): string {
  const own = ownAddress(engine, address);
  if (own) {
    const authority = own.slice('https://'.length).split(/[/?#]/, 1)[0]!;
    const host = authority.replace(/:[0-9]+$/, '').toLowerCase().replace(/^www\./, '');
    if (host !== '') return host;
  }
  return engine === 'own' ? FALLBACK.name : known(engine).name;
}

/** A half of a pair of UTF-16 units that has no other half: `encodeURIComponent` throws at it, and a paste can bring one. */
const LONE_HALF = /[\ud800-\udbff](?![\udc00-\udfff])|(?<![\ud800-\udbff])[\udc00-\udfff]/g;

/** The address that searches the web for `query`. Never throws: a lone half of a pair is written as the replacement character. */
export function webSearchUrl(engine: WebEngine, query: string, address = ''): string {
  const own = ownAddress(engine, address);
  const typed = encodeURIComponent(query.replace(LONE_HALF, '\ufffd'));
  if (own) return own.replace('%s', () => typed);
  return (engine === 'own' ? FALLBACK : known(engine)).url + typed;
}
