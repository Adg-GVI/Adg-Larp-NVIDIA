# XeSS frame generation (`xess.rs`, `dlssfg.rs` `xess_frame`)

- `frame_generator = xess` (menu: Picture, Frame generator; `LARP_FRAME_GENERATOR=xess`): Intel's
  XeSS-FG. Never chosen by itself: the default stays DLSS, else FSR. **At most 2x on this card**:
  Intel's library offers one generated frame on cards not Intel's (measured, `xess_is_offered_on_the_card`; its developer guide,
  "Requirements": "On non-Intel GPUs the maximum number of generated frames is one"; 3.0.2 is its newest, 2026-12-25).
- **The menu offers what the chosen generator makes** (the user, 2026-12-25; `settings/menu/options.rs` `offered`, by
  `dlssfg::most_of`, the limit the generation itself keeps to): with XeSS, and with FSR, "Frame generation" goes round its default,
  off and 2x; with DLSS all up to 4x. A generator picked and not applied yet counts. A 3x of the file's shows as "2x (XeSS's most)" and
  stays in the file, so DLSS has it again. (test `with_xess_the_frame_generation_offers_off_and_2x`; run c3xe2xb)
- **What it is made of.** Intel's `libxess_fg.dll` 1.3.1 and `libxell.dll` 1.3.2, signed and unmodified
  (`LARP_XESS_PATH`, `<deps>\xess-sdk-3.0.2\bin`), called by function pointer from the
  layer. It began from github.com/sdli1995/dlssg_for_sm86, whose `Engine=XeSS` runs shaders and
  weights taken out of that library behind a replaced `version.dll`: it publishes no source, and Intel's
  licence forbids taking the library apart or changing it. So its patched 3x and 4x are not here.
- **The swap chain is XeSS-FG's.** It takes the window's and gives a proxy whose Present shows the
  generated frame and the title's. `Host::present` asks `xess_wanted` each present and, on a change, waits for
  presents and card, lets every holder go (`let_go_of_swap_chain`) and makes the other kind. With
  XeSS: the native factory, not Streamline's proxy; the graphics queue, not `picpace`'s (XeSS paces). 8-bit
  and HDR10 pictures; half floats are refused (a WARN).
- **Latency goes to XeLL**, without which it does not run: `reflex.rs` `Backend::Xell` (Reflex's marker
  kinds), Reflex off meanwhile.
- **Numbers** (C3XELL, `xess::id`): XeLL takes a sleep only with the number after the last one's, and
  XeSS-FG's present carries the same number. `reflex.rs`'s counter leaves gaps: a present no game tick made (the render
  thread's own drawing: loading screens, the black screen between a death and the new start) takes one too, and one out of order moves it on.
  So a tick's frame gets the next number at XeLL's sleep before it.
  - A present of no tick, and a frame begun before the change to XeSS, has none: neither library is
    told of it, and nothing is generated to it (`no_tick`, among `off`).
  - A tick that builds no frame leaves a gap, over which XeSS-FG shows no generated frame ("too few
    frames"): the frame after it is told to start anew (`xess::follows`, among `reset`).
- **Each frame**: switched on *before* its textures are tagged and its present numbered: what is given
  while it is off is not taken (the first present then says -14, the next generates nothing; card test); depth, vectors and the HUD-less picture
  copied on a list of ours; camera, jitter, vector scale; the present's number. A present without
  inputs has it off, as a menu.
- **Changing in play** takes about 0.4 s (c3xefg2: off to the new swap chain), during which the picture stands. DLSS
  goes on until XeSS is ready. Coming back, Streamline is told of the present's start again, which XeLL had been
  told (`reflex::take_back`; c3xefg2 said "Invalid backbuffer resource extent", c3xefg3 did not).
- **Switching on**, in two steps (C3OPEN):
  - The swap chain, behind the loading picture: the title names its frames' inputs when it makes its FidelityFX
    context (`dlssfg::inputs_named`; at every context, as it makes one anew at each change of its settings), about 40 s
    before the first world frame. The pipelines then compile beside the frames (`xess::warmed`; 11 s the first time in
    the loaded game, c3xefg1), and the next present makes the swap chain (`dlssfg::xess_flags`; once more if the
    frames' own inputs ask for other flags).
  - The generating, once the frames are steady ([core3-additions.md](core3-additions.md) "Frame generation waits for
    steady frames"): until then it is off for every present (`held`), and one of a tick still carries its number.
    XeLL sleeps before the ticks from the swap chain on.
  - Made at the gate's opening instead, the swap chain came 2 to 3.5 s into the shown world at every start: a long
    frame of 674 to 773 ms (c3xell2, c3xell3, c3playcheck2, c3front4). Made early it came 43 s before the world, and the
    world's start had no long frame (c3open3).
  - FSR and XeSS need the inputs' copies made *before* they are on, or the gate never sees any
    (`dispatched` returned early while nothing was generated: FSR's gate could not open; from the code).
- **Lines**: "XeSS frame generation: running" every 10 s: `presents` = `generated` + `reset` + `off` +
  `missed`, by what the library says each Present showed, not by what was asked; `missed` above 0 also gives a
  WARN with its reason. `no_tick` and `held` (above) are among `off`; a present can be both. On the loading screens
  `presents` = `off` = `held`. `xell_sleeps`, `xell_refused`: XeLL's sleeps, and calls it refused (0 is right).
  A failure 8 frames in a row gives it up: the plain swap chain comes back.
- **Debugging**: `LARP_FRAME_GENERATOR_TURNS=15:1,3` changes generators every 15 s (1 DLSS, 2 FSR, 3 XeSS, 0 none);
  `LARP_ONLY_GENERATED=1` shows only the generated frames of any of the three; `LARP_XESS_DEBUG=1` those of XeSS, `2` marks them.
- **Card tests** (`xess_tests.rs`, a window of their own): every steady present shows two; the window goes to a
  plain swap chain and back, twice; XeLL takes every tick's call whatever is presented between them (it fails with the
  counter's own numbers); the swap chain is there before the first inputs, shows one each while it is off and two after,
  on the same swap chain (written to fail with the swap chain behind the gate; the test holds those frames itself: that
  the gate holds them is shown by a run, c3open3: 17 presents with inputs held, then generating from the gate's opening); with only generated frames shown the screen has a scene moving
  12 px a frame exactly half way (462 px of 456 and 468, 0.00 levels off).
