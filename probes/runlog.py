"""runlog: a run's log (Logs\\probe-<tag>.log, 3-4 MB of long lines) in a few hundred bytes.

  python probes\\runlog.py runs [count]                 the newest run logs
  python probes\\runlog.py gpu-loss <tag> [--limit N]   GPU failure, stalled fences, flights and DRED evidence
                                                       (up to N details per section, default 4, maximum 12)
  python probes\\runlog.py summary <tag> [--after S]    the world's medians: fps, frame split, sync,
                                                       card, read set, page check, warnings
  python probes\\runlog.py series <tag> [--after S]     the same per 5 s window, one row each
  python probes\\runlog.py compare <tagA> <tagB>        two runs' world medians side by side
  python probes\\runlog.py card <tag> [<tagB>] [--after S]  where the card's time goes (core 2's card split, C2C):
                                                       every frame, the detail frames' parts, the top pipelines;
                                                       with tagB the two runs' split medians side by side
  python probes\\runlog.py card-phases <tag> [--limit N]  the card split by bench segment, and the pipelines
                                                       that differ most between a spot's route and circle
  python probes\\runlog.py grep <tag> <regex> [--limit N] [--width W] [--after S]
  python probes\\runlog.py named <tag> <marker> <regex> [--limit N] [--width W] [--after S]
                                                       the items lines holding <marker> name after "first: "
                                                       (split at " | ") that match, each once (C2PIC)
  python probes\\runlog.py beat <tag> [--after S] [--until S] [--limit N]
                                                       stage 1's per-frame beat (C2RT round 25): each field's
                                                       period and spikes, then the last N frames
  python probes\\runlog.py bench <tag>                  a benchmark run (VICTORY_BENCH): one row a segment,
                                                       the host's summary per phase (docs/topics/benchmark.md)
  python probes\\runlog.py bench-compare <tagA> <tagB>  two benchmark runs segment by segment, B against A,
                                                       flags and the similarity per phase
  python probes\\runlog.py sixty <tag> [--after S] [--exe larp.exe]
                                                       core 3's "sixty" lines: medians per switch state, checks,
                                                       bound, submit split, wait places, sampler (C3SIXTY)
  python probes\\runlog.py cpu <tag> [--limit N]         all of larp's processor time: every group of threads and every
                                                       job of the title's workers, by exact counters (C3CPU)
  python probes\\runlog.py windows <tag> [lead [settle ms]]  a bench whose cuts change every 5 s (Run-Bench -Cuts -Windows):
                                                       the states compared at the same places, with their error (C3READY)
  python probes\\runlog.py tail <tag> [--after S]        the longest frames: what they have above the median frame (C3LMB)
  python probes\\runlog.py dropit <tag> [name]         the ports' lines (`c3dropit <name>:`, `c3bv <name>:`, `c3v9 <name>:`, `c3ch3 <name>:`), medians per bench pass
  python probes\\runlog.py sound <tag> [--after S]       C3HUNT: the sound: silent and missed periods, how low the ring ran and the
                                                       audio thread's stops, by the state of the trial's switches soundring,
                                                       soundfill, soundwake; what stopped it, by the watch of a dev build
  python probes\\runlog.py sixty-passes <tag>           a bench with one cuts state a pass (Run-Bench -Cuts):
                                                       per-segment deltas against pass 1's state, noise floor
  python probes\\runlog.py pacing <tag>                 a bench's present intervals per pass and phase: median,
                                                       change, lag-1 correlation, reversals, pairs (C3LONG)
  python probes\\runlog.py presentmon <tag>             C3SHOWN: PresentMon's frames to the screen (Run.ps1 -PresentMon)
                                                       per bench segment and pass: shown intervals, change, over 50/100
  python probes\\runlog.py light <tag>                C3NORT: the exposure (on unless VICTORY_EXPOSURE_LOG=0), the room's mean
                                                       light, the light on the screen and the rooms' openings, by
                                                       seconds after the load (docs/topics/ray-tracing-off.md)
  python probes\\runlog.py where <tag> [HH:MM:SS ...]  C3LIGHT: the place, view and world clock of a picture or film of a play,
                                                       by this PC's time of it, as VICTORY_PROBE_VIEW takes it; no
                                                       time: where the camera stood, by stops
  python probes\\runlog.py counters <tag> <byte|hash> [--after S]
                                                       C3NORT: a replacement's counter lines (`replacement counters`)
                                                       whole: each sum, its growth since the line before, the ratios
                                                       of names sharing a stem and every check (ghost58)
  python probes\\runlog.py --mcp                        serve the same as MCP tools (stdio)

<tag> is a run's tag (core2rs) or a log's path. "The world" starts 5 s after the first
core 2 window with the world's work (2,000+ indirect executions a frame), else 5 s after the last
window of 50 fps or more, else at 60 s; --after S sets it (seconds from the log's first timed line). Standard library only (the MCP mode needs the `mcp` package).
"""
from __future__ import annotations

import datetime
import os
import re
import statistics
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
# Every run's log, bench CSV and shot folder (the repository's Logs folder, gitignored).
# (A worktree's copy reads the main checkout's.)
LOGS = os.path.join(os.path.dirname(HERE).split(os.path.join("", ".claude", ""))[0], "Logs")
ANSI = re.compile(r"\x1b\[[0-9;]*m")
STAMP = re.compile(r"^(\d{4})-(\d\d)-(\d\d)T(\d\d):(\d\d):(\d\d)(?:\.\d+)?Z\s+(\w+)\s+(\S+?):?\s(.*)$")
NUM = r"([\d.]+)"
# (C3BENCH) Core 3's frame line and presents line (larp-gpu host.rs, every 5 s). (C3OPEN: the calls left out as
# LARP_SKIP_PIPELINES asks, apart from the drops: optional, older lines have no such figure.)
LARP_FRAME = re.compile(
    NUM + r" fps, " + NUM + r" ms/frame \(" + NUM + r" ms preparing: copies " + NUM + r" ms " + NUM + r" MB; " + NUM
    + r" ms on the GPU; " + NUM + r" ms copying back " + NUM + r" MB\), " + NUM + r" draws/frame; dropped per frame: " + NUM
    + r" without a host pipeline \((\d+) being made\), " + NUM + r" indirect executions"
    + r"(?:, " + NUM + r" more left out as asked)?")
LARP_PRESENTS = re.compile(
    r"over (\d+) frames: shortest " + NUM + r" ms, median " + NUM + r", 95th percentile " + NUM + r", 99th " + NUM
    + r", longest " + NUM + r"; change from one to the next: median " + NUM + r" ms, 95th percentile " + NUM + r", largest " + NUM)
# (C3BENCH) A lost device: core 3's report ("host GPU device removed after ..."), core 1-2's.
REMOVED = re.compile(r"host GPU device removed|device removed: |host device was removed|device-removed data; removal reason")

# Each metric: (name, line marker, regex, group -> field names). Fields are floats.
METRICS = [
    # (C3NORT: the title's exposure once a second, on unless VICTORY_EXPOSURE_LOG=0 (before phone59 only with =1); a higher EV is a
    # brighter picture; logs before c3nort47 say "lower", wrongly. phone59: the seconds the EV's two slots held their bits, from then on.)
    ("exposure", "er is brighter), multiplier", re.compile(
        r"exposure: (?:([\d.]+) s after the load|no load's clock), world clock \d+:\d+, EV (-?[\d.]+) \((?:low|high)er is brighter\), "
        r"multiplier ([\d.e+-]+) \(times 2\^EV (-?[\d.]+)\)(?:, scene light [^,]*, EV the same bits for (\d+) s)?"),
     ["ev_after_load_s", "ev", "ev_multiplier", "ev_factor", "ev_held_s"]),
    # (C3NORT: the light on the screen once a second, in a line every 30 s: the medians of its seconds.)
    ("screenlight", "replacement counters: the light on the screen", None, None),  # parsed by screenlight()
    ("speed", "game speed:", re.compile(r", " + NUM + r" fps, step now " + NUM + " ms"), ["fps", "step_ms"]),
    # (C2FG: frame generation's line every 5 s: the title's presents a second, those generating,
    # Streamline's frames per generating present, shown a second and its ratio to the title's.)
    ("fg", "frame generation every 5 s:", re.compile(
        r"(\d+) presents in " + NUM + r" s \(" + NUM + r" a second\), generating at (\d+) \((\d+) of them with the last inputs again\), "
        r"off at (\d+); (\d+) frames shown per generating present; shown " + NUM + r" a second \(" + NUM
        + r"x the title's\); tagged inputs in unordered access (\d+); switched off (\d+) times"),
     ["fg_presents", "fg_secs", "fg_native_fps", "fg_generating", "fg_held", "fg_off", "fg_per", "fg_shown_fps", "fg_ratio",
      "fg_uav", "fg_switched_off"]),
    # (C2PACE: the even pacer's line every 5 s, unlocked; pace_on 1 while pacing, settling or not.)
    ("pace", "even pacing: VICTORY_PACE=", None, None),  # parsed by pace()
    ("split", "frame split", None, None),  # parsed by split()
    ("time", "core 2 time per frame", None, None),  # parsed by timing()
    ("card", "the card's clock per frame", re.compile(r"executing " + NUM + r" ms of " + NUM + r".*?idle " + NUM + " ms"),
     ["card_exec_ms", "card_frame_ms", "card_idle_ms"]),
    # (C2PIC: the page check's geometry line, before the page check's own: same prefix.)
    ("geometry", "core 2 page check, geometry bound fresh", None, None),  # parsed by geometry() (pg_*)
    ("evenwatch", "core 2 evened-page watch (C2GEO", None, None),  # parsed by evenwatch() (ew_*; VICTORY_CORE2_EVEN_WATCH=1)
    # (C2GEO round 4: the growth line, every ~30 s, totals since the start: pool pages given again
    # before the card finished the submissions sent when they were put back, and of them zeroed.)
    # (C2TEX round 5: textures core 2 refused: refusals, textures, and plain ones of them.)
    # (C2PACE round 25: 4 KiB pages of CPU-window views put whole at their first diff, VICTORY_CORE2_ALIAS_EVEN=units.)
    ("growth", "growth: t=", re.compile(r"^(?=(?:.*?c2_tex_refused=(\d+)(?: c2_tex_refused_n=(\d+) c2_tex_refused_plain=(\d+))?)?)"
                                        r"(?=(?:.*?c2_alias_units_evened=(\d+))?)"
                                        r".*?c2_alias_evened=(\d+) c2_given_in_flight=(\d+) c2_given_in_flight_zeroed=(\d+)"),
     ["gr_tex_refused", "gr_tex_refused_n", "gr_tex_refused_plain", "gr_units_evened", "gr_evened", "gr_given_in_flight",
      "gr_given_in_flight_zeroed"]),
    ("pagecheck", "core 2 page check", None, None),  # parsed by pagecheck() (its text names the read set too)
    # (C2PACE round 21: the title's XMemMapPhysicalPages in the window: calls, ms, the longest, the host's views, core 2's
    # part; the arena's UpdateTileMappings calls and ms, all callers.)
    ("pagemaps", "core 2 the title's page mappings", re.compile(
        r"XMemMapPhysicalPages (\d+) calls, (\d+) pages, " + NUM + r" ms \(the longest " + NUM + r"\): the host's views " + NUM
        + r", core 2's arena and memory map " + NUM + r".*?: (\d+) UpdateTileMappings calls, " + NUM + r" ms"
        # (C2PACE round 22: changes kept for a joined flush, and flushes.)
        + r"(?:.*?joined \(.*?\): (\d+) changes kept, (\d+) flushes)?"
        # (C2WARN round 3: the mapping calls' ranges, the window's longest send and longest call, ms.)
        + r"(?:.*?C2WARN round 3: (\d+) ranges \(" + NUM + r" tiles a range\), the longest send " + NUM + r" ms, the longest call " + NUM + r" ms)?"),
     ["pm_calls", "pm_pages", "pm_ms", "pm_longest_ms", "pm_host_ms", "pm_core2_ms", "pm_utm_calls", "pm_utm_ms", "pm_kept", "pm_flushes",
      "pm_ranges", "pm_tiles_a_range", "pm_send_most_ms", "pm_call_most_ms"]),
    ("mapparts", "core 2 mapping parts", None, None),  # parsed by mapparts() (C2PACE round 23)
    ("longframe", "core 2 the longest frame laid out", None, None),  # parsed by longframe() (C2PACE round 23)
    ("hitches", "core 2 frames over 50 ms by cause", None, None),  # parsed by hitches() (C2PACE round 26; hz_*)
    ("readset", "core 2 card-read set", None, None),  # parsed by readset()
    ("census", "core 2 reach census", None, None),  # parsed by census() (C2RS; counts in the window)
    ("memmap", "core 2 memory map (C2MM", None, None),  # parsed by memmap() (C2MM; VICTORY_CORE2_MEMORY_MAP=1)
    # (C2CH: the view pool every second; its last part from C2CH on.)
    ("viewpool", "core 2 views per frame", re.compile(r"([\d.]+) host views made, ([\d.]+) slots taken again, ([\d.]+) refused.*?(\d+) keys in (\d+) slots"
     + r"(?:.*?C2CH pool: (\d+) fresh slots left, (\d+) slots whose key went waiting, ([\d.]+) of them taken again a frame)?"),
     ["vp_made", "vp_evicted", "vp_refused", "vp_keys", "vp_slots", "vp_fresh_left", "vp_free", "vp_reused"]),
    ("checks", "core 2 checks (5 s", None, None),  # parsed by checks() (C2MM's touches outside the arena)
    # (C2RTFX: Maps of the title's own read-back buffers, not READBACK heaps: the card's bytes against the CPU's;
    # mp_differ_* counts a window, mp_maps/mp_kb/mp_unordered a frame.)
    ("maps", "core 2 Maps of buffers outside READBACK heaps (C2RTFX)", re.compile(
        NUM + " a frame of " + NUM + " buffers, " + NUM + " KB a frame, with unordered access " + NUM + "; compared " + NUM + " maps " + NUM
        + " KB: the card's bytes not the CPU's in " + NUM + " maps, " + NUM + " dwords, of them the CPU's zero " + NUM + "; landed " + NUM
        + " maps " + NUM + " KB " + NUM + r" ms \(VICTORY_CORE2_MAP_LAND \w+\), too large to land " + NUM),
     ["mp_maps", "mp_buffers", "mp_kb", "mp_unordered", "mp_compared", "mp_compared_kb", "mp_differ_maps", "mp_differ_dwords", "mp_cpu_zero",
      "mp_landed", "mp_landed_kb", "mp_land_ms", "mp_too_large"]),
    ("poolcensus", "core 2 view pool census (C2POOL", None, None),  # parsed by poolcensus() (C2POOL, every 10 s)
    ("cardmem", "core 2 card memory (C2CH", re.compile(r"budget " + NUM + r" MB, in use " + NUM + r" MB \(the most at a texture point " + NUM
     + r" MB\), over the budget at (\d+) of (\d+) texture points.*?host textures alive (\d+) \((\d+) MB\); host copies the title fills (\d+) \((\d+) MB\)"
     + r".*?title memory no longer mapped ~(\d+) MB.*?a slot still shows ~(\d+) MB; the arena's pool (\d+) MB, used (\d+) MB; refits since the last line: grown (\d+) \((\d+) MB\), shrunk (\d+) \((\d+) MB\); census over the layer's count (\d+)"
     + r"(?:; let go since the last line: (\d+) copies \((\d+) MB\) of textures no slot shows, (\d+) looks found them held, (\d+) replaced copies; "
     + r"textures no slot shows (\d+), replaced copies waiting (\d+), copies in quarantine (\d+), pool slots let go since the start (\d+), "
     + r"host textures no title texture holds as its copy \(twins among them\) (\d+))?"
     # C2CH (moving chain): the refits' work; cm_refit_made must be cm_grown + cm_shrunk (±1).
     + r"(?:; refits looked at (\d+), made again (\d+) in " + NUM + r" ms \(grown and shrunk: [^)]*\), small copies kept whole (\d+) \((\d+) MB)?"
     # C2PACE round 4: the refits' back and forth; cm_shrunk_slots + cm_shrunk_map must be cm_shrunk (±1).
     + r"(?:.*?; shrunk by the slots (\d+) and by the mapping (\d+) \([^)]*\); grown again within \d+ s of a shrink (\d+) \((\d+) MB\): "
     + r"after the slots' (\d+), after the mapping's (\d+))?"
     # C2PACE round 11: grown by why (they add up to cm_grown; cm_why_unadded is the sum when they do not),
     # made again small or soon, small copies not kept for a shown dropped level, the cap; the cuts' turn.
     + r"(?:.*?; grown by why \(C2PACE round 11\): the slots (\d+), the mapping (\d+), both (\d+), a slot seen lately (\d+), "
     + r"neither (\d+) \((?:adds up|DOES NOT ADD UP: (\d+) of \d+)\); made again of 1 MiB or less (\d+), within 2 s of their making (\d+); "
     + r"small copies not kept as a slot shows a level the mapping dropped (\d+); left to the next point by the cap (\d+)"
     # C2PACE round 12: copies a slot shows levels of the mapping dropped (zeros), of them kept whole, made again, ms.
     + r"(?:; copies a slot shows levels of the mapping dropped \(C2PACE round 12, zeros\) (\d+), of them kept whole (\d+), "
     + r"made again (\d+) after (\d+) ms)?)?"
     + r"(?:.*? cut=(\d) cut_judged=(\d))?"),
     ["cm_budget_mb", "cm_used_mb", "cm_most_mb", "cm_over", "cm_looks", "cm_host_tex", "cm_host_tex_mb", "cm_filled", "cm_filled_mb", "cm_unmapped_mb",
      "cm_unmapped_shown_mb", "cm_pool_mb", "cm_pool_used_mb", "cm_grown", "cm_grown_mb", "cm_shrunk", "cm_shrunk_mb", "cm_bad",
      "cm_let_go", "cm_let_go_mb", "cm_let_go_held", "cm_replaced_gone", "cm_away", "cm_replaced_waiting", "cm_quarantined", "cm_slots_let_go",
      "cm_loose", "cm_refit_looked", "cm_refit_made", "cm_refit_ms", "cm_kept_small", "cm_kept_small_mb",
      "cm_shrunk_slots", "cm_shrunk_map", "cm_regrown", "cm_regrown_mb", "cm_regrown_after_slots", "cm_regrown_after_map",
      "cm_grown_slots", "cm_grown_map", "cm_grown_both", "cm_grown_seen", "cm_grown_other", "cm_why_unadded", "cm_made_small",
      "cm_made_soon", "cm_keep_refused", "cm_capped", "cm_shown_dropped", "cm_shown_dropped_kept", "cm_shown_dropped_ended",
      "cm_shown_dropped_ms", "cut", "cut_judged"]),  # C2CH, C2PACE
    # C2TEX: shader output the title's CPU reads (core2/readback.rs): small shader-written ranges compared with
    # where the CPU reads them (sw_stale: the CPU reads other bytes than the card wrote), landed (VICTORY_CORE2_LAND_SHADER).
    ("shaderwrites", "core 2 shader writes the CPU may read (C2TEX", re.compile(r": " + NUM + r" ranges a frame \(" + NUM + r" MB\), " + NUM
     + r" of at most \d+ KB, " + NUM + r" in CPU-cacheable memory, " + NUM + r" in the GPU-only window.*?, " + NUM + r" small not readable; compared "
     + NUM + r" a frame \(" + NUM + r" KB\): the card's bytes differ from where the CPU reads \(STALE\) in " + NUM + r" a frame \(" + NUM
     + r" KB\); landed " + NUM + r" a frame \(" + NUM + r" KB; VICTORY_CORE2_LAND_SHADER (\d)\); " + NUM + " ms a frame"),
     ["sw_ranges", "sw_mb", "sw_small", "sw_cacheable", "sw_window", "sw_unreadable", "sw_looked", "sw_looked_kb", "sw_stale", "sw_stale_kb",
      "sw_landed", "sw_landed_kb", "sw_mode", "sw_ms"]),
    # C2TEX: Map of buffers outside a READBACK heap: maps whose card bytes differ from title memory (mo_stale).
    ("mapsother", "core 2 maps outside a READBACK heap (C2TEX", re.compile(r": " + NUM + r" a frame with a read range \(" + NUM + r" of them empty; "
     + NUM + r" without one.*?STALE for the CPU\) " + NUM + r" a frame, " + NUM + r" KB a frame; no arena page " + NUM + r" KB; landed " + NUM
     + r" KB a frame"),
     ["mo_maps", "mo_empty", "mo_no_range", "mo_stale", "mo_stale_kb", "mo_no_page_kb", "mo_landed_kb"]),
    # C2TEX round 2: the title's read-back rings (core2/readbufs.rs): reads, at the read landed since the slot's
    # stamp (rb_fresh) or not (rb_stale), copies at presents and their lands (ms a frame), and with
    # VICTORY_CORE2_READ_BACK_CHECK=1 reads whose bytes differ from the card's (rb_differ).
    ("readbufs", "core 2 title read-backs (C2TEX", re.compile(r"reads " + NUM + r" a frame \(" + NUM + r" KB; " + NUM
     + r" through Map\) of (\d+) slots in (\d+) rings; at the read: landed since its stamp " + NUM + r" a frame, not \(STALE\) " + NUM
     + r", first read of a slot " + NUM + r"; stamps " + NUM + r" a frame \(" + NUM + r" of slots not yet read\); copied at presents " + NUM
     + r" a frame \(" + NUM + r" KB\) recorded in " + NUM + r" ms a frame, landed " + NUM + r" \(" + NUM + r" KB, " + NUM
     + r" KB of it other than title memory held\) in " + NUM + r" ms a frame"
     # (C2FRAME round 2: no room, the ring's use, stale reads that did not wait; older lines lack them.)
     + r"(?:, not readable " + NUM + r", not backed on the card " + NUM + r", no room " + NUM
     + r"(?:; the ring in use (\d+) KB, most (\d+) KB, early copies. (\d+) KB; stale reads with no copy on its way " + NUM + r")?)?"
     + r".*?checked " + NUM + r" reads a frame \(" + NUM
     + r" KB\): differing from the card " + NUM + r" \(" + NUM + r" KB\).*?the terrain feedback as the CPU reads it: (\d+) reads, page requests "
     + NUM + r" a read \(most (\d+)\)(?:, pages given a slot in the title.s last pass " + NUM + r" a read \(most (\d+)\))?"
     + r"(?:, pages waiting to be drawn " + NUM + r" a read \(most (\d+)\), drawn in the last frame " + NUM + r" a read)?"),
     ["rb_reads", "rb_read_kb", "rb_mapped", "rb_slots", "rb_rings", "rb_fresh", "rb_stale", "rb_first", "rb_stamps", "rb_stamps_unknown",
      "rb_copied", "rb_copied_kb", "rb_record_ms", "rb_landed", "rb_landed_kb", "rb_changed_kb", "rb_land_ms", "rb_not_readable", "rb_not_backed",
      "rb_no_room", "rb_ring_kb", "rb_ring_most_kb", "rb_ring_early_kb", "rb_no_copy", "rb_checked", "rb_checked_kb",
      "rb_differ", "rb_differ_kb", "rb_terrain_reads", "rb_terrain_requests", "rb_terrain_most", "rb_terrain_pages", "rb_terrain_pages_most",
      "rb_terrain_waiting", "rb_terrain_waiting_most", "rb_terrain_drawn"]),
    # C2FRAME: the read-back slots also copied at the close of the title list that stamped them (core2/readbufs.rs
    # Early): copied, at their land fresh / compared only / skipped (rbe_bad: the lands they miss, must be 0), against
    # the presents' copies the same with new bytes (proving), the same with the old, differing (rbe_trusted_differ must
    # be 0: a trusted ring's early land the title may have read), rings by trust, copies in the air.
    ("earlybacks", "core 2 early read-back copies (C2FRAME", re.compile(r"stamps in a core 2 list " + NUM + r", not copied " + NUM
     + r"; copied at the stamping list.s close " + NUM + r" \(" + NUM + r" KB\); at their land " + NUM + r": fresh " + NUM + r", compared only "
     + NUM + r", skipped " + NUM + r" \(not adding up (-?\d+)\); against the presents. copies: the same with new bytes " + NUM
     + r", the same with the bytes before " + NUM + r", differing " + NUM + r", of a trusted ring " + NUM + r"; rings trusted (\d+), learning (\d+), "
     + r"distrusted (\d+); copies in the air (-?\d+)"
     # (C2FRAME round 3: the split after the stamping lists, VICTORY_CORE2_EARLY_SPLIT: on in this window (1/0), host
     # submissions ended there and lists after them in their title submissions, a frame.)
     + r"(?:; split after the stamping lists \(VICTORY_CORE2_EARLY_SPLIT \w+\), on in this window ([01]): submissions ended there " + NUM
     + r", lists after them in their title submissions " + NUM + r")?"),
     ["rbe_stamps", "rbe_not_copied", "rbe_copied", "rbe_copied_kb", "rbe_landed", "rbe_fresh", "rbe_learning", "rbe_skipped", "rbe_bad",
      "rbe_proving", "rbe_unchanged", "rbe_differ", "rbe_trusted_differ", "rbe_rings_trusted", "rbe_rings_learning", "rbe_rings_distrusted",
      "rbe_in_air", "rbe_split_now", "rbe_splits", "rbe_after"]),
    # C2P1: two frames in flight (core2/flights.rs, VICTORY_CORE2_FLIGHTS=2): the throttle's waits a frame (let through
    # ahead of the fence, the fence already there, left to the title's own wait), ms waited; the stage's units, MB and
    # the copy's close and wait for the sends before (ms a frame), staging failures; pool pages held; read-back reads that
    # waited for their land; small copies landed 2+ frames late (G3).
    ("flights", "core 2 two frames in flight (C2P1", re.compile(r"throttle waits " + NUM + r" \(let through ahead of the fence " + NUM
     + r", the fence already there " + NUM + r", left to the title.s own wait " + NUM + r", not the presents. fence " + NUM + r"\), waited "
     + NUM + r" ms; staged: " + NUM + r" epochs, " + NUM + r" units \(" + NUM + r" MB of 4 KiB\), " + NUM + r" writes, " + NUM
     + r" MB by ranges; the copy.s close " + NUM + r" ms, its wait for the sends before " + NUM + r" ms; chunks made " + NUM
     + r", no pool page " + NUM + r", no room " + NUM + r", overlays " + NUM + r"; (?:pool pages held at their free " + NUM + r" a frame, let go "
     + NUM + r", held now (\d+), given in flight (\d+))?; read-back reads that waited for their land " + NUM + r" a frame \(landed in time "
     + NUM + r"\), waited " + NUM + r" ms; small copies landed " + NUM + r" a frame, 2 frames late or more " + NUM + r", most frames late (\d+)"),
     ["p1_waits", "p1_ahead", "p1_at_once", "p1_fell_back", "p1_not_present", "p1_wait_ms", "p1_epochs", "p1_units", "p1_unit_mb", "p1_writes",
      "p1_range_mb", "p1_close_ms", "p1_close_wait_ms", "p1_chunks_made", "p1_no_place", "p1_no_room", "p1_overlays", "p1_held", "p1_released",
      "p1_held_now", "p1_given_in_flight", "p1_rb_waits", "p1_rb_in_time", "p1_rb_wait_ms", "p1_small", "p1_small_late", "p1_small_late_most"]),
    ("cardsplit", "core 2 card split", None, None),  # parsed by cardsplit() (C2C; key=value fields)
    ("submits", "core 2: submissions a frame", None, None),  # parsed by submits() (key=value fields as sq_<key>)
    ("rtlists", "core 2 rt cores: ray-query lists by program as sent", None, None),  # parsed by rtlists() (C2RT round 18; before rtcores: same prefix)
    # C2RT: ray tracing's stage 1 under core 2 (core2/rtcores.rs): passes a frame, card ms a frame (all, by
    # phase), the hooks' and the passes' CPU ms a frame, and the share of the replaced programs' walks on the RT cores.
    ("rtcores", "core 2 rt cores", re.compile(r"stage 1 passes " + NUM + r" a frame.*?: " + NUM + r" ms a frame \(census and extraction " + NUM
                                              + r", BLASes " + NUM + r", TLASes " + NUM + r", probe " + NUM + r";.*?the hooks " + NUM
                                              + r" ms a frame.*?the passes' recording in them " + NUM + r" ms.*?on the RT cores " + NUM + r" %"),
     ["rt_passes", "rt_card_ms", "rt_census_ms", "rt_blas_ms", "rt_tlas_ms", "rt_probe_ms", "rt_hooks_ms", "rt_cpu_ms", "rt_query_pct"]),
    ("rtbuilder", "core 2 rt cores", None, None),  # parsed by rtbuilder(): builder stages against the frame's pass
    ("rtcheck", "rt structures: check", None, None),  # parsed by rtcheck() (C2RT; VICTORY_RT_CHECK=1)
    # C2RT round 7: the vertex buffers the builder's triangle descriptions name (where on the card, first vertex zero).
    ("rtvertex", "core 2 rt vertex buffers", re.compile(r"descriptions (\d+): on a card page (\d+), in the arena with no page (\d+), outside the arena (\d+) .*?"
                                                        r"all zero (\d+), not (\d+), not readable (\d+)"),
     ["rv_descs", "rv_card", "rv_no_page", "rv_outside", "rv_zero", "rv_nonzero", "rv_unread"]),
    # C2RT round 8: format 16's dequantization blocks (32 bytes before the vertex buffer), title against card.
    ("rtblock", "core 2 rt quantized blocks", re.compile(r"checked (\d+); in title memory the scale all zero (\d+), set (\d+), not readable (\d+) .*?"
                                                        r"the same (\d+), the card's all zero (\d+), other bytes (\d+), the card's not readable (\d+), the title's not readable (\d+) .*?"
                                                        r"in the card-read set (\d+); on the page before the vertices' (\d+); the first vertex on the card not the title's (\d+)"),
     ["rb_checked", "rb_scale_zero", "rb_scale", "rb_unread", "rb_same", "rb_card_zero", "rb_other", "rb_card_none", "rb_title_none", "rb_in_set", "rb_page_before", "rb_vertex_differs"]),
    # C2GEO round 7: MS_VS_Transform draws' position boxes and object matrices (VICTORY_CORE2_STRETCH=1).
    # Round 8 (both forms read): headers not decoded, decoded, matrices not decoded (sx_order_other_old: the round 7 form).
    ("stretch", "core 2 stretch census", re.compile(r"(\d+) draws \((\d+) indirect\).*?(\d+) measured(?: DOES NOT ADD UP)?: header unread (\d+), "
                                                   r"(?:header not decoded (\d+) \(order word past 2 (\d+)\), decoded (\d+): )?object extent under 256 (\d+), "
                                                   r"under 4096 (\d+), 4096 and more (\d+); (?:of the decoded, )?world extent 8192 and more (\d+), matrix unread (\d+)"
                                                   r"(?:, matrix not decoded (\d+))?; (?:order word past 2 (\d+); )?the card's copy differs: header (\d+), matrix (\d+)"
                                                   r"(?:, header on no card page \d+; screen \(of the (\d+) decoded matrices\): view unread (\d+), a quarter and more (\d+), "
                                                   r"a quarter and more only through the card's copies (\d+), the view's card copy differs (\d+))?"
                                                   r"(?:; matrices \(of the \d+ decoded headers\): at an entry not the reference's 0x80 (\d+), by an index \(instanced, not measured\) (\d+), "
                                                   r"decoded with the rows' fourth words left out (\d+), not decoded by why: a word read not finite (\d+), an axis outside 1e-6 to 1e6 (\d+), "
                                                   r"the translation past the map (\d+); odd draws (\d+) \(the card's copies widen (\d+), wide though far (\d+), an axis scaled past 16 (\d+)\))?"),
     ["sx_draws", "sx_indirect", "sx_measured", "sx_header_unread", "sx_header_not_decoded", "sx_order_other", "sx_decoded",
      "sx_small", "sx_mid", "sx_huge", "sx_world_huge", "sx_matrix_unread", "sx_matrix_not_decoded", "sx_order_other_old", "sx_card_header", "sx_card_matrix",
      # Round 9: the screen the decoded draws' boxes reach (sx_wide_card_only: wide only through the card's copies).
      "sx_matrices", "sx_view_unread", "sx_wide", "sx_wide_card_only", "sx_card_view",
      # Round 10: matrices at each member's own entry, instanced, decoded only past the unread fourth words, not decoded by why; odd draws by reason.
      "sx_m_other_entry", "sx_m_instanced", "sx_m_w_only", "sx_m_nan", "sx_m_axis", "sx_m_far",
      "sx_odd", "sx_odd_card", "sx_odd_far", "sx_odd_scale"]),
    # C2GEO round 15: as round 14's, with draws measured besides the step's (cb_by_new_stream: a stream's first draw;
    # cb_by_odd_stream: draws of streams found odd, cb_odd_again of them odd again); before round 14's line: same prefix.
    # C2GEO round 18: the named programs' indirect executions (VICTORY_CORE2_XWATCH, core2/xwatch.rs): what the
    # card ran (words read eight presents later), title memory's record against the card's, the record's last writer.
    ("xwatch", "core 2 watched executions (C2GEO round 18", re.compile(
        r"executions (\d+), not copied (\d+), read (\d+), not run (\d+), ran (\d+), no work (\d+), x zero (\d+), counted (\d+), "
        r"count zero (\d+), title zero (\d+), differ (\d+), work (\d+), written same list (\d+), written other list (\d+), "
        r"written compute list (\d+), written earlier (\d+), written none (\d+), page sync put (\d+), lost (\d+), "
        r"dispatches (\d+), dispatch groups (\d+)"),
     ["xw_exec", "xw_not_copied", "xw_read", "xw_not_run", "xw_ran", "xw_no_work", "xw_x_zero", "xw_counted",
      "xw_count_zero", "xw_title_zero", "xw_differ", "xw_work", "xw_w_same", "xw_w_other", "xw_w_compute",
      "xw_w_earlier", "xw_w_none", "xw_cpu_put", "xw_lost", "xw_dispatches", "xw_dispatch_groups"]),
    # C2GEO round 21: top levels with absurd bounds read whole (core2/rtcheck.rs, VICTORY_CORE2_RT_FAR=1): instance
    # nodes read, not read; far bottoms = with a coordinate under 2^100 (the RT cores take it) + only past it; triangles.
    ("rtfar", "core 2 rt check: far levels (C2GEO round 21", re.compile(
        r"read whole (\d+): instance nodes read (\d+), not read (\d+); of the unmasked, of a bottom level whose box reaches past 2\^20 (\d+) = "
        r"with a coordinate under 2\^100 \(one the RT cores take\) (\d+) \+ only at or past 2\^100 or not finite (\d+) \([^)]*\); "
        r"those levels' triangles past 2\^20 the RT cores take (\d+)"),
     ["rf_scans", "rf_read", "rf_unread", "rf_far", "rf_huge", "rf_fill", "rf_triangles"]),
    # C2GEO round 22: a card census's calls weighed by pixel invocations against their first colour target
    # (cardcensus.rs, VICTORY_CARD_CENSUS=1): classes adding up to the calls run, wide (a quarter or more), far wider than before.
    ("ccwide", "card census: the widest calls (C2GEO round 22", re.compile(
        r"of (\d+) calls run \((\d+) not run apart\), into colour targets (\d+) \+ depth only (\d+) \+ compute (\d+) \+ "
        r"target size unknown (\d+) \([^)]*\); a quarter of their first target or more (\d+); far wider than their kind, "
        r"pipeline and targets before (\d+)"),
     ["cw_calls", "cw_not_run", "cw_colour", "cw_depth", "cw_compute", "cw_sizeless", "cw_wide", "cw_odd"]),
    # C2GEO round 19: round 18's line, then the texture view writes through the mask's own title texture, and the
    # card twin moves (core2/aliases.rs, VICTORY_CORE2_CARD_TWINS) recorded into a mask's texture.
    ("watertiles19", "core 2 water tiles (C2GEO rounds 16-19", re.compile(
        r"resolves (\d+), no mask (\d+), reads (\d+), this frame (\d+), frame before (\d+), earlier (\d+), same list (\d+), "
        r"other list (\d+), compute list (\d+), cleared after (\d+), cleared before (\d+), not cleared (\d+), by both (\d+), "
        r"tiling calls (\d+), classify calls (\d+), clears (\d+), indirect (\d+), title zero (\d+), card zero (\d+), differ (\d+), counted (\d+), alias (\d+), "
        r"memory writes (\d+), by shader (\d+), by copy (\d+), by buffer clear (\d+), by value (\d+), by other (\d+), "
        r"memory before (\d+), memory after (\d+), memory none (\d+), host alone (\d+), by page sync (\d+), by texture (\d+), by texture clear (\d+), "
        r"by texture own (\d+), landed (\d+)"),
     ["wt_resolves", "wt_no_mask", "wt_reads", "wt_this_frame", "wt_frame_before", "wt_earlier", "wt_same_list",
      "wt_other_list", "wt_compute_list", "wt_cleared_after", "wt_cleared_before", "wt_not_cleared", "wt_by_both",
      "wt_tiling", "wt_classify", "wt_clears", "wt_indirect", "wt_title_zero", "wt_card_zero", "wt_differ", "wt_counted", "wt_alias",
      "wt_mem_writes", "wt_by_shader", "wt_by_copy", "wt_by_buffer_clear", "wt_by_value", "wt_by_other",
      "wt_mem_before", "wt_mem_after", "wt_mem_none", "wt_host_alone", "wt_by_page_sync", "wt_by_texture", "wt_by_texture_clear",
      "wt_by_texture_own", "wt_landed"]),
    # C2GEO round 18: round 17's line, then texture view writes and clears of title textures over a mask's memory.
    ("watertiles18", "core 2 water tiles (C2GEO rounds 16-18", re.compile(
        r"resolves (\d+), no mask (\d+), reads (\d+), this frame (\d+), frame before (\d+), earlier (\d+), same list (\d+), "
        r"other list (\d+), compute list (\d+), cleared after (\d+), cleared before (\d+), not cleared (\d+), by both (\d+), "
        r"tiling calls (\d+), classify calls (\d+), clears (\d+), indirect (\d+), title zero (\d+), card zero (\d+), differ (\d+), counted (\d+), alias (\d+), "
        r"memory writes (\d+), by shader (\d+), by copy (\d+), by buffer clear (\d+), by value (\d+), by other (\d+), "
        r"memory before (\d+), memory after (\d+), memory none (\d+), host alone (\d+), by page sync (\d+), by texture (\d+), by texture clear (\d+)"),
     ["wt_resolves", "wt_no_mask", "wt_reads", "wt_this_frame", "wt_frame_before", "wt_earlier", "wt_same_list",
      "wt_other_list", "wt_compute_list", "wt_cleared_after", "wt_cleared_before", "wt_not_cleared", "wt_by_both",
      "wt_tiling", "wt_classify", "wt_clears", "wt_indirect", "wt_title_zero", "wt_card_zero", "wt_differ", "wt_counted", "wt_alias",
      "wt_mem_writes", "wt_by_shader", "wt_by_copy", "wt_by_buffer_clear", "wt_by_value", "wt_by_other",
      "wt_mem_before", "wt_mem_after", "wt_mem_none", "wt_host_alone", "wt_by_page_sync", "wt_by_texture", "wt_by_texture_clear"]),
    # C2GEO round 17: round 16's line, then the other writes to a mask's memory by how, the reads by their order
    # against them, the reads whose host texture holds its texels alone, and the page sync's puts.
    ("watertiles17", "core 2 water tiles (C2GEO rounds 16-17", re.compile(
        r"resolves (\d+), no mask (\d+), reads (\d+), this frame (\d+), frame before (\d+), earlier (\d+), same list (\d+), "
        r"other list (\d+), compute list (\d+), cleared after (\d+), cleared before (\d+), not cleared (\d+), by both (\d+), "
        r"tiling calls (\d+), classify calls (\d+), clears (\d+), indirect (\d+), title zero (\d+), card zero (\d+), differ (\d+), counted (\d+), alias (\d+), "
        r"memory writes (\d+), by shader (\d+), by copy (\d+), by buffer clear (\d+), by value (\d+), by other (\d+), "
        r"memory before (\d+), memory after (\d+), memory none (\d+), host alone (\d+), by page sync (\d+)"),
     ["wt_resolves", "wt_no_mask", "wt_reads", "wt_this_frame", "wt_frame_before", "wt_earlier", "wt_same_list",
      "wt_other_list", "wt_compute_list", "wt_cleared_after", "wt_cleared_before", "wt_not_cleared", "wt_by_both",
      "wt_tiling", "wt_classify", "wt_clears", "wt_indirect", "wt_title_zero", "wt_card_zero", "wt_differ", "wt_counted", "wt_alias",
      "wt_mem_writes", "wt_by_shader", "wt_by_copy", "wt_by_buffer_clear", "wt_by_value", "wt_by_other",
      "wt_mem_before", "wt_mem_after", "wt_mem_none", "wt_host_alone", "wt_by_page_sync"]),
    # C2GEO round 16: the tiled water resolve's mask reads (VICTORY_CORE2_WATER_TILES, core2/watertiles.rs).
    ("watertiles","core 2 water tiles (C2GEO round 16", re.compile(
        r"resolves (\d+), no mask (\d+), reads (\d+), this frame (\d+), frame before (\d+), earlier (\d+), same list (\d+), "
        r"other list (\d+), compute list (\d+), cleared after (\d+), cleared before (\d+), not cleared (\d+), by both (\d+), "
        r"tiling calls (\d+), classify calls (\d+), clears (\d+), indirect (\d+), title zero (\d+), card zero (\d+), differ (\d+), counted (\d+), alias (\d+)"),
     ["wt_resolves", "wt_no_mask", "wt_reads", "wt_this_frame", "wt_frame_before", "wt_earlier", "wt_same_list",
      "wt_other_list", "wt_compute_list", "wt_cleared_after", "wt_cleared_before", "wt_not_cleared", "wt_by_both",
      "wt_tiling", "wt_classify", "wt_clears", "wt_indirect", "wt_title_zero", "wt_card_zero", "wt_differ", "wt_counted", "wt_alias"]),
    ("cables15", "core 2 cable census (C2GEO rounds 12-15", re.compile(
        r"(\d+) draws \((\d+) indirect\), (\d+) distinct \((\d+) repeats, (\d+) past the cap\), (\d+) measured \(every (\d+)th distinct, (\d+) not sampled; "
        r"besides, a new stream's first draw (\d+), a draw of a stream found odd (\d+) \(odd again (\d+)\)\): "
        r"records unread (\d+) .*?index buffer not decoded (\d+) .*?stream header not decoded (\d+) .*?vertices unread (\d+) .*?matrix not decoded (\d+) .*?"
        r"decoded (\d+) .*?a part only through the card's copy (\d+) \(index (\d+), stream header (\d+), vertices (\d+), matrix (\d+)\), "
        r"meshlets cut at \d+ (\d+)\); vertices (\d+) \(index reads past the buffer (\d+)\); "
        r"height span under 20 m (\d+), 20-100 m (\d+), 100 m and more (\d+); a vertex past the map or not finite (\d+); the card's copy differs: "
        r"indices (\d+), header (\d+), vertices (\d+), matrix (\d+) \(a part on no card page (\d+)\); odd draws (\d+) \(only through the card's copies (\d+); "
        r"x or y past the map or no float with z in place (\d+)\)"),
     ["cb_draws", "cb_indirect", "cb_distinct", "cb_repeats", "cb_over", "cb_measured", "cb_step", "cb_not_sampled",
      "cb_by_new_stream", "cb_by_odd_stream", "cb_odd_again",
      "cb_records_unread", "cb_index_not_decoded", "cb_header_not_decoded", "cb_vertices_unread", "cb_matrix_not_decoded",
      "cb_decoded", "cb_card_only", "cb_co_index", "cb_co_header", "cb_co_span", "cb_co_matrix", "cb_capped", "cb_vertices", "cb_past",
      "cb_rise_low", "cb_rise_mid", "cb_rise_high", "cb_far", "cb_card_index", "cb_card_header", "cb_card_vertex", "cb_card_matrix",
      "cb_card_none", "cb_odd", "cb_odd_card", "cb_odd_xy"]),
    # C2GEO round 14: as round 13's, with the parts read only through the card's copy (cb_co_*) and odd draws whose
    # furthest vertex has x or y no float and z in place (cb_odd_xy); before round 13's line: same prefix.
    ("cables14", "core 2 cable census (C2GEO rounds 12-14", re.compile(
        r"(\d+) draws \((\d+) indirect\), (\d+) distinct \((\d+) repeats, (\d+) past the cap\), (\d+) measured \(every (\d+)th distinct, (\d+) not sampled\): "
        r"records unread (\d+) .*?index buffer not decoded (\d+) .*?stream header not decoded (\d+) .*?vertices unread (\d+) .*?matrix not decoded (\d+) .*?"
        r"decoded (\d+) .*?a part only through the card's copy (\d+) \(index (\d+), stream header (\d+), vertices (\d+), matrix (\d+)\), "
        r"meshlets cut at \d+ (\d+)\); vertices (\d+) \(index reads past the buffer (\d+)\); "
        r"height span under 20 m (\d+), 20-100 m (\d+), 100 m and more (\d+); a vertex past the map or not finite (\d+); the card's copy differs: "
        r"indices (\d+), header (\d+), vertices (\d+), matrix (\d+) \(a part on no card page (\d+)\); odd draws (\d+) \(only through the card's copies (\d+); "
        r"x or y past the map or no float with z in place (\d+)\)"),
     ["cb_draws", "cb_indirect", "cb_distinct", "cb_repeats", "cb_over", "cb_measured", "cb_step", "cb_not_sampled",
      "cb_records_unread", "cb_index_not_decoded", "cb_header_not_decoded", "cb_vertices_unread", "cb_matrix_not_decoded",
      "cb_decoded", "cb_card_only", "cb_co_index", "cb_co_header", "cb_co_span", "cb_co_matrix", "cb_capped", "cb_vertices", "cb_past",
      "cb_rise_low", "cb_rise_mid", "cb_rise_high", "cb_far", "cb_card_index", "cb_card_header", "cb_card_vertex", "cb_card_matrix",
      "cb_card_none", "cb_odd", "cb_odd_card", "cb_odd_xy"]),
    # C2GEO round 13: the cable census's refusals by reason (adding up to cb_measured), draws sampled over the window
    # (cb_not_sampled), parts read only through the card's copy (cb_card_only); before round 12's line: same prefix.
    ("cables13", "core 2 cable census (C2GEO rounds 12-13", re.compile(
        r"(\d+) draws \((\d+) indirect\), (\d+) distinct \((\d+) repeats, (\d+) past the cap\), (\d+) measured \(every (\d+)th distinct, (\d+) not sampled\): "
        r"records unread (\d+) \(table 0 (\d+), index record not a buffer (\d+), matrix record not a buffer (\d+)\), "
        r"index buffer not decoded (\d+) \(smaller than its header (\d+), header unreadable (\d+), descriptors unreadable (\d+), list unreadable (\d+), "
        r"list wider than 1 MiB (\d+)\), stream header not decoded (\d+) \(unreadable (\d+), stride under 12 (\d+)\), vertices unread (\d+) "
        r"\(span past 4 MiB (\d+), unreadable (\d+)\), matrix not decoded (\d+) \(unreadable (\d+), not a matrix (\d+)\), decoded (\d+) .*?"
        r"a part only through the card's copy (\d+), meshlets cut at \d+ (\d+)\); vertices (\d+) \(index reads past the buffer (\d+)\); "
        r"height span under 20 m (\d+), 20-100 m (\d+), 100 m and more (\d+); a vertex past the map or not finite (\d+); the card's copy differs: "
        r"indices (\d+), header (\d+), vertices (\d+), matrix (\d+) \(a part on no card page (\d+)\); odd draws (\d+) \(only through the card's copies (\d+)\)"),
     ["cb_draws", "cb_indirect", "cb_distinct", "cb_repeats", "cb_over", "cb_measured", "cb_step", "cb_not_sampled",
      "cb_records_unread", "cb_table_zero", "cb_index_record", "cb_matrix_record",
      "cb_index_not_decoded", "cb_ix_small", "cb_ix_header", "cb_ix_desc", "cb_ix_list", "cb_ix_wide",
      "cb_header_not_decoded", "cb_header_unread", "cb_stride", "cb_vertices_unread", "cb_span_wide", "cb_span_unread",
      "cb_matrix_not_decoded", "cb_matrix_unread", "cb_matrix_fault", "cb_decoded", "cb_card_only", "cb_capped", "cb_vertices", "cb_past",
      "cb_rise_low", "cb_rise_mid", "cb_rise_high", "cb_far", "cb_card_index", "cb_card_header", "cb_card_vertex", "cb_card_matrix",
      "cb_card_none", "cb_odd", "cb_odd_card"]),
    # C2GEO round 12: the cables' vertices (VICTORY_CORE2_CABLES=1): every vertex of a draw's meshlets, title and card;
    # height spans by class, vertices past the map, card copies differing, odd draws (cb_odd_card: only through the card's copies).
    ("cables", "core 2 cable census", re.compile(r"(\d+) draws \((\d+) indirect\), (\d+) measured \((\d+) repeats, (\d+) past the cap\): records unread (\d+), "
                                                r"index buffer not decoded (\d+), stream header not decoded (\d+), vertices unread (\d+), matrix not decoded (\d+), "
                                                r"decoded (\d+) .*?vertices (\d+) \(index reads past the buffer (\d+)\); height span under 20 m (\d+), 20-100 m (\d+), "
                                                r"100 m and more (\d+); a vertex past the map or not finite (\d+); the card's copy differs: indices (\d+), header (\d+), "
                                                r"vertices (\d+), matrix (\d+) \(a part on no card page (\d+)\); odd draws (\d+) \(only through the card's copies (\d+)\)"),
     ["cb_draws", "cb_indirect", "cb_measured", "cb_repeats", "cb_over", "cb_records_unread", "cb_index_not_decoded", "cb_header_not_decoded",
      "cb_vertices_unread", "cb_matrix_not_decoded", "cb_decoded", "cb_vertices", "cb_past", "cb_rise_low", "cb_rise_mid", "cb_rise_high", "cb_far",
      "cb_card_index", "cb_card_header", "cb_card_vertex", "cb_card_matrix", "cb_card_none", "cb_odd", "cb_odd_card"]),
    # C2GEO round 11: what named programs read through their tables (VICTORY_CORE2_VIEWS_OF; vo_pick: textures of
    # layout 0 written through unordered access views, laid out by our pick where the console's library picks otherwise).
    ("viewsof", "core 2 views of named programs over", re.compile(r"calls (\d+); entries read (\d+): no table (\d+), unreadable (\d+), textures filled from title memory (\d+), "
                                                                  r"textures the card writes (\d+), texture records showing nothing (\d+), buffers (\d+), other records (\d+) .*?"
                                                                  r"the console's library picks otherwise (\d+); reads told (\d+) \(past the cap (\d+)\)"),
     ["vo_calls", "vo_entries", "vo_no_table", "vo_unreadable", "vo_filled", "vo_card", "vo_nothing", "vo_buffers", "vo_other", "vo_pick", "vo_told", "vo_more"]),
    # C2RT round 9: the index buffers' first and last triangles as LeafRehydration reads them, title against card.
    ("rtindex", "core 2 rt index buffers", re.compile(r"triangles (\d+) \(of the packed form 53 (\d+)\); the card's indices the title's (\d+), not (\d+), the card's not readable (\d+), the title's not readable (\d+) .*?"
                                                     r"three the same in title memory (\d+), on the card (\d+); the title's past the vertex count (\d+); read past what the read set is given (\d+)"),
     ["ri_triangles", "ri_packed", "ri_same", "ri_differ", "ri_card_none", "ri_title_none", "ri_title_one", "ri_card_one", "ri_past_vertices", "ri_past_given"]),
    # C2RT rounds 10-11: probe samples of static levels: the aimed leaf in title memory against the card, who named the level
    # (rsl_by_leaves: the leaf program at any frame since round 11; the last namer before), and the leaf program's dispatch of it
    # (rsl_dispatch*: its destination the level; its source window title against card; its constants).
    ("rtstatic", "core 2 rt static leaves", re.compile(r"samples (\d+); the card's leaf now the sampled one (\d+); title memory the card's (\d+), not (\d+), the card's not readable (\d+), the title's not readable (\d+) .*?"
                                                      r"the card's three vertices all zero (\d+); named by a builder stage by its address (\d+), by its allocation (\d+), not (\d+) .*?(?:last )?by the leaf program (?:at any frame )?(\d+)"
                                                      r"(?:; the leaf dispatch's destination the bottom level (\d+), below it (\d+), none (\d+) .*?the leaf past the dispatch's count (\d+); "
                                                      r"the source window the card's against the title's now: the same (\d+), not (\d+), the card's not readable (\d+), the title's not readable (\d+) .*?"
                                                      r"title memory's window changed since the dispatch (\d+), all zero at it (\d+); the transform on (\d+), its constants no plain floats (\d+)"
                                                      # (round 12: the level's leaf dispatch a repeat to its destination; leaf dispatches recorded)
                                                      r"(?:; the level's leaf dispatch the only one (\d+), again in one frame (\d+), again frames apart (\d+) .*?"
                                                      r"window changed between the last two (\d+); the card's three vertices all zero where the only one (\d+), where repeated (\d+); "
                                                      r"leaf dispatches recorded (\d+), to a destination recorded before (\d+), in its frame (\d+)"
                                                      # (round 13: the header as the title tests it before rehydrating, through its CPU window)
                                                      r"(?:; the destination's header as the title tests it before rehydrating \(its CPU window\) packed (\d+), unpacked (\d+), not readable (\d+) .*?"
                                                      r"of the repeats the card's header unpacked (\d+), of them the title's still packed (\d+))?)?)?"),
     ["rsl_samples", "rsl_as_sampled", "rsl_same", "rsl_differ", "rsl_card_none", "rsl_title_none", "rsl_card_zero", "rsl_named", "rsl_named_allocation", "rsl_not_named", "rsl_by_leaves",
      "rsl_dispatch", "rsl_dispatch_below", "rsl_no_dispatch", "rsl_past_count", "rsl_src_same", "rsl_src_differ", "rsl_src_card_none", "rsl_src_title_none",
      "rsl_src_changed", "rsl_src_zero_then", "rsl_transform", "rsl_const_odd",
      "rsl_once", "rsl_again_frame", "rsl_again_later", "rsl_again_changed", "rsl_zero_once", "rsl_zero_again", "ld_recorded", "ld_repeat", "ld_repeat_frame",
      "ld_title_packed", "ld_title_unpacked", "ld_title_none", "ld_again_card_unpacked", "ld_again_title_still"]),
    ("rtprobe", "rt structures: probe", None, None),  # parsed by rtprobe() (VICTORY_RT_RAYS)
    ("rtchanges", "rt structures: instances against the pass before", None, None),  # parsed by rtchanges() (C2RT round 15)
    ("rttlases", "rt structures: TLASes against the title's top levels", None, None),  # parsed by rttlases() (C2RT round 18)
    ("rtstray", "rt structures: stray triangles", None, None),  # parsed by rtstray() (C2RT round 19)
    ("rtchurn", "rt structures: churn", None, None),  # parsed by rtchurn() (C2RT round 23)
    ("leafinputs", "core 2 rt static leaves from their inputs", None, None),
    ("uploads", "core 2 lists' uploads at the title's reset", None, None),  # parsed by uploads() (C2RT round 17)  # parsed by leafinputs() (C2RT round 15)
    ("recording", "core 2 recording per frame (title threads)", None, None),  # parsed by recording() (C2REC)
    ("joins", "core 2 indirect joins per frame", None, None),  # parsed by joins() (C2REC)
    ("cmdpool", "core 2 the title's command memory at its sleeps", None, None),  # parsed by cmdpool() (C2REC)
    ("waits", "core 2 barrier waits per frame (C2CH)", None, None),  # parsed by waits() (C2CH)
    ("callparts", "core 2 list-call parts per frame", None, None),  # parsed by callparts() (C2CH: dispatches' ray-tracing names)
    ("guard", "core 2 lifetimes and bounds (CRASH5)", re.compile(r"lists let go before the card ran them " + NUM + r" .*?let go after the card ran it " + NUM + r" .*?kept to it " + NUM
                                                                       + r"(?:.*?read as its own type now: typed buffer " + NUM + ", texture UAV " + NUM + ", texture SRV not 2D " + NUM + ")?"
                                                                       + r"(?:.*?CRASH7 detiling: buffers replaced while the card used them, held " + NUM + ", jobs cut to their footprint " + NUM
                                                                       + ", reads kept to their arena buffer " + NUM + ", textures refused " + NUM + ")?"),
     ["gd_early", "gd_deferred", "gd_clamped", "gd_null_typed", "gd_null_uav", "gd_null_dim",
      "gd_held", "gd_rows", "gd_source", "gd_refused"]),  # CRASH5, CRASH6, CRASH7: core2/guard.rs
    # (C2PACE round 5: the patched executions by kind, optional for older lines.)
    ("indirect", "core 2 indirect per frame:", re.compile(r"patched in [\d.]+ passes \(" + NUM + " of them joined"
                                                          r"(?:.*?mesh executions " + NUM + " of up to " + NUM + r" records \(" + NUM
                                                          + r" an execution\), dispatches in pieces " + NUM + ", their signature setting the group base word " + NUM + ")?"),
     ["ind_joined", "ind_meshes", "ind_mesh_records", "ind_records_each", "ind_pieces", "ind_pieces_base"]),
    ("bursts", "core 2 the subrenders' bursts (C2PACE round 5", None, None),  # parsed by bursts() (C2PACE round 5)
    ("meters", "picture meters (C2METER", None, None),  # parsed by meters() (C2METER; on by default since C2METER round 2; mt_*)
    ("pixelwatch", "(C2METER, VICTORY_PIXEL_WATCH)", None, None),  # parsed by pixelwatch() (C2METER; pw_*)
    # (C3BENCH: core 3's (larp's) lines, every 5 s: the frame line (larp-gpu host.rs) and the times
    # between the swap chain's presents (frame generation's included).)
    ("larp", " ms/frame (", LARP_FRAME, ["fps", "frame_ms", "prep_ms", "copy_ms", "copy_mb", "gpu_ms", "back_ms", "back_mb",
                                         "draws", "dropped", "being_made", "indirect", "left_out"]),
    ("presents", "times between presents over ", LARP_PRESENTS, ["pr_n", "pr_min", "pr_med", "pr_p95", "pr_p99", "pr_max",
                                                                 "pr_chg_med", "pr_chg_p95", "pr_chg_max"]),
]

# core 2's card split (core2/gputime.rs, C2C): its key=value fields as cs_<key>, and these derived:
# cs_ours_lists (our own lists: detile, read-back, picture, lander, ms a frame), cs_ours_in_est (our
# passes inside the title's lists: their share of the detail frames' lists times the title lists' ms a
# frame), cs_ours_est (both), cs_barriers_est and cs_calls_est (the title's barriers, and its calls with
# the stretches of no call, the same way).
OURS_IN = ["patch", "alias", "planes", "ambient", "rest", "rt"]
CALL_KINDS = ["draw", "mesh", "dispatch", "xdraw", "xmesh", "xdispatch", "xarray"]
PER_CALL = [("lt1", "under 1 us"), ("1to3", "1-3 us"), ("3to10", "3-10 us"), ("10to30", "10-30 us"),
            ("30to100", "30-100 us"), ("ge100", "100 us or more")]
SUMMARY_CS = ["cs_busy", "cs_gaps", "cs_waiting", "cs_title", "cs_title_compute", "cs_ours_est", "cs_calls_est", "cs_overlap",
              "cs_check_failed", "sq_submissions", "sq_compute_submissions", "sq_cross_waits", "sq_direct_needed",
              "cs_put_ge30", "cs_put_20to30", "cs_put_10to20", "cs_put_5to10", "cs_put_lt5", "cs_put_unknown", "cs_sent_early",
              "sq_held", "sq_held_for_values"]
# C2CH: early sends by turns (VICTORY_CORE2_EARLY=turns): the judged windows' medians by turn.
EARLY_KEYS = ["frame_med", "R_med", "s_med", "chain_med", "wait_mean", "pass_med", "pass_mean", "sends_med", "cardfin_med", "card_med",
              "fin_med", "cs_busy", "cs_waiting", "cs_sent_early", "cs_put_ge30", "cs_put_20to30", "cs_put_10to20", "cs_put_5to10",
              "cs_put_lt5"]


# C2CH: passes before the present by turns (VICTORY_CORE2_PRE_PASS=turns): the frame split's keys.
PRE_KEYS = ["frame_med", "R_med", "chain_med", "wait_mean", "wait_behind", "pass_med", "pass_mean", "sends_med", "card_med",
            "fin_med", "p95", "present_pass_ms", "pre_passes", "pre_ms", "tail_skipped", "tail_faulted"]


# C2REC: joined indirect executions by turns (VICTORY_CORE2_JOIN=turns): the frame split's keys.
JOIN_KEYS = ["frame_med", "R_med", "s_med", "chain_med", "fin_med", "p95"]
# C2REC: shared root signatures by turns (VICTORY_CORE2_SHARED_ROOTS=turns): the frame split's keys
# and the recording line's host calls (both lines carry sr= / sr_judged=).
SR_KEYS = JOIN_KEYS + ["host_pipelines", "host_root_signatures", "host_constants", "host_stale", "host_sampler_tables", "host_execute"]
# C2CH: the pass's fixed cost by turns (VICTORY_CORE2_HOT_EARLY / TEX_PARTIAL / TEX_LISTS=turns): the
# frame split's keys and the time line's (both lines carry cut= / cut_judged=).
CUT_KEYS = ["frame_med", "R_med", "chain_med", "wait_mean", "pass_med", "pass_mean", "sends_med", "card_med", "fin_med", "p95",
            # (C2PACE round 18: the card's part apart.)
            "cp_holds", "cp_running", "cp_idle", "cp_fin_before", "cp_waking", "cp_untimed", "cp_bad",
            "sync_ms", "watch_ms", "guards_ms", "diffs_ms", "diff_pages", "textures_ms", "d_after_ms", "d_busy_ms", "d_copy_ms",
            "d_post_ms", "d_early", "d_hot", "d_hot_undiffed", "tex_jobs", "tex_recorded", "tex_skipped", "head_ms", "head_record_ms",
            "head_lists",
            # (C2PACE round 11: VICTORY_CORE2_KEEP_SMALL=turns; the time line's and the card memory line's
            # windows carry cut= too: the refits, their time, the textures' thread, the guards.)
            "tx_ahead_wait_ms", "cm_refit_made", "cm_refit_ms", "cm_grown", "cm_shrunk", "cm_shrunk_slots", "cm_shrunk_map",
            "cm_regrown", "cm_kept_small", "cm_kept_small_mb", "cm_keep_refused", "cm_capped", "cm_used_mb", "cm_over",
            # (C2PACE round 12: copies a slot shows levels of the mapping dropped, of them kept whole.)
            "cm_shown_dropped", "cm_shown_dropped_kept",
            # (C2PACE round 12: VICTORY_CORE2_RT_REACH_WIDE=turns: the read set applied, pages in it and outside.)
            "set_applied_pct", "set_whole_pct", "set_in", "set_out", "set_out_unbounded",
            # (C2PACE round 13: VICTORY_CORE2_HEAP_HOLDS=turns: the read set's and the reach census's
            # lines carry cut= too: the passes by why, the heap's answers, ray tracing's by them.)
            "whole_passes", "whole_by_rt", "whole_by_other", "whole_by_both", "rc_unbounded", "rc_heap_asked", "rc_heap_begins",
            "rc_heap_holds", "rc_heap_none", "rc_heap_refused_notag", "rc_heap_refused_free", "rc_heap_refused_over",
            "rc_heap_refused_slab", "rc_heap_refused_unreadable", "rc_heap_refused_tag", "rc_rt_heap_begins", "rc_rt_heap_holds",
            "rc_rt_heap_none",
            # (C2PACE round 15: the dispatches' recording time; the heap query's time and walks.)
            "dispatch_ms", "rc_heap_ms", "rc_heap_lately", "rc_heap_walked", "rc_heap_words", "rc_heap_queries",
            # (C2PACE round 16: VICTORY_CORE2_WRITTEN_EXACT=turns: the textures the written tiles and bytes
            # meet, those marked by them, the refit's, the heads' textures, the textures' time.)
            "tl_written", "mk_written", "we_tile_met", "we_bytes_met", "we_outside", "rf_sent", "rf_written_only", "dt_n", "dt_mb",
            "dt_again", "tex_detiled", "tx_pass_ms", "tx_refits_ms", "tx_head_ms", "chain_mean", "card_mean", "held_mean",
            # (C2PACE round 17: VICTORY_CORE2_AWAY_WAITS=turns: the heads' textures by slot, the away ones held.)
            "dt_away", "dt_shown", "dt_again_shown", "aw_idle", "aw_held", "aw_woken", "aw_dropped", "aw_waiting"]


def early_turns(recs, switch: str = "early", title: str = "early sends", env: str = "VICTORY_CORE2_EARLY",
                keys: list[str] = EARLY_KEYS) -> list[str]:
    """C2CH: the frame split's and card split's windows judged under each turn of early sends
    (their own early= / early_judged= fields), medians by turn: the in-run A/B. C2REC: the same for
    another switch's fields (join= / join_judged=)."""
    by: dict[int, dict[str, list[float]]] = {}
    for _t, _n, d in recs:
        on = d.get(switch, d.get("cs_" + switch))
        judged = d.get(switch + "_judged", d.get("cs_" + switch + "_judged"))
        if on is None or not judged:
            continue
        g = by.setdefault(int(on), {})
        for k in keys:
            if k in d:
                g.setdefault(k, []).append(d[k])
    if len(by) < 2:
        return []
    out = [f"{title} by turn (judged windows; {env}=turns): key, off median [n], on median [n]"]
    for k in keys:
        a, b = by.get(0, {}).get(k), by.get(1, {}).get(k)
        if a or b:
            fa = f"{statistics.median(a):.4g} [{len(a)}]" if a else "-"
            fb = f"{statistics.median(b):.4g} [{len(b)}]" if b else "-"
            out.append(f"  {k:<16} {fa:>16} {fb:>16}")
    return out


# C2CH: what the host barriers in the title's lists wait for (core2/barriers.rs `waits`): bw_calls,
# bw_all (waiting for all: the card drains); per origin bw_<origin> and bw_<origin>_all/_wide/_narrow;
# the title's pipeline syncs by class at the top (bw_top_<class>) and bottom (bw_bot_<class>); legacy
# kinds (bw_l_buffer, bw_l_texture, bw_l_uav, bw_l_alias, bw_l_ours); bw_bad must be 0 (the self-check).
WAIT_ORIGINS = {"ours": "ours", "title legacy": "legacy", "title groups": "groups", "title pipeline syncs": "sync",
                "fix-ups at binds": "bind", "rest at list ends": "rest", "patch passes": "patch"}
WAIT_CLASSES = {"cache work only": "cache", "compute's partial flush": "cs", "graphics' partial flush": "gfx", "idle": "idle",
                "DMA sync": "dma"}


def waits(msg: str) -> dict:
    out = {}
    m = re.search(r"host barrier calls " + NUM + ", waiting for all " + NUM, msg)
    if not m:
        return out
    out["bw_calls"], out["bw_all"] = float(m.group(1)), float(m.group(2))
    for name, key in WAIT_ORIGINS.items():
        m = re.search(re.escape(name) + " " + NUM + r" \(all " + NUM + ", wide " + NUM + ", narrow " + NUM + ", none " + NUM, msg)
        if m:
            out[f"bw_{key}"] = float(m.group(1))
            for i, w in enumerate(["all", "wide", "narrow"]):
                out[f"bw_{key}_{w}"] = float(m.group(2 + i))
    for at, part in (("top", r"at the top: ([^;]*)"), ("bot", r"at the bottom: ([^;]*)")):
        m = re.search(part, msg)
        if m:
            for name, key in WAIT_CLASSES.items():
                v = re.search(re.escape(name) + " " + NUM, m.group(1))
                if v:
                    out[f"bw_{at}_{key}"] = float(v.group(1))
    m = re.search(r"buffer transitions " + NUM + ", texture transitions " + NUM + ", unordered access " + NUM + ", aliasing " + NUM
                  + "; our legacy transitions outside batches " + NUM, msg)
    if m:
        for i, k in enumerate(["buffer", "texture", "uav", "alias", "ours"]):
            out[f"bw_l_{k}"] = float(m.group(1 + i))
    m = re.search(r"origins not adding up to the barriers line's calls (\d+)", msg)
    if m:
        out["bw_bad"] = float(m.group(1))
    return out


def submits(msg: str) -> dict:
    """core 2's submissions line (core2/queue.rs): its key=value fields as sq_<key> (C2C's compute
    queue: compute_submissions, compute_lists, cross_waits, joins, direct_needed)."""
    return {"sq_" + k: float(v) for k, v in re.findall(r"(?:^| )(\w+)=(-?[\d.]+)", msg)}


def meters(msg: str) -> dict:
    """The picture meters' 5 s line (crate::meters, C2METER): its mt_* fields (medians of the
    window's samples; *_max the window's worst), and samples as mt_samples. The worst boxes are
    text: read by meters_worst()."""
    out = {k: float(v) for k, v in re.findall(r"(?:^| )(mt_\w+)=(-?[\d.]+)(?=[ ;]|$)", msg)}
    m = re.search(r"samples=(\d+)", msg)
    if m:
        out["mt_samples"] = float(m.group(1))
    return out


def pixelwatch(msg: str) -> dict:
    """A pixel watch's head line (core2/pixelwatch.rs, C2METER): one watch, its passes and calls
    watched, copies, changes, its host time (ms), whether it is a follow-up and whether the card
    had finished the frame."""
    out = {"pw_watches": 1.0}
    for key, rx in (("pw_passes", r"passes (\d+)"), ("pw_calls", r"calls watched (\d+)"), ("pw_copies", r"copies (\d+)"),
                    ("pw_changes", r"changes (\d+);"), ("pw_host_ms", r"host time in the watch ([\d.]+) ms")):
        m = re.search(rx, msg)
        if m:
            out[key] = float(m.group(1))
    out["pw_follow"] = 1.0 if "follow-up of watch" in msg else 0.0
    out["pw_unfinished"] = 1.0 if "HAD NOT FINISHED" in msg else 0.0
    return out


def meters_worst(run: "Run", w: int, n: int = 3) -> list[str]:
    """The picture meters over the world: medians, and the worst windows by dark area, white area,
    streaks and (lowest) detail, with their times and boxes; the pixel watches' who lines."""
    rows = []
    for t, _lvl, _tgt, msg in run.lines:
        if t < w or "picture meters (C2METER" not in msg:
            continue
        d = meters(msg)
        boxes = dict(re.findall(r"(dark_box_worst|white_box_worst|colour_box_worst)=(\S+)", msg))
        ninths = re.search(r"detail_ninths=(\S+)", msg)
        rows.append((t, d, boxes, ninths.group(1) if ninths else "-"))
    if not rows:
        return ["picture meters: no line (VICTORY_METERS=0, or a build before C2METER round 2 without VICTORY_METERS=1)"]
    med = lambda k: statistics.median([d[k] for _t, d, _b, _n in rows if k in d] or [0.0])  # noqa: E731
    out = [f"picture meters over {len(rows)} windows (medians): dark {med('mt_dark_pct'):.2f}% (largest area {med('mt_dark_area_pct'):.2f}%), "
           f"white {med('mt_white_pct'):.2f}% (largest area {med('mt_white_area_pct'):.2f}%), luma p5/p50/p95 {med('mt_l5'):.1f}/{med('mt_l50'):.1f}/{med('mt_l95'):.1f}, "
           f"contrast {med('mt_contrast'):.2f}, detail {med('mt_detail_mean'):.1f} (top/mid/low {med('mt_detail_top'):.1f}/{med('mt_detail_mid'):.1f}/{med('mt_detail_low'):.1f}), "
           f"streak {med('mt_streak'):.2f}, NaN/Inf {sum(d.get('mt_nan', 0) for _t, d, _b, _n in rows):.0f} in all, measure {med('mt_measure_us'):.0f} us a sample"]
    def worst(key, label, box=None, low=False):
        ranked = sorted(rows, key=lambda r: r[1].get(key, 0.0), reverse=not low)[:n]
        parts = [f"{t}s {d.get(key, 0):.2f}" + (f" box {b.get(box, '-')}" if box else "") + ("" if box else f" ninths {ni}") for t, d, b, ni in ranked]
        out.append(f"  worst by {label}: " + "; ".join(parts))
    worst("mt_dark_area_max", "dark area % (box l-r,t-b %)", "dark_box_worst")
    worst("mt_white_area_max", "white area %", "white_box_worst")
    if any("mt_colour_area_max" in d for _t, d, _b, _n in rows):
        worst("mt_colour_area_max", "colour area % (C2PIC)", "colour_box_worst")
    worst("mt_streak_max", "streak score")
    worst("mt_detail_mean", "lowest detail", low=True)
    watches = [(t, msg) for t, _l, _g, msg in run.lines if t >= w and "pixel watch" in msg and "who made it dark" in msg]
    heads = [d for t, n_, d in run.records if n_ == "pixelwatch" and t >= w]
    host = [d.get("pw_host_ms", 0.0) for d in heads]
    out.append(f"pixel watches: {len(heads)} ({sum(d.get('pw_follow', 0) for d in heads):.0f} follow-ups, "
               f"{sum(d.get('pw_unfinished', 0) for d in heads):.0f} read before the card finished; host time median "
               f"{statistics.median(host or [0.0]):.1f} ms, max {max(host or [0.0]):.1f} ms); who lines:"
               if heads else "pixel watches: none (VICTORY_PIXEL_WATCH=1 not set)")
    out += [f"  {t}s {msg[msg.index('pixel watch'):]}" for t, msg in watches[:6]]
    named = [(t, msg) for t, _l, _g, msg in run.lines if t >= w and "pixel watch" in msg and "made dark by #" in msg and "(call " in msg]
    out += [f"  named to a call: {t}s {msg[msg.index('pixel watch'):]}" for t, msg in named[:4]]
    # (C2PIC) the meters' watches' traces: their heads, then the working textures they name.
    traces = [(t, msg) for t, _l, _g, msg in run.lines if t >= w and "pixel watch" in msg and " trace " in msg]
    if traces:
        heads_t = [x for x in traces if "trace (" in x[1]]
        found = [x for x in heads_t if "shows no" not in x[1]]
        out.append(f"pixel watch traces: {len(heads_t)} meters' watches, {len(found)} saw the fault; their lines:")
        out += [f"  {t}s {msg[msg.index('pixel watch'):]}" for t, msg in traces[:12]]
    return out


def few(c: dict) -> dict:
    """The card split's and submissions' many fields: those of SUMMARY_CS here, all in `card`."""
    return {k: v for k, v in c.items() if not k.startswith(("cs_", "sq_")) or k in SUMMARY_CS}


def cardsplit(msg: str) -> dict:
    out = {"cs_" + k: float(v) for k, v in re.findall(r" (\w+)=(-?[\d.]+)", msg)}
    if "cs_busy" not in out:
        return {}
    g = lambda k: out.get("cs_" + k, 0.0)  # noqa: E731
    out["cs_ours_lists"] = g("detile") + g("readback") + g("picture") + g("lander")
    if g("detail") > 0 and g("d_title") > 0:
        share = lambda keys: sum(g("d_" + k) for k in keys) / g("d_title")  # noqa: E731
        out["cs_ours_in_est"] = share(OURS_IN) * g("title")
        out["cs_barriers_est"] = share(["barriers"]) * g("title")
        out["cs_calls_est"] = share(CALL_KINDS + ["uncalled"]) * g("title")
        out["cs_ours_est"] = out["cs_ours_lists"] + out["cs_ours_in_est"]
    return out


def split(msg: str) -> dict:
    out = {}
    pats = {
        "frames": r"(\d+) frames of median",
        "frame_med": r"frames of median " + NUM + " ms",
        "frame_mean": r"frames of median [\d.]+ ms \(mean " + NUM + r"\)",
        # (C2K follow-up: by rank in the window; not in logs before cbde62f.)
        "p95": r"frames of median [\d.]+ ms \(mean [\d.]+\), p95 " + NUM,
        "p99": r"\), p95 [\d.]+, p99 " + NUM,
        "longest": r", p99 [\d.]+, the longest " + NUM,
        # (C2PACE round 21: frames over 33.3 ms in the window.)
        "over33": r", the longest [\d.]+, over 33\.3 ms (\d+)",
        "R_med": r"own part R \([^)]*\) median " + NUM,
        "s_med": r"wait for the frame before s median " + NUM,
        # (C2PACE round 30: with two flights, frames whose wait ended at the throttle's let-through, not the set.)
        "s_through": r"(\d+) frames whose wait ended when the throttle let it through",
        "chain_med": r"chain C \([^)]*\) median " + NUM,
        "chain_mean": r"chain C \([^)]*\) median [\d.]+ \(mean " + NUM + r"\)",
        "wait_med": r"waiting for its pass to begin " + NUM,
        "wait_mean": r"waiting for its pass to begin [\d.]+ \(" + NUM + r"\)",
        "pass_med": r"the pass " + NUM + r" \(",
        "pass_mean": r"the pass [\d.]+ \(" + NUM + r"\)",
        "sends_med": r"the sends before it \([^)]*\) " + NUM,
        "cardfin_med": r"and the finisher " + NUM,
        # (C2CH: the card's run and the finisher's work before the set apart; the parts' check.)
        "card_med": r"the card's until the finisher took it " + NUM,
        "fin_med": r"the finisher's work before the set " + NUM,
        "fin_mean": r"the finisher's work before the set [\d.]+ \(" + NUM + r"\)",
        # (C2PACE round 8: the parts' means, and the set the pacer held for its picture.)
        "R_mean": r"own part R \([^)]*\) median [\d.]+ \(mean " + NUM,
        "sends_mean": r"the sends before it \([^)]*\) [\d.]+ \(" + NUM,
        "card_mean": r"the card's until the finisher took it [\d.]+ \(" + NUM,
        "held_med": r"held for its picture by the pacer \(C2PACE round 8\) " + NUM,
        "held_mean": r"held for its picture by the pacer \(C2PACE round 8\) [\d.]+ \(" + NUM,
        "held_n": r"held for its picture by the pacer \(C2PACE round 8\) [\d.]+ \([\d.]+\) in " + NUM,
        "chain_not_adding": r"chains whose parts do not add up to C " + NUM,
        # (C2PACE round 18: the card's part apart, means ms a chain; and its self-check.)
        "cp_holds": r"the card's part apart \([^)]*\): held in the title queues' holds " + NUM,
        "cp_running": r"the card's part apart \([^)]*\): [^;]*?the card running our stamped work " + NUM,
        "cp_idle": r"the card's part apart \([^)]*\): [^;]*?the card idle " + NUM,
        "cp_fin_before": r"the card's part apart \([^)]*\): [^;]*?the finisher still in its look before " + NUM,
        "cp_waking": r"the card's part apart \([^)]*\): [^;]*?the finisher waking " + NUM,
        "cp_untimed": r"the card's part apart \([^)]*\): [^;]*?, not timed " + NUM,
        "cp_untimed_n": r"the card's part apart \([^)]*\): [^;]*?not timed in " + NUM,
        "cp_bad": r"card parts not adding up " + NUM,
        # (C2CH: the wait's mean by kind, ms a chain; and their self-check.)
        "wait_along": r"\(taken along\) " + NUM,
        "wait_behind": r"waiting for a pass to begin " + NUM + r" in",
        "wait_kinds_bad": r"kinds not adding up to the wait " + NUM,
        # (C2PACE round 6: the wait's mean by its size, ms a chain, and the chains of each.)
        "wait_lt2": r"the wait by its size \([^)]*\): under 2 ms " + NUM,
        "wait_2to10": r"the wait by its size \([^)]*\): [^;]*?2-10 ms " + NUM,
        "wait_ge10": r"the wait by its size \([^)]*\): [^;]*?10 ms or more " + NUM,
        "wait_ge10_n": r"the wait by its size \([^)]*\): [^;]*?10 ms or more [\d.]+ in " + NUM,
        # (C2CH: the wait for a pass to begin by what the sync thread did; and its self-check.)
        "wait_behind_idle": r"when the token was put \(ms a chain\): [^;]*?nothing \(waiting for the line\) " + NUM,
        "wait_behind_present": r"when the token was put \(ms a chain\): [^;]*?the present's pass " + NUM,
        "wait_behind_cpu": r"when the token was put \(ms a chain\): [^;]*?a pass begun by a CPU wait or look " + NUM,
        "wait_behind_mid": r"when the token was put \(ms a chain\): [^;]*?a mid-frame pass " + NUM,
        "wait_behind_pre": r"when the token was put \(ms a chain\): [^;]*?a pass before the present " + NUM,
        "wait_behind_other": r"when the token was put \(ms a chain\): [^;]*?another pass " + NUM,
        "wait_behind_late": r"when the token was put \(ms a chain\): [^;]*?the late work after a pass's sends " + NUM,
        "wait_behind_hand": r"when the token was put \(ms a chain\): [^;]*?handing a pass to the submit thread " + NUM,
        # (C2PACE round 8: the sync thread looking at held queues, apart from waiting for the line.)
        "wait_behind_look": r"when the token was put \(ms a chain\): [^;]*?looking at held queues \(no pass\) " + NUM,
        "wait_doing_bad": r"doings not adding up to the wait " + NUM,
        "early": r" early=" + NUM,
        "early_judged": r" early_judged=" + NUM,
        # (C2REC: joined indirect executions' turns.)
        "join": r" join=" + NUM,
        "pre": r" pre=" + NUM,
        "pre_judged": r" pre_judged=" + NUM,
        "join_judged": r" join_judged=" + NUM,
        # (C2REC: shared root signatures' turns.)
        "sr": r" sr=" + NUM,
        "sr_judged": r" sr_judged=" + NUM,
        # (C2CH: the pass's fixed cost's turns.)
        "cut": r" cut=" + NUM,
        "cut_judged": r" cut_judged=" + NUM,
    }
    for k, p in pats.items():
        m = re.search(p, msg)
        if m:
            out[k] = float(m.group(1))
    return out


def timing(msg: str) -> dict:
    out = {}
    m = re.search(r"frame " + NUM + r"; ours " + NUM, msg)
    if m:
        out["t_frame"], out["ours"] = float(m.group(1)), float(m.group(2))
    m = re.search(r"page sync \([^)]*\) " + NUM + r" at " + NUM + r" points \(write watch " + NUM + r", guards " + NUM
                  + r", page diffs " + NUM + r" over (\d+) pages.*?textures " + NUM + r"\)", msg)
    if m:
        for k, v in zip(["sync_ms", "sync_points", "watch_ms", "guards_ms", "diffs_ms", "diff_pages", "textures_ms"], m.groups()):
            out[k] = float(v)
    m = re.search(r"list calls " + NUM, msg)
    if m:
        out["list_calls_ms"] = float(m.group(1))
    # (C2RS: synced passes that put every write with the card-read set applied; not before C2RS.)
    m = re.search(r"not applied at " + NUM + r"% of the synced passes to put every write", msg)
    if m:
        out["set_whole_pct"] = float(m.group(1))
    # (C2PACE round 12: the set applied at what share of the synced passes, and the write-watched pages
    # found written a pass in it and outside it; of those outside, the ones in allocations ray tracing
    # named with no bound, the reason it is not applied: VICTORY_CORE2_RT_REACH_MB.)
    m = re.search(r"READ_SET: applied at " + NUM + r"% of the synced passes\): of the write-watched pages found written " + NUM
                  + r" in it \(" + NUM + r" put something\) and " + NUM + r" outside it", msg)
    if m:
        out["set_applied_pct"], out["set_in"], out["set_out"] = float(m.group(1)), float(m.group(2)), float(m.group(4))
    m = re.search(r"of those outside, in allocations ray tracing named with no bound " + NUM, msg)
    if m:
        out["set_out_unbounded"] = float(m.group(1))
    for k, p in {"draws": r"draws [\d.]+ in (\d+)", "dispatches": r"dispatches [\d.]+ in (\d+)",
                 "indirect": r"indirect executions [\d.]+ in (\d+)",
                 # (C2PACE round 15: the dispatches' recording time a frame: ray tracing's gives in it,
                 # check15's HEAP_HOLDS on-turns 63-630 ms against 4-17.)
                 "dispatch_ms": r"\(draws [\d.]+ in \d+, dispatches ([\d.]+) in"}.items():
        m = re.search(p, msg)
        if m:
            out[k] = float(m.group(1))
    # (C2CH: the present pass's parts, and the token issued before the picture's copy.)
    m = re.search(r"passes begun by the present: each [\d.]+ a frame, " + NUM + r" ms to sync", msg)
    if m:
        out["present_pass_ms"] = float(m.group(1))
    m = re.search(r"issued before its picture's copy \(C2CH, VICTORY_CORE2_TOKEN_FIRST\) " + NUM, msg)
    if m:
        out["token_first"] = float(m.group(1))
    # (C2PACE round 30: the submit thread's present, ms a pass: the read-backs retiled; p1fixa/b 23.3 with
    # VICTORY_CORE2_BACK_COPY off, check41 0.41.)
    m = re.search(r"presents: read-backs retiled " + NUM, msg)
    if m:
        out["retile_ms"] = float(m.group(1))
    # (C2PACE round 6: how long after a present was put the present's pass began, mean and longest.)
    m = re.search(r"the present's pass began " + NUM + r" ms after the present was put \(C2PACE round 6; mean of \d+, the longest " + NUM, msg)
    if m:
        out["present_lag_ms"], out["present_lag_most"] = float(m.group(1)), float(m.group(2))
    # (C2PACE round 8: the pages open at the pass by why, and those that put something.)
    m = re.search(r"the pages open at the pass by why \(C2PACE round 8\): hot " + NUM + r" \(" + NUM + r" put something\), open for a kernel write "
                  + NUM + r" \(" + NUM + r"\), settling after one " + NUM + r" \(" + NUM + r"\) \((adds up|SELF-CHECK FAILED)", msg)
    if m:
        for k, v in zip(["op_hot", "op_hot_put", "op_kernel", "op_kernel_put", "op_settling", "op_settling_put"], m.groups()[:6]):
            out[k] = float(v)
        out["op_bad"] = 0.0 if m.group(7) == "adds up" else 1.0
    # (C2PACE round 9: the head recorded beside the page sync, the prelude begun at the present.)
    m = re.search(r"the head recorded beside the page sync \(C2PACE round 9, VICTORY_CORE2_TEX_HEAD_AHEAD\) at " + NUM
                  + r"% of the synced passes, the prelude begun at the present \(VICTORY_CORE2_TEX_EARLY\) at " + NUM
                  + r"%: textures detiled by the head ahead " + NUM + r" and by the head after the sync " + NUM
                  + r" \((adds up|SELF-CHECK FAILED)[^)]*\), marking and recording ahead " + NUM, msg)
    if m:
        for k, v in zip(["ha_pct", "ha_early_pct", "ha_ahead", "ha_late"], m.groups()[:4]):
            out[k] = float(v)
        out["ha_bad"] = 0.0 if m.group(5) == "adds up" else 1.0
        out["ha_ms"] = float(m.group(6))
    # (C2PACE round 10: the textures' thread's run of a prelude done ahead, its lead, its slack.)
    m = re.search(r"the textures' thread's run of the prelude \(C2PACE round 10\) " + NUM
                  + r" ms a synced pass = views, refits and the head ahead " + NUM + r" \+ the rest " + NUM
                  + r" \((adds up|SELF-CHECK FAILED)[^)]*\), of it before the pass took it \(the early begin's lead\) "
                  + NUM + r", done before the sync thread asked for it " + NUM, msg)
    if m:
        for k, v in zip(["ar_run_ms", "ar_parts_ms", "ar_rest_ms"], m.groups()[:3]):
            out[k] = float(v)
        out["ar_bad"] = 0.0 if m.group(4) == "adds up" else 1.0
        out["ar_lead_ms"], out["ar_slack_ms"] = float(m.group(5)), float(m.group(6))
    # (C2PACE round 7: the kernel's calls of the pass and of the late work.)
    m = re.search(r"in the pass, GetWriteWatch " + NUM + r" calls " + NUM + r" ms, VirtualProtect " + NUM + r" calls over " + NUM
                  + r" pages " + NUM + r" ms \(guarded again: hot pages gone quiet " + NUM + r", kernel writes settled " + NUM
                  + r", faulted pages of views outside the arena " + NUM + r"; left to the late work, VICTORY_CORE2_LATE_GUARDS \w+: " + NUM
                  + r"\), the cold chunks' check " + NUM + r" ms(.*?); with the set applied, 2 MiB blocks of the chunks asked " + NUM
                  + r", holding a page of the set " + NUM + r"; in the late work, GetWriteWatch with the reset " + NUM + r" calls " + NUM
                  + r" ms, VirtualProtect " + NUM + r" calls " + NUM + r" ms, pages ended open " + NUM, msg)
    if m:
        g = m.groups()
        for k, v in zip(["kc_watch_calls", "kc_watch_ms", "kc_protect_calls", "kc_protect_pages", "kc_protect_ms", "kc_close_quiet",
                         "kc_close_settled", "kc_close_alias", "kc_deferred", "kc_cold_ms"], g[:10]):
            out[k] = float(v)
        out["kc_bad"] = 1.0 if "SELF-CHECK FAILED" in g[10] else 0.0
        for k, v in zip(["kc_asked_blocks", "kc_set_blocks", "kc_late_reset_calls", "kc_late_reset_ms", "kc_late_protect_calls",
                         "kc_late_protect_ms", "kc_late_closed"], g[11:]):
            out[k] = float(v)
    # (C2PACE round 3: the host's Present a frame and the 30 fps floor, docs/topics/benchmark.md
    # "The 33.3 ms floor": share of Present calls with our window in front, intervals under 32.5 ms and at
    # 32.8-34.0 ms, the presentation mode's samples; present_ms in every core 2 run since C2T.)
    m = re.search(r"of it the swap chain's Present " + NUM + r" ms", msg)
    if m:
        out["present_ms"] = float(m.group(1))
    m = re.search(r"(\d+) Present calls, " + NUM + r" % with our window in front; of (\d+) intervals " + NUM + r" % under 32.5 ms, "
                  + NUM + r" % at the 30 fps floor \(32.8-34.0\); presentation mode in (\d+) samples: composed " + NUM
                  + r" %, overlay " + NUM + r" %, independent flip " + NUM + r" %, failed " + NUM + r" %, unknown " + NUM + " %", msg)
    if m:
        for k, v in zip(["present_calls", "front_pct", "present_intervals", "under_floor_pct", "at_floor_pct", "mode_samples",
                         "composed_pct", "overlay_pct", "iflip_pct", "comp_failed_pct", "mode_unknown_pct"], m.groups()):
            out[k] = float(v)
    # (C2CH: change times: of the pages sampled after the present's pass, how many changed how long
    # before the next present; `ct_*_bad` is the self-check.)
    for kind, name in (("hot", "hot guard pages sampled"), ("put", "pages the present's pass put sampled")):
        m = re.search(re.escape(name) + r" (\d+): changed before the present \(ms\) <2 (\d+), 2-5 (\d+), 5-10 (\d+), 10-20 (\d+), "
                      r">=20 (\d+), not changed (\d+), unreadable (\d+)", msg)
        if m:
            for k, v in zip(["n", "lt2", "2to5", "5to10", "10to20", "ge20", "same", "unread"], m.groups()):
                out[f"ct_{kind}_{k}"] = float(v)
    m = re.search(r"kinds whose bins do not add up (\d+)", msg)
    if m:
        out["ct_bad"] = float(m.group(1))
    # (C2CH: passes before the present, the tail of hot pages they guard, and the hot pages' rule.)
    m = re.search(r"passes before the present \(C2CH, VICTORY_CORE2_PRE_PASS [\d.]+ ms, mode \d\): " + NUM + r" a frame, each "
                  + NUM + r" ms to sync, " + NUM + r" pages diffed", msg)
    if m:
        out["pre_passes"], out["pre_ms"], out["pre_pages"] = (float(g) for g in m.groups())
    m = re.search(r"hot pages \(C2CH\): made " + NUM + r" a frame, guarded again for quiet " + NUM
                  + r" \(VICTORY_CORE2_HOT_QUIET \d+ passes\), made hot again within \d+ passes of that " + NUM, msg)
    if m:
        out["hot_made"], out["hot_ended"], out["hot_again"] = (float(g) for g in m.groups())
    m = re.search(r"guarded " + NUM + r" hot pages each, the pass after diffed " + NUM + r" a frame of them that faulted, skipped "
                  + NUM + r", " + NUM + r" no longer hot, " + NUM + r" opened again; tails whose pages do not add up (\d+)", msg)
    if m:
        (out["tail_guarded"], out["tail_faulted"], out["tail_skipped"], out["tail_gone"], out["tail_opened"],
         out["tail_bad"]) = (float(g) for g in m.groups())
    # (C2CH: the pass's fixed cost: the cuts' turns and shares, the diffs' hot pages (d_hot_undiffed
    # must be 0), the diff threads' time, the textures taken (tex_count_bad, tex_mark_bad must be 0),
    # their subresources, the head's parts, the check (check_differ must be 0).)
    for k, p in {"cut": r" cut=" + NUM, "cut_judged": r" cut_judged=" + NUM}.items():
        m = re.search(p, msg)
        if m:
            out[k] = float(m.group(1))
    for pat, keys in CUTS:
        m = re.search(pat, msg)
        if m:
            for k, v in zip(keys, m.groups()):
                out[k] = float(v)
    return out


# C2CH: the time line's part on the pass's fixed cost (core2/cuts.rs), pattern and keys.
CUTS = [
    (r"the pass's fixed cost \(C2CH\)[^:]*: on at " + NUM + "% / " + NUM + "% / " + NUM + "% of the passes",
     ["hot_early_on", "tex_partial_on", "tex_lists_on"]),
    (r"diffs: hot pages " + NUM + " a pass, diffed " + NUM + ", put something " + NUM + ", not diffed nor covered " + NUM
     + r" \(must be 0\), handed at the start " + NUM + r" \(" + NUM + r" released meanwhile\); pages diffed " + NUM
     + ", put something " + NUM, ["d_hot", "d_hot_diffed", "d_hot_put", "d_hot_undiffed", "d_early", "d_early_gone", "d_pages", "d_put"]),
    (r"diff threads busy " + NUM + " ms a pass, of it copying the title's pages " + NUM + "; the workers' tail after the guards "
     + NUM + " ms, the bookkeeping after " + NUM, ["d_busy_ms", "d_copy_ms", "d_after_ms", "d_post_ms"]),
    (r"textures: " + NUM + r" taken a point = no longer dirty " + NUM + r" \+ detiled " + NUM + r" \+ no arena page " + NUM
     + r" \+ no level met " + NUM + r" \(heads not adding up (\d+)\)",
     ["tex_taken", "tex_not_dirty", "tex_detiled", "tex_no_arena", "tex_nothing", "tex_count_bad"]),
    (r"heads whose taken are not the marked (\d+)", ["tex_mark_bad"]),
    (r"subresources " + NUM + " a point, recorded " + NUM + ", skippable " + NUM + ", skipped " + NUM + ", dirty with no range " + NUM,
     ["tex_jobs", "tex_recorded", "tex_skippable", "tex_skipped", "tex_empty"]),
    (r"the head at points " + NUM + r" ms = taking " + NUM + r" \+ recording " + NUM + r" \+ sending " + NUM + r" \+ views after "
     + NUM + r" \(parts " + NUM + r"\), " + NUM + " lists a point, on the workers at " + NUM,
     ["head_ms", "head_prep_ms", "head_record_ms", "head_send_ms", "head_after_ms", "head_parts_ms", "head_lists", "head_parallel_pct"]),
    # (C2CH streaming: 64 KiB tiles changed a point by kind, and the textures marked by each source.)
    (r"tiles changed a point \(C2CH\): written " + NUM + ", mapped " + NUM + ", unmapped " + NUM + ", all at " + NUM,
     ["tl_written", "tl_mapped", "tl_unmapped", "tl_all"]),
    (r"marked by: the page sync's puts " + NUM + r", tiles written \(by page number, views outside\) " + NUM + ", copies of the card's " + NUM
     + ", shaders' writes " + NUM + ", registered " + NUM + ", all at once " + NUM + ", tiles mapped to a page " + NUM + ", tiles unmapped alone " + NUM,
     ["mk_sync", "mk_written", "mk_copy", "mk_shader", "mk_registered", "mk_all", "mk_mapped", "mk_unmapped"]),
    (r"textures ([\d.]+): views made again and mappings ([\d.]+), refits ([\d.]+), marking ([\d.]+), head list ([\d.]+) for ([\d.]+) textures",
     ["tx_pass_ms", "tx_views_ms", "tx_refits_ms", "tx_marking_ms", "tx_head_ms", "tx_textures"]),
    # (C2PACE round 4: the views and refits beside the page sync; tx_pass_ms is then the sync thread's wait,
    # marking and head, and tx_views_ms + tx_refits_ms the textures' thread's own time.)
    (r"the views and refits beside the page sync \(VICTORY_CORE2_TEX_AHEAD\) at " + NUM + r"% of the synced passes, the sync thread waited "
     + NUM + " ms a pass for them", ["tx_ahead_pct", "tx_ahead_wait_ms"]),
    (r"the check \(VICTORY_CORE2_TEX_CHECK every (\d+) heads\): (\d+) heads, " + NUM + " textures, " + NUM + " subresources, " + NUM
     + r" units compared, units differing since the start (\d+) \(must be 0\) in (\d+) read",
     ["check_every", "check_heads", "check_textures", "check_jobs", "check_units", "check_differ", "check_read"]),
    # (C2PACE round 16: written by the bytes (VICTORY_CORE2_WRITTEN_EXACT): ranges by writer, the textures
    # the written tiles and bytes meet (we_outside must be 0), the refit's, the heads' textures by slot.)
    (r"VICTORY_CORE2_WRITTEN_EXACT \S+(?: \S+)? on at " + NUM + r"% of the points: ranges written a point by DirectStorage " + NUM
     + ", evened views " + NUM + r", the page sync's puts through views " + NUM + "; textures the written tiles meet " + NUM
     + " a point, the written bytes " + NUM + r" \(met by the bytes and not the tiles (\d+) \(must be 0\)\), points with the bytes not kept (\d+)",
     ["we_on_pct", "wr_ds", "wr_even", "wr_view", "we_tile_met", "we_bytes_met", "we_outside", "we_lost"]),
    (r"textures sent to the refit for their tiles " + NUM + " a point, of them for written tiles alone " + NUM,
     ["rf_sent", "rf_written_only"]),
    (r"textures detiled " + NUM + r" a point \(" + NUM + r" MB\) = shown by a slot now " + NUM + " \\+ shown once and away " + NUM
     + r" \+ never noted " + NUM + ", again within 1 s " + NUM,
     ["dt_n", "dt_mb", "dt_shown", "dt_away", "dt_unnoted", "dt_again"]),
    # (C2PACE round 17: away textures wait (VICTORY_CORE2_AWAY_WAITS): re-detiled and shown, away with idle
    # host slots (both turns), held back, woken, dropped, waiting.)
    (r"VICTORY_CORE2_AWAY_WAITS \S+(?: \S+)? on at " + NUM + r"% of the points: detiled again within 1 s and shown now " + NUM
     + " a point; away with idle slots " + NUM + ", held back " + NUM + ", woken " + NUM + ", dropped " + NUM + ", waiting " + NUM,
     ["aw_on_pct", "dt_again_shown", "aw_idle", "aw_held", "aw_woken", "aw_dropped", "aw_waiting"]),
]


def readset(msg: str) -> dict:
    out = {}
    m = re.search(r"VICTORY_CORE2_READ_SET (applied|measured only)", msg)
    if m:
        out["readset_applied"] = 1.0 if m.group(1) == "applied" else 0.0
    m = re.search(NUM + r" MB of title memory the card was given", msg)
    if m:
        out["readset_mb"] = float(m.group(1))
    new = sum(float(x) for x in re.findall(NUM + r" MB new", msg))
    out["readset_new_mb"] = new
    # (C2RS: passes that put every write for draws and dispatches the set cannot hold, their ms, and
    # those draws and dispatches a frame by kind; not in logs before C2RS.)
    m = re.search(r"cannot hold \([^)]*\) " + NUM + r" a frame, " + NUM + r" ms each", msg)
    if m:
        out["whole_passes"], out["whole_ms"] = float(m.group(1)), float(m.group(2))
    # (C2PACE round 12: those passes by why, in the window: ray tracing alone, the other kinds alone, both.)
    m = re.search(r"by why \(C2PACE round 12\): ray tracing naming memory with no bound alone (\d+), the other kinds alone (\d+), both (\d+) \((adds up|DOES NOT)", msg)
    if m:
        out["whole_by_rt"], out["whole_by_other"], out["whole_by_both"] = float(m.group(1)), float(m.group(2)), float(m.group(3))
        out["whole_by_adds"] = 1.0 if m.group(4) == "adds up" else 0.0
    for k, p in {"unread_by_address": r"programs that read by address " + NUM,
                 "unread_root": r"past any allocation's bound " + NUM,
                 "unread_unknown": r"translations of no known reach " + NUM,
                 "unread_walks": r"\(not a need\) " + NUM,
                 "unread_rt": r"ray tracing naming write-watched memory with no bound " + NUM,
                 # (C2RS ray tracing, the builder on: addresses its dispatches named a frame, and
                 # of them packed structures.)
                 "rt_named": r"addresses its dispatches named " + NUM,
                 "rt_packed": r"packed structures " + NUM,
                 # (C2PACE round 13: the cuts' turn, for the passes by why by turns.)
                 "cut": r" cut=" + NUM, "cut_judged": r" cut_judged=" + NUM}.items():
        m = re.search(p, msg)
        if m:
            out[k] = float(m.group(1))
    return out


def evenwatch(msg: str) -> dict:
    """C2GEO: the evened-page watch (ew_*): streaming-pool pages evened as their CPU-window view is
    mapped, looked at later: equal, the card's side changed after evening (by values), CPU writes
    not put, when the first difference came, the self-checks (1 = adds up)."""
    out = {}
    for k, p in {"ew_evened": r"evened (\d+), taken", "ew_taken": r"taken (\d+), watched", "ew_looks": r"looks (\d+) \(",
                 "ew_equal": r"\(equal (\d+)", "ew_differing": r"differing (\d+), adds",
                 "ew_card_pages": r"CARD SIDE CHANGED AFTER EVENING pages (\d+)", "ew_card_dw": r"CHANGED AFTER EVENING pages \d+ dwords (\d+)",
                 "ew_card_title_zero_dw": r"the title's zero where the card has data (\d+)", "ew_card_zero_dw": r"the card's zero (\d+), both",
                 "ew_card_both_dw": r"both non-zero (\d+); the CPU", "ew_card_only_dw": r"the CPU never wrote it (\d+)",
                 "ew_unput_pages": r"CPU WRITE NOT PUT pages (\d+)", "ew_unput_dw": r"NOT PUT pages \d+ dwords (\d+)",
                 "ew_fresh_dw": r"since the look before (\d+)", "ew_first_2": r"at most 2 passes after evening (\d+)",
                 "ew_first_16": r"at most 16 (\d+)", "ew_first_later": r"later (\d+) \(within",
                 "ew_gone": r"view gone (\d+)", "ew_moved": r"arena page moved (\d+)", "ew_done": r"all looks done (\d+)",
                 # (Round 3: the card's own changes between looks; CPU writes not put split into
                 # MISSED, no put reached them, and the card's write back to the evened byte.)
                 "ew_card_between_dw": r"changed by the card between two looks, the title's byte the same (\d+)",
                 "ew_missed_pages": r"at both looks: pages (\d+)", "ew_missed_dw": r"at both looks: pages \d+ dwords (\d+)",
                 "ew_card_back_dw": r"own write back to the evened byte (\d+)"}.items():
        m = re.search(p, msg)
        if m:
            out[k] = float(m.group(1))
    for k, p in {"ew_looks_add": r"differing \d+, adds up (\w+)", "ew_first_add": r"\(within differing (\w+)\)",
                 "ew_unput_add": r"evened byte \d+; adds up (\w+)"}.items():
        m = re.search(p, msg)
        if m:
            out[k] = 1.0 if m.group(1) == "yes" else 0.0
    return out


def geometry(msg: str) -> dict:
    """C2PIC: the page check's fresh geometry (pg_*): ranges, pages, a pass later, classes, the CPU's
    view, dwords by direction, pages with title data the card lacks, the self-checks (1 = adds up)."""
    out = {}
    for k, p in {"pg_fresh": r"fresh ranges (\d+)", "pg_dropped": r"\((\d+) dropped unlooked\)", "pg_looked": r"looked at (\d+);",
                 "pg_pages": r"pages compared (\d+)", "pg_other": r"of another placed resource (\d+)",
                 "pg_differed": r"differing at first look (\d+)", "pg_put_later": r"PUT A PASS LATER (\d+)",
                 "pg_still": r"STILL DIFFERING (\d+)", "pg_missed": r"\(MISSED (\d+)\)",
                 "pg_no_snapshot": r"no snapshot \(exact ranges, DirectStorage, or never found written\) (\d+)",
                 "pg_title_zeros": r"title zeros \(the card's\) (\d+)",
                 "pg_view_none": r"no CPU-window view \([^)]*\) (\d+)", "pg_view_shut": r"CPU-window view read-only \([^)]*\) (\d+)",
                 "pg_view_open": r"CPU-window view open \([^)]*\) (\d+)",
                 "pg_card_zero_dw": r"their dwords: the card's zero where the title has data (\d+)", "pg_title_zero_dw": r"the title's zero (\d+), both",
                 "pg_both_dw": r"both non-zero (\d+); PAGES", "pg_lacking": r"PAGES WITH TITLE DATA THE CARD LACKS (\d+)",
                 "pg_card_wrote": r"of the lists sent lately\): written there (\d+)", "pg_card_unknown": r"NO CARD WRITE OF OURS KNOWN (\d+)",
                 "pg_lacking_unwritten": r"of the pages lacking title data none written (\d+)"}.items():
        m = re.search(p, msg)
        if m:
            out[k] = float(m.group(1))
    for k, p in {"pg_views_add": r"by the CPU's view: .*?\(adds up (\w+)", "pg_card_add": r"NO CARD WRITE OF OURS KNOWN \d+ \(adds up (\w+)", "pg_adds": r"since the start differing \d+ = after \d+ \(adds up (\w+)"}.items():
        m = re.search(p, msg)
        if m:
            out[k] = 1.0 if m.group(1) == "yes" else 0.0
    return out


def pagecheck(msg: str) -> dict:
    out = {}
    m = re.search(r"STILL DIFFERING (\d+) \(([^)]*)\)", msg)
    if m:
        out["still_differing"] = float(m.group(1))
        for name, n in re.findall(r"([A-Za-z -]+?) (\d+)(?:,|$)", m.group(2)):
            if int(n):
                key = "differ_" + name.strip().replace(" ", "_").replace("(", "").replace(")", "")
                out[key] = out.get(key, 0.0) + float(n)
    m = re.search(r"(\d+) dwords", msg)
    if m:
        out["differ_dwords"] = float(m.group(1))
    # (C2K follow-up: those in the card-read set, the ones that are bugs; C2RS: of its long ranges,
    # and the check's own time at passes.)
    m = re.search(r"IN THE CARD-READ SET or with none applied (\d+)", msg)
    if m:
        out["still_in_set"] = float(m.group(1))
    m = re.search(r"STILL DIFFERING IN ITS LONG RANGES (\d+)", msg)
    if m:
        out["still_reach"] = float(m.group(1))
    m = re.search(r"MISSED: written by the CPU after the last put (\d+)", msg)
    if m:
        out["still_reach_missed"] = float(m.group(1))
    # (C2RS: of the long ranges, ray tracing's: tiles, still differing, missed.)
    m = re.search(r"of them ray tracing's: tiles (\d+), STILL DIFFERING (\d+) \(MISSED (\d+)\)", msg)
    if m:
        out["rt_tiles"], out["still_rt"], out["still_rt_missed"] = (float(x) for x in m.groups())
    m = re.search(r"the check's own time at the ends of (\d+) passes " + NUM + r" ms in all, the longest " + NUM + " ms", msg)
    if m:
        out["check_ms"], out["check_most_ms"] = float(m.group(2)), float(m.group(3))
    return out


def census(msg: str) -> dict:
    """C2RS's reach census (core2/rtreach.rs): counts in its window, and the parts that do not add up."""
    out = {"rc_not_adding": float(msg.count("DOES NOT ADD UP"))}
    for keys, p in {("rc_named",): r"addresses named (\d+) \(",
                    ("rc_alloc", "rc_unwatched", "rc_packed", "rc_unbounded"):
                        r"given as: its allocation (\d+), not write-watched \(nothing to give\) (\d+), a packed structure \(no other bound\) (\d+), no bound \(every write put\) (\d+)",
                    ("rc_builder", "rc_walks"): r"by builder stages (\d+), walks (\d+)",
                    ("rc_places",): r"their places \((\d+) of them",
                    ("rc_up_words", "rc_up_ours", "rc_up_unwatched", "rc_up_in_set", "rc_up_outside", "rc_up_outside_unbounded"):
                        r"words that look like structure addresses (\d+): ours (\d+), not write-watched (\d+), in the set already (\d+), OUTSIDE it, given their allocation (\d+), OUTSIDE it with no bound \(counted only\) (\d+)",
                    ("rc_roots", "rc_roots_alloc", "rc_roots_unwatched", "rc_roots_whole"):
                        r"root views read at computed offsets given (\d+): their allocation (\d+), not write-watched (\d+), past any bound \(every write put\) (\d+)"}.items():
        m = re.search(p, msg)
        if m:
            out.update(zip(keys, (float(x) for x in m.groups())))
    # (C2MM: where the unbounded lie by the memory map: in a block of the title's pool allocator, a
    # placement, both or neither; the largest pool block a side met, MiB. Not before C2MM.)
    ins = r"a pool block and a placement (\d+), a pool block only (\d+), a placement only (\d+), neither (\d+)"
    for side, lead in (("rt", r"where the unbounded lie: ray tracing's "), ("root", r"root views' past any bound ")):
        m = re.search(lead + ins + r" \([^;]*; the largest pool block " + NUM + " MiB", msg)
        if m:
            both, pool, placement, neither, largest = (float(x) for x in m.groups())
            out[f"rc_{side}_in_pool"] = both + pool
            out[f"rc_{side}_in_placement"] = both + placement
            out[f"rc_{side}_in_neither"] = neither
            out[f"rc_{side}_pool_largest_mib"] = largest
    # (C2MM: the title's general heap asked for the block that begins at an address, and found.)
    # (C2PACE round 15: the query's time in the window, and its walks: by a block found lately,
    # walked, words read, VirtualQuery questions.)
    m = re.search(r"the title's heap asked for a block (\d+) times(?: in " + NUM + r" ms \(C2PACE round 15: by a block found lately (\d+), "
                  r"walked (\d+), words read (\d+), memory questions (\d+)\))?, a block found (\d+)", msg)
    if m:
        out["rc_heap_asked"], out["rc_heap_found"] = float(m.group(1)), float(m.group(7))
        if m.group(2) is not None:
            for k, i in (("rc_heap_ms", 2), ("rc_heap_lately", 3), ("rc_heap_walked", 4), ("rc_heap_words", 5), ("rc_heap_queries", 6)):
                out[k] = float(m.group(i))
    # (C2PACE round 13, VICTORY_CORE2_HEAP_HOLDS: the heap's answers (they add up to the asks), the
    # boundary tags' walk's refusals, and ray tracing's named addresses by the heap's answer.)
    m = re.search(r"\): the block beginning there (\d+), the block holding it (\d+), none (\d+) \((adds up|DOES NOT)", msg)
    if m:
        out["rc_heap_begins"], out["rc_heap_holds"], out["rc_heap_none"] = (float(x) for x in m.groups()[:3])
        out["rc_heap_adds"] = 1.0 if m.group(4) == "adds up" else 0.0
    m = re.search(r"the walk refused: ([^;]*)", msg)
    if m:
        for name, key in (("no tag within 1 MiB below", "notag"), ("a free block", "free"), ("a block over 64 MiB", "over"),
                          ("a slab", "slab"), ("unreadable memory", "unreadable"), ("a tag", "tag")):
            r = re.search(re.escape(name) + r" (\d+)", m.group(1))
            if r:
                out[f"rc_heap_refused_{key}"] = float(r.group(1))
    m = re.search(r"ray tracing's addresses the title's heap answered for (\d+) \(C2PACE round 13\): the block beginning there (\d+), "
                  r"the block holding it (\d+), none (\d+)", msg)
    if m:
        out["rc_rt_heap"], out["rc_rt_heap_begins"], out["rc_rt_heap_holds"], out["rc_rt_heap_none"] = (float(x) for x in m.groups())
    for k, p in {"cut": r" cut=" + NUM, "cut_judged": r" cut_judged=" + NUM}.items():
        m = re.search(p, msg)
        if m:
            out[k] = float(m.group(1))
    return out


def memmap(msg: str) -> dict:
    """C2MM's memory map totals (core2/memmap.rs, VICTORY_CORE2_MEMORY_MAP=1): regions live, the
    title's pool blocks live, the census's own odd counts, and whether its checks matched."""
    out = {}
    m = re.search(r"memory live (\d+) regions " + NUM + " GiB", msg)
    if m:
        out["mm_regions"], out["mm_gib"] = float(m.group(1)), float(m.group(2))
    m = re.search(r"the title's pool allocator block (\d+) live " + NUM + r" MiB \(made (\d+)", msg)
    if m:
        out["mm_pool_live"], out["mm_pool_mib"], out["mm_pool_made"] = (float(x) for x in m.groups())
    for k, p in {"mm_replaced": r"replaced (\d+), releases", "mm_unknown_release": r"releases of no region (\d+)",
                 "mm_unknown_block": r"frees of no block (\d+)", "mm_unknown_placement": r"placements gone unknown (\d+)"}.items():
        m = re.search(p, msg)
        if m:
            out[k] = float(m.group(1))
    out["mm_mismatch"] = 1.0 if "checks MISMATCH" in msg else 0.0
    return out


def checks(msg: str) -> dict:
    """core 2's checks line (core2/checks.rs): C2MM's GPU touches outside the arena in its 5 s, by
    where they lie (not before C2MM)."""
    out = {}
    for k, p in {"touch_outside": r"GPU touches outside the arena \(C2MM\) (\d+)", "touch_known": r"in a region the memory map knows (\d+)",
                 "touch_window_gap": r"in core 2's window outside every allocation (\d+)", "touch_unknown": r"OUTSIDE EVERY KNOWN REGION (\d+)",
                 # C2CH: view records whose pool slot holds another view, by how the slot was taken.
                 "stale_went": r"slot holds another view \(C2CH\): its key went (\d+)", "stale_freed": r"taken again after that (\d+)",
                 "stale_live": r"taken from a live key (\d+)", "stale_fresh": r"taken fresh (\d+)",
                 # C2GEO round 19: alias copies, card twins moved (core2/aliases.rs) and those left by why.
                 "alias_copies": r"alias copies (\d+) \(", "twin_moved": r"card twins \(C2GEO round 19\) moved (\d+)",
                 "twin_kb": r"card twins \(C2GEO round 19\) moved \d+ \((\d+) KB\)", "twin_unlike": r"left: (\d+) not alike",
                 "twin_large": r"(\d+) over the size bound", "twin_race": r"(\d+) written since the same barrier",
                 "twin_follows": r"(\d+) following title memory;",
                 "not_made_first": r"first entries: .*?a slot not made (\d+)", "not_made_next": r"next three: .*?a slot not made (\d+)"}.items():
        m = re.search(p, msg)
        if m:
            out[k] = float(m.group(1))
    return out


POOL_KINDS = [("unknown", "unknown"), ("textures", "tex"), ("texture UAVs", "tex_uav"), ("placed textures", "placed"),
              ("placed UAVs", "placed_uav"), ("typed buffers", "typed"), ("placed typed buffers", "typed_placed")]


def poolcensus(msg: str) -> dict:
    """C2POOL's census of core 2's view pool (core2/views/census.rs, every 10 s): live keys by kind
    (pc_<kind>), by title slots naming them now (pc_src0/1/2), the keys no title slot names by kind
    (pc_nosrc_<kind>) and by frames since their last use (pc_nosrc_age<8/64/640/inf>), texture
    keys by the texture's state, keys a texture, the sampled draws reading a key no title slot
    named (pc_drawn_nosrc; _quiet: quiet 64 frames or more), and the parts that do not add up."""
    out = {"pc_not_adding": float(msg.count("DOES NOT ADD UP"))}
    m = re.search(r"keys (\d+) in (\d+) slots \((\d+) whose key went waiting; map entries naming another key's slot (\d+)\)", msg)
    if m:
        out["pc_keys"], out["pc_slots"], out["pc_waiting"], out["pc_unsound"] = (float(x) for x in m.groups())

    def kinds(lead: str, prefix: str):
        m = re.search(lead + r"(.*?) \((?:adds up|DOES NOT ADD UP)\)", msg)
        if not m:
            return
        for name, short in POOL_KINDS:
            k = re.search(r"(?:^|, )" + re.escape(name) + r" (\d+)", m.group(1))
            if k:
                out[prefix + short] = float(k.group(1))
    kinds(r"; by kind: ", "pc_")
    kinds(r"keys no title slot names by kind: ", "pc_nosrc_")
    for keys, p in {("pc_not_made",): r"; not made (\d+);",
                    ("pc_src0", "pc_src1", "pc_src2"): r"by title slots naming them \(read now\): none (\d+), one (\d+), more (\d+)",
                    ("pc_remembered", "pc_let_go_other", "pc_let_go_unread"): r"title slots remembered (\d+), let go at this census: another record (\d+), not readable (\d+)",
                    ("pc_nosrc_age8", "pc_nosrc_age64", "pc_nosrc_age640", "pc_nosrc_ageinf"):
                        r"\); by frames since their last use: under 8 (\d+), 8-63 (\d+), 64-639 (\d+), 640 or more (\d+)",
                    ("pc_age8", "pc_age64", "pc_age640", "pc_ageinf"):
                        r"all keys by frames since their last use: under 8 (\d+), 8-63 (\d+), 64-639 (\d+), 640 or more (\d+)",
                    ("pc_tex_keys", "pc_textures", "pc_tex_shown", "pc_tex_away", "pc_tex_unfollowed"):
                        r"texture keys (\d+) of (\d+) textures: a title slot shows the texture now (\d+), away (\d+), not followed (\d+)",
                    ("pc_kt1", "pc_kt2", "pc_kt4", "pc_kt8", "pc_kt16", "pc_kt_most"):
                        r"keys a texture: 1 (\d+), 2-3 (\d+), 4-7 (\d+), 8-15 (\d+), 16 or more (\d+), the most (\d+)",
                    ("pc_drawn", "pc_drawn_nosrc", "pc_drawn_nosrc_quiet"):
                        r"live keys (\d+), of them a key no title slot named (\d+), of those quiet 64 frames or more (\d+)",
                    # (C2POOL round 2: keys given back, keys not made holding no slot, the lock's longest hold)
                    ("pc_sweep", "pc_reclaimed", "pc_reclaimed_tex", "pc_reclaimed_total", "pc_unmade", "pc_after"):
                        r"given back \(VICTORY_CORE2_POOL_SWEEP (\d)\): at this census (\d+) \((\d+) showing a texture\), since the start (\d+); "
                        r"keys whose view was not made, holding no slot (\d+); keys after the census (\d+)",
                    ("pc_lock_ms",): r"the longest hold of the pool's lock " + NUM + " ms",
                    ("pc_ms",): r"census " + NUM + " ms"}.items():
        m = re.search(p, msg)
        if m:
            out.update(zip(keys, (float(x) for x in m.groups())))
    return out


def recording(msg: str) -> dict:
    """core 2's recording line (core2/list.rs): pipeline look-ups and replacements, and (C2REC) the
    host calls a frame: ExecuteIndirect, pipeline or root signature sets, root constant sets."""
    out = {}
    for k, p in {"pipes_looked_up": r"found in the recorder's pipelines, " + NUM + " looked up",
                 "pipes_replaced": NUM + r" replaced \(all taken",
                 "pipes_replaced_hot": r"all taken; " + NUM + " of them bound in the same recording",
                 "host_execute": r"ExecuteIndirect " + NUM,
                 "host_pipelines": r"pipeline or root signature sets " + NUM,
                 "host_root_signatures": r"root signatures among them " + NUM,
                 "host_rebound": r"after an unbinding " + NUM,
                 "host_same_layout": r"the same layout but for static samplers " + NUM,
                 "host_same_shape": r"the same shape " + NUM,
                 "host_constants": r"root constant sets " + NUM,
                 # (C2PACE round 5: dwords set, sets of the changed span alone, sets with nothing known.)
                 "host_constant_dwords": r"C2PACE round 5: dwords set " + NUM,
                 "host_constants_span": r"sets of the changed span alone " + NUM,
                 "host_constants_forgotten": r"sets with nothing known of the list's words " + NUM,
                 "host_sampler_tables": r"sampler tables set " + NUM,
                 "host_stale": r"set where the check before skipped them: " + NUM,
                 "rs_made": r"root signatures \(C2REC, since the start\): " + NUM + " made",
                 "rs_with_samplers": NUM + r" with static samplers\)",
                 "rs_objects": NUM + " objects",
                 "rs_bytes": NUM + " distinct bytes",
                 "rs_layouts": NUM + " layouts without the static samplers",
                 "rs_sampler_sets": NUM + " static-sampler sets",
                 "rs_shapes": NUM + " shapes without",
                 "sr_shared": r"pipelines with a shared root " + NUM,
                 "sr": r" sr=" + NUM,
                 "sr_judged": r" sr_judged=" + NUM}.items():
        m = re.search(p, msg)
        if m:
            out[k] = float(m.group(1))
    return out


def cmdpool(msg: str) -> dict:
    """C2REC: the title's command-memory pool at its subrenders' sleeps for a segment
    (core2/cmdpool.rs): sleeps in the window, the count made and asked, the list's make-up a sleep."""
    out = {}
    for k, p in {"cp_sleeps": NUM + " sleeps in the window", "cp_made": r"the pool as made " + NUM + " segments",
                 "cp_asked": r"asked at image\+0xa943914: " + NUM, "cp_listed": r"in the list " + NUM,
                 "cp_free": r"= free " + NUM, "cp_passed": r"\+ fence passed " + NUM, "cp_waiting": r"\+ fence not passed " + NUM,
                 "cp_virtual_passed": r"virtual passed " + NUM, "cp_virtual_waiting": r"virtual not passed " + NUM,
                 "cp_unsubmitted": r"virtual not yet submitted " + NUM, "cp_taken": r"\+ taken " + NUM,
                 "cp_out": r"out of the list \(in use\) " + NUM, "cp_usable_late": r"usable at place 2 or later " + NUM,
                 "cp_none_usable": r"none usable at " + NUM, "cp_budget": r"budget left " + NUM, "cp_torn": r"walks cut short " + NUM}.items():
        m = re.search(p, msg)
        if m:
            out[k] = float(m.group(1))
    if out:
        out["cp_not_adding"] = 1.0 if "DOES NOT ADD UP" in msg else 0.0
    return out


def joins(msg: str) -> dict:
    """C2REC's census of patched indirect executions (core2/indirect.rs): a frame, the joinable ones
    and all, and whether the runs' lengths add up to them."""
    out = {}
    m = re.search(r"\): " + NUM + " = ", msg)
    if m:
        out["j_patched"] = float(m.group(1))
    m = re.search(r"the same \(joinable\) " + NUM, msg)
    if m:
        out["j_same"] = float(m.group(1))
    if out:
        out["j_not_adding"] = 1.0 if "DO NOT ADD UP" in msg else 0.0
    return out


def rtcheck(msg: str) -> dict:
    """C2RT's structure checks (rt.rs, VICTORY_RT_CHECK=1): jobs by class (empty, not finite, outside,
    inside), instances by class (alike, placed apart, no BLAS, not finite), the worst placing apart,
    and whether the parts add up."""
    out = {"ck_not_adding": float(msg.count("DOES NOT ADD UP"))}
    m = re.search(r"jobs (\d+) \(empty (\d+), not finite (\d+), outside (\d+), inside (\d+)", msg)
    if m:
        out["ck_jobs"], out["ck_empty"], out["ck_not_finite"], out["ck_outside"], out["ck_inside"] = (float(x) for x in m.groups())
    m = re.search(r"instances placed by our descs against the title's walk: (\d+) \(not read (\d+), masked (\d+), no BLAS (\d+), "
                  r"no bottom level (\d+), not finite (\d+), alike (\d+), placed apart (\d+)", msg)
    if m:
        (out["ck_instances"], out["ck_inst_not_read"], out["ck_masked"], out["ck_no_blas"], out["ck_no_bottom"],
         out["ck_inst_not_finite"], out["ck_alike"], out["ck_apart"]) = (float(x) for x in m.groups())
    m = re.search(r"triangles with a far vertex \(left inactive\) (\d+) in (\d+) jobs, of them triangle 1 of a pair (\d+)", msg)
    if m:
        out["ck_far"], out["ck_far_jobs"], out["ck_far_pairs"] = (float(x) for x in m.groups())
    m = re.search(r"zero 3x3 \(masked by us\) (\d+)", msg)
    if m:
        out["ck_zero"] = float(m.group(1))
    m = re.search(r"placed apart by up to ([\d.eE+-]+) of the box", msg)
    if m:
        out["ck_worst"] = float(m.group(1))
    m = re.search(r"header bounds no box by kind build (\d+) rebuild (\d+) refit (\d+)", msg)
    if m:
        out["ck_nobox_build"], out["ck_nobox_rebuild"], out["ck_nobox_refit"] = (float(x) for x in m.groups())
    return out


def rtbuilder(msg: str) -> dict:
    """C2RT round 4 (core2/rtcores.rs): the builder's stages a frame, and by where they were recorded
    against the frame's stage 1 pass: before it, after it in its own recording (in how many frames),
    after it in other recordings."""
    m = re.search(r"builder stages recorded " + NUM + r" a frame: before the frame's pass (\d+), after it in its recording (\d+) "
                  r"\(in (\d+) frames\), after it in other recordings (\d+)", msg)
    if not m:
        return {}
    out = dict(zip(["rb_stages", "rb_before", "rb_after_here", "rb_after_frames", "rb_after_elsewhere"], (float(x) for x in m.groups())))
    # C2RT round 5: as sent (the card's order).
    s = re.search(r"as sent \(the card's order\): builder stages (\d+), after the pass's list on its queue (\d+), lists with the pass (\d+), "
                  r"ray-query lists without it (\d+) \(sent behind builder stages that followed the pass (\d+), those stages (\d+); "
                  r"lists with stages too (\d+)\)", msg)
    if s:
        out.update(zip(["rs_stages", "rs_after_pass", "rs_pass_lists", "rs_query_lists", "rs_query_stale", "rs_stages_stale", "rs_mixed"],
                       (float(x) for x in s.groups())))
    # C2RT round 6: refreshes (rt.rs run_extra) and the lists they caught up.
    s = re.search(r"as sent \(the card's order\): builder stages (\d+), after the pass's list on its queue (\d+), lists with the pass (\d+), "
                  r"ray-query lists without it (\d+) \(sent behind builder stages that followed the pass or the last refresh, not refreshed (\d+), "
                  r"those stages (\d+); lists with stages too (\d+); refreshed in their own list (\d+), of them sent behind such stages (\d+)[;)]", msg)
    if s:
        out.update(zip(["rs_stages", "rs_after_pass", "rs_pass_lists", "rs_query_lists", "rs_query_stale", "rs_stages_stale", "rs_mixed",
                        "rs_refresh_lists", "rs_refresh_behind"], (float(x) for x in s.groups())))
    # C2RTFX round 4: late refreshes (rs_late_wanted, _sent, _made, _refits a frame, _not); round 5: the
    # dynamic BLASes left out of them (rs_late_left_unsent, _leaves, _bound).
    s = re.search(r"lists that would have gone behind such stages unrefreshed (\d+), a late refresh sent ahead of (\d+) \(stage 1 made (\d+), "
                  r"BLASes refit in them " + NUM + r" a frame, not made (\d+)", msg)
    if s:
        out.update(zip(["rs_late_wanted", "rs_late_sent", "rs_late_made", "rs_late_refits", "rs_late_not"], (float(x) for x in s.groups())))
    s = re.search(r"dynamic BLASes left out of them, last built in a pass not sent yet (\d+), leaves not the census's or never done (\d+), "
                  r"past the jobs' bounds (\d+)", msg)
    if s:
        out.update(zip(["rs_late_left_unsent", "rs_late_left_leaves", "rs_late_left_bound"], (float(x) for x in s.groups())))
    r = re.search(r"refreshes " + NUM + r" a frame \(BLASes refit in them " + NUM + r" a frame\)", msg)
    if r:
        out["rs_refreshes"], out["rs_refresh_refits"] = (float(x) for x in r.groups())
    # C2RT round 7: refreshes made with refits on (VICTORY_RT_REFRESH_REFIT, `turns` for an A/B).
    r = re.search(r"refreshes " + NUM + r" a frame \(with refits on " + NUM + r", VICTORY_RT_REFRESH_REFIT; BLASes refit in them " + NUM + r" a frame\)", msg)
    if r:
        out["rs_refreshes"], out["rs_refreshes_refitting"], out["rs_refresh_refits"] = (float(x) for x in r.groups())
    return out


def rtprobe(msg: str) -> dict:
    """Stage 1's agreement probe (rt.rs "rt structures: probe"): agreement %, without known causes %,
    rays aimed, and every counter of its counts as pr_<name> (C2RT round 4: who falls short of the
    aim and why, candidates and the walk's work a ray)."""
    out = {}
    for k, p in {"pr_agree": r"agreement=" + NUM + " %", "pr_unexplained_agree": r"agreement_without_known_causes=" + NUM + " %",
                 "pr_aimed": r"rays_aimed=(\d+)"}.items():
        m = re.search(p, msg)
        if m:
            out[k] = float(m.group(1))
    m = re.search(r'counts="([^"]*)"', msg)
    if m:
        for part in m.group(1).split(", "):
            name, _, value = part.rpartition(" ")
            if name and value.isdigit():
                out["pr_" + name] = float(value)
    out["pr_not_adding"] = float(msg.count("DOES NOT ADD UP"))
    return out


CHANGE_KEYS = ["same", "lost", "gained", "moved", "bottom_other", "static_rebuilt", "dynamic_refit", "never", "new_blas", "new_none"]
TLAS_SOURCES = [("the frame's pass", "pass"), ("extras", "extra"), ("refreshes", "refresh")]
LIST_KINDS = [("with the pass", "with_pass"), ("behind builder stages sent since the pass, TLAS refreshed (BLASes the pass's)", "behind_refreshed"),
              ("behind such stages, not refreshed", "behind_not"), ("refreshed with refits", "refits"), ("no builder stage sent since the pass", "clean")]


def rttlases(msg: str) -> dict:
    """C2RT round 18 (rt/tlases.rs): our TLASes against the title's top levels by source (tl_<source>_*:
    TLASes, none there, with a masked instance, with one changed since made; instances, past our
    room, masked, bottom level as we made it, changed since, not known), extras never read back,
    and the passes' identity flips (tl_passes, tl_flips, tl_spikes over 64)."""
    out = {}
    for name, key in TLAS_SOURCES:
        m = re.search(re.escape(name) + r": TLASes (?P<tlases>\d+) \(no top level there (?P<no_top>\d+); with an instance masked (?P<with_masked>\d+), "
                      r"with one changed since made (?P<with_changed>\d+)(?:, with one of a bottom level with stray triangles (?P<with_stray>\d+))?\): "
                      r"instances (?P<instances>\d+), past our room (?P<cut>\d+), within it \d+ = masked (?P<masked>\d+) \(nodes not there (?P<not_there>\d+)\) "
                      r"\+ bottom level as we made it (?P<same>\d+) \+ changed since we made it (?P<changed>\d+) \+ not known (?P<unknown>\d+)"
                      r"(?: \([^)]*\); of a bottom level with stray triangles (?P<stray>\d+)"
                      r"(?:, TLASes of a top level past the most we hold \(\d+\) (?P<over_most>\d+))?)?", msg)
        if m:
            for k, v in m.groupdict().items():
                if v is not None:
                    out[f"tl_{key}_{k}"] = float(v)
    m = re.search(r"extras never read back (\d+)", msg)
    if m:
        out["tl_unread"] = float(m.group(1))
    m = re.search(r"passes (\d+), flips (\d+) \([\d.]+ a pass\), passes with more than \d+ (\d+)", msg)
    if m:
        out["tl_passes"], out["tl_flips"], out["tl_spikes"] = (float(x) for x in m.groups())
    # (C2RT round 24) extras by the roles programs that traced them (tl_<source>_p_<program's first 8>_*:
    # TLASes, with an instance changed since made, such instances; tl_p_<program>_chg both sources),
    # the told counts against the records, the changed bottom levels.
    # (C2RTFX round 5) of them those of a static level (tl_<source>_p_<program>_static; tl_p_<program>_dyn
    # both sources: changed less static, what refreshes and late refreshes refit).
    for src, prog, n, wc, c, st in re.findall(r"(extras|refreshes) ([^:;|]+?): TLASes (\d+), with one changed since made (\d+), "
                                              r"changed instances (\d+)(?: \(of static levels (\d+)\))?", msg):
        key = dict((a, b) for a, b in TLAS_SOURCES)[src]
        short = "none" if prog == "none noted" else prog[:8]
        out[f"tl_{key}_p_{short}_tlases"] = float(n)
        out[f"tl_{key}_p_{short}_with_changed"] = float(wc)
        out[f"tl_{key}_p_{short}_changed"] = float(c)
        out[f"tl_p_{short}_chg"] = out.get(f"tl_p_{short}_chg", 0.0) + float(c)
        if st:
            out[f"tl_{key}_p_{short}_static"] = float(st)
            out[f"tl_p_{short}_dyn"] = out.get(f"tl_p_{short}_dyn", 0.0) + float(c) - float(st)
    for src, all_, st in re.findall(r"(extras|refreshes) (\d+) = of static levels (\d+) \+ of dynamic ones \d+", msg):
        key = dict((a, b) for a, b in TLAS_SOURCES)[src]
        out[f"tl_{key}_chg_static"] = float(st)
        out[f"tl_{key}_chg_dynamic"] = float(all_) - float(st)
    # (C2RTFX round 8) levels told 30 frames or more running (tl_long_runs), of them with one header
    # hash all along (tl_long_one_hash: MADE never matched) and with several (tl_long_several).
    m = re.search(r"levels told \d+ frames or more running: (\d+) = one header hash, never MADE's (\d+) \+ several header hashes (\d+)", msg)
    if m:
        out["tl_long_runs"], out["tl_long_one_hash"], out["tl_long_several"] = (float(x) for x in m.groups())
    m = re.search(r"told against the records' changed counts: (\d+) records, (?:adds up|DOES NOT ADD UP: (\d+) of)", msg)
    if m:
        out["tl_told"] = float(m.group(1))
        out["tl_told_apart"] = float(m.group(2) or 0)
    m = re.search(r"bottom levels changed since made in them \(first \d+ a TLAS told\): (\d+) levels", msg)
    if m:
        out["tl_changed_levels"] = float(m.group(1))
    out["tl_not_adding"] = float(msg.count("DOES NOT ADD UP"))
    return out


STRAY_KEYS = [("outside the box", "outside"), ("of them by more than its size", "beyond"), ("a coordinate past 2^20", "huge"),
              ("stray (by more than its size or past 2^20)", "stray"), ("stray (outside it or past 2^20)", "stray"),
              ("made inactive", "inactive"),
              # (C2RT round 21) the stray ones by what the walk from the root found of their leaf
              ("reached through a box holding it (kept)", "held"), ("reached only through boxes not holding it", "reached_out"),
              ("not reached (the level walked whole)", "unreached"), ("not reached, in a level whose walk was cut short", "unreached_cut"),
              # (C2RT round 22) the levels with a stray triangle: walked now or with earlier words, walks cut by why
              ("levels with a stray triangle", "lv_stray"), ("levels walked now", "lv_walked"),
              ("levels with the words of an earlier walk", "lv_kept"), ("walks cut short by a full queue", "cut_queue"),
              ("walks cut short by a box node past the visited map", "cut_map"), ("walks cut short past the layers", "cut_layers"),
              ("walks cut short past the box nodes", "cut_nodes"), ("box nodes walked", "box_nodes"),
              ("walk word pool started again", "pool_resets")]


def rtstray(msg: str) -> dict:
    """C2RT round 19 (rt/stray.rs): the extraction's triangles against their level's header box, a
    pass (st_*: outside, by more than its size, past 2^20, stray, made inactive), the passes and
    those with a stray triangle, and whether the line's checks failed (st_not_adding). Round 20:
    stray = outside or past 2^20; level samples walked from the root, the leaf reached, walks cut
    short (st_walked, st_reached, st_cut: a window's counts)."""
    out = {}
    m = re.search(r"walked from the root \(round 20\) (\d+): the leaf reached (\d+), walks cut short (\d+)", msg)
    if m:
        out["st_walked"], out["st_reached"], out["st_cut"] = (float(m.group(k)) for k in (1, 2, 3))
    m = re.search(r"passes (\d+) \(with a stray triangle (\d+)\)", msg)
    if m:
        out["st_passes"], out["st_passes_stray"] = float(m.group(1)), float(m.group(2))
    for name, key in STRAY_KEYS:
        m = re.search(re.escape(name) + r" ([\d.]+)", msg)
        if m:
            out["st_" + key] = float(m.group(1))
    out["st_not_adding"] = float(msg.count("DOES NOT ADD UP"))
    return out


CHURN_KEYS = [("leaves compared", "compared"), ("the same", "same"), ("a triangle made inactive now, not before", "inactive_now"),
              ("a triangle inactive before, not now", "active_now"), ("moved, the level's header as before", "moved_same_header"),
              ("moved, the level's header changed", "moved_header_changed"), ("leaves not compared", "not_compared"),
              ("levels compared", "levels")]


def rtchurn(msg: str) -> dict:
    """C2RT round 23 (rt/churn.rs): the pass's leaves against the pass before's extraction of their
    level, a pass (ch_*: compared = same + made inactive now + active again + moved with the header
    as before + moved with it changed; not compared; levels compared), the levels that changed in
    the window (ch_levels_changed) and whether the line's checks failed (ch_not_adding)."""
    out = {}
    m = re.search(r"passes (\d+); a pass: ", msg)
    if m:
        out["ch_passes"] = float(m.group(1))
    head = msg.split("; most changed:")[0]
    for name, key in CHURN_KEYS:
        m = re.search(r"(?:: |, )" + re.escape(name) + r" ([\d.]+)", head)
        if m:
            out["ch_" + key] = float(m.group(1))
    m = re.search(r"levels that changed (\d+)", head)
    if m:
        out["ch_levels_changed"] = float(m.group(1))
    out["ch_not_adding"] = float(msg.count("DOES NOT ADD UP"))
    return out


def rtlists(msg: str) -> dict:
    """C2RT round 18 (core2/rtcores.rs): ray-query lists by program as sent, by where their BLASes
    stand (rl_<kind>), and lists sent after the list holding a later frame's pass (rl_late)."""
    out = {}
    head = msg.split("; by program:")[0]
    for name, key in LIST_KINDS:
        m = re.search(re.escape(name) + r" (\d+)", head)
        if m:
            out["rl_" + key] = float(m.group(1))
    m = re.search(r"\((\d+) in all\); sent after the list holding a later frame's pass (\d+)", msg)
    if m:
        out["rl_all"], out["rl_late"] = float(m.group(1)), float(m.group(2))
    return out


def callparts(msg: str) -> dict:
    """C2CH (core2/callparts.rs): the dispatches' time a frame (lcp_dispatch_ms, µs a call) and their
    ray-tracing names (lcp_rtn = its own code + leaf records + allocation look-ups + rt cores' names;
    core2drive1-3 had it at ~100 ms a frame while driving). cp_rtn_parts checks the parts' sum."""
    out = {}
    m = re.search(r"(?:: |; )dispatches " + NUM + r" in \d+ \(" + NUM + r" us a call; \d+ split\) = (.*?)\(adds up", msg)
    if not m:
        return out
    out["lcp_dispatch_ms"], out["lcp_dispatch_us"] = float(m.group(1)), float(m.group(2))
    parts = dict((k.strip(), float(v)) for k, v in re.findall(r"([A-Za-z0-9:' -]+?) ([\d.]+)(?: \+|\s*$)", m.group(3)))
    keys = {"ray-tracing names": "lcp_rtn_own", "ray-tracing names: leaf records": "lcp_rtn_leaf",
            "ray-tracing names: allocation look-ups": "lcp_rtn_alloc", "ray-tracing names: rt cores' names": "lcp_rtn_named"}
    for name, key in keys.items():
        if name in parts:
            out[key] = parts[name]
    out["lcp_rtn"] = sum(out.get(k, 0.0) for k in keys.values())
    out["lcp_parts_ms"] = sum(parts.values())
    # C2PACE round 5: the indirect executions' time a frame, µs a call, and their largest parts.
    m = re.search(r"; indirect executions " + NUM + r" in (\d+) \(" + NUM + r" us a call; \d+ split\) = (.*?)\(adds up", msg)
    if m:
        out["lcp_ind_ms"], out["lcp_ind_n"], out["lcp_ind_us"] = float(m.group(1)), float(m.group(2)), float(m.group(3))
        parts = dict((k.strip(), float(v)) for k, v in re.findall(r"([A-Za-z0-9:' -]+?) ([\d.]+)(?: \+|\s*$)", m.group(4)))
        for name, key in {"rt cores": "lcp_ind_rtc", "D3D12 ExecuteIndirect": "lcp_ind_d3d12_execute", "D3D12 pipelines": "lcp_ind_d3d12_pipelines",
                          "D3D12 root constants": "lcp_ind_d3d12_roots", "root constants": "lcp_ind_roots", "binding": "lcp_ind_binding",
                          "lookup": "lcp_ind_lookup", "indirect": "lcp_ind_own"}.items():
            if name in parts:
                out[key] = parts[name]
        out["lcp_ind_parts_ms"] = sum(parts.values())
    return out


def bursts(msg: str) -> dict:
    """C2PACE round 5 (core2/threads/frame.rs): the subrenders' bursts a frame over the window: the
    slowest's median and mean, the others', the slowest's parts (means, ms) and the others' (each),
    frames whose ray-tracing pass a subrender recorded and of them the slowest, bursts whose parts
    did not fit their length (sb_*)."""
    out = {}
    m = re.search(r"(\d+) frames: the slowest subrender's bursts a frame median " + NUM + r" ms \(mean " + NUM + r"\), the others' median "
                  + NUM + r" \(mean " + NUM + r"\)", msg)
    if not m:
        return out
    for k, v in zip(["sb_frames", "sb_slow_ms", "sb_slow_mean", "sb_other_ms", "sb_other_mean"], m.groups()):
        out[k] = float(v)
    part = (r"list calls " + NUM + r" in " + NUM + r" \(indirect executions " + NUM + r", dispatches " + NUM + r", draws " + NUM
            + r", barriers " + NUM + r", other " + NUM + r"; of them ray tracing's stage-1 hooks " + NUM + r" in " + NUM
            + r"(?:, recording the frame's pass " + NUM + r" in " + NUM + r")?\), our other work " + NUM + r", shorter waits " + NUM
            + r", the rest " + NUM + r"(?: \(of it read-back reads waiting for their land " + NUM + r"\))?")
    names = ["list", "calls", "indirect", "dispatch", "draw", "barrier", "other", "rt", "rt_n", "rt_pass", "rt_passes", "ours_else", "waits", "rest", "rb"]
    for who, lead in (("slow", r"the slowest's parts \(means, ms a frame\): "), ("other", r"the others' \(each\): ")):
        m = re.search(lead + part, msg)
        if m:
            for k, v in zip(names, m.groups()):
                if v is not None:
                    out[f"sb_{who}_{k}"] = float(v)
    for k, p in {"sb_pass_frames": r"recorded by a subrender in (\d+) frames", "sb_pass_slow": r"by the slowest in (\d+)",
                 "sb_unfit": r"bursts whose parts do not fit their length (\d+)"}.items():
        m = re.search(p, msg)
        if m:
            out[k] = float(m.group(1))
    return out


def uploads(msg: str) -> dict:
    """C2RT round 17 (core2/uploads.rs): lists' uploads at the title's reset (ul_*): resets with
    uploads, of them a submission in the air, blocks held (VICTORY_CORE2_UPLOAD_HOLD) and let go,
    blocks handed out again while in the air by who named them last."""
    pats = {
        "ul_resets": r"resets with uploads (\d+)",
        "ul_in_air": r"still in the air (\d+)",
        "ul_held": r"VICTORY_CORE2_UPLOAD_HOLD \w+\) (\d+) blocks",
        "ul_let_go": r"let go after their run (\d+)",
        "ul_again": r"while the list that had them was in the air (\d+)",
        "ul_again_leaf": r"by a leaf rehydration's descriptions (\d+)",
        "ul_again_builder": r"by a builder stage's (\d+)",
        "ul_named_leaf": r"named by leaf rehydrations (\d+)",
        "ul_named_builder": r"by builder stages (\d+)",
    }
    out = {}
    for k, p in pats.items():
        m = re.search(p, msg)
        if m:
            out[k] = float(m.group(1))
    out["ul_not_adding"] = float(msg.count("DOES NOT ADD UP"))
    return out


def rtchanges(msg: str) -> dict:
    """C2RT round 16 (rt.rs): each top level's instances matched to its pass before by what they
    are (a hash of the title's node dwords 0-15), one kind each (ic_<kind>: found the same, lost,
    gained, moved, static rebuilt, dynamic refit, never; new with or without our BLAS); found at
    the same index (ic_same_index), now, before, dropped, the table full (ic_full), the top levels
    compared (ic_tops, a frame apart ic_tops_next), and whether the line's checks failed
    (ic_not_adding)."""
    out = {}
    m = re.search(r"top levels compared (\d+) \(a frame apart (\d+), more (\d+)\)", msg)
    if m:
        out["ic_tops"], out["ic_tops_next"], out["ic_tops_later"] = (float(x) for x in m.groups())
    m = re.search(r"; now (\d+): by kind: (.*?); found (\d+) \(at the same index (\d+)\), new (\d+)", msg)
    if m:
        out["ic_now"] = float(m.group(1))
        values = re.findall(r" (\d+)(?=, |$)", m.group(2))
        for k, v in zip(CHANGE_KEYS, values):
            out["ic_" + k] = float(v)
        out["ic_found"], out["ic_same_index"], out["ic_new"] = float(m.group(3)), float(m.group(4)), float(m.group(5))
    m = re.search(r"; before (\d+): found \d+, dropped (\d+)", msg)
    if m:
        out["ic_before"], out["ic_dropped"] = float(m.group(1)), float(m.group(2))
    m = re.search(r"not \(the table full\) (\d+)", msg)
    if m:
        out["ic_full"] = float(m.group(1))
    out["ic_not_adding"] = float(msg.count("DOES NOT ADD UP"))
    return out


def leafinputs(msg: str) -> dict:
    """C2RT round 15 (core2/rtcores.rs): sampled static leaves made again from their inputs on the
    card (li_*): outcomes, leaves outside their header box made from their inputs or not, the
    card's inputs against the title's."""
    pats = {
        "li_samples": r"constants\): samples (\d+);",
        "li_no_dispatch": r"leaf dispatch not found (\d+)",
        "li_no_desc": r"its description none (\d+)",
        "li_no_input": r"an input not readable (\d+)",
        "li_format": r"a vertex format not read here (\d+)",
        "li_plain": r"the leaf the inputs' as they are (\d+)",
        "li_rows": r"turned by the constants' rows (\d+)",
        "li_desc": r"by the description's transform (\d+)",
        "li_both": r"by both (\d+)",
        "li_none": r"none of these (\d+)",
        "li_leaf_out": r"the leaf outside its header box (\d+)",
        "li_out_matched": r"made from them (\d+)",
        "li_out_none": r"made from them \d+, not (\d+)",
        "li_input_out": r"outside the header box (\d+); the card's",
        "li_same": r"the card's inputs the title's (\d+)",
        "li_differ": r"the card's inputs the title's \d+, not (\d+)",
        "li_zero": r"the leaf's three vertices zero (\d+)",
        "li_held": r"descriptions held at the dispatch (\d+)",
        "li_held_kept": r"the card's there now the same (\d+)",
        "li_held_changed": r"the card's there now the same \d+, changed (\d+)",
        "li_t0_again": r"in the air, since the dispatch (\d+)",
    }
    out = {}
    for k, p in pats.items():
        m = re.search(p, msg)
        if m:
            out[k] = float(m.group(1))
    out["li_not_adding"] = float(msg.count("DOES NOT ADD UP"))
    return out


_EVEN = r"median ([\d.]+) ms, (?:(\d+) % flips, median change ([\d.]+) ms|-)"
PACE_RX = re.compile(r"at (flip|show) now (on|off)( \(settling\))? over [\d.]+ s: target median ([\d.]+) ms; "
                     r"flip waits (\d+), held (\d+) \(\d+ %\) for ([\d.]+) ms a frame; "
                     r"pictures (\d+), held (\d+) \(\d+ %\) for ([\d.]+) ms a picture, tokens held (\d+); "
                     r"the title's presents let go: " + _EVEN + r"; as they came: " + _EVEN + r"; pictures shown: " + _EVEN)


def pace(msg: str) -> dict:
    """C2PACE: the even pacer's line (crates/victory-gpu/src/pace.rs): pace_show 1 when the beat is held at the
    picture (core 2), pace_on 1 while pacing (pace_settling 1 in the window of a switch), the target, the flip
    waits and pictures held and for how long, the tokens held, and the evenness of the title's presents as let go
    (out_*) and as they came (in_*) and of the pictures as the card finished them (pic_*): the median interval,
    flips % and the median change between successive intervals."""
    m = PACE_RX.search(msg)
    if not m:
        return {}
    names = ["pace_target_ms", "pace_waits", "pace_held", "pace_hold_ms", "pace_pictures", "pace_pics_held", "pace_pic_hold_ms",
             "pace_tokens_held", "out_med_ms", "out_flips_pct", "out_change_ms", "in_med_ms", "in_flips_pct", "in_change_ms",
             "pic_med_ms", "pic_flips_pct", "pic_change_ms"]
    out = {"pace_show": 1.0 if m.group(1) == "show" else 0.0, "pace_on": 1.0 if m.group(2) == "on" else 0.0,
           "pace_settling": 1.0 if m.group(3) else 0.0}
    out.update({k: float(v) for k, v in zip(names, m.groups()[3:]) if v is not None})
    return out


# (C2PACE round 23: core 2's parts of the title's mapping calls, ms by kind (mp_pages_*, mp_scatter_*), the
# parts over their whole (mp_bad), and the window's longest frame by presents with its busiest mapping thread.)
MAP_PARTS = {"fresh": "fresh pages looked up", "going": "views outside the arena going", "going_take": "their written pages taken",
             "going_diff": "diffed into the arena", "going_snaps": "their snapshots let go", "memmap": "the memory map",
             "arena": "the arena's tiles", "arena_lock": "its lock waited for", "arena_first": "first bytes copied",
             "arena_zero": "pool pages zeroed", "arena_keep": "mapping changes kept or sent", "guard": "new views guarded",
             "outside": "views outside the arena noted", "outside_even": "their arena pages evened", "outside_alias": "guarded",
             "arena_physical": "pool pages for the physical pages", "arena_tiles": "the tiles' maps set"}


def mapparts(msg: str) -> dict:
    out = {}
    for kind, lead in (("scatter", "XMemMapPhysicalPagesScatter: core 2 "), ("pages", "XMemMapPhysicalPages: core 2 ")):
        m = re.search(re.escape(lead) + NUM + r": (.*?)(?:; XMemMapPhysicalPages|; parts over)", msg)
        if not m:
            continue
        out[f"mp_{kind}_core2_ms"] = float(m.group(1))
        body = m.group(2)
        for key, name in MAP_PARTS.items():
            p = re.search(r"(?:^|[(,] ?)" + re.escape(name) + r" " + NUM + r" in (\d+)", body)
            if p:
                out[f"mp_{kind}_{key}_ms"] = float(p.group(1))
        r = re.search(r", the rest " + NUM + r"$", body)
        if r:
            out[f"mp_{kind}_rest_ms"] = float(r.group(1))
    m = re.search(r"parts over their whole (\d+)", msg)
    if m:
        out["mp_bad"] = float(m.group(1))
    m = re.search(r"longest frame by presents " + NUM + r" ms: .*?tid \d+: (\d+) XMemMapPhysicalPages and (\d+) Scatter calls from "
                  + NUM + r" to " + NUM + r", in them " + NUM + r" .*?between them " + NUM, msg)
    if m:
        (out["mf_frame_ms"], out["mf_pages_calls"], out["mf_scatter_calls"], out["mf_from_ms"], out["mf_to_ms"], out["mf_in_ms"],
         out["mf_between_ms"]) = (float(x) for x in m.groups())
        # (C2PACE round 24: after its last call, and from its first call to the frame's end ours on that thread.)
        t = re.match(r", after the last " + NUM + r"(?:; from its first call's end to the frame's end " + NUM + r": guard faults (\d+) "
                     r"\(their handler " + NUM + r"\), core 2 making views " + NUM + r", at its other timed spots " + NUM
                     + r", in list calls " + NUM + r", waiting " + NUM
                     # (C2PACE round 25: host textures made on that thread, waiting for residency and the mapping.)
                     + r"(?:; host textures made (\d+) in " + NUM + r" \(waiting for residency " + NUM + r", for the mapping "
                     + NUM + r"\))?)?", msg[m.end():])
        if t:
            out["mf_after_ms"] = float(t.group(1))
            if t.group(2) is not None:
                (out["mf_tail_ms"], out["mf_faults"], out["mf_fault_ms"], out["mf_views_ms"], out["mf_spots_ms"], out["mf_lists_ms"],
                 out["mf_waits_ms"]) = (float(x) for x in t.groups()[1:8])
            if t.group(9) is not None:
                (out["mf_made"], out["mf_made_ms"], out["mf_resident_ms"], out["mf_mapped_ms"]) = (float(x) for x in t.groups()[8:12])
    else:
        m = re.search(r"longest frame by presents " + NUM + r" ms", msg)
        if m:
            out["mf_frame_ms"] = float(m.group(1))
    return out


def longframe(msg: str) -> dict:
    """(C2PACE round 23: the window's longest frame laid out: its length, the render thread's waits in it.)"""
    out = {}
    m = re.search(r"the frame " + NUM + r" ms;", msg)
    if m:
        out["lf_frame_ms"] = float(m.group(1))
    m = re.search(r"\(the render thread\): " + NUM + r" in", msg)
    if m:
        out["lf_render_wait_ms"] = float(m.group(1))
    m = re.search(r"threads whose waits exceed the frame (\d+)", msg)
    if m:
        out["lf_bad"] = float(m.group(1))
    return out


# (C2PACE round 26: the window's frames over 50 ms by cause: each figure "hitches' (all frames')", means in ms; field
# hz_<x> the hitches', hz_<x>_all all frames'.)
HITCH_PAIRS = [
    ("frame", r"the frame "), ("r", r" = R "), ("s", r" \+ s "),
    ("c", r"\): C "), ("wait", r"waiting for its pass to begin "), ("pass", r", the pass "), ("sends", r", the sends "),
    ("card", r", the card "), ("fin", r", the finisher "), ("hold", r"the pacer's hold "),
    ("rt_sub", r"the render thread waiting for the subrenders "), ("rt_main", r"for the main thread "),
    ("rt_other", r"for other things "), ("rt_run", r"the rest \(running\) "),
    ("sr", r"the slowest subrender's bursts in \d+ \(\d+\): "), ("sr_lists", r"of them our list calls "),
    ("sr_ours", r", our other work "), ("sr_waits", r", shorter waits "), ("sr_rest", r"\), the rest "),
    # (C2FRAME round 3: of the slowest subrender's rest, its reads of the title's read-back slots waiting for their land.)
    ("sr_rb", r"\(of it read-back reads waiting for their land "),
    ("map", r"the title's mapping calls "), ("core2", r"core 2's parts of them "), ("even", r"views outside the arena evened "),
    ("faults", r"guard faults "),
    # (C2PACE round 27: the parts of the pass that took each chain's token, and lock waits.)
    ("p_pass", r"the pass's parts in \d+ \(\d+\): the pass "), ("p_sync", r"= the page sync "), ("p_watch", r"\(the write watch "),
    ("p_gww", r"of it GetWriteWatch "), ("p_guards", r"; the guards "), ("p_vp", r"of them VirtualProtect "),
    ("p_diffs", r"; the diffs "), ("p_exact", r"; exact ranges "), ("p_sync_rest", r"; the rest "), ("p_tex", r"\+ the textures "),
    ("p_rest", r"\+ the rest "), ("p_wait_guarded", r"waiting inside them for the guards' map "),
    ("p_wait_pool", r", the workers' pool "), ("p_wait_other", r"other locks "), ("p_pages", r"pages diffed "),
    ("p_faulted", r"guarded pages faulted "), ("wait_guarded", r"waits for the guards' map "), ("wait_pool", r"for the workers' pool "),
    # (C2PACE round 28: the diffs' inside: wall after the guards and bookkeeping; the threads' summed time in them, running,
    # copying, stalled copies (ms, count), faulted copies, shard lock waits; mapping calls ended during the page sync.)
    ("d_diffs", r"the diffs' inside in \d+ \(\d+\): the diffs "), ("d_after", r"= after the guards "),
    ("d_post", r"\+ the bookkeeping after "), ("d_busy", r"the diffing threads in them "), ("d_run", r"\(summed\), running "),
    ("d_copy", r"copying the title's pages "), ("d_slow", r"of it copies over 50 µs "),
    ("d_slow_n", r"copies over 50 µs [\d.]+ \([\d.]+\) in "), ("d_failed", r"copies that faulted "),
    ("d_shard", r"waiting for a snapshot shard "), ("map_during", r"ended during the page sync "),
    # (C2PACE round 29: the bookkeeping after the diffs by call; the views' locks got, the alias call's parts; the sync
    # thread's counted lock waits and CPU time in it.)
    ("post", r"the bookkeeping's calls in \d+ \(\d+\): the bookkeeping after the diffs "),
    ("post_sort", r"= the counts and sorts "), ("post_outside", r"\+ the views outside the arena put "),
    ("post_outside_wait", r"of it their locks got "), ("post_alias", r"\+ the alias snapshots dropped "),
    ("post_al_mask", r"the alias regions asked "), ("post_al_pending", r"the faulted pages listed "),
    ("post_al_filter", r"the open pages filtered "), ("post_al_shards", r"the snapshots removed "),
    ("post_keep", r"\+ the pages kept written "), ("post_hot", r"\+ the hot pages' quiet counts "),
    ("post_clean", r"\+ the clean counts "), ("post_sample", r"\+ the sample and the last pages "),
    ("post_waits", r"the sync thread in it waiting for counted locks "), ("post_run", r"counted locks [\d.]+ \([\d.]+\), running "),
]


def hitches(msg: str) -> dict:
    """(C2PACE round 26: the window's frames over 50 ms by cause; hz_bad: frames whose R and s do not add up and waits
    past R.)"""
    out = {}
    m = re.search(r"(\d+) frames, (\d+) over ", msg)
    if m:
        out["hz_frames"], out["hz_n"] = float(m.group(1)), float(m.group(2))
    for name, pre in HITCH_PAIRS:
        m = re.search(pre + r"(-?[\d.]+) \((-?[\d.]+)\)", msg)
        if m:
            out[f"hz_{name}"], out[f"hz_{name}_all"] = float(m.group(1)), float(m.group(2))
    bad = [float(x) for x in re.findall(r"(?:do not add up|waits past R|parts do not fit) (\d+)", msg)]
    if bad:
        out["hz_bad"] = sum(bad)
    return out


def light_series(msg: str) -> tuple[int, dict[str, list[float | None]]]:
    """(C3NORT) The once-a-second series of a counters' line: how many it says it has (`n`), and each by name
    ("values" for the room's mean light); None where the pass did not run."""
    n = re.search(r" n=(\d+)", msg)
    out: dict[str, list[float | None]] = {}

    def values(text: str) -> list[float | None]:
        return [None if v == "-" else float(v) for v in text.split()]

    if m := re.search(r' values="([^"]*)"', msg):
        out["room_mean"] = values(m.group(1))
    if m := re.search(r' means="([^"]*)"', msg):
        for part in m.group(1).split("; "):
            name, _, text = part.partition(": ")
            out[name] = values(text)
    return int(n.group(1)) if n else 0, out


def cell_series(msg: str) -> tuple[int, dict[str, list[float | None]]]:
    """(C3NORT) The once-a-second series of the line of the rooms' cells: how many it says it has, then the camera's room
    (None: in none; room_light is that room's, so two rooms' lights are not to be compared), the cells in use, the light of the camera's room (None: in none, or not known) and the outside's (None: not known)."""
    n = re.search(r" n=(\d+)", msg)
    out: dict[str, list[float | None]] = {"cam_room": [], "room_cells": [], "room_light": [], "outside": []}
    m = re.search(r' values="([^"]*)"', msg)
    for v in (m.group(1).split() if m else []):
        _rooms, cells, _seen, room, light, outside = v.split("/")
        out["cam_room"].append(float(int(room, 16)) or None)
        out["room_cells"].append(float(cells))
        out["room_light"].append(float(light) or None)
        out["outside"].append(float(outside) or None)
    return int(n.group(1)) if n else 0, out


def screenlight(msg: str) -> dict | None:
    """(C3NORT) The medians of one line of the light on the screen; a 0 is a kind no point showed."""
    n, series_ = light_series(msg)
    out = {}
    for name, v in series_.items():
        seen = [x for x in v if x]
        if len(v) == n and seen:
            out["scr_" + name] = statistics.median(seen)
    return out or None


PARSERS = {"screenlight": screenlight, "mapparts": mapparts, "longframe": longframe, "hitches": hitches, "pace": pace, "bursts": bursts, "callparts": callparts, "rtstray": rtstray, "rtchurn": rtchurn, "rttlases": rttlases, "rtlists": rtlists, "uploads": uploads, "rtchanges": rtchanges, "leafinputs": leafinputs, "rtbuilder": rtbuilder, "rtcheck": rtcheck, "rtprobe": rtprobe, "recording": recording, "joins": joins, "cmdpool": cmdpool, "memmap": memmap, "checks": checks, "poolcensus": poolcensus, "split": split, "census": census, "time": timing, "readset": readset, "geometry": geometry, "evenwatch": evenwatch, "pagecheck": pagecheck, "cardsplit": cardsplit, "submits": submits, "waits": waits, "meters": meters, "pixelwatch": pixelwatch}


class Run:
    def __init__(self, tag: str):
        self.path = tag if os.path.exists(tag) else os.path.join(LOGS, f"probe-{tag}.log")
        if not os.path.exists(self.path):
            raise SystemExit(f"runlog: no log {self.path}")
        self.lines: list[tuple[int, str, str, str]] = []  # (seconds from start, level, target, message)
        self.head: list[str] = []
        # Lines without a stamp after the first stamped one (exceptions and their stacks, the removal
        # journal, panics, driver output), at the time of the stamped line before them. Kept apart
        # from `lines` so no metric reads them; `warnings` and `grep` show them.
        self.raw: list[tuple[int, str]] = []
        t0 = None
        with open(self.path, encoding="utf-8", errors="replace") as f:
            for raw in f:
                line = ANSI.sub("", raw.rstrip("\n"))
                m = STAMP.match(line)
                if not m:
                    if t0 is None and line.strip():
                        self.head.append(line.strip())
                    elif t0 is not None and line.strip():
                        self.raw.append((self.lines[-1][0] if self.lines else 0, line.strip()))
                    continue
                s = int(m.group(4)) * 3600 + int(m.group(5)) * 60 + int(m.group(6))
                if t0 is None:
                    t0 = s
                self.lines.append(((s - t0) % 86400, m.group(7), m.group(8), m.group(9)))
        self.records: list[tuple[int, str, dict]] = []
        for t, _lvl, _tgt, msg in self.lines:
            for name, marker, rx, fields in METRICS:
                if marker in msg:
                    if rx is not None:
                        m = rx.search(msg)
                        if m:
                            # (optional groups an older line lacks are left out)
                            self.records.append((t, name, {f: float(v) for f, v in zip(fields, m.groups()) if v is not None}))
                    else:
                        d = PARSERS[name](msg)
                        if d:
                            self.records.append((t, name, d))
                    break
        self.end = self.lines[-1][0] if self.lines else 0

    def world_start(self, after: int | None) -> int:
        """5 s after the first of core 2's windows with the world's work (2,000 indirect executions or
        more a frame; loading screens have under ~100); without core 2's line, 5 s after the last
        window of 50 fps or more; else 60 s."""
        if after is not None:
            return after
        busy = [t for t, n, d in self.records if n == "time" and d.get("indirect", 0) >= 2000]
        if busy:
            return busy[0] + 5
        # (C3BENCH) Core 3: the first window drawing the world (1,000 draws a frame or more; larp's
        # loading screens and its pipeline load draw a few).
        busy = [t for t, n, d in self.records if n == "larp" and d.get("draws", 0) >= 1000]
        if busy:
            return busy[0] + 5
        fast = [t for t, n, d in self.records if n == "speed" and d.get("fps", 0) >= 50]
        return (max(fast) + 5) if fast else 60

    def world(self, after: int | None):
        w = self.world_start(after)
        return w, [(t, n, d) for t, n, d in self.records if t >= w]


def stats(values: list[float]) -> str:
    if not values:
        return "-"
    v = sorted(values)
    med = statistics.median(v)
    return f"{med:g}" if len(v) == 1 else f"{med:.4g} [{v[0]:.4g}-{v[-1]:.4g}]"


def collect(records) -> dict[str, list[float]]:
    out: dict[str, list[float]] = {}
    for _t, _n, d in records:
        for k, v in d.items():
            out.setdefault(k, []).append(v)
    return out


ORDER = ["fps", "step_ms", "frames", "frame_med", "frame_mean", "p95", "p99", "longest", "R_med", "s_med", "chain_med", "chain_mean",
         "wait_med", "wait_mean", "wait_along", "wait_behind", "wait_kinds_bad", "pass_med", "pass_mean", "sends_med", "cardfin_med", "card_med", "fin_med", "fin_mean",
         "R_mean", "sends_mean", "card_mean", "held_med", "held_mean", "held_n", "op_hot", "op_hot_put", "op_kernel", "op_kernel_put", "op_settling",
         "op_settling_put", "op_bad", "wait_behind_look", "ha_pct", "ha_early_pct", "ha_ahead", "ha_late", "ha_bad", "ha_ms",
         "ar_run_ms", "ar_parts_ms", "ar_rest_ms", "ar_bad", "ar_lead_ms", "ar_slack_ms",
         "chain_not_adding", "early", "early_judged", "join", "join_judged", "t_frame", "ours",
         "pipes_looked_up", "pipes_replaced", "pipes_replaced_hot", "gd_early", "gd_deferred", "gd_clamped", "gd_null_typed", "gd_null_uav", "gd_null_dim", "host_execute", "host_pipelines", "host_root_signatures", "host_rebound", "host_same_layout", "host_same_shape", "host_constants", "host_stale", "host_sampler_tables",
         "rs_made", "rs_with_samplers", "rs_objects", "rs_bytes", "rs_layouts", "rs_sampler_sets", "rs_shapes", "sr", "sr_judged", "sr_shared",
         "cp_sleeps", "cp_made", "cp_asked", "cp_listed", "cp_free", "cp_passed", "cp_waiting", "cp_virtual_passed", "cp_virtual_waiting",
         "cp_unsubmitted", "cp_taken", "cp_out", "cp_usable_late", "cp_none_usable", "cp_budget", "cp_torn", "cp_not_adding",
         "j_patched", "j_same", "j_not_adding", "ind_joined",
         "sync_ms", "sync_points", "watch_ms", "guards_ms", "diffs_ms", "diff_pages", "textures_ms", "present_pass_ms", "token_first", "retile_ms",
         "kc_watch_calls", "kc_watch_ms", "kc_protect_calls", "kc_protect_pages", "kc_protect_ms", "kc_close_quiet", "kc_close_settled",
         "kc_close_alias", "kc_deferred", "kc_cold_ms", "kc_bad", "kc_asked_blocks", "kc_set_blocks", "kc_late_reset_calls",
         "kc_late_reset_ms", "kc_late_protect_calls", "kc_late_protect_ms", "kc_late_closed",
         "list_calls_ms", "draws", "dispatches", "indirect", "lcp_dispatch_ms", "lcp_dispatch_us", "lcp_rtn", "lcp_rtn_own", "lcp_rtn_leaf", "lcp_rtn_alloc", "lcp_rtn_named", "lcp_parts_ms", "card_exec_ms", "card_frame_ms", "card_idle_ms",
         "readset_applied", "readset_mb", "readset_new_mb", "whole_passes", "whole_ms", "unread_by_address", "unread_root",
         "unread_unknown", "unread_walks", "unread_rt", "rt_named", "rt_packed", "set_whole_pct",
         # (C2PACE round 12: the set applied, pages found in and outside it, outside in unbounded ray-tracing places; whole passes by why.)
         "set_applied_pct", "set_in", "set_out", "set_out_unbounded", "whole_by_rt", "whole_by_other", "whole_by_both", "whole_by_adds",
         "still_differing", "still_in_set",
         "still_reach", "still_reach_missed", "rt_tiles", "still_rt", "still_rt_missed", "differ_dwords", "check_ms", "check_most_ms",
         "rc_named", "rc_alloc", "rc_unwatched", "rc_packed", "rc_unbounded", "rc_builder", "rc_walks", "rc_places", "rc_up_words",
         "rc_up_outside", "rc_up_outside_unbounded", "rc_roots", "rc_roots_alloc", "rc_roots_whole", "rc_not_adding",
         "rc_rt_in_pool", "rc_rt_in_placement", "rc_rt_in_neither", "rc_rt_pool_largest_mib", "rc_root_in_pool", "rc_root_in_placement",
         "rc_root_in_neither", "rc_root_pool_largest_mib", "rc_heap_asked", "rc_heap_found", "touch_outside", "touch_known", "touch_window_gap", "touch_unknown",
         "mm_regions", "mm_gib", "mm_pool_live", "mm_pool_mib", "mm_pool_made", "mm_replaced", "mm_unknown_release", "mm_unknown_block",
         "mm_unknown_placement", "mm_mismatch",
         # (C2RT rounds 19-22) stray triangles a pass, and the walks of their levels (rtstray)
         "st_passes", "st_passes_stray", "st_outside", "st_beyond", "st_huge", "st_stray", "st_inactive", "st_held", "st_reached_out",
         "st_unreached", "st_unreached_cut", "st_lv_stray", "st_lv_walked", "st_lv_kept", "st_cut_queue", "st_cut_map", "st_cut_layers",
         "st_cut_nodes", "st_box_nodes", "st_pool_resets", "st_not_adding",
         # (C2RT round 23) the pass's leaves against the pass before's extraction of their level (rtchurn)
         "ch_passes", "ch_compared", "ch_same", "ch_inactive_now", "ch_active_now", "ch_moved_same_header", "ch_moved_header_changed",
         "ch_not_compared", "ch_levels", "ch_levels_changed", "ch_not_adding",
         # (C2RT round 24) extras by the programs that traced them (rttlases)
         "tl_told", "tl_told_apart", "tl_changed_levels", "tl_p_6d7fe774_chg", "tl_p_0873f80d_chg",
         # (C2RTFX round 8) levels told 30 frames running: one hash all along, several
         "tl_long_runs", "tl_long_one_hash", "tl_long_several"]


def keys_of(c: dict) -> list[str]:
    return [k for k in ORDER if k in c] + sorted(k for k in c if k not in ORDER)


RAW_HEAD = re.compile(r"(?i)exception|panicked|panic|assert|abort|fatal|error|removed|access violation")


def warnings(run: Run, limit: int = 1000) -> list[str]:
    """Every ERROR kind and every exception or panic among the unstamped lines, always; then every
    WARN kind, the most frequent first. (A rare error never ranks below frequent warnings: fg2's
    device-removal errors were cut that way before 2026-12-05. Every kind is a fault to fix, the
    user, 2026-12-05: "we want error free"; so none is cut.)"""
    groups: dict[str, list] = {}
    for t, lvl, tgt, msg in run.lines:
        if lvl in ("WARN", "ERROR"):
            key = f"{lvl} {tgt}: " + re.sub(r"0x[0-9a-fA-F]+|\d+(\.\d+)?", "#", msg)
            g = groups.setdefault(key, [0, t])
            g[0] += 1
    for t, line in run.raw:
        if RAW_HEAD.search(line) and not line.startswith("#"):
            key = "RAW (unstamped): " + re.sub(r"\d+(\.\d+)?", "#", line)
            g = groups.setdefault(key, [0, t])
            g[0] += 1
    rows = sorted(groups.items(), key=lambda kv: -kv[1][0])
    always = [kv for kv in rows if not kv[0].startswith("WARN")]
    warns = [kv for kv in rows if kv[0].startswith("WARN")]
    out = [f"{n}x (first at {t}s) {k}" for k, (n, t) in always]
    out += [f"{n}x (first at {t}s) {k}" for k, (n, t) in warns[:limit]]
    if len(warns) > limit:
        out.append(f"... {len(warns) - limit} more WARN kinds (grep WARN)")
    return out


def summary(tag: str, after: int | None = None) -> str:
    run = Run(tag)
    w, recs = run.world(after)
    c = collect(recs)
    c = few(c)
    out = [f"run {os.path.basename(run.path)}: {run.end} s of log, the world from {w} s "
           f"({sum(1 for r in recs if r[1] in ('speed', 'larp'))} windows of 5 s)"]
    out += [h for h in run.head if h.startswith(("build", "console"))][:2]
    # (C2PACE round 14: core 2's window, and how it was found; none: the run is not valid.)
    for _t, _lvl, _tgt, msg in run.lines:
        if "core 2: NO WINDOW" in msg or "no room for the window of graphics memory" in msg:
            out.append("  RUN INVALID: core 2 had no window (" + msg + ")")
            break
        if "goes into one window" in msg:
            out.append("  core 2 window: " + msg[msg.index("goes into one window") + len("goes into one window"):].strip())
            break
    # (The world medians, one line per figure. C2PACE round 14 dropped this line by mistake; restored 2026-12-05.)
    out += [f"  {k:<16} {stats(c[k])}" for k in keys_of(c)]
    pc = [d.get("still_differing", 0) for _t, n, d in recs if n == "pagecheck"]
    if pc:
        out.append(f"  page check: {sum(1 for x in pc if x)} of {len(pc)} samples with pages STILL DIFFERING")
    out += early_turns(recs)
    out += early_turns(recs, "join", "joined indirect executions", "VICTORY_CORE2_JOIN", JOIN_KEYS)
    out += early_turns(recs, "pre", "passes before the present", "VICTORY_CORE2_PRE_PASS", PRE_KEYS)
    out += early_turns(recs, "sr", "shared root signatures", "VICTORY_CORE2_SHARED_ROOTS", SR_KEYS)
    out += early_turns(recs, "cut", "the pass's fixed cost", "VICTORY_CORE2_HOT_EARLY/TEX_PARTIAL/TEX_LISTS/KEEP_SMALL/RT_REACH_WIDE/HEAP_HOLDS", CUT_KEYS)
    # (C2METER) the picture meters and pixel watches, when the run had them.
    if any(n == "meters" for _t, n, _d in recs) or any(n == "pixelwatch" for _t, n, _d in recs):
        out += meters_worst(run, w)
    # (C3BENCH) A lost device first, whatever the core: its line names what was in flight.
    lost = [(t, msg) for t, _lvl, _tgt, msg in run.lines if REMOVED.search(msg)] + [(t, line) for t, line in run.raw if REMOVED.search(line)]
    if lost:
        t, msg = min(lost, key=lambda x: x[0])
        out.append(f"  DEVICE REMOVED at {t} s ({len(lost)} lines): {msg}")
    out.append("warnings and errors (by kind, numbers as #):")
    out += ["  " + w_ for w_ in warnings(run)] or ["  none"]
    return "\n".join(out)


def series(tag: str, after: int | None = None) -> str:
    run = Run(tag)
    w, recs = run.world(after)
    cols = ["fps", "frame_med", "frame_mean", "p95", "p99", "longest", "over33",
            # (C3BENCH) core 3's frame line and the swap chain's presents
            "frame_ms", "prep_ms", "gpu_ms", "draws", "dropped", "being_made", "indirect", "left_out", "pr_med", "pr_p95", "pr_p99", "pr_max", "pr_chg_med",
            # (C2PACE) the even pacer: on, target, held a picture; the pictures' and the title's presents' flips and changes
            "pace_on", "pace_target_ms", "pace_pic_hold_ms", "pic_flips_pct", "pic_change_ms", "out_flips_pct", "out_change_ms", "in_change_ms",
            # (C2PACE round 3) the host's Present a frame, the 30 fps floor, our window in front, independent flip
            "present_ms", "under_floor_pct", "at_floor_pct", "front_pct", "composed_pct", "iflip_pct",
            "chain_med", "chain_mean", "wait_mean", "pass_mean", "R_med",
            # (C2PACE round 4) the textures' part of the pass on the sync thread, and the views and refits beside it
            "textures_ms", "tx_ahead_pct", "tx_ahead_wait_ms",
            # (C2PACE round 5) the slowest subrender's bursts against the others', its ray-tracing hooks, an indirect call's cost
            "sb_slow_ms", "sb_other_ms", "sb_slow_rt", "sb_other_rt", "sb_pass_slow", "lcp_ind_us", "sb_slow_rest", "sb_slow_rb",
            # (C2PACE round 6) the chain's wait by size, the sync thread's lag behind a present
            "wait_lt2", "wait_2to10", "wait_ge10", "wait_ge10_n", "present_lag_ms", "present_lag_most",
            # (C2PACE round 8) the chain's means by part (they add up to chain_mean), the pacer's hold, the open pages by why
            "sends_mean", "card_mean", "fin_mean", "held_mean", "held_n", "R_mean",
            # (C2PACE round 18) the card's part apart (they add up to card_mean)
            "cp_holds", "cp_running", "cp_idle", "cp_fin_before", "cp_waking", "cp_untimed", "cp_bad",
            "wait_behind_idle", "wait_behind_look", "wait_behind_present", "op_hot", "op_kernel", "op_settling", "op_kernel_put", "op_settling_put",
            # (C2PACE round 9) the head recorded ahead, the prelude begun at the present
            "ha_pct", "ha_early_pct", "ha_ahead", "ha_late", "ha_ms",
            # (C2PACE round 10) the textures thread's run of the prelude: its parts, its lead, its slack
            "ar_run_ms", "ar_parts_ms", "ar_lead_ms", "ar_slack_ms",
            # (C2PACE round 7) the pass's kernel calls: write watch, protections, the late work's
            "present_pass_ms", "watch_ms", "guards_ms", "kc_watch_ms", "kc_protect_calls", "kc_protect_ms", "kc_deferred", "kc_set_blocks",
            "kc_late_protect_ms",
            "sync_ms", "sync_points", "diff_pages", "card_exec_ms", "card_idle_ms", "readset_new_mb", "whole_passes", "set_applied_pct", "set_out", "set_out_unbounded", "still_differing",
            "still_in_set", "st_stray", "st_inactive", "st_lv_stray", "st_lv_walked", "st_unreached_cut", "ch_inactive_now",
            "ch_active_now", "ch_moved_same_header", "ch_moved_header_changed",
            # (C2RT round 24) extras' instances changed since made, all and by the reflection and shadow programs
            "tl_extra_changed", "tl_refresh_changed", "tl_p_6d7fe774_chg", "tl_p_0873f80d_chg", "tl_changed_levels",
            # (C2POOL) the view pool's live keys, those no title slot names, and sampled draws reading those
            "vp_keys", "pc_src0", "pc_nosrc_ageinf", "pc_drawn_nosrc", "pc_drawn_nosrc_quiet", "pc_not_adding", "pc_reclaimed",
            "pc_after", "pc_lock_ms", "pc_ms",
            # (C2PACE round 21) the title's XMemMapPhysicalPages and the arena's UpdateTileMappings in the window
            "pm_calls", "pm_ms", "pm_longest_ms", "pm_host_ms", "pm_core2_ms", "pm_utm_calls", "pm_utm_ms", "pm_kept", "pm_flushes",
            # (C2WARN round 3) the mapping calls' ranges, the longest send and the longest call
            "pm_ranges", "pm_send_most_ms", "pm_call_most_ms",
            # (C2PACE round 23) core 2's parts of the Scatter calls, the longest frame's mapping thread
            "mp_scatter_core2_ms", "mp_scatter_going_ms", "mp_scatter_arena_ms", "mp_scatter_arena_lock_ms", "mp_scatter_guard_ms",
            "mp_scatter_outside_ms", "mp_scatter_rest_ms", "mp_bad", "mf_frame_ms", "mf_in_ms", "mf_between_ms", "lf_render_wait_ms",
            # (C2PACE round 24) the going views' pages taken, the pool pass's arena parts, the longest frame's tail
            "mp_scatter_going_take_ms", "mp_pages_guard_ms", "mp_pages_arena_physical_ms", "mp_pages_arena_tiles_ms", "mf_after_ms",
            "mf_faults", "mf_fault_ms", "mf_views_ms", "mf_spots_ms", "mf_lists_ms", "mf_waits_ms",
            # (C2PACE round 25) host textures made on the longest frame's mapping thread after its first call
            "mf_made", "mf_made_ms", "mf_resident_ms", "mf_mapped_ms",
            # (C2PACE round 26) the frames over 50 ms: count, length, R, s, the chain waited for, the slowest subrender
            "hz_n", "hz_frame", "hz_r", "hz_s", "hz_c", "hz_pass", "hz_card", "hz_rt_sub", "hz_sr", "hz_sr_lists", "hz_map", "hz_even", "hz_bad",
            # (C2PACE round 27) the hitches' passes by part, the lock waits
            "hz_p_pass", "hz_p_sync", "hz_p_watch", "hz_p_guards", "hz_p_diffs", "hz_p_tex", "hz_p_rest", "hz_p_wait_guarded", "hz_p_pages", "hz_wait_guarded",
            # (C2PACE round 28) the hitches' diffs inside
            "hz_d_after", "hz_d_post", "hz_d_busy", "hz_d_run", "hz_d_copy", "hz_d_slow", "hz_d_slow_n", "hz_d_failed", "hz_d_shard", "hz_map_during",
            "hz_post", "hz_post_outside", "hz_post_outside_wait", "hz_post_alias", "hz_post_al_pending", "hz_post_keep", "hz_post_hot",
            "hz_post_clean", "hz_post_sample", "hz_post_waits", "hz_post_run",
            # (C2METER) the picture meters (medians of the window's samples, *_max its worst) and the pixel watches
            "mt_dark_pct", "mt_dark_area_pct", "mt_dark_area_max", "mt_white_pct", "mt_white_area_max", "mt_l5", "mt_l50", "mt_l95",
            "mt_contrast", "mt_detail_mean", "mt_detail_top", "mt_detail_low", "mt_streak", "mt_streak_max", "mt_nan", "mt_measure_us",
            # (C2PIC) the colour meter: colour outliers on an even surface (rb6's sea blocks)
            "mt_colour_pct", "mt_colour_area_max",
            "pw_watches", "pw_follow", "pw_passes", "pw_changes", "pw_host_ms"]
    rows: dict[int, dict] = {}
    for t, _n, d in recs:
        rows.setdefault((t - w) // 5, {}).update(d)
    present = [c for c in cols if any(c in r for r in rows.values())]
    out = [f"run {os.path.basename(run.path)}, the world from {w} s; per 5 s window (t = seconds from the log's start)",
           "t     " + " ".join(f"{c[:11]:>11}" for c in present)]
    for k in sorted(rows):
        r = rows[k]
        out.append(f"{w + k * 5:<5} " + " ".join(f"{r[c]:>11.4g}" if c in r else f"{'':>11}" for c in present))
    return "\n".join(out)


def compare(a: str, b: str, after_a: int | None = None, after_b: int | None = None) -> str:
    ra, rb = Run(a), Run(b)
    wa, reca = ra.world(after_a)
    wb, recb = rb.world(after_b)
    ca, cb = few(collect(reca)), few(collect(recb))
    out = [f"{'world medians':<16} {os.path.basename(ra.path)[6:-4]:>22} {os.path.basename(rb.path)[6:-4]:>22}   B/A",
           f"{'world from (s)':<16} {wa:>22} {wb:>22}"]
    for k in keys_of({**ca, **cb}):
        ma = statistics.median(ca[k]) if k in ca else None
        mb = statistics.median(cb[k]) if k in cb else None
        ratio = f"{mb / ma:6.2f}" if ma and mb is not None else ""
        out.append(f"{k:<16} {('-' if ma is None else f'{ma:.4g}'):>22} {('-' if mb is None else f'{mb:.4g}'):>22} {ratio}")
    return "\n".join(out)


PIPE = re.compile(r"(\[[^\]]*\]|pipeline 0x[0-9a-f]+) (\w+) ([\d.]+) ms in ([\d.]+) binds, ([\d.]+) calls")
QUEUE = re.compile(r"(0x[0-9a-f]+) \((\w+)\) ([\d.]+) ms in ([\d.]+) lists")


def card_figures(run: Run, after: int | None) -> tuple[int, dict, int, dict, dict]:
    """The world's start, the card split's fields (medians over its windows), the windows, the
    pipelines' mean ms, binds and calls a detail frame over the windows, and the title's queues'
    mean ms and lists a frame by (queue, class) (both from the prose line)."""
    w, recs = run.world(after)
    rows = [d for _t, n, d in recs if n == "cardsplit"]
    c = collect([(0, "", d) for d in rows + [d for _t, n, d in recs if n == "submits"]])
    med = {k: statistics.median(v) for k, v in c.items()}
    # The split's self-check (C2C phase 3): windows that had it, and those where it failed.
    med["cs_check_windows"] = sum(1 for d in rows if "cs_check_failed" in d)
    med["cs_check_failed_windows"] = sum(1 for d in rows if d.get("cs_check_failed", 0) > 0)
    pipes: dict[tuple[str, str], list[float]] = {}
    queues: dict[tuple[str, str], list[float]] = {}
    windows = 0
    for t, _lvl, _tgt, msg in run.lines:
        if t < w or "core 2 on the card over" not in msg:
            continue
        windows += 1
        tail = msg.split("by pipeline (its shaders) and call: ", 1)
        for name, kind, ms, binds, calls in PIPE.findall(tail[1] if len(tail) > 1 else ""):
            e = pipes.setdefault((name, kind), [0.0, 0.0, 0.0])
            e[0] += float(ms)
            e[1] += float(binds)
            e[2] += float(calls)
        by_queue = msg.split("(by the title's queue: ", 1)
        for q, cls, ms, lists in QUEUE.findall(by_queue[1].split("; most:", 1)[0] if len(by_queue) > 1 else ""):
            e = queues.setdefault((q, cls), [0.0, 0.0])
            e[0] += float(ms)
            e[1] += float(lists)
    means = {k: [x / max(windows, 1) for x in v] for k, v in pipes.items()}
    queue_means = {k: [x / max(windows, 1) for x in v] for k, v in queues.items()}
    return w, med, len(rows), means, queue_means


def card_text(tag: str, med: dict, n: int, w: int, pipes: dict, queues: dict | None = None) -> list[str]:
    g = lambda k: med.get("cs_" + k, 0.0)  # noqa: E731
    out = [f"{tag}: the world from {w} s, the card split's medians over {n} windows of 5 s (ms a frame)"]
    if not n:
        return out + ["  no 'core 2 card split' line (a build before C2C, core 1, or VICTORY_CORE2_GPU_TIME=0)"]
    busy, title = g("busy"), g("title")
    pct = lambda x, of: f"{100 * x / of:4.1f}%" if of else "  - "  # noqa: E731
    out += [
        "every frame:",
        f"  frame {g('frame'):.1f}: the card busy {busy:.2f}, idle {g('idle'):.2f} = gaps between a submission's lists "
        f"{g('gaps'):.3f} (in {g('gaps_n'):.0f}) + waiting for work {g('waiting'):.2f}",
        f"  title lists {title:.2f} in {g('lists'):.0f} ({pct(title, busy)} of busy): by the title's queue direct "
        f"{g('title_direct'):.2f}, compute {g('title_compute'):.2f}, copy {g('title_copy'):.2f}, other {g('title_other'):.2f}",
        f"  our own lists {g('ours_lists'):.3f} ({pct(g('ours_lists'), busy)}): detile {g('detile'):.3f}, read-back "
        f"{g('readback'):.3f}, picture {g('picture'):.3f}, lander {g('lander'):.3f}",
    ]
    s = lambda k: med.get("sq_" + k, 0.0)  # noqa: E731
    out += [
        f"  host queues (C2C): busy direct {g('busy_direct'):.2f}, compute {g('busy_compute'):.2f}, both at once {g('overlap'):.2f}; "
        f"submissions {s('submissions'):.1f} ({s('compute_submissions'):.1f} on the compute queue with {s('compute_lists'):.1f} lists), "
        f"cross waits {s('cross_waits'):.1f}, joins {s('joins'):.1f}, passes left out of compute lists {s('direct_needed'):.2f}; "
        f"held {s('held'):.1f}, held for values {s('held_for_values'):.1f} (a frame)",
    ]
    if g("check_windows"):
        classes = ["direct", "compute", "copy", "other"]
        out.append(
            "  self-check (lists counted by the title's queue against the lists the title gave it, a frame): "
            + ", ".join(f"{c} given {g('given_' + c):.1f} counted {g('lists_' + c):.1f}" for c in classes)
            + (f"; in flight more than at the window's start (C2PACE round 19, median lists) direct {g('flight_direct'):.0f}, "
               f"compute {g('flight_compute'):.0f}, left unread {g('left_unread'):.0f}" if "cs_flight_direct" in med else "")
            + f"; misfiled {g('misfiled'):.0f}, never given {g('not_given'):.0f}, named with no host list {g('no_host'):.2f}; "
            f"FAILED in {g('check_failed_windows'):.0f} of {g('check_windows'):.0f} windows"
            + (" (the figures above are not to be reported)" if g("check_failed_windows") else ""))
    else:
        out.append("  self-check: none in this build (before C2C phase 3): the split's counts by queue are unchecked")
    if queues:
        # (Mean over the windows; a queue the title made after a window has no entry there.)
        out.append("  the title's queues (mean ms and lists a frame over the windows): " + ", ".join(
            f"{q} ({cls}) {ms:.2f} in {lists:.1f}" for (q, cls), (ms, lists) in sorted(queues.items(), key=lambda kv: -kv[1][0])))
    d_title = g("d_title")
    if not g("detail") or not d_title:
        return out + ["  no frame timed in detail (VICTORY_CORE2_GPU_DETAIL=0?)"]
    scale = title / d_title
    out += [
        f"frames timed in detail ({g('detail'):.0f} a window): their title lists {d_title:.2f} ms in {g('d_lists'):.0f} lists against "
        f"{g('plain_title'):.2f} in the others (the stamps' cost {d_title - g('plain_title'):.2f}); parts sum {g('d_sum'):.2f}.",
        "  part: ms a detail frame, share of its lists, est. ms a frame (share x title), count a detail frame",
    ]
    row = lambda name, k, n_key: (  # noqa: E731
        f"  {name:<34} {g('d_' + k):7.3f} {pct(g('d_' + k), d_title)} {g('d_' + k) * scale:7.3f}  {g('n_' + n_key):7.0f}")
    out += ["  ours inside the title's lists:"]
    out += [row(k, k, k) for k in OURS_IN]
    out += [f"  {'= ours inside, est. a frame':<34} {g('ours_in_est'):7.3f};  all ours a frame (with our lists) {g('ours_est'):.3f}"]
    out += ["  the title's:", row("barriers (batches)", "barriers", "barriers"), row("before a list's first call", "head", "head"),
            row("a pipeline's stretch with no call", "uncalled", "uncalled")]
    out += ["  the title's calls (count = calls; us a call):"]
    for k in CALL_KINDS:
        calls = g("n_" + k)
        out.append(row(k, k, k) + (f"  {1000 * g('d_' + k) / calls:7.1f} us a call" if calls else ""))
    out += [f"  {'= calls and no-call stretches, est.':<34} {g('calls_est'):7.3f}"]
    out += ["  the calls' stretches (one pipeline, one kind, between marks) by time a call: ms, calls, stretches"]
    for k, name in PER_CALL:
        out.append(f"  {name:<34} {g('d_pc_' + k):7.3f} {pct(g('d_pc_' + k), d_title)} {g('n_pc_' + k):9.0f} {g('s_pc_' + k):7.0f}")
    out.append(f"  unread {g('unread'):.0f}, marks left out {g('short'):.0f}, no slot {g('no_slot'):.0f}, gaps left out {g('gaps_left_out'):.0f} (a window)")
    if pipes:
        top = sorted(pipes.items(), key=lambda kv: -kv[1][0])[:15]
        out.append("top pipelines (mean ms a detail frame over the windows, binds, calls, us a call):")
        for (name, kind), (ms, binds, calls) in top:
            out.append(f"  {ms:7.3f} {binds:6.1f} {calls:7.1f} {1000 * ms / calls if calls else 0:8.1f}  {kind:<9} {name}")
    return out


def card(tag: str, after: int | None = None, tag_b: str | None = None, after_b: int | None = None) -> str:
    run = Run(tag)
    w, med, n, pipes, queues = card_figures(run, after)
    out = card_text(os.path.basename(run.path)[6:-4], med, n, w, pipes, queues)
    if tag_b:
        rb = Run(tag_b)
        wb, medb, nb, _, _ = card_figures(rb, after_b)
        keys = sorted(set(med) | set(medb))
        out += ["", f"{'card split medians':<22} {os.path.basename(run.path)[6:-4]:>14} {os.path.basename(rb.path)[6:-4]:>14}   B/A"]
        for k in keys:
            a, b = med.get(k), medb.get(k)
            ratio = f"{b / a:6.2f}" if a and b is not None else ""
            out.append(f"{k[3:]:<22} {('-' if a is None else f'{a:.4g}'):>14} {('-' if b is None else f'{b:.4g}'):>14} {ratio}")
    return "\n".join(out)


ALL_PIPES = "core 2 card pipelines (C2PACE round 19"
RQ_PROGRAMS = re.compile(r"([0-9a-f]{16}) on the RT cores")
RT_FIGS = {"rt_builds": r"BLAS builds ([\d.]+)", "rt_refits": r"and refits ([\d.]+) a frame",
           "rt_card_ms": r"passes timed \d+ of \d+: ([\d.]+) ms a frame"}


def bench_segments(run: Run) -> list[tuple[int, int, str, str]]:
    """The bench's segments from the flight's marks: (from, to, spot, phase), seconds of the log."""
    marks = []
    for t, _lvl, tgt, msg in run.lines:
        if tgt == "title" and "bench: " in msg:
            words = msg.split("bench: ", 1)[1].split()
            if words and words[0] == "segment" and len(words) >= 5:
                marks.append((t, words[3], words[4]))
            elif words and words[0] in ("done", "aborted"):
                marks.append((t, "", "end"))
    return [(t, marks[i + 1][0], spot, phase) for i, (t, spot, phase) in enumerate(marks[:-1]) if phase != "end"]


def card_phases(tag: str, top: int = 12) -> str:
    """C2PACE round 19: the card split by bench segment (route against circle at each spot): the
    windows whose 5 s lie inside a segment, their medians (title lists, the detail frames' calls by
    kind with us a call, ours inside, stage 1's builds and refits), and the pipelines that differ
    most between a spot's route and circle (mean ms a detail frame; `rq` marks programs with ray
    queries). Pipelines from the all-pipelines line (C2PACE round 19) where the run has it, else the
    top ten of each window's line (a partial list: said so)."""
    run = Run(tag)
    segs = [s for s in bench_segments(run) if s[3] != "travel"]
    if not segs:
        return f"{tag}: no bench segments in the log"
    rq: set[str] = set()
    has_all = any(ALL_PIPES in m for _t, _l, _g, m in run.lines)
    by_seg: dict[int, dict] = {i: {"cs": [], "rt": [], "pipes": {}, "pw": 0} for i in range(len(segs))}

    def seg_of(t: int) -> int | None:
        for i, (a, b, _s, _p) in enumerate(segs):
            if a <= t - 5 and t <= b + 1:
                return i
        return None

    for t, n, d in run.records:
        if n == "cardsplit" and (i := seg_of(t)) is not None:
            by_seg[i]["cs"].append(d)
    for t, _l, _g, msg in run.lines:
        if "core 2 rt cores (C2RT; measured" in msg:
            rq.update(RQ_PROGRAMS.findall(msg))
        i = seg_of(t)
        if i is None:
            continue
        if "core 2 rt cores (C2RT; measured" in msg:
            by_seg[i]["rt"].append({k: float(m.group(1)) for k, p in RT_FIGS.items() if (m := re.search(p, msg))})
        line = (ALL_PIPES in msg) if has_all else ("core 2 on the card over" in msg)
        if line:
            by_seg[i]["pw"] += 1
            tail = msg.split("by pipeline (its shaders) and call: ", 1)
            for name, kind, ms, binds, calls in PIPE.findall(tail[1] if len(tail) > 1 else ""):
                e = by_seg[i]["pipes"].setdefault((name, kind), [0.0, 0.0])
                e[0] += float(ms)
                e[1] += float(calls)
    med = lambda rows, k: statistics.median([r[k] for r in rows if k in r]) if any(k in r for r in rows) else float("nan")  # noqa: E731
    out = [f"{tag}: the card split by bench segment (windows wholly inside; medians, ms a frame; d_ ms and n_ calls a detail frame)",
           f"{'segment':<22} {'win':>3} {'frame':>6} {'busy':>6} {'title':>6} {'d_title':>7} " + " ".join(
               f"{k:>16}" for k in CALL_KINDS if k != "xarray") + f" {'rt':>6} {'alias':>6} {'patch':>6} {'builds':>6} {'refits':>6} {'chk':>3}"]
    for i, (a, b, spot, phase) in enumerate(segs):
        cs, rt = by_seg[i]["cs"], by_seg[i]["rt"]
        if not cs:
            out.append(f"{spot + ' ' + phase:<22}   0")
            continue
        g = lambda k: med(cs, "cs_" + k)  # noqa: E731
        calls = []
        for k in CALL_KINDS:
            if k == "xarray":
                continue
            ms_, n_ = g("d_" + k), g("n_" + k)
            calls.append(f"{ms_:5.2f}/{n_:5.0f}/{1000 * ms_ / n_ if n_ else 0:4.1f}")
        fails = sum(1 for d in cs if d.get("cs_check_failed", 0) > 0)
        out.append(f"{spot + ' ' + phase + f' {a}-{b}s':<22} {len(cs):>3} {g('frame'):6.1f} {g('busy'):6.2f} {g('title'):6.2f} {g('d_title'):7.2f} "
                   + " ".join(f"{c:>16}" for c in calls)
                   + f" {g('d_rt'):6.2f} {g('d_alias'):6.2f} {g('d_patch'):6.2f} {med(rt, 'rt_builds'):6.1f} {med(rt, 'rt_refits'):6.0f} {fails:>3}")
    out.append("  (calls by kind: ms / calls / us a call; rt, alias, patch: ours inside the title's lists; builds, refits: stage 1's a frame)")
    out.append(f"pipelines ({'every pipeline of 0.02 ms or more' if has_all else 'the top ten of each window only: a partial list'}), "
               "route less circle at each spot, mean ms a detail frame and calls (us a call):")
    for spot in dict.fromkeys(s[2] for s in segs):
        idx = {p: i for i, (_a, _b, s, p) in enumerate(segs) if s == spot}
        if "route" not in idx or "circle" not in idx:
            continue
        r, c = by_seg[idx["route"]], by_seg[idx["circle"]]
        mean = lambda seg, k: [x / max(seg["pw"], 1) for x in seg["pipes"].get(k, [0.0, 0.0])]  # noqa: E731
        keys = set(r["pipes"]) | set(c["pipes"])
        rows = sorted(((mean(r, k)[0] - mean(c, k)[0], k) for k in keys), key=lambda x: -x[0])
        total = sum(d for d, _k in rows)
        out.append(f"  {spot}: route {r['pw']} windows, circle {c['pw']}; the listed pipelines' difference {total:+.2f} ms")
        for d, (name, kind) in rows[:top]:
            (rm, rn), (cm, cn) = mean(r, (name, kind)), mean(c, (name, kind))
            h = re.search(r"([0-9a-f]{16})", name)
            tag_rq = " rq" if h and h.group(1) in rq else ""
            out.append(f"    {d:+7.3f}  route {rm:6.3f} in {rn:7.1f} ({1000 * rm / rn if rn else 0:7.1f})  circle {cm:6.3f} in {cn:7.1f} "
                       f"({1000 * cm / cn if cn else 0:7.1f})  {kind:<9} {name}{tag_rq}")
    return "\n".join(out)


def cut(text: str, width: int) -> str:
    """`text` to `width` characters, with "…" where it was cut (a cut number read as a whole one
    once made a growing counter look like it fell, c3nort58play)."""
    return text if width <= 0 or len(text) <= width else text[:width] + "…"


COUNTER_SUMS = re.compile(r"(?<![\w=])([a-z][a-z0-9_]*)=(\d+)(?=\s|$)")
COUNTER_HASH = re.compile(r"\bhash=\"?([0-9a-f]{16})")


def block_growth(seen: list[tuple[int, int, dict[str, int]]], t: int) -> dict[str, int]:
    """(ghost59) A hash's merged blocks (first and last second, sums): each name's growth in the entry that holds
    second `t`, since the entry before it that has the name; a name without one before is left out."""
    at = next((i for i, (a, b, _s) in enumerate(seen) if a <= t <= b), None)
    if at is None:
        return {}
    out = {}
    for n, v in seen[at][2].items():
        before = next((s[n] for _a, _b, s in reversed(seen[:at]) if n in s), None)
        if before is not None:
            out[n] = v - before
    return out


def counters(tag: str, which: str, after: int | None = None) -> str:
    """A replacement's `replacement counters` lines, picked by `byte=` (0x...) or `hash=`, read whole:
    each sum, its growth since the line before, and every check as the line gives it. Growth per line
    is the window's figure: the sums are since the start."""
    run = Run(tag)
    key = ("byte=" if which.lower().startswith("0x") else "hash=") + which.lower()
    rows: list[tuple[int, dict[str, int], str, set[str]]] = []  # a hash's blocks log a line each, at one second: merged
    # ghost59: every block of each hash by second, whichever `which` picks, for the checks across two blocks.
    blocks: dict[str, list[tuple[int, int, dict[str, int]]]] = {}
    for t, _lvl, _tgt, msg in run.lines:
        if "replacement counters" not in msg:
            continue
        part = msg.split(" sums=", 1)
        if len(part) < 2:
            continue
        sums_text, _, checks = part[1].partition(" checks=")
        sums = {k: int(v) for k, v in COUNTER_SUMS.findall(sums_text)}
        h = m.group(1) if (m := COUNTER_HASH.search(msg)) else ""
        seen = blocks.setdefault(h, [])
        # One second's blocks are microseconds apart: across a second's edge, the next second takes the rest.
        if seen and t - seen[-1][1] <= 1 and not set(seen[-1][2]) & set(sums):
            seen[-1] = (seen[-1][0], t, {**seen[-1][2], **sums})
        else:
            seen.append((t, t, sums))
        if (after is not None and t < after) or not re.search(re.escape(key) + r"(?=\s|$)", msg.lower()):
            continue
        if rows and rows[-1][0] == t:
            rows[-1] = (t, {**rows[-1][1], **sums}, ", ".join(c for c in (rows[-1][2], checks) if c), rows[-1][3] | {h})
        else:
            rows.append((t, sums, checks, {h}))
    if not rows:
        return f"no `replacement counters` line with {key} in {tag}"
    names = list(dict.fromkeys(n for _t, sums, _c, _h in rows for n in sums))
    out = [f"{tag}: {len(rows)} lines with {key}; sums since the start, then (+growth since the line before)"]
    before: dict[str, int] = {}
    for t, sums, checks, hashes in rows:
        cells = []
        for n in names:
            v = sums.get(n)
            if v is None:
                cells.append(f"{n}=-")
                continue
            grow = v - before[n] if n in before else None
            cells.append(f"{n}={v}" + (f" (+{grow})" if grow is not None else ""))
        grows = {n: sums[n] - before[n] for n in names if n in sums and n in before}
        ratio = []
        for a in names:
            for b in names:
                if a != b and a.split("_")[0] == b.split("_")[0] and names.index(a) > names.index(b) and grows.get(b):
                    ratio.append(f"{a}/{b} {grows.get(a, 0) / grows[b]:.3f}")
        out.append(f"{t:>5}s " + "  ".join(cells) + (f"\n       window: " + ", ".join(ratio) if ratio else ""))
        failed = [c.strip() for c in checks.split(", ") if c.strip() and "passed" not in c and c.strip() != "none stated"]
        # settle73: 34fb's pixels answered from this frame's places (resolve_now) are some of those asked
        # (resolve_unsettled). They are two blocks (0x638 and 0x478) of one hash: both blocks' growth of the same second,
        # whichever block `which` picked; none where one is absent.
        for h in sorted(hashes):
            g = block_growth(blocks.get(h, []), t)
            if "resolve_now" in g and "resolve_unsettled" in g and g["resolve_now"] > g["resolve_unsettled"]:
                failed.append(f"resolve_now growth {g['resolve_now']} > resolve_unsettled"
                              f" growth {g['resolve_unsettled']}" + (f" (hash {h})" if len(hashes) > 1 else ""))
        if failed:
            out.append("       CHECK " + "; ".join(failed))
        before = {**before, **sums}
    return "\n".join(out)


def _loss_flights(messages, phase, limit, out):
    """Host::say_flights emits one record per execution position, plus optional command notes."""
    header = re.compile(re.escape(phase) + r": (\d+) flights, oldest first .*?submissions \[([\d, ]*)\]")
    detail = re.compile(re.escape(phase) + r", submission (\d+) \((?:([^,]+) queue, )?fence (\d+)\)(?:, list (\d+) \((\d+) of (\d+) as they run\)|: the layer's own)")
    ids, count, rows = [], None, {}
    for _, msg in messages:
        if not msg.startswith(phase):
            continue
        if m := header.match(msg):
            ids = re.findall(r"\d+", m[2])
            count, rows = int(m[1]), {}
        elif m := detail.match(msg):
            rows.setdefault(m[1], []).append(m.groups()[1:])
    if count is None and not rows:
        return None
    valid = count == len(ids) == len(set(ids)) and set(ids) == set(rows)
    lists, flights = [], []
    for sid in ids or rows:
        entries = rows.get(sid, [])
        if not entries:
            continue
        queue, fence, _, _, total = entries[0]
        valid &= len(entries) == (int(total) if total else 1)
        flights.append(f"{sid} {queue or 'layer'} fence {fence} ({total or 'copy'})")
        for i, (q, f, local, pos, n) in enumerate(entries, 1):
            valid &= (queue, fence, total) == (q, f, n) and (int(pos) == i if pos else total is None)
            if local is not None:
                lists.append(f"submission {sid} {q} fence {f} list {local}")
    out.append(f"{phase}: {len(rows)}/{count if count is not None else '?'} flights, {len(lists)} list records, "
               f"order {'checked' if valid else 'incomplete'}; oldest first " + ", ".join(flights[:limit])
               + (f", +{len(flights)-limit} more" if len(flights) > limit else ""))
    return (len(rows), lists) if valid else (None, [])


def _loss_crumbs(report, lists, limit, out):
    """A missing breadcrumb history can omit a stop. Never zip ambiguous histories to flights."""
    for msg in re.findall(r"; (DRED (?:device state -?\d+|page fault data unavailable [^;]*))", report):
        out.append(cut(msg, 180))
    if m := re.search(r"; page fault at (0x[\da-fA-F]+)", report):
        out.append("GPU page fault at " + m[1])
        for where in ("inside", "inside freed"):
            hit = re.search(r"; " + where + r" (\[.*?\])(?=; |$)", report)
            if hit:
                out.append(f"  {where} " + cut(hit[1], 200))
    progress = re.search(r"breadcrumbs \(done/count, list\) \[([^\]]*)\]", report)
    if not progress:
        reason = re.search(r"(?:no breadcrumbs \([^\n;]*|no device-removed data from this D3D12)", report)
        out.append("DRED: " + (cut(reason[0], 200) if reason else "no breadcrumb report in log"))
        notes = re.findall(r"; (list \d+ of \d+, of its \d+: .*?)(?=; list \d+ of |; device removed:|$)", report)
        out.extend("  recorded only: " + cut(note, 190) for note in notes[:limit])
        return
    nodes = re.findall(r'"(\d+|\?)/(\d+) (?:Some\((\d+)\)|None)"', progress[1])
    pending = [(d, n, idx) for d, n, idx in nodes if d != "?" and int(d) < int(n)]
    missing = sum(d == "?" for d, _, _ in nodes)
    # Older builds only emitted the command. New ones also identify the
    # recording and report ring wrap or a null history instead of an opcode.
    stops = list(re.finditer(
        r"; (?:a list stopped at command|DRED ([^:;]+): first unfinished command) "
        r"(\d+) of (\d+) \((op -?\d+|overwritten in breadcrumb ring|no command history)\)", report))
    valid = (len(nodes) * 2 == progress[1].count('"') and all(d == "?" or int(d) <= int(n) for d, n, _ in nodes)
             and missing == report.count("; DRED list missing completion counter")
             and [(d, n) for d, n, _ in pending] == [(m[2], m[3]) for m in stops])
    if not nodes and not stops:
        out.append("DRED: empty breadcrumb list" if not progress[1] else "DRED: unreadable breadcrumb list")
        return
    out.append(f"DRED: {len(nodes)} lists, {len(pending)} unfinished ({sum(int(d)==0 for d, _, _ in pending)} at zero), "
               f"{missing} missing completion counters, {len(stops)} stop records; "
               + ("progress matched" if valid else "incomplete history"))
    # Prefer lists that did start. Zero done is not proof of a fault on the first command.
    for i in sorted(range(len(stops)), key=lambda i: int(stops[i][2]) == 0)[:limit]:
        m = stops[i]
        idx = pending[i][2] if valid else ""
        link = lists[int(idx)] if idx and int(idx) < len(lists) else ""
        if m[1]:
            # Keep the host's own location even if the flight dump is incomplete.
            direct = m[1].split(" recording ")[0]
            conflict = (link and direct.startswith("submission ") and
                        re.sub(r" \S+ fence ", " fence ", link) != direct)
            if conflict:
                out.append("  flight and DRED locations disagree; no index association")
                idx = ""
            link = m[1]
        end = stops[i + 1].start() if i + 1 < len(stops) else len(report)
        body = re.split(r"; (?:DRED list missing|list \d+ of |device removed:|debug layer:|no debug layer)", report[m.end():end], 1)[0]
        prefix, _, marker = body.split("; command ")[0].partition(" last marker at ")
        location = f" ({link})" if link else ""
        out.append(f"  list {idx or '?'}{location} {m[2]}/{m[3]} {m[4]}" + cut(prefix, 150))
        if marker:
            out.append("    last marker at " + cut(marker, 220))
        markers = re.findall(r"; command (\d+) \(op (-?\d+)\): (.*?)(?=; command \d+ \(op |$)", body)
        if markers:
            command, op, text = min(markers, key=lambda x: abs(int(x[0]) - int(m[2])))
            out.append(f"    command {command} op {op}: " + cut(text, 220))
    if not valid or missing:
        unknown = [(n, idx) for d, n, idx in nodes if d == "?"]
        for n, idx in unknown[:limit]:
            out.append(f"  progress list {idx or '?'} ?/{n} (missing completion counter)")
        if not valid:
            for d, n, idx in pending[:limit]:
                out.append(f"  progress list {idx or '?'} {d}/{n}")


def gpu_loss(tag: str, limit: int = 4) -> str:
    """C3HUNT: compact device-removal evidence, with the original reason codes and list order."""
    run = Run(tag)
    limit = min(12, max(1, limit))
    messages = [(0, line) for line in run.head] + [(t, msg) for t, _, _, msg in run.lines] + run.raw
    failures = [(t, msg) for t, msg in messages if REMOVED.search(msg) or "host GPU failure:" in msg
                or "fences read as a removed device" in msg or msg.startswith("device removal:")]
    waits = [(t, msg) for t, msg in messages if msg.startswith("card wait:") and "stands in or before" in msg]
    startup = [f"{t} s " + cut(msg, 270) for t, msg in messages if msg.startswith("C3HUNT DRED: ")]
    if not startup:
        startup = [cut(msg, 270) for _, msg in messages if msg.startswith("LARP_DRED_REQUIRED=1: ")]
    if not failures:
        status = (f"No GPU device removal recorded. Last wait at {waits[-1][0]} s: " + cut(waits[-1][1], 320)
                  if waits else "No GPU device removal or stalled fence recorded.")
        return "\n".join([status, *startup[-4:]])
    # The first warning may predate the final report by seconds. Only the latter
    # appends GetDeviceRemovedReason. Its code differs from the DRED query error.
    report = max((msg for _, msg in failures), key=lambda s: ("breadcrumbs" in s or "page fault at" in s,
                 "host GPU device removed after" in s, "device removed:" in s, len(s)))
    reasons = [m[1] for _, msg in failures if (m := re.search(
        r"(?:device removed: |removal reason[: ]+)(.*?)(?=; (?:no )?debug layer|$)", msg))]
    context = report.split("host GPU failure: ")[-1].removeprefix("the run ends: ").split("; ")[0]
    out = [f"GPU failure at {min(t for t, _ in failures)} s: " + cut(context, 180),
           "Reason: " + (cut(reasons[-1], 260) if reasons else "not reported"), *startup[-4:]]
    if waits:
        out.append(f"{waits[-1][0]} s " + cut(waits[-1][1], 320))
    if m := next((s for _, s in failures if s.startswith("device removal: the submitting thread")), None):
        out.append(cut(m.split("; objects let go")[0], 270))
    if m := re.search(r"; debug layer: (.+)", report):
        out.append("Debug layer: " + cut(m[1], 180))
    elif "; no debug layer messages" in report:
        out.append("Debug layer: no messages")
    landing = _loss_flights(messages, "landing at the removal", limit, out)
    queued = _loss_flights(messages, "in the line at the removal", limit, out)
    if landing is None and queued is None and _loss_flights(messages, "unfinished", limit, out) is None:
        out.append("No flight list recorded.")
    # Only the landing set, in execution order, is flattened by Host::relay_land.
    count = re.search(r"after (\d+) submissions sent ahead of (\d+) lists", report)
    n, lists = landing or (None, [])
    if not count or n != int(count[1]) or len(lists) != int(count[2]):
        if lists:
            out.append("Flight list count does not match the removal report. No DRED mapping.")
        lists = []
    _loss_crumbs(report, lists, limit, out)
    return "\n".join(out)


def grep(tag: str, pattern: str, limit: int = 20, width: int = 0, after: int | None = None) -> str:
    run = Run(tag)
    rx = re.compile(pattern)
    out = []
    for t, lvl, tgt, msg in run.lines:
        if after is not None and t < after:
            continue
        if rx.search(msg) or rx.search(tgt):
            out.append((t, f"{t:>4}s {lvl} {tgt}: {cut(msg, width)}"))
    for t, line in run.raw:  # unstamped lines too (exceptions, stacks, the removal journal)
        if (after is None or t >= after) and rx.search(line):
            out.append((t, f"{t:>4}s RAW {cut(line, width)}"))
    out = [s for _t, s in sorted(out, key=lambda ts: ts[0])]
    shown = out[-limit:] if limit else out
    cuts = sum(1 for s in shown if s.endswith("…"))
    head = f"{len(out)} lines match; the last {len(shown)}" if len(out) > len(shown) else f"{len(out)} lines match"
    head += f"; {cuts} of them cut at {width} characters (width 0: whole)" if cuts else "; whole lines"
    return head + ":\n" + "\n".join(shown)


def named(tag: str, marker: str, pattern: str, limit: int = 20, width: int = 0, after: int | None = None) -> str:
    """The items a line names after its "first: " (split at " | "), of lines holding `marker`, that
    match `pattern`; the same item text counted once (C2PIC: the page check's named pages)."""
    run = Run(tag)
    rx = re.compile(pattern)
    seen: dict[str, tuple[int, int]] = {}
    for t, _lvl, _tgt, msg in run.lines:
        if (after is not None and t < after) or marker not in msg or "first: " not in msg:
            continue
        for item in msg.split("first: ", 1)[1].split(" | "):
            if rx.search(item):
                n, first = seen.get(item, (0, t))
                seen[item] = (n + 1, first)
    items = sorted(seen.items(), key=lambda kv: kv[1][1])
    shown = items[-limit:] if limit else items
    return f"{len(items)} items match; the last {len(shown)}:\n" + "\n".join(f"{first:>4}s x{n} {cut(item, width)}" for item, (n, first) in shown)


def runs(count: int = 12) -> str:
    logs = sorted((f for f in os.listdir(LOGS) if f.startswith("probe-") and f.endswith(".log")),
                  key=lambda f: os.path.getmtime(os.path.join(LOGS, f)), reverse=True)[:count]
    import time
    return "\n".join(f"{f[6:-4]:<22} {os.path.getsize(os.path.join(LOGS, f)) / 1e6:7.1f} MB  "
                     f"{time.strftime('%Y-%m-%d %H:%M', time.localtime(os.path.getmtime(os.path.join(LOGS, f))))}"
                     for f in logs)


def beat(tag: str, after: int | None = None, until: int | None = None, rows_shown: int = 40) -> str:
    """C2RT round 25 (rt/beat.rs): the per-frame beat lines between `after` and `until` seconds (the
    lines' times), rows merged by frame; per field its total, its strongest period (autocorrelation
    over lags 2-30 frames) and its spikes (frames over mean + 1.5 sd, the gaps between them); then the
    last `rows_shown` frames."""
    run = Run(tag)
    names: list[str] = []
    frames: dict[int, list] = {}
    checks = []
    for t, _lvl, _tgt, msg in run.lines:
        if "rt structures: the beat" not in msg or (after is not None and t < after) or (until is not None and t > until + 10):
            continue
        m = re.search(r"; fields ([\w,]+); by frame: (.*)$", msg)
        if not m:
            continue
        names = m.group(1).split(",")
        c = re.search(r"checks: (.*?); fields", msg)
        if c and "DOES NOT ADD UP" in c.group(1):
            checks.append(f"{t} s: {c.group(1)}")
        for tok in m.group(2).split():
            fm = re.match(r"(\d+)@(\d+):([\d,]+)$", tok)
            if not fm:
                continue
            f, ms, vals = int(fm.group(1)), int(fm.group(2)), [int(v) for v in fm.group(3).split(",")]
            row = frames.setdefault(f, [ms, [0] * len(vals)])
            row[0] = min(row[0], ms)
            row[1] = [a + b for a, b in zip(row[1], vals)]
    if not frames:
        return f"run {os.path.basename(run.path)}: no beat lines in the range"
    first, last = min(frames), max(frames)
    order = list(range(first, last + 1))
    out = [f"run {os.path.basename(run.path)}: beat frames {first}-{last} ({len(frames)} with a row); checks failing: {checks or 'none'}"]
    for k, name in enumerate(names):
        series_k = [frames[f][1][k] if f in frames else 0 for f in order]
        n = len(series_k)
        mean = sum(series_k) / n
        var = sum((v - mean) ** 2 for v in series_k) / n
        best = (0.0, 0)
        if var > 0:
            for lag in range(2, min(31, n // 3)):
                r = sum((series_k[i] - mean) * (series_k[i + lag] - mean) for i in range(n - lag)) / ((n - lag) * var)
                if r > best[0]:
                    best = (r, lag)
        sd = var ** 0.5
        spikes = [order[i] for i, v in enumerate(series_k) if sd > 0 and v > mean + 1.5 * sd]
        gaps = [b - a for a, b in zip(spikes, spikes[1:])]
        gaps_s = sorted(gaps)
        out.append(f"{name:>13}: total {sum(series_k)}, a frame {mean:.1f} (sd {sd:.1f}); period {best[1]} frames (r {best[0]:.2f}); "
                   f"spikes {len(spikes)}, gaps median {gaps_s[len(gaps_s) // 2] if gaps_s else '-'}: {spikes[:12]}")
    out.append("frame   ms  " + " ".join(f"{n[:8]:>8}" for n in names))
    for f in order[-rows_shown:]:
        ms, vals = frames.get(f, [0, [0] * len(names)])
        out.append(f"{f} {ms} " + " ".join(f"{v:>8}" for v in vals))
    return "\n".join(out)


# The benchmark (docs/topics/benchmark.md): the host's lines `bench: result k=v ...` (one a
# segment) and `bench: summary ...`, and the flight's marks (`bench: start ...`).
KV = re.compile(r"(\w+)=(\S+)")


def bench_lines(tag: str) -> tuple[list[dict], list[str], list[str]]:
    """A run's segment results (each a dict of the result line's fields), summary lines, and the
    flight's start/done/aborted/note marks."""
    run = Run(tag)
    rows, summary, marks = [], [], []
    for t, _lvl, tgt, msg in run.lines:
        if tgt == "bench" and msg.startswith("result "):
            rows.append(dict(KV.findall(msg)))
        elif tgt == "bench" and (msg.startswith("summary ") or msg.startswith("exit") or msg.startswith("files")):
            summary.append(msg)
        elif tgt == "title" and "bench: " in msg:
            text = msg.split("bench: ", 1)[1]
            if text.split(" ", 1)[0] in ("start", "done", "aborted", "note"):
                marks.append(f"{t:>4}s {text}")
    return rows, summary, marks


def fnum(d: dict, k: str) -> float | None:
    try:
        return float(d.get(k, "-"))
    except ValueError:
        return None


def comparable(r: dict) -> bool:
    """A segment that may be compared: a flight phase flown as planned, its frames checked."""
    return r.get("plan") == "as_planned" and r.get("check") == "ok"


def bench(tag: str) -> str:
    rows, summary, marks = bench_lines(tag)
    word = lambda m: m.split("s ", 1)[-1].split(" ", 1)[0]
    out = [m for m in marks if word(m) == "start"][:1]
    if not rows:
        return "\n".join(out + ["no `bench: result` lines (no benchmark, or the host predates them)"] + marks[-8:])
    out.append(f"{'seq':>4} {'p':>2} {'spot':<14} {'phase':<7} {'secs':>5} {'frames':>6} {'avg':>6} {'p50':>6} {'p99':>6} {'max':>7} "
               f"{'low1':>5} {'h50':>4} {'h100':>4} {'flp%':>4} {'chg':>6} {'cflp':>4} {'cchg':>6} {'schg':>6} {'s-c':>6} "
               f"{'gpu':>5} {'draws':>6} {'drops':>6} {'vram':>5} {'ram':>5} {'build':>7} plan/check")
    for r in rows:
        flag = r.get("plan", "-") + ("" if r.get("check") == "ok" else f" CHECK {r.get('check', '-')}")
        # (C3BENCH round 2, Addons/benchmark stand.rs: the drawn camera inside a vehicle at the segment's first check
        # or at some checks, and the vehicles removed from its path; '-' or absent before them.)
        inside_checks = r.get("in_vehicle_checks", "-").split("/")[0]
        if r.get("in_vehicle_start") == "1" or inside_checks not in ("-", "0"):
            flag += f" IN_VEHICLE start={r.get('in_vehicle_start')} checks={r.get('in_vehicle_checks')}"
        if r.get("vehicles_cleared", "-") not in ("-", "0") or r.get("vehicles_kept", "-") not in ("-", "0"):
            flag += f" cleared={r.get('vehicles_cleared')} kept={r.get('vehicles_kept')}"
        # (C2PACE columns, '-' before them: flips % and the median change of the presents' intervals, of the
        # card's finishes (c), of the game step (s), and the step against the card's interval (s-c).)
        out.append(f"{r.get('seq', '-'):>4} {r.get('pass', '-'):>2} {r.get('spot', '-'):<14} {r.get('phase', '-'):<7} {r.get('secs', '-'):>5} "
                   f"{r.get('frames', '-'):>6} {r.get('avg_ms', '-'):>6} {r.get('p50_ms', '-'):>6} {r.get('p99_ms', '-'):>6} {r.get('max_ms', '-'):>7} "
                   f"{r.get('low1_fps', '-'):>5} {r.get('hitch50', '-'):>4} {r.get('hitch100', '-'):>4} "
                   f"{r.get('flips_pct', '-'):>4} {r.get('change_ms', '-'):>6} {r.get('card_flips_pct', '-'):>4} {r.get('card_change_ms', '-'):>6} "
                   f"{r.get('step_change_ms', '-'):>6} {r.get('step_card_ms', '-'):>6} {r.get('gpu_ms', '-'):>5} "
                   f"{r.get('draws', '-'):>6} {r.get('drops', '-'):>6} {r.get('vram_gb', '-'):>5} {r.get('ram_gb', '-'):>5} "
                   f"{r.get('pipelines_building', '-'):>7} {flag}")
    out += [""] + summary
    out += [m for m in marks if word(m) in ("done", "aborted")]
    return "\n".join(out)


def pct(a: float | None, b: float | None) -> float | None:
    return None if a is None or b is None or a == 0 else (b - a) / a * 100.0


def bench_compare(tag_a: str, tag_b: str) -> str:
    """Two benchmark runs segment by segment (pass, spot, phase): B against A. The similarity per
    phase and overall is the median absolute % difference of avg ms over segments comparable in both
    (flown as planned, frames checked; travel left out)."""
    ra, _, _ = bench_lines(tag_a)
    rb, _, _ = bench_lines(tag_b)
    key = lambda r: (r.get("pass", "-"), r.get("spot", "-"), r.get("phase", "-"))
    a, b = {key(r): r for r in ra}, {key(r): r for r in rb}
    if not a or not b:
        return f"no `bench: result` lines in {tag_a if not a else tag_b}"
    keys = [key(r) for r in ra] + [k for k in (key(r) for r in rb) if k not in a]
    out = [f"B={os.path.basename(tag_b)} against A={os.path.basename(tag_a)}; d% = (B - A) / A",
           f"{'p':>2} {'spot':<14} {'phase':<7} {'avgA':>6} {'avgB':>6} {'d%':>6} {'p50 d%':>6} {'p99A':>6} {'p99B':>6} {'d%':>6} "
           f"{'low1A':>5} {'low1B':>5} {'h50':>7} {'h100':>7} {'chgA':>6} {'chgB':>6} {'vramA':>5} {'vramB':>5} {'gpu d%':>6} flags"]
    by_phase: dict[str, list[float]] = {}
    signed: dict[str, list[float]] = {}
    f = lambda v, w=6, p=1: f"{v:>{w}.{p}f}" if v is not None else f"{'-':>{w}}"
    for k in keys:
        x, y = a.get(k), b.get(k)
        if x is None or y is None:
            out.append(f"{k[0]:>2} {k[1]:<14} {k[2]:<7} only in {'B' if x is None else 'A'}")
            continue
        flags = []
        for name, r in (("A", x), ("B", y)):
            if k[2] != "travel" and r.get("plan") != "as_planned":
                flags.append(f"{name} {r.get('plan', '-')}")
            if r.get("check") != "ok":
                flags.append(f"{name} check {r.get('check', '-')}")
        fa, fb = fnum(x, "frames"), fnum(y, "frames")
        if fa and fb and max(fa, fb) / min(fa, fb) > 1.5:
            flags.append(f"frames {fa:.0f}/{fb:.0f}")
        sa, sb = fnum(x, "span_ms"), fnum(y, "span_ms")
        if sa and sb and k[2] != "travel" and abs(sb - sa) > max(0.05 * sa, 250):
            flags.append(f"length {sa / 1e3:.1f}/{sb / 1e3:.1f} s")
        d_avg = pct(fnum(x, "avg_ms"), fnum(y, "avg_ms"))
        if k[2] != "travel" and comparable(x) and comparable(y) and d_avg is not None:
            by_phase.setdefault(k[2], []).append(abs(d_avg))
            signed.setdefault(k[2], []).append(d_avg)
        out.append(f"{k[0]:>2} {k[1]:<14} {k[2]:<7} {f(fnum(x, 'avg_ms'), 6, 2)} {f(fnum(y, 'avg_ms'), 6, 2)} {f(d_avg)} "
                   f"{f(pct(fnum(x, 'p50_ms'), fnum(y, 'p50_ms')))} {f(fnum(x, 'p99_ms'), 6, 2)} {f(fnum(y, 'p99_ms'), 6, 2)} "
                   f"{f(pct(fnum(x, 'p99_ms'), fnum(y, 'p99_ms')))} {f(fnum(x, 'low1_fps'), 5)} {f(fnum(y, 'low1_fps'), 5)} "
                   f"{x.get('hitch50', '-') + '/' + y.get('hitch50', '-'):>7} {x.get('hitch100', '-') + '/' + y.get('hitch100', '-'):>7} "
                   f"{f(fnum(x, 'change_ms'), 6, 2)} {f(fnum(y, 'change_ms'), 6, 2)} "
                   f"{f(fnum(x, 'vram_gb'), 5, 2)} {f(fnum(y, 'vram_gb'), 5, 2)} {f(pct(fnum(x, 'gpu_ms'), fnum(y, 'gpu_ms')))} "
                   f"{'; '.join(flags)}")
    out += ["", "similarity: median |d%| of avg ms (median signed d%) over segments comparable in both"]
    for ph in [p for p in ("settle", "look", "route", "climb", "circle", "dash") if p in by_phase] + \
              [p for p in by_phase if p not in ("settle", "look", "route", "climb", "circle", "dash")]:
        out.append(f"  {ph:<7} {statistics.median(by_phase[ph]):6.2f} % ({statistics.median(signed[ph]):+.2f} %) over {len(by_phase[ph])}")
    allv = [v for vs in by_phase.values() for v in vs]
    alls = [v for vs in signed.values() for v in vs]
    out.append(f"  {'all':<7} {statistics.median(allv):6.2f} % ({statistics.median(alls):+.2f} %) over {len(allv)}" if allv
               else "  all     - (no segment comparable in both)")
    return "\n".join(out)



# (C3SIXTY) core 3's "sixty" line (crates/larp-gpu/src/sixty.rs, docs/topics/core3-sixty.md): one
# line every 5 s, `key=value` fields per frame of its window.
SIXTY_FIELDS = (
    "frame_ms pres_p50 pres_p99 render render_work throttle update tick submit execute present_call rec_n rec_sum "
    "rec_max jobs_n jobs_sum jobs_max title_other sleep_other wait_render wait_rec wait_submit wait_update wait_jobs "
    "frame_wait render_rest update_rest submit_rest rec_items rec_item_wall rec_item_cpu rec_off rec_active rec_par "
    "sub_sum sub_queue sub_host sub_other prep card_waits relay land host d3dbg d3dbg_n process hw_threads card_idle "
    "card_busy card_behind card_stood card_title rec_span_share pso_title pso_loaded pso_made pso_here pso_ms "
    "split_cov park_render park_rec park_submit park_update bound_share "
    # C3SIXTY round 4: the recording's spans and the cuts' own counters.
    "rec_spans rec_span_items rec_long rec_long_share rec_long_rank rec_long_start rec_solo rec_tail rec_even "
    "marks marks_skipped feed_n feed_held feed_mb "
    # C3SIXTY round 7: the heap pass of the buffer views shaders pick by index.
    "heap_pass_n heap_pass heap_pass_named heap_pass_slots heap_pass_copies "
    # C3SIXTY round 8: its parts, processor time, slots by why, where it ran.
    "heap_pass_look heap_pass_mirror heap_pass_find heap_pass_ask heap_pass_cpu heap_pass_written heap_pass_released "
    "heap_pass_changed heap_pass_all heap_pass_swept heap_pass_same heap_pass_made heap_pass_held heap_pass_mb "
    "heap_pass_long "
    # C3SIXTY round 9: the makings' mirrors, makings of a view made before,
    # the look's time off its processor, lock waits, the longest pass, and
    # the whole machine's busy processors.
    "heap_pass_mirror_made heap_pass_made_same heap_pass_made_seen heap_pass_off heap_pass_slices "
    "heap_pass_moves heap_pass_wait heap_pass_max sys_busy sys_other sys_cpus "
    # C3SIXTY round 11: the job workers lowered by the `jobs` cut.
    "jobs_low jobs_again"
).split()
SIXTY_CHECKS = ("pres_check", "cpu_check", "card_check", "wait_check", "rec_check", "sub_check", "park_check",
                "span_check", "by_check", "heap_pass_check")
SIXTY_CLASSES = ["title", "larp", "sys", "d3d12", "nvumd", "nvcomp", "sl", "other", "parked"]
# C3SIXTY round 10: the title's job workers sampled too.
SIXTY_SLOTS = ("render", "rec", "submit", "update", "d3dbg", "jobs", "comp")


def sixty_lines(run: "Run", after: int | None) -> list[dict]:
    w = run.world_start(after)
    out = []
    for t, _lvl, _tgt, msg in run.lines:
        if t < w or not msg.startswith("sixty: window_s="):
            continue
        d = dict(re.findall(r"(\w+)=([^\s|]+)", msg[len("sixty: "):]))
        d["_t"] = t
        out.append(d)
    return out


def _sum_parts(rows: list[dict], key: str) -> list[tuple[str, float]]:
    """`a:1.0,b:2.0` fields summed over the rows, per row (the mean of each part)."""
    sums: dict[str, float] = {}
    for d in rows:
        for part in d.get(key, "-").split(","):
            name, _, ms = part.rpartition(":")
            try:
                sums[name] = sums.get(name, 0.0) + float(ms)
            except ValueError:
                pass
    n = max(len(rows), 1)
    return sorted(((k, v / n) for k, v in sums.items()), key=lambda kv: -kv[1])


def cpu(tag: str, after: int | None = None, top: int = 40) -> str:
    """C3CPU: where all of larp's processor time goes, by its own counters alone (docs/topics/core3-sixty-line.md "Jobs"):
    every group of threads and every job of the title's workers, ms a frame, over the lines flown in the benchmark (or all
    of the world without one)."""
    run = Run(tag)
    w = run.world_start(after)
    flown, rows, flying, ends = [], [], False, 0
    for t, _lvl, _tgt, msg in run.lines:
        if t < w:
            continue
        m = re.match(r"bench: segment \d+ \d+ \S+ (\S+) ([\d.]+)", msg)
        if m:
            flying, ends = m.group(1) != "travel", t
        elif msg.startswith("sixty threads: ") or msg.startswith("sixty jobs: functions="):
            kind, _, text = msg.partition(": ")
            # (by_cpu is the last and whole to the line's end: a thread's name may hold a space.)
            head, _, tail = re.sub(r"by_cpu\([^)]*\)=", "by_cpu=", text).partition(" by_cpu=")
            rows.append((kind, dict(re.findall(r"(\w+)=(\S+)", head), by_cpu=tail), flying and t - ends > 5))
    flown = [r for r in rows if r[2]] or rows
    threads, jobs = [[r[1] for r in flown if r[0] == k] for k in ("sixty threads", "sixty jobs")]
    if not threads:
        return "no \"sixty threads\" lines (LARP_SIXTY=1 or 2, C3CPU's build)"
    med = lambda g, k: statistics.median(fnum(d, k) or 0.0 for d in g)
    bad = sum(d.get("check") != "ok" for d in threads + jobs)
    out = [f"{tag}: {len(threads)} lines, frame {med(threads, 'frame_ms'):.1f} ms; larp's processor time {med(threads, 'process'):.1f} ms a frame, "
           f"in groups {med(threads, 'groups'):.1f}, left {med(threads, 'left'):.1f}; checks {'all ok' if not bad else f'{bad} OFF'}; "
           f"samplers' looks (LARP_SIXTY=2, LARP_PCS) {threads[-1].get('looks', '-')}", "", "threads (mean ms a frame x threads):"]
    sums: dict[str, list[float]] = {}
    for d in threads:
        for part in d.get("by_cpu", "").split(","):
            name, _, v = part.rpartition(":")
            ms, _, n = v.partition("x")
            s = sums.setdefault(name, [0.0, 0.0])
            s[0] += float(ms) / len(threads)
            s[1] = max(s[1], float(n))
    out += [f"  {ms:8.2f} x{n:<3.0f} {name}" for name, (ms, n) in sorted(sums.items(), key=lambda kv: -kv[1][0]) if ms >= 0.02]
    if jobs:
        out += ["", f"jobs: {med(jobs, 'runs'):.0f} a frame of {med(jobs, 'functions'):.0f} functions, {med(jobs, 'cpu'):.1f} ms of processor, "
                f"{med(jobs, 'wall'):.1f} under way; the workers' loop beside them {med(jobs, 'loop'):.1f}", "   cpu/frame  wall/frame  runs/frame  longest ms"]
        by: dict[str, list[float]] = {}
        for d in jobs:
            for part in d["by_cpu"].split(","):
                name, _, v = part.rpartition(":")
                x = [float(y) for y in v.split("/")] if v.count("/") == 3 else None
                if x:
                    s = by.setdefault(name, [0.0, 0.0, 0.0, 0.0])
                    for i in range(3):
                        s[i] += x[i] / len(jobs)
                    s[3] = max(s[3], x[3])
        listed = sorted(by.items(), key=lambda kv: -kv[1][0])
        out += [f"  {c:10.2f} {wl:11.2f} {n:11.1f} {most:11.1f}  {name}" for name, (c, wl, n, most) in listed[:top]]
        out.append(f"  {med(jobs, 'cpu') - sum(v[0] for _, v in listed[:top]):10.2f}  all others")
    return "\n".join(out)


def larp_names(exe: str, rvas: list[int], lines: bool = False) -> dict[int, str]:
    """Names of offsets in larp.exe from its PDB (dbghelp, beside the exe); {} if it cannot. With
    `lines`, each name is followed by its source file and line ("name (file.rs:123)")."""
    import ctypes
    from ctypes import wintypes
    try:
        dbg = ctypes.WinDLL(os.path.join(os.environ["SystemRoot"], "System32", "dbghelp.dll"))
    except OSError:
        return {}
    proc = wintypes.HANDLE(0x5157)
    dbg.SymSetOptions.argtypes = [wintypes.DWORD]
    dbg.SymInitializeW.argtypes = [wintypes.HANDLE, wintypes.LPCWSTR, wintypes.BOOL]
    dbg.SymLoadModuleExW.argtypes = [wintypes.HANDLE, wintypes.HANDLE, wintypes.LPCWSTR, wintypes.LPCWSTR,
                                     ctypes.c_uint64, wintypes.DWORD, ctypes.c_void_p, wintypes.DWORD]
    dbg.SymLoadModuleExW.restype = ctypes.c_uint64
    dbg.SymFromAddrW.argtypes = [wintypes.HANDLE, ctypes.c_uint64, ctypes.POINTER(ctypes.c_uint64), ctypes.c_void_p]
    dbg.SymCleanup.argtypes = [wintypes.HANDLE]
    dbg.SymGetLineFromAddrW64.argtypes = [wintypes.HANDLE, ctypes.c_uint64, ctypes.POINTER(wintypes.DWORD), ctypes.c_void_p]
    dbg.SymSetOptions(0x2 | 0x10 | 0x200)  # SYMOPT_UNDNAME | SYMOPT_LOAD_LINES | SYMOPT_FAIL_CRITICAL_ERRORS
    if not dbg.SymInitializeW(proc, os.path.dirname(os.path.abspath(exe)), False):
        return {}
    names: dict[int, str] = {}
    try:
        base = dbg.SymLoadModuleExW(proc, None, exe, None, 0x1000_0000, 0, None, 0)
        if not base:
            return {}
        buf = ctypes.create_string_buffer(88 + 2 * 1024)
        for rva in rvas:
            ctypes.memset(buf, 0, len(buf))
            ctypes.c_uint32.from_buffer(buf, 0).value = 88  # SizeOfStruct
            ctypes.c_uint32.from_buffer(buf, 80).value = 1000  # MaxNameLen
            disp = ctypes.c_uint64(0)
            if dbg.SymFromAddrW(proc, base + rva, ctypes.byref(disp), buf):
                n = ctypes.c_uint32.from_buffer(buf, 76).value  # NameLen
                names[rva] = bytes(buf[84:84 + 2 * n]).decode("utf-16-le", "replace")
                # IMAGEHLP_LINEW64: SizeOfStruct 0, Key 8, LineNumber 16, FileName 24, Address 32.
                line = ctypes.create_string_buffer(40)
                ctypes.c_uint32.from_buffer(line, 0).value = 40
                ldisp = wintypes.DWORD(0)
                if lines and dbg.SymGetLineFromAddrW64(proc, base + rva, ctypes.byref(ldisp), line):
                    number = ctypes.c_uint32.from_buffer(line, 16).value
                    at = ctypes.c_void_p.from_buffer(line, 24).value
                    file = ctypes.wstring_at(at) if at else "?"
                    names[rva] += f" ({os.path.basename(file)}:{number})"
    finally:
        dbg.SymCleanup(proc)
    return names


def sixty(tag: str, after: int | None = None, exe: str | None = None) -> str:
    """The "sixty" lines of a core 3 run: medians per state of the in-run switches (bg=, flights),
    the checks, the bound, the submission split, the wait places, the sampler's split and hot
    functions (larp+0x.. named from larp.exe's PDB with `exe`)."""
    run = Run(tag)
    rows = sixty_lines(run, after)
    if not rows:
        return f"{tag}: no sixty lines in the world (LARP_SIXTY unset?)"
    out = [f"{tag}: {len(rows)} sixty lines from {rows[0]['_t']} s"]
    bad = {c: sum(1 for d in rows if d.get(c) == "off") for c in SIXTY_CHECKS if any(c in d for d in rows)}
    out.append("checks off: " + (", ".join(f"{c} {n}" for c, n in bad.items() if n) or "none") +
               " (a figure whose check is off is not reported)")

    # The cuts' state is named only in runs that turned one on (C3SIXTY round 4).
    with_cuts = any(r.get("cuts", "none") != "none" for r in rows)

    def state(d: dict) -> str:
        flights = "2" if float(d.get("flights2_share", "0") or 0) > 0.5 else "1"
        cuts = f" cuts={d.get('cuts', 'none')}" if with_cuts else ""
        return f"bg={d.get('bg', 'none')} flights={flights}{cuts}"

    groups: dict[str, list[dict]] = {}
    for d in rows:
        groups.setdefault(state(d), []).append(d)
    names = sorted(groups)
    out.append("field".ljust(14) + "".join(n.rjust(26) for n in names))
    out.append("lines".ljust(14) + "".join(str(len(groups[n])).rjust(26) for n in names))
    for f in SIXTY_FIELDS:
        cols = []
        for n in names:
            v = [float(d[f]) for d in groups[n] if f in d and re.fullmatch(r"-?[\d.]+", d[f])]
            cols.append(f"{statistics.median(v):.2f}" if v else "-")
        if any(c != "-" for c in cols):
            out.append(f.ljust(14) + "".join(c.rjust(26) for c in cols))
    bounds: dict[str, int] = {}
    largest: dict[str, int] = {}
    for d in rows:
        bounds[d.get("bound", "?")] = bounds.get(d.get("bound", "?"), 0) + 1
        if "largest" in d:
            largest[d["largest"]] = largest.get(d["largest"], 0) + 1
    out.append("bound: " + ", ".join(f"{k} {v}" for k, v in sorted(bounds.items(), key=lambda kv: -kv[1])) +
               ("; largest part: " + ", ".join(f"{k} {v}" for k, v in sorted(largest.items(), key=lambda kv: -kv[1]))
                if largest else ""))

    def larp_named(parts: list[tuple[str, float]], with_lines: bool) -> dict[int, str]:
        rvas = {int(m, 16) for k, _ in parts for m in re.findall(r"larp\+(0x[0-9a-f]+)", k)}
        # A caller's frame is a return address: its call is the byte before.
        rvas |= {r - 1 for r in rvas}
        return larp_names(exe, sorted(rvas), with_lines) if exe and rvas else {}
    for n in names:
        g = groups[n]
        sub = _sum_parts(g, "sub")[:10]
        if sub:
            out.append(f"[{n}] submit thread by place (ms a frame): " + ", ".join(f"{k} {v:.1f}" for k, v in sub))
        for key in ("top_render", "top_update", "top_submit", "top_rec", "top_sleep"):
            parts = _sum_parts(g, key)[:4]
            if parts:
                out.append(f"[{n}] {key} (wait places, ms a frame): " + ", ".join(f"{k} {v:.1f}" for k, v in parts))
        kern = [d["kern"].split("/") for d in g if "kern" in d]
        if kern:
            med = [statistics.median(float(x[i]) for x in kern) for i in range(len(kern[0]))]
            out.append(f"[{n}] kernel time (ms a frame): " + " ".join(f"{a} {b:.1f}" for a, b in zip(SIXTY_SLOTS, med)))
        for slot in SIXTY_SLOTS[:4] + ("comp",):
            parks = _sum_parts(g, f"parks_{slot}")[:6]
            if parks:
                named = larp_named(parks, False)

                def frame(m: "re.Match") -> str:
                    rva = int(m.group(1), 16)
                    return f"larp+{m.group(1)} [{named.get(rva - 1, named.get(rva, '?'))}]" if named else m.group(0)
                shown = [f"{re.sub(r'larp[+](0x[0-9a-f]+)', frame, k)} {v:.1f}" for k, v in parks]
                out.append(f"[{n}] parks_{slot} (where it stands, i/o inside/outside an item, ms a frame): " +
                           "; ".join(shown))
        line_rec = _sum_parts(g, "line_rec")[:10]
        if line_rec:
            named = larp_named(line_rec, True)
            shown = [f"{k} {named.get(int(k.split('+', 1)[1], 16), '')} {v:.1f}".replace("  ", " ") for k, v in line_rec]
            out.append(f"[{n}] line_rec (larp's code on the recording threads by 32 bytes, ms a frame): " +
                       "; ".join(shown))
        # C3SIXTY round 6: the heaviest functions' own blocks (`larp+<function>/larp+<block>`).
        line_fn = _sum_parts(g, "line_fn")
        if line_fn:
            named = larp_named(line_fn, True)
            by_fn: dict[str, list[tuple[str, float]]] = {}
            for k, v in line_fn:
                function, _, block = k.partition("/")
                by_fn.setdefault(function, []).append((block, v))
            for function, parts in sorted(by_fn.items(), key=lambda kv: -sum(v for _, v in kv[1]))[:3]:
                fname = named.get(int(function.split("+", 1)[1], 16), "") if function.startswith("larp+") else ""
                fname = fname.split(" (")[0]
                shown = [f"{b} {named.get(int(b.split('+', 1)[1], 16), '')} {v:.2f}".replace("  ", " ")
                         for b, v in parts[:8] if b.startswith("larp+")]
                out.append(f"[{n}] line_fn {function} {fname} (its blocks, {sum(v for _, v in parts):.1f} ms of them "
                           f"shown a frame): " + "; ".join(shown))
        # C3SIXTY round 4: the recording threads in system DLLs, with their callers.
        sysc = _sum_parts(g, "sysc_rec")[:6]
        if sysc:
            named = larp_named(sysc, False)

            def caller(m: "re.Match") -> str:
                rva = int(m.group(1), 16)
                return f"larp+{m.group(1)} [{named.get(rva - 1, named.get(rva, '?'))}]" if named else m.group(0)
            shown = [f"{re.sub(r'larp[+](0x[0-9a-f]+)', caller, k)} {v:.1f}" for k, v in sysc]
            out.append(f"[{n}] sysc_rec (recording threads in system DLLs, by callers, ms a frame): " + "; ".join(shown))
        # C3SIXTY round 5: by draw list (title@<function>/<int at +0x18>/<slot>), ms a frame.
        for key, what in (("rec_long_by", "the spans' longest items"), ("rec_last_by", "the items ending a span alone (its tail)"),
                          ("rec_items_by", "every item's wall"),
                          ("heap_pass_by", "the heap pass by the item it ran in, none outside items")):
            parts = _sum_parts(g, key)[:6]
            if parts:
                out.append(f"[{n}] {key} ({what}, ms a frame): " + "; ".join(f"{k} {v:.1f}" for k, v in parts))
        for slot in SIXTY_SLOTS:
            sp = [d[f"split_{slot}"].split("/") for d in g if f"split_{slot}" in d]
            if sp:
                med = [statistics.median(float(x[i]) for x in sp) for i in range(min(len(x) for x in sp))]
                labels = SIXTY_CLASSES[:len(med)]
                out.append(f"[{n}] split_{slot} (ms a frame): " + " ".join(f"{a} {b:.1f}" for a, b in zip(labels, med)))
            hot = _sum_parts(g, f"hot_{slot}")[:12 if slot == "jobs" else 8]
            if hot:
                larp = [int(k.split("+", 1)[1].rstrip("~"), 16) for k, _ in hot if k.startswith("larp+")]
                named = larp_names(exe, larp) if exe and larp else {}
                shown = []
                for k, v in hot:
                    if k.startswith("larp+"):
                        rva = int(k.split("+", 1)[1].rstrip("~"), 16)
                        k = f"{k} {named.get(rva, '')}".strip()
                    shown.append(f"{k} {v:.1f}")
                out.append(f"[{n}] hot_{slot} (ms a frame): " + "; ".join(shown))
        # C3SIXTY round 11: the title's threads by role and priority, as most lines had them.
        prios = [d["prio"] for d in g if "prio" in d]
        if prios:
            common = max(set(prios), key=prios.count)
            out.append(f"[{n}] prio (title threads, role@priority x threads; {prios.count(common)} of {len(prios)} "
                       f"lines): {common}")
        # C3SIXTY round 10: the host threads by name.
        host_by = _sum_parts(g, "host_by")[:6]
        if host_by:
            out.append(f"[{n}] host_by (larp's and the runtime's own threads by name, ms a frame): " +
                       "; ".join(f"{k} {v:.1f}" for k, v in host_by))
    return "\n".join(out)


# (C3SIXTY round 5) A bench run with one cuts state a pass (Run-Bench -Passes N -Cuts a,b,...;
# LARP_SIXTY_CUTS=passes:...): the same segment of each pass compared, as c3bench8's cut turns
# could not be (they fell on different spots).
SIXTY_PASS_FIELDS = ("frame_ms", "rec_item_cpu", "rec_item_wall", "rec_active", "rec_off", "rec_long", "card_busy",
                     "card_title", "submit")
PASS_RESULT_FIELDS = (("avg", "avg_ms"), ("p50", "p50_ms"), ("p99", "p99_ms"))


def _spread(v: list[float]) -> str:
    """median [quartiles] min..max (n) of `v`."""
    if not v:
        return "-"
    s = sorted(v)
    q = statistics.quantiles(s, n=4) if len(s) >= 2 else [s[0], s[0], s[0]]
    return f"{statistics.median(s):+7.2f} [{q[0]:+.2f} {q[2]:+.2f}] {s[0]:+.2f}..{s[-1]:+.2f} (n {len(s)})"


def shown_frames(csv_path: str) -> tuple[list[tuple[float, float]], dict]:
    """C3SHOWN: PresentMon's CSV (Run.ps1 -PresentMon, --date_time --v2_metrics): each frame shown on
    the screen as (when it reached the screen, PresentMon's clock in epoch seconds; ms it stayed
    there: `DisplayedTime`), oldest first, and counts (rows, shown, not shown, by present mode and
    tearing). PresentMon's date-time is not the log's clock (c3pm2: 2 h after local time); the
    caller finds the offset."""
    import csv
    from datetime import datetime
    shown: list[tuple[float, float]] = []
    counts: dict = {"rows": 0, "shown": 0, "not_shown": 0, "modes": {}}
    with open(csv_path, newline="", encoding="utf-8-sig", errors="replace") as f:
        rd = csv.DictReader(f)
        cols = rd.fieldnames or []
        for need in ("CPUStartDateTime", "DisplayedTime", "DisplayLatency"):
            if need not in cols:
                raise SystemExit(f"runlog: {csv_path}: no {need} column ({cols[:12]})")
        for r in rd:
            counts["rows"] += 1
            mode = f"{r.get('PresentMode', '?')} tearing={r.get('AllowsTearing', '?')} sync={r.get('SyncInterval', '?')}"
            counts["modes"][mode] = counts["modes"].get(mode, 0) + 1
            try:
                on = float(r["DisplayedTime"])
                latency = float(r["DisplayLatency"])
            except ValueError:
                counts["not_shown"] += 1
                continue
            text = re.sub(r"(\.\d{6})\d+", r"\1", r["CPUStartDateTime"].strip())
            try:
                t = datetime.strptime(text, "%Y-%m-%d %H:%M:%S.%f").timestamp()
            except ValueError:
                continue
            counts["shown"] += 1
            shown.append((t + latency / 1000.0, on))
    shown.sort()
    return shown, counts


def presentmon(tag: str) -> str:
    """C3SHOWN: what reached the screen, per bench segment (window = the result line's time less its
    span) and per pass and phase: shown frames, median time on screen, median change between
    successive frames, p95/p99, over 50 and 100 ms. PresentMon's clock is set to the log's by the
    whole-hour offset that puts the most shown frames inside the segments. Check: the segments'
    summed time on screen against their summed spans."""
    from datetime import datetime, timezone
    path = os.path.join(LOGS, f"presentmon-{tag}.csv")
    if not os.path.exists(path):
        return f"runlog: no {path} (Run.ps1 -PresentMon)"
    shown, counts = shown_frames(path)
    log = Run(tag).path
    segs = []
    with open(log, encoding="utf-8", errors="replace") as f:
        for raw in f:
            line = ANSI.sub("", raw)
            if "bench: result " not in line or not line[:4].isdigit():
                continue
            end = datetime.strptime(line[:26], "%Y-%m-%dT%H:%M:%S.%f").replace(tzinfo=timezone.utc).timestamp()
            d = dict(KV.findall(line.split("bench: result ", 1)[1]))
            span = float(d.get("span_ms", "0")) / 1000.0
            segs.append((end - span, end, d))
    import bisect
    times = [t for t, _ in shown]

    def inside(off: float) -> int:
        return sum(bisect.bisect_left(times, b + off) - bisect.bisect_left(times, a + off) for a, b, _ in segs)

    off = max((h * 3600.0 for h in range(-14, 15)), key=inside) if segs and shown else 0.0
    out = [f"presentmon {tag}: {counts['rows']} rows, {counts['shown']} shown, {counts['not_shown']} not shown; "
           f"PresentMon's clock {off / 3600:+.0f} h from the log's"]
    for mode, n in sorted(counts["modes"].items(), key=lambda kv: -kv[1]):
        out.append(f"  present mode {mode}: {n}")
    out.append(" seq p phase     shown   med    p95    p99   chg  chg95  o50 o100  on_s span_s")
    q = lambda v, x: v[min(len(v) - 1, int(round((len(v) - 1) * x)))]
    per: dict[tuple[str, str], list[float]] = {}
    for a, b, d in segs:
        lo, hi = bisect.bisect_left(times, a + off), bisect.bisect_left(times, b + off)
        iv = [ms for _, ms in shown[lo:hi]]
        if len(iv) < 3:
            out.append(f"{d.get('seq', '?'):>4} {d.get('pass', '?')} {d.get('phase', '?'):<8} {len(iv):>5}  (too few)")
            continue
        s = sorted(iv)
        ch = sorted(abs(y - x) for x, y in zip(iv, iv[1:]))
        out.append(f"{d.get('seq', '?'):>4} {d.get('pass', '?')} {d.get('phase', '?'):<8} {len(iv):>5} {q(s, .5):>6.2f} "
                   f"{q(s, .95):>6.2f} {q(s, .99):>6.2f} {q(ch, .5):>5.2f} {q(ch, .95):>6.2f} "
                   f"{sum(x > 50 for x in iv):>4} {sum(x > 100 for x in iv):>4} {sum(iv) / 1000:>5.1f} {b - a:>6.1f}")
        if d.get("phase") != "travel":
            per.setdefault((d.get("pass", "?"), d.get("phase", "?")), []).extend(iv)
    out.append("per pass and phase (flights): shown, median on screen, change median, change p95, p99, over 50/100")
    for (p, ph), iv in sorted(per.items()):
        s = sorted(iv)
        ch = sorted(abs(y - x) for x, y in zip(iv, iv[1:]))
        out.append(f"  pass {p} {ph:<7} {len(iv):>5} {q(s, .5):>6.2f} {q(ch, .5):>5.2f} {q(ch, .95):>6.2f} {q(s, .99):>6.2f} "
                   f"{sum(x > 50 for x in iv):>4} {sum(x > 100 for x in iv):>4}")
    # The distinct times on screen (a compositor shows each frame for whole refreshes).
    common: dict[float, int] = {}
    for _, ms in shown:
        common[round(ms, 1)] = common.get(round(ms, 1), 0) + 1
    top = sorted(common.items(), key=lambda kv: -kv[1])[:8]
    out.append("most common times on screen (ms: frames): " + ", ".join(f"{k}: {v}" for k, v in top))
    return "\n".join(out)


def pacing(tag: str) -> str:
    """C3LONG: the shape of a bench's present intervals (the frames CSV's `interval_ms`) per pass
    and phase, travel left out. The title keeps one frame in flight, so only a pair of presents
    has a fixed length (display.md "Even pacing"); when its split wanders, intervals alternate:
    lag-1 correlation below 0 and many reversals (both changes over 8 ms, opposite signs; random
    is about a third). `pairs` is the median of two frames together, what a beat would show at
    half. Each row checks itself: its frame count against the segment's in the segments CSV."""
    import csv
    path = os.path.join(LOGS, f"bench-{tag}-frames.csv")
    if not os.path.exists(path):
        return f"no {path}"
    frames: dict[int, int] = {}
    seg_path = os.path.join(LOGS, f"bench-{tag}-segments.csv")
    if os.path.exists(seg_path):
        with open(seg_path, newline="", encoding="utf-8") as f:
            for r in csv.DictReader(f):
                try:
                    frames[int(r["seq"])] = int(r["frames"])
                except (KeyError, ValueError):
                    continue
    groups: dict[tuple[int, int, str], list[float]] = {}
    with open(path, newline="", encoding="utf-8") as f:
        for r in csv.DictReader(f):
            if r.get("phase") in (None, "", "travel"):
                continue
            try:
                groups.setdefault((int(r["seq"]), int(r["pass"]), r["phase"]), []).append(float(r["interval_ms"]))
            except (KeyError, ValueError):
                continue
    out = [f"{'seq':>4} {'p':>2} {'phase':<7} {'n':>4} {'med':>6} {'chg':>6} {'lag1':>6} {'rev%':>5} {'>60':>4} {'pairs':>6}"]
    for (seq, p, ph), iv in sorted(groups.items()):
        if len(iv) < 8:
            continue
        d = [b - a for a, b in zip(iv, iv[1:])]
        m = statistics.fmean(iv)
        den = sum((a - m) ** 2 for a in iv)
        lag1 = sum((a - m) * (b - m) for a, b in zip(iv, iv[1:])) / den if den else 0.0
        rev = sum(1 for x, y in zip(d, d[1:]) if x * y < 0 and abs(x) > 8 and abs(y) > 8)
        pairs = statistics.median(a + b for a, b in zip(iv[::2], iv[1::2]))
        ok = frames.get(seq, len(iv)) == len(iv)
        out.append(f"{seq:>4} {p:>2} {ph:<7} {len(iv):>4} {statistics.median(iv):6.1f} "
                   f"{statistics.median(abs(x) for x in d):6.1f} {lag1:6.2f} {100 * rev / max(1, len(d) - 1):5.1f} "
                   f"{sum(1 for x in iv if x > 60):>4} {pairs:6.1f}" + ("" if ok else " CHECK"))
    return "\n".join(out)


def sixty_passes(tag: str) -> str:
    """Per segment of the bench, each pass's cuts state (its line `sixty: cuts for bench pass <n>:
    <state>`) against the baseline (pass 1's state): the segments paired by their place in the pass,
    spot and phase; the deltas of avg/p50/p99 ms (the host's result lines, segments flown as planned
    with their frames checked, travel left out) and of the sixty fields (medians of the 5 s windows
    wholly inside the segment); per state the deltas' median, quartiles and range over segments.
    Two passes of the baseline give the noise floor (the later against the first)."""
    run = Run(tag)
    states: dict[int, str] = {}
    for _t, _l, _g, msg in run.lines:
        m = re.match(r"sixty: cuts for bench pass (\d+): (\S+)", msg)
        if m:
            states[int(m.group(1))] = m.group(2)
    rows, _, _ = bench_lines(tag)
    if not rows:
        return f"{tag}: no `bench: result` lines"
    # The segments' times from the flight's marks (to the next mark).
    marks = []
    for t, _l, tgt, msg in run.lines:
        if tgt == "title" and "bench: " in msg:
            w = msg.split("bench: ", 1)[1].split()
            if w and w[0] == "segment" and len(w) >= 5 and w[1].isdigit():
                marks.append((t, int(w[1])))
            elif w and w[0] in ("done", "aborted"):
                marks.append((t, None))
    span = {seq: (t, marks[i + 1][0]) for i, (t, seq) in enumerate(marks[:-1]) if seq is not None}
    windows = sixty_lines(run, 0)

    def inside(seq: int) -> list[dict]:
        a, b = span.get(seq, (None, None))
        return [] if a is None else [d for d in windows if a <= d["_t"] - 5 and d["_t"] <= b + 1]

    first: dict[int, int] = {}
    for r in rows:
        if r.get("seq", "").isdigit() and r.get("pass", "").isdigit():
            p, s = int(r["pass"]), int(r["seq"])
            first[p] = min(first.get(p, s), s)
    # values[pass][(place, spot, phase)] = {metric: value}
    values: dict[int, dict[tuple, dict[str, float]]] = {}
    for r in rows:
        if not (r.get("seq", "").isdigit() and r.get("pass", "").isdigit()) or r.get("phase") == "travel" or not comparable(r):
            continue
        p, s = int(r["pass"]), int(r["seq"])
        v = {name: x for name, k in PASS_RESULT_FIELDS if (x := fnum(r, k)) is not None}
        ws = inside(s)
        for f in SIXTY_PASS_FIELDS:
            xs = [float(d[f]) for d in ws if re.fullmatch(r"-?[\d.]+", d.get(f, ""))]
            if xs:
                v[f] = statistics.median(xs)
        v["windows"] = len(ws)
        values.setdefault(p, {})[(s - first[p], r.get("spot", "-"), r.get("phase", "-"))] = v
    passes = sorted(values)
    if not passes:
        return f"{tag}: no segment flown as planned with its frames checked"
    for p in passes:
        if p not in states:
            # No pass line (a run before round 5): the state its windows held most.
            held = [d.get("cuts", "?") for k in values[p] for d in inside(first[p] + k[0])]
            states[p] = max(set(held), key=held.count) if held else "?"
    base = states[passes[0]]
    by_state: dict[str, list[int]] = {}
    for p in passes:
        by_state.setdefault(states[p], []).append(p)
    metrics = [m for m, _ in PASS_RESULT_FIELDS] + list(SIXTY_PASS_FIELDS)
    out = [f"{tag}: cuts by pass: " + ", ".join(f"{p} {states[p]}" for p in passes) + f"; baseline {base} (pass {passes[0]}'s)",
           "deltas are the state's mean less the baseline's mean of the same segment (ms; negative is faster)"]

    def deltas(a_passes: list[int], b_passes: list[int]) -> tuple[list[str], dict[str, list[float]]]:
        keys = sorted({k for p in a_passes + b_passes for k in values[p]})
        lines, per = [], {m: [] for m in metrics}
        for k in keys:
            row = []
            for m in metrics:
                a = [values[p][k][m] for p in a_passes if k in values[p] and m in values[p][k]]
                b = [values[p][k][m] for p in b_passes if k in values[p] and m in values[p][k]]
                if a and b:
                    d = sum(b) / len(b) - sum(a) / len(a)
                    per[m].append(d)
                    row.append(f"{d:+6.1f}")
                else:
                    row.append(f"{'-':>6}")
            base_avg = [values[p][k]["avg"] for p in a_passes if k in values[p] and "avg" in values[p][k]]
            win = sum(values[p][k]["windows"] for p in a_passes + b_passes if k in values[p])
            lines.append(f"  {k[0]:>3} {k[1]:<14} {k[2]:<7} {(sum(base_avg) / len(base_avg)) if base_avg else float('nan'):6.1f} {win:>3} " + " ".join(row))
        return lines, per

    short = {"frame_ms": "frame", "rec_item_cpu": "i_cpu", "rec_item_wall": "i_wall", "rec_active": "span", "rec_off": "i_off",
             "rec_long": "long", "card_busy": "card", "card_title": "c_tit"}
    head = f"  {'#':>3} {'spot':<14} {'phase':<7} {'base':>6} {'win':>3} " + " ".join(f"{short.get(m, m)[:6]:>6}" for m in metrics)
    for state, ps in by_state.items():
        if state == base:
            continue
        lines, per = deltas(by_state[base], ps)
        out += ["", f"{state} (passes {','.join(map(str, ps))}) against {base} (passes {','.join(map(str, by_state[base]))}), "
                    "by segment (base: the baseline's avg ms; win: sixty windows inside, both states):", head] + lines
        out.append(f"  {state}: median [quartiles] range (n) of the deltas over segments:")
        out += [f"    {m:<14} {_spread(per[m])}" for m in metrics]
    bp = by_state[base]
    if len(bp) >= 2:
        _lines, per = deltas([bp[0]], [bp[-1]])
        out += ["", f"noise floor: {base} pass {bp[-1]} against pass {bp[0]} (the same state; median [quartiles] range (n)):"]
        out += [f"    {m:<14} {_spread(per[m])}" for m in metrics]
    else:
        out += ["", "noise floor: one baseline pass only (fly the baseline twice, e.g. -Cuts none,marks+feed,marks+feed,none)"]
    return "\n".join(out)


# (C3NORT) The columns of `light`: the room's mean (b48d's fill) and meter.hlsli's means.
LIGHT_COLS = ["cam_room", "room_cells", "room_light", "outside", "room_mean", "room_bounce", "room_lit", "out_bounce", "out_lit", "sky_lit", "store_scale"]


def light(tag: str) -> str:
    """(C3NORT) By 5 s after the load: the EV, the room's mean light and the light on the screen (medians of their
    seconds), then the openings' lines, the clock's steps and what failed. The counters' lines give a value a second
    up to the line's own time, the last one last, so a value's second is right to about 2 s."""
    run = Run(tag)
    load = [t for t, _l, _g, msg in run.lines if "clock: the save's world clock" in msg and " applied as " in msg]
    zero = load[-1] if load else 0
    rows: dict[int, dict[str, list[float]]] = {}
    bad, failed, evs, checked = [], 0, [], 0

    def put(t: float, name: str, v: float) -> None:
        rows.setdefault(int((t - zero) // 5), {}).setdefault(name, []).append(v)

    held: list[float] = []
    for t, name, d in run.records:
        if name == "exposure" and t >= zero:
            put(t, "ev", d["ev"])
            evs.append(d["ev"])
            if "ev_held_s" in d:  # phone59 on
                put(t, "ev_held", d["ev_held_s"])
                held.append(d["ev_held_s"])
    marks, cuts = [], []
    for t, lvl, _g, msg in run.lines:
        if "er is brighter), multiplier" in msg:
            checked += 1
            failed += "checks FAILED" in msg
        cells = msg.startswith("replacement counters: the rooms' cells")
        if cells or msg.startswith(("replacement counters: the light on the screen", "replacement counters: the room's mean light")):
            n, named_ = cell_series(msg) if cells else light_series(msg)
            if cells and (j := re.search(r" jumps=(\d+)", msg)):
                far = re.search(r" far=(\d+)", msg)  # ghost59 on: the cuts over 4 m
                cuts.append(f"{t - zero} s {j.group(1)}" + (f" (far {far.group(1)})" if far else ""))
            for name, v in named_.items():
                if len(v) != n:
                    bad.append(f"{t - zero} s: {name} has {len(v)} values, the line says {n}: left out")
                    continue
                for i, x in enumerate(v):
                    at = t - (n - 1 - i)
                    if x is not None and at >= zero:
                        put(at, name, x)
        elif "rooms' openings" in msg or msg.startswith("clock: step") or (msg.startswith("exposure: ") and lvl == "WARN"):
            marks.append((t, lvl, msg))
    out = [f"run {os.path.basename(run.path)}: seconds after " + (f"the load's clock ({zero} s of the log)" if load else "the log's start (no load's clock: VICTORY_CLOCK unset)"),
           "EV: higher is brighter; ev_held: the most seconds the EV's two slots held their bits (phone59); the others before "
           "the exposure and the store scale (medians of 5 s; - none)",
           "    s " + "".join(f"{c:>12}" for c in ["ev", "ev_held", *LIGHT_COLS])]
    pick = {"cam_room": statistics.median_low, "ev_held": max}
    for k in sorted(rows):
        out.append(f"{5 * k:>5} " + "".join(f"{pick.get(c, statistics.median)(rows[k][c]):>12.4g}" if rows[k].get(c) else f"{'-':>12}" for c in ["ev", "ev_held", *LIGHT_COLS]))
    if not rows:
        out.append("  none: no exposure line and no counters' series after the load")
    out.append(f"exposure: {checked} lines, {failed} with checks FAILED" + (f", EV {min(evs):g} to {max(evs):g} after the load" if evs else "")
               + (f", the EV the same bits for {max(held):g} s at most" if held else ""))
    if cuts:
        out.append("the camera's cuts since the start, by line: " + ", ".join(cuts)
                   + (" (far: those over 4 m, which alone stop 34fb's seed)" if any("(far " in c for c in cuts) else ""))
    out += bad
    # sky74: the view's turns against the room's light: in each 5 s window with the camera in one room (3 seconds or more)
    # at one world clock (the exposure lines' minute, this window and the one before), max / min of the seconds'
    # room_light and outside (until sky74 the outside's light was the view's rays' mean: c3nort72play room 289 at noon
    # 1.25-1.74 in windows with turns).
    clocks: dict[int, set[str]] = {}
    for t, _lvl, _g, msg in run.lines:
        if msg.startswith("exposure: ") and (c := re.search(r"world clock (\d+:\d+)", msg)):
            clocks.setdefault(int((t - zero) // 5), set()).add(c.group(1))
    spread = []
    for k in sorted(rows):
        r = rows[k]
        rl, ou = r.get("room_light", []), r.get("outside", [])
        if len(clocks.get(k, set()) | clocks.get(k - 1, set())) > 1:
            continue
        if len(set(r.get("cam_room", []))) == 1 and len(rl) >= 3 and len(ou) >= 3 and min(rl) > 0 and min(ou) > 0:
            spread.append((5 * k, max(rl) / min(rl), max(ou) / min(ou)))
    if spread:
        worst = max(spread, key=lambda s: s[1])
        tenth = sorted(s[1] for s in spread)[int(0.9 * (len(spread) - 1))]
        out.append(f"sky74: in one room at one clock, max/min of a 5 s window ({len(spread)} windows): room_light median "
                   f"{statistics.median(s[1] for s in spread):.3g}, 90 % {tenth:.3g}, at most {worst[1]:.3g} ({worst[0]} s); "
                   f"outside median {statistics.median(s[2] for s in spread):.3g}, at most {max(s[2] for s in spread):.3g}")
    # dome76: the dome's outside light against what it is made of, the title's miss light of 06bb's rays in the same
    # counters' window (title_luma_marched_x1024 / marched, stored units x1024, over the window's store scale). The two
    # differ by the share of rays that go up and their tint (c3nort72play 0.8-1.4); c3nort74play's runaway was 3-13 with
    # the title's own flat.
    marched: list[tuple[float, int, int]] = []
    for t, _lvl, _g, msg in run.lines:
        if "replacement counters" in msg and "hash=06bb6e728c7c99bf" in msg and " byte=0x100 " in msg:
            sums = {k: int(v) for k, v in COUNTER_SUMS.findall(msg.split(" sums=", 1)[-1].partition(" checks=")[0])}
            if "marched" in sums and "title_luma_marched_x1024" in sums:
                marched.append((t - zero, sums["marched"], sums["title_luma_marched_x1024"]))
    against = []
    for (t0, n0, l0), (t1, n1, l1) in zip(marched, marched[1:]):
        ks = [k for k in rows if t0 <= 5 * k < t1]
        ou = [x for k in ks for x in rows[k].get("outside", [])]
        sc = [x for k in ks for x in rows[k].get("store_scale", [])]
        if n1 > n0 and l1 > l0 and ou and sc and statistics.median(sc) > 0:
            title = (l1 - l0) / (n1 - n0) / 1024.0 / statistics.median(sc)
            against.append((t1, statistics.median(ou) / title, max(ou) / title))
    if against:
        out.append("dome76: the outside's light over the title's miss light of 06bb's rays, by counters' window (median, most): "
                   + ", ".join(f"{t:.0f} s {a:.2g}/{b:.2g}" for t, a, b in against))
    # The openings' lines in full are long: their figures, and the first openings.
    said = [m for m in marks if "openings to the outside" in m[2]]
    for t, _lvl, msg in [m for m in marks if m not in said]:
        out.append(f"{t - zero:>5} s {msg}")
    for t, _lvl, msg in said[:6] + (said[-1:] if len(said) > 6 else []):
        figures = " ".join(f"{k}={v}" for k, v in re.findall(r" (n|used|instances|title_list|in_title_list|against_centre|differ)=(\S+)", msg))
        what = msg.split(" openings=", 1)[-1]
        out.append(f"{t - zero:>5} s openings: {figures}: {cut(what, 420)}")
    if len(said) > 7:
        out.append(f"      ({len(said)} openings lines; the first 6 and the last shown; grep 'openings to the outside' for every one whole)")
    return "\n".join(out)


PLACE = re.compile(r"^exposure: .*world clock (\d\d:\d\d).*; camera (\S+) fov (\S+)")


def where(tag: str, times: list[str], offset: int | None = None) -> str:
    """The camera's place a second (the exposure lines' last words, C3LIGHT). `times` are this PC's local ones, as a
    picture's file name has them; `offset` (seconds local time is ahead of UTC) is for the tests."""
    run = Run(tag)
    start = None
    with open(run.path, encoding="utf-8", errors="replace") as f:
        for raw in f:
            m = STAMP.match(ANSI.sub("", raw))
            if m:
                start = datetime.datetime(*(int(m.group(i)) for i in range(1, 7)), tzinfo=datetime.timezone.utc)
                break
    rows = [(t, m.group(1), m.group(2), m.group(3)) for t, _l, _g, msg in run.lines if (m := PLACE.match(msg))]
    if not rows or start is None:
        return "no camera place in this log (builds before C3LIGHT, or the exposure lines are off)"
    zone = datetime.timezone(datetime.timedelta(seconds=offset)) if offset is not None else None

    def local(t: int) -> str:
        return (start + datetime.timedelta(seconds=t)).astimezone(zone).strftime("%H:%M:%S")

    def say(r) -> str:
        return f"{local(r[0])} ({r[0]} s) VICTORY_PROBE_VIEW={r[2]} fov {r[3]}, world clock {r[1]}"

    if times:
        out = []
        for want in times:
            h, m, sec = (int(x) for x in want.replace("-", ":").split(":"))
            first = (start.astimezone(zone).hour * 60 + start.astimezone(zone).minute) * 60 + start.astimezone(zone).second
            at = (h * 3600 + m * 60 + sec - first) % 86400
            near = min(rows, key=lambda r: abs(r[0] - at))
            off = near[0] - at
            out.append(f"{want}: {say(near)}" + (f" ({off:+d} s off: no line nearer)" if abs(off) > 2 else ""))
        return "\n".join(out)
    stops, held = [], [rows[0]]
    for r in rows[1:]:
        a, b = ([float(v) for v in x[2].split(",")] for x in (held[0], r))
        if sum((p - q) ** 2 for p, q in zip(a[:3], b[:3])) <= 1.0:
            held.append(r)
            continue
        if held[-1][0] - held[0][0] >= 4:
            stops.append(held)
        held = [r]
    if held[-1][0] - held[0][0] >= 4:
        stops.append(held)
    return f"{len(rows)} places, {len(stops)} stops of 4 s or more:\n" + "\n".join(f"{h[-1][0] - h[0][0]:>4} s from {say(h[0])}" for h in stops)


def _fit(rows: list[tuple[tuple, float, float]]) -> list[dict]:
    """Least squares of `value = mean + the levels' effects` over rows of (levels, value, weight), by
    turns (each factor's effects the weighted means of what the others leave); each factor's effects."""
    n = len(rows[0][0])
    eff: list[dict] = [{} for _ in range(n)]
    for _ in range(200):
        for k in range(n):
            acc: dict = {}
            for lv, v, w in rows:
                a = acc.setdefault(lv[k], [0.0, 0.0])
                a[0] += w * (v - sum(eff[j].get(lv[j], 0.0) for j in range(n) if j != k))
                a[1] += w
            eff[k] = {lev: a[0] / a[1] for lev, a in acc.items()}
    return eff


WINDOW_FIELDS = ("frame_ms", "rec_active", "rec_even", "rec_long_start", "rec_tail", "wait_rec", "tick", "jobs_sum",
                 "rec_off", "submit", "card_busy", "card_idle", "q_compute", "q_both", "q_wait_graphics", "q_wait_compute",
                 "sys_busy", "sys_other", "marks")


def windows(tag: str, lead: int = 1, settle: int = 0, only: int | None = None) -> str:
    """C3READY: a bench whose cuts changed every 5 s (`Run-Bench -Windows`): the frames (the frame
    table's `cuts`, travel and the first `lead` passes left out, and `settle` ms, 300 if 0, after each change) by state,
    compared at the same place of the path: interval = state + place (2.5 s of the flight at one spot) + pass, each
    piece of one state in one place weighed by its time. `+-` is twice the standard error, from what is
    left of each 5 s stretch. Several spots: each by itself too. Then the sixty line's fields and the `ready` line by the state held.
    A run whose title numbers change by pass too (LARP_TITLE_TUNE) gives one such table for each of their states (`only`)."""
    import csv
    tuned = 1 + max((int(m.group(1)) for *_, msg in Run(tag).lines if (m := re.match(r"title tune: state (\d+)", msg))), default=0)
    if tuned > 1 and only is None:
        return "\n\n".join(f"== the title's numbers in state {s} ==\n{windows(tag, lead, settle, s)}" for s in range(tuned))
    path = os.path.join(LOGS, f"bench-{tag}-frames.csv")
    if not os.path.exists(path):
        return f"no {path}"
    cells: dict[tuple, list[float]] = {}
    last = None
    stretch, since = 0, 0.0
    front: dict[int, list[int]] = {}
    with open(path, newline="", encoding="utf-8") as f:
        for r in csv.DictReader(f):
            try:
                p, ms, at, bits = int(r["pass"]), float(r["interval_ms"]), float(r["ms"]), int(r["cuts"])
            except (KeyError, TypeError, ValueError):
                continue
            if (p, bits) != last:
                last, stretch, since = (p, bits), stretch + 1, 0.0
            since += ms
            if r["phase"] == "travel" or p <= lead or (only is not None and (p - 1) % tuned != only):
                continue
            front.setdefault(p, []).append(1 if r.get("front") == "1" else 0)
            if since - ms > (settle or 300):
                cells.setdefault((bits, (r.get("spot", ""), r["phase"], int(at // 2500)), p, stretch), []).append(ms)
    if not cells:
        return f"{tag}: no frames with their cuts"

    def judged(cells: dict[tuple, list[float]]) -> tuple[dict, dict]:
        # A piece's mean frame, weighed by the time flown in it.
        rows = [((b, pl, p), sum(v) / len(v), sum(v)) for (b, pl, p, _s), v in cells.items() if len(v) >= 5]
        eff = _fit(rows) if rows else [{}, {}, {}]
        # What is left of each stretch once place and pass are out: the spread the states are judged by.
        left: dict[tuple, list[float]] = {}
        for (b, pl, p, s), v in cells.items():
            if len(v) >= 5:
                rest = sum(v) / len(v) - eff[1].get(pl, 0.0) - eff[2].get(p, 0.0)
                a = left.setdefault((b, s), [0.0, 0.0])
                a[0] += rest * sum(v)
                a[1] += sum(v)
        by: dict[int, list[float]] = {}
        for (b, _s), (x, w) in left.items():
            by.setdefault(b, []).append(x / w)
        return eff[0], by

    def against(eff: dict, by: dict, b: int) -> str:
        def err(b: int) -> float:
            v = by[b]
            return statistics.stdev(v) / len(v) ** 0.5 if len(v) > 1 else float("nan")

        return "".join(f" {other:>#11x} {eff[b] - eff[other]:>+7.2f} {2 * (err(b) ** 2 + err(other) ** 2) ** .5:>5.2f}"
                       for other in sorted(by) if other < b)

    eff, by = judged(cells)
    states = sorted(by)

    run = Run(tag)
    named: dict[str, int] = {}
    for _t, _l, _g, msg in run.lines:
        m = re.match(r"sixty: larp's recording cuts: .*windows: (\S+) a line", msg)
        if m:
            named = {w: i for i, w in enumerate(m.group(1).split(","))}
    out = [f"{tag}: cuts by 5 s, passes after {lead}; the states asked for: " + (", ".join(named) or "?"),
           f"  {'bits':>11} {'stretches':>9} {'s':>6} {'frames':>7} {'mean ms':>8} {'p50':>6} {'p99':>6} {'>50/min':>8} "
           f"{'against':>11} {'ms':>7} {'+-':>5}"]
    for b in states:
        v = sorted(x for k, c in cells.items() if k[0] == b for x in c)
        secs = sum(v) / 1e3
        line = (f"  {b:>#11x} {len(by[b]):>9} {secs:>6.1f} {len(v):>7} {sum(v) / len(v):>8.2f} {v[len(v) // 2]:>6.1f} "
                f"{v[min(len(v) - 1, int(.99 * len(v)))]:>6.1f} {sum(x > 50 for x in v) / secs * 60:>8.1f}")
        out.append(line + against(eff, by, b))
    spots = sorted({k[1][0] for k in cells})
    for spot in spots if len(spots) > 1 else []:
        there = judged({k: v for k, v in cells.items() if k[1][0] == spot})
        out += [f"  at {spot} alone:"] + [f"  {b:>#11x} {'':>43}" + against(*there, b) for b in sorted(there[1])[1:]]
    out.append("  window in front, share of frames by pass: " + " ".join(f"{p}:{sum(v) / len(v):.2f}" for p, v in sorted(front.items())))
    began = {}
    for t, _l, _g, msg in run.lines:
        m = re.match(r"sixty: cuts for bench pass (\d+):", msg)
        if m:
            began[int(m.group(1))] = t
    start = began.get(lead + 1, 0)
    held: dict[str, list[dict]] = {}
    for d in sixty_lines(run, start + 10):
        if only is not None and (max((p for p, t in began.items() if t <= d["_t"]), default=1) - 1) % tuned != only:
            continue
        held.setdefault(d.get("cuts", "?"), []).append(d)
    held.pop("mixed", None)
    short = {w: w if len(w) < 24 else "+".join(x for x in w.split("+") if not all(x in o.split("+") for o in held)) or "(common)" for w in held}
    out += ["", "the sixty line's windows by the cuts held (mean +- twice its error; a hint only: travel included, not matched by place):",
            f"  {'':<16}" + "".join(f"{short[w][:18] + ' n' + str(len(held[w])):>22}" for w in held)]

    def cell(v: list[float]) -> str:
        e = 2 * statistics.stdev(v) / len(v) ** .5 if len(v) > 1 else 0.0
        return f"{statistics.fmean(v):>13.2f} +-{e:>6.2f}" if v else f"{'-':>22}"

    for k in WINDOW_FIELDS:
        out.append(f"  {k:<16}" + "".join(cell([float(d[k]) for d in held[w] if re.fullmatch(r"-?[\d.]+", d.get(k, ""))]) for w in held))
    for field, place in (("top_rec", "0x1443c433c"), ("top_update", "0x14509898d"), ("top_update", "0x1405df645")):
        vals = {w: [float(m.group(1)) for d in held[w] if (m := re.search(place + r":([\d.]+)", d.get(field, "")))] for w in held}
        out.append(f"  {place[2:] + ' ' + field[4:]:<16}" + "".join(cell(vals[w]) for w in held))
    out.append("  jobs at         " + "".join(f"{','.join(sorted({x for d in held[w] for x in re.findall(r'jobs@-?[0-9]+x[0-9]+', d.get('prio', ''))}))[:40]:>42}" for w in held))
    ready: dict[str, list[dict]] = {}
    bad = 0
    for t, _l, _g, msg in run.lines:
        if t >= start + 10 and (m := re.search(r"c3dropit ready: (.*)", msg)):
            d = dict(re.findall(r"([a-z_]+)=(\S+)", m.group(1)))
            ready.setdefault(d.get("on", "?"), []).append(d)
            bad += d.get("check") != "ok"
    if ready:
        out += ["", f"the ready line (medians by on=; checks not ok: {bad}):"]
        for k in next(iter(ready.values()))[0]:
            if k in ("on", "check", "picked"):
                continue
            out.append(f"  {k:<16}" + "".join(f"{on + '=' + format(statistics.median(float(d[k]) for d in ds if k in d), '.10g'):>16}" for on, ds in sorted(ready.items())))
        if "1" in ready:
            out.append("  picked, the last line with it on: " + ready["1"][-1].get("picked", "-"))
    return "\n".join(out)


def sound(tag: str, after: float | None = None) -> str:
    """The lines `c3ch3 sound`, `watch` and `stood` (`larp-hle` ch3fix.rs, soundwatch.rs;
    docs/topics/chapter3-play.md "The sound"): sums and extremes by the state the ring, the filling
    and the waking were in. A window in which one of them changed counts for none, nor does one
    before the device asks for sound."""
    run = Run(tag)
    # (Counted a window; the most, or the least, of a window.)
    sums = ("out_silent", "out_silent_title", "out_low", "out_missed", "out_anew", "out_anew_asked", "loops_long",
            "sleeps_late", "mixes_long", "filled", "woken", "woken_late", "xma_dry")
    tops = ("mix_top_us", "loop_top_us", "sleep_over_top_us", "wake_to_mix_top_us", "out_gap_top_us")
    by: dict[str, list[dict[str, str]]] = {}
    watch: dict[str, dict[str, int]] = {}
    stood: list[str] = []
    said: list[str] = []
    state, left_out = "", 0
    for t, lvl, _tgt, msg in run.lines:
        if after is not None and t < after:
            continue
        if msg.startswith("c3ch3 sound: ") and lvl == "WARN":
            said.append(f"  {t:>5} s WARN {msg[13:]}")
        elif msg.startswith("c3ch3 sound: "):
            d = dict(re.findall(r"([a-z_0-9]+)=(\S+)", msg))
            now = f"ring {d.get('blocks', '?')}" + "".join(f" {k}" for k in ("fill", "wake") if d.get(k) == "1")
            if d.get("own") == "0":
                now += " worker"
            if d.get("turned") == "1" or d.get("out_periods", "0") == "0":
                state, left_out = "", left_out + 1
                continue
            state = now
            by.setdefault(state, []).append(d)
            if d.get("check", "ok") != "ok":
                said.append(f"  {t:>5} s check={d['check']} ({state})")
        elif msg.startswith("c3ch3 watch: "):
            for k, v in re.findall(r"(by_[a-z_]+)=(\d+)", msg):
                if state and int(v):
                    at = watch.setdefault(k[3:], {})
                    at[state] = at.get(state, 0) + int(v)
        elif msg.startswith("c3ch3 stood: "):
            stood.append(f"  {t:>5} s {state or 'changed'}: {msg[13:]}")
    if not by:
        return f"{tag}: no `c3ch3 sound` line with periods in it"
    cols = sorted(by)
    minutes = {c: len(by[c]) / 12 for c in cols}
    wide = max(12, max(len(c) for c in cols) + 2)
    def row(name: str, cells: list[str]) -> str:
        return f"  {name:<34}" + "".join(f"{c:>{wide}}" for c in cells)
    def nums(c: str, k: str) -> list[float]:
        return [float(d[k]) for d in by[c] if re.fullmatch(r"-?\d+(\.\d+)?", d.get(k, ""))]
    def cell(vs: list[float], text) -> str:
        return text(vs) if vs else "-"
    out = [f"{tag}: the sound by the switches' state; {left_out} windows left out (a switch changed, or no sound yet)",
           row("", cols), row("minutes", [f"{minutes[c]:.1f}" for c in cols]),
           row("mixes in 5 s (median)", [cell(nums(c, "mixes"), lambda v: f"{statistics.median(v):.0f}") for c in cols]),
           row("least left in the ring, ms", [cell(nums(c, "out_left_ms"), lambda v: f"{min(v):.1f}") for c in cols]),
           row("  median of a window's least", [cell(nums(c, "out_left_ms"), lambda v: f"{statistics.median(v):.1f}") for c in cols]),
           row("silent windows", [str(sum(v > 0 for v in nums(c, "out_silent"))) for c in cols])]
    for k in sums:
        out.append(row(f"{k}, all (a minute)", [cell(nums(c, k), lambda v: f"{sum(v):.0f} ({sum(v) / minutes[c]:.2f})") for c in cols]))
    lows = {c: [float(d["out_low"]) for d in by[c] if d.get("out_low", "0") != "0" and d.get("loops_long", "0") != "0"] for c in cols}
    out.append(row("out_low of a window with a stop", [cell(lows[c], lambda v: f"{statistics.mean(v):.1f}") for c in cols]))
    for k in tops:
        out.append(row(f"{k}, the most", [cell(nums(c, k), lambda v: f"{max(v):.0f}") for c in cols]))
    who = {c: {} for c in cols}
    for c in cols:
        for d in by[c]:
            if d.get("stood", "no") != "no":
                who[c][d["stood"]] = who[c].get(d["stood"], 0) + 1
    for name in sorted({n for c in cols for n in who[c]}):
        out.append(row(f"windows in which stood {name}", [str(who[c].get(name, 0)) for c in cols]))
    for name, at in sorted(watch.items(), key=lambda kv: -sum(kv[1].values())):
        out.append(row(f"stops by the watch: {name}", [str(at.get(c, 0)) for c in cols]))
    if stood:
        out += ["", f"each stop the watch told of ({len(stood)}):"] + [line[:420] for line in stood[-60:]]
    if said:
        out += ["", f"warnings and checks ({len(said)}):"] + [line[:520] for line in said[-40:]]
    return "\n".join(out)


def dropit(tag: str, only: str | None = None) -> str:
    """The ports' own lines (`c3dropit <name>: key=value ...`, docs/topics/dropit-ports.md), per pass of
    a bench: each number's median over the windows wholly inside the pass (a pass begins at its line
    `sixty: cuts for bench pass <n>: <state>`; its first 10 s are left out: the teleport and what a
    cut hands back), words as they stand, and every check that did not say ok. `only`: one line's
    name. Without passes the whole run is one."""
    run = Run(tag)
    passes: list[tuple[int, int, str]] = []
    got: dict[str, dict[int, dict[str, list[str]]]] = {}
    bad: list[str] = []
    for t, _lvl, _tgt, msg in run.lines:
        m = re.match(r"sixty: cuts for bench pass (\d+): (\S+)", msg)
        if m:
            passes.append((t, int(m.group(1)), m.group(2)))
            continue
        m = re.search(r"c3(?:dropit |bv |v9 |ch3 )?([a-z]+): (.*)", msg)
        if not m or (only and m.group(1) != only):
            continue
        name, rest = m.group(1), m.group(2)
        pairs = re.findall(r"([a-z_0-9]+)=(\S+)", rest)
        cut = dict(pairs).get("cut")
        name = f"{name} {cut}" if cut else name
        at = passes[-1] if passes else (0, 0, "-")
        check = dict(pairs).get("check", "ok")
        if check != "ok":
            bad.append(f"  {t:>5} s pass {at[1]} {name}: check={check}")
        if passes and t - at[0] < 15:
            continue
        for k, v in pairs:
            if k not in ("check", "cut"):
                got.setdefault(name, {}).setdefault(at[1], {}).setdefault(k, []).append(v)
    if not got:
        return f"{tag}: no `c3dropit` lines" + (f" named {only}" if only else "")
    seen = {p: st for _t, p, st in passes} or {0: "-"}
    out = [f"{tag}: medians by pass; passes: " + ", ".join(f"{p} {st}" for p, st in seen.items())]
    for name in sorted(got):
        by = got[name]
        cols = sorted(by)
        out += ["", f"{name}:", f"  {'':<22}" + "".join(f"{'p' + str(c):>12}" for c in cols)]
        for k in dict.fromkeys(k for c in cols for k in by[c]):
            row = []
            for c in cols:
                vs = by[c].get(k, [])
                nums = [float(v) for v in vs if re.fullmatch(r"-?\d+(\.\d+)?", v)]
                if not vs:
                    row.append("-")
                elif len(nums) == len(vs):
                    row.append(f"{statistics.median(nums):.10g}")
                else:
                    row.append(max(set(vs), key=vs.count)[:40])
            if any(v not in ("0", "-") for v in row):
                out.append(f"  {k:<22}" + "".join(f" {v:>11}" for v in row))
    out += ["", f"checks that did not say ok: {len(bad)}"] + bad[:20]
    return "\n".join(out)


def tail(tag: str, after: int | None = None) -> str:
    """The longest frames (C3LMB, `sixty tail:`, docs/topics/core3-sixty-line.md "The tail line"): what
    they have above the median frame, the lines weighted by their long frames; by cuts where a run
    switches them. A counter a line does not name counts as nothing above."""
    run = Run(tag)
    state = "-"
    got: dict[str, list] = {}
    for t, _lvl, _tgt, msg in run.lines:
        if m := re.search(r"\bcuts=(\S+)", msg):
            state = m.group(1)
        m = re.search(r"sixty tail: frames=(\d+) long=(\d+)(?: median_ms=(\S+) long_ms=(\S+) worst_ms=(\S+) long_by=(\S+) worst_by=(\S+)(?: worst_submit=(\S+))?)?", msg)
        if m and t >= (after or 0):
            got.setdefault(state, []).append((t, m))
    if not got:
        return f"{tag}: no `sixty tail:` lines"
    out = []
    # The functions the sampler saw (`LARP_SIXTY=2`), weighted by the lines' long frames.
    seen: dict[str, list[float]] = {}
    long_seen = 0
    for t, _lvl, _tgt, msg in run.lines:
        m = re.search(r"sixty tail functions: long=(\d+) looks=\d+ (\S*)", msg)
        if not m or t < (after or 0):
            continue
        n = int(m.group(1))
        long_seen += n
        for part in m.group(2).split(","):
            if k := re.match(r"(.+):\+?(-?[\d.]+)/([\d.]+)$", part):
                v = seen.setdefault(k.group(1), [0.0, 0.0, 0])
                v[0] += float(k.group(2)) * n
                v[1] += float(k.group(3)) * n
                v[2] += n
    if long_seen:
        out += [f"{tag}: functions with more time in the {long_seen} long frames than in the others (ms a frame):",
                f"  {'':<44}{'more':>9}{'others':>9}{'named in':>10}"]
        for k, (more, other, n) in sorted(seen.items(), key=lambda x: -x[1][0])[:40]:
            out.append(f"  {k:<44}{more / long_seen:>9.2f}{other / n:>9.2f}{100 * n / long_seen:>9.0f}%")
    for state, rows in got.items():
        frames = sum(int(m.group(1)) for _, m in rows)
        long = sum(int(m.group(2)) for _, m in rows)
        out += ["", f"{tag}: {len(rows)} lines, {frames} frames, {long} long ({100 * long / max(frames, 1):.1f} %), cuts={state}"]
        rows = [(t, m) for t, m in rows if m.group(4)]
        if not rows:
            continue
        mean = lambda i: sum(float(m.group(i)) * int(m.group(2)) for _, m in rows) / long
        out.append(f"  a long frame {mean(4):.1f} ms, the median frame {mean(3):.1f} ms")
        by: dict[str, list[float]] = {}
        for _, m in rows:
            for part in m.group(6).split(","):
                k = re.match(r"(.+):\+([\d.]+)/([\d.]+)$", part)
                if k:
                    v = by.setdefault(k.group(1), [0.0, 0.0, 0])
                    n = int(m.group(2))
                    v[0] += float(k.group(2)) * n
                    v[1] += float(k.group(3)) * n
                    v[2] += n
        out.append(f"  {'above the median frame':<44}{'more':>9}{'median':>9}{'named in':>10}")
        for k, (more, med, n) in sorted(by.items(), key=lambda x: -x[1][0])[:34]:
            out.append(f"  {k:<44}{more / long:>9.1f}{med / n:>9.1f}{100 * n / long:>9.0f}%")
        out.append("  the longest:")
        for t, m in sorted(rows, key=lambda x: -float(x[1].group(5)))[:6]:
            out.append(f"  {t:>5} s {float(m.group(5)):>7.1f} ms  {m.group(7)[:330]}")
            if m.group(8):  # C3HUNT
                out.append(f"  {'':>20}  the submitting threads: {m.group(8)}")
    return "\n".join(out)


_FRESH: dict = {}


def _fresh():
    """This file as it is now on disk: the MCP server answers with the current code, so an edit to
    runlog.py takes effect at the next call without restarting the server (2026-12-05)."""
    import importlib.util
    st = os.stat(__file__).st_mtime_ns
    if _FRESH.get("mtime") != st:
        spec = importlib.util.spec_from_file_location("runlog_fresh", __file__)
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
        _FRESH.update(mtime=st, mod=mod)
    return _FRESH["mod"]


def mcp_main() -> None:
    from mcp.server.fastmcp import FastMCP

    app = FastMCP("runlog", instructions=(
        "Victory's game-run logs (Logs\\probe-<tag>.log) in a few hundred bytes: use these "
        "instead of reading or grepping the 3-4 MB logs. 'The world' = after the loading screens; "
        "pass after_s to set it."))

    @app.tool()
    def run_list(count: int = 12) -> str:
        """The newest run logs: tag, size, time."""
        return _fresh().runs(count)

    @app.tool()
    def run_summary(tag: str, after_s: int | None = None) -> str:
        """A run's world medians [min-max]: fps, frame split (R, chain, pass, wait), sync, card, read set,
        page check, and its warnings/errors grouped by kind."""
        return _fresh().summary(tag, after_s)

    @app.tool()
    def run_series(tag: str, after_s: int | None = None) -> str:
        """A run's key figures per 5 s window, one row each (to see drops and warm-up)."""
        return _fresh().series(tag, after_s)

    @app.tool()
    def run_compare(tag_a: str, tag_b: str, after_a_s: int | None = None, after_b_s: int | None = None) -> str:
        """Two runs' world medians side by side, with B/A."""
        return _fresh().compare(tag_a, tag_b, after_a_s, after_b_s)

    @app.tool()
    def run_card(tag: str, after_s: int | None = None, tag_b: str | None = None, after_b_s: int | None = None) -> str:
        """Where the card's time goes under core 2 (the card split, C2C): busy, idle and the gaps inside
        submissions, the title's lists by its queue, our own lists, and in the frames timed in detail our
        passes inside the title's lists, its barriers and its calls by kind (us a call), the calls by time
        a call, and the top pipelines. With tag_b, the two runs' split medians side by side."""
        return _fresh().card(tag, after_s, tag_b, after_b_s)

    @app.tool()
    def run_card_phases(tag: str, top: int = 12) -> str:
        """C2PACE round 19: the card split by bench segment (windows wholly inside each): title lists,
        the detail frames' calls by kind (ms, calls, us a call), ours inside (rt, alias, patch), stage
        1's builds and refits; then per spot the `top` pipelines that differ most between route and
        circle (rq: programs with ray queries)."""
        return _fresh().card_phases(tag, top)

    @app.tool()
    def run_gpu_loss(tag: str, limit: int = 4) -> str:
        """GPU device removal reason, stalled fences, flight queues and DRED faults and breadcrumbs.
        Shows up to limit details (1-12) per section, including a nearby command when known."""
        return _fresh().gpu_loss(tag, limit)

    @app.tool()
    def run_grep(tag: str, pattern: str, limit: int = 20, width: int = 0, after_s: int | None = None) -> str:
        """Lines of a run's log matching a regex (message or target), colour codes stripped, WHOLE (width 0,
        the default; a width > 0 cuts each to that many characters and marks the cut with "…", and the head says
        how many were cut), the last `limit` of them (0: all), with seconds from the log's start."""
        return _fresh().grep(tag, pattern, limit, width, after_s)

    @app.tool()
    def run_named(tag: str, marker: str, pattern: str, limit: int = 20, width: int = 0, after_s: int | None = None) -> str:
        """The items lines holding `marker` name after "first: " (split at " | ") that match the regex
        `pattern`, each text once with how often and when first, whole (a width > 0 cuts, marked "…") (C2PIC: e.g. marker
        "geometry bound fresh", pattern "PUT A PASS LATER")."""
        return _fresh().named(tag, marker, pattern, limit, width, after_s)

    @app.tool()
    def run_beat(tag: str, after_s: int | None = None, until_s: int | None = None, rows: int = 40) -> str:
        """C2RT round 25: stage 1's per-frame beat (rt/beat.rs) between after_s and until_s: each
        field's total, strongest period in frames (autocorrelation) and spikes with their gaps, then the
        last `rows` frames (frame, ms, fields)."""
        return _fresh().beat(tag, after_s, until_s, rows)

    @app.tool()
    def run_bench(tag: str) -> str:
        """A benchmark run (VICTORY_BENCH, docs/topics/benchmark.md): the flight's start mark, one
        row per segment (pass, spot, phase: frames, avg/p50/p99/max ms, 1% low fps, hitches over 50
        and 100 ms, GPU executing ms, draws and drops a frame, VRAM and RAM GB, pipelines being built
        at start/end, plan state and self-check), then the host's summary per phase and overall."""
        return _fresh().bench(tag)

    @app.tool()
    def run_bench_compare(tag_a: str, tag_b: str) -> str:
        """Two benchmark runs segment by segment (pass, spot, phase), B against A: avg, p50 and p99 ms
        with % differences, 1% lows, hitches, VRAM, GPU ms; flags segments that differ from the plan,
        fail their check, or whose frame counts or lengths differ widely; then the similarity per
        phase and overall (median absolute % difference of avg ms over segments comparable in both)."""
        return _fresh().bench_compare(tag_a, tag_b)

    @app.tool()
    def run_sixty(tag: str, after_s: int | None = None, exe: str | None = None) -> str:
        """Core 3's "sixty" lines (LARP_SIXTY, docs/topics/core3-sixty.md): medians per state of the
        in-run switches (bg=, flights), checks that are off, the bound, the submit thread by place,
        the title's wait places, the sampler's split by module and hot functions (with `exe`, a
        larp.exe whose PDB names larp+0x.. offsets)."""
        return _fresh().sixty(tag, after_s, exe)

    @app.tool()
    def run_sixty_passes(tag: str) -> str:
        """C3SIXTY round 5: a core 3 bench run with one cuts state a pass (Run-Bench -Passes N -Cuts
        a,b,...): each segment paired with the same segment of the other passes; per state against the
        baseline (pass 1's state) the per-segment deltas of avg/p50/p99 ms and of the sixty fields, their
        median, quartiles and range, and the baseline's own passes against each other (noise floor)."""
        return _fresh().sixty_passes(tag)

    @app.tool()
    def run_where(tag: str, times: list[str] | None = None) -> str:
        """C3LIGHT: where the camera stood (x,y,z,yaw,pitch as VICTORY_PROBE_VIEW takes them, and the world clock) at this
        PC's local times HH:MM:SS, as a picture's or film's file name has them; without times, the camera's stops."""
        return _fresh().where(tag, times or [])

    @app.tool()
    def run_light(tag: str) -> str:
        """C3NORT: by 5 s after the load the title's exposure (on unless VICTORY_EXPOSURE_LOG=0; a higher EV is a
        brighter picture; the seconds its EV held its bits), the room's mean light and the light on the screen before
        the exposure (rooms', the outside's, the sky's), the camera's cuts (far: over 4 m), then the clock's steps, the rooms' openings and the checks that failed."""
        return _fresh().light(tag)
    def run_windows(tag: str, lead: int = 1, settle: int = 0) -> str:
        """A bench whose cuts change every 5 s inside each pass (Run-Bench -Cuts a,b,c -Windows): the
        states' frame times compared at the same places of the path with their error, then the sixty
        line's fields and the `ready` line by state. `lead`: passes at the start left out."""
        return _fresh().windows(tag, lead, settle)

    @app.tool()
    def run_counters(tag: str, which: str, after_s: int | None = None) -> str:
        """C3NORT: one replacement's `replacement counters` lines read whole (never cut at a width):
        `which` is its byte (0x478, 0xdd0) or hash (34fb51b8a0312e82). Each sum since the start, its growth
        since the line before, the windows' ratios of sums sharing a stem (resolve_seeded/resolve_young),
        and every failed check."""
        return _fresh().counters(tag, which, after_s)

    @app.tool()
    def run_cpu(tag: str, after_s: int | None = None, top: int = 40) -> str:
        """C3CPU: where all of larp's processor time goes, ms a frame, by exact counters: every group of threads, and
        every job of the title's workers by function (cpu, wall, runs, longest). Runs with LARP_SIXTY=1 or 2."""
        return _fresh().cpu(tag, after_s, top)

    @app.tool()
    def run_dropit(tag: str, only: str | None = None) -> str:
        """The lines of the ports from DropItLikeItsHot (`c3dropit <name>:`) as a table: each number's
        median per bench pass, and every check that failed. `only`: one line's name (pass, quick, copies,
        place, lean, order, side, wake, denorm, join, cells, bind, locks, card, tex, cpu)."""
        return _fresh().dropit(tag, only)

    app.run()


def main(argv: list[str]) -> int:
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    if not argv or argv[0] in ("-h", "--help", "help"):
        print(__doc__)
        return 0
    if argv[0] == "--mcp":
        mcp_main()
        return 0

    def opt(name: str, default=None):
        if name in argv:
            i = argv.index(name)
            v = argv[i + 1]
            del argv[i:i + 2]
            return int(v)
        return default

    default_limit = 4 if argv[0] == "gpu-loss" else 20
    after, limit, width, until = opt("--after"), opt("--limit", default_limit), opt("--width", 0), opt("--until")
    op, args = argv[0], argv[1:]
    if op == "runs":
        print(runs(int(args[0]) if args else 12))
    elif op == "gpu-loss":
        print(gpu_loss(args[0], limit))
    elif op == "summary":
        print(summary(args[0], after))
    elif op == "series":
        print(series(args[0], after))
    elif op == "compare":
        print(compare(args[0], args[1], after, after))
    elif op == "card":
        print(card(args[0], after, args[1] if len(args) > 1 else None, after))
    elif op == "card-phases":
        print(card_phases(args[0], limit if "--limit" in argv else 12))
    elif op == "grep":
        print(grep(args[0], args[1], limit, width, after))
    elif op == "named":
        print(named(args[0], args[1], args[2], limit, width, after))
    elif op == "beat":
        print(beat(args[0], after, until, limit))
    elif op == "bench":
        print(bench(args[0]))
    elif op == "bench-compare":
        print(bench_compare(args[0], args[1]))
    elif op == "sixty":
        exe = None
        if "--exe" in args:
            i = args.index("--exe")
            exe = args[i + 1]
            del args[i:i + 2]
        print(sixty(args[0], after, exe))
    elif op == "cpu":
        print(cpu(args[0], after, limit if "--limit" in argv else 40))
    elif op == "sixty-passes":
        print(sixty_passes(args[0]))
    elif op == "light":
        print(light(args[0]))
    elif op == "where":
        print(where(args[0], args[1:]))
    elif op == "windows":
        print(windows(args[0], *(int(a) for a in args[1:3])))
    elif op == "sound":
        print(sound(args[0], after))
    elif op == "dropit":
        print(dropit(args[0], args[1] if len(args) > 1 else None))
    elif op == "tail":
        print(tail(args[0], after))
    elif op == "pacing":
        print(pacing(args[0]))
    elif op == "presentmon":
        print(presentmon(args[0]))
    elif op == "counters":
        print(counters(args[0], args[1], after))
    else:
        print(__doc__)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
