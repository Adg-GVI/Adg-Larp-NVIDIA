//! C3RAW: the passes on the card, on pictures whose answers are known. The ledger, its clock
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
/// C3LIGHT: the title's format for a surface's normal and roughness.
const TURNED_BYTES: DXGI_FORMAT = DXGI_FORMAT_B8G8R8A8_UNORM;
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
    // How wide its filter is, as parts of the height: nothing on a mirror, all of it from a roughness of 0.125 on.
    of[7 * 4 + 3] = 0.5f32.to_bits();
    of[31 * 4 + 2] = 0.125f32.to_bits();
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
    roughness: f32,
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
    opaque_with(b, o, [0.0; 3])
}

/// C3LIGHT: the same with a ceiling, the roughness from which the title's resolve (here: black) stays, and a limit for a lone sample.
fn opaque_with(b: &mut Bench, o: &Opaque, settings: [f32; 3]) -> [Copied; 2] {
    opaque_flags(b, o, settings, 0)
}

fn opaque_flags(b: &mut Bench, o: &Opaque, settings: [f32; 3], extra: u32) -> [Copied; 2] {
    opaque_material(b, o, settings, extra, &|_| wall(o.roughness))
}

fn opaque_material(
    b: &mut Bench, o: &Opaque, [ceiling, from, stray]: [f32; 3], extra: u32, surface: &dyn Fn([u32; 2]) -> Vec<u32>,
) -> [Copied; 2] {
    let &Opaque { size, grid, samples, rays, words, gate, stale, .. } = o;
    let color = b.texture(size, TEXEL, READ, |p| floats(&[samples(p); 4]));
    let material = b.texture(size, TEXEL, READ, surface);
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
        let own = [ceiling, from].map(f32::to_bits);
        let mut call =
            Call::new(Kind::Energy, Set { own, spare_too: stray, ..set(shaders::FLAG_PACKED | shaders::FLAG_PLAIN | extra) });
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
        let o = Opaque { size, grid, samples: &|_| 2.0, rays: &|_| OWN, words, gate: [None; 2], stale: false, roughness: 0.3 };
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
    let o = Opaque { size, grid: size, samples: &|_| 2.0, rays: &|_| OWN, words: false, gate: [None; 2], stale: false, roughness: 0.3 };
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

// C3HUNT: a tile without rays, a mixed tile and a fully weighted tile.
#[cfg(feature = "monitors")]
#[test]
fn a_reflection_is_dimmed_on_early_or_weighted_returns_independently() {
    let mut b = Bench::new();
    b.tick();
    pass::copy_back(&b.list);
    b.run();
    let (_, was, _) = pass::landed();
    let size = [48, 16];
    let rays = |[x, _]: [u32; 2]| [NONE, FILLED, NONE, OWN, 0, OWN][(x / 8) as usize];
    let o = Opaque { size, grid: size, samples: &|_| 2.0, rays: &rays, words: false, gate: [None; 2], stale: false, roughness: 0.3 };
    for mode in [shaders::FLAG_FADE_EARLY, shaders::FLAG_FADE_WEIGHTED] {
        let _numbers = fades(&mut b, size, size, shaders::FLAG_FULL, &|_| 51 << 8);
        let [_, output] = opaque_flags(&mut b, &o, [0.0; 3], shaders::FLAG_FADE_WATCH | mode);
        for p in output.all() {
            let bypass = (rays(p) == NONE) == (mode == shaders::FLAG_FADE_EARLY);
            let expected = if rays(p) == FILLED { 0.0 } else if bypass { 3.0 } else { 2.4 };
            assert!((output.floats(p)[0] - expected).abs() < 0.01, "{mode} {p:?}: {:?}", output.floats(p));
        }
    }
    b.tick();
    pass::copy_back(&b.list);
    b.run();
    let (_, now, _) = pass::landed();
    let since: [u32; shaders::COUNTS.len()] = std::array::from_fn(|i| now[i].wrapping_sub(was[i]));
    let names = ["F_RUN", "F_ASK_EARLY", "F_ASK_WEIGHTED", "F_TOTAL", "F_MISSING", "F_MISSING_LIT", "F_FILLED",
                 "F_OTHER", "F_OWNER", "F_UNOWNED", "F_SKIP_EARLY", "F_SKIP_WEIGHTED"];
    assert_eq!(counts_of(&names, &since), [4, 2, 2, 48, 16, 16, 8, 0, 16, 8, 12, 12]);
}

// C3HUNT: the truck region contains precisely one measured pixel in
// this image. A single isolated notch in the fade, surrounded by clear rays.
#[cfg(feature = "monitors")]
#[test]
fn a_reflection_is_dimmed_at_the_selected_surface_and_counted_before_and_after() {
    let mut b = Bench::new();
    b.tick();
    pass::copy_back(&b.list);
    b.run();
    let (_, was, _) = pass::landed();
    let size = [48, 16];
    let centre = [20, 8];
    let cases = [
        (0, 0.2, 180.0),
        (shaders::FLAG_FADE_LOCAL, 0.2, 20.0),
        (shaders::FLAG_FADE_SMOOTH, 0.2, 0.0),
        (shaders::FLAG_FADE_SMOOTH, 0.4, 180.0),
    ];
    for (mode, roughness, expected) in cases {
        let _numbers = fades(&mut b, size, size, shaders::FLAG_FULL, &|p| if p == centre { 180 << 8 } else { 0 });
        let o = Opaque { size, grid: size, samples: &|_| 2.0, rays: &|_| OWN, words: false, gate: [None; 2], stale: false, roughness };
        let [_, output] = opaque_flags(&mut b, &o, [0.0; 3], (1 << shaders::ROI_SHIFT) | mode);
        let got = output.floats(centre)[0];
        assert!((got - 3.0 * (1.0 - expected / 255.0)).abs() < 0.01, "{mode} {roughness} {got}");
        assert!((output.floats([2, 2])[0] - 3.0).abs() < 0.01);
    }
    b.tick();
    pass::copy_back(&b.list);
    b.run();
    let (_, now, _) = pass::landed();
    let since: [u32; shaders::COUNTS.len()] = std::array::from_fn(|i| now[i].wrapping_sub(was[i]));
    let names = ["D_TRUCK", "D_FLOOR", "D_TILES", "D_COVER", "D_INVALID", "D_VALID", "D_FADED", "D_ROUGH", "D_FADE",
                 "D_CHANGED", "D_RIPPLE", "D_JUMP", "D_JOINT8", "D_JOINT13"];
    assert_eq!(counts_of(&names, &since), [8, 0, 0, 8, 0, 8, 8, 510, 1440, 4, 1280, 8, 6, 2]);
    let [light, passed] = counts_of(&["D_LIGHT", "D_PASSED"], &since);
    assert!(light.abs_diff(1024) <= 8 && passed.abs_diff(644) <= 8, "{light} {passed}");
}

#[test]
fn a_firefly_is_dimmed_filled_pixels_are_left_to_the_denoiser_and_others_stay() {
    let mut b = Bench::new();
    let size = [48, 32];
    let (firefly, filled, none) = ([24, 16], [30, 20], [10, 10]);
    let samples = |p| if p == firefly { 1000.0 } else { 1.0 };
    let rays = |p| if p == filled { FILLED } else if p == none { NONE } else { OWN };
    let o = Opaque { size, grid: size, samples: &samples, rays: &rays, words: false, gate: [None; 2], stale: false, roughness: 0.3 };
    let [_, plain] = opaque(&mut b, &o);
    let at = |p| plain.floats(p)[0];
    assert!(at(firefly) > 1.5 && at(firefly) < 150.0, "the firefly: {} of 1500", at(firefly));
    assert_eq!(at(filled), 0.0);
    assert!(near(at(none), 1.5), "{}", at(none));
    assert!(near(at([2, 2]), 1.5) && near(at([46, 30]), 1.5), "far from it: {} {}", at([2, 2]), at([46, 30]));
    assert!(plain.all().all(|p| at(p).is_finite() && at(p) >= 0.0));
}

#[cfg(feature = "monitors")]
#[test]
fn a_reflection_coverage_trial_never_enables_other_material_or_history_switches() {
    for mode in 0..=255u8 {
        assert_eq!(fade_trial(f32::from(mode)), (mode, 0));
    }
    assert_eq!(fade_trial(256.0), (0, shaders::FLAG_COVER_RAMP));
    assert_eq!(fade_trial(512.0), (0, shaders::FLAG_COVER_NORMALIZE));
    assert_eq!(fade_trial(1024.0), (0, 1 << shaders::TERM_SHIFT));
    assert_eq!(fade_trial(2048.0), (0, 2 << shaders::TERM_SHIFT));
    for mode in 1..=5u32 {
        assert_eq!(fade_trial((2048u32 << mode) as f32), (0, mode << shaders::VEHICLE_SHIFT));
    }
    for value in [257.0, 511.5, 768.0, 3072.0, f32::INFINITY] {
        assert_eq!(fade_trial(value), (0, 0));
    }
}

#[cfg(feature = "monitors")]
#[test]
fn a_reflection_coverage_trial_counts_sparse_rays_and_rejects_edges() {
    let mut b = Bench::new();
    b.tick();
    pass::copy_back(&b.list);
    b.run();
    let (_, was, _) = pass::landed();
    let size = [48, 16];
    let centre = [20, 8];
    let base = 25.0 / 255.0;
    // This image's one measured position. Nine matching rays in a 49-pixel circle,
    // then a complete circle, a discontinuity and an unsupported ray.
    for (case, expected) in [(0, 1.0), (1, base * 49.0 / 9.0), (2, base), (3, base), (4, base)] {
        let _numbers = fades(&mut b, size, size, shaders::FLAG_FULL, &|_| 230 << 8);
        let rays = |[x, y]: [u32; 2]| {
            let inside = x.abs_diff(20) <= 1 && y.abs_diff(8) <= 1;
            if case == 2 || [x, y] == centre || (case != 4 && inside) || x < 2 { OWN } else { NONE }
        };
        let o = Opaque { size, grid: size, samples: &|_| 2.0, rays: &rays, words: false, gate: [None; 2], stale: false, roughness: 0.2 };
        let mode = if case == 1 { shaders::FLAG_COVER_NORMALIZE } else { shaders::FLAG_COVER_RAMP };
        let flags = (1 << shaders::ROI_SHIFT) | shaders::FLAG_LAYER | mode;
        let [_, output] = opaque_material(&mut b, &o, [0.0; 3], flags, &|p| {
            wall(if case == 3 && p == [21, 8] { 0.65 } else { o.roughness })
        });
        let got = output.floats(centre)[0];
        assert!((got - 3.0 * expected).abs() < 0.01, "{case} {got}");
        assert!((output.floats([0, 8])[0] - 3.0 * base).abs() < 0.01, "image edge");
    }
    b.tick();
    pass::copy_back(&b.list);
    b.run();
    let (_, now, _) = pass::landed();
    let since: [u32; shaders::COUNTS.len()] = std::array::from_fn(|i| now[i].wrapping_sub(was[i]));
    let names = ["Q_RAMP", "Q_NORMALIZE", "Q_TRIED", "Q_BORDER", "Q_SURFACE", "Q_DENSE", "Q_SPARSE", "Q_SUPPORT", "D_CHANGED"];
    assert_eq!(counts_of(&names, &since), [8, 2, 10, 0, 4, 2, 4, 36, 4]);
}

#[cfg(feature = "monitors")]
#[test]
fn a_reflection_fade_term_preserves_class_and_reports_only_changed_samples() {
    let mut b = Bench::new();
    b.tick();
    pass::copy_back(&b.list);
    b.run();
    let (_, was, _) = pass::landed();
    let size = [48, 16];
    let centre = [20, 8];
    for (mode, word, shown) in [(0, 51 << 8, 0.8), (1, 128, 1.0), (2, (51 << 8) | 128, 0.8)] {
        let numbers = fades(&mut b, size, size, shaders::FLAG_FULL, &|p| if p[0] == 0 { 0xffff } else { word | 121 });
        let o = Opaque { size, grid: size, samples: &|_| 2.0, rays: &|_| OWN, words: false, gate: [None; 2], stale: false, roughness: 0.2 };
        let flags = (1 << shaders::ROI_SHIFT) | (mode << shaders::TERM_SHIFT);
        let [_, output] = opaque_flags(&mut b, &o, [0.0; 3], flags);
        assert!((output.floats(centre)[0] - 3.0 * shown).abs() < 0.01);
        let restored = b.read(&numbers, WRITE);
        b.run();
        for p in restored.all() {
            assert_eq!((restored.floats(p)[0] * 65535.0).round() as u32, if p[0] == 0 { 0xffff } else { 121 });
        }
    }
    b.tick();
    pass::copy_back(&b.list);
    b.run();
    let (_, now, _) = pass::landed();
    let since: [u32; shaders::COUNTS.len()] = std::array::from_fn(|i| now[i].wrapping_sub(was[i]));
    let names = ["T_ROUGH", "T_ANGLE", "T_CHANGED", "T_SAME", "D_VALID"];
    assert_eq!(counts_of(&names, &since), [2, 2, 4, 2, 6]);
}

#[cfg(feature = "monitors")]
#[test]
fn a_reflection_vehicle_trial_requires_the_title_mark_and_requested_layer() {
    let mut b = Bench::new();
    b.tick();
    pass::copy_back(&b.list);
    b.run();
    let (_, was, _) = pass::landed();
    let size = [48, 16];
    // C3HUNT: the meter sees only [20,8] with ROI 1, nothing with ROI 0.
    // All pixels must get the same treatment regardless of the meter.
    // A neighbouring person must keep the original attenuation.
    for (roi, mode, stencil, layer, expected) in [
        (1, 1, 0x42, 0x39, 0.2), (1, 2, 0x42, 1, 0.8), (1, 3, 0x4a, 1, 1.0),
        (1, 4, 0x42, 0x39, 0.8), (1, 5, 0x42, 0x39, 1.0), (1, 5, 0x42, 0x21, 0.2),
        (1, 3, 0x41, 0x39, 0.2), (1, 3, 2, 0x39, 0.2), (1, 3, 0, 0x39, 0.2),
        (0, 2, 0x42, 1, 0.8), (0, 3, 0x4a, 1, 1.0), (0, 4, 0x42, 0x39, 0.8), (0, 5, 0x42, 0x39, 1.0),
    ] {
        let numbers = b.texture(size, ONE, WRITE, |_| floats(&[(204 << 8) as f32 / 65535.0]));
        let kind = b.texture(size, WORDS, READ, |p| vec![0, if p[0] == 22 { 0x41 } else { stencil }]);
        let mask = b.texture(size, WORD, WRITE, |_| vec![layer]);
        let mut call = Call::new(Kind::Fade, Set { render: size, grid: size, flags: shaders::FLAG_FULL, ..Set::default() });
        call.uavs[0] = Source::Ours(&numbers, ONE);
        if stencil != 0 {
            call.set.flags |= shaders::VEHICLE_STENCIL | shaders::VEHICLE_MASK;
            call.srvs[0] = Source::Ours(&kind, WORDS);
            call.uavs[1] = Source::Ours(&mask, WORD);
        }
        b.call(call, size);
        let o = Opaque { size, grid: size, samples: &|_| 2.0, rays: &|_| OWN, words: false, gate: [None; 2], stale: false, roughness: 0.2 };
        let flags = (roi << shaders::ROI_SHIFT) | shaders::FLAG_LAYER | (mode << shaders::VEHICLE_SHIFT);
        let [_, output] = opaque_flags(&mut b, &o, [0.0; 3], flags);
        for p in output.all() {
            let got = output.floats(p)[0];
            let shown = if p[0] == 22 { 0.2 } else { expected };
            assert!((got - 3.0 * shown).abs() < 0.01, "roi={roi} {mode} {stencil} {layer} {p:?}: {got}");
        }
    }
    b.tick();
    pass::copy_back(&b.list);
    b.run();
    let (_, now, _) = pass::landed();
    let since: [u32; shaders::COUNTS.len()] = std::array::from_fn(|i| now[i].wrapping_sub(was[i]));
    let names = ["D_VALID", "V_MISSING", "V_REST", "V_VEHICLE", "V_L0", "V_L1", "V_L2", "V_L3",
                 "V_UNKNOWN", "V_ALT", "V_MATCH", "V_CHANGED", "V_MASK", "V_OUTSIDE", "V_FADED", "D_CHANGED"];
    assert_eq!(counts_of(&names, &since), [18, 2, 4, 12, 4, 0, 2, 6, 0, 6, 10, 8, 16, 0, 10, 8]);
}

#[test]
fn a_mirror_keeps_the_light_it_shows_and_a_rougher_surface_spreads_it() {
    let size = [48, 32];
    let lamp = [24, 16];
    let shown = |roughness| {
        let mut b = Bench::new();
        let samples = |p| if p == lamp { 1000.0 } else { 1.0 };
        let o = Opaque { size, grid: size, samples: &samples, rays: &|_| OWN, words: false, gate: [None; 2], stale: false, roughness };
        opaque(&mut b, &o)[1].floats(lamp)[0]
    };
    let [mirror, polished, rough] = [0.0, 0.02, 0.3].map(shown);
    assert!(near(mirror, 1500.0), "a mirror's lamp: {mirror} of 1500");
    assert!(polished < 750.0 && rough < 150.0, "{polished} and {rough} of 1500");
}

/// C3LIGHT: a bright sample that stands alone on rough ground comes down; a lamp's picture, whose pixels have bright ones beside them,
/// and a mirror's stay as they are.
#[test]
fn a_limit_cuts_a_sample_that_stands_alone_and_no_lamp() {
    let size = [48, 32];
    let at = [24, 16];
    let shown = |wide: u32, roughness, stray| {
        let mut b = Bench::new();
        let samples = |[x, y]: [u32; 2]| if x.abs_diff(at[0]) <= wide && y.abs_diff(at[1]) <= wide { 1000.0 } else { 0.01 };
        let o = Opaque { size, grid: size, samples: &samples, rays: &|_| OWN, words: false, gate: [None; 2], stale: false, roughness };
        opaque_with(&mut b, &o, [0.0, 0.0, stray])[1].floats(at)[0]
    };
    let [free, cut] = [0.0, 6.0].map(|s| shown(0, 0.3, s));
    assert!(cut > 0.0 && cut < 0.1 * free, "alone: {free}, with the limit {cut}");
    assert_eq!(shown(1, 0.3, 6.0), shown(1, 0.3, 0.0), "a lamp's picture");
    assert!(near(shown(0, 0.0, 6.0), 1500.0), "a mirror");
}

/// C3LIGHT: what is written comes no higher than the ceiling, and is as it was below half of it.
#[test]
fn a_soft_ceiling_holds_what_is_bright_and_leaves_the_rest() {
    let size = [24, 16];
    let shown = |sample: f32, ceiling| {
        let mut b = Bench::new();
        let roughness = 0.0;
        let o = Opaque { size, grid: size, samples: &|_| sample, rays: &|_| OWN, words: false, gate: [None; 2], stale: false, roughness };
        opaque_with(&mut b, &o, [ceiling, 0.0, 0.0])[1].floats([9, 7])[0]
    };
    // (In the frame's own light a sample counts half, and three times that light is written: a ceiling of 2 is 6.)
    assert!(near(shown(1.8, 2.0), 2.7) && near(shown(1.8, 0.0), 2.7), "below half of it");
    let [free, held, brighter] = [shown(8.0, 0.0), shown(8.0, 2.0), shown(1000.0, 2.0)];
    assert!(near(free, 12.0) && (held - 5.25).abs() < 0.02, "{free}, held at {held}");
    assert!(brighter > held && brighter <= 6.0, "{brighter}");
}

/// C3LIGHT: from a roughness on what the title's resolve wrote stays, dimmed by the fade as the bare samples are.
#[test]
fn the_titles_resolve_stays_from_a_roughness_on() {
    let size = [24, 16];
    let shown = |roughness, words| {
        let mut b = Bench::new();
        let o = Opaque { size, grid: size, samples: &|_| 2.0, rays: &|_| OWN, words, gate: [None; 2], stale: false, roughness };
        let [packed, plain] = opaque_with(&mut b, &o, [0.0, 0.2, 0.0]);
        if words { unpacked(packed.words([9, 7])[0])[0] } else { plain.floats([9, 7])[0] }
    };
    for words in [false, true] {
        assert!(near(shown(0.1, words), 3.0), "smoother: the bare sample");
        assert_eq!(shown(0.5, words), 0.0, "rougher: the title's, which is black here");
    }
}

/// C3LIGHT: the texture the title has (2293 by 960 pixels, 87: BGRA bytes) is taken, and one that is not says why.
#[test]
fn the_layer_is_taken_from_the_titles_own_format() {
    let render = [2288, 960];
    let kind = |size, format| layer_kind(Some((size, format)), render);
    assert_eq!([kind([2293, 960], 87), kind(render, 87), kind(render, 90), kind(render, 28)], [TAKEN; 4]);
    assert_eq!([layer_kind(None, render), kind(render, 24), kind([1146, 480], 87)], [1, 2, 3]);
}

/// C3LIGHT: a wall of asphalt with a film of water over its left, and further on over every other pixel. The layer comes in the
/// title's format, by the resolve.
#[test]
fn the_guides_get_the_surface_the_rays_left() {
    let mut b = Bench::new();
    let size = [24, 16];
    let mixed = |[x, _]: [u32; 2]| x >= 14;
    let film = move |[x, y]: [u32; 2]| x < 6 || (mixed([x, y]) && (x + y) % 2 == 0);
    let told = |b: &mut Bench, mode: u32, stale: bool| {
        // (Straight up z is 0x800800: red 0, green 8, blue 128; blue comes first in memory.)
        let layer = b.texture(size, TURNED_BYTES, READ, |p| {
            let rough = if film(p) { 26u32 } else { 204 };
            vec![128 | 8 << 8 | rough << 24]
        });
        let samples = b.texture(size, TEXEL, READ, |_| floats(&[1.0; 4]));
        let exposure = b.texture([1, 1], TEXEL, READ, |_| floats(&[1.0; 4]));
        let words = b.texture(size, WORD, WRITE, |_| vec![OWN]);
        let plain = b.zeros(size, TEXEL);
        let constants = [Some(scales(b, [0.5, 3.0])), Some(frame(b, false))];
        let set = Set { own: [mode, 0], ..camera(size, size, 0) };
        let mut call = Call::new(Kind::Words, set);
        call.uavs[0] = Source::Ours(&words, WORD);
        b.call(call, size);
        let flags = shaders::FLAG_FULL | shaders::FLAG_PLAIN | shaders::FLAG_LAYER;
        let mut call = Call::new(Kind::Energy, Set { render: size, grid: size, flags, ..Set::default() });
        call.srvs[0] = Source::Ours(&samples, TEXEL);
        call.srvs[1] = Source::Ours(&layer, TURNED_BYTES);
        call.srvs[2] = Source::Ours(&exposure, TEXEL);
        call.uavs[1] = Source::Ours(&plain, TEXEL);
        call.constants = constants;
        b.call(call, size);
        if stale {
            b.tick();
        }
        let [normals, out] = [READ, WRITE].map(|state| b.texture(size, TEXEL, state, |_| floats(&[0.0, 0.0, 1.0, 0.8])));
        let depth = b.texture(size, ONE, READ, |_| floats(&[NEAR / 10.0]));
        let specular = b.texture(size, TEXEL, WRITE, |_| floats(&[0.02; 4]));
        let mut call = Call::new(Kind::Surface, set);
        call.srvs[0] = Source::Ours(&normals, TEXEL);
        call.srvs[1] = Source::Ours(&depth, ONE);
        call.uavs[0] = Source::Ours(&specular, TEXEL);
        b.call(call, size);
        let mut call = Call::new(Kind::SurfaceGuide, set);
        call.uavs[0] = Source::Ours(&out, TEXEL);
        b.call(call, size);
        b.tick();
        let read = [b.read(&out, WRITE), b.read(&specular, WRITE)];
        b.run();
        read
    };
    b.tick();
    let [normals, specular] = told(&mut b, 1, false);
    for p in normals.all() {
        let [n, s] = [&normals, &specular].map(|t| t.floats(p));
        assert!(n[2] > 0.999, "{p:?}: {n:?}");
        match p[0] {
            0..5 => assert!((n[3] - 0.1).abs() < 0.005 && s[0] > 0.04, "{p:?}, the film: {n:?} {s:?}"),
            7..13 => assert!(near(n[3], 0.8) && near(s[0], 0.02), "{p:?}, no film: {n:?} {s:?}"),
            // (Four or five of nine; at the picture's edges three of six or two of four.)
            15..24 => assert!((0.40..0.50).contains(&n[3]) && s[0] > 0.03, "{p:?}, by its share: {n:?} {s:?}"),
            _ => {}
        }
    }
    for (mode, stale) in [(0, false), (1, true)] {
        let [normals, specular] = told(&mut b, mode, stale);
        assert!(normals.all().all(|p| near(normals.floats(p)[3], 0.8) && near(specular.floats(p)[0], 0.02)), "{mode} {stale}");
    }
    // One even wall has no spread: nothing is wider.
    let [normals, _] = told(&mut b, 2, false);
    assert!((normals.floats([2, 8])[3] - 0.1).abs() < 0.01 && near(normals.floats([10, 8])[3], 0.8));
}

#[test]
fn nothing_is_written_from_old_rays_nor_where_the_titles_dispatch_had_no_groups() {
    let mut b = Bench::new();
    let size = [24, 16];
    let ran = |b: &mut Bench, gate, stale| {
        let o = Opaque { size, grid: size, samples: &|_| 2.0, rays: &|_| OWN, words: false, gate, stale, roughness: 0.3 };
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
        // C3NIGHT: a lamp in the glass stays a lamp; what is no number is 0, its channel alone.
        assert!(like(at(1), [150.0, 1.5, 1.5]) && like(at(2), [0.0, 1.5, 1.5]), "{:?} {:?}", at(1), at(2));
        assert_eq!(at(3), [0.0; 3], "a pixel without a ray stays the title's");
        assert!(like(at(9), [3.0; 3]));
        assert!(plain.all().all(|p| words == (plain.floats(p) == [0.0; 4]) || p[0] <= 3));
    }
}

/// C3LIGHT: a lone lamp in the water is held down by the dark round it, an even light stays as it is, and what has no ray counts for
/// nothing.
#[test]
fn c3light_a_lone_ray_of_the_water_is_held_down() {
    let mut b = Bench::new();
    let (size, k) = ([24, 16], 2.0f32);
    let samples = b.texture(size, TEXEL, READ, |[x, y]| {
        floats(&match [x, y] {
            [4, 5] => [400.0, 400.0, 400.0, 0.0],
            [x, _] if x >= 12 => [3.0, 3.0, 3.0, 0.0],
            _ => [0.0; 4],
        })
    });
    let owners = b.texture(size, WORD, READ, |[x, _]| vec![if x == 11 { NONE } else { OWN }]);
    let exposure = b.texture([1, 1], TEXEL, READ, |_| floats(&[k, 0.0, 0.0, 0.0]));
    let plain = b.zeros(size, TEXEL);
    let packed = b.zeros(size, WORD);
    let own = [3, 0.02f32.to_bits()];
    let set = Set { render: size, grid: size, flags: shaders::FLAG_PACKED | shaders::FLAG_PLAIN | shaders::FLAG_WATER, own, ..Set::default() };
    let mut call = Call::new(Kind::Layer, set);
    let constants = frame(&mut b, false);
    call.constants = [Some(scales(&mut b, [1.0, 1.0])), Some(constants)];
    call.srvs[0] = Source::Ours(&samples, TEXEL);
    call.srvs[1] = Source::Ours(&owners, WORD);
    call.srvs[2] = Source::Ours(&exposure, TEXEL);
    call.uavs[0] = Source::Ours(&packed, WORD);
    call.uavs[1] = Source::Ours(&plain, TEXEL);
    b.call(call, size);
    let plain = b.read(&plain, WRITE);
    b.run();
    let at = |x, y| plain.floats([x, y])[0];
    // It has almost the whole of 1 / k, and its own pixel 16 parts of 256 of that.
    let lone = 400.0 / (1.0 + k * 400.0) * 16.0 / 256.0;
    let lone = lone / (1.0 - k * lone);
    assert!((at(4, 5) - lone).abs() < 0.1 * lone, "{} for {lone}", at(4, 5));
    assert!(at(3, 5) > 0.2 * lone && at(3, 5) < lone && at(1, 5) < 0.1 * lone, "{} {}", at(3, 5), at(1, 5));
    assert!(at(4, 9) == 0.0 && at(11, 5) == 0.0, "{} {}", at(4, 9), at(11, 5));
    assert!((at(15, 5) - 3.0).abs() < 0.01 && (at(18, 9) - 3.0).abs() < 0.01, "{} {}", at(15, 5), at(18, 9));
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

/// C3LIGHT: where it is asked for, a rough surface's distance is short and a smooth one's stays.
#[test]
fn a_rough_surfaces_distance_is_short_where_that_is_asked_for() {
    let mut b = Bench::new();
    let size = [16, 16];
    let near_too = Set { own: [1, 0], ..camera(size, size, 0) };
    let hit = distances(&mut b, size, size, near_too, false);
    // (The wall's roughness is 0.3, one pixel's 0.6; that one has a ray of its own at half size alone.)
    assert_eq!((hit.floats([8, 8])[0], hit.floats([3, 3])[0]), (5.0, 65504.0));
    let half = distances(&mut b, size, [8, 8], Set { own: [1, 0], ..camera(size, [8, 8], 0) }, false);
    let [short, other] = [[9, 13], [8, 13]].map(|p| half.floats(p)[0]);
    assert!((short - 0.01).abs() < 0.001 && other == 5.0, "{short} {other}");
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

/// C3LIGHT: water as smooth as a mirror (no roughness in its six bits) is told of too; before, it was not.
#[test]
fn smooth_water_takes_the_guides_as_any_water() {
    let mut b = Bench::new();
    let size = [16, 16];
    let up = 0x80_0800u32;
    let water = b.texture(size, BYTES, READ, |[x, y]| vec![if x >= 12 { 0 } else if y < 8 { up } else { up | 32 << 24 }]);
    let water_depth = b.texture(size, ONE, READ, |[x, _]| floats(&[if x < 12 { 0.02 } else { 0.0 }]));
    let depth = b.texture(size, ONE, READ, |_| floats(&[0.01]));
    let far = b.texture(size, PAIR, READ, |_| floats(&[7.0, 0.0]));
    let owners = b.texture(size, WORD, READ, |_| vec![OWN]);
    let mut surface = Call::new(Kind::WaterSurface, camera(size, size, 0));
    surface.constants[1] = Some(b.constants(&[0u32; 43 * 4]));
    surface.srvs[0] = Source::Ours(&water, BYTES);
    surface.srvs[1] = Source::Ours(&water_depth, ONE);
    b.call(surface, size);
    let flags = shaders::PLANE_WATER_RAYS << shaders::PLANE_SHIFT | shaders::STAMP_WATER_RAYS << shaders::STAMP_SHIFT;
    let mut rays = Call::new(Kind::Rays, camera(size, size, flags));
    rays.srvs[0] = Source::Ours(&far, PAIR);
    rays.srvs[1] = Source::Ours(&owners, WORD);
    b.call(rays, size);
    let read = [1u32, 0].map(|all| {
        let guides = [TEXEL, TEXEL, ONE].map(|format| b.texture(size, format, WRITE, |_| floats(&vec![3.0; texel_bytes(format) / 4])));
        let mut call = Call::new(Kind::WaterGuide, Set { own: [all, 0], ..camera(size, size, 0) });
        call.srvs[0] = Source::Ours(&depth, ONE);
        for ((to, texture), format) in call.uavs.iter_mut().zip(&guides).zip([TEXEL, TEXEL, ONE]) {
            *to = Source::Ours(texture, format);
        }
        b.call(call, size);
        [b.read(&guides[1], WRITE), b.read(&guides[2], WRITE)]
    });
    b.tick();
    b.run();
    for (all, [normals, hit]) in [true, false].into_iter().zip(&read) {
        for p @ [x, y] in normals.all() {
            let (roughness, distance) = (normals.floats(p)[3], hit.floats(p)[0]);
            if x < 12 && (all || y >= 8) {
                assert!(near(roughness, if y < 8 { 0.0 } else { 32.0 / 63.0 }), "{p:?}: {roughness}");
                assert_eq!(distance, 7.0, "{p:?}");
            } else {
                assert_eq!((roughness, distance), (3.0, 3.0), "{p:?}: no water, or not told of");
            }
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
    let o = Opaque { size, grid: size, samples: &|_| 2.0, rays: &|_| OWN, words: false, gate: [None; 2], stale: false, roughness: 0.3 };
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
    let o = Opaque { size, grid: size, samples: &samples, rays: &|_| OWN, words: false, gate: [None; 2], stale: false, roughness: 0.3 };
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
