//! C3HUNT: link a benchmark interval to the exact host interval and submit counters.
//! See docs/topics/core3-sixty-line.md "The tail line".
use super::{Row, WATCHING};
use crate::texcut::{event_tail, mip_tail};
use std::cell::Cell;
use std::fmt::Write;
use std::sync::{OnceLock, atomic::Ordering::Relaxed};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Point {
    index: u32,
    host_us: u32,
    lag_us: u32,
    wait_us: u32,
    textures_us: u32,
    requests: u32,
    kb: u32,
    tex: Option<[u64; 10]>,
    detail: Option<(mip_tail::Totals, event_tail::Totals)>,
}

thread_local! {
    static LAST: Cell<Option<(Instant, Point)>> = const { Cell::new(None) };
}

pub(crate) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_BENCH_TAIL").as_deref() == Ok("1"))
}

pub(crate) fn wanted() -> bool {
    WATCHING.load(Relaxed) && enabled()
}

pub(crate) fn record(at: Instant, index: u32, host_us: u32, wait_us: u32, textures_us: u32, requests: u32, kb: u32) {
    LAST.set(Some((
        at,
        Point {
            index,
            host_us,
            lag_us: 0,
            wait_us,
            textures_us,
            requests,
            kb,
            tex: crate::texcut::tail(),
            detail: mip_tail::enabled().then(|| (mip_tail::snapshot(), event_tail::snapshot())),
        },
    )));
}

pub(super) fn take(now: Instant) -> Option<Point> {
    let (at, mut point) = LAST.take()?;
    point.lag_us = now.checked_duration_since(at)?.as_micros().try_into().ok()?;
    Some(point)
}

// Truncating three durations to us, plus rounding the CSV's milliseconds. Keep the two
// submit counters independent: waits can cross a present and the other zones are omitted.
fn matches(previous: Point, now: Point, interval_ms: f32) -> bool {
    let estimate = i64::from(now.host_us) + i64::from(now.lag_us) - i64::from(previous.lag_us);
    now.index == previous.index.wrapping_add(1)
        && interval_ms.is_finite()
        && interval_ms > 0.0
        && (estimate as f64 - f64::from(interval_ms) * 1000.0).abs() <= 3.0
}

// C3HUNT: the stage is timed from its own endpoints. A drain's creation and
// waits for early textures are process counters and may overlap the parts.
// The outer textures_us also covers open writes and the buffer sweep.
fn texture_delta(before: Option<[u64; 10]>, now: Option<[u64; 10]>) -> Result<[u64; 9], &'static str> {
    let (Some(before), Some(mut d)) = (before, now) else { return Err("off") };
    for (n, was) in d.iter_mut().zip(before) {
        *n = n.checked_sub(was).ok_or("reset")?;
    }
    let [submissions, stage, mips, remake, events, flips, lingers, drain, wait, completed] = d;
    if submissions != completed || (submissions == 0 && stage != 0) {
        return Err("partial");
    }
    let parts = [mips, remake, events, flips, lingers].into_iter().try_fold(0u64, u64::checked_add);
    if parts != Some(stage) {
        return Err("sum");
    }
    Ok([submissions, stage, mips, remake, events, flips, lingers, drain, wait])
}

pub(super) fn csv(rows: &[Row]) -> String {
    table(rows, mip_tail::enabled())
}

fn append<const N: usize>(out: &mut String, delta: Result<[u64; N], &'static str>) {
    match delta {
        Ok(values) => {
            out.push_str(",ok");
            for n in values {
                let _ = write!(out, ",{n}");
            }
        }
        Err(reason) => {
            let _ = write!(out, ",{reason}");
            for _ in 0..N {
                out.push(',');
            }
        }
    }
}

fn table(rows: &[Row], detail: bool) -> String {
    let mut out = String::from(
        "seq,frame,check,tail_index,host_us,lag_us,submit_wait_us,textures_us,requests,kb,\
         tex_check,tex_submissions,tex_stage_ns,tex_mips_ns,tex_remake_ns,tex_events_ns,tex_flips_ns,tex_lingers_ns,\
         tex_at_drain_ns,tex_early_wait_ns",
    );
    if detail {
        out.push_str(mip_tail::HEADER);
        out.push_str(event_tail::HEADER);
    }
    out.push('\n');
    for row in rows {
        let mut last = None;
        for (frame, &(_, ms)) in row.frames.iter().enumerate() {
            let this = row.extra.get(frame).and_then(|e| e.link);
            let delta = match this {
                None => {
                    let _ = write!(out, "{},{frame},missing,,,,,,,", row.seq);
                    Err("gap")
                }
                Some(p) => {
                    let (check, delta) = match last {
                        None => ("start", Err("start")),
                        Some(before) if matches(before, p, ms) => ("ok", texture_delta(before.tex, p.tex)),
                        _ => ("mismatch", Err("gap")),
                    };
                    let _ = write!(
                        out,
                        "{},{frame},{check},{},{},{},{},{},{},{}",
                        row.seq, p.index, p.host_us, p.lag_us, p.wait_us, p.textures_us, p.requests, p.kb
                    );
                    delta
                }
            };
            append(&mut out, delta);
            if detail {
                let pair = delta.and_then(|t| {
                    let a = last.and_then(|p| p.detail).ok_or("off")?;
                    let b = this.and_then(|p| p.detail).ok_or("off")?;
                    Ok((a, b, t))
                });
                append(&mut out, pair.and_then(|(a, b, t)| mip_tail::delta(a.0, b.0, t[0], t[2])));
                append(&mut out, pair.and_then(|(a, b, t)| event_tail::delta(a.1, b.1, t[0], t[4])));
            }
            out.push('\n');
            last = this;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn bench_link_preserves_csv_rows_and_marks_gaps() {
        use crate::benchrun::{Extra, Mark, Run, Sample, Verdict};
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);
        let mut run = Run::new();
        run.present_with(t, true, Extra::default(), Sample::default);
        run.note(
            Mark::Segment {
                seq: 5,
                pass: 1,
                slug: "south".into(),
                phase: "route".into(),
                secs: 1.0,
            },
            at(1),
        );
        for i in 1..=25 {
            let now = at(i * 40);
            if i != 3 {
                record(now, i as u32, 40_000, 9000, 1000, 30, 200);
            }
            run.present_with(
                now,
                true,
                Extra {
                    link: take(now).map(|p| Point {
                        tex: Some([1, 15, 1, 2, 3, 4, 5, 6, 7, 1].map(|n| n * i)),
                        ..p
                    }),
                    ..Extra::default()
                },
                Sample::default,
            );
        }
        run.note(
            Mark::End {
                seq: 5,
                verdict: Verdict::AsPlanned,
            },
            at(1001),
        );
        run.present_with(at(1040), true, Extra::default(), Sample::default);
        let detailed = table(&run.rows, true);
        let width = detailed.lines().next().unwrap().split(',').count();
        assert!(width > 20);
        assert!(detailed.lines().all(|l| l.split(',').count() == width));
        assert_eq!(detailed.lines().nth(3).unwrap().matches(",gap,").count(), 3);
        let table = table(&run.rows, false);
        assert_eq!(table.lines().count(), 26);
        assert!(table.lines().all(|l| l.split(',').count() == 20));
        assert_eq!(table.lines().nth(2), Some("5,1,ok,2,40000,0,9000,1000,30,200,ok,1,15,1,2,3,4,5,6,7"));
        assert!(table.contains("5,2,missing,"));
        assert!(table.contains("5,3,start,"));
        assert_eq!(table.lines().filter(|l| l.split(',').nth(2) == Some("ok")).count(), 22);
        assert!(table.lines().nth(3).unwrap().ends_with(",gap,,,,,,,,,"));
        assert!(table.lines().nth(4).unwrap().ends_with(",start,,,,,,,,,"));
        assert!(table.lines().nth(5).unwrap().ends_with(",ok,1,15,1,2,3,4,5,6,7"));
    }

    #[test]
    fn bench_link_texture_checks_deltas_resets_and_complete_stages() {
        let before = Some([5, 50, 20, 1, 21, 3, 5, 11, 40, 4]);
        let after = [7, 71, 23, 3, 32, 7, 6, 19, 62, 6];
        assert_eq!(texture_delta(before, Some(after)), Ok([2, 21, 3, 2, 11, 4, 1, 8, 22]));
        assert_eq!(texture_delta(before, before), Ok([0; 9]));
        assert_eq!(texture_delta(None, Some(after)), Err("off"));
        assert_eq!(texture_delta(before, None), Err("off"));
        for i in 0..10 {
            let mut reset = after;
            reset[i] = 0;
            assert_eq!(texture_delta(before, Some(reset)), Err("reset"));
        }
        for i in 0..10 {
            let mut broken = after;
            broken[i] += 1;
            match i {
                0 | 9 => assert_eq!(texture_delta(before, Some(broken)), Err("partial")),
                1..=6 => assert_eq!(texture_delta(before, Some(broken)), Err("sum")),
                _ => assert!(texture_delta(before, Some(broken)).is_ok()),
            }
        }
        let overflow = [1, 0, u64::MAX, 1, 0, 0, 0, 0, 0, 1];
        assert_eq!(texture_delta(Some([0; 10]), Some(overflow)), Err("sum"));
    }

    #[test]
    fn bench_link_requires_consecutive_intervals_and_correct_lag() {
        let t = Instant::now();
        record(t, 31, 40_000, 30_000, 5_000, 1400, 9600);
        let a = take(t + Duration::from_micros(4500)).unwrap();
        assert_eq!(a.requests, 1400);
        assert!(take(t).is_none());
        let next = t + Duration::from_micros(72_800);
        record(next, 32, 72_800, 63_500, 2700, 30, 200);
        let b = take(next + Duration::from_micros(7000)).unwrap();
        assert!(matches(a, b, 75.3));
        assert!(!matches(a, b, 72.8));
        assert!(!matches(a, Point { index: 33, ..b }, 75.3));
        record(next, 33, 72_800, 0, 0, 0, 0);
        assert!(take(t).is_none());
    }
}
