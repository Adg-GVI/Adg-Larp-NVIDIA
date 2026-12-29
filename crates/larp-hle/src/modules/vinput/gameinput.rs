//! `gameinput.dll`: input devices from the host. Gamepads come from XInput
//! (host slots 0-3) and, for a Sony pad, from HID ([`sony`]); they are one pad
//! for the title, which is there whether a host pad is or not. The keyboard is
//! a device of its own: the title fills its key table from it, which the
//! controls read (`larp-controls`, [`super::keyboard`]). Only the scripted keys
//! (`VICTORY_KEYS`) are a pad's buttons too (`FALLBACK_BUTTONS`). A poll thread turns host state into readings (a new one per change)
//! and runs device callbacks on connect and disconnect.
#![allow(non_snake_case)]
// Title code calls these through the objects, passing pointers the real API
// would trust.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::collections::VecDeque;
use std::ffi::c_void;
use std::ops::Deref;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Condvar, LazyLock, Mutex, MutexGuard, PoisonError};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use super::xasync::{E_INVALIDARG, E_NOTIMPL};
use super::xgameruntime::{HRESULT, S_OK};
use crate::{HleExport, HleModule};

/// The documented errors.
pub const DEVICE_DISCONNECTED: HRESULT = 0x838A_0001_u32 as i32;
pub const DEVICE_NOT_FOUND: HRESULT = 0x838A_0002_u32 as i32;
pub const READING_NOT_FOUND: HRESULT = 0x838A_0003_u32 as i32;
pub const REFERENCE_TOO_OLD: HRESULT = 0x838A_0004_u32 as i32;
const E_NOINTERFACE: HRESULT = 0x8000_4002_u32 as i32;

/// Input kinds (bits) our devices have.
const KEYBOARD_KIND: u32 = 0x10;
const GAMEPAD_KIND: u32 = 0x4_0000;
/// Device status of a connected device: connected, input enabled.
const STATUS_CONNECTED: u32 = 0x3;
const ASYNC_ENUMERATION: u32 = 1;

/// Gamepad buttons; the title maps each bit to one of its pad buttons.
const MENU: u32 = 0x1;
const VIEW: u32 = 0x2;
const A: u32 = 0x4;
const B: u32 = 0x8;
const X: u32 = 0x10;
const Y: u32 = 0x20;
const UP: u32 = 0x40;
const DOWN: u32 = 0x80;
const LEFT: u32 = 0x100;
const RIGHT: u32 = 0x200;
const LEFT_SHOULDER: u32 = 0x400;
const RIGHT_SHOULDER: u32 = 0x800;
const LEFT_STICK: u32 = 0x1000;
const RIGHT_STICK: u32 = 0x2000;
/// The controller's Xbox button, ours only: the console keeps it for itself,
/// so the title has no bit for it and never sees it. It opens and closes the
/// Z-ROX mod menu ([`menu_share`]); polls take it out of every reading.
const GUIDE: u32 = 0x8000_0000;

/// DualShock 4 and DualSense pads read over HID.
pub(crate) mod sony;

/// Devices: host pad slots, the keyboard's stand-in pad, the keyboard.
const PADS: usize = 4;
const FALLBACK: usize = PADS;
const KEYBOARD: usize = PADS + 1;
const DEVICES: usize = PADS + 2;

/// Readings kept per device for next/previous lookups.
const HISTORY: usize = 256;
const POLL: Duration = Duration::from_millis(4);

/// The scripted keys' gamepad (virtual key, button).
/// Sticks: W/A/S/D left, I/J/K/L right; triggers Z and C.
const FALLBACK_BUTTONS: [(u8, u32); 14] = [
    (0x1B, MENU), // Esc
    (0x09, VIEW), // Tab
    (0x0D, A),    // Enter
    (0x08, B),    // Backspace
    (b'X', X),
    (b'Y', Y),
    (0x26, UP), // arrows
    (0x28, DOWN),
    (0x25, LEFT),
    (0x27, RIGHT),
    (b'Q', LEFT_SHOULDER),
    (b'E', RIGHT_SHOULDER),
    (b'F', LEFT_STICK),
    (b'H', RIGHT_STICK),
];

/// A gamepad reading: triggers 0 to 1, sticks -1 to 1 (up positive).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct PadState {
    buttons: u32,
    left_trigger: f32,
    right_trigger: f32,
    left_x: f32,
    left_y: f32,
    right_x: f32,
    right_y: f32,
}

/// One key held down: scan code (0xE0xx when extended), character, key.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct KeyState {
    scan_code: u32,
    code_point: u32,
    virtual_key: u8,
    dead_key: bool,
}

const _: () = assert!(size_of::<KeyState>() == 12 && size_of::<PadState>() == 28);

/// Host input, or a fake in tests.
trait Source: Send {
    /// The pad in host slot `slot`, `None` when the slot is empty.
    fn pad(&mut self, slot: usize) -> Option<PadState>;
    /// Keys held down; none while the title's window lacks focus.
    fn keys(&mut self) -> Vec<KeyState>;
    /// Motor speeds: low frequency (left), high frequency (right).
    fn rumble(&mut self, slot: usize, low: u16, high: u16);
    /// The pad that is always there, for `keys` (the keys [`Source::keys`]
    /// gave), when the source makes it itself; else [`fallback`].
    fn stand_in(&mut self, _keys: &[KeyState]) -> Option<PadState> {
        None
    }
}

fn fallback(keys: &[KeyState]) -> PadState {
    let on = |vk: u8| {
        if keys.iter().any(|k| k.virtual_key == vk) {
            1.0
        } else {
            0.0
        }
    };
    PadState {
        buttons: FALLBACK_BUTTONS
            .iter()
            .filter(|(vk, _)| on(*vk) != 0.0)
            .fold(0, |all, (_, bit)| all | bit),
        left_trigger: on(b'Z'),
        right_trigger: on(b'C'),
        left_x: on(b'D') - on(b'A'),
        left_y: on(b'W') - on(b'S'),
        right_x: on(b'L') - on(b'J'),
        right_y: on(b'I') - on(b'K'),
    }
}

/// The one of two readings of an axis that is pushed further.
fn further(x: f32, y: f32) -> f32 {
    if y.abs() > x.abs() { y } else { x }
}

/// Two pads as one: buttons of both, and of each axis and trigger the one
/// pushed further.
fn merged(a: PadState, b: PadState) -> PadState {
    PadState {
        buttons: a.buttons | b.buttons,
        left_trigger: further(a.left_trigger, b.left_trigger),
        right_trigger: further(a.right_trigger, b.right_trigger),
        left_x: further(a.left_x, b.left_x),
        left_y: further(a.left_y, b.left_y),
        right_x: further(a.right_x, b.right_x),
        right_y: further(a.right_y, b.right_y),
    }
}

/// C3LIVE: a pad and keys held by whoever drives the run (docs/topics/live.md "The hands"): merged in where the host's own
/// are read, so the F10 menu, the mod menu, the phone and the title all get them, whatever window is in front. Each hold
/// ends by itself: a driver that stops leaves no throttle down. In a dev build alone.
#[cfg(feature = "monitors")]
pub mod live {
    use std::sync::{Mutex, MutexGuard, PoisonError};
    use std::time::{Duration, Instant};

    use super::*;

    /// Buttons by their names on an Xbox pad.
    const BUTTONS: [(&str, u32); 15] = [
        ("menu", MENU),
        ("view", VIEW),
        ("a", A),
        ("b", B),
        ("x", X),
        ("y", Y),
        ("up", UP),
        ("down", DOWN),
        ("left", LEFT),
        ("right", RIGHT),
        ("lb", LEFT_SHOULDER),
        ("rb", RIGHT_SHOULDER),
        ("ls", LEFT_STICK),
        ("rs", RIGHT_STICK),
        ("guide", GUIDE),
    ];

    struct Held {
        pad: Option<(PadState, Instant)>,
        keys: Vec<(u8, Instant)>,
    }

    static HELD: Mutex<Held> = Mutex::new(Held { pad: None, keys: Vec::new() });

    fn held() -> MutexGuard<'static, Held> {
        HELD.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `a+rb+up` as a pad's buttons.
    fn buttons(text: &str) -> Result<u32, String> {
        let names = text.split('+').map(str::trim).filter(|n| !n.is_empty());
        names.map(|n| BUTTONS.iter().find(|(b, _)| b.eq_ignore_ascii_case(n)).map(|(_, bit)| *bit).ok_or(format!("no button {n}"))).try_fold(0, |all, bit| Ok(all | bit?))
    }

    /// Holds the pad as `text` says for `ms` from now, in place of what was held before: `lx`, `ly`, `rx`, `ry` (-1 to 1, up
    /// and right positive), `lt`, `rt` (0 to 1) and `buttons` (`a+rb`); what is not named is at rest.
    pub fn hold_pad(text: &str, ms: u64) -> Result<(), String> {
        let mut pad = PadState::default();
        for word in text.split_whitespace() {
            let (name, value) = word.split_once('=').ok_or(format!("{word}: not <name>=<value>"))?;
            if name == "buttons" {
                pad.buttons = buttons(value)?;
                continue;
            }
            let v = value.parse::<f32>().ok().filter(|v| v.is_finite()).ok_or(format!("{word}: not a number"))?;
            match name {
                "lx" => pad.left_x = v.clamp(-1.0, 1.0),
                "ly" => pad.left_y = v.clamp(-1.0, 1.0),
                "rx" => pad.right_x = v.clamp(-1.0, 1.0),
                "ry" => pad.right_y = v.clamp(-1.0, 1.0),
                "lt" => pad.left_trigger = v.clamp(0.0, 1.0),
                "rt" => pad.right_trigger = v.clamp(0.0, 1.0),
                _ => return Err(format!("{name}: no such part of a pad")),
            }
        }
        held().pad = Some((pad, Instant::now() + Duration::from_millis(ms)));
        Ok(())
    }

    /// Holds a key (its name as in `VICTORY_KEYS`) for `ms` from now, beside those held already.
    #[cfg(windows)]
    pub fn hold_key(name: &str, ms: u64) -> Result<(), String> {
        let vk = super::host::script_key(name).filter(|vk| *vk < 0xFE).ok_or(format!("no key {name}"))?;
        let mut held = held();
        held.keys.retain(|(k, _)| *k != vk);
        held.keys.push((vk, Instant::now() + Duration::from_millis(ms)));
        Ok(())
    }

    /// The F10 menu's pointer or its wheel, as in `VICTORY_KEYS=@<file>`: `mouse 0.5 0.4 left`, `mouse off`, `wheel 3`.
    pub fn pointer(text: &str) {
        let mut words = text.split_whitespace();
        if let Some(what @ ("mouse" | "wheel")) = words.next() {
            crate::settings::script_pointer(what, words);
        }
    }

    /// Lets everything go.
    pub fn release() {
        *held() = Held { pad: None, keys: Vec::new() };
    }

    /// The pad held now.
    pub(super) fn pad() -> Option<PadState> {
        let mut held = held();
        if held.pad.is_some_and(|(_, until)| Instant::now() >= until) {
            held.pad = None;
        }
        held.pad.map(|(pad, _)| pad)
    }

    /// The keys held now.
    pub(super) fn keys() -> Vec<u8> {
        let (now, mut held) = (Instant::now(), held());
        held.keys.retain(|(_, until)| now < *until);
        held.keys.iter().map(|(vk, _)| *vk).collect()
    }

    #[test]
    fn a_pad_is_read_from_words_and_goes_by_itself() {
        assert_eq!(buttons("a+RB"), Ok(A | RIGHT_SHOULDER));
        assert!(buttons("a+fire").is_err() && hold_pad("lx=left", 10).is_err() && hold_pad("speed=1", 10).is_err());
        hold_pad("lx=-0.5 rt=2 buttons=x", 40).unwrap();
        let pad_now = pad().unwrap();
        assert_eq!((pad_now.left_x, pad_now.right_trigger, pad_now.buttons, pad_now.left_y), (-0.5, 1.0, X, 0.0));
        std::thread::sleep(Duration::from_millis(60));
        assert_eq!(pad(), None);
        hold_pad("", 10_000).unwrap();
        release();
        assert_eq!(pad(), None);
    }
}

/// Whether the title sees one pad that is always there, fed by the keyboard
/// and by every host pad (on by default; `VICTORY_ONE_PAD=0` shows each host
/// pad as a device of its own, and the stand-in only while there is none).
/// The title keeps to the pad it started with: with the stand-in taken away
/// when a pad was switched on, it showed its controller-disconnected screen
/// until the pad was off again. It also keeps a pad the host lists twice (its
/// own slot and a remapper's) from being two players.
fn one_pad() -> bool {
    std::env::var_os("VICTORY_ONE_PAD").is_none_or(|v| v != "0")
}

#[repr(C)]
struct Table<const N: usize>([*const (); N]);
// SAFETY: function addresses only.
unsafe impl<const N: usize> Sync for Table<N> {}

/// The input object; one per hub.
#[repr(C)]
pub struct Object {
    vtable: &'static Table<22>,
    hub: *const Hub,
}

#[repr(C)]
pub struct Device {
    vtable: &'static Table<21>,
    hub: *const Hub,
    index: usize,
    info: DeviceInfo,
}

/// What a device says about itself. The title reads `id` (+0x20); the rest
/// follows the public layout and is zero where we have nothing to say.
#[repr(C)]
#[derive(Default)]
#[allow(dead_code)] // read by title code
struct DeviceInfo {
    size: u32,
    vendor: u16,
    product: u16,
    revision: u16,
    interface: u8,
    collection: u8,
    usage: [u16; 2],
    versions: [u16; 8],
    id: [u8; 32],
    root_id: [u8; 32],
    family: i32,
    capabilities: u32,
    supported_input: u32,
    rumble_motors: u32,
    /// Counts and optional detail pointers.
    rest: [u64; 26],
}

const _: () = assert!(std::mem::offset_of!(DeviceInfo, id) == 0x20);

fn kind(index: usize) -> u32 {
    if index == KEYBOARD {
        KEYBOARD_KIND
    } else {
        GAMEPAD_KIND
    }
}

impl Device {
    fn new(index: usize) -> Device {
        let mut id = [0; 32];
        id[..7].copy_from_slice(b"victory");
        id[31] = index as u8 + 1;
        let info = DeviceInfo {
            size: size_of::<DeviceInfo>() as u32,
            id,
            root_id: id,
            supported_input: kind(index),
            // Low and high frequency.
            rumble_motors: if index <= FALLBACK { 0x3 } else { 0 },
            ..Default::default()
        };
        Device {
            vtable: &DEVICE,
            hub: std::ptr::null(),
            index,
            info,
        }
    }

    fn hub(&self) -> &'static Hub {
        // SAFETY: set by `Hub::new`; hubs are never freed.
        unsafe { &*self.hub }
    }
}

#[derive(PartialEq)]
enum Value {
    Pad(PadState),
    Keys(Vec<KeyState>),
}

#[repr(C)]
pub struct Reading {
    vtable: &'static Table<25>,
    refs: AtomicU32,
    device: *const Device,
    sequence: u64,
    timestamp: u64,
    value: Value,
}

impl Reading {
    fn kind(&self) -> u32 {
        match self.value {
            Value::Pad(_) => GAMEPAD_KIND,
            Value::Keys(_) => KEYBOARD_KIND,
        }
    }
}

/// A counted reference to a reading.
struct Ref(NonNull<Reading>);

impl Ref {
    fn new(reading: Reading) -> Ref {
        Ref(NonNull::from(Box::leak(Box::new(reading))))
    }

    /// Another reference, for the title.
    fn share(&self) -> *const Reading {
        reading_add_ref(self.0.as_ptr());
        self.0.as_ptr()
    }
}

impl Deref for Ref {
    type Target = Reading;
    fn deref(&self) -> &Reading {
        // SAFETY: we hold a reference, so it is alive.
        unsafe { self.0.as_ref() }
    }
}

impl Drop for Ref {
    fn drop(&mut self) {
        reading_release(self.0.as_ptr());
    }
}

type DeviceCallback = extern "system" fn(u64, *mut c_void, *const Device, u64, u32, u32);

#[derive(Clone, Copy)]
struct Registration {
    token: u64,
    /// One device's address, or 0 for any.
    device: usize,
    kind: u32,
    status: u32,
    context: usize,
    callback: DeviceCallback,
}

impl Registration {
    fn matches(&self, devices: &[Device; DEVICES], index: usize) -> bool {
        kind(index) & self.kind != 0
            && (self.device == 0 || self.device == &devices[index] as *const Device as usize)
    }

    fn event(&self, device: usize, timestamp: u64, current: u32, previous: u32) -> Event {
        Event {
            registration: *self,
            device,
            timestamp,
            current,
            previous,
        }
    }
}

struct Event {
    registration: Registration,
    device: usize,
    timestamp: u64,
    current: u32,
    previous: u32,
}

#[derive(Default)]
struct Slot {
    connected: bool,
    sequence: u64,
    history: VecDeque<Ref>,
}

struct State {
    slots: [Slot; DEVICES],
    callbacks: Vec<Registration>,
    /// Asynchronous enumerations, delivered by the next poll.
    pending: Vec<Event>,
    /// Device callbacks running now: token and thread.
    running: Vec<(u64, ThreadId)>,
    /// The stand-in pad as the last poll made it, before the mouse's look
    /// goes in at a read ([`State::look`]).
    polled: Option<PadState>,
}

pub struct Hub {
    object: Object,
    devices: [Device; DEVICES],
    /// Apart from the state: XInput can be slow, and the title reads
    /// readings every frame.
    source: Mutex<Box<dyn Source>>,
    /// The title sees one pad ([`one_pad`]).
    one_pad: bool,
    /// The page shared with the Z-ROX mod menu inside the title.
    menu: &'static menu_share::Share,
    /// Whether the user's input is kept from the game now ([`blocking`]).
    blocking: fn() -> bool,
    state: Mutex<State>,
    /// A device callback returned.
    returned: Condvar,
}

/// Whether a benchmark keeps the user's input from the game (from launch
/// until it ends; `victory_gpu::benchrun::blocking`).
pub(crate) fn blocking() -> bool {
    crate::modules::vinput::glue::benchrun::blocking()
}

/// The user's input taken away (a benchmark holds it): every host pad at
/// rest but still connected (the title keeps its pad), no key, the keys'
/// and mouse's pad at rest. The Xbox button goes with the rest, so the
/// Z-ROX menu cannot be opened either.
fn blank(pads: &mut [Option<PadState>; PADS], keys: &mut Vec<KeyState>, stand_in: &mut PadState) {
    for pad in pads.iter_mut().flatten() {
        *pad = PadState::default();
    }
    keys.clear();
    *stand_in = PadState::default();
}

/// C3FPV: the pads and keys through `larp-fpv`: all pads as one go in, and what it changed
/// is changed on them (what it adds, on the first).
#[cfg(windows)]
fn through_fpv(
    pads: &mut [Option<PadState>; PADS],
    keys: &mut Vec<KeyState>,
    stand_in: &mut PadState,
    pad_in_use: bool,
) -> larp_fpv::input::Step {
    use larp_fpv::input::Pad;
    let all = pads.iter().flatten().copied().reduce(merged);
    let before = all.map(|p| Pad {
        buttons: p.buttons,
        left_trigger: p.left_trigger,
        right_trigger: p.right_trigger,
        left_x: p.left_x,
        left_y: p.left_y,
    });
    let vks: Vec<u8> = keys.iter().map(|k| k.virtual_key).collect();
    let step = larp_fpv::input::step(before, &vks, pad_in_use, Instant::now());
    if let (Some(before), Some(after)) = (before, step.pad)
        && before != after
    {
        for (i, pad) in pads.iter_mut().flatten().enumerate() {
            let put = |to: &mut f32, was: f32, is: f32| {
                if was != is {
                    *to = if i == 0 { is } else { 0.0 };
                }
            };
            put(&mut pad.left_trigger, before.left_trigger, after.left_trigger);
            put(&mut pad.right_trigger, before.right_trigger, after.right_trigger);
            put(&mut pad.left_x, before.left_x, after.left_x);
            put(&mut pad.left_y, before.left_y, after.left_y);
            pad.buttons &= after.buttons;
            if i == 0 {
                pad.buttons |= after.buttons & !before.buttons;
            }
        }
    }
    if step.menu {
        keys.clear();
        *stand_in = PadState::default();
        for pad in pads.iter_mut().flatten() {
            *pad = PadState::default();
        }
    }
    keys.retain(|k| !step.strip.contains(&k.virtual_key));
    if let Some(vk) = step.tap {
        keys.push(host::key_state(vk));
    }
    step
}

/// C3SPOTIFY: the phone's Spotify app has its buttons and keys while it is open; the title does
/// not see them (docs/topics/spotify.md "The phone").
#[cfg(windows)]
fn through_spotify(pads: &mut [Option<PadState>; PADS], keys: &mut Vec<KeyState>, stand_in: &mut PadState) {
    use larp_spotify::input::{Device, Input};
    static INPUT: Mutex<Input> = Mutex::new(Input::new());
    let buttons = pads.iter().flatten().fold(stand_in.buttons, |all, p| all | p.buttons);
    let vks: Vec<u8> = keys.iter().map(|k| k.virtual_key).collect();
    let device = match (larp_controls::pad_in_use(), larp_controls::ds4()) {
        (false, _) => Device::Keyboard,
        (true, false) => Device::Xbox,
        (true, true) => Device::PlayStation,
    };
    let hidden = lock(&INPUT).poll(buttons, &vks, device);
    larp_controls::set_arrows_away(larp_spotify::app_has_input() || hidden.keys.iter().any(|vk| (0x25..=0x28).contains(vk)));
    for pad in pads.iter_mut().flatten() {
        pad.buttons &= !hidden.buttons;
    }
    stand_in.buttons &= !hidden.buttons;
    keys.retain(|k| !hidden.keys.contains(&k.virtual_key));
}

/// Esc held this long, with our window in front, asks a benchmark to stop.
const ABORT_HOLD: Duration = Duration::from_secs(2);

/// The benchmark's abort key: Esc held [`ABORT_HOLD`] without a break, with
/// our window in front (Esc typed into another program never counts).
#[derive(Debug, Default)]
struct EscHold {
    since: Option<Instant>,
    fired: bool,
}

impl EscHold {
    /// `down`: Esc is down with our window in front at `now`. Whether to
    /// ask for the abort now (once per hold).
    fn step(&mut self, down: bool, now: Instant) -> bool {
        if !down {
            *self = EscHold::default();
            return false;
        }
        let since = *self.since.get_or_insert(now);
        if self.fired || now.saturating_duration_since(since) < ABORT_HOLD {
            return false;
        }
        self.fired = true;
        true
    }
}

fn lock<T: ?Sized>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

// SAFETY: the back pointers are set before the hub is shared and never
// change; what changes sits behind the mutex or is atomic.
unsafe impl Send for Hub {}
// SAFETY: as above.
unsafe impl Sync for Hub {}

static START: LazyLock<Instant> = LazyLock::new(Instant::now);

/// Microseconds, the clock of every timestamp we hand out.
fn now() -> u64 {
    START.elapsed().as_micros() as u64
}

impl Hub {
    fn new(
        source: Box<dyn Source>,
        one_pad: bool,
        menu: &'static menu_share::Share,
        blocking: fn() -> bool,
    ) -> &'static Hub {
        let hub = Box::into_raw(Box::new(Hub {
            object: Object {
                vtable: &INPUT,
                hub: std::ptr::null(),
            },
            devices: std::array::from_fn(Device::new),
            source: Mutex::new(source),
            one_pad,
            menu,
            blocking,
            state: Mutex::new(State {
                slots: Default::default(),
                callbacks: Vec::new(),
                pending: Vec::new(),
                running: Vec::new(),
                polled: None,
            }),
            returned: Condvar::new(),
        }));
        // SAFETY: just allocated and never freed; nothing else sees it yet.
        unsafe {
            (*hub).object.hub = hub;
            for device in &mut (*hub).devices {
                device.hub = hub;
            }
            &*hub
        }
    }

    /// A hub over the host's input, polled from now on.
    fn start(source: Box<dyn Source>) -> &'static Hub {
        let hub = Hub::new(source, one_pad(), menu_share::Share::host(), blocking);
        hub.poll();
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(POLL);
                hub.poll();
                trace::flush(hub);
            }
        });
        hub
    }

    fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.state)
    }

    /// Reads the host once; device callbacks run on the calling thread.
    fn poll(&self) {
        let (mut pads, keys) = {
            let mut source = lock(&self.source);
            let pads: [_; PADS] = std::array::from_fn(|slot| source.pad(slot));
            let keys = source.keys();
            let stand_in = source.stand_in(&keys).unwrap_or_else(|| fallback(&keys));
            (pads, (keys, stand_in))
        };
        let (mut keys, mut stand_in) = keys;
        // A benchmark keeps the user's input from the game: nothing of the
        // pads, keys or mouse reaches the title, the Z-ROX menu or ours (so
        // neither menu can be opened); only the auto-start's own presses
        // below go in (docs/topics/controls.md, "Hotkeys, benchmark input block, auto-start, focus").
        let blocking = (self.blocking)();
        if blocking {
            blank(&mut pads, &mut keys, &mut stand_in);
        }
        // Our settings menu (F6, the pad's RB + D-pad right): while it is
        // open every key, button, stick and trigger is its, and the title
        // (and the Z-ROX menu) get none.
        #[cfg(windows)]
        let ours = {
            let all = pads.iter().flatten().fold(0, |all, p| all | p.buttons);
            let vks: Vec<u8> = keys.iter().map(|k| k.virtual_key).collect();
            let left = pads.iter().flatten().fold([0.0f32; 2], |[x, y], p| [further(x, p.left_x), further(y, p.left_y)]);
            crate::modules::vinput::glue::menu::input(all & !GUIDE, left, &vks, Instant::now())
        };
        #[cfg(not(windows))]
        let ours = false;
        if ours {
            for pad in pads.iter_mut().flatten() {
                *pad = PadState::default();
            }
            stand_in = PadState::default();
            keys.clear();
        }
        // Enter game in the menu at the title's start screen: A, until the
        // title has left it.
        #[cfg(windows)]
        let mut accept = !ours && crate::modules::vinput::glue::menu::start_press(Instant::now());
        // The auto-start (`VICTORY_AUTOSTART`, docs/topics/controls.md,
        // "Hotkeys, benchmark input block, auto-start, focus"): its pick and its A pulses, driven from here at
        // every poll; A as from the stand-in pad and pad 0.
        #[cfg(windows)]
        {
            accept |= crate::modules::vinput::glue::menu::autostart::press(Instant::now()) && !ours;
        }
        // While the keyboard is played with, "accept" is on its key only (the
        // pad's A is off the title's table), so both are pressed.
        #[cfg(windows)]
        if accept {
            stand_in.buttons |= A;
            if let Some(pad) = pads[0].as_mut() {
                pad.buttons |= A;
            }
            if let Some(vk) = super::keyboard::accept_key()
                && !keys.iter().any(|k| k.virtual_key == vk)
            {
                keys.push(host::key_state(vk));
            }
        }
        // C3MENU3: out of the title's pause menu, for what was picked in ours: as Esc and the pad's button do it.
        #[cfg(windows)]
        if !ours && crate::modules::vinput::glue::menu::leave_press() {
            stand_in.buttons |= MENU;
            if let Some(pad) = pads[0].as_mut() {
                pad.buttons |= MENU;
            }
            keys.push(host::key_state(0x1B));
        }
        // The Z-ROX mod menu: it reads the host pads' buttons from the page,
        // the Xbox button opens and closes it, and while it is open the
        // buttons that drive it are held back from the title, and the keys do
        // nothing in the game (the menu has the keyboard; the mouse still looks).
        // It moves beside our stats panel while that is shown.
        let buttons = pads.iter().flatten().fold(0, |all, p| all | p.buttons);
        #[cfg(windows)]
        let panel = crate::modules::vinput::glue::panel_covers();
        #[cfg(not(windows))]
        let panel = None;
        // C3MENU: the Z-ROX add-on's "Open the mod menu" counts as the Xbox button.
        #[cfg(windows)]
        let asked = !blocking && crate::modules::vinput::glue::mod_menu_press(self.menu.open());
        #[cfg(not(windows))]
        let asked = false;
        self.menu.set_away(ours);
        // Ours: the bindings' keys for the trainer's clash check, again whenever they or an add-on's change.
        self.menu.publish_keys((larp_controls::bindings::version(), larp_addon::keys_version()), super::keyboard::taken_keys);
        let held = self
            .menu
            .exchange(buttons & !GUIDE, buttons & GUIDE != 0 || asked, panel, Instant::now());
        // C3MENU3: the open menu as we draw it, under our own menu while that is open.
        self.menu.draw(ours, panel, Instant::now());
        for pad in pads.iter_mut().flatten() {
            pad.buttons &= !(held | GUIDE);
        }
        if held != 0 {
            stand_in = PadState::default();
        }
        // C3FPV: the manual gears, the mirrors, the gauges' menu (docs/topics/fpv.md), unless
        // something above has the input.
        #[cfg(windows)]
        let fpv = {
            larp_fpv::hide(blocking);
            if blocking || ours || held != 0 {
                larp_fpv::input::close_menu();
                larp_fpv::input::Step::default()
            } else {
                through_spotify(&mut pads, &mut keys, &mut stand_in);
                // C3NIGHT: Esc closes the vehicle and radio menu, and does not pause with the same press.
                let down: Vec<u8> = keys.iter().map(|k| k.virtual_key).collect();
                let hidden = larp_controls::hide_closing(&down);
                keys.retain(|k| !hidden.contains(&k.virtual_key));
                through_fpv(&mut pads, &mut keys, &mut stand_in, larp_controls::pad_in_use())
            }
        };
        #[cfg(not(windows))]
        let fpv = larp_fpv::input::Step::default();
        // C3MENU3: the F10 menu has the mouse too.
        larp_controls::set_pointer(fpv.menu || (ours && crate::settings::menu_open()));
        // The controls: no key or mouse while a benchmark or our menu has the
        // input; with the trainer's menu open the keys are its.
        larp_controls::set_held(blocking || ours || fpv.menu);
        larp_controls::set_keys_away(held != 0 || fpv.aiming);
        stand_in.buttons &= !GUIDE;
        let events = self
            .state()
            .poll(&self.devices, self.one_pad, pads, keys, stand_in);
        self.deliver(events);
    }

    /// Runs callbacks, never under our lock: they call back into us. One
    /// unregistered since the event was taken does not run, and
    /// `UnregisterCallback` waits for one that runs.
    fn deliver(&self, events: Vec<Event>) {
        let me = std::thread::current().id();
        for e in events {
            let r = e.registration;
            {
                let mut state = self.state();
                if !state.callbacks.iter().any(|c| c.token == r.token) {
                    continue;
                }
                state.running.push((r.token, me));
            }
            (r.callback)(
                r.token,
                r.context as *mut c_void,
                &self.devices[e.device],
                e.timestamp,
                e.current,
                e.previous,
            );
            let mut state = self.state();
            if let Some(i) = state.running.iter().position(|&x| x == (r.token, me)) {
                state.running.swap_remove(i);
            }
            self.returned.notify_all();
        }
    }

    fn index(&self, device: *const Device) -> Option<usize> {
        self.devices.iter().position(|d| std::ptr::eq(d, device))
    }
}

impl State {
    fn poll(
        &mut self,
        devices: &[Device; DEVICES],
        one_pad: bool,
        pads: [Option<PadState>; PADS],
        keys: Vec<KeyState>,
        stand_in: PadState,
    ) -> Vec<Event> {
        let now = now();
        let mut events = std::mem::take(&mut self.pending);
        if one_pad {
            let pad = pads.into_iter().flatten().fold(stand_in, merged);
            self.polled = Some(pad);
            self.update(devices, FALLBACK, Some(Value::Pad(pad)), now, &mut events);
            self.update(devices, KEYBOARD, Some(Value::Keys(keys)), now, &mut events);
            return events;
        }
        let any_pad = pads.iter().any(Option::is_some);
        for (slot, pad) in pads.into_iter().enumerate() {
            self.update(devices, slot, pad.map(Value::Pad), now, &mut events);
        }
        self.polled = (!any_pad).then_some(stand_in);
        let fallback = self.polled.map(Value::Pad);
        self.update(devices, FALLBACK, fallback, now, &mut events);
        self.update(devices, KEYBOARD, Some(Value::Keys(keys)), now, &mut events);
        events
    }

    /// Records a device's state: a reading when it changed, callbacks when
    /// the device came or went.
    fn update(
        &mut self,
        devices: &[Device; DEVICES],
        index: usize,
        value: Option<Value>,
        now: u64,
        events: &mut Vec<Event>,
    ) {
        let slot = &mut self.slots[index];
        let was = slot.connected;
        slot.connected = value.is_some();
        if let Some(value) = value
            && (!was || slot.history.back().is_none_or(|r| r.value != value))
        {
            slot.sequence += 1;
            if slot.history.len() == HISTORY {
                slot.history.pop_front();
            }
            slot.history.push_back(Ref::new(Reading {
                vtable: &READING,
                refs: AtomicU32::new(1),
                device: &devices[index],
                sequence: slot.sequence,
                timestamp: now,
                value,
            }));
        }
        if was != slot.connected {
            tracing::info!(device = index, connected = !was, "input device");
            let (current, previous) = if was {
                (0, STATUS_CONNECTED)
            } else {
                (STATUS_CONNECTED, 0)
            };
            events.extend(
                self.callbacks
                    .iter()
                    .filter(|r| r.matches(devices, index) && r.status & STATUS_CONNECTED != 0)
                    .map(|r| r.event(index, now, current, previous)),
            );
        }
    }
}

/// A page shared with the Z-ROX mod menu running inside the title
/// (`Addons/zrox`, `Addons/zrox/game/`). From the Z-ROX author's patch
/// (their controller hold), with the Xbox button added (version 2):
///
/// * we publish the host pads' buttons, which the menu reads for its D-pad,
///   A, B, LB and RB and for RB + D-pad left;
/// * we count presses of the Xbox button, which the title never sees; the
///   menu opens or closes at each;
/// * while the menu says it is open, its buttons (and Menu, the keyboard's
///   Esc, which the menu reads as "back") are held back from the title, so
///   they drive the menu and not the game. The menu writes a heartbeat at
///   each of its calls; one that stops (the menu gone, the title paused or
///   loading) ends the hold within a second;
/// * (version 3) we publish where our stats panel (F3) covers the title's
///   picture, so the menu moves beside it instead of under it;
/// * (version 4) and the picture's own size in pixels: the menu's movie
///   draws a stage pixel to a pixel of the picture from its upper left
///   (the user's run of 2026-12-01 at 4296 x 1800: the menu 690 stage
///   pixels wide showed 552 pixels wide on the 3440-pixel screen), so a
///   share of the picture is not a share of the 1920-pixel stage, and a
///   version-3 menu moved 293 pixels where 716 were needed;
/// * (version 7, C3MENU3) a second block after it carries what stands
///   on the open menu, which we draw ourselves (`crate::modview`);
/// * (version 8, C3MENU3) the menu says which key opens it and takes
///   another from us (the F10 menu's "Opens with"), and leaves the keyboard
///   and mouse alone while our own menu has them.
///
/// The page is mapped whether or not the menu was linked: an injected Z-ROX
/// finds it too.
pub(super) mod menu_share {
    use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};
    use std::sync::{LazyLock, Mutex, PoisonError};
    use std::time::{Duration, Instant};

    use super::{A, B, DOWN, LEFT, LEFT_SHOULDER, MENU, RIGHT, RIGHT_SHOULDER, UP};
    use crate::modview::{Block, Viewer};

    /// "ZROX" in the address, 64 KiB aligned; the menu looks for the page here.
    pub const ADDRESS: usize = 0x5A52_4F58_0000;
    const MAGIC: u32 = 0x5A52_4F58;
    /// 2: with the Xbox button's count; 3: with the stats panel's edges; 4:
    /// with the picture's size; 5 (C3OVERLAP): with where the menu is
    /// drawn, which our performance panel keeps clear of; 6: with the keys
    /// our key map takes, for the trainer's clash check ([`Share::publish_keys`]);
    /// 7 (C3MENU3): with the menu's own block right after the page;
    /// 8 (C3MENU3): with the key that opens the menu, ours to change
    /// ([`Share::ask_key`]), and with whether our own menu has the keyboard.
    const VERSION: u32 = 8;
    /// The page's size, and the room for the key lines between the words.
    const PAGE_BYTES: usize = 4096;
    const KEYS_BYTES: usize = PAGE_BYTES - 64 - 20;
    /// In a key's word: Ctrl, Shift and Alt held with the virtual key of the low byte (0: none); the word is written.
    pub const CTRL: u32 = 0x100;
    pub const SHIFT: u32 = 0x200;
    pub const ALT: u32 = 0x400;
    const WRITTEN: u32 = 0x8000_0000;
    /// Where the stats panel covers the picture (right and bottom edges in
    /// 1/10000ths of it) and the picture's size in pixels.
    pub type Panel = ((u32, u32), (u32, u32));
    /// Held back from the title while the menu is open.
    pub const MENU_BUTTONS: u32 =
        UP | DOWN | LEFT | RIGHT | A | B | LEFT_SHOULDER | RIGHT_SHOULDER | MENU;
    /// A heartbeat that stood still this long ends the hold.
    const STALE: Duration = Duration::from_secs(1);

    /// The page's layout, which the menu reads by these offsets.
    #[repr(C)]
    pub struct Page {
        magic: AtomicU32,
        version: AtomicU32,
        /// The host pads' buttons (GameInput bits), before any hold.
        pub buttons: AtomicU32,
        /// Written by the menu: 1 while it is open.
        pub menu_open: AtomicU32,
        /// Written by the menu: changes while it runs.
        pub heartbeat: AtomicU32,
        /// Presses of the Xbox button so far.
        pub toggles: AtomicU32,
        /// Where our stats panel covers the title's picture from its upper
        /// left corner: its right and bottom edges in 1/10000ths of the
        /// picture's width and height (`victory_gpu::panel_covers`; core 3:
        /// larp's F3 panel, its right edge with its gap, which the Z-ROX
        /// menu stands right of); 0 while it covers none of it.
        pub panel_right: AtomicU32,
        pub panel_bottom: AtomicU32,
        /// The title's picture's size in pixels (its output, before it is
        /// fitted into the window), with the edges; 0 while there are none.
        pub picture_width: AtomicU32,
        pub picture_height: AtomicU32,
        /// Written by the menu (version 5): its left and right edge in the
        /// title's UI pixels while it is open (0, 0 while not), and the UI's
        /// size; the right edge last.
        pub menu_left: AtomicU32,
        pub menu_right: AtomicU32,
        pub ui_width: AtomicU32,
        pub ui_height: AtomicU32,
        /// Written by us (version 6): the keys and mouse buttons our key map
        /// takes, one `<vk, 2 hex digits> <what it does>` line each, for the
        /// trainer's Key bindings page, which warns before it takes one. The
        /// sequence is odd while the lines are written.
        pub keys_seq: AtomicU32,
        pub keys_len: AtomicU32,
        pub keys: [AtomicU8; KEYS_BYTES],
        /// Written by the menu (version 8): the key that opens it.
        pub menu_key: AtomicU32,
        /// Written by us: the key that is to open it, then how often we asked
        /// for one.
        pub asked_key: AtomicU32,
        pub asked: AtomicU32,
        /// Written by the menu: the last ask it took.
        pub taken: AtomicU32,
        /// Written by us: 1 while our own menu has the keyboard and the mouse,
        /// which the trainer reads from Windows: they do nothing there.
        pub away: AtomicU32,
    }

    impl Default for Page {
        fn default() -> Page {
            // SAFETY: every field is an atomic integer, for which all zeroes is valid (a fresh page).
            unsafe { std::mem::zeroed() }
        }
    }

    const _: () = assert!(std::mem::offset_of!(Page, toggles) == 20);
    const _: () = assert!(std::mem::offset_of!(Page, panel_right) == 24);
    const _: () = assert!(std::mem::offset_of!(Page, panel_bottom) == 28);
    const _: () = assert!(std::mem::offset_of!(Page, picture_width) == 32);
    const _: () = assert!(std::mem::offset_of!(Page, picture_height) == 36);
    const _: () = assert!(std::mem::offset_of!(Page, menu_left) == 40);
    const _: () = assert!(std::mem::offset_of!(Page, menu_right) == 44);
    const _: () = assert!(std::mem::offset_of!(Page, ui_width) == 48);
    const _: () = assert!(std::mem::offset_of!(Page, ui_height) == 52);
    const _: () = assert!(std::mem::offset_of!(Page, keys_seq) == 56);
    const _: () = assert!(std::mem::offset_of!(Page, keys_len) == 60);
    const _: () = assert!(std::mem::offset_of!(Page, keys) == 64);
    const _: () = assert!(std::mem::offset_of!(Page, menu_key) == 4076);
    const _: () = assert!(std::mem::offset_of!(Page, asked_key) == 4080);
    const _: () = assert!(std::mem::offset_of!(Page, asked) == 4084);
    const _: () = assert!(std::mem::offset_of!(Page, taken) == 4088);
    const _: () = assert!(std::mem::offset_of!(Page, away) == 4092);
    const _: () = assert!(std::mem::size_of::<Page>() == PAGE_BYTES);

    /// The key lines the page carries for `keys` (`(virtual key, what it
    /// does)`), as many as fit; what a key does is cut at 120 bytes.
    pub fn key_lines(keys: &[(u8, String)]) -> Vec<u8> {
        let mut out = Vec::new();
        for (vk, what) in keys {
            let what: String = what.chars().filter(|c| *c != '\n' && *c != '\r').collect();
            let mut cut = what.len().min(120);
            while !what.is_char_boundary(cut) {
                cut -= 1;
            }
            let line = format!("{vk:02X} {}\n", &what[..cut]);
            if out.len() + line.len() > KEYS_BYTES {
                break;
            }
            out.extend_from_slice(line.as_bytes());
        }
        out
    }

    impl Page {
        /// The open menu's left and right edge and the UI's size, as the
        /// menu wrote them (`None` from a menu that writes none).
        pub fn menu_span(&self) -> Option<larp_gpu::overlay::MenuSpan> {
            let right = self.menu_right.load(Ordering::Acquire);
            let left = self.menu_left.load(Ordering::Relaxed);
            let ui = (self.ui_width.load(Ordering::Relaxed), self.ui_height.load(Ordering::Relaxed));
            (right > left && ui.0 > 0 && ui.1 > 0).then_some(larp_gpu::overlay::MenuSpan { left, right, ui })
        }

        fn init(&self) {
            self.version.store(VERSION, Ordering::Relaxed);
            self.magic.store(MAGIC, Ordering::Release);
        }
    }

    /// What the host remembers between polls.
    struct Seen {
        /// The menu's last heartbeat, and when it changed.
        beat: u32,
        beat_at: Option<Instant>,
        /// The Xbox button was down at the last poll.
        guide: bool,
        /// The key map's version the page's key lines are of.
        keys_of: Option<(u64, u64)>,
    }

    pub struct Share {
        page: Option<&'static Page>,
        /// Draws the menu; none in the tests.
        viewer: Option<Viewer>,
        seen: Mutex<Seen>,
    }

    impl Share {
        fn over(page: Option<&'static Page>, viewer: Option<Viewer>) -> Share {
            Share {
                page,
                viewer,
                seen: Mutex::new(Seen {
                    beat: 0,
                    beat_at: None,
                    guide: false,
                    keys_of: None,
                }),
            }
        }

        /// The page at its fixed address, mapped at the first use.
        pub fn host() -> &'static Share {
            static HOST: LazyLock<Share> = LazyLock::new(|| {
                let (page, block) = map().unzip();
                Share::over(page, block.map(Viewer::new))
            });
            &HOST
        }

        /// A page in ordinary memory (tests).
        #[cfg(test)]
        pub fn local() -> &'static Share {
            let page: &'static Page = Box::leak(Box::default());
            page.init();
            Box::leak(Box::new(Share::over(Some(page), None)))
        }

        #[cfg(test)]
        pub fn page(&self) -> &'static Page {
            self.page.expect("a page")
        }

        /// C3MENU3: has the menu drawn as it stands now, right of our
        /// stats panel (`panel`); not while our own menu covers it.
        pub fn draw(&'static self, covered: bool, panel: Option<Panel>, now: Instant) {
            if let (Some(page), Some(viewer)) = (self.page, &self.viewer) {
                let left = panel.map_or(0, |((right, _), _)| right);
                viewer.tick(page.heartbeat.load(Ordering::Acquire), covered, left, now);
            }
        }

        /// Puts the keys our key map and our add-ons take on the page (`keys`,
        /// asked for only when `version`, theirs, is not the one there yet).
        pub fn publish_keys(&self, version: (u64, u64), keys: impl FnOnce() -> Vec<(u8, String)>) {
            let Some(page) = self.page else { return };
            let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
            if seen.keys_of == Some(version) {
                return;
            }
            seen.keys_of = Some(version);
            let lines = key_lines(&keys());
            // Odd while writing: a reader that sees it, or sees it change, reads again later.
            page.keys_seq.fetch_add(1, Ordering::AcqRel);
            for (at, b) in page.keys.iter().zip(&lines) {
                at.store(*b, Ordering::Relaxed);
            }
            page.keys_len.store(lines.len() as u32, Ordering::Relaxed);
            page.keys_seq.fetch_add(1, Ordering::Release);
            tracing::info!(keys = lines.iter().filter(|b| **b == b'\n').count(), bytes = lines.len(), "mod menu: our key map's keys shared for the trainer's clash check");
        }

        /// (Version 8) The key that opens the trainer's menu, by the bits
        /// above: the one asked for last until the trainer took it, then its
        /// own word; `None` while it has said none.
        pub fn key(&self) -> Option<u32> {
            let page = self.page?;
            let word = if page.taken.load(Ordering::Acquire) == page.asked.load(Ordering::Acquire) {
                page.menu_key.load(Ordering::Acquire)
            } else {
                page.asked_key.load(Ordering::Acquire)
            };
            (word & WRITTEN != 0).then_some(word & !WRITTEN)
        }

        /// (Version 8) Has the trainer's menu open with virtual key `vk` from
        /// its next step on; the trainer saves it with its settings.
        pub fn ask_key(&self, vk: u8) -> bool {
            let Some(page) = self.page else { return false };
            page.asked_key.store(u32::from(vk) | WRITTEN, Ordering::Release);
            page.asked.fetch_add(1, Ordering::AcqRel);
            true
        }

        /// (Version 8) Whether the keyboard and the mouse are our own menu's.
        pub fn set_away(&self, away: bool) {
            if let Some(page) = self.page {
                page.away.store(away.into(), Ordering::Release);
            }
        }

        /// Whether the trainer's menu is open, as it says.
        pub fn open(&self) -> bool {
            self.page.is_some_and(|p| p.menu_open.load(Ordering::Acquire) == 1)
        }

        /// Publishes the host pads' `buttons` and where the stats panel
        /// covers the picture and the picture's size (`panel`, as
        /// `victory_gpu::panel_covers` gives them), counts a press of the Xbox button
        /// (`guide`: down now); returns the buttons to hold back from the
        /// title.
        pub fn exchange(&self, buttons: u32, guide: bool, panel: Option<Panel>, now: Instant) -> u32 {
            let Some(page) = self.page else { return 0 };
            let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
            page.buttons.store(buttons, Ordering::Release);
            let ((right, bottom), (width, height)) = panel.unwrap_or_default();
            page.panel_right.store(right, Ordering::Relaxed);
            page.picture_width.store(width, Ordering::Relaxed);
            page.picture_height.store(height, Ordering::Relaxed);
            // Last: a menu that reads the bottom edge reads the rest with it.
            page.panel_bottom.store(bottom, Ordering::Release);
            if guide && !seen.guide {
                let n = page.toggles.fetch_add(1, Ordering::AcqRel) + 1;
                tracing::info!(presses = n, "mod menu: the Xbox button");
            }
            seen.guide = guide;
            if page.menu_open.load(Ordering::Acquire) != 1 {
                seen.beat_at = None;
                larp_gpu::overlay::set_mod_menu(None);
                return 0;
            }
            let beat = page.heartbeat.load(Ordering::Acquire);
            if seen.beat != beat || seen.beat_at.is_none() {
                seen.beat = beat;
                seen.beat_at = Some(now);
            }
            if seen.beat_at.is_some_and(|t| now.duration_since(t) > STALE) {
                larp_gpu::overlay::set_mod_menu(None);
                return 0;
            }
            // C3OVERLAP: where the open menu is drawn, for the performance panel.
            larp_gpu::overlay::set_mod_menu(page.menu_span());
            MENU_BUTTONS
        }
    }

    #[cfg(windows)]
    fn map() -> Option<(&'static Page, &'static Block)> {
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc,
        };
        // SAFETY: a fresh committed page at a fixed address, or null if the
        // address is taken.
        let at = unsafe {
            VirtualAlloc(
                ADDRESS as *const _,
                PAGE_BYTES + size_of::<Block>(),
                MEM_RESERVE | MEM_COMMIT,
                PAGE_READWRITE,
            )
        };
        if at as usize != ADDRESS {
            tracing::info!("mod menu: shared page not mapped (address taken)");
            return None;
        }
        // SAFETY: committed, zeroed, ours for the process' life; only atomics
        // live there, the block right after the page.
        let (page, block) = unsafe { (&*(at as *const Page), &*(at.cast::<u8>().add(PAGE_BYTES).cast::<Block>())) };
        page.init();
        Some((page, block))
    }

    #[cfg(not(windows))]
    fn map() -> Option<(&'static Page, &'static Block)> {
        None
    }
}

#[cfg(windows)]
fn host() -> Box<dyn Source> {
    Box::new(host::Host::default())
}

#[cfg(not(windows))]
fn host() -> Box<dyn Source> {
    struct Nothing;
    impl Source for Nothing {
        fn pad(&mut self, _: usize) -> Option<PadState> {
            None
        }
        fn keys(&mut self) -> Vec<KeyState> {
            Vec::new()
        }
        fn rumble(&mut self, _: usize, _: u16, _: u16) {}
    }
    Box::new(Nothing)
}

static HUB: LazyLock<&'static Hub> = LazyLock::new(|| Hub::start(host()));

type This = *const Object;
type Out = *mut *const c_void;

/// The DLL's only export (ordinal 1): the input object, static and shared.
pub extern "system" fn GameInputCreate(out: *mut This) -> HRESULT {
    tracing::info!("GameInputCreate");
    // Core 3: the cursor hidden over the title's window (larp's window
    // procedure asks).
    larp_gpu::on_window_input(super::window_message);
    if out.is_null() {
        return E_INVALIDARG;
    }
    // SAFETY: checked non-null; the title passes room for a pointer.
    unsafe { out.write(&HUB.object) };
    S_OK
}

fn hub(this: This) -> &'static Hub {
    // SAFETY: `this` is a hub's object; hubs are never freed.
    unsafe { &*(*this).hub }
}

/// Clears a COM out pointer and returns `hr`.
fn fail(out: Out, hr: HRESULT) -> HRESULT {
    if !out.is_null() {
        // SAFETY: checked non-null; the title passes room for a pointer.
        unsafe { out.write(std::ptr::null()) };
    }
    hr
}

/// Gives the title a reference to `reading`, or fails as with none.
fn hand(out: Out, reading: Option<&Ref>) -> HRESULT {
    match reading {
        _ if out.is_null() => E_INVALIDARG,
        Some(reading) => {
            trace::handed(reading);
            // SAFETY: checked non-null; the title passes room for a pointer.
            unsafe { out.write(reading.share().cast()) };
            S_OK
        }
        None => fail(out, READING_NOT_FOUND),
    }
}

extern "system" fn no_interface(_: *const c_void, iid: *const c_void, out: Out) -> HRESULT {
    trace::call("QueryInterface", || {
        if iid.is_null() {
            return "iid=null -> E_NOINTERFACE".into();
        }
        // SAFETY: checked non-null; an interface id is 16 bytes.
        let iid = unsafe { *iid.cast::<[u8; 16]>() };
        let hex: String = iid.iter().map(|b| format!("{b:02x}")).collect();
        format!("iid={hex} -> E_NOINTERFACE")
    });
    tracing::warn!("input QueryInterface not implemented");
    fail(out, E_NOINTERFACE)
}
/// The input object and devices live as long as the process.
extern "system" fn add_ref(_: *const c_void) -> u32 {
    1
}

extern "system" fn timestamp(_: This) -> u64 {
    trace::call("GetCurrentTimestamp", String::new);
    now()
}

extern "system" fn current_reading(
    this: This,
    kind: u32,
    device: *const Device,
    out: Out,
) -> HRESULT {
    let hub = hub(this);
    let hr = newest_reading(hub, kind, device, out);
    trace::call("GetCurrentReading", || {
        format!("kind={kind:#x} device={} -> {}", trace::device(hub, device), trace::hr(hr))
    });
    hr
}

fn newest_reading(hub: &Hub, kind: u32, device: *const Device, out: Out) -> HRESULT {
    let state = hub.state();
    let newest = |i: usize| {
        state.slots[i]
            .history
            .back()
            .filter(|r| r.kind() & kind != 0)
    };
    let found = if device.is_null() {
        (0..DEVICES)
            .filter(|&i| state.slots[i].connected)
            .filter_map(newest)
            .max_by_key(|r| r.timestamp)
    } else {
        match hub.index(device) {
            None => return fail(out, E_INVALIDARG),
            Some(i) if !state.slots[i].connected => return fail(out, DEVICE_DISCONNECTED),
            Some(i) => newest(i),
        }
    };
    tracing::trace!(
        kind = format_args!("{kind:#x}"),
        device = ?hub.index(device),
        sequence = found.map(|r| r.sequence),
        "current reading"
    );
    hand(out, found)
}

/// The reading after (`forward`) or before `reference` on its device.
fn relative(
    this: This,
    reference: *const Reading,
    kind: u32,
    device: *const Device,
    out: Out,
    forward: bool,
) -> HRESULT {
    if reference.is_null() {
        return fail(out, E_INVALIDARG);
    }
    let hub = hub(this);
    // SAFETY: a reading we handed out and the title still holds.
    let reference = unsafe { &*reference };
    // shortcut: with no device given only the reference's device is walked,
    // not every device's readings in time order; the title walks
    // only keyboard readings (one device) and the current pad's previous one.
    let Some(index) = hub.index(reference.device) else {
        return fail(out, E_INVALIDARG);
    };
    if !device.is_null() && !std::ptr::eq(device, reference.device) {
        return fail(out, E_INVALIDARG);
    }
    let state = hub.state();
    let history = &state.slots[index].history;
    if history
        .front()
        .is_none_or(|oldest| reference.sequence < oldest.sequence)
    {
        return fail(out, REFERENCE_TOO_OLD);
    }
    let wanted = |r: &&Ref| r.kind() & kind != 0;
    let found = if forward {
        history
            .iter()
            .filter(|r| r.sequence > reference.sequence)
            .find(wanted)
    } else {
        history
            .iter()
            .rev()
            .filter(|r| r.sequence < reference.sequence)
            .find(wanted)
    };
    hand(out, found)
}
extern "system" fn next_reading(
    this: This,
    reference: *const Reading,
    kind: u32,
    device: *const Device,
    out: Out,
) -> HRESULT {
    let hr = relative(this, reference, kind, device, out, true);
    trace::call("GetNextReading", || walk_detail(this, reference, kind, device, hr));
    hr
}
extern "system" fn previous_reading(
    this: This,
    reference: *const Reading,
    kind: u32,
    device: *const Device,
    out: Out,
) -> HRESULT {
    let hr = relative(this, reference, kind, device, out, false);
    trace::call("GetPreviousReading", || walk_detail(this, reference, kind, device, hr));
    hr
}
fn walk_detail(
    this: This,
    reference: *const Reading,
    kind: u32,
    device: *const Device,
    hr: HRESULT,
) -> String {
    let hub = hub(this);
    let from = if reference.is_null() {
        "null".into()
    } else {
        trace::device(hub, reading(reference).device)
    };
    let device = trace::device(hub, device);
    format!("kind={kind:#x} device={device} reference on {from} -> {}", trace::hr(hr))
}
/// The device's reading at `time`, among those still kept.
extern "system" fn temporal_reading(
    this: This,
    time: u64,
    device: *const Device,
    out: Out,
) -> HRESULT {
    let hub = hub(this);
    let hr = reading_at(hub, time, device, out);
    trace::call("GetTemporalReading", || {
        let age = now().saturating_sub(time);
        format!("device={} age={age}us -> {}", trace::device(hub, device), trace::hr(hr))
    });
    hr
}
fn reading_at(hub: &Hub, time: u64, device: *const Device, out: Out) -> HRESULT {
    let Some(index) = hub.index(device) else {
        return fail(out, E_INVALIDARG);
    };
    let state = hub.state();
    let history = &state.slots[index].history;
    hand(out, history.iter().rev().find(|r| r.timestamp <= time))
}

static NEXT_TOKEN: AtomicU64 = AtomicU64::new(1);

fn token(out: *mut u64) -> HRESULT {
    if !out.is_null() {
        // SAFETY: checked non-null.
        unsafe { out.write(NEXT_TOKEN.fetch_add(1, Ordering::Relaxed)) };
    }
    S_OK
}

// shortcut: reading callbacks never run; the title registers none
// (it polls).
extern "system" fn register_reading(
    this: This,
    device: *const c_void,
    kind: u32,
    _threshold: f32,
    _context: *mut c_void,
    _callback: *const c_void,
    out: *mut u64,
) -> HRESULT {
    trace::call("RegisterReadingCallback", || {
        let device = trace::device(hub(this), device.cast());
        format!("kind={kind:#x} device={device} -> S_OK, never called")
    });
    tracing::warn!("input reading callbacks are never called");
    token(out)
}

/// Device callbacks run on our poll thread when a device comes or goes.
/// Enumeration reports the devices already there: blocking on the caller's
/// thread before we return (the title registers holding a lock its callback
/// takes again), asynchronous on the next poll.
extern "system" fn register_device(
    this: This,
    device: *const Device,
    kind: u32,
    status: u32,
    enumeration: u32,
    context: *mut c_void,
    callback: Option<DeviceCallback>,
    out: *mut u64,
) -> HRESULT {
    let hub = hub(this);
    trace::call("RegisterDeviceCallback", || {
        format!(
            "kind={kind:#x} status={status:#x} enumeration={enumeration} device={}{}",
            trace::device(hub, device),
            if callback.is_none() { " -> E_INVALIDARG" } else { "" }
        )
    });
    let Some(callback) = callback else {
        return E_INVALIDARG;
    };
    let registration = Registration {
        token: NEXT_TOKEN.fetch_add(1, Ordering::Relaxed),
        device: device as usize,
        kind,
        status,
        context: context as usize,
        callback,
    };
    let mut found = Vec::new();
    {
        let mut state = hub.state();
        if enumeration != 0 && status & STATUS_CONNECTED != 0 {
            let now = now();
            found = (0..DEVICES)
                .filter(|&i| state.slots[i].connected && registration.matches(&hub.devices, i))
                .map(|i| registration.event(i, now, STATUS_CONNECTED, 0))
                .collect();
        }
        tracing::info!(
            kind = format_args!("{kind:#x}"),
            enumeration,
            devices = found.len(),
            "input device callback"
        );
        state.callbacks.push(registration);
        if enumeration == ASYNC_ENUMERATION {
            state.pending.append(&mut found);
        }
    }
    if !out.is_null() {
        // SAFETY: checked non-null.
        unsafe { out.write(registration.token) };
    }
    hub.deliver(found);
    S_OK
}
/// Guide button and keyboard layout callbacks: neither ever changes here.
extern "system" fn register_other<const SLOT: usize>(
    _: This,
    _device: *const c_void,
    _context: *mut c_void,
    _callback: *const c_void,
    out: *mut u64,
) -> HRESULT {
    let name = if SLOT == 0x50 {
        "RegisterGuideButtonCallback"
    } else {
        "RegisterKeyboardLayoutCallback"
    };
    trace::call(name, String::new);
    token(out)
}

fn forget(this: This, token: u64) {
    let mut state = hub(this).state();
    state.callbacks.retain(|r| r.token != token);
    state.pending.retain(|e| e.registration.token != token);
}
extern "system" fn stop_callback(this: This, token: u64) {
    trace::call("StopCallback", String::new);
    forget(this, token);
}
/// Stops the callback, then waits up to `timeout` µs for a call of it that
/// is running; false on time-out, or from inside that callback (it cannot
/// wait for itself), as documented. Either way it is never called again.
extern "system" fn unregister_callback(this: This, token: u64, timeout: u64) -> bool {
    trace::call("UnregisterCallback", String::new);
    forget(this, token);
    let hub = hub(this);
    let me = std::thread::current().id();
    let deadline = Instant::now().checked_add(Duration::from_micros(timeout));
    let mut state = hub.state();
    loop {
        let running = state.running.iter().filter(|r| r.0 == token);
        if running.clone().any(|r| r.1 == me) {
            return false;
        }
        if running.count() == 0 {
            return true;
        }
        state = match deadline {
            None => hub.returned.wait(state).unwrap_or_else(PoisonError::into_inner),
            Some(deadline) => {
                let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                    return false;
                };
                let waited = hub.returned.wait_timeout(state, left);
                waited.unwrap_or_else(PoisonError::into_inner).0
            }
        };
    }
}

/// Dispatcher and aggregate device: no title of ours asks for them.
extern "system" fn create_dispatcher(_: This, out: Out) -> HRESULT {
    trace::call("CreateDispatcher", || "-> E_NOTIMPL".into());
    tracing::warn!("input dispatcher not implemented");
    fail(out, E_NOTIMPL)
}
extern "system" fn create_aggregate(_: This, kind: u32, out: Out) -> HRESULT {
    trace::call("CreateAggregateDevice", || format!("kind={kind:#x} -> E_NOTIMPL"));
    tracing::warn!("aggregate input device not implemented");
    fail(out, E_NOTIMPL)
}
extern "system" fn find_by_id(this: This, id: *const [u8; 32], out: Out) -> HRESULT {
    if id.is_null() || out.is_null() {
        trace::call("FindDeviceFromId", || "-> E_INVALIDARG".into());
        return fail(out, E_INVALIDARG);
    }
    // SAFETY: checked non-null; the title passes a device id.
    let id = unsafe { &*id };
    let found = hub(this).devices.iter().find(|d| d.info.id == *id);
    trace::call("FindDeviceFromId", || match found {
        Some(d) => format!("-> S_OK {}", trace::device(hub(this), d)),
        None => "-> DEVICE_NOT_FOUND".into(),
    });
    match found {
        Some(device) => {
            // SAFETY: checked non-null.
            unsafe { out.write((device as *const Device).cast()) };
            S_OK
        }
        None => fail(out, DEVICE_NOT_FOUND),
    }
}
/// Lookup by object, platform handle or platform string: our devices have
/// none of these.
extern "system" fn find_device<const SLOT: usize>(
    _: This,
    _value: *const c_void,
    out: Out,
) -> HRESULT {
    let name = match SLOT {
        0x88 => "FindDeviceFromObject",
        0x90 => "FindDeviceFromPlatformHandle",
        _ => "FindDeviceFromPlatformString",
    };
    trace::call(name, || "-> DEVICE_NOT_FOUND".into());
    fail(out, DEVICE_NOT_FOUND)
}
extern "system" fn enable_oem_device(
    _: This,
    vendor: u16,
    product: u16,
    _interface: u8,
    _collection: u8,
) -> HRESULT {
    trace::call("EnableOemDeviceSupport", || {
        format!("vendor={vendor:#x} product={product:#x} -> S_OK")
    });
    S_OK
}
/// shortcut: no focus policy; input reaches the title focused or not.
extern "system" fn set_focus_policy(_: This, policy: u32) {
    trace::call("SetFocusPolicy", || format!("policy={policy:#x}, ignored"));
}

static INPUT: Table<22> = Table([
    no_interface as *const (),        // 0x00
    add_ref as *const (),             // 0x08 AddRef
    add_ref as *const (),             // 0x10 Release
    timestamp as *const (),           // 0x18
    current_reading as *const (),     // 0x20
    next_reading as *const (),        // 0x28
    previous_reading as *const (),    // 0x30
    temporal_reading as *const (),    // 0x38
    register_reading as *const (),    // 0x40
    register_device as *const (),     // 0x48
    register_other::<0x50> as *const (), // 0x50 guide button
    register_other::<0x58> as *const (), // 0x58 keyboard layout
    stop_callback as *const (),       // 0x60
    unregister_callback as *const (), // 0x68
    create_dispatcher as *const (),   // 0x70
    create_aggregate as *const (),    // 0x78
    find_by_id as *const (),          // 0x80
    find_device::<0x88> as *const (), // 0x88 by object
    find_device::<0x90> as *const (), // 0x90 by platform handle
    find_device::<0x98> as *const (), // 0x98 by platform string
    enable_oem_device as *const (),   // 0xa0
    set_focus_policy as *const (),    // 0xa8
]);

extern "system" fn device_info(this: *const Device) -> *const DeviceInfo {
    // SAFETY: one of our devices.
    trace::call("GetDeviceInfo", || trace::device(unsafe { (*this).hub() }, this));
    // SAFETY: one of our devices.
    unsafe { &(*this).info }
}
extern "system" fn device_status(this: *const Device) -> u32 {
    // SAFETY: one of our devices.
    let device = unsafe { &*this };
    let status = if device.hub().state().slots[device.index].connected {
        STATUS_CONNECTED
    } else {
        0
    };
    trace::call("GetDeviceStatus", || {
        format!("{} -> {status:#x}", trace::device(device.hub(), this))
    });
    status
}
// shortcut: trigger motors are dropped (XInput has none). The host API that
// drives them without a redistributable is Windows.Gaming.Input (WinRT
// `Gamepad.Vibration`), which needs WinRT bindings this crate lacks outside
// diagnostics builds; the title sends trigger levels in slot 0x50.
extern "system" fn set_rumble(this: *const Device, params: *const [f32; 4]) {
    // SAFETY: one of our devices.
    let device = unsafe { &*this };
    trace::call("SetRumbleState", || trace::device(device.hub(), this));
    let one_pad = device.hub().one_pad;
    if device.index >= PADS && !(one_pad && device.index == FALLBACK) {
        return;
    }
    let [low, high, ..] = if params.is_null() {
        [0.0; 4]
    } else {
        // SAFETY: checked non-null; four motor levels.
        unsafe { *params }
    };
    let speed = |level: f32| (level.clamp(0.0, 1.0) * f32::from(u16::MAX)) as u16;
    let mut source = lock(&device.hub().source);
    if one_pad {
        // The one pad is every host pad.
        for slot in 0..PADS {
            if source.pad(slot).is_some() {
                source.rumble(slot, speed(low), speed(high));
            }
        }
    } else {
        source.rumble(device.index, speed(low), speed(high));
    }
}
extern "system" fn unsupported<const SLOT: usize>(_: *const c_void) -> HRESULT {
    trace::call("device slot", || format!("{SLOT:#x} -> E_NOTIMPL"));
    tracing::warn!(
        slot = format_args!("{SLOT:#x}"),
        "input device method not implemented"
    );
    E_NOTIMPL
}

static DEVICE: Table<21> = Table([
    no_interface as *const (),        // 0x00
    add_ref as *const (),             // 0x08 AddRef
    add_ref as *const (),             // 0x10 Release
    device_info as *const (),         // 0x18
    device_status as *const (),       // 0x20
    unsupported::<0x28> as *const (), // battery
    unsupported::<0x30> as *const (), // force feedback
    unsupported::<0x38> as *const (), //
    unsupported::<0x40> as *const (), //
    unsupported::<0x48> as *const (), // haptics
    set_rumble as *const (),          // 0x50
    unsupported::<0x58> as *const (), // input synchronization
    unsupported::<0x60> as *const (), //
    unsupported::<0x68> as *const (), // power off
    unsupported::<0x70> as *const (), // raw device access
    unsupported::<0x78> as *const (), //
    unsupported::<0x80> as *const (), //
    unsupported::<0x88> as *const (), //
    unsupported::<0x90> as *const (), //
    unsupported::<0x98> as *const (), //
    unsupported::<0xa0> as *const (), //
]);

fn reading<'a>(this: *const Reading) -> &'a Reading {
    // SAFETY: a reading we handed out and the title still holds.
    unsafe { &*this }
}
extern "system" fn reading_add_ref(this: *const Reading) -> u32 {
    reading(this).refs.fetch_add(1, Ordering::Relaxed) + 1
}
extern "system" fn reading_release(this: *const Reading) -> u32 {
    let left = reading(this).refs.fetch_sub(1, Ordering::AcqRel) - 1;
    if left == 0 {
        // SAFETY: the last reference is gone; `Ref::new` boxed it.
        drop(unsafe { Box::from_raw(this.cast_mut()) });
    }
    left
}
extern "system" fn input_kind(this: *const Reading) -> u32 {
    let kind = reading(this).kind();
    trace::call("reading GetInputKind", || format!("-> {kind:#x}"));
    kind
}
extern "system" fn sequence_number(this: *const Reading, kind: u32) -> u64 {
    let reading = reading(this);
    let sequence = if reading.kind() & kind != 0 {
        reading.sequence
    } else {
        0
    };
    trace::call("reading GetSequenceNumber", || {
        let zero = if sequence == 0 { " -> 0" } else { "" };
        format!("kind={kind:#x} of {:#x}{zero}", reading.kind())
    });
    sequence
}
extern "system" fn reading_timestamp(this: *const Reading) -> u64 {
    trace::call("reading GetTimestamp", String::new);
    reading(this).timestamp
}
extern "system" fn reading_device(this: *const Reading, out: *mut *const Device) {
    trace::call("reading GetDevice", String::new);
    if !out.is_null() {
        // SAFETY: checked non-null; devices need no reference.
        unsafe { out.write(reading(this).device) };
    }
}
extern "system" fn key_count(this: *const Reading) -> u32 {
    let count = match &reading(this).value {
        Value::Keys(keys) => keys.len() as u32,
        Value::Pad(_) => 0,
    };
    trace::call("reading GetKeyCount", || format!("-> {count}"));
    count
}
extern "system" fn key_state(this: *const Reading, count: u32, out: *mut KeyState) -> u32 {
    let Value::Keys(keys) = &reading(this).value else {
        trace::call("reading GetKeyState", || "on a pad reading -> 0".into());
        return 0;
    };
    if out.is_null() {
        return 0;
    }
    let n = keys.len().min(count as usize);
    trace::call("reading GetKeyState", || format!("room {count} -> {n}"));
    trace::keys(reading(this), &keys[..n]);
    // SAFETY: the title passes room for `count` keys.
    unsafe { std::ptr::copy_nonoverlapping(keys.as_ptr(), out, n) };
    n as u32
}
extern "system" fn gamepad_state(this: *const Reading, out: *mut PadState) -> bool {
    let reading = reading(this);
    match &reading.value {
        Value::Pad(state) if !out.is_null() => {
            trace::call("reading GetGamepadState", || "-> true".into());
            trace::pad(reading, state);
            // SAFETY: checked non-null.
            unsafe { out.write(*state) };
            true
        }
        _ => {
            trace::call("reading GetGamepadState", || {
                format!("on kind {:#x} -> false", reading.kind())
            });
            false
        }
    }
}
/// Kinds our devices do not have: no count, no state.
extern "system" fn nothing<const SLOT: usize>(this: *const Reading) -> usize {
    trace::call("reading slot", || {
        let name = match SLOT {
            0x38 => "raw report",
            0x40 => "controller axis count",
            0x48 => "controller axis state",
            0x50 => "controller button count",
            0x58 => "controller button state",
            0x60 => "controller switch count",
            0x68 => "controller switch state",
            0x80 => "mouse state",
            0x88 => "touch count",
            0x90 => "touch state",
            0x98 => "motion state",
            0xa0 => "arcade stick state",
            0xa8 => "flight stick state",
            0xb8 => "racing wheel state",
            0xc0 => "UI navigation state",
            _ => "?",
        };
        format!("{SLOT:#x} ({name}) on kind {:#x} -> 0, not implemented", reading(this).kind())
    });
    0
}

static READING: Table<25> = Table([
    no_interface as *const (),      // 0x00
    reading_add_ref as *const (),   // 0x08
    reading_release as *const (),   // 0x10
    input_kind as *const (),        // 0x18
    sequence_number as *const (),   // 0x20
    reading_timestamp as *const (), // 0x28
    reading_device as *const (),    // 0x30
    nothing::<0x38> as *const (), // 0x38 raw report
    nothing::<0x40> as *const (), // 0x40 controller axes, buttons, switches
    nothing::<0x48> as *const (), // 0x48
    nothing::<0x50> as *const (), // 0x50
    nothing::<0x58> as *const (), // 0x58
    nothing::<0x60> as *const (), // 0x60
    nothing::<0x68> as *const (), // 0x68
    key_count as *const (),         // 0x70
    key_state as *const (),         // 0x78
    nothing::<0x80> as *const (), // 0x80 mouse
    nothing::<0x88> as *const (), // 0x88 touch
    nothing::<0x90> as *const (), // 0x90
    nothing::<0x98> as *const (), // 0x98 motion
    nothing::<0xa0> as *const (), // 0xa0 arcade stick
    nothing::<0xa8> as *const (), // 0xa8 flight stick
    gamepad_state as *const (),     // 0xb0
    nothing::<0xb8> as *const (), // 0xb8 racing wheel
    nothing::<0xc0> as *const (), // 0xc0 UI navigation
]);

pub(crate) fn module() -> HleModule {
    HleModule {
        name: "gameinput",
        dlls: &["gameinput.dll"],
        // Titles import it by ordinal only.
        exports: vec![HleExport {
            name: "#1",
            address: GameInputCreate as *const () as usize,
        }],
    }
}

/// Input trace (`VICTORY_INPUT_TRACE=1`, off by default): once a second an
/// INFO line of every input method the title called in that second (with
/// the kinds and devices it asked for and what we answered, unimplemented
/// slots included), and a line of what each device's readings handed out
/// held. `t` is the input clock (seconds since input started, the scripted
/// keys' start too), so a `VICTORY_KEYS` window lines up with it. Off, the
/// cost is one flag check per call.
mod trace {
    use std::collections::BTreeMap;
    use std::fmt::Write as _;
    use std::sync::OnceLock;

    use super::*;

    const EVERY: Duration = Duration::from_secs(1);

    #[inline]
    pub(super) fn on() -> bool {
        static ON: OnceLock<bool> = OnceLock::new();
        *ON.get_or_init(|| std::env::var_os("VICTORY_INPUT_TRACE").is_some_and(|v| v == "1"))
    }

    /// What the title got from one device's readings this second.
    struct Seen {
        /// Readings handed out (current, next, previous, temporal).
        handed: u32,
        sequences: Option<(u64, u64)>,
        /// Oldest reading handed out, by its age then (µs).
        oldest_age: u64,
        pad_reads: u32,
        /// Gamepad states with a stick or trigger off rest.
        moved_reads: u32,
        last_pad: Option<PadState>,
        key_reads: u32,
        last_keys: Vec<u8>,
    }

    const UNSEEN: Seen = Seen {
        handed: 0,
        sequences: None,
        oldest_age: 0,
        pad_reads: 0,
        moved_reads: 0,
        last_pad: None,
        key_reads: 0,
        last_keys: Vec::new(),
    };

    struct Tally {
        calls: BTreeMap<String, u64>,
        devices: [Seen; DEVICES],
        since: Option<Instant>,
    }

    static TALLY: Mutex<Tally> = Mutex::new(Tally {
        calls: BTreeMap::new(),
        devices: [UNSEEN; DEVICES],
        since: None,
    });

    /// The title called `name`; `detail` says with what and what it got.
    #[inline]
    pub(super) fn call(name: &'static str, detail: impl FnOnce() -> String) {
        if on() {
            let detail = detail();
            let key = if detail.is_empty() {
                name.to_owned()
            } else {
                format!("{name} {detail}")
            };
            *lock(&TALLY).calls.entry(key).or_default() += 1;
        }
    }

    fn seen(reading: &Reading, f: impl FnOnce(&mut Seen)) {
        // SAFETY: readings point at one of the hub's devices.
        let index = unsafe { (*reading.device).index };
        f(&mut lock(&TALLY).devices[index]);
    }

    /// A reference to `reading` goes to the title.
    pub(super) fn handed(reading: &Reading) {
        if !on() {
            return;
        }
        let age = now().saturating_sub(reading.timestamp);
        seen(reading, |s| {
            s.handed += 1;
            let (low, high) = s.sequences.unwrap_or((reading.sequence, reading.sequence));
            s.sequences = Some((low.min(reading.sequence), high.max(reading.sequence)));
            s.oldest_age = s.oldest_age.max(age);
        });
    }

    /// The title read `reading`'s gamepad state.
    pub(super) fn pad(reading: &Reading, state: &PadState) {
        if !on() {
            return;
        }
        let moved = [
            state.left_trigger,
            state.right_trigger,
            state.left_x,
            state.left_y,
            state.right_x,
            state.right_y,
        ]
        .iter()
        .any(|v| *v != 0.0);
        seen(reading, |s| {
            s.pad_reads += 1;
            s.moved_reads += u32::from(moved);
            s.last_pad = Some(*state);
        });
    }

    /// The title read `reading`'s keys.
    pub(super) fn keys(reading: &Reading, keys: &[KeyState]) {
        if on() {
            seen(reading, |s| {
                s.key_reads += 1;
                s.last_keys = keys.iter().map(|k| k.virtual_key).collect();
            });
        }
    }

    pub(super) fn device(hub: &Hub, device: *const Device) -> String {
        if device.is_null() {
            return "any".into();
        }
        match hub.index(device) {
            Some(i) => name(i).into(),
            None => format!("unknown {device:p}"),
        }
    }

    fn name(index: usize) -> &'static str {
        ["pad0", "pad1", "pad2", "pad3", "stand-in", "keyboard"][index]
    }

    pub(super) fn hr(hr: HRESULT) -> String {
        match hr {
            S_OK => "S_OK".into(),
            E_NOTIMPL => "E_NOTIMPL".into(),
            E_INVALIDARG => "E_INVALIDARG".into(),
            E_NOINTERFACE => "E_NOINTERFACE".into(),
            DEVICE_DISCONNECTED => "DEVICE_DISCONNECTED".into(),
            DEVICE_NOT_FOUND => "DEVICE_NOT_FOUND".into(),
            READING_NOT_FOUND => "READING_NOT_FOUND".into(),
            REFERENCE_TOO_OLD => "REFERENCE_TOO_OLD".into(),
            other => format!("{:#x}", other as u32),
        }
    }

    fn pad_text(p: &PadState) -> String {
        format!(
            "buttons={:#x} lt={:.2} rt={:.2} lx={:.2} ly={:.2} rx={:.2} ry={:.2}",
            p.buttons, p.left_trigger, p.right_trigger, p.left_x, p.left_y, p.right_x, p.right_y
        )
    }

    fn keys_text(keys: &[u8]) -> String {
        let named = keys.iter().map(|&vk| {
            if vk.is_ascii_alphanumeric() {
                (vk as char).to_string()
            } else {
                format!("{vk:#04x}")
            }
        });
        format!("[{}]", named.collect::<Vec<_>>().join(" "))
    }

    fn seconds(micros: u64) -> f64 {
        micros as f64 / 1e6
    }

    /// From the poll thread: the second's lines, once a second.
    pub(super) fn flush(hub: &Hub) {
        if !on() {
            return;
        }
        let (calls, devices) = {
            let mut tally = lock(&TALLY);
            let since = *tally.since.get_or_insert_with(Instant::now);
            if since.elapsed() < EVERY {
                return;
            }
            tally.since = Some(Instant::now());
            (
                std::mem::take(&mut tally.calls),
                std::mem::replace(&mut tally.devices, [UNSEEN; DEVICES]),
            )
        };
        let t = seconds(now());
        let mut text = String::new();
        for (call, count) in &calls {
            let _ = write!(
                text,
                "{}{call} x{count}",
                if text.is_empty() { "" } else { "; " }
            );
        }
        if text.is_empty() {
            text.push_str("none");
        }
        tracing::info!(t = format_args!("{t:.1}"), calls = %text, "input trace calls");

        let mut text = String::new();
        for (index, s) in devices.iter().enumerate() {
            if s.handed == 0 && s.pad_reads == 0 && s.key_reads == 0 {
                continue;
            }
            let _ = write!(
                text,
                "{}{}: handed {}",
                if text.is_empty() { "" } else { "; " },
                name(index),
                s.handed
            );
            if let Some((low, high)) = s.sequences {
                let _ = write!(
                    text,
                    " seq {low}..{high} oldest age {:.2}s",
                    seconds(s.oldest_age)
                );
            }
            if s.pad_reads > 0 {
                let _ = write!(
                    text,
                    ", gamepad state x{} (off rest x{})",
                    s.pad_reads, s.moved_reads
                );
            }
            if let Some(p) = &s.last_pad {
                let _ = write!(text, " last {}", pad_text(p));
            }
            if s.key_reads > 0 {
                let _ = write!(
                    text,
                    ", key state x{} last {}",
                    s.key_reads,
                    keys_text(&s.last_keys)
                );
            }
        }
        if text.is_empty() {
            text.push_str("none");
        }
        // What the devices hold now, handed out or not.
        let mut held = String::new();
        {
            let state = hub.state();
            for (index, slot) in state.slots.iter().enumerate() {
                let Some(r) = slot.history.back().filter(|_| slot.connected) else {
                    continue;
                };
                let value = match &r.value {
                    Value::Pad(p) => pad_text(p),
                    Value::Keys(k) => {
                        keys_text(&k.iter().map(|k| k.virtual_key).collect::<Vec<_>>())
                    }
                };
                let _ = write!(
                    held,
                    "{}{}: seq {} at {:.2}s {value}",
                    if held.is_empty() { "" } else { "; " },
                    name(index),
                    r.sequence,
                    seconds(r.timestamp)
                );
            }
        }
        tracing::info!(
            t = format_args!("{t:.1}"),
            handed = %text,
            held = %held,
            "input trace devices"
        );
    }
}

/// Host input: XInput pads, the keyboard while our process has focus.
/// When a pad counts as played (C3PADSWITCH): a button newly pressed, or a
/// stick or trigger pushed past [`PUSHED`] for [`PUSHED_FOR`]. A pad lying
/// by (the user's DualShock 4 in the `play` run turned the prompts to the
/// pad's eleven times while the keys were played, seven in two seconds in a
/// store) takes the prompts from the keys no more for a small change.
const PUSHED: f32 = 0.5;
const PUSHED_FOR: Duration = Duration::from_millis(100);

/// One pad's play, read at each poll.
#[derive(Default)]
struct PadUse {
    last: Option<PadState>,
    /// Since when a stick or trigger has been past [`PUSHED`].
    pushed_since: Option<Duration>,
}

impl PadUse {
    /// The pad's state `now` at time `at`: what made it count as played
    /// (the field and its value), if it did.
    fn step(&mut self, now: PadState, at: Duration) -> Option<String> {
        let before = self.last.replace(now);
        let pressed = before.map_or(0, |b| now.buttons & !b.buttons);
        let axes = [
            ("left_x", now.left_x),
            ("left_y", now.left_y),
            ("right_x", now.right_x),
            ("right_y", now.right_y),
            ("left_trigger", now.left_trigger),
            ("right_trigger", now.right_trigger),
        ];
        let far = axes.iter().copied().find(|(_, v)| v.abs() > PUSHED);
        let since = match far {
            Some(_) => *self.pushed_since.get_or_insert(at),
            None => {
                self.pushed_since = None;
                at
            }
        };
        if before.is_none() {
            // The first reading (a pad connected) is no play.
            return None;
        }
        if pressed != 0 {
            return Some(format!("buttons {pressed:#x} pressed"));
        }
        match far {
            Some((name, v)) if at.saturating_sub(since) >= PUSHED_FOR => {
                Some(format!("{name} {v:.2} for {} ms", at.saturating_sub(since).as_millis()))
            }
            _ => None,
        }
    }
}

#[cfg(windows)]
mod host {
    use std::time::{Duration, Instant};

    use larp_loader::game_window::{self, Front};
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, MAPVK_VK_TO_VSC_EX, MapVirtualKeyW, VK_ESCAPE,
    };
    use windows_sys::Win32::UI::Input::XboxController::{
        XINPUT_GAMEPAD, XINPUT_GAMEPAD_A, XINPUT_GAMEPAD_B, XINPUT_GAMEPAD_BACK,
        XINPUT_GAMEPAD_DPAD_DOWN, XINPUT_GAMEPAD_DPAD_LEFT, XINPUT_GAMEPAD_DPAD_RIGHT,
        XINPUT_GAMEPAD_DPAD_UP, XINPUT_GAMEPAD_LEFT_SHOULDER, XINPUT_GAMEPAD_LEFT_THUMB,
        XINPUT_GAMEPAD_RIGHT_SHOULDER, XINPUT_GAMEPAD_RIGHT_THUMB, XINPUT_GAMEPAD_START,
        XINPUT_GAMEPAD_X, XINPUT_GAMEPAD_Y, XINPUT_STATE, XINPUT_VIBRATION, XInputGetState,
        XInputSetState,
    };

    use super::*;

    /// Asking XInput about an empty slot is slow; look again this often.
    const EMPTY_SLOT_RECHECK: Duration = Duration::from_secs(1);

    const BUTTONS: [(u16, u32); 14] = [
        (XINPUT_GAMEPAD_START, MENU),
        (XINPUT_GAMEPAD_BACK, VIEW),
        (XINPUT_GAMEPAD_A, A),
        (XINPUT_GAMEPAD_B, B),
        (XINPUT_GAMEPAD_X, X),
        (XINPUT_GAMEPAD_Y, Y),
        (XINPUT_GAMEPAD_DPAD_UP, UP),
        (XINPUT_GAMEPAD_DPAD_DOWN, DOWN),
        (XINPUT_GAMEPAD_DPAD_LEFT, LEFT),
        (XINPUT_GAMEPAD_DPAD_RIGHT, RIGHT),
        (XINPUT_GAMEPAD_LEFT_SHOULDER, LEFT_SHOULDER),
        (XINPUT_GAMEPAD_RIGHT_SHOULDER, RIGHT_SHOULDER),
        (XINPUT_GAMEPAD_LEFT_THUMB, LEFT_STICK),
        (XINPUT_GAMEPAD_RIGHT_THUMB, RIGHT_STICK),
    ];

    /// The Xbox button's bit, which only [`get_state_ex`] reports.
    const XINPUT_GAMEPAD_GUIDE: u16 = 0x0400;

    /// Raw values, no dead zone: titles apply their own. The Xbox button
    /// becomes [`GUIDE`], ours only.
    pub(super) fn convert(pad: &XINPUT_GAMEPAD) -> PadState {
        let stick = |v: i16| (f32::from(v) / 32767.0).max(-1.0);
        let guide = if pad.wButtons & XINPUT_GAMEPAD_GUIDE != 0 {
            GUIDE
        } else {
            0
        };
        PadState {
            buttons: BUTTONS
                .iter()
                .filter(|(host, _)| pad.wButtons & host != 0)
                .fold(guide, |all, (_, bit)| all | bit),
            left_trigger: f32::from(pad.bLeftTrigger) / 255.0,
            right_trigger: f32::from(pad.bRightTrigger) / 255.0,
            left_x: stick(pad.sThumbLX),
            left_y: stick(pad.sThumbLY),
            right_x: stick(pad.sThumbRX),
            right_y: stick(pad.sThumbRY),
        }
    }

    #[derive(Default)]
    pub(super) struct Host {
        empty_until: [Option<Instant>; PADS],
        /// Which device is played with: the pads or the keyboard and mouse.
        in_use: super::super::keyboard::InUse,
        was_pad: bool,
        /// [`SCRIPT_PAD`] was held at the last poll.
        pad_asked: bool,
        /// C3PADSWITCH: each pad's play, and what made a pad count last.
        pad_use: [super::PadUse; PADS],
        pad_cause: Option<(usize, String)>,
        /// The slot's pad is a Sony pad read over HID (rumble goes there).
        sony_in: [bool; PADS],
        /// What drove the slot at the last poll (logged when it changes).
        source: [Option<&'static str>; PADS],
        /// Esc held to stop a benchmark.
        esc: EscHold,
        /// The game's window while it is the one in front, else 0: as this
        /// poll's [`Source::keys`] was told.
        game: usize,
        other: OtherInFront,
    }

    /// Spells of [`OtherInFront`] said; after them each hundredth.
    const SPELLS_SAID: u32 = 20;

    /// A window of larp's that is not the game's in front (the console larp
    /// was started in): the spells of it, numbered in their lines, so that a
    /// run shows the input kept from such a window
    /// (docs/topics/controls.md "The game's window").
    #[derive(Default)]
    struct OtherInFront {
        spells: u32,
        /// The spell now: since when, and its polls.
        now: Option<(Instant, u32)>,
    }

    impl OtherInFront {
        fn step(&mut self, front: Front, now: Instant) {
            match (front, self.now) {
                (Front::Other(hwnd), None) => {
                    self.spells += 1;
                    self.now = Some((now, 1));
                    if self.said() {
                        tracing::info!(
                            hwnd = format_args!("{:#x}", hwnd as usize),
                            class = %game_window::class_of(hwnd),
                            spell = self.spells,
                            "input: a window of larp's that is not the game's is in front: it gets no keys, no mouse look and no hold"
                        );
                    }
                }
                (Front::Other(_), Some((since, polls))) => self.now = Some((since, polls + 1)),
                (_, Some((since, polls))) => {
                    self.now = None;
                    if self.said() {
                        tracing::info!(
                            spell = self.spells,
                            ms = now.duration_since(since).as_millis() as u64,
                            polls,
                            "input: the window of larp's that is not the game's is no longer in front"
                        );
                    }
                }
                (_, None) => {}
            }
        }

        fn said(&self) -> bool {
            self.spells <= SPELLS_SAID || self.spells.is_multiple_of(100)
        }
    }

    impl Host {
        /// XInput's pad in `slot`, as the title's pad reads.
        fn xinput(&mut self, slot: usize) -> Option<PadState> {
            if self.empty_until[slot].is_some_and(|until| Instant::now() < until) {
                return None;
            }
            let mut ex = StateEx::default();
            let out = (&raw mut ex).cast::<XINPUT_STATE>();
            // SAFETY: room for the state and the reserved dword after it.
            let failed = unsafe {
                match get_state_ex() {
                    Some(get) => get(slot as u32, out),
                    None => XInputGetState(slot as u32, out),
                }
            };
            if failed != 0 {
                self.empty_until[slot] = Some(Instant::now() + EMPTY_SLOT_RECHECK);
                return None;
            }
            self.empty_until[slot] = None;
            Some(convert(&ex.state.Gamepad))
        }
    }

    type GetState = unsafe extern "system" fn(u32, *mut XINPUT_STATE) -> u32;

    /// `XInputGetState` with the Xbox button: xinput1_4.dll's ordinal 100
    /// (`XInputGetStateEx`, not in the headers). The documented call leaves
    /// that button out. `None` where the DLL has no such ordinal.
    fn get_state_ex() -> Option<GetState> {
        static EX: LazyLock<Option<GetState>> = LazyLock::new(|| {
            use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
            // SAFETY: a system DLL (we import XInputGetState from it), loaded
            // for the process' life; ordinal 100 has XInputGetState's
            // signature.
            let ex = unsafe {
                let module = LoadLibraryW(windows_sys::core::w!("xinput1_4.dll"));
                if module.is_null() {
                    return None;
                }
                let f = GetProcAddress(module, 100 as windows_sys::core::PCSTR)?;
                std::mem::transmute::<unsafe extern "system" fn() -> isize, GetState>(f)
            };
            tracing::info!("mod menu: the Xbox button is read (XInputGetStateEx)");
            Some(ex)
        });
        *EX
    }

    /// A state with room past `XINPUT_STATE`: some builds of the call write a
    /// reserved dword after the pad.
    #[repr(C)]
    #[derive(Default)]
    struct StateEx {
        state: XINPUT_STATE,
        reserved: u32,
    }

    impl Source for Host {
        fn pad(&mut self, slot: usize) -> Option<PadState> {
            // XInput's pad in the slot, else a Sony pad read over HID
            // (`sony`): the first fills the first slot XInput leaves empty.
            sony::start();
            let xinput = self.xinput(slot);
            self.sony_in[slot] = xinput.is_none();
            let sony = if xinput.is_none() { sony::pad(slot) } else { None };
            // Which drives the slot, logged when it changes (a tool such as
            // DS4Windows adds an XInput pad, which then wins over the Sony one).
            let source = match (&xinput, &sony) {
                (Some(_), _) => Some("xinput"),
                (None, Some(_)) => Some("playstation over HID"),
                _ => None,
            };
            if self.source[slot] != source {
                self.source[slot] = source;
                tracing::info!(slot, source = source.unwrap_or("none"), sony_seen = ?sony::seen(), "pad slot: driven by");
            }
            let now_pad = xinput.or(sony)?;
            // Played: a button newly pressed, or a stick or trigger held
            // far (C3PADSWITCH, [`super::PadUse`]).
            static START: LazyLock<Instant> = LazyLock::new(Instant::now);
            if let Some(cause) = self.pad_use[slot].step(now_pad, START.elapsed()) {
                self.in_use.pad_used(Instant::now());
                self.pad_cause = Some((slot, cause));
            }
            #[allow(unused_mut)]
            let mut pad = now_pad;
            // The scripted keys (`VICTORY_KEYS`) also drive the first pad,
            // buttons, sticks and triggers, by the stand-in pad's table: with
            // a real pad connected the stand-in is not there, and a title
            // that listens to the pad (the title's start screen) saw nothing.
            if slot == 0 {
                let mut script = scripted();
                if script.contains(&SCRIPT_KEYS) {
                    script.clear();
                }
                let keys: Vec<KeyState> = script
                    .into_iter()
                    .filter(|&vk| vk != SCRIPT_PAD)
                    .map(|vk| KeyState {
                        virtual_key: vk,
                        ..Default::default()
                    })
                    .collect();
                pad = merged(pad, fallback(&keys));
                #[cfg(feature = "monitors")] // C3LIVE
                if let Some(live) = super::live::pad() {
                    pad = merged(pad, live);
                }
            }
            Some(pad)
        }

        fn keys(&mut self) -> Vec<KeyState> {
            // What is in front is asked once a poll: the keys here and the
            // hold on the mouse after them (`stand_in`) go by one answer.
            let front = game_window::front();
            self.other.step(front, Instant::now());
            self.game = if let Front::Game(hwnd) = front { hwnd as usize } else { 0 };
            let focused = self.game != 0;
            // A benchmark holds the input: no key at all (the scripted ones
            // neither), only Esc held 2 s with our window in front, which
            // asks the benchmark to stop.
            if blocking() {
                // SAFETY: a plain query.
                let esc = focused && unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE)) } < 0;
                if self.esc.step(esc, Instant::now()) {
                    tracing::info!("benchmark: Esc held 2 s with the game in front: stop asked");
                    crate::modules::vinput::glue::benchrun::request_abort();
                }
                return Vec::new();
            }
            self.esc.step(false, Instant::now());
            let mut down = scripted();
            down.retain(|&vk| vk != SCRIPT_PAD && vk != SCRIPT_KEYS);
            #[cfg(feature = "monitors")] // C3LIVE: as a keyboard's own.
            down.extend(super::live::keys().into_iter().filter(|vk| !down.contains(vk)).collect::<Vec<u8>>());
            if focused {
                // Left/right modifier keys only, as devices report them; no
                // mouse buttons (below 0x08).
                let held: Vec<u8> = (0x08..=0xFE_u8)
                    .filter(|vk| !(0x10..=0x12).contains(vk) && !down.contains(vk))
                    // SAFETY: plain queries.
                    .filter(|&vk| unsafe { GetAsyncKeyState(i32::from(vk)) } < 0)
                    .collect();
                down.extend(held);
            }
            down.into_iter()
                .map(key_state)
                .collect()
        }

        fn stand_in(&mut self, keys: &[KeyState]) -> Option<PadState> {
            let mut script = scripted();
            // `Pad`: as if a pad were played with, the keys again after it.
            let pad_asked = script.contains(&SCRIPT_PAD);
            script.retain(|&vk| vk != SCRIPT_PAD);
            // `Keys`: a keyboard's keys and nothing else, as a player's are.
            if script.contains(&SCRIPT_KEYS) {
                script.clear();
            }
            let pad_over = std::mem::replace(&mut self.pad_asked, pad_asked) && !pad_asked;
            let has = |vk: u8| script.contains(&vk);
            let key = pad_over || keys.iter().any(|k| !has(k.virtual_key));
            let script_keys: Vec<KeyState> =
                script.iter().map(|&vk| KeyState { virtual_key: vk, ..Default::default() }).collect();
            larp_controls::poll();
            let now = Instant::now();
            if pad_asked {
                self.in_use.pad_used(now);
                self.pad_cause = Some((0, "VICTORY_KEYS".to_owned()));
            }
            #[cfg(feature = "monitors")] // C3LIVE: a pad is played with while one is held.
            let live = super::live::pad();
            #[cfg(feature = "monitors")]
            if live.is_some() {
                self.in_use.pad_used(now);
                self.pad_cause = Some((0, "live".to_owned()));
            }
            let pad = self.in_use.step(key, larp_controls::mouse::take_used(), now);
            self.in_use.log(std::mem::replace(&mut self.was_pad, pad), self.pad_cause.as_ref(), now);
            larp_controls::set_ds4(super::super::keyboard::ds4(sony::seen().is_some()));
            larp_controls::set_pad_in_use(pad);
            // The cursor is held in the title's window only while the mouse is
            // the game's: the window in front, no benchmark, no menu of ours or
            // the title's up.
            let hold = self.game != 0
                && !blocking()
                && !crate::modules::vinput::glue::menu::open()
                && !larp_controls::cursor_wanted();
            larp_controls::mouse::hold(hold.then_some(self.game as HWND));
            let pad = fallback(&script_keys);
            #[cfg(feature = "monitors")]
            let pad = live.map_or(pad, |live| merged(pad, live));
            Some(pad)
        }

        fn rumble(&mut self, slot: usize, low: u16, high: u16) {
            // The menu's RUMBLE (`VICTORY_RUMBLE`), for every kind of pad.
            let percent = super::rumble_percent_now();
            let (low, high) = (super::scaled(low, percent), super::scaled(high, percent));
            if self.sony_in.get(slot).copied().unwrap_or(false) {
                sony::rumble(slot, low, high);
                return;
            }
            let speeds = XINPUT_VIBRATION {
                wLeftMotorSpeed: low,
                wRightMotorSpeed: high,
            };
            // SAFETY: a valid vibration; an empty slot just fails.
            unsafe { XInputSetState(slot as u32, &speeds) };
        }
    }

    /// Key `vk` held down. No characters (code point 0): the title reads
    /// scan codes and virtual keys only.
    pub(super) fn key_state(vk: u8) -> KeyState {
        // SAFETY: plain query.
        let mut scan_code = unsafe { MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_VSC_EX) };
        // Windows gives the arrows and the six keys above them the numpad's scan codes, without
        // the 0xE0 their keyboards send; the title takes them for numpad keys then (its
        // `0x43a1f60`), so the phone's home screen did not move by the arrows (run c3spot4).
        if matches!(vk, 0x21..=0x28 | 0x2D | 0x2E) {
            scan_code |= 0xE000;
        }
        KeyState { scan_code, virtual_key: vk, ..Default::default() }
    }

    /// No key: [`scripted`]'s `Pad`.
    const SCRIPT_PAD: u8 = 0xFF;
    /// No key either: [`scripted`]'s `Keys`.
    const SCRIPT_KEYS: u8 = 0xFE;

    /// A key's name in `VICTORY_KEYS`.
    pub(super) fn script_key(name: &str) -> Option<u8> {
        Some(match name.trim() {
            "Enter" => 0x0D,
            "Esc" => 0x1B,
            "Tab" => 0x09,
            "Back" => 0x08,
            "Up" => 0x26,
            "Down" => 0x28,
            "Left" => 0x25,
            "Right" => 0x27,
            "Pad" => SCRIPT_PAD,
            "Keys" => SCRIPT_KEYS,
            // F1 to F12 (F6 the settings menu).
            k if k.len() >= 2 && k.starts_with(['F', 'f']) && k[1..].parse::<u8>().is_ok_and(|n| (1..=12).contains(&n)) => {
                0x6F + k[1..].parse::<u8>().unwrap_or(1)
            }
            // C3FPV: any other by its virtual key (`0xDB`).
            k if k.starts_with("0x") => u8::from_str_radix(&k[2..], 16).ok()?,
            k if k.len() == 1 && k.as_bytes()[0].is_ascii_alphanumeric() => {
                k.as_bytes()[0].to_ascii_uppercase()
            }
            _ => return None,
        })
    }

    /// `VICTORY_KEYS=@<file>` (C3MENU3): the keys come from lines added to the file while the game runs, so whoever
    /// drives the run looks first and presses then. A line is a key and how long it is held (`F10`, `W 2000`; 200 ms
    /// without), or the F10 menu's pointer, in parts of the picture (`mouse 0.5 0.4 left`, `mouse 0.5 0.4`, `mouse off`)
    /// and its wheel (`wheel 3`).
    fn live(path: &str) -> Vec<u8> {
        struct Live {
            read: usize,
            look: Instant,
            held: Vec<(Instant, u8)>,
        }
        static LIVE: Mutex<Option<Live>> = Mutex::new(None);
        let now = Instant::now();
        let mut live = LIVE.lock().unwrap_or_else(PoisonError::into_inner);
        let live = live.get_or_insert(Live { read: 0, look: now, held: Vec::new() });
        if now >= live.look {
            live.look = now + Duration::from_millis(50);
            let text = std::fs::read_to_string(path).unwrap_or_default();
            let new = text.get(live.read..).unwrap_or_default();
            let whole = new.rfind('\n').map_or(0, |end| end + 1);
            for line in new[..whole].lines() {
                tracing::info!("VICTORY_KEYS: {line}");
                let mut words = line.split_whitespace();
                let Some(first) = words.next() else { continue };
                if matches!(first, "mouse" | "wheel") {
                    crate::settings::script_pointer(first, words);
                } else if let Some(vk) = script_key(first) {
                    let ms = words.next().and_then(|w| w.parse().ok()).unwrap_or(200);
                    live.held.push((now + Duration::from_millis(ms), vk));
                }
            }
            live.read += whole;
        }
        live.held.retain(|&(until, _)| now < until);
        live.held.iter().map(|&(_, vk)| vk).collect()
    }

    /// Debugging aid: `VICTORY_KEYS=<seconds>:<key>,...` holds each key for
    /// 0.2 s that long after input starts (`<from>-<to>:<key>`: all that
    /// time), with or without focus. A key is a
    /// letter, a digit, or `Enter`, `Esc`, `Tab`, `Back`, `Up`, `Down`,
    /// `Left`, `Right` (the stand-in pad's table maps them to buttons), or
    /// `Pad`: a pad is played with meanwhile (the switch of device, without one), or `Keys`: the
    /// keys meanwhile are a keyboard's alone, without the pad's buttons beside them (C3SPOTIFY).
    ///
    /// `VICTORY_KEYS_FROM=load` (C3NORT, with `VICTORY_CLOCK`): the seconds count from the
    /// load instead (when the save's clock record was applied, as `VICTORY_CLOCK_STEPS` counts), so
    /// a start that compiles shaders for minutes does not use up the keys on a loading screen
    /// (run c3nort53off: every key and capture fell on the start screen). No key before the load.
    fn scripted() -> Vec<u8> {
        static FILE: LazyLock<Option<String>> =
            LazyLock::new(|| Some(std::env::var("VICTORY_KEYS").ok()?.trim().strip_prefix('@')?.to_owned()));
        if let Some(path) = &*FILE {
            return live(path);
        }
        static SCRIPT: LazyLock<(Instant, Vec<(Duration, Duration, u8)>)> = LazyLock::new(|| {
            let list = std::env::var("VICTORY_KEYS").unwrap_or_default();
            let keys = list.split(',').filter_map(|entry| {
                let (at, key) = entry.split_once(':')?;
                let vk = script_key(key)?;
                let time = |t: &str| Duration::try_from_secs_f64(t.trim().parse().ok()?).ok();
                let (from, to) = match at.split_once('-') {
                    Some((from, to)) => (time(from)?, time(to)?),
                    None => (time(at)?, time(at)? + Duration::from_millis(200)),
                };
                Some((from, to, vk))
            });
            (Instant::now(), keys.collect())
        });
        static FROM_LOAD: LazyLock<bool> = LazyLock::new(|| {
            let on = std::env::var("VICTORY_KEYS_FROM").is_ok_and(|v| v.trim() == "load");
            if on && crate::gameclock::wanted().is_none() {
                tracing::warn!("VICTORY_KEYS_FROM=load counts from the load VICTORY_CLOCK marks, which is not set: no scripted keys");
            } else if on {
                tracing::info!("VICTORY_KEYS: the seconds count from the load (VICTORY_KEYS_FROM=load)");
            }
            on
        });
        let (start, keys) = &*SCRIPT;
        if keys.is_empty() {
            return Vec::new();
        }
        let now = if *FROM_LOAD {
            match crate::gameclock::since_load() {
                Some(since) => since,
                None => return Vec::new(),
            }
        } else {
            start.elapsed()
        };
        keys.iter()
            .filter(|&&(from, to, _)| (from..to).contains(&now))
            .map(|&(_, _, vk)| vk)
            .collect()
    }

    #[test]
    fn another_window_of_larp_s_in_front_is_counted_by_spells() {
        let (mut other, start) = (OtherInFront::default(), Instant::now());
        let at = |ms| start + Duration::from_millis(ms);
        let (console, game) = (Front::Other(8 as HWND), Front::Game(16 as HWND));
        other.step(game, at(0));
        assert_eq!((other.spells, other.now), (0, None));
        other.step(console, at(4));
        other.step(console, at(8));
        assert_eq!((other.spells, other.now), (1, Some((at(4), 2))));
        other.step(game, at(12));
        other.step(Front::Elsewhere, at(16));
        assert_eq!((other.spells, other.now), (1, None));
        other.step(console, at(20));
        assert_eq!((other.spells, other.now), (2, Some((at(20), 1))));
    }

    #[test]
    fn arrows_are_not_numpad_keys() {
        // As the title tells them apart: all of 0xE000 is set.
        let extended = |vk: u8| key_state(vk).scan_code & 0xE000 == 0xE000;
        // Page Up, Page Down, End, Home, the arrows, Insert, Delete.
        assert!((0x21..=0x28).chain([0x2D, 0x2E]).all(extended));
        assert_eq!(key_state(0x28).scan_code, 0xE050);
        // Enter (the numpad's has it), W, numpad 2, left Ctrl.
        assert!(![0x0D, b'W', 0x62, 0xA2].into_iter().any(extended));
    }

    #[test]
    fn host_pads_convert_to_console_pads() {
        let pad = XINPUT_GAMEPAD {
            wButtons: XINPUT_GAMEPAD_A | XINPUT_GAMEPAD_START | XINPUT_GAMEPAD_DPAD_LEFT,
            bLeftTrigger: 255,
            sThumbLX: -32768,
            sThumbLY: 32767,
            ..Default::default()
        };
        let state = convert(&pad);
        assert_eq!(state.buttons, A | MENU | LEFT);
        let guide = XINPUT_GAMEPAD {
            wButtons: XINPUT_GAMEPAD_GUIDE | XINPUT_GAMEPAD_B,
            ..Default::default()
        };
        assert_eq!(
            convert(&guide).buttons,
            GUIDE | B,
            "the Xbox button is ours only"
        );
        assert_eq!(
            (
                state.left_trigger,
                state.left_x,
                state.left_y,
                state.right_x
            ),
            (1.0, -1.0, 1.0, 0.0)
        );
    }
}

/// `VICTORY_RUMBLE` as a percentage of the title's rumble (0 to 100; unset
/// or not a number: 100).
pub(crate) fn rumble_percent(value: Option<&str>) -> u32 {
    value
        .and_then(|v| v.trim().trim_end_matches('%').trim().parse::<f32>().ok())
        .filter(|v| v.is_finite())
        .map_or(100, |v| v.clamp(0.0, 100.0).round() as u32)
}

/// The rumble percentage now: read again whenever the settings change (the
/// menu's RUMBLE is live).
#[cfg(windows)]
fn rumble_percent_now() -> u32 {
    use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
    static SEEN: AtomicU64 = AtomicU64::new(u64::MAX);
    static PERCENT: AtomicU32 = AtomicU32::new(100);
    let version = crate::modules::vinput::glue::settings::version();
    if SEEN.swap(version, Ordering::Relaxed) != version {
        let percent = rumble_percent(crate::modules::vinput::glue::settings::next("VICTORY_RUMBLE").as_deref());
        if PERCENT.swap(percent, Ordering::Relaxed) != percent {
            tracing::info!(percent, "pad rumble strength (VICTORY_RUMBLE)");
        }
    }
    PERCENT.load(Ordering::Relaxed)
}

/// A motor's speed at `percent` of it.
fn scaled(speed: u16, percent: u32) -> u16 {
    (u32::from(speed) * percent.min(100) / 100) as u16
}

#[cfg(test)]
mod tests {
    /// C3PADSWITCH: a pad counts as played on a newly pressed button or a
    /// stick or trigger held far 100 ms; a let-go, a small move, a short
    /// flick and the first reading do not.
    #[test]
    fn a_pad_counts_only_when_played() {
        use super::{PadState, PadUse};
        let ms = |n: u64| std::time::Duration::from_millis(n);
        let mut u = PadUse::default();
        let rest = PadState::default();
        assert_eq!(u.step(PadState { buttons: 0x4, ..rest }, ms(0)), None, "the first reading");
        assert_eq!(u.step(rest, ms(10)), None, "a button let go");
        assert_eq!(u.step(PadState { buttons: 0x8, ..rest }, ms(20)).as_deref(), Some("buttons 0x8 pressed"));
        assert_eq!(u.step(PadState { buttons: 0x8, ..rest }, ms(30)), None, "held: no new press");
        // A drifting stick: small moves never count.
        for (i, v) in [0.31f32, -0.4, 0.45, 0.2].into_iter().enumerate() {
            assert_eq!(u.step(PadState { left_x: v, ..rest }, ms(40 + i as u64 * 10)), None);
        }
        // A flick past 0.5 shorter than 100 ms does not; held, it does.
        assert_eq!(u.step(PadState { right_y: 0.9, ..rest }, ms(100)), None);
        assert_eq!(u.step(PadState { right_y: 0.9, ..rest }, ms(150)), None);
        assert_eq!(u.step(rest, ms(160)), None);
        assert_eq!(u.step(PadState { right_trigger: 1.0, ..rest }, ms(200)), None);
        assert_eq!(u.step(PadState { right_trigger: 1.0, ..rest }, ms(300)).as_deref(), Some("right_trigger 1.00 for 100 ms"));
    }

    #[test]
    fn rumble_is_scaled_by_its_percentage() {
        use super::{rumble_percent, scaled};
        assert_eq!(rumble_percent(None), 100);
        assert_eq!(rumble_percent(Some("50")), 50);
        assert_eq!(rumble_percent(Some(" 30% ")), 30);
        assert_eq!(rumble_percent(Some("250")), 100);
        assert_eq!(rumble_percent(Some("-5")), 0);
        assert_eq!(rumble_percent(Some("off")), 100);
        assert_eq!(scaled(65535, 100), 65535);
        assert_eq!(scaled(65535, 50), 32767);
        assert_eq!(scaled(65535, 0), 0);
    }

    use std::sync::Arc;

    use super::*;
    use crate::HleResolver;
    use crate::HostPolicy;
    use larp_loader::Provenance;
    use larp_pe::ImportSymbol;

    #[derive(Default)]
    struct FakeHost {
        pads: [Option<PadState>; PADS],
        keys: Vec<KeyState>,
        rumble: Vec<(usize, u16, u16)>,
    }

    struct Fake(Arc<Mutex<FakeHost>>);

    impl Source for Fake {
        fn pad(&mut self, slot: usize) -> Option<PadState> {
            self.0.lock().unwrap().pads[slot]
        }
        fn keys(&mut self) -> Vec<KeyState> {
            self.0.lock().unwrap().keys.clone()
        }
        fn rumble(&mut self, slot: usize, low: u16, high: u16) {
            self.0.lock().unwrap().rumble.push((slot, low, high));
        }
    }

    fn fake() -> (&'static Hub, Arc<Mutex<FakeHost>>) {
        fake_with(false)
    }

    fn fake_with(one_pad: bool) -> (&'static Hub, Arc<Mutex<FakeHost>>) {
        fake_blocking(one_pad, || false)
    }

    fn fake_blocking(one_pad: bool, blocking: fn() -> bool) -> (&'static Hub, Arc<Mutex<FakeHost>>) {
        let host = Arc::new(Mutex::new(FakeHost::default()));
        let menu = menu_share::Share::local();
        let hub = Hub::new(Box::new(Fake(Arc::clone(&host))), one_pad, menu, blocking);
        hub.poll();
        (hub, host)
    }

    /// While a benchmark holds the input, pads (Xbox button included), keys
    /// and the keys' pad reach neither the title nor the Z-ROX menu; the
    /// pads stay connected.
    #[test]
    fn a_benchmark_keeps_every_input_from_the_game() {
        let (hub, host) = fake_blocking(false, || true);
        let page = hub.menu.page();
        host.lock().unwrap().pads[0] = Some(PadState {
            buttons: GUIDE | A | RIGHT_SHOULDER | RIGHT,
            left_x: 1.0,
            right_trigger: 1.0,
            ..Default::default()
        });
        host.lock().unwrap().keys = vec![key(b'W'), key(0x0D), key(0x75)];
        hub.poll();
        let state = hub.state();
        assert!(state.slots[0].connected, "the pad stays connected");
        match &state.slots[0].history.back().unwrap().value {
            Value::Pad(p) => assert_eq!(*p, PadState::default(), "the pad at rest"),
            Value::Keys(_) => unreachable!(),
        }
        match &state.slots[KEYBOARD].history.back().unwrap().value {
            Value::Keys(k) => assert!(k.is_empty(), "no key"),
            Value::Pad(_) => unreachable!(),
        }
        drop(state);
        assert_eq!(page.toggles.load(Ordering::Relaxed), 0, "the Xbox button opens no menu");
        assert_eq!(page.buttons.load(Ordering::Relaxed), 0, "the Z-ROX menu reads nothing");
        // One pad: the title's one pad at rest too.
        let (hub, host) = fake_blocking(true, || true);
        host.lock().unwrap().pads[1] = Some(PadState { buttons: A | X, left_y: 1.0, ..Default::default() });
        host.lock().unwrap().keys = vec![key(b'W')];
        hub.poll();
        assert_eq!(one_pad_now(hub), PadState::default());
    }

    /// Esc asks a benchmark to stop only when held 2 s without a break
    /// (with our window in front, which the caller checks), once a hold.
    #[test]
    fn esc_held_two_seconds_asks_once() {
        let t = Instant::now();
        let ms = |n: u64| t + Duration::from_millis(n);
        let mut esc = EscHold::default();
        assert!(!esc.step(true, ms(0)));
        assert!(!esc.step(true, ms(1999)));
        assert!(!esc.step(false, ms(2000)), "let go: starts again");
        assert!(!esc.step(true, ms(2100)));
        assert!(!esc.step(true, ms(4000)));
        assert!(esc.step(true, ms(4100)), "2 s held");
        assert!(!esc.step(true, ms(9000)), "once a hold");
        assert!(!esc.step(false, ms(9100)));
        assert!(!esc.step(true, ms(9200)));
        assert!(esc.step(true, ms(11_200)));
    }

    /// The title's one pad as the last poll left it.
    fn one_pad_now(hub: &Hub) -> PadState {
        match &hub.state().slots[FALLBACK].history.back().unwrap().value {
            Value::Pad(p) => *p,
            Value::Keys(_) => unreachable!(),
        }
    }

    #[test]
    fn the_xbox_button_counts_presses_and_never_reaches_the_title() {
        let (hub, host) = fake_with(true);
        let page = hub.menu.page();
        let press = |buttons: u32| {
            host.lock().unwrap().pads[1] = Some(PadState {
                buttons,
                ..Default::default()
            });
            hub.poll();
        };
        press(GUIDE | A);
        assert_eq!(page.toggles.load(Ordering::Relaxed), 1);
        assert_eq!(one_pad_now(hub).buttons, A, "the title never sees it");
        assert_eq!(
            page.buttons.load(Ordering::Relaxed),
            A,
            "nor does the menu as a button"
        );
        press(GUIDE);
        assert_eq!(page.toggles.load(Ordering::Relaxed), 1, "held is one press");
        press(0);
        press(GUIDE);
        assert_eq!(page.toggles.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn an_open_menu_holds_its_buttons_and_the_keys_pad_back() {
        let (hub, host) = fake_with(true);
        let page = hub.menu.page();
        let sticks = PadState {
            buttons: A | X | UP,
            left_x: 0.5,
            right_trigger: 1.0,
            ..Default::default()
        };
        host.lock().unwrap().pads[0] = Some(sticks);
        host.lock().unwrap().keys = vec![key(b'W'), key(0x0D)];
        hub.poll();
        assert_eq!(
            one_pad_now(hub).buttons,
            A | X | UP,
            "closed: everything reaches the title"
        );
        assert_eq!(one_pad_now(hub).left_y, 1.0, "W on the keys' pad");

        // The menu opens and keeps beating.
        page.menu_open.store(1, Ordering::Relaxed);
        page.heartbeat.fetch_add(1, Ordering::Relaxed);
        hub.poll();
        let p = one_pad_now(hub);
        assert_eq!(p.buttons, X, "the menu's buttons are held back");
        assert_eq!(
            (p.left_x, p.left_y, p.right_trigger),
            (0.5, 0.0, 1.0),
            "the pad's sticks stay; the keys' pad gives nothing"
        );
        assert_eq!(
            page.buttons.load(Ordering::Relaxed),
            A | X | UP,
            "the menu reads them all"
        );
        assert_eq!(
            menu_share::MENU_BUTTONS & (MENU | A | B | UP | LEFT_SHOULDER),
            MENU | A | B | UP | LEFT_SHOULDER
        );

        // Closed again: all back.
        page.menu_open.store(0, Ordering::Relaxed);
        hub.poll();
        assert_eq!(one_pad_now(hub).buttons, A | X | UP);
    }

    #[test]
    fn a_menu_that_stops_beating_lets_go() {
        let menu = menu_share::Share::local();
        let page = menu.page();
        let t0 = Instant::now();
        page.menu_open.store(1, Ordering::Relaxed);
        assert_eq!(menu.exchange(A, false, None, t0), menu_share::MENU_BUTTONS);
        assert_eq!(
            menu.exchange(A, false, None, t0 + Duration::from_millis(900)),
            menu_share::MENU_BUTTONS
        );
        assert_eq!(
            menu.exchange(A, false, None, t0 + Duration::from_millis(1100)),
            0,
            "no beat for over a second"
        );
        page.heartbeat.fetch_add(1, Ordering::Relaxed);
        assert_eq!(
            menu.exchange(A, false, None, t0 + Duration::from_millis(1200)),
            menu_share::MENU_BUTTONS,
            "beating again"
        );
    }

    /// The menu finds where the stats panel covers the picture at the
    /// page's offsets 24 and 28 (version 3) and the picture's size at 32
    /// and 36 (version 4: the user's 4296 x 1800 picture), and zeros once
    /// the panel is hidden.
    #[test]
    fn the_page_carries_the_stats_panel() {
        let menu = menu_share::Share::local();
        let page = menu.page();
        let word = |offset: usize| {
            // SAFETY: inside the page, which outlives the test.
            unsafe { *((page as *const menu_share::Page as *const u8).add(offset) as *const u32) }
        };
        assert_eq!(word(4), 8, "version");
        menu.exchange(0, false, Some(((1778, 2209), (4296, 1800))), Instant::now());
        assert_eq!((word(24), word(28)), (1778, 2209));
        assert_eq!((word(32), word(36)), (4296, 1800));
        menu.exchange(0, false, None, Instant::now());
        assert_eq!((word(24), word(28), word(32), word(36)), (0, 0, 0, 0));
    }

    /// (C3MENU3) The key that opens the trainer's menu: the trainer's word at offset 4076; one asked for at 4080, with the
    /// count at 4084, holds until the trainer has taken it, which it says at 4088.
    #[test]
    fn the_menus_key_is_asked_for_and_taken() {
        let menu = menu_share::Share::local();
        let page = menu.page();
        assert_eq!(menu.key(), None, "nothing said yet");
        page.menu_key.store(0x8000_0273, Ordering::Release);
        assert_eq!(menu.key(), Some(menu_share::SHIFT | 0x73), "Shift + F4");
        assert!(menu.ask_key(0x4B));
        assert_eq!((page.asked_key.load(Ordering::Acquire), page.asked.load(Ordering::Acquire)), (0x8000_004B, 1));
        assert_eq!(menu.key(), Some(0x4B), "the one asked for, until the trainer has it");
        page.menu_key.store(0x8000_0000, Ordering::Release);
        page.taken.store(1, Ordering::Release);
        assert_eq!(menu.key(), Some(0), "then its own word: none is set");
    }

    /// (C3MENU3) The page as the title finds it: at its address, with the menu's block right after it in the same
    /// region (the trainer writes there only when the region is this large).
    #[cfg(windows)]
    #[test]
    fn the_mapped_page_holds_the_menus_block() {
        use windows_sys::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, VirtualQuery};
        let page = std::ptr::from_ref(menu_share::Share::host().page());
        assert_eq!(page as usize, menu_share::ADDRESS);
        // SAFETY: a plain structure of our own to write into.
        let region = unsafe {
            let mut m: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
            VirtualQuery(page.cast(), &mut m, size_of::<MEMORY_BASIC_INFORMATION>());
            m
        };
        assert!(region.RegionSize >= 4096 + crate::modview::BYTES, "{}", region.RegionSize);
    }

    /// (C3OVERLAP) The menu's span at offsets 40 to 52 (version 5), as Z-ROX's runtime writes it
    /// (`pad_share::set_menu_span`): read back for the performance panel; none while it writes none.
    #[test]
    fn the_page_carries_the_menus_span() {
        let menu = menu_share::Share::local();
        let page = menu.page();
        let put = |offset: usize, v: u32| {
            // SAFETY: inside the page, which outlives the test; the fields are atomics.
            unsafe { &*((page as *const menu_share::Page as *const u8).add(offset) as *const std::sync::atomic::AtomicU32) }
                .store(v, Ordering::Release)
        };
        assert_eq!(page.menu_span(), None, "nothing written");
        put(48, 4296);
        put(52, 1800);
        put(40, 72);
        put(44, 762);
        assert_eq!(page.menu_span(), Some(larp_gpu::overlay::MenuSpan { left: 72, right: 762, ui: (4296, 1800) }));
        put(44, 0);
        assert_eq!(page.menu_span(), None, "closed: 0, 0");
    }

    #[test]
    fn the_page_carries_our_keys_for_the_trainers_clash_check() {
        let menu = menu_share::Share::local();
        let page = menu.page();
        let text = |page: &menu_share::Page| {
            let len = page.keys_len.load(Ordering::Acquire) as usize;
            String::from_utf8(page.keys[..len].iter().map(|b| b.load(Ordering::Relaxed)).collect()).unwrap()
        };
        menu.publish_keys((7, 0), || vec![(0x46, "enter or exit a vehicle".into()), (0x01, "shoot (on foot)".into())]);
        assert_eq!(text(page), "46 enter or exit a vehicle\n01 shoot (on foot)\n");
        assert_eq!(page.keys_seq.load(Ordering::Acquire) % 2, 0, "even once written");
        menu.publish_keys((7, 0), || panic!("the same version is not written again"));
        menu.publish_keys((7, 1), || vec![(0x72, "larp's performance panel".into())]);
        assert_eq!(text(page), "72 larp's performance panel\n");
        // Too many lines for the page: the ones that fit, whole.
        let many: Vec<(u8, String)> = (0..200u8).map(|vk| (vk, "x".repeat(40))).collect();
        let lines = menu_share::key_lines(&many);
        assert!(lines.len() <= 4096 - 84 && lines.ends_with(b"\n"), "{}", lines.len());
    }

    fn key(virtual_key: u8) -> KeyState {
        KeyState {
            scan_code: u32::from(virtual_key) + 0x100,
            virtual_key,
            ..Default::default()
        }
    }

    fn slot<F: Copy, T>(object: *const T, offset: usize) -> F {
        // SAFETY: our objects start with their table, which has the slot.
        let f = unsafe { *(*(object as *const *const *const ())).add(offset / 8) };
        // SAFETY: the caller names the slot's signature.
        unsafe { std::mem::transmute_copy(&f) }
    }

    /// Device callbacks seen: device index, current and previous status.
    type Log = Mutex<Vec<(usize, u32, u32)>>;

    extern "system" fn record(
        _token: u64,
        context: *mut c_void,
        device: *const Device,
        _timestamp: u64,
        current: u32,
        previous: u32,
    ) {
        // SAFETY: the test passes its log and one of the hub's devices.
        let (log, index) = unsafe { (&*(context as *const Log), (*device).index) };
        log.lock().unwrap().push((index, current, previous));
    }

    fn register(hub: &Hub, kind: u32, enumeration: u32, log: &Log) -> u64 {
        type Register = extern "system" fn(
            This,
            *const Device,
            u32,
            u32,
            u32,
            *mut c_void,
            Option<DeviceCallback>,
            *mut u64,
        ) -> HRESULT;
        let mut token = 0;
        let context = log as *const Log as *mut c_void;
        let register = slot::<Register, _>(&hub.object, 0x48);
        let hr = register(
            &hub.object,
            std::ptr::null(),
            kind,
            1,
            enumeration,
            context,
            Some(record),
            &mut token,
        );
        assert_eq!(hr, S_OK);
        assert_ne!(token, 0);
        token
    }

    fn result(hr: HRESULT, out: *const c_void) -> Result<*const Reading, HRESULT> {
        if hr == S_OK {
            Ok(out.cast())
        } else {
            assert!(out.is_null());
            Err(hr)
        }
    }

    fn current(hub: &Hub, kind: u32, device: usize) -> Result<*const Reading, HRESULT> {
        type Current = extern "system" fn(This, u32, *const Device, Out) -> HRESULT;
        let mut out = std::ptr::null();
        let hr = slot::<Current, _>(&hub.object, 0x20)(
            &hub.object,
            kind,
            &hub.devices[device],
            &mut out,
        );
        result(hr, out)
    }

    fn walk(hub: &Hub, offset: usize, from: *const Reading) -> Result<*const Reading, HRESULT> {
        type Walk = extern "system" fn(This, *const Reading, u32, *const Device, Out) -> HRESULT;
        let mut out = std::ptr::null();
        let device = reading(from).device;
        let hr =
            slot::<Walk, _>(&hub.object, offset)(&hub.object, from, GAMEPAD_KIND, device, &mut out);
        result(hr, out)
    }

    fn pad(reading: *const Reading) -> PadState {
        let mut state = PadState::default();
        let get =
            slot::<extern "system" fn(*const Reading, *mut PadState) -> bool, _>(reading, 0xb0);
        assert!(get(reading, &mut state));
        state
    }

    fn stamp(reading: *const Reading) -> (u64, u64) {
        let time = slot::<extern "system" fn(*const Reading) -> u64, _>(reading, 0x28);
        let sequence = slot::<extern "system" fn(*const Reading, u32) -> u64, _>(reading, 0x20);
        (time(reading), sequence(reading, GAMEPAD_KIND))
    }

    fn release(reading: *const Reading) {
        slot::<extern "system" fn(*const Reading) -> u32, _>(reading, 0x10)(reading);
    }

    #[test]
    fn ordinal_one_resolves_to_create() {
        let r = HleResolver::new(HostPolicy::none());
        assert_eq!(
            r.classify("GameInput.dll", &ImportSymbol::Ordinal(1)),
            Some(Provenance::Hle)
        );
        assert_eq!(r.classify("GameInput.dll", &ImportSymbol::Ordinal(2)), None);
    }

    #[test]
    fn pads_connect_report_and_disconnect() {
        let (hub, host) = fake();
        let log = Log::default();
        register(hub, GAMEPAD_KIND, 2, &log);
        // Blocking enumeration ran before registration returned: with no
        // host pad the keyboard's stand-in is the only one.
        assert_eq!(*log.lock().unwrap(), [(FALLBACK, STATUS_CONNECTED, 0)]);

        host.lock().unwrap().pads[1] = Some(PadState {
            buttons: A,
            left_x: 0.5,
            ..Default::default()
        });
        hub.poll();
        assert_eq!(
            log.lock().unwrap()[1..],
            [(1, STATUS_CONNECTED, 0), (FALLBACK, 0, STATUS_CONNECTED)]
        );

        let first = current(hub, GAMEPAD_KIND, 1).unwrap();
        assert_eq!(pad(first).buttons, A);
        assert_eq!(pad(first).left_x, 0.5);
        // No change, no new reading.
        hub.poll();
        let again = current(hub, GAMEPAD_KIND, 1).unwrap();
        assert_eq!(again, first);
        release(again);

        std::thread::sleep(Duration::from_millis(2));
        host.lock().unwrap().pads[1].as_mut().unwrap().buttons = B;
        hub.poll();
        let second = current(hub, GAMEPAD_KIND, 1).unwrap();
        assert_eq!(pad(second).buttons, B);
        let (t1, s1) = stamp(first);
        let (t2, s2) = stamp(second);
        assert!(t2 > t1 && s2 == s1 + 1);
        assert!(t2 <= now());

        // The title's edge check: previous of current, and back again.
        assert_eq!(walk(hub, 0x30, second), Ok(first));
        assert_eq!(walk(hub, 0x28, first), Ok(second));
        assert_eq!(walk(hub, 0x28, second), Err(READING_NOT_FOUND));
        assert_eq!(walk(hub, 0x30, first), Err(READING_NOT_FOUND));
        for r in [first, first, second, second] {
            release(r);
        }

        host.lock().unwrap().pads[1] = None;
        hub.poll();
        assert_eq!(
            log.lock().unwrap()[3..],
            [(1, 0, STATUS_CONNECTED), (FALLBACK, STATUS_CONNECTED, 0)]
        );
        assert_eq!(current(hub, GAMEPAD_KIND, 1), Err(DEVICE_DISCONNECTED));
        // The stand-in is back, at rest.
        let rest = current(hub, GAMEPAD_KIND, FALLBACK).unwrap();
        assert_eq!(pad(rest), PadState::default());
        release(rest);
    }

    #[test]
    fn keys_feed_the_keyboard_and_the_stand_in_pad() {
        let (hub, host) = fake();
        let log = Log::default();
        register(hub, KEYBOARD_KIND, 2, &log);
        assert_eq!(*log.lock().unwrap(), [(KEYBOARD, STATUS_CONNECTED, 0)]);

        let keys = vec![key(b'W'), key(0x0D), key(b'L'), key(b'C')];
        host.lock().unwrap().keys = keys.clone();
        hub.poll();
        let r = current(hub, KEYBOARD_KIND, KEYBOARD).unwrap();
        let count = slot::<extern "system" fn(*const Reading) -> u32, _>(r, 0x70);
        let state =
            slot::<extern "system" fn(*const Reading, u32, *mut KeyState) -> u32, _>(r, 0x78);
        assert_eq!(count(r), 4);
        let mut got = [KeyState::default(); 8];
        assert_eq!(state(r, 8, got.as_mut_ptr()), 4);
        assert_eq!(got[..4], keys[..]);
        release(r);

        let r = current(hub, GAMEPAD_KIND, FALLBACK).unwrap();
        assert_eq!(
            pad(r),
            PadState {
                buttons: A,
                left_y: 1.0,
                right_x: 1.0,
                right_trigger: 1.0,
                ..Default::default()
            }
        );
        release(r);
        // A keyboard reading is no gamepad reading.
        assert_eq!(current(hub, GAMEPAD_KIND, KEYBOARD), Err(READING_NOT_FOUND));
    }

    #[test]
    fn a_host_pad_feeds_the_one_pad_which_never_goes() {
        let (hub, host) = fake_with(true);
        let log = Log::default();
        register(hub, GAMEPAD_KIND, 2, &log);
        assert_eq!(*log.lock().unwrap(), [(FALLBACK, STATUS_CONNECTED, 0)]);
        let pad = |hub: &Hub| match &hub.state().slots[FALLBACK].history.back().unwrap().value {
            Value::Pad(p) => *p,
            Value::Keys(_) => unreachable!(),
        };
        host.lock().unwrap().keys = vec![key(b'D')];
        hub.poll();
        assert_eq!(pad(hub).left_x, 1.0);
        // A pad is switched on, in any slot: its input arrives, beside the
        // keyboard's, and no device comes or goes.
        host.lock().unwrap().pads[2] = Some(PadState { buttons: A, left_y: -0.5, ..Default::default() });
        hub.poll();
        let p = pad(hub);
        assert_eq!((p.buttons, p.left_x, p.left_y), (A, 1.0, -0.5));
        let device: *const Device = &hub.devices[FALLBACK];
        set_rumble(device, &[1.0, 0.0, 0.0, 0.0]);
        assert_eq!(host.lock().unwrap().rumble, [(2, u16::MAX, 0)]);
        // And off again.
        host.lock().unwrap().pads[2] = None;
        host.lock().unwrap().keys.clear();
        hub.poll();
        assert_eq!(pad(hub), PadState::default());
        assert_eq!(log.lock().unwrap().len(), 1);
        assert!(!hub.state().slots[2].connected);
    }

    #[test]
    fn async_enumeration_waits_for_the_poll_and_unregistering_stops_callbacks() {
        let (hub, host) = fake();
        let log = Log::default();
        let token = register(hub, GAMEPAD_KIND, ASYNC_ENUMERATION, &log);
        assert!(log.lock().unwrap().is_empty());
        hub.poll();
        assert_eq!(*log.lock().unwrap(), [(FALLBACK, STATUS_CONNECTED, 0)]);

        let unregister = slot::<extern "system" fn(This, u64, u64) -> bool, _>(&hub.object, 0x68);
        assert!(unregister(&hub.object, token, 5000));
        host.lock().unwrap().pads[0] = Some(PadState::default());
        hub.poll();
        assert_eq!(log.lock().unwrap().len(), 1);
    }

    #[test]
    fn unregistering_waits_for_a_running_callback() {
        use std::sync::atomic::AtomicBool;
        static INSIDE: AtomicBool = AtomicBool::new(false);
        static LEAVE: AtomicBool = AtomicBool::new(false);
        static FROM_INSIDE: AtomicU32 = AtomicU32::new(0);
        extern "system" fn slow(
            token: u64,
            context: *mut c_void,
            _: *const Device,
            _: u64,
            _: u32,
            _: u32,
        ) {
            // From inside its own callback, unregistering fails at once.
            let unregister = slot::<extern "system" fn(This, u64, u64) -> bool, _>(context, 0x68);
            if !unregister(context.cast(), token, 0) {
                FROM_INSIDE.fetch_add(1, Ordering::SeqCst);
            }
            INSIDE.store(true, Ordering::SeqCst);
            while !LEAVE.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        let (hub, host) = fake();
        type Register = extern "system" fn(
            This,
            *const Device,
            u32,
            u32,
            u32,
            *mut c_void,
            Option<DeviceCallback>,
            *mut u64,
        ) -> HRESULT;
        let register = slot::<Register, _>(&hub.object, 0x48);
        let mut token = 0;
        let context = (&raw const hub.object).cast_mut().cast();
        assert_eq!(
            register(&hub.object, std::ptr::null(), GAMEPAD_KIND, 1, 0, context, Some(slow), &mut token),
            S_OK
        );
        host.lock().unwrap().pads[1] = Some(PadState::default());
        let poller = std::thread::spawn(|| hub.poll());
        while !INSIDE.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(1));
        }
        let unregister = slot::<extern "system" fn(This, u64, u64) -> bool, _>(&hub.object, 0x68);
        assert!(!unregister(&hub.object, token, 5000), "times out while it runs");
        let leave = std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(50));
            LEAVE.store(true, Ordering::SeqCst);
        });
        let start = Instant::now();
        assert!(unregister(&hub.object, token, u64::MAX), "waits for it");
        assert!(start.elapsed() >= Duration::from_millis(40));
        assert_eq!(FROM_INSIDE.load(Ordering::SeqCst), 1);
        poller.join().unwrap();
        leave.join().unwrap();
    }

    #[test]
    fn devices_are_found_by_id_and_rumble_reaches_the_host() {
        let (hub, host) = fake();
        host.lock().unwrap().pads[2] = Some(PadState::default());
        hub.poll();
        let device = &hub.devices[2] as *const Device;
        let info = slot::<extern "system" fn(*const Device) -> *const u8, _>(device, 0x18);
        // SAFETY: the info has the id at +0x20.
        let id = unsafe { *(info(device).add(0x20) as *const [u8; 32]) };
        assert_ne!(id, [0; 32]);

        type Find = extern "system" fn(This, *const [u8; 32], Out) -> HRESULT;
        let find = slot::<Find, _>(&hub.object, 0x80);
        let mut out = std::ptr::null();
        assert_eq!(find(&hub.object, &id, &mut out), S_OK);
        assert_eq!(out, device.cast());
        assert_eq!(find(&hub.object, &[1; 32], &mut out), DEVICE_NOT_FOUND);
        assert!(out.is_null());

        type Rumble = extern "system" fn(*const Device, *const [f32; 4]);
        let rumble = slot::<Rumble, _>(device, 0x50);
        rumble(device, &[0.5, 1.0, 1.0, 1.0]);
        rumble(&hub.devices[FALLBACK], &[1.0; 4]);
        rumble(device, std::ptr::null());
        assert_eq!(host.lock().unwrap().rumble, [(2, 32767, 65535), (2, 0, 0)]);
    }
}
