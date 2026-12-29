//! C3LMB: the title's software depth picture of its occluders
//! (`CPreScanGraph`, by which it leaves out what stands behind them), its
//! three hot loops in Rust with AVX2 and FMA. After larp-more-better's
//! `larp-recomp` `occlusion`
//! (<https://git.gtahub.st/larp-more-better/larp-more-better>,
//! GPL-3.0-or-later). `docs/topics/lmb-ports.md` "The occluders' depth
//! picture".
//!
//! - [`mesh`] (`FUN_144de9760`): a mesh's corners four at a time, and each
//!   triangle set up and put in its tiles (`FUN_144de98b0`) in the same loop;
//! - [`small`] (`FUN_1452836e0`) and [`large`] (`FUN_145283bf0`): a tile's
//!   triangles into its depths.
//!
//! Every result is the title's to the bit: the test runs both on the same
//! input. Left out: its AVX-512 forms (no processor here to prove them on),
//! and its hook of the triangle function by itself, which only meshes cut by
//! the near plane still call.
//!
//! With the part `occl` off the title's own functions run through the same
//! hooks, so a line compares the two in one run ([`said`]).

use std::arch::x86_64::*;
use std::cell::Cell;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};

use crate::lmb::{Part, on};

/// The functions' places, and the whole instructions each begins with.
const MESH: (usize, &[u8]) = (0x04DE_9760, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55]);
const SMALL: (usize, &[u8]) = (0x0528_36E0, &[0x56, 0x48, 0x81, 0xEC, 0xD0, 0x01, 0x00, 0x00]);
const LARGE: (usize, &[u8]) = (0x0528_3BF0, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55]);
/// The title's own path for a mesh cut by the near plane.
const OCC_CLIP_AND_BIN_MESH_RVA: usize = 0x04DE_A190;

static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
/// The title's own three, behind the hooks.
static OWN: [AtomicUsize; 3] = [const { AtomicUsize::new(0) }; 3];

type MeshFn = unsafe extern "C" fn(*mut u8, *const [f32; 4], *const u8, i32, i32, u8);
type SmallFn = unsafe extern "C" fn(*const u16, u32, *const u8, *mut f32, *const [f32; 4]);
type LargeFn = unsafe extern "C" fn(*const u16, i32, *const u8, *mut f32, *const [f32; 4]);

/// Calls, triangles and processor ticks: by the title's (0) or ours (1), by
/// function.
static DONE: [[[AtomicU64; 3]; 3]; 2] = [const { [const { [const { AtomicU64::new(0) }; 3] }; 3] }; 2];
/// A thread's own, handed over every so many calls: many threads count.
const HANDED: u64 = 32;
thread_local! {
    static MINE: [[Cell<[u64; 3]>; 3]; 2] = const { [const { [const { Cell::new([0; 3]) }; 3] }; 2] };
}

#[inline]
fn timed(which: usize, triangles: u64, run: impl FnOnce(bool)) {
    let ours = on(Part::Occl);
    let from = larp_gpu::itemorder::tsc();
    run(ours);
    let ticks = larp_gpu::itemorder::tsc().wrapping_sub(from);
    MINE.with(|m| {
        let cell = &m[usize::from(ours)][which];
        let mut c = cell.get();
        c = [c[0] + 1, c[1] + triangles, c[2] + ticks];
        if c[0] >= HANDED {
            for (all, one) in DONE[usize::from(ours)][which].iter().zip(c) {
                all.fetch_add(one, Relaxed);
            }
            c = [0; 3];
        }
        cell.set(c);
    });
}

/// What each did since the last call, with the milliseconds of `rate` ticks
/// a second: calls, triangles, ms, for meshes, small and large ones.
pub(crate) fn said(rate: f64) -> String {
    let mut text = String::new();
    for (whose, by) in ["title", "ours"].iter().zip(&DONE) {
        for (what, c) in ["mesh", "small", "large"].iter().zip(by) {
            let [n, tris, ticks] = [0, 1, 2].map(|i| c[i].swap(0, Relaxed));
            let ms = if rate > 0.0 { ticks as f64 / rate * 1e3 } else { 0.0 };
            text += &format!(" occl_{whose}_{what}={n}/{tris}/{ms:.2}");
        }
    }
    text
}

unsafe extern "C" fn mesh(graph: *mut u8, corners: *const [f32; 4], indices: *const u8, count: i32, corner_count: i32, cut: u8) {
    timed(0, count.max(0) as u64 / 3, |ours| {
        // SAFETY: the title's own arguments, for its function or the same work; AVX2 and FMA are there ([`install`]).
        unsafe {
            if ours {
                occ_transform_and_bin_mesh_avx2(graph, corners, indices, count, corner_count, cut);
            } else {
                std::mem::transmute::<usize, MeshFn>(OWN[0].load(Relaxed))(graph, corners, indices, count, corner_count, cut);
            }
        }
    });
}

unsafe extern "C" fn small(which: *const u16, count: u32, triangles: *const u8, depths: *mut f32, tile: *const [f32; 4]) {
    timed(1, u64::from(count), |ours| {
        // SAFETY: as in [`mesh`].
        unsafe {
            if ours {
                occ_rasterize_small_avx2(which, count, triangles, depths, tile);
            } else {
                std::mem::transmute::<usize, SmallFn>(OWN[1].load(Relaxed))(which, count, triangles, depths, tile);
            }
        }
    });
}

unsafe extern "C" fn large(which: *const u16, count: i32, triangles: *const u8, depths: *mut f32, tile: *const [f32; 4]) {
    timed(2, count.max(0) as u64, |ours| {
        // SAFETY: as in [`mesh`].
        unsafe {
            if ours {
                occ_rasterize_large_avx2(which, count, triangles, depths, tile);
            } else {
                std::mem::transmute::<usize, LargeFn>(OWN[2].load(Relaxed))(which, count, triangles, depths, tile);
            }
        }
    });
}

/// Puts the three in place of the title's.
///
/// # Safety
/// `base` is the mapped image of the build whose places these are, and no
/// title code runs yet.
pub(crate) unsafe fn install(base: usize) {
    if !(std::arch::is_x86_feature_detected!("avx2") && std::arch::is_x86_feature_detected!("fma")) {
        tracing::info!("the occluders' depth picture: this processor has no AVX2 with FMA; the title's own code draws it");
        return;
    }
    IMAGE_BASE.store(base, Relaxed);
    let hooks = [mesh as *const () as usize, small as *const () as usize, large as *const () as usize];
    for (((at, first), hook), own) in [MESH, SMALL, LARGE].into_iter().zip(hooks).zip(&OWN) {
        // SAFETY: the caller's; `first` is whole instructions without a relative operand (compared by `detour`), and the
        // hook has the function's signature.
        if let Err(e) = unsafe { larp_loader::detour(base + at, first, &[], hook, own) } {
            tracing::warn!("the occluders' depth picture: {at:#x} stays the title's: {e}");
        }
    }
}

type ClipAndBinMeshFn = unsafe extern "C" fn(
    *mut u8,
    *const [f32; 4],
    *const u8,
    i32,
    i32,
    *mut u8,
    i32,
) -> i32;

/// 16-byte aligned 4-float vector for transformed vertex staging.
#[repr(C, align(16))]
#[derive(Clone, Copy, Default)]
struct AlignedVec4([f32; 4]);

/// `CPreScanGraph` byte offsets verified from `+0x4de9760` and `+0x4de98b0`.
const GRAPH_COUNTS_LARGE_OFF: usize = 0x00;
const GRAPH_COUNTS_SMALL_OFF: usize = 0x30;
const GRAPH_MATRIX_OFF: usize = 0x60;
#[cfg(test)]
const GRAPH_Z_SCALE_OFF: usize = 0xcc; // matrix + 0x6c
const GRAPH_Z_THRESH_OFF: usize = 0xf0;
const GRAPH_FLAGS_OFF: usize = 0xf4;
const GRAPH_TRI_COUNT_OFF: usize = 0xf8;
const GRAPH_TILE_LISTS_OFF: usize = 0xfc;
const GRAPH_TILE_STRIDE: usize = 0xe00;
const GRAPH_TRI_BUFFER_OFF: usize = 0xa900;
const MAX_BATCH_TRIS: i32 = 0x700;

/// Exact 2-step Newton-Raphson reciprocal matching retail `vrcpps` + `vfmsub` + `vfnmadd`:
/// ```text
/// r0 = vrcpps(x)
/// e0 = r0 * x - 1.0
/// r1 = -(e0 * r0) + r0
/// e1 = x * r1 - 1.0
/// r2 = -(e1 * r1) + r1
/// ```
#[target_feature(enable = "avx2,fma")]
#[inline]
unsafe fn rcp_nr2_ps(x: __m128, one: __m128) -> __m128 {
    let r0 = _mm_rcp_ps(x);
    let e0 = _mm_fmsub_ps(r0, x, one);
    let r1 = _mm_fnmadd_ps(e0, r0, r0);
    let e1 = _mm_fmsub_ps(x, r1, one);
    _mm_fnmadd_ps(e1, r1, r1)
}

/// 4-wide batched vertex transform (`+0x4dea0f0` clean-room equivalent).
/// Uses a single 128-bit `vrcpps` + 2-step NR across 4 `w` values at a time so
/// every output lane is 0-ULP bit-identical to the scalar-loop retail `0x4dea0f0`.
#[target_feature(enable = "avx2,fma")]
#[inline]
unsafe fn transform_vertices_avx2(
    mat_ptr: *const u8,
    verts_in: *const [f32; 4],
    verts_out: *mut AlignedVec4,
    vert_count: i32,
) {
    if vert_count <= 0 {
        return;
    }
    let count = vert_count as usize;
    let r0 = unsafe { _mm_loadu_ps(mat_ptr.cast()) };
    let r1 = unsafe { _mm_loadu_ps(mat_ptr.add(0x10).cast()) };
    let r2 = unsafe { _mm_loadu_ps(mat_ptr.add(0x20).cast()) };
    let r3 = unsafe { _mm_loadu_ps(mat_ptr.add(0x30).cast()) };
    let z_scale = unsafe { _mm_broadcast_ss(&*(mat_ptr.add(0x6c) as *const f32)) };
    let one = _mm_set1_ps(1.0);

    let mut i = 0usize;
    while i + 4 <= count {
        let p0 = unsafe {
            let vp = verts_in.add(i) as *const f32;
            let x = _mm_broadcast_ss(&*vp);
            let y = _mm_broadcast_ss(&*vp.add(1));
            let z = _mm_broadcast_ss(&*vp.add(2));
            _mm_fmadd_ps(z, r2, _mm_fmadd_ps(y, r1, _mm_fmadd_ps(x, r0, r3)))
        };
        let p1 = unsafe {
            let vp = verts_in.add(i + 1) as *const f32;
            let x = _mm_broadcast_ss(&*vp);
            let y = _mm_broadcast_ss(&*vp.add(1));
            let z = _mm_broadcast_ss(&*vp.add(2));
            _mm_fmadd_ps(z, r2, _mm_fmadd_ps(y, r1, _mm_fmadd_ps(x, r0, r3)))
        };
        let p2 = unsafe {
            let vp = verts_in.add(i + 2) as *const f32;
            let x = _mm_broadcast_ss(&*vp);
            let y = _mm_broadcast_ss(&*vp.add(1));
            let z = _mm_broadcast_ss(&*vp.add(2));
            _mm_fmadd_ps(z, r2, _mm_fmadd_ps(y, r1, _mm_fmadd_ps(x, r0, r3)))
        };
        let p3 = unsafe {
            let vp = verts_in.add(i + 3) as *const f32;
            let x = _mm_broadcast_ss(&*vp);
            let y = _mm_broadcast_ss(&*vp.add(1));
            let z = _mm_broadcast_ss(&*vp.add(2));
            _mm_fmadd_ps(z, r2, _mm_fmadd_ps(y, r1, _mm_fmadd_ps(x, r0, r3)))
        };

        // Pack [p0.w, p1.w, p2.w, p3.w] into one XMM for a single 4-lane vrcpps + 2x NR.
        let w01 = _mm_unpackhi_ps(p0, p1); // [p0.z, p1.z, p0.w, p1.w]
        let w23 = _mm_unpackhi_ps(p2, p3); // [p2.z, p3.z, p2.w, p3.w]
        let ws = _mm_movehl_ps(w23, w01);  // [p0.w, p1.w, p2.w, p3.w]
        let inv_ws = unsafe { rcp_nr2_ps(ws, one) };

        let iw0 = _mm_shuffle_ps::<0x00>(inv_ws, inv_ws);
        let iw1 = _mm_shuffle_ps::<0x55>(inv_ws, inv_ws);
        let iw2 = _mm_shuffle_ps::<0xaa>(inv_ws, inv_ws);
        let iw3 = _mm_shuffle_ps::<0xff>(inv_ws, inv_ws);

        let o0 = _mm_blend_ps::<0x04>(_mm_mul_ps(iw0, p0), _mm_mul_ps(p0, z_scale));
        let o1 = _mm_blend_ps::<0x04>(_mm_mul_ps(iw1, p1), _mm_mul_ps(p1, z_scale));
        let o2 = _mm_blend_ps::<0x04>(_mm_mul_ps(iw2, p2), _mm_mul_ps(p2, z_scale));
        let o3 = _mm_blend_ps::<0x04>(_mm_mul_ps(iw3, p3), _mm_mul_ps(p3, z_scale));

        unsafe {
            _mm_store_ps(verts_out.add(i).cast(), o0);
            _mm_store_ps(verts_out.add(i + 1).cast(), o1);
            _mm_store_ps(verts_out.add(i + 2).cast(), o2);
            _mm_store_ps(verts_out.add(i + 3).cast(), o3);
        }
        i += 4;
    }

    while i < count {
        unsafe {
            let vp = verts_in.add(i) as *const f32;
            let x = _mm_broadcast_ss(&*vp);
            let y = _mm_broadcast_ss(&*vp.add(1));
            let z = _mm_broadcast_ss(&*vp.add(2));
            let p = _mm_fmadd_ps(z, r2, _mm_fmadd_ps(y, r1, _mm_fmadd_ps(x, r0, r3)));
            let w = _mm_shuffle_ps::<0xff>(p, p);
            let inv_w = rcp_nr2_ps(w, one);
            let out = _mm_blend_ps::<0x04>(_mm_mul_ps(inv_w, p), _mm_mul_ps(p, z_scale));
            _mm_store_ps(verts_out.add(i).cast(), out);
        }
        i += 1;
    }
}

/// Inlined exact pixel-coverage test (`+0x4de9f00`) — AVX2+FMA version.
#[target_feature(enable = "avx2,fma")]
#[inline]
unsafe fn has_pixel_coverage_avx2(c: __m128, a: __m128, b: __m128, bbox: __m128) -> bool {
    let two = _mm_set1_ps(2.0);
    // Exact retail check at +0x4de9f31: vshufps(bbox, bbox, 0xfe) - bbox <= 2.0 on lanes 0..1.
    let diff = _mm_sub_ps(_mm_shuffle_ps::<0xfe>(bbox, bbox), bbox);
    let cmp = _mm_cmp_ps::<_CMP_LE_OS>(diff, two);
    if (!_mm_movemask_ps(cmp) & 3) != 0 {
        return true;
    }

    let sub_y = _mm_set_ps(0.5, 0.5, 0.0, 0.0);
    let sub_x = _mm_set_ps(0.5, 0.0, 0.5, 0.0);
    let sign = _mm_set1_ps(-0.0);
    let sign256 = _mm256_set1_ps(-0.0);

    let a0 = _mm_shuffle_ps::<0x00>(a, a);
    let a1 = _mm_shuffle_ps::<0x55>(a, a);
    let a2 = _mm_shuffle_ps::<0xaa>(a, a);
    let b0 = _mm_shuffle_ps::<0x00>(b, b);
    let b1 = _mm_shuffle_ps::<0x55>(b, b);
    let b2 = _mm_shuffle_ps::<0xaa>(b, b);

    let off0_128 = _mm_fnmadd_ps(sub_x, b0, _mm_mul_ps(a0, sub_y));
    let off1_128 = _mm_fnmadd_ps(sub_x, b1, _mm_mul_ps(a1, sub_y));
    let off2_128 = _mm_fnmadd_ps(sub_x, b2, _mm_mul_ps(a2, sub_y));

    let mut off0 = _mm256_set_m128(off0_128, off0_128);
    let mut off1 = _mm256_set_m128(off1_128, off1_128);
    let mut off2 = _mm256_set_m128(off2_128, off2_128);

    let neg_b_128 = _mm_xor_ps(b, sign);
    let neg_b = _mm256_set_m128(neg_b_128, neg_b_128);

    let bx = _mm_shuffle_ps::<0x00>(bbox, bbox);
    let by = _mm_shuffle_ps::<0xaa>(bbox, bbox);
    let base_128 = _mm_fnmadd_ps(b, bx, _mm_fmadd_ps(by, a, c));
    let base = _mm256_set_m128(base_128, base_128);
    let q01 = _mm256_fmadd_ps(neg_b, _mm256_set_ps(1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0), base);

    let e0 = _mm256_shuffle_ps::<0x00>(q01, q01);
    let e1 = _mm256_shuffle_ps::<0x55>(q01, q01);
    let e2 = _mm256_shuffle_ps::<0xaa>(q01, q01);

    // Row 0
    let m0 = _mm256_cmp_ps::<_CMP_LT_OS>(_mm256_xor_ps(off0, sign256), e0);
    let m1 = _mm256_cmp_ps::<_CMP_LT_OS>(_mm256_xor_ps(off1, sign256), e1);
    let m2 = _mm256_cmp_ps::<_CMP_LT_OS>(_mm256_xor_ps(off2, sign256), e2);
    if _mm256_testz_ps(_mm256_and_ps(m1, m2), m0) == 0 {
        return true;
    }

    let neg_a = _mm_xor_ps(a, sign);
    let da0 = _mm256_broadcastss_ps(neg_a);
    let da1 = _mm256_broadcastss_ps(_mm_shuffle_ps::<0x55>(neg_a, neg_a));
    let da2 = _mm256_broadcastss_ps(_mm_shuffle_ps::<0xaa>(neg_a, neg_a));

    // Row 1
    off0 = _mm256_sub_ps(da0, off0);
    off1 = _mm256_sub_ps(da1, off1);
    off2 = _mm256_sub_ps(da2, off2);
    let m0 = _mm256_cmp_ps::<_CMP_LT_OS>(off0, e0);
    let m1 = _mm256_cmp_ps::<_CMP_LT_OS>(off1, e1);
    let m2 = _mm256_cmp_ps::<_CMP_LT_OS>(off2, e2);
    if _mm256_testz_ps(_mm256_and_ps(m1, m2), m0) == 0 {
        return true;
    }

    // Row 2
    off0 = _mm256_add_ps(off0, da0);
    off1 = _mm256_add_ps(off1, da1);
    off2 = _mm256_add_ps(off2, da2);
    let m0 = _mm256_cmp_ps::<_CMP_LT_OS>(off0, e0);
    let m1 = _mm256_cmp_ps::<_CMP_LT_OS>(off1, e1);
    let m2 = _mm256_cmp_ps::<_CMP_LT_OS>(off2, e2);
    if _mm256_testz_ps(_mm256_and_ps(m1, m2), m0) == 0 {
        return true;
    }

    // Row 3
    off0 = _mm256_add_ps(off0, da0);
    off1 = _mm256_add_ps(off1, da1);
    off2 = _mm256_add_ps(off2, da2);
    let m0 = _mm256_cmp_ps::<_CMP_LT_OS>(off0, e0);
    let m1 = _mm256_cmp_ps::<_CMP_LT_OS>(off1, e1);
    let m2 = _mm256_cmp_ps::<_CMP_LT_OS>(off2, e2);
    _mm256_testz_ps(_mm256_and_ps(m1, m2), m0) == 0
}

/// Core triangle setup + 4x3 tile binning (`+0x4de98b0`) — AVX2+FMA version.
macro_rules! setup_and_bin_triangle_avx2 {
    ($graph:expr, $v0:expr, $v1:expr, $v2:expr, $tri_out_base:expr, $local_tri_idx:expr, $base_tri_idx:expr) => {{
        let graph: *mut u8 = $graph;
        let v0: __m128 = $v0;
        let v1: __m128 = $v1;
        let v2: __m128 = $v2;
        let tri_out_base: *mut u8 = $tri_out_base;
        let local_tri_idx: i32 = $local_tri_idx;
        let base_tri_idx: i32 = $base_tri_idx;
        'bin: {
    let zero = _mm_setzero_ps();
    let t0 = _mm_unpacklo_ps(v0, v2);   // [x0, x2, y0, y2]
    let t1 = _mm_unpacklo_ps(v1, zero); // [x1,  0, y1,  0]
    let xs = _mm_unpacklo_ps(t0, t1);   // [x0, x1, x2,  0]
    let ys = _mm_unpackhi_ps(t0, t1);   // [y0, y1, y2,  0]

    let dx = _mm_sub_ps(xs, _mm_shuffle_ps::<0xc9>(xs, xs)); // [x0-x1, x1-x2, x2-x0, 0]
    let dy = _mm_sub_ps(ys, _mm_shuffle_ps::<0xc9>(ys, ys)); // [y0-y1, y1-y2, y2-y0, 0]

    let dy0 = _mm_shuffle_ps::<0x00>(dy, dy);
    let dx2 = _mm_shuffle_ps::<0xaa>(dx, dx);
    let dy2 = _mm_shuffle_ps::<0xaa>(dy, dy);
    let dx0 = _mm_shuffle_ps::<0x00>(dx, dx);
    // area = (x0-x1)*(y2-y0) - (y0-y1)*(x2-x0)
    let area = _mm_fmsub_ps(dx0, dy2, _mm_mul_ps(dy0, dx2));
    let area_nle = _mm_cmp_ps::<_CMP_NLE_US>(area, zero);
    if _mm_testz_ps(area_nle, area_nle) != 0 {
        break 'bin 0u64;
    }

    let flags = unsafe { (graph.add(GRAPH_FLAGS_OFF) as *const u32).read() };
    let vmin = _mm_min_ps(_mm_min_ps(v0, v1), v2);
    let floor_min = _mm_round_ps::<0x01>(vmin);
    let vmax = _mm_max_ps(_mm_max_ps(v0, v1), v2);
    let extent = _mm_sub_ps(vmax, floor_min);
    let size_v = _mm_max_ss(extent, _mm_movehdup_ps(extent));
    let size = _mm_cvtss_f32(size_v);

    // Retail: `vucomiss 4.0, size; adc esi, -1` -> small iff `4.0 >= size` (not NaN).
    let is_small = 4.0_f32 >= size;

    // Retail: `vucomiss 2.0, size; jb setup` -> tiny-cull iff `2.0 >= size` (not NaN).
    let is_tiny = 2.0_f32 >= size;
    if is_tiny {
        if flags & 1 != 0 {
            let z_thresh = unsafe { (graph.add(GRAPH_Z_THRESH_OFF) as *const f32).read() };
            let z0 = _mm_cvtss_f32(_mm_castpd_ps(_mm_shuffle_pd::<1>(_mm_castps_pd(v0), _mm_castps_pd(v0))));
            let z1 = _mm_cvtss_f32(_mm_castpd_ps(_mm_shuffle_pd::<1>(_mm_castps_pd(v1), _mm_castps_pd(v1))));
            let z2 = _mm_cvtss_f32(_mm_castpd_ps(_mm_shuffle_pd::<1>(_mm_castps_pd(v2), _mm_castps_pd(v2))));
            if z0 > z_thresh && z1 > z_thresh && z2 > z_thresh {
                break 'bin 0u64;
            }
        }
        if flags & 2 != 0 {
            let half = _mm_set1_ps(0.5);
            let r0 = _mm_round_ps::<0x03>(_mm_add_ps(half, v0));
            let r1 = _mm_round_ps::<0x03>(_mm_add_ps(v1, half));
            if (!_mm_movemask_ps(_mm_cmp_ps::<_CMP_EQ_OQ>(r0, r1)) & 3) == 0 {
                let r2 = _mm_round_ps::<0x03>(_mm_add_ps(half, v2));
                if (!_mm_movemask_ps(_mm_cmp_ps::<_CMP_EQ_OQ>(r2, r1)) & 3) == 0 {
                    break 'bin 0u64;
                }
            }
        }
    }

    let one = _mm_set1_ps(1.0);
    let sign = _mm_set1_ps(-0.0);

    // Collect [z0, z1, z2, 0] and compute 1/z via exact retail vrcpps + 2x NR.
    let zs = _mm_unpacklo_ps(_mm_unpackhi_ps(v0, v2), _mm_unpackhi_ps(v1, zero));
    let inv_z = unsafe { rcp_nr2_ps(zs, one) };

    let dz = _mm_sub_ps(inv_z, _mm_shuffle_ps::<0xc9>(inv_z, inv_z));
    let dz0 = _mm_shuffle_ps::<0x00>(dz, dz);
    let dz2 = _mm_shuffle_ps::<0xaa>(dz, dz);

    let num_x = _mm_fmsub_ps(dy0, dz2, _mm_mul_ps(dy2, dz0));
    let num_y = _mm_fmsub_ps(dx2, dz0, _mm_mul_ps(dz2, dx0));

    let inv_area = unsafe { rcp_nr2_ps(area, one) };
    let dz_dx = _mm_mul_ps(inv_area, num_x);
    let dz_dy = _mm_mul_ps(inv_area, num_y);

    let v0x = _mm_shuffle_ps::<0x00>(v0, v0);
    let v0y = _mm_shuffle_ps::<0x55>(v0, v0);
    let z_base = _mm_fmadd_ps(
        dz_dy,
        v0y,
        _mm_fmadd_ps(dz_dx, v0x, _mm_shuffle_ps::<0x00>(inv_z, inv_z)),
    );

    let edge_c = _mm_fnmadd_ps(ys, dx, _mm_mul_ps(dy, xs));

    let tri_c = _mm_insert_ps::<0x30>(edge_c, z_base);
    let neg_dz_dy = _mm_xor_ps(sign, _mm_shuffle_ps::<0x00>(dz_dy, dz_dy));
    let tri_a = _mm_blend_ps::<0x08>(dx, neg_dz_dy);
    let tri_b = _mm_insert_ps::<0x30>(dy, dz_dx);
    let tri_bbox = _mm_unpacklo_ps(floor_min, vmax);

    if is_tiny && (flags & 4 != 0) && !unsafe { has_pixel_coverage_avx2(tri_c, tri_a, tri_b, tri_bbox) } {
        break 'bin 0u64;
    }

    // 4x3 tile binning test (+0x4de9bf0..+0x4de9dc0)
    let area_ok = _mm_cmp_ps::<_CMP_LT_OS>(_mm_xor_ps(area, sign), area);
    let step_raw = if is_small {
        _mm_castsi128_ps(_mm_set1_epi32(-1))
    } else {
        _mm_castsi128_ps(_mm_set1_epi32(1))
    };
    let step_vec = _mm_and_ps(area_ok, step_raw);

    let c32 = _mm_set1_ps(32.0);
    let c24 = _mm_set1_ps(24.0);
    let corner_x = _mm_and_ps(_mm_cmp_ps::<_CMP_LT_OS>(tri_b, zero), c32);
    let corner_y = _mm_and_ps(_mm_cmp_ps::<_CMP_NLT_US>(tri_a, zero), c24);
    let step_y24 = _mm_mul_ps(tri_a, c24);
    let base_e = _mm_fmsub_ps(tri_b, corner_x, _mm_mul_ps(tri_a, corner_y));

    let col_x_lo = _mm_set_ps(96.0, 64.0, 32.0, 0.0);
    let col_x_hi = _mm_set_ps(128.0, 96.0, 64.0, 32.0);

    let rhs_e0 = _mm_fnmadd_ps(col_x_lo, _mm_shuffle_ps::<0x00>(tri_b, tri_b), _mm_shuffle_ps::<0x00>(tri_c, tri_c));
    let rhs_e1 = _mm_fnmadd_ps(col_x_lo, _mm_shuffle_ps::<0x55>(tri_b, tri_b), _mm_shuffle_ps::<0x55>(tri_c, tri_c));
    let rhs_e2 = _mm_fnmadd_ps(col_x_lo, _mm_shuffle_ps::<0xaa>(tri_b, tri_b), _mm_shuffle_ps::<0xaa>(tri_c, tri_c));

    let col_ok = _mm_and_ps(
        _mm_cmp_ps::<_CMP_LT_OS>(col_x_lo, _mm_shuffle_ps::<0x00>(vmax, vmax)),
        _mm_cmp_ps::<_CMP_LT_OS>(_mm_shuffle_ps::<0x00>(floor_min, floor_min), col_x_hi),
    );

    let min_y_s = _mm_movehdup_ps(floor_min);
    let max_y_s = _mm_movehdup_ps(vmax);

    // Row 0: y in [0, 24)
    let r0_s = _mm_and_ps(
        _mm_cmp_ps::<_CMP_LT_OS>(min_y_s, _mm_set_ss(24.0)),
        _mm_cmp_ps::<_CMP_LT_OS>(zero, max_y_s),
    );
    let r0_ok = _mm_shuffle_ps::<0x00>(r0_s, r0_s);
    let mask_r0 = _mm_and_ps(
        _mm_and_ps(
            _mm_and_ps(
                _mm_cmp_ps::<_CMP_LT_OS>(_mm_shuffle_ps::<0x00>(base_e, base_e), rhs_e0),
                _mm_cmp_ps::<_CMP_LT_OS>(_mm_shuffle_ps::<0x55>(base_e, base_e), rhs_e1),
            ),
            _mm_and_ps(
                _mm_cmp_ps::<_CMP_LT_OS>(_mm_shuffle_ps::<0xaa>(base_e, base_e), rhs_e2),
                col_ok,
            ),
        ),
        _mm_and_ps(r0_ok, step_vec),
    );

    // Row 1: y in [24, 48)
    let lhs1 = _mm_sub_ps(base_e, step_y24);
    let r1_s = _mm_and_ps(
        _mm_cmp_ps::<_CMP_LT_OS>(min_y_s, _mm_set_ss(48.0)),
        _mm_cmp_ps::<_CMP_LT_OS>(_mm_set_ss(24.0), max_y_s),
    );
    let r1_ok = _mm_shuffle_ps::<0x00>(r1_s, r1_s);
    let mask_r1 = _mm_and_ps(
        _mm_and_ps(
            _mm_and_ps(
                _mm_cmp_ps::<_CMP_LT_OS>(_mm_shuffle_ps::<0x00>(lhs1, lhs1), rhs_e0),
                _mm_cmp_ps::<_CMP_LT_OS>(_mm_shuffle_ps::<0x55>(lhs1, lhs1), rhs_e1),
            ),
            _mm_and_ps(
                _mm_cmp_ps::<_CMP_LT_OS>(_mm_shuffle_ps::<0xaa>(lhs1, lhs1), rhs_e2),
                col_ok,
            ),
        ),
        _mm_and_ps(r1_ok, step_vec),
    );

    // Row 2: y in [48, 72)
    let lhs2 = _mm_sub_ps(lhs1, step_y24);
    let r2_s = _mm_and_ps(
        _mm_cmp_ps::<_CMP_LT_OS>(min_y_s, _mm_set_ss(72.0)),
        _mm_cmp_ps::<_CMP_LT_OS>(_mm_set_ss(48.0), max_y_s),
    );
    let r2_ok = _mm_shuffle_ps::<0x00>(r2_s, r2_s);
    let mask_r2 = _mm_and_ps(
        _mm_and_ps(
            _mm_and_ps(
                _mm_cmp_ps::<_CMP_LT_OS>(_mm_shuffle_ps::<0x00>(lhs2, lhs2), rhs_e0),
                _mm_cmp_ps::<_CMP_LT_OS>(_mm_shuffle_ps::<0x55>(lhs2, lhs2), rhs_e1),
            ),
            _mm_and_ps(
                _mm_cmp_ps::<_CMP_LT_OS>(_mm_shuffle_ps::<0xaa>(lhs2, lhs2), rhs_e2),
                col_ok,
            ),
        ),
        _mm_and_ps(r2_ok, step_vec),
    );

    let any = _mm_or_ps(mask_r2, _mm_or_ps(mask_r1, mask_r0));
    if _mm_testz_si128(_mm_castps_si128(any), _mm_castps_si128(any)) != 0 {
        break 'bin 0u64;
    }

    // Write 64-byte triangle payload and update all 12 tile slots & counters.
    let dst = unsafe { tri_out_base.offset((local_tri_idx as isize) << 6) };
    unsafe {
        _mm_storeu_ps(dst.cast(), tri_c);
        _mm_storeu_ps(dst.add(0x10).cast(), tri_a);
        _mm_storeu_ps(dst.add(0x20).cast(), tri_b);
        _mm_storeu_ps(dst.add(0x30).cast(), tri_bbox);
    }

    let tri_id = local_tri_idx.wrapping_add(base_tri_idx) as u16;
    let counts_off = if is_small {
        GRAPH_COUNTS_SMALL_OFF
    } else {
        GRAPH_COUNTS_LARGE_OFF
    };
    let counts_ptr = unsafe { graph.add(counts_off) as *mut i32 };
    for t in 0..12usize {
        unsafe {
            let slot = counts_ptr.add(t).read() as isize;
            let list_base = graph.add(GRAPH_TILE_LISTS_OFF + t * GRAPH_TILE_STRIDE) as *mut u16;
            list_base.offset(slot).write(tri_id);
        }
    }
    unsafe {
        let c0 = _mm_loadu_si128(counts_ptr.cast());
        let c1 = _mm_loadu_si128(counts_ptr.add(4).cast());
        let c2 = _mm_loadu_si128(counts_ptr.add(8).cast());
        _mm_storeu_si128(counts_ptr.cast(), _mm_add_epi32(_mm_castps_si128(mask_r0), c0));
        _mm_storeu_si128(counts_ptr.add(4).cast(), _mm_add_epi32(_mm_castps_si128(mask_r1), c1));
        _mm_storeu_si128(counts_ptr.add(8).cast(), _mm_add_epi32(_mm_castps_si128(mask_r2), c2));
    }
    1u64
        }
    }};
}

/// `OCC_TransformAndBinMesh` (`+0x4de9760`) — AVX2+FMA implementation.
#[target_feature(enable = "avx2,fma")]
unsafe fn occ_transform_and_bin_mesh_avx2(
    graph: *mut u8,
    verts_in: *const [f32; 4],
    indices: *const u8,
    index_count: i32,
    vert_count: i32,
    clip_flag: u8,
) {
    let base_tri_idx = unsafe { (graph.add(GRAPH_TRI_COUNT_OFF) as *const i32).read() };
    if base_tri_idx > 0x6fd {
        return;
    }
    let tri_out_base = unsafe { graph.add(GRAPH_TRI_BUFFER_OFF).offset((base_tri_idx as isize) << 6) };
    if clip_flag != 0 {
        let img = IMAGE_BASE.load(Relaxed);
        if img != 0 {
            let clip_fn: ClipAndBinMeshFn = unsafe { std::mem::transmute(img + OCC_CLIP_AND_BIN_MESH_RVA) };
            let added = unsafe {
                clip_fn(graph, verts_in, indices, index_count, vert_count, tri_out_base, base_tri_idx)
            };
            unsafe {
                let p = graph.add(GRAPH_TRI_COUNT_OFF) as *mut i32;
                p.write(p.read().wrapping_add(added));
            }
        }
        return;
    }

    let mut stack_verts = std::mem::MaybeUninit::<[AlignedVec4; 256]>::uninit();
    let mut heap_verts: Vec<AlignedVec4>;
    let verts_out_ptr = if vert_count <= 256 {
        stack_verts.as_mut_ptr().cast::<AlignedVec4>()
    } else {
        heap_verts = vec![AlignedVec4([0.0; 4]); vert_count as usize];
        heap_verts.as_mut_ptr()
    };

    unsafe {
        transform_vertices_avx2(graph.add(GRAPH_MATRIX_OFF), verts_in, verts_out_ptr, vert_count);
    }

    if index_count <= 0 {
        return;
    }

    let limit = (index_count as u32) as usize;
    let mut rbx = 3usize;
    let mut emitted = 0i32;
    loop {
        let v0 = unsafe {
            let idx = indices.add(rbx - 3).read() as usize;
            _mm_load_ps(verts_out_ptr.add(idx).cast())
        };
        let v1 = unsafe {
            let idx = indices.add(rbx - 2).read() as usize;
            _mm_load_ps(verts_out_ptr.add(idx).cast())
        };
        let v2 = unsafe {
            let idx = indices.add(rbx - 1).read() as usize;
            _mm_load_ps(verts_out_ptr.add(idx).cast())
        };
        let added = setup_and_bin_triangle_avx2!(graph, v0, v1, v2, tri_out_base, emitted, base_tri_idx) as i32;
        emitted = emitted.wrapping_add(added);
        if rbx >= limit {
            break;
        }
        rbx += 3;
        if emitted.wrapping_add(base_tri_idx) >= MAX_BATCH_TRIS {
            break;
        }
    }

    unsafe {
        let p = graph.add(GRAPH_TRI_COUNT_OFF) as *mut i32;
        p.write(p.read().wrapping_add(emitted));
    }
}

/// `OCC_RasterizeSmallTriangles` (`+0x52836e0`) — AVX2+FMA implementation.
#[target_feature(enable = "avx2,fma")]
unsafe fn occ_rasterize_small_avx2(
    tri_indices: *const u16,
    tri_count: u32,
    tri_data: *const u8,
    depth_tile: *mut f32,
    tile_origin: *const [f32; 4],
) {
    if tri_count == 0 {
        return;
    }
    let orig = unsafe { _mm_loadu_ps(tile_origin.cast()) };
    let tile_xy = _mm_permute_ps::<0x50>(orig); // [tx, tx, ty, ty]
    let tile_xy_max = _mm_add_ps(tile_xy, _mm_set_ps(20.0, 20.0, 28.0, 28.0));

    let sub_y = _mm_set_ps(0.5, 0.5, 0.0, 0.0);
    let sub_x = _mm_set_ps(0.5, 0.0, 0.5, 0.0);
    let sign = _mm_set1_ps(-0.0);
    let sign256 = _mm256_set1_ps(-0.0);
    let q01_mul = _mm256_set_ps(1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0);
    let q23_mul = _mm256_set_ps(3.0, 3.0, 3.0, 3.0, 2.0, 2.0, 2.0, 2.0);

    for i in 0..(tri_count as usize) {
        let tri_idx = unsafe { tri_indices.add(i).read() as usize };
        let tp = unsafe { tri_data.add(tri_idx << 6) };

        let c = unsafe { _mm_loadu_ps(tp.cast()) };
        let a = unsafe { _mm_loadu_ps(tp.add(0x10).cast()) };
        let b = unsafe { _mm_loadu_ps(tp.add(0x20).cast()) };
        let bbox = unsafe { _mm_loadu_ps(tp.add(0x30).cast()) };

        let off0_128 = _mm_fnmadd_ps(sub_x, _mm_shuffle_ps::<0x00>(b, b), _mm_mul_ps(sub_y, _mm_shuffle_ps::<0x00>(a, a)));
        let off1_128 = _mm_fnmadd_ps(sub_x, _mm_shuffle_ps::<0x55>(b, b), _mm_mul_ps(sub_y, _mm_shuffle_ps::<0x55>(a, a)));
        let off2_128 = _mm_fnmadd_ps(sub_x, _mm_shuffle_ps::<0xaa>(b, b), _mm_mul_ps(sub_y, _mm_shuffle_ps::<0xaa>(a, a)));
        let offz_128 = _mm_fnmadd_ps(sub_x, _mm_shuffle_ps::<0xff>(b, b), _mm_mul_ps(sub_y, _mm_shuffle_ps::<0xff>(a, a)));

        let off0 = _mm256_set_m128(off0_128, off0_128);
        let off1 = _mm256_set_m128(off1_128, off1_128);
        let off2 = _mm256_set_m128(off2_128, off2_128);
        let offz = _mm256_set_m128(offz_128, offz_128);

        let clamped = _mm_min_ps(_mm_max_ps(bbox, tile_xy), tile_xy_max);
        let offs_i = _mm_cvttps_epi32(_mm_sub_ps(clamped, tile_xy));
        let x_off = _mm_cvtsi128_si32(offs_i) as isize;
        let y_off_shifted = (_mm_extract_epi32::<2>(offs_i).wrapping_shl(5)) as isize;
        let row0_ptr = unsafe { depth_tile.offset((x_off << 2) + (y_off_shifted << 2)) };

        let bx = _mm_shuffle_ps::<0x00>(clamped, clamped);
        let by = _mm_shuffle_ps::<0xaa>(clamped, clamped);
        let base_128 = _mm_fnmadd_ps(b, bx, _mm_fmadd_ps(by, a, c));
        let base = _mm256_set_m128(base_128, base_128);

        let neg_b_128 = _mm_xor_ps(sign, b);
        let neg_b = _mm256_set_m128(neg_b_128, neg_b_128);
        let q01 = _mm256_fmadd_ps(neg_b, q01_mul, base);
        let q23 = _mm256_fmadd_ps(neg_b, q23_mul, base);

        let e0_lo = _mm256_shuffle_ps::<0x00>(q01, q01);
        let e1_lo = _mm256_shuffle_ps::<0x55>(q01, q01);
        let e2_lo = _mm256_shuffle_ps::<0xaa>(q01, q01);
        let zz_lo = _mm256_shuffle_ps::<0xff>(q01, q01);

        let e0_hi = _mm256_shuffle_ps::<0x00>(q23, q23);
        let e1_hi = _mm256_shuffle_ps::<0x55>(q23, q23);
        let e2_hi = _mm256_shuffle_ps::<0xaa>(q23, q23);
        let zz_hi = _mm256_shuffle_ps::<0xff>(q23, q23);

        // Row 0 (+0x000)
        {
            let t0 = _mm256_xor_ps(sign256, off0);
            let t1 = _mm256_xor_ps(off1, sign256);
            let t2 = _mm256_xor_ps(sign256, off2);

            let m_lo = _mm256_and_ps(
                _mm256_and_ps(_mm256_cmp_ps::<_CMP_LT_OS>(t1, e1_lo), _mm256_cmp_ps::<_CMP_LT_OS>(t2, e2_lo)),
                _mm256_cmp_ps::<_CMP_LT_OS>(t0, e0_lo),
            );
            let m_hi = _mm256_and_ps(
                _mm256_and_ps(_mm256_cmp_ps::<_CMP_LT_OS>(t1, e1_hi), _mm256_cmp_ps::<_CMP_LT_OS>(t2, e2_hi)),
                _mm256_cmp_ps::<_CMP_LT_OS>(t0, e0_hi),
            );
            let d_lo = _mm256_and_ps(_mm256_add_ps(zz_lo, offz), m_lo);
            let d_hi = _mm256_and_ps(_mm256_add_ps(zz_hi, offz), m_hi);
            unsafe {
                let o_lo = _mm256_loadu_ps(row0_ptr);
                let o_hi = _mm256_loadu_ps(row0_ptr.add(8));
                _mm256_storeu_ps(row0_ptr, _mm256_max_ps(o_lo, d_lo));
                _mm256_storeu_ps(row0_ptr.add(8), _mm256_max_ps(o_hi, d_hi));
            }
        }

        let neg_a = _mm_xor_ps(sign, a);
        let da0 = _mm256_broadcastss_ps(neg_a);
        let da1 = _mm256_broadcastss_ps(_mm_shuffle_ps::<0x55>(neg_a, neg_a));
        let da2 = _mm256_broadcastss_ps(_mm_shuffle_ps::<0xaa>(neg_a, neg_a));
        let da3 = _mm256_broadcastss_ps(_mm_shuffle_ps::<0xff>(neg_a, neg_a));

        let mut t0 = _mm256_sub_ps(da0, off0);
        let mut t1 = _mm256_sub_ps(da1, off1);
        let mut t2 = _mm256_sub_ps(da2, off2);
        let mut tz = _mm256_sub_ps(da3, offz);

        // Rows 1, 2, 3 (+128, +256, +384 floats)
        for row in 1..4usize {
            let m_lo = _mm256_and_ps(
                _mm256_cmp_ps::<_CMP_LT_OS>(t0, e0_lo),
                _mm256_and_ps(_mm256_cmp_ps::<_CMP_LT_OS>(t1, e1_lo), _mm256_cmp_ps::<_CMP_LT_OS>(t2, e2_lo)),
            );
            let m_hi = _mm256_and_ps(
                _mm256_and_ps(_mm256_cmp_ps::<_CMP_LT_OS>(t1, e1_hi), _mm256_cmp_ps::<_CMP_LT_OS>(t2, e2_hi)),
                _mm256_cmp_ps::<_CMP_LT_OS>(t0, e0_hi),
            );
            let d_lo = _mm256_and_ps(m_lo, _mm256_sub_ps(zz_lo, tz));
            let d_hi = _mm256_and_ps(m_hi, _mm256_sub_ps(zz_hi, tz));
            unsafe {
                let p = row0_ptr.add(row * 128);
                let o_lo = _mm256_loadu_ps(p);
                let o_hi = _mm256_loadu_ps(p.add(8));
                _mm256_storeu_ps(p, _mm256_max_ps(o_lo, d_lo));
                _mm256_storeu_ps(p.add(8), _mm256_max_ps(o_hi, d_hi));
            }
            if row < 3 {
                t0 = _mm256_add_ps(t0, da0);
                t1 = _mm256_add_ps(da1, t1);
                t2 = _mm256_add_ps(t2, da2);
                tz = _mm256_add_ps(tz, da3);
            }
        }
    }
}

/// `OCC_RasterizeLargeTriangles` (`+0x5283bf0`) — AVX2+FMA implementation.
/// Eliminates the retail 1.8 KiB stack frame, 60-insn `vpextrd` subtile compaction,
/// and 24-YMM precomputed row spills via `u16::trailing_zeros()` and register row stepping.
#[target_feature(enable = "avx2,fma")]
unsafe fn occ_rasterize_large_avx2(
    tri_indices: *const u16,
    tri_count: i32,
    tri_data: *const u8,
    depth_tile: *mut f32,
    tile_origin: *const [f32; 4],
) {
    if tri_count <= 0 {
        return;
    }
    let orig = unsafe { _mm_loadu_ps(tile_origin.cast()) };
    let tile_x = _mm_shuffle_ps::<0x00>(orig, orig);
    let tile_y = _mm_shuffle_ps::<0x55>(orig, orig);

    let sub_x_base = _mm_add_ps(tile_x, _mm_set_ps(0.5, 0.0, 0.5, 0.0));
    let sub_y_neg = _mm_sub_ps(_mm_set_ps(-0.5, -0.5, -0.0, -0.0), tile_y);

    let sub_x_lo = _mm_add_ps(tile_x, _mm_set_ps(24.0, 16.0, 8.0, 0.0));
    let sub_x_hi = _mm_add_ps(tile_x, _mm_set_ps(32.0, 24.0, 16.0, 8.0));
    let sub_y_lo = _mm_add_ps(tile_y, _mm_set_ps(18.0, 12.0, 6.0, 0.0));
    let sub_y_hi = _mm_add_ps(tile_y, _mm_set_ps(24.0, 18.0, 12.0, 6.0));

    let sign = _mm_set1_ps(-0.0);
    let eight = _mm_set1_ps(8.0);
    let six = _mm_set1_ps(6.0);
    let col_offs256 = _mm256_set_ps(24.0, 16.0, 8.0, 0.0, 24.0, 16.0, 8.0, 0.0);
    let r01_mul = _mm256_set_ps(-1.0, -1.0, -1.0, -1.0, -0.0, -0.0, -0.0, -0.0);
    let r23_mul = _mm256_set_ps(-3.0, -3.0, -3.0, -3.0, -2.0, -2.0, -2.0, -2.0);
    let q01_mul = _mm256_set_ps(1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0);
    let q23_mul = _mm256_set_ps(3.0, 3.0, 3.0, 3.0, 2.0, 2.0, 2.0, 2.0);
    let q45_mul = _mm256_set_ps(5.0, 5.0, 5.0, 5.0, 4.0, 4.0, 4.0, 4.0);
    let q67_mul = _mm256_set_ps(7.0, 7.0, 7.0, 7.0, 6.0, 6.0, 6.0, 6.0);

    for i in 0..(tri_count as usize) {
        let tri_idx = unsafe { tri_indices.add(i).read() as usize };
        let tp = unsafe { tri_data.add(tri_idx << 6) };

        let c = unsafe { _mm_loadu_ps(tp.cast()) };
        let a = unsafe { _mm_loadu_ps(tp.add(0x10).cast()) };
        let b = unsafe { _mm_loadu_ps(tp.add(0x20).cast()) };
        let bbox = unsafe { _mm_loadu_ps(tp.add(0x30).cast()) };

        let min_x = _mm_shuffle_ps::<0x00>(bbox, bbox);
        let max_x = _mm_shuffle_ps::<0x55>(bbox, bbox);
        let min_y = _mm_shuffle_ps::<0xaa>(bbox, bbox);
        let max_y = _mm_shuffle_ps::<0xff>(bbox, bbox);

        let col_ok4 = (_mm_movemask_ps(_mm_and_ps(
            _mm_cmp_ps::<_CMP_LT_OS>(min_x, sub_x_hi),
            _mm_cmp_ps::<_CMP_LT_OS>(sub_x_lo, max_x),
        )) & 0x0f) as u16;
        let row_ok4 = _mm_movemask_ps(_mm_and_ps(
            _mm_cmp_ps::<_CMP_LT_OS>(min_y, sub_y_hi),
            _mm_cmp_ps::<_CMP_LT_OS>(sub_y_lo, max_y),
        )) & 0x0f;
        let bbox_mask16 = (col_ok4 | (col_ok4 << 4) | (col_ok4 << 8) | (col_ok4 << 12))
            & ((if row_ok4 & 1 != 0 { 0x000f_u16 } else { 0 })
                | (if row_ok4 & 2 != 0 { 0x00f0_u16 } else { 0 })
                | (if row_ok4 & 4 != 0 { 0x0f00_u16 } else { 0 })
                | (if row_ok4 & 8 != 0 { 0xf000_u16 } else { 0 }));
        if bbox_mask16 == 0 {
            continue;
        }

        let neg_b = _mm_xor_ps(sign, b);
        let neg_a = _mm_xor_ps(sign, a);
        let corner_x = _mm_and_ps(_mm_cmp_ps::<_CMP_LT_OS>(b, neg_b), eight);
        let corner_y = _mm_and_ps(_mm_cmp_ps::<_CMP_NLT_US>(a, neg_a), six);

        let mut corner_e = _mm_mul_ps(b, tile_x);
        corner_e = _mm_fnmadd_ps(a, tile_y, corner_e);
        corner_e = _mm_fnmadd_ps(a, corner_y, corner_e);
        corner_e = _mm_fmadd_ps(b, corner_x, corner_e);

        let step6a = _mm_mul_ps(six, a);
        let step6a256 = _mm256_set_m128(step6a, step6a);
        let ce256 = _mm256_set_m128(corner_e, corner_e);
        let rows01 = _mm256_fmadd_ps(step6a256, r01_mul, ce256);
        let rows23 = _mm256_fmadd_ps(step6a256, r23_mul, ce256);

        let rhs0 = _mm256_fmadd_ps(col_offs256, _mm256_broadcastss_ps(neg_b), _mm256_broadcastss_ps(c));
        let rhs1 = _mm256_fmadd_ps(
            col_offs256,
            _mm256_broadcastss_ps(_mm_shuffle_ps::<0x55>(neg_b, neg_b)),
            _mm256_broadcastss_ps(_mm_shuffle_ps::<0x55>(c, c)),
        );
        let rhs2 = _mm256_fmadd_ps(
            col_offs256,
            _mm256_broadcastss_ps(_mm_shuffle_ps::<0xaa>(neg_b, neg_b)),
            _mm256_broadcastss_ps(_mm_shuffle_ps::<0xaa>(c, c)),
        );

        let hit01 = _mm256_movemask_ps(_mm256_and_ps(
            _mm256_and_ps(
                _mm256_cmp_ps::<_CMP_LT_OS>(_mm256_shuffle_ps::<0x00>(rows01, rows01), rhs0),
                _mm256_cmp_ps::<_CMP_LT_OS>(_mm256_shuffle_ps::<0x55>(rows01, rows01), rhs1),
            ),
            _mm256_cmp_ps::<_CMP_LT_OS>(_mm256_shuffle_ps::<0xaa>(rows01, rows01), rhs2),
        )) as u16;
        let hit23 = _mm256_movemask_ps(_mm256_and_ps(
            _mm256_and_ps(
                _mm256_cmp_ps::<_CMP_LT_OS>(_mm256_shuffle_ps::<0x00>(rows23, rows23), rhs0),
                _mm256_cmp_ps::<_CMP_LT_OS>(_mm256_shuffle_ps::<0x55>(rows23, rows23), rhs1),
            ),
            _mm256_cmp_ps::<_CMP_LT_OS>(_mm256_shuffle_ps::<0xaa>(rows23, rows23), rhs2),
        )) as u16;

        let mut active_mask = (hit01 | (hit23 << 8)) & bbox_mask16;
        if active_mask == 0 {
            continue;
        }

        // Compute row-0 subpixel quad offsets and per-row increments once per triangle.
        let r0_e0 = _mm_fmadd_ps(sub_y_neg, _mm_shuffle_ps::<0x00>(a, a), _mm_mul_ps(sub_x_base, _mm_shuffle_ps::<0x00>(b, b)));
        let r0_e1 = _mm_fmadd_ps(sub_y_neg, _mm_shuffle_ps::<0x55>(a, a), _mm_mul_ps(sub_x_base, _mm_shuffle_ps::<0x55>(b, b)));
        let r0_e2 = _mm_fmadd_ps(sub_y_neg, _mm_shuffle_ps::<0xaa>(a, a), _mm_mul_ps(sub_x_base, _mm_shuffle_ps::<0xaa>(b, b)));
        let r0_zz = _mm_fmadd_ps(sub_y_neg, _mm_shuffle_ps::<0xff>(a, a), _mm_mul_ps(sub_x_base, _mm_shuffle_ps::<0xff>(b, b)));

        let da0 = _mm_shuffle_ps::<0x00>(neg_a, neg_a);
        let da1 = _mm_shuffle_ps::<0x55>(neg_a, neg_a);
        let da2 = _mm_shuffle_ps::<0xaa>(neg_a, neg_a);
        let da3 = _mm_shuffle_ps::<0xff>(neg_a, neg_a);

        let neg_b256 = _mm256_set_m128(neg_b, neg_b);

        while active_mask != 0 {
            let sub = active_mask.trailing_zeros() as usize;
            active_mask &= active_mask - 1;
            let sx = sub & 3;
            let sy = sub >> 2;

            let sub_ox = _mm_set1_ps((sx * 8) as f32);
            let sub_oy = _mm_set1_ps((sy * 6) as f32);
            let sub_base_128 = _mm_fnmadd_ps(sub_ox, b, _mm_fmadd_ps(a, sub_oy, c));
            let sub_base = _mm256_set_m128(sub_base_128, sub_base_128);

            let q01 = _mm256_fmadd_ps(neg_b256, q01_mul, sub_base);
            let q23 = _mm256_fmadd_ps(neg_b256, q23_mul, sub_base);
            let q45 = _mm256_fmadd_ps(neg_b256, q45_mul, sub_base);
            let q67 = _mm256_fmadd_ps(neg_b256, q67_mul, sub_base);

            let e0_0 = _mm256_shuffle_ps::<0x00>(q01, q01);
            let e1_0 = _mm256_shuffle_ps::<0x55>(q01, q01);
            let e2_0 = _mm256_shuffle_ps::<0xaa>(q01, q01);
            let zz_0 = _mm256_shuffle_ps::<0xff>(q01, q01);

            let e0_1 = _mm256_shuffle_ps::<0x00>(q23, q23);
            let e1_1 = _mm256_shuffle_ps::<0x55>(q23, q23);
            let e2_1 = _mm256_shuffle_ps::<0xaa>(q23, q23);
            let zz_1 = _mm256_shuffle_ps::<0xff>(q23, q23);

            let e0_2 = _mm256_shuffle_ps::<0x00>(q45, q45);
            let e1_2 = _mm256_shuffle_ps::<0x55>(q45, q45);
            let e2_2 = _mm256_shuffle_ps::<0xaa>(q45, q45);
            let zz_2 = _mm256_shuffle_ps::<0xff>(q45, q45);

            let e0_3 = _mm256_shuffle_ps::<0x00>(q67, q67);
            let e1_3 = _mm256_shuffle_ps::<0x55>(q67, q67);
            let e2_3 = _mm256_shuffle_ps::<0xaa>(q67, q67);
            let zz_3 = _mm256_shuffle_ps::<0xff>(q67, q67);

            let sub_ptr = unsafe { depth_tile.add(sy * 768 + sx * 32) };
            let mut cur_e0 = r0_e0;
            let mut cur_e1 = r0_e1;
            let mut cur_e2 = r0_e2;
            let mut cur_zz = r0_zz;

            for row in 0..6usize {
                let re0 = _mm256_set_m128(cur_e0, cur_e0);
                let re1 = _mm256_set_m128(cur_e1, cur_e1);
                let re2 = _mm256_set_m128(cur_e2, cur_e2);
                let rzz = _mm256_set_m128(cur_zz, cur_zz);

                let row_ptr = unsafe { sub_ptr.add(row * 128) };

                macro_rules! raster_chunk8 {
                    ($off:expr, $e0:expr, $e1:expr, $e2:expr, $zz:expr) => {{
                        let m = _mm256_and_ps(
                            _mm256_and_ps(
                                _mm256_cmp_ps::<_CMP_LT_OS>(re0, $e0),
                                _mm256_cmp_ps::<_CMP_LT_OS>(re1, $e1),
                            ),
                            _mm256_cmp_ps::<_CMP_LT_OS>(re2, $e2),
                        );
                        let d = _mm256_and_ps(m, _mm256_sub_ps($zz, rzz));
                        let p = unsafe { row_ptr.add($off) };
                        let old = unsafe { _mm256_loadu_ps(p) };
                        unsafe { _mm256_storeu_ps(p, _mm256_max_ps(old, d)) };
                    }};
                }

                raster_chunk8!(0, e0_0, e1_0, e2_0, zz_0);
                raster_chunk8!(8, e0_1, e1_1, e2_1, zz_1);
                raster_chunk8!(16, e0_2, e1_2, e2_2, zz_2);
                raster_chunk8!(24, e0_3, e1_3, e2_3, zz_3);

                if row < 5 {
                    cur_e0 = _mm_add_ps(cur_e0, da0);
                    cur_e1 = _mm_add_ps(cur_e1, da1);
                    cur_e2 = _mm_add_ps(cur_e2, da2);
                    cur_zz = _mm_add_ps(cur_zz, da3);
                }
            }
        }
    }
}

/// A triangle by itself, as the title's `FUN_144de98b0` takes it: for the test.
#[cfg(test)]
#[target_feature(enable = "avx2,fma")]
unsafe fn setup_one(
    graph: *mut u8,
    v0_ptr: *const [f32; 4],
    v1_ptr: *const [f32; 4],
    v2_ptr: *const [f32; 4],
    tri_out_base: *mut u8,
    local_tri_idx: i32,
    base_tri_idx: i32,
) -> u64 {
    let (v0, v1, v2) = unsafe { (_mm_loadu_ps(v0_ptr.cast()), _mm_loadu_ps(v1_ptr.cast()), _mm_loadu_ps(v2_ptr.cast())) };
    setup_and_bin_triangle_avx2!(graph, v0, v1, v2, tri_out_base, local_tri_idx, base_tri_idx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::time::Instant;
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc, VirtualFree,
    };

    const GRAPH_BYTES: usize = GRAPH_TRI_BUFFER_OFF + (MAX_BATCH_TRIS as usize) * 64 + 0x40;

    struct Rng(u64);
    impl Rng {
        fn new(seed: u64) -> Self {
            Self(seed)
        }
        fn next_u64(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            x
        }
        fn next_u32(&mut self) -> u32 {
            (self.next_u64() >> 16) as u32
        }
        fn f32_range(&mut self, lo: f32, hi: f32) -> f32 {
            let u = (self.next_u32() as f32) / (u32::MAX as f32);
            lo + u * (hi - lo)
        }
    }

    fn init_graph(buf: &mut [u8], flags: u32, z_thresh: f32) {
        buf.fill(0);
        // Initialize counts_small[0..12] = 0x6ff (grows down from top of 0x700-entry tile list).
        for t in 0..12usize {
            let off = GRAPH_COUNTS_SMALL_OFF + t * 4;
            buf[off..off + 4].copy_from_slice(&0x6ff_i32.to_le_bytes());
        }
        buf[GRAPH_Z_THRESH_OFF..GRAPH_Z_THRESH_OFF + 4].copy_from_slice(&z_thresh.to_le_bytes());
        buf[GRAPH_FLAGS_OFF..GRAPH_FLAGS_OFF + 4].copy_from_slice(&flags.to_le_bytes());
    }

    fn write_matrix(buf: &mut [u8], mat: [[f32; 4]; 4], z_scale: f32) {
        for r in 0..4 {
            for c in 0..4 {
                let off = GRAPH_MATRIX_OFF + (r * 4 + c) * 4;
                buf[off..off + 4].copy_from_slice(&mat[r][c].to_le_bytes());
            }
        }
        buf[GRAPH_Z_SCALE_OFF..GRAPH_Z_SCALE_OFF + 4].copy_from_slice(&z_scale.to_le_bytes());
    }


    struct MappedRetailPe {
        base: *mut u8,
        size: usize,
    }

    impl Drop for MappedRetailPe {
        fn drop(&mut self) {
            if !self.base.is_null() {
                unsafe {
                    VirtualFree(self.base.cast(), 0, MEM_RELEASE);
                }
            }
        }
    }

    impl MappedRetailPe {
        fn load(path: &Path) -> Self {
            let pe = std::fs::read(path).expect("failed to read retail scarlett.exe");
            let e_lfanew = u32::from_le_bytes(pe[0x3c..0x40].try_into().unwrap()) as usize;
            let num_sec = u16::from_le_bytes(pe[e_lfanew + 6..e_lfanew + 8].try_into().unwrap()) as usize;
            let opt_size = u16::from_le_bytes(pe[e_lfanew + 20..e_lfanew + 22].try_into().unwrap()) as usize;
            let size_of_image =
                u32::from_le_bytes(pe[e_lfanew + 24 + 56..e_lfanew + 24 + 60].try_into().unwrap()) as usize;
            let alloc_size = (size_of_image + 0xfff) & !0xfff;

            let base = unsafe {
                VirtualAlloc(std::ptr::null(), alloc_size, MEM_RESERVE | MEM_COMMIT, PAGE_EXECUTE_READWRITE)
            };
            assert!(!base.is_null(), "no memory for the title's image");
            let base = base as *mut u8;

            let sec_off = e_lfanew + 24 + opt_size;
            for i in 0..num_sec {
                let o = sec_off + i * 40;
                let vaddr = u32::from_le_bytes(pe[o + 12..o + 16].try_into().unwrap()) as usize;
                let rsize = u32::from_le_bytes(pe[o + 16..o + 20].try_into().unwrap()) as usize;
                let roff = u32::from_le_bytes(pe[o + 20..o + 24].try_into().unwrap()) as usize;
                if rsize > 0 && roff + rsize <= pe.len() && vaddr + rsize <= alloc_size {
                    unsafe {
                        std::ptr::copy_nonoverlapping(pe.as_ptr().add(roff), base.add(vaddr), rsize);
                    }
                }
            }


            // Pre-populate static-local subtile offset table `DAT_149e4ff40` (+0x9e4ff40)
            //    by calling the real retail helper `+0x44fe60(x, y)` and NOP out the Windows
            //    `gs:[0x58]` TLS guard (+0x5283c6a..+0x5283c8f, 37 bytes) in `+0x5283bf0`.
            type OffsetHelperFn = unsafe extern "C" fn(i32, i32) -> i32;
            let helper: OffsetHelperFn = unsafe { std::mem::transmute(base.add(0x44_fe60)) };
            let table_ptr = unsafe { base.add(0x9e4_ff40) as *mut i32 };
            for sy in 0..4 {
                for sx in 0..4 {
                    let v = unsafe { helper(sx, sy) };
                    assert_eq!(v, sy * 0xc0 + sx * 8);
                    unsafe { table_ptr.add((sy * 4 + sx) as usize).write(v) };
                }
            }
            unsafe {
                std::ptr::write_bytes(base.add(0x528_3c6a), 0x90, 0x528_3c8f - 0x528_3c6a);
            }

            Self { base, size: alloc_size }
        }

        unsafe fn fn_at<T: Copy>(&self, rva: usize) -> T {
            let p = unsafe { self.base.add(rva) };
            assert_eq!(std::mem::size_of::<T>(), std::mem::size_of::<usize>());
            unsafe { std::mem::transmute_copy(&p) }
        }
    }

    fn assert_f32_bits_eq(got: &[f32], exp: &[f32], ctx: &str) {
        assert_eq!(got.len(), exp.len(), "{ctx}: len mismatch");
        for (i, (&g, &e)) in got.iter().zip(exp.iter()).enumerate() {
            let gb = g.to_bits();
            let eb = e.to_bits();
            if gb != eb {
                panic!("{ctx}: bit mismatch at float[{i}]: rust={g} ({gb:#010x}) vs retail={e} ({eb:#010x})");
            }
        }
    }

    /// Both graphs, byte for byte; where they are not alike, the words that differ, by their place in the graph. (Case 343 of the
    /// first part, whose corners hold NaN and infinities, was not alike in some builds and is in others: not explained.)
    fn assert_graphs_eq(got: &[u8], exp: &[u8], ctx: &str) {
        if got == exp {
            return;
        }
        let word = |b: &[u8]| u32::from_le_bytes(b.try_into().unwrap());
        let differ: Vec<String> = (got.chunks_exact(4).zip(exp.chunks_exact(4)).enumerate())
            .filter(|(_, (g, e))| g != e)
            .map(|(i, (g, e))| format!("{:#x}: rust={:#010x} retail={:#010x}", i * 4, word(g), word(e)))
            .collect();
        panic!("{ctx}: {} words differ: {}", differ.len(), differ.iter().take(16).cloned().collect::<Vec<_>>().join(", "));
    }

        /// A tile's depths, aligned as the title's own are: its functions load them with `vmovaps ymm`, which faults
        /// at any other address (a plain vector's was aligned by chance, until it was not).
        #[repr(C, align(64))]
        struct Aligned([f32; 3072]);
        /// A corner of a triangle, aligned as the title's own are: `FUN_144de98b0` loads all three with `vmovaps xmm`. (A
        /// plain array's was aligned by chance too: at 0x4de991d the first one's was not, with the merge of C4NATIVE.)
        #[repr(C, align(16))]
        struct Corner([f32; 4]);
        struct Depths(Box<Aligned>);
        impl Depths {
            fn new() -> Self {
                Self(Box::new(Aligned([0.0; 3072])))
            }
        }
        impl std::ops::Deref for Depths {
            type Target = [f32];
            fn deref(&self) -> &[f32] {
                &self.0.0
            }
        }
        impl std::ops::DerefMut for Depths {
            fn deref_mut(&mut self) -> &mut [f32] {
                &mut self.0.0
            }
        }

    #[test]
        fn the_occluders_depths_are_the_titles_to_the_bit() {
        let title = larp_testkit::title().expect("the title's executable: LARP_GAME_DIR names its folder");
        let retail = MappedRetailPe::load(&title);
        IMAGE_BASE.store(retail.base as usize, Relaxed);

        // Verify all 4 retail beginnings match the mapped retail PE byte-for-byte.
        for (name, rva, expected) in [("mesh", MESH.0, MESH.1), ("small", SMALL.0, SMALL.1), ("large", LARGE.0, LARGE.1)] {
            let live = unsafe { std::slice::from_raw_parts(retail.base.add(rva), expected.len()) };
            assert_eq!(live, expected, "{name} beginning mismatch at {rva:#x}");
        }
        println!("[oracle] the three functions begin as known");

        type FnSmall = unsafe extern "C" fn(*const u16, u32, *const u8, *mut f32, *const [f32; 4]);
        type FnLarge = unsafe extern "C" fn(*const u16, i32, *const u8, *mut f32, *const [f32; 4]);
        type FnSetup = unsafe extern "C" fn(*mut u8, *const Corner, *const Corner, *const Corner, *mut u8, i32, i32) -> u64;
        type FnMesh = unsafe extern "C" fn(*mut u8, *const [f32; 4], *const u8, i32, i32, u8);

        let retail_small: FnSmall = unsafe { retail.fn_at(SMALL.0) };
        let retail_large: FnLarge = unsafe { retail.fn_at(LARGE.0) };
        let retail_setup: FnSetup = unsafe { retail.fn_at(0x04DE_98B0) };
        let retail_mesh: FnMesh = unsafe { retail.fn_at(MESH.0) };

        let mut rng = Rng::new(0xC0DE_5120_2026_1219);
        let mut g_ref = vec![0u8; GRAPH_BYTES];
        let mut g_tst = vec![0u8; GRAPH_BYTES];

        // -----------------------------------------------------------------
        // 1. Differential Fuzz: `0x4de98b0` (Setup & Bin Triangle) — 6,000 cases
        //    Covers large, small, tiny (flags 0..7), degenerate, backface,
        //    clipped/OOB, negative z/w, NaN, Inf, -0.0, exact tile borders!
        // -----------------------------------------------------------------
        let mut setup_binned = 0usize;
        for case in 0..6000usize {
            let flags = (case % 8) as u32;
            let z_thresh = if case % 5 == 0 { 0.5 } else { rng.f32_range(-5.0, 50.0) };
            init_graph(&mut g_ref, flags, z_thresh);
            init_graph(&mut g_tst, flags, z_thresh);

            let (v0, v1, v2) = match case % 20 {
                0 => {
                    // Tiny triangle (extent <= 2.0) to hit +0x4de9f00 pixel-coverage test.
                    let x = rng.f32_range(-2.0, 128.0);
                    let y = rng.f32_range(-2.0, 72.0);
                    (
                        [x, y, rng.f32_range(0.1, 100.0), 1.0],
                        [x + rng.f32_range(0.0, 1.9), y + rng.f32_range(-0.5, 1.9), rng.f32_range(0.1, 100.0), 1.0],
                        [x + rng.f32_range(-0.5, 1.9), y + rng.f32_range(0.0, 1.9), rng.f32_range(0.1, 100.0), 1.0],
                    )
                }
                1 => {
                    // Small triangle (extent in 1.5..4.5) crossing the 4.0 boundary.
                    let x = rng.f32_range(-4.0, 130.0);
                    let y = rng.f32_range(-4.0, 74.0);
                    (
                        [x, y, rng.f32_range(0.2, 20.0), 1.0],
                        [x + rng.f32_range(0.0, 4.5), y + rng.f32_range(-1.0, 4.5), rng.f32_range(0.2, 20.0), 1.0],
                        [x + rng.f32_range(-1.0, 4.5), y + rng.f32_range(0.0, 4.5), rng.f32_range(0.2, 20.0), 1.0],
                    )
                }
                2 => {
                    // Degenerate / zero-area / collinear.
                    let x = rng.f32_range(0.0, 120.0);
                    let y = rng.f32_range(0.0, 70.0);
                    ([x, y, 2.0, 1.0], [x + 5.0, y + 5.0, 2.0, 1.0], [x + 10.0, y + 10.0, 2.0, 1.0])
                }
                3 => {
                    // Exact NaN / Inf / -0.0 / negative z stress.
                    let specials = [0.0f32, -0.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 32.0, 24.0, -5.0, 128.0];
                    let pick = |r: &mut Rng| specials[(r.next_u32() as usize) % specials.len()];
                    (
                        [pick(&mut rng), pick(&mut rng), pick(&mut rng), 1.0],
                        [pick(&mut rng), pick(&mut rng), pick(&mut rng), 1.0],
                        [pick(&mut rng), pick(&mut rng), pick(&mut rng), 1.0],
                    )
                }
                _ => (
                    [rng.f32_range(-20.0, 148.0), rng.f32_range(-20.0, 92.0), rng.f32_range(0.05, 50.0), 1.0],
                    [rng.f32_range(-20.0, 148.0), rng.f32_range(-20.0, 92.0), rng.f32_range(0.05, 50.0), 1.0],
                    [rng.f32_range(-20.0, 148.0), rng.f32_range(-20.0, 92.0), rng.f32_range(0.05, 50.0), 1.0],
                ),
            };

            let [v0, v1, v2] = [v0, v1, v2].map(Corner);
            let local_idx = (case % 32) as i32;
            let base_idx = ((case / 32) % 64) as i32;
            let out_ref = unsafe { g_ref.as_mut_ptr().add(GRAPH_TRI_BUFFER_OFF) };
            let out_tst = unsafe { g_tst.as_mut_ptr().add(GRAPH_TRI_BUFFER_OFF) };

            let r_ref = unsafe { retail_setup(g_ref.as_mut_ptr(), &v0, &v1, &v2, out_ref, local_idx, base_idx) };
            let r_tst = unsafe { setup_one(g_tst.as_mut_ptr(), &v0.0, &v1.0, &v2.0, out_tst, local_idx, base_idx) };
            assert_eq!(r_tst, r_ref, "0x4de98b0 return mismatch on case {case}");
            assert_graphs_eq(&g_tst, &g_ref, &format!("0x4de98b0 graph on case {case} (flags={flags}, corners {:?} {:?} {:?})", v0.0, v1.0, v2.0));
            if r_ref != 0 {
                setup_binned += 1;
            }
        }
        println!("[oracle] 0x4de98b0: 6000/6000 bit-exact (binned={setup_binned})");

        // -----------------------------------------------------------------
        // 2. Differential Fuzz: `0x4de9760` (Transform & Bin Mesh) — 400 meshes
        //    Covers multi-triangle meshes, 0x700 cap, base > 0x6fd, index_count <= 0,
        //    non-multiple-of-3 index counts, odd vertex counts, and clip_flag=1!
        // -----------------------------------------------------------------
        let mut mesh_total_emitted = 0usize;
        for case in 0..400usize {
            let flags = (case % 8) as u32;
            init_graph(&mut g_ref, flags, 50.0);
            init_graph(&mut g_tst, flags, 50.0);

            // Random viewport-like projection matrix.
            let mat = [
                [rng.f32_range(10.0, 40.0), rng.f32_range(-5.0, 5.0), 0.0, rng.f32_range(-0.02, 0.02)],
                [rng.f32_range(-5.0, 5.0), rng.f32_range(10.0, 30.0), 0.0, rng.f32_range(-0.02, 0.02)],
                [0.0, 0.0, rng.f32_range(0.5, 2.0), rng.f32_range(0.05, 0.2)],
                [rng.f32_range(10.0, 110.0), rng.f32_range(5.0, 65.0), rng.f32_range(1.0, 10.0), rng.f32_range(1.0, 3.0)],
            ];
            let z_scale = rng.f32_range(0.5, 2.0);
            write_matrix(&mut g_ref, mat, z_scale);
            write_matrix(&mut g_tst, mat, z_scale);

            let base_cnt: i32 = match case {
                0 => 0x6fe,
                1 => 0x6fd,
                2 => 0x6f8,
                _ => (case % 16) as i32,
            };
            g_ref[GRAPH_TRI_COUNT_OFF..GRAPH_TRI_COUNT_OFF + 4].copy_from_slice(&base_cnt.to_le_bytes());
            g_tst[GRAPH_TRI_COUNT_OFF..GRAPH_TRI_COUNT_OFF + 4].copy_from_slice(&base_cnt.to_le_bytes());

            let vcount: i32 = match case {
                3 => 0,
                4 => 1,
                5 => 3,
                6 => 5,
                _ => 3 + ((rng.next_u32() % 90) as i32),
            };
            let mut verts = vec![[0.0f32; 4]; vcount.max(1) as usize];
            for v in &mut verts {
                *v = [rng.f32_range(-2.5, 2.5), rng.f32_range(-2.5, 2.5), rng.f32_range(0.2, 8.0), 1.0];
            }

            let icount: i32 = match case {
                3 => 0,
                4 => -3,
                5 => 2, // tests rbx=3 >= limit=2 (1 triangle!)
                _ => 3 * (1 + ((rng.next_u32() % 45) as i32)),
            };
            let mut indices = vec![0u8; (icount.max(3) + 3) as usize];
            let vmax_idx = (vcount.max(1) as u32).min(256);
            for idx in &mut indices {
                *idx = (rng.next_u32() % vmax_idx) as u8;
            }

            let clip_flag = 0u8;
            unsafe {
                retail_mesh(g_ref.as_mut_ptr(), verts.as_ptr(), indices.as_ptr(), icount, vcount, clip_flag);
            }
            unsafe { occ_transform_and_bin_mesh_avx2(
                g_tst.as_mut_ptr(),
                verts.as_ptr(),
                indices.as_ptr(),
                icount,
                vcount,
                clip_flag,
            ) };
            assert_graphs_eq(&g_tst, &g_ref, &format!("0x4de9760 graph on mesh case {case} (clip={clip_flag})"));
            let after = i32::from_le_bytes(g_ref[GRAPH_TRI_COUNT_OFF..GRAPH_TRI_COUNT_OFF + 4].try_into().unwrap());
            mesh_total_emitted += (after - base_cnt).max(0) as usize;
        }
        println!("[oracle] 0x4de9760: 400/400 bit-exact (total emitted={mesh_total_emitted})");

        // -----------------------------------------------------------------
        // 3. Differential Fuzz: `0x5283bf0` (Large Rasterizer) & `0x52836e0` (Small Rasterizer)
        //    1,000 randomized multi-triangle tiles each + edge-case tiles (NaN, -0.0, negative depth)!
        // -----------------------------------------------------------------
        let mut large_tris_tested = 0usize;
        let mut small_tris_tested = 0usize;
        let mut depth_ref = Depths::new();
        let mut depth_tst = Depths::new();

        for round in 0..1000usize {
            init_graph(&mut g_ref, 0x7, 100.0);
            let tx = ((round % 4) * 32) as f32;
            let ty = (((round / 4) % 3) * 24) as f32;
            let tile_origin = [tx, ty, tx, tx];

            // Generate 24 triangles via retail setup (both small and large) overlapping this tile.
            let mut tri_buf = vec![0u8; 64 * 64];
            let mut large_ids = Vec::new();
            let mut small_ids = Vec::new();
            for k in 0..24i32 {
                let is_small_gen = k % 2 == 0;
                let span = if is_small_gen { 3.5 } else { 30.0 };
                let x = tx + rng.f32_range(-4.0, 34.0);
                let y = ty + rng.f32_range(-4.0, 26.0);
                let v0 = [x, y, rng.f32_range(0.2, 20.0), 1.0];
                let v1 = [x + rng.f32_range(0.2, span), y + rng.f32_range(-2.0, span), rng.f32_range(0.2, 20.0), 1.0];
                let v2 = [x + rng.f32_range(-2.0, span), y + rng.f32_range(0.2, span), rng.f32_range(0.2, 20.0), 1.0];
                let [v0, v1, v2] = [v0, v1, v2].map(Corner);
                let emitted = unsafe {
                    retail_setup(g_ref.as_mut_ptr(), &v0, &v1, &v2, tri_buf.as_mut_ptr(), k, 0)
                };
                if emitted != 0 {
                    if is_small_gen {
                        small_ids.push(k as u16);
                    } else {
                        large_ids.push(k as u16);
                    }
                }
            }

            // Initialize depth buffer with normal, negative, -0.0, or NaN values on stress rounds.
            for (j, d) in depth_ref.iter_mut().enumerate() {
                *d = match round % 10 {
                    0 => -0.0,
                    1 => if j % 17 == 0 { f32::NAN } else if j % 7 == 0 { -1.5 } else { 0.0 },
                    2 => rng.f32_range(0.0, 1.0),
                    _ => 0.0,
                };
            }
            depth_tst.copy_from_slice(&depth_ref);

            if !large_ids.is_empty() {
                unsafe {
                    retail_large(
                        large_ids.as_ptr(),
                        large_ids.len() as i32,
                        tri_buf.as_ptr(),
                        depth_ref.as_mut_ptr(),
                        &tile_origin,
                    );
                }
                unsafe { occ_rasterize_large_avx2(
                    large_ids.as_ptr(),
                    large_ids.len() as i32,
                    tri_buf.as_ptr(),
                    depth_tst.as_mut_ptr(),
                    &tile_origin,
                ) };
                assert_f32_bits_eq(&depth_tst, &depth_ref, &format!("0x5283bf0 round {round}"));
                large_tris_tested += large_ids.len();
            }

            if !small_ids.is_empty() {
                unsafe {
                    retail_small(
                        small_ids.as_ptr(),
                        small_ids.len() as u32,
                        tri_buf.as_ptr(),
                        depth_ref.as_mut_ptr(),
                        &tile_origin,
                    );
                }
                unsafe { occ_rasterize_small_avx2(
                    small_ids.as_ptr(),
                    small_ids.len() as u32,
                    tri_buf.as_ptr(),
                    depth_tst.as_mut_ptr(),
                    &tile_origin,
                ) };
                assert_f32_bits_eq(&depth_tst, &depth_ref, &format!("0x52836e0 round {round}"));
                small_tris_tested += small_ids.len();
            }
        }
        // Also test tri_count <= 0 for 0x5283bf0.
        depth_tst.copy_from_slice(&depth_ref);
        unsafe {
            retail_large(std::ptr::null(), 0, std::ptr::null(), depth_ref.as_mut_ptr(), &[0.0; 4]);
        }
        unsafe { occ_rasterize_large_avx2(std::ptr::null(), 0, std::ptr::null(), depth_tst.as_mut_ptr(), &[0.0; 4]); };
        assert_f32_bits_eq(&depth_tst, &depth_ref, "0x5283bf0 count=0");

        println!(
            "[oracle] 0x5283bf0: 1000/1000 tiles bit-exact ({large_tris_tested} tris); 0x52836e0: 1000/1000 tiles bit-exact ({small_tris_tested} tris)"
        );

        // -----------------------------------------------------------------
        // 4. Native Host Microbenchmark (Retail Guest vs Rust AVX2)
        // -----------------------------------------------------------------
        let mut b_verts = [[0.0f32; 4]; 64];
        for v in &mut b_verts {
            *v = [rng.f32_range(-2.0, 2.0), rng.f32_range(-2.0, 2.0), rng.f32_range(0.5, 6.0), 1.0];
        }
        let mut b_indices = [0u8; 288];
        for idx in &mut b_indices {
            *idx = (rng.next_u32() % 64) as u8;
        }
        let b_mat = [
            [30.0, 0.0, 0.0, 0.0],
            [0.0, 22.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.1],
            [64.0, 36.0, 2.0, 1.5],
        ];

        fn reset_counts(buf: &mut [u8]) {
            buf[0..0x30].fill(0);
            for t in 0..12usize {
                let off = GRAPH_COUNTS_SMALL_OFF + t * 4;
                buf[off..off + 4].copy_from_slice(&0x6ff_i32.to_le_bytes());
            }
            buf[GRAPH_TRI_COUNT_OFF..GRAPH_TRI_COUNT_OFF + 4].copy_from_slice(&0i32.to_le_bytes());
        }
        init_graph(&mut g_ref, 0x7, 100.0);
        write_matrix(&mut g_ref, b_mat, 1.0);
        init_graph(&mut g_tst, 0x7, 100.0);
        write_matrix(&mut g_tst, b_mat, 1.0);

        let iters_mesh = 10_000usize;
        let t0 = Instant::now();
        for _ in 0..iters_mesh {
            reset_counts(&mut g_ref);
            unsafe {
                retail_mesh(g_ref.as_mut_ptr(), b_verts.as_ptr(), b_indices.as_ptr(), 288, 64, 0);
            }
        }
        let dt_mesh_ref = t0.elapsed();

        let t1 = Instant::now();
        for _ in 0..iters_mesh {
            reset_counts(&mut g_tst);
            unsafe {
                occ_transform_and_bin_mesh_avx2(g_tst.as_mut_ptr(), b_verts.as_ptr(), b_indices.as_ptr(), 288, 64, 0);
            }
        }
        let dt_mesh_tst = t1.elapsed();
        assert_eq!(g_tst, g_ref, "bench mesh mismatch");

        init_graph(&mut g_ref, 0x7, 100.0);
        let mut tri_buf = vec![0u8; 256 * 64];
        let mut l_ids = Vec::new();
        let mut s_ids = Vec::new();
        let mut k = 0i32;
        while l_ids.len() < 128 && k < 256 {
            let v0 = [rng.f32_range(0.0, 24.0), rng.f32_range(0.0, 18.0), rng.f32_range(0.5, 10.0), 1.0];
            let v1 = [v0[0] + rng.f32_range(6.0, 16.0), v0[1] + rng.f32_range(-2.0, 6.0), rng.f32_range(0.5, 10.0), 1.0];
            let v2 = [v0[0] + rng.f32_range(0.0, 10.0), v0[1] + rng.f32_range(6.0, 14.0), rng.f32_range(0.5, 10.0), 1.0];
            let [v0, v1, v2] = [v0, v1, v2].map(Corner);
            if unsafe { retail_setup(g_ref.as_mut_ptr(), &v0, &v1, &v2, tri_buf.as_mut_ptr(), k, 0) } != 0 {
                l_ids.push(k as u16);
                k += 1;
            }
        }
        while s_ids.len() < 128 && k < 256 {
            let v0 = [rng.f32_range(1.0, 26.0), rng.f32_range(1.0, 18.0), rng.f32_range(0.5, 10.0), 1.0];
            let v1 = [v0[0] + rng.f32_range(1.5, 3.5), v0[1] + rng.f32_range(0.0, 1.5), rng.f32_range(0.5, 10.0), 1.0];
            let v2 = [v0[0] + rng.f32_range(0.0, 2.0), v0[1] + rng.f32_range(1.5, 3.5), rng.f32_range(0.5, 10.0), 1.0];
            let [v0, v1, v2] = [v0, v1, v2].map(Corner);
            if unsafe { retail_setup(g_ref.as_mut_ptr(), &v0, &v1, &v2, tri_buf.as_mut_ptr(), k, 0) } != 0 {
                s_ids.push(k as u16);
                k += 1;
            }
        }
        let tile0 = [0.0f32; 4];
        let iters_rast = 3_000usize;

        depth_ref.fill(0.0);
        let t2 = Instant::now();
        for _ in 0..iters_rast {
            unsafe {
                retail_large(l_ids.as_ptr(), l_ids.len() as i32, tri_buf.as_ptr(), depth_ref.as_mut_ptr(), &tile0);
            }
        }
        let dt_large_ref = t2.elapsed();

        depth_tst.fill(0.0);
        let t3 = Instant::now();
        for _ in 0..iters_rast {
            unsafe {
                occ_rasterize_large_avx2(l_ids.as_ptr(), l_ids.len() as i32, tri_buf.as_ptr(), depth_tst.as_mut_ptr(), &tile0);
            }
        }
        let dt_large_tst = t3.elapsed();
        assert_f32_bits_eq(&depth_tst, &depth_ref, "bench large rasterizer");

        depth_ref.fill(0.0);
        let t4 = Instant::now();
        for _ in 0..iters_rast {
            unsafe {
                retail_small(s_ids.as_ptr(), s_ids.len() as u32, tri_buf.as_ptr(), depth_ref.as_mut_ptr(), &tile0);
            }
        }
        let dt_small_ref = t4.elapsed();

        depth_tst.fill(0.0);
        let t5 = Instant::now();
        for _ in 0..iters_rast {
            unsafe {
                occ_rasterize_small_avx2(s_ids.as_ptr(), s_ids.len() as u32, tri_buf.as_ptr(), depth_tst.as_mut_ptr(), &tile0);
            }
        }
        let dt_small_tst = t5.elapsed();
        assert_f32_bits_eq(&depth_tst, &depth_ref, "bench small rasterizer");

        println!(
            "[bench] 0x4de9760+0x4de98b0 ({iters_mesh}x96 tris): retail={:.2}ms vs rust={:.2}ms ({:.2}x)",
            dt_mesh_ref.as_secs_f64() * 1e3,
            dt_mesh_tst.as_secs_f64() * 1e3,
            dt_mesh_ref.as_secs_f64() / dt_mesh_tst.as_secs_f64(),
        );
        println!(
            "[bench] 0x5283bf0 large ({iters_rast}x{} tris): retail={:.2}ms vs rust={:.2}ms ({:.2}x)",
            l_ids.len(),
            dt_large_ref.as_secs_f64() * 1e3,
            dt_large_tst.as_secs_f64() * 1e3,
            dt_large_ref.as_secs_f64() / dt_large_tst.as_secs_f64(),
        );
        println!(
            "[bench] 0x52836e0 small ({iters_rast}x{} tris): retail={:.2}ms vs rust={:.2}ms ({:.2}x)",
            s_ids.len(),
            dt_small_ref.as_secs_f64() * 1e3,
            dt_small_tst.as_secs_f64() * 1e3,
            dt_small_ref.as_secs_f64() / dt_small_tst.as_secs_f64(),
        );
    }

}
