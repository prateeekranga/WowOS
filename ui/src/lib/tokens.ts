// Reads the design tokens out of a stylesheet: the custom properties of the rules whose selector is a given one, and what a token comes to
// once the rules that apply to an element are laid over each other. The tests that pin colours and defaults use this on `app.css` itself,
// so that there is no second table that could drift from the file. Nothing in a surface imports it.

import { readFileSync } from 'node:fs';

/** One style rule of a stylesheet: the selectors of its list, the at-rules it stands inside (outermost first), and the text between its braces. */
export interface Rule {
  selectors: string[];
  within: string[];
  body: string;
}

/** The stylesheet without its comments. */
export function withoutComments(css: string): string {
  return css.replace(/\/\*[\s\S]*?\*\//g, '');
}

/** Whitespace of a selector made one space, so that `[data-material='liquid']  [data-scheme='dark']` is found however it is broken. */
function normal(selector: string): string {
  return selector.replace(/\s+/g, ' ').trim();
}

/** The comma-separated parts of a selector list that are not inside brackets or quotes (`:is(a, b)` stays whole). */
function splitList(list: string): string[] {
  const parts: string[] = [];
  let depth = 0;
  let quote = '';
  let from = 0;
  for (let i = 0; i < list.length; i++) {
    const c = list[i]!;
    if (quote) {
      if (c === quote) quote = '';
    } else if (c === '"' || c === "'") quote = c;
    else if (c === '(' || c === '[') depth++;
    else if (c === ')' || c === ']') depth--;
    else if (c === ',' && depth === 0) {
      parts.push(list.slice(from, i));
      from = i + 1;
    }
  }
  parts.push(list.slice(from));
  return parts.map(normal).filter(Boolean);
}

/** Every style rule at any depth, in the order they close, which for rules that do not nest is the order they are written. */
export function parseRules(css: string): Rule[] {
  const text = withoutComments(css);
  const rules: Rule[] = [];
  const open: { prelude: string; start: number }[] = [];
  let prelude = '';
  let quote = '';
  for (let i = 0; i < text.length; i++) {
    const c = text[i]!;
    if (quote) {
      if (c === quote) quote = '';
      prelude += c;
    } else if (c === '"' || c === "'") {
      quote = c;
      prelude += c;
    } else if (c === '{') {
      open.push({ prelude: normal(prelude), start: i + 1 });
      prelude = '';
    } else if (c === '}') {
      const block = open.pop();
      if (block && !block.prelude.startsWith('@')) {
        const within = open.map((b) => b.prelude).filter((p) => p.startsWith('@'));
        rules.push({ selectors: splitList(block.prelude), within, body: text.slice(block.start, i) });
      }
      prelude = '';
    } else if (c === ';' && open.every((b) => b.prelude.startsWith('@'))) {
      // `@import url(x);` and the like: a statement, not the start of a rule.
      prelude = '';
    } else prelude += c;
  }
  return rules;
}

/** The custom properties a rule's body declares, in the order written. Later ones of the same name replace earlier ones. */
function declared(body: string): Record<string, string> {
  const tokens: Record<string, string> = {};
  for (const d of body.matchAll(/(--[\w-]+)\s*:\s*([^;]+)/g)) tokens[d[1]!] = d[2]!.trim();
  return tokens;
}

/** The custom properties of several rules laid over each other, least specific first: what an element that all of them apply to has. */
export class Cascade {
  readonly #layers: readonly Record<string, string>[];

  constructor(layers: readonly Record<string, string>[]) {
    this.#layers = layers;
  }

  /** The token as it is written (`var(--x, 1px)` stays that way), or undefined when no layer declares it. */
  raw(name: string): string | undefined {
    for (let i = this.#layers.length - 1; i >= 0; i--) {
      const value = this.#layers[i]![name];
      if (value !== undefined) return value;
    }
    return undefined;
  }

  /**
   * The token with every `var(--x)` and `var(--x, fallback)` in it replaced: by what `--x` comes to here, or by the fallback when it has no
   * value (which may use `var()` itself). Throws for a token that has no value, and for one that refers to itself.
   */
  text(name: string): string {
    const value = this.#resolve(name, []);
    if (value === undefined) throw new Error(`${name} has no value here`);
    return value;
  }

  /** `text`, or undefined where it would throw for want of a value. */
  find(name: string): string | undefined {
    return this.#resolve(name, []);
  }

  #resolve(name: string, seen: string[]): string | undefined {
    if (seen.includes(name)) throw new Error(`${[...seen, name].join(' -> ')} goes round in a circle`);
    const raw = this.raw(name);
    return raw === undefined ? undefined : this.#fill(raw, [...seen, name]);
  }

  /** Replaces each `var(...)` of `text`, innermost last, so that a fallback is resolved only if it is used. */
  #fill(text: string, seen: string[]): string | undefined {
    let out = '';
    let from = 0;
    for (let at = text.indexOf('var(', from); at >= 0; at = text.indexOf('var(', from)) {
      let depth = 1;
      let end = at + 4;
      for (; end < text.length && depth > 0; end++) depth += text[end] === '(' ? 1 : text[end] === ')' ? -1 : 0;
      const inside = text.slice(at + 4, end - 1);
      const comma = inside.indexOf(',');
      const token = (comma < 0 ? inside : inside.slice(0, comma)).trim();
      const fallback = comma < 0 ? undefined : inside.slice(comma + 1).trim();
      const found = this.#resolve(token, seen) ?? (fallback === undefined ? undefined : this.#fill(fallback, seen));
      if (found === undefined) return undefined;
      out += text.slice(from, at) + found;
      from = end;
    }
    return out + text.slice(from);
  }
}

/** A parsed stylesheet. */
export class Stylesheet {
  readonly rules: readonly Rule[];

  constructor(css: string) {
    this.rules = parseRules(css);
  }

  /**
   * The custom properties of the rules whose selector list holds `selector` (written as in the file, spaces aside) and that stand inside the
   * at-rule `within`, or inside none by default: `tokens("[data-scheme='dark']")`, or `tokens(':root', '@media (forced-colors: active)')`.
   */
  tokens(selector: string, within?: string): Record<string, string> {
    const wanted = normal(selector);
    const inside = within === undefined ? [] : [normal(within)];
    const merged: Record<string, string> = {};
    for (const rule of this.rules) {
      const same = rule.within.length === inside.length && rule.within.every((w, i) => w === inside[i]);
      if (same && rule.selectors.includes(wanted)) Object.assign(merged, declared(rule.body));
    }
    return merged;
  }

  /**
   * What an element has that every one of the selectors applies to; the last wins where two declare the same token:
   * `cascade(':root', "[data-scheme='dark']")`.
   */
  cascade(...selectors: string[]): Cascade {
    return new Cascade(selectors.map((selector) => this.tokens(selector)));
  }
}

/** Reads a stylesheet from a file. */
export function readStylesheet(path: string): Stylesheet {
  return new Stylesheet(readFileSync(path, 'utf8'));
}
