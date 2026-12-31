//! C3LIVE: the requests only a dev build answers (docs/topics/live.md "The dev build"): the monitors and their events, and
//! what pins a fault: programs left out or with other code, the card's and the processor's time, the memory, a frame's
//! targets, an option set while the game runs.

use std::path::Path;

use larp_gpu::ask;
use larp_gpu::livefeed::film;

use crate::monitors::line;
use crate::serve::{Answer, number, pictures};
use crate::watch::Watch;

/// `None`: not one of these.
pub fn request(watch: &Watch, op: &str, rest: &str) -> Option<Answer> {
    let mut words = rest.split_whitespace();
    let text = |text: String| Ok((text, Vec::new()));
    Some(match op {
        // The monitors: how they stand, after what is asked (`grain off; flicker floor=20`).
        "watch" => watch.monitors().set(rest).and_then(text),
        // What was seen after event `after`, a line each.
        "events" => number::<u64>(&mut words, "the event").and_then(|after| {
            text(watch.monitors().events.iter().filter(|e| e.id > after).map(line).collect::<Vec<_>>().join("\n"))
        }),
        // One with its pictures.
        "event" => number::<u64>(&mut words, "the event").and_then(|id| {
            let of = watch.monitors().events.iter().find(|e| e.id == id).map(|e| (line(e), e.pictures.clone()));
            let (line, of) = of.ok_or_else(|| format!("no event {id}"))?;
            let (text, bytes) = pictures(&watch.with_rows(of));
            Ok((format!("{line}\n{text}"), bytes))
        }),
        // Programs left out from here on; the calls the ones before took.
        "leave" => ask::leave_out(rest).and_then(|took| text(took.to_string())),
        // Compiled code in the place of a program's: `put compute <hash> <file>`, `put compute <hash> off`; alone: how often it
        // was set and how many pipelines were refused; `put counts`: that, and a line for each program with other code.
        "put" => (|| -> Answer {
            let (stage, hash) = (words.next(), words.next());
            let (Some(stage), Some(hash)) = (stage, hash) else {
                let (set, refused) = ask::put_counts();
                let each = if stage == Some("counts") { ask::put_each() } else { Vec::new() };
                let each = each.iter().map(|(hash, [set, refused, making, variant])| format!("\n{hash} set {set} refused {refused} making {making} variant {variant}"));
                return text(format!("set {set} refused {refused}{}", each.collect::<String>()));
            };
            let file = rest.splitn(3, ' ').nth(2).map(str::trim).filter(|f| !f.is_empty()).ok_or("the file is missing (or off)")?;
            ask::put_in_place(stage, hash, (file != "off").then_some(Path::new(file)))?;
            text(String::new())
        })(),
        "programs" => text(ask::programs()),
        // A program's code into a folder: `code <hash> <folder>`; its stage.
        "code" => match rest.trim().split_once(' ') {
            Some((hash, folder)) => ask::save_code(hash, Path::new(folder.trim())).and_then(|stage| text(stage.into())),
            None => Err("the program and the folder".into()),
        },
        "card" => match rest.trim() {
            "on" | "off" => {
                ask::card_times(rest.trim() == "on");
                text(String::new())
            }
            _ => text(ask::take_card_times()),
        },
        "sample" => (|| -> Answer {
            let (ms, every): (u64, u64) = (number(&mut words, "the time")?, number(&mut words, "the microseconds between looks")?);
            let waits: Vec<String> = words.map(str::to_owned).collect();
            text(ask::sample(ms.min(60_000), every.clamp(500, 100_000), &waits))
        })(),
        "threads" => text(ask::threads()),
        "memory" => text(ask::memory()),
        "textures" => ask::textures().and_then(text),
        "heap" => larp_gpu::wcdemand::live_heap().and_then(text),
        // Every present into a file: `film start <most> <width> <left> <top> <right> <bottom> <hud|bare> <file>`; `film off`
        // ends it; alone: how it stands.
        "film" => match words.next() {
            Some("start") => (|| -> Answer {
                let (most, width): (u64, u32) = (number(&mut words, "how many")?, number(&mut words, "the width")?);
                let mut part = [0.0f32; 4];
                for v in &mut part {
                    *v = number(&mut words, "the part")?;
                }
                let interface = words.next() == Some("hud");
                // (The file last: its folders may have spaces.)
                let file = rest.splitn(9, ' ').nth(8).map(str::trim).filter(|f| !f.is_empty()).ok_or("the file is missing")?;
                film::start(film::Asked { most, part, width, interface, file: file.into() })?;
                text(film::stands())
            })(),
            Some("off") => text(film::stop()),
            _ => text(film::stands()),
        },
        "dump" => ask::dump(rest.trim().into()).and_then(|frame| text(frame.to_string())),
        "setting" => match rest.trim().split_once(char::is_whitespace) {
            Some((key, value)) => larp_hle::settings::set_now(key, value.trim()).and_then(text),
            None => text(larp_hle::settings::options_now()),
        },
        // C3HUNT: things with a light state and what it is, and places in the power grids by name (`roomlights.rs`).
        "lights" => larp_hle::roomlights::request(rest).and_then(text),
        // The title's clock quicker while it loads: `clock <least step, s> <for how long, s>`; 0: its own again.
        "clock" => (|| -> Answer {
            let (step, most): (f32, f32) = (number(&mut words, "the step")?, number(&mut words, "the time")?);
            larp_hle::gametime::least_step(step, most).and_then(text)
        })(),
        _ => return None,
    })
}
