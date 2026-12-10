//! The button icons the title gets: its own movie and interface font read from the player's
//! `data.rpf`, and the library of them with our keycaps and DualShock icons made from that
//! (`larp_formats::keyglyphs::library`).

use std::fs::File;
use std::os::windows::fs::FileExt;
use std::path::Path;

use larp_formats::keyglyphs::{self as kg, Library, PadInput};

use crate::config::Config;
use crate::{caps, icons};

/// The icon movie's place in `data.rpf` of build 1.0.2.1 (one zlib stream) and its packed length.
const MOVIE_AT: u64 = 0x117D_7000;
const MOVIE_PACKED: usize = 9_648;
/// The font library movie's place there (`gfxfontlib_efigs`, 926,563 bytes inflated, in 64 KiB zlib
/// streams one after another, 16-byte aligned) and the packed bytes to read for it (up to the next
/// file).
const FONTS_AT: u64 = 0x0ADF_3000;
const FONTS_PACKED: usize = 0x9_0000;

/// Inflates zlib streams one after another (each 16-byte aligned, each but the last 64 KiB
/// inflated), as the archive keeps a file.
fn inflate(packed: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos < packed.len() {
        let mut chunk = vec![0; 1 << 16];
        let mut inflate = zlib_rs::Inflate::new(true, 15);
        let status = inflate.decompress(&packed[pos..], &mut chunk, zlib_rs::InflateFlush::Finish);
        if !matches!(status, Ok(zlib_rs::Status::StreamEnd)) {
            break;
        }
        let n = inflate.total_out() as usize;
        out.extend_from_slice(&chunk[..n]);
        pos = (pos + inflate.total_in() as usize).next_multiple_of(16);
        if n < 1 << 16 {
            break;
        }
    }
    out
}

/// The key that stands for `input` of a stick or the cross in the pictures of a whole stick.
fn group_key(cfg: &Config, input: PadInput) -> Option<String> {
    let (state, name) = match input {
        PadInput::Stick(false, 0) => ("foot", "LS_UP"),
        PadInput::Stick(false, 1) => ("foot", "LS_DOWN"),
        PadInput::Stick(false, 2) => ("foot", "LS_LEFT"),
        PadInput::Stick(false, 3) => ("foot", "LS_RIGHT"),
        PadInput::DpadUp => ("menu", "UP"),
        PadInput::DpadDown => ("menu", "DOWN"),
        PadInput::DpadLeft => ("menu", "LEFT"),
        PadInput::DpadRight => ("menu", "RIGHT"),
        // The right stick is the mouse (the picture has it when no key is named).
        _ => return None,
    };
    let &(_, pad, _) = icons::BUTTONS.iter().find(|b| b.2 == name)?;
    caps::text(icons::key_for(cfg, state, pad, name)?)
}

/// The library from the archive in `game`, its keys as `cfg` binds them.
pub fn make(game: &Path, cfg: &Config) -> Result<Library, String> {
    let path = game.join("data.rpf");
    let archive = File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let read = |at: u64, len: usize| {
        let mut b = vec![0; len];
        match archive.seek_read(&mut b, at) {
            Ok(n) if n == len => b,
            _ => Vec::new(),
        }
    };
    let movie = inflate(&read(MOVIE_AT, MOVIE_PACKED));
    let font = kg::Font::from_movie(&inflate(&read(FONTS_AT, FONTS_PACKED)), kg::FONT_NAME).unwrap_or_else(|| {
        tracing::info!("button icons: the interface font is not where build 1.0.2.1 has it; the keys' names in our own");
        kg::Font::builtin()
    });
    let names = caps::all();
    let names: Vec<&str> = names.iter().map(|(_, t)| t.as_str()).collect();
    kg::library(&movie, &font, &names, &|input| group_key(cfg, input)).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sticks_keys_are_the_bindings() {
        let cfg = Config::layered(&[crate::bindings::DEFAULT, "[keys]\nfoot W = I\n"]).0;
        let key = |i| group_key(&cfg, i);
        assert_eq!(key(PadInput::Stick(false, 0)).as_deref(), Some("I"));
        assert_eq!(key(PadInput::Stick(false, 3)).as_deref(), Some("D"));
        assert_eq!(key(PadInput::DpadLeft).as_deref(), Some("LEFT"));
        assert_eq!(key(PadInput::Stick(true, 0)), None);
    }

    /// With the game here: its movie and font are where this looks, and the library reads back.
    #[test]
    fn the_players_archive_gives_the_library() {
        let game = std::env::var_os("VICTORY_GAME_DIR").unwrap_or_else(|| "E:\\GTA 6".into());
        if !Path::new(&game).join("data.rpf").exists() {
            return;
        }
        let lib = make(Path::new(&game), &Config::layered(&[crate::bindings::DEFAULT]).0).expect("made");
        kg::verify(&lib.bytes).expect("reads back");
        for n in [4, 30, 39, 58, 1000, 2000, 2008, 3030, 4017] {
            assert!(lib.numbers.contains(&n), "{n}");
        }
        let space = caps::all().iter().position(|(k, _)| *k == 0x20).unwrap() as u32 + kg::KEYCAPS;
        assert!(lib.widths.iter().any(|&(n, w)| n == space && w > 100.0), "{:?}", lib.widths);
    }
}
