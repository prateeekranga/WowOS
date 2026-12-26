// Which chord the stand-in core takes as a shortcut that works in every program, by the rule the real core keeps
// (`Chord::parse` in control.rs and `may_be_taken` in keys.rs): it must be usable at all, a key that no program or Windows
// uses every day has to be in it (Alt or the Windows key), Alt alone is not given with F4, Tab, Esc or an arrow, and the
// Windows key alone is not given with a letter, a digit, an arrow or Tab. The empty text is no shortcut at all, which is allowed.

type Modifier = 'ctrl' | 'shift' | 'alt' | 'win';

const MODIFIERS: Record<string, Modifier> = { ctrl: 'ctrl', control: 'ctrl', shift: 'shift', alt: 'alt', win: 'win' };

/** The key names the core knows, as the numbers Windows gives them. */
const NAMED: Record<string, number> = {
  plus: 0xbb,
  minus: 0xbd,
  comma: 0xbc,
  ',': 0xbc,
  period: 0xbe,
  '.': 0xbe,
  space: 0x20,
  enter: 0x0d,
  return: 0x0d,
  tab: 0x09,
  esc: 0x1b,
  escape: 0x1b,
  delete: 0x2e,
  del: 0x2e,
  backspace: 0x08,
  home: 0x24,
  end: 0x23,
  left: 0x25,
  up: 0x26,
  right: 0x27,
  down: 0x28,
};

function keyOf(name: string): number | null {
  if (Object.hasOwn(NAMED, name)) return NAMED[name]!;
  if (/^[a-z]$/.test(name)) return name.toUpperCase().charCodeAt(0);
  if (/^[0-9]$/.test(name)) return name.charCodeAt(0);
  const digits = /^f([0-9]+)$/.exec(name)?.[1];
  if (digits !== undefined) {
    const n = Number(digits);
    return n >= 1 && n <= 24 ? 0x70 + n - 1 : null;
  }
  return null;
}

/** Whether the core would keep this text as a shortcut. Not the empty text, which switches the shortcut off. */
export function mayBeTaken(chord: string): boolean {
  const modifiers = new Set<Modifier>();
  let key: number | null = null;
  for (const part of chord.split('+').map((p) => p.trim().toLowerCase())) {
    const modifier = Object.hasOwn(MODIFIERS, part) ? MODIFIERS[part] : undefined;
    if (modifier) {
      modifiers.add(modifier);
      continue;
    }
    if (key !== null) return false;
    key = keyOf(part);
    if (key === null) return false;
  }
  if (key === null || modifiers.size === 0) return false;
  if (!modifiers.has('alt') && !modifiers.has('win')) return false;
  const onlyAlt = modifiers.size === 1 && modifiers.has('alt');
  const onlyWin = modifiers.size === 1 && modifiers.has('win');
  const letterOrDigit = (key >= 0x30 && key <= 0x39) || (key >= 0x41 && key <= 0x5a);
  const arrow = key >= 0x25 && key <= 0x28;
  return !((onlyAlt && (key === 0x73 || key === 0x09 || key === 0x1b || arrow)) || (onlyWin && (letterOrDigit || arrow || key === 0x09)));
}

/** The settings that hold a shortcut, and what each is for, in the words of a refusal. */
const FOR: Readonly<Record<string, string>> = {
  'search.shortcut': 'Search',
  'overview.shortcut': 'All Windows',
  'overview.appShortcut': 'the windows of an app',
};

/**
 * What is said of a shortcut that is refused, or null when the value is fine: text the core would keep, the empty text, or a
 * setting that holds no shortcut. The core trims first, so a value that only has spaces around it is the same value.
 */
export function shortcutRefusal(setting: string, value: unknown): string | null {
  const what = Object.hasOwn(FOR, setting) ? FOR[setting] : undefined;
  if (what === undefined || typeof value !== 'string' || value.trim() === '') return null;
  return mayBeTaken(value) ? null : `"${value}" cannot be the shortcut for ${what}`;
}
