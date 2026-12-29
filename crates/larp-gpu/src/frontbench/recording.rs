// C4MESH. SPDX-License-Identifier: GPL-3.0-or-later
//! What recording a mesh draw costs the processor, by the form it is drawn in (docs/topics/core3-card.md "Mesh programs as vertex
//! programs"): the change of the pipeline and the draw apart. Nothing recorded here runs. By hand:
//! `cargo test -p larp-gpu --lib -- --ignored c4card_recording_bench --nocapture`.

use super::*;

/// Draws a list, and lists a step.
const LIST: u32 = 4096;
const TIMES: usize = 60;
/// Programs of a form, and the pipelines of each (they differ in their depth bias).
const PROGRAMS: u32 = 8;
const BIASES: i32 = 8;
const TABLE: u32 = 65536;

type Step<'a> = &'a dyn Fn(&ID3D12GraphicsCommandList6, u32);

impl Bench {
    /// Records the list [`TIMES`] times: `set`, then `draw`, for each draw; what each of the two took, the middle of all lists.
    fn recorded(&mut self, name: &str, set: Step, draw: Step) {
        let now = crate::host::send_tsc;
        let (began, first) = (Instant::now(), now());
        let mut took = [Vec::new(), Vec::new()];
        for _ in 0..TIMES {
            self.ready(false);
            let mut sums = [0u64; 2];
            for k in 0..LIST {
                // SAFETY: an open list of ours, a constant of its root signature.
                unsafe { self.list.SetGraphicsRoot32BitConstants(0, 1, (&raw const k).cast(), 0) };
                let a = now();
                set(&self.list, k);
                let b = now();
                draw(&self.list, k);
                let c = now();
                sums = [sums[0] + b - a, sums[1] + c - b];
            }
            // SAFETY: an open list, which never runs.
            unsafe { self.list.Close() }.expect("closed");
            self.card.reopen();
            took[0].push(sums[0]);
            took[1].push(sums[1]);
        }
        let ns = began.elapsed().as_nanos() as f64 / (now() - first) as f64 / f64::from(LIST);
        let [set, draw] = took.map(|mut t| {
            t.sort_unstable();
            t[TIMES / 2] as f64 * ns
        });
        println!("{set:8.1} + {draw:8.1} = {:8.1} ns  {name}", set + draw);
    }
}

/// [`RECORD`] whose vertex program takes the group's number from the draw itself, without a stream (shader model 6.8).
fn numbered_by_the_draw() -> String {
    RECORD
        .replace("uint g : GROUP", "uint n : SV_InstanceID, uint s : SV_StartInstanceLocation")
        .replace("uint p = v / 3;", "uint g = n + s; uint p = v / 3;")
}

/// A buffer the processor writes, with `words`.
fn uploaded(b: &Bench, words: &[u32]) -> ID3D12Resource {
    let made = buffer(&b.card, D3D12_HEAP_TYPE_UPLOAD, words.len() as u64 * 4, false);
    // SAFETY: a buffer of ours, as long as the words.
    unsafe {
        let mut to = std::ptr::null_mut();
        made.Map(0, None, Some(&mut to)).expect("mapped");
        std::ptr::copy_nonoverlapping(words.as_ptr(), to.cast::<u32>(), words.len());
    }
    made
}

#[test]
#[ignore = "a measurement of the processor, about 60 s; run by hand (DXC: the compiler)"]
fn c4card_recording_bench() {
    let mut b = Bench::new();
    let mut extended = D3D12_FEATURE_DATA_D3D12_OPTIONS21::default();
    // SAFETY: a feature's own struct.
    let said = unsafe {
        b.card.device.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS21, (&raw mut extended).cast(), size_of_val(&extended) as u32)
    };
    println!("declared by the card: the numbers of a draw in the program {said:?}, {:?}, indirect tier {:?}", extended.ExtendedCommandInfoSupported, extended.ExecuteIndirectTier);
    // The group's number from the draw itself, without a stream.
    let start = numbered_by_the_draw();
    let ps = compiled(PIXEL, "ps_6_6", &[("ATTR", 6)]);
    let with = |k: u32| [("PRIMS", 120), ("SALT", k * 2 + 1), ("VERTEX", 1)];
    let all = |make: &dyn Fn(u32, i32) -> ID3D12PipelineState| -> Vec<_> {
        (0..BIASES).flat_map(|bias| (0..PROGRAMS).map(move |k| (k, bias))).map(|(k, bias)| make(k, bias)).collect()
    };
    let codes = |source: &str, target: &str, n: usize| -> Vec<_> { (0..PROGRAMS).map(|k| compiled(source, target, &with(k)[..n])).collect() };
    let (ms, vs, ss) = (codes(RECORD, "ms_6_6", 2), codes(RECORD, "vs_6_6", 3), codes(&start, "vs_6_8", 3));
    let mesh = all(&|k, bias| b.mesh_of(&ms[k as usize], &ps, bias));
    let stream = all(&|k, bias| b.vertex_with(&vs[k as usize], &ps, &[group_input()], bias));
    let plain = all(&|k, bias| b.vertex_with(&ss[k as usize], &ps, &[], bias));

    let upload = |words: Vec<u32>| uploaded(&b, &words);
    let table = upload((0..TABLE).flat_map(|g| [384, 1, 0, g]).collect());
    let numbers = upload((0..TABLE).collect());
    let title = upload((0..LIST).flat_map(|_| [1, 1, 1, 0]).collect());
    let turned = upload((0..LIST).flat_map(|_| [384, 1, 0, 0]).collect());
    // SAFETY: a live buffer.
    let view = D3D12_VERTEX_BUFFER_VIEW { BufferLocation: unsafe { numbers.GetGPUVirtualAddress() }, SizeInBytes: TABLE * 4, StrideInBytes: 4 };
    let (groups, draws) = (b.signature_of(D3D12_INDIRECT_ARGUMENT_TYPE_DISPATCH_MESH, 16), b.signature_of(D3D12_INDIRECT_ARGUMENT_TYPE_DRAW, 16));
    let roots: Vec<_> = [D3D12_SHADER_VISIBILITY_MESH, D3D12_SHADER_VISIBILITY_VERTEX]
        .map(|seen| [16, 15].map(|words| root_seen(&b.card.device, false, words, seen)))
        .into_iter()
        .collect();

    // SAFETY (all steps): an open list of ours that never runs, live objects.
    let begin = |l: &ID3D12GraphicsCommandList6, k: u32| unsafe {
        if k == 0 {
            l.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            l.IASetVertexBuffers(0, Some(&[view]));
        }
    };
    let from = |k: u32| u64::from(k) * 16;
    let nothing: Step = &|_, _| ();
    let direct: Step = &|l, _| unsafe { l.DispatchMesh(1, 1, 1) };
    let indirect: Step = &|l, k| unsafe { l.ExecuteIndirect(&groups, 1, &title, from(k), None, 0) };
    let instanced: Step = &|l, _| unsafe { l.DrawInstanced(384, 1, 0, 0) };
    let record: Step = &|l, k| unsafe { l.ExecuteIndirect(&draws, 1, &turned, from(k), None, 0) };
    let counted: Step = &|l, k| unsafe { l.ExecuteIndirect(&draws, TABLE, &table, 0, &title, from(k)) };
    let counted_few: Step = &|l, k| unsafe { l.ExecuteIndirect(&draws, 256, &table, 0, &title, from(k)) };
    let as_mesh = [("nothing drawn", nothing), ("direct", direct), ("indirect", indirect)];
    let as_vertices = [
        ("nothing drawn", nothing),
        ("direct", instanced),
        ("a draw's record", record),
        ("the title's record as a count of 65,536", counted),
        ("the title's record as a count of 256", counted_few),
    ];
    b.recorded("nothing set, nothing drawn", nothing, nothing);
    for (form, pipelines, ways) in
        [("mesh", &mesh, &as_mesh[..]), ("vertex, numbers in a stream", &stream, &as_vertices[..]), ("vertex, numbers of the draw", &plain, &as_vertices[..])]
    {
        // One pipeline; another each draw; each second one a vertex program's without inputs, as the title's are between its mesh draws.
        let set = |l: &ID3D12GraphicsCommandList6, p: &ID3D12PipelineState| unsafe { l.SetPipelineState(p) };
        let one: Step = &|l, k| {
            begin(l, k);
            if k == 0 {
                set(l, &pipelines[0]);
            }
        };
        let every: Step = &|l, k| {
            begin(l, k);
            set(l, &pipelines[k as usize % pipelines.len()]);
        };
        // (The stream and the topology again with every pipeline.)
        let again: Step = &|l, k| {
            begin(l, 0);
            set(l, &pipelines[k as usize % pipelines.len()]);
        };
        let between: Step = &|l, k| {
            begin(l, k);
            set(l, if k % 2 == 0 { &pipelines[k as usize / 2 % pipelines.len()] } else { &plain[(k as usize / 2 + 7) % plain.len()] });
        };
        for &(way, draw) in ways {
            b.recorded(&format!("{form}, {way}: one pipeline"), one, draw);
            b.recorded(&format!("{form}, {way}: another pipeline each draw"), every, draw);
            let mixed: Step = &|l, k| if k % 2 == 0 { draw(l, k) } else { instanced(l, k) };
            b.recorded(&format!("{form}, {way}: every second draw a plain vertex program's"), between, mixed);
        }
        b.recorded(&format!("{form}, direct: another pipeline, stream and topology each draw"), again, ways[1].1);
    }
    for (seen, pair) in ["the mesh", "the vertex"].iter().zip(&roots) {
        let root: Step = &|l, k| unsafe { l.SetGraphicsRootSignature(&pair[k as usize % 2]) };
        b.recorded(&format!("a root signature for {seen} program, nothing drawn"), root, nothing);
    }
}

/// The bench, for threads that make pipelines with it: they call the device alone, which any thread may, and read the rest.
struct Makes<'a>(&'a Bench);
// SAFETY: see above; `Bench::pixels` is not touched by them.
unsafe impl Sync for Makes<'_> {}
/// What they made.
struct Made(ID3D12PipelineState);
// SAFETY: a D3D12 object is free-threaded.
unsafe impl Send for Made {}

impl Makes<'_> {
    /// (A call, so that threads share the wrapper and not its field.)
    fn bench(&self) -> &Bench {
        self.0
    }

    /// `make(k)` for each of `n`, by every thread of the machine but two.
    fn all(&self, n: usize, make: impl Fn(&Bench, u32) -> ID3D12PipelineState + Sync) -> Vec<ID3D12PipelineState> {
        use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
        let next = AtomicUsize::new(0);
        let threads = std::thread::available_parallelism().map_or(4, |t| t.get().saturating_sub(2).max(1));
        let mut made: Vec<(usize, Made)> = std::thread::scope(|s| {
            let one = || {
                let mut mine = Vec::new();
                loop {
                    let k = next.fetch_add(1, Relaxed);
                    if k >= n {
                        return mine;
                    }
                    mine.push((k, Made(make(self.bench(), k as u32))));
                }
            };
            let all: Vec<_> = (0..threads).map(|_| s.spawn(one)).collect();
            all.into_iter().flat_map(|t| t.join().expect("made")).collect()
        });
        made.sort_by_key(|m| m.0);
        made.into_iter().map(|m| m.1.0).collect()
    }
}

/// What lies in the processor's caches before a list.
#[derive(Clone, Copy, PartialEq)]
enum Caches {
    /// All that the list before it used.
    Warm,
    /// Nothing of ours.
    Empty,
    /// All but the pipelines' own first 16 KiB, from the object's address on.
    WithoutObjects,
    /// Nothing, but each pipeline's first lines are asked for four draws ahead.
    AskedFor(usize),
}

/// Asks for `lines` of a pipeline, or puts them out of the caches.
fn lines(p: &ID3D12PipelineState, lines: usize, out: bool) {
    use core::arch::x86_64::{_MM_HINT_T0, _mm_clflush, _mm_prefetch};
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEMORY_BASIC_INFORMATION, VirtualQuery};
    let at = p.as_raw() as usize & !63;
    let end = if out {
        // SAFETY: plain data filled in by the query.
        let mut m: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: a query into a local struct.
        let known = unsafe { VirtualQuery(at as *const _, &mut m, size_of_val(&m)) } != 0 && m.State == MEM_COMMIT;
        if known { m.BaseAddress as usize + m.RegionSize } else { at }
    } else {
        usize::MAX
    };
    for line in (0..lines).map(|n| at + n * 64).take_while(|&line| line < end) {
        // SAFETY: a hint takes any address; a line put out lies in the committed pages asked for above.
        unsafe {
            if out { _mm_clflush(line as *const u8) } else { _mm_prefetch::<_MM_HINT_T0>(line as *const i8) }
        }
    }
}

/// The same with as many programs as a frame of the title's has, each drawn with once a list, and with the caches emptied before a list:
/// the driver's own part of a pipeline then comes from memory, as in the game, where threads share the caches with all it does.
#[test]
#[ignore = "a measurement of the processor, about 90 s; run by hand (DXC: the compiler)"]
fn c4card_cold_recording_bench() {
    const PIPELINES: usize = 512;
    const LISTS: usize = 40;
    let mut b = Bench::new();
    let ps = compiled(PIXEL, "ps_6_6", &[("ATTR", 6)]);
    let with = |k: u32| [("PRIMS", 120), ("SALT", k * 2 + 1), ("VERTEX", 1)];
    let start = numbered_by_the_draw();
    let began = Instant::now();
    let makes = Makes(&b);
    let mesh = makes.all(PIPELINES, |b, k| b.mesh_of(&compiled(RECORD, "ms_6_6", &with(k)[..2]), &ps, 0));
    let stream = makes.all(PIPELINES, |b, k| b.vertex_with(&compiled(RECORD, "vs_6_6", &with(k)), &ps, &[group_input()], 0));
    let plain = makes.all(PIPELINES, |b, k| b.vertex_with(&compiled(&start, "vs_6_8", &with(k)), &ps, &[], 0));
    println!("{} programs, all made in {:.1} s", PIPELINES * 3, began.elapsed().as_secs_f32());

    let upload = |words: Vec<u32>| uploaded(&b, &words);
    let table = upload((0..TABLE).flat_map(|g| [384, 1, 0, g]).collect());
    let numbers = upload((0..TABLE).collect());
    let title = upload((0..PIPELINES).flat_map(|_| [1, 1, 1, 0]).collect());
    // SAFETY: a live buffer.
    let view = D3D12_VERTEX_BUFFER_VIEW { BufferLocation: unsafe { numbers.GetGPUVirtualAddress() }, SizeInBytes: TABLE * 4, StrideInBytes: 4 };
    let (groups, draws) = (b.signature_of(D3D12_INDIRECT_ARGUMENT_TYPE_DISPATCH_MESH, 16), b.signature_of(D3D12_INDIRECT_ARGUMENT_TYPE_DRAW, 16));
    let from = |k: u32| u64::from(k) * 16;
    // SAFETY (all steps): an open list of ours that never runs, live objects.
    let direct: Step = &|l, _| unsafe { l.DispatchMesh(1, 1, 1) };
    let indirect: Step = &|l, k| unsafe { l.ExecuteIndirect(&groups, 1, &title, from(k), None, 0) };
    let instanced: Step = &|l, _| unsafe { l.DrawInstanced(384, 1, 0, 0) };
    let counted: Step = &|l, k| unsafe { l.ExecuteIndirect(&draws, TABLE, &table, 0, &title, from(k)) };

    // More than twice the largest cache of the processors this is for.
    let mut other = vec![1u64; 256 << 17];
    let now = crate::host::send_tsc;
    for (caches, how) in [
        (Caches::Warm, "warm"),
        (Caches::Empty, "caches empty"),
        (Caches::WithoutObjects, "warm but for the objects' first 16 KiB"),
        (Caches::AskedFor(16), "caches empty, 16 lines asked for ahead"),
        (Caches::AskedFor(64), "caches empty, 64 lines asked for ahead"),
    ] {
        for (form, pipelines, way, draw) in [
            ("mesh", &mesh, "direct", direct),
            ("mesh", &mesh, "indirect", indirect),
            ("vertex, numbers in a stream", &stream, "direct", instanced),
            ("vertex, numbers in a stream", &stream, "the title's record as a count", counted),
            ("vertex, numbers of the draw", &plain, "direct", instanced),
            ("vertex, numbers of the draw", &plain, "the title's record as a count", counted),
        ] {
            let (began, first) = (Instant::now(), now());
            let mut took = [Vec::new(), Vec::new()];
            for turn in 0..LISTS {
                if matches!(caches, Caches::Empty | Caches::AskedFor(_)) {
                    other.iter_mut().step_by(8).for_each(|w| *w = w.wrapping_mul(3));
                }
                if caches == Caches::WithoutObjects {
                    pipelines.iter().for_each(|p| lines(p, 256, true));
                }
                b.ready(false);
                // SAFETY: an open list of ours.
                unsafe {
                    b.list.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                    b.list.IASetVertexBuffers(0, Some(&[view]));
                }
                // (An order that no pattern of the processor's follows.)
                let nth = |k: usize| &pipelines[(k * 211 + turn * 37) % PIPELINES];
                let mut sums = [0u64; 2];
                for k in 0..PIPELINES {
                    if let Caches::AskedFor(n) = caches {
                        lines(nth(k + 4), n, false);
                    }
                    let word = k as u32;
                    // SAFETY: an open list of ours, a constant of its root signature.
                    unsafe { b.list.SetGraphicsRoot32BitConstants(0, 1, (&raw const word).cast(), 0) };
                    let one = now();
                    // SAFETY: an open list and a live pipeline.
                    unsafe { b.list.SetPipelineState(nth(k)) };
                    let two = now();
                    draw(&b.list, word);
                    sums = [sums[0] + two - one, sums[1] + now() - two];
                }
                // SAFETY: an open list, which never runs.
                unsafe { b.list.Close() }.expect("closed");
                b.card.reopen();
                took[0].push(sums[0]);
                took[1].push(sums[1]);
            }
            let ns = began.elapsed().as_nanos() as f64 / (now() - first) as f64 / PIPELINES as f64;
            let [set, draw] = took.map(|mut t| {
                t.sort_unstable();
                t[LISTS / 2] as f64 * ns
            });
            println!("{set:8.1} + {draw:8.1} = {:8.1} ns  {how}: {form}, {way}", set + draw);
        }
    }
    assert_ne!(other[0], 0);
}
