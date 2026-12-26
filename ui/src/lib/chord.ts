// A shortcut is kept in words ("Win+Ctrl+Up", see `Chord::parse` in the core). On screen its arrows are drawn, as they are on the keys.

const arrows = new Map([
  ['up', '↑'],
  ['down', '↓'],
  ['left', '←'],
  ['right', '→'],
]);

/** The text to show for a shortcut. */
export function chordText(chord: string): string {
  return chord
    .split('+')
    .map((key) => arrows.get(key.trim().toLowerCase()) ?? key.trim())
    .join('+');
}
