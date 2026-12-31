//! C3HUNT: the individual charges in the card's `Pool::Textures` account.
//! Keep plain values only. Addresses serve as keys, never as pointers to read.
//! A private-data notification ends each record. A reused address gets a new id.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::{Mutex, MutexGuard, OnceLock};

use windows::Win32::Graphics::Direct3D12::{D3D12_RESOURCE_DESC, D3D12_RESOURCE_DIMENSION_BUFFER, ID3D12Resource};
use windows::core::{GUID, Interface};

use super::{Finder, NAMES, look};
use crate::hostmem::{self, Pool};

const KEY: GUID = GUID::from_u128(0x4639_4f55_7497_4413_aac1_0a79_991e_8ac7);

fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_TEXTURE_HOLDS").is_some_and(|v| v == "1"))
}

#[derive(Clone)]
struct Charge {
    id: u64,
    frame: u64,
    bytes: u64,
    shape: String,
    name: String,
}

#[derive(Default)]
struct Ledger {
    next: u64,
    by_address: BTreeMap<usize, Charge>,
    by_id: BTreeMap<u64, usize>,
}

impl Ledger {
    fn add(&mut self, address: usize, mut charge: Charge) -> u64 {
        self.next += 1;
        charge.id = self.next;
        self.by_id.insert(self.next, address);
        self.by_address.insert(address, charge);
        self.next
    }

    fn gone(&mut self, id: u64) {
        if let Some(at) = self.by_id.remove(&id)
            && self.by_address.get(&at).is_some_and(|c| c.id == id)
        {
            self.by_address.remove(&at);
        }
    }
}

fn ledger() -> MutexGuard<'static, Ledger> {
    static LIVE: OnceLock<Mutex<Ledger>> = OnceLock::new();
    LIVE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn made(resource: &ID3D12Resource, d: &D3D12_RESOURCE_DESC, bytes: u64) {
    if !enabled() {
        return;
    }
    let shape = format!("{}x{}x{}/m{}/f{}/flags{:x}", d.Width, d.Height, d.DepthOrArraySize, d.MipLevels, d.Format.0, d.Flags.0);
    let name = if d.Dimension == D3D12_RESOURCE_DIMENSION_BUFFER { "alias copy buffer" } else { "unnamed texture" };
    let charge = Charge { id: 0, frame: crate::frame::current(), bytes, shape, name: name.into() };
    let id = ledger().add(resource.as_raw() as usize, charge);
    // Outside the lock. A refusal invokes the callback immediately and the account check catches the missing entry.
    hostmem::when_gone(resource, &KEY, id, |id| ledger().gone(id));
}

pub(crate) fn named(resource: &ID3D12Resource, name: &str) {
    if enabled() && let Some(c) = ledger().by_address.get_mut(&(resource.as_raw() as usize)) {
        c.name = name.to_owned();
    }
}

/// Take no live table lock across a walk. A holder can be attributed only to
/// a charge still present with the very same id after the walk.
pub(crate) fn snapshot() -> Result<String, String> {
    if !enabled() {
        return Err("start with LARP_TEXTURE_HOLDS=1 and LARP_NAME_OBJECTS=1 for texture names".into());
    }
    let before: BTreeMap<_, _> = ledger().by_address.iter().map(|(&at, c)| (at, c.id)).collect();
    let mut finder = Finder::new(before.keys().copied());
    look(&mut finder);
    let (now, frame, account) = {
        let live = ledger();
        (live.by_address.clone(), crate::frame::current(), hostmem::card_bytes(Pool::Textures))
    };
    Ok(report(&before, &now, frame, account, &finder))
}

fn field(text: &str) -> String {
    text.replace(['\n', '\r', '\t'], " ")
}

/// A checked byte count, then id, creation frame, bytes, shape, holders, name and notes as TSV.
fn report(before: &BTreeMap<usize, u64>, now: &BTreeMap<usize, Charge>, frame: u64, account: u64, finder: &Finder) -> String {
    let mut rows = String::new();
    let (mut known, mut unknown, mut stable) = (0usize, 0usize, 0usize);
    let (mut known_bytes, mut unknown_bytes) = (0u64, 0u64);
    for (&at, c) in now {
        let mut holders = Vec::new();
        let mut notes = String::new();
        if before.get(&at) == Some(&c.id) {
            stable += 1;
            let found = &finder.found[finder.at[&at]];
            for (i, &n) in found.by.iter().enumerate() {
                if n != 0 {
                    holders.push(format!("{}:{n}", NAMES[i].1));
                }
            }
            notes = field(&found.notes.join(" | "));
        }
        if holders.is_empty() {
            unknown += 1;
            unknown_bytes += c.bytes;
            holders.push("unknown".to_owned());
            notes = if before.get(&at) == Some(&c.id) { "no holder found" } else { "created during scan" }.into();
        } else {
            known += 1;
            known_bytes += c.bytes;
        }
        let _ = writeln!(rows, "{}\t{}\t{}\t{}\t{}\t{}\t{}", c.id, c.frame, c.bytes, c.shape, holders.join(","), field(&c.name), notes);
    }
    let count = now.len();
    let bytes = known_bytes + unknown_bytes;
    let changed = before.len() + count - 2 * stable;
    let valid = u8::from(count == known + unknown && bytes == account);
    let busy = finder.busy.len();
    format!(
        "frame={frame} count={count} bytes={bytes} account={account} known={known} unknown={unknown} unknown_bytes={unknown_bytes} busy={busy} changed={changed} valid={valid}\n{rows}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reused_address_never_inherits_a_holder() {
        let mut live = Ledger::default();
        let charge = || Charge { id: 0, frame: 9, bytes: 42, shape: "test".into(), name: "test\nname\t".into() };
        let id = live.add(7, charge());
        let before = BTreeMap::from([(7, id)]);
        let mut finder = Finder::new(before.keys().copied());
        finder.resource(super::super::By::TitleTexture, 7usize as *mut _, || "test".into());
        let text = report(&before, &live.by_address, 11, 42, &finder);
        assert!(text.contains("known=1 unknown=0") && text.contains("changed=0 valid=1"));
        assert!(text.contains("title_texture:1\ttest name \t"));
        let next = live.add(7, charge());
        live.gone(id);
        let text = report(&before, &live.by_address, 12, 42, &finder);
        assert!(text.contains("known=0 unknown=1 unknown_bytes=42") && text.contains("changed=2 valid=1"));
        assert!(!text.contains("title_texture") && text.contains("created during scan"));
        assert!(report(&before, &live.by_address, 12, 43, &finder).contains("valid=0"));
        live.gone(next);
        assert!(live.by_address.is_empty() && live.by_id.is_empty());
    }
}
