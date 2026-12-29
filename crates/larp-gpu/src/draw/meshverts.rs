// C4MESH. SPDX-License-Identifier: GPL-3.0-or-later
//! The title's mesh dispatches with a pipeline whose mesh program is a vertex program
//! (`larp_shader::emit::mesh_corners`; docs/topics/core3-card.md "Mesh programs as vertex programs").
//!
//! A group is a draw of three vertices for each of its threads with a triangle; its number is a vertex input with one value an
//! instance ([`SLOT`]: 0, 1, 2 ...). `DispatchMesh(x)` is `x` instances. An indirect dispatch's number of groups is the first
//! dword of the title's record, written on the card: the record is given as the *count* of a table of draws, draw `g` of which
//! is group `g` ([`Vertices::table`]). Nothing is copied or converted, and nothing waits (measured: the same time as a direct draw).

use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R32_UINT;

use super::{HostList, State, host_signature};
use crate::bindcount::{N, add};

/// The slot of the groups' numbers: the last, which no layout of the title's has needed.
const SLOT: u32 = 31;
/// The most groups a dispatch has (`DispatchMesh` takes fewer), and the draws of a table.
const GROUPS: u32 = 65536;
/// The bytes of a table's draw, as many as the title's records have.
const RECORD: u32 = size_of::<[u32; 4]>() as u32;

/// How a pipeline draws a group of its mesh program.
#[derive(Clone, Copy)]
pub(crate) struct Vertices {
    /// The vertices of a group.
    corners: u32,
    /// A draw of that many for each group, with its number as first instance.
    table: &'static ID3D12Resource,
}

/// The input of the groups' numbers, as the translation names it (`larp_shader::emit::GROUP_SEMANTIC`).
pub(crate) fn input() -> D3D12_INPUT_ELEMENT_DESC {
    D3D12_INPUT_ELEMENT_DESC {
        SemanticName: windows::core::s!("GROUP"),
        Format: DXGI_FORMAT_R32_UINT,
        InputSlot: SLOT,
        InputSlotClass: D3D12_INPUT_CLASSIFICATION_PER_INSTANCE_DATA,
        InstanceDataStepRate: 1,
        ..Default::default()
    }
}

/// A buffer with these dwords for the run: of the card's memory where the processor maps it (`mapped`), else of the PC's (a
/// PC without resizable BAR), which a draw reads as well.
fn buffer(words: impl ExactSizeIterator<Item = u32>, mapped: bool) -> Option<&'static ID3D12Resource> {
    let (host, pool) = (crate::host::host()?, crate::hostmem::Pool::Bind);
    let size = (words.len() as u64 * 4).next_multiple_of(1 << 16);
    let (buffer, heap, to) = match mapped.then(|| host.uav_buffer_in_mapped_heap(pool, size, 0)).flatten() {
        Some((buffer, heap, to)) => (buffer, Some(heap), to),
        None => host.upload_buffer(pool, size).map(|(buffer, to)| (buffer, None, to))?,
    };
    for (n, word) in words.enumerate() {
        // SAFETY: inside the mapping, which nothing else has yet.
        unsafe { to.cast::<u32>().add(n).write_volatile(word) };
    }
    std::mem::forget(heap);
    Some(Box::leak(Box::new(buffer)))
}

/// The groups' numbers; none until [`Vertices::of`] made them.
static NUMBERS: OnceLock<&'static ID3D12Resource> = OnceLock::new();

fn numbers() -> Option<D3D12_VERTEX_BUFFER_VIEW> {
    let numbers = NUMBERS.get()?;
    // SAFETY: a live buffer.
    let at = unsafe { numbers.GetGPUVirtualAddress() };
    Some(D3D12_VERTEX_BUFFER_VIEW { BufferLocation: at, SizeInBytes: GROUPS * 4, StrideInBytes: 4 })
}

impl Vertices {
    /// For groups of `corners` vertices; none if the host has no memory for it.
    pub(crate) fn of(corners: u32) -> Option<Vertices> {
        static MADE: Mutex<Vec<Vertices>> = Mutex::new(Vec::new());
        let mut made = MADE.lock().unwrap_or_else(|e| e.into_inner());
        // (Under the lock, so once; what could not be made is tried again for the next pipeline.)
        if NUMBERS.get().is_none() {
            let _ = NUMBERS.set(buffer((0..GROUPS as usize).map(|g| g as u32), true)?);
        }
        if let Some(v) = made.iter().find(|v| v.corners == corners) {
            return Some(*v);
        }
        let words = (0..GROUPS as usize * 4).map(|n| [corners, 1, 0, n as u32 / 4][n % 4]);
        let v = Vertices { corners, table: buffer(words, true)? };
        made.push(v);
        Some(v)
    }

    /// One group on a list that nothing else has set (`pipeline::meshbench`).
    #[cfg(test)]
    pub(crate) fn one_group(self, list: &ID3D12GraphicsCommandList) {
        // SAFETY: an open list; the view is of a buffer kept for the run.
        unsafe {
            list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            list.IASetVertexBuffers(SLOT, Some(&[numbers().unwrap_or_default()]));
            list.DrawInstanced(self.corners, 1, 0, 0);
        }
    }
}

/// A PC without heaps in the card's memory that the processor maps has the tables in its own, with the same dwords.
#[cfg(test)]
#[test]
fn c4mesh_the_tables_are_there_without_mapped_card_memory() {
    for mapped in [true, false] {
        let words = [384u32, 1, 0, 77];
        let made = buffer(words.into_iter(), mapped).expect("a buffer");
        let mut heap = D3D12_HEAP_PROPERTIES::default();
        let mut at = std::ptr::null_mut();
        // SAFETY: a live buffer that stays mapped.
        let read = unsafe {
            made.GetHeapProperties(Some(&mut heap), None).expect("its heap");
            made.Map(0, None, Some(&mut at)).expect("mapped");
            at.cast::<[u32; 4]>().read_volatile()
        };
        assert_eq!(read, words);
        assert!(mapped || heap.Type == D3D12_HEAP_TYPE_UPLOAD, "{:?}", heap.Type);
    }
}

impl State {
    /// The host list draws triangles, with the groups' numbers. The title's topology is set again before a draw of its own
    /// ([`State::title_topology`]).
    fn as_vertices(&mut self, list: &HostList) {
        if self.given.topology(crate::bindfast::on(), D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST.0) {
            // SAFETY: an open list.
            unsafe { list.list.quiet().IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST) };
        }
        self.given.lent = true;
        if !std::mem::replace(&mut self.given.numbers, true) {
            // SAFETY: an open list; the view is of a buffer kept for the run.
            unsafe { list.list.quiet().IASetVertexBuffers(SLOT, Some(&[numbers().unwrap_or_default()])) };
        }
    }

    /// Before a draw of the title's: its topology, where [`State::as_vertices`] set another.
    #[inline]
    pub(super) fn title_topology(&mut self, list: &HostList) {
        if std::mem::take(&mut self.given.lent) && self.topology_set {
            self.set_topology(list, self.topology);
        }
    }

    /// `DispatchMesh(x, 1, 1)`.
    pub(super) fn groups(&mut self, list: &HostList, v: Vertices, x: u32) {
        self.as_vertices(list);
        add(N::MeshDirect, 1);
        // SAFETY: an open list with everything set.
        unsafe { list.list.DrawInstanced(v.corners, x, 0, 0) };
    }

    /// An indirect mesh dispatch with the `max` records of `stride` bytes at `at` of `records`. False with a count of its own,
    /// which none of the title's has: a record's count cannot depend on another.
    pub(super) fn groups_indirect(
        &mut self,
        list: &HostList,
        v: Vertices,
        (records, at): (&ID3D12Resource, u64),
        (stride, max): (u32, u32),
        counted: bool,
    ) -> bool {
        let Some(signature) = host_signature(D3D12_INDIRECT_ARGUMENT_TYPE_DRAW.0 as u32, RECORD).filter(|_| !counted) else {
            add(N::MeshLost, 1);
            return false;
        };
        self.as_vertices(list);
        add(N::MeshIndirect, 1);
        for record in 0..u64::from(max.max(1)) {
            // SAFETY: an open list with everything set; the table lives for the run, the records as long as the list.
            unsafe { list.list.ExecuteIndirect(signature, GROUPS, v.table, 0, records, at + record * u64::from(stride)) };
        }
        true
    }
}
