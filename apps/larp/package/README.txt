Adg-Larp-NVIDIA ({VERSION})
==========================

Runs your own copy of the Xbox Series game natively on Windows, tuned for NVIDIA RTX cards.
It is larp, a fork of VIctory, with our additions (keyboard and mouse, true widescreen, DLSS,
first person and driving, the Z-ROX trainer, the F10 menu and more). Source and the full list of what we added:
the project's README.md. Licence: GPL-3.0-or-later (LICENSE.txt).

This package contains no game files, code or assets. You need your own copy of the game
(game_scarlett_master.exe, build 1.0.2.1, and its folder). It is not affiliated with or
endorsed by the game's developer or publisher.


What you need
-------------
- Windows 10 or 11, 64-bit.
- An NVIDIA GeForce RTX card with a current driver.
- The Microsoft Visual C++ 2015-2022 Redistributable (x64), which most PCs already have:
  https://aka.ms/vs/17/release/vc_redist.x64.exe
- About 20 GB free for the cache folder, better 30: with under 25 GB free, shaders are no longer
  prepared ahead in play. And your copy of the game.


Starting
--------
1. Unpack the whole folder anywhere you may write to (not under Program Files). Keep the
   D3D12, streamline and xess folders beside larp.exe.
2. Double-click larp.exe. At the first start it asks for three folders:
   - the game: your copy, the folder that holds game_scarlett_master.exe;
   - data: your saves and settings (keep it, back it up);
   - cache: compiled pipelines and other derived data. It fills during the first start,
     which takes a long while (tens of minutes); later starts are quick. Deleting it means
     another long start.
   A folder picker opens for each; Cancel keeps the folder shown. They are written to
   larp-folders.ini beside larp.exe. To choose again: run  larp.exe setup  from a console,
   or delete larp-folders.ini.
   It also asks which add-ons you own (the Ultimate Edition, the Vintage Vice City Pack, GTA+):
   say yes only to what you have on your own console account. No is the default. The answer is
   owned_addons in settings.ini, in the data folder;  larp.exe setup  asks again.
3. Once, Windows asks for administrator rights to put one setting into NVIDIA's driver
   profile for larp.exe (its shader heap). Allow it: without it the card can be lost.
4. The game starts. Keep larp.exe's name: NVIDIA's driver keeps its profile and its own
   shader cache by the program's name and path. Unpack an update over the old files for the same
   reason: put in a new folder, it stands 3 to 4 minutes at the menu at its first start and can
   stutter for about the first hour of play, until the driver has it all.
   On Windows 10 two larp.exe may run: one keeps the console window, the other is the game.


Keys
----
F10    settings (Game, Picture, Untested, Mods, Keys, Benchmark); changes wait for Apply
F3     performance panel
F9     first person and driving (Villain-FPV): its menu. First person is the camera key's 4th step
F4     the Z-ROX trainer (turn it on first: F10 > Mods), also the Xbox button or RB + D-pad left
Keyboard and mouse (from truekeys) drive the game directly; F10 > Keys lists and changes them.
PlayStation and Xbox pads work as they are.


Optional extras (not in this package)
-------------------------------------
- DLSS 5 (the F10 setting "DLSS 5 (neural rendering)"): NVIDIA's nvngx_dlssnr.dll (version 310.9.16.0,
  266 MB, NVIDIA RTX SDKs licence) is in NVIDIA's public RTX Remix package
    https://d1oqksizpb0e3d.cloudfront.net/rtx-remix-ngx_sdk_dlnr@2.7z
  (a 7-Zip archive; the file is lib\Windows_x86_64\rel\nvngx_dlssnr.dll, SHA-256
  2BC19BC09A7B89DD44F73E2AC0108FCC586E2154BDD0830F242F4F040E28789F). Put it in a folder
  named dlss5 beside larp.exe. It needs an RTX 50 card and DLSS as the upscaler, and works on the
  finished picture before the game's interface.
- FSR (AMD's upscaler, for cards other than NVIDIA's): AMD's signed FidelityFX runtime
  (amd_fidelityfx_loader_dx12.dll and the DLLs beside it) from
    https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/releases
  in a folder named fsr beside larp.exe.


What is in this package
-----------------------
larp.exe              the layer (GPL-3.0-or-later), with the Z-ROX trainer and the
                      replacement shaders inside it
D3D12\D3D12Core.dll   Microsoft's DirectX 12 Agility SDK runtime 1.620.2, unmodified
                      (licenses\Microsoft-DirectX-Agility-SDK-LICENSE.txt)
streamline\           NVIDIA Streamline 2.14.16 (sl.*.dll), DLSS (nvngx_dlss.dll) and DLSS frame
                      generation (nvngx_dlssg.dll), unmodified and signed by NVIDIA
                      (licenses\NVIDIA-*.txt)
xess\                 Intel XeSS frame generation (libxess_fg.dll) and XeLL (libxell.dll), SDK 3.0.2,
                      unmodified and signed by Intel (licenses\Intel-XeSS-SDK-*.txt)

Settings can also be given as environment variables (LARP_GAME_DIR, LARP_DATA_DIR,
LARP_CACHE_DIR and the others in the project's docs); a variable that is set wins over
larp-folders.ini.

Credits: VIctory by Marvisak and its contributors; larp by its author; Darner by TrustNo1;
truekeys by FiveNine; Villain-FPV by Villain-GH (licenses\Villain-FPV-CREDITS.md); bandaid by dasidk;
vodka by skuza-oss; larp-more-better; eipastel and zeldapkmn (larp-RT) for the lamps' shadows
above Low; Z-ROX; the forks named in the project's docs/topics/upstream.md. Made with Claude Code.
