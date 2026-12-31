//! The title's `VirtualFree`, passed to the host but for one kind: a whole
//! reservation that takes physical pages, given back. On the console that
//! takes the pages out of it as well. Windows refuses to release a range
//! that views lie in, so until 2026-12-30 every alias pool the title gave
//! back (one at each frame reset) stayed mapped for good
//! (`docs/topics/hle.md` "What a frame reset costs").
#![allow(non_snake_case)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::ffi::c_void;

use windows_sys::Win32::System::Memory::MEM_RELEASE;
use windows_sys::core::BOOL;

use super::xmem;
use crate::{HleModule, hle_export};

pub extern "system" fn VirtualFree(address: *mut c_void, size: usize, kind: u32) -> BOOL {
    if kind == MEM_RELEASE && size == 0 && xmem::give_back(address as usize) {
        return 1;
    }
    // SAFETY: the title's own call, passed on.
    unsafe { windows_sys::Win32::System::Memory::VirtualFree(address, size, kind) }
}

pub(crate) fn module() -> HleModule {
    HleModule {
        name: "memory",
        dlls: &["kernel32.dll", "kernelbase.dll", "api-ms-win-core-memory-*"],
        exports: vec![hle_export!(VirtualFree)],
    }
}
