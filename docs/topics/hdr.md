# HDR output (C3HDR)

## The vertical grade before output

The composite `7c649c422f6208e4` joins two linear colour ramps. In the unshifted case the shader
spreads the slope difference over 1/16 of picture height on each side of the join. The adjustment
and its slope both vanish at the edges. Shifted grades, edge joins and the horizontal grade keep
the title's calculation. No additional texture reads. Define `C3HUNT_STOCK_GRADIENT` for a live
comparison. This concerns the shared composite. HDR output was not measured in these comparisons.

At pitch 88° in heavy rain in c3hunt68, the rebuilt shader, stock override and rebuilt shader
gave broad peak slope changes 0.89/2.22/0.89% at 14:05 and 0.75/1.19/0.76% at noon. For each
take average four 1100-wide pictures. Across columns 38–97% take the median second difference
four rows apart, then the absolute peak within 48.8–53.2% height. This narrow measure was
0.33/1.17/0.33 and 0.33/0.50/0.33 levels respectively. The draw averaged 0.1056–0.1087 ms
against 0.1051–0.1053 ms for the original over 71–75 frames per take.

## Output settings

How larp presents the title in HDR10, and how the title asks for HDR. Off by default. Addresses
are the image's (base 0x140000000). Code: `larp-gpu` `hdr.rs`, `larp-hle` `modules/display.rs`
and `settings.rs`, `larp-game` `settings.rs`.

## The setting

- `hdr` on the F10 menu's Picture page and in `settings.ini` (`[picture]`), `off` (default) or
  `on`; `LARP_HDR=0|1` wins over the file. The title asks once, at its start, so a change takes
  effect at the next start (the menu offers Apply and restart).
- On takes effect only where Windows' HDR is on for the primary monitor (DXGI's output colour
  space is G2084). Otherwise the run is SDR, as with the setting off, and the log says why.
- The menu says beside the list, under "This run", how this run stands: "HDR10 on <display> (up to
  N nits)" or "SDR; HDR <reason>".
- With the setting off nothing changes: the title is told "disabled", gives colour space 0, and
  larp never calls `SetColorSpace1`.
- `LARP_HDR_FORCE=1` (for tests, with the setting on): the title is told so on any display, as one of
  1000 nits, so its HDR rendering runs where Windows' HDR is off. The swap chain is HDR10 then and
  Windows shows it in SDR (clipped whites): judge by recorded passes, not by the window.

## How the title selects HDR (read in Ghidra)

- Its display object (constructor image+0x5a38870, made by a static initialiser, stored at
  image+0x75ddc00) calls `XDisplayTryEnableHdrMode(PreferHdr, &info)` (image+0x5a38910 through
  image+0x55dcdfc). On `Enabled` (1) it sets flag 4 at +0x268 of its output entry, keeps the info's
  three luminances at +0x274, and lists each of its five display modes in three formats:
  R8G8B8A8_UNORM, R10G10B10A2_UNORM and R16G16B16A16_FLOAT (only R8G8B8A8 otherwise).
- image+0x120140 answers "is this output HDR" (flag 4). About 40 callers read it.
- The frame end (image+0x24846d0) gives every present the game plane's colour space: 12
  (`DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020`, HDR10: PQ, BT.2020) when the output is HDR,
  else 0 (sRGB). With two planes it puts the interface plane first under HDR. The submit thread
  copies the colour space into `PresentX`'s plane parameters (+0x28; image+0x24822d0).
- The settings menu's condition (image+0x2243190, cases 0x10 to 0x12) reads the settings block's
  `hdr` at +0x470 together with "is this output HDR".
- The title's HDR settings (`graphics` in settings.xml): `hdr`, `hdrIntensity`,
  `hdrPeakBrightnessUIDefaultNits` (600), `hdrPeakBrightnessGameDefaultNits` (1000),
  `hdrPeakBrightnessManuallyChanged`, `hdrPeakBrightness` (1000), `hdrBlackLevels` (50) and
  `hdrFilmicMode`. The parser's member table is at image+0x6c36ab3. Their block offsets
  (`larp_game::settings::HDR_FIELDS`, +0x470 to +0x48c) follow from that order, the part's table
  pointer and version words at +0x460, and `gamma` at +0x490.
- Its levels, `u32` nits of its own: paper white at image+0x9162c5c (300) and peak at
  image+0x9162c68 (1000), worked out from `hdrIntensity`, `hdrPeakBrightness` and `hdrBlackLevels`
  (image+0x25f3140; paper white from 70 to 1200). larp reads the two words
  (`hdr::levels_at`, `larp-game` `SettingsManager.hdr_levels`).

## The title's passes under HDR (recorded, run c3hdr5b)

| Pass | What it writes |
|---|---|
| composite (`PS_Composite`, 7c649c422f6208e4) | R11G11B10_FLOAT: linear light in ACEScg's primaries (AP1), 1 as one of its nits (968 at most, peak 1000) |
| the interface laid over it (6cf64d35bc433830) | the same format |
| `PS_BlitHDRACES` (76cf21306691cd0c) | the back buffer, R10G10B10A2: times 0.6444, AP1 to BT.2020, PQ |

- The primaries and the scale are fitted on 109,604 saturated pixels of the last pass's input and
  output: the matrix is AP1's to BT.2020 (Bradford) to 0.0003 in every element; BT.709's would be 0.40
  off, BT.2020's 0.03. The scale is a constant of the pass (0.64453); where the title gets it is not read.
- In SDR the composite pass writes a display's values into R10G10B10A2.

## What larp does

- **The answer** (`hdr::try_enable`): `Enabled` with the display's minimum, peak and full-frame
  luminance (from `IDXGIOutput6::GetDesc1`; 1000 nits if the display reports none) when the
  setting is on and the display is in HDR; else `Disabled`. Log: "HDR: on: the title is told its
  display is in HDR" with the display and nits, or "HDR: <reason>; the title renders SDR".
- **The title's `hdr` field**: with HDR on for the run, +0x470 is set to 1 in every settings block
  the title applies, as on a console with an HDR TV (the parser's default is on). At the first
  apply the log names the title's HDR fields ("settings: the title's HDR fields: ..."). Those
  values must match the run's settings.xml, which checks the offsets.
- **The swap chain** (`hdr::apply`, called on each present in `Host::present`): the colour space
  the title gives the picture's plane is set with `SetColorSpace1` when it changes, and again
  after a resize. It is set only where the swap chain's format carries it: PQ needs
  R10G10B10A2, linear needs R16G16B16A16_FLOAT. The swap chain follows the title's back buffer
  format (`swap_format`). Log: "swap chain: colour space set" with the colour space, its name and
  the format. A mismatch logs a warning once.
- **Planes**: under HDR, the plane with colour space 12 is the picture and the others are laid
  over it in their order (`queue.rs` `present`). The interface plane is blended as it is, with
  no conversion to PQ (unverified; a Series X run gives one plane).
- **Frame generation**: FSR's takes HDR10 pictures as PQ with the display's range (`fsrfg.rs`).
  DLSS-G gets the swap chain as it is.
- **Not converted to PQ**: larp's own drawing on the back buffer (the F9 panel, `planes`), which
  look dimmer in HDR. The picture meters assume SDR values.
- **DLSS 5** works on an SDR rendition of the HDR picture, and the original's gain map goes on what
  comes back ("DLSS 5 on an HDR picture" below).

## DLSS 5 on an HDR picture (C3HDR5)

The model ([core3-additions.md](core3-additions.md) "DLSS 5 (C3DLSS5)") takes SDR values, and the title's HDR picture is
light: linear, in AP1, 1 as one of its nits, in R11G11B10_FLOAT (above). As in libultrahdr (ISO 21496-1), but per
pixel in our own two passes, in full float, with no JPEG and no smaller map:

- **`encode`:** the light goes to BT.709 in the title's own paper white. The gain is the brightest channel over
  its tone-mapped value: 1 up to half of paper white, then extended Reinhard up to 1 at the title's peak.
  Light / gain, in sRGB, is the SDR rendition the model is shown.
- **`decode`:** the model's change to the rendition (its output less what it was shown, both linear) times the
  original picture's gain is added to the original light. So where the model changed nothing the picture is exactly
  the title's, colours outside BT.709 included, and a highlight keeps its height.
- **The format's steps:** R11G11B10_FLOAT has six and five bits. The pass rounds by chance in proportion (a fixed
  pattern), so that a change smaller than a step is there on average.
- **By format, under HDR:** R11G11B10_FLOAT and 16- or 32-bit floats run so. Any other format is left as it is, with
  one WARN: the title has shown none.
- **Log:** "DLSS 5: the HDR picture it worked on, ..." with `coding`, `white_nits`, `peak_nits`,
  `above_white_percent`, `brightest_nits`, `mean_nits_before` and `mean_nits_after`. `level` beside it is the
  rendition's mean.
- **In the game** (measured: c3hdr5d under `LARP_HDR_FORCE=1`, c3hdr5e in SDR; Jason's living room at noon, one fixed
  view, model C, frame generation off): 1200 evaluations and more in each, none failed.

  | | HDR | SDR |
  |---|---|---|
  | mean level the model sees | 0.307 | 0.326 |
  | how far it moves the shown picture | 1.25 % | 1.25 % |
  | mean light after it, by blocks | -2.8 % | -2.7 to -3.6 % |
  | shadows / bright parts | +2 to 3 % / -4 to 5 % | +1 to 4 % / -4 to 6 % |

  The rendition and the title's own SDR picture agree by blocks of 40 pixels with a correlation of 0.999. 5 % of the
  picture lay above paper white, up to 968 nits. Before the unit and the primaries were known (c3hdr5b: 1 taken as 100
  nits, BT.709) the model was shown a level of 0.83 to 0.95. Not seen: a display in HDR.
- **Card test:** `dlss5::tests::an_hdr_picture_keeps_its_light_through_the_gain_map_on_the_card`: our two passes around a model of the
  test's own, in both float formats, black to 4000 nits. Unchanged, every pixel comes back bit for bit; darkened by a
  fifth, each is within a step of what the same arithmetic on the processor says, and within 0.06 % on average.

## Frame generation on it (C3HDR5)

All three generators work on the HDR10 back buffer, behind the title's last pass, with DLSS 5 on (measured under
`LARP_HDR_FORCE=1`, 2x, 20 frames of the title a second, Jason's house at noon; no display in HDR):

| | DLSS | FSR | XeSS |
|---|---|---|---|
| normal play (c3hdr5i): generated to the title's frames, a second | 20.3 to 20.3 | 21.0 to 21.0 | 21.0 to 21.0 |
| failed; status | 0.00; 0x0, 2 shown a present | 0.00; none shown late | 0.00; missed 0, XeLL refused 0 |
| light of its generated frames alone, against the title's own | 0.993 to 0.999 | 0.994 to 1.003 | 0.992 to 0.998 |
| the same, bright parts | 1.001 to 1.003 | 1.001 to 1.005 | 1.001 to 1.003 |

- The last two rows are c3hdr5f's and c3hdr5g's (its last turn), with `LARP_ONLY_GENERATED=1` at one fixed view. The title's own
  frames vary there by 0.991 to 1.013 among themselves. In c3hdr5g's earlier turns both varied more: FSR 0.980 to 1.040, the
  title's own 0.971 to 1.016.
- DLSS 5 ran once in every frame of the world, with none failed, under each.
- **The swap chain.** XeSS has one of its own, so a change to or from it makes a new one, which begins in DXGI's own colour space.
  `Host::present` sets HDR10 on every new one, also on one made after a present that could make none. The log shows "colour
  space set colour_space=12" behind each "swap chain: presenting to a window" (c3hdr5i: 5 of 5).
- **FSR** is told PQ and the display's nits (`transfer`, `luminance`). It uses them to weigh and compare; its frame stays in PQ.
- FSR doubles the minimap's icons in some generated frames while the map turns, in SDR alike (c3hdr5h): the share of steep edges
  in it falls from 0.272 to 0.230 under HDR, from 0.242 to 0.199 in SDR. None in DLSS's 6 pictures; in XeSS's 9 only the player's arrow, once.

## Runs

- c3hdr-off (setting off): "HDR: off (the setting)"; swap chain format 28 (R8G8B8A8) as before;
  no colour space call; error section empty (the world was not reached in 150 s).
- c3hdr-off3 (off, trainer linked, in the world from 75 s): the same lines; WARN kinds are
  "long frame" (64, as in story-jason before this change) and "window: not in front" (1).
- The HDR fields line in every run: `hdr=0 hdrIntensity=50 hdrPeakBrightnessUIDefaultNits=600
  hdrPeakBrightnessGameDefaultNits=1000 hdrPeakBrightnessManuallyChanged=0 hdrPeakBrightness=1000
  hdrBlackLevels=50 hdrFilmicMode=1 gamma=15`. That is the run's settings.xml value for value, so
  the offsets are right.
- c3hdr-on (`LARP_HDR=1`): "HDR: asked for, but \\.\DISPLAY2 is not in HDR (its colour space is
  0 ...)". Windows' HDR is off on this PC's primary monitor, so the title was told "disabled"
  and the run was SDR.
- c3hdr5b, c3hdr5c, c3hdr5d (`LARP_HDR=1`, `LARP_HDR_FORCE=1`): "HDR: on", `hdr=1` in the title's fields,
  "swap chain: colour space set colour_space=12 ... format=24"; the title renders HDR (above). So c3hdr5f, g and i. Not
  seen yet: the picture on a display in HDR. That needs a run with Windows' HDR on.

## Tests

- `hdr::tests` (larp-gpu): the answer (off, not in HDR, on with luminances, taken for HDR), the
  title's levels within its ranges, the colour space
  against the format, `ModeInfo`'s 12 bytes, and on the card
  `a_ten_bit_swap_chain_takes_hdr10_and_presents_on_the_card`: a 10-bit composition swap chain
  takes HDR10 through `apply` and presents a PQ frame (`--test-threads 1`).
