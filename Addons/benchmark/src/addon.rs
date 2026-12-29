//! C3MENU3: the benchmark as an add-on of the layer (docs/topics/addons.md, benchmark.md): put in at the start, asked
//! for on its page in the F10 menu ([`crate::page`]) or by `VICTORY_BENCH` at launch. Its host side, the timing and the
//! input held meanwhile, is `larp_hle::bench`.

use larp_addon::{About, Addon, Icon, Info, Press, Row, Title, Tone};
use larp_hle::bench::{self, Stands};

use crate::page;

pub(crate) static INFO: Info = Info {
    id: "benchmark",
    name: "Benchmark",
    line: "The same flight through ten places, timed frame by frame",
    about: "Flies the same path through the same places every time and times every frame, so two versions or two settings can be \
            compared. The world's clock and weather are held meanwhile and put back after.",
    icon: Icon::Gauge,
    on: true,
    env: None,
    live: false,
    // (The flight looks at the build itself, and says so in the line the bench scripts wait for.)
    builds: &[],
};

pub struct Benchmark;

impl Addon for Benchmark {
    fn info(&self) -> &'static Info {
        &INFO
    }

    /// A flight asked for at launch flies whatever the switch says; `VICTORY_AUTOSTART`'s presses end on the flight's word
    /// that the game is in play.
    fn forced(&self) -> Option<String> {
        let set = |name: &str, is: fn(&str) -> bool| std::env::var(name).is_ok_and(|v| is(v.trim()));
        if set("VICTORY_BENCH", |v| !v.is_empty()) {
            Some("VICTORY_BENCH".into())
        } else {
            set("VICTORY_AUTOSTART", |v| v == "1").then(|| "VICTORY_AUTOSTART".into())
        }
    }

    unsafe fn install(&self, title: &Title<'_>) -> Result<(), String> {
        // SAFETY: the caller's promise.
        match unsafe { crate::install(title.base, bench::benchmark_says) } {
            Ok(()) => {
                bench::set_available();
                println!("benchmark      ready (F10, Addons, Benchmark)");
                Ok(())
            }
            Err(e) => {
                println!("benchmark      not available: {e}");
                Err(e)
            }
        }
    }

    fn status(&self) -> Option<(String, Tone)> {
        match bench::stands() {
            Stands::Absent => None,
            Stands::SetupFirst => Some(("After the game's own setup".into(), Tone::Wait)),
            Stands::Waiting(_) => Some(("Starting".into(), Tone::Accent)),
            Stands::Flying(where_at) => Some((where_at, Tone::Accent)),
            Stands::Writing => Some(("Writing its result".into(), Tone::Wait)),
            Stands::Ready => Some(match bench::last_run().and_then(|r| r.avg_ms) {
                Some(ms) => (format!("Last run: {ms:.1} ms, {:.1} fps", 1000.0 / ms), Tone::Good),
                None => ("Ready".into(), Tone::Good),
            }),
        }
    }

    fn rows(&self) -> Vec<(Row, About)> {
        page::rows()
    }

    fn press(&self, row: usize, press: Press) -> Option<String> {
        page::press(row, press)
    }
}
