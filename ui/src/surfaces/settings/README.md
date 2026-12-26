# The Settings window, in parts

For whoever adds a page, a row or a setting here. The window is a frame (`Settings.svelte`), pages (`pages/`), parts that pages are made of
(`parts/`) and drawings (`art/`). What a row says and where it is lives in an index (`ui/src/lib/settings/`); what a setting is (its words and its
range) lives in the table `crates/wowos-shell/src/settings_table.json`. Nothing is written twice.

```
surfaces/settings/
  Settings.svelte      the frame: the find field, the tabs, the heading, the line that says what went wrong, the page and its foot.
                       Do not open it to add a page.
  Welcome.svelte       the welcome of the first start: four steps in the place of the tabs and the page (see below)
  pages/<Id>.svelte    one page, `let { s, info }: PageProps = $props()`
  parts/               Row Group Aside Toggle Segments Select Slide TextField OpenButton Cards Swatches Arrange for pages; Find Found Foot for the frame;
                       InPlace, the row that tries the taskbar's absence beside it, and TaskbarNote, the line under it and under the plain switch
  art/                 drawings that belong to one page: CornerMap (Screen Corners), Mini and MiniFilters (Appearance), WallNow, WallPicture and
                       WallSave (Wallpaper), DockSample (Dock, and the four looks), HubPicture (Control Hub), BarPicture, GridPicture, SearchPicture
lib/settings/
  pages.ts             the eleven page ids in the order of the tabs, and PageProps
  places.ts, place.ts  the index: name -> { page, title, note?, also?, choices?, when?, needs?, off?, shows? }; `places/<id>.ts` holds one page's
                       entries
  find.ts              findPlaces(text, s, info): the rows that answer what a person typed (loaded when the find field is first focused, not
                       when the window opens: the frame imports it with `import()`)
  go.ts, reveal.ts     where a word from outside leads (`wayTo`), and what is done on the page: scroll, light, keyboard
  reset.ts             the names a page sends to Reset This Page (`namesOn`), when it is not needed, what the Undo line says
  close.ts             what the keys of the window do (`keyDoes`): Ctrl+F, Escape, Ctrl+W; and of the welcome (`welcomeKeyDoes`)
  welcome.ts           the steps of the welcome, the step an address asks for, the five places of the third step with the keys that are the person's
  change.svelte.ts     set, change, reset, undo, session, and the taskbar's trial
  in-place.ts          what the taskbar's row shows while it is tried, and the seconds it says
  magnify.svelte.ts    the Magnification row: Off, Subtle, Large, Custom stand for sets of two numbers; `asked.custom` is the window's own state
  mark.ts              the row for the mark of open apps: None, Dot, Dash, A dot for each window stand for two settings
  styles.ts, mini-of.ts, mini-glass.ts   the six styles of the Appearance page, what each card draws (and the desktop as the person has it now,
                       `miniNow`, for the welcome), and the glass filters of the cards (each once for the page, `MiniFilters`)
  file.ts              what a saved or loaded settings file says (`sayOf`): a sentence or two, none for a closed window, no counts
  table.ts             the table: entryOf, wordsOf, valueOf
  source.ts            for tests: reads a component's script, style, markup, forced-colors rules
lib/strings/en/        settings.ts (its last blocks are the Control Hub page's and the welcome's), appearance.ts, wallpaper.ts, dock.ts, bar.ts, grid.ts, search.ts,
                       styles.ts (only this window loads them); en.ts and en/hub.ts are the common table
lib/shown-list.ts      the rules of Arrange
lib/hub-picture.ts     the shapes and the one scale of the four drawings on the Control Hub page (`art/HubPicture.svelte` draws them)
```

## The one rule

A part takes `at`, the name of a setting (`dock.size`), or of a row that is no setting (`windows.theme`, `wallpaper.restore`: any name that is no
setting and not one letter from one, a test sees to it). Title, note and other words come from the place of that name, the words and the range from
the table, the value from the state, and a change is written through `change.svelte.ts`. A page never writes a title, a number, a word of a setting
or a call to the core. A part given a name that has no place draws nothing (and `places.test.ts` says which row is missing).

## The parts

Every part is in light, dark, a contrast theme (forced-colors), a narrow window (620 and 480 px) and by keyboard alone. Every row carries
`data-at="<name>"`, which is what a link into Settings scrolls to.

| Part | Props | Example |
| --- | --- | --- |
| `Group` | children | `<Group><Toggle at="dock.magnify" /><Slide at="dock.magnifyScale" /></Group>` |
| `Row` | `at?`, `title?` (a key, for a line that is no row of the index), `wide?` (control below the words), children | `<Row at="windows.motion"><span>On</span></Row>` |
| `Aside` | `warning?`, children | `<Aside warning>{t('settings.shortcut.taken')}</Aside>` |
| `Toggle` | `at`, `checked?` (what to show when it is not what the setting holds), `describedby?`, `on?` and `off?` (both, for a setting of words: it shows on while the setting holds `on` and writes `on` or `off`; without them it writes true or false, which the core takes only for a yes or a no) | `<Toggle at="bar.clock24h" checked={hour24Of(...)} />`, `<Toggle at="bar.displays" on="all" off="main" />` |
| `Segments` | `at`, `words?` (which of the table's words, in this order), `options?` (`{value,text}[]` for what is no word of the table), `describedby?`, `value?`, `onpick?` (for a row that is no setting), `wide?` | `<Segments at="dock.position" words={['left','bottom','right']} />` |
| `Select` | `at`, `words?`, `options?` (`{value,text}[]`; `countChoices(at, zeroText)` makes them for a whole number, with "Automatic" for the table's `zero`), `describedby?`, `value?`, `onpick?` | `<Select at="search.webEngine" />`, `<Select at="appGrid.columns" options={countChoices('appGrid.columns', 'settings.gridAutomatic')} />` |
| `Slide` | `at`, `min?`, `max?` (inside the table's range: a test sees to it), `step?` (else the table's, else 0.1 for a number and 1 for a whole number), `live=true` (`false`: report when the thumb is let go), `readout?`, `onmove?` (hears the value as the thumb moves, and `null` when the slider shows what is set again: for a sample that follows the thumb) | `<Slide at="dock.size" live={false} readout={(v) => String(v)} />` |
| `TextField` | `at` (a setting that is a text), `example?` (a key, shown while the field is empty), `describedby?`. Writes when the person leaves the field or presses Enter; a refusal is shown in the frame's line and the field keeps the text, marked as wrong | `<TextField at="search.webAddress" example="settings.webAddress.example" />` |
| `OpenButton` | `at`, `text` (key), `run`, `disabled?`, `byItself?` (its own words say it all), `before?` (snippet) | `<OpenButton at="general.windowsSettings" text="settings.open" run={() => act('windows-settings')} />` |
| `Cards` | `at`, `words?`, `picture: Snippet<[word]>`, `across?`, `shape?`, `say?`, `on?`, `onpick?`, `focusOnly?`; or `row` with `choices` in place of `at` | see below |
| `Swatches` | `at`, `words?`, `on?` and `onpick?` (as for `Cards`), `colours?` (`{word: '#rrggbb'}`, added to the table's), `sample?` (snippet for a word with no colour) | `<Swatches at="appearance.accent" colours={{ windows: s.appearance.windowsAccent }} />` |
| `Arrange` | `at` (a list setting), `words?`, `describedby?`, `glyphs?` (`{word: GlyphName}`, a symbol before a name), `details?` (`(word) => StringKey \| null`, a small line below a name, read with its grip and its switch) | `<Arrange at="hub.modules" glyphs={MODULE_GLYPHS} />` |

`Cards`, `Swatches`: a radio group. Tab stops on the chosen one (the first when none is chosen), the arrow keys move and choose and wrap (with
`focusOnly`, for a choice that is a big step such as a style, they only move the focus, Enter or Space chooses, and Tab comes back to the card that had the
focus last), the
picture is hidden from screen readers, the name is under it, the chosen one has a ring and a check. A box of 10 to 7, at least 112 px wide, four
beside each other at 880 by 620, then they wrap. Draw the picture to fill its box (an svg with `viewBox="0 0 100 70"`, `width: 100%; height: 100%`):

```svelte
{#snippet drawing(word)}<MaterialPicture {word} />{/snippet}
<Cards at="appearance.material" picture={drawing} />
```

Few choices can be large: `across={2}` stands two beside each other over the whole width while there is room (each keeps at least 104 px, below that
as many as fit), and `shape="16 / 10"` gives the picture another shape (an `img` in it is cut to fit, not squeezed). `say` gives a card its whole name
for a screen reader when the words below it leave something out. A row by its name can be told which card is `on` (`null`: none) and what `onpick` does,
where a click changes more than the one setting:

```svelte
<Cards at="wallpaper.design" across={2} shape="16 / 10" say={nameOf} on={ours} onpick={putUp} picture={drawing} />
```

A choice that stands for several settings (a ready-made style) has no `at`. It passes `{row, choices, on, onpick}`: `row` is the name of its place in the
index, which gives it its title and note and lets Find lead to it, and `on` is `null` when none of the choices matches now:

```svelte
<Cards row="appearance.styles" choices={styles} on={current} onpick={apply} picture={drawing} />
```

`Arrange`: the words that are on stand first in the person's order, the others below in the usual order (the table's). A grip at the left of a
line is a button: the arrow keys up and down move the line (the focus stays on it), a mouse, finger or pen pulls it (`touch-action: none`),
Escape lets it go, and a line under the list (`role="status"`) says where it went. A word that is switched on goes behind the nearest shown word
before it in the usual order, or to the front. The rules are `lib/shown-list.ts` (`cleaned`, `lines`, `switchedOn`, `switchedOff`, `dropped`, `moved`,
`sameList`), with tests, and are also for the menu bar's right-click menu. The list is written whole at every change.

## Adding a page

1. The id is one of `PAGES` in `lib/settings/pages.ts` (general, appearance, wallpaper, bar, dock, search, grid, hub, corners, shortcuts, about). A
   new id goes there, in the place its tab should have, with a symbol. The core opens Settings at any word of letters, digits and dots
   (`open_settings`), and the frame falls back to General for one it does not know, so nothing else lists the ids.
2. `pages/<Id>.svelte`: the id with a capital, `let { s, info }: PageProps = $props();`, made of `Group`s of parts.
3. `lib/settings/places/<id>.ts`: `export const places = onPage('<id>', { ... })`, and add the import in `places.ts` for a new file.
4. The tab shows as soon as the page file is there and `places` has one entry. Nobody opens `Settings.svelte`.

A row that is only there sometimes says so once, in its place, and the page asks the same:

```ts
'dock.magnifyScale': { title: 'settings.magnifyScale', also: 'settings.magnifyScale.also', when: custom, needs: 'dock.magnify' },
```
```svelte
{#if here('dock.magnifyScale', s, info)}<Slide at="dock.magnifyScale" min={1.1} />{/if}
```

A row of words that stands for several settings (Magnification, the mark of open apps) is a `Segments` with `options`, `value` and `onpick` and has no
words of the table of its own: `lib/settings/magnify.svelte.ts` and `mark.ts` say which settings each word writes, and the place has no `choices`.

`lib/settings/places.test.ts` draws every page with every optional row there and again with each away, and checks that the rows drawn are exactly the
places of that page that are there now, so find can never lead to a row that is not shown. It also fails for a setting of the table that has no
place and is not in `noRow` (with a reason).

## A place

```ts
'dock.position': {
  title: 'dock.position',                         // a key; the row's name, also the control's name for a screen reader
  note: 'settings.x.note',                        // optional; a key, or (s) => key for one that depends on the state
  also: 'settings.dockPosition.also',             // optional; a key whose text is a list of other words the row is found by
  choices: { left: 'dock.position.left', ... },   // a name for each word of the table: exactly the table's words, a test sees to it
  when: (s, info) => s.displays.length > 1,       // optional; is the row there now
  needs: 'dock.magnify',                          // optional, with `when`: the row of the same page whose state decides `when`
  off: (s) => (s.settings.dock.shelf === 'edge' ? 'settings.dockEdgeGap.off' : undefined), // optional: why the row cannot be used now
  shows: true,                                    // optional: the row only shows something (what Windows says, the version)
},
```

`needs` is for a link into a row that is not there (`settings:dock.magnifyScale` while Subtle or Large is chosen): the page opens and the row that
decides (`dock.magnify`, which is there and can be set to Custom) is lit and has the keyboard. A row that must be found by its own words while it is away
has them in the `also` of the row that is always there (the slider of the largest size is found through Magnification). Without it the heading of the page is lit.
Only a row that depends on another row of the page has one; a row that depends on the computer (a second display, safe mode) has none.

`off` is for a row that is there and cannot be used while another setting is as it is (a mark for open apps while the dock marks none). While it
gives a key, `Row` dims the row, switches the control off (a disabled `fieldset` round whatever is in it) and puts the reason in place of the note,
which the control is also described by. Prefer `when` where the row would be only noise (a second slider that exists only with magnification); prefer
`off` where the person should see that the choice exists and what to do to get it. A row that can be dimmed is in `dimmedBy` of `places.test.ts`.

`shows` is for a row with nothing to choose or to press. Find puts it behind the rows that change something ("transparent" leads to Glass, and
not to what Windows says of transparency), unless what was typed is its title.

## Nothing sticks

No part or page uses `position: sticky` or `fixed`, and none has a scroll box of its own inside the page (`settings.test.ts` reads every style). A box that
stays in view while the page scrolls hides the control that the keyboard is on, since the browser scrolls a focused control to the edge of the page. The
dock sample on the Dock page stands in the page like any other card.

## Texts

Every word a person sees or hears is a key. `t(key, { name })` fills `{name}`.

- Words that only this window says: `lib/strings/en/settings.ts` (`appearance.ts` for the Appearance builder, `wallpaper.ts` for the Wallpaper
  builder, `dock.ts`, `bar.ts`, `grid.ts` and `search.ts` for those pages, `styles.ts` for the styles and the settings file; the Control Hub page's
  words and the welcome's are the last blocks of `settings.ts`). They are loaded when the window opens and by nothing else. A test fails when any other file asks for such a key. That includes a
  file that names a setting with the same string: a text keyed `wallpaper.design` is found in the stand-in's `'wallpaper.design'`. Key a text
  by what it is, not by the name of its setting (`wallpaper.design.title`, `settings.dockSize`).
- Words that another window may also say (the sentence for a refused setting, the names of the dock's positions): `lib/strings/en.ts`, or
  `en/hub.ts` for the Control Hub's. A key is in one table only; a test sees to it.
- `colour` in code and comments, `color` in the texts a person reads.
- The words a row is found by go in a key `<name>.also`: plain words, in the way a person would say them ("dock smaller bigger larger icons").

## Symbols

`lib/ui/Glyph.svelte` holds the symbols used everywhere. What belongs to one area goes in its own file: `lib/ui/shapes/hub.ts` or `bar.ts`:

```ts
import { line, type Shapes } from './line';
export const hubShapes = { rings: `<circle ${line} cx="8" cy="8" r="5"/>` } as const satisfies Shapes;
```

It is in `GlyphName` at once. A name is drawn once (a test), on a 16 by 16 grid, in the text colour (`currentColor`).

## Writing and taking back

All through `lib/settings/change.svelte.ts`, which never rejects and returns whether the core made the change:

```ts
await set('dock.size', 40);                                   // one setting
await change([{ path: 'dock.size', value: 40 }, ...]);        // 1 to 64, all or none
await reset(['dock.size', 'dock.position']);                  // usual values; the core can undo it
await undo();                                                 // puts back what the last reset, style or loaded file changed
session.problem   // the sentence for the last refusal (empty while there is none); the frame shows it as an alert
session.info      // what get_info says now (undo, saveFailed, mode, taskbar, shortcuts); asked again on info://changed
```

A button that asks the core for something other than a change of a setting calls a function of `lib/settings/act.ts`, and a new command gets its
function there (never `bridge().invoke` in a page): `act(id)` runs an action of the core (`windows-settings`, `quit`, `open-logs`, `toggle-theme`),
`openPage('ms-settings:colors')` opens a page of the Windows Settings app, `addFolder()` asks for a folder for the dock.
The page App Grid lists the apps that were hidden from the grid with a button each; it does that through `lib/grid/hidden.ts` (`watchHidden`, `showAgain`),
which is the grid's own code, and its small picture is `art/GridPicture.svelte`, drawn from the grid's own sums (`lib/grid/picture.ts`).

The new value comes back from the core as state like any other, so a part reads `shell.s` and never keeps its own copy (`Arrange` keeps the list
as the person made it only until the core has answered).

## The welcome

The welcome is not a page: it has no tab, no places and no Reset, and it is not in `PAGES`. It is shown once, at the first start, by the core
(`open_settings(.., "welcome", ..)`, from `src-tauri/src/welcome.rs`), and again by the row Show the welcome on About and by `wowos.exe --welcome`.
The frame loads `Welcome.svelte` when the word `welcome` is asked for (by `?section=welcome` when the window is made for it, by `settings://section`
while it is open) and shows it in place of the tabs and the page. Skip, Done, Escape and Ctrl+W are the answer: a window made for the welcome closes,
one that was open comes back to its page, and a word for any page or row ends it and shows that. Its four steps are made of the parts of the pages
(`Segments`, `Cards`, `Toggle` and `InPlace` by the name of the row), so what they say and write is what the page says and writes; what is its own are
the frame of each step, the five lines of the third (`lib/settings/welcome.ts`) and the footer. Each step opens at its top with the keyboard on its
heading. Enter is Continue, and Done at the last step, while no button has the keyboard, and a step that has only just come takes no press of them
(`tooSoon`), so that a double click does not skip one. The row that hides the Windows taskbar is in the last step, a plain switch as on General. After a start with `--beside` it is `InPlace`: while the question of its trial is
on the screen, Escape is Put It Back and Enter does nothing, and a trial that nobody has answered ends when its question leaves the screen, by Back,
Done or Ctrl+W. In a browser: `?surface=settings&section=welcome`, and `&step=3` for the third step.

## What the frame does for every page

A page does nothing for these; they work for a page as soon as it has places.

- **Find a setting.** A field above the tabs (`parts/Find.svelte`); Ctrl+F goes there from anywhere in the window. What is typed is answered by
  `findPlaces` and the results (`parts/Found.svelte`) stand in the place of the page, best first, each with its page. The arrow keys and Enter
  work as in Search while the keyboard stays in the field; Escape empties the field and, once it is empty, closes the window (while the question
  of the taskbar's trial is on the screen it is Put It Back: `keyDoes` in `lib/settings/close.ts`). A result opens
  its row as a link from outside does. A row that is not there now (`when`) is never found.
- **A link to a row.** `settings:dock.size` (a run_action), `settings://section` while the window is open, `?section=` when it is made. The
  word is the id of a page (the page opens and nothing more) or the name of a row (`go.ts`: the page, and which row to light). The frame brings
  the row to the middle, lights it for two seconds and puts the keyboard on its first control (`reveal.ts`); with fewer animations the page
  does not glide and the mark comes and goes at once. The mark is the attribute `data-lit` on the element that has `data-at`: **a row that a new
  part draws without `Row` must carry `data-at` and style `[data-lit]`** (see `Row.svelte` and `art/CornerMap.svelte`).
- **Reset This Page and Undo** (`parts/Foot.svelte`). The names it sends are the settings of the table that have a place on the page, without
  those marked `reset: false` (`reset.ts`: `namesOn`); on Wallpaper also `wallpaper.seed` and on Dock `dock.showRunningDots`, which have no row. A page that has none (General, About)
  has no button. So **a setting is reset by the page its place is on**: write the place and Reset covers it. A name that is no setting
  (`windows.theme`, `dock.folders`) is never sent, which is why such a row must not be named like a setting. The button is off while all of them
  are as they come. Find knows the button as `<id>.reset` ("restore defaults" offers every page that has one); `places.ts` makes these places
  itself, so no page's file has one. The Undo line stands on every page while `get_info.undo` has something, and says which page was reset (a sentence per page in
  `strings/en/settings.ts`, `settings.wasReset.<id>`: a new page gets one there, a test sees to it), that a style was tried, or that a file was loaded.
  On the Appearance page the Undo of a style stands beside the cards instead.
- **Tabs** scroll in their own column under the field when the window is too low for them; below 620 px they wrap above the page and scroll
  there when they would take more than half of it.

## Tests

- `settings.test.ts`: promises read from the files (forced colours, rings, accent, assistive technology, reflow, find, links, foot). A missing file fails it.
- `parts/parts.test.ts`, `frame.test.ts` and `lib/settings/places.test.ts`: drawn with `render` from `svelte/server` (no screen, no `$effect`).
- `welcome.test.ts` and `lib/settings/welcome.test.ts`: each step of the welcome drawn, which keys it shows and which it leaves out, that every text of it
  is used and none is missing, what Escape, Skip and Done do, and how the frame shows and ends it.
- `lib/settings/go.test.ts`, `reveal.test.ts`, `reset.test.ts`: where a word leads, what is done on the page (with stand-ins for elements), what Reset sends
  and the Undo line says (against the stand-in core's own rules).
- `parts/writes.test.ts`: what a part writes when its control reports a change (the control and the writer are stand-ins). `parts/at.test.ts`: the
  arrow keys of a radio group. `lib/settings/close.test.ts`: what the keys of the window do. `lib/settings/find.test.ts`: the index finds rows (sentences and words as
  people type them, each for its row, and what must not come first).
- `pages/wallpaper.test.ts`, `pages/dock.test.ts`, `pages/hub.test.ts` and `lib/hub-picture.test.ts`: the Wallpaper, Dock and Control Hub pages in each
  state they have (the rows of the Wallpaper page that are for the folder or for what WowOS draws are there only while that is the source), and the
  shapes of the hub's drawings. `lib/settings/magnify.test.ts`, `mark.test.ts`, `mini-glass.test.ts`: the words of the two rows and the shared filters.
- `pages/general.test.ts`, `pages/search.test.ts`, `pages/styles.test.ts` and `appearance.test.ts`: the same for these pages. `lib/settings/change.test.ts`,
  `file.test.ts`, `styles.test.ts`, `mini-of.test.ts`, `accent.test.ts`: writing and its refusals, the settings file, what the styles set, what a card draws of
  them, and the accent.
- A new part gets a test in `parts.test.ts` and a block in `settings.test.ts`' `own` list if it draws something of its own.
- Movement, pointer and focus are seen in a browser, on the stage (`?surface=settings`).
