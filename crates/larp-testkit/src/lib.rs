//! For tests only: where the folders outside the sources are, so that no file names one in full
//! (docs/topics/workflow.md "Where things live"). The scripts' own: `probes/paths.ps1`, `probes/roots.py`.

use std::path::{Path, PathBuf};
use std::process::Command;

/// The main checkout, also from a worktree: git says where. Without git, the sources' own folder.
pub fn root() -> PathBuf {
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).expect("crates/larp-testkit");
    let git = Command::new("git").arg("-C").arg(here).args(["rev-parse", "--path-format=absolute", "--git-common-dir"]).output();
    let git = git.ok().filter(|o| o.status.success()).and_then(|o| String::from_utf8(o.stdout).ok());
    git.and_then(|g| Path::new(g.trim()).parent().map(Path::to_path_buf)).unwrap_or_else(|| here.to_path_buf())
}

/// The tools' folder beside it: its name with `-deps`.
pub fn deps() -> PathBuf {
    let mut name = root().into_os_string();
    name.push("-deps");
    name.into()
}

/// The title's executable: in the folder `LARP_GAME_DIR` names, else in one beside the main checkout. `None`: not on this PC.
pub fn title() -> Option<PathBuf> {
    const EXE: &str = "game_scarlett_master.exe";
    if let Some(named) = std::env::var_os("LARP_GAME_DIR").filter(|d| !d.is_empty()) {
        return Some(Path::new(&named).join(EXE)).filter(|p| p.exists());
    }
    let beside = std::fs::read_dir(root().parent()?).ok()?;
    beside.flatten().map(|folder| folder.path().join(EXE)).find(|p| p.exists())
}
