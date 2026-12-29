//! C3LIGHT: the previous position of what the wind moves, with the wind and the time of the frame before
//! (docs/topics/grain.md "Leaves and their motion").
//!
//! A mesh program gives the pixel stage each vertex' place in this frame and in the last; their difference is the motion vector
//! the upscaler looks up the last picture with. Most of the title's programs that sway work the sway out twice, the second time
//! with the frame before's time (0x60c of the frame's constants, beside 0x608) and wind (the second element of the wind's
//! buffer, 0x2a8 bytes each), as its compute program for the ray tracing's trees does (`aff8936db59182b7`). [`ROWS`] are those
//! that do it once: 49 mesh programs, among them 21 of the 33 for leaves without bones. They move this frame's swayed place by the
//! last frame's matrices alone, so with the camera still a leaf in the wind has a vector of zero.
//!
//! Here the stretch of code that works both places out (`from..to`) runs twice: first a copy that reads the time and the wind
//! before, whose previous position is kept in registers the program does not use; then the title's own, and the kept position is
//! put in the place of its previous one if the host's word says so ([`USER_LEAF_SWAY`]). Everything else is the title's. What the
//! copy overwrites and the code after it reads as it was is saved and put back; the scalars go through lanes of a VGPR, which
//! `crate::ir` takes for plain copies.
//!
//! The rows come from the code of all 10,546 vertex and mesh programs in the title's archive, by what it does: a previous
//! position that follows the present wind and time and no earlier one. Each stretch is entered at its start and left at its end
//! alone, with the same lanes, and has nothing in it but arithmetic and reads. Not among them: the far trees' pictures
//! (`MS_VS_OctaSLODWind`, `VS_Octa...Wind...`), whose code goes other ways, and the vertex programs.

use super::super::shader::USER_LEAF_SWAY;
use crate::native::{HwStage, NativeProgram, RootParam, RootType};

/// One program (by the length and [`super::code_key`] of its code) and the stretch that runs twice, in bytes.
struct Row {
    len: usize,
    fnv: u64,
    from: usize,
    to: usize,
    /// The VGPRs of the previous position.
    out: [u8; 4],
    /// The registers from before the stretch that it overwrites and the code still reads.
    scalars: &'static [u8],
    vectors: &'static [u8],
    vcc: bool,
    /// SGPRs the program names nowhere: a pair for the lanes that take the kept position, one for the host's word, a pair for VCC.
    mask: u8,
    word: u8,
    held: u8,
    /// The first VGPR above those it names.
    spare: u8,
    /// The reads of the time and of the wind, and the branches that pass the stretch by.
    time: &'static [u16],
    wind: &'static [u16],
    jumps: &'static [u16],
}

const ROWS: &[Row] = include!("sway_rows.rs");

/// Bytes from the time to the last frame's, and from the wind to the last frame's.
const TIME: u32 = 4;
const WIND: u32 = 0x2a8;

const S_MOV_B32: u32 = 0xBE80_0300;
const S_MOV_B64: u32 = 0xBE80_0400;
const VCC: u32 = 106;

const fn s_mov(code: u32, to: u32, from: u32) -> u32 {
    code | to << 16 | from
}

/// `v_mov_b32 v<to>, v<from>`.
const fn v_mov(to: u32, from: u32) -> u32 {
    0x7E00_0200 | to << 17 | 256 + from
}

/// The lanes of parking VGPRs for `scalars` (ascending): a register pair side by side, as a mask of 64 lanes must stay one, and
/// nothing else beside another.
fn lanes(scalars: &[u8]) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = Vec::new();
    let mut lane = 0;
    for (i, &s) in scalars.iter().enumerate() {
        if s % 2 == 1 && i > 0 && scalars[i - 1] == s - 1 {
            continue;
        }
        out.push((s.into(), lane));
        if s % 2 == 0 && scalars.get(i + 1) == Some(&(s + 1)) {
            out.push((u32::from(s) + 1, lane + 1));
        }
        lane += 3;
    }
    out
}

/// `title`, a program's code, with the stretch of `row` twice, and the VGPRs it then has. `word`: the SGPR the host's word comes
/// in. `earlier`: whether the copy, and whether the title's own, reads the time and the wind before.
fn twice(title: &[u8], row: &Row, word: u8, earlier: [bool; 2]) -> (Vec<u8>, u16) {
    let title: Vec<u32> = title.as_chunks::<4>().0.iter().map(|&w| u32::from_le_bytes(w)).collect();
    let (from, to) = (row.from / 4, row.to / 4);
    let kept = u32::from(row.spare);
    let vectors = kept + row.out.len() as u32;
    let parking = vectors + row.vectors.len() as u32;
    let scalars = lanes(row.scalars);
    let place = |lane: u32| (parking + lane / 30, 128 + lane % 30);
    let last = scalars.last().map_or(parking, |s| parking + s.1 / 30 + 1);
    let stretch = |earlier: bool| {
        let mut code = title[from..to].to_vec();
        for (reads, by) in [(row.time, TIME), (row.wind, WIND)] {
            for &at in reads.iter().filter(|_| earlier) {
                // (The second word of a scalar read begins with its offset.)
                code[usize::from(at) / 4 - from + 1] += by;
            }
        }
        code
    };

    let mut out = vec![s_mov(S_MOV_B32, row.word.into(), word.into())];
    let first = out.len();
    out.extend(&title[..from]);
    // Save.
    out.extend(row.vectors.iter().zip(vectors..).map(|(&v, to)| v_mov(to, v.into())));
    for &(s, lane) in &scalars {
        let (v, k) = place(lane);
        out.extend([0xD761_0000 | v, s | k << 9]); // v_writelane_b32
    }
    if row.vcc {
        out.push(s_mov(S_MOV_B64, row.held.into(), VCC));
    }
    out.extend(stretch(earlier[0]));
    // Keep the previous position, put back what was saved.
    out.extend(row.out.iter().zip(kept..).map(|(&v, to)| v_mov(to, v.into())));
    for &(s, lane) in &scalars {
        let (v, k) = place(lane);
        out.extend([0xD760_0000 | s, 256 + v | k << 9]); // v_readlane_b32
    }
    out.extend(row.vectors.iter().zip(vectors..).map(|(&v, from)| v_mov(v.into(), from)));
    if row.vcc {
        out.push(s_mov(S_MOV_B64, VCC, row.held.into()));
    }
    out.extend(stretch(earlier[1]));
    // The kept one if the word is not 0: s_cmp_lg_u32, s_cselect_b64 mask, exec, 0, and v_cndmask_b32 by the mask.
    let (mask, word) = (u32::from(row.mask), u32::from(row.word));
    out.extend([0xBF07_8000 | word, 0x8580_807E | mask << 16]);
    for (&v, kept) in row.out.iter().zip(kept..) {
        let v = u32::from(v);
        out.extend([0xD501_0000 | v, 256 + v | (256 + kept) << 9 | mask << 18]);
    }
    let more = (out.len() - first - to) as u32;
    out.extend(&title[to..]);
    // (A branch counts words from the one after it: those within the stretch and its copy go with them.)
    for &at in row.jumps {
        out[first + usize::from(at) / 4] += more;
    }
    (out.iter().flat_map(|w| w.to_le_bytes()).collect(), last as u16)
}

fn row_of(code: &[u8]) -> Option<&'static Row> {
    if !ROWS.iter().any(|r| r.len == code.len()) {
        return None;
    }
    let fnv = super::code_key(code);
    ROWS.iter().find(|r| r.len == code.len() && r.fnv == fnv)
}

/// `LARP_LEAF_SWAY=0`: the title's code.
fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| !std::env::var("LARP_LEAF_SWAY").is_ok_and(|v| matches!(v.trim(), "0" | "off")))
}

/// Gives `native`, as the title has it, its previous position if it is one of [`ROWS`].
pub(in crate::emit) fn apply(native: &mut NativeProgram) {
    if on() && native.stage == HwStage::Ms && native.wave64 {
        put(native, earlier());
    }
}

fn put(native: &mut NativeProgram, earlier: [bool; 2]) {
    let Some(row) = row_of(&native.code) else { return };
    // The host's word: a parameter after the title's own, in the SGPR after theirs.
    let user = native.layout.iter().map(|e| u32::from(e.user_data) + e.sgprs).max().unwrap_or(0) as u8;
    let (code, vgprs) = twice(&native.code, row, native.stage.user_sgpr(user), earlier);
    native.code = code;
    native.vgprs = native.vgprs.max(vgprs);
    native.layout.push(RootParam {
        root: RootType::Other(USER_LEAF_SWAY),
        table_offset_dwords: 0,
        sgprs: 1,
        base_register: 0,
        user_data: user,
        slot: 0,
    });
}

/// Whether [`apply`] changed it.
pub(super) fn applied(native: &NativeProgram) -> bool {
    native.layout.last().is_some_and(|e| e.root == RootType::Other(USER_LEAF_SWAY))
}

#[cfg(not(test))]
fn earlier() -> [bool; 2] {
    [true, false]
}

#[cfg(test)]
thread_local! {
    /// What a test on this thread has [`apply`] do in place of its own.
    pub(in crate::emit) static EARLIER: std::cell::Cell<[bool; 2]> = const { std::cell::Cell::new([true, false]) };
}

#[cfg(test)]
fn earlier() -> [bool; 2] {
    EARLIER.get()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx10::decode;

    /// The rows hold what the splice asks of them.
    #[test]
    fn c3light_the_rows_of_the_sway_are_sound() {
        assert_eq!(ROWS.len(), 43);
        for r in ROWS {
            let at = format!("{:#x}", r.fnv);
            assert!(r.from < r.to && r.to < r.len && (r.from | r.to | r.len) % 4 == 0, "{at}");
            assert!(r.time.iter().chain(r.wind).all(|&x| (r.from..r.to).contains(&x.into())), "{at}");
            assert!(!r.time.is_empty() && r.jumps.iter().all(|&x| usize::from(x) < r.from), "{at}");
            assert!(r.scalars.is_sorted() && r.vectors.is_sorted(), "{at}");
            let own = [r.word, r.mask, r.mask + 1, r.held, r.held + 1];
            let named = if r.vcc { 5 } else { 3 };
            assert!(own[..named].iter().all(|s| *s < 104 && !r.scalars.contains(s)), "{at}");
            assert!(r.mask % 2 == 0 && r.held % 2 == 0 && r.word & !1 != r.mask, "{at}");
            assert!(!r.vcc || r.held != r.mask && r.word & !1 != r.held, "{at}");
            assert!(r.vectors.iter().chain(&r.out).all(|&v| v < r.spare), "{at}");
            assert_eq!(ROWS.iter().filter(|o| (o.len, o.fnv) == (r.len, r.fnv)).count(), 1, "{at}");
        }
    }

    /// Pairs stay pairs, and no two of another kind lie side by side.
    #[test]
    fn c3light_a_mask_is_saved_as_a_pair() {
        assert_eq!(lanes(&[0, 1, 3, 4, 5, 8, 9, 11]), [(0, 0), (1, 1), (3, 3), (4, 6), (5, 7), (8, 9), (9, 10), (11, 12)]);
        assert!(lanes(&[]).is_empty());
    }

    /// A stretch of four instructions, passed by with a branch: the copy reads what was before, the title's own follows as it is, and
    /// the branch still ends at the program's end.
    #[test]
    fn c3light_the_stretch_runs_twice() {
        static ROW: Row = Row {
            len: 48,
            fnv: 0,
            from: 4,
            to: 40,
            out: [1, 2, 3, 4],
            scalars: &[2, 3, 7],
            vectors: &[1],
            vcc: true,
            mask: 40,
            word: 42,
            held: 44,
            spare: 6,
            time: &[4],
            wind: &[12],
            jumps: &[0],
        };
        let title: Vec<u8> = [
            0xBF85_000Au32,            // s_cbranch_scc1 to the last
            0xF420_0082, 0xFA00_0608,  // s_buffer_load_dword s2, s[4:7], 0x608
            0xF420_00C4, 0xFA00_00A0,  // s_buffer_load_dword s3, s[8:11], 0xa0
            0x1002_0202,               // v_mul_f32 v1, s2, v1
            0x1004_0203,               // v_mul_f32 v2, s3, v1
            0x7E06_0301, 0x7E08_0301,  // v_mov_b32 v3, v1; v_mov_b32 v4, v1
            0xBF80_0000,               // s_nop
            0xBF80_0000,
            0xBF81_0000, // s_endpgm
        ]
        .iter()
        .flat_map(|w| w.to_le_bytes())
        .collect();
        let (code, vgprs) = twice(&title, &ROW, 25, [true, false]);
        assert_eq!(vgprs, 6 + 4 + 1 + 1);
        let list = decode(&code).expect("code");
        let names: Vec<_> = list.iter().map(|i| i.name().unwrap_or("?")).collect();
        let stretch =
            ["s_buffer_load_dword", "s_buffer_load_dword", "v_mul_f32", "v_mul_f32", "v_mov_b32", "v_mov_b32", "s_nop"];
        let want: Vec<&str> = ["s_mov_b32", "s_cbranch_scc1"]
            .into_iter()
            .chain(["v_mov_b32", "v_writelane_b32", "v_writelane_b32", "v_writelane_b32", "s_mov_b64"])
            .chain(stretch)
            .chain(["v_mov_b32"; 4])
            .chain(["v_readlane_b32", "v_readlane_b32", "v_readlane_b32", "v_mov_b32", "s_mov_b64"])
            .chain(stretch)
            .chain(["s_cmp_lg_u32", "s_cselect_b64"])
            .chain(["v_cndmask_b32"; 4])
            .chain(["s_nop", "s_endpgm"])
            .collect();
        assert_eq!(names, want);
        let offsets: Vec<u32> = list.iter().filter(|i| i.name() == Some("s_buffer_load_dword")).map(|i| i.words[1] & 0x1F_FFFF).collect();
        assert_eq!(offsets, [0x60c, 0x348, 0x608, 0xa0]);
        let branch = &list[1];
        assert_eq!(branch.offset + 4 + 4 * (branch.words[0] & 0xFFFF) as usize, list.last().expect("one").offset);
    }
}
