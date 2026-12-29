//! C3TU: changes to the title's mission scripts, made in memory each time a script program is loaded.
//! `docs/topics/title-update.md`.
//!
//! The title's missions, stores and activities are script programs (745 in `script_story000_master.rpf`) run by an
//! interpreter in the executable (`FUN_143de2550`). The updates Rockstar published after the user's files were taken
//! (1.0.2.1) changed those programs; the files themselves stay as they are, so the changes are made here.
//!
//! **Where.** `FUN_143e091c0(program, reader)` is the only constructor of a loaded program. It has one caller
//! ([`MADE`]); when it returns, the program's code is at its final address, the programs it links are found and no
//! script thread has seen it. The hook on that call writes there, once a load.
//!
//! **The code.** An instruction is a 16-bit word and its operand bytes, both scrambled: the word is the opcode times
//! [`WORD`] (mod 65536), an operand byte the plain one times [`BYTE`] (mod 256) under an eight-byte key counted from the
//! instruction. [`Ins`] is the plain form; [`encode`] gives the bytes.
//!
//! **A fix** names its program (hash and length of its code) and its sites: a place, its length, the [`sum`] of the code
//! that must stand there, and what replaces it. Every site is compared before any is written; a program of other code
//! stays as it is and is said so. New code may be shorter than its site ([`fill`]) and may move the title's own
//! instructions ([`Ins::Title`]), so that none of the title's code stands in this source.
//!
//! **Our own functions from a script.** Opcode 139 calls a native at the image plus an unsigned 32-bit offset, so a
//! small jump placed above the image can be called by a script ([`Ins::Ours`]).

use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Acquire, Ordering::Relaxed, Ordering::Release};

/// The one call of the program constructor (in `FUN_142994aa0`), and the constructor.
const MADE: usize = 0x299_4acf;
const MADE_CALL: [u8; 5] = [0xE8, 0xEC, 0x46, 0x47, 0x01];
const MADE_FN: usize = 0x3e0_91c0;

/// In a program: its name's hash, its code and the code's length.
const HASH: usize = 0x10;
const CODE: usize = 0xE8;
const CODE_LEN: usize = 0xF8;

/// An opcode is its word times 0x3315; this is the inverse.
const WORD: u16 = 0x843D;
/// A plain operand byte is `(byte ^ key) * 0x6D`; this is the inverse.
const BYTE: u8 = 0x65;
/// The title's key goes on with other bytes from the ninth operand byte on; no instruction of a fix has that many.
const KEY: [u8; 8] = [0x85, 0x94, 0xA7, 0xB6, 0xC1, 0xD0, 0xE3, 0xF2];

/// The opcodes used in fixes.
pub mod op {
    pub const NOP: u16 = 0;
    /// An argument of the function, by its number (u8), and the first one.
    pub const ARG: u16 = 1;
    pub const ARG0: u16 = 2;
    /// A local: its slot (u8); the first four have opcodes of their own.
    pub const LOC: u16 = 12;
    pub const LOC0: u16 = 13;
    pub const LOC1: u16 = 14;
    pub const LOC2: u16 = 15;
    pub const LOC3: u16 = 16;
    pub const LOC5: u16 = 18;
    pub const LOC6: u16 = 19;
    /// Several slots from one on: the first (u8), how many (u8). And the stores.
    pub const LOCS: u16 = 21;
    pub const SET_LOC: u16 = 23;
    pub const SET_LOC3: u16 = 27;
    pub const SET_LOCS: u16 = 31;
    pub const LOC_DEC: u16 = 267;
    pub const PUSH0: u16 = 33;
    pub const PUSH1: u16 = 34;
    pub const PUSH4: u16 = 37;
    pub const PUSH9: u16 = 42;
    pub const PUSH8: u16 = 45;
    pub const PUSH32: u16 = 46;
    /// A number with one bit set (u8).
    pub const BIT: u16 = 51;
    pub const DUP: u16 = 53;
    /// A field of the object on the stack: its place, the header's 8 bytes not counted (u8; `_W`: u16).
    pub const FIELD_U64: u16 = 62;
    pub const FIELD_U32_W: u16 = 407;
    pub const FIELD_U64_W: u16 = 408;
    pub const SET_FIELD_U32: u16 = 101;
    pub const SET_FIELD_REF: u16 = 103;
    /// An element of the array on the stack.
    pub const ELEMENT_U32: u16 = 386;
    /// A structure on the stack and the address of it: its slots (u8), the addresses (u8).
    pub const NEW_STRUCT: u16 = 368;
    /// A new object: the program's number of its class (u32), its constructor's arguments, itself among them (u8).
    pub const NEW_OBJECT: u16 = 151;
    /// Stores through an address: the place behind it (u8).
    pub const PUT_U32: u16 = 115;
    pub const SUB: u16 = 254;
    pub const AND: u16 = 288;
    /// Calls a method by its slot: the arguments (u8), the program's number of the class (u16), the slot (u8).
    pub const CALL_SLOT: u16 = 136;
    /// Calls a native: its offset in the image (u32), the arguments (u8), the results (u8).
    pub const NATIVE: u16 = 139;
    /// Jumps by a signed number counted from its own first byte: of 32 bits, of 8.
    pub const JMP: u16 = 156;
    pub const JMP8: u16 = 157;
    pub const JZ: u16 = 159;
    pub const JZ8: u16 = 160;
    pub const JZ64: u16 = 161;
    pub const JNZ8: u16 = 163;
    pub const JGT: u16 = 173;
    pub const JGE_I32: u16 = 179;
}

/// What a native is given: its arguments and the place of its results, in slots of 8 bytes.
#[repr(C)]
pub struct Call {
    pub args: *mut u64,
    pub results: *mut u64,
    pub argc: u32,
    pub retc: u32,
}

/// A function of ours that a script calls as a native.
pub type Native = extern "system" fn(*mut Call);

/// One instruction in its plain form.
#[derive(Clone, Copy)]
pub enum Ins {
    /// An opcode and its operand bytes.
    Op(u16, &'static [u8]),
    /// An opcode and its operand of 32 bits.
    Word(u16, u32),
    /// A jump to a place in the program's code.
    To(u16, u32),
    /// The title's own instructions, from their place in the program as it was loaded: how many bytes. Not relative jumps
    /// that lead out of them.
    Title(u32, u32),
    /// A call of ours: the function, how many slots it takes and how many it gives.
    Ours(Native, u8, u8),
}

impl Ins {
    /// Its bytes' count.
    pub const fn len(&self) -> usize {
        match self {
            Ins::Op(_, operands) => 2 + operands.len(),
            Ins::To(op::JMP8 | op::JZ8 | op::JNZ8, _) => 3,
            Ins::Word(..) | Ins::To(..) => 6,
            Ins::Title(_, len) => *len as usize,
            Ins::Ours(..) => 8,
        }
    }

    pub const fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// A place in a program's code: its length, the [`sum`] of the title's bytes there, and ours, no longer than those.
pub struct Site {
    pub at: u32,
    pub len: u32,
    pub sum: u64,
    pub new: &'static [Ins],
}

/// What one line of the update notes needs in one program.
pub struct Fix {
    /// For the log.
    pub what: &'static str,
    /// The environment variable that leaves it out when it is `0`.
    pub switch: &'static str,
    pub program: u32,
    /// The program's name.
    pub name: &'static str,
    pub code_len: u32,
    pub sites: &'static [Site],
}

/// An instruction's bytes, from its opcode and its plain operands.
fn encode(opcode: u16, operands: &[u8]) -> Vec<u8> {
    let mut out = opcode.wrapping_mul(WORD).to_le_bytes().to_vec();
    out.extend(operands.iter().enumerate().map(|(i, &b)| b.wrapping_mul(BYTE) ^ KEY[i % 8]));
    out
}

/// What a site's code is known by: FNV-1a of its bytes.
fn sum(code: &[u8]) -> u64 {
    code.iter().fold(0xCBF2_9CE4_8422_2325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3))
}

/// The jump over what is left of a site behind shorter code, and that rest: `None` for one byte (no instruction is that
/// short) and for more than a jump by a signed byte passes.
fn fill(left: usize) -> Option<Vec<u8>> {
    match left {
        0 => Some(Vec::new()),
        1 => None,
        2 => Some(encode(op::NOP, &[])),
        _ => {
            let mut out = encode(op::JMP8, &[i8::try_from(left - 2).ok()? as u8]);
            out.resize(left, 0);
            Some(out)
        }
    }
}

/// Where a function of ours is called: its image offset.
type Ours<'a> = &'a dyn Fn(Native) -> Option<u32>;

/// The new bytes of `site` in a program whose code is `code`.
fn bytes(site: &Site, code: &[u8], ours: Ours) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    for ins in site.new {
        match *ins {
            Ins::Op(opcode, operands) => out.extend(encode(opcode, operands)),
            Ins::Word(opcode, operand) => out.extend(encode(opcode, &operand.to_le_bytes())),
            Ins::To(opcode, to) => {
                let by = i64::from(to) - (site.at as usize + out.len() + 2) as i64;
                match ins.len() {
                    3 => out.extend(encode(opcode, &i8::try_from(by).ok()?.to_le_bytes())),
                    _ => out.extend(encode(opcode, &i32::try_from(by).ok()?.to_le_bytes())),
                }
            }
            Ins::Title(at, len) => out.extend(code.get(at as usize..(at + len) as usize)?),
            Ins::Ours(function, argc, retc) => {
                let mut operands = ours(function)?.to_le_bytes().to_vec();
                operands.extend([argc, retc]);
                out.extend(encode(op::NATIVE, &operands));
            }
        }
    }
    out.extend(fill((site.len as usize).checked_sub(out.len())?)?);
    Some(out)
}

/// A fix that is wanted.
struct Ready {
    fix: &'static Fix,
    /// Loads it was written in, and loads whose code was another.
    placed: AtomicU32,
    other: AtomicU32,
}

/// Why a program's code was left as it is.
#[derive(Debug, PartialEq, Eq)]
enum Other {
    Length(usize),
    Site(u32),
    /// The new code of a site cannot be made: a jump too far, no memory for our functions' jumps.
    New(u32),
}

/// Writes a fix into its program's `code` if each site finds what it expects; else nothing.
fn write(code: &mut [u8], len: u32, sites: &[Site], ours: Ours) -> Result<(), Other> {
    if code.len() != len as usize {
        return Err(Other::Length(code.len()));
    }
    let place = |s: &Site| s.at as usize..(s.at + s.len) as usize;
    if let Some(s) = sites.iter().find(|s| code.get(place(s)).map(sum) != Some(s.sum)) {
        return Err(Other::Site(s.at));
    }
    let new: Vec<Vec<u8>> =
        sites.iter().map(|s| bytes(s, code, ours).ok_or(Other::New(s.at))).collect::<Result<_, _>>()?;
    for (s, new) in sites.iter().zip(new) {
        code[place(s)].copy_from_slice(&new);
    }
    Ok(())
}

/// A fix written into a copy of its program's code, for tests; `ours` as the script will name our functions.
#[cfg(test)]
pub fn apply(fix: &Fix, code: &mut [u8], ours: Ours) -> Result<(), String> {
    write(code, fix.code_len, fix.sites, ours).map_err(|e| format!("{e:x?}"))
}

static BASE: AtomicUsize = AtomicUsize::new(0);
static READY: OnceLock<Vec<Ready>> = OnceLock::new();
static JUMPS: OnceLock<Option<Jumps>> = OnceLock::new();
/// Programs loaded since the start.
static LOADED: AtomicU32 = AtomicU32::new(0);

/// In place of the constructor's call: the title's, then the fixes of this program.
extern "system" fn made(program: usize, reader: usize) -> usize {
    // SAFETY: the function the call named, with its arguments.
    let original: extern "system" fn(usize, usize) -> usize =
        unsafe { std::mem::transmute(BASE.load(Acquire) + MADE_FN) };
    let answer = original(program, reader);
    LOADED.fetch_add(1, Relaxed);
    // SAFETY: the constructor has just made the program: its hash, its code's address and length are set.
    let (hash, code, len) = unsafe {
        (*((program + HASH) as *const u32), *((program + CODE) as *const usize), *((program + CODE_LEN) as *const u32))
    };
    if code == 0 {
        return answer;
    }
    let base = BASE.load(Acquire);
    let ours = |f: Native| JUMPS.get()?.as_ref()?.offset(base, f);
    for ready in READY.get().into_iter().flatten().filter(|r| r.fix.program == hash) {
        // SAFETY: the program's code, in the memory it was loaded to, which no thread runs or reads yet.
        let code = unsafe { std::slice::from_raw_parts_mut(code as *mut u8, len as usize) };
        let Fix { what, name, switch, code_len, sites, .. } = ready.fix;
        match write(code, *code_len, sites, &ours) {
            // Encounters load their programs again and again: the first load says it.
            Ok(()) => {
                if ready.placed.fetch_add(1, Relaxed) == 0 {
                    tracing::info!("title update: {what}: {name} changed at {} places ({switch}=0: its own)", sites.len());
                }
            }
            Err(e) => {
                if ready.other.fetch_add(1, Relaxed) == 0 {
                    let why = if matches!(e, Other::New(_)) { "cannot be changed" } else { "has other code" };
                    tracing::warn!("title update: {what}: {name} {why} ({e:x?}) and stays as it is");
                }
            }
        }
    }
    answer
}

/// The functions of ours that scripts call: a jump to each, above the image.
struct Jumps {
    page: usize,
    functions: Vec<Native>,
}

impl Jumps {
    /// A jump: `jmp [rip]` and the address.
    const SIZE: usize = 16;

    /// `functions`' jumps in memory a script can name: above `base` + `size` and less than 4 GB from `base`.
    fn place(base: usize, size: usize, functions: Vec<Native>) -> Option<Self> {
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_READWRITE, VirtualAlloc, VirtualProtect,
        };
        const GRANULE: usize = 0x1_0000;
        let len = functions.len() * Self::SIZE;
        if len == 0 || len > 4096 {
            return None;
        }
        let first = (base + size).next_multiple_of(GRANULE);
        // SAFETY: fresh memory of ours at a free address, or null.
        let page = (0..0x8000).map(|k| first + k * GRANULE).take_while(|at| at + len - base <= u32::MAX as usize).find_map(
            |at| unsafe {
                let p = VirtualAlloc(at as *const c_void, len, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
                (!p.is_null()).then_some(p as usize)
            },
        )?;
        for (i, f) in functions.iter().enumerate() {
            let mut jump = [0xCC; Self::SIZE];
            jump[..6].copy_from_slice(&[0xFF, 0x25, 0, 0, 0, 0]);
            jump[6..14].copy_from_slice(&(*f as usize as u64).to_le_bytes());
            // SAFETY: our page, `len` bytes.
            unsafe { std::ptr::copy_nonoverlapping(jump.as_ptr(), (page + i * Self::SIZE) as *mut u8, Self::SIZE) };
        }
        let mut before = 0;
        // SAFETY: our page.
        (unsafe { VirtualProtect(page as *const c_void, len, PAGE_EXECUTE_READ, &mut before) } != 0)
            .then_some(Jumps { page, functions })
    }

    fn offset(&self, base: usize, function: Native) -> Option<u32> {
        let i = self.functions.iter().position(|f| *f as usize == function as usize)?;
        u32::try_from(self.page + i * Self::SIZE - base).ok()
    }
}

/// The functions of ours in `fixes`, each once.
fn functions(fixes: &[&'static Fix]) -> Vec<Native> {
    let mut all: Vec<Native> = Vec::new();
    for ins in fixes.iter().flat_map(|f| f.sites).flat_map(|s| s.new) {
        if let Ins::Ours(f, ..) = *ins
            && !all.iter().any(|g| *g as usize == f as usize)
        {
            all.push(f);
        }
    }
    all
}

fn on(name: &str) -> bool {
    !std::env::var(name).is_ok_and(|v| v.trim() == "0")
}

/// Has `fixes` made whenever their programs load (`LARP_TITLE_UPDATE=0`: none; each has its own switch). Call before the
/// title runs, with the image's address and size, on the build the fixes are for.
///
/// # Safety
/// `base` is the title's mapped image, none of whose code runs yet.
pub unsafe fn install(base: usize, size: usize, fixes: &'static [Fix]) {
    if !on("LARP_TITLE_UPDATE") {
        tracing::info!("title update: the title's scripts stay as they are (LARP_TITLE_UPDATE=0)");
        return;
    }
    let (wanted, left): (Vec<&'static Fix>, Vec<_>) = fixes.iter().partition(|f| on(f.switch));
    for f in left {
        tracing::info!("title update: {} left out ({}=0)", f.what, f.switch);
    }
    let ours = functions(&wanted);
    let jumps = if ours.is_empty() { None } else { Jumps::place(base, size, ours) };
    let ready: Vec<Ready> =
        wanted.into_iter().map(|fix| Ready { fix, placed: AtomicU32::new(0), other: AtomicU32::new(0) }).collect();
    let n = ready.len();
    BASE.store(base, Release);
    if JUMPS.set(jumps).is_err() || READY.set(ready).is_err() {
        return;
    }
    // SAFETY: the call's bytes are compared; the hook has the constructor's signature and lives as long as the process;
    // no title code runs yet.
    match unsafe { larp_loader::call_site(base + MADE, &MADE_CALL, made as *const () as usize) } {
        Ok(()) => tracing::info!("title update: {n} script fixes wait for their programs (LARP_TITLE_UPDATE=0: none)"),
        Err(e) => tracing::warn!("title update: the script loader at title+{MADE:#x} not hooked: {e}; no script is changed"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_call_names_the_constructor() {
        let to = i32::from_le_bytes([MADE_CALL[1], MADE_CALL[2], MADE_CALL[3], MADE_CALL[4]]);
        assert_eq!((MADE + 5).wrapping_add_signed(to as isize), MADE_FN);
    }

    /// The interpreter's own arithmetic undoes [`encode`] for every opcode and operand byte.
    #[test]
    fn instructions_read_back_as_written() {
        for opcode in 0..=u16::MAX {
            let word = encode(opcode, &[]);
            assert_eq!(u16::from_le_bytes([word[0], word[1]]).wrapping_mul(0x3315), opcode);
        }
        let plain: Vec<u8> = (0..=255).collect();
        let raw = encode(op::NATIVE, &plain);
        let back: Vec<u8> = raw[2..].iter().enumerate().map(|(i, &b)| (b ^ KEY[i % 8]).wrapping_mul(0x6D)).collect();
        assert_eq!(back, plain);
        // Words seen in the title's programs.
        assert_eq!([33u16, 160, 131].map(|o| encode(o, &[])), [[0xDD, 0x0B], [0x20, 0xA6], [0x37, 0xAB]].map(|w| w.to_vec()));
        // As `storyhubs` has them at 5EFB5 and 5EFAD.
        assert_eq!([encode(op::JZ8, &[3]), encode(op::JNZ8, &[9])], [[0x20, 0xA6, 0xAA], [0xD7, 0x32, 0x08]].map(|w| w.to_vec()));
    }

    const NONE: Ours = &|_| None;

    #[test]
    fn a_program_of_other_code_is_not_touched() {
        let sites = [
            Site { at: 1, len: 2, sum: sum(&[2, 3]), new: &[Ins::Op(op::PUSH0, &[])] },
            Site { at: 4, len: 2, sum: sum(&[5, 6]), new: &[Ins::Title(1, 2)] },
        ];
        let mut code = [1, 2, 3, 4, 5, 6];
        assert_eq!(write(&mut code, 6, &sites, NONE), Ok(()));
        // The title's own bytes are those from before the change.
        assert_eq!(code, [1, 0xDD, 0x0B, 4, 2, 3]);
        // Written twice, of another length, or one site of two different: nothing changes.
        assert_eq!(write(&mut code, 6, &sites, NONE), Err(Other::Site(1)));
        let mut other = [1, 2, 3, 4, 0, 6];
        assert_eq!(write(&mut other, 6, &sites, NONE), Err(Other::Site(4)));
        assert_eq!(write(&mut other, 7, &sites, NONE), Err(Other::Length(6)));
        assert_eq!(other, [1, 2, 3, 4, 0, 6]);
        // A site past the end is another code, and new code that cannot be made changes nothing: no panic.
        let past = [Site { at: 5, len: 2, sum: 0, new: &[] }];
        assert_eq!(write(&mut other, 6, &past, NONE), Err(Other::Site(5)));
        let far = [
            Site { at: 0, len: 1, sum: sum(&[1]), new: &[] },
            Site { at: 1, len: 3, sum: sum(&[2, 3, 4]), new: &[Ins::To(op::JMP8, 0x1000)] },
        ];
        // One byte cannot be filled; a signed byte does not reach that far.
        assert_eq!(write(&mut other, 6, &far, NONE), Err(Other::New(0)));
        assert_eq!(write(&mut other, 6, &far[1..], NONE), Err(Other::New(1)));
        assert_eq!(other, [1, 2, 3, 4, 0, 6]);
    }

    /// Jumps and the rest behind shorter code, as `storyhubs` and `shared` have them.
    #[test]
    fn jumps_name_their_target() {
        let at = |at, len, new| bytes(&Site { at, len, sum: 0, new }, &[], NONE);
        // `jnz8` at 5EFAD to 5EFB8, `jmp8` at 5EFB2 to the next instruction, `jmp` at 8A4903 to 8A4B81.
        assert_eq!(at(0x5EFAD, 3, &[Ins::To(op::JNZ8, 0x5EFB8)]).unwrap(), encode(op::JNZ8, &[9]));
        assert_eq!(at(0x5EFB2, 3, &[Ins::To(op::JMP8, 0x5EFB5)]).unwrap(), encode(op::JMP8, &[1]));
        assert_eq!(at(0x8A4903, 6, &[Ins::To(op::JMP, 0x8A4B81)]).unwrap(), [0x2C, 0x95, 0x69, 0x5E, 0xA7, 0xB6]);
        // Back, and behind another instruction.
        let back = at(0x100, 5, &[Ins::Op(op::PUSH0, &[]), Ins::To(op::JZ8, 0x100)]).unwrap();
        assert_eq!(back[2..], encode(op::JZ8, &[(-4i8) as u8]));
        // What is left: nothing, one byte that nothing fills, an instruction that does nothing, a jump to the end.
        assert_eq!(fill(0).unwrap(), []);
        assert_eq!(fill(1), None);
        assert_eq!(fill(2).unwrap(), [0, 0]);
        assert_eq!(fill(3).unwrap(), encode(op::JMP8, &[1]));
        assert_eq!(fill(6).unwrap()[..3], encode(op::JMP8, &[4]));
        assert_eq!((fill(129).unwrap().len(), fill(130)), (129, None));
        // Longer than its site.
        assert_eq!(at(0, 1, &[Ins::Op(op::PUSH0, &[])]), None);
    }

    /// A script's call of ours, run as the interpreter runs it: the offset read back, added to the image, called.
    #[test]
    fn a_script_reaches_our_function() {
        extern "system" fn twice(call: *mut Call) {
            // SAFETY: the test's own call.
            unsafe {
                let c = &*call;
                assert_eq!((c.argc, c.retc), (1, 1));
                *c.results = *c.args * 2;
            }
        }
        // An image stands anywhere with room above it; its own address serves only as the origin.
        let image = twice as *const () as usize & !0xFFFF;
        let jumps = Jumps::place(image, 0x1000_0000, vec![twice as Native]).unwrap();
        let site = Site { at: 0, len: 8, sum: 0, new: &[Ins::Ours(twice, 1, 1)] };
        let code = bytes(&site, &[], &|f| jumps.offset(image, f)).unwrap();
        assert_eq!(code.len(), 8);
        let plain: Vec<u8> = code[2..].iter().enumerate().map(|(i, &b)| (b ^ KEY[i % 8]).wrapping_mul(0x6D)).collect();
        assert_eq!(plain[4..], [1, 1]);
        let at = image + u32::from_le_bytes([plain[0], plain[1], plain[2], plain[3]]) as usize;
        let (mut arg, mut result) = (21u64, 0u64);
        let mut call = Call { args: &mut arg, results: &mut result, argc: 1, retc: 1 };
        // SAFETY: the jump just placed, to a function of this type.
        let native: Native = unsafe { std::mem::transmute(at) };
        native(&mut call);
        assert_eq!(result, 42);
    }
}
