//! CGBJ C3FPV: `larp-fpv` (first person, driving camera, mirrors, gauges, manual gears) joined to
//! larp: put in at the start, its pixels laid over the frames, the keyboard's pedals routed through
//! its gearbox. The pads and keys go through it in `modules::vinput::gameinput`.
//! docs/topics/fpv.md.

/// Whether it is in this run (`VICTORY_FPV=0`: not). Needs our own input.
fn on() -> bool {
    std::env::var("VICTORY_FPV").map_or(true, |v| v.trim() != "0") && crate::modules::vinput::ours()
}

/// Puts it into the title's image at `base`, whose executable is `hash`.
///
/// # Safety
/// The title is mapped at `base` and none of its code runs yet.
pub unsafe fn install(hash: &str, base: usize) {
    if !on() {
        tracing::info!("fpv: not in this run (VICTORY_FPV=0, or larp's own input)");
        return;
    }
    if hash != crate::mouselook::BUILD {
        tracing::warn!("fpv: not in this run: another build of the title");
        return;
    }
    let Some(data) = crate::modules::vinput::glue::settings::data_dir() else {
        tracing::warn!("fpv: not in this run: no data folder");
        return;
    };
    // SAFETY: the caller's promise.
    unsafe { larp_fpv::install(base, &data) };
    larp_controls::pedals::set_route(larp_fpv::route_keys);
    larp_gpu::overlay::canvas::set_source(|width, height, show| {
        larp_fpv::draw(width, height, &mut |frame, nits| {
            let [x0, y0, x1, y1] = frame.drawn;
            show(larp_gpu::overlay::canvas::Canvas {
                at: [frame.x + x0, frame.y + y0],
                size: [x1.saturating_sub(x0), y1.saturating_sub(y0)],
                from: [x0, y0],
                stride: frame.w,
                rgba: frame.rgba,
                changed: frame.changed,
                nits,
            });
        });
    });
}
