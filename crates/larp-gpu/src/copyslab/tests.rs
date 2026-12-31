use super::*;
use crate::ported::testcard::{Card, buffer_desc};

const SMALL: u64 = 64 << 10;

fn stock_of_its_own() -> &'static Slabs {
    Box::leak(Box::new(Slabs::new()))
}

#[allow(clippy::mut_from_ref)]
fn bytes_of(slab: &Slab) -> &mut [u8] {
    // SAFETY: the piece's mapping, which `slab` alone has.
    unsafe { std::slice::from_raw_parts_mut(slab.piece().data, SMALL as usize) }
}

fn adds_up(slabs: &'static Slabs) {
    for k in slabs.books().kinds {
        assert_eq!(k.made, k.free + k.dirty + k.parked + k.coming + k.out);
        assert_eq!(k.asked, k.served + k.missed);
    }
}

/// The reference's marks: base and margin without bursts, two windows of a
/// burst with one, four heaps at most; a peak rises at once and falls by
/// eighths.
#[test]
fn copy_stock_follows_bursts_and_is_bounded() {
    assert_eq!(low_water(256, 128, 0), 192);
    assert_eq!(low_water(256, 128, 300), 600);
    assert_eq!(low_water(256, 128, 10_000), 1024);
    assert_eq!(low_water(64, 17, 0), 33);
    assert_eq!(low_water(64, 17, 40), 80);
    assert_eq!(decayed(100, 300), 300);
    assert_eq!(decayed(300, 0), 263);
    assert_eq!(decayed(7, 0), 7);
    assert_eq!(class_of(SMALL), Some(0));
    assert_eq!(class_of(960 << 10), Some(14));
    for none in [0, 1 << 20, 100 << 10] {
        assert_eq!(class_of(none), None);
    }
    for place in [Place::Pc, Place::Card] {
        for i in 0..CLASSES {
            assert!(per_heap(place, i) >= 4);
            assert!(class_bytes(i) * per_heap(place, i) <= 16 << 20);
        }
    }
}

/// A piece's life in the PC's memory: zero at its first hand-out, kept back
/// while anything names its buffer, zero again at the next one (by the
/// asking thread, and by the worker), never with two copies.
#[test]
fn a_copy_piece_comes_back_zeroed_once_nothing_names_it() {
    let card = Card::new();
    let slabs = stock_of_its_own();
    assert!(slabs.take(Place::Pc, SMALL).is_none(), "no stock yet");
    slabs.turn(&card.device, |_| true);
    let n = per_heap(Place::Pc, 0);
    assert_eq!(slabs.books().kinds[0].free, n);
    let a = slabs.take(Place::Pc, SMALL).expect("a piece");
    assert!(a.fill().is_none());
    assert!(bytes_of(&a).iter().all(|&b| b == 0));
    bytes_of(&a).fill(0xab);
    let named = a.piece().buffer.clone();
    drop(a);
    for _ in 0..3 {
        slabs.back_to_stock(Place::Pc, 0);
        assert_eq!(slabs.books().kinds[0].parked, 1, "a view slot still names it");
        adds_up(slabs);
    }
    drop(named);
    // Retired (no submission runs in a test: at once), not zeroed yet.
    slabs.back_to_stock(Place::Pc, 0);
    assert_eq!(slabs.books().kinds[0].dirty, 1);
    // All of them, the dirty one last: zeroed by the asking thread.
    let held: Vec<Slab> = (0..n).map(|_| slabs.take(Place::Pc, SMALL).expect("a piece")).collect();
    assert!(slabs.take(Place::Pc, SMALL).is_none());
    assert_eq!(slabs.books().zeroed_here, 1);
    let mut at: Vec<usize> = held.iter().map(|s| s.piece().data as usize).collect();
    at.sort_unstable();
    at.dedup();
    assert_eq!(at.len() as u64, n, "each copy has a piece of its own");
    for s in &held {
        assert!(bytes_of(s).iter().all(|&b| b == 0));
        bytes_of(s).fill(0xcd);
    }
    adds_up(slabs);
    drop(held);
    slabs.back_to_stock(Place::Pc, 0);
    slabs.back_to_stock(Place::Pc, 0);
    assert_eq!(slabs.books().kinds[0].free, n, "zeroed by the worker's turn");
    for _ in 0..n {
        let s = slabs.take(Place::Pc, SMALL).expect("a piece");
        assert!(bytes_of(&s).iter().all(|&b| b == 0));
    }
    assert_eq!(slabs.books().busy, 0);
    adds_up(slabs);
}

/// The heaps stop at the bound, and on the card where it may not grow.
#[test]
fn copy_heaps_stop_at_their_bounds() {
    let card = Card::new();
    let slabs = stock_of_its_own();
    let on_card = &slabs.bytes[Place::Card as usize];
    slabs.wanted[Place::Card as usize][0].store(true, Relaxed);
    slabs.turn(&card.device, |_| false);
    assert_eq!(slabs.books().kinds[1].made, 0, "the card may not grow");
    // At the bound but for less than a heap.
    on_card.store(CARD_MOST - 1, Relaxed);
    slabs.turn(&card.device, |_| true);
    assert_eq!(slabs.books().kinds[1].made, 0);
    assert!(slabs.take(Place::Card, SMALL).is_none());
    assert_eq!(slabs.books().over_bound, 1);
    // Room for one heap.
    on_card.store(CARD_MOST - (16 << 20), Relaxed);
    slabs.turn(&card.device, |_| true);
    slabs.turn(&card.device, |_| true);
    let books = slabs.books();
    assert_eq!((books.kinds[1].made, books.kinds[1].bytes), (256, CARD_MOST));
    let (made, top) = (books.totals(), slabs.making_top.load(Relaxed));
    assert!(made.heaps == 1 && made.heap_ns > 0 && made.heap_ns == top, "one heap: {} ns, {top}", made.heap_ns);
    adds_up(slabs);
}

/// C3HUNT: with `slabroom=0` the card's heaps stop where they did, and what lies in heaps past that is not handed out: the two
/// states compare in one run whichever came first. Pieces of such heaps are counted as they are handed out.
#[test]
fn pieces_past_the_old_bound_go_out_only_where_there_may_be_such() {
    let card = Card::new();
    let slabs = stock_of_its_own();
    let on_card = &slabs.bytes[Place::Card as usize];
    let n = per_heap(Place::Card, 0) as usize;
    let all = |roomy: bool| std::iter::from_fn(|| slabs.take_of(Place::Card, SMALL, roomy)).take(4 * n).collect::<Vec<_>>();
    on_card.store(CARD_MOST_WAS - (16 << 20), Relaxed);
    assert!(slabs.room(Place::Card, 0, false), "room for the last heap there was");
    assert!(slabs.heap(&card.device, Place::Card, 0));
    assert!(!slabs.room(Place::Card, 0, false) && slabs.room(Place::Card, 0, true));
    assert!(slabs.heap(&card.device, Place::Card, 0));
    let within = all(false);
    assert_eq!((within.len(), slabs.books().past), (n, 0));
    assert!(within.iter().all(|s| !s.piece().past));
    assert_eq!(slabs.books().over_bound, 1, "the ask past them met the old bound");
    let past = all(true);
    assert_eq!((past.len(), slabs.books().past), (n, n as u64));
    assert!(past.iter().all(|s| s.piece().past));
    assert_eq!(slabs.books().over_bound, 1, "the stock is out, the bound is not met");
    adds_up(slabs);
    // Given back, each is what it was.
    drop((within, past));
    slabs.turn(&card.device, |_| false);
    assert_eq!((all(false).len(), slabs.books().kinds[1].made), (n, 2 * n as u64));
}

/// C3HUNT: a heap past the old bound is made while pieces of the older ones are still free: what those can serve goes out of them and is
/// not counted, as the old bound refused none of it; the ask that finds none of them is, and with `slabroom=0` gets no piece.
#[test]
fn only_what_the_old_bound_refused_is_counted_past_it() {
    use crate::trial::{Name, tests::HERE};
    let card = Card::new();
    let slabs = stock_of_its_own();
    let n = per_heap(Place::Card, 0) as usize;
    slabs.bytes[Place::Card as usize].store(CARD_MOST_WAS - (16 << 20), Relaxed);
    assert!(slabs.heap(&card.device, Place::Card, 0) && slabs.heap(&card.device, Place::Card, 0));
    let ask = || slabs.take(Place::Card, SMALL);
    // Calm play: a few copies at a time, given back.
    for _ in 0..4 {
        let few: Vec<Slab> = (0..20).map(|_| ask().expect("a piece")).collect();
        assert!(few.iter().all(|s| !s.piece().past));
        drop(few);
        slabs.turn(&card.device, |_| false);
    }
    // A jump: as many as the older heap holds, then one more.
    let held: Vec<Slab> = (0..n).map(|_| ask().expect("a piece")).collect();
    assert!(held.iter().all(|s| !s.piece().past));
    assert_eq!(slabs.books().past, 0, "the old bound served all of these");
    HERE.set(Some((Name::SlabRoom, 0.0)));
    assert!(ask().is_none());
    HERE.set(None);
    assert_eq!((slabs.books().past, slabs.books().over_bound), (0, 1), "it refused the next");
    assert!(ask().is_some_and(|s| s.piece().past));
    assert_eq!((slabs.books().past, slabs.books().over_bound), (1, 1));
    adds_up(slabs);
}

/// On the card: a piece that held another copy, after its whole fill, has
/// the bytes a new committed buffer has after the plain first upload: the
/// title's, then zeros to its end.
#[test]
fn a_reused_card_piece_filled_whole_is_as_a_new_buffer() {
    let mut card = Card::new();
    let slabs = stock_of_its_own();
    slabs.wanted[Place::Card as usize][0].store(true, Relaxed);
    slabs.turn(&card.device, |_| true);
    let len = 5000u64;
    let (garbage, g, _) = card.shared(SMALL);
    let (upload, u, _) = card.shared(SMALL);
    let (back, b, _) = card.shared(2 * SMALL);
    // SAFETY: the buffers' mappings.
    let (g, title) =
        unsafe { (std::slice::from_raw_parts_mut(g, SMALL as usize), std::slice::from_raw_parts_mut(u, SMALL as usize)) };
    g.fill(0xee);
    let first = slabs.take(Place::Card, SMALL).expect("a piece");
    assert!(first.fill().is_none(), "a new heap's piece is zero");
    let was = first.piece().buffer.clone();
    // SAFETY: live buffers of the size.
    unsafe { card.list.CopyBufferRegion(&was, 0, &garbage, 0, SMALL) };
    card.run();
    drop(first);
    drop(was);
    slabs.back_to_stock(Place::Card, 0);
    let again = slabs.take(Place::Card, SMALL).expect("a piece");
    assert_eq!(again.fill().map(|f| f.1), Some(SMALL), "the piece given back last");
    // The fill as `crate::shadow` writes it, over what the upload memory held.
    title.fill(0x77);
    for (i, byte) in title[..len as usize].iter_mut().enumerate() {
        *byte = i as u8;
    }
    // SAFETY: the mapping of `upload`, `SMALL` bytes.
    unsafe { crate::shadow::zero_rest(u, len, SMALL) };
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    let mut new: Option<ID3D12Resource> = None;
    // SAFETY: plain creation, and copies between live buffers.
    unsafe {
        card.device
            .CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &buffer_desc(SMALL, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS),
                D3D12_RESOURCE_STATE_COMMON,
                None,
                &mut new,
            )
            .expect("a committed buffer");
    }
    let new = new.expect("a buffer");
    // SAFETY: as above.
    unsafe {
        card.list.CopyBufferRegion(&new, 0, &upload, 0, len);
        card.list.CopyBufferRegion(&again.piece().buffer, 0, &upload, 0, SMALL);
    }
    card.run();
    // SAFETY: as above.
    unsafe {
        card.list.CopyBufferRegion(&back, 0, &new, 0, SMALL);
        card.list.CopyBufferRegion(&back, SMALL, &again.piece().buffer, 0, SMALL);
    }
    card.run();
    // SAFETY: the mapping of `back`.
    let b = unsafe { std::slice::from_raw_parts(b, 2 * SMALL as usize) };
    let (committed, piece) = b.split_at(SMALL as usize);
    assert!(committed[len as usize..].iter().all(|&b| b == 0));
    assert_eq!(committed[4999], (4999u32 & 0xff) as u8);
    assert!(committed == piece, "the same bytes either way");
}

/// A piece of the card's memory that held a copy stays out of the stock
/// until there are zeros to fill it with.
#[test]
fn no_card_piece_comes_back_before_its_zeros_are_made() {
    let card = Card::new();
    let slabs = stock_of_its_own();
    assert!(slabs.heap(&card.device, Place::Card, 0));
    drop(slabs.take(Place::Card, SMALL).expect("a piece"));
    slabs.back_to_stock(Place::Card, 0);
    assert_eq!(slabs.books().kinds[1].parked, 1);
    slabs.turn(&card.device, |_| false);
    let books = slabs.books();
    assert_eq!((books.kinds[1].parked, books.kinds[1].free), (0, per_heap(Place::Card, 0)));
    adds_up(slabs);
}

/// An ask that finds its class's lock held goes on without a piece.
#[test]
fn an_ask_never_waits_for_a_class() {
    let card = Card::new();
    let slabs = stock_of_its_own();
    assert!(slabs.heap(&card.device, Place::Pc, 0));
    let held = slabs.class(Place::Pc, 0);
    assert!(std::thread::spawn(move || slabs.take(Place::Pc, SMALL).is_none()).join().expect("joined"));
    drop(held);
    assert_eq!(slabs.books().contended, 1);
    assert!(slabs.take(Place::Pc, SMALL).is_some());
    adds_up(slabs);
}

/// For `crate::shadow::ahead`'s test: a piece of the card's memory that held
/// another copy, and its buffer.
pub(crate) fn used_card_piece(device: &ID3D12Device) -> (ID3D12Resource, Slab) {
    let slabs = stock_of_its_own();
    slabs.wanted[Place::Card as usize][0].store(true, Relaxed);
    slabs.turn(device, |_| true);
    drop(slabs.take(Place::Card, SMALL).expect("a piece"));
    slabs.back_to_stock(Place::Card, 0);
    let slab = slabs.take(Place::Card, SMALL).expect("a piece");
    assert!(slab.fill().is_some());
    (slab.piece().buffer.clone(), slab)
}
