# Assets and dependencies

Where everything in this repository that is not program logic comes from. If you add a drawing,
sound, font, picture or copied code, add a line here in the same change. Nothing may be added
whose licence does not allow it to be redistributed with the project.

## Artwork made for this project

All of it is original. It is to carry the project's own licence, which has not been chosen yet (the MIT in the package files is
a placeholder).

| What | Where | Notes |
|---|---|---|
| App icon: an arched window on a blue tile | `src-tauri/icons/icon.ico`, `icon.png` | Drawn by the script `tools/make-icon.py`; run it to regenerate. |
| The same mark as a page icon | `ui/public/favicon.svg` | Hand-written SVG. |
| Interface symbols (search, gear, battery, network, volume and the rest) | `ui/src/lib/ui/Glyph.svelte`, `ui/src/lib/ui/StatusGlyphs.svelte`, `ui/src/lib/ui/shapes/` | Hand-written SVG paths on a 16 by 16 grid. Not taken from any icon set. Bluetooth has the drawing of a cordless mouse: its own sign is a trademark that takes a licence. The symbols that belong to one area stand in a file of that area: `shapes/hub.ts` has those of the looks and quick switches of the Control Hub (lock, desktop, warm light, a bell crossed out, hotspot, an arrow out of a corner, processor, memory, music note, battery), and `shapes/line.ts` gives the symbols of these files the same line. |
| The six marks for the left end of the menu bar: the arched window (`logo` in `Glyph.svelte`), Bay (a sailing boat), Lantern, Tide (three waves), Compass and Knot (a trefoil); and a keyboard symbol that only the list of symbols in Settings draws | `ui/src/lib/ui/shapes/bar.ts`, `Glyph.svelte` | Hand-written SVG paths on the same grid, drawn to be read at 16 pixels. Each is a sign of the sea or of a house by the sea; none is a letter, a fruit or any maker's sign. The points of the Knot were worked out from the curve of a trefoil. They were drawn after the check of 25 December below and were not part of it. |
| The small marks that a part of the interface draws for itself: the cross that closes, the line that minimises, the tick of a chosen card, the dots of a grip, the ring of a dial, the slash for none | in the components that show them, below `ui/src/surfaces/` and `ui/src/lib/ui/` | Hand-written SVG paths of a line or two. |
| The App Grid's tile in the dock, the plain tile shown when an app has no icon, and the plain folder shown for a kept folder that Windows gives no picture of | `src-tauri/src/icons.rs` | Hand-written SVG. |
| The small pictures in the Settings window: the cards for the glass, the styles and the looks of the menu bar, the dock and the Control Hub, and the pictures of Search, the App Grid, the Control Hub, the corners of the screen and the wallpaper | `ui/src/surfaces/settings/art/` | Drawn in code, as SVG and CSS gradients: no picture file. They show made-up windows, apps and desktops, and the small pictures of the wallpaper designs are made by the painter when the page asks for them. Only the picture of the dock shows the person's own app icons, read through Windows as everywhere else. |
| The tile that an app's icon lies on when all icons have one shape: a rounded square, pale or dark, with a thin rim | `crates/wowos-shell/src/tiles.rs` | Drawn in code, by arithmetic alone: no picture file. Drawn after the check of 25 December below and not part of it. |
| The date tile of the dock (a slate head with the weekday, a pale leaf with the day of the month), the shelf under the icons and the marks under open apps | `ui/src/surfaces/dock/Today.svelte`, `Shelf.svelte`, `Mark.svelte` | Drawn in code: the tile as an SVG with gradients and the date as text, the other two with CSS. The tile was drawn after the check of 25 December below and was not part of it. |
| Stand-in app icons for the browser preview | `ui/src/lib/mock/icons.ts` | Simple drawings generated in code. Used only by the preview. |
| Stand-in files for Quick Preview, and for the pane beside Search's list, in the browser preview | `ui/src/lib/mock/quick.ts` | Drawn or written in code: a harbour at dusk, a sheet of text, a badge with a tick, a fern, a ball that rolls to and fro, three seconds of silence and a one-page PDF. Used only by the preview. |
| WowOS's own wallpapers: Haze, Ridges, Silk, Cut Paper, Ribbons, Clear Night, Shallows and Sands, each in several sets of colours, light and dark | `crates/wowos-paint` | Drawn by the program when they are wanted, from formulas and colours written in this repository, by arithmetic alone. No picture file is stored or shipped for them. The painter has no dependencies: it uses no crate and no library of anyone else's. Colours are mixed in OKLab, a colour space whose numbers are in the public domain, and the "Turn the colors" setting turns them round it by arithmetic too. |
| Small pictures of the designs for the browser preview | `walls/card-<design>-<set>-<light or dark>-<n>.jpg`, in a folder that a server has beside the pages and that is not in this repository; read by `ui/src/lib/bridge/mock-paint.ts` | Made by the painter itself, two seeds of each design, and cut down to JPEG files of a few kilobytes. Nothing in the built pages imports them. Where the folder is missing the preview shows a gradient of the colours. |
| The edge of the glass of the liquid kind: how it bends the wallpaper, the light along its rim | `ui/src/lib/glass/optics.ts`, `lens.ts`, `rim.ts`, `liquid.css` | Written for this project: the law of refraction on a rounded edge, drawn by the page as an SVG filter. |
| Stand-in desktop picture for the browser preview | `ui/src/surfaces/stage/wallpaper.ts` | Gradients drawn in code. No photograph is shipped. |
| Made pictures to put behind the glass on the browser preview (white, black, checks, busy, bright, dark, lines) | `ui/src/lib/mock/glass-walls.ts` | Drawn in code, for tests of the worst cases. Used only by the preview. |
| Stand-in pictures of windows for the browser preview | `ui/src/surfaces/stage/Stage.svelte` | A few plain rectangles drawn with CSS. |

## What the running program shows that is not ours

None of this is stored in the repository or shipped with the program. It is read from the
person's own computer while the program runs.

| What | Source |
|---|---|
| App icons in the dock, App Grid and Search | The apps installed on the computer, through Windows. The tile under them, when they have one shape, is ours (see above). |
| The pictures behind the glass | The person's own wallpaper, read from Windows, made into a small very blurred copy (for the frosted kind and for the App Grid) and a larger, hardly blurred one (for the liquid kind), and tinted. |
| App names, window titles, status values | Windows. |
| The live pictures of windows next to the dock | The person's open windows, drawn by Windows. |
| The pictures of a folder chosen for the wallpaper | The person's own folder. Windows shows them as a slideshow. WowOS starts it, and does not copy, store or change any picture. |
| The preview beside Search's list: the kind and size of a file, the first lines of a text, a picture of a file | The person's own files, read when a row is selected. Nothing is read from a server or from a file that is kept online only. |

## Fonts

No font is bundled. The interface asks for Segoe UI Variable, which is part of Windows 11, and
falls back to the system's default interface font.

## Sounds, wallpapers, photographs

No sound and no photograph is shipped. Wallpapers that WowOS offers are not stored as pictures: the program draws them
itself from its own formulas and colours (`crates/wowos-paint`, see above). Whatever wallpaper the person has chosen in
Windows is theirs, and is read from their computer, and so are the pictures of a folder they choose for a slideshow.

## Code from elsewhere

No source code has been copied into this repository from another project. Other desktop shells
were studied for how Windows behaves, not for their code.

The project depends on published libraries, which stay under their own licences and are fetched
at build time, not stored here:

- Rust crates listed in `Cargo.lock`. The direct ones are `windows`, `windows-core`,
  `windows-collections` and `windows-future` (MIT or Apache-2.0; the last two carry the lists and
  the asynchronous answers of Windows' newer calls), `tauri` and `tauri-build` (MIT or Apache-2.0),
  `tauri-winres` (MIT; it runs at build time and writes a name and a version into
  `wowos-guard.exe`), `webview2-com` (MIT), `serde` and `serde_json` (MIT or Apache-2.0), `log`
  (MIT or Apache-2.0) and `percent-encoding` (MIT or Apache-2.0).
- npm packages listed in `package-lock.json`. The direct ones are `svelte`, `vite`, `vitest`,
  `typescript`, `svelte-check`, `@sveltejs/vite-plugin-svelte`, `@sveltejs/ts-content-mapper`,
  `@tauri-apps/api`, `@tauri-apps/cli` and `@types/node`. Of these only `svelte` and
  `@tauri-apps/api` end up inside the built interface, and with them a few helper lines that
  Vite writes into every bundle (its modulepreload polyfill), which is why `vite` is in the
  licence list as well.
- The WebView2 runtime, which is part of Windows 11 and is not redistributed.

Our own painter, `crates/wowos-paint`, depends on no crate at all, and the tool that draws sheets of its pictures
(`examples/sheet.rs`) uses nothing but the painter and the standard library.

Some code is inside the program without being a crate or a package of ours to choose:

- **Microsoft's WebView2 loader**, from the WebView2 SDK, which the `webview2-com-sys` crate
  carries. A build with Microsoft's tools links it into `wowos.exe`; a build with llvm-mingw (the
  gnullvm toolchain, the route the project has been built with so far) ships it beside the program
  as `WebView2Loader.dll`. Microsoft's licence notice for it, in the wording of the three-clause BSD
  licence, is listed either way.
- **The Rust standard library**, which every Rust program contains, with the crates it is built
  from. Its notices are the Rust project's own `COPYRIGHT-library.html`, which the licence tool
  reads from the toolchain that runs it and converts to text, together with the Unicode licence
  text the toolchain keeps beside it. The licence the page names for each of its crates is checked
  like any other component's. The page covers every platform Rust supports, so it names a few
  crates that are not linked on Windows (one of them under MPL-2.0); they are listed all the same.
- **The mingw-w64 runtime** (start-up code, math and string helpers), in builds made with the
  gnullvm toolchain (llvm-mingw), which links it into the program statically. The runtime's own
  notice file says some of its parts need their notices to travel with the binary, so the whole
  file is carried. LLVM's libunwind and compiler-rt, which such a build also links in, are
  Apache-2.0 with the LLVM exception, which waives the notice conditions for object code: nothing
  is owed for them. The legacy University of Illinois/NCSA text that llvm-mingw keeps for runtime
  files that were not relicensed is carried next to the mingw text to be safe. `winpthreads` and
  `libc++` are not linked in; that was read from the programs a gnullvm build makes. **The plain
  gnu target (`x86_64-pc-windows-gnu`) is not covered:** its toolchain brings GCC's runtime
  (`libgcc`, `winpthreads` and the like) instead, which nobody has looked at, so the licence tool
  refuses that target. A build with Microsoft's tools has Microsoft's own C runtime in its place
  instead; its terms are Microsoft's redistribution terms, not a notice file, and have not been
  looked at here because no program has been built that way yet.

What the list says about the loader, the C runtime and the standard library depends on the
toolchain that built the program. The licence tool therefore compares the compiler it runs with the
`target\release\wowos.exe` on disk (does it load `WebView2Loader.dll`, which compiler release built
it) and stops when they disagree, which is what happens when `npm run installer` is run in a
terminal that was not set up like the one the build was made in. Run it where the build was made
(`. .\tools\dev-env.ps1` first if you build without Microsoft's tools). With `--check`, which is
what the continuous integration workflow runs and which writes nothing, a mismatch is only
reported as a note.

The full list of licences for everything that ends up in the program, and for what the installer
adds (below), is generated by `tools/licences.mjs` and shipped beside the program as
`THIRD-PARTY-LICENSES.txt`. `npm run licences` writes it; continuous integration runs it with
`--check`, which stops on a licence that is missing, unrecognised or copyleft, on weak-terms
licences (MPL and the like) that nobody has accepted in the tool, and on a licence file hidden
below the top of a package that nobody has looked at. Licence texts that no package ships, or that
are not in a package at all, are kept in `src-tauri/installer/notices/`:

| File | What it is |
|---|---|
| `WebView2Loader.txt` | Microsoft's licence for the WebView2 loader, the `LICENSE.txt` of the `Microsoft.Web.WebView2` 1.0.3800.47 package. |
| `webview2-rs.txt` | The `LICENSE` of github.com/wravery/webview2-rs (MIT), for the `webview2-com` and `webview2-com-sys` crates, whose packages carry no text. |
| `mingw-w64-runtime.txt` | `COPYING.MinGW-w64-runtime.txt` of llvm-mingw 20261215, unchanged. The tool pins its SHA-256 and compares it with the toolchain's copy when `.toolchain\` is there, so a new llvm-mingw has to be read before it is used. |
| `llvm-legacy-uiuc.txt` | The "Legacy LLVM License" block (University of Illinois/NCSA) of llvm-mingw's `LICENSE.TXT`, pinned the same way. |
| `nsis_tauri_utils-MIT.txt` | The `LICENSE_MIT` of the NSIS plug-in below. |

## What the installer itself carries

`npm run installer` packs the program with the Tauri CLI's bundler, which downloads a fixed NSIS
toolset into its cache (`%LOCALAPPDATA%\tauri`) the first time it runs. The setup file therefore
holds code that is neither ours nor in the program:

| What | Licence | Notes |
|---|---|---|
| NSIS 3.13, the installer stub | zlib/libpng | A binary needs no notice. |
| NSIS's LZMA compression module (the setup file is compressed with LZMA: `compression` in `src-tauri/tauri.bundle.conf.json`) | CPL-1.0 | See below. |
| `nsis_tauri_utils` 0.6.1, the Tauri bundler's NSIS plug-in | MIT or Apache-2.0 | `makensis`'s log shows its DLL being written into the installer and again into the uninstaller. Its MIT text is in the licence list. |

The CPL-1.0 is not a notice that the licence list can carry. As it reads (section 3), whoever
hands out the module in object code may do so under their own licence agreement, provided that
agreement disclaims all warranties and excludes all liability on behalf of every contributor,
says that any provision that differs from the CPL is the distributor's alone, and says that the
source code is available from the distributor and how to get it (the source is part of NSIS:
<https://nsis.sourceforge.io>). WowOS's own licence has not been chosen yet. **When it is, check
that the terms the setup file is handed out under say this**, or set `compression` to `zlib`,
which makes the installer use NSIS's zlib module instead (zlib/libpng, no such conditions) at the
price of a larger setup file. The plug-in stays either way. Nothing here has been checked by
unpacking a setup file: the statements come from NSIS's `COPYING` in the Tauri cache and from
`makensis`'s log of a build.
The licence tool records the Tauri CLI version this was written for and stops when another one is
installed, so that a newer bundler, which may embed other plug-ins, gets looked at.

## Tools that are downloaded, not shipped

`tools/get-toolchain.ps1` downloads llvm-mingw (ISC licence, with LLVM and mingw-w64 components
under their own licences) into `.toolchain\`, which is ignored by git. The compiler, the linker and
the rest of it are build tools and are not distributed with the program. But the linker puts parts
of its runtime libraries into every program built with it, so for those builds the licence list
carries the notices that go with them: see "Code from elsewhere".

## Names

The program is called WowOS since 26 December 2026, when its owner chose the name; before that it went by the working
name Oriel. Neither name has been checked against existing trademarks. Feature names
are plain words on purpose. Several familiar names for desktop features are trademarks of Apple
and are not used: see the table in [ARCHITECTURE.md](ARCHITECTURE.md#names).

## A check of names, texts and looks, 25 December 2026

On 25 December 2026 the names, texts, symbols, looks and wallpapers of WowOS were held against those of Glassline, a
program of the same kind, and against Apple's desktop. It was a review, made by reading the texts and looking at the
drawings, and not a lawyer's. It is not legal advice. What was changed because of it:

- The one-line description of the program (in the README, in `package.json` and on the About page) was written again in our
  own words, without the word "Mac".
- The two kinds of glass are called *liquid* and *frosted*. The two words that make the name of Apple's material do not stand
  side by side in the README, in the changelog or in any text of the program. A test holds that for the texts of the program
  (`ui/src/lib/strings/tables.test.ts`).
- Two drawings were found too close to Apple's and were drawn again. The symbol of the Control Hub (`hub` in
  `ui/src/lib/ui/Glyph.svelte`) was two stacked switches and is now three upright faders. The icon of the App Grid
  (`GRID_SVG` in `src-tauri/src/icons.rs`) was a grey tile with coloured squares and is now a blue tile with white squares
  around the arched window of our own mark.

What the review could not do:

- Glassline's own text from its website is not in this project, only our own notes in our own words. No sentence of
  WowOS could be compared with theirs, only names, labels and the order of ideas.
- Apple's side was judged from memory, not laid side by side with the real thing.
- Whether a name is somebody's trademark was not looked up: Control Hub, Control Center, the name of Apple's glass material
  and the name the program had on that day, Oriel. There was no way to ask. The name it has now, WowOS, was chosen a day
  later and has not been looked up either.
- No program was run for it.
- Texts that were being edited at the time were not judged.
