//! Compare a pre-residency signal with the same group's eventual materials.
//! A failed read is not proof of an unloaded dictionary. This module has no
//! control over discovery, scheduling, requests or private worker inputs.
use super::{BASE, BTreeMap, Cols, Row, Status, Table, bytes, capture, identity, pointer, rooms};
use std::sync::OnceLock;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

const CAP: usize = 1024;
const VALID: Duration = Duration::from_secs(90);
const SLOT_MASK: u32 = 0x3f_ffff;

pub(super) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_LOD_APPROACH").as_deref() == Ok("1"))
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum State {
    Unsupported,
    Detached,
    ReadFailed,
    Unmarked,
    NullItem,
    Empty,
    BadIndex,
    NullList,
    NullDrawable,
    Changed,
}

impl State {
    fn absent(self) -> bool {
        matches!(self, Self::Detached | Self::Unmarked | Self::NullItem)
    }
}

// Same kind-11 streamer slot lookup as scratch::resident, independently
// repeated *only* for failed captures. Check the mark, base and item again
// to detect in-progress loads. An observed item excludes a cold prediction.
fn lookup(row: &Row) -> Option<State> {
    let table = BASE.load(Relaxed).checked_add(0x0a92_e700)?;
    lookup_at(row, table)
}

fn lookup_at(row: &Row, table: usize) -> Option<State> {
    let a = row.child;
    let slot = (a.ticket & SLOT_MASK) as usize;
    if a.kind & 7 != 3 || slot == SLOT_MASK as usize {
        return Some(State::Unsupported);
    }
    // C3HUNT: FUN_144e91330 gates lookup on bit 3 outside the loader.
    // Run 84 saw kind 35 while away and 43 on return. Do not read the
    // slot when detached. This observation gives no permission to load.
    if a.kind & 8 == 0 {
        return Some(State::Detached);
    }
    let marks = pointer(table.checked_add(0x60)?)?;
    let marked = || Some(bytes::<1>(marks.checked_add(slot / 8)?)?[0] & (1 << (slot % 8)) != 0);
    if !marked()? {
        return Some(
            if marked()? || pointer(table.checked_add(0x60)?)? != marks {
                State::Changed
            } else {
                State::Unmarked
            },
        );
    }
    let stride = u32::from_le_bytes(bytes(table.checked_add(0x40)?)?) as usize;
    if !(8..=65536).contains(&stride) {
        return None;
    }
    let base = pointer(table.checked_add(0x38)?)?;
    let at = base.checked_add(slot.checked_mul(stride)?)?;
    let item = pointer(at)?;
    let result = if item == 0 {
        State::NullItem
    } else {
        let n = u16::from_le_bytes(bytes(item.checked_add(0x28)?)?);
        if n == 0 {
            State::Empty
        } else if u16::from(a.index) >= n {
            State::BadIndex
        } else {
            let list = pointer(item.checked_add(0x30)?)?;
            if list == 0 {
                State::NullList
            } else if pointer(list.checked_add(8 * usize::from(a.index))?)? == 0 {
                State::NullDrawable
            } else {
                State::Changed
            }
        }
    };
    Some(
        if !marked()?
            || pointer(table.checked_add(0x60)?)? != marks
            || pointer(table.checked_add(0x38)?)? != base
            || pointer(at)? != item
        {
            State::Changed
        } else {
            result
        },
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Signal {
    Unverified,
    ParentOut,
    Partial,
    ParentMaterial,
    NoPower,
    Powered,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Cold {
    ticket: u32,
    parent: u64,
    slots: usize,
    state: State,
    signal: Signal,
    power: u32,
}

// C3HUNT: a detached archetype can still have index 255. Track identity
// and power by owner, independent of resolution order. Require a complete
// index set when attached. Only the diagnostic uses this comparison.
fn signature(rows: &[Row]) -> Option<(u64, u32)> {
    let first = rows.first()?;
    if rows.len() > 32 || first.child.kind & 7 != 3 {
        return None;
    }
    let mut keys = [(0u64, false); 32];
    let mut used = 0u32;
    for (i, r) in rows.iter().enumerate() {
        let index = usize::from(r.child.index);
        if first.child.ticket != r.child.ticket
            || first.child.kind != r.child.kind
            || first.parent_instance != r.parent_instance
            || first.parent != r.parent
            || first.pool != r.pool
            || rows[..i]
                .iter()
                .any(|o| o.owner == r.owner || o.slot == r.slot)
        {
            return None;
        }
        if r.child.kind & 8 != 0 || r.child.index != u8::MAX {
            if index >= rows.len() || used & (1 << index) != 0 {
                return None;
            }
            used |= 1 << index;
        }
        keys[i] = (
            identity((r.owner, r.slot, r.place, r.class, r.category, r.radius)),
            r.power == Some(true),
        );
    }
    let keys = &mut keys[..rows.len()];
    keys.sort_unstable();
    let power = keys
        .iter()
        .enumerate()
        .fold(0u32, |v, (i, k)| v | (u32::from(k.1) << i));
    let p = first.parent;
    let id = identity((
        first.pool,
        first.parent_instance,
        p.ticket,
        p.kind,
        p.index,
        p.item,
        p.drawable,
        first.child.ticket,
        first.child.kind & !8,
        &*keys,
    ));
    Some((id, power))
}

fn missing_rows(first: Row, table: &Table, cols: &Cols, slots: &[usize]) -> Option<Vec<Row>> {
    let mut rows = Vec::with_capacity(slots.len());
    for &slot in slots {
        let member = table.slots.get(&slot)?;
        let (owner, class, category, radius) = cols.get(slot)?;
        let row = if slot == first.slot {
            first
        } else {
            capture(owner, slot, slot / rooms::BATCH, class, category, radius)??
        };
        if row.child.count != 0
            || !cols.matches(&row)
            || row.owner != member.owner
            || row.parent_instance != member.parent
            || row.parent_instance != first.parent_instance
            || row.place != member.place
            || !(f32::from_bits(radius) > 0.0 && f32::from_bits(radius) < f32::from(row.distance))
        {
            return None;
        }
        rows.push(row);
    }
    Some(rows)
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Event {
    Out(Cold, Option<u64>),
    In(u64, Option<(u64, u32)>, Status, usize, usize),
}

pub(super) fn out(first: Row, table: &Table, cols: &Cols, slots: &[usize]) -> Event {
    let state = lookup(&first).unwrap_or(State::ReadFailed);
    let mut c = Cold {
        ticket: first.child.ticket,
        parent: first.parent_instance,
        slots: slots.len(),
        state,
        signal: Signal::Unverified,
        power: 0,
    };
    if !state.absent() {
        return Event::Out(c, None);
    }
    if first.parent.count == 0 {
        c.signal = Signal::ParentOut;
        return Event::Out(c, None);
    }
    let Some((id, power)) =
        missing_rows(first, table, cols, slots).and_then(|rows| signature(&rows))
    else {
        c.signal = Signal::Partial;
        return Event::Out(c, None);
    };
    let Some(parent) = first.parent.inspect() else {
        return Event::Out(c, None);
    };
    if lookup(&first) != Some(state) {
        c.state = State::Changed;
        return Event::Out(c, None);
    }
    c.power = power;
    c.signal = if parent.room != 0 || parent.plain == 0 {
        Signal::ParentMaterial
    } else if power == 0 {
        Signal::NoPower
    } else {
        Signal::Powered
    };
    Event::Out(c, Some(id))
}

pub(super) fn loaded(rows: &[Row], assessment: (Status, usize, usize)) -> Event {
    let (status, rooms, powered) = assessment;
    Event::In(
        rows[0].parent_instance,
        signature(rows),
        status,
        rooms,
        powered,
    )
}

#[derive(Default)]
pub(super) struct History(BTreeMap<u64, (Instant, u64, Cold)>);

impl History {
    pub(super) fn clear(&mut self) {
        self.0.clear();
    }

    pub(super) fn invalidate(&mut self, parent: u64) {
        self.0.remove(&parent);
    }
}

#[derive(Default)]
pub(super) struct Report {
    missing: BTreeMap<Cold, usize>,
    cold: usize,
    stored: usize,
    unverified: usize,
    loaded: usize,
    unmatched: usize,
    stale: usize,
    matrix: [usize; 4],
    outcomes: Vec<(Cold, Status, usize, usize)>,
    dropped: usize,
}

impl Report {
    pub(super) fn record(&mut self, history: &mut History, event: Event, now: Instant) {
        match event {
            Event::Out(c, key) => {
                self.cold += 1;
                if self.missing.len() < CAP || self.missing.contains_key(&c) {
                    *self.missing.entry(c).or_default() += 1;
                } else {
                    self.dropped += 1;
                }
                history.invalidate(c.parent);
                if let Some(key) = key {
                    if history.0.len() >= CAP {
                        self.dropped += 1;
                        return;
                    }
                    history.0.insert(c.parent, (now, key, c));
                    self.stored += 1;
                } else {
                    self.unverified += 1;
                }
            }
            Event::In(parent, signature, status, rooms, powered) => {
                self.loaded += 1;
                let Some((then, key, c)) = history.0.remove(&parent) else {
                    self.unmatched += 1;
                    return;
                };
                if now.saturating_duration_since(then) > VALID
                    || signature != Some((key, c.power))
                    || matches!(
                        status,
                        Status::Changed | Status::Incomplete | Status::Missing
                    )
                {
                    self.stale += 1;
                    return;
                }
                if self.outcomes.len() >= CAP {
                    self.dropped += 1;
                    return;
                }
                let predicted = c.signal == Signal::Powered;
                let observed = status == Status::Eligible;
                self.matrix[2 * usize::from(predicted) + usize::from(observed)] += 1;
                self.outcomes.push((c, status, rooms, powered));
            }
        }
    }

    fn checked(&self) -> bool {
        self.dropped == 0
            && self.cold == self.missing.values().sum::<usize>()
            && self.cold == self.stored + self.unverified
            && self.loaded == self.unmatched + self.stale + self.outcomes.len()
            && self.outcomes.len() == self.matrix.iter().sum::<usize>()
    }

    pub(super) fn show(&self, child_out: usize) {
        if self.cold + self.loaded + child_out == 0 {
            return;
        }
        let checked = self.checked() && self.cold == child_out;
        tracing::info!(
            "C3HUNT LOD approach cold={} stored={} unverified={} loaded={} unmatched={} stale={} judged={} tn/fn/fp/tp={:?} dropped={} child_out={child_out} checked={checked}",
            self.cold,
            self.stored,
            self.unverified,
            self.loaded,
            self.unmatched,
            self.stale,
            self.outcomes.len(),
            self.matrix,
            self.dropped
        );
        let mut line = String::new();
        for (c, n) in &self.missing {
            use std::fmt::Write;
            let _ = write!(
                line,
                " {}@{:x}={:?}/{:?}({},{:#x})x{}",
                c.ticket, c.parent, c.state, c.signal, c.slots, c.power, n
            );
            if line.len() >= 1700 {
                tracing::info!(
                    "C3HUNT LOD cold ticket@parent=state/signal(slots,power)xcount{line}"
                );
                line.clear();
            }
        }
        if !line.is_empty() {
            tracing::info!("C3HUNT LOD cold ticket@parent=state/signal(slots,power)xcount{line}");
        }
        for (c, status, rooms, powered) in &self.outcomes {
            tracing::info!(
                "C3HUNT LOD approach ticket={} parent={:x} rows={} state={:?} signal={:?} power={:#x} observed={status:?} rooms={rooms} powered={powered}",
                c.ticket,
                c.parent,
                c.slots,
                c.state,
                c.signal,
                c.power
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::hint::black_box;

    fn row(index: u8) -> Row {
        let mut r = Row {
            slot: usize::from(index),
            owner: 10 + u64::from(index),
            parent_instance: 17,
            place: 1,
            power: Some(index == 1),
            ..Default::default()
        };
        r.child.kind = 11;
        r.child.index = index;
        r
    }

    #[test]
    fn lodwatch_auto_approach_absence_requires_an_unmarked_or_empty_slot() {
        // Own, initialized storage only. Exercise the same checked OS copies as discovery.
        let check = |mark: u8, has_item: bool, n: u16, has_list: bool, drawable: usize| {
            let mut item = [0u8; 0x38];
            item[0x28..0x2a].copy_from_slice(&n.to_le_bytes());
            let list = if has_list {
                &drawable as *const usize as usize
            } else {
                0
            };
            item[0x30..].copy_from_slice(&list.to_le_bytes());
            let value = if has_item { item.as_ptr() as usize } else { 0 };
            let mut table = [0u8; 0x68];
            table[0x38..0x40].copy_from_slice(&(&value as *const usize as usize).to_le_bytes());
            table[0x40..0x44].copy_from_slice(&8u32.to_le_bytes());
            table[0x60..].copy_from_slice(&(&mark as *const u8 as usize).to_le_bytes());
            let state = lookup_at(&row(0), table.as_ptr() as usize);
            black_box((&table, &mark, &value, &item, &drawable));
            state.unwrap()
        };
        assert_eq!(check(0, true, 1, true, 1), State::Unmarked);
        assert_eq!(check(1, false, 0, false, 0), State::NullItem);
        assert_eq!(check(1, true, 0, false, 0), State::Empty);
        assert_eq!(check(1, true, 1, false, 0), State::NullList);
        assert_eq!(check(1, true, 1, true, 0), State::NullDrawable);
        assert_eq!(check(1, true, 1, true, 1), State::Changed);
        for bad in [
            State::ReadFailed,
            State::Changed,
            State::Empty,
            State::BadIndex,
            State::NullList,
            State::NullDrawable,
            State::Unsupported,
        ] {
            assert!(!bad.absent());
        }
    }

    #[test]
    fn lodwatch_auto_approach_checks_indices_and_identity_before_matching() {
        let a = row(0);
        let b = row(1);
        let pair = signature(&[a, b]).unwrap();
        assert_eq!(pair.1.count_ones(), 1);
        assert_eq!(signature(&[b, a]), Some(pair));
        assert!(signature(&[a, row(2)]).is_none());
        assert!(signature(&[a, a]).is_none());
        assert!(
            signature(&[
                a,
                Row {
                    owner: a.owner,
                    ..b
                }
            ])
            .is_none()
        );
        assert!(
            signature(&[
                a,
                Row {
                    parent_instance: 18,
                    ..b
                }
            ])
            .is_none()
        );
        assert_ne!(signature(&[a, Row { place: 2, ..b }]), Some(pair));
        let mut warm = [a, b];
        for r in &mut warm {
            r.child.item = 450;
            r.child.count = 2;
            r.child.drawable = r.owner + 20;
        }
        assert_eq!(signature(&warm), Some(pair));
    }

    #[test]
    fn lodwatch_auto_approach_detached_has_no_lookup_or_index_requirement() {
        let mut detached = [row(0), row(1)];
        for r in &mut detached {
            r.child.kind = 35;
            r.child.index = 255;
            assert_eq!(lookup_at(r, 0), Some(State::Detached));
        }
        let before = signature(&detached).unwrap();
        let mut attached = [row(1), row(0)];
        for r in &mut attached {
            r.child.kind = 43;
        }
        assert_eq!(signature(&attached), Some(before));
        attached[0].child.index = 255;
        assert!(signature(&attached).is_none());
        detached[1].child.kind = 43;
        assert!(signature(&detached).is_none());
    }

    #[test]
    fn lodwatch_auto_approach_scores_once_and_rejects_reuse_or_changed_power() {
        let mut history = History::default();
        let now = Instant::now();
        let mut r = Report::default();
        let cold = Cold {
            ticket: 1,
            parent: 8,
            slots: 2,
            state: State::NullItem,
            signal: Signal::Powered,
            power: 2,
        };
        let observed = Event::In(8, Some((7, 2)), Status::Eligible, 1, 1);
        for signal in [Signal::Powered, Signal::ParentMaterial] {
            for status in [Status::Eligible, Status::NoRoom] {
                r.record(
                    &mut history,
                    Event::Out(Cold { signal, ..cold }, Some(7)),
                    now,
                );
                r.record(&mut history, Event::In(8, Some((7, 2)), status, 1, 1), now);
                r.record(&mut history, observed, now);
            }
        }
        assert_eq!(r.matrix, [1; 4]);
        assert_eq!(r.unmatched, 4);
        for (fingerprint, time) in [
            ((7, 1), now),
            ((8, 2), now),
            ((7, 2), now + VALID + Duration::from_secs(1)),
        ] {
            r.record(&mut history, Event::Out(cold, Some(7)), now);
            r.record(
                &mut history,
                Event::In(8, Some(fingerprint), Status::Eligible, 1, 1),
                time,
            );
        }
        assert_eq!(r.stale, 3);
        assert_eq!(r.outcomes.len(), 4);
        assert!(r.checked());
        r.stored += 1;
        assert!(!r.checked());
    }
}
