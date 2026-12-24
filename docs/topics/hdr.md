# HDR output (C3HDR)

How larp presents the title in HDR10, and how the title asks for HDR. Off by default. Addresses
are the image's (base 0x140000000). Code: `larp-gpu` `hdr.rs`, `larp-hle` `modules/display.rs`
and `settings.rs`, `larp-game` `settings.rs`.

## The setting

- `hdr` on the F10 menu's Picture page and in `settings.ini` (`[picture]`), `off` (default) or
  `on`; `LARP_HDR=0|1` wins over the file. The title asks once, at its start, so a change takes
  effect at the next start (the menu offers Apply and restart).
- On takes effect only where Windows' HDR is on for the primary monitor (DXGI's output colour
  space is G2084). Otherwise the run is SDR, as with the setting off, and the log says why.
- The menu line says how this run stands: "This run: HDR10 on <display> (up to N nits)" or
  "This run: SDR; HDR <reason>".
- With the setting off nothing changes: the title is told "disabled", gives colour space 0, and
  larp never calls `SetColorSpace1`.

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
- Not read: which back buffer format the title picks under HDR, and how its tone map (the
  composite pass) uses the luminances and these settings. The run's log names the format.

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
  look dimmer in HDR. The picture meters assume SDR values; DLSS 5 converts there and back (card test only).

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
  and the run was SDR. Not seen yet: the title under HDR (its back buffer format, the colour
  space set on the swap chain, the picture). That needs a run with Windows' HDR on.

## Tests

- `hdr::tests` (larp-gpu): the answer (off, not in HDR, on with luminances), the colour space
  against the format, `ModeInfo`'s 12 bytes, and on the card
  `a_ten_bit_swap_chain_takes_hdr10_and_presents_on_the_card`: a 10-bit composition swap chain
  takes HDR10 through `apply` and presents a PQ frame (`--test-threads 1`).
