# Design guide: how everything we draw looks and behaves (C3MENU3)

For any menu, panel or read-out over the game, ours or an add-on's, so that all of them are one interface. How it is
drawn, and what each of ours does: [ui.md](ui.md). The code is `crates/larp-ui`; this guide says how to use it.

## The idea

- **Evening over Vice City**: dark violet glass over the running game, and one warm light, pink to orange, on the one thing
  that matters now. Everything else is quiet: soft white letters, faint cards.
- **Seen from a sofa and from a desk**: large enough at three metres, never a wall of text.
- **One look, one place.** A scene *places* parts; it does not invent them. What is missing is added to
  `larp_ui::parts`, so the next menu has it too.
- Ours alone: no picture, font, logo or file of the game's ([asset-policy.md](asset-policy.md)).

## Colours (`larp_ui::theme`)

| Colour | For | Never for |
|---|---|---|
| `NIGHT`, `DUSK` | the ground of a panel, across it | text |
| `CARD`, `WHITE.alpha(0.045)` | a row, a group of figures (`parts::card`) | |
| `TEXT`, `SOFT`, `FAINT` | names; what explains them; what matters least | a state |
| `sunset()`: `PINK` to `ORANGE` | what is picked, switched on, or the main thing to press | decoration, more than one main thing |
| `GREEN` | works, runs, connected, done | a switch that is on (that is the sunset) |
| `YELLOW` | waits: a change not applied, a restart to come | |
| `RED` | failed, or destroys something | a mere warning |
| `BLUE`, `PURPLE`, `ORANGE`, `PINK` | in figures: frames, processor, card, memory | |

- A colour never says something alone: a word, a sign or a place says it too.
- Headings take their accent in turn (`PINK`, `ORANGE`, `PURPLE`, `BLUE`, `TEAL`); a sign has the same colour everywhere.
- A tint is the colour with less alpha (`alpha(0.2)` for a chip's ground, `0.45` for its edge), not a new colour.

## Letters (`parts::letters`)

| Style | Face, size at 1080 rows | For |
|---|---|---|
| `title` | Bahnschrift Bold, 34 | the page's name: one a page |
| `section` | Bahnschrift condensed, 15, capitals, spaced | a heading (`parts::heading`) |
| `label` | Segoe UI Semibold, 17 | a row's name, a button's word |
| `body` | Segoe UI, 15 | sentences |
| `small` | Segoe UI, 12.5 | a row's second line, a remark |
| `figure(px)` | Bahnschrift semi-condensed | numbers: their digits are all of one width, so they stand still |

- Nothing smaller than 12 pixels in a picture of 720 rows and up: the F10 menu's scale does not go under 0.96 (`menu/look.rs`
  `scale`). Not kept at 720 rows by the first-person menu (its scale goes down to 0.84, `menu/side.rs`), the Z-ROX menu and
  the stats (`theme::unit`, 0.67 there). At most three sizes beside one another.
- `Draw::label` cuts a text to its room with "…"; `Draw::paragraph` wraps. Give both the room there is: no text may run out
  of its box or under another at any size.
- The faces come from Windows and hold Latin, Cyrillic, Greek, Chinese, Japanese and Korean, not Hindi's joined letters.

## Words

- Short, plain, in the player's terms: what it does, not how. "Takes effect at the next start", not "requires re-init".
- A row's name is a thing ("Volume"), a button's word an action ("Open menu"). No full stop after either.
- A state says what is so ("Signed in"), a fault what to do ("Not started: the flight's path is missing").
- A figure that is not known is a dash or is left out. Never a guess, never a zero in its place.
- **When it counts is always told**: at once, after Apply, at the next start (a yellow chip `restart`), or in one's own words
  in the row's second line.

## Measures

All in units of a picture of 1080 rows; multiply by `u`, and round what has an edge (`Rect::snapped`).

| What | Units |
|---|---|
| Corners: a panel; a card, a row; a button; a chip | 14; 9; 10; 6 |
| A row; with a second line; the page's main row | 50; 63; 78 |
| Between rows; above a heading; the heading | 6; 14; 31 |
| Inside a panel; inside a row | 16 to 34; 14 to 17 |
| A switch; a key's cap; a button beside a switch | 44 x 24; 24 high; 28 high |

- `theme::unit(size)` is the scene's unit: by the height, by the width where the picture is narrower than 16:9. A menu that
  is alone on the picture takes 1.2 of it (`menu/look.rs` `scale`).
- **Every size**: 1280x720 to 3840x2160, 16:10, 21:9, 32:9, 4:3. The content stays in the middle and at most 1,320 units
  wide; a panel at an edge keeps a little away from it (the stats 1/80 of the height). Where it gets narrow, first the
  tabs' names go, then a value's letters get smaller, then the last words beside keys go; names and controls stay.
- What stands over the running game leaves the title's own places free: the minimap at the lower left, the top line of its
  HUD, the subtitles. Two of ours at one edge ask each other (`larp_gpu::overlay` `set_mod_menu`, `corner_covers`).

## The parts

| Part | Use it for |
|---|---|
| `panel` | the ground everything stands on; one a menu |
| `raised` | what lies over a menu: a question, an opened list, a note. The rest is darkened behind it |
| `card`, `card_picked` | a row; the one row the cursor is on, exactly one |
| `heading` | a group's name, over rows that belong together |
| `sign` | an icon before a row's name: for things (an add-on), not for each setting |
| `chip` | one or two words of state at a row's right |
| `switch`, `slider`, `bar`, `parts`, `ring` | on or off; a range; a share; what a whole is made of; one share, large |
| `button` with `Push` | `Plain`; `Main`, at most one in view; `Danger`, only where something is lost |
| `cap` | a key or a pad's button as it looks on what the player holds |

Controls stand at a row's right end, on one line down the page: a switch, a button's word for what does something, two
arrows for a value, and for a value of many a list that opens.

## A page

From the top: where one is (name, and the page above it), one line about it, the rows under their headings, and at the foot
what the keys do. With room, the picked row's explanation stands beside the list: what it is for, facts, a
warning. The first row is what one mostly came for.

- **One list down, values across.** No grid in which "right" moves in one place and changes a value in another.
- **What applies or drops changes never scrolls away** and has a key of its own from every row.
- A page longer than the picture scrolls, keeps a row's room beyond the cursor and shows a bar.
- A row that cannot be used is dim, can still be picked, and says why.
- A thing of the player's (an add-on) shows its main button in the list, so its page is not a detour, and beside it the
  caps of what does the same from the game (`Row::keys`): every row the same way, never as words in its second line.

## Keys, pad and mouse

Everything can be done with each of the three, and the menu shows the keys of the one used last.

| | Keyboard | Pad | Mouse |
|---|---|---|---|
| Move, change | arrows | D-pad, left stick | point; wheel scrolls |
| Do it, open | Enter, Space | A | click |
| Back, close | Esc | B | the page's name above; right button |
| Tabs | Q, E | LB, RB | click |
| The row's button | M | Menu | click |

- The pointer picks what it is over and moves nothing by it. A click does what it hits, and the smallest thing hit counts.
- A held arrow repeats: after 0.35 s, then 11 times a second. What was held when the menu opened does nothing until it is let go.
- While a menu is open the game gets no input, and nothing that closed it either.
- One menu at a time: opening another closes this one. Back always leads out, and asks before it drops a change.

## Motion

- `theme::ease(from, to, dt, speed)`, by time and never by frames: 24 for the marker, 18 for switches, 15 for a list, 13 for
  a page, 11 for the opening. All of it is over within half a second.
- Something moves because the player did something. Nothing pulses, blinks or slides by itself; the one exception is what
  waits for a key.
- Still means still: a scene that stands is not made or sent again. Tell it by `Drawn::moving`.

## What it may cost

- Closed: one atomic read a present. Open: one instanced draw a layer; a list is made only when what it shows
  changed, on a thread of its own at normal priority or below, never on the title's or the present's.
- Figures are refreshed four times a second at most: what changes faster cannot be read.
- The first opening is as quick as the rest: letters and pipelines are made before (`c3menu2` stood 140 ms at one that drew
  on the processor).

## One, from nothing

A `View` (what stands on it: plain data, comparable), a function that draws it, and where the mouse finds what:

```rust
use larp_ui::draw::Align;
use larp_ui::menu::{Cap, Device};
use larp_ui::parts::{self, letters};
use larp_ui::{Draw, Rect, theme};

#[derive(Clone, PartialEq)]
struct View {
    title: String,
    rows: Vec<(String, bool)>,
    at: usize,
}

/// The scene, and each row's place in the picture.
fn draw(view: &View, size: [u32; 2]) -> (Draw, Vec<Rect>) {
    // (12.5, the smallest letters, never get under 12 pixels.)
    let u = theme::unit(size).max(0.96);
    let mut d = Draw::new(size);
    let [wide, high] = [420.0, 118.0 + 56.0 * view.rows.len() as f32];
    let x = size[0] as f32 - (wide + 40.0) * u;
    let panel = Rect::at(x, 60.0 * u, wide * u, high * u).snapped();
    parts::panel(&mut d, panel, u);
    let inner = panel.inset(20.0 * u, 16.0 * u);
    let head = Rect::at(inner.x0, inner.y0, inner.w(), 40.0 * u);
    d.label(head, Align::Left, &view.title, &letters::title(u));

    let mut rows = Vec::new();
    for (i, (name, on)) in view.rows.iter().enumerate() {
        let r = Rect::at(inner.x0, head.y1 + (10.0 + 56.0 * i as f32) * u, inner.w(), 50.0 * u).snapped();
        if i == view.at { parts::card_picked(&mut d, r, u) } else { parts::card(&mut d, r, u) }
        let knob = parts::switch(&mut d, r.x1 - 14.0 * u, r.center()[1], f32::from(u8::from(*on)), u);
        let room = Rect::new(r.x0 + 16.0 * u, r.y0, knob.x0 - 12.0 * u, r.y1);
        d.label(room, Align::Left, name, &letters::label(u));
        rows.push(r);
    }

    let mid = inner.y1 - 10.0 * u;
    let end = parts::cap(&mut d, inner.x0, mid, &Cap::Key("Enter".into()), Device::Keyboard, u);
    let word = Rect::new(end + 8.0 * u, mid - 12.0 * u, inner.x1, mid + 12.0 * u);
    d.label(word, Align::Left, "Switch", &letters::body(u));
    (d, rows)
}

let view = View { title: "Radio".into(), rows: vec![("Quieter while people talk".into(), true), ("Show the song".into(), false)], at: 0 };
for size in [[1280, 720], [1920, 1080], [3440, 1440], [3840, 2160]] {
    let (scene, rows) = draw(&view, size);
    assert!(rows.iter().all(|r| r.cut(scene.whole()) == *r));
    larp_ui::soft::keep(&format!("guide-{}", size[1]), &scene);
}
```

(The example is compiled and run with `larp-ui`'s tests.)

To the screen: `larp_gpu::overlay::ui::show(layer, Arc::new(scene))` in a `Layer` of its own, `hide(layer)` when it closes,
`picture()` for the size. An add-on's list of settings needs none of this: `Addon::rows` puts it on its page in F10, in this
look ([addons.md](addons.md)).

## Before it is done

1. **Pictures**: a test draws every state at 1280x720, 1920x1080, 2560x1440, 3440x1440 and 3840x2160 and one narrow size with
   `soft::keep`; `LARP_UI_PICTURES=<folder>` writes them. Look at each: with the longest words, an empty list, a full one, a
   fault.
2. **A test for overlaps** as `menu/tests.rs` has it: no text leaves the picture, its box or runs over another, no letter
   under 12 pixels, everything that can be clicked is there.
3. **Input**: opened, used and closed with the keyboard only, the pad only and the mouse only.
4. **In the game**: over a bright and a dark scene, with frame generation, once in HDR, beside the F3 stats; the log's
   cost line and no new stall.
