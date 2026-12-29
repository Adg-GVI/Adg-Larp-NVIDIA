//! C3MENU3: the layer's own interface (docs/topics/ui.md).
//!
//! A scene (the F10 menu, the F3 stats, a panel) is a function that fills a [`Draw`]: rounded boxes, soft shadows,
//! rings, lines, filled graphs, text and icons, in pixels of the picture it is made for. `larp_gpu::overlay::ui`
//! uploads the list when it changed and draws it with one instanced draw; [`soft`] draws the same list on the CPU by
//! the same formulas, for the tests' pictures. Nothing here knows of the card or of the game.
//!
//! Text is drawn from the outlines of Windows' own fonts (Bahnschrift for figures and headings, Segoe UI for the
//! rest), rasterised here at the exact size asked for: no font file is in the repository and nothing is stretched.

pub mod draw;
pub mod icon;
pub mod menu;
pub mod mods;
pub mod parts;
pub mod raster;
pub mod soft;
pub mod stats;
pub mod text;
pub mod theme;

pub use draw::{Draw, Fill, Prim, Rect};
pub use icon::Icon;
pub use text::{Face, Style};
pub use theme::Color;

/// The guide's example, compiled and run with the tests.
#[cfg(doctest)]
#[doc = include_str!("../../../docs/topics/design.md")]
struct Guide;
