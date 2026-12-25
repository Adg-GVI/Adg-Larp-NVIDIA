# Spotify in the game (C3SPOTIFY)

`crates/larp-spotify`: the user's own Spotify on a station of the car radio and in an app on the phone. The idea and what to
look for in the title come from drkm9743's kyty-spotify-fm (<https://github.com/drkm9743/kyty-spotify-fm>), which does this for
the console's other version in another emulator. That repository names no licence, so none of its code is here: ours is written
from its description, the title's code and Spotify's documents.

## What it does

- **The radio.** The station WKTT plays Spotify: tuned in, the music plays; left, it pauses, if the station began it. Its name
  on the wheel is "Spotify", its picture the song's cover, and the song's artist and title stand where the game's do. How loud
  it is follows the game: the music slider, talk over the radio, the fade on the way out of the car.
- **The phone.** A Spotify icon at the end of the home screen opens an app of four tabs, as Spotify's own: the song (cover, title,
  artist, place, previous, play or pause, next, shuffle, repeat, volume), search, the library, and the queue.
- Until Spotify can play (no session, no network), the station is the game's.

The music is made by **Soloist**, Spotify's own headless player (`soloist.exe`), a process beside the game: larp starts it, asks
it over a WebSocket on 127.0.0.1, and ends it with the game. The game appears in the user's Spotify app as the device "GTA VI".

## Setting it up

It needs Spotify Premium and a "Spotify Soloist API Key" of the user's own, made on <https://developer.spotify.com/dashboard>.

- **The first start** of `larp.exe` (and of the user's `GTA6_Larp.bat`) asks once (`apps/larp` `spotify.rs`): a key file that is
  there is used without a question; else Enter to paste a key (not shown), W to open the page where one is made, N for no
  Spotify. `larp.exe spotify` asks again. After Enter or W it waits for the key, also when Enter comes once too often.
- Then it fetches Soloist from Spotify (10 MB), gives it the key, and waits up to 3 minutes for the user to pick "GTA VI" in
  their Spotify app on the same network; Enter goes on without. Not picked: the game's phone app says how, whenever it runs.
- **The key** is `spotify.key` in the data folder, beside `larp.exe` or in a folder above it (`*.key` is gitignored). It goes to
  `soloist setup-api-key` on its standard input: never a command line, a log or a message.
- Neither Soloist nor a key may be in a release package: Spotify's terms let each user fetch the player for themselves.

| File | What |
|---|---|
| `<data>\spotify\spotify.ini` | `enabled`, `station` (a part of its name; empty: only the app), `device` |
| `<data>\spotify\key-set`, `paired` | marks: Soloist has the key; it has a session |
| `<data>\spotify\soloist\` | Soloist's own data: the key and the session as it keeps them |
| `<cache>\spotify\` | `program\` with `soloist.exe`, and its cache |
| `<data>\spotify\playlists.txt`, `searches.txt` | what the library lists of its own; what was chosen from a search |
| `<data>\spotify\volume` | how loud the user left it, for the next start |
| `<data>\spotify\web-session` | the Client ID and the key to new access for search, encrypted by Windows for this user (DPAPI) |
| `<data>\spotify\search-asked` | mark: the launcher asked about search |

`LARP_SPOTIFY=0` leaves it out of a run. `LARP_SPOTIFY_KEY` names another key file, `LARP_SPOTIFY_SOLOIST` another player,
`LARP_SPOTIFY_DATA` another folder in place of `<data>\spotify` (a test's run with the user's own session).

**Search and your playlists** need one thing more, since Soloist can do neither: a Client ID (no secret) of the user's own app
on the same page, with the Redirect URI `http://127.0.0.1:43117/callback`. The launcher asks once, after the first setup or at the
next start; `larp.exe spotify --search` asks again. The user says yes on Spotify's page in their browser (authorization code with
PKCE, `web.rs` `sign_in`); without it the search finds what is in the library.

Soloist's builds end after 90 days (exit code 10): `soloist.rs` `serve` then fetches the new one. Other ends start it again,
later each time (2 s, 4 s, up to a minute; from 2 s again after a life of 5 minutes). Ended by hand in a run, the same song was
back at its place 5 to 7 s later (c3spotdies). At each start Soloist says for half a second that nobody is signed in: who was
before is asked to connect only if that lasts 10 s. The volume it starts with is the user's last.

## Tuned in

The station counts as tuned in when the radio **the player** listens to is on it and can be heard, asked of the title every
5 ms (`title.rs` `look_at_radio`): their own radio on foot if it is on, else their vehicle's; on (`+0x3d7`), its engine
running (its function at `+0x68`), and the station's sound ours. Other cars and shops tuned to WKTT neither start the music
nor are silenced (run c3spot3, under the first rule, had both). `radio.rs` holds it 1 s for the music and 1.5 s for the game's
own sound, over a change of car or station. Music started from the app plays on in a car and after it (run c3spot6); paused
before, the station starts it and leaving pauses it (run c3spot8).

## Choosing music

`library.rs` orders the library: Liked Songs (always there: `spotify:user:<any name>:collection` plays those of whoever is
signed in; Soloist then names them by a playlist address of Spotify's), the mixes Spotify makes for the user (Discover Weekly,
Release Radar, Daily Mix and the like, known by name or by how their ids begin), then what was played on this device, the last
first, and then the user's own playlists and albums.

- **Played here:** every playlist, album or artist Soloist plays goes to `playlists.txt`; the user can paste links there. Names and
  covers come with Soloist's events or from Spotify's public `oembed` page.
- **The user's own** (signed in for search): `me/playlists` and `me/albums`, and what the last 50 songs came from on any device
  (`me/player/recently-played`). The lists do not name the mixes Spotify makes (asked on the user's account, 2026-12-25: 10
  lists, no mix); Discover Weekly came with the last songs heard. So a mix is there once played, here or lately elsewhere.
- Soloist plays songs, albums, playlists and artists by their address. After a song played alone it goes on with others like it.
- A list plays from its start; then the queue has its next 30 songs to pick from (`Ask::Skip`: so many `skip_next`, since a song's
  own address would end the list).
- Spotify remembers shuffle for each list by itself: a playlist that was shuffled once comes shuffled again, whatever the list
  before had (tried list by list on the account, 2026-12-25). In the game shuffle and repeat stay as the app showed them when the
  list was chosen: `soloist.rs` `Options` asks for them again, on or off, once the list plays (0.25 s in the live test), and the log
  says "the new list has it another way". Repeating one song ends with that song.
- For the songs that follow one played alone Spotify allows no change of shuffle or repeat: Soloist says yes and does nothing (the
  live test). `Shown` then puts the button back after 1.5 s, and the app says why.

**Search** (`web.rs`): `/v1/search` for songs, artists, albums and playlists, 10 of each at most, 350 ms after the last letter. An
artist of just that name is first, then the songs. Up to two hits of the library stand before them. Enter pressed before the answer
is there waits for it (8 s at most), and picks the first of the text's own results. A search goes before the look-ups for the library.

What the network did not give is asked for again: names after 5 minutes (3 times), covers after one. Only a cover that Spotify's
server refuses is given up.

## The phone

| Pad | Keys | What |
|---|---|---|
| Y | Tab, Q | the next tab; in the library and the queue also left and right |
| X | R | search; there it takes a letter back (Backspace on a keyboard) |
| B | Esc, Backspace, left Ctrl | back to the song; there it closes the app |
| D-pad, A | arrows, Enter | on the song: left and right pick a control, A presses it (held on previous or next it moves through the song), up and down the volume; in a list: pick and play |

On the search page a keyboard types, in the user's own layout, with up, down and Enter for the results and Backspace for a letter
back. With a pad the page has keys: the D-pad moves, A types, up from the first row goes to the results, B comes back. Which of
the two is shown follows the game's own prompts (`larp_controls::pad_in_use`), as do the signs of the buttons (Xbox, PlayStation).

The game's own words beside the phone stay (the home screen's script goes on behind the app): `say_back` turns their "Exit" into
"Back" while the app is open (the home screen's field `+0x94`; `+0x98` and `+0x99` dim "Select" and "Back"). Its "Reminders"
stays, though X searches here: no field of that screen holds it.

`input.rs` counts a press once, by whichever way it comes first, and a hitch of the game's makes no arrow repeat. It hides these
buttons and keys from the title while the app is open (on the search page every key), and one that closed it until it is let go,
or B would leave the phone too. Everything else (walking, driving) stays the game's. `ui.rs` says what a press does, `pages.rs`
paints. While the game is paused (the byte at `0x7446278`, as `larp-controls` reads it) the app stays open and takes nothing: the
pause menu needs those buttons (run c3spotpause0 without this: its Down changed the volume and Esc closed the app).

`phone.rs` runs on the title's threads that run scripts, inside the hooked script commands, since the title's commands work only
there. The app: a screen of the title's reserved (720 x 1280) and put on the phone in the player's hand in place of its own.
The title clears a reserved screen each frame and draws on it what the scripts asked for, so each frame we ask for our picture
over the whole of it (`title.rs` `draw_screen`), with the lock, the layer and the alignment a script's own drawing has. Giving
the frame's list of screens another texture changes nothing (run c3spot5: 906 frames of it, a black screen). The reserved
number is always 32767: there is one such screen. It is sRGB (format 29), as the title's own phone screen (`0x2608bc0`), and our
picture goes in as linear light in 16 bits (`tex.rs` `dds_linear`): given as it was painted, near-black came out grey (run
c3spot6; right in c3spot7 and c3spot8). The app closes when the phone leaves the hand, and when the home screen is no longer the
page below it (`+0x18` from its list; three looks, 100 ms apart): getting out of a car with the app open does so (run c3spotcar).

The arrows: larp-controls reads them from Windows too, so `gameinput.rs` tells it when the app has them (`set_arrows_away`).

The icon is a script object added to the home screen's list as its own script adds one: allocated by the title's allocator, with
the collector told of the references. Its key is the title's stand-in icon (`app_icon_default`), which no app shows.

Pictures go in through the title's own loader of textures at run time (`tex.rs`), each under two names in turn, so that one is
never changed while a frame uses it.

## In the title

Build 1.0.2.1, offsets from the image's base. Each hook compares the bytes first; one that differs leaves all of it out with an
ERROR line. Read in Ghidra 2026-12-25; "run" marks what a run has shown.

| Offset | What |
|---|---|
| `0x34eb0` | a wave player makes a block (256 samples): `+0x34` its sound, `+0x78` channels, `+8` buffers. The station's are emptied |
| `0x4dcc370` | the mixer adds a voice: `+0x5f8` its source, `+0x234` routes, `+0x240` a pointer to them (0x90 each, 16 volumes) |
| `0xab5cdf8` | the stations' manager: `+0x840` count, `+0x40` stations (`+8` sound, `+0x360` asset), `+8` / `+0x10` the wheel's list |
| `0x4c0bd00`, `0x4c0bbd0` | the text ids of a vehicle's song: artist, title. Ours: two pairs of ids in turn, or the line is not built again |
| `0x37580d0` | the text of an id: an object `{functions, words}`, read by its second function |
| `0x4037a10`, `0x1a2fed0` | the UI's image of an icon's key; of a texture in a dictionary |
| `0x4fd4560` | the radio the player listens to (from the manager): their own, `+0xfa0` / `+0xfa8`, else their vehicle's, `+0xf90`. A radio: `+0x1c0` its station, `+0x3d7` on, function `+0x68` whether it can be heard (a vehicle's: the engine runs, `0x245c9d0`) |
| `0x44c3f40`, `0x3c07b10` | script commands: which screen the next drawings go on; a picture of a dictionary, by its key and hash |
| `0x92c76f0` (x 2, `0xa210d10` this frame's) | what the scripts draw: 400 entries of 0x50 (`+0x20` the screen), how many at `+0x7d00` |
| `0x9e24988`, `0x6c24490`, `0x92ac990`, `0xaad44e0` | what an entry takes from its script: screen, layer (4), alignment; the script commands' lock |
| `0x50a5a60`, `0x5087a20` | each frame: every reserved screen cleared, then its drawings; the list of them |
| `0x44cc5c0`, `0x44ccba0` | script commands: whether an event of a kind waits; what it says. The home screen's kind is `0xc44a10d7` |
| `0x4504480` | script command: the player, asked by every script each frame: our turn |
| `0x4c18300`, `0x3c09990`, `0x3c09920`, `0x3c0a460` | the player's phone's model; what the right and left hand hold; an object's model |
| `0x3c052d0`, `0x3c06ef0`, `0x3c17f90`, `0x3c1ab20` | a screen reserved, released, put on an object, asked of it |
| `0x9e24948` | the script objects bound to the UI; the home screen is `0x5af9e133` |
| `0x5369240`, `0xabce178`, `0xabce1e8`, `0xabce1f8` | the scripts' allocator; its young and old objects, and the marks of old pages |
| `0x44cc9a0`, `0x44cc7c0` | script commands: a bound field changed; a bound list grew |
| `0x78d5450`, `0x274dd60`, `0x274d7f0` | textures loaded at run time: their manager, a request, its release |
| `0x24970b0` | the formats it takes of a DDS: old headers only, none sRGB (JPEG and PNG come out sRGB) |

## Counters

A line every 10 s in which something happened: `spotify: in 10 s: <n> blocks silenced, <n> voices, <n> songs asked, <n> texts,
<n> covers, <n> logos, <n> frames of the app, the slowest answer to a press <n> ms (painted in <n>); level <l>, <status> at <s> s`.
In a car on the station the first four are above 0; with the app open, frames of the app (run c3spotfinal: answers in 97 to
123 ms, painted in 52 at most). Single lines tell the station found (and all of the game's), tuned in, left, the icon's
place, each of the phone's first 40 events, and the app's opening and closing with its reason. `spotify: now <status> here, song
<n>, volume <n>, shuffle <b>, repeat <r>, at <s> s` comes with every change Soloist tells (`here`: the game is the device that
plays); it names no song.

## Testing

- `cargo test -p larp-spotify`: the WebSocket against a server of the test's own, the player's events as Spotify documents
  them, the radio's rules, buttons, pages. `LARP_SPOTIFY_PAGES=<folder>` keeps the painted pages.
- **The user's own Spotify:** the ignored test `the_real_player_does_what_is_asked` with `LARP_SPOTIFY_DATA` and
  `LARP_SPOTIFY_SOLOIST` plays on the account for two minutes and waits for each control in Soloist's own events.
  `the_real_player_at_its_edges` asks before the game is the device that plays, holds the volume down, and changes lists with
  shuffle and repeat on; it puts the three back as they were.
- **The user's own search and lists:** the ignored test `the_users_own_search_answers` with `LARP_SPOTIFY_DATA` asks Spotify itself
  and shows counts and Spotify's own names only.
- **Search without a sign-in:** `stand_in --web <port>` answers for Spotify's Web API (`LARP_SPOTIFY_WEB=http://127.0.0.1:<port>`).
  Such a run neither reads nor writes the user's `web-session`; what it plays or picks does go to the lists of its data folder.
- **The game without an account:** `cargo build -p larp-spotify --example stand_in` is a stand-in for Soloist with two made-up
  songs and a quiet tone (`STAND_IN_COVER` names a cover's address). A run with `LARP_SPOTIFY_SOLOIST=<stand_in.exe>` and an
  empty `spotify\key-set` in its data folder shows all of the game's side. `probes\Run.ps1` leaves Spotify out unless the run
  passes `LARP_SPOTIFY=1`. The trainer's steps `car` and `radio spotify`
  ([trainer.md](trainer.md)) put the player in a car whose wheel holds only this station. **`car` at 30 s or later:** within
  0.3 s of the world's start (about 20 s after the load) it cuts the game's own start short, and the HUD, the wheel and the
  phone stay away for the whole run (c3spotpad, c3spotcaron; not at 0.6 s or more, with Spotify on or off).
