//! ESP & X-ray (Camera & screen > ESP & X-ray): marks NPCs, vehicles, props and pickups on screen,
//! through walls, and draws NPC skeletons. Drawn by its own overlay movie (`esp.gfx`, made by
//! `esp_movie.py` without Haxe); nothing in the world is changed.
//!
//! * `draw.rs`: projection with the rendered camera, boxes, clipping, the draw list (pure).
//! * `font.rs`: the stroke font the labels are drawn with (pure).
//! * `bones.rs`: the X-ray's bones by id, found at run time; how often skeletons are read (pure).
//! * `scene.rs`: one frame's drawing from the targets, the X-ray's fallback bone choice (pure).
//! * `options.rs`: the page's switches and how they are stored (pure).
//! * `page.rs`: the page, the per-frame task, reading the game.

pub mod bones;
pub mod draw;
mod font;
pub mod options;
mod page;
pub mod scene;

pub use page::{overlay_left, page, reset, restore, rows, selected, toggled, unload, DESCRIPTION, PAGE, TITLE};
