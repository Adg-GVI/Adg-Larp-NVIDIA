//! CGBJ C3PICTURE: the beat held at the picture (cut `picture`, `crate::sixty::CUT_PICTURE`;
//! docs/topics/display.md "Even pacing"). Core 2's pacer at the picture (`victory-gpu`
//! `core2/present.rs`, git history), for core 3's queues.
//!
//! **Why.** What is shown follows the card: with frame generation DLSS-G shows a real frame when
//! the card has finished it. c3pm2 (PresentMon): with `long+pace` the real frames' intervals on
//! screen change 5.8-8.5 ms (settle, look) against 3.3-4.4 without `long`, while the presents
//! reach the host as evenly as the flip waits (c3even1: 1.3-4.6 ms). The jitter comes in between:
//! the frame's last lists reach the card at varying times.
//!
//! **How.** The swap chain presents from a queue of its own, the present queue ([`Pictures::queue`];
//! `LARP_PRESENT_QUEUE=0`: the graphics queue, as before). At each picture ([`Pictures::present`])
//! the graphics queue signals `ready` = n behind the picture's copy; the present queue waits for
//! it, then (held) for `beat` >= n, then presents and signals `shown` = n. The watcher thread
//! (`larp pictures`, normal priority) sees `ready` reach n: when the card arrived at the picture.
//! A [`crate::pace::Pacer`] of its own holds that arrival to the last let-go plus the beat's target
//! (the median natural pair cost, never its own holds), at most [`MOST_HOLD_MS`]; then it signals
//! `beat` = n. Only the present waits: the graphics queue goes on with the next frame (c3pic2,
//! the hold on the graphics queue itself: frames +8 %, route +11 %). Before the graphics queue
//! writes the swap chain's next buffer ([`Pictures::before_write`]) it waits for `shown` of the
//! last picture: DXGI's wait for that buffer is on the present queue, ahead of that signal.
//! Pictures are numbered in order; a watcher that ends lets everything go (`beat` to its end, no
//! more waits). The line `pace picture:` every 5 s compares the card's arrivals (`in_*`) with the
//! let-go (`out_*`) in both states.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Graphics::Direct3D12::{
    D3D12_COMMAND_LIST_TYPE_DIRECT, D3D12_COMMAND_QUEUE_DESC, D3D12_FENCE_FLAG_NONE, ID3D12CommandQueue, ID3D12Device,
    ID3D12Fence,
};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

use crate::pace::Pacer;

/// The longest a picture is held, ms (kept far under the driver's two-second timeout).
pub(crate) const MOST_HOLD_MS: f32 = 40.0;

/// The fences, the numbering, the present queue and the watcher of the pictures.
pub(crate) struct Pictures {
    ready: ID3D12Fence,
    beat: ID3D12Fence,
    shown: ID3D12Fence,
    /// The present queue (`None`: the swap chain presents from the graphics queue).
    queue: Option<ID3D12CommandQueue>,
    /// The last picture numbered, under the lock that keeps the queues' signals in order.
    next: Mutex<u64>,
    tx: Mutex<Sender<(u64, bool)>>,
    gone: std::sync::Arc<AtomicBool>,
}

// SAFETY: D3D12 fences and queues are free-threaded.
unsafe impl Send for Pictures {}
// SAFETY: as above.
unsafe impl Sync for Pictures {}

/// The watcher's fences, moved to its thread.
struct Fences {
    ready: ID3D12Fence,
    beat: ID3D12Fence,
}

// SAFETY: D3D12 fences are free-threaded.
unsafe impl Send for Fences {}

impl Pictures {
    /// The fences on `device`, the present queue (`own_queue`) and the watcher thread; `None` if
    /// a fence or the thread could not be made (a present queue that could not be made: the
    /// graphics queue's, said).
    pub(crate) fn new(device: &ID3D12Device, name: &'static str, own_queue: bool) -> Option<Pictures> {
        // SAFETY: plain creations.
        let (ready, beat, shown): (ID3D12Fence, ID3D12Fence, ID3D12Fence) = unsafe {
            (
                device.CreateFence(0, D3D12_FENCE_FLAG_NONE).ok()?,
                device.CreateFence(0, D3D12_FENCE_FLAG_NONE).ok()?,
                device.CreateFence(0, D3D12_FENCE_FLAG_NONE).ok()?,
            )
        };
        let queue = own_queue
            .then(|| {
                // SAFETY: plain creation (normal priority: never raised).
                let made = unsafe {
                    device.CreateCommandQueue::<ID3D12CommandQueue>(&D3D12_COMMAND_QUEUE_DESC {
                        Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                        ..Default::default()
                    })
                };
                match made {
                    Ok(q) => {
                        // SAFETY: our queue.
                        let _ = unsafe { q.SetName(windows::core::w!("larp present queue")) };
                        Some(q)
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "pace picture: no present queue; the graphics queue presents");
                        None
                    }
                }
            })
            .flatten();
        let (tx, rx) = channel::<(u64, bool)>();
        let gone = std::sync::Arc::new(AtomicBool::new(false));
        let fences = Fences { ready: ready.clone(), beat: beat.clone() };
        let gone_w = gone.clone();
        // (Normal priority: never raised.)
        std::thread::Builder::new()
            .name("larp pictures".into())
            .spawn(move || {
                let fences = fences;
                watch(&fences, &rx, &gone_w, name);
            })
            .ok()?;
        Some(Pictures { ready, beat, shown, queue, next: Mutex::new(0), tx: Mutex::new(tx), gone })
    }

    /// The present queue, the swap chain's (`None`: the graphics queue).
    pub(crate) fn queue(&self) -> Option<&ID3D12CommandQueue> {
        self.queue.as_ref()
    }

    /// The graphics queue `graphics` is about to be sent a write of the swap chain's current
    /// buffer: with a present queue, it first waits for the last picture's `shown` (that present,
    /// and DXGI's wait on the present queue for this buffer, are behind it).
    pub(crate) fn before_write(&self, graphics: &ID3D12CommandQueue) {
        if self.queue.is_none() {
            return;
        }
        let last = *self.next.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: a plain query; our fence on the caller's queue.
        unsafe {
            if last > 0 && self.shown.GetCompletedValue() < last {
                let _ = graphics.Wait(&self.shown, last);
            }
        }
    }

    /// The picture whose writes were sent to `graphics` is presented by `present` (a call of the
    /// swap chain's Present): `ready` behind the writes, the present queue's wait for it and
    /// (`hold`) for the beat, then `shown` behind the present. `pace`: the watcher sees the
    /// picture (the title's pictures, not frame generation's own). The present's result.
    pub(crate) fn present<R>(&self, graphics: &ID3D12CommandQueue, hold: bool, pace: bool, present: impl FnOnce() -> R) -> R {
        let mut next = self.next.lock().unwrap_or_else(|e| e.into_inner());
        let n = *next + 1;
        *next = n;
        let on = self.queue.as_ref().unwrap_or(graphics);
        let gone = self.gone.load(Relaxed);
        // SAFETY: our fences on our queues and the caller's.
        unsafe {
            if graphics.Signal(&self.ready, n).is_ok() {
                if self.queue.is_some() {
                    let _ = on.Wait(&self.ready, n);
                }
                let held = hold && !gone && on.Wait(&self.beat, n).is_ok();
                if (pace || held)
                    && !gone
                    && self.tx.lock().unwrap_or_else(|e| e.into_inner()).send((n, held)).is_err()
                {
                    let_go(&self.beat, &self.gone);
                }
            }
        }
        let r = present();
        if let Some(q) = &self.queue {
            // SAFETY: our fence on our queue.
            let _ = unsafe { q.Signal(&self.shown, n) };
        }
        r
    }

    /// Returns once the present queue has run every present sent to it (before the swap chain's
    /// buffers are made again). A held present waits at most [`MOST_HOLD_MS`].
    pub(crate) fn drain(&self) {
        if self.queue.is_none() {
            return;
        }
        let last = *self.next.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: our fence; with no event the call returns once the fence has the value (a
        // removed device's fences read the end at once).
        unsafe {
            if self.shown.GetCompletedValue() < last {
                let _ = self.shown.SetEventOnCompletion(last, HANDLE::default());
            }
        }
    }

    /// CGBJ C3BV: where the pictures stand, for a wait that does not end (`crate::host` "lost"): the last one given to
    /// Present and how far each fence is. `shown` behind while `ready` and `beat` are not: a Present stands on its
    /// queue, and with it the graphics queue at the wait of [`Pictures::before_write`].
    fn stands(&self) -> String {
        let next = self.next.try_lock().map(|n| n.to_string()).unwrap_or_else(|_| "one being given".into());
        // SAFETY: plain queries.
        let [ready, beat, shown] = [&self.ready, &self.beat, &self.shown].map(|f| unsafe { f.GetCompletedValue() });
        format!("pictures: given {next}, ready {ready}, beat {beat}, shown {shown}")
    }

    /// The beat's and `shown`'s fences, reached (tests).
    #[cfg(test)]
    fn reached(&self) -> (u64, u64) {
        // SAFETY: plain queries.
        unsafe { (self.beat.GetCompletedValue(), self.shown.GetCompletedValue()) }
    }
}

/// Everything goes: the beat to its end, no wait put from now on.
fn let_go(beat: &ID3D12Fence, gone: &AtomicBool) {
    gone.store(true, Relaxed);
    // SAFETY: our fence.
    let _ = unsafe { beat.Signal(u64::MAX) };
}

fn watch(f: &Fences, rx: &Receiver<(u64, bool)>, gone: &AtomicBool, name: &'static str) {
    struct Guard<'a>(&'a ID3D12Fence, &'a AtomicBool);
    impl Drop for Guard<'_> {
        fn drop(&mut self) {
            let_go(self.0, self.1);
        }
    }
    let _guard = Guard(&f.beat, gone);
    // SAFETY: plain creation.
    let Ok(event) = (unsafe { CreateEventW(None, false, false, None) }) else { return };
    struct Event(HANDLE);
    impl Drop for Event {
        fn drop(&mut self) {
            // SAFETY: our event.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
    let event = Event(event);
    let mut pacer = Pacer::new(name);
    loop {
        let (n, held) = match rx.recv_timeout(Duration::from_millis(500)) {
            Ok(m) => m,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        // When the card arrives at the picture (a removed device reads u64::MAX: on at once).
        // SAFETY: our fence and event.
        while unsafe { f.ready.GetCompletedValue() } < n {
            if unsafe { f.ready.SetEventOnCompletion(n, event.0) }.is_err() {
                return;
            }
            // SAFETY: our event.
            unsafe { WaitForSingleObject(event.0, 500) };
        }
        let came = Instant::now();
        let mut hold = pacer.begin(came, held);
        hold = hold.min(Duration::from_secs_f32(MOST_HOLD_MS / 1e3));
        if !hold.is_zero() {
            crate::pace::sleep_until(came + hold);
        }
        // SAFETY: our fence, signalled in number order.
        if unsafe { f.beat.Signal(n) }.is_err() {
            return;
        }
        let now = Instant::now();
        pacer.end(now, hold);
        if let Some(line) = pacer.line_due(now) {
            tracing::info!("{line}");
        }
    }
}

static HOST_PICTURES: OnceLock<Option<Pictures>> = OnceLock::new();

/// [`Pictures::stands`] of the host's, once they are made.
pub(crate) fn stands() -> String {
    HOST_PICTURES.get().and_then(Option::as_ref).map_or_else(|| "no pictures".into(), Pictures::stands)
}

/// The host's pictures (made with the swap chain): with a present queue unless
/// `LARP_PRESENT_QUEUE=0`.
pub(crate) fn host_pictures(device: &ID3D12Device) -> Option<&'static Pictures> {
    HOST_PICTURES.get_or_init(|| {
        let own = std::env::var("LARP_PRESENT_QUEUE").map_or(true, |v| v.trim() != "0");
        let p = Pictures::new(device, "pace picture", own);
        match &p {
            None => tracing::warn!("pace picture: the fences or the watcher thread could not be made; pictures are not paced"),
            Some(p) => tracing::info!(
                present_queue = p.queue.is_some(),
                "pace picture: the swap chain presents from {}",
                if p.queue.is_some() { "a queue of its own" } else { "the graphics queue" }
            ),
        }
        p
    })
    .as_ref()
}

/// Whether the title's pictures are held to the beat now (cut `picture`).
pub(crate) fn held() -> bool {
    crate::sixty::cut(crate::sixty::CUT_PICTURE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ported::testcard::Card;

    /// Waits on the CPU until `fence` reaches `value` (no event: returns once it has it).
    fn wait(fence: &ID3D12Fence, value: u64) -> bool {
        let fence = fence.clone();
        // SAFETY: our fence.
        std::thread::spawn(move || unsafe { fence.SetEventOnCompletion(value, HANDLE::default()) }.is_ok())
            .join()
            .unwrap()
    }

    /// On the card, with and without a present queue: every picture is held, let go and presented
    /// in order, a write after `before_write` runs, and the queues' work after the last picture
    /// runs (no picture stuck).
    fn every_picture_goes(own_queue: bool) {
        let card = Card::new();
        let p = Pictures::new(&card.device, "pace picture (test)", own_queue).expect("fences and watcher");
        assert_eq!(p.queue().is_some(), own_queue);
        // SAFETY: plain creations.
        let (written, presented): (ID3D12Fence, ID3D12Fence) = unsafe {
            (card.device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap(), card.device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap())
        };
        let start = Instant::now();
        for k in 1..=40u64 {
            p.before_write(&card.queue);
            // SAFETY: our queue and fence (the picture's writes).
            unsafe { card.queue.Signal(&written, k) }.expect("signalled");
            let on = p.queue().unwrap_or(&card.queue).clone();
            // SAFETY: our queue and fence (the present).
            p.present(&card.queue, true, true, || unsafe { on.Signal(&presented, k) }).expect("presented");
            std::thread::sleep(Duration::from_millis(if k % 2 == 0 { 2 } else { 18 }));
        }
        assert!(wait(&presented, 40) && wait(&written, 40), "the queues' work after the last picture ran");
        p.drain();
        let (beat, shown) = p.reached();
        assert_eq!(beat, 40);
        assert_eq!(shown, if own_queue { 40 } else { 0 });
        assert!(start.elapsed() < Duration::from_secs(10), "{:?}", start.elapsed());
        // SAFETY: a plain query.
        assert!(unsafe { card.device.GetDeviceRemovedReason() }.is_ok(), "the device is removed");
    }

    #[test]
    fn the_present_queue_waits_for_the_beat_and_every_picture_goes() {
        every_picture_goes(true);
    }

    #[test]
    fn the_graphics_queue_waits_for_the_beat_and_every_picture_goes() {
        every_picture_goes(false);
    }

    /// A picture held is let go no later than its due time plus a little, and never past
    /// [`MOST_HOLD_MS`]; pictures 4 ms apart then 26 ms apart in turns come out more even.
    #[test]
    fn held_pictures_come_out_more_even_than_they_arrive() {
        let card = Card::new();
        let p = Pictures::new(&card.device, "pace picture (test)", true).expect("fences and watcher");
        let on = p.queue().expect("a present queue").clone();
        // SAFETY: plain creation.
        let after: ID3D12Fence = unsafe { card.device.CreateFence(0, D3D12_FENCE_FLAG_NONE) }.expect("a fence");
        let mut sent = Vec::new();
        for k in 1..=60u64 {
            // SAFETY: our queue and fence.
            p.present(&card.queue, true, true, || unsafe { on.Signal(&after, k) }).expect("signalled");
            sent.push(Instant::now());
            std::thread::sleep(Duration::from_millis(if k % 2 == 0 { 4 } else { 26 }));
        }
        // When each picture's present ran: polled.
        let mut out = Vec::new();
        let mut k = 1u64;
        let until = Instant::now() + Duration::from_secs(10);
        while k <= 60 && Instant::now() < until {
            // SAFETY: a plain query.
            if unsafe { after.GetCompletedValue() } >= k {
                out.push(Instant::now());
                k += 1;
            } else {
                std::thread::yield_now();
            }
        }
        assert_eq!(out.len(), 60, "every picture ran");
        let iv = |v: &[Instant]| -> Vec<f32> { v.windows(2).map(|w| (w[1] - w[0]).as_secs_f32() * 1e3).collect() };
        let change = |v: &[f32]| {
            let mut c: Vec<f32> = v.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
            c.sort_by(f32::total_cmp);
            c[c.len() / 2]
        };
        let (arrived, shown) = (iv(&sent[20..]), iv(&out[20..]));
        assert!(change(&arrived) > 15.0, "arrivals {:?}", &arrived[..6]);
        assert!(change(&shown) < change(&arrived) / 3.0, "shown {:?} arrived {:?}", &shown[..8], &arrived[..8]);
        assert!(shown.iter().all(|&ms| ms < MOST_HOLD_MS + 30.0), "{shown:?}");
    }

    /// While a picture is held on the present queue, the graphics queue goes on: its work sent
    /// right after a held picture runs before that picture is let go (c3pic2: the hold on the
    /// graphics queue cost the frames 8 %).
    #[test]
    fn the_graphics_queue_goes_on_while_a_picture_is_held() {
        let card = Card::new();
        let p = Pictures::new(&card.device, "pace picture (test)", true).expect("fences and watcher");
        let on = p.queue().expect("a present queue").clone();
        // SAFETY: plain creations.
        let (after, work): (ID3D12Fence, ID3D12Fence) = unsafe {
            (card.device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap(), card.device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap())
        };
        // Even pictures 30 ms apart teach the beat; then one 3 ms after the last is held.
        for k in 1..=20u64 {
            // SAFETY: our queue and fence.
            p.present(&card.queue, true, true, || unsafe { on.Signal(&after, k) }).expect("signalled");
            std::thread::sleep(Duration::from_millis(if k == 20 { 3 } else { 30 }));
        }
        assert!(wait(&after, 20));
        let sent = Instant::now();
        // SAFETY: our queue and fence.
        p.present(&card.queue, true, true, || unsafe { on.Signal(&after, 21) }).expect("signalled");
        // SAFETY: our queue and fence (the next frame's work).
        unsafe { card.queue.Signal(&work, 1) }.expect("signalled");
        assert!(wait(&work, 1));
        let worked = sent.elapsed();
        assert!(wait(&after, 21));
        let shown = sent.elapsed();
        assert!(worked < Duration::from_millis(10), "the graphics queue waited {worked:?}");
        assert!(shown > Duration::from_millis(15), "the picture was not held: {shown:?}");
        assert!(shown > worked + Duration::from_millis(8), "worked {worked:?} shown {shown:?}");
    }
}
