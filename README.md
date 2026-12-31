# Adg-Larp-NVIDIA

A compatibility layer that runs an Xbox Series title natively on Windows, from your own copy of the game. It is a
fork of larp, itself a fork of VIctory, developed and tested on an NVIDIA GeForce RTX 5090.

> **This repository contains no game files, code or assets.** You need your own copy of the game. The project is not
> affiliated with or endorsed by the game's developer or publisher.

> **No launchers, please.** Do not add this build to a launcher, mod manager or all-in-one installer. It is made for people who
> set up their own game and want to know what runs on their PC: download it from [Releases](../../releases) and follow the
> [installation steps](#installation).

[Features](#features) · [Requirements](#requirements) · [Installation](#installation) · [Usage](#usage) ·
[Spotify](#spotify) · [Building from source](#building-from-source) · [Documentation](#documentation) ·
[Credits](#credits) · [License](#license)

## Features

**Picture**
- DLSS, DLSS Ray Reconstruction, DLAA and FSR; DLSS 5 on RTX 50 cards
- Frame generation by DLSS (RTX 40 and 50 cards; 3x and 4x on RTX 50), FSR or Intel XeSS (2x)
- True widescreen, HDR10 output, and cutscenes with or without black bars
- Ray tracing on the card's RT cores, or switched off with screen-space replacements
- Path tracing of the bounced light in two levels, as an option
- One-click quality presets with the game's own levels: Potato, Series S, Series X, PS5 Pro
- Twice the console's object distance by default, and texture streaming sized to the card's memory

**Controls**
- Native keyboard and mouse support with rebindable keys
- Xbox, DualShock 4 and DualSense controllers, with rumble and matching button prompts
- Switches between keyboard and controller as you play

**Performance and stability**
- All pipelines compiled on the first launch instead of during play
- Lower processor time per frame and steadier frame pacing
- Fixes for crashes, freezes and script faults of the game itself

**Add-ons**, each switched on or off in the F10 menu

| Add-on | What it does | Default |
|---|---|---|
| [First person and driving](docs/topics/fpv.md) | First-person view, driving camera, mirrors, gauges, manual gears | On |
| [Spotify](docs/topics/spotify.md) | Your own Spotify as a radio station and an app on the phone | On, needs [setting up](#spotify) |
| [Keep the radio station](docs/topics/keep-station.md) | The station you picked plays on in the next vehicle | On |
| [Benchmark](docs/topics/benchmark.md) | A repeatable flight through ten places, with every frame timed | On |
| [Z-ROX](docs/topics/trainer.md) | Mod menu and trainer | Off |
| [What you own](docs/topics/ultimate.md) | Ultimate Edition, Vintage Vice City Pack and GTA+, for what you have on your console account | Off |

## Requirements

| | |
|---|---|
| System | Windows 10 or 11, 64-bit |
| Graphics card | NVIDIA GeForce RTX with a current driver |
| Disk space | 30 GB free for the cache recommended, 20 GB at least |
| Game | Your own copy, version 1.0.2.1 (`game_scarlett_master.exe` and its folder) |
| Runtime | [Visual C++ 2015-2022 Redistributable (x64)](https://aka.ms/vs/17/release/vc_redist.x64.exe) |

## Installation

1. Download the latest package from [Releases](../../releases) and unpack it into a folder you can write to, not under
   Program Files. Keep the `D3D12`, `streamline` and `xess` folders beside `larp.exe`.
2. Start `larp.exe` and choose three folders: the game, your data (saves and settings) and the cache.
3. Allow the one request for administrator rights. It writes a setting that `larp.exe` needs into NVIDIA's driver profile.
4. Wait at the game's menu while the first launch compiles all pipelines. Expect about 25 minutes on an RTX 5090
   with a 16-thread processor (an older build took 38), longer with fewer threads. Later launches compile only what is new.

**Updating:** unpack the new version over the old one. An update that changes shaders compiles them again at its
first start, which can take as long as the first launch. The driver keeps its shader cache by the program's name and folder,
so a new folder means a longer first start and some stutter in the first hour of play.

**Changing folders:** run `larp.exe setup`.

**Optional runtimes**, not included in the package; its `README.txt` says where to get them:
- DLSS 5, in a `dlss5` folder beside `larp.exe`
- AMD FSR, in an `fsr` folder beside `larp.exe`

## Usage

| Key | Opens |
|---|---|
| F10 | Settings, add-ons and key bindings |
| F3 | Performance statistics; each press shows more, then hides them |
| F9 | First person and driving settings |
| F4 | Z-ROX mod menu, once it is switched on |

F9 and F4 can be changed under F10 > Addons, the game's own keys under F10 > Controls. To play in first person, press the
camera key (V) until the view changes to it.

The upscaler, frame generation, HDR, DLSS 5 and ray tracing are under F10 > Picture, the presets and path tracing under
F10 > Quality. DLSS and ray tracing are on from the start; Ray Reconstruction, frame generation, HDR, DLSS 5 and path
tracing are off until you switch them on. Changes count once you press Apply; the menu says which ones need a restart.
With a controller, open the menu by "LARP settings (F10)" in the game's pause menu.

### Known limitations

- With ray tracing off, shadows, reflections and bounced light come mostly from what is on screen. This mode has not been
  tested on a card without RT cores yet.
- The presets Potato and Series S have not been tried in the game yet.
- HDR10 has not been checked on an HDR display yet, with or without DLSS 5.

## Spotify

Spotify in the game needs Spotify Premium, the Spotify app on a phone or PC in the same network, and a free API key of your
own. Set it up in the running game under **F10 > Addons > Spotify**, which shows the state of each step.

**Music**
1. Select "Open Spotify's page", sign in, create a **Spotify Soloist API Key** and copy it.
2. Back in the game, select "Paste the key". larp then downloads Spotify's player from Spotify
   ([terms](https://developer.spotify.com/terms)).
3. In your Spotify app, open the list of devices and choose **GTA VI**. If Windows Firewall asks about Soloist, allow private
   networks.

**Search and playlists** (optional)
1. On the same Spotify page, choose **Create app**.
2. In the game, select "Copy the address" and add it to the app as its **Redirect URI**.
3. Copy the app's **Client ID**, not the secret, and select "Paste the Client ID" in the game.
4. Confirm the access in your browser.

Tune a car radio to "Spotify", the last station on the wheel, or open the Spotify app on the phone. If the station is silent
or says "Not signed in", choose **GTA VI** in your Spotify app again.

Your key and sign-in are stored in your data folder, so do not share that folder.

## Building from source

You need:
- Windows 10 or 11, 64-bit
- Rust, through rustup; `rust-toolchain.toml` pins the version
- Visual Studio 2022 with the C++ tools
- [DirectXShaderCompiler](https://github.com/microsoft/DirectXShaderCompiler/releases) 1.10 or newer, named by the `DXC`
  variable

```powershell
$env:DXC = '<dxc folder>\bin\x64\dxc.exe'
cargo build --release -p larp
```

To run the build, put the `D3D12`, `streamline` and `xess` folders from a release package beside `target\release\larp.exe`.
`probes\Package.ps1` makes a release package; [release.md](docs/topics/release.md) describes what it needs.

## Documentation

| Document | Contents |
|---|---|
| [docs/INDEX.md](docs/INDEX.md) | Overview of all documents |
| [docs/status.md](docs/status.md) | Current state and open problems |
| [docs/topics/core3.md](docs/topics/core3.md) | Building and running in this repository |
| [docs/topics/addons.md](docs/topics/addons.md) | How add-ons work and how to write one |
| [docs/topics/workflow.md](docs/topics/workflow.md) | Repository layout and tools |

The variables that change a setting for a single run are described with their topic.

## Credits

This project builds on the work of others:

| Project | Author | Used for | License |
|---|---|---|---|
| VIctory | Marvisak and contributors | The base of the project | GPL-3.0-or-later |
| larp | its author | The fork this repository is built on | GPL-3.0-or-later |
| Darner | TrustNo1 and contributors | larp's own keyboard and mouse support, shader performance | GPL-3.0 |
| truekeys | FiveNine and contributors | Keyboard and mouse | MIT |
| Villain-FPV | Villain-GH ([contributors](Addons/first-person/CREDITS.md)) | First person and driving | GPL-3.0-or-later |
| Z-ROX | KLVS and Z-ROX | Mod menu and trainer, game functions for the benchmark | GPL-3.0-or-later |
| bandaid | dasidk and contributors | Frame time | GPL-3.0-or-later |
| vodka | skuza-oss and contributors | Frame time | GPL-3.0-or-later |
| DropItLikeItsHot | RicerBoy | Frame time, Ray Reconstruction | GPL-3.0-or-later |
| EngineHook | its contributors | Frame time, sharper fast turns, guards against the game's own crashes, script fixes, saves | GPL-3.0-or-later |
| larp-more-better | its contributors | Picture, streaming, Ray Reconstruction | GPL-3.0-or-later |
| LMB-Smoove | its author | Ray-traced sun shadows, hair in them, steadier bounced light, Ray Reconstruction | GPL-3.0-or-later |
| Fidelity | 808squigg | Steady near objects, black bars, sharpening, ray-traced shadows | GPL-3.0-or-later |
| Coroq | its contributors | Glass seen from under water | GPL-3.0 |
| Tequila | thefrizzynero, recompdev, Ememas07 | Path tracing, bounced light | GPL-3.0-or-later |
| larpcity's larp, larp-RT | eipastel, zeldapkmn | Ray-traced lamp shadows | GPL-3.0 |
| FidelityFX Super Resolution 1 | AMD | Sharpening filter | MIT |

Thanks also to Beer (raw reflections and their guides, the steadier bounced light), PengVIn (steady near objects, the
brightness as the phone comes out), VODKA and Kelvaroq (things without a model), VIctory Suspect (what Ray
Reconstruction is told of wet surfaces, saves another program holds), Tequila's authors (the bounced light on moving
things), DriveLab (black bars), and drkm9743, whose kyty-spotify-fm gave the idea for Spotify in the game. XCL by ivall
and contributors and Legend by Legend[FAC] (FiXaFAiL) were read or tried for reference; none of their code is used.

[docs/topics/upstream.md](docs/topics/upstream.md) names the forks behind earlier versions. Changes were made with Claude
Code.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE). The release package also contains runtimes from Microsoft, NVIDIA and Intel under
their own licenses, which are included in it.
