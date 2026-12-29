# The menu's movie

`menu.gfx` is the trainer menu's look: a Scaleform movie the runtime shows in the game
(`src/runtime.rs` includes it). It is Z-ROX's own work, compiled from the Haxe sources here, not
anything of the game's. Without it VIctory builds without the mod menu and says so in a build
warning.

Under larp the layer draws the menu and this movie is not made (docs/topics/ui.md "The mod menu"); it stays for
other hosts and for Hindi.

| File | What |
|---|---|
| `menu.gfx` | The movie the trainer is built with (163,797 bytes) |
| `Menu.hx` | The menu's look and behaviour (Haxe 4, AS3) |
| `MenuBuild.hx` | A macro giving the movie's root the fields Z-ROX calls |
| `swf2gfx.py` | Turns the SWF Haxe makes into the GFX file the game loads |
| `build.sh` | Rebuilds `menu.gfx`: Haxe 4 and Python 3 (it also leaves `menu.swf`, a preview copy git ignores) |
| `DejaVuSans.ttf`, `DejaVuSans-Bold.ttf` | The fonts the movie embeds; licence in `DejaVu-LICENSE.txt` |

The movie and the two fonts are binaries, in the repository as exceptions to the asset policy
(`docs/topics/asset-policy.md`, `xtask/src/policy.rs`; the owner's decision of 2026-11-30). After a
rebuild, build VIctory again: the trainer carries the new movie.
