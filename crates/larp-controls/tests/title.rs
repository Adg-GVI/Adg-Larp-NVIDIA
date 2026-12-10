//! Every hook against the title itself, when the game is here: its file laid out as an image at its
//! own address (nothing of it runs), and the controls put in it as larp does.

use std::ffi::c_void;
use std::path::{Path, PathBuf};

use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc};

fn map(file: &Path) -> Option<usize> {
    let exe = std::fs::read(file).ok()?;
    let u32_at = |o: usize| u32::from_le_bytes(exe[o..o + 4].try_into().unwrap()) as usize;
    let u16_at = |o: usize| usize::from(u16::from_le_bytes(exe[o..o + 2].try_into().unwrap()));
    let pe = u32_at(0x3c);
    let (image, headers) = (u32_at(pe + 24 + 56), u32_at(pe + 24 + 60));
    // Where the file's own pointers are right.
    let preferred = 0x1_4000_0000usize as *const c_void;
    // SAFETY: new memory, filled below within its size.
    let base = unsafe { VirtualAlloc(preferred, image, MEM_RESERVE | MEM_COMMIT, PAGE_EXECUTE_READWRITE) } as usize;
    if base == 0 {
        return None;
    }
    let put = |at: usize, from: usize, len: usize| {
        let len = len.min(exe.len().saturating_sub(from)).min(image.saturating_sub(at));
        // SAFETY: within the new memory and the file, as just cut.
        unsafe { std::ptr::copy_nonoverlapping(exe[from..].as_ptr(), (base + at) as *mut u8, len) };
    };
    put(0, 0, headers);
    let sections = pe + 24 + u16_at(pe + 20);
    for s in (0..u16_at(pe + 6)).map(|i| sections + 40 * i) {
        put(u32_at(s + 12), u32_at(s + 20), u32_at(s + 16));
    }
    Some(base)
}

#[test]
fn every_hook_finds_its_place_in_the_title() {
    let game = PathBuf::from(std::env::var_os("VICTORY_GAME_DIR").unwrap_or_else(|| "E:\\GTA 6".into()));
    let exe = game.join("game_scarlett_master.exe");
    if !exe.exists() {
        return;
    }
    let base = map(&exe).expect("the title's own address is free in a test");
    let data = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("larp-controls-{}", std::process::id()));
    std::fs::create_dir_all(&data).unwrap();
    // SAFETY: the image is mapped as the title's and never run.
    unsafe { larp_controls::install(base, &data, Some(&game)) };
    assert!(larp_controls::start_engine(), "the engine starts");
    let problems = larp_controls::problems();
    std::fs::remove_dir_all(&data).unwrap();
    assert!(problems.is_empty(), "{problems:#?}");
}
