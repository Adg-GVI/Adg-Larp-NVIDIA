//! CGBJ C3NORT: with the title's ray tracing off (`larp_gpu::nort`) and `LARP_TITLE_NO_RT=1`, the
//! title is told that its ray-tracing scene is not ready, so it takes its own paths without ray
//! tracing where it has them (`docs/topics/ray-tracing-off.md` "The title's own paths without ray
//! tracing"). Not by default: in run c3nort3 those paths left everything out of the sun's light
//! nearly black (dark pixels 13.8 % against 0.9 % with the set's stand-ins).
//!
//! `rt_scene_ready(index) -> bool` (image 0x144fd8550) answers whether the title's ray-tracing
//! scene manager (0x148527dc8) has scene `index` and something to trace (+0x9c, +0xac, or
//! `*(+0xd8)+0x114`). The title asks it per dispatch, every frame: its indirect light (the
//! deferred gather's fallback pass, the probe and irradiance cache gathers' passes without
//! traces), its shadow mask clear and other ray-traced effects branch on it. Without host ray
//! tracing larp builds no structure, yet the title's manager still has its scene, so the title
//! keeps choosing the traced passes; this makes the answer false from the start.

/// The function's offset in the image.
const READY_FN: usize = 0x4fd_8550;
/// Its first two instructions (`mov edx, ecx; mov rcx, [rip+0x354f86f]`), compared before the write.
const HEAD: [u8; 9] = [0x89, 0xca, 0x48, 0x8b, 0x0d, 0x6f, 0xf8, 0x54, 0x03];
/// `xor eax, eax; ret`, the rest `int3`.
const NOT_READY: [u8; 9] = [0x31, 0xc0, 0xc3, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc];

/// Patches the function to answer false when ray tracing is off and `LARP_TITLE_NO_RT=1`. Before
/// the title runs.
pub fn install(base: usize) {
    if !larp_gpu::nort::off() || std::env::var_os("LARP_TITLE_NO_RT").is_none_or(|v| v != "1") {
        return;
    }
    // SAFETY: the title's code, not running yet; its bytes are compared first.
    match unsafe { larp_loader::patch(base + READY_FN, &HEAD, &NOT_READY) } {
        Ok(()) => tracing::info!(
            "ray tracing off: the title's ray-tracing scene answers not ready (0x144fd8550): \
             it takes its own passes without ray tracing where it has them"
        ),
        Err(e) => tracing::warn!(error = ?e, "ray tracing off: the title's scene check is not the retail build's; left as it is"),
    }
}
