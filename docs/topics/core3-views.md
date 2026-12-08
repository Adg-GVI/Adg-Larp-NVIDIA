# Core 3: placed views' shapes (C3VIEWS)

How core 3 (larp) keys views of placed memory, and which words of the title's view descriptions
are stack junk. The rest of view translation: [descriptors.md](descriptors.md).

## The keys and the junk words

- Core 3 (larp) names a view of placed memory (device slots 0x230/0x238,
  `CreatePlacedRaw{ShaderResource,UnorderedAccess}ViewX`) in its record by address and a shape
  number. A shape is the view without its address: the 14-word resource description and the
  16-word view description (`crates/larp-gpu/src/descriptor.rs` `shape_of`). Shapes are
  kept for the run (`SHAPES` = 4,194,304, about 120 bytes each); once all are taken, each new
  view becomes an entry of the view table, which nothing frees (a placed view has no resource).
- **The title leaves stack junk in words the console never reads**, so one view came as a new
  shape at nearly every making. Proven from the title's code: the constant buffers' raw views
  (FUN_144d9f200, called by the table builder for each changed constant buffer) store the
  resource description at RSP+0x60 and the view at RSP+0x20 (0x144d9f29a-0x144d9f346) and never
  write resource words 1 and 13 (RSP+0x64, +0x94) or view words 3 and 9 (RSP+0x2c, +0x44); the
  texture view writer's resource description (FUN_144ecc940) leaves words 1 and 13 too. (title)
- What is junk, by the console's layouts (`d3d12_xs.h` `D3D12_RESOURCE_DESC`,
  `D3D12XBOX_SHADER_RESOURCE_VIEW_DESC`, `D3D12XBOX_UNORDERED_ACCESS_VIEW_DESC`): resource
  words 1 (after the dimension) and 13 (tail); a shader view's word 3 (before its 8-byte aligned
  union) and its union words (4-9) past the member of its dimension; an unordered view's union
  words (2-9) past its member and its tail word 15. The title's own per-dimension copy of a
  shader view (FUN_144ecc890) copies exactly the kept words (and word 9 of a buffer view, its
  padding). Kept: the image format, memory type, warn level and performance modulation (12-15) of
  a shader view, the counter location (12-13) and memory type (14) of an unordered one; a 2D
  array, a structure or an unknown dimension keeps its whole union. (header)
- Now `without_junk` zeroes them as the title makes the view (`create_placed_srv`/`_uav`, so
  every path, the table fallback and the host's making see one view) and again in `shape_of`.
  Tests `c3views_tests` (every dimension: each unread word zeroed, each read word kept; one
  constant buffer view with any junk is one shape, another size another; 2D shader and
  unordered views likewise).
- **The line** (INFO, every 30 s, every build): "placed views (C3VIEWS), in 30 s": shapes
  looked up, % reused (from the thread's list, the index, under the lock), new, refused (shapes
  full: table entries), the placed views the title made and those with junk in the resource's
  and the view's unused words; kept: shapes and MB, view table entries (free, of placed views)
  and MB; check: new shapes since the start = shapes kept. Thread counts lag by under 256 each.
- Expected in a run (inferred, not yet measured): `shapes` flattens after the first minutes
  instead of growing with play, `new` falls to near 0 a window, `reused_pct` near 100,
  `refused` and `placed_entries_total` stay 0; `junk_view`/`junk_resource` say how many views
  carried junk.
