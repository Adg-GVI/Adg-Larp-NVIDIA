//! C3PT: the choice of what is traced, and the pass on the card over a floor with a wall on it.

use std::mem::ManuallyDrop;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Interface;

use super::*;
use crate::barriers;

#[test]
fn the_resolves_are_known_by_their_compute_programs() {
    assert!(RESOLVES.is_sorted_by(|a, b| a.0 < b.0));
    assert_eq!(resolve("compute", "34fb51b8a0312e82"), Some(Resolve::Whole));
    assert_eq!(resolve("compute", "cf76630573822d04"), Some(Resolve::Half));
    assert_eq!(resolve("pixel", "34fb51b8a0312e82"), None);
    assert_eq!(resolve("compute", pass::PROGRAM), None);
    assert_eq!(part("compute", "34fb51b8a0312e82"), Some(Part::Resolve(Resolve::Whole)));
    // `standard`'s hit programs: a palette at its data's third word, a matrix at its second's third; the first has no lamps.
    let layout = [2 | (2 + 8 / 4) << 3, 0, 0, 0];
    let standard = part("compute", "32738648a576fea0");
    assert!(matches!(standard, Some(Part::Strikes(Class { layout: l, lamps: false, .. })) if l == layout), "{standard:?}");
    // `standard_2lyr`'s, with lamps; and a class of the ground that has programs with lamps alone.
    let two = part("compute", "9a6eb0b35e956927");
    assert!(matches!(two, Some(Part::Strikes(Class { layout: l, lamps: true, .. })) if l[0] >> 23 & 3 == 1), "{two:?}");
    let ground = part("compute", "1cc4a387e7ab270f");
    assert!(matches!(ground, Some(Part::Strikes(Class { layout: [l, 0, 0, 0], .. })) if l == 1 << 30 | 1 << 3), "{ground:?}");
    assert_eq!(part("pixel", "32738648a576fea0"), None);
    assert_eq!(part("compute", "0000000000000000"), None);
}

/// The table of the materials' classes: every line reads, no program is of two classes, and what is not known says so.
#[test]
fn the_classes_are_read() {
    let all = classes::read(include_str!("classes.txt")).unwrap();
    assert!(all.keys().all(|h| h.len() == 16 && h.bytes().all(|b| b.is_ascii_hexdigit())));
    assert!(all.values().filter(|c| c.layout[0] != 0).count() > 600 && all.values().any(|c| c.layout[0] == 0));
    assert!(all.values().any(|c| c.lamps) && all.values().any(|c| !c.lamps));
    let one = |first| Some([first, 0, 0, 0]);
    assert_eq!(classes::layout("-", "-"), one(1 << 3));
    assert_eq!(classes::layout("8:0", "44"), one(2 | (2 + 11) << 3 | 1 << 28));
    assert_eq!(classes::layout("4@12", "-"), one(3 | 1 << 3 | 1 << 25), "another texture");
    assert_eq!(classes::layout("ground", "-"), one(1 << 3 | 1 << 30));
    assert_eq!(classes::layout("?", "?"), one(0));
    // Two layers above the first: its coordinates' word, the alpha's, then of each the texture, its coordinates, mask, coordinates.
    let layers = classes::layout("4", "20,276:16,72,44,116:64,192,44,228");
    let first = 1 | 1 << 3 | 5 << 9 | 69 << 16 | 2 << 23;
    assert_eq!(layers, Some([first, 4 | 18 << 8 | 11 << 16 | 29 << 24, 16 | 48 << 8 | 11 << 16 | 57 << 24, 0]));
    let not = [("32", "-"), ("0", "-"), ("8", "7"), ("8", "248"), ("?", "8"), ("", ""), ("-:0", "-"), ("ground", "8")];
    let not_layers = [
        ("4", "20:16,72,44,116"),
        ("4", "20,276:16,72,44"),
        ("4", "20,276:16,72,44,1024"),
        ("4", "20,276:4,4,4,4:4,4,4,4:4,4,4,4:4,4,4,4"),
    ];
    for (colour, place) in not.into_iter().chain(not_layers) {
        assert_eq!(classes::layout(colour, place), None, "{colour} {place}");
    }
    assert!(classes::read("a - - 1111111111111111\nb 8 8 1111111111111111").is_err(), "one program, two layouts");
    assert!(classes::read("a - -").is_err());
    let no_small = classes::read("a - - - 1111111111111111").unwrap();
    assert!(no_small.len() == 1 && no_small["1111111111111111"].lamps, "a class whose programs all have the lamps");
}

/// Every word a class of layers is read by lies within what the program checks for: 128 bytes of the material's data, 480 of the
/// second.
#[test]
fn the_layers_lie_in_what_is_checked() {
    let all = classes::read(include_str!("classes.txt")).unwrap();
    let mut most = [0; 2];
    for class in all.values().filter(|c| c.layout[0] >> 23 & 3 != 0) {
        let [first, layers @ ..] = class.layout;
        let word = |w: u32, i: u32| 4 * (w >> (8 * i) & 255);
        assert!(4 * (first >> 9 & 127) >= 4, "its share of the palette stands before its coordinates");
        most[1] = most[1].max(4 * (first >> 16 & 127) + 4);
        for (i, layer) in layers.into_iter().take((first >> 23 & 3) as usize).enumerate() {
            assert!(layer != 0 && (i > 0 || word(layer, 1) >= 20), "{first:#x} {layers:x?}");
            most[0] = most[0].max(word(layer, 0).max(word(layer, 2)) + 4);
            // (The mask's weights begin on the next 16 bytes past its coordinates' two words, and its shape is 32 long.)
            most[1] = most[1].max(((word(layer, 3) + 23) & !15) + 32).max(word(layer, 1) + 16);
        }
    }
    assert!(most[0] > 4 && most[0] <= 128 && most[1] > 4 && most[1] <= 480, "{most:?}");
}

/// A bin's words are where the program looks for them, and a class that is not known takes them back.
#[test]
fn a_bin_has_its_class_s_layout() {
    let class = |layout| Class { layout, lamps: false, line: 1 };
    classes::learn(1022, class([0x12, 0, 0, 0]));
    classes::learn(1021, class([0x34, 5, 6, 7]));
    classes::learn(5000, class([0xFF; 4]));
    assert_eq!(classes::known()[1020..1023], [[0; 4], [0x34, 5, 6, 7], [0x12, 0, 0, 0]]);
    classes::learn(1021, class([0; 4]));
    assert_eq!(classes::known()[1020..1023], [[0; 4], [0; 4], [0x12, 0, 0, 0]]);
    assert_eq!(classes::count(&classes::known()), 1);
    assert_eq!([classes::name(1021), classes::name(1020), classes::name(5000)], [Some("cloth_default"), None, None]);
}

#[test]
fn strikes_go_on_from_the_frame_before_alone() {
    let parts = full::F_TIME | full::F_CACHE;
    assert!(full::goes_on(1, (7, parts), (8, parts | full::F_WORLD)));
    assert!(!full::goes_on(0, (7, parts), (8, parts)), "the first");
    assert!(!full::goes_on(1, (6, parts), (8, parts)), "a frame between");
    assert!(!full::goes_on(1, (8, parts), (8, parts)), "the same frame");
    assert!(!full::goes_on(1, (7, parts), (8, parts | full::F_LAMPS)), "a part switched");
}

#[test]
fn the_full_level_s_buffers_begin_on_sixteen_bytes_and_their_bias() {
    let mut at = [0x1000; full::BUFFERS];
    (at[0], at[7], at[8], at[14]) = (0x1004, 0x100c, 0x1008, 0x1004);
    assert_eq!(full::past_16(&at), [0xC000_0004, 0x0400_0008]);
    at[15] = 0x100c;
    assert_eq!(full::past_16(&at), [0xC000_0004, 0xC400_0008]);
}

#[test]
fn the_full_level_s_line_says_parts_of_what_was_asked() {
    let mut n = [0; full::COUNTED];
    let given = [("blocks", 2), ("rays", 4), ("near", 1), ("far", 1), ("sky", 2), ("colour", 1), ("class", 1), ("kept", 1), ("age", 9)];
    let more = [("layered", 1), ("near_cell", 1), ("asked", 3), ("pixels", 1), ("stock", 1), ("before", 1024), ("after", 512)];
    for (name, v) in given.into_iter().chain(more) {
        n[full::COUNTS.iter().position(|c| *c == name).unwrap()] = v;
    }
    n[full::COUNTS.len() + 700] = 1;
    let text = full::told(n);
    let parts = [
        "near_structure=25.0% far_structure=25.0% sky=50.0%",
        "colour=50.0% (of layers=50.0% the ground's=0.0%; class=50.0%",
        "near_lamp_cells=50.0% lamps_asked=3.0",
        "kept=50.0%",
        "count=9.0",
        "2.0000 -> 1.0000",
        "not known: no program yet (700) 50.0%",
    ];
    for part in parts {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert!(text.ends_with('%'), "the bins add up: {text}");
    n[full::COUNTS.len() + 701] = 1;
    assert!(full::told(n).ends_with(", in all 2 of 1"), "{}", full::told(n));
    let nothing = full::told([0; full::COUNTED]);
    assert!(!nothing.contains("NaN") && nothing.ends_with("not known: none"), "{nothing}");
}

fn set() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders").join("replace")
}

/// Each program a structure is taken from declares the view it is, and no view is both.
#[test]
fn the_structures_are_views_of_their_programs() {
    assert!(NEAR_AT.is_sorted_by(|a, b| a.0 < b.0) && FAR_AT.is_sorted_by(|a, b| a.0 < b.0));
    assert!(!FAR_AT.iter().any(|f| NEAR_AT.contains(f)));
    for (hash, k) in NEAR_AT.into_iter().chain(FAR_AT) {
        let file = set().join(format!("{hash}.compute.views"));
        let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{hash}: {e}"));
        assert!(text.lines().any(|l| l.starts_with(&format!("{k} "))), "{hash}: view {k}\n{text}");
    }
}

#[test]
fn a_structure_is_of_this_frame_or_the_last() {
    assert_eq!(near(Some((0x10, 7)), 7), Ok((0x10, 0)));
    assert_eq!(near(Some((0x10, 7)), 8), Ok((0x10, 1)));
    assert!(near(Some((0x10, 7)), 9).is_err());
    assert!(near(None, 9).is_err());
}

/// The title's programs for two kinds of surfaces run over one light: it is changed ahead of the first alone.
#[test]
fn a_light_is_changed_once_a_frame() {
    let mut last = [(0, 0, 0); 4];
    assert!(first(&mut last, 1, 10, 100));
    assert!(!first(&mut last, 1, 10, 101), "another list of the frame");
    assert!(!first(&mut last, 1, 11, 100), "the list went on past the frame's end");
    assert!(first(&mut last, 2, 10, 100), "another light");
    assert!(first(&mut last, 1, 11, 102));
    for light in 3..9 {
        assert!(first(&mut last, light, 11, 103));
        assert!(!first(&mut last, light, 11, 104));
    }
}

#[test]
fn the_light_is_written_in_a_form_a_program_can_write() {
    assert_eq!(written_as(67), Some((42, false)), "the title's packed light");
    assert_eq!(written_as(10), Some((10, true)));
    assert_eq!(written_as(26), Some((26, true)));
    assert_eq!(written_as(28), None);
}

#[test]
fn a_buffer_begins_on_sixteen_bytes_and_its_bias() {
    assert_eq!(pass::bias(&[0x1000, 0x1004, 0x1008, 0x100c, 0x1010]), 0x0c840);
}

#[test]
fn the_line_says_parts_of_what_was_asked() {
    let mut n = [0; COUNTS.len()];
    for (name, v) in [("pixels", 2), ("rays", 4), ("hits", 2), ("lit", 1), ("unlit", 1), ("before", 1024), ("after", 512)] {
        n[COUNTS.iter().position(|c| *c == name).unwrap()] = v;
    }
    let text = told(n);
    assert!(text.contains("pixels=2 rays=4 hits=50.0% lit=50.0%") && text.contains("2.0000 -> 1.0000"), "{text}");
    assert!(!told([0; COUNTS.len()]).contains("NaN"));
}

const SIZE: u32 = 64;
const PIXELS: usize = (SIZE * SIZE) as usize;
/// The picture's half width at a distance of 1, the floor under the camera, the wall ahead of it and its upper edge.
const SPREAD: f32 = 0.7;
const FLOOR: f32 = -1.0;
const WALL: f32 = 4.0;
const TOP: f32 = 1.0;
const COPY_ROW: usize = (SIZE as usize * 16).next_multiple_of(256);

/// How far away what stands in pixel `x`, `y` is, along the view (y ahead, z up); on the floor or not. None: the sky.
fn seen(y: u32) -> Option<(f32, bool)> {
    let up = SPREAD * (1.0 - 2.0 * (y as f32 + 0.5) / SIZE as f32);
    let floor = if up < 0.0 { FLOOR / up } else { f32::INFINITY };
    if floor < WALL {
        return Some((floor, true));
    }
    (up * WALL <= TOP).then_some((WALL, false))
}

/// A program of ours, with what it includes.
fn compiled(number: &str) -> Vec<u8> {
    let read = |name: &str| std::fs::read_to_string(set().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
    let source = read(&format!("{number}.compute.hlsl")).replace("#include \"path_tracing.hlsli\"", &read("path_tracing.hlsli"));
    crate::frontbench::compiled(&source, "cs_6_6", &[])
}

struct Bench {
    device: ID3D12Device,
    queue: ID3D12CommandQueue,
    list: HostList,
    keep: Vec<ID3D12Resource>,
}

impl Bench {
    fn new() -> Bench {
        pass::made_now(&compiled(pass::PROGRAM));
        let host = crate::host::host().expect("a host device");
        let desc = D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() };
        // SAFETY: plain creation.
        let queue = unsafe { host.device.CreateCommandQueue(&desc) }.expect("a queue");
        Bench { device: host.device.clone(), queue, list: host.new_list().expect("a list"), keep: Vec::new() }
    }

    fn made(&self, desc: &D3D12_RESOURCE_DESC, heap: D3D12_HEAP_TYPE, state: D3D12_RESOURCE_STATES) -> ID3D12Resource {
        let heap = D3D12_HEAP_PROPERTIES { Type: heap, ..Default::default() };
        let mut made: Option<ID3D12Resource> = None;
        // SAFETY: plain creation into our own out value.
        unsafe { self.device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, desc, state, None, &mut made) }.expect("a resource");
        made.expect("a resource")
    }

    fn buffer(&self, bytes: u64, heap: D3D12_HEAP_TYPE, state: D3D12_RESOURCE_STATES) -> ID3D12Resource {
        let flags = if heap == D3D12_HEAP_TYPE_DEFAULT { D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS } else { D3D12_RESOURCE_FLAG_NONE };
        self.made(&crate::ported::testcard::buffer_desc(bytes, flags), heap, state)
    }

    /// Words the card reads, in memory the CPU writes.
    fn upload(&mut self, words: &[u32]) -> ID3D12Resource {
        let buffer = self.buffer((4 * words.len() as u64).next_multiple_of(256), D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
        let mut to = std::ptr::null_mut();
        // SAFETY: an upload buffer of ours that holds the words.
        unsafe {
            buffer.Map(0, None, Some(&mut to)).expect("mapped");
            std::ptr::copy_nonoverlapping(words.as_ptr(), to.cast::<u32>(), words.len());
        }
        self.keep.push(buffer.clone());
        buffer
    }

    fn words(&mut self, words: &[u32]) -> u64 {
        // SAFETY: a live buffer.
        unsafe { self.upload(words).GetGPUVirtualAddress() }
    }

    /// Words in memory of the card's own, which a program may bind to write.
    fn on_card(&mut self, words: &[u32]) -> u64 {
        let (from, bytes) = (self.upload(words), 4 * words.len() as u64);
        let to = self.buffer(bytes.next_multiple_of(256), D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COMMON);
        self.keep.push(to.clone());
        // SAFETY: the test's open list and live buffers of that many bytes.
        unsafe {
            self.list.list.CopyBufferRegion(&to, 0, &from, 0, bytes);
            to.GetGPUVirtualAddress()
        }
    }

    /// A texture with `of` each pixel's words, in `state`.
    fn texture(
        &mut self,
        format: DXGI_FORMAT,
        texel: usize,
        state: D3D12_RESOURCE_STATES,
        of: impl Fn(u32, u32) -> Vec<u32>,
    ) -> ID3D12Resource {
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: u64::from(SIZE),
            Height: SIZE,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..Default::default()
        };
        let to = D3D12_RESOURCE_STATE_COPY_DEST;
        let texture = self.made(&desc, D3D12_HEAP_TYPE_DEFAULT, to);
        let mut words = vec![0; COPY_ROW / 4 * SIZE as usize];
        for (x, y) in (0..SIZE).flat_map(|y| (0..SIZE).map(move |x| (x, y))) {
            let at = y as usize * COPY_ROW / 4 + x as usize * texel / 4;
            words[at..at + texel / 4].copy_from_slice(&of(x, y));
        }
        let from = self.upload(&words);
        // SAFETY: the test's open list and live resources in the states named.
        unsafe {
            self.list.list.CopyTextureRegion(&whole(&texture), 0, 0, 0, &placed(&from, format), None);
            self.list.list.ResourceBarrier(&[crate::host::transition(&texture, to, state)]);
        }
        self.keep.push(texture.clone());
        texture
    }

    /// The structure over triangles in one geometry: its address.
    fn structure(&mut self, triangles: &[[f32; 3]]) -> u64 {
        let corners = self.words(&triangles.iter().flatten().map(|v| v.to_bits()).collect::<Vec<_>>());
        let geometry = D3D12_RAYTRACING_GEOMETRY_DESC {
            Type: D3D12_RAYTRACING_GEOMETRY_TYPE_TRIANGLES,
            Flags: D3D12_RAYTRACING_GEOMETRY_FLAG_OPAQUE,
            Anonymous: D3D12_RAYTRACING_GEOMETRY_DESC_0 {
                Triangles: D3D12_RAYTRACING_GEOMETRY_TRIANGLES_DESC {
                    VertexFormat: DXGI_FORMAT_R32G32B32_FLOAT,
                    VertexCount: triangles.len() as u32,
                    VertexBuffer: D3D12_GPU_VIRTUAL_ADDRESS_AND_STRIDE { StartAddress: corners, StrideInBytes: 12 },
                    ..Default::default()
                },
            },
        };
        let bottom = self.built(D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS {
            Type: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_BOTTOM_LEVEL,
            DescsLayout: D3D12_ELEMENTS_LAYOUT_ARRAY,
            NumDescs: 1,
            Anonymous: D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS_0 { pGeometryDescs: &geometry },
            ..Default::default()
        });
        // (A description's 16 words: the 3 x 4 transform, number and mask, hit group and flags, the address.)
        let one = 1f32.to_bits();
        let instance = [one, 0, 0, 0, 0, one, 0, 0, 0, 0, one, 0, 0xFF00_0000, 0, bottom as u32, (bottom >> 32) as u32];
        let instances = self.words(&instance);
        self.built(D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS {
            Type: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL,
            DescsLayout: D3D12_ELEMENTS_LAYOUT_ARRAY,
            NumDescs: 1,
            Anonymous: D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS_0 { InstanceDescs: instances },
            ..Default::default()
        })
    }

    fn built(&mut self, inputs: D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS) -> u64 {
        let device: ID3D12Device5 = self.device.cast().expect("a device that builds");
        let mut info = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO::default();
        // SAFETY: a plain question.
        unsafe { device.GetRaytracingAccelerationStructurePrebuildInfo(&inputs, &mut info) };
        let bytes = |n: u64| n.max(256).next_multiple_of(256);
        let to = self.buffer(
            bytes(info.ResultDataMaxSizeInBytes),
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_STATE_RAYTRACING_ACCELERATION_STRUCTURE,
        );
        let scratch = self.buffer(bytes(info.ScratchDataSizeInBytes), D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COMMON);
        let barrier = D3D12_RESOURCE_BARRIER { Type: D3D12_RESOURCE_BARRIER_TYPE_UAV, ..Default::default() };
        // SAFETY: the test's open list, live buffers as large as asked for, inputs that live as long as the call.
        let at = unsafe {
            let desc = D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC {
                DestAccelerationStructureData: to.GetGPUVirtualAddress(),
                Inputs: inputs,
                SourceAccelerationStructureData: 0,
                ScratchAccelerationStructureData: scratch.GetGPUVirtualAddress(),
            };
            let list: ID3D12GraphicsCommandList4 = self.list.list.cast().expect("a list that builds");
            list.BuildRaytracingAccelerationStructure(&desc, None);
            list.ResourceBarrier(&[barrier]);
            to.GetGPUVirtualAddress()
        };
        self.keep.extend([to, scratch]);
        at
    }

    /// The words of `texture`, which is in the common state, once what was recorded has run.
    fn read(&mut self, texture: &ID3D12Resource, format: DXGI_FORMAT, texel: usize) -> Vec<Vec<u32>> {
        let back = self.buffer((COPY_ROW * SIZE as usize) as u64, D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST);
        let (common, from) = (D3D12_RESOURCE_STATE_COMMON, D3D12_RESOURCE_STATE_COPY_SOURCE);
        // SAFETY: the test's open list and live resources in the states named.
        unsafe {
            let l = &self.list.list;
            l.ResourceBarrier(&[crate::host::transition(texture, common, from)]);
            l.CopyTextureRegion(&placed(&back, format), 0, 0, 0, &whole(texture), None);
            l.ResourceBarrier(&[crate::host::transition(texture, from, common)]);
        }
        self.run();
        let mut data = std::ptr::null_mut();
        // SAFETY: our read back buffer, whose copy has run, and words inside it.
        unsafe {
            back.Map(0, None, Some(&mut data)).expect("mapped");
            let word = |at: usize| data.cast::<u8>().add(at).cast::<u32>().read_unaligned();
            (0..PIXELS)
                .map(|p| (p / SIZE as usize * COPY_ROW) + p % SIZE as usize * texel)
                .map(|at| (0..texel / 4).map(|i| word(at + 4 * i)).collect())
                .collect()
        }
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
    }
}

fn whole(texture: &ID3D12Resource) -> D3D12_TEXTURE_COPY_LOCATION {
    D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: a borrowed pointer the location never releases.
        pResource: unsafe { std::mem::transmute_copy(texture) },
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
    }
}

fn placed(buffer: &ID3D12Resource, format: DXGI_FORMAT) -> D3D12_TEXTURE_COPY_LOCATION {
    D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: as in [`whole`].
        pResource: unsafe { std::mem::transmute_copy::<ID3D12Resource, ManuallyDrop<Option<ID3D12Resource>>>(buffer) },
        Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
            PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                Offset: 0,
                Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: format, Width: SIZE, Height: SIZE, Depth: 1, RowPitch: COPY_ROW as u32 },
            },
        },
    }
}

/// A normal as the title packs it: 12 bits each of an octahedron's two sides, a byte a channel.
fn normal([x, y, z]: [f32; 3]) -> Vec<u32> {
    assert!(z >= 0.0, "the upper half alone here");
    let sum = x.abs() + y.abs() + z;
    let [u, v] = [x / sum, y / sum].map(|c| ((c * 0.5 + 0.5) * 4095.0).round() as u32);
    let bits = u | v << 12;
    [bits & 255, bits >> 8 & 255, bits >> 16, 0].map(|b| (b as f32 / 255.0).to_bits()).to_vec()
}

const FLOAT4: DXGI_FORMAT = DXGI_FORMAT_R32G32B32A32_FLOAT;
const READ: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
/// 1 in each colour, in the title's shared exponent.
const ONE: u32 = 16 << 27 | 256 << 18 | 256 << 9 | 256;

/// The rows of the picture whose floor is a third of a metre from the wall and nearest to the camera; the leaves' first column.
/// (The one row nearer still has the wall beside it closer than its own floor: its own slope is taken for the wall's.)
fn rows() -> [u32; 2] {
    let floor: Vec<u32> = (0..SIZE).filter(|&y| seen(y).is_some_and(|s| s.1)).collect();
    [floor[1], floor[floor.len() - 1]]
}
const LEAVES: u32 = 40;

/// What a pass reads of the room.
struct Room {
    scene: Scene,
    depth: ID3D12Resource,
    normals: ID3D12Resource,
    classes: ID3D12Resource,
    depths: ID3D12Resource,
    resolve: u64,
    /// The camera, the exposure, the irradiance cache's constants, table and light.
    buffers: [u64; BUFFERS],
}

/// The room, with its wall or without, and probes that all have the same light.
fn room(b: &mut Bench, wall: bool) -> Room {
    let quad = |a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3]| [a, b, c, c, b, d];
    let mut corners = quad([-50.0, -50.0, FLOOR], [50.0, -50.0, FLOOR], [-50.0, 50.0, FLOOR], [50.0, 50.0, FLOOR]).to_vec();
    if wall {
        corners.extend(quad([-50.0, WALL, FLOOR], [50.0, WALL, FLOOR], [-50.0, WALL, TOP], [50.0, WALL, TOP]));
    }
    let structure = b.structure(&corners);
    let triangles = corners.len() as u32 / 3;
    let copy: Vec<u32> = [1, 0, triangles].into_iter().chain(corners.iter().flatten().map(|v| v.to_bits())).collect();
    let (pool, instances) = (b.on_card(&copy), b.on_card(&[0]));

    let depth = b.texture(DXGI_FORMAT_R32_FLOAT, 4, READ, |_, y| vec![seen(y).map_or(0.0, |s| 0.1 / s.0).to_bits()]);
    let normals = b.texture(FLOAT4, 16, READ, |_, y| normal(if seen(y).is_some_and(|s| s.1) { [0.0, 0.0, 1.0] } else { [0.0, -1.0, 0.0] }));
    // (All of it is "inside a room", bit 8, which must not take a pixel out: a leaf is class 3.)
    let classes = b.texture(DXGI_FORMAT_R32G32_UINT, 8, READ, |x, _| vec![0, if x < LEAVES { 8 } else { 8 | 3 }]);
    let depths = b.texture(DXGI_FORMAT_R32_FLOAT, 4, READ, |_, _| vec![1e5f32.to_bits()]);

    let f = f32::to_bits;
    let size = SIZE as f32;
    let resolve = b.words(&[0, 0, 0, 0, f(size), f(size), f(1.0 / size), f(1.0 / size)]);
    // (A distance is 0.1 / depth.) The first buffer begins 4 bytes past 16, as a title's may.
    let mut camera = vec![0u32; 32];
    for (at, v) in [(8, -0.1), (12, -1.0), (16, SPREAD), (36, 1.0), (44, SPREAD)] {
        camera[1 + at / 4] = f(v);
    }
    let camera = b.words(&camera) + 4;
    let exposure = b.words(&[0, f(1.0), f(1.0), 0]);
    // One box of 2 x 2 x 2 probes, 100 m to each side of the camera, all with the light of the first.
    let mut consts = vec![0u32; 512];
    let (far, scale) = (f(100.0), f(0.01));
    for (at, v) in
        [(1420, 2), (1424, 2), (1440, far), (1520, far), (1600, scale), (1680, scale), (1748, f(1.0)), (1752, f(1.0)), (1840, 1)]
        // The lamps about the camera: one cell in each of its boxes, the first 200 m to each side; and all lamps as they are.
        .into_iter()
        .chain([(1772, 1), (1784, f(6400.0)), (1788, f(1.0)), (1792, f(0.005))])
    {
        consts[at / 4] = v;
    }
    let consts = b.words(&consts);
    let table = b.words(&[0; 8]);
    let half = 0x3C00u32;
    let probe = b.words(&[half | half << 16, half, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    b.run();
    let scene = Scene { structure, instances, pool };
    Room { scene, depth, normals, classes, depths, resolve, buffers: [camera, exposure, consts, table, probe] }
}

impl Room {
    fn textures(&self) -> [Source<'_>; TEXTURES] {
        [
            Source::Ours(&self.depth, DXGI_FORMAT_R32_FLOAT),
            Source::Ours(&self.normals, FLOAT4),
            Source::Ours(&self.classes, DXGI_FORMAT_R32G32_UINT),
            Source::Ours(&self.depths, DXGI_FORMAT_R32_FLOAT),
        ]
    }
}

/// The light a pass is given: 1 everywhere.
fn one(b: &mut Bench, plain: bool) -> (ID3D12Resource, DXGI_FORMAT, usize) {
    let (format, texel) = if plain { (FLOAT4, 16) } else { (DXGI_FORMAT_R32_UINT, 4) };
    let of = |_, _| if plain { vec![1f32.to_bits(); 4] } else { vec![ONE] };
    (b.texture(format, texel, D3D12_RESOURCE_STATE_COMMON, of), format, texel)
}

/// The red of a pixel's words.
fn red(words: &[u32], plain: bool) -> f32 {
    let red = if plain { f32::from_bits(words[0]) } else { (words[0] & 511) as f32 * 2f32.powi((words[0] >> 27) as i32 - 24) };
    assert!(red.is_finite());
    red
}

/// The room's light after `frames` passes of `contact`, each over a light of 1, summed and halved: the mean red of each pixel;
/// and what the card counted. `wall`: there is one. `sun`: its light.
fn lit(b: &mut Bench, wall: bool, sun: f32, plain: bool, frames: u32) -> (Vec<f32>, [u32; COUNTS.len()]) {
    let room = room(b, wall);
    let mut sums = vec![0.0; PIXELS];
    let before = pass::landed();
    for frame in 0..frames {
        let (light, format, texel) = one(b, plain);
        let mut set = contact([SIZE; 2], plain);
        set.frame = frame;
        set.flags |= FLAG_CACHE | if sun > 0.0 { FLAG_SUN } else { 0 };
        (set.sh_bytes, set.cells) = (56, 8);
        (set.to_sun, set.sun) = ([0.0, -0.6, 0.8], [sun; 3]);
        let call = Call {
            set,
            resolve: room.resolve,
            buffers: room.buffers,
            textures: room.textures(),
            scene: room.scene,
            light: Source::Ours(&light, format),
            around: barriers::around(&light, barriers::WHOLE, barriers::LAYOUT_COMMON, barriers::ACCESS_UNORDERED_ACCESS),
        };
        call.record(&b.list).expect("recorded");
        for (sum, words) in sums.iter_mut().zip(b.read(&light, format, texel)) {
            *sum += red(&words, plain) / frames as f32;
        }
    }
    let after = pass::landed();
    (sums, std::array::from_fn(|i| after[i].wrapping_sub(before[i])))
}

/// The pass over a light of 1: what lies free and the sky keep it to the bit, leaves too; the floor darkens at the wall's
/// foot and hardly 2.5 m from it; the sun on the wall lights the floor at its foot; both forms of the light agree; and the
/// counts add up.
#[test]
fn a_wall_s_foot_is_darker_and_the_sun_on_it_lights_it() {
    let mut b = Bench::new();
    let row = |light: &[f32], y: u32| (0..LEAVES).map(|x| light[(y * SIZE + x) as usize]).sum::<f32>() / LEAVES as f32;
    let [foot, near] = rows();

    let (free, _) = lit(&mut b, false, 0.0, false, 2);
    for y in (0..SIZE).filter(|&y| seen(y).is_some_and(|s| s.1)) {
        assert!((0..SIZE).all(|x| free[(y * SIZE + x) as usize] == 1.0), "row {y}: a floor with nothing on it");
    }

    let (dark, n) = lit(&mut b, true, 0.0, false, 16);
    let at = |x: u32, y: u32| dark[(y * SIZE + x) as usize];
    for (x, y) in (0..SIZE).flat_map(|y| (0..SIZE).map(move |x| (x, y))) {
        // (A pixel beside the leaves shares its estimate with none of them.)
        if x >= LEAVES || seen(y).is_none() {
            assert_eq!(at(x, y), 1.0, "{x}, {y}: a leaf, or the sky");
        }
        assert!((0.67..=1.01).contains(&at(x, y)), "{x}, {y}: {}", at(x, y));
    }
    assert!(row(&dark, foot) < 0.85, "the wall's foot: {}", row(&dark, foot));
    assert!(row(&dark, near) > 0.9, "2.5 m from it: {}", row(&dark, near));

    let count = |name: &str| n[COUNTS.iter().position(|c| *c == name).unwrap()];
    assert!(count("pixels") > 0 && count("leaves") > 0, "{n:?}");
    assert_eq!(count("rays"), 2 * count("pixels"), "{n:?}");
    assert!(count("hits") > 0 && count("hits") <= count("rays"), "{n:?}");
    assert_eq!([count("lit"), count("outside"), count("unlit")], [count("hits"), 0, 0], "{n:?}");
    assert_eq!([count("no_normal"), count("sun")], [0, 0], "{n:?}");
    assert!(count("after") < count("before"), "{n:?}");

    let (sunny, n) = lit(&mut b, true, 20.0, false, 16);
    assert!(row(&sunny, foot) > row(&dark, foot) + 0.1, "with the sun on the wall: {} for {}", row(&sunny, foot), row(&dark, foot));
    assert!(n[COUNTS.iter().position(|c| *c == "sun").unwrap()] > 0, "{n:?}");

    let (plain, _) = lit(&mut b, true, 0.0, true, 16);
    assert!((row(&plain, foot) - row(&dark, foot)).abs() < 0.02, "{} for {}", row(&plain, foot), row(&dark, foot));
}

/// The room's light in each of `frames` passes of `full` with its `parts`, each over a light of 1; and what the card counted.
/// `lamp`: how strong a lamp hangs 2 m before the wall, one of the grid's or of those about the camera, as `parts` says.
fn fully(b: &mut Bench, wall: bool, parts: u32, sun: f32, lamp: f32, frames: u32) -> (Vec<Vec<f32>>, [u32; full::COUNTS.len()]) {
    let room = room(b, wall);
    let f = f32::to_bits;
    // The last frame's view: the camera has not moved (clip.x, _, _, w of x, y, z and of the camera's own way).
    let mut view_before = vec![0u32; 128];
    for (at, v) in [(416, 1.0 / SPREAD), (444, 1.0), (452, 1.0 / SPREAD)] {
        view_before[at / 4] = f(v);
    }
    let view_before = (b.words(&view_before), 512);
    let view_now = (b.words(&[0; 64]), 256);
    let mut one_lamp = [0u32; 23];
    for (at, v) in [(4, WALL - 2.0), (8, 0.5), (12, 20.0), (44, -2.0), (52, 1.0), (56, lamp)] {
        one_lamp[at / 4] = f(v);
    }
    one_lamp[20] = 0x00FF_FFFF;
    let lamps = (b.words(&one_lamp), 92);
    const CELLS: usize = 30 * 30 * 15;
    let cells = (b.words(&[0, 0, 0, 0, 1].repeat(CELLS)), 20 * CELLS as u64);
    // The same lamp as one of those about the camera: half a metre wide, 0.25 of its strength over the distance's square.
    let (half, near) = (0x3C00u32, WALL - 2.0);
    let mut near_lamp = [0u32; 128];
    for (at, v) in [(4, near), (8, 0.5), (56, 1.0), (88, 4.0 * lamp)] {
        near_lamp[at / 4] = f(v);
    }
    // (Its reach: one over 20 m squared, a half; no shadow of its own, a half's 1 that fades it; its axis up; its radius.)
    for (at, word) in [(12, 0x191F), (16, half << 17 | 511 << 9), (24, half), (44, 0x3800)] {
        near_lamp[at / 4] = word;
    }
    let near_lamps = (b.words(&near_lamp), 512);
    let near_cells = (b.words(&[1 << 8, 0, 0, 0, 0, 0, 0, 0]), 32);
    let colours = (b.words(&[f(1.0); 4]), 16);
    // (Of the frame's constants the bit by which the grid is asked.)
    let mut frame_words = vec![0u32; 512];
    frame_words[1804 / 4] = 16;
    let record_set = (b.words(&frame_words), 2048);
    let motion = b.texture(DXGI_FORMAT_R32G32_FLOAT, 8, READ, |_, _| vec![0; 2]);
    b.run();

    full::forget();
    let before = full::landed();
    let mut all = Vec::new();
    for frame in 0..frames {
        let (light, format, texel) = one(b, false);
        let mut set = full::Frame::new([SIZE; 2], false);
        set.flags |= parts | full::F_WORLD | if sun > 0.0 { full::F_SUN } else { 0 };
        (set.sh_bytes, set.cells) = (56, 8);
        (set.to_sun, set.sun) = ([0.0, -0.6, 0.8], [sun; 3]);
        let [camera, exposure, consts, table, probe] = room.buffers.map(|at| (at, 256));
        let [depth, normals, classes, depths] = room.textures();
        let none = (0, 0);
        let call = full::Call {
            set,
            now: 100 + u64::from(frame),
            resolve: room.resolve,
            buffers: [
                camera, exposure, consts, table, probe, view_before, none, none, lamps, cells, none, none, none, none, view_now,
                record_set,
            ],
            rays: [near_cells, near_lamps, colours, none],
            textures: [depth, normals, classes, depths, Source::Ours(&motion, DXGI_FORMAT_R32G32_FLOAT)],
            before: true,
            near: room.scene,
            far: None,
            title: None,
            light: Source::Ours(&light, format),
            around: barriers::around(&light, barriers::WHOLE, barriers::LAYOUT_COMMON, barriers::ACCESS_UNORDERED_ACCESS),
        };
        assert_eq!(call.record(&b.list).expect("recorded").history, frame > 0);
        all.push(b.read(&light, format, texel).iter().map(|words| red(words, false)).collect());
    }
    let after = full::landed();
    (all, std::array::from_fn(|i| after[i].wrapping_sub(before[i])))
}

/// `full` in the room. What sees only the sky has the probes' light, whatever the title had there; the wall's foot is darker,
/// and lighter with the sun or a lamp on the wall. The strikes kept over the frames and shared between neighbours leave the
/// light what it is and take from its flicker. Leaves and the sky are left, and the counts add up.
#[test]
fn full_lights_the_room_and_what_it_keeps_calms_it() {
    let mut b = Bench::new();
    let codes = full::PROGRAMS.map(compiled);
    full::made_now(&codes.each_ref().map(|c| c.as_slice()));
    let [foot, near] = rows();
    const FRAMES: u32 = 48;
    // (The first frames find the memory empty.)
    const FROM: usize = 16;
    // (Two pixels off the leaves, whose blocks have no light.)
    let columns = 0..LEAVES - 2;
    let mean = |all: &[Vec<f32>], y: u32| {
        let of = |light: &Vec<f32>| columns.clone().map(|x| light[(y * SIZE + x) as usize]).sum::<f32>() / columns.len() as f32;
        all[FROM..].iter().map(of).sum::<f32>() / (all.len() - FROM) as f32
    };
    let flicker = |all: &[Vec<f32>], y: u32| {
        let of = |two: &[Vec<f32>]| {
            columns.clone().map(|x| (two[1][(y * SIZE + x) as usize] - two[0][(y * SIZE + x) as usize]).abs()).sum::<f32>()
        };
        all[FROM..].windows(2).map(of).sum::<f32>() / (columns.len() * (all.len() - FROM - 1)) as f32
    };
    let count = |n: &[u32; full::COUNTS.len()], name: &str| n[full::COUNTS.iter().position(|c| *c == name).unwrap()];
    let kept = full::F_TIME | full::F_SPACE;

    // A probe's light of 1 is 0.886 on a surface, and from all about it that over pi.
    let sky = 0.886_227 / std::f32::consts::PI;
    let (free, n) = fully(&mut b, false, kept, 0.0, 0.0, 18);
    for y in foot + 2..=near {
        let light = mean(&free, y);
        assert!((light / sky - 1.0).abs() < 0.03, "row {y}: {light} for {sky}");
    }
    assert_eq!(count(&n, "far"), 0, "{n:?}");

    let (alone, _) = fully(&mut b, true, 0, 0.0, 0.0, FRAMES);
    let (calm, n) = fully(&mut b, true, kept, 0.0, 0.0, FRAMES);
    for all in [&alone, &calm] {
        assert!((0.4 * sky..0.9 * sky).contains(&mean(all, foot)), "the wall's foot: {} of {sky}", mean(all, foot));
        assert!(mean(all, near) > 1.05 * mean(all, foot), "2.5 m from it: {} for {}", mean(all, near), mean(all, foot));
    }
    for y in [foot, near] {
        let (a, c) = (mean(&alone, y), mean(&calm, y));
        assert!((c / a - 1.0).abs() < 0.1, "row {y}: {c} with what is kept, {a} without");
    }
    let (a, c) = (flicker(&alone, foot), flicker(&calm, foot));
    assert!(c < 0.8 * a, "the flicker at the wall's foot: {c} with what is kept, {a} without");
    for light in &calm {
        for (x, y) in (0..SIZE).flat_map(|y| (0..SIZE).map(move |x| (x, y))) {
            if x >= LEAVES || seen(y).is_none() {
                assert_eq!(light[(y * SIZE + x) as usize], 1.0, "{x}, {y}: a leaf, or the sky");
            }
        }
    }
    let (blocks, rays, strikes) = (count(&n, "blocks"), count(&n, "rays"), count(&n, "near"));
    assert!(blocks > 0 && rays > 0 && rays <= 2 * blocks && strikes > 0, "{n:?}");
    assert_eq!(strikes + count(&n, "sky"), rays, "{n:?}");
    assert_eq!(count(&n, "cached") + count(&n, "outside") + count(&n, "unlit"), strikes, "{n:?}");
    assert_eq!(count(&n, "no_record"), strikes, "no materials here: {n:?}");
    assert_eq!([count(&n, "dark"), count(&n, "gone"), count(&n, "past"), count(&n, "class")], [0; 4], "{n:?}");
    assert!(count(&n, "kept") + count(&n, "new") <= blocks && count(&n, "kept") > blocks / 2, "{n:?}");
    assert!(count(&n, "neighbours") > 0 && count(&n, "pixels") > 0, "{n:?}");
    assert_eq!([count(&n, "sun"), count(&n, "lamps"), count(&n, "far")], [0; 3], "{n:?}");

    // (A cell's mean counts from 16 strikes on: in 48 frames of this small room a cell has some three.)
    let (sunny, n) = fully(&mut b, true, kept | full::F_CACHE, 20.0, 0.0, 12 * FRAMES);
    assert!(mean(&sunny, foot) > 1.5 * mean(&calm, foot), "with the sun on the wall: {}", mean(&sunny, foot));
    assert!(count(&n, "sun") > 0 && count(&n, "means") > 0, "{n:?}");
    // A lamp of either kind, the same light: with no cache at once, else by its cells' means alone.
    let mut both = [0.0; 2];
    for (is, kind) in both.iter_mut().zip([full::F_LAMPS, full::F_NEAR_LAMPS]) {
        let (lamp, n) = fully(&mut b, true, kept | kind, 0.0, 40.0, FRAMES);
        *is = mean(&lamp, foot);
        assert!(*is > 1.5 * mean(&calm, foot), "with a lamp before the wall: {is} for {}", mean(&calm, foot));
        assert!(count(&n, "lamp") > 0 && count(&n, "lamp") <= count(&n, "lamps"), "{n:?}");
        assert!(count(&n, "lamps") <= count(&n, "asked") && count(&n, "withheld") == 0, "{n:?}");
        let cells = [count(&n, "lamped") > 0, count(&n, "near_cell") > 0];
        assert_eq!(cells, [kind == full::F_LAMPS, kind == full::F_NEAR_LAMPS], "{n:?}");
    }
    assert!((both[1] / both[0] - 1.0).abs() < 0.15, "one lamp, two lists: {both:?}");
    let (lamp, n) = fully(&mut b, true, kept | full::F_CACHE | full::F_NEAR_LAMPS, 0.0, 40.0, 12 * FRAMES);
    assert!(mean(&lamp, foot) > 1.3 * mean(&calm, foot), "by the means: {} for {}", mean(&lamp, foot), mean(&calm, foot));
    assert!(count(&n, "withheld") > 0 && count(&n, "means") > 0, "{n:?}");
}
