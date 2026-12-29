# The interface: the F10 menu, the F3 stats, the Z-ROX menu, the first-person menu (C3MENU3)

What the layer draws over the game: one style, drawn by one shader at the picture's own resolution. The words and
their meaning come from the parts that own them; how they look is `crates/larp-ui` alone.

## One style

- The user (2026-12-27): F10, F3, the Z-ROX menu and the first-person add-on's look like one interface that suits GTA VI.
- **Everything is made of `larp_ui::parts`**: the panel (dusk purple, a little see-through, a light edge), the
  heading with its accent bar, chips, bars, rings, key caps, switches, the letters by what they are for
  (`parts::letters`). A scene places parts. A look that is missing is added there, not in a scene.
- **Colours are `larp_ui::theme`'s**: pink to orange (the sunset) for what is chosen or main, blue for frames, purple
  for the processor, orange for the card, pink for memory, green good, yellow waits, red bad.
- **How to make another one in this style**: [design.md](design.md): colours, letters, words, measures, parts, keys, motion, an
  example, what to check.
- The look is our own drawing. No picture, font or file of the game is in it ([asset-policy.md](asset-policy.md)).

## Drawing

- `larp_ui::Draw` is a list of shapes (rounded boxes, soft shadows, rings, lines, graphs, letters, icons) for one
  picture size. A scene is a function from what is to be shown to such a list; it knows nothing of the card.
- **Sizes** are in units of a 1080-row picture (`theme::unit`): the same at 720, 1440 and 2160 rows, and by width where
  the picture is narrower than 16:9. A wide picture keeps the menu in its middle.
- **Letters** are the outlines of Windows' own fonts (Segoe UI, Bahnschrift, Cascadia Mono), covered exactly at the size
  they are drawn at and kept on one page of letters.
- `larp_gpu::overlay::ui` draws it: `show(layer, scene)` from any thread, `hide(layer)`, `picture()` for the size.
  A present costs one instanced draw a layer; a list is sent once, when it is new; with nothing shown a present reads
  one atomic. In HDR the interface's white is 250 nits.
- `larp_ui::soft` draws the same list on the processor by the same formulas. Tests hold the card to it, and with
  `LARP_UI_PICTURES=<folder>` every scene's test writes its picture there: look at those, not at the game, while
  working on a scene.

## The menu

`larp_ui::menu`: `View` (what stands on it) from `larp_hle::settings::menu`, `Scene::draw` (how, and where the mouse
finds what: `Hit`). The look is `menu/look.rs`, its sunset with palms `menu/emblem.rs`.
What it does: [controls.md](controls.md) "The F10 menu".

- **Layout**, from the top: the word mark and the tabs between their keys (LB/RB, L1/R1, Q/E); the page's name, after
  the page above it where there is one (a click goes back), and a line about it; the rows as cards in sections, 60 % of
  the width, beside the details of the picked one; the foot. The foot is one bar that never scrolls away: what applies
  or drops the changes at its left (its key, how many wait), what the keys do at its right.
- **Sizes.** The menu's unit is 1.2 of the scenes' (`look::scale`): a picture of 1080 rows is 900 units high, and the
  smallest letters are 12 pixels at 720 rows. The content is at most 1320 units wide and stays in the middle. A row is
  50 units, 63 with a second line, the page's main one 78. An add-on that is on and has a page has its button (its menu,
  or the page) beside its switch, and before it the keys that open its menu. Where it gets narrow, the tabs move together and then keep
  only the current one's name, a value's letters get smaller before it is cut, and the last hints go. A low picture
  has narrower edges.
- **What a mark means**: a yellow dot is a change that waits (on the row, its value, its tab, the count at the foot);
  the sunset is what is chosen or main; red destroys. A row that cannot be changed is dim and can still be picked, its
  arrows and track take no click.
- **The list** keeps the picked row in view with a row's room to either side. `scroll` (the wheel) and `scroll_to` (the
  bar) move it by hand until the cursor moves. A row picked by the mouse moves nothing: it would run from under it.
- **What moves**: the marker, the list, the tabs' line, switches and sliders, a page coming in from its side, the menu
  opening (a new `Scene`, or the first draw after `close`), a question, the opened values, a note. Each goes by
  `theme::ease`; one that sets out after a rest begins with that draw, whatever `dt` says. `Drawn::moving` is true only
  while something is on its way or a key is waited for: a menu that stands still is not drawn again.
- **Over it**: a question or the opened values darken the rest and take every click; what just happened is told in a
  note over the foot of the details.
- The emblem stands at the foot of the details and goes where their text needs the room.

## The stats

`larp_ui::stats`: `Figures` from `larp_gpu::overlay::stats`, `draw`.

- **F3 goes round four states**: off, minimal (the pictures shown a second; with frame generation the native rate and who
  makes how many beside it), standard (the frame, its latency, the processor, the card), full (and memory, loading, the
  runtime). `LARP_PERF_OVERLAY=0|1|minimal|standard|full` is the state at the start (1: standard). A benchmark shows them
  in full by itself (`stats::bench`) and gives back the state before it; F3 meanwhile counts for its length only.
- **Place**: the upper left corner, under the title's top HUD row and above its minimap (16 % to 73 % of the height,
  `overlay::corner_rows`), smaller where that is too low; beside the open Z-ROX menu (`beside_menu`), which is told what
  they cover (`corner_covers`); at the right edge while a menu is open that stands there itself: the title's pause
  menu, the first-person add-on's own.
- **Every figure is measured in the run; one that is not known is a dash or is left out:**

| Figure | From |
|---|---|
| Native rate, frame time, graph | the time from present to present of the title's frames: a ring of the last 16,384; the rate is of the last second |
| Shown rate | the swap chain's presents and those a generator says it added |
| Average, lows, shortest, longest, 99th percentile | the last minute's frames; a low is the mean of the slowest 1 % (0.1 %) as a rate, from 100 (1,000) frames on |
| Card's and processor's time a frame | the layer's own card clock (`card_clock_line`): the card's busy share of the frame; the frame less what the submitting thread stood waiting for the card |
| What bounds it | "display": the frame takes as long as the refresh or the title's own interval (within 3 %) and the card has time left; else "GPU" from 95 % busy on; else "CPU" (`stats::bound`) |
| Latency and its stages | NVIDIA's driver (`NvAPI_D3D_GetLatency`, `crate::reflex::latency`): the last 16 frames, each stage from the latest end before it, so they add up; not on another card, nor under XeLL |
| Processor | Windows: this process's and everybody's share, each logical processor's load, the cores, threads and L3 caches; a line where the title's threads are bound (`LARP_CORES`) |
| Card's load, clock, temperature, power, fan, driver | NVIDIA: `nvml.dll`, loaded by name; another: Windows' own counters (`D3DKMTQueryAdapterInfo`), what they do not tell is left out |
| Upscaler, chips | the layer's own state |
| RAM, VRAM | Windows; the bright part of a bar is the game's, the mark the budget |
| VRAM held by | the layer's account by pool (`crate::hostmem`), largest first; "Other" is what Windows counts and no pool names, so the parts add up to the use |
| Loading, runtime | the process's reads, the storage's requests, and the layer's own counts |

- **Cost.** A present stores its frame's time (two atomic stores) and draws the list there is. All else is one thread
  below normal priority, four times a second, its slow part (sensors, memory, the minute) once a second; off, it sleeps.
  Measured (2026-12-27, a Ryzen 7 5800X3D, optimised): a refresh of the full stats 0.12 ms of measuring and 0.18 ms of
  drawing, of the minimal ones 0.14 and 0.02; the slow part 0.25 ms more. In all 1.5 ms of one thread a second, and a list
  of 960 shapes (77 KB) sent four times a second.
  The log says `stats: <state>` at a change and each minute `stats: full, 240 refreshes, N us each on the stats' thread`,
  with its share of one processor. It sleeps to its time whatever wakes it (`rest`): refreshed at every frame (run
  c3menu1), the figures ran together in the pictures frame generation makes.
- `overlay::stats::tests::what_a_refresh_costs` (`--ignored --nocapture`) measures that and prints what this PC answers.

## The panels of text

The pipelines' progress, the benchmark's line, card and result are `larp_gpu::overlay::Panel`s: rows of text on a grid of
columns. `overlay::panels` gives them this look and puts all that show into one scene, made on the caller's thread when one
changes. Letters are not all of one width, so a text's place says how it stands: ending at the right edge, ending with its
column's other rows, following the text before it, or beginning at its column.

## The mod menu

The trainer in the title keeps the menu (its pages, search, keys, what a row does); the layer draws it with
`larp_ui::mods` (`View`, `draw`), left where it always was and right of the open stats, a page made for the middle in
the middle. The trainer's own movie is then never made.

- **The page between them** (`vinput::gameinput` `menu_share`, since version 7): 16 KiB right after the shared page's 4 KiB.
  Offsets are the same in `crates/larp-hle/src/modview.rs` (`Block`) and the trainer's `host_view.rs`; a test on each
  side holds the same sample. The trainer writes the view as text with a number that is odd while it writes; the layer
  writes that it draws, the scripts it has letters for, how many rows the picture has room for (12 at 16:9, 20 at the
  most), the number of the last view it dealt with, and where the panel, the banner, the bar and the rows stand.
- **Who draws**: the layer, when the page is version 7 or later, the memory is there, the layer says it draws, and it has the
  language's letters. Else the movie, as ever: with an older layer or trainer, for Hindi (its letters join, which
  scenes cannot do yet), and until the menu closes when the layer leaves a view unanswered for 1.5 s.
- **The thread** ("mod menu") sleeps until the input's poll sees another number, picture size, stats edge, device or a
  menu of ours over it. A closed menu costs that comparison. A trainer whose heartbeat stands still for a second
  (gone, or the title is paused) has its menu taken away.
- **The mouse**: the trainer maps its window's point to the picture and hits the rectangles the layer wrote.
- **The log**: `modmenu: drawn by the layer, N views, X ms each (the longest Y)` once a minute while it is used, from
  the trainer's write to the scene handed to the painter. The trainer's `zrox.log`: `menu: drawn by the host`, or why the
  movie does.
- **Letters**: a test (`Addons/zrox/tests/letters.rs`) finds every letter of every language but Hindi's in Windows'
  fonts. Japanese and Traditional Chinese wear the forms of the first font that has them (YaHei, Chinese forms).

## The first-person menu

The add-on's own menu (F9; what it does: [fpv.md](fpv.md)) stands at the left and leaves the game in view: what it changes
shows there at once.

- **The look** is `larp_ui::menu::side`: the F10 menu's own tabs, rows, scroll bar and hints (`menu/look.rs`), closer
  together, under a banner of the mod menu's kind (`parts::banner`). It is as high as its rows, or as the picture, and then
  they scroll. Its unit is 1.08 of the scenes'. New with it and there for every menu: a colour on a row (`Row::swatch`), a
  row set in under the one it belongs to (`under`), a pad's combination with arrows (`steps`).
- **Colours**: the palette under the rows is for the picked zone; Enter or a click on the zone opens its red, green and blue.
- **What stands on it** is `Addons/first-person/src/overlay_menu/rows.rs`, from the settings and the game, in the order
  `overlay_menu.rs` `adjust_selected` counts the rows; a test holds the two together (`every_control_does_what_it_shows`).
- **When it is drawn** (`overlay_menu/screen.rs`): where the gauges are asked for, before a present, what stands on it is
  compared with what was drawn last. Only something new, or something still on its way, makes a new scene; there is no thread.
  Its layer is `Layer::FirstPerson`, under the F10 menu. The gauges' canvas has nothing of it.
- **The mouse**: a row is picked when the pointer moves onto it, not where it rests, and keys or the pad put the pointer's
  light out until it moves. The wheel is the menu's while it is open (`input::window_message`).
- **Aiming a mirror**: the menu goes, and a panel at the picture's foot (`side::aim`) says which mirror, how far, and the keys.
- **The log**, when it closes: `fpv: overlay: the menu was drawn N times in M pictures, X ms each (the longest Y)`.

## The pause menu's two entries

Under Settings in the title's own pause menu stand "LARP settings (F10)", which opens our menu over it, and the title's own
"Exit", which ends the game after the title's own question (`larp_hle::pausemenu`; `LARP_PAUSE_MENU=0`: none).

- **The pause menu is data** in `ui_content.rpf`, in the title's binary form of XML ("RBF0"): `pause_menu/main_flow` says
  what follows each choice, `pause_menu/screens/root/pause_menu_main` what the list holds. The stores that stream such
  files hand each to the parser as one block of memory, with no name (`FUN_142221460` calls `FUN_1409df920(parser, out,
  data, bytes, name, extra)`); the parser copies what it keeps. There the two are known by what stands at their
  beginning, and the parser gets our copy. Nothing is written to a file.
- **`pausemenu/rbf.rs`** reads a file into a tree and writes it back, by the title's own reader (`FUN_14128be20`,
  `FUN_1451d2070`, `FUN_1453eb1d0`). A file that would not come back the same bytes is not edited.
- **`pausemenu/edit.rs`**: copies of parts that are there, with a few words changed. The rows are the Settings row; how
  many there are, the walk through them and the way they come in count what is in the list. The question is the flow's
  own for leaving a mission, with the texts of Game > Exit. Each step names what it expects, once; else the title's file goes on
  as it is, and one WARN says what was different. Without the flow's part the list gets no "Exit".
- **What an entry does.** It sends an event with a channel (`LARP_PAUSE`) and a name (`LARP_SETTINGS`, `LARP_EXIT`) of
  ours, as the title's own do for its scripts. `FUN_141b96760(router, channel, event)` takes them all, from a list's row
  (`FUN_1422f8eb0`) and from the flow (`FUN_1427dd320`); ours end there.
- **Out again**: what is picked in our menu over the pause menu and needs the game to go on ("Back to the game", a
  benchmark, the mod menu, the first-person menu) has the pause button pressed until the pause menu is gone
  (`settings/menu/pause.rs`; `settings menu: the game's pause menu closed after N presses`).
- A label is either the name of a text (`Text`) or the words themselves (`RawText`); the title's files have both.
- **The lines**: `pausemenu: main_flow patched (N bytes to M)`, the same for `pause_menu_main`, `pausemenu: entry
  Settings picked`. A WARN when the menu has been open for 15 s and one of the files never came: until the menu is wanted
  the title need not have read them.
