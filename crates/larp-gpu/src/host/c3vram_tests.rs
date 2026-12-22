//! CGBJ C3VRAM: retired objects, their thread and their counts.

use super::*;
use windows::Win32::System::Threading::{
    GetCurrentThread, GetThreadPriority, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL, THREAD_PRIORITY_BELOW_NORMAL,
};

/// C3VRAM: a thread of the layer's that drops retired objects is set
/// back to normal priority from under it, and one above it is left
/// (never raised, never lowered here); a retired object waiting for a
/// submission is dropped by `bury` on the calling thread, counted with
/// that thread's name and priority, and the counts add up.
#[test]
fn retired_objects_go_on_a_normal_priority_thread_and_add_up() {
    let worker = std::thread::Builder::new()
        .name("larp-c3vram-test".into())
        .spawn(|| {
            // SAFETY: plain calls on the calling thread.
            unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
                let had = keep_normal_priority();
                let now = GetThreadPriority(GetCurrentThread());
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
                let above = keep_normal_priority();
                let still = GetThreadPriority(GetCurrentThread());
                let _ = SetThreadPriority(GetCurrentThread(), windows::Win32::System::Threading::THREAD_PRIORITY_NORMAL);
                (had, now, above, still)
            }
        })
        .expect("a thread")
        .join()
        .expect("joined");
    assert_eq!(worker, (-1, 0, 1, 1));
    // One object waits for submission 0, as `retire` puts it while a
    // submission runs; `bury(0)` drops it here.
    let dropped = std::sync::Arc::new(());
    {
        let mut retired = RETIRED.lock().unwrap_or_else(|e| e.into_inner());
        RETIREMENTS[1].fetch_add(1, Ordering::Relaxed);
        retired.push((0, now_ms(), Retired(Box::new(dropped.clone()))));
    }
    assert_eq!(std::sync::Arc::strong_count(&dropped), 2);
    std::thread::Builder::new()
        .name("larp-c3vram-bury".into())
        .spawn(|| bury(0))
        .expect("a thread")
        .join()
        .expect("joined");
    assert_eq!(std::sync::Arc::strong_count(&dropped), 1, "dropped by bury");
    let by = BURIED_BY.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default();
    assert_eq!(by.get(&("larp-c3vram-bury".to_owned(), 0)), Some(&1), "{by:?}");
    let retired = RETIRED.lock().unwrap_or_else(|e| e.into_inner());
    assert_eq!(
        RETIREMENTS[1].load(Ordering::Relaxed),
        BURIED.load(Ordering::Relaxed) + retired.len() as u64
    );
}
