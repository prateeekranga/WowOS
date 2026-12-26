import { describe, expect, it } from 'vitest';
import { calculate, copyNumber, figuresFor, formatNumber, numberStyle } from './calc';

describe('calculate', () => {
  it('does ordinary arithmetic in the usual order', () => {
    expect(calculate('1 + 2 * 3')).toBe(7);
    expect(calculate('(1 + 2) * 3')).toBe(9);
    expect(calculate('10 / 4')).toBe(2.5);
    expect(calculate('2^3^2')).toBe(512);
    expect(calculate('-2^2')).toBe(-4);
    expect(calculate('7 - -3')).toBe(10);
  });

  it('hides the dust of binary fractions', () => {
    expect(calculate('0.1 + 0.2')).toBe(0.3);
    expect(calculate('1.1 * 3')).toBe(3.3);
  });

  it('keeps every digit left of the point, up to what a double holds exactly', () => {
    // Rounding to twelve figures turned these into 1,099,511,627,780 and the like.
    expect(calculate('2^40')).toBe(1099511627776);
    expect(calculate('1024^4')).toBe(1099511627776);
    expect(calculate('2^45')).toBe(35184372088832);
    expect(calculate('10000000000000 + 1')).toBe(10000000000001);
    expect(calculate('123456789012345 + 1')).toBe(123456789012346);
    expect(calculate('2^50')).toBe(1125899906842624);
    expect(calculate('999999999999 + 2')).toBe(1000000000001);
    // 20! is 2432902008176640000: above 2^53 the sixteenth figure is already dust, so fifteen are kept, and these are zeros.
    expect(calculate('20!')).toBe(2432902008176640000);
    // And the dust of fractions is still hidden, also next to big whole parts.
    expect(calculate('0.1 + 0.2')).toBe(0.3);
    expect(calculate('1000000 * 1.1')).toBe(1100000);
    expect(calculate('4294967296 * 1.1')).toBe(4724464025.6);
  });

  it('reads the symbols and words people type', () => {
    expect(calculate('6 × 7')).toBe(42);
    expect(calculate('84 ÷ 2')).toBe(42);
    expect(calculate('6 x 7')).toBe(42);
    expect(calculate('1,250 + 750')).toBe(2000);
    expect(calculate('2e3 + 1')).toBe(2001);
    expect(calculate('5!')).toBe(120);
  });

  it('understands percentages', () => {
    expect(calculate('15% of 80')).toBe(12);
    expect(calculate('200 + 10%')).toBe(220);
    expect(calculate('200 - 25%')).toBe(150);
    expect(calculate('50%')).toBe(0.5);
  });

  it('knows a few functions and constants', () => {
    expect(calculate('sqrt(16)')).toBe(4);
    expect(calculate('sqrt 16 + 1')).toBe(5);
    expect(calculate('√81')).toBe(9);
    expect(calculate('sin(30)')).toBe(0.5);
    expect(calculate('2pi')).toBeCloseTo(6.2831853, 6);
    expect(calculate('3(4 + 1)')).toBe(15);
  });

  it('forgives a bracket not yet closed', () => {
    expect(calculate('2 * (3 + 4')).toBe(14);
  });

  it('says nothing about things that are not sums', () => {
    expect(calculate('42')).toBeNull();
    expect(calculate('-5')).toBeNull();
    expect(calculate('pi')).toBeNull();
    expect(calculate('notepad')).toBeNull();
    expect(calculate('chrome 2')).toBeNull();
    expect(calculate('1 +')).toBeNull();
    expect(calculate('1 / 0')).toBeNull();
    expect(calculate('')).toBeNull();
    expect(calculate('2 $ 3')).toBeNull();
    expect(calculate('3 4')).toBeNull();
  });
});

describe('formatNumber', () => {
  it('groups digits and drops needless decimals', () => {
    expect(formatNumber(1234567.5)).toBe('1,234,567.5');
    expect(formatNumber(42)).toBe('42');
    expect(formatNumber(1 / 3)).toBe('0.3333333333');
  });

  it('switches to powers of ten for the very large and very small', () => {
    expect(formatNumber(1e21)).toBe('1e+21');
    expect(formatNumber(1.5e-9)).toBe('1.5e-9');
  });

  it('writes a whole number a double holds exactly in full, and powers of ten only beyond that', () => {
    expect(formatNumber(1099511627776)).toBe('1,099,511,627,776');
    expect(formatNumber(1e15)).toBe('1,000,000,000,000,000');
    expect(formatNumber(1125899906842624)).toBe('1,125,899,906,842,624');
    expect(formatNumber(Number.MAX_SAFE_INTEGER)).toBe('9,007,199,254,740,991');
    expect(formatNumber(2 ** 53 + 2)).toBe('9.007199e+15');
    expect(formatNumber(-1e15)).toBe('-1,000,000,000,000,000');
    // What is copied is the same digits.
    expect(copyNumber(1125899906842624)).toBe('1125899906842624');
  });

  it('keeps ten figures, not ten decimals, below one', () => {
    // These showed 0.0000006214 and 0.0000022046 while the clipboard text carried every figure.
    expect(formatNumber(6.213712e-7)).toBe('0.0000006213712');
    expect(formatNumber(2.204623e-6)).toBe('0.000002204623');
    expect(formatNumber(3.937008e-5)).toBe('0.00003937008');
    expect(formatNumber(1 / 3)).toBe('0.3333333333');
    expect(formatNumber(0.5)).toBe('0.5');
    expect(formatNumber(0.1)).toBe('0.1');
    expect(formatNumber(-0.25)).toBe('-0.25');
    expect(formatNumber(0)).toBe('0');
    expect(formatNumber(6.213712e-7, numberStyle('de-DE'))).toBe('0,0000006213712');
  });

  it('keeps ten decimals from one up', () => {
    expect(formatNumber(1.00000000012)).toBe('1.0000000001');
    expect(formatNumber(1234.5)).toBe('1,234.5');
    expect(formatNumber(2 / 3 + 1)).toBe('1.6666666667');
  });
});

describe('figuresFor', () => {
  it('keeps at least what it is asked for, and every digit left of the point up to sixteen', () => {
    expect(figuresFor(0.1 + 0.2, 12)).toBe(12);
    expect(figuresFor(3.3000000000000003, 7)).toBe(7);
    expect(figuresFor(1099511627776, 12)).toBe(13);
    expect(figuresFor(1099511627776, 7)).toBe(13);
    expect(figuresFor(1125899906842624, 7)).toBe(16);
    expect(figuresFor(-1125899906842624, 7)).toBe(16);
    expect(figuresFor(Number.MAX_SAFE_INTEGER, 12)).toBe(16);
  });

  it('stops at fifteen above 2^53, where a double no longer holds every digit', () => {
    expect(figuresFor(2 ** 53 + 2, 12)).toBe(15);
    expect(figuresFor(2432902008176640000, 12)).toBe(15);
    expect(figuresFor(1e300, 7)).toBe(15);
  });
});
