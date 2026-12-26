import { describe, expect, it } from 'vitest';
import { calculate, copyNumber, formatNumber, numberStyle, readNumber } from './calc';
import { convertUnits } from './units';

const shown = (text: string) => convertUnits(text)?.shown ?? null;

// Written as escapes so the file reads the same in any editor.
const C = '\u00b0C';
const F = '\u00b0F';
const MU = '\u00b5';

describe('convertUnits: length', () => {
  it('converts the examples people type', () => {
    expect(shown('12 km in miles')).toBe('7.456454 mi');
    expect(shown('5 ft to m')).toBe('1.524 m');
    expect(shown('1 mile to km')).toBe('1.609344 km');
    expect(shown('12 in to cm')).toBe('30.48 cm');
    expect(shown('1 yd in ft')).toBe('3 ft');
    expect(shown('100 cm to m')).toBe('1 m');
    expect(shown('1 km to m')).toBe('1,000 m');
  });

  it('uses the exact definitions', () => {
    expect(shown('25.4 mm to in')).toBe('1 in');
    expect(shown('1 mi in ft')).toBe('5,280 ft');
    expect(shown('1 nmi to km')).toBe('1.852 km');
    expect(shown('1 nautical mile in m')).toBe('1,852 m');
    expect(shown('1 ft in cm')).toBe('30.48 cm');
  });

  it('knows the small ones, in either spelling of micro', () => {
    expect(shown(`1 mm in ${MU}m`)).toBe(`1,000 ${MU}m`);
    expect(shown('1 mm in um')).toBe(`1,000 ${MU}m`);
    expect(shown('1 mm in \u03bcm')).toBe(`1,000 ${MU}m`);
    expect(shown('1 micron in nm')).toBe('1,000 nm');
  });
});

describe('convertUnits: mass', () => {
  it('converts between pounds, ounces and kilograms exactly', () => {
    expect(shown('3.5 lb to kg')).toBe('1.587573 kg');
    expect(shown('1 lb in oz')).toBe('16 oz');
    expect(shown('1 kg to lb')).toBe('2.204623 lb');
    expect(shown('1 kilo to pounds')).toBe('2.204623 lb');
    expect(shown('1 oz in g')).toBe('28.34952 g');
    expect(shown('1 stone in lb')).toBe('14 lb');
    expect(shown('1 st in kg')).toBe('6.350293 kg');
  });

  it('tells the three tons apart', () => {
    expect(shown('1 ton in lb')).toBe('2,000 lb');
    expect(shown('1 ton in kg')).toBe('907.1847 kg');
    expect(shown('1 long ton in lb')).toBe('2,240 lb');
    expect(shown('1 long ton to kg')).toBe('1,016.047 kg');
    expect(shown('1 t in kg')).toBe('1,000 kg');
    expect(shown('1 tonne to lb')).toBe('2,204.623 lb');
    expect(shown('1 metric ton in kg')).toBe('1,000 kg');
  });

  it('knows the small and the precious', () => {
    expect(shown('500 mg in g')).toBe('0.5 g');
    expect(shown('1 g in mg')).toBe('1,000 mg');
    expect(shown('1 mcg to ug')).toBe(`1 ${MU}g`);
    expect(shown('1 ozt in g')).toBe('31.10348 g');
    expect(shown('5 ct in g')).toBe('1 g');
  });
});

describe('convertUnits: temperature', () => {
  it('converts the everyday ones', () => {
    expect(shown('72 f in c')).toBe(`22.22222 ${C}`);
    expect(shown('100 c to f')).toBe(`212 ${F}`);
    expect(shown('0 c in f')).toBe(`32 ${F}`);
    expect(shown('37 c to f')).toBe(`98.6 ${F}`);
    expect(shown('98.6 f in c')).toBe(`37 ${C}`);
    expect(shown('20 c in k')).toBe('293.15 K');
    expect(shown('300 k in f')).toBe(`80.33 ${F}`);
    expect(shown('20 f in c')).toBe(`-6.666667 ${C}`);
    expect(shown('300 kelvin in celsius')).toBe(`26.85 ${C}`);
  });

  it('leaves no dust where the answer is a round number', () => {
    // 32 F is exactly freezing: it must read 0, not a number like 5.7e-14.
    expect(shown('32 f in c')).toBe(`0 ${C}`);
    expect(shown('212 f to c')).toBe(`100 ${C}`);
    expect(shown('273.15 k in c')).toBe(`0 ${C}`);
  });

  it('handles negative temperatures', () => {
    expect(shown('-40 c in f')).toBe(`-40 ${F}`);
    expect(shown('-40 f in c')).toBe(`-40 ${C}`);
    expect(shown('-10 c to f')).toBe(`14 ${F}`);
    expect(shown('-5 c in k')).toBe('268.15 K');
    expect(shown('\u221240 c in f')).toBe(`-40 ${F}`);
  });

  it('reaches absolute zero and goes no further', () => {
    expect(shown('0 k in c')).toBe(`-273.15 ${C}`);
    expect(shown('0 k in f')).toBe(`-459.67 ${F}`);
    expect(shown('-273.15 c in k')).toBe('0 K');
    expect(shown('-459.67 f in k')).toBe('0 K');
    expect(shown('-273.15 c in f')).toBe(`-459.67 ${F}`);
    expect(shown('-459.67 f in c')).toBe(`-273.15 ${C}`);
    // Colder than that does not exist, so there is no answer to give.
    expect(convertUnits('-273.16 c in k')).toBeNull();
    expect(convertUnits('-300 c to f')).toBeNull();
    expect(convertUnits('-460 f in c')).toBeNull();
    expect(convertUnits('-1 k in c')).toBeNull();
  });

  it('reads the degree sign and the word', () => {
    expect(shown(`72 ${'\u00b0'}f in ${'\u00b0'}c`)).toBe(`22.22222 ${C}`);
    expect(shown('72\u00b0 F to \u00b0C')).toBe(`22.22222 ${C}`);
    expect(shown('72 degrees f in c')).toBe(`22.22222 ${C}`);
    expect(shown('72 degrees fahrenheit to celsius')).toBe(`22.22222 ${C}`);
    expect(shown('5 deg c to f')).toBe(`41 ${F}`);
    expect(shown('100 \u2103 to \u2109')).toBe(`212 ${F}`);
  });
});

describe('convertUnits: volume', () => {
  it('converts the examples people type', () => {
    expect(shown('2 cups in ml')).toBe('473.1765 mL');
    expect(shown('1 gal in l')).toBe('3.785412 L');
    expect(shown('1 l in ml')).toBe('1,000 mL');
    expect(shown('1 dl in ml')).toBe('100 mL');
    expect(shown('1 l in dl')).toBe('10 dL');
  });

  it('takes the US customary measure unless told otherwise', () => {
    expect(shown('1 gallon in l')).toBe('3.785412 L');
    expect(shown('1 us gallon in l')).toBe('3.785412 L');
    expect(shown('1 U.S. gal in l')).toBe('3.785412 L');
    expect(shown('1 uk gallon in l')).toBe('4.54609 L');
    expect(shown('1 imperial gallon in l')).toBe('4.54609 L');
    expect(shown('1 imp gal in l')).toBe('4.54609 L');
    expect(shown('1 us fl oz in ml')).toBe('29.57353 mL');
    expect(shown('1 uk fl oz in ml')).toBe('28.41306 mL');
    const gallons = convertUnits('1 imperial gallon in us gallons');
    expect(gallons?.value).toBeCloseTo(1.20095, 5);
    expect(gallons?.unit).toBe('US gal');
    expect(convertUnits('1 uk pint in us pints')?.value).toBeCloseTo(1.20095, 5);
  });

  it('keeps the measures inside one system exact', () => {
    expect(shown('1 gal in qt')).toBe('4 US qt');
    expect(shown('1 qt in pt')).toBe('2 US pt');
    expect(shown('1 pint in cups')).toBe('2 US cup');
    expect(shown('1 gal in cups')).toBe('16 US cup');
    expect(shown('1 gal in fl oz')).toBe('128 US fl oz');
    expect(shown('1 cup in tbsp')).toBe('16 tbsp');
    expect(shown('1 tbsp in tsp')).toBe('3 tsp');
    expect(shown('1 fl oz in tbsp')).toBe('2 tbsp');
    expect(shown('1 tbsp in ml')).toBe('14.78676 mL');
    expect(shown('1 tsp to ml')).toBe('4.928922 mL');
    expect(shown('1 uk quart in uk pints')).toBe('2 imp pt');
    expect(shown('1 imp gal in imp pt')).toBe('8 imp pt');
    expect(shown('1 imp gal in imp fl oz')).toBe('160 imp fl oz');
  });

  it('knows the cubic measures', () => {
    expect(shown('1 m3 in l')).toBe('1,000 L');
    expect(shown('1 cubic meter in liters')).toBe('1,000 L');
    expect(shown('1 cc in ml')).toBe('1 mL');
    expect(shown('1 cm\u00b3 to ml')).toBe('1 mL');
    expect(shown('1 ft3 in l')).toBe('28.31685 L');
    expect(shown('1 cubic inch to ml')).toBe('16.38706 mL');
  });
});

describe('convertUnits: area', () => {
  it('converts land and floor areas', () => {
    expect(shown('1 acre in m2')).toBe('4,046.856 m\u00b2');
    expect(shown('1 ha in m2')).toBe('10,000 m\u00b2');
    expect(shown('1 ha to acres')).toBe('2.471054 ac');
    expect(shown('1 km2 in ha')).toBe('100 ha');
    expect(shown('1 mi2 in km2')).toBe('2.589988 km\u00b2');
    expect(shown('10 sq m in sq ft')).toBe('107.6391 ft\u00b2');
    expect(shown('1 sqft in sqm')).toBe('0.09290304 m\u00b2');
  });

  it('reads every way of writing a square', () => {
    for (const square of ['1 m\u00b2 in cm\u00b2', '1 m^2 in cm2', '1 sq m in sq cm', '1 square meter in square centimeters', '1 sqm in sqcm']) {
      expect(shown(square)).toBe('10,000 cm\u00b2');
    }
    expect(shown('1 sq. ft. to sq. in.')).toBe('144 in\u00b2');
  });

  it('is not confused by the "in" inside a unit', () => {
    expect(shown('5 sq in to cm2')).toBe('32.258 cm\u00b2');
    expect(shown('5 sq in in sq cm')).toBe('32.258 cm\u00b2');
  });
});

describe('convertUnits: speed', () => {
  it('converts the examples people type', () => {
    expect(shown('90 km/h to mph')).toBe('55.92341 mph');
    expect(shown('60 mph in km/h')).toBe('96.56064 km/h');
    expect(shown('10 m/s in km/h')).toBe('36 km/h');
    expect(shown('100 km/h in m/s')).toBe('27.77778 m/s');
    expect(shown('60 kph in mph')).toBe('37.28227 mph');
  });

  it('knows knots and feet per second', () => {
    expect(shown('1 kn in km/h')).toBe('1.852 km/h');
    expect(shown('30 knots in mph')).toBe('34.52338 mph');
    expect(shown('1 mph in ft/s')).toBe('1.466667 ft/s');
  });

  it('builds other lengths per time from their parts', () => {
    expect(shown('1 km/min in km/h')).toBe('60 km/h');
    expect(shown('1 mile per minute in mph')).toBe('60 mph');
    expect(shown('60 miles per hour to kph')).toBe('96.56064 km/h');
    expect(shown('1 meter per second to kilometers per hour')).toBe('3.6 km/h');
    expect(shown('1 km/hr in m/s')).toBe('0.2777778 m/s');
  });
});

describe('convertUnits: time', () => {
  it('converts clock and calendar time', () => {
    expect(shown('2 h in min')).toBe('120 min');
    expect(shown('90 min to h')).toBe('1.5 h');
    expect(shown('1 day in hours')).toBe('24 h');
    expect(shown('1 week in days')).toBe('7 d');
    expect(shown('2 weeks in hours')).toBe('336 h');
    expect(shown('1 hr in mins')).toBe('60 min');
    expect(shown('1 d in s')).toBe('86,400 s');
  });

  it('uses the average Gregorian year, and a twelfth of it for a month', () => {
    expect(shown('1 year in days')).toBe('365.2425 d');
    expect(shown('1 yr in months')).toBe('12 mo');
    expect(convertUnits('1 month in days')?.value).toBeCloseTo(30.436875, 5);
  });

  it('converts the very short', () => {
    expect(shown('1 s in ms')).toBe('1,000 ms');
    expect(shown('1500 ms in s')).toBe('1.5 s');
    expect(shown(`1 ${MU}s in ns`)).toBe('1,000 ns');
    expect(shown('1 us in ns')).toBe('1,000 ns');
    expect(shown('1 ns in s')).toBe('1e-9 s');
  });
});

describe('convertUnits: data size', () => {
  it('counts in thousands for kB, MB and GB, and in 1024s for KiB, MiB and GiB', () => {
    expect(shown('1.5 gb in mb')).toBe('1,500 MB');
    expect(shown('1 GB in MB')).toBe('1,000 MB');
    expect(shown('1 tb in gb')).toBe('1,000 GB');
    expect(shown('1 pb in tb')).toBe('1,000 TB');
    expect(shown('1 kb in bytes')).toBe('1,000 B');
    expect(shown('1 gib in mib')).toBe('1,024 MiB');
    expect(shown('1 tib in gib')).toBe('1,024 GiB');
    expect(shown('1 KiB in B')).toBe('1,024 B');
    expect(shown('1 gib in mb')).toBe('1,073.742 MB');
    expect(shown('1 GiB in GB')).toBe('1.073742 GB');
  });

  it('reads the words as well as the symbols', () => {
    expect(shown('1 megabyte in kilobytes')).toBe('1,000 kB');
    expect(shown('1 mebibyte in kibibytes')).toBe('1,024 KiB');
    expect(shown('1 gibibyte to mebibytes')).toBe('1,024 MiB');
    expect(shown('1 byte in bits')).toBe('8 bit');
    expect(shown('1 B in bit')).toBe('8 bit');
  });

  it('takes a lower-case "mb" for megabytes, but a capital M with a small b for megabits', () => {
    expect(shown('5 mb in kb')).toBe('5,000 kB');
    expect(shown('5 MB in KB')).toBe('5,000 kB');
    expect(shown('5 mB in kB')).toBe('5,000 kB');
    expect(shown('1 Mb in kB')).toBe('125 kB');
    // "kb" is the standard symbol of the kilobit: next to a plain bit unit it is one, and the answer is not eight times off.
    expect(shown('1 Mb in kb')).toBe('1,000 kbit');
    expect(shown('5 Mb in kb')).toBe('5,000 kbit');
    expect(shown('5 megabits in kb')).toBe('5,000 kbit');
    expect(shown('5 kb in Mb')).toBe('0.005 Mbit');
    expect(shown('5 Mb in kB')).toBe('625 kB');
    // On its own, or next to bytes, it stays a kilobyte; "gb" and "mb" in lower case are never bits.
    expect(shown('5 kb in bytes')).toBe('5,000 B');
    expect(shown('5 kb in bits')).toBe('40,000 bit');
    expect(shown('5 kb in mb')).toBe('0.005 MB');
    expect(shown('8 Mb in MB')).toBe('1 MB');
    expect(shown('100 Mb to MB')).toBe('12.5 MB');
    expect(shown('1 Gb in Mb')).toBe('1,000 Mbit');
    expect(shown('1 gb in Mb')).toBe('8,000 Mbit');
    expect(shown('1 kb in B')).toBe('1,000 B');
    expect(shown('1 Kb in B')).toBe('125 B');
    expect(shown('1 Kib in B')).toBe('128 B');
    expect(shown('1 megabit in kilobytes')).toBe('125 kB');
    expect(shown('2 gigabits in mb')).toBe('250 MB');
  });

  it('leaves a bare small "b" alone', () => {
    expect(convertUnits('1 b in bits')).toBeNull();
    expect(convertUnits('8 b in B')).toBeNull();
  });
});

describe('convertUnits: symbols that mean two things', () => {
  it('m is a metre next to a length and a minute next to a time', () => {
    expect(shown('5 m in ft')).toBe('16.4042 ft');
    expect(shown('5 m in km')).toBe('0.005 km');
    expect(shown('90 m to h')).toBe('1.5 h');
    expect(shown('5 m in s')).toBe('300 s');
    expect(shown('5 m in min')).toBe('5 min');
    expect(convertUnits('90 m to h')?.from).toBe('90 min');
  });

  it('c is Celsius next to a temperature and a cup next to a volume', () => {
    expect(shown('20 c in f')).toBe(`68 ${F}`);
    expect(shown('20 c in k')).toBe('293.15 K');
    expect(shown('2 c in ml')).toBe('473.1765 mL');
    expect(shown('1 c in oz')).toBe('8 US fl oz');
    expect(shown('1 c to tbsp')).toBe('16 tbsp');
    expect(convertUnits('2 c in ml')?.from).toBe('2 US cup');
  });

  it('f is Fahrenheit, and means nothing next to anything else', () => {
    expect(shown('72 f in c')).toBe(`22.22222 ${C}`);
    expect(convertUnits('5 f in km')).toBeNull();
    expect(convertUnits('5 f in ml')).toBeNull();
  });

  it('a degree sign or the word degrees rules the cup out', () => {
    expect(convertUnits('5 \u00b0c in cups')).toBeNull();
    expect(convertUnits('5 degrees c in ml')).toBeNull();
    expect(shown('5 \u00b0c in f')).toBe(`41 ${F}`);
  });

  it('oz is an ounce of weight next to a weight and a fluid ounce next to a volume', () => {
    expect(shown('8 oz in g')).toBe('226.7962 g');
    expect(shown('16 oz in lb')).toBe('1 lb');
    expect(shown('8 oz in ml')).toBe('236.5882 mL');
    expect(shown('8 oz in cups')).toBe('1 US cup');
    expect(shown('16 oz in pt')).toBe('1 US pt');
    expect(convertUnits('8 oz in ml')?.from).toBe('8 US fl oz');
    expect(convertUnits('8 oz in g')?.from).toBe('8 oz');
    // With nothing to go by, the ounce of weight is the likelier.
    expect(convertUnits('3 oz in oz')?.from).toBe('3 oz');
  });

  it('t is a tonne next to a mass and a teaspoon next to a volume', () => {
    expect(shown('1 t in kg')).toBe('1,000 kg');
    expect(shown('1 t in lb')).toBe('2,204.623 lb');
    expect(shown('1 t in ml')).toBe('4.928922 mL');
    expect(shown('1 t in tsp')).toBe('1 tsp');
    expect(shown('1 tbsp in t')).toBe('3 tsp');
  });

  it('pt is a pint next to a volume and a typographer\u2019s point next to a length', () => {
    expect(shown('1 pt in cups')).toBe('2 US cup');
    expect(shown('1 pt in ml')).toBe('473.1765 mL');
    expect(shown('12 pt to mm')).toBe('4.233333 mm');
    expect(shown('72 pt in in')).toBe('1 in');
    expect(shown('1 pt in pt')).toBe('1 US pt');
  });

  it('in is the inch, and also the joining word', () => {
    expect(shown('12 in to cm')).toBe('30.48 cm');
    expect(shown('12 in in cm')).toBe('30.48 cm');
    expect(shown('12 inches in cm')).toBe('30.48 cm');
    expect(shown('1 ft in in')).toBe('12 in');
  });

  it('nm is the nanometre; the nautical mile is nmi', () => {
    expect(shown('1 nm in m')).toBe('1e-9 m');
    expect(shown('1 nmi in m')).toBe('1,852 m');
  });

  it('us is a microsecond alone, and the United States in front of a measure', () => {
    expect(shown('1 us in ns')).toBe('1,000 ns');
    expect(shown('1 us gal in l')).toBe('3.785412 L');
  });
});

describe('convertUnits: what people type', () => {
  it('ignores letter case', () => {
    expect(shown('5 KM IN MILES')).toBe('3.106856 mi');
    expect(shown('5 Km To Miles')).toBe('3.106856 mi');
    expect(shown('72 F IN C')).toBe(`22.22222 ${C}`);
    expect(shown('1 LB IN KG')).toBe('0.4535924 kg');
  });

  it('accepts names and symbols, singular and plural', () => {
    for (const km of ['5 km', '5 kilometer', '5 kilometers', '5 kilometre', '5 kilometres', '5 Kilometers']) {
      expect(shown(`${km} in miles`)).toBe('3.106856 mi');
    }
    for (const mi of ['mi', 'mile', 'miles']) {
      expect(shown(`5 km in ${mi}`)).toBe('3.106856 mi');
    }
    expect(shown('1 foot in inches')).toBe('12 in');
    expect(shown('2 feet in inches')).toBe('24 in');
    expect(shown('1 litre in millilitres')).toBe('1,000 mL');
    expect(shown('1 liter in milliliters')).toBe('1,000 mL');
  });

  it('accepts the space after the number or none', () => {
    expect(shown('5km in mi')).toBe('3.106856 mi');
    expect(shown('5 km in mi')).toBe('3.106856 mi');
    expect(shown('5.5kg in lb')).toBe('12.12542 lb');
    expect(shown('2m2 in ft2')).toBe('21.52782 ft\u00b2');
  });

  it('accepts in, to, into, as, = and the arrows between the units', () => {
    for (const join of ['in', 'to', 'into', 'as', 'IN', 'To', '=', ' = ', '->', '\u2192', ' -> ']) {
      expect(shown(`5 km ${join} mi`)).toBe('3.106856 mi');
    }
    expect(shown('5km=mi')).toBe('3.106856 mi');
    expect(shown('5km->mi')).toBe('3.106856 mi');
    expect(shown('convert 5 km to mi')).toBe('3.106856 mi');
    expect(shown('  5 km in mi  ')).toBe('3.106856 mi');
  });

  it('reads numbers as the calculator does', () => {
    expect(shown('1,250.5 m in km')).toBe('1.2505 km');
    expect(shown('.5 km in m')).toBe('500 m');
    expect(shown('1.5e3 m to km')).toBe('1.5 km');
    expect(shown('1,000,000 m in km')).toBe('1,000 km');
    // Not a group of three, and where the mark is a point a comma is no decimal mark: no answer
    // is better than one for fifteen kilometres.
    expect(convertUnits('1,5 km in m')).toBeNull();
    expect(convertUnits('1,2345 km in m')).toBeNull();
    expect(convertUnits('1.2.3 km in m')).toBeNull();
  });

  it('accepts a sign', () => {
    expect(shown('-5 km in m')).toBe('-5,000 m');
    expect(shown('+5 km in m')).toBe('5,000 m');
    expect(shown('0 km in m')).toBe('0 m');
    expect(shown('-0 km in m')).toBe('0 m');
  });
});

describe('convertUnits: the answer', () => {
  it('shows the unit and copies the same text without the grouping commas', () => {
    expect(convertUnits('1000 m in mm')).toMatchObject({ shown: '1,000,000 mm', copy: '1000000 mm', value: 1000000, unit: 'mm' });
    expect(convertUnits('1.5 gb in mb')).toMatchObject({ shown: '1,500 MB', copy: '1500 MB' });
    expect(convertUnits('12 km in miles')).toMatchObject({ shown: '7.456454 mi', copy: '7.456454 mi', from: '12 km' });
  });

  it('says how the question was understood', () => {
    expect(convertUnits('1.5 gb in mb')?.from).toBe('1.5 GB');
    expect(convertUnits('3 ounces in grams')?.from).toBe('3 oz');
    expect(convertUnits('2 cups in ml')?.from).toBe('2 US cup');
  });

  it('keeps seven significant figures and no binary dust', () => {
    expect(convertUnits('1 in in mm')?.value).toBe(25.4);
    expect(convertUnits('0.3 km in m')?.value).toBe(300);
    expect(convertUnits('1.1 m in cm')?.value).toBe(110);
    expect(convertUnits('3 ft in yd')?.value).toBe(1);
    expect(convertUnits('1 mi in km')?.value).toBe(1.609344);
    expect(convertUnits('7 mi in km')?.value).toBe(11.26541);
  });

  it('switches to powers of ten for the very large and very small, as the calculator does', () => {
    expect(shown('1 km in nm')).toBe('1,000,000,000,000 nm');
    expect(shown('1e6 km in nm')).toBe('1e+18 nm');
    expect(shown('1 nm in km')).toBe('1e-12 km');
    expect(shown('1.5 nm in km')).toBe('1.5e-12 km');
    expect(convertUnits('1 nm in km')?.copy).toBe('1e-12 km');
  });

  it('gives no answer that is not a number', () => {
    expect(convertUnits('1e308 km in nm')).toBeNull();
    expect(convertUnits('1e999 km in m')).toBeNull();
  });
});

describe('convertUnits: no false alarms', () => {
  it('leaves ordinary searches alone', () => {
    for (const text of [
      'word in windows',
      '2 in 1 laptop',
      'm in mumbai',
      '10 things to do',
      '1 in 5 people',
      '5 to 10',
      '11 to 12',
      '7 days in a week',
      '24 hours in a day',
      '5 ft in a mile',
      '5 pm to 6 pm',
      '3 d to 2 d',
      '4 k to 5 k',
      'windows 11 in c',
      'notepad',
      'km in miles',
      'convert km to miles',
    ]) {
      expect(convertUnits(text), text).toBeNull();
    }
  });

  it('needs both units and a joining word', () => {
    expect(convertUnits('5 km')).toBeNull();
    expect(convertUnits('5km')).toBeNull();
    expect(convertUnits('5 km in')).toBeNull();
    expect(convertUnits('5 km to')).toBeNull();
    expect(convertUnits('5 in cm')).toBeNull();
    expect(convertUnits('5 km mi')).toBeNull();
    expect(convertUnits('5 to km')).toBeNull();
    expect(convertUnits('12 km in miles in feet')).toBeNull();
    expect(convertUnits('')).toBeNull();
    expect(convertUnits('   ')).toBeNull();
    expect(convertUnits('convert')).toBeNull();
    expect(convertUnits('-')).toBeNull();
  });

  it('needs the second unit to measure the same kind of thing', () => {
    for (const text of ['5 km in kg', '5 kg in ml', '5 c in km', '5 m in c', '5 ha in m', '5 mph in km', '5 s in ft', '5 gb in s', '1 mi in min', '1 min in mi']) {
      expect(convertUnits(text), text).toBeNull();
    }
  });

  it('does not take sums or bare numbers for conversions', () => {
    for (const text of ['2 + 2', '12 * 12', '2e3', '5 e', '3 x 4', '15% of 80', '5']) {
      expect(convertUnits(text), text).toBeNull();
    }
  });

  it('leaves currency alone', () => {
    for (const text of ['5 usd to eur', '5 $ in \u20ac', '100 dollars in euros', '5 gbp in usd']) {
      expect(convertUnits(text), text).toBeNull();
    }
  });
});

// The calculator and the converter share one number reader and one way of writing numbers back.
// These tests give the style themselves, so none of them depends on the machine's language.
const point = numberStyle('en-US');
const comma = numberStyle('de-DE');

describe('numberStyle', () => {
  it('finds the decimal mark of a locale', () => {
    expect(numberStyle('en-US').decimal).toBe('.');
    expect(numberStyle('en-IN').decimal).toBe('.');
    expect(numberStyle('de-DE').decimal).toBe(',');
    expect(numberStyle('fr-FR').decimal).toBe(',');
    expect(numberStyle('es-ES').decimal).toBe(',');
    expect(numberStyle('pt-BR').decimal).toBe(',');
  });

  it('falls back to English for a language tag that does not exist', () => {
    expect(numberStyle('not a locale!').decimal).toBe('.');
  });
});

describe('readNumber, where the decimal mark is a point', () => {
  it('reads a number the way the calculator does and says where it ended', () => {
    expect(readNumber('1,250.5 km', 0, point)).toEqual({ value: 1250.5, end: 7 });
    expect(readNumber('x 42', 2, point)).toEqual({ value: 42, end: 4 });
    expect(readNumber('2e3m', 0, point)).toEqual({ value: 2000, end: 3 });
    expect(readNumber('.5', 0, point)).toEqual({ value: 0.5, end: 2 });
    expect(readNumber('5.', 0, point)).toEqual({ value: 5, end: 2 });
    // The style defaults to English.
    expect(readNumber('1,250', 0)).toEqual({ value: 1250, end: 5 });
  });

  it('takes a comma for a group of three digits and for nothing else', () => {
    expect(readNumber('1,000,000', 0, point)).toEqual({ value: 1000000, end: 9 });
    expect(readNumber('999,999.99', 0, point)).toEqual({ value: 999999.99, end: 10 });
    expect(readNumber('3,14', 0, point)).toBeNull();
    expect(readNumber('1,5', 0, point)).toBeNull();
    expect(readNumber('1,2345', 0, point)).toBeNull();
    expect(readNumber('1234,567', 0, point)).toBeNull();
    expect(readNumber('1,2,3', 0, point)).toBeNull();
  });

  it('also reads the grouping Indian locales use', () => {
    expect(readNumber('12,34,567', 0, point)).toEqual({ value: 1234567, end: 9 });
    expect(readNumber('1,23,456', 0, point)).toEqual({ value: 123456, end: 8 });
    expect(readNumber('12,34', 0, point)).toBeNull();
  });

  it('refuses what is not a number', () => {
    expect(readNumber('km', 0, point)).toBeNull();
    expect(readNumber('.', 0, point)).toBeNull();
    expect(readNumber('1.2.3', 0, point)).toBeNull();
    expect(readNumber('', 0, point)).toBeNull();
    expect(readNumber(',5', 0, point)).toBeNull();
    expect(readNumber('e5', 0, point)).toBeNull();
  });
});

describe('readNumber, where the decimal mark is a comma', () => {
  it('takes the comma for the decimal mark and the point for a group of three', () => {
    expect(readNumber('3,14', 0, comma)).toEqual({ value: 3.14, end: 4 });
    expect(readNumber(',5', 0, comma)).toEqual({ value: 0.5, end: 2 });
    expect(readNumber('1,250', 0, comma)).toEqual({ value: 1.25, end: 5 });
    expect(readNumber('1.250', 0, comma)).toEqual({ value: 1250, end: 5 });
    expect(readNumber('1.250,5 m', 0, comma)).toEqual({ value: 1250.5, end: 7 });
    expect(readNumber('2,5e3', 0, comma)).toEqual({ value: 2500, end: 5 });
  });

  it('forgives a decimal point that cannot be a group', () => {
    expect(readNumber('3.14', 0, comma)).toEqual({ value: 3.14, end: 4 });
    expect(readNumber('1.2345', 0, comma)).toEqual({ value: 1.2345, end: 6 });
  });

  it('refuses what is not a number', () => {
    expect(readNumber(',', 0, comma)).toBeNull();
    expect(readNumber('1,2,3', 0, comma)).toBeNull();
    expect(readNumber('1.250.5', 0, comma)).toBeNull();
    expect(readNumber('1,5.5', 0, comma)).toBeNull();
  });
});

describe('the calculator in either style', () => {
  it('does not turn a decimal comma into a thousands separator', () => {
    // These were 628 and 17 when every comma between digits was a group.
    expect(calculate('3,14*2', comma)).toBe(6.28);
    expect(calculate('1,5+2', comma)).toBe(3.5);
    expect(calculate('2 * 1,5', numberStyle('fr-FR'))).toBe(3);
    expect(calculate('sqrt(2,25)', comma)).toBe(1.5);
    expect(calculate('1.250,5 + 1', comma)).toBe(1251.5);
    expect(calculate('3.14*2', comma)).toBe(6.28);
  });

  it('offers no answer where a comma could be either', () => {
    expect(calculate('3,14*2', point)).toBeNull();
    expect(calculate('1,5+2', point)).toBeNull();
    expect(calculate('1,5+2')).toBeNull();
  });

  it('still reads groups of digits where the mark is a point', () => {
    expect(calculate('1,250 + 750', point)).toBe(2000);
    expect(calculate('12,34,567 + 1', point)).toBe(1234568);
    expect(calculate('1,000.5 * 2', point)).toBe(2001);
  });
});

describe('writing numbers back', () => {
  it('shows a result in the person\u2019s style', () => {
    expect(formatNumber(1234.5, point)).toBe('1,234.5');
    expect(formatNumber(1234.5, comma)).toBe('1.234,5');
    expect(formatNumber(1234.5)).toBe('1,234.5');
    expect(formatNumber(1.5e-9, comma)).toBe('1,5e-9');
    expect(formatNumber(1e21, comma)).toBe('1e+21');
  });

  it('copies every digit, with no group marks and the same decimal mark', () => {
    expect(copyNumber(1234.5, point)).toBe('1234.5');
    expect(copyNumber(1234.5, comma)).toBe('1234,5');
    expect(copyNumber(1234.5)).toBe('1234.5');
    expect(copyNumber(1.5e-12, comma)).toBe('1,5e-12');
    expect(copyNumber(1e21, comma)).toBe('1e+21');
  });
});

describe('convertUnits where the decimal mark is a comma', () => {
  it('reads "2,5 km" as two and a half and writes the answer the same way', () => {
    expect(convertUnits('2,5 km in miles', comma)).toEqual({ from: '2,5 km', shown: '1,553428 mi', copy: '1,553428 mi', value: 1.553428, unit: 'mi' });
    expect(convertUnits('72,5 f in c', comma)?.shown).toBe(`22,5 ${C}`);
    expect(convertUnits('3.5 lb to kg', comma)?.shown).toBe('1,587573 kg');
  });

  it('shows groups of digits as the language does and copies without them', () => {
    expect(convertUnits('1,5 kg in g', comma)).toMatchObject({ shown: '1.500 g', copy: '1500 g' });
    expect(convertUnits('1.000 m in km', comma)?.shown).toBe('1 km');
  });

  it('has no answer for the same text where the mark is a point', () => {
    expect(convertUnits('2,5 km in miles', point)).toBeNull();
    expect(convertUnits('2.5 km in miles', point)?.shown).toBe('1.553428 mi');
  });
});

// A group of thousands never starts with 0: "0.125" and "0,500" are decimals, never 125 and 500.
describe('a number that starts with 0 is never a group of thousands', () => {
  it('reads 0.125 as an eighth where the mark is a comma', () => {
    expect(readNumber('0.125', 0, comma)).toEqual({ value: 0.125, end: 5 });
    expect(readNumber('0.001', 0, comma)).toEqual({ value: 0.001, end: 5 });
    expect(readNumber('00.500', 0, comma)).toEqual({ value: 0.5, end: 6 });
    expect(calculate('0.125*8', comma)).toBe(1);
    expect(convertUnits('0.250 kg in g', comma)).toMatchObject({ from: '0,25 kg', shown: '250 g', value: 250 });
    expect(convertUnits('0.001 km in m', comma)?.shown).toBe('1 m');
  });

  it('gives no number for 0,500 where the mark is a point, rather than 500', () => {
    expect(readNumber('0,500', 0, point)).toBeNull();
    expect(readNumber('0,125', 0, point)).toBeNull();
    expect(readNumber('01,000', 0, point)).toBeNull();
    expect(convertUnits('0,500 kg in g', point)).toBeNull();
    expect(calculate('0,125*8', point)).toBeNull();
  });

  it('still groups what does start with 1 to 9', () => {
    for (const text of ['1,250', '12,34,567', '100,000', '1,000,000']) expect(readNumber(text, 0, point)?.end, text).toBe(text.length);
    for (const text of ['1.250', '10.500', '1.234.567']) expect(readNumber(text, 0, comma)?.end, text).toBe(text.length);
    expect(readNumber('10.500', 0, comma)?.value).toBe(10500);
  });
});

describe('convertUnits keeps the digits left of the point', () => {
  it('is exact for the big whole numbers people look up', () => {
    expect(convertUnits('4 gib in bytes')).toMatchObject({ shown: '4,294,967,296 B', copy: '4294967296 B', value: 4294967296 });
    expect(shown('1 gib in bytes')).toBe('1,073,741,824 B');
    expect(shown('1 tib in bytes')).toBe('1,099,511,627,776 B');
    expect(shown('1 gib in bits')).toBe('8,589,934,592 bit');
    expect(shown('1 year in seconds')).toBe('31,556,952 s');
    expect(shown('1 year in ms')).toBe('31,556,952,000 ms');
    expect(convertUnits('1 tib in bytes')?.copy).toBe('1099511627776 B');
  });

  it('keeps all sixteen digits of a pebibyte, and writes a petabyte in full', () => {
    // 1.1259e+15 on screen and 1125899906842620 on the clipboard before: the sixteenth digit was cut.
    expect(convertUnits('1 pib in bytes')).toMatchObject({ shown: '1,125,899,906,842,624 B', copy: '1125899906842624 B', value: 1125899906842624 });
    expect(convertUnits('1 pb in bytes')).toMatchObject({ shown: '1,000,000,000,000,000 B', copy: '1000000000000000 B' });
    expect(shown('1 pb in tb')).toBe('1,000 TB');
    expect(shown('1 pib in tib')).toBe('1,024 TiB');
    // Beyond 2^53 a double no longer holds every digit, so the answer is written with powers of ten.
    expect(shown('10 pb in bytes')).toBe('1e+16 B');
  });

  it('shows an answer with decimals to seven figures, as before', () => {
    expect(shown('1 acre in cm2')).toBe('40,468,564 cm\u00b2');
    expect(shown('1 acre in m2')).toBe('4,046.856 m\u00b2');
    expect(shown('1 km in nm')).toBe('1,000,000,000,000 nm');
    expect(convertUnits('3 ft in yd')?.value).toBe(1);
    expect(convertUnits('1.1 m in cm')?.value).toBe(110);
  });
});

describe('where a language groups with a space, a typed point is a decimal point', () => {
  const french = numberStyle('fr-FR');

  it('knows how each language groups', () => {
    expect(numberStyle('en-US').group).toBe(',');
    expect(numberStyle('de-DE').group).toBe('.');
    expect(numberStyle('es-ES').group).toBe('.');
    expect(numberStyle('pt-BR').group).toBe('.');
    for (const tag of ['fr-FR', 'ru-RU', 'pl-PL', 'cs-CZ', 'sv-SE', 'fi-FI', 'nb-NO', 'pt-PT', 'hu-HU', 'uk-UA']) {
      const style = numberStyle(tag);
      expect(style.decimal, tag).toBe(',');
      expect(style.group, tag).not.toBe('.');
    }
  });

  it('reads 1.250 as one and a quarter in French and as 1250 in German', () => {
    expect(readNumber('1.250', 0, french)).toEqual({ value: 1.25, end: 5 });
    expect(readNumber('1.250', 0, comma)).toEqual({ value: 1250, end: 5 });
    expect(readNumber('1.250', 0, numberStyle('ru-RU'))?.value).toBe(1.25);
    expect(readNumber('1.250.000', 0, french)).toBeNull();
    expect(calculate('1.250 + 1', french)).toBe(2.25);
    expect(calculate('1.250 + 1', comma)).toBe(1251);
  });

  it('answers a conversion by that reading', () => {
    // Read as 1250 kg this was "1 250 000 g".
    expect(convertUnits('1.250 kg in g', french)).toMatchObject({ from: '1,25 kg', value: 1250 });
    expect(convertUnits('1.250 kg in g', comma)).toMatchObject({ from: '1.250 kg', value: 1250000 });
  });

  it('does not read back the spaces it writes, and gives no answer rather than a wrong one', () => {
    expect(convertUnits('1 250 kg in g', french)).toBeNull();
  });

  it('leaves English alone, which never had a point for a group', () => {
    expect(readNumber('1.250', 0, point)).toEqual({ value: 1.25, end: 5 });
  });
});

describe('the answer says which pint, gallon and ton it means', () => {
  it('labels the American measures', () => {
    expect(shown('1 pint in ml')).toBe('473.1765 mL');
    expect(shown('500 ml in pints')).toBe('1.056688 US pt');
    expect(shown('1 l in gallons')).toBe('0.2641721 US gal');
    expect(shown('1 l in quarts')).toBe('1.056688 US qt');
    expect(shown('1 l in cups')).toBe('4.226753 US cup');
    expect(shown('1 l in fl oz')).toBe('33.81402 US fl oz');
    expect(convertUnits('1 pint in ml')?.from).toBe('1 US pt');
    expect(convertUnits('1 gallon in litres')?.from).toBe('1 US gal');
  });

  it('keeps imp for the imperial ones, so the two are never alike', () => {
    expect(shown('1 uk pint in ml')).toBe('568.2613 mL');
    expect(shown('500 ml in uk pints')).toBe('0.879877 imp pt');
    expect(convertUnits('1 uk pint in us pints')).toMatchObject({ from: '1 imp pt', unit: 'US pt' });
  });

  it('says short ton for the bare ton, and leaves the tonne and the long ton as they are', () => {
    expect(shown('2000 lb in tons')).toBe('1 short ton');
    expect(shown('1 tonne in short tons')).toBe('1.102311 short ton');
    expect(convertUnits('1 ton in kg')).toMatchObject({ from: '1 short ton', shown: '907.1847 kg' });
    expect(shown('1 t in kg')).toBe('1,000 kg');
    expect(shown('1 long ton in lb')).toBe('2,240 lb');
    expect(shown('1 long ton in short tons')).toBe('1.12 short ton');
  });

  it('leaves the spoons as they were, and the typographic point', () => {
    expect(shown('1 tbsp in tsp')).toBe('3 tsp');
    expect(shown('1 cup in tbsp')).toBe('16 tbsp');
    expect(shown('72 pt in in')).toBe('1 in');
  });
});

describe('convertUnits: plural spellings of squares and cubes', () => {
  it('reads "sq feet", "sq meters" and "cu yard"', () => {
    expect(shown('1200 sq feet in sq meters')).toBe('111.4836 m\u00b2');
    expect(shown('1 cu yard in cu feet')).toBe('27 ft\u00b3');
    expect(shown('1 sq mile in acres')).toBe('640 ac');
    expect(shown('1 sq yard in sq feet')).toBe('9 ft\u00b2');
    expect(shown('1 sq yards in sq inches')).toBe('1,296 in\u00b2');
    expect(shown('1 sq kilometre in sq metres')).toBe('1,000,000 m\u00b2');
    expect(shown('1 cu meter in liters')).toBe('1,000 L');
    expect(shown('1 cu meters in cu feet')).toBe('35.31467 ft\u00b3');
  });

  it('still reads the ways it knew', () => {
    expect(shown('1 square foot in sq ft')).toBe('1 ft\u00b2');
    expect(shown('1 cubic foot in cu ft')).toBe('1 ft\u00b3');
  });

  it('does not invent a square of something that has none', () => {
    expect(convertUnits('1 sq nautical miles in sq km')).toBeNull();
    expect(convertUnits('1 sq kg in sq g')).toBeNull();
  });
});

describe('small answers keep their figures', () => {
  it('shows what the clipboard carries', () => {
    expect(shown('1 mm in mi')).toBe('0.0000006213712 mi');
    expect(shown('1 mg in lb')).toBe('0.000002204623 lb');
    expect(convertUnits('1 mm in mi')?.copy).toBe('6.213712e-7 mi');
    expect(shown('1 in in km')).toBe('0.0000254 km');
  });

  it('is unchanged from one up and for the very small', () => {
    expect(shown('1 km in m')).toBe('1,000 m');
    expect(shown('12 km in miles')).toBe('7.456454 mi');
    expect(shown('1 ns in s')).toBe('1e-9 s');
  });
});
