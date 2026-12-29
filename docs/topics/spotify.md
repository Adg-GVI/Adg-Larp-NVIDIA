# Spotify in the game (C3SPOTIFY)

`Addons/spotify`: the user's own Spotify on a station of its own on the car radio and in an app on the phone. The idea and what to
look for in the title come from drkm9743's kyty-spotify-fm (<https://github.com/drkm9743/kyty-spotify-fm>), which does this for
the console's other version in another emulator. That repository names no licence, so none of its code is here: ours is written
from its description, the title's code and Spotify's documents.

## What it does

- **The radio.** One station more, "Spotify", after the game's last (Worldwide FM); all of the game's stay as they are ("The station"
  below). Tuned in, the music plays; left, it pauses, if the station began it. Its picture on the wheel is Spotify's logo, always (the user,
  2026-12-27: a song's cover is hard to find among the logos), and the song's artist and title stand where the game's do. How loud it is follows the game.
- **The phone.** A Spotify icon at the end of the home screen opens an app of four tabs, as Spotify's own: the song (cover, title,
  artist, place, previous, play or pause, next, shuffle, repeat, volume), search, the library, and the queue.
- The station is on the wheel once Spotify has taken a key. While it cannot play, the two lines there say what to do.

The music is made by **Soloist**, Spotify's own headless player (`soloist.exe`), a process beside the game: larp starts it, asks
it over a WebSocket on 127.0.0.1, and ends it with the game. The game appears in the user's Spotify app as the device "GTA VI".

## Setting it up

It needs Spotify Premium and a "Spotify Soloist API Key" of the user's own, made on <https://developer.spotify.com/dashboard>. All of it
is done in the running game, on the add-on's page: **F10, Addons, Spotify** (`page.rs` says what stands there, `addon.rs` what a press
does). The launcher asks nothing; `larp.exe spotify` only says where it is.

- **Set up**, three steps with the state of each. 1 the key: "Open" shows Spotify's page in the browser, "Paste" takes the key from the
  clipboard (`clip.rs`: its first line, `soloist::key_like`, no Client ID; what is wrong is said without repeating any of it; on a
  thread of its own, for the program it was copied in may be slow to hand it over). 2 Spotify's player:
  larp fetches Soloist from Spotify (10 MB) by itself and gives it the key; the terms' address stands on the page before the paste.
  3 "GTA VI" picked in the user's Spotify app on the same network, once.
- **Search and your playlists**, optional: a Client ID (no secret) of the user's own app on the same page, whose Redirect URI is
  `http://127.0.0.1:43117/callback`. The page opens Spotify's, copies the address, takes the ID, and Spotify's page asks for a yes in the
  browser (authorization code with PKCE, `web.rs` `connect`: 5 minutes, on a thread of its own). Without it the search finds what is in
  the library.
- A step that is done is only its state, and the steps go once all are done; "Set up again" at the foot has another key, another account
  (Soloist then waits 3 minutes for whoever picks the game, or until "Stop"; else the one from before goes on) and another Client ID.
- **It works at once, in the running game.** The hooks are put in whenever the add-on is on, for they can only go in before the title runs.
  Without a key they hand every call on (`title.rs` `AWAKE`; the station is made all the same, hidden), no
  thread but Soloist's is there and that one sleeps (`soloist.rs` `DESK`). When a sign-in with the key has worked, `come_alive` starts
  the rest, once; the icon waits for its picture, 5 s at the most. With a key at the start all that happens before the title runs.
- **From the next start only**: the add-on's own switch (the hooks). "Spotify on the radio wheel" counts at once.
- **The key** is a secret: pasted, or `spotify.key` in the data folder, beside `larp.exe` or in a folder above it (`*.key` is gitignored),
  which is used without a question. It goes to `soloist setup-api-key` on its standard input: never a command line, a log, a message or
  the page. Soloist's own words about a key are left out where a piece of it is in them.
- **A new key is on trial.** `setup-api-key` keeps any text and ends with 0; a wrong key shows only at the sign-in, as the line "login
  failed: make sure the API key is valid" on Soloist's output. So the key that worked is copied to `api_key.before` first, `listen` looks for
  that line alone (nothing else of the output is kept or logged), and it, or no sign-in where one worked before (within a minute; 3 minutes
  once the user is to pick the game in their app), puts the
  old key back (`key_falls`; without one the page asks again). A sign-in ends the trial (`key_works`).
- Neither Soloist nor a key may be in a release package: Spotify's terms let each user fetch the player for themselves.

| File | What |
|---|---|
| `<data>\spotify\spotify.ini` | `station` (`on`, `off`: only the app; an older version's name of a station: on), `device`, and `enabled`: the answer to the question older versions asked, yes once a key is pasted |
| `<data>\spotify\key-set`, `key-new`, `paired` | marks: Soloist has the key; that is on trial; it has a session |
| `<data>\spotify\soloist\` | Soloist's own data: the key and the session as it keeps them |
| `<cache>\spotify\` | `program\` with `soloist.exe`, and its cache |
| `<data>\spotify\playlists.txt`, `searches.txt` | what the library lists of its own; what was chosen from a search |
| `<data>\spotify\volume` | how loud the user left it, for the next start |
| `<data>\spotify\web-session` | the Client ID and the key to new access for search, encrypted by Windows for this user (DPAPI) |

It is an add-on ([addons.md](addons.md)): F10's Addons tab switches it for the next start (`addon_spotify` in `settings.ini`, which wins
over `enabled`). `LARP_SPOTIFY=0` leaves it out of a run, `1` puts it in.
`LARP_SPOTIFY_KEY` names another key file, `LARP_SPOTIFY_SOLOIST` another player,
`LARP_SPOTIFY_DATA` another folder in place of `<data>\spotify` (a test's run with the user's own session).

Soloist's builds end after 90 days (exit code 10): `soloist.rs` `serve` then fetches the new one. Other ends start it again,
later each time (2 s, 4 s, up to a minute; from 2 s again after a life of 5 minutes). Ended by hand in a run, the same song was
back at its place 5 to 7 s later (c3spotdies). At each start Soloist says for half a second that nobody is signed in: who was
before is asked to connect only if that lasts 10 s. The volume it starts with is the user's last.

## The station

`station.rs` (user, 2026-12-27: a station of its own, not one of the game's taken over; until then WKTT was silenced and renamed).

- **Made by the title.** Its table is filled once, at the first session's start (`0x1984310`). Behind that our hook gives the title's own
  constructor a record of ours: a copy of a hidden station's that has no track lists (`0x6355d3da`), with our name
  (`0xbbe3af73`, joaat `RADIO_SPOTIFY`: **never to change**, saves and stored cars hold it), order 24000 and no genre. The title then
  sorts, numbers, saves and frees it like its own. If a check fails nothing is added (ERROR line, a warning on the page); the phone works.
- **Without tracks** it streams nothing and is silent by itself, so none of the game's sound is touched. Two missions
  (`billionaireconfront`, `ecogroupfinale`) put a song on whatever station the car is on (`0x142460c80`: the station's count at `+0x14`):
  while ours has one it is the game's, sound and lines, and Spotify waits (`<n> of the game's songs`).
- **On the wheel or not** is the record's "hidden" flag, with the byte that has the title sort again (`+0x978`): at once, any time. The
  title then takes the player's radio on to the next station by itself (`0x1451c3b50`); another car's stays on ours, silent.
- **The wheel** asks a list made before the stations for text and picture (`0x4c07e20`): our hook answers for our name. That alone gave
  an empty tile without a name (runs c3menu4, 5). A name's words are taken only with the file of texts they are from, loaded (`0x15047c0`):
  ours goes as from that of another station's. A picture is drawn only once the texture of its key is there (`0x13b89a0`) and has a size
  (`0x15be960`): ours goes by another station's, and the image itself, asked for by our key, is the logo, the one the phone has.
- **Never by chance.** The title picks a car's or a shop's station at random among those shown (`0x195f6c0`, and `0x9c9040` with
  joaat `random`): ours is asked again (`passed over` in the counters), or other cars would be silent on it.
  Not covered: a radio out in the world takes one of the first four shown stations that play somewhere (`0x1453357c0`). Ours is the last
  of them; near the player's own car on Spotify such a radio may be silent.
- **Saves** keep a record per station by name and pass over a name they do not find: a save made with the station loads without the add-on
  (read in `0x1424626a0`).
- **Loudness.** With no track there is no voice of the station's to measure. The radio's own sound has the way out of the car and what turns
  the radio down (`0x245c0a0`); it is multiplied by the music setting (`0x53a58c0` of 1) and by 1.2 (`station.rs` `SONG`, C3NIGHT). Measured in the
  user's play of 2026-12-27, in a car, the game's sound and Spotify's recorded apart (BS.1770, gated): the game's stations at -21.0 to -24.3 LUFS (-22.8
  on the mean), Spotify at -27.8 to -29.1 with the factor of 0.6 it had, the radio's own figure 0.29 throughout. Spotify's own songs come at about
  -14 LUFS, so 1.2 puts them at about -23. Recorded again after a change: Windows' process loopback gives the sound behind the volume in the mixer.

**Tuned in** it is when the radio **the player** listens to is on it and can be heard, asked of the title every 5 ms: their own radio
on foot if it is on, else their vehicle's; on (`+0x3d7`), its engine running (its function at `+0x68`), its station ours.
`radio.rs` holds it 1 s for the music, over a change of car or station; the sound goes at once. Music started from the app plays on in a car and after it (run c3spot6); paused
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

Pictures go in through the title's own loader of textures at run time (`tex.rs`), each under a name of its own, so that none is
changed while a frame uses it. **What the scripts draw holds the texture itself** (`+0` of an entry), and the title draws the last
frame's list while its scripts fill the next: a texture let go too early is read when it is gone (`0x4d9f055`, read of 0; the
user's crash, run c4crash1). So a replaced one stays for 0.3 s and for 4 frames of the title's, and the app draws its newest picture
until its screen is given back, 0.5 s after it closed: it drew the last one of before, which a picture on its way then replaced.

## In the title

Build 1.0.2.1, offsets from the image's base. Each hook compares the bytes first; one that differs leaves all of it out with a
WARN (`addon spotify: not in this run`). Read in Ghidra 2026-12-25; "run" marks what a run has shown.

| Offset | What |
|---|---|
| `0xab5cdf8` | the stations' manager: `+0x840` count, `+0x964` how many are shown, `+0x40` stations (0x660 bytes: `+8` their clock, `+0x14` how many tracks are on it, `+0x360` record, `+0x61c` stream, `+0x634` three loudnesses), `+8` / `+0x10` the wheel's list, `+0x978` sort |
| `0x1984310`, `0x1984410`, `0x4f97130` | the table is filled; a station's constructor (memory, record); the title's allocator |
| a station's record | `+1` flags (2 bits each: `0xc` locked, `0x30` hidden), `+8` name, `+0xc` order, `+0x14` genre, `+0x3c` track lists |
| `0x4c07e20` | what the wheel shows for a name: `{name, text, picture (u64), 0}` |
| `0x195f6c0`, `0x9c9040`, `0x2433a50` | a station of a genre; of a name; the next one |
| `0x245c0a0`, `0x53a58c0` | how loud a radio's own sound is; a loudness setting (1: music) |
| `0x4c0bd00`, `0x4c0bbd0` | the text ids of a vehicle's song: artist, title. Ours: two pairs of ids of our own in turn, or the line is not built again |
| `0x13b89a0`, `0x13b8880`, `0x15be960` | an image of the UI takes the key of its texture; whether that is there; how large it is |
| `0x37580d0`, `0x15047c0` | the text of an id: an object `{functions, words}`, read by its second function, and the file of texts it is from; its words for the wheel |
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

A line every 10 s in which something happened: `spotify: in 10 s: <n> rows of the wheel (<n> names, <n> pictures), <n> passed over, <n> songs asked, <n> texts,
<n> logos for the wheel, <n> for the phone, <n> frames of the app (<n> without its picture, <n> pictures as it closed), the slowest answer to a press <n> ms (painted in <n>); level <l> (radio <r> x <setting>,
station <3 figures of the title's>, <n> of the game's songs), <status> at <s> s`.
In a car Q opens the wheel, Q or Esc closes it, the mouse's wheel goes through the stations.
With the wheel open on the station the rows, names, pictures, songs, texts and the wheel's logos are above 0; with the app open, frames of the app, none without its picture (run c3spotfinal: answers in 97 to
123 ms, painted in 52 at most). Single lines tell the station made, on or off the wheel, the wheel's list, the player's radio, tuned in, left, the icon's
place, each of the phone's first 40 events, and the app's opening and closing with its reason. `spotify: now <status> here, song
<n>, volume <n>, shuffle <b>, repeat <r>, at <s> s` comes with every change Soloist tells (`here`: the game is the device that
plays); it names no song.

## Testing

- `cargo test -p larp-spotify`: the WebSocket against a server of the test's own, the player's events as Spotify documents
  them, the radio's rules, buttons, pages. `LARP_SPOTIFY_PAGES=<folder>` keeps the painted pages of the phone,
  `LARP_UI_PICTURES=<folder>` those of the F10 page in each state.
- **The set-up from start to end:** `a_key_pasted_in_the_running_game_brings_it_alive` runs it in a process of its own on a made-up title,
  with the stand-in for Soloist and for Spotify's servers: nothing without a key, a key that is not taken, a right one, another, another
  account, search; the station made, on the wheel, tuned, left, a mission's song on it, switched off and on; and no key on the page, in a message, in the log or in a file of ours. The clipboard and the browser are not touched.
- **The user's own Spotify:** the ignored test `the_real_player_does_what_is_asked` with `LARP_SPOTIFY_DATA` and
  `LARP_SPOTIFY_SOLOIST` plays on the account for two minutes and waits for each control in Soloist's own events.
  `the_real_player_at_its_edges` asks before the game is the device that plays, holds the volume down, and changes lists with
  shuffle and repeat on; it puts the three back as they were.
- **The user's own search and lists:** the ignored test `the_users_own_search_answers` with `LARP_SPOTIFY_DATA` asks Spotify itself
  and shows counts and Spotify's own names only.
- **Search without a sign-in:** `stand_in --web <port>` answers for Spotify's Web API (`LARP_SPOTIFY_WEB=http://127.0.0.1:<port>`).
  Such a run neither reads nor writes the user's `web-session`; what it plays or picks does go to the lists of its data folder.
- **The game without an account:** `cargo build -p larp-spotify --example stand_in` is a stand-in for Soloist with two made-up
  songs and a quiet tone (`STAND_IN_COVER` names a cover's address, `STAND_IN_QUIET=1` leaves the tone out). A run with `LARP_SPOTIFY_SOLOIST=<stand_in.exe>` and an
  empty `spotify\key-set` in its data folder shows all of the game's side. `probes\Run.ps1` leaves Spotify out unless the run
  passes `LARP_SPOTIFY=1`. The trainer's steps `car` and `radio spotify`
  ([trainer.md](trainer.md)) put the player in a car whose wheel holds only this station. **`car` at 30 s or later:** within
  0.3 s of the world's start (about 20 s after the load) it cuts the game's own start short, and the HUD, the wheel and the
  phone stay away for the whole run (c3spotpad, c3spotcaron; not at 0.6 s or more, with Spotify on or off).
