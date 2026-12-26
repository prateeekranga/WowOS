// Arithmetic typed into Search. A small parser of its own: nothing typed here is ever run as code.

type Token =
  | { t: 'num'; v: number }
  | { t: 'name'; v: string }
  | { t: 'op'; v: '+' | '-' | '*' | '/' | '^' | '%' | '!' | '(' | ')' };

const functions: Record<string, (x: number) => number> = {
  sqrt: Math.sqrt,
  cbrt: Math.cbrt,
  abs: Math.abs,
  round: Math.round,
  floor: Math.floor,
  ceil: Math.ceil,
  ln: Math.log,
  log: Math.log10,
  exp: Math.exp,
  // Angles are in degrees: that is what people type into a search field.
  sin: (x) => Math.sin((x * Math.PI) / 180),
  cos: (x) => Math.cos((x * Math.PI) / 180),
  tan: (x) => Math.tan((x * Math.PI) / 180),
};

const constants: Record<string, number> = { pi: Math.PI, 'π': Math.PI, e: Math.E };

/** Words that stand for an operator. */
const words: Record<string, '*' | '/' | '+' | '-' | '^'> = {
  x: '*',
  times: '*',
  of: '*',
  over: '/',
  plus: '+',
  minus: '-',
};

/** The mark a locale writes between the whole and the fractional part of a number. */
export type Decimal = '.' | ',';

/**
 * How numbers are written where the person lives. Typing "3,14" means three and fourteen
 * hundredths in much of Europe and a mistake in English, so the calculator and the unit converter
 * both read and write numbers through one of these. Every function below takes it as its last
 * argument and defaults to English, so tests never depend on the machine they run on; Search
 * works out the real one once per query (see `numberStyle`).
 */
export interface NumberStyle {
  /** A locale tag that writes digits as 0-9, for showing results. */
  locale: string;
  decimal: Decimal;
  /**
   * The mark the locale puts between groups of digits ("," in English, "." in German, a space in
   * French). It decides whether a typed point is a group or a decimal point where the decimal mark
   * is a comma: only the German way, with a point, makes "1.250" a thousand and a quarter.
   */
  group: string;
}

export const englishStyle: NumberStyle = { locale: 'en-US', decimal: '.', group: ',' };

const styles = new Map<string, NumberStyle>();

/** The style of a locale such as "de-DE", or of this machine's when none is given. */
export function numberStyle(locale?: string): NumberStyle {
  const key = locale ?? '';
  const known = styles.get(key);
  if (known) return known;
  let style = englishStyle;
  try {
    const tag = locale ?? new Intl.NumberFormat().resolvedOptions().locale;
    // Latin digits whatever the locale: the reader below only knows 0-9.
    const latin = tag.includes('-u-') ? tag : `${tag}-u-nu-latn`;
    const parts = new Intl.NumberFormat(latin).formatToParts(1234567.5);
    const decimal = parts.find((part) => part.type === 'decimal')?.value === ',' ? ',' : '.';
    // Most languages group by a mark of their own (a space in French, Russian and Polish); none is
    // taken for English's comma when the locale does not say.
    style = { locale: latin, decimal, group: parts.find((part) => part.type === 'group')?.value ?? ',' };
  } catch {
    // An unknown locale tag: English is the safe way to write a number.
  }
  styles.set(key, style);
  return style;
}

// Digits written in groups: "1,250,000", and the way Indian locales write it, "12,34,567". Every
// separator is followed by exactly three digits (two in the Indian way), so "1,5" and "1,2345" are
// not groups. The first group never starts with 0, so "0.125" is a decimal and not 125 (and "0,500"
// is no number where the mark is a point, not 500). A comma is never a function's argument
// separator here: every function takes one.
const grouped: Record<Decimal, RegExp> = {
  '.': /^(?:[1-9]\d{0,2}(?:,\d{3})+|[1-9]\d?(?:,\d{2})+,\d{3})(?!\d)/,
  ',': /^[1-9]\d{0,2}(?:\.\d{3})+(?!\d)/,
};

/**
 * Reads the number that starts at `from`: digits, groups of digits, the decimal mark and an
 * optional exponent ("1,250.5", ".5", "2e3"). Gives its value and where it ends, or null when what
 * is there is no number ("1.2.3", "."). The unit converter reads numbers through this too, so
 * Search takes a number the same way wherever it is typed.
 *
 * Where the decimal mark is a point, a comma is only ever a group separator, and a comma that is
 * not one ("3,14") ends the number badly, which is no number at all: reading it as 314 would
 * answer a different question than the one asked. Where the decimal mark is a comma, the comma
 * is the mark and, in languages that group with a point (German, Spanish, Italian, Portuguese in
 * Brazil), a point groups digits ("1.250,5"). A point that cannot be a group ("3.14"), and any
 * point in a language that groups with a space (French, Russian, Polish), is taken as a decimal
 * point, since keyboards and habits vary.
 */
export function readNumber(text: string, from: number, style: NumberStyle = englishStyle): { value: number; end: number } | null {
  const rest = text.slice(from);
  const group = style.decimal === ',' && style.group !== '.' ? null : grouped[style.decimal].exec(rest);
  const whole = group ? group[0] : /^\d*/.exec(rest)![0];
  const mark = style.decimal === '.' ? /^\.\d*/ : group ? /^,\d*/ : /^[,.]\d*/;
  const fraction = mark.exec(rest.slice(whole.length))?.[0] ?? '';
  // Nothing but a mark ("." or ",") is not a number.
  if (whole === '' && fraction.length < 2) return null;
  let raw = `${whole.replace(/[.,]/g, '')}${fraction === '' ? '' : `.${fraction.slice(1)}`}`;
  let end = whole.length + fraction.length;
  const exponent = /^[eE][+-]?\d+/.exec(rest.slice(end));
  if (exponent) {
    raw += exponent[0];
    end += exponent[0].length;
  }
  // A mark or comma left over was neither a group nor a decimal point: "1.2.3", "1,5", "1,2345".
  if (rest[end] === '.' || rest[end] === ',') return null;
  const value = Number(raw);
  if (Number.isNaN(value)) return null;
  return { value, end: from + end };
}

function tokenize(text: string, style: NumberStyle): Token[] | null {
  const tokens: Token[] = [];
  let i = 0;
  while (i < text.length) {
    const c = text[i]!;
    if (c === ' ' || c === '\t' || c === '\u00a0') {
      i++;
    } else if ((c >= '0' && c <= '9') || c === '.' || c === style.decimal) {
      const number = readNumber(text, i, style);
      if (!number) return null;
      tokens.push({ t: 'num', v: number.value });
      i = number.end;
    } else if ('+-*/^%!()'.includes(c)) {
      tokens.push({ t: 'op', v: c as '+' });
      i++;
    } else if (c === '×' || c === '·') {
      tokens.push({ t: 'op', v: '*' });
      i++;
    } else if (c === '÷') {
      tokens.push({ t: 'op', v: '/' });
      i++;
    } else if (c === '−' || c === '–') {
      tokens.push({ t: 'op', v: '-' });
      i++;
    } else if (c === '√') {
      tokens.push({ t: 'name', v: 'sqrt' });
      i++;
    } else if (/[a-zπ]/i.test(c)) {
      let j = i;
      while (j < text.length && /[a-zπ]/i.test(text[j]!)) j++;
      const name = text.slice(i, j).toLowerCase();
      const op = words[name];
      if (op) tokens.push({ t: 'op', v: op });
      else if (name === 'mod') return null;
      else tokens.push({ t: 'name', v: name });
      i = j;
    } else {
      return null;
    }
  }
  return tokens;
}

function factorial(n: number): number {
  if (n < 0 || !Number.isInteger(n) || n > 170) return NaN;
  let out = 1;
  for (let k = 2; k <= n; k++) out *= k;
  return out;
}

/** A value, and whether it was written as a bare percentage ("10%"). */
interface Value {
  v: number;
  percent: boolean;
}

class Parser {
  private at = 0;
  /** Something was worked out, so this is a sum and not just a number. */
  worked = false;

  constructor(private readonly tokens: Token[]) {}

  private peek(): Token | undefined {
    return this.tokens[this.at];
  }

  private isOp(v: string): boolean {
    const tok = this.peek();
    return tok?.t === 'op' && tok.v === v;
  }

  done(): boolean {
    return this.at >= this.tokens.length;
  }

  expression(): number {
    let left = this.term().v;
    while (this.isOp('+') || this.isOp('-')) {
      const minus = this.isOp('-');
      this.at++;
      const right = this.term();
      // "200 + 10%" means ten percent more, as on a pocket calculator.
      const amount = right.percent ? left * right.v : right.v;
      left = minus ? left - amount : left + amount;
      this.worked = true;
    }
    return left;
  }

  private term(): Value {
    let left = this.unary();
    for (;;) {
      if (this.isOp('*') || this.isOp('/')) {
        const divide = this.isOp('/');
        this.at++;
        const right = this.unary().v;
        left = { v: divide ? left.v / right : left.v * right, percent: false };
        this.worked = true;
      } else if (this.peek()?.t === 'name' || this.isOp('(')) {
        // Written side by side: "2pi", "3(4+1)".
        left = { v: left.v * this.power().v, percent: false };
        this.worked = true;
      } else {
        return left;
      }
    }
  }

  /** A sign applies to the whole power: -2^2 is -4. */
  private unary(): Value {
    if (this.isOp('-')) {
      this.at++;
      const inner = this.unary();
      return { v: -inner.v, percent: inner.percent };
    }
    if (this.isOp('+')) {
      this.at++;
      return this.unary();
    }
    return this.power();
  }

  private power(): Value {
    const base = this.postfix();
    if (!this.isOp('^')) return base;
    this.at++;
    // Right to left, and the exponent may carry a sign: 2^3^2 is 2^9, 2^-1 is a half.
    const exponent = this.unary().v;
    this.worked = true;
    return { v: base.v ** exponent, percent: false };
  }

  private postfix(): Value {
    let value: Value = { v: this.primary(), percent: false };
    for (;;) {
      if (this.isOp('%')) {
        this.at++;
        value = { v: value.v / 100, percent: true };
        this.worked = true;
      } else if (this.isOp('!')) {
        this.at++;
        value = { v: factorial(value.v), percent: false };
        this.worked = true;
      } else {
        return value;
      }
    }
  }

  private primary(): number {
    const tok = this.peek();
    if (!tok) throw new Error('ended early');
    this.at++;
    if (tok.t === 'num') return tok.v;
    if (tok.t === 'name') {
      const fn = functions[tok.v];
      if (fn) {
        // "sqrt(16)" or "sqrt 16".
        this.worked = true;
        if (this.isOp('(')) {
          this.at++;
          const inner = this.expression();
          this.close();
          return fn(inner);
        }
        return fn(this.unary().v);
      }
      const constant = constants[tok.v];
      if (constant !== undefined) return constant;
      throw new Error(`unknown name ${tok.v}`);
    }
    if (tok.v === '(') {
      const inner = this.expression();
      this.close();
      return inner;
    }
    throw new Error(`unexpected ${tok.v}`);
  }

  private close(): void {
    // A missing bracket at the very end is forgiven: the sum is still being typed.
    if (this.done()) return;
    if (!this.isOp(')')) throw new Error('expected )');
    this.at++;
  }
}

/**
 * Works out a sum such as `12 * (3 + 4)` or `15% of 80`. Returns null when the text is not a sum:
 * a bare number, a word, or anything that does not make sense.
 */
export function calculate(text: string, style: NumberStyle = englishStyle): number | null {
  const tokens = tokenize(text.trim(), style);
  if (!tokens || tokens.length < 2) return null;
  try {
    const parser = new Parser(tokens);
    const value = parser.expression();
    if (!parser.done() || !parser.worked || !Number.isFinite(value)) return null;
    // Twelve significant figures hide the binary dust in sums like 0.1 + 0.2, but never at the cost
    // of a digit left of the point: 2^40 is 1,099,511,627,776 and not 1,099,511,627,780.
    return Number(value.toPrecision(figuresFor(value, 12)));
  } catch {
    return null;
  }
}

/**
 * How many significant figures to keep when rounding `value` to hide binary dust: at least
 * `least`, and every digit left of the decimal point where that is possible. A whole number below
 * 2^53 is held exactly by a double, so up to sixteen figures are kept (a pebibyte is
 * 1,125,899,906,842,624 bytes). Above it the last digits are dust, so fifteen are kept.
 * Both the calculator and the unit converter round with this, so they cannot disagree on 2^40.
 */
export function figuresFor(value: number, least: number): number {
  const size = Math.abs(value);
  // Past 2^53 no digit count says how many are exact (and from 1e21 the digits are written as a power, whose
  // length means nothing here): fifteen are what a double always carries.
  if (size > Number.MAX_SAFE_INTEGER) return Math.max(least, 15);
  return Math.min(16, Math.max(least, Math.trunc(size).toString().length));
}

/** Writes a result the way a person would: digits in groups, no needless decimals. */
export function formatNumber(value: number, style: NumberStyle = englishStyle): string {
  // A whole number a double holds exactly (below 2^53, about 9.007e15) is written in full, so a
  // petabyte is 1,000,000,000,000,000 and not 1e+15; larger ones, which are not exact, use powers.
  if (value !== 0 && (Math.abs(value) > Number.MAX_SAFE_INTEGER || Math.abs(value) < 1e-7)) {
    return value.toExponential(6).replace(/\.?0+e/, 'e').replace('.', style.decimal);
  }
  // Ten figures, not ten decimals, below one: 6.213712e-7 is written 0.0000006213712 and not
  // 0.0000006214, so what is drawn carries every figure the clipboard text does. From one up, ten
  // decimals keep 1/3 at 0.3333333333 and a whole number free of them.
  const digits = Math.abs(value) < 1 ? { maximumSignificantDigits: 10 } : { maximumFractionDigits: 10 };
  return value.toLocaleString(style.locale, digits);
}

/**
 * A number as it is put on the clipboard: every digit, no grouping, the decimal mark of the
 * person's locale so it pastes into their other programs. In English this is just `String(value)`.
 */
export function copyNumber(value: number, style: NumberStyle = englishStyle): string {
  return String(value).replace('.', style.decimal);
}
