//! CGBJ C3RAW: the passes on the card, on pictures whose answers are known. The ledger, its clock
//! and the planes are the program's: one test at a time uses them ([`Bench`]).

use std::mem::ManuallyDrop;
use std::sync::MutexGuard;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Interface;

use super::pass::{self, Call, Gate, Source};
use super::shaders::{self, Kind, Set};
use super::*;

const TEXEL: DXGI_FORMAT = DXGI_FORMAT_R32G32B32A32_FLOAT;
const ONE: DXGI_FORMAT = DXGI_FORMAT_R32_FLOAT;
const WORD: DXGI_FORMAT = DXGI_FORMAT_R32_UINT;
const PAIR: DXGI_FORMAT = DXGI_FORMAT_R32G32_FLOAT;
const WORDS: DXGI_FORMAT = DXGI_FORMAT_R32G32_UINT;
const BYTES: DXGI_FORMAT = DXGI_FORMAT_R8G8B8A8_UNORM;
const READ: D3D12_RESOURCE_STATES =
    D3D12_RESOURCE_STATES(D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE.0 | D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE.0);
const WRITE: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
/// A pixel's own ray, one filled in from others, none.
const OWN: u32 = 0x8000_0000;
const FILLED: u32 = 0xa000_0000;
const NONE: u32 = u32::MAX;

fn texel_bytes(format: DXGI_FORMAT) -> usize {
    match format {
        TEXEL => 16,
        PAIR | WORDS => 8,
        _ => 4,
    }
}

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// A host list on a queue of the test's own, on the crate's device.
struct Bench {
    device: ID3D12Device,
    queue: ID3D12CommandQueue,
    list: HostList,
    uploads: Vec<ID3D12Resource>,
    _one: MutexGuard<'static, ()>,
}

/// What a texture held when the list that copied it had run.
struct Copied {
    buffer: ID3D12Resource,
    size: [u32; 2],
    format: DXGI_FORMAT,
}

fn pitch(width: u32, format: DXGI_FORMAT) -> usize {
    (width as usize * texel_bytes(format)).next_multiple_of(256)
}

fn whole(texture: &ID3D12Resource) -> D3D12_TEXTURE_COPY_LOCATION {
    D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: a borrowed pointer the location never releases.
        pResource: unsafe { std::mem::transmute_copy(texture) },
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
    }
}

fn placed(buffer: &ID3D12Resource, size: [u32; 2], format: DXGI_FORMAT) -> D3D12_TEXTURE_COPY_LOCATION {
    D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: as in [`whole`].
        pResource: unsafe { std::mem::transmute_copy::<ID3D12Resource, ManuallyDrop<Option<ID3D12Resource>>>(buffer) },
        Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
            PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                Offset: 0,
                Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                    Format: format,
                    Width: size[0],
                    Height: size[1],
                    Depth: 1,
                    RowPitch: pitch(size[0], format) as u32,
                },
            },
        },
    }
}

impl Bench {
    fn new() -> Bench {
        let one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        pass::made_now();
        let host = crate::host::host().expect("a host device");
        let desc = D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() };
        // SAFETY: plain creation.
        let queue = unsafe { host.device.CreateCommandQueue(&desc) }.expect("a queue");
        let list = host.new_list().expect("a list");
        Bench { device: host.device.clone(), queue, list, uploads: Vec::new(), _one: one }
    }

    fn buffer(&self, bytes: usize, kind: D3D12_HEAP_TYPE, state: D3D12_RESOURCE_STATES) -> ID3D12Resource {
        let heap = D3D12_HEAP_PROPERTIES { Type: kind, ..Default::default() };
        let desc = crate::ported::testcard::buffer_desc(bytes as u64, D3D12_RESOURCE_FLAG_NONE);
        let mut made: Option<ID3D12Resource> = None;
        // SAFETY: plain creation into our own out value.
        unsafe { self.device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut made) }
            .expect("a buffer");
        made.expect("a buffer")
    }

    /// Words in memory the card reads: their address, on 256 bytes.
    fn constants(&mut self, words: &[u32]) -> u64 {
        let buffer = self.buffer((words.len() * 4).max(1024), D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
        let mut to = std::ptr::null_mut();
        // SAFETY: an upload buffer of ours that holds the words.
        let gpu = unsafe {
            buffer.Map(0, None, Some(&mut to)).expect("mapped");
            std::ptr::copy_nonoverlapping(words.as_ptr(), to.cast::<u32>(), words.len());
            buffer.GetGPUVirtualAddress()
        };
        self.uploads.push(buffer);
        gpu
    }

    /// A texture with `of` each pixel's words in it, in `state`.
    fn texture(&mut self, size: [u32; 2], format: DXGI_FORMAT, state: D3D12_RESOURCE_STATES, of: impl Fn([u32; 2]) -> Vec<u32>) -> ID3D12Resource {
        let to = D3D12_RESOURCE_STATE_COPY_DEST;
        let texture = pass::texture(size, format, 1, to).expect("a texture");
        let row = pitch(size[0], format);
        let buffer = self.buffer(row * size[1] as usize, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
        let words = texel_bytes(format) / 4;
        let mut mapped = std::ptr::null_mut();
        // SAFETY: an upload buffer of ours that holds the texture's rows; the test's open list.
        unsafe {
            buffer.Map(0, None, Some(&mut mapped)).expect("mapped");
            for y in 0..size[1] {
                for x in 0..size[0] {
                    let texel = of([x, y]);
                    assert_eq!(texel.len(), words);
                    let at = mapped.cast::<u8>().add(y as usize * row + x as usize * words * 4);
                    std::ptr::copy_nonoverlapping(texel.as_ptr(), at.cast::<u32>(), words);
                }
            }
            self.list.list.CopyTextureRegion(&whole(&texture), 0, 0, 0, &placed(&buffer, size, format), None);
            self.list.list.ResourceBarrier(&[crate::host::transition(&texture, to, state)]);
        }
        self.uploads.push(buffer);
        texture
    }

    fn zeros(&mut self, size: [u32; 2], format: DXGI_FORMAT) -> ID3D12Resource {
        self.texture(size, format, WRITE, |_| vec![0; texel_bytes(format) / 4])
    }

    fn call(&self, call: Call, size: [u32; 2]) {
        let group = if call.kind == Kind::Energy { 16 } else { 8 };
        call.record(&self.list, size.map(|n| n.div_ceil(group))).expect("recorded");
    }

    fn tick(&self) {
        self.call(Call::new(Kind::Tick, Set { render: [8, 8], ..Set::default() }), [1, 1]);
    }

    fn read(&mut self, texture: &ID3D12Resource, state: D3D12_RESOURCE_STATES) -> Copied {
        // SAFETY: a live texture's description.
        let desc = unsafe { texture.GetDesc() };
        let size = [desc.Width as u32, desc.Height];
        let buffer = self.buffer(pitch(size[0], desc.Format) * size[1] as usize, D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST);
        let from = D3D12_RESOURCE_STATE_COPY_SOURCE;
        // SAFETY: the test's open list and live resources in the states named.
        unsafe {
            let l = &self.list.list;
            l.ResourceBarrier(&[crate::host::transition(texture, state, from)]);
            l.CopyTextureRegion(&placed(&buffer, size, desc.Format), 0, 0, 0, &whole(texture), None);
            l.ResourceBarrier(&[crate::host::transition(texture, from, state)]);
        }
        Copied { buffer, size, format: desc.Format }
    }

    /// Runs what was recorded and goes on with a new list; what the old one held is let go.
    fn run(&mut self) {
        let new = crate::host::host().expect("a host device").new_list().expect("a list");
        let old = std::mem::replace(&mut self.list, new);
        // SAFETY: the test's list, queue and fence.
        unsafe {
            old.list.Close().expect("closed");
            self.queue.ExecuteCommandLists(&[Some(old.list.cast::<ID3D12CommandList>().expect("a command list"))]);
            let fence: ID3D12Fence = self.device.CreateFence(0, D3D12_FENCE_FLAG_NONE).expect("a fence");
            self.queue.Signal(&fence, 1).expect("signalled");
            fence.SetEventOnCompletion(1, windows::Win32::Foundation::HANDLE::default()).expect("waited");
            self.device.GetDeviceRemovedReason().expect("the device is there");
        }
        drop(old);
        self.uploads.clear();
    }
}

impl Copied {
    fn words(&self, [x, y]: [u32; 2]) -> Vec<u32> {
        assert!(x < self.size[0] && y < self.size[1]);
        let mut from = std::ptr::null_mut();
        // SAFETY: our read back buffer, whose copy has run.
        unsafe { self.buffer.Map(0, None, Some(&mut from)) }.expect("mapped");
        let texel = texel_bytes(self.format);
        let at = y as usize * pitch(self.size[0], self.format) + x as usize * texel;
        // SAFETY: inside the buffer.
        (0..texel / 4).map(|i| unsafe { from.cast::<u8>().add(at).cast::<u32>().add(i).read_unaligned() }).collect()
    }

    fn floats(&self, at: [u32; 2]) -> Vec<f32> {
        self.words(at).into_iter().map(f32::from_bits).collect()
    }

    fn all(&self) -> impl Iterator<Item = [u32; 2]> {
        let [w, h] = self.size;
        (0..h).flat_map(move |y| (0..w).map(move |x| [x, y]))
    }
}

fn floats(v: &[f32]) -> Vec<u32> {
    v.iter().map(|v| v.to_bits()).collect()
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 0.01 * b.abs().max(0.01)
}

/// The colour of a title's packed word (shared exponent, 9 bits each).
fn unpacked(word: u32) -> [f32; 3] {
    let scale = 2f32.powi((word >> 27) as i32 - 24);
    [0, 9, 18].map(|at| ((word >> at) & 511) as f32 * scale)
}

fn counts_of<const N: usize>(names: &[&str; N], counts: &[u32; shaders::COUNTS.len()]) -> [u32; N] {
    names.map(|n| counts[shaders::COUNTS.iter().position(|c| *c == n).expect("a count")])
}

#[test]
fn every_program_compiles() {
    for (kind, _, own) in shaders::KINDS {
        if let Err(e) = crate::host::compile(&shaders::source(own), windows::core::s!("main"), windows::core::s!("cs_5_1")) {
            panic!("{kind:?}: {e}");
        }
    }
}

#[test]
fn the_kinds_are_in_their_order() {
    assert!(shaders::KINDS.iter().enumerate().all(|(i, (kind, ..))| *kind as usize == i));
    assert!(4 * (shaders::COUNTS_AT + shaders::COUNTS.len()) <= shaders::TRACE_AT);
    assert!(shaders::TRACE_AT + shaders::TRACE_BYTES <= shaders::LEDGER_BYTES as usize);
    assert_eq!(shaders::STAMPS[shaders::STAMP_TRACE as usize], "STAMP_TRACE");
    assert_eq!(shaders::STAMPS[shaders::STAMP_WATER_RAYS as usize], "STAMP_WATER_RAYS");
    assert_eq!(shaders::STAMPS[shaders::SCALES], "SCALE_IN");
    assert_eq!(shaders::PLANES[shaders::PLANE_TRACE as usize], "PLANE_TRACE");
    assert_eq!(shaders::PLANES[shaders::PLANE_WATER_RAYS as usize], "PLANE_WATER_RAYS");
}

#[test]
fn the_resolve_from_half_is_the_one_the_hit_distance_is_taken_at() {
    assert_eq!(format!("{:016x}", ROLES[FROM_HALF].0), crate::rrhit::RESOLVE);
}

#[test]
fn the_programs_with_a_sibling_are_the_translators() {
    assert_eq!(std::array::from_fn::<u64, SIBLINGS, _>(|i| ROLES[i].0), larp_shader::emit::RR_RAW);
    assert!(ROLES[..FIRST_FILTER].iter().all(|(_, r)| *r != Role::Filter));
    assert!(ROLES[FIRST_FILTER..].iter().all(|(_, r)| *r == Role::Filter));
    let resolve = part("compute", "4031c6c05fa7ec48").expect("a part");
    assert_eq!(resolve.role, Role::Resolve);
    assert_eq!(part("pixel", "4031c6c05fa7ec48"), None);
    assert_eq!(part("pixel", "b0b1393933688a5a").map(|p| p.role), Some(Role::DrawnTrace));
    assert_eq!(part("vertex", "b0b1393933688a5a"), None);
    assert_eq!(part("compute", "4031c6c05fa7ec48-quad-mask"), None);
}

#[test]
fn a_texture_has_the_scenes_rays_at_its_size_or_half_of_it() {
    let render = [2577, 1088];
    assert_eq!(grid(render, render, false), Some(render));
    assert_eq!(grid([1289, 544], render, true), Some([1289, 544]));
    assert_eq!(grid([3440, 1440], render, true), Some(render));
    assert_eq!(grid([3440, 1440], render, false), Some([1289, 544]));
    assert_eq!(grid([512, 512], render, false), None);
}

/// The title's constants of a resolve: its scales, and what its frame's say: the weights' two
/// constants, how many neighbours, and whether words are written.
fn scales(b: &mut Bench, [scale_in, scale_out]: [f32; 2]) -> u64 {
    b.constants(&floats(&[scale_in, scale_out]))
}

fn frame(b: &mut Bench, words: bool) -> u64 {
    let mut of = [0u32; 43 * 4];
    of[25 * 4] = 1f32.to_bits();
    of[9 * 4] = 1f32.to_bits();
    of[7 * 4 + 1] = 16f32.to_bits();
    of[42 * 4] = u32::from(words);
    b.constants(&of)
}

/// A normal straight up `z`, in the title's 24 bits, and a roughness.
fn wall(roughness: f32) -> Vec<u32> {
    // (12 bits each, a byte a channel: 0x800800, 0 to within half a step.)
    floats(&[0.0, 8.0 / 255.0, 128.0 / 255.0, roughness])
}

struct Opaque<'a> {
    size: [u32; 2],
    grid: [u32; 2],
    samples: &'a dyn Fn([u32; 2]) -> f32,
    rays: &'a dyn Fn([u32; 2]) -> u32,
    words: bool,
    gate: [Option<[u32; 3]>; 2],
    stale: bool,
}

/// The class numbers with a fade in the byte above each, taken: what the numbers are after it.
fn fades(b: &mut Bench, size: [u32; 2], room: [u32; 2], flags: u32, of: &dyn Fn([u32; 2]) -> u32) -> ID3D12Resource {
    let numbers = b.texture(room, ONE, WRITE, |p| floats(&[of(p) as f32 / 65535.0]));
    let mut call = Call::new(Kind::Fade, Set { render: size, grid: room, flags, ..Set::default() });
    call.uavs[0] = Source::Ours(&numbers, ONE);
    b.call(call, room);
    numbers
}

/// The opaque rays' passes in the title's order; both outputs.
fn opaque(b: &mut Bench, o: &Opaque) -> [Copied; 2] {
    let &Opaque { size, grid, samples, rays, words, gate, stale } = o;
    let color = b.texture(size, TEXEL, READ, |p| floats(&[samples(p); 4]));
    let material = b.texture(size, TEXEL, READ, |_| wall(0.3));
    let exposure = b.texture([1, 1], TEXEL, READ, |_| floats(&[1.0; 4]));
    let before = b.texture(grid, WORD, WRITE, |_| vec![NONE]);
    let after = b.texture(grid, WORD, WRITE, |p| vec![rays(p)]);
    let other = b.texture(grid, WORD, WRITE, |_| vec![FILLED]);
    let (packed, plain) = (b.zeros(size, WORD), b.zeros(size, TEXEL));
    let constants = [Some(scales(b, [0.5, 3.0])), Some(frame(b, words))];
    let gate = Gate { record: gate[0].map(|r| b.constants(&r)), count: gate[1].map(|r| b.constants(&r)) };
    let full = if grid == size { shaders::FLAG_FULL } else { 0 };
    let set = |flags| Set { render: size, grid, flags: flags | full, ..Set::default() };
    let words = |flags, texture| {
        let mut call = Call::new(Kind::Words, set(flags));
        call.uavs[0] = Source::Ours(texture, WORD);
        call
    };
    b.call(words(0, &before), grid);
    b.call(words(shaders::FLAG_CULL, &after), grid);
    if stale {
        b.tick();
    }
    let resolve = || {
        let mut call = Call::new(Kind::Energy, set(shaders::FLAG_PACKED | shaders::FLAG_PLAIN));
        call.srvs = [Source::Ours(&color, TEXEL), Source::Ours(&material, TEXEL), Source::Ours(&exposure, TEXEL), Source::None];
        call.uavs[0] = Source::Ours(&packed, WORD);
        call.uavs[1] = Source::Ours(&plain, TEXEL);
        call.constants = constants;
        call.gate = gate;
        call
    };
    b.call(resolve(), size);
    // The cull of other rays (the water's) after it takes nothing.
    b.call(words(shaders::FLAG_CULL, &other), grid);
    b.call(resolve(), size);
    b.tick();
    let read = [b.read(&packed, WRITE), b.read(&plain, WRITE)];
    b.run();
    read
}

#[test]
fn even_rays_keep_their_brightness_at_both_sizes_and_in_the_output_the_title_picks() {
    let mut b = Bench::new();
    let size = [40, 24];
    for (grid, words) in [(size, false), ([20, 12], false), (size, true)] {
        let o = Opaque { size, grid, samples: &|_| 2.0, rays: &|_| OWN, words, gate: [None; 2], stale: false };
        let [packed, plain] = opaque(&mut b, &o);
        for p in plain.all() {
            let (word, color) = (packed.words(p)[0], plain.floats(p));
            if words {
                assert!(unpacked(word).iter().all(|v| near(*v, 3.0)) && color == [0.0; 4], "{p:?}: {word:#x} {color:?}");
            } else {
                assert!(color[..3].iter().all(|v| near(*v, 3.0)) && word == 0, "{p:?} of {grid:?}: {word:#x} {color:?}");
            }
        }
    }
}

#[test]
fn a_reflection_is_dimmed_by_the_titles_fade_and_its_class_numbers_are_put_right() {
    let mut b = Bench::new();
    let (size, room) = ([40, 24], [48, 24]);
    let number = |[x, y]: [u32; 2]| if x == 7 { 0xffff } else { (x + y) % 150 };
    let fade = |[x, y]: [u32; 2]| if x == 7 { 0 } else { [0, 51, 128, 254][(y / 6) as usize] };
    b.tick();
    let numbers = fades(&mut b, size, room, shaders::FLAG_FULL, &|p| number(p) | fade(p) << 8);
    let o = Opaque { size, grid: size, samples: &|_| 2.0, rays: &|_| OWN, words: false, gate: [None; 2], stale: false };
    let [_, dimmed] = opaque(&mut b, &o);
    let after = b.read(&numbers, WRITE);
    // Those of another view and those of the evaluation before dim nothing.
    let other = fades(&mut b, size, room, 0, &|p| number(p) | 255 << 8);
    let [_, plain] = opaque(&mut b, &o);
    let others = b.read(&other, WRITE);
    b.tick();
    b.run();
    for p in after.all() {
        for copied in [&after, &others] {
            assert_eq!((copied.floats(p)[0] * 65535.0).round() as u32, number(p), "{p:?}");
        }
    }
    for p in dimmed.all() {
        let shown = 1.0 - fade(p) as f32 / 255.0;
        assert!(dimmed.floats(p)[..3].iter().all(|v| (v - 3.0 * shown).abs() < 0.01), "{p:?}: {:?}", dimmed.floats(p));
        assert!(near(plain.floats(p)[0], 3.0), "{p:?}: {:?}", plain.floats(p));
    }
}

#[test]
fn a_firefly_is_dimmed_filled_pixels_are_left_to_the_denoiser_and_others_stay() {
    let mut b = Bench::new();
    let size = [48, 32];
    let (firefly, filled, none) = ([24, 16], [30, 20], [10, 10]);
    let samples = |p| if p == firefly { 1000.0 } else { 1.0 };
    let rays = |p| if p == filled { FILLED } else if p == none { NONE } else { OWN };
    let o = Opaque { size, grid: size, samples: &samples, rays: &rays, words: false, gate: [None; 2], stale: false };
    let [_, plain] = opaque(&mut b, &o);
    let at = |p| plain.floats(p)[0];
    assert!(at(firefly) > 1.5 && at(firefly) < 150.0, "the firefly: {} of 1500", at(firefly));
    assert_eq!(at(filled), 0.0);
    assert!(near(at(none), 1.5), "{}", at(none));
    assert!(near(at([2, 2]), 1.5) && near(at([46, 30]), 1.5), "far from it: {} {}", at([2, 2]), at([46, 30]));
    assert!(plain.all().all(|p| at(p).is_finite() && at(p) >= 0.0));
}

#[test]
fn nothing_is_written_from_old_rays_nor_where_the_titles_dispatch_had_no_groups() {
    let mut b = Bench::new();
    let size = [24, 16];
    let ran = |b: &mut Bench, gate, stale| {
        let o = Opaque { size, grid: size, samples: &|_| 2.0, rays: &|_| OWN, words: false, gate, stale };
        let [_, plain] = opaque(b, &o);
        let written = plain.all().filter(|p| plain.floats(*p) != [0.0; 4]).count();
        assert!(written == 0 || written == (size[0] * size[1]) as usize, "{written}");
        written > 0
    };
    assert!(ran(&mut b, [None; 2], false));
    assert!(!ran(&mut b, [None; 2], true), "rays of the evaluation before");
    assert!(ran(&mut b, [Some([3, 2, 1]), None], false));
    assert!(!ran(&mut b, [Some([3, 0, 1]), None], false), "a record with no groups");
    assert!(ran(&mut b, [Some([3, 2, 1]), Some([1, 0, 0])], false));
    assert!(!ran(&mut b, [Some([3, 2, 1]), Some([0; 3])], false), "no records");
}

#[test]
fn a_layers_rays_are_written_as_they_are() {
    let mut b = Bench::new();
    let size = [16, 16];
    for words in [false, true] {
        let samples = b.texture(size, TEXEL, READ, |[x, _]| {
            floats(&match x {
                0 => [0.5, 1.0, 2.0, 0.0],
                1 => [100.0, 1.0, 1.0, 0.0],
                2 => [f32::NAN, 1.0, 1.0, 0.0],
                _ => [2.0, 2.0, 2.0, 0.0],
            })
        });
        let owners = b.texture(size, WORD, READ, |[x, _]| vec![if x == 3 { NONE } else { OWN }]);
        let (packed, plain) = (b.zeros(size, WORD), b.zeros(size, TEXEL));
        let set = Set { render: size, grid: size, flags: shaders::FLAG_PACKED | shaders::FLAG_PLAIN, ..Set::default() };
        let mut call = Call::new(Kind::Layer, set);
        call.constants = [Some(scales(&mut b, [0.5, 3.0])), Some(frame(&mut b, words))];
        call.srvs[0] = Source::Ours(&samples, TEXEL);
        call.srvs[1] = Source::Ours(&owners, WORD);
        call.uavs[0] = Source::Ours(&packed, WORD);
        call.uavs[1] = Source::Ours(&plain, TEXEL);
        b.call(call, size);
        let (packed, plain) = (b.read(&packed, WRITE), b.read(&plain, WRITE));
        b.run();
        let at = |x| if words { unpacked(packed.words([x, 5])[0]) } else { plain.floats([x, 5])[..3].try_into().expect("three") };
        let like = |a: [f32; 3], b: [f32; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 0.02);
        assert!(like(at(0), [0.75, 1.5, 3.0]), "{:?}", at(0));
        assert!(like(at(1), [0.0; 3]) && like(at(2), [0.0; 3]), "{:?} {:?}", at(1), at(2));
        assert_eq!(at(3), [0.0; 3], "a pixel without a ray stays the title's");
        assert!(like(at(9), [3.0; 3]));
        assert!(plain.all().all(|p| words == (plain.floats(p) == [0.0; 4]) || p[0] <= 3));
    }
}

/// The title's scales are elements of a structured buffer that its shaders write (run c3raw2 took
/// them for a constant buffer, and no resolve was recorded): what the card's copy holds is read,
/// not title memory, and from an element that is not on 256 bytes.
#[test]
fn the_scales_come_from_the_titles_structured_buffer_as_the_card_has_it() {
    const BYTES_THERE: usize = 0x1_0000;
    const ELEMENT: u32 = 3;
    let mut b = Bench::new();
    let pages = std::alloc::Layout::from_size_align(BYTES_THERE, BYTES_THERE).expect("whole pages");
    // SAFETY: memory of the test's own, let go at its end.
    let memory = unsafe { std::alloc::alloc_zeroed(pages) };
    assert!(!memory.is_null());
    let start = memory as u64;
    crate::shadow::register(memory as usize, start, BYTES_THERE as u64);
    let (mut resource, mut desc) = ([0u32; 14], [0u32; 16]);
    (resource[0], resource[4]) = (D3D12_RESOURCE_DIMENSION_BUFFER.0 as u32, BYTES_THERE as u32);
    (desc[1], desc[2]) = (D3D12_SRV_DIMENSION_BUFFER.0 as u32, D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING);
    (desc[4], desc[6], desc[7]) = (ELEMENT, 1, 16);
    (desc[10], desc[11]) = (start as u32, (start >> 32) as u32);
    let view = View::Placed(false, resource, desc);
    let at = start + u64::from(ELEMENT) * 16;
    assert_eq!(crate::descriptor::host::buffer_range(&view), Some((at, 16)));

    // The card writes them, as the title's shaders do; title memory stays zero.
    let copy = crate::shadow::find(at, 16).expect("a host copy");
    let upload = b.buffer(256, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
    let mut to = std::ptr::null_mut();
    // SAFETY: an upload buffer of ours that holds the words, the test's open list, and a range
    // inside the copy's buffer.
    unsafe {
        upload.Map(0, None, Some(&mut to)).expect("mapped");
        to.cast::<[f32; 4]>().write([0.5, 3.0, 0.0, 0.0]);
        let offset = copy.offset_in(at).expect("inside the copy");
        let (written, common) = (D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COMMON);
        b.list.list.CopyBufferRegion(&copy.buffer, offset, &upload, 0, 16);
        b.list.list.ResourceBarrier(&[crate::host::transition(&copy.buffer, written, common)]);
    }
    b.uploads.push(upload);

    let constants = crate::draw::buffer_constants(&b.list, &view).expect("the scales' address");
    assert!(constants.is_multiple_of(256));
    let size = [16, 16];
    let samples = b.texture(size, TEXEL, READ, |_| floats(&[2.0, 2.0, 2.0, 0.0]));
    let owners = b.texture(size, WORD, READ, |_| vec![OWN]);
    let (packed, plain) = (b.zeros(size, WORD), b.zeros(size, TEXEL));
    let set = Set { render: size, grid: size, flags: shaders::FLAG_PACKED | shaders::FLAG_PLAIN, ..Set::default() };
    let mut call = Call::new(Kind::Layer, set);
    call.constants = [Some(constants), Some(frame(&mut b, false))];
    call.srvs[0] = Source::Ours(&samples, TEXEL);
    call.srvs[1] = Source::Ours(&owners, WORD);
    call.uavs[0] = Source::Ours(&packed, WORD);
    call.uavs[1] = Source::Ours(&plain, TEXEL);
    b.call(call, size);
    let plain = b.read(&plain, WRITE);
    b.run();
    assert!(plain.all().all(|p| plain.floats(p)[..3].iter().all(|v| near(*v, 3.0))), "{:?}", plain.floats([5, 5]));
    drop(copy);
    crate::shadow::unregister(memory as usize, start);
    // SAFETY: the test's memory, which nothing reads any more.
    unsafe { std::alloc::dealloc(memory, pages) };
}

/// Every role that takes the scales names both constants: a pass without them is refused by name.
#[test]
fn the_resolves_take_the_scales_first_and_the_frames_constants_second() {
    for role in [Role::Resolve, Role::WaterResolve, Role::AlphaResolve] {
        assert_eq!(role.constants(), [Some(SCALES), Some(FRAME)]);
    }
}

/// A camera at the origin that looks along -z, 90 degrees each way, with its near plane at 0.1 and
/// far depth 0, as the guides have it and as the trace's view constants do.
const NEAR: f32 = 0.1;
const JITTER: [f32; 2] = [0.25, -0.125];

fn camera(size: [u32; 2], grid: [u32; 2], flags: u32) -> Set {
    Set {
        render: size,
        grid,
        flags: flags | if grid == size { shaders::FLAG_FULL } else { 0 },
        right: [1.0, 0.0, 0.0],
        up: [0.0, 1.0, 0.0],
        back: [0.0, 0.0, 1.0],
        scale_x: 1.0,
        scale_y: 1.0,
        jitter: JITTER,
        ..Set::default()
    }
}

fn trace_constants(size: [u32; 2]) -> Vec<u32> {
    let mut of = [0f32; shaders::TRACE_BYTES / 4];
    (of[16], of[21]) = (1.0, 1.0);
    of[24] = JITTER[0] / (size[0] as f32 * -0.5);
    of[25] = JITTER[1] / (size[1] as f32 * 0.5);
    (of[26], of[27], of[30]) = (0.0, -1.0, NEAR);
    (of[32], of[37], of[42]) = (1.0, 1.0, 1.0);
    floats(&of)
}

/// The hit distance guide of a wall 10 m off whose rays went 5 m.
fn distances(b: &mut Bench, size: [u32; 2], grid: [u32; 2], set: Set, stale: bool) -> Copied {
    let normals = b.texture(size, TEXEL, READ, |p| {
        floats(&match p {
            [12, 3] => [0.0; 4],
            [9, 13] => [0.0, 0.0, 1.0, 0.6],
            _ => [0.0, 0.0, 1.0, 0.3],
        })
    });
    let depth = b.texture(size, ONE, READ, |p| floats(&[NEAR / if p == [12, 12] { 20.0 } else { 10.0 }]));
    let far = b.texture(grid, PAIR, READ, |p| floats(&[if p == [3, 3] { -1.0 } else { 5.0 }, 0.0]));
    let owners = b.texture(grid, WORD, READ, |p| {
        vec![match p {
            [6, 6] | [12, 12] => FILLED,
            [3, 9] | [9, 13] if grid == size => NONE,
            _ => OWN,
        }]
    });
    let hit = b.zeros(size, ONE);
    let flags = shaders::FLAG_CAMERA | shaders::PLANE_TRACE << shaders::PLANE_SHIFT | shaders::STAMP_TRACE << shaders::STAMP_SHIFT;
    let mut call = Call::new(Kind::Rays, camera(size, grid, flags));
    call.constants[0] = Some(b.constants(&trace_constants(size)));
    call.srvs[0] = Source::Ours(&far, PAIR);
    call.srvs[1] = Source::Ours(&owners, WORD);
    b.call(call, grid);
    if stale {
        b.tick();
    }
    let mut call = Call::new(Kind::Distance, set);
    call.srvs[0] = Source::Ours(&normals, TEXEL);
    call.srvs[1] = Source::Ours(&depth, ONE);
    call.uavs[0] = Source::Ours(&hit, ONE);
    b.call(call, size);
    b.tick();
    let hit = b.read(&hit, WRITE);
    b.run();
    hit
}

#[test]
fn a_pixel_gets_its_own_rays_distance_or_its_surfaces_nearest() {
    let mut b = Bench::new();
    let size = [16, 16];
    let full = distances(&mut b, size, size, camera(size, size, 0), false);
    let at = |p| full.floats(p)[0];
    assert_eq!(at([8, 8]), 5.0);
    assert_eq!(at([3, 3]), 65504.0, "a ray to the sky");
    assert_eq!(at([12, 3]), 65504.0, "no surface");
    assert_eq!(at([6, 6]), 5.0, "a ray filled in: a neighbour's own");
    assert_eq!(at([12, 12]), 0.0, "its neighbours lie on another surface");
    assert_eq!(at([3, 9]), 5.0, "left without a ray by the title's fade: a neighbour's");
    assert_eq!(at([9, 13]), 0.0, "no ray, and its neighbours are of another roughness");
    let half = distances(&mut b, size, [8, 8], camera(size, [8, 8], 0), false);
    assert_eq!((half.floats([14, 2])[0], half.floats([13, 13])[0], half.floats([6, 6])[0]), (5.0, 5.0, 65504.0));
}

#[test]
fn a_trace_of_another_frame_camera_or_jitter_gives_no_distance() {
    let mut b = Bench::new();
    let size = [16, 16];
    let own = camera(size, size, 0);
    let turned = Set { right: [0.98, 0.0, 0.199], back: [-0.199, 0.0, 0.98], ..own };
    let shaken = Set { jitter: [-JITTER[0], JITTER[1]], ..own };
    for (what, set, stale) in [("old", own, true), ("turned", turned, false), ("shaken", shaken, false)] {
        let hit = distances(&mut b, size, size, set, stale);
        for p in hit.all() {
            assert_eq!(hit.floats(p)[0], if p == [12, 3] { 65504.0 } else { 0.0 }, "{what} {p:?}");
        }
    }
}

/// The scene behind and the guides of it, then with water, then glass, before it.
#[test]
fn water_and_glass_take_the_guides_where_they_stand_before_the_scene() {
    let mut b = Bench::new();
    let size = [16, 16];
    // The normal straight up `z` in 24 bits, and a depth twice as near as the scene's, or behind it.
    let up = 0x80_0800u32;
    let (there, behind) = (|x: u32| x < 12, |x: u32| (8..12).contains(&x));
    let depth_of = move |x: u32| if behind(x) { 0.005f32 } else { 0.02 };
    let water = b.texture(size, BYTES, READ, |[x, _]| vec![if there(x) { up | 32 << 24 } else { 0 }]);
    let water_depth = b.texture(size, ONE, READ, |[x, _]| floats(&[depth_of(x)]));
    let layer = b.texture(size, WORDS, READ, |[x, _]| vec![if there(x) { up | 31 << 24 } else { 0 }, depth_of(x).to_bits()]);
    let far = b.texture(size, PAIR, READ, |_| floats(&[7.0, 0.0]));
    let owners = b.texture(size, WORD, READ, |[x, _]| vec![if x == 4 { FILLED } else { OWN }]);
    let depth = b.texture(size, ONE, READ, |_| floats(&[0.01]));
    let mut bias = [0u32; 43 * 4];
    bias[38 * 4 + 1] = 0.1f32.to_bits();
    let bias = b.constants(&bias);

    let mut surface = Call::new(Kind::WaterSurface, camera(size, size, 0));
    surface.constants[1] = Some(bias);
    surface.srvs[0] = Source::Ours(&water, BYTES);
    surface.srvs[1] = Source::Ours(&water_depth, ONE);
    b.call(surface, size);
    let flags = shaders::PLANE_WATER_RAYS << shaders::PLANE_SHIFT | shaders::STAMP_WATER_RAYS << shaders::STAMP_SHIFT;
    let mut rays = Call::new(Kind::Rays, camera(size, size, flags));
    rays.srvs[0] = Source::Ours(&far, PAIR);
    rays.srvs[1] = Source::Ours(&owners, WORD);
    b.call(rays, size);
    let mut glass = Call::new(Kind::Glass, camera(size, size, shaders::FLAG_OWNERS));
    glass.srvs[0] = Source::Ours(&layer, WORDS);
    glass.srvs[1] = Source::Ours(&far, PAIR);
    glass.srvs[2] = Source::Ours(&owners, WORD);
    b.call(glass, size);

    let mut read = Vec::new();
    for (kind, stale) in [(Kind::WaterGuide, false), (Kind::GlassGuide, false), (Kind::WaterGuide, true), (Kind::GlassGuide, true)] {
        if stale && kind == Kind::WaterGuide {
            b.tick();
        }
        let guides: Vec<_> = [(TEXEL, 0.5f32), (TEXEL, 0.25), (ONE, 3.0), (TEXEL, 1.0)]
            .into_iter()
            .map(|(format, v)| (b.texture(size, format, WRITE, |_| floats(&vec![v; texel_bytes(format) / 4])), format))
            .collect();
        let mut call = Call::new(kind, camera(size, size, shaders::FLAG_GUIDE_ALBEDO));
        call.srvs[0] = Source::Ours(&depth, ONE);
        for (to, (texture, format)) in call.uavs.iter_mut().zip(&guides) {
            *to = Source::Ours(texture, *format);
        }
        b.call(call, size);
        read.push(guides.iter().map(|(texture, _)| b.read(texture, WRITE)).collect::<Vec<_>>());
    }
    b.tick();
    b.run();

    for (i, guides) in read.iter().enumerate() {
        let is_glass = i % 2 == 1;
        for p in guides[0].all() {
            let [specular, normals, hit, albedo] = [0, 1, 2, 3].map(|g| guides[g].floats(p));
            if i >= 2 || !there(p[0]) || behind(p[0]) {
                assert_eq!((specular[0], normals[2], hit[0], albedo[0]), (0.5, 0.25, 3.0, 1.0), "{i} {p:?}: not its surface");
                continue;
            }
            assert!(specular[..3].iter().all(|v| *v > 0.005 && *v < 0.3), "{i} {p:?}: {specular:?}");
            assert!(normals[2] > 0.999, "{i} {p:?}: {normals:?}");
            let roughness = if is_glass { 1.0 } else { 32.0 / 63.0 + 0.1 };
            assert!(near(normals[3], roughness), "{i} {p:?}: {normals:?}");
            assert_eq!(hit[0], 7.0, "{i} {p:?}: its own ray's, or a neighbour's");
            assert_eq!(albedo[0] < 1.0, is_glass, "{i} {p:?}: {albedo:?}");
        }
    }
}

#[test]
fn the_ledger_counts_what_ran() {
    let mut b = Bench::new();
    let size = [16, 16];
    b.tick();
    pass::copy_back(&b.list);
    b.run();
    let (first, was, _) = pass::landed();
    assert!(first > 0);
    distances(&mut b, size, size, camera(size, size, 0), false);
    distances(&mut b, size, size, camera(size, size, 0), true);
    let o = Opaque { size, grid: size, samples: &|_| 2.0, rays: &|_| OWN, words: false, gate: [None; 2], stale: false };
    fades(&mut b, size, size, shaders::FLAG_FULL, &|_| 51 << 8);
    opaque(&mut b, &o);
    let words = b.texture(size, WORD, WRITE, |[x, _]| vec![if x < 4 { FILLED } else { OWN }]);
    let hit = b.texture(size, ONE, READ, |[x, _]| floats(&[if x < 8 { 0.0 } else { 5.0 }]));
    let mut call = Call::new(Kind::Words, camera(size, size, 0));
    call.uavs[0] = Source::Ours(&words, WORD);
    b.call(call, size);
    let mut call = Call::new(Kind::Census, camera(size, size, 0));
    call.srvs[0] = Source::Ours(&hit, ONE);
    b.call(call, size);
    b.tick();
    pass::copy_back(&b.list);
    b.run();
    let (second, now, told) = pass::landed();
    assert_eq!((second, told), (first + 1, [0.5, 3.0, 1.0, 1.0, 1.0]));
    let since: [u32; shaders::COUNTS.len()] = std::array::from_fn(|i| now[i].wrapping_sub(was[i]));
    // (The stale one ticks twice; the opaque passes resolve twice, their second cull is another's.)
    let names = ["N_EVALUATED", "N_TRACE", "N_TRACE_STALE", "N_TRACE_TAKEN", "N_ENERGY", "N_CULL", "N_CULL_OTHER", "N_NO_OUTPUT"];
    assert_eq!(counts_of(&names, &since), [5, 1, 1, 2, 2, 1, 1, 0]);
    let names = ["N_CENSUS", "P_ALL", "P_GRID", "P_RAY", "P_FILLED", "P_NO_RAY", "P_HIT_NONE", "P_HIT_NEAR", "P_HIT_FAR", "P_WATER"];
    assert_eq!(counts_of(&names, &since), [1, 256, 256, 192, 64, 0, 128, 128, 0, 0]);
    // (A pixel in 64 of two resolves; even rays of 2.0 by a scale of 0.5 are white, and all of it is kept: the fades
    // are of the first alone, a fifth.)
    let [pixels, light, kept] = counts_of(&["L_PIXELS", "L_IN", "L_OUT"], &since);
    assert_eq!((pixels, light), (8, 8 * shaders::LIGHT));
    assert!(light.abs_diff(kept) <= pixels, "{kept} of {light}");
    let [taken, none, fading, shown] = counts_of(&["N_FADE", "N_FADE_NONE", "L_FADING", "L_KEPT"], &since);
    assert_eq!((taken, none, fading), (1, 0, 8));
    assert!((light * 4 / 5).abs_diff(shown) <= pixels, "{shown} of {light}");
}

#[test]
fn the_weighting_keeps_as_much_light_as_the_titles_filter_would() {
    let mut b = Bench::new();
    let size = [64, 64];
    b.tick();
    pass::copy_back(&b.list);
    b.run();
    let (_, was, _) = pass::landed();
    // One ray in four finds a light of 20, the others 0.1.
    let bright = |[x, y]: [u32; 2]| (x.wrapping_mul(0x9e37_79b1) ^ y.wrapping_mul(0x85eb_ca6b)).wrapping_mul(0xc2b2_ae35) >> 30 == 0;
    let samples = |p| if bright(p) { 40.0 } else { 0.2 };
    let o = Opaque { size, grid: size, samples: &samples, rays: &|_| OWN, words: false, gate: [None; 2], stale: false };
    let [_, plain] = opaque(&mut b, &o);
    b.tick();
    pass::copy_back(&b.list);
    b.run();
    let (_, now, _) = pass::landed();
    let since: [u32; shaders::COUNTS.len()] = std::array::from_fn(|i| now[i].wrapping_sub(was[i]));
    let [_, light, kept] = counts_of(&["L_PIXELS", "L_IN", "L_OUT"], &since);
    let mean = |of: &dyn Fn([u32; 2]) -> f32| plain.all().map(of).sum::<f32>() / (size[0] * size[1]) as f32;
    let (as_they_came, written) = (mean(&|p| 0.5 * samples(p)), mean(&|p| plain.floats(p)[0] / 3.0));
    // The title: the mean of y / (1 + y), brought back.
    let bent = mean(&|p| 0.5 * samples(p) / (1.0 + 0.5 * samples(p)));
    let titles = bent / (1.0 - bent);
    println!("in {as_they_came:.3}, written {written:.3}, the title's filter {titles:.3}; counted {light} and {kept}");
    assert!(written < 0.5 * as_they_came, "{written} of {as_they_came}");
}

#[test]
fn the_heaps_come_back_when_their_list_has_run() {
    let mut b = Bench::new();
    b.tick();
    b.run();
    let made = pass::HEAPS.load(Relaxed);
    for _ in 0..5 {
        b.tick();
        b.run();
    }
    assert_eq!(pass::HEAPS.load(Relaxed), made);
}
