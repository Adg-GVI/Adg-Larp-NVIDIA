# Replacement shaders without ray tracing (CGBJ C3NORT)

The second set of replacement shaders: the title's programs as they run with the F10 menu's **Ray
tracing off** (`ray_tracing` in `settings.ini`, `LARP_RAY_TRACING=0`). With it off the layer makes no
ray-tracing structures (`crates/larp-gpu/src/nort.rs`), and every program that would trace them runs
from this folder or not at all. The goal is a picture close to the title's with ray tracing, on cards
without RT cores, at a frame cost below the ray-traced one. Topic: `docs/topics/ray-tracing-off.md`.

Everything in `../replace/README.md` holds here (names, stages, bindings, the one rule), with these
differences:

- **Compiled to `target/shader-replace-nort/`**, by the same build step (`apps/larp/build.rs`); the
  release play carries and unpacks it as it does the first set. The layer finds it by
  `LARP_SHADER_REPLACE_NORT=<folder>`, else `shader-replace-nort` beside the executable or two
  folders up (`crates/larp-gpu/src/shader_replace.rs` "the set without ray tracing").
- **Used only with ray tracing off**, and then before the first set: a file here wins over the
  first set's file for the same program. With ray tracing on this folder is not read for any program.
- **No ray queries and no structure views.** A `.views` file beside a file here is refused. The
  layer takes out of the program's interface the structure views a substituted walk's translation
  declares (root SRVs `t248..t251 space1`, their user-data dwords, the instance arrays, positions'
  pool and counters), so a file here must not declare `RaytracingAccelerationStructure` or bind them.
- **Any of the title's programs may have a file here**, not only the trace programs: a pass that
  reads what the traces wrote (a denoiser, a temporal pass, the shading of traced hits) may be
  rewritten for the set without ray tracing too, when that gives a better picture or a cheaper frame
  with the stand-ins' output (the user, 2026-12-09). Such a file is used only with ray tracing off.
- A program that traces rays and has no file here has its dispatches dropped with ray tracing off;
  the log names each once: `ray tracing off: a program that traces rays has no replacement without
  ray tracing`. That line is the list of what is left to do.

## How a file here is made

Start from the program's file in `../replace/` (its comments say what each site traces and what
the code after it reads). Keep its code, and put in place of each site's ray query (`TraceRayInline`,
the `Proceed` loop, the committed getters) what stands in for it: the same outputs, with the meaning
the code after the site gives them. Say at the top of the file, for each site, what stands in and how
it differs from the traced result.

A pass with no file in `../replace/` (a consumer, a miss pass) starts from its translation turned
into HLSL, the way the first set's files were made:

- **The translation a run makes, not `larp translate`'s.** Offline, with no host heap, the translation
  puts the heap view at slot 1 and clamps nothing; a run puts it after the title's slots (606783 in a
  heap of 1,000,000) and clamps to 606782 and 999999 (`../replace/README.md` "Bindings"). Take the
  program from a run (`LARP_SHADER_SAVE`, or the run cache's entry with its PSV0). The miss passes
  made from the offline one read every constant by place from the wrong view (runs c3nort4-10).

1. Its console container from the play cache's created programs
   (`Cache\pipelines\created-shaders.bin`: `VICPSHD1`, then each container as a u32 length and its
   bytes; the program's hash is the first 16 hex digits of the container's BLAKE3).
2. Its translation: `LARP_SHADER_REPLACE=<the first set's folder> LARP_EMIT_DUMP=<folder> larp
   translate <hash>.compute.cdxil --list` writes it as `<...>_Cs.dxil` and prints its interface.
3. `E:\CGBJ-deps\dxil-spirv\build\dxil-spirv.exe <dxil> --output <spv>`, then
   `E:\CGBJ-deps\dxil-spirv\third_party\SPIRV-Cross\build\spirv-cross.exe <spv> --hlsl
   --shader-model 66 --output <hlsl>` (both built from their official sources, 2026-12-09).
4. Its bindings restored as the translation makes them (`../replace/README.md` "Bindings": the
   heap arrays as `ResourceDescriptorHeap` reads, t252/t253 as raw buffers, user data at b0).

| Effect | Programs (first set's names) | Stand-in |
|---|---|---|
| Laser shadows | LaserLightShadowRaytracing | a miss (done: `32ed072b9f845048`) |
| Sun and light shadows | RTShadowTrace32*, TraceShadowRays_*, RaytraceShadows_*, RTDistantShadowTrace*, IrradianceCache_ShadowTrace* | the title's shadow cascades and a screen-space march |
| Indirect light | ScreenProbes_TraceRays_*, Primary_GatherVBuffer*, IrradianceCache_GatherVBuffer*, GatherAlphaVBuffer*, DeferredGather_* | screen-space tracing against the depth pyramid, the last frame's light, sky and ambient |
| Reflections | RaytraceVBuffer_*, PPR_Raytrace | screen-space reflections, the reflection probes |
| Particle collision | CollisionRaytraced | the depth buffer |
