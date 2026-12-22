//! CGBJ C3FPV: the drawing calls Villain-FPV's gauges and menu are written against (its
//! `pengvin-mod` 0.2.3, GPL-3.0-or-later); `raster` serves them.

/// Borrowed UTF-8. No trailing NUL required.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Utf8 {
    pub data: *const u8,
    pub len: usize,
}

impl Utf8 {
    pub fn new(text: &str) -> Self {
        Self {
            data: text.as_ptr(),
            len: text.len(),
        }
    }

    /// # Safety
    /// The caller must lend readable storage until the returned reference expires.
    pub unsafe fn text(&self, limit: usize) -> Option<&str> {
        if self.len == 0 {
            return Some("");
        }
        if self.data.is_null() || self.len > limit {
            return None;
        }
        std::str::from_utf8(unsafe { std::slice::from_raw_parts(self.data, self.len) }).ok()
    }
}

pub type Shape = unsafe extern "C" fn(usize, f32, f32, f32, f32, f32, f32, f32, f32, f32);
pub type Outline = unsafe extern "C" fn(usize, f32, f32, f32, f32, f32, f32, f32, f32, f32, f32);

/// Indexed 2D triangle-mesh vertex in screen pixels with normalized UV and straight RGBA color.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MeshVertex {
    pub x: f32,
    pub y: f32,
    pub u: f32,
    pub v: f32,
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

/// Borrowed only during the render callback. All coordinates in output pixels,
/// colours straight RGBA in 0..1. The prefix matches VISE draw API v1.
#[repr(C)]
pub struct Overlay {
    pub size: u32,
    pub ctx: usize,
    pub width: f32,
    pub height: f32,
    /// x, y, width, height, RGBA, radius
    pub rect: Shape,
    /// x, y, width, height, RGBA, radius, thickness
    pub outline: Outline,
    /// x1, y1, x2, y2, RGBA, thickness
    pub line: Shape,
    /// x, y, text, scale, RGBA, alignment (0 left, 1 centre, 2 right)
    pub text: unsafe extern "C" fn(usize, f32, f32, Utf8, f32, f32, f32, f32, f32, i32),
    pub measure: unsafe extern "C" fn(usize, Utf8, f32, *mut f32, *mut f32),
    /// Absolute path, x, y, width, height and tint.
    pub image: unsafe extern "C" fn(usize, Utf8, f32, f32, f32, f32, f32, f32, f32, f32) -> i32,
    /// Intersected screen-space clip rectangle: x, y, width, height.
    pub push_clip: unsafe extern "C" fn(usize, f32, f32, f32, f32),
    pub pop_clip: unsafe extern "C" fn(usize),
    /// Streaming RGBA8 canvas: width, height -> nonzero handle on success, 0 on failure.
    pub canvas_create: unsafe extern "C" fn(usize, u32, u32) -> u32,
    /// id, rgba, byte_len, stride_bytes -> 1 on success, 0 on failure.
    pub canvas_update: unsafe extern "C" fn(usize, u32, *const u8, usize, u32) -> i32,
    /// id, x, y, width, height and RGBA tint -> 1 on success, 0 on failure.
    pub canvas_draw:
        unsafe extern "C" fn(usize, u32, f32, f32, f32, f32, f32, f32, f32, f32) -> i32,
    pub canvas_destroy: unsafe extern "C" fn(usize, u32),
    /// ABI 2.5. Additive-blended image (RGB overdrive 0..2, alpha 0..1).
    pub image_add: unsafe extern "C" fn(usize, Utf8, f32, f32, f32, f32, f32, f32, f32, f32) -> i32,
    /// ABI 2.5. Evict a cached image path so subsequent loads re-read disk.
    pub image_release: unsafe extern "C" fn(usize, Utf8) -> i32,
    /// ABI 2.5. Decode PNG/JPEG/BMP/GIF/WebP bytes under an arbitrary u64 key.
    pub image_load_memory:
        unsafe extern "C" fn(usize, u64, *const u8, usize, *mut u32, *mut u32) -> i32,
    /// ABI 2.5. Draw an in-memory image (additive != 0 enables RGB overdrive blending).
    pub image_draw_memory:
        unsafe extern "C" fn(usize, u64, f32, f32, f32, f32, f32, f32, f32, f32, i32) -> i32,
    /// ABI 2.5. Evict an in-memory decoded image by key.
    pub image_release_memory: unsafe extern "C" fn(usize, u64) -> i32,
    /// ABI 2.5. Update a sub-rectangle [x..x+w, y..y+h] of a streaming RGBA8 canvas.
    pub canvas_update_rect:
        unsafe extern "C" fn(usize, u32, u32, u32, u32, u32, *const u8, usize, u32) -> i32,
    /// ABI 2.5. Additive-blended canvas draw (RGB overdrive 0..2, alpha 0..1).
    pub canvas_draw_add:
        unsafe extern "C" fn(usize, u32, f32, f32, f32, f32, f32, f32, f32, f32) -> i32,
    /// ABI 2.5. Filled (thickness <= 0) or stroked circle: cx, cy, radius, RGBA, thickness.
    pub circle: unsafe extern "C" fn(usize, f32, f32, f32, f32, f32, f32, f32, f32),
    /// ABI 2.5. Filled triangle: x0, y0, x1, y1, x2, y2, RGBA.
    pub triangle: unsafe extern "C" fn(usize, f32, f32, f32, f32, f32, f32, f32, f32, f32, f32),
    /// ABI 2.5. 4-corner gradient rect: x, y, w, h, corners ([tl, tr, br, bl] straight RGBA).
    pub rect_gradient: unsafe extern "C" fn(usize, f32, f32, f32, f32, *const [f32; 4]),
    /// ABI 2.5. Indexed 2D triangle mesh (canvas_id == 0 for untextured vertex colors).
    pub draw_mesh: unsafe extern "C" fn(usize, u32, *const MeshVertex, usize, *const u32, usize),
}
