# The Control Hub: how a look is made

The hub is one model and four drawings: `Tiles.svelte`, `List.svelte`, `Board.svelte` and `Rings.svelte`. The script and the markup of a look are 100 to 200
lines, its styles more than that, and it has no logic of its own: what to show, in which order and in which words is `lib/hub.ts`; what a press does is
`lib/hub-state.svelte.ts`
(class `Hub`); what a control says to a screen reader and the keyboard is a control in this folder; the frame (`../Hub.svelte`) is the dialog, the keys,
the pages and the shared looks of what is on them. **A look file never contains `invoke(`**: a test (`../hub.test.ts`) fails when one does.

**The tabs are the frame's.** A person can have the day as a tab in the hub (`hub.today` is `tab`). Two tabs (`../Tabs.svelte`) then stand above the
page, whatever the look, and the calendar of the Today panel (`../Calendar.svelte`) is the page of the second. A look is drawn below them as it is
without them and knows nothing of them. What differs between the looks (the corner of the tabs and of the calendar, List without a tile) stands in
those two files, by `data-look`. The rules of a look are global, so the calendar and the tabs have class names that no look uses: a test
(`../hub-day.test.ts`) reads both and fails when one is shared.

## What a look gets

`Tiles.svelte` is the example to read first. A look is a component with these props (`LookProps` in `lib/hub-state.svelte.ts`):

```svelte
<script lang="ts">
  import type { LookProps } from '../../../lib/hub-state.svelte';
  let { hub, blocks, liquid }: LookProps = $props();
</script>
```

- `hub`: the class. It reads what the person chose (`hub.settings.modules`, `.switches`) and what the computer says (`hub.status`), on demand, never copied.
  What a look reads from it: `hub.connections` (`'network' | 'wifi' | 'bluetooth'` in order, as the first press found them), `hub.quick` (the quick switches
  in the person's order, see below), `hub.readings` (the two figures), `hub.asked(radio)` (what a press asked of a radio, or null),
  `hub.radioOn(radio)`, `hub.dark`.
- `blocks`: what is drawn, in the person's order. Four kinds, `Block = { kind, parts }`:

  | kind | parts it can have | what a look draws |
  |---|---|---|
  | `toggles` | `connections`, `switches` | the network and the radios; the quick switches |
  | `levels` | `display`, `sound` | a slider each (display only when the display allows it) |
  | `playing` | `playing` | the track and its three buttons |
  | `figures` | `readings`, `battery` | processor and memory as one button; the battery as another |

  Parts stand in the person's order; neighbours of a kind are one block (`['connections', 'switches']`), anything between keeps them apart. A module the
  computer lacks (no brightness to set, no battery) is not in `blocks`, and nothing leaves a hole. A look draws `{#each blocks as block (block.parts[0])}`
  and each part in turn. A look that has to stand one part somewhere else than its place (Board: sliders always on the right) finds it in `blocks`.
- `liquid`: the glass is liquid. It is read once, when the hub is drawn, from the box that Panel draws round it (`data-material`): the panel keeps its pane while
  it is open. Never read the setting. A piece of glass is `{@attach liquid ? piece() : undefined}` (`lib/glass/piece.ts`); it gives the element
  `backdrop-filter` at its own size and the rim light of `liquid.css`. The controls put `data-on` on what is lit and `data-off` on a small round control that is
  not, which is all the light that liquid glass needs.

The frame puts the look in `.page`, a grid of one column (`minmax(0, 1fr)`, so that a long name is cut with an ellipsis and never widens the page) with
`gap: var(--look-gap)` and `padding: var(--look-padding)`; the width is `var(--look-width)`; all three come from `LOOKS[look]` (`lib/hub.ts`), as does the
corner of the box round the hub (the frame sets `--radius-panel` on it). A look is therefore either a fragment of grid cells, as Tiles is, or one root
element of its own. The frame carries `data-look="<look>"`: **a look's rules begin there**, and are global because the controls draw the elements:

```css
:global([data-look='list']) :global {
  .row { display: flex; }
}
```

Shared and weak (`:where(.hub)`, so that a look's rules win without trying) are `.tile`, `.badge`, `.words`, `.name`, `.detail`, `.caption`, `.with-button`,
`.tiny`, `.round`, `.row`, `.grow` and `.pill` in the frame, and the Sound page uses them too. Give a look its own names for the rest.

Every look needs, in its own style, a `@media (forced-colors: active)` block that writes the keyboard ring again (`outline: 3px solid Highlight`) for what has an
edge of its own (a test checks it).

## The controls

Each takes `hub` and the `class` of its element, passes anything else (`{@attach piece()}`, `data-*`, `style`) on to it, and has a default inside that fits
most looks. A look that draws it another way gives `children`. What they do and what a screen reader hears is the same in every look: that is the point of them.

| control | element | what it does | inside, if `children` is not given |
|---|---|---|---|
| `QuickSwitch` `{quick, hub}` | `button` | `hub.press(quick.id)`; a right-click or the Menu key opens its page of Windows Settings; `aria-pressed` for a `switch`, described as `Opens Windows Settings` for a `page` | round `badge` with the symbol, `words` with the name and, for a switch, `On` or `Off`. `children(quick)` |
| `RadioPair` `{radio, hub}` | `div` with two buttons | the `badge` button is the switch (`role="switch"`, `hub.flip`); the `words` button opens the page of Windows. While a press is under way it shows what it asked for and has the class `busy` | `children` adds a third part behind the words: a drawn switch |
| `Network` `{hub}` | `button` | opens the network page of Windows | `badge` and `words` |
| `Level` `{which: 'display' \| 'sound', hub, shape, size, thick, length, liquid}` | a `Slider` | asks the core for the level; named `Display` or `Sound`; the floor of the display holds | `children` is what the slider draws inside |
| `Mute` `{hub}` | `button` | mutes the sound, `aria-pressed`, class `on` while muted | the crossed-out speaker |
| `SoundLink` `{hub}` | `button` | turns to the page about sound; the keyboard comes back to it | name, where the sound comes out, a chevron |
| `Playing` `{hub, lit}` | `div` | the track, artist and app (each `dir="auto"`), and three buttons (`.transport`, the middle one `.main`, which has `data-playing` while it plays), disabled when they can do nothing | not replaceable: it is its classes `words`, `name`, `detail`, `transport`, `main` that a look styles. `lit` gives `.main` `data-on` / `data-off` too, for a look that draws it as a round control (liquid glass then lights it) |
| `Readings` `{hub}` | `button` | ONE button that says both figures by name and opens Task Manager. Figures come from the core only while the page of controls shows them; until the first reading they are a dash (`–`) | a `figure` for each: `reading` (name, figure) above a `meter`. `children(readings)` gets `Reading[]`: `{id, name, text, percent, ratio, said, detail}` |
| `Battery` `{hub}` | `button` | opens the power page of Windows | the symbol that shows the charge, name, detail, percent. `children({percent, detail})` |
| `Note` `{hub}` | `div role="status"` | what the hub has to say about a radio that would not switch, with a button to where something can be done | the card: `class` is the card's, `note` is added |

**Where a look says where its notes stand:** put `<Note {hub} class="tile" />` where the note should appear (Tiles: under the grid of switches). The place with
`role="status"` is on the page whether or not there is a note, so that a screen reader announces one that comes. Without it a look has no notes.
**An empty hub** (no module, or only ones that the computer lacks) says so in one line and offers its page in Settings: the frame does that, a look draws nothing for it.

Examples (Tiles, shortened):

```svelte
<RadioPair {hub} radio="wifi" class="tile toggle split" {@attach liquid ? piece() : undefined} />
<QuickSwitch {hub} quick={one} class="tile toggle" />
<QuickSwitch {hub} quick={lock}>
  {#snippet children(q)}<span class="disc"><Glyph name={q.glyph} /></span>{q.name}{/snippet}
</QuickSwitch>
<Level {hub} which="sound" {liquid}><span class="tiny"><StatusGlyphs kind="volume" volume={{ level: 1, muted: false }} /></span></Level>
<Mute {hub} class="round" />
<SoundLink {hub} class="caption more" />
<Playing {hub} class="tile playing" />
<Readings {hub} class="tile readings" />
<Battery {hub} class="tile row" />
<Note {hub} class="tile" />
```

The quick switches: `hub.quick` is `Quick[]` = `{ id, name, glyph, kind: 'switch' | 'button' | 'page', on, detail, page }`. Switches have a state; Lock and
Show Desktop are buttons (they close the hub first); Night Light, Do Not Disturb and Mobile Hotspot are pages (an arrow `out` on them). Tiles puts the
switches in its grid and the others together in one tile. The symbols are in `lib/ui/shapes/hub.ts` (`lock`, `desktop`, `warm`, `quiet`, `hotspot`, `out`,
`chip`, `memory`, `note`, `battery`); `MODULE_GLYPHS` has one for each module.

## The slider's four shapes

`Slider.svelte` (used by `Level`): `shape`: `bar` (today's, 22 high, the symbol at its start), `line` (a 4 px rail with a 14 px knob; the box is 30 high for a finger),
`upright` (a well of 50 by `length`, default 120, a cap of `size` 22 that slides, a line from the bottom, marks at the edges) and `ring` (270 degrees, open at the bottom,
level 0 at the lower left, 1 at the lower right; a box of `thick` 124, knob `size` 17; what is in `children` stands in the middle).

```svelte
<Level {hub} which="display" shape="line" size={14} {liquid} />
<Level {hub} which="sound" shape="upright" size={22} length={140} {liquid} />
<Level {hub} which="sound" shape="ring" size={17} {liquid}><span class="figure">{level}</span></Level>
```

Grip, pacing, echo and keys are one piece of code; only the pointer's place on the travel (`lib/slider.ts`: `alongBar`, `alongUp`, `ringPress`, `ringFollow`)
and the drawing differ. In the ring a drag never jumps across the gap (a pointer that crosses the bottom leaves the level at its end, and goes on when it comes
back round), a press in the gap takes the nearer end, a pointer in the middle (7 % of the width) is ignored on a drag, and a press anywhere in the box sets the level
by the direction. An upright one says `aria-orientation="vertical"`. The mouse wheel does nothing in any shape. On liquid glass the knob becomes a drop of glass
(`Drop.svelte`) while it is held; for `upright` and `ring` it sits in a box as large as itself that is moved to the knob. The symbol on a `bar` and what is in a `ring`
come from `children`; `line` and `upright` take none. The size and the room round a slider are the look's.

**What a look does round a `ring`** (`Rings.svelte` is the example): the figure is put in `children` and reads the level from `bind:level` on `Level`, so that it moves with the
pointer and not with the core. A press on the figure and a press in the gap would set the level by the direction, or to an end, so the look lays a disc over the middle and a
rectangle over the gap, both above the slider and both empty (the button or the picture that stands in the gap is inside the rectangle); a drag that began on the ring goes on
through them, because the slider holds the pointer. The keyboard ring is an open ring of the look's own outside the dial (an outline would be the square of the box).
A snippet with a parameter cannot be handed to a control as `children`: its type is the one of the implicit `children` as well. Read from `hub` inside a snippet without one.

## Seeing every case

The stage (`http://127.0.0.1:1420/`, or a copy you built) takes these switches in its address, one or several together:

- the look and what the person chose: `?look=tiles|list|board|rings`, `?modules=all|none|connections,switches,display,sound,playing,readings,battery`,
  `?switches=all|none|dark,awake,lock,desktop,nightLight,quiet,hotspot` (words in any order; unknown ones and repeats are dropped as the core drops them),
  `?today=apart|tab` (`tab`: the day is a tab in the hub, and the clock opens the hub on it).
- what the computer says: `?battery=none|low|charging|saver|full`, `?brightness=none`, `?music=none|paused`, `?sound=muted|zero|full`, `?names=long` (names of 40
  characters and more, the track title right to left), `?radios=refused|failed|held|none|cable`, `?load=none` (Windows will not say how hard it works: the figures stay dashes).
- the glass: `?material=frosted|liquid`, `?glass=clear|thin|standard|dense|solid`, `?wall=white|black|checks|busy|bright|dark|lines` or the name of a picture of the painter.
  The scheme is the hub's own Dark Mode, or the browser's colour scheme.

The pictures that count are taken from this, large, in both schemes and both kinds of glass. For the first of them, `?material=frosted` with the usual settings is the
hub **as it was before the looks, to the pixel**: take that picture before a change and after it, and keep Tiles equal.

## What List and Board added

- **A figure beside a slider** follows a held knob through `bind:level`: `<Level {hub} which="display" bind:level={display} />` gives the level on screen, 0 to 1, which
  is ahead of the core's while a pointer or a key holds it (`Slider` has `level = $bindable()`, `Level` passes it on). The figure is `aria-hidden`: the slider says it.
- **Arrangement belongs to the model.** Board does not choose where a part goes; `boardOf(blocks)` (`lib/hub-board.ts`) gives its rows: all keys and faders in one row at the
  place of whichever comes first (keys at the left, faders at the right), every other module a row of its own, the track and the battery in one row when they stand next
  to each other. A look that arranges the blocks in another way than the person's order does the same: a pure function with tests, and the look loops over its result.
- **Class names.** The rules of a look are global, so a look must not give an element of its own a class that `Slider.svelte` uses (`track`, `bar`, `line`, `upright`, `ring`,
  `fill`, `knob`, `cap`, `level`, ...): the rule would hold for the slider's parts too. A test (`../hub-looks.test.ts`) reads both and fails when one is shared.
- **A switch that is drawn.** In List a radio has the round symbol (the switch for the keyboard and a screen reader) and a drawn switch at the row's end for a pointer: the
  drawn one is a `button` with `tabindex="-1" aria-hidden="true"` that presses the same radio. A quick switch is one button, and its drawn switch is a `span` inside it.
- **Rows that fill themselves.** Board's keys and pads are flex rows that wrap (`flex: 1 1 10em` and `1 1 5.2em`, in em of the text), so a row that is not full is shared out
  between its keys and a larger text puts fewer in a row; nothing is a fixed number of columns.
- **The thin rail** (`shape="line"`) has a box of 8 px corners (it is 30 px high for a finger), so that its keyboard ring is a rounded one like the rows it stands between.
- **The page about sound** takes `liquid` and `shape` (`bar` or `line`) from the frame; its tiles are pieces on liquid glass, and from 420 px it puts the outputs and the apps
  side by side (a container query on the page, which only Board is wide enough for).

