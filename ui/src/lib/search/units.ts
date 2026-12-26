import { copyNumber, englishStyle, figuresFor, formatNumber, readNumber, type NumberStyle } from './calc';

// Unit conversion typed into Search: "12 km in miles", "72 f to c", "1.5 gb as mb". Like the
// calculator this is a plain function from what was typed to an answer, or null when the text is
// not a conversion. Nothing here reads the network, so currency is not covered.
//
// Letter case is ignored ("KM", "Km" and "km" are the same), with one exception, data sizes:
// there the capitals mean something. "mb" and "MB" are megabytes, because nobody who types "mb"
// into a search box means a thousandth of a bit, but "Mb" (capital prefix, small b) is the
// megabit, as on a broadband plan. A lone capital "B" is a byte; a lone small "b" is left alone.
//
// A symbol can name two units: "m" is a metre or a minute, "oz" an ounce or a fluid ounce, "c" a
// degree Celsius or a cup, "t" a tonne or a teaspoon, "pt" a pint or a typographer's point. Each
// name therefore keeps every unit it may mean, likeliest first, and the other side of the
// conversion decides: the first pair that measures the same kind of thing wins. "8 oz in ml" is
// fluid, "8 oz in g" is weight, "5 m in s" is minutes. When both sides are open ("5 oz in oz") the
// likelier reading is taken, and when no pair fits there is no conversion at all.

type Dimension = 'length' | 'mass' | 'temperature' | 'volume' | 'area' | 'speed' | 'time' | 'data';

interface Unit {
  /** Written after the number in the answer. Never plural: "1 US cup", "2 US cup". */
  symbol: string;
  dimension: Dimension;
  /**
   * How many of the dimension's base unit one of these is. The bases are the metre, kilogram,
   * litre, square metre, metre per second, second and byte. Not used for temperatures.
   */
  factor: number;
  /** Temperatures are not plain multiples of one another, so they go through kelvin instead. */
  kelvin?: { to: (value: number) => number; from: (kelvin: number) => number };
}

/** Every name a unit is typed by, lower case, with the units each name can mean. */
const table = new Map<string, Unit[]>();

function add(unit: Unit, names: string[]): Unit {
  for (const name of names) {
    const known = table.get(name);
    if (known) known.push(unit);
    else table.set(name, [unit]);
  }
  return unit;
}

function linear(symbol: string, dimension: Dimension, factor: number): Unit {
  return { symbol, dimension, factor };
}

/** The singular and plural of each spelling: spell('kilo', 'meter', 'metre') is kilometer, kilometers, kilometre, kilometres. */
function spell(prefix: string, ...bases: string[]): string[] {
  return bases.flatMap((base) => [`${prefix}${base}`, `${prefix}${base}s`]);
}

// The order of the blocks below is the order of preference for a symbol with two meanings:
// "m" is the metre before it is the minute, "oz" the ounce before the fluid ounce.

// --- Length, area and the cubic units of volume ----------------------------------------------

// The inch is 25.4 mm exactly (the international yard and pound agreement of 1959); the rest of
// the everyday imperial lengths are defined from it, so none of these numbers is rounded.
const INCH = 0.0254;
const FOOT = 12 * INCH;
const YARD = 3 * FOOT;
const MILE = 1760 * YARD; // 1609.344 m

interface LengthKind {
  symbol: string;
  factor: number;
  short: string[];
  words: string[];
  /** Also known as a square of itself ("sq ft") and a cube of itself ("cubic feet"). */
  area?: boolean;
  cube?: boolean;
  /** Other names for the cube. */
  cubeAlso?: string[];
}

const lengthKinds: LengthKind[] = [
  { symbol: 'nm', factor: 1e-9, short: ['nm'], words: spell('nano', 'meter', 'metre') },
  { symbol: '\u00b5m', factor: 1e-6, short: ['\u00b5m', 'um'], words: [...spell('micro', 'meter', 'metre'), 'micron', 'microns'] },
  { symbol: 'mm', factor: 1e-3, short: ['mm'], words: spell('milli', 'meter', 'metre'), area: true, cube: true },
  { symbol: 'cm', factor: 1e-2, short: ['cm'], words: spell('centi', 'meter', 'metre'), area: true, cube: true, cubeAlso: ['cc'] },
  { symbol: 'm', factor: 1, short: ['m'], words: spell('', 'meter', 'metre'), area: true, cube: true },
  { symbol: 'km', factor: 1e3, short: ['km'], words: spell('kilo', 'meter', 'metre'), area: true },
  { symbol: 'in', factor: INCH, short: ['in'], words: ['inch', 'inches'], area: true, cube: true },
  { symbol: 'ft', factor: FOOT, short: ['ft'], words: ['foot', 'feet'], area: true, cube: true },
  { symbol: 'yd', factor: YARD, short: ['yd', 'yds'], words: ['yard', 'yards'], area: true, cube: true },
  { symbol: 'mi', factor: MILE, short: ['mi'], words: ['mile', 'miles'], area: true },
  // The nautical mile is exactly 1852 m. "nm" stays the nanometre; the sea mile is only "nmi".
  { symbol: 'nmi', factor: 1852, short: ['nmi'], words: ['nautical mile', 'nautical miles'] },
];

for (const kind of lengthKinds) {
  add(linear(kind.symbol, 'length', kind.factor), [...kind.short, ...kind.words]);
  if (kind.area) {
    // "m2", "sq m", "sqm", "square meters", "sq meters". The superscript and "^2" forms are turned
    // into "m2" before the lookup.
    const names = [
      ...kind.short.flatMap((s) => [`${s}2`, `sq ${s}`, `sq${s}`]),
      ...kind.words.flatMap((w) => [`square ${w}`, `sq ${w}`]),
    ];
    add(linear(`${kind.symbol}\u00b2`, 'area', kind.factor ** 2), names);
  }
  if (kind.cube) {
    // A cubic length is a volume. The litre is the base of volume, and a cubic metre is 1000 of them.
    const names = [
      ...kind.short.flatMap((s) => [`${s}3`, `cu ${s}`]),
      ...kind.words.flatMap((w) => [`cubic ${w}`, `cu ${w}`]),
      ...(kind.cubeAlso ?? []),
    ];
    add(linear(`${kind.symbol}\u00b3`, 'volume', kind.factor ** 3 * 1000), names);
  }
}

// --- Mass ------------------------------------------------------------------------------------

const POUND = 0.45359237; // kg, exactly

add(linear('\u00b5g', 'mass', 1e-9), ['\u00b5g', 'ug', 'mcg', ...spell('micro', 'gram', 'gramme')]);
add(linear('mg', 'mass', 1e-6), ['mg', ...spell('milli', 'gram', 'gramme')]);
add(linear('g', 'mass', 1e-3), ['g', ...spell('', 'gram', 'gramme')]);
add(linear('kg', 'mass', 1), ['kg', 'kgs', 'kilo', 'kilos', ...spell('kilo', 'gram', 'gramme')]);
add(linear('t', 'mass', 1000), ['t', ...spell('', 'tonne'), 'metric ton', 'metric tons']);
add(linear('lb', 'mass', POUND), ['lb', 'lbs', 'pound', 'pounds']);
add(linear('oz', 'mass', POUND / 16), ['oz', 'ounce', 'ounces']);
add(linear('st', 'mass', 14 * POUND), ['st', 'stone', 'stones']);
// A bare "ton" is the US short ton, the same choice as the US gallon below, and the answer says
// "short ton" so that nobody reads it as the metric tonne or the British ton. The long ton is the
// British one, and the metric tonne is "t" or "tonne".
add(linear('short ton', 'mass', 2000 * POUND), ['ton', 'tons', 'short ton', 'short tons', 'us ton', 'us tons']);
add(linear('long ton', 'mass', 2240 * POUND), ['long ton', 'long tons', 'uk ton', 'uk tons', 'imperial ton', 'imperial tons']);
// Precious metals are weighed in troy ounces, which are heavier than the ordinary ounce.
add(linear('ozt', 'mass', 0.0311034768), ['ozt', 'troy oz', 'troy ounce', 'troy ounces']);
add(linear('ct', 'mass', 0.0002), ['ct', 'carat', 'carats']);

// --- Temperature -----------------------------------------------------------------------------

// Each scale says how to reach kelvin and how to come back. "c" is the Celsius scale before it
// is the cup, and "f" has no other meaning here.
add(
  { symbol: '\u00b0C', dimension: 'temperature', factor: 1, kelvin: { to: (c) => c + 273.15, from: (k) => k - 273.15 } },
  ['c', 'celsius', 'centigrade'],
);
add(
  { symbol: '\u00b0F', dimension: 'temperature', factor: 1, kelvin: { to: (f) => ((f + 459.67) * 5) / 9, from: (k) => (k * 9) / 5 - 459.67 } },
  ['f', 'fahrenheit'],
);
add({ symbol: 'K', dimension: 'temperature', factor: 1, kelvin: { to: (k) => k, from: (k) => k } }, ['k', 'kelvin', 'kelvins']);

// --- Volume ----------------------------------------------------------------------------------

// Where a name is used on both sides of the Atlantic, the US one is meant unless "uk",
// "imperial" or "imp" is written before it. The answer says which was meant ("US pt", "imp pt"),
// so that a British pint is never taken for the 473 ml one. A US customary gallon is exactly 231
// cubic inches, 3.785411784 litres, and the other measures are its fixed fractions (a fluid ounce
// is 1/128, a cup 1/16, a pint 1/8, a quart 1/4, a tablespoon 1/256 and a teaspoon 1/768 of it). The
// imperial gallon is 4.54609 litres by definition, and its fluid ounce is 1/160 of it. The cup,
// tablespoon and teaspoon have no imperial forms: British recipes use 15 ml and 5 ml spoons, so
// someone who means those should type the millilitres. The US cup here is the customary 8 fluid
// ounces (236.6 ml), not the 240 ml of nutrition labels or the 250 ml metric cup.
const GALLON = 3.785411784; // litres
const IMPERIAL_GALLON = 4.54609; // litres

/** The names as they are, and with "us" in front: "us gal", "us pint". */
const us = (names: string[]) => [...names, ...names.map((n) => `us ${n}`)];
const imperial = (names: string[]) => ['uk', 'imperial', 'imp'].flatMap((region) => names.map((n) => `${region} ${n}`));

add(linear('mL', 'volume', 1e-3), ['ml', ...spell('milli', 'liter', 'litre')]);
add(linear('cL', 'volume', 1e-2), ['cl', ...spell('centi', 'liter', 'litre')]);
add(linear('dL', 'volume', 0.1), ['dl', ...spell('deci', 'liter', 'litre')]);
add(linear('L', 'volume', 1), ['l', 'ltr', 'ltrs', ...spell('', 'liter', 'litre')]);
add(linear('tsp', 'volume', GALLON / 768), [...us(['tsp', 'tsps', 'teaspoon', 'teaspoons']), 't']);
add(linear('tbsp', 'volume', GALLON / 256), us(['tbsp', 'tbsps', 'tbs', 'tablespoon', 'tablespoons']));
add(linear('US fl oz', 'volume', GALLON / 128), [...us(['fl oz', 'floz', 'fluid ounce', 'fluid ounces']), 'oz']);
add(linear('US cup', 'volume', GALLON / 16), [...us(['cup', 'cups']), 'c']);
add(linear('US pt', 'volume', GALLON / 8), us(['pt', 'pts', 'pint', 'pints']));
add(linear('US qt', 'volume', GALLON / 4), us(['qt', 'qts', 'quart', 'quarts']));
add(linear('US gal', 'volume', GALLON), us(['gal', 'gals', 'gallon', 'gallons']));
add(linear('imp fl oz', 'volume', IMPERIAL_GALLON / 160), imperial(['fl oz', 'floz', 'fluid ounce', 'fluid ounces']));
add(linear('imp pt', 'volume', IMPERIAL_GALLON / 8), imperial(['pt', 'pts', 'pint', 'pints']));
add(linear('imp qt', 'volume', IMPERIAL_GALLON / 4), imperial(['qt', 'qts', 'quart', 'quarts']));
add(linear('imp gal', 'volume', IMPERIAL_GALLON), imperial(['gal', 'gals', 'gallon', 'gallons']));

// --- Area ------------------------------------------------------------------------------------

add(linear('ha', 'area', 1e4), ['ha', 'hectare', 'hectares']);
// The international acre is 4840 square yards.
add(linear('ac', 'area', 4840 * YARD ** 2), ['ac', 'acre', 'acres']);

// --- Speed -----------------------------------------------------------------------------------

// Anything else of the form "length per time" ("ft/min", "miles per minute") is put together from
// its two halves when it is looked up, see `compound`.
add(linear('m/s', 'speed', 1), ['mps']);
add(linear('km/h', 'speed', 1000 / 3600), ['kph', 'kmh', 'kmph']);
add(linear('mph', 'speed', MILE / 3600), ['mph', 'mi/h', 'mi/hr', 'mile per hour', 'miles per hour']);
// The knot is one nautical mile per hour.
add(linear('kn', 'speed', 1852 / 3600), ['kn', 'kt', 'kts', 'knot', 'knots']);

// --- Time ------------------------------------------------------------------------------------

// A calendar year has no one length. The average year of the Gregorian calendar, 365.2425 days
// (31,556,952 s), is used because it is the calendar in use and keeps 12 months a year; a month
// is a twelfth of it, 30.436875 days. "1 year in days" therefore says 365.2425, not 365.
const YEAR = 365.2425 * 86400;

add(linear('ns', 'time', 1e-9), ['ns', 'nsec', ...spell('nano', 'second')]);
add(linear('\u00b5s', 'time', 1e-6), ['\u00b5s', 'us', 'usec', ...spell('micro', 'second')]);
add(linear('ms', 'time', 1e-3), ['ms', 'msec', 'msecs', ...spell('milli', 'second')]);
add(linear('s', 'time', 1), ['s', 'sec', 'secs', ...spell('', 'second')]);
add(linear('min', 'time', 60), ['min', 'mins', 'minute', 'minutes', 'm']);
add(linear('h', 'time', 3600), ['h', 'hr', 'hrs', 'hour', 'hours']);
add(linear('d', 'time', 86400), ['d', 'day', 'days']);
add(linear('wk', 'time', 604800), ['wk', 'wks', 'week', 'weeks', 'w']);
add(linear('mo', 'time', YEAR / 12), ['mo', 'mos', 'month', 'months']);
add(linear('yr', 'time', YEAR), ['yr', 'yrs', 'y', 'year', 'years']);

// --- Data size -------------------------------------------------------------------------------

// kB, MB and GB are powers of 1000 and KiB, MiB and GiB powers of 1024, as the standards
// (SI and IEC 80000-13) have it. Decimal is the default because it is what storage makers, phone
// plans and most of the world's software count in, so "1.5 gb in mb" is 1,500. The binary names
// are there for anyone who means 1024: Windows' own File Explorer counts in 1024s but writes
// "MB" and "GB", so a size read off Explorer is better typed as MiB or GiB.
add(linear('B', 'data', 1), ['byte', 'bytes']);
add(linear('bit', 'data', 1 / 8), ['bit', 'bits']);

const dataPrefixes = [
  { letter: 'k', decimal: 1e3, words: ['kilo', 'kibi'] },
  { letter: 'm', decimal: 1e6, words: ['mega', 'mebi'] },
  { letter: 'g', decimal: 1e9, words: ['giga', 'gibi'] },
  { letter: 't', decimal: 1e12, words: ['tera', 'tebi'] },
  { letter: 'p', decimal: 1e15, words: ['peta', 'pebi'] },
] as const;

/** The data units that are told apart by the case of their symbol, by "kB", "kb", "kiB", "kib" and so on. */
const dataBySymbol = new Map<string, Unit>();

for (const [step, p] of dataPrefixes.entries()) {
  const binary = 1024 ** (step + 1);
  // SI writes the kilo prefix in lower case and the rest in capitals.
  const si = p.letter === 'k' ? 'k' : p.letter.toUpperCase();
  const iec = p.letter.toUpperCase();
  const [decimalWord, binaryWord] = p.words;
  dataBySymbol.set(`${p.letter}B`, add(linear(`${si}B`, 'data', p.decimal), spell(decimalWord, 'byte')));
  dataBySymbol.set(`${p.letter}iB`, add(linear(`${iec}iB`, 'data', binary), spell(binaryWord, 'byte')));
  dataBySymbol.set(`${p.letter}b`, add(linear(`${si}bit`, 'data', p.decimal / 8), [`${p.letter}bit`, `${p.letter}bits`, ...spell(decimalWord, 'bit')]));
  dataBySymbol.set(`${p.letter}ib`, add(linear(`${iec}ibit`, 'data', binary / 8), [`${p.letter}ibit`, `${p.letter}ibits`, ...spell(binaryWord, 'bit')]));
}

const byteUnit = table.get('byte')![0]!;

/** "MB", "mb", "Mb", "KiB": which data unit the case of a symbol points at, if it is one. */
function dataUnit(text: string): Unit | null {
  const m = /^([kmgtp]?)(i?)(b)$/i.exec(text);
  if (!m) return null;
  const prefix = m[1] ?? '';
  const binary = (m[2] ?? '') !== '';
  const letter = m[3] ?? '';
  if (prefix === '') return !binary && letter === 'B' ? byteUnit : null;
  // A capital prefix with a small b is the bit; everything else a byte.
  const bit = letter === 'b' && prefix === prefix.toUpperCase();
  return dataBySymbol.get(`${prefix.toLowerCase()}${binary ? 'i' : ''}${bit ? 'b' : 'B'}`) ?? null;
}

// --- Typographic point -----------------------------------------------------------------------

// Added last so that a bare "pt" is a pint first: it is a point only next to another length.
// The desktop-publishing point is exactly 1/72 inch.
add(linear('pt', 'length', INCH / 72), ['pt', 'pts', 'point', 'points']);

// --- Reading what was typed ------------------------------------------------------------------

/** Words that join the two units. "=" and the arrows are turned into this one before splitting. */
const joiners = new Set(['in', 'to', 'into', 'as', '=']);

/**
 * Significant digits shown: enough for 1.609344 and 0.4535924, short enough to read at a glance.
 * An answer with more digits left of the point keeps all of them (see `figuresFor` in calc.ts).
 */
const SIGNIFICANT = 7;

/** Writes a typed unit the way the table spells it: lower case, no dots, "m2" for "m²" and "m^2". */
function normalise(text: string): { key: string; degrees: boolean } {
  let key = text
    .trim()
    .toLowerCase()
    .replace('\u2103', '\u00b0c')
    .replace('\u2109', '\u00b0f')
    .replace(/[\u00ba\u02da]/g, '\u00b0')
    // The Greek letter mu is what some keyboards give for the micro sign.
    .replace(/\u03bc/g, '\u00b5')
    .replace(/\u00b2/g, '2')
    .replace(/\u00b3/g, '3')
    .replace(/\^([23])/g, '$1')
    .replace(/\./g, '')
    .replace(/\s+/g, ' ');
  // "°c", "deg c" and "degrees celsius" can only be temperatures, which settles "c" (cup) for good.
  const marked = /^(?:\u00b0\s*|(?:degrees?|deg)\s+)/.exec(key);
  if (marked) key = key.slice(marked[0].length);
  return { key, degrees: marked !== null };
}

/** "km/h", "m/min", "miles per hour": a length over a time, built when it is asked for. */
function compound(key: string): Unit[] {
  const parts = key.split(/\s*\/\s*|\s+per\s+/);
  if (parts.length !== 2) return [];
  const made: Unit[] = [];
  for (const over of table.get(parts[0]!) ?? []) {
    for (const per of table.get(parts[1]!) ?? []) {
      if (over.dimension === 'length' && per.dimension === 'time') made.push(linear(`${over.symbol}/${per.symbol}`, 'speed', over.factor / per.factor));
    }
  }
  return made;
}

/** Every unit that `text` could be a name for, likeliest first. */
function lookup(text: string): Unit[] {
  const data = dataUnit(text.trim());
  if (data) return [data];
  const { key, degrees } = normalise(text);
  const found = table.get(key) ?? compound(key);
  return degrees ? found.filter((unit) => unit.dimension === 'temperature') : found;
}

/** A data unit that counts bits and has a prefix ("Mbit", "kbit", "Gibit"); the bare "bit" names no scale. */
const isPrefixedBit = (unit: Unit) => unit.dimension === 'data' && /^[kKMGTP]i?bit$/.test(unit.symbol);

/**
 * "kb" is the standard symbol of the kilobit (the kilobyte is "kB"); on its own it is read as a kilobyte,
 * which is how most people write one. Next to a unit that is plainly a number of bits ("Mb", "megabits")
 * it is the kilobit: whoever wrote "Mb" knows the difference, and "5 Mb in kb" is 5,000 kbit, not 625 kB, an
 * eightfold gap for anyone converting a line speed. A lower-case "mb" or "gb" has no such standing, since
 * the standard writes them "Mb" and "Gb", so those stay bytes.
 */
function readKilobits(side: Unit[], typed: string, other: Unit[]): Unit[] {
  return typed.trim() === 'kb' && other.some(isPrefixedBit) ? lookup('Kb') : side;
}

/** The first way of reading both sides so that they measure the same kind of thing. */
function pair(from: Unit[], to: Unit[]): [Unit, Unit] | null {
  for (const a of from) {
    for (const b of to) {
      if (a.dimension === b.dimension) return [a, b];
    }
  }
  return null;
}

function convertValue(value: number, from: Unit, to: Unit): number | null {
  let out: number;
  if (from.kelvin && to.kelvin) {
    // Rounding the middle step hides the binary dust that would turn 32 F into 5.7e-14 C.
    let kelvin = Number(from.kelvin.to(value).toPrecision(12));
    // Nothing is colder than absolute zero: an answer below it would be nonsense, so give none.
    if (kelvin < 0) {
      if (kelvin < -1e-9) return null;
      kelvin = 0;
    }
    out = to.kelvin.from(kelvin);
  } else {
    out = (value * from.factor) / to.factor;
  }
  return Number.isFinite(out) ? out : null;
}

export interface Conversion {
  /** What was understood to the left of the joining word, such as "12 km". */
  from: string;
  /** The answer as shown, such as "7.456454 mi". */
  shown: string;
  /** The answer as copied: the same, without the commas that group digits. */
  copy: string;
  /** The answer's number alone, rounded as shown (seven figures, or every digit left of the point up to sixteen), and its unit. */
  value: number;
  unit: string;
}

function answer(amount: number, from: Unit, to: Unit, style: NumberStyle): Conversion | null {
  const converted = convertValue(amount, from, to);
  if (converted === null) return null;
  // Seven significant figures leave no 3.0000000000004, but never at the cost of a digit left of the
  // point: 4 GiB is 4,294,967,296 bytes and not 4,294,967,000, and a pebibyte is all sixteen digits
  // of 1,125,899,906,842,624 (the rule is figuresFor's, shared with the calculator). Fifteen or
  // sixteen figures are still below the dust of binary fractions, so 3 ft in yd is exactly 1.
  // "|| 0" turns a negative zero into zero.
  const value = Number(converted.toPrecision(figuresFor(converted, SIGNIFICANT))) || 0;
  return {
    from: `${formatNumber(amount || 0, style)} ${from.symbol}`,
    shown: `${formatNumber(value, style)} ${to.symbol}`,
    copy: `${copyNumber(value, style)} ${to.symbol}`,
    value,
    unit: to.symbol,
  };
}

/**
 * Converts what was typed, such as `12 km in miles`, `72 f to c` or `90 km/h = mph`. Returns null
 * unless the text is a number, a known unit, a joining word (in, to, into, as, =) and a second
 * known unit of the same kind: "word in windows", "2 in 1 laptop" and "10 things to do" are not.
 *
 * Numbers are read and written the way the calculator's are, in the person's own style: "2,5 km"
 * is two and a half where the decimal mark is a comma, and nothing at all where it is a point.
 */
export function convertUnits(text: string, style: NumberStyle = englishStyle): Conversion | null {
  const typed = text.trim().replace(/^convert\s+/i, '');
  const negative = typed.startsWith('-') || typed.startsWith('\u2212');
  // The number is read by the calculator's own reader. A sign is the one thing it leaves out,
  // because there it is an operator.
  const number = readNumber(typed, negative || typed.startsWith('+') ? 1 : 0, style);
  if (!number) return null;
  const amount = negative ? -number.value : number.value;
  if (!Number.isFinite(amount)) return null;

  const rest = typed.slice(number.end).replace(/\s*(?:=>|->|\u2192|=)\s*/g, ' = ').trim();
  const words = rest.split(/\s+/);
  // Try each joining word in turn: "sq in to cm2" has an "in" in the first unit and joins at "to".
  for (let at = 1; at < words.length - 1; at++) {
    if (!joiners.has(words[at]!.toLowerCase())) continue;
    const typedFrom = words.slice(0, at).join(' ');
    const typedTo = words.slice(at + 1).join(' ');
    const left = lookup(typedFrom);
    const right = lookup(typedTo);
    const units = pair(readKilobits(left, typedFrom, right), readKilobits(right, typedTo, left));
    if (units) return answer(amount, units[0], units[1], style);
  }
  return null;
}
