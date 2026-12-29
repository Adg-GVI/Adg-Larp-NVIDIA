//! C3LIVE: the live line as an add-on of the layer (docs/topics/addons.md, live.md).

use std::path::PathBuf;

use larp_addon::{Addon, Icon, Info, Title, Tone};
use larp_gpu::livefeed::{self, Feed};

use crate::page::{Page, VARIABLE};
use crate::watch::Watch;

/// The info file of a run made to be driven; it asks for the line whatever the switch says.
const FILE: &str = "LARP_LIVE";
/// Such a run ends once nobody has asked anything for so many seconds, or never at 0: a run that ends by itself and may be
/// looked at meanwhile (`Run.ps1 -Live`).
const IDLE: &str = "LARP_LIVE_IDLE";
const IDLE_S: u64 = 600;

fn idle_s() -> u64 {
    std::env::var(IDLE).ok().and_then(|v| v.trim().parse().ok()).unwrap_or(IDLE_S)
}

static INFO: Info = Info {
    id: "live",
    name: "Live line",
    line: "A program on this PC can watch and play the game while it runs, for testing",
    about: "Opens a line on this PC, for nothing outside it, through which a test program gets the game's pictures, where \
            everything stands and what was measured, and can hold a pad and use the mod menu's functions. For finding faults \
            at the very spot where they show. Leave it off to play.",
    icon: Icon::Flask,
    on: false,
    env: None,
    live: false,
    builds: &[],
};

static PORT: std::sync::OnceLock<u16> = std::sync::OnceLock::new();

pub struct Live;

fn asked() -> Option<PathBuf> {
    std::env::var_os(FILE).filter(|v| !v.is_empty()).map(PathBuf::from)
}

impl Addon for Live {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn forced(&self) -> Option<String> {
        asked().map(|_| FILE.into())
    }

    unsafe fn install(&self, title: &Title<'_>) -> Result<(), String> {
        // SAFETY: a page is atomic numbers alone: all zero is one, before it is said to be one.
        let page: &'static Page = Box::leak(unsafe { Box::<Page>::new_zeroed().assume_init() });
        page.made();
        // SAFETY: Windows keeps the variables under a lock of its own, and none of the title's code runs yet.
        unsafe { std::env::set_var(VARIABLE, format!("{:#x}", std::ptr::from_ref(page) as usize)) };
        let watch: &'static Watch = Box::leak(Box::new(Watch::new(page)));
        // (The player's own play is never ended for them.)
        let (info, idle_s) = asked().map_or_else(|| (title.data.join("live").join("live.json"), 0), |file| (file, idle_s()));
        let port = crate::serve::start(page, watch, &info, idle_s)?;
        livefeed::set_feed(Feed { every: 1, width: 640, interface: true });
        livefeed::start(watch);
        let _ = PORT.set(port);
        tracing::info!(port, info = %info.display(), "live: the line is open (this PC alone)");
        println!("live           ready (port {port}, this PC alone)");
        Ok(())
    }

    fn status(&self) -> Option<(String, Tone)> {
        PORT.get().map(|port| (format!("Open on port {port}"), Tone::Accent))
    }
}
