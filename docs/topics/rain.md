# Rain: what the title asks for, what a held weather gives, which programs draw it

Every fact is marked: **M** measured in a run, **T** read in the title's data or code (addresses are the analysed executable's),
**I** inferred from T, seen in no run.

## The short of it

- We pick no weather, chance or wetness, and none of the rain's programs is replaced, left out or switched off by us (T, our tables).
- Rain is **local**: it falls under the rain clouds of the type held, nowhere else. "Rain" chosen at Jason's house is dry (M, c3rain3: 0 of
  1024 cells), at the marsh it pours (M, c3rain5: 1024 of 1024).
- A held weather lacks nothing the title's own changing one has (T, below). Two rows of the mod menu did less than they said:
  "Rain & wind levels" gave its rain to a command whose number nothing reads, "Heavy rain" stayed dry between the clouds. Both now hold the
  rain itself (`Game::hold_rain`).

## a) The weathers

The state names another hash than was asked for because the title maps the plain names to types of its own: "rain" to `AM_Rain`
(0x2f55e2be), "thunderstorm" and "thunder" to `AM_Thunder_Storm` (0xfa4d667f). The constants in `world.rs` are the plain names'. All T:

| Asked for | Type shown | Chance | Heaviness | Ground wets, dries a second | Soaks a second | Lightning |
|---|---|---|---|---|---|---|
| sunny, clear, misty, fog, clouds, overcast, dark overcast | `AM_` of the same kind | 0 | | | | |
| drizzle | `AM_Drizzle` | 0.6 | 0 | 0, 0.001 | 0 | |
| shower | `AM_Shower`, scattered clouds | 1 | 0.5 | 0.2, 0.001 | 0.05 | |
| rain | `AM_Rain` | 1 | 0.5 | 0.2, 0.001 | 0.05 | |
| thunder, thunderstorm | `AM_Thunder_Storm` | 0.6 | 0.5 | 0.2, 0.001 | 0.05 | 0.17, thunder alone 0.4 |
| heavy rain (0xc989b7ca) | `AM_HeavyRain` | 1 | 1 | 0.5, 0.001 | 0.1 | |
| hurricane | `AM_Hurricane` | 1 | 1 | 0.5, 0.001 | 0.1 | |
| tropical storm (0x06695aa4) | `AM_Tropical_Storm`, clouds of its own | 1 | 1 | 0.5, 0.001 | 0.1 | 0.6, thunder alone 0.6 |
| hail, sandstorm | types without any rules | | | | | |

- Rain, thunderstorm and heavy rain share one cloud picture. The thunderstorm asks for **less** than heavy rain: half as heavy, chance 0.6.
  Its greenish light is likely its own too: twice the ozone (I). Drizzle never wets the road.
- **Where it rains** (`CS_RainMap`, 256 x 256 over 32 km): rain = sat(sat(sat((noise - 0.4) x 10) - 1 + 2 x chance) x cloud). Drops where the
  player is: sat(10 x that), so all of them from a tenth on; how heavy they are is the type's.
- **The ground has two wetnesses.** A map (128 x 128, 250 m a texel) takes the table's figures: wet within 5 s of full rain, 2 s of heavy, soaked in
  20 and 10 s, dry only after 1,000 s. A number for the whole view (0x14ab46228) rises 0.05 a second while the rain's level (0x14ab46204)
  is above 0 and falls 0.01 and slower; the soaking (0x14ab46230), which fills the puddles, follows at 0.01: **wet after 20 s, whole puddles after 100**.
  "Wet with puddles after some minutes" (M, c3hunt25) fits.
- **Lightning** (`FUN_140f6eae0`): each step of the world without a strike draws a number; below 0.17 one begins (state 0x149aacac0: 1 a flash, 2 and 3
  bolts), 1.2 to 8 km off. The title's own thunderstorm therefore strikes again within some steps of the last (I).

## b) A held weather

- The menu, a mission's command and our live line all go through the same two calls (reset the forced one, set now and hold). The type's rules for rain,
  wetness, clouds, wind and lightning are applied every step whether it is held or came by the plan (T). What differs: no blend, and the exposure
  and the shadows' caches start afresh.
- **Commands with misleading names** (T). The one known as the rain's level holds the ground's *wetness* (0x14ab46410), no drop falls by it. SET_RAIN
  (0xd97cf029e6c203fa) writes 0x14ab46404, which nothing reads. No script command but a change of weather makes it rain.
- **What does** (T): a pair at 0x149e6ffd0, how many drops and how heavy, below 0 for the weather's own. `Game::hold_rain` writes it once a second.
  The ground then gets wet and dries by itself (the number; not the map, which knows clouds only: I). Under a roof and where the place forbids
  rain it stays dry.
- **In the menu now:** Weather has "Heavy rain" and "Tropical storm" and says of the wet ones that they rain under their clouds only; "Heavy rain" under
  Weather effects rains everywhere; "Rain & wind levels" does what its numbers say. No run has shown it yet.

**Not explained:** the dry road 9 s after heavy rain gave way to the thunderstorm (c3hunt25). By the title's code nothing dries it that fast, and no
reset of the map at a change was found. The pictures are not shown to be of one place. Below is what tells.

## c) What draws it

"Runs": the title's own program, translated, known among those it made; three marked * are in no list of programs it has made here.

| What | Programs | Seen (M) |
|---|---|---|
| Falling drops | `weatherParticle:CS_BeginUpdate` 7f61193d2c0e5f22, `CS_Emit` 26efd2ba098464bd, `CS_Update` bc1eb8310f9259e8, `PS_Weather_Particle` 175b7bea0cfc9a9c | streaks, faint |
| Drops in a lamp's light | `VS_Weather_Particle_Lighting` c1840293b985a2a6 | no |
| Splashes | `CS_UpdateDecals` ce9bffef35f184db, `CS_UpdateDecalArgs` e81fd01512ba1002 | yes |
| Dry under a roof | `PS_RainCollision` c04f2607c700bdb9, `_MeshBased` d7330af4fc37b18b; the height map's range is ours (`rainrange.rs`, a repair) | no |
| Wet surfaces | `CS_ClassifyWeatheringTiles` 5d113aa6830760b6, `PS_TiledWeathering_*` (about 120; wet: bd768869e6a9bbb9) | yes |
| Puddles | `PS_PuddleDetect*` (372), `PuddleDetectCS` 7933a53d52c6862f, `PS_puddleMaskAndPassCombined` b66cb08e6f44b822* | yes |
| Rings in puddles and on water | `PS_Ripple` fd8deb863c521eea, `PS_FootRipple` b774c4cd8f38d36a, `PS_VehicleRipple` d06105cf021a905c, `PS_windRipples` b75f06eeffbba0d3 | no |
| Wipers | `PS_WindshieldWiperMask` ce3f0432a08f1d35 | going |
| Water's edge | `PS_WaterUpdateWet` 3a006d62d81ca297*, `PS_CopyWetMap` ecdc1553d700edd3* | no |
| Beads and running drops on paint, glass, skin | part of the materials' own programs; not named | paint, lamps, skin |
| Lightning | `VS_Lightning` ac4b360709f07d3b, `PS_Lightning` 060e74648e2597c1 and its cloud finders | no |
| Drops on the lens | none: no program of the title has such a name, only lens flares and a distortion (I) | no |

- Options that may touch it: `particle_quality` alone, the title's own setting (low to medium in our presets); its effect on drops is not measured.
  `vignette` takes away a dark edge, motion blur is the title's own switch: neither is one of the programs above.

## What to look at

`g.do("rain 1 1")` holds the rain, `g.do("rain off")` lets go; `g.do("wet 1")` the ground alone. Each present's state has `rain`, `rain_heavy`, `wet`,
`soaked`, `lightning` (the kind now) and `strikes` (how many since the start). The world must run: held still nothing falls, wets or strikes.

- `weather heavy_rain` at the marsh (-2385, -2936): `rain` 1, `rain_heavy` 1 within seconds, `wet` 1 after 20 s, `soaked` 1 after 100. At Jason's house (-2347, -5534) `rain` 0.
- Then `weather thunderstorm`, camera untouched: `rain_heavy` 0.5, `wet` stays 1, `strikes` rises within seconds. A road that dries while `wet` stands at 1 is
  the map or ours; `rain` at 0 says the clouds have moved on.
- `rain 1 1` under a blue sky at the house: `rain` 1 and drops; `rain off`: 0.
