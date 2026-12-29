//! C3COLD (docs/topics/pipelines.md "The first launch"): all of the title's pipelines, known
//! before it creates them, so that a PC's first launch makes them at the menu in one go.
//!
//! The title creates its pipelines in batches: one on the way to its menu, one on the loading
//! screen, some only in play or once its renderer is reset. A PC that has played knows them from
//! its own lists (`super::created`). These files carry the same knowledge in the program, hashes
//! and D3D12 state only; nothing of the title's programs is in them (docs/topics/asset-policy.md):
//!
//! - `seed/programs.txt`: the programs, the first 12 hex digits of each container's hash
//!   ([`prefix`]), a line each under its stage's name;
//! - `seed/pipelines.txt`: the pipelines of them ([`parse`]);
//! - `seed/drawn.txt`: the pipelines draws asked for, the first 16 hex digits of each key
//!   (`super::make::Pending::key_anywhere`), a line each. They are kept once made, as the ones the
//!   PC's own list names are.
//!
//! The programs themselves come from the player's own copy of the game: its shader archive, and
//! the executable for a few ([`read_game`]). What it does not have (another version of the title)
//! is passed over, and the title's own creations bring what the files lack, as without them.
//!
//! All three are written by the ignored test `write_the_seeds` from a cache's lists and the files
//! as they were: many of their pipelines come from the game's files and stand in no cache's list
//! (docs/topics/pipeline-count.md).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use super::Shader;
use super::host::GraphicsState;

const DRAWN: &str = include_str!("seed/drawn.txt");
const PROGRAMS: &str = include_str!("seed/programs.txt");
const PIPELINES: &str = include_str!("seed/pipelines.txt");

/// The title's shader archive, beside its executable.
const ARCHIVE: &str = "shaders.rpf";

static GAME: OnceLock<PathBuf> = OnceLock::new();

/// The title's executable, whose folder has its programs.
pub(super) fn use_game(exe: PathBuf) {
    let _ = GAME.set(exe);
}

/// The first 16 hex digits of a key, as a number.
pub(super) fn short(key: &str) -> Option<u64> {
    u64::from_str_radix(key.get(..16)?, 16).ok()
}

/// The first 12 hex digits of a container's hash, as a number: they tell the title's 26,000 apart.
fn prefix(hash: &str) -> Option<u64> {
    u64::from_str_radix(hash.get(..12)?, 16).ok()
}

/// The pipelines draws asked for, by [`short`].
pub(super) fn drawn() -> HashSet<u64> {
    DRAWN.lines().filter_map(short).collect()
}

type State = Vec<(u32, Vec<u8>)>;

/// The two files read.
#[derive(Default)]
pub(super) struct Seed {
    /// Each program's stage and [`prefix`].
    programs: Vec<(&'static str, u64)>,
    states: Vec<State>,
    /// Each pipeline's state, none for a compute pipeline, and its programs, by their places.
    pub(super) pipelines: Vec<(Option<usize>, Arc<[usize]>)>,
}

/// The seed. `LARP_PIPELINES_SEED=0`: an empty one, as on a PC before it.
pub(super) fn seed() -> Seed {
    if std::env::var("LARP_PIPELINES_SEED").is_ok_and(|v| v == "0") {
        tracing::info!("pipelines: only those of earlier runs are known ahead (LARP_PIPELINES_SEED=0)");
        return Seed::default();
    }
    parse(PROGRAMS, PIPELINES)
}

/// The pipelines' file, a line each, places counted from 0:
///
/// - `v <kind> <bytes>`: a state subobject's type and data, hex in groups of four bytes;
/// - `s <v> ..`: a whole state of such;
/// - `l <s> ..`: states that go together, `a-b` for all from `a` to `b`;
/// - `p <l> <program> ..`: a pipeline of these programs for each state of `l`;
/// - `c <program>`: a compute pipeline.
fn parse(programs: &str, pipelines: &str) -> Seed {
    let mut seed = Seed::default();
    let mut stage = None;
    for line in programs.lines() {
        match super::created::STAGES.iter().find(|s| **s == line) {
            Some(s) => stage = Some(*s),
            None => seed.programs.extend(stage.zip(prefix(line))),
        }
    }
    let mut values: State = Vec::new();
    let mut lists: Vec<Vec<usize>> = Vec::new();
    for line in pipelines.lines() {
        // (A line that does not read is passed over; a test reads them all.)
        let _ = parse_line(line, &mut seed, &mut values, &mut lists);
    }
    seed
}

fn parse_line(line: &str, seed: &mut Seed, values: &mut State, lists: &mut Vec<Vec<usize>>) -> Option<()> {
    let mut words = line.split(' ');
    let kind = words.next()?;
    let place = |w: &str, of: usize| w.parse::<usize>().ok().filter(|&i| i < of);
    match kind {
        "v" => {
            let kind = words.next()?.parse().ok()?;
            let hex: String = words.collect();
            let byte = |i: usize| u8::from_str_radix(hex.get(2 * i..2 * i + 2)?, 16).ok();
            values.push((kind, (0..hex.len() / 2).map(byte).collect::<Option<_>>()?));
        }
        "s" => seed.states.push(words.map(|w| values.get(w.parse::<usize>().ok()?).cloned()).collect::<Option<_>>()?),
        "l" => {
            let mut list = Vec::new();
            for w in words {
                let (from, to) = w.split_once('-').unwrap_or((w, w));
                list.extend(place(from, seed.states.len())?..=place(to, seed.states.len())?);
            }
            lists.push(list);
        }
        "p" => {
            let list = lists.get(words.next()?.parse::<usize>().ok()?)?;
            let programs: Arc<[usize]> = words.map(|w| place(w, seed.programs.len())).collect::<Option<_>>()?;
            seed.pipelines.extend(list.iter().map(|&s| (Some(s), programs.clone())));
        }
        "c" => {
            let programs = words.map(|w| place(w, seed.programs.len())).collect::<Option<_>>()?;
            seed.pipelines.push((None, programs));
        }
        _ => {}
    }
    Some(())
}

impl Seed {
    /// The state at `place` as the title's call would have made it.
    pub(super) fn state(&self, place: usize) -> Box<GraphicsState> {
        super::created::graphics_of(&self.states[place])
    }

    /// Each program's shader: of the containers earlier runs kept (`kept`, by their hash as
    /// logged), the others from the game's own files; `None` where neither has it.
    pub(super) fn shaders(&self, kept: &HashMap<String, Vec<u8>>) -> Vec<Option<Arc<Shader>>> {
        let began = Instant::now();
        let kept: HashMap<u64, &Vec<u8>> = kept.iter().filter_map(|(hash, c)| Some((prefix(hash)?, c))).collect();
        let wanted: HashSet<u64> = self.programs.iter().map(|&(_, p)| p).filter(|p| !kept.contains_key(p)).collect();
        let read = match GAME.get() {
            Some(exe) if !wanted.is_empty() => read_game(exe, &wanted),
            _ => HashMap::new(),
        };
        let shaders: Vec<_> = self
            .programs
            .iter()
            .map(|(stage, p)| Some(super::shader(stage, kept.get(p).copied().or_else(|| read.get(p))?)))
            .collect();
        tracing::info!(
            programs = shaders.len(),
            kept_by_earlier_runs = shaders.len() - wanted.len(),
            read_from_the_game = read.len(),
            not_there = wanted.len() - read.len(),
            ms = began.elapsed().as_millis() as u64,
            "pipelines: the programs of all the title's pipelines are read ahead"
        );
        shaders
    }
}

/// The containers of the game's files whose [`prefix`] is in `wanted`: of its shader archive, and
/// of its executable (`exe`) if some are still missing.
fn read_game(exe: &Path, wanted: &HashSet<u64>) -> HashMap<u64, Vec<u8>> {
    let mut found = HashMap::new();
    for path in [exe.with_file_name(ARCHIVE), exe.to_path_buf()] {
        if found.len() == wanted.len() {
            break;
        }
        match std::fs::read(&path) {
            Ok(file) => found.extend(read_file(&file, wanted)),
            Err(e) => tracing::warn!(
                file = %path.display(),
                error = %e,
                "pipelines: the game's programs are not read ahead, its later pipelines are made on the loading screen"
            ),
        }
    }
    found
}

/// The wanted containers of one file: packed records, and those stored as they are.
fn read_file(file: &[u8], wanted: &HashSet<u64>) -> HashMap<u64, Vec<u8>> {
    let keep = |container: &[u8]| {
        let hash = blake3::hash(container);
        let [a, b, c, d, e, f, ..] = *hash.as_bytes();
        Some(u64::from_be_bytes([0, 0, a, b, c, d, e, f])).filter(|p| wanted.contains(p))
    };
    let mut found: HashMap<u64, Vec<u8>> = larp_game::sgd5::stored(file)
        .filter_map(|container| Some((keep(container)?, container.to_vec())))
        .collect();
    let records: Vec<_> = larp_game::sgd5::records(file).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let all = Mutex::new(&mut found);
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 16) {
            s.spawn(|| {
                let mut mine = Vec::new();
                while let Some(part) = {
                    let at = next.fetch_add(64, std::sync::atomic::Ordering::Relaxed);
                    records.get(at..).filter(|rest| !rest.is_empty()).map(|rest| &rest[..rest.len().min(64)])
                } {
                    mine.extend(part.iter().filter_map(|r| {
                        let container = r.unpack()?;
                        Some((keep(&container)?, container))
                    }));
                }
                all.lock().unwrap_or_else(|e| e.into_inner()).extend(mine);
            });
        }
    });
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::make::{key_of, key_text, quad_key};

    #[test]
    fn the_seeds_read_whole() {
        let drawn = drawn();
        assert_eq!(drawn.len(), DRAWN.lines().count(), "every line a key of its own");
        let seed = parse(PROGRAMS, PIPELINES);
        let stages = PROGRAMS.lines().filter(|l| super::super::created::STAGES.contains(l)).count();
        assert_eq!(seed.programs.len(), PROGRAMS.lines().count() - stages);
        let distinct: HashSet<u64> = seed.programs.iter().map(|&(_, p)| p).collect();
        assert_eq!(distinct.len(), seed.programs.len(), "each a program of its own");
        let all: HashSet<_> = seed.pipelines.iter().collect();
        assert_eq!(all.len(), seed.pipelines.len(), "each a pipeline of its own");
        // The file says how many, so a line that does not read shows.
        let said = PIPELINES.lines().find_map(|l| l.strip_prefix("# pipelines ")).unwrap();
        assert_eq!(said, seed.pipelines.len().to_string());
        assert!(drawn.len() > 5000 && all.len() > 80_000, "{} drawn, {} in all", drawn.len(), all.len());
    }

    /// A key must stay what it is: the seeds and every PC's lists are made of them.
    #[test]
    fn a_pipelines_key_is_pinned() {
        assert_eq!(
            key_of([("compute", "0123456789abcdef")].into_iter(), None),
            blake3::hash(b"compute0123456789abcdef").to_hex()[..32]
        );
        let seed = parse(PROGRAMS, PIPELINES);
        let said = PIPELINES.lines().find(|l| l.starts_with("# states ")).expect("the states' hash");
        assert_eq!(said, described(&seed), "GraphicsState::describe changed: write the seeds anew");
    }

    fn described(seed: &Seed) -> String {
        let mut all = blake3::Hasher::new();
        (0..seed.states.len()).for_each(|s| {
            all.update(seed.state(s).describe().as_bytes());
        });
        format!("# states {}", &all.finalize().to_hex()[..32])
    }

    #[test]
    fn programs_are_found_packed_and_as_they_are() {
        let container = |fill: u8| {
            let mut c = b"DXBC".to_vec();
            c.extend([fill; 16]);
            c.extend(1u32.to_le_bytes());
            c.extend(40u32.to_le_bytes());
            c.extend([fill; 12]);
            c
        };
        let [stored, packed, other] = [1, 2, 3].map(container);
        // A deflate stream of one stored block.
        let deflated = [&[1u8, 40, 0, !40, 0xff][..], &packed].concat();
        let n = (deflated.len() as u32 + 12).to_le_bytes();
        let record = [&b"\x02X\0\x32"[..], &n, &0x000D_DCE7u32.to_le_bytes(), &n, &40u32.to_le_bytes(), &deflated].concat();
        let file = [&b"some bytes"[..], &stored, b"between", &record, &other].concat();
        let p = |c: &[u8]| prefix(&blake3::hash(c).to_hex()).unwrap();
        let wanted = HashSet::from([p(&stored), p(&packed), 5]);
        assert_eq!(
            read_file(&file, &wanted),
            HashMap::from([(p(&stored), stored.clone()), (p(&packed), packed.clone())])
        );
    }

    /// The title's executable is found by `larp-testkit`.
    #[test]
    #[ignore = "reads the user's copy of the game"]
    fn the_game_has_every_program() {
        let Some(exe) = larp_testkit::title() else { return };
        let seed = parse(PROGRAMS, PIPELINES);
        let wanted: HashSet<u64> = seed.programs.iter().map(|&(_, p)| p).collect();
        let began = Instant::now();
        let found = read_game(Path::new(&exe), &wanted);
        println!("game: {} of {} programs in {} ms", found.len(), wanted.len(), began.elapsed().as_millis());
        assert_eq!(found.len(), wanted.len());
    }

    /// C3LIGHT: the title's programs with far jumps, and that none of them counts as one that may write anywhere for it.
    #[test]
    #[ignore = "reads the user's copy of the game"]
    fn a_far_jump_is_no_unknown_code() {
        use larp_shader::gfx10::{decode, jumps_away};
        use larp_shader::{Container, FourCC};
        let exe = larp_testkit::title().expect("the title's executable: LARP_GAME_DIR names its folder");
        let wanted: HashSet<u64> = parse(PROGRAMS, PIPELINES).programs.iter().map(|&(_, p)| p).collect();
        let (mut far, mut away) = (Vec::new(), Vec::new());
        for (p, container) in read_game(&exe, &wanted) {
            let c = Container::parse(&container).expect("a container");
            for program in c.part(FourCC::DXIL).map_or_else(Vec::new, |d| larp_shader::native_programs(d.data).expect("programs")) {
                let Ok(code) = decode(&program.code) else { continue };
                if !code.iter().any(|i| i.name() == Some("s_setpc_b64")) {
                    continue;
                }
                if jumps_away(&code, program.code.len()) {
                    away.push(format!("{p:012x} {:?}", program.stage));
                } else {
                    let ways = (super::super::stores(&program), super::super::stores_by_address(&program));
                    far.push((p, format!("{p:012x} {:?} stores {} by address {}", program.stage, ways.0, ways.1)));
                }
            }
        }
        far.sort();
        away.sort();
        println!("{} with far jumps:", far.len());
        far.iter().for_each(|f| println!("  {}", f.1));
        println!("{} that jump away, {:?}", away.len(), away.iter().take(20).collect::<Vec<_>>());
        // The sun's traced shadows, near and by tiles: they store to textures alone.
        for tiled in [0xffd9788ba9fe_u64, 0x693d1d787d4a, 0x7ec122fc9eed] {
            let own = far.iter().find(|f| f.0 == tiled).expect("one of the title's");
            assert!(own.1.ends_with("stores false by address false"), "{}", own.1);
        }
    }

    /// C4MESH: the title's mesh programs that stay mesh programs, with the depth tests of their pipelines. A surface that is
    /// drawn at the very depth another program wrote wants both of one kind (docs/topics/core3-card.md "Mesh programs as vertex
    /// programs"). `LARP_MESH_OUT`: a folder that gets all mesh programs'
    /// containers as a cache has them, for the translator's own tests (`LARP_CENSUS_DIR`); of the game, to be deleted.
    #[test]
    #[ignore = "reads the user's copy of the game; a minute of the whole processor"]
    fn c4mesh_which_programs_stay() {
        use std::collections::BTreeMap;
        use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
        let exe = larp_testkit::title().expect("the title's executable: LARP_GAME_DIR names its folder");
        let seed = parse(PROGRAMS, PIPELINES);
        let meshes: HashSet<u64> = seed.programs.iter().filter(|p| p.0 == "mesh").map(|p| p.1).collect();
        let found: Vec<(u64, Vec<u8>)> = read_game(&exe, &meshes).into_iter().collect();
        if let Some(to) = std::env::var_os("LARP_MESH_OUT").map(PathBuf::from) {
            let mut all = vec![0; 8];
            for (_, c) in &found {
                all.extend((c.len() as u32).to_le_bytes());
                all.extend(c);
            }
            std::fs::write(to.join("created-shaders.bin"), all).expect("written");
        }
        let host = crate::host::host().expect("a card");
        assert!(host.mesh_shaders() && larp_shader::emit::host_uses_wave32(), "the forms are the card's");
        let (next, stay, none) = (AtomicUsize::new(0), Mutex::new(HashSet::new()), AtomicUsize::new(0));
        std::thread::scope(|s| {
            for _ in 0..12 {
                std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(s, || {
                    while let Some((p, c)) = found.get(next.fetch_add(1, Relaxed)) {
                        match larp_shader::emit::translate(c) {
                            Ok(t) if larp_shader::emit::is_vertex(&t.dxil) => {}
                            Ok(_) => _ = stay.lock().unwrap().insert(*p),
                            Err(_) => _ = none.fetch_add(1, Relaxed),
                        }
                    }
                }).unwrap();
            }
        });
        let stay = stay.into_inner().unwrap();
        println!("{} mesh programs of the seed, {} in the game, {} do not translate, {} stay", meshes.len(), found.len(), none.into_inner(), stay.len());
        // By the comparison (3: equal) and whether depth is written: pipelines of programs that stay, of the others.
        let mut tests = BTreeMap::<(Option<i32>, bool, bool), [(usize, HashSet<u64>); 2]>::new();
        for (state, of) in &seed.pipelines {
            let Some(p) = of.iter().map(|&i| seed.programs[i]).find(|p| p.0 == "mesh").map(|p| p.1) else { continue };
            let (test, writes) = state.map_or((None, false), |s| seed.state(s).depth_test());
            let pixel = of.iter().any(|&i| seed.programs[i].0 == "pixel");
            let one = &mut tests.entry((test, writes, pixel)).or_default()[usize::from(!stay.contains(&p))];
            one.0 += 1;
            one.1.insert(p);
        }
        for ((test, writes, pixel), [a, b]) in &tests {
            println!("programs by depth: test {test:?}, writes {writes}, pixel stage {pixel}: stay {} pipelines of {}, others {} of {}", a.0, a.1.len(), b.0, b.1.len());
            let mut names: Vec<String> = a.1.iter().map(|p| format!("{p:012x}")).collect();
            names.sort_unstable();
            names.chunks(12).for_each(|n| println!("  programs {}", n.join(" ")));
        }
        assert_eq!(found.len(), meshes.len());
    }

    /// Writes the three files from `LARP_CENSUS_DIR` (a cache's `pipelines` folder, only read; a relative one is the main checkout's) and
    /// from what they have beyond it, whose programs' whole hashes the game says (`LARP_TEST_GAME`,
    /// its executable). A program neither has goes, with its pipelines.
    #[test]
    #[ignore = "reads the user's pipeline lists and writes the seeds"]
    fn write_the_seeds() {
        let Some(dir) = std::env::var_os("LARP_CENSUS_DIR").map(|d| larp_testkit::root().join(d)) else { return };
        let mut list = super::super::created::list_of(&dir);
        use_game(larp_testkit::title().expect("the title's executable: LARP_GAME_DIR names its folder"));
        let own: HashSet<String> = list.iter().map(|l| l.key()).collect();
        let before = parse(PROGRAMS, PIPELINES);
        let shaders = before.shaders(&super::super::created::containers_of(&dir));
        let (listed, mut gone) = (list.len(), 0);
        for (state, of) in &before.pipelines {
            let Some(of) = of.iter().map(|&i| shaders[i].as_ref().map(|s| (before.programs[i].0, s.hash.clone()))).collect() else {
                gone += 1;
                continue;
            };
            let one = super::super::created::Listed::of(of, state.map(|s| before.states[s].clone()));
            if !own.contains(&one.key()) {
                list.push(one);
            }
        }
        println!(
            "seed: {} pipelines before, {} of them not in the list of {listed}, {gone} without a program",
            before.pipelines.len(),
            list.len() - listed
        );
        let at = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/pipeline/seed");

        // Each key of this PC with the one of every PC, variants and shadow twins included.
        let mut anywhere: HashMap<String, String> = HashMap::new();
        let mut twins: HashSet<String> = HashSet::new();
        for l in &list {
            let Some(g) = l.graphics() else { continue };
            let shaders = || l.shaders.iter().map(|(s, h)| (*s, h.as_str()));
            for (g, twin) in [(g.shadow_after_reset(), true), (Some(*g), false)] {
                let Some(g) = g else { continue };
                let key = key_of(shaders(), Some(&g));
                let other = g.describe_anywhere().map_or_else(|| key.clone(), |t| key_text(shaders(), &t));
                if twin {
                    twins.insert(key.clone());
                }
                anywhere.insert(quad_key(&key), quad_key(&other));
                anywhere.insert(key, other);
            }
        }
        let keys = std::fs::read_to_string(dir.join("drawn-pipelines.txt")).unwrap();
        let mut drawn: Vec<&str> = keys.lines().filter_map(|k| Some(&anywhere.get(k)?[..16])).collect();
        drawn.sort_unstable();
        drawn.dedup();
        println!("drawn: {} keys, {} of them pipelines of the list, {} before", keys.lines().count(), drawn.len(), DRAWN.lines().count());
        drawn.extend(DRAWN.lines());
        drawn.sort_unstable();
        drawn.dedup();

        // What `queue_others` (`super::make`) makes of another one is left out.
        let kept: Vec<_> = list.iter().filter(|l| !twins.contains(&l.key())).collect();

        // The programs by stage, then hash.
        let mut programs: Vec<(&str, &str)> =
            kept.iter().flat_map(|l| l.shaders.iter().map(|(s, h)| (*s, h.as_str()))).collect();
        programs.sort_unstable();
        programs.dedup();
        let place_of: HashMap<(&str, &str), usize> = programs.iter().enumerate().map(|(i, p)| (*p, i)).collect();
        let mut lines: Vec<&str> = Vec::new();
        let mut stage = "";
        for (s, h) in &programs {
            if *s != stage {
                stage = s;
                lines.push(s);
            }
            lines.push(&h[..12]);
        }
        let programs_text = lines.join("\n") + "\n";

        /// The lines of one kind, each once, in the order they came.
        #[derive(Default)]
        struct Lines(Vec<String>, HashMap<String, usize>);
        impl Lines {
            fn place(&mut self, line: String) -> usize {
                *self.1.entry(line).or_insert_with_key(|line| {
                    self.0.push(line.clone());
                    self.0.len() - 1
                })
            }
        }
        let [mut values, mut states, mut lists] = [(); 3].map(|()| Lines::default());
        let (mut compute, mut order): (Vec<String>, Vec<Vec<usize>>) = Default::default();
        let mut sets: HashMap<Vec<usize>, Vec<usize>> = HashMap::new();
        for l in &kept {
            let of: Vec<usize> = l.shaders.iter().map(|(s, h)| place_of[&(*s, h.as_str())]).collect();
            let Some(state) = l.state() else {
                let of: Vec<String> = of.iter().map(usize::to_string).collect();
                compute.push(format!("c {}", of.join(" ")));
                continue;
            };
            let ids: Vec<String> = state
                .iter()
                .map(|(kind, data)| {
                    let mut data = data.clone();
                    // The bytes between fields, which the title leaves as they are.
                    match kind {
                        8 => (11..83).step_by(10).for_each(|i| data[4 * i + 1..4 * i + 4].fill(0)),
                        11 | 21 => data[18..20].fill(0),
                        _ => {}
                    }
                    let hex: Vec<String> =
                        data.chunks(4).map(|c| c.iter().map(|b| format!("{b:02x}")).collect::<String>()).collect();
                    values.place(format!("v {kind} {}", hex.join(" "))).to_string()
                })
                .collect();
            let state = states.place(format!("s {}", ids.join(" ")));
            sets.entry(of.clone())
                .or_insert_with(|| {
                    order.push(of);
                    Vec::new()
                })
                .push(state);
        }
        let mut pipelines = Vec::new();
        for of in &order {
            let mut ids = sets[of].clone();
            ids.sort_unstable();
            ids.dedup();
            let mut line = "l".to_owned();
            for run in ids.chunk_by(|a, b| a + 1 == *b) {
                match run {
                    [one] => line += &format!(" {one}"),
                    [from, .., to] => line += &format!(" {from}-{to}"),
                    [] => {}
                }
            }
            let of: Vec<String> = of.iter().map(usize::to_string).collect();
            pipelines.push(format!("p {} {}", lists.place(line), of.join(" ")));
        }
        let sizes = [values.0.len(), states.0.len(), lists.0.len(), pipelines.len(), compute.len()];
        let body = [values.0, states.0, lists.0, compute, pipelines].concat().join("\n") + "\n";
        let seed = parse(&programs_text, &body);
        let head = format!("# pipelines {}\n{}\n", seed.pipelines.len(), described(&seed));
        println!(
            "pipelines: {} of {} listed, {} left out as shadow twins; programs {}; values, states, lists, sets, compute {sizes:?}; \
             bytes {} and {}",
            seed.pipelines.len(),
            list.len(),
            list.len() - kept.len(),
            programs.len(),
            programs_text.len(),
            head.len() + body.len(),
        );

        // Read back, they are the pipelines of the list, each with its key.
        let again: HashSet<String> = seed
            .pipelines
            .iter()
            .map(|(state, of)| key_of(of.iter().map(|&i| programs[i]), state.map(|s| seed.state(s)).as_deref()))
            .collect();
        let before: HashSet<String> = kept.iter().map(|l| l.key()).collect();
        assert_eq!(again.len(), before.len());
        assert!(again == before, "the keys read back are the list's");

        std::fs::create_dir_all(&at).unwrap();
        std::fs::write(at.join("drawn.txt"), drawn.iter().map(|k| format!("{k}\n")).collect::<String>()).unwrap();
        std::fs::write(at.join("programs.txt"), programs_text).unwrap();
        std::fs::write(at.join("pipelines.txt"), head + &body).unwrap();
    }
}
