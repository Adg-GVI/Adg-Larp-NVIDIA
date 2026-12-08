# Core 2: the card's memory and streaming while moving (C2CH)

What holds the card's memory on a long drive, how core 2 lets host copies go, and where a moving
frame's time goes. Host textures, detiling and held levels themselves:
[core2-textures.md](core2-textures.md); the chain and the pass's fixed cost:
[core2-chain.md](core2-chain.md).

## What holds the card's memory

- Run core2explore1 (a drive of ~900 s; budget 30.0 GB): in use 26.0 GB at 158 s, 44.5 GB at
  891 s (+18.5). Host textures 9.8 → 26.8 GB (+17.0 of it); the arena's pool flat
  (`c2_used_mb` 11,673). Nothing was let go: `tex_gone` 0, "0 looks for textures to let go". (run core2explore1)
- Of the host textures' growth (`host_tex_mb` = `c2_tex_mb` + `c2_untracked_mb`, 17,488 + 9,335
  at 891 s): copies registered with core 2 that no title slot shows (`c2_tex_unshown_mb`) 2.6 →
  11.9 GB (154,604 copies), the shown ones flat (~5.7 → 5.6 GB); host textures no title texture
  holds as its copy (`host_tex` − `title_tex`) 5,447 → 125,730, which follows core 1's "replaced by
  one with more levels" (~7,450 → ~127,500; at 555 s 67,923 against ~70,000). (run core2explore1)
- The replaced: core 2 makes the pool's views again on a refitted copy (`views::remakes_due` →
  `descriptor::host::make_view` → `placed_texture` → `resource::want_level`). For a texture no
  slot shows, `want_level` took the copy the refit had just cut, put it in `resource::REPLACED`
  and made a new one, which no `track` registered (never detiled); `REPLACED` is emptied only by
  core 1's sweep (`host::sweep`), which never runs under core 2. Under core 2 (with held levels
  on) `want_level` now does nothing: the refit alone makes copies again. (code resource.rs)
- A refit's old copies do go: after their views are made again, through core 2's quarantine
  (`c2_old_copies_gone` 146,055, `c2_old_copies` 272 waiting at 891 s). Title memory unmapped
  under a copy only cuts it to its last level (the refit, `held::mapped_from`); it never went. (run core2explore1)
- The unshown: streamed textures described again in another size or place get a resource each
  (`resource::texture_at`, kept for the run); their copies stayed with the pool slots that kept
  them (`views` `Pool::kept`, 978,207 of the pool's ~1,000,000 slots in use at 891 s). (run core2explore1)

## The let-go

- `Textures::let_go_away` (`core2/textures.rs`, at each visibility point; `VICTORY_CORE2_LET_GO`,
  on unless `0`): textures no title slot has shown for 10 s, or 2 s while the card's use is 85 %
  of its budget or more (`cardmem::pressed`), the longest away first, 1,024 a point at most
  (`held::away_for`; a texture is away from the moment its last slot shows something else).
- For each: its pool slots take the null view and give up their keys once none was used for 60
  frames and the card is past them (`views::let_go_texture`, `views::quiet`); it leaves the
  registry; the copy is taken if it is one the title fills, without a twin, and nothing else
  holds it (one `Arc`, one COM reference: `resource::take_idle_copy`), then dropped once the card
  is two submissions past (`views::quarantine`, the head list sent at this point included). A
  copy still held is registered again and looked at after another wait (`held::retry_later`).
- The copies of `REPLACED` past a second and four frames take the same quarantine.
- The next view of the texture makes a new slot, the copy, and registers it dirty: the head list
  fills it at the next point.
- Its pool slots are taken again by new views ([descriptors.md](descriptors.md) "Core 2's view
  pool over a long play"). Shortcut: a record the title keeps in a heap and draws with, never
  written or copied again, reads the null view, then another view. In core2drive1 no sampled record
  named a let-go slot ("a slot not made" 0 in every checks line until the clock began at 452 s,
  ~243,000 live keys of 983,351 slots by then). (run core2drive1)
- Test `core2::textures::tests::a_copy_no_slot_shows_is_let_go`. (test a_copy_no_slot_shows_is_let_go)

## The card memory line

- "core 2 card memory (C2CH, every build)" every 5 s, counted on a thread of its own
  (`core2/cardmem.rs`; runlog `cm_*`): budget and use, the most at a point, points over the
  budget (`cm_over`), host textures alive (`cm_host_tex`, `_mb`), title-filled copies by census,
  unmapped estimates, the arena's pool, refits, then the let-go since the last line (`cm_let_go`,
  `_mb`, `cm_let_go_held`, `cm_replaced_gone`), textures away (`cm_away`), copies in quarantine,
  pool slots let go, and host textures no title texture holds as its copy (`cm_loose`).
- Self-check `cm_bad`: the census's copies never exceed the layer's count. The census holds the
  textures' table lock through its walk (every 16th placed texture asks Windows about its first
  page). (code cardmem.rs)

## Streaming while moving

- core2explore1 at 482 s (running): synced pass 66.55 ms, of it textures 47.20 = views made
  again and mappings 10.36 + refits 11.36 + marking 1.39 + head list 24.07, for 1,234 textures
  (standing: ~240, 5-6 ms); marked by tiles changed 1,145.8 a point, registered 89.9. The
  present's token was set 168 ms after it was put: the title waits on the pass. Our card work
  (`cs_ours_est`) 25.9 ms moving, ~4 standing. (run core2explore1)
- The cuts line splits the tiles taken at the points by kind (`tl_written`: by page number or
  through views outside; `tl_mapped`; `tl_unmapped` alone) and the textures marked by source
  (`mk_*`, the same kinds), so a moving run names which kind costs the head list. Runlog also
  reads the pass's parts (`tx_pass_ms`, `tx_views_ms`, `tx_refits_ms`, `tx_marking_ms`,
  `tx_head_ms`, `tx_textures`). Test `core2::arena::tests::changed_tiles_are_told_by_kind`. (test changed_tiles_are_told_by_kind)

## Unconfirmed

- The let-go keeps a long drive under the budget: `cm_used_mb` < `cm_budget_mb`, `cm_over` 0,
  `cm_host_tex_mb` flat once driving, `cm_loose` in the hundreds, "replaced by one with more
  levels" flat, `c2_tex_unshown_mb` well under 1 GB.
- Copies replaced for unshown textures were never detiled (a remade view showing an empty copy):
  a picture fault of streamed textures fits, not measured.
- Which tile kind dominates a moving frame's marks: `tl_*`, `mk_*` in a moving run.
