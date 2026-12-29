//! (ours, C3RELEASE) `larp.exe` started with no arguments, as from the release package
//! (docs/topics/release.md): the game, data and cache folders from `larp-folders.ini` beside
//! the program, asked for at the first start (and again with `larp setup`); the package's
//! runtimes beside the program; the replacement shaders carried inside it; then the game.
//!
//! The environment wins over the file, as everywhere in larp: a variable already set
//! (`LARP_GAME_DIR`, `LARP_DATA_DIR`, `LARP_CACHE_DIR`, `LARP_DLSS_PATH`, ...) is kept.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

/// The title's executable in the game folder.
const GAME_EXE: &str = "game_scarlett_master.exe";
/// The file of the three folders, beside the program.
const FOLDERS_FILE: &str = "larp-folders.ini";

/// The replacement shaders compiled by `build.rs` (`target/shader-replace`), carried inside the
/// program: (file name, bytes).
static REPLACEMENTS: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/replacements.rs"));
/// C3NORT: the set without ray tracing (`target/shader-replace-nort`), carried the same way.
static REPLACEMENTS_NORT: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/replacements_nort.rs"));

/// The three folders a play needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Folders {
    pub game: PathBuf,
    pub data: PathBuf,
    pub cache: PathBuf,
}

impl Folders {
    /// `larp-folders.ini`'s text: `key = path` lines under `[folders]`.
    fn parse(text: &str) -> Option<Folders> {
        let (mut game, mut data, mut cache) = (None, None, None);
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            let value = value.trim().trim_matches('"');
            if value.is_empty() {
                continue;
            }
            match key.trim() {
                "game" => game = Some(PathBuf::from(value)),
                "data" => data = Some(PathBuf::from(value)),
                "cache" => cache = Some(PathBuf::from(value)),
                _ => {}
            }
        }
        Some(Folders { game: game?, data: data?, cache: cache? })
    }

    fn text(&self) -> String {
        format!(
            "; Adg-Larp-NVIDIA's folders, written at the first start; `larp.exe setup` asks again.\n\
             ; The environment wins: LARP_GAME_DIR, LARP_DATA_DIR, LARP_CACHE_DIR.\n\
             [folders]\n\
             ; your copy of the game (holds {GAME_EXE})\n\
             game = {}\n\
             ; saves and settings: keep it, back it up\n\
             data = {}\n\
             ; compiled pipelines and other derived data: large; deleting it costs a long next start\n\
             cache = {}\n",
            self.game.display(),
            self.data.display(),
            self.cache.display()
        )
    }

    /// What is wrong with these folders, if anything.
    fn problem(&self) -> Option<String> {
        if !self.game.join(GAME_EXE).is_file() {
            return Some(format!("the game folder {} has no {GAME_EXE}", self.game.display()));
        }
        let (data, cache) = (normal(&self.data), normal(&self.cache));
        if data == cache || data.starts_with(&cache) || cache.starts_with(&data) {
            return Some("the data and cache folders must be apart (neither inside the other): the cache may be deleted".into());
        }
        let game = normal(&self.game);
        if data.starts_with(&game) || cache.starts_with(&game) {
            return Some("the data and cache folders must be outside the game folder".into());
        }
        None
    }
}

/// A path for comparing: absolute where it can be, lower case, without a trailing separator.
fn normal(p: &Path) -> String {
    let p = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    p.to_string_lossy().trim_end_matches(['\\', '/']).to_lowercase() + "\\"
}

fn exe_dir() -> Result<PathBuf> {
    let exe = std::env::current_exe().context("the program's own path is not known")?;
    Ok(exe.parent().context("the program has no folder")?.to_path_buf())
}

/// larp's own defaults (`larp-core` `config.rs`): `%LOCALAPPDATA%\larp\data` and `...\cache`.
fn default_dir(name: &str) -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map_or_else(|| exe_dir().unwrap_or_default(), PathBuf::from).join("larp").join(name)
}

/// `larp` with no arguments: the folders (asked for at the first start), the runtimes, the game.
pub(crate) fn run() -> Result<()> {
    let at = exe_dir()?;
    let file = at.join(FOLDERS_FILE);
    let folders = match std::fs::read_to_string(&file).ok().as_deref().and_then(Folders::parse) {
        Some(f) if f.problem().is_none() => f,
        Some(f) => {
            println!("{}: {}; choose again.", file.display(), f.problem().unwrap_or_default());
            setup()?
        }
        None => setup()?,
    };
    prepare(&at, &folders)?;
    let game = PathBuf::from(std::env::var_os("LARP_GAME_DIR").unwrap_or(folders.game.into_os_string())).join(GAME_EXE);
    crate::run::run(&game, crate::Unimplemented::Trap, false, true, None, None, None, &[])
}

/// The environment for a play: the folders and the package's runtimes, each unless already set;
/// the replacement shaders unpacked into the cache.
fn prepare(at: &Path, folders: &Folders) -> Result<()> {
    let set = |key: &str, value: &Path| {
        if std::env::var_os(key).is_none_or(|v| v.is_empty()) {
            // SAFETY: before any other thread of ours runs (the title starts after this).
            unsafe { std::env::set_var(key, value) };
        }
    };
    set("LARP_GAME_DIR", &folders.game);
    set("LARP_DATA_DIR", &folders.data);
    set("LARP_CACHE_DIR", &folders.cache);
    // The package's folders beside the program (docs/topics/release.md "The package").
    if !at.join("D3D12").join("D3D12Core.dll").is_file() {
        bail!(
            "{} is missing: the package's D3D12 folder (Microsoft's Agility SDK runtime) must stay beside larp.exe",
            at.join("D3D12").join("D3D12Core.dll").display()
        );
    }
    let streamline = at.join("streamline");
    if streamline.is_dir() {
        set("LARP_STREAMLINE_DIR", &streamline);
        set("LARP_DLSS_PATH", &streamline);
    } else {
        println!("No streamline folder beside larp.exe: no DLSS and no frame generation.");
    }
    for (key, name) in [("LARP_DLSS5_PATH", "dlss5"), ("LARP_FSR_PATH", "fsr"), ("LARP_XESS_PATH", "xess")] {
        if at.join(name).is_dir() {
            set(key, &at.join(name));
        }
    }
    let cache = std::env::var_os("LARP_CACHE_DIR").map_or_else(|| folders.cache.clone(), PathBuf::from);
    let replace = unpack_replacements(&cache, "shader-replace", REPLACEMENTS)?;
    set("LARP_SHADER_REPLACE", &replace);
    // C3NORT.
    let replace_nort = unpack_replacements(&cache, "shader-replace-nort", REPLACEMENTS_NORT)?;
    set("LARP_SHADER_REPLACE_NORT", &replace_nort);
    // NVIDIA's driver profile setting (`larp nvprofile`): written once, with administrator rights.
    if larp_hle::nvprofile::command() == 2 {
        elevate_nvprofile();
    }
    Ok(())
}

/// The carried replacement shaders in `<cache>\<folder>\<hash>`, written once per set.
fn unpack_replacements(cache: &Path, folder: &str, set: &[(&str, &[u8])]) -> Result<PathBuf> {
    let mut hasher = blake3::Hasher::new();
    for (name, bytes) in set {
        hasher.update(name.as_bytes());
        hasher.update(&(bytes.len() as u64).to_le_bytes());
        hasher.update(bytes);
    }
    let hash = hasher.finalize().to_hex();
    let root = cache.join(folder);
    let dir = root.join(&hash[..16]);
    if dir.is_dir() {
        return Ok(dir);
    }
    larp_core::policy::ensure_outside_repo(&root)?;
    let part = root.join(format!("{}.part", &hash[..16]));
    let _ = std::fs::remove_dir_all(&part);
    std::fs::create_dir_all(&part).with_context(|| format!("creating {}", part.display()))?;
    for (name, bytes) in set {
        std::fs::write(part.join(name), bytes).with_context(|| format!("writing {}", part.join(name).display()))?;
    }
    std::fs::rename(&part, &dir).with_context(|| format!("naming {}", dir.display()))?;
    Ok(dir)
}

/// Asks Windows to run `larp nvprofile` as administrator (one prompt), and waits for it.
fn elevate_nvprofile() {
    println!(
        "\nNVIDIA's driver profile needs one setting for larp.exe (its shader heap); writing it needs administrator \
         rights once.\nPress Enter to let Windows ask now, or type N and Enter to skip (larp may lose the card \
         without it)."
    );
    if read_line().trim().eq_ignore_ascii_case("n") {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let command = format!(
        "Start-Process -FilePath '{}' -ArgumentList 'nvprofile' -Verb RunAs -Wait",
        exe.display().to_string().replace('\'', "''")
    );
    match std::process::Command::new("powershell").args(["-NoProfile", "-Command", &command]).status() {
        Ok(_) if larp_hle::nvprofile::command() == 0 => {}
        _ => println!("The setting is not written; `larp.exe nvprofile` as administrator writes it later."),
    }
}

fn read_line() -> String {
    let mut line = String::new();
    let _ = std::io::stdin().read_line(&mut line);
    line
}

/// The first start's questions (and `larp setup`'s): the three folders, by Windows' folder
/// picker, checked, confirmed, written to `larp-folders.ini`.
pub(crate) fn setup() -> Result<Folders> {
    let at = exe_dir()?;
    let file = at.join(FOLDERS_FILE);
    let old = std::fs::read_to_string(&file).ok().as_deref().and_then(Folders::parse);
    println!(
        "\nAdg-Larp-NVIDIA: where things are.\n\
         \x20 1. the game: your own copy, the folder that holds {GAME_EXE};\n\
         \x20 2. data: your saves and settings (keep it, back it up);\n\
         \x20 3. cache: compiled pipelines and other derived data (tens of GB; the first start fills it,\n\
         \x20    which takes a long while; deleting it means another long start).\n\
         A folder picker opens for each; Cancel keeps the folder shown.\n"
    );
    loop {
        let game_was = old.as_ref().map(|f| f.game.clone()).or_else(|| std::env::var_os("LARP_GAME_DIR").map(PathBuf::from));
        let game = loop {
            println!("The game folder (with {GAME_EXE})...");
            let picked = pick_folder("Adg-Larp-NVIDIA: the game folder (with game_scarlett_master.exe)", game_was.as_deref())
                .or_else(|| game_was.clone());
            match picked {
                Some(g) if g.join(GAME_EXE).is_file() => break g,
                Some(g) => println!("  {} has no {GAME_EXE}.", g.display()),
                None => {}
            }
            println!("  Type the game folder's path, or Enter to pick again (Q to quit):");
            let typed = read_line();
            let typed = typed.trim().trim_matches('"');
            if typed.eq_ignore_ascii_case("q") {
                bail!("no game folder chosen");
            }
            if !typed.is_empty() && Path::new(typed).join(GAME_EXE).is_file() {
                break PathBuf::from(typed);
            }
        };
        println!("  game:  {}", game.display());
        let data_was = old.as_ref().map_or_else(|| default_dir("data"), |f| f.data.clone());
        println!("The data folder (saves, settings)...");
        let data = pick_folder("Adg-Larp-NVIDIA: the data folder (saves and settings)", Some(&data_was)).unwrap_or(data_was);
        println!("  data:  {}", data.display());
        let cache_was = old.as_ref().map_or_else(|| default_dir("cache"), |f| f.cache.clone());
        println!("The cache folder (compiled pipelines, large)...");
        let cache = pick_folder("Adg-Larp-NVIDIA: the cache folder (compiled pipelines, large)", Some(&cache_was)).unwrap_or(cache_was);
        println!("  cache: {}", cache.display());
        let folders = Folders { game, data, cache };
        if let Some(why) = folders.problem() {
            println!("\n{why}. Choose again.\n");
            continue;
        }
        println!("\nEnter: keep these and start. C and Enter: choose again.");
        if read_line().trim().eq_ignore_ascii_case("c") {
            continue;
        }
        for dir in [&folders.data, &folders.cache] {
            larp_core::policy::ensure_outside_repo(dir)?;
            std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        std::fs::write(&file, folders.text())
            .with_context(|| format!("writing {} (larp.exe needs a folder it may write to)", file.display()))?;
        println!("Written to {}.\n", file.display());
        return Ok(folders);
    }
}

/// Windows' folder picker with `title`, opened at `start` (or the nearest folder of it that
/// exists); `None` when cancelled or when it cannot be shown.
fn pick_folder(title: &str, start: Option<&Path>) -> Option<PathBuf> {
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree};
    use windows::Win32::UI::Shell::{
        FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, IShellItem, SHCreateItemFromParsingName,
        SIGDN_FILESYSPATH,
    };
    use windows::core::HSTRING;
    // SAFETY: COM on this thread, the dialog's own calls with live arguments; the returned
    // path is freed with the COM allocator once copied.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let options = dialog.GetOptions().ok()?;
        dialog.SetOptions(options | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        let _ = dialog.SetTitle(&HSTRING::from(title));
        if let Some(open) = start.and_then(|s| s.ancestors().find(|a| a.is_dir()))
            && let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(open.as_os_str()), None)
        {
            let _ = dialog.SetFolder(&item);
        }
        dialog.Show(None).ok()?;
        let name = dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = name.to_string().ok();
        CoTaskMemFree(Some(name.0 as *const _));
        path.map(PathBuf::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folders_file_reads_back_what_it_wrote() {
        let f = Folders { game: r"D:\Games\GTA VI".into(), data: r"D:\Larp Data".into(), cache: r"D:\Larp Cache".into() };
        assert_eq!(Folders::parse(&f.text()), Some(f));
        assert_eq!(Folders::parse("[folders]\ngame = x\ndata = y\n"), None, "all three or none");
    }

    #[test]
    fn data_and_cache_must_be_apart() {
        let game = std::env::temp_dir().join("larp-play-test-game");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join(GAME_EXE), b"").unwrap();
        let f = |data: &str, cache: &str| Folders { game: game.clone(), data: data.into(), cache: cache.into() }.problem();
        assert!(f(r"D:\a", r"D:\a").is_some());
        assert!(f(r"D:\a", r"D:\a\cache").is_some());
        assert!(f(r"D:\a\data", r"D:\A").is_some(), "case does not part them");
        assert!(f(r"D:\ab", r"D:\a").is_none(), "a shared prefix is not inside");
        assert!(f(&game.join("data").to_string_lossy(), r"D:\c").is_some(), "not in the game folder");
        assert!(f(r"D:\data", r"D:\cache").is_none());
        std::fs::remove_dir_all(&game).unwrap();
        assert!(f(r"D:\data", r"D:\cache").is_some(), "no game, no start");
    }

    #[test]
    fn the_replacements_are_carried() {
        let dxil = REPLACEMENTS.iter().filter(|(n, _)| n.ends_with(".dxil")).count();
        assert!(dxil >= 80, "{dxil} compiled replacements carried");
        assert!(REPLACEMENTS.iter().all(|(_, b)| !b.is_empty()));
    }
}
