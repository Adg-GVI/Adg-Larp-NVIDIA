//! C3HUNT: the title's persistent tables let go of what they show of a pool given back
//! (docs/topics/hle.md "What a frame reset costs").
//!
//! The title makes 62 view tables at its start, two of each (0x141A0DDB0), and a pass writes its table
//! anew in every frame it runs in, just before it binds it (0x144FD29E0). A pass that does not run any
//! more (another upscaler's, one of a scene that is over) leaves its tables as they were last written,
//! with views of targets the title has released since: on the console bytes that nobody reads. Here a
//! title slot holds the host resource it shows for as long as it shows it, and only a making of its
//! record ends that, which such a slot never gets. One slot left so keeps its copy, the copy its heap,
//! and the heap is the whole pool's: 1,317 MB for 36 copies (c3hunt20).
//!
//! So after the title gave memory back ([`given_back`]) the tables' slots are looked at ([`second`]):
//! those that hold a resource while their record names no view any more (its object was released), or
//! names memory whose copy lies in a heap of a pool given back, or whose cast target was replaced
//! at the same address (c3hunt54: 43 slots still held the first 10 targets' 140 MiB).
//! No list of the layer's names a title slot
//! of these tables (a draw that binds one names staged views by its records, `State::list_entry`), and no
//! shader picks one by an index (`crate::tablefill::persistent_slots`). Still nothing is let go of before
//! every list that was open at the look has run: [`Wait`], the wait of the slots the title frees. Then each
//! slot whose record and resource are as they were at the look reads null, and its resource goes; one
//! the title wrote again meanwhile is left alone. A later write makes the slot as any other.
//!
//! The title releases its objects and reserves its next pool around the give-back, so the look is taken
//! again for [`LOOKS`] seconds after it. It costs nothing in any other second, and nothing at a draw.

use std::sync::Mutex;

use crate::slotfree::Wait;

/// Looks at the tables after a give-back, one a second at most.
const LOOKS: u32 = 10;

struct Looks {
    /// Looks still to take.
    left: u32,
    /// The slots of the last look that wait, with what each held.
    found: Vec<(u64, crate::descriptor::host::Stale)>,
    wait: Wait,
}

/// What a round let go of.
#[derive(Debug, PartialEq, Eq)]
struct Round {
    /// Ended objects, old pool heaps, displaced cast mirrors, and slots changed while waiting.
    slots: [u64; 4],
    /// Frames and submissions from the look to the letting go.
    frames: u64,
}

impl Looks {
    const fn new() -> Looks {
        Looks { left: 0, found: Vec::new(), wait: Wait::from(0) }
    }

    fn given_back(&mut self) {
        self.left = LOOKS;
    }

    /// Once a second, at frame `frame` with the last submissions `started` and `finished`: lets go of
    /// what the last look found if its wait is over, and looks again at the slots `tables` gives.
    fn second(&mut self, frame: u64, started: u64, finished: u64, tables: impl FnOnce() -> Option<(u64, u64)>) -> Option<Round> {
        let mut round = None;
        if !self.found.is_empty() {
            if !self.wait.over(frame, started, finished) {
                return None;
            }
            let slots = crate::descriptor::let_go_stale(&std::mem::take(&mut self.found));
            round = Some(Round { slots, frames: frame.saturating_sub(self.wait.frame) });
        }
        if self.left > 0 {
            self.left -= 1;
            self.found = tables().map_or_else(Vec::new, |(from, to)| crate::descriptor::stale_slots(from, to));
            self.wait = Wait::from(frame);
        }
        round
    }
}

static LOOKING: Mutex<Looks> = Mutex::new(Looks::new());

/// The title gave a reservation of physical pages back (`crate::regions::given_back`).
pub(crate) fn given_back() {
    LOOKING.lock().unwrap_or_else(|e| e.into_inner()).given_back();
}

/// Once a second, before a submission starts, on the thread that submits.
pub(crate) fn second() {
    crate::descriptor::depthslots::second();
    let mut looks = LOOKING.lock().unwrap_or_else(|e| e.into_inner());
    if looks.left == 0 && looks.found.is_empty() {
        return;
    }
    if !crate::trial::on(crate::trial::Name::StaleSlots, true) {
        *looks = Looks::new();
        return;
    }
    let began = std::time::Instant::now();
    let (started, finished) = (crate::host::started(), crate::host::finished());
    let Some(round) = looks.second(crate::frame::current(), started, finished, crate::tablefill::persistent_handles) else {
        return;
    };
    let [ended, memory, casts, again] = round.slots;
    tracing::info!(
        "title memory given back (C3HUNT): {} slots of the title's persistent tables let go of what they showed, {} frames after \
         they were found: {ended} ended, {memory} of old pools, {casts} displaced cast mirrors; {again} changed \
         meanwhile and left alone; heaps of pools given back still there {} MB; slots_let_go={} slots_let_go_ended={ended} \
         slots_let_go_memory={memory} slots_let_go_cast={casts} slots_let_go_again={again} slots_let_go_us={}",
        ended + memory + casts,
        round.frames,
        crate::poolheap::left_over() >> 20,
        ended + memory + casts,
        began.elapsed().as_micros(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::This;
    use windows::Win32::Graphics::Direct3D12::*;

    const LEN: u64 = 8 << 20;
    /// Views of the first slots, by what the test does with them.
    const ENDED: u32 = 0;
    const WRITTEN: u32 = 1;
    const MEMORY: u32 = 2;
    const LIVE: u32 = 3;
    const SLOTS: u32 = 4;

    #[test]
    fn displaced_cast_only_after_wait_with_same_target_and_record() {
        use crate::descriptor as d;
        use std::ptr::null;
        let iid = &crate::resource::PAGEABLE_IIDS[0];
        let memory = crate::resource::Memory::zeroed(1 << 20, 1 << 16).unwrap();
        let at = memory.address();
        let target = |width| {
            #[repr(align(8))]
            struct Desc([u32; 14]);
            let desc = Desc([3, 0, 0, 0, width, 0, 128, 0x1_0001, 42, 1, 0, 0, 4, 0]);
            let mut r: This = null();
            crate::resource::create_at_address(std::ptr::dangling(), at, desc.0.as_ptr().cast(), 0, null(), iid, &mut r);
            assert!(!r.is_null());
            assert!(crate::resource::host_copy(r).unwrap().casts().contains(&67));
            r
        };
        let release = |object: This| {
            // SAFETY: the live title object's third method is Release.
            let left = unsafe {
                let method = (*object).table().add(2).read();
                std::mem::transmute::<*const (), extern "system" fn(This) -> u32>(method)(object)
            };
            assert_eq!(left, 0);
        };
        let desc = [0u32, 4096, 1, 0, 0, 0, 0, 0];
        let mut object: This = null();
        d::create_heap(null(), desc.as_ptr().cast(), iid, &mut object);
        assert!(!object.is_null());
        let heap = d::heap(object);
        let host = heap.host().unwrap();
        let handle = |slot| heap.handle(slot).unwrap();
        let table = || Some((handle(1), handle(3)));
        let kept = || [0, 1, 2].map(|slot| host.keeps(slot));
        let place = |slot| {
            let resource = [3, 0, 0, 0, 128, 0, 128, 0x1_0001, 67, 1, 0, 0, 0, 0];
            let mut view = [0u32; 16];
            view[..10].copy_from_slice(&[67, 4, 5768, 0, 0, 1, 0, 0, 0, 0]);
            (view[10], view[11]) = (at as u32, (at >> 32) as u32);
            d::create_placed_srv(null(), &resource, &view, handle(slot));
        };
        let old = target(128);
        (0..3).for_each(place);
        let record = d::record_now(handle(1));
        assert_eq!(kept(), [true; 3]);
        let look = || d::stale_slots(handle(1), handle(3));
        assert!(look().is_empty(), "still current");
        release(old);
        assert!(look().is_empty(), "no replacement");
        let other = target(64);
        assert!(look().is_empty(), "wrong shape");
        release(other);
        let first = target(128);
        let candidates = look();
        assert_eq!(candidates.len(), 2);
        release(first);
        let next = target(128);
        assert_eq!(d::let_go_stale(&candidates), [0, 0, 0, 2], "replacement changed");
        let mut looks = Looks::new();
        looks.given_back();
        assert_eq!(looks.second(10, 4, 4, table), None);
        assert_eq!(looks.second(12, 5, 5, table), None);
        assert_eq!(looks.second(13, 6, 5, table), None);
        d::create_srv(null(), next, &[42, 4, 5768, 0, 0, 1, 0, 0, 0, 0], handle(2));
        assert_eq!(kept(), [true; 3]);
        assert_eq!(looks.second(14, 7, 6, table), Some(Round { slots: [0, 0, 1, 1], frames: 4 }));
        assert_eq!(kept(), [true, false, true], "outside and rewritten slots untouched");
        assert_eq!(record, d::record_now(handle(1)), "title record unchanged");
        place(1);
        assert_eq!(kept(), [true; 3]);
        assert!(look().is_empty(), "same placed record now mirrors the new target");
        release(next);
        release(object);
    }

    /// The bytes each of the first [`SLOTS`] views of `heap` shows a program (a null view: 0).
    fn sizes(heap: &ID3D12DescriptorHeap) -> [u32; SLOTS as usize] {
        use crate::ported::testcard::{Card, compute_program, word};
        let mut card = Card::new();
        let range = D3D12_DESCRIPTOR_RANGE1 {
            RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
            NumDescriptors: SLOTS,
            Flags: D3D12_DESCRIPTOR_RANGE_FLAG_DESCRIPTORS_VOLATILE | D3D12_DESCRIPTOR_RANGE_FLAG_DATA_VOLATILE,
            ..Default::default()
        };
        let params = [
            D3D12_ROOT_PARAMETER1 {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous: D3D12_ROOT_PARAMETER1_0 {
                    DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE1 { NumDescriptorRanges: 1, pDescriptorRanges: &range },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
            D3D12_ROOT_PARAMETER1 {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_UAV,
                Anonymous: D3D12_ROOT_PARAMETER1_0 { Descriptor: D3D12_ROOT_DESCRIPTOR1 { ShaderRegister: 1, ..Default::default() } },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
        ];
        let (root, _) = crate::pipeline::host::root_signature(&card.device, &params, &[], true).expect("a root signature");
        let code = compute_program(
            "ByteAddressBuffer t[4] : register(t0); RWByteAddressBuffer o : register(u1);
             [numthreads(1, 1, 1)] void main() {
                 uint n;
                 t[0].GetDimensions(n); o.Store(0, n);
                 t[1].GetDimensions(n); o.Store(4, n);
                 t[2].GetDimensions(n); o.Store(8, n);
                 t[3].GetDimensions(n); o.Store(12, n);
             }",
        );
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            // SAFETY: borrowed for the call; the signature outlives it.
            pRootSignature: unsafe { std::mem::transmute_copy(&root) },
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
            ..Default::default()
        };
        let (_buffer, data, address) = card.shared(256);
        // SAFETY: a list of ours, run to its end before anything it names goes.
        unsafe {
            let program: ID3D12PipelineState = card.device.CreateComputePipelineState(&desc).expect("a pipeline");
            card.list.SetDescriptorHeaps(&[Some(heap.clone())]);
            card.list.SetComputeRootSignature(&root);
            card.list.SetComputeRootDescriptorTable(0, heap.GetGPUDescriptorHandleForHeapStart());
            card.list.SetComputeRootUnorderedAccessView(1, address);
            card.list.SetPipelineState(&program);
            card.list.Dispatch(1, 1, 1);
        }
        card.run();
        std::array::from_fn(|k| word(data, k))
    }

    /// Each page of a pool shows a physical page of its own.
    fn pages(from: usize, to: usize, out: &mut Vec<(usize, [usize; 2])>) -> bool {
        out.extend((from..to).step_by(1 << 16).map(|at| (at, [1, at])));
        true
    }

    /// On the card, a frame reset as the title does it. Views of three buffers of its pool lie in a table; it
    /// releases the buffers, gives the pool back and places the next. The first pool's heap stays with
    /// the slots, whatever submission ends, until three frames have begun and all submissions of then have
    /// finished; then the slots read null, but for one the title wrote again meanwhile, and the heap goes. A
    /// slot let go of and written again shows its new buffer.
    #[test]
    fn a_table_never_written_again_lets_go_of_a_pool_given_back() {
        use windows_sys::Win32::System::Memory::{MEM_RESERVE, PAGE_NOACCESS, VirtualAlloc};
        crate::regions::mapped_pages_from(pages);
        // Addresses below 1 TB, as all of the title's: a view of memory is then whole in its record.
        let pools = (1..64usize)
            .find_map(|k| {
                // SAFETY: a reservation of our own, kept for the process.
                let at = unsafe { VirtualAlloc(((k << 33) + (5 << 30)) as *const _, 2 * LEN as usize, MEM_RESERVE, PAGE_NOACCESS) };
                (!at.is_null()).then_some(at as u64)
            })
            .expect("room below 1 TB");
        let place = |pool: u64| crate::regions::reserved(pool as usize, LEN as usize, 0x2040_2000, 0x23, 0x2404, false);
        // The title's buffer of `size` bytes at `at`.
        let buffer = |at: u64, size: u32| -> This {
            let desc: [u32; 14] = [1, 0, 0, 0, size, 0, 1, 0x1_0001, 0, 1, 0, 1, 4, 0];
            let mut made: This = std::ptr::null();
            let device: This = std::ptr::dangling();
            let iid = &crate::resource::PAGEABLE_IIDS[0];
            crate::resource::create_at_address(device, at, desc.as_ptr().cast(), 0, std::ptr::null(), iid, &mut made);
            assert!(!made.is_null(), "no title buffer");
            made
        };
        let release = |object: This| {
            // SAFETY: a live object of ours, whose third method is its release.
            let left = unsafe {
                let method = (*object).table().add(2).read();
                std::mem::transmute::<*const (), extern "system" fn(This) -> u32>(method)(object)
            };
            assert_eq!(left, 0);
        };
        let desc = [0u32, 4096, 1, 0, 0, 0, 0, 0];
        let mut object: This = std::ptr::null();
        crate::descriptor::create_heap(std::ptr::null(), desc.as_ptr().cast(), &crate::resource::PAGEABLE_IIDS[0], &mut object);
        let heap = crate::descriptor::heap(object);
        let host = heap.host().expect("a host view heap on the card");
        let handle = |slot: u32| heap.handle(slot).expect("a slot");
        // A raw view of a buffer, as the title makes it of an object and of memory; then the making for a draw.
        let raw_view = |size: u32| [39u32, 1, 5768, 0, 0, 0, size / 4, 0, 1, 0];
        let view = |slot: u32, object: This, size: u32| {
            crate::descriptor::create_srv(std::ptr::null(), object, &raw_view(size), handle(slot));
            host.mirror(slot, handle(slot), true);
        };
        let view_memory = |slot: u32, at: u64, size: u32| {
            let resource = [1u32, 0, 0, 0, size, 0, 1, 0x1_0001, 0, 1, 0, 1, 0, 0];
            let mut desc = [0u32; 16];
            desc[..10].copy_from_slice(&raw_view(size));
            (desc[10], desc[11]) = (at as u32, (at >> 32) as u32);
            crate::descriptor::create_placed_srv(std::ptr::null(), &resource, &desc, handle(slot));
            host.mirror(slot, handle(slot), true);
        };
        let kept = || [ENDED, WRITTEN, MEMORY, LIVE].map(|slot| host.keeps(slot));

        place(pools);
        let old = [(0u64, 0x1_0000u32), (0x10_0000, 0x2_0000), (0x20_0000, 0x3_0000)].map(|(at, size)| buffer(pools + at, size));
        view(ENDED, old[0], 0x1_0000);
        view(WRITTEN, old[1], 0x2_0000);
        view_memory(MEMORY, pools + 0x20_0000, 0x3_0000);
        assert_eq!(kept(), [true, true, true, false]);
        assert_eq!(sizes(&host.heap), [0x1_0000, 0x2_0000, 0x3_0000, 0], "the card reads the three buffers");
        assert_eq!(crate::poolheap::left_over(), 0, "the live pool's heap is not left over");
        let mut looks = Looks::new();
        let tables = || Some((handle(0), handle(63)));

        // The reset.
        old.into_iter().for_each(release);
        looks.given_back();
        place(pools + LEN);
        let new = buffer(pools + LEN, 0x4_0000);
        view(LIVE, new, 0x4_0000);
        let left = crate::poolheap::left_over();
        assert!(left > 0, "the slots hold the first pool's heap");
        assert_eq!(kept(), [true; 4]);

        // Found at frame 10. Not yet: at frame 12; at frame 13, whose submission 7 is still to finish.
        for (frame, started, finished) in [(10, 5, 5), (12, 6, 6), (13, 7, 6), (14, 9, 6)] {
            assert_eq!(looks.second(frame, started, finished, tables), None, "frame {frame}");
            assert_eq!((kept(), crate::poolheap::left_over()), ([true; 4], left), "frame {frame}");
        }
        assert_eq!(looks.found.len(), 3, "the live view is not among them");
        // One is written again before the end.
        view(WRITTEN, new, 0x4_0000);
        assert_eq!(looks.second(15, 9, 7, tables), Some(Round { slots: [1, 1, 0, 1], frames: 5 }));
        assert_eq!(kept(), [false, true, false, true]);
        assert_eq!(sizes(&host.heap), [0, 0x4_0000, 0, 0x4_0000], "null, and the new buffer");
        // (Another test's submission may still run: what was let go of goes when it has finished.)
        let began = std::time::Instant::now();
        while crate::poolheap::left_over() > 0 && began.elapsed().as_secs() < 20 {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(crate::poolheap::left_over(), 0, "the first pool's heap went");

        // A bind of a slot let go of leaves it null; a write makes it.
        assert_eq!(host.mirror(ENDED, handle(ENDED), true), None);
        assert!(!host.keeps(ENDED));
        view(ENDED, new, 0x4_0000);
        view_memory(MEMORY, pools + LEN, 0x4_0000);
        assert_eq!(sizes(&host.heap), [0x4_0000; 4], "written again");
        // Nothing more is found, and the looks end.
        for frame in 16..16 + u64::from(LOOKS) {
            assert_eq!(looks.second(frame, 9, 9, tables), None);
            assert!(looks.found.is_empty());
        }
        assert_eq!(looks.left, 0);
        assert_eq!(looks.second(99, 9, 9, || panic!("no look without a give-back")), None);
        release(new);
    }
}
