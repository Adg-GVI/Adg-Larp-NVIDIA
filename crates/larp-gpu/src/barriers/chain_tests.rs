//! CGBJ C3DROPIT: the chain's rules on recorded sequences, without a device, and the barriers it
//! leaves on the card, with D3D12's debug layer.

use super::super::{
    ACCESS_COPY_DEST, ACCESS_INDIRECT_ARGUMENT, FULL, LAYOUT_COPY_DEST, LAYOUT_RENDER_TARGET, WHOLE,
};
use super::*;

const PIXEL: u32 = 0x10;
const VERTEX: u32 = 0x8;
const TARGET: u32 = 0x40;
const UAV: u32 = ACCESS_UNORDERED_ACCESS;
const SRV: u32 = ACCESS_SHADER_RESOURCE;

fn g(sync: [u32; 2], access: [u32; 2]) -> Global {
    Global { sync, access }
}

fn tex(at: usize, sync: [u32; 2], access: [u32; 2], layout: [u32; 2]) -> Texture {
    Texture { sync, access, layout, resource: at as *mut _, sub: WHOLE, flags: 0 }
}

/// What a list gets.
#[derive(Clone)]
enum Event {
    Barrier(Vec<Global>, Vec<Texture>),
    Dispatch,
    Indirect,
    Draw,
    Copy,
}

/// A list under the chain: its events as the host gets them.
#[derive(Default)]
struct Recorded {
    state: State,
    events: Vec<Event>,
}

impl Recorded {
    /// One event of the title's, with the cut on or not, as [`List`] takes it.
    fn add(&mut self, on: bool, event: Event) -> &mut Self {
        let events = &mut self.events;
        let mut out = |g: &[Global], t: &[Texture]| events.push(Event::Barrier(g.to_vec(), t.to_vec()));
        match &event {
            Event::Barrier(g, t) if on => return { self.state.title(g, t, &mut out); self },
            Event::Dispatch => self.state.dispatch(on, false, &mut out),
            Event::Indirect => self.state.dispatch(on, true, &mut out),
            Event::Barrier(..) | Event::Draw | Event::Copy => self.state.work(&mut out),
        }
        self.events.push(event);
        self
    }

    fn title(&mut self, globals: &[Global], textures: &[Texture]) -> &mut Self {
        self.add(true, Event::Barrier(globals.to_vec(), textures.to_vec()))
    }

    fn calls(&self) -> Vec<(&[Global], &[Texture])> {
        let mut calls = Vec::new();
        for e in &self.events {
            if let Event::Barrier(g, t) = e {
                calls.push((&g[..], &t[..]));
            }
        }
        calls
    }
}

const START: Global = Global { sync: [SYNC_ALL_SHADING; 2], access: [UAV, UAV | SRV] };

#[test]
fn inside_a_chain_a_barrier_waits_for_compute_alone() {
    let mut r = Recorded::default();
    r.title(&[START], &[]).add(true, Event::Dispatch);
    r.title(&[START], &[]).add(true, Event::Dispatch);
    let calls = r.calls();
    assert_eq!(calls[0].0[0].sync, [SYNC_ALL_SHADING, SYNC_COMPUTE_SHADING], "the start waits for all it names");
    assert_eq!(calls[1].0[0].sync, [SYNC_COMPUTE_SHADING; 2]);
    // The draw is behind all of it.
    r.add(true, Event::Draw);
    let wait = r.calls()[2].0[0];
    assert_eq!((wait.sync, wait.access), ([SYNC_COMPUTE_SHADING, SYNC_ALL_SHADING], [UAV, UAV | SRV]));
    assert!(!r.state.live(), "the chain ended");
    r.title(&[START], &[]).add(true, Event::Dispatch);
    assert_eq!(r.calls()[3].0[0].sync[0], SYNC_ALL_SHADING, "a new chain behind the draw");
}

/// The far windows' culling (a1f6cdf8874960a9): dispatches, then a call naming a texture and the
/// depth buffer alone, then draws of the counts the dispatches wrote.
#[test]
fn a_call_of_textures_alone_hands_the_buffers_over() {
    let kept = tex(1, [SYNC_ALL_SHADING; 2], [SRV, UAV], [LAYOUT_GENERIC_READ, LAYOUT_UNORDERED_ACCESS]);
    let depth = tex(2, [SYNC_ALL_SHADING, 0x20], [SRV, 0x20], [LAYOUT_GENERIC_READ, 4]);
    let target = tex(3, [SYNC_ALL_SHADING, TARGET], [SRV, 0x8], [LAYOUT_GENERIC_READ, LAYOUT_RENDER_TARGET]);
    assert_eq!(hands_over(true, &[], &[kept, depth]), (true, false));
    assert_eq!(hands_over(true, &[], &[target]), (true, false));
    // Between compute passes: the title's own, still to be handed over.
    assert_eq!(hands_over(true, &[], &[kept]), (false, true));
    // No dispatch before it, or a barrier of the title's for the buffers.
    assert_eq!(hands_over(false, &[], &[depth]), (false, false));
    assert_eq!(hands_over(true, &[START], &[depth]), (false, false));
    assert_eq!(hands_over(true, &[FULL], &[]), (false, false));
    assert!(HANDOVER.orders_indirect() && HANDOVER.global_takes());
    // It starts no chain, and a dispatch behind it leaves it wide.
    let mut r = Recorded::default();
    r.title(&[HANDOVER], &[depth]).add(true, Event::Dispatch);
    assert_eq!(r.calls()[0].0[0], HANDOVER);
}

#[test]
fn the_start_must_make_the_writes_before_it_available() {
    for (start, narrows) in [
        (g([SYNC_ALL_SHADING; 2], [SRV, UAV]), false),
        (g([SYNC_ALL_SHADING; 2], [UAV, SRV]), true),
        (g([SYNC_ALL_SHADING; 2], [0, 0]), true),
        (g([SYNC_ALL_SHADING, SYNC_COMPUTE_SHADING], [UAV, SRV]), false),
        (g([SYNC_COMPUTE_SHADING, SYNC_ALL_SHADING], [UAV, SRV]), false),
    ] {
        let mut r = Recorded::default();
        r.title(&[start], &[]).add(true, Event::Dispatch);
        r.title(&[g([SYNC_ALL_SHADING, SYNC_COMPUTE_SHADING], [UAV, SRV])], &[]).add(true, Event::Dispatch);
        assert_eq!(r.calls()[1].0[0].sync[0] == SYNC_COMPUTE_SHADING, narrows, "{start:?}");
    }
    // All work: any access before only behind a start that had any.
    let all = g([SYNC_ALL; 2], [0, 0]);
    for (start, narrows) in [(g([SYNC_ALL; 2], [UAV, UAV]), false), (FULL, true), (START, false)] {
        let mut r = Recorded::default();
        r.title(&[start], &[]).add(true, Event::Dispatch).title(&[all], &[]).add(true, Event::Dispatch);
        assert_eq!(r.calls().last().unwrap().0[0].sync[0] == SYNC_COMPUTE_SHADING, narrows, "{start:?}");
    }
}

#[test]
fn an_indirect_records_fetch_stays_waited_for() {
    let mut r = Recorded::default();
    r.title(&[FULL], &[]).add(true, Event::Indirect).title(&[FULL], &[]).add(true, Event::Dispatch);
    assert_eq!(r.calls()[1].0[0].sync, [SYNC_COMPUTE_SHADING | SYNC_EXECUTE_INDIRECT, SYNC_ALL]);
    // What names the fetch after is left as it is ahead of a dispatch.
    let fetch = g([SYNC_COMPUTE_SHADING, SYNC_EXECUTE_INDIRECT | SYNC_COMPUTE_SHADING], [UAV, ACCESS_INDIRECT_ARGUMENT | SRV]);
    r.title(&[fetch], &[]).add(true, Event::Indirect);
    assert_eq!(r.calls()[2].0[0], fetch);
}

#[test]
fn textures_narrow_from_layouts_compute_uses() {
    let read = SRV | ACCESS_COPY_SOURCE;
    let written = tex(1, [SYNC_ALL_SHADING, SYNC_ALL_SHADING | SYNC_COPY], [UAV, read], [LAYOUT_UNORDERED_ACCESS, LAYOUT_GENERIC_READ]);
    let again = tex(1, [SYNC_ALL_SHADING | SYNC_COPY, SYNC_COMPUTE_SHADING], [read, UAV], [LAYOUT_GENERIC_READ, LAYOUT_UNORDERED_ACCESS]);
    // Behind a start of all shading, the copies' read stays.
    let mut r = Recorded::default();
    r.title(&[START], &[]).add(true, Event::Dispatch);
    r.title(&[], &[written]).add(true, Event::Dispatch).title(&[], &[again]).add(true, Event::Dispatch);
    let calls = r.calls();
    assert_eq!(calls[1].1[0].sync, [SYNC_COMPUTE_SHADING, SYNC_COMPUTE_SHADING | SYNC_COPY]);
    assert_eq!((calls[2].1[0].sync, calls[2].1[0].access), ([SYNC_COMPUTE_SHADING | SYNC_COPY, SYNC_COMPUTE_SHADING], [read, UAV]));
    // Behind one of all work no copy is left.
    let mut r = Recorded::default();
    r.title(&[FULL], &[]).add(true, Event::Dispatch).title(&[], &[again]).add(true, Event::Dispatch);
    assert_eq!((r.calls()[1].1[0].sync[0], r.calls()[1].1[0].access[0]), (SYNC_COMPUTE_SHADING, SRV));
    // A target leaves its layout: as it is, and the chain is over.
    let target = tex(2, [TARGET, SYNC_ALL_SHADING | SYNC_COPY], [0x8, read], [LAYOUT_RENDER_TARGET, LAYOUT_GENERIC_READ]);
    r.title(&[START], &[target]);
    assert_eq!(r.state.level, 1, "unless the call starts one");
    assert_eq!(r.state.textures[0].sync, target.sync);
    r.title(&[], &[target]);
    assert_eq!(r.state.level, 0);
}

#[test]
fn a_texture_handed_to_pixels_alone_is_not_taken_from_compute() {
    let to_pixels = tex(1, [SYNC_COMPUTE_SHADING, PIXEL | SYNC_COPY], [UAV, SRV | ACCESS_COPY_SOURCE], [LAYOUT_UNORDERED_ACCESS, LAYOUT_GENERIC_READ]);
    let back = tex(1, [SYNC_ALL_SHADING | SYNC_COPY, SYNC_COMPUTE_SHADING], [SRV | ACCESS_COPY_SOURCE, UAV], [LAYOUT_GENERIC_READ, LAYOUT_UNORDERED_ACCESS]);
    let mut r = Recorded::default();
    r.title(&[FULL], &[]).add(true, Event::Dispatch).title(&[], &[to_pixels]).add(true, Event::Dispatch);
    r.title(&[], &[back]).add(true, Event::Dispatch);
    assert_eq!(r.calls()[2].1[0].sync, back.sync);
}

#[test]
fn the_wait_owed_goes_ahead_of_what_waits_for_pixels_alone() {
    let to_shaders = g([SYNC_COMPUTE_SHADING, SYNC_ALL_SHADING], [UAV, SRV]);
    let from_pixels = tex(1, [PIXEL, TARGET], [SRV, 0x8], [LAYOUT_SHADER_RESOURCE, LAYOUT_RENDER_TARGET]);
    let mut r = Recorded::default();
    r.title(&[to_shaders], &[]).add(true, Event::Dispatch).title(&[], &[from_pixels]).add(true, Event::Draw);
    let calls = r.calls();
    assert_eq!(calls.len(), 3);
    assert_eq!(calls[1].0, [g([SYNC_COMPUTE_SHADING, SYNC_ALL_SHADING], [UAV, SRV])]);
    assert_eq!(calls[2].1[0].sync, from_pixels.sync);
}

#[test]
fn the_wait_owed_is_recorded_once_or_said_by_an_entry() {
    let to_shaders = g([SYNC_COMPUTE_SHADING, SYNC_ALL_SHADING], [UAV, SRV]);
    let any = g([SYNC_COMPUTE_SHADING, SYNC_ALL_SHADING], [0, 0]);
    // Owed twice, one wait; any access among them makes it any.
    let mut r = Recorded::default();
    r.title(&[to_shaders], &[]).add(true, Event::Dispatch).title(&[any], &[]).add(true, Event::Dispatch);
    r.add(true, Event::Copy).add(true, Event::Draw);
    let calls = r.calls();
    assert_eq!(calls.len(), 3);
    assert_eq!(calls[2].0, [any]);
    // An entry behind says it.
    let mut r = Recorded::default();
    r.title(&[to_shaders], &[]).add(true, Event::Dispatch).title(&[to_shaders], &[]).add(true, Event::Draw);
    assert_eq!(r.calls().len(), 2);
    // The cut goes off in the middle: what is held and owed is recorded all the same.
    let mut r = Recorded::default();
    r.title(&[to_shaders], &[]).add(true, Event::Dispatch).title(&[START], &[]).add(false, Event::Dispatch);
    assert_eq!(r.calls()[1].0, [START]);
    let mut r = Recorded::default();
    r.title(&[to_shaders], &[]).add(true, Event::Dispatch).add(false, Event::Dispatch).add(false, Event::Barrier(vec![FULL], vec![]));
    assert_eq!(r.calls()[1].0, [to_shaders]);
    assert!(!r.state.live());
}

// ---- every ordering the title's barriers give is still given ----

/// The stages of a SyncBefore or SyncAfter.
fn stages(sync: u32) -> u32 {
    let mut all = sync & !(SYNC_ALL | SYNC_ALL_SHADING);
    if sync & SYNC_ALL_SHADING != 0 {
        all |= VERTEX | PIXEL | SYNC_COMPUTE_SHADING;
    }
    if sync & SYNC_ALL != 0 { u32::MAX } else { all }
}

/// The accesses of an access value.
fn accesses(access: u32) -> u32 {
    if access == ACCESS_COMMON { u32::MAX } else { access }
}

/// Something later work may have to be behind: a use by stage `stage`, with the access it wrote
/// (none: a read), or a texture's change of layout; of the buffers (0) or texture `of`. D3D12's
/// barriers on it so far: the stages ordered behind it, and the accesses its data is visible to
/// per stage.
struct Source {
    of: usize,
    stage: u32,
    wrote: Option<u32>,
    available: bool,
    ordered: u32,
    visible: Vec<(u32, u32)>,
}

impl Source {
    fn behind(&mut self, of: Option<usize>, sync: [u32; 2], access: [u32; 2]) {
        if of.is_some_and(|of| of != self.of) {
            return;
        }
        let direct = stages(sync[0]) & self.stage != 0;
        if !direct && stages(sync[0]) & self.ordered == 0 {
            return;
        }
        self.available |= direct && self.wrote.is_some_and(|w| accesses(access[0]) & w != 0);
        self.ordered |= stages(sync[1]);
        if self.available {
            self.visible.push((stages(sync[1]), accesses(access[1])));
        }
    }

    fn sees(&self, stage: u32, access: u32) -> bool {
        self.visible.iter().any(|v| v.0 & stage != 0 && v.1 & access != 0)
    }
}

/// What each command and each change of layout of `events` is behind, in order: for the k-th such
/// thing and each source before it, the stages and accesses of it that are ordered.
fn orderings(events: &[Event]) -> Vec<Vec<bool>> {
    let uses = |e: &Event| -> Vec<(u32, &[u32], Option<u32>)> {
        // (stage, accesses it may have, the one it writes by)
        const SHADER: &[u32] = &[UAV, SRV, ACCESS_CONSTANT_BUFFER];
        let compute = (SYNC_COMPUTE_SHADING, SHADER, Some(UAV));
        let fetch = (SYNC_EXECUTE_INDIRECT, &[ACCESS_INDIRECT_ARGUMENT][..], None);
        match e {
            Event::Dispatch => vec![compute],
            Event::Indirect => vec![compute, fetch],
            Event::Draw => vec![(VERTEX, SHADER, None), (PIXEL, SHADER, Some(UAV)), (TARGET, &[0x8], Some(0x8)), fetch],
            Event::Copy => vec![(SYNC_COPY, &[ACCESS_COPY_SOURCE, ACCESS_COPY_DEST], Some(ACCESS_COPY_DEST))],
            Event::Barrier(..) => Vec::new(),
        }
    };
    let mut sources: Vec<Source> = Vec::new();
    let mut all = Vec::new();
    for event in events {
        if let Event::Barrier(globals, textures) = event {
            let mut changed = Vec::new();
            for t in textures {
                let of = t.resource as usize;
                all.push(sources.iter().filter(|s| s.of == of).map(|s| (s.ordered | s.stage) & stages(t.sync[0]) != 0).collect());
                changed.push(Source {
                    of,
                    stage: 0,
                    wrote: None,
                    available: true,
                    ordered: stages(t.sync[1]),
                    visible: vec![(stages(t.sync[1]), accesses(t.access[1]))],
                });
            }
            // One call's entries stand beside each other.
            for s in &mut sources {
                let before = (s.ordered, s.available);
                let (mut ordered, mut available) = before;
                for (of, sync, access) in globals
                    .iter()
                    .map(|g| (None, g.sync, g.access))
                    .chain(textures.iter().map(|t| (Some(t.resource as usize), t.sync, t.access)))
                {
                    s.behind(of, sync, access);
                    ordered |= s.ordered;
                    available |= s.available;
                    (s.ordered, s.available) = before;
                }
                (s.ordered, s.available) = (ordered, available);
            }
            sources.extend(changed);
            continue;
        }
        let uses = uses(event);
        let mut behind = Vec::new();
        for s in &sources {
            for (stage, accesses, _) in &uses {
                behind.push(s.ordered & stage != 0);
                behind.extend(accesses.iter().map(|&a| s.sees(*stage, a)));
            }
        }
        all.push(behind);
        for of in 0..3 {
            // (A record is fetched from a buffer.)
            let of_it = uses.iter().filter(|u| of == 0 || u.0 != SYNC_EXECUTE_INDIRECT);
            sources.extend(of_it.map(|&(stage, _, wrote)| Source { of, stage, wrote, available: false, ordered: 0, visible: Vec::new() }));
        }
    }
    all
}

/// Random lists of the title's kind of barriers and commands, with the cut going on and off:
/// every order and every visibility the barriers as the title made them give (by D3D12's rules:
/// first scopes, second scopes, chains, availability and visibility, and the changes of layout of
/// one texture) the barriers recorded give too.
#[test]
fn every_ordering_of_the_titles_barriers_stands() {
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut pick = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 33) as usize % n
    };
    let read = SRV | ACCESS_COPY_SOURCE;
    // The states a texture is taken from and to: layout, access, syncs.
    let states: [(u32, u32, &[u32]); 5] = [
        (LAYOUT_UNORDERED_ACCESS, UAV, &[SYNC_COMPUTE_SHADING, SYNC_ALL_SHADING, SYNC_ALL]),
        (
            LAYOUT_GENERIC_READ,
            read,
            &[SYNC_COMPUTE_SHADING | SYNC_COPY, PIXEL | SYNC_COPY, SYNC_ALL_SHADING | SYNC_COPY, PIXEL | SYNC_COMPUTE_SHADING | SYNC_COPY, SYNC_ALL],
        ),
        (LAYOUT_RENDER_TARGET, 0x8, &[TARGET]),
        (LAYOUT_COPY_DEST, ACCESS_COPY_DEST, &[SYNC_COPY]),
        (LAYOUT_COMMON, ACCESS_COMMON, &[SYNC_ALL, SYNC_ALL_SHADING]),
    ];
    let befores = [SYNC_ALL, SYNC_ALL_SHADING, SYNC_COMPUTE_SHADING, PIXEL, SYNC_COPY, PIXEL | SYNC_COMPUTE_SHADING, SYNC_COMPUTE_SHADING | SYNC_EXECUTE_INDIRECT];
    let pairs = [[0, 0], [UAV, UAV], [UAV, SRV], [UAV, UAV | SRV], [UAV, ACCESS_INDIRECT_ARGUMENT | SRV], [SRV, UAV], [ACCESS_COPY_DEST, SRV], [UAV, 0x2 | SRV]];
    let (mut narrowed, mut lists) = (0, 0);
    for _ in 0..60_000 {
        let mut at = [pick(5), pick(5)];
        let mut asked = Vec::new();
        for _ in 0..4 + pick(10) {
            let event = match pick(10) {
                0..5 => {
                    let globals = (0..pick(3)).map(|_| g([befores[pick(7)], befores[pick(7)]], pairs[pick(8)])).collect();
                    let mut textures = Vec::new();
                    for t in 0..2 {
                        if pick(3) == 0 {
                            let to = pick(5);
                            let (a, b) = (states[at[t]], states[to]);
                            let sync = [a.2[pick(a.2.len())], b.2[pick(b.2.len())]];
                            textures.push(tex(t + 1, sync, [a.1, b.1], [a.0, b.0]));
                            at[t] = to;
                        }
                    }
                    Event::Barrier(globals, textures)
                }
                5..8 => Event::Dispatch,
                8 => Event::Indirect,
                _ => [Event::Draw, Event::Copy][pick(2)].clone(),
            };
            let empty = matches!(&event, Event::Barrier(g, t) if g.is_empty() && t.is_empty());
            if !empty {
                asked.push((pick(12) != 0, event));
            }
        }
        // What may follow the list.
        asked.push((true, [Event::Draw, Event::Copy][pick(2)].clone()));
        let mut r = Recorded::default();
        for (on, event) in &asked {
            r.add(*on, event.clone());
        }
        assert!(!r.state.live());
        let title: Vec<Event> = asked.into_iter().map(|a| a.1).collect();
        let syncs = |e: &[Event]| -> Vec<[u32; 2]> {
            e.iter().flat_map(|e| if let Event::Barrier(g, t) = e { g.iter().map(|g| g.sync).chain(t.iter().map(|t| t.sync)).collect() } else { Vec::new() }).collect()
        };
        let changed = syncs(&title) != syncs(&r.events);
        narrowed += usize::from(changed);
        lists += 1;
        if !changed {
            continue;
        }
        let (want, have) = (orderings(&title), orderings(&r.events));
        assert_eq!(want.len(), have.len());
        for (k, (want, have)) in want.iter().zip(&have).enumerate() {
            assert_eq!(want.len(), have.len());
            let lost = want.iter().zip(have).position(|(w, h)| *w && !*h);
            let text = |e: &[Event]| {
                e.iter()
                    .map(|e| match e {
                        Event::Barrier(g, t) => format!(
                            "{g:x?} {:x?}",
                            t.iter().map(|t| (t.resource as usize, t.sync, t.access, t.layout)).collect::<Vec<_>>()
                        ),
                        Event::Dispatch => "dispatch".into(),
                        Event::Indirect => "indirect".into(),
                        Event::Draw => "draw".into(),
                        Event::Copy => "copy".into(),
                    })
                    .collect::<Vec<_>>()
                    .join("\n  ")
            };
            assert_eq!(lost, None, "thing {k}\ntitle:\n  {}\nrecorded:\n  {}", text(&title), text(&r.events));
        }
    }
    // (The test says nothing unless the chain did something.)
    assert!(narrowed * 4 > lists, "{narrowed} of {lists} lists narrowed");
}

// ---- on the card ----

mod card {
    use super::*;
    use crate::ported::testcard::{Card, buffer_desc, compute_program, word};
    use windows::Win32::Graphics::Direct3D12::*;
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R32_UINT, DXGI_SAMPLE_DESC};

    /// Each thread adds one to the sum of its neighbours' words (what the passes before wrote), so a pass
    /// that runs beside the one before it gives other numbers.
    const STEP: &str = "RWByteAddressBuffer b : register(u0); cbuffer C : register(b0) { uint from, to; };
        [numthreads(64, 1, 1)] void main(uint3 id : SV_DispatchThreadID) {
            uint n = 65536u; uint sum = 0u;
            for (uint k = 0u; k < 64u; k++) { sum += b.Load(4u * (from * n + (id.x * 769u + k * 4099u) % n)); }
            b.Store(4u * (to * n + id.x), sum * 31u + id.x);
        }";

    pub(crate) fn program(card: &Card, source: &str, constants: u32) -> (ID3D12RootSignature, ID3D12PipelineState) {
        let params = [
            crate::host::root_param_constants(0, constants),
            crate::host::root_param_descriptor(D3D12_ROOT_PARAMETER_TYPE_UAV, 0),
        ];
        let root = crate::host::root_signature_from_params(&card.device, &params).expect("a root signature");
        let code = compute_program(source);
        // SAFETY: the code and root signature live through the call.
        let pso = unsafe {
            card.device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&root),
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                ..Default::default()
            })
        };
        (root, pso.expect("a pipeline"))
    }

    fn texture(card: &Card) -> ID3D12Resource {
        let device: ID3D12Device10 = card.device.cast().expect("ID3D12Device10");
        let desc = D3D12_RESOURCE_DESC1 {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: 64,
            Height: 64,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_R32_UINT,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS | D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
            ..Default::default()
        };
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let mut made: Option<ID3D12Resource> = None;
        // SAFETY: plain creation.
        unsafe {
            device
                .CreateCommittedResource3(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_BARRIER_LAYOUT_UNORDERED_ACCESS, None, None, None, &mut made)
                .expect("a texture");
        }
        made.expect("a texture")
    }

    /// A list of 24 passes, each reading all over what the one before wrote, with a texture taken
    /// to reads and back between them, a copy in the middle, and the rest behind it; the last
    /// pass's words.
    fn passes(card: &mut Card, on: bool) -> (Vec<u32>, usize) {
        const N: usize = 65536;
        let (root, pso) = program(card, STEP, 2);
        let size = 4 * 4 * N as u64;
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let mut made: Option<ID3D12Resource> = None;
        // SAFETY: plain creation.
        unsafe {
            card.device
                .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &buffer_desc(size, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS), D3D12_RESOURCE_STATE_COMMON, None, &mut made)
                .expect("a buffer");
        }
        let work = made.expect("a buffer");
        let (back, data, _) = card.shared(size);
        let t = texture(card);
        let read = SRV | ACCESS_COPY_SOURCE;
        let list = List::new(card.list.clone()).expect("a list");
        let title = |globals: &[Global], textures: &[Texture]| {
            if on {
                list.held(globals, textures);
            } else {
                super::super::super::record(list.seven(), globals, textures);
            }
        };
        let to = |layout: [u32; 2], access: [u32; 2], sync: [u32; 2]| Texture { sync, access, layout, resource: t.as_raw(), sub: WHOLE, flags: 0 };
        // SAFETY: an open list, live objects.
        unsafe {
            let set = |l: &ID3D12GraphicsCommandList| {
                l.SetComputeRootSignature(&root);
                l.SetPipelineState(&pso);
                l.SetComputeRootUnorderedAccessView(1, work.GetGPUVirtualAddress());
            };
            set(list.quiet());
            title(&[FULL], &[]);
            for pass in 0..24u32 {
                let constants = [pass % 2, (pass + 1) % 2];
                list.quiet().SetComputeRoot32BitConstants(0, 2, constants.as_ptr().cast(), 0);
                let l = {
                    if list.live.load(Relaxed) {
                        list.dispatched(on, false);
                    }
                    list.quiet()
                };
                l.Dispatch(N as u32 / 64, 1, 1);
                let wait = [
                    Global { sync: [SYNC_ALL_SHADING; 2], access: [UAV, UAV | SRV] },
                    FULL,
                    Global { sync: [SYNC_COMPUTE_SHADING, SYNC_ALL_SHADING], access: [UAV, UAV] },
                ][pass as usize % 3];
                let change = if pass % 2 == 0 {
                    to([LAYOUT_UNORDERED_ACCESS, LAYOUT_GENERIC_READ], [UAV, read], [SYNC_ALL_SHADING, SYNC_ALL_SHADING | SYNC_COPY])
                } else {
                    to([LAYOUT_GENERIC_READ, LAYOUT_UNORDERED_ACCESS], [read, UAV], [SYNC_ALL_SHADING | SYNC_COPY, SYNC_ALL_SHADING])
                };
                title(&[wait], &[change]);
                if pass == 11 {
                    title(&[Global { sync: [SYNC_COMPUTE_SHADING, SYNC_COPY], access: [UAV, ACCESS_COPY_SOURCE] }], &[]);
                    // The first half's words beside the second's, for nothing but a copy in the chain.
                    list.CopyBufferRegion(&back, 2 * 4 * N as u64, &work, 0, 4 * N as u64);
                    title(&[Global { sync: [SYNC_COPY, SYNC_ALL_SHADING], access: [0, 0] }], &[]);
                }
            }
            title(&[Global { sync: [SYNC_ALL, SYNC_COPY], access: [0, 0] }], &[]);
            list.CopyBufferRegion(&back, 0, &work, 0, 2 * 4 * N as u64);
        }
        assert!(!list.live.load(Relaxed), "nothing held past a copy");
        card.run();
        // (Where the card and the CPU share the bytes: read once the fence is signalled.)
        let words = (0..3 * N).step_by(97).map(|k| word(data, k)).collect();
        (words, 24)
    }

    /// The numbers of a chain of passes are those with the title's barriers as they are.
    #[test]
    fn narrowed_passes_give_the_same_numbers_on_the_card() {
        let mut card = Card::new();
        let (wide, _) = passes(&mut card, false);
        assert!(wide.iter().any(|&w| w != 0));
        for _ in 0..8 {
            assert!(passes(&mut card, true).0 == wide);
        }
    }

    /// The debug layer's messages since `queue` was emptied, without what it only informs of.
    pub(crate) fn said(queue: &ID3D12InfoQueue) -> Vec<String> {
        let mut all = Vec::new();
        // SAFETY: each message is read into a block of the size asked for.
        unsafe {
            for k in 0..queue.GetNumStoredMessages() {
                let mut size = 0;
                let _ = queue.GetMessage(k, None, &mut size);
                let mut block = vec![0u64; size.div_ceil(8)];
                let message = block.as_mut_ptr().cast::<D3D12_MESSAGE>();
                if queue.GetMessage(k, Some(message), &mut size).is_ok() {
                    let m = &*message;
                    let text = std::slice::from_raw_parts(m.pDescription, m.DescriptionByteLength.saturating_sub(1));
                    if m.Severity.0 <= D3D12_MESSAGE_SEVERITY_WARNING.0 {
                        all.push(format!("{} {}", m.ID.0, String::from_utf8_lossy(text)));
                    }
                }
            }
            queue.ClearStoredMessages();
        }
        all
    }

    /// A card with the debug layer on, for a process of its own (the layer takes every device made before
    /// it was enabled); none where Windows has no layer.
    pub(crate) fn debugged() -> Option<(Card, ID3D12InfoQueue)> {
        let mut layer: Option<ID3D12Debug> = None;
        // SAFETY: plain calls, before this process's first device.
        unsafe { D3D12GetDebugInterface(&mut layer).ok()? };
        unsafe { layer?.EnableDebugLayer() };
        let card = Card::new();
        let queue = card.device.cast().expect("the debug layer's messages");
        Some((card, queue))
    }

    /// Runs the ignored test `name` of this program in a process of its own.
    pub(crate) fn alone(name: &str) {
        let out = std::process::Command::new(std::env::current_exe().expect("this program"))
            .args([name, "--exact", "--ignored", "--nocapture", "--test-threads", "1"])
            .output()
            .expect("run");
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success() && text.contains("1 passed"), "{text}");
        println!("{text}");
    }

    #[test]
    fn the_debug_layer_says_nothing_of_narrowed_barriers() {
        alone("barriers::chain::tests::card::debug_layer_child");
    }

    #[test]
    #[ignore = "a process of its own: the_debug_layer_says_nothing_of_narrowed_barriers"]
    fn debug_layer_child() {
        let Some((mut card, queue)) = debugged() else {
            println!("no debug layer on this system");
            return;
        };
        passes(&mut card, false);
        let before = said(&queue);
        passes(&mut card, true);
        let after = said(&queue);
        println!("the title's: {before:#?}\nnarrowed: {after:#?}");
        assert!(after.iter().all(|m| before.contains(m)), "{after:#?}");
        // The layer does look: a barrier no list takes is told.
        let list = List::new(card.list.clone()).expect("a list");
        super::super::super::record(list.seven(), &[g([SYNC_COPY, SYNC_COPY], [UAV, UAV])], &[]);
        assert!(!said(&queue).is_empty(), "the debug layer checks no barriers");
    }
}
pub(crate) use card::{alone, debugged, program, said};
