// C4SECOND. SPDX-License-Identifier: GPL-3.0-or-later
//! Constants of the title's tables bound as root constant buffers (`larp_shader`'s `HostShader::rooted`; docs/topics/core3-card.md
//! "A second form of the programs").
//!
//! The words of a stage's tables say where each entry's constants lie, for the raw loads of a program's first form: in the card
//! buffer of the title's graphics heap, or at a heap slot of the list's own. The second form takes the views it reads most as root
//! constant buffers, and [`State::rooted_view`] finds each one's address from the same word, so both forms read the same bytes. The
//! table's work (its bytes asked for, copies filled) is the first form's, done before.
//!
//! The words themselves are one too (`larp_shader::emit::WHOLE_LIST`): a program that takes many views of a table finds their slots
//! and shifts there and not in memory ([`State::rooted_list`]).
//!
//! After Darner's 075bf172 and 72c9f222 (trustno1-coder, GPL-3.0-or-later), which do the same from its own tables.

use std::sync::OnceLock;

use larp_shader::emit::{CONSTANTS_IN_HEAP, LIST_LEAD, WHOLE_LIST};

use super::{Asker, Root, Source, State, native, steps};
use crate::descriptor::View;
use crate::host::HostList;
use crate::object::This;
use crate::pipeline::make::second::{N, count};

/// The most a constant buffer shows.
const MOST: u64 = 1 << 16;

/// The copies the list has made of constants off 256 bytes, by title address and bytes: a fill reads title memory when the list is
/// closed or submitted, so two of the same bytes with no step between them that may write title memory
/// ([`HostList::refresh_key`]) are the same (as `native::Outside` has it for the tables' own).
#[derive(Default)]
pub(super) struct Copies {
    under: (u64, (u64, u64)),
    at: crate::host::FastMap<(u64, u64), u64>,
}

impl Copies {
    /// The list's memory is given back: none is left.
    pub(super) fn clear(&mut self) {
        self.under = Default::default();
        self.at.clear();
    }

    /// Those made under `under`, which are none if the last were made under another.
    fn under(&mut self, under: (u64, (u64, u64))) -> &mut crate::host::FastMap<(u64, u64), u64> {
        if self.under != under {
            self.under = under;
            self.at.clear();
        }
        &mut self.at
    }
}

/// The card buffer of the title's graphics heap: its address, and the title address it begins at.
fn heap_on_card() -> Option<(u64, u64)> {
    static CARD: OnceLock<(u64, u64)> = OnceLock::new();
    if let Some(&card) = CARD.get() {
        return Some(card);
    }
    let (buffer, from, _) = crate::heapfeed::card_buffer()?;
    // SAFETY: a live buffer.
    Some(*CARD.get_or_init(|| (unsafe { buffer.GetGPUVirtualAddress() }, from)))
}

impl State {
    /// The address of the constants that entry `entry` of the table at root parameter `slot` names, for a root constant buffer of
    /// the stage whose tables were just looked at; zeros for no constants. `native`: as [`State::table_word`].
    pub(super) fn rooted_view(&mut self, list: &HostList, compute: bool, (slot, entry): (u8, u32), native: bool) -> Option<u64> {
        if entry == WHOLE_LIST {
            return self.rooted_list(list, compute, slot, native).or_else(|| {
                count(N::NoList);
                crate::shadow::zeros()
            });
        }
        let found = match self.table_word(compute, slot, entry, native) {
            None => {
                count(N::NoWord);
                None
            }
            Some(word) if word & CONSTANTS_IN_HEAP != 0 => {
                let (gpu, title) = heap_on_card()?;
                let at = u64::from(word & !CONSTANTS_IN_HEAP) * 16;
                if (gpu + at).is_multiple_of(256) {
                    count(N::InPlace);
                    Some(gpu + at)
                } else {
                    self.rooted_copy(list, compute, (slot, entry), title + at)
                }
            }
            Some(word) => {
                let host = match self.heaps[0] {
                    0 => None,
                    heap => crate::descriptor::heap(heap as This).host(),
                }?;
                match host.constants_at(word) {
                    Some(gpu) if gpu.is_multiple_of(256) => {
                        count(N::Own);
                        Some(gpu)
                    }
                    Some(_) => {
                        count(N::Off256);
                        None
                    }
                    None => {
                        count(if host.of_no_constants(word) { N::Null } else { N::Other });
                        None
                    }
                }
            }
        };
        found.or_else(crate::shadow::zeros)
    }

    /// The list of the table at root parameter `slot`, from what stands before it, as the stage whose tables were just looked at
    /// reads it: in the one memory (`native`), else copied for this draw.
    fn rooted_list(&mut self, list: &HostList, compute: bool, slot: u8, native: bool) -> Option<u64> {
        if native {
            let user = self.scratch.made.iter().find(|m| m.0 == slot)?.1;
            count(N::Listed);
            return native::list_at(user);
        }
        let host = match self.heaps[0] {
            0 => None,
            heap => crate::descriptor::heap(heap as This).host(),
        }?;
        let p = self.scratch.starts.iter().find(|p| p.slot == slot)?;
        let words = match p.source {
            Source::Table(at) => self.built_ref(compute, at).words.get(..p.len)?,
            Source::Own(start) => self.scratch.words.get(start..start + p.len)?,
        };
        let lead = host.list_lead(words);
        let (gpu, to) = list.scratch(((lead.len() + words.len()) * 4) as u64)?;
        // SAFETY: room for both in the list's scratch memory, which nothing else writes.
        unsafe {
            std::ptr::copy_nonoverlapping(lead.as_ptr(), to.cast::<u32>(), lead.len());
            std::ptr::copy_nonoverlapping(words.as_ptr(), to.cast::<u32>().add(LIST_LEAD as usize), words.len());
        }
        count(N::ListCopied);
        Some(gpu)
    }

    /// The constants at `address`, which are off 256 bytes, copied for the list as a table's own are (`crate::fillclose`: at its
    /// close where that may be, and not one by one by the thread that submits).
    fn rooted_copy(&mut self, list: &HostList, compute: bool, (slot, entry): (u8, u32), address: u64) -> Option<u64> {
        let Some(&Root::Table(table)) = self.roots_ref(compute).get(usize::from(slot)) else { return None };
        let shadow = self.memo.find(address, 1, Asker::RootCbv)?;
        let size = match crate::descriptor::view(table + u64::from(entry) * 32) {
            Some(View::Constant(at, size)) if at == address => u64::from(size),
            _ => MOST,
        };
        let len = shadow.left(address).min(size).clamp(1, MOST);
        if shadow.owned() {
            // (What the card wrote is copied where the list stands: for this draw alone.)
            steps::fresh();
            count(N::Copied);
            return list.card_constants(&shadow, address, len);
        }
        let under = (self.part, list.refresh_key());
        if let Some(&gpu) = self.scratch.rooted.under(under).get(&(address, len)) {
            count(N::CopiedAgain);
            return Some(gpu);
        }
        steps::fresh();
        count(N::Copied);
        count(if crate::regions::in_execute_read(address as usize, len as usize) {
            N::OfFrame
        } else if crate::titleroots::of_materials(address) {
            N::OfMaterials
        } else {
            N::OfRest
        });
        let (gpu, to) = list.scratch(len)?;
        list.defer_fill(to, address as *const u8, len as usize, crate::host::StepFrom::FillTable);
        self.scratch.rooted.under(under).insert((address, len), gpu);
        Some(gpu)
    }
}

#[cfg(test)]
mod c4second_tests {
    use super::Copies;

    #[test]
    fn c4second_a_copy_is_named_again_in_its_list_until_title_memory_may_be_written() {
        let mut copies = Copies::default();
        copies.under((1, (7, 0))).insert((0x1010, 64), 0x100);
        assert_eq!(copies.under((1, (7, 0))).get(&(0x1010, 64)), Some(&0x100));
        assert_eq!(copies.under((1, (7, 0))).get(&(0x1010, 128)), None, "another length");
        // (Another write of title memory, another host list, another part of the title's list.)
        for other in [(1, (7, 1)), (1, (8, 0)), (2, (7, 0))] {
            copies.under((1, (7, 0))).insert((0x1010, 64), 0x100);
            assert!(copies.under(other).is_empty());
        }
        copies.under((1, (7, 0))).insert((0x1010, 64), 0x100);
        copies.clear();
        assert!(copies.under((1, (7, 0))).is_empty());
    }
}
