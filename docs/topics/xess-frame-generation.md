# XeSS frame generation (`xess.rs`, `dlssfg.rs` `xess_frame`)

- `frame_generator = xess` (menu: Picture, Frame generator; `LARP_FRAME_GENERATOR=xess`): Intel's
  XeSS-FG. Never chosen by itself: the default stays DLSS, else FSR. **At most 2x on this card**:
  Intel's library offers one generated frame on cards not Intel's (measured, `xess_is_offered_on_the_card`).
- **What it is made of.** Intel's `libxess_fg.dll` 1.3.1 and `libxell.dll` 1.3.2, signed and unmodified
  (`LARP_XESS_PATH`, `E:\CGBJ-deps\xess-sdk-3.0.2\bin`), called by function pointer from the
  layer. It began from github.com/sdli1995/dlssg_for_sm86, whose `Engine=XeSS` runs shaders and
  weights taken out of that library behind a replaced `version.dll`: it publishes no source, and Intel's
  licence forbids taking the library apart or changing it. So its patched 3x and 4x are not here.
- **The swap chain is XeSS-FG's.** It takes the window's and gives a proxy whose Present shows the
  generated frame and the title's. `Host::present` asks `xess_wanted` each present and, on a change, waits for
  presents and card, lets every holder go (`let_go_of_swap_chain`) and makes the other kind. With
  XeSS: the native factory, not Streamline's proxy; the graphics queue, not `picpace`'s (XeSS paces). 8-bit
  and HDR10 pictures; half floats are refused (a WARN).
- **Latency goes to XeLL**, without which it does not run: `reflex.rs` `Backend::Xell` (same frame
  numbers and marker kinds), Reflex off meanwhile. Frames begun before the change are left out (`xess::seen`).
- **Each frame**: switched on *before* its textures are tagged and its present numbered: what is given
  while it is off is not taken (the first present then says -14, the next generates nothing; card test); depth, vectors and the HUD-less picture
  copied on a list of ours; camera, jitter, vector scale; the present's number. A present without
  inputs has it off, as a menu.
- **Changing in play** takes about 0.4 s (c3xefg2: off to the new swap chain), during which the picture stands. DLSS
  goes on until XeSS is ready. Coming back, Streamline is told of the present's start again, which XeLL had been
  told (`reflex::take_back`; c3xefg2 said "Invalid backbuffer resource extent", c3xefg3 did not).
- **Switching on**: its pipelines compile beside the frames (`xess::warmed`; 11 s the first time in the
  loaded game, c3xefg1), then the steady gate
  ([core3-additions.md](core3-additions.md) "Frame generation waits for steady frames").
  FSR and XeSS need the inputs' copies made *before* they are on, or the gate never sees any
  (`dispatched` returned early while nothing was generated: FSR's gate could not open; from the code).
- **Lines**: "XeSS frame generation: running" every 10 s: `presents` = `generated` + `reset` + `off` +
  `missed`, by what the library says each Present showed, not by what was asked; `missed` above 0 also gives a
  WARN with its reason. A failure 8 frames in a row gives it up: the plain swap chain comes back.
- **Debugging**: `LARP_FRAME_GENERATOR_TURNS=15:1,3` changes generators every 15 s (1 DLSS, 2 FSR, 3 XeSS);
  `LARP_XESS_DEBUG=1` shows only generated frames, `2` marks them.
- **Card tests** (`xess_tests.rs`, a window of their own): every steady present shows two; the window goes to a
  plain swap chain and back, twice; with only generated frames shown the screen has a scene moving
  12 px a frame exactly half way (462 px of 456 and 468, 0.00 levels off).
