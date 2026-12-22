//! CGBJ C3RUNS: the sorted copy runs against the plain ones.

use super::*;

/// C3RUNS: the sorted runs are [`copy_runs`]'s, copy for copy: on
/// written-again ranges, partly covered ones, chains, other buffers,
/// and many random queues of copies.
#[test]
fn sorted_runs_are_the_same_runs() {
    let fixed: Vec<Vec<(usize, u64, u64)>> = vec![
        vec![],
        vec![(1, 0, 32)],
        vec![(1, 0, 32), (1, 32, 32), (1, 64, 32)],
        vec![(1, 0, 32), (1, 32, 32), (1, 64, 32), (1, 32, 32)],
        vec![(1, 0, 64), (1, 32, 64), (2, 0, 64), (1, 16, 8), (2, 32, 8)],
        vec![(1, 0, 100), (1, 10, 10), (1, 50, 10), (1, 0, 100)],
        vec![(1, 100, 10), (1, 0, 10), (1, 5, 100), (1, 200, 1), (1, 104, 2)],
    ];
    for copies in &fixed {
        assert_eq!(copy_runs_sorted(copies), copy_runs(copies), "{copies:?}");
    }
    let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut next = |m: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % m
    };
    for round in 0..3000 {
        let n = 1 + next(if round % 10 == 0 { 400 } else { 40 }) as usize;
        let span = 64 + next(4096);
        let copies: Vec<(usize, u64, u64)> =
            (0..n).map(|_| (1 + next(3) as usize, next(span) & !15, 16 * (1 + next(16)))).collect();
        assert_eq!(copy_runs_sorted(&copies), copy_runs(&copies), "round {round}: {copies:?}");
    }
}
