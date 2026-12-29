//! The controls themselves: every frame of the title (from its pad update, [`hooks::set_frame_hook`])
//! the keys are read from the title's own keyboard table and the mouse's buttons from Windows, the
//! player's state is worked out (on foot, which vehicle, passenger, or a menu that took the pad),
//! each held key is looked up in the bindings ([`crate::bindings`]), and what it drives goes to the
//! title: most keys through the title's own keyboard device, put into its actions' source lists
//! ([`slow_tick`]), the rest as action values its readers get ([`hooks`]). The mouse turns the camera
//! inside the cameras' own update ([`camera`]).
//!
//! **Keyboard or pad.** A source list on a key has lost its pad button, so while a pad is played
//! with ([`crate::set_pad_in_use`]) every list is the title's own again and the step acts as with no
//! key down ([`swap_lists`]).

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

/// A Settings left / right step: the native key held this long, then this long up before the next.
const LR_HOLD_MS: u64 = 90;
const LR_GAP_MS: u64 = 55;

use crate::config::{self, CameraMode, Config, Mouse, Pad, Target, What};
use crate::{camera, hooks, host};

const ACTION_HASH_TABLE: usize = 0x0619_1240;
const PAD_ONE: usize = 0x0AB7_78D0;
const LOCAL_PLAYER: usize = 0x0AB5_6E38;
const VEHICLE_OF_PED: usize = 0x04DD_7510;
const DRIVER_OF_VEHICLE: usize = 0x04EB_3750;
const GAMEPLAY_PAD_OF_PED: usize = 0x0507_18B0;
const KEY_DOWN: u8 = 0x80;

/// The log's lines (info: the run's log).
#[derive(Default)]
struct Log;

impl Log {
    fn line(&mut self, s: &str) {
        tracing::info!("controls: {s}");
    }
}

fn table_name(id: usize) -> String {
    crate::actions::name(id).map_or_else(|| format!("#{id:03x}"), String::from)
}

/// A plausible user-space pointer (not null, not -1, 8-byte aligned).
fn ptr_ok(p: usize) -> bool {
    p > 0x10000 && p < 0x7FFF_FFFF_0000 && p & 7 == 0
}

/// The action's current mapping objects (action+0x00: {cap, count, ptr to mapping pointers}).
unsafe fn mappings(base: usize, id: usize) -> Vec<usize> {
    mappings_in(base, hooks::PAD_ONE, id)
}

fn action_active(base: usize, id: usize) -> bool {
    // SAFETY: the title is mapped and mappings() validates the current list.
    unsafe { mappings(base, id) }.into_iter().any(|mapping| crate::peek::r8(mapping + 0x41) == 1)
}

fn picker_is_active(base: usize) -> bool {
    action_active(base, 0x1A9) && !action_active(base, 0x29E) && crate::menu::item_picker_open(base)
}

/// [`mappings`] of the action in the control object at `pad_rva`.
unsafe fn mappings_in(base: usize, pad_rva: usize, id: usize) -> Vec<usize> {
    let Some(st) = hooks::action_state_in(base, pad_rva, id) else { return Vec::new() };
    let action = st - 0xD0;
    let count = ((action + 4) as *const u32).read_unaligned() as usize;
    let array = ((action + 8) as *const usize).read_unaligned();
    if count == 0 || count > 8 || !ptr_ok(array) {
        return Vec::new();
    }
    (0..count).map(|i| ((array + 8 * i) as *const usize).read_unaligned()).filter(|&m| ptr_ok(m)).collect()
}

fn active_file_screen(base: usize) -> Option<crate::menu_confirm::ConfirmScreen> {
    use crate::menu_confirm::ConfirmScreen;
    crate::menu::file_picker_screen(base).filter(|screen| {
        match screen {
            ConfirmScreen::FileSlots => action_active(base, 0x18C), // FRONTEND_ACCEPT
            ConfirmScreen::FileDialog => action_active(base, 0x29E), // FEED_MESSAGE_ACCEPT
        }
    })
}

/// Points the action's mappings back at the game's lists (only mappings still holding one of
/// ours). Returns whether anything changed.
unsafe fn restore_lists(base: usize, id: usize, lists: &[(usize, usize)]) -> bool {
    let mut changed = false;
    for m in mappings(base, id) {
        let cur = ((m + 0x10) as *const usize).read_unaligned();
        if let Some(&(_, orig)) = lists.iter().find(|&&(mine, _)| mine == cur) {
            ((m + 0x10) as *mut usize).write_unaligned(orig);
            changed = true;
        }
    }
    changed
}

/// A key or mouse-button event put into the game's own input queue (0x041C94D0): source =
/// the key code (keyboard category), on the keyboard device's id.
unsafe fn push_key(base: usize, dev: u8, code: u16, down: bool) {
    #[repr(C)]
    struct RawEvent {
        packed: u32,
        flags: u32,
        zero: u32,
        value: f32,
    }
    let ev = RawEvent { packed: (u32::from(code) << 8) | u32::from(dev), flags: if down { 7 } else { 11 }, zero: 0, value: if down { 1.0 } else { 0.0 } };
    let push: unsafe extern "system" fn(usize, *const RawEvent) = std::mem::transmute(base + 0x041C_94D0);
    push(base + 0x0AB7_7B90, &ev);
}

/// The navigation key a numpad key doubles as with NumLock off (Num6 = Right, Num0 = Insert, ...).
/// Some hosts put an arrow / navigation press in the game's keyboard table as this numpad key too.
pub(crate) fn numpad_twin(numpad: u16) -> Option<u16> {
    Some(match numpad {
        0x60 => 0x2D, // Num0: Insert
        0x61 => 0x23, // Num1: End
        0x62 => 0x28, // Num2: Down
        0x63 => 0x22, // Num3: Page Down
        0x64 => 0x25, // Num4: Left
        0x66 => 0x27, // Num6: Right
        0x67 => 0x24, // Num7: Home
        0x68 => 0x26, // Num8: Up
        0x69 => 0x21, // Num9: Page Up
        0x6E => 0x2E, // Decimal: Delete
        _ => return None,
    })
}

#[cfg(test)]
mod numpad_tests {
    #[test]
    fn arrows_have_numpad_twins() {
        assert_eq!(super::numpad_twin(0x66), Some(0x27));
        assert_eq!(super::numpad_twin(0x68), Some(0x26));
        assert_eq!(super::numpad_twin(0x64), Some(0x25));
        assert_eq!(super::numpad_twin(0x62), Some(0x28));
        assert_eq!(super::numpad_twin(0x65), None); // Num5 has no twin
    }
}

/// (the game's list, the entries of ours in its place) -> ours.
type Lists = BTreeMap<(usize, Vec<[u32; 3]>), usize>;

/// A source list of ours with `entries` for the game's list `orig`: {u32, u32 count, entries*} and
/// the entries, from the game's allocator. The same one again whenever the same is asked for, so
/// that changing between keyboard and pad takes no more memory each time.
unsafe fn list_of(lists: &mut Lists, base: usize, orig: usize, entries: Vec<[u32; 3]>) -> Option<usize> {
    const ALLOC: usize = 0x04D9_C140;
    if let Some(&l) = lists.get(&(orig, entries.clone())) {
        return Some(l);
    }
    let alloc: unsafe extern "system" fn(usize, usize) -> usize = std::mem::transmute(base + ALLOC);
    let list = alloc(8, 0x10 + 12 * entries.len() + 4);
    if !ptr_ok(list) {
        return None;
    }
    (list as *mut u32).write_unaligned(entries.len() as u32);
    ((list + 4) as *mut u32).write_unaligned(entries.len() as u32);
    ((list + 8) as *mut usize).write_unaligned(list + 0x10);
    for (i, e) in entries.iter().enumerate() {
        ((list + 0x10 + 12 * i) as *mut [u32; 3]).write_unaligned(*e);
    }
    lists.insert((orig, entries), list);
    Some(list)
}

/// Has the game work its controls' routing out again, and file what it keeps by source again
/// ([`crate::sources`]): after every change of a mapping's list.
unsafe fn mark_routing(base: usize) {
    const MARK_ROUTING_DIRTY: usize = 0x01BA_5250;
    const MAPPER: usize = 0x0AB7_7B90;
    let mark: unsafe extern "system" fn(usize) = std::mem::transmute(base + MARK_ROUTING_DIRTY);
    mark(base + MAPPER);
    crate::sources::changed();
}

/// When the device in use changed ([`crate::set_pad_in_use`], or the keys went to the mod menu,
/// [`crate::set_keys_away`]): with a pad, every source list is the game's own again and whatever we
/// held down is let go; with the keyboard and mouse, our lists go in at once (the slow tick).
fn swap_lists(k: &mut Controls) {
    let pad = crate::pad_in_use() || crate::keys_away();
    if pad == k.pad {
        return;
    }
    k.pad = pad;
    k.prompts_at = host::now_ms() + 400;
    let base = host::hooks::game_base();
    // Mappings caught until now may be gone; those still there are caught again by the walk the
    // routing's rebuild makes.
    let _ = crate::srclookup::take_lb_mappings();
    k.lookup_seen.clear();
    if !pad {
        runtime::slow_now();
        return;
    }
    let mut lists: Vec<(usize, Vec<(usize, usize)>)> = std::mem::take(&mut k.keybound).into_iter().map(|(id, b)| (id, b.1)).collect();
    lists.extend(std::mem::take(&mut k.axisbound).into_iter().map(|(id, b)| (id, b.1)));
    k.keycombo.clear();
    k.toggled.clear();
    k.taps.clear();
    k.pad_taps.clear();
    k.key_taps.clear();
    k.pressure_toggle = crate::meter::Toggle::default();
    // SAFETY: as in the slow tick: the game's current mappings; a hidden one only where it still
    // holds our list.
    unsafe {
        for (id, l) in &lists {
            restore_lists(base, *id, l);
        }
        for (mapping, mine, orig) in std::mem::take(&mut k.lbmaps) {
            if crate::peek::r64(mapping + 0x10) == mine {
                ((mapping + 0x10) as *mut usize).write_unaligned(orig);
            }
        }
        mark_routing(base);
    }
}

struct Controls {
    kb_attached: bool,
    /// Native keys: action id -> (key, [(our list, the game's list it replaced)]).
    keybound: BTreeMap<usize, (u16, Vec<(usize, usize)>)>,
    /// The second key of a two-button action (a spare key, F13-F24) the bound lists use.
    keycombo: BTreeMap<usize, u16>,
    /// Axis actions on two keys ([native] `ACTION-` / `ACTION+`): the halves (key, negative)
    /// and (our list, the game's list) per mapping.
    axisbound: BTreeMap<usize, (Vec<(u16, bool)>, Vec<(usize, usize)>)>,
    /// Mappings outside the action table that held only LB, rebound to OPEN_WHEEL_MENU's key
    /// (the weapon wheel's input context): (mapping, our list, the game's list).
    lbmaps: Vec<(usize, usize, usize)>,
    /// Hidden mappings already looked at: (mapping, its source list then).
    lookup_seen: Vec<(usize, usize)>,
    /// Lines logged about hidden mappings, and whether each key's actions were.
    lookup_lines: u32,
    keys_logged: bool,
    /// Our source lists, by the game's list each stands in for and its entries.
    lists: Lists,
    mg_was: bool,
    mg_ptr: (f32, f32),
    /// The keyboard device's id (0xFF: not attached).
    kb_dev: u8,
    /// Keys we hold down in the game's input queue (key: targets, native mouse buttons).
    virt_down: Vec<u16>,
    picker_confirm: crate::picker::Confirm,
    picker_open: bool,
    picker_scan_at: u64,
    key_taps: Vec<(u16, u64, u64)>,
    /// Settings `<` / `>` and slider steps still to press (menu.rs), and when the next may go.
    shop_hints: (bool, bool),
    shop_scan_at: u64,
    shop_confirm_until: u64,
    lr_queue: i32,
    lr_next: u64,
    /// Keys whose `toggle:` targets are on (the key, those targets), until pressed again or
    /// the state changes.
    toggled: Vec<(u16, Vec<Target>)>,
    /// The world map (worldmap.rs): open last tick, when the last pan step was, the left
    /// button held on it, how far the mouse moved since (counts), whether that is a drag.
    map_open: bool,
    map_pan_run: Option<(i32, i32, u64)>,
    map_step_ms: u64,
    map_button: bool,
    map_moved: i32,
    map_dragging: bool,
    /// The trigger pressure meter (`*level` values, config::LEVEL, and `pressure_actions`): 1 to
    /// begin with; set with the pressure key + the mouse's up / down, kept where it is set.
    throttle: f32,
    /// The meter is open (on screen, has the mouse): the pressure key held, or tapped.
    pressure_held: bool,
    /// There is a player character (none while the game loads).
    world: bool,
    /// The trigger pressure note on loading into the world (toast.rs).
    pressure_note: crate::toast::Notice,
    /// The pressure key's tap / hold state (meter.rs).
    pressure_toggle: crate::meter::Toggle,
    /// Held trigger buttons are being let go for the game (meter at zero, or a rep's turn).
    pressure_let_go: bool,
    /// The bottom-of-a-rep re-press (meter.rs).
    repress: crate::meter::Repress,
    /// The triggers at a level each (meter.rs), for the safe drill.
    split: crate::meter::Split,
    split_ms: u64,
    /// The safe drill's ring gauges are on screen (meter.rs), and the meter was opened for them.
    rings: crate::meter::Rings,
    rings_opened: bool,
    /// Since when the reads the drill is told by are kept (0: they aren't).
    drill_watch_ms: u64,
    /// The camera cable at the safe is being guided (cable.rs): the mouse as its stick, the
    /// last step's time, and since when its reads are kept (0: they aren't).
    cable: bool,
    cable_stick: crate::cable::Stick,
    cable_ms: u64,
    cable_watch_ms: u64,
    /// When the pressure actions' states were last looked up.
    pressure_states_ms: u64,
    /// C3FPV: when the pedals' states were looked up.
    pedals_ms: u64,
    /// The meter on the game's own UI (ui.rs).
    meter_ui: crate::ui::Meter,
    native_warned: std::collections::BTreeSet<usize>,
    /// Value changes per driven action (value, input-clock ms), oldest first.
    hist: BTreeMap<usize, Vec<(f32, u32)>>,
    /// The state the read map (`hooks::reads`) was made in.
    map_state: &'static str,
    log: Log,
    hashes: Vec<u32>,
    cfg: std::sync::Arc<Config>,
    /// [`crate::bindings::version`] of `cfg`.
    cfg_version: u64,
    keys: Vec<u16>,
    down: BTreeMap<u16, bool>,
    /// tap targets running: (action id, value, from ms, until ms) / (pad input, from, until).
    taps: Vec<(usize, f32, u64, u64)>,
    pad_taps: Vec<(Pad, u64, u64)>,
    /// Mouse wheel: key held until (ms).
    wheel_until: [u64; 2],
    fishing_probe_at: u64,
    fishing_active: bool,
    fishing_wheel: crate::fishing::FishingWheel,
    fishing_phase: crate::fishing::FishingPhase,
    fishing_fast: bool,
    wheel_queue: i32,
    wheel_next: u64,
    last: BTreeMap<usize, f32>,
    state: &'static str,
    kind: u8,
    installed: hooks::Installed,
    /// The world map's hook is in (worldmap.rs).
    installed_map: bool,
    /// Mouse: camera functions checked and raw input found.
    cam_ok: bool,
    /// The camera was asked to turn in frame `cam_frame`, to `cam_target`.
    cam_pending: bool,
    wheel_ptr: (f32, f32),
    wheel_was_open: bool,
    ids: Ids,
    /// Zoomed-aim slow-down from the field of view (set by the slow tick, which has the game).
    zoom: f32,
    /// The per-frame step runs from the game's pad update.
    frame_driven: bool,
    last_frame_step: u64,
    /// The frame of the last camera request and its target (heading, pitch).
    cam_frame: Option<u32>,
    cam_target: (f32, f32),
    /// Weapon slots (weapons.rs): installed, the slots, what equip calls are queued this tick.
    weapons_ok: bool,
    slots: crate::weapons::Slots,
    /// Menu hover (menu.rs): installed, our own pointer.
    menu_ok: bool,
    menu_ptr: (f32, f32),
    pause_probe_at: u64,
    menu_confirm: crate::menu_confirm::MenuConfirm,
    menu_on: bool,
    phone_on: bool,
    phone_scan_at: u64,
    phone_click_down: bool,
    phone_accept_until: u64,
    phone_navigation: crate::phone_navigation::PhoneNavigation,
    /// When the weapon wheel's key was last held; a blocked wheel step was logged.
    wheel_key_ms: u64,
    wheel_ui_noted: bool,
    /// Keys hold the right stick (`pad:RS_*`).
    rstick_keys: bool,
    /// A pad is played with, or the keys are the mod menu's: the mappings hold the game's lists, not
    /// ours ([`swap_lists`]), and no key is down.
    pad: bool,
    /// When the prompts are made once more after that changed (the routing is rebuilt by then).
    prompts_at: u64,
}

/// Actions the mouse drives.
#[derive(Default, Clone, Copy)]
struct Ids {
    wheel: Option<usize>,
    look_lr: Option<usize>,
    look_ud: Option<usize>,
    wheel_x: [Option<usize>; 2],
    wheel_y: [Option<usize>; 2],
}

// --- The state, shared by the per-frame step and the slow work ----------------------------

/// The state, behind a try-lock: the per-frame step (from the game's pad update, see
/// [`hooks::set_frame_hook`]) skips a frame rather than wait; the slow paths (start-up,
/// unload) wait.
struct Shared {
    busy: std::sync::atomic::AtomicBool,
    cell: std::cell::UnsafeCell<Option<Controls>>,
}
// SAFETY: every access goes through `busy`.
unsafe impl Sync for Shared {}

static CONTROLS: Shared = Shared { busy: std::sync::atomic::AtomicBool::new(false), cell: std::cell::UnsafeCell::new(None) };

impl Shared {
    fn try_with<R>(&self, f: impl FnOnce(&mut Controls) -> R) -> Option<R> {
        if self.busy.compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed).is_err() {
            return None;
        }
        // SAFETY: we hold `busy`.
        let r = unsafe { (*self.cell.get()).as_mut().map(f) };
        self.busy.store(false, Ordering::Release);
        r
    }
    fn set(&self, k: Option<Controls>) {
        while self.busy.compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed).is_err() {
            std::hint::spin_loop();
        }
        // SAFETY: we hold `busy`.
        unsafe { *self.cell.get() = k };
        self.busy.store(false, Ordering::Release);
    }
}

/// Called by the pad-update hook once per game frame.
fn on_frame() {
    CONTROLS.try_with(|k| {
        k.last_frame_step = host::now_ms();
        swap_lists(k);
        tick(k);
        runtime::frame(k);
    });
}

// --- Mouse wheel ---------------------------------------------------------------------

// Keep raw scroll units and legacy wheel-key steps in the same sample.
static WHEEL: AtomicU64 = AtomicU64::new(0);
/// How long the game's reads are kept before they tell whether the safe drill is on.
const DRILL_WATCH_MS: u64 = 120;
/// The pressure key is an Alt key (the window procedure keeps Alt from opening the system menu).
static PRESSURE_ALT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The step wants the Windows cursor out (a menu, `[mouse] menu_cursor`); the window procedure
/// (on the window's thread, which owns the cursor's show count) does it and notes it in CURSOR_OUT.
static CURSOR_WANT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// C3FPV: a menu of ours wants it ([`crate::set_pointer`]).
pub(crate) static POINTER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static CURSOR_OUT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A message of the title's window, on the window's thread: the cursor out for a menu or hidden
/// while the mouse is the camera's, the wheel's notches, Alt kept from the system menu. Some: the
/// answer, and the title's window procedure is not to see it.
pub fn window_message(hwnd: host::os::Hwnd, msg: u32, wparam: usize, lparam: isize) -> Option<isize> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{HTCLIENT, SC_KEYMENU, WM_MOUSEWHEEL, WM_SETCURSOR, WM_SYSCOMMAND};
    // The menu's cursor: out while a menu is up, back (hidden) when the menu closes; the arrow
    // over the game's picture.
    let want = cursor_wanted();
    if want && (!CURSOR_OUT.load(Ordering::Relaxed) || host::os::cursor_pinned()) {
        host::os::cursor_out();
        CURSOR_OUT.store(true, Ordering::Relaxed);
    } else if !want && CURSOR_OUT.swap(false, Ordering::Relaxed) {
        host::os::cursor_back(hwnd);
    }
    if msg == WM_SETCURSOR && (lparam & 0xFFFF) as u32 == HTCLIENT {
        if want {
            host::os::cursor_arrow();
            return Some(1);
        }
        if crate::mouse::held() {
            host::os::cursor_none();
            return Some(1);
        }
    }
    // Alt let go on its own opens the window's system menu, which stops the game until Esc:
    // not while Alt is the pressure key.
    if msg == WM_SYSCOMMAND && wparam & 0xFFF0 == SC_KEYMENU as usize && PRESSURE_ALT.load(Ordering::Relaxed) {
        return Some(0);
    }
    if msg == WM_MOUSEWHEEL && host::os::focused_window().is_some() {
        let delta = i32::from(((wparam >> 16) as u16) as i16);
        let _ = WHEEL.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |sample| {
            let steps = (sample as i32).saturating_add(delta.signum());
            let units = ((sample >> 32) as i32).saturating_add(delta);
            Some((u64::from(units as u32) << 32) | u64::from(steps as u32))
        });
    }
    None
}

/// C3MENU3: whether there is a player character: the title's world is loaded.
pub fn world() -> bool {
    let base = host::hooks::game_base();
    // SAFETY: the supported image is mapped at its base (0: none is), a plain read of its data.
    base != 0 && unsafe { !((base + LOCAL_PLAYER) as *const *const u8).read().is_null() }
}

/// C3MENU3: whether the title's pause menu is open.
pub fn in_pause_menu() -> bool {
    let base = host::hooks::game_base();
    base != 0 && crate::menu::pause_menu_open(base)
}

/// A menu has the cursor: it is out, or about to be.
pub fn cursor_wanted() -> bool {
    CURSOR_WANT.load(Ordering::Relaxed) || POINTER.load(Ordering::Relaxed)
}

fn has_fishing_binding(base: usize, id: usize) -> bool {
    // SAFETY: the supported title is mapped and mappings() validates the current list.
    let maps = unsafe { mappings(base, id) };
    maps.into_iter().any(|mapping| crate::peek::r8(mapping + 0x41) == 1)
}

// --- Player state ----------------------------------------------------------------------

/// (state name, vehicle kind byte). The kind maps to a section through `kind.N` options.
unsafe fn play_state(base: usize) -> (bool, bool, bool, u8) {
    let player = ((base + LOCAL_PLAYER) as *const *const u8).read();
    if player.is_null() {
        return (false, false, false, 0);
    }
    let gameplay_pad: unsafe extern "system" fn(*const u8, u8) -> *const u8 =
        std::mem::transmute(base + GAMEPLAY_PAD_OF_PED);
    let own_pad = gameplay_pad(player, 1) as usize == base + PAD_ONE;
    let vehicle_of: unsafe extern "system" fn(u32) -> *const u8 = std::mem::transmute(base + VEHICLE_OF_PED);
    let vehicle = vehicle_of(player.add(0x9C).cast::<u32>().read_unaligned());
    if vehicle.is_null() {
        return (own_pad, false, false, 0);
    }
    let driver_of: unsafe extern "system" fn(u32) -> *const u8 = std::mem::transmute(base + DRIVER_OF_VEHICLE);
    let driver = driver_of(vehicle.add(0x9C).cast::<u32>().read_unaligned()) == player;
    (own_pad, true, driver, vehicle.add(0xFA).read())
}

fn state_name(cfg: &Config, own_pad: bool, in_vehicle: bool, driver: bool, kind: u8) -> &'static str {
    if !own_pad {
        return "menu";
    }
    if !in_vehicle {
        return "foot";
    }
    if !driver {
        return "passenger";
    }
    match cfg.kind_section(kind) {
        Some("car") => "car",
        Some("motorbike") => "motorbike",
        Some("bicycle") => "bicycle",
        Some("boat") => "boat",
        Some("heli") => "heli",
        Some("plane") => "plane",
        _ => "vehicle",
    }
}

// --- Bindings file -----------------------------------------------------------------------

impl Controls {
    fn action_id(&self, name: &str) -> Option<usize> {
        // `ID_<hex>`: an action by its index (the ones with no known name, #xxx in the dump).
        if let Some(hex) = name.strip_prefix("ID_") {
            return usize::from_str_radix(hex, 16).ok().filter(|&i| i < self.hashes.len());
        }
        let h = host::joaat(&format!("INPUT_{name}"));
        self.hashes.iter().position(|&x| x == h)
    }

    /// Takes the bindings when they changed (`bindings.rs` reads the file).
    fn load_config(&mut self) {
        let version = crate::bindings::version();
        if version == self.cfg_version {
            return;
        }
        self.cfg_version = version;
        let mut cfg = (*crate::bindings::current()).clone();
        let missing = cfg.resolve(|n| self.action_id(n));
        if !missing.is_empty() {
            self.log.line(&format!("not in the title's action table (left out): {}", missing.join(" ")));
        }
        self.keys = cfg.keys();
        PRESSURE_ALT.store(matches!(cfg.pressure_key, Some(0x12 | 0xA4 | 0xA5)), Ordering::Relaxed);
        self.cfg = std::sync::Arc::new(cfg);
    }
}

// --- Per frame ---------------------------------------------------------------------------

/// Square root without libm (Newton steps from a bit-level guess).
fn sqrt(v: f32) -> f32 {
    if v <= 0.0 {
        return 0.0;
    }
    let mut x = f32::from_bits((v.to_bits() >> 1) + 0x1FBD_1DF5);
    for _ in 0..3 {
        x = 0.5 * (x + v / x);
    }
    x
}

/// The mouse: the camera (direct requests or look actions), or the weapon wheel's pointer.
#[allow(clippy::too_many_arguments)]
fn mouse(k: &mut Controls, m: Mouse, base: usize, state: &str, aim: bool, wheel_held: bool, dx: i32, dy: i32, values: &mut BTreeMap<usize, f32>) {
    // The wheel is open while a key holds its action or the pad's LB (Tab = pad:LB).
    let wheel_open = wheel_held || k.ids.wheel.is_some_and(|id| values.contains_key(&id));
    if wheel_open {
        if !k.wheel_was_open {
            k.wheel_ptr = (0.0, 0.0);
        }
        k.wheel_was_open = true;
        let s = 0.004 * m.wheel_sensitivity;
        let (mut x, mut y) = (k.wheel_ptr.0 + dx as f32 * s, k.wheel_ptr.1 + dy as f32 * s);
        let len2 = x * x + y * y;
        let len = sqrt(len2);
        if len > 1.0 {
            x /= len;
            y /= len;
        }
        k.wheel_ptr = (x, y);
        if len > 0.3 {
            for (ids, v) in [(k.ids.wheel_x, x), (k.ids.wheel_y, y)] {
                for id in ids.into_iter().flatten() {
                    *values.entry(id).or_insert(0.0) += v;
                }
            }
            // Also as the right stick (stick y: down is +, like the mouse).
            hooks::set_right_stick(Some((x, y)));
        } else {
            hooks::set_right_stick(None);
        }
        return;
    }
    if k.wheel_was_open {
        hooks::set_right_stick(None);
    }
    k.wheel_was_open = false;
    let mut mult = m.sensitivity;
    if state != "foot" {
        mult *= m.vehicle_sensitivity;
    }
    if aim {
        mult *= m.aim_sensitivity;
        if m.zoom_scale {
            mult *= k.zoom;
        }
    }
    let ydir = if m.invert_y { 1.0 } else { -1.0 };
    match m.camera {
        CameraMode::Direct if k.cam_ok => {
            // SAFETY: the game thread, functions checked at start.
            let frame = unsafe { camera::frame(base) };
            let same_frame = k.cam_frame == Some(frame);
            if !same_frame {
                k.cam_pending = false;
            }
            if dx == 0 && dy == 0 {
                return;
            }
            let r = camera::RADIANS_PER_COUNT * mult;
            let (dh, dp) = (-(dx as f32) * r, ydir * dy as f32 * r * m.vertical_sensitivity);
            // Several ticks in one frame: add onto this frame's request (the camera hasn't
            // moved yet, so reading it again would drop the earlier movement). New frame:
            // start from where the camera is now.
            let (h, p) = if same_frame && k.cam_pending {
                k.cam_target
            } else {
                // SAFETY: as above.
                unsafe { camera::relative(base) }
            };
            // SAFETY: as above.
            k.cam_target = unsafe { camera::turn(base, h, p, dh, dp) };
            k.cam_frame = Some(frame);
            k.cam_pending = true;
        }
        CameraMode::Look => {
            // Stick-like: counts per tick to a deflection (full at ~40 counts a frame).
            let s = 0.025 * mult;
            let (x, y) = ((dx as f32 * s).clamp(-1.0, 1.0), (-ydir * dy as f32 * s * m.vertical_sensitivity).clamp(-1.0, 1.0));
            for (id, v) in [(k.ids.look_lr, x), (k.ids.look_ud, y)] {
                if let Some(id) = id {
                    if v != 0.0 {
                        *values.entry(id).or_insert(0.0) += v;
                    }
                }
            }
        }
        _ => {}
    }
}

/// Hidden mappings (not in the action table) that belong with one action, by binding id
/// (0x20000 + the control's index, as the F11 dump's `ctl`): they go to that action's native
/// key instead of the arrow their D-pad source would give them.
/// * 0x20103: INPUT_PHONE_CAMERA, not in the action table: a timed (`steps`) mapping on the
///   D-pad up, in the input context that holds the D-pad's long presses (with
///   SELECT_RADAR_MODE's). Held, it opens the Waink app; on PHONE's key, one key does the tap
///   (PHONE) and the hold, as the pad's button does.
/// * 0x2021E: PHONE's own mapping in another input context.
/// * 0x20234, 0x2013A, 0x200A1: the radar's (the D-pad down) SELECT_RADAR_MODE (timed: held
///   shows nearby locations), MAINTAIN_RADAR_MODE and REVEAL_HUD (a tap shows the minimap) in
///   other input contexts.
const HIDDEN_BY_BINDING: [(u32, &str); 5] = [
    (0x20103, "PHONE"),
    (0x2021E, "PHONE"),
    (0x20234, "SELECT_RADAR_MODE"),
    (0x2013A, "MAINTAIN_RADAR_MODE"),
    (0x200A1, "REVEAL_HUD"),
];

/// The door / safe keypad's buttons: hidden mappings on one D-pad direction each, made when a
/// keypad opens (binding ids as above). They go to W / S / A / D instead of the arrows: the
/// player can't walk while a keypad is open, and Space presses the digit. Its left (0x2014A)
/// would otherwise go with the other D-pad-left-only mappings to the radio menu's key (F15).
/// (The menus' functions on those keys, wherever the player has them.)
const KEYPAD_BY_BINDING: [(u32, u16); 4] = [(0x201F6, 0x57), (0x2010E, 0x53), (0x2014A, 0x41), (0x20269, 0x44)];

/// The slow work (the bindings taken, caught mappings, the native keys), a few times a second.
/// `fov`: the gameplay camera's field of view (0 = unknown).
fn slow_tick(fov: f32, k: &mut Controls) {
    let now = host::now_ms();
    // Mappings outside the action table, caught as the game walks them (srclookup), rebound to
    // the native key of the action they stand in for, as every action mapping is:
    // * only LB: the weapon wheel's input context (one keeps the wheel open while held) ->
    //   OPEN_WHEEL_MENU's key;
    // * L3 + R3 together: focus mode's combo in another context (aiming: focus dropped after
    //   about a second with only the action table's mapping on the key) -> SPECIAL_ABILITY's key.
    // Other L3 / R3 mappings are logged once and left alone.
    if !k.pad {
        let caught = crate::srclookup::take_lb_mappings();
        let key_of = |n: &str| k.cfg.keybind.iter().find(|(a, _)| a == n).map(|&(_, c)| c);
        let wheel_key = key_of("OPEN_WHEEL_MENU");
        let focus_key = key_of("SPECIAL_ABILITY");
        // The D-pad's left: its hidden mappings (the vehicle / radio menu's hold) go to a spare
        // key, F15, that nothing else is on: the default file toggles it with Q in vehicles
        // and holds it with the left arrow (key:F15), without the arrow's indicator.
        let left_key = Some(0x7Eu16);
        if !caught.is_empty() {
            let base = host::hooks::game_base();
            for m in caught {
                // SAFETY: a live mapping object the game's own walk just passed (0x60 bytes),
                // its source list checked before use; the new list comes from the game's
                // allocator, as for the action mappings.
                let line = unsafe {
                    let binding = ((m + 0x18) as *const u32).read_unaligned();
                    let cur = ((m + 0x10) as *const usize).read_unaligned();
                    if k.lookup_seen.contains(&(m, cur)) || k.lbmaps.iter().any(|&(mm, mine, _)| mm == m && mine == cur) {
                        continue;
                    }
                    if k.lookup_seen.len() < 512 {
                        k.lookup_seen.push((m, cur));
                    }
                    let mut srcs = Vec::new();
                    let mut count = 0usize;
                    let mut entries = 0usize;
                    if ptr_ok(cur) {
                        count = ((cur + 4) as *const u32).read_unaligned() as usize;
                        entries = ((cur + 8) as *const usize).read_unaligned();
                        if count <= 8 && ptr_ok(entries) {
                            for i in 0..count {
                                srcs.push(((entries + 12 * i) as *const u32).read_unaligned());
                            }
                        }
                    }
                    let only_lb = !srcs.is_empty() && srcs.iter().all(|&v| v == 0x3008);
                    let focus = srcs.contains(&0x300A) && srcs.contains(&0x300D) && srcs.iter().all(|&v| v == 0x300A || v == 0x300D);
                    let only_left = !srcs.is_empty() && srcs.iter().all(|&v| v == 0x3003);
                    let only_up = !srcs.is_empty() && srcs.iter().all(|&v| v == 0x3000);
                    let only_down = !srcs.is_empty() && srcs.iter().all(|&v| v == 0x3002);
                    let only_right = !srcs.is_empty() && srcs.iter().all(|&v| v == 0x3001);
                    // A hidden mapping known by its binding goes to the native key of the
                    // action it belongs with (when that action has one), before the
                    // by-source rules below.
                    let by_binding = HIDDEN_BY_BINDING.iter().find(|&&(b, _)| b == binding).and_then(|&(_, a)| key_of(a));
                    let keypad = KEYPAD_BY_BINDING.iter().find(|&&(b, _)| b == binding).map(|&(_, vk)| k.cfg.moved("menu", vk));
                    let (tag, key) = if by_binding.is_some() {
                        ("DPADMAP", by_binding)
                    } else if keypad.is_some() {
                        ("KEYPADMAP", keypad)
                    } else if only_lb {
                        ("WHEELMAP", wheel_key)
                    } else if focus {
                        ("FOCUSMAP", focus_key)
                    } else if only_left {
                        ("RADIOMAP", left_key)
                    } else if only_up {
                        ("DPADMAP", Some(0x26u16))
                    } else if only_down {
                        ("DPADMAP", Some(0x28u16))
                    } else if only_right {
                        ("DPADMAP", Some(0x27u16))
                    } else {
                        ("LOOKUP", None)
                    };
                    let mut what = String::from("left alone");
                    if let (Some(key), true) = (key, count <= 4 && srcs.len() == count) {
                        let third = |i: usize| ((entries + 12 * i + 8) as *const u32).read_unaligned();
                        let wanted = (0..count).map(|i| [u32::from(key), 0xF000, third(i)]).collect();
                        if let Some(list) = list_of(&mut k.lists, base, cur, wanted) {
                            ((m + 0x10) as *mut usize).write_unaligned(list);
                            match k.lbmaps.iter().position(|&(mm, _, _)| mm == m) {
                                Some(i) => k.lbmaps[i] = (m, list, k.lbmaps[i].2),
                                None => k.lbmaps.push((m, list, cur)),
                            }
                            mark_routing(base);
                            what = format!("rebound to {} (native)", config::key_name(key));
                        }
                    }
                    format!("{tag} mapping {m:#x} binding {binding:x} sources {srcs:x?}: {what}")
                };
                k.lookup_lines += 1;
                if k.lookup_lines <= 300 {
                    k.log.line(&line);
                }
            }
            // The hook stays: a vehicle's mappings (the radio menu's hold) are made when the
            // player gets in, after the start-up walk. A rebound mapping no longer holds a
            // watched source, so the hook passes it straight through from then on.
        }
    }
    // Weapon slots: the inventory read again every 2 s on foot.
    if k.weapons_ok && k.state == "foot" && now.saturating_sub(k.slots.synced_ms) >= 2000 {
        if let Some(l) = k.slots.sync(host::hooks::game_base(), now) {
            k.log.line(&l);
        }
    }
    k.load_config();
    k.zoom = if fov > 1.0 { (fov / 50.0).clamp(0.05, 1.0) } else { 1.0 };
    if k.prompts_at != 0 && now >= k.prompts_at {
        k.prompts_at = 0;
        crate::glyphs::make_prompts_again();
    }

    let base_now = host::hooks::game_base();
    // KEYBIND (native keyboard). The game has a keyboard device (0x149AB1BC0) that it polls
    // but never attaches to the player's controls, and no action has a key in its bindings.
    // We attach the device once (0x041C9310) and gives each action in [native] its own
    // source list holding the key (source category 0x0000 = keyboard, the VK code), then
    // marks the routing for rebuild (0x01BA5250); the game drives the action from then on.
    //
    // Layout (read from 0x141405630 / 0x141405790 / 0x1452467C0): action+0x00 is
    // {cap, count, ptr} of mapping pointers; mapping+0x10 points at a source list
    // {u32, u32 count, entries*} with 12-byte entries {source, second source (0xF000 = none),
    // u32}. The list belongs to the control preset and is shared by every action using that
    // preset mapping, so it is never edited: the mapping is pointed at a list of ours
    // instead. The mapping's per-source arrays were sized for the original count, so the
    // list of ours always has exactly that many entries (all the same key).
    if !k.pad {
        const KEYBOARD_DEVICE: usize = 0x09AB_1BC0;
        const GET_DEVICE_ID: usize = 0x0545_79F0;
        const ATTACH_DEVICE: usize = 0x041C_9310;
        const MAPPER: usize = 0x0AB7_7B90;
        let mut want: BTreeMap<usize, u16> = BTreeMap::new();
        let mut want_combo: BTreeMap<usize, u16> = BTreeMap::new();
        // `ACTION-` / `ACTION+`: one half of a stick axis on a key (both halves -> one list).
        let mut want_axis: BTreeMap<usize, Vec<(u16, bool)>> = BTreeMap::new();
        for (n, c) in &k.cfg.keybind {
            let half = n.strip_suffix('-').map(|b| (b, true)).or_else(|| n.strip_suffix('+').map(|b| (b, false)));
            if let Some((bare, neg)) = half {
                if let Some(id) = k.action_id(bare) {
                    let v = want_axis.entry(id).or_default();
                    if !v.iter().any(|&(kc, ng)| kc == *c && ng == neg) {
                        v.push((*c, neg));
                    }
                }
                continue;
            }
            if let Some(id) = k.action_id(n) {
                if let Some(first) = want.get(&id) {
                    // A spare key (F13-F24) as an action's second key: its combo partner. A
                    // pad combo (focus mode: L3 + R3) needs two different sources held; one key
                    // in both entries fires once but never counts as held. The second entry
                    // gets the spare key, which a `key:` alias holds with the first.
                    if first != c && (0x7C..=0x87).contains(c) && !want_combo.contains_key(&id) {
                        want_combo.insert(id, *c);
                    } else if first != c && k.native_warned.insert(id | 0x1000_0000) {
                        let l = format!(
                            "KEYBIND {n}: one key per action ({} kept, {} ignored); use a key: alias for more",
                            config::key_name(*first),
                            config::key_name(*c)
                        );
                        k.log.line(&l);
                    }
                } else {
                    want.insert(id, *c);
                }
            }
        }
        // Not while the game has a full rebind pending (it would replace the mappings).
        // SAFETY: a flag byte in the mapped image.
        let rebind_pending = unsafe { ((base_now + MAPPER + 0x2788) as *const u8).read_volatile() } != 0;
        let mut changed = false;
        let (mut fresh, mut again) = (0u32, 0u32);
        // SAFETY: game functions at their checked addresses, called with the game's own
        // objects; every pointer is checked before it is followed, and a mapping is only
        // touched while it is in its action's current mapping array.
        unsafe {
            if !want.is_empty() && !k.kb_attached {
                let get_id: unsafe extern "system" fn(usize) -> u8 = std::mem::transmute(base_now + GET_DEVICE_ID);
                let dev = get_id(base_now + KEYBOARD_DEVICE);
                if dev < 32 {
                    let attach: unsafe extern "system" fn(u8) = std::mem::transmute(base_now + ATTACH_DEVICE);
                    attach(dev);
                    k.kb_dev = dev;
                }
                k.kb_attached = true;
                let l = format!("KEYBIND keyboard device id {dev} {}", if dev < 32 { "attached to the player's mapper" } else { "not registered: not attached" });
                k.log.line(&l);
            }
            // Undo actions no longer wanted, or whose key changed.
            let stale: Vec<usize> = k
                .keybound
                .iter()
                .filter(|(id, b)| want.get(id) != Some(&b.0) || want_combo.get(id) != k.keycombo.get(id))
                .map(|(id, _)| *id)
                .collect();
            for id in stale {
                let (_, lists) = k.keybound.remove(&id).unwrap();
                k.keycombo.remove(&id);
                changed |= restore_lists(base_now, id, &lists);
                let l = format!("KEYBIND {} back to its controller binding", table_name(id));
                k.log.line(&l);
            }
            if !rebind_pending {
                for (&id, &key) in &want {
                    let maps = mappings(base_now, id);
                    if maps.is_empty() {
                        if k.native_warned.insert(id | 0x2000_0000) {
                            let l = format!("KEYBIND {}: no mapping (not bound in this control scheme); skipped", table_name(id));
                            k.log.line(&l);
                        }
                        continue;
                    }
                    let known = k.keybound.contains_key(&id);
                    let second = want_combo.get(&id).copied();
                    match second {
                        Some(c2) => {
                            k.keycombo.insert(id, c2);
                        }
                        None => {
                            k.keycombo.remove(&id);
                        }
                    }
                    let rec = k.keybound.entry(id).or_insert((key, Vec::new()));
                    for m in maps {
                        let cur = ((m + 0x10) as *const usize).read_unaligned();
                        if rec.1.iter().any(|&(mine, _)| mine == cur) {
                            continue;
                        }
                        if !ptr_ok(cur) {
                            continue;
                        }
                        let count = ((cur + 4) as *const u32).read_unaligned() as usize;
                        let entries = ((cur + 8) as *const usize).read_unaligned();
                        if count == 0 || count > 4 || !ptr_ok(entries) {
                            continue;
                        }
                        let key_at = |i: usize| if i > 0 { second.unwrap_or(key) } else { key };
                        let third = |i: usize| ((entries + 12 * i + 8) as *const u32).read_unaligned();
                        let wanted = (0..count).map(|i| [u32::from(key_at(i)), 0xF000, third(i)]).collect();
                        let Some(list) = list_of(&mut k.lists, base_now, cur, wanted) else { continue };
                        ((m + 0x10) as *mut usize).write_unaligned(list);
                        rec.1.push((list, cur));
                        changed = true;
                        if known { again += 1 } else { fresh += 1 }
                    }
                }
            }
            // Axis halves: one list per mapping with an entry per half, the entry's flag byte
            // (low byte of the third field) 1 = negative half, 0 = positive half, as the game's
            // own stick entries (GAME_MENU_STICK_UP: 0x3011 / 1; _DOWN: 0x3011 / 0).
            let stale_axis: Vec<usize> = k.axisbound.iter().filter(|(id, b)| want_axis.get(id) != Some(&b.0)).map(|(id, _)| *id).collect();
            for id in stale_axis {
                let (_, lists) = k.axisbound.remove(&id).unwrap();
                changed |= restore_lists(base_now, id, &lists);
            }
            if !rebind_pending {
                for (&id, halves) in &want_axis {
                    let maps = mappings(base_now, id);
                    if maps.is_empty() {
                        if k.native_warned.insert(id | 0x2000_0000) {
                            let l = format!("KEYBIND {}: no mapping (not bound in this control scheme); skipped", table_name(id));
                            k.log.line(&l);
                        }
                        continue;
                    }
                    let rec = k.axisbound.entry(id).or_insert((halves.clone(), Vec::new()));
                    for m in maps {
                        let cur = ((m + 0x10) as *const usize).read_unaligned();
                        if rec.1.iter().any(|&(mine, _)| mine == cur) || !ptr_ok(cur) {
                            continue;
                        }
                        let count = ((cur + 4) as *const u32).read_unaligned() as usize;
                        let entries = ((cur + 8) as *const usize).read_unaligned();
                        if count == 0 || count > 4 || !ptr_ok(entries) {
                            continue;
                        }
                        let third0 = ((entries + 8) as *const u32).read_unaligned() & 0xFFFF_FF00;
                        let n = halves.len();
                        // The game sizes a mapping's per-entry state by its own list: a list of
                        // another length overruns it (crash). Same length only.
                        if n != count {
                            if k.native_warned.insert(id | 0x4000_0000) {
                                let l = format!("KEYBIND {}: {n} axis halves but the game's list has {count} entr(y/ies); skipped", table_name(id));
                                k.log.line(&l);
                            }
                            continue;
                        }
                        let wanted = halves.iter().map(|&(key, neg)| [u32::from(key), 0xF000, third0 | u32::from(neg)]).collect();
                        let Some(list) = list_of(&mut k.lists, base_now, cur, wanted) else { continue };
                        ((m + 0x10) as *mut usize).write_unaligned(list);
                        rec.1.push((list, cur));
                        changed = true;
                        fresh += 1;
                    }
                }
            }
            if changed {
                mark_routing(base_now);
                let l = format!(
                    "KEYBIND {fresh} actions bound to keys, {again} bound again after the game rebuilt them; routing marked for rebuild"
                );
                k.log.line(&l);
                if fresh > 0 && !std::mem::replace(&mut k.keys_logged, true) {
                    let mut by_key: BTreeMap<u16, Vec<String>> = BTreeMap::new();
                    for (id, (key, _)) in &k.keybound {
                        by_key.entry(*key).or_default().push(table_name(*id));
                    }
                    for (key, names) in by_key {
                        let l = format!("KEYBIND {} = {}", config::key_name(key), names.join(" "));
                        k.log.line(&l);
                    }
                }
            }
        }
    }

    // The per-frame step: if the pad update stopped calling it for a second, run it from here.
    let stalled = k.frame_driven && now.saturating_sub(k.last_frame_step) > 1000 && k.last_frame_step != 0;
    if !k.frame_driven || stalled {
        tick(k);
    }
}

/// The per-frame step: keys, state, actions, mouse.
fn tick(k: &mut Controls) {
    let base = host::hooks::game_base();
    if base == 0 {
        return;
    }
    let now = host::now_ms();

    // Keys. The game's keyboard table has the keyboard (only while the game has focus);
    // mouse buttons come from Windows while the game's window is in front.
    // With a pad played with: as with another window in front.
    let focus = host::os::focused_window().filter(|_| !crate::pad_in_use());
    // Scroll notches become key presses one at a time: each press lasts wheel_ms, then the key
    // stays up for a gap before the next, and at most 2 notches wait (a fast spin is 1-2
    // steps, not a jump through the whole list).
    let wheel_sample = WHEEL.swap(0, Ordering::Relaxed);
    let wheel_delta = (wheel_sample >> 32) as i32;
    let wheel = wheel_sample as i32;
    if wheel != 0 {
        if k.wheel_queue.signum() != wheel.signum() {
            k.wheel_queue = 0;
        }
        k.wheel_queue = (k.wheel_queue + wheel).clamp(-2, 2);
    }
    if k.wheel_queue != 0 && now >= k.wheel_next {
        let i = if k.wheel_queue > 0 { 0 } else { 1 };
        k.wheel_until[i] = now + k.cfg.wheel_ms;
        k.wheel_next = now + k.cfg.wheel_ms + k.cfg.wheel_gap_ms;
        k.wheel_queue -= k.wheel_queue.signum();
        // In a menu the notch moves the selection: the hover leaves it there until the mouse moves.
        if k.menu_on {
            crate::menu::wheel_moved();
        }
    }
    let table = if k.pad { host::KeyTable([0; 256]) } else { host::read_game_keyboard() };
    let mut held: Vec<u16> = Vec::new();
    for &code in k.keys.iter().filter(|_| !k.pad) {
        let down = match code {
            config::WHEEL_UP => now < k.wheel_until[0],
            config::WHEEL_DOWN => now < k.wheel_until[1],
            c if config::is_mouse_button(c) => focus.is_some() && host::os::async_key_down(i32::from(c)),
            // Extended keys: also as the OS has them (some hosts give the game their scan codes
            // without the 0xE0, so the game's table has them as numpad keys).
            c @ (0x21..=0x28 | 0x2D | 0x2E) => {
                table.0[usize::from(c)] & KEY_DOWN != 0
                    || (focus.is_some() && !(matches!(c, 0x25..=0x28) && crate::arrows_away()) && host::os::async_key_down(i32::from(c)))
            }
            // The same hosts put an arrow / navigation key in the game's table as its numpad
            // twin too (Right arrow = Num6): a numpad key counts only when the OS doesn't have
            // its twin down, or has the numpad key itself down.
            c @ (0x60..=0x69 | 0x6E) if focus.is_some() && numpad_twin(c).is_some_and(|t| host::os::async_key_down(i32::from(t))) => {
                table.0[usize::from(c)] & KEY_DOWN != 0 && host::os::async_key_down(i32::from(c))
            }
            c => table.0[usize::from(c)] & KEY_DOWN != 0,
        };
        if down {
            held.push(code);
        }
    }

    // State.
    // SAFETY: the supported image is mapped at `base`; plain reads of the game's player data.
    let (own_pad, in_vehicle, driver, kind) = unsafe { play_state(base) };
    let state = state_name(&k.cfg, own_pad, in_vehicle, driver, kind);
    // The trigger pressure note, once per load into the world.
    // SAFETY: as above.
    let world = unsafe { !((base + LOCAL_PLAYER) as *const *const u8).read().is_null() };
    if world != k.world {
        k.world = world;
        k.log.line(if world { "WORLD loaded: there is a player character" } else { "WORLD gone (loading)" });
    }
    if !k.pad && k.pressure_note.due(world, state != "menu", now) && k.cfg.pressure_note {
        if let Some(key) = k.cfg.pressure_key {
            let text = crate::toast::text(&config::key_name(key));
            // SAFETY: the supported image is mapped at `base`; this is the per-frame step.
            match unsafe { crate::toast::post(base, &text) } {
                Ok(true) => {
                    k.pressure_note.done();
                    k.log.line(&format!("TOAST shown: {text}"));
                }
                Ok(false) => {}
                Err(e) => {
                    k.pressure_note.done();
                    k.log.line(&format!("TOAST not shown: {e}"));
                }
            }
        }
    }
    if state != k.state || (in_vehicle && kind != k.kind) {
        let l = format!("STATE {state}{}", if in_vehicle { format!(" (kind {kind})") } else { String::new() });
        k.log.line(&l);
        k.state = state;
        k.kind = kind;
        if !k.toggled.is_empty() {
            k.toggled.clear();
            k.log.line("TOGGLE all off (state changed)");
        }
    }
    // The world map (worldmap.rs): W A S D pan it, the wheel zooms it, a left-button drag pans
    // it; a left click without a drag does what [menu] says (accept: a waypoint).
    let on_map = !k.pad && state == "menu" && k.installed_map && crate::worldmap::open(now, 300);
    let mut map_click: Option<u16> = None;
    if on_map && !k.map_open {
        crate::worldmap::reset_cursor();
        k.log.line("MAP open: the mouse moves the map's cursor, a left drag pans, the wheel zooms");
    }
    if on_map {
        let dt = if k.map_open { now.saturating_sub(k.map_step_ms).min(100) } else { 0 };
        k.map_step_ms = now;
        let key = |c: u8| held.contains(&k.cfg.moved("menu", u16::from(c)));
        let (x, y) = (i32::from(key(b'D')) - i32::from(key(b'A')), i32::from(key(b'S')) - i32::from(key(b'W')));
        if (x, y) == (0, 0) || focus.is_none() {
            k.map_pan_run = None;
        } else {
            let start = k.map_pan_run.filter(|&(old_x, old_y, _)| (old_x, old_y) == (x, y)).map_or(now, |(_, _, start)| start);
            k.map_pan_run = Some((x, y, start));
            if dt != 0 {
                let (dx, dy) = crate::worldmap::keyboard_pan_step(x, y, now.saturating_sub(start), dt, k.cfg.map_pan_speed);
                crate::worldmap::pan(dx, dy);
            }
        }
        for (code, notch) in [(config::WHEEL_UP, 1), (config::WHEEL_DOWN, -1)] {
            if held.contains(&code) && !k.down.get(&code).copied().unwrap_or(false) {
                crate::worldmap::zoom(if k.cfg.map_wheel_invert { -notch } else { notch });
            }
        }
        let button = held.contains(&0x01);
        if button && !k.map_button {
            k.map_moved = 0;
            k.map_dragging = false;
        }
        if !button && k.map_button {
            // Released: a click if it didn't drag; either way the drag is over.
            if !k.map_dragging {
                map_click = Some(0x01);
            }
            k.map_dragging = false;
        }
        k.map_button = button;
        held.retain(|&c| c != 0x01);
    } else if k.map_open {
        k.map_pan_run = None;
        crate::worldmap::clear();
        k.map_button = false;
        k.map_dragging = false;
    }
    k.map_open = on_map;
    // Lockpick minigames (slim jim, hotwire): open while the game reads the LOCKPICK_* stick
    // actions (hooks.rs minigame_seen). The mouse is then a stick of its own: moved by the
    // mouse, held where it is left, inside the stick's circle; it drives the right-stick
    // actions (LOCKPICK_RIGHT_*, LOCKPICK_SINGLE_STICK_*) as their values, natively.
    const MG: [&str; 6] = [
        "LOCKPICK_LEFT_LR", "LOCKPICK_LEFT_UD", "LOCKPICK_RIGHT_LR", "LOCKPICK_RIGHT_UD",
        "LOCKPICK_SINGLE_STICK_LR", "LOCKPICK_SINGLE_STICK_UD",
    ];
    let mg_ids: Vec<Option<usize>> = MG.iter().map(|n| k.action_id(n)).collect();
    for (slot, id) in hooks::MINIGAME_STATES.iter().zip(&mg_ids) {
        // SAFETY: as for play_state; reads only.
        let st = id.and_then(|id| unsafe { hooks::action_state(base, id) }).unwrap_or(0);
        slot.store(st, Ordering::Relaxed);
    }
    let seen = hooks::MINIGAME_FRAME.load(Ordering::Relaxed);
    let minigame = seen != 0 && hooks::reads::frame().wrapping_sub(seen) <= 6;
    if minigame != k.mg_was {
        k.mg_was = minigame;
        k.mg_ptr = (0.0, 0.0);
        let l = format!("MINIGAME {} ({state})", if minigame { "open: mouse = right stick, WASD = left stick ([minigame] keys too)" } else { "closed" });
        k.log.line(&l);
    }
    // The camera cable at the safe (cable.rs): looked for while the game reads its push / pull.
    // SAFETY: as for play_state; reads only.
    hooks::CABLE_STATE.store(unsafe { hooks::action_state(base, crate::cable::MOVE) }.unwrap_or(0), Ordering::Relaxed);
    let seen = hooks::CABLE_FRAME.load(Ordering::Relaxed);
    let cable_watch = seen != 0 && state == "foot" && hooks::reads::frame().wrapping_sub(seen) <= 20;
    hooks::reads::set_tracking(hooks::reads::CABLE_READS, cable_watch);
    if !cable_watch {
        k.cable_watch_ms = 0;
    } else if k.cable_watch_ms == 0 {
        k.cable_watch_ms = now;
    }
    let cable = cable_watch && !minigame && now.saturating_sub(k.cable_watch_ms) >= DRILL_WATCH_MS
        && crate::cable::guiding(hooks::reads::read_recently);
    if cable != k.cable {
        k.cable = cable;
        k.cable_stick = Default::default();
        k.log.line(if cable { "CABLE guided: the mouse sideways = LOOK_LR" } else { "CABLE no longer guided" });
    }
    let cable_dt = now.saturating_sub(std::mem::replace(&mut k.cable_ms, now));
    // Menus (not the map): the pointer moves the focus (menu.rs). A left click only goes through
    // over something the pointer can focus (as the pointer last found it).
    let menu_here = k.menu_ok && k.cfg.mouse.menu_hover && state == "menu" && !on_map && focus.is_some();
    crate::menu::set_button(menu_here && k.menu_on && held.contains(&0x01));
    // Settings `<` / `>`, slider bars and the scrollbar take the left button instead of accept.
    let on_control = menu_here && k.menu_on && crate::menu::on_control();
    if on_control || (menu_here && k.menu_on && k.cfg.mouse.menu_click_on_item && !crate::menu::click_allowed()) {
        held.retain(|&c| c != 0x01);
    }
    // Their left / right steps: the native Left / Right keys, one press at a time.
    if menu_here && k.menu_on {
        k.lr_queue = (k.lr_queue + crate::menu::take_lr()).clamp(-10, 10);
    } else {
        k.lr_queue = 0;
    }
    if k.lr_queue != 0 && now >= k.lr_next {
        if let Some(code) = config::key_code(if k.lr_queue > 0 { "Right" } else { "Left" }) {
            k.key_taps.push((code, now, now + LR_HOLD_MS));
        }
        k.lr_next = now + LR_HOLD_MS + LR_GAP_MS;
        k.lr_queue -= k.lr_queue.signum();
    }
    let phone_sensitivity = k.cfg.mouse.phone_navigation_sensitivity;
    let phone_was = k.phone_on;
    if phone_sensitivity == 0.0 || focus.is_none() || !own_pad || minigame {
        k.phone_on = false;
        k.phone_scan_at = 0;
    } else if now >= k.phone_scan_at {
        k.phone_on = crate::phone_hud::visible(base);
        k.phone_scan_at = now + 50;
    }
    let phone_here = k.phone_on;
    let shop_ready = focus.is_some() && state == "foot" && !minigame && !phone_here;
    // The menus' second accept key, its previous tab and the title's own accept key.
    let (accept_key, tab_key) = (k.cfg.moved("menu", 0x20), k.cfg.moved("menu", 0x51));
    let enter = k.cfg.native_key("GAME_MENU_ACCEPT").unwrap_or(0x0D);
    let space = held.contains(&accept_key);
    let space_pressed = space && !k.down.get(&accept_key).copied().unwrap_or(false);
    let q_pressed = held.contains(&tab_key) && !k.down.get(&tab_key).copied().unwrap_or(false);
    let shop_accept_active = || !action_active(base, 0x29E) // FEED_MESSAGE_ACCEPT is a separate dialog.
        && (action_active(base, 0x1A9) || action_active(base, 0x18C)); // GAME_MENU_ACCEPT / FRONTEND_ACCEPT
    if !shop_ready {
        k.shop_hints = (false, false);
        k.shop_scan_at = 0;
    } else if space_pressed || q_pressed || now >= k.shop_scan_at {
        k.shop_hints = if crate::menu::shop_open(base) {
            (
                action_active(base, 0x1B1) || action_active(base, 0x1C5), // GAME_MENU_TAB_LEFT[_ALT]
                shop_accept_active(),
            )
        } else {
            (false, false)
        };
        k.shop_scan_at = now + 80;
    }
    let (shop_tabs, shop_accept) = k.shop_hints;
    runtime::set_shop_hints(shop_tabs, shop_accept);
    if shop_tabs {
        // In this shop context Q reaches the old Tab binding.
        let wheel = k.cfg.moved("every", 0x09);
        held.retain(|&code| code != wheel);
    }
    if !shop_accept || held.contains(&enter) {
        k.shop_confirm_until = 0;
    } else if space_pressed {
        k.shop_confirm_until = now + 65;
    }
    if now < k.shop_confirm_until && (!crate::menu::shop_open(base) || !shop_accept_active()) {
        k.shop_confirm_until = 0;
    }
    let picker_ready = world && shop_ready && !shop_accept
        && !held.contains(&k.cfg.moved("menu", 0xA2)); // Left Ctrl cancels by default.
    if !picker_ready {
        k.picker_open = false;
        k.picker_scan_at = 0;
    } else if now >= k.picker_scan_at || k.picker_confirm.fresh_press(space) {
        k.picker_open = picker_is_active(base);
        k.picker_scan_at = now + 80;
    }
    let picker_alias = k.picker_open && k.kb_dev < 32
        && k.cfg.keybind.iter().any(|(action, code)| action == "GAME_MENU_ACCEPT" && *code == enter);
    runtime::set_picker_space_hint(picker_alias);
    let confirm_item = k.picker_confirm.update(space, picker_alias && table.0.get(usize::from(enter)).is_none_or(|s| s & KEY_DOWN == 0),
        || picker_is_active(base));
    let phone_click = held.contains(&0x01);
    if !phone_here {
        k.phone_accept_until = 0;
    } else if phone_was && phone_click && !k.phone_click_down {
        k.phone_accept_until = now + k.cfg.tap_ms;
    }
    k.phone_click_down = phone_click;
    let phone_motion = if phone_here {
        camera::NATIVE_ON.store(false, Ordering::Release);
        Some(camera::take())
    } else {
        if phone_was {
            k.phone_navigation = Default::default();
            let _ = camera::take();
        }
        None
    };
    let phone_nav_key = phone_motion.and_then(|(dx, dy)| {
        let other_input = held.iter().any(|&code| matches!(code,
            0x01 | 0x02 | 0x0D | 0x25..=0x28 | 0xA2 | config::WHEEL_UP | config::WHEEL_DOWN));
        k.phone_navigation.update(now, dx, dy, phone_sensitivity, !phone_was || other_input)
    });
    let phone_menu = phone_here.then(|| k.cfg.chain("menu", false));
    // Reuse only the phone menu's mouse controls. Their gameplay bindings would fire
    // or change weapons behind the phone.
    let phone_mouse = |code| matches!(code, 0x01 | 0x02 | config::WHEEL_UP | config::WHEEL_DOWN);
    let hook_pressed = held.contains(&0x01) && !k.down.get(&0x01).copied().unwrap_or(false);
    let fishing_axes = if focus.is_some() && state == "foot" && !on_map && !minigame
        && !phone_here && !k.picker_open && !shop_tabs && !shop_accept
        && !crate::menu::system_paused(base)
    {
        if wheel_delta != 0 || hook_pressed
            || (now >= k.fishing_probe_at && (k.fishing_active || held.contains(&0x02)))
        {
            k.fishing_active = has_fishing_binding(base, crate::fishing::REEL_HORIZONTAL)
                && has_fishing_binding(base, crate::fishing::REEL_VERTICAL);
            k.fishing_probe_at = now + 80;
        }
        if k.fishing_active {
            // Consume both the raw detent and its queued synthetic scroll key.
            held.retain(|&code| !matches!(code, config::WHEEL_UP | config::WHEEL_DOWN));
            k.wheel_queue = 0;
            k.wheel_until = [0; 2];
            k.wheel_next = 0;
            let reads = crate::fishing::FishingReads::from_recent(hooks::reads::read_recently);
            let automatic = k.fishing_phase.update(now, reads, hook_pressed);
            if automatic != k.fishing_fast {
                k.log.line(if automatic {
                    "FISHING phase: hooked, automatic 90 deg/detent"
                } else {
                    "FISHING phase: cast, automatic 30 deg/detent"
                });
                k.fishing_fast = automatic;
            }
            let faster = automatic || host::os::async_key_down(0xA4); // Left Alt override
            k.fishing_wheel.update(now, wheel_delta, faster)
        } else {
            None
        }
    } else {
        k.fishing_active = false;
        None
    };
    hooks::reads::set_tracking(hooks::reads::FISHING_READS, k.fishing_active);
    if !k.fishing_active {
        k.fishing_wheel = crate::fishing::FishingWheel::default();
        k.fishing_phase = crate::fishing::FishingPhase::default();
        if k.fishing_fast {
            k.log.line("FISHING phase: left fishing, automatic 30 deg/detent");
            k.fishing_fast = false;
        }
    }
    if focus.is_none() {
        k.pause_probe_at = 0;
        runtime::set_paused_hint_scan(false);
    } else if now >= k.pause_probe_at {
        k.pause_probe_at = now + 80;
        runtime::set_paused_hint_scan(crate::menu::system_paused(base));
    }
    let file_confirm = k.menu_confirm.update(now, space, || {
        if focus.is_some() && own_pad && !minigame && !phone_here && !held.contains(&enter) {
            active_file_screen(base)
        } else {
            None
        }
    });
    let aim = k.cfg.aim_key.is_some_and(|a| held.contains(&a)) && !phone_here;
    let mut chain = k.cfg.chain(state, aim);
    // A key holding the weapon wheel (Tab = pad:LB): the [wheel] section first, no aim layer.
    let wheel_key = held.iter().any(|&c| {
        k.cfg.lookup(&chain, c).is_some_and(Config::holds_wheel)
            || k.cfg.keybind.iter().any(|(n, kc)| *kc == c && n == "OPEN_WHEEL_MENU")
    });
    if wheel_key {
        chain = k.cfg.with_wheel(k.cfg.chain(state, false));
        k.wheel_key_ms = now;
    }
    let aim = aim && !wheel_key;
    // C3NIGHT: Esc in the radio menu (closing.rs).
    if crate::closing::take_asked() && !k.toggled.is_empty() {
        k.toggled.clear();
        k.log.line("TOGGLE all off (its closing key)");
    }
    // `layer:` sections: from toggles that are on, then from held keys.
    let mut layers: Vec<String> = Vec::new();
    for (_, ts) in &k.toggled {
        for t in ts {
            if let What::Layer(n) = &t.what {
                layers.push(n.clone());
            }
        }
    }
    crate::closing::set(&k.cfg.closers(&layers));
    // The world map and the lockpick minigames have sections of their own, as layers.
    for (on, n) in [(on_map, "map"), (minigame, "minigame")] {
        if on && k.cfg.has_section(n) && !layers.iter().any(|l| l == n) {
            layers.push(String::from(n));
        }
    }
    for n in &layers {
        chain = k.cfg.with_layer(chain, n);
    }
    // Held keys' layers, looked up with the toggled ones in front (a layer's key can name
    // another layer, e.g. [radio] Mouse2 = layer:radio_tabs).
    let mut held_layers: Vec<String> = Vec::new();
    for &c in &held {
        if phone_here && phone_mouse(c) {
            continue;
        }
        if let Some(ts) = k.cfg.lookup(&chain, c) {
            for t in ts {
                if let (What::Layer(n), false) = (&t.what, t.toggle) {
                    if !layers.contains(n) && !held_layers.contains(n) {
                        held_layers.push(n.clone());
                    }
                }
            }
        }
    }
    for n in &held_layers {
        chain = k.cfg.with_layer(chain, n);
    }
    layers.extend(held_layers);
    runtime::set_layers(&layers);
    hooks::reads::next_frame();
    if k.map_state != state {
        k.map_state = state;
        let mut map = Vec::with_capacity(hooks::ACTIONS);
        for id in 0..hooks::ACTIONS {
            // SAFETY: as for play_state.
            if let Some(st) = unsafe { hooks::action_state(base, id) } {
                map.push((st, id));
            }
        }
        map.sort_unstable();
        hooks::reads::set_map(&map);
    }

    // Add up what the held keys drive.
    let mut values: BTreeMap<usize, f32> = BTreeMap::new();
    let mut buttons = 0u32;
    let (mut lt, mut rt) = (0.0f32, 0.0f32);
    let mut stick: Option<(f32, f32)> = None;
    // `pad:RS_*`: the right stick, from keys (it wins over the mouse's use of it).
    let rstick: std::cell::Cell<Option<(f32, f32)>> = std::cell::Cell::new(None);
    let pad = |p: Pad, buttons: &mut u32, lt: &mut f32, rt: &mut f32, stick: &mut Option<(f32, f32)>| match p {
        Pad::RightStick(x, y) => {
            let (sx, sy) = rstick.get().unwrap_or((0.0, 0.0));
            rstick.set(Some(((sx + x).clamp(-1.0, 1.0), (sy + y).clamp(-1.0, 1.0))));
        }
        Pad::Button(i) => *buttons |= 1 << i,
        Pad::LeftTrigger => *lt = 1.0,
        Pad::RightTrigger => *rt = 1.0,
        Pad::LeftStick(x, y) => {
            let (sx, sy) = stick.unwrap_or((0.0, 0.0));
            *stick = Some(((sx + x).clamp(-1.0, 1.0), (sy + y).clamp(-1.0, 1.0)));
        }
    };
    // `*level` values: the throttle level (config::LEVEL).
    let throttle = k.throttle;
    let level = |v: f32| if v == config::LEVEL { throttle } else { v };
    let mut level_step = 0.0f32;
    // Keys we press in the game's input queue this tick.
    let mut virt: Vec<u16> = phone_nav_key.into_iter().collect();
    if file_confirm || confirm_item {
        virt.push(enter);
    }
    let mut weapon_ops: Vec<config::WeaponOp> = Vec::new();
    let mut close = false;
    if now < k.shop_confirm_until {
        virt.push(enter); // The shop's native accept key.
    }
    if shop_tabs && held.contains(&tab_key) {
        virt.push(0x7C); // The native previous-tab slot (F13).
    }
    if let Some(menu) = phone_menu.as_deref() {
        for code in [0x01, 0x02, config::WHEEL_UP, config::WHEEL_DOWN] {
            let active = if code == 0x01 { now < k.phone_accept_until } else { phone_was && held.contains(&code) };
            if active {
                virt.extend(k.cfg.lookup(menu, code).unwrap_or_default().iter().filter_map(|target| {
                    if let What::Key(key) = target.what { Some(key) } else { None }
                }));
            }
        }
    }
    for &code in &held {
        if phone_here && phone_mouse(code) {
            continue;
        }
        let Some(targets) = k.cfg.lookup(&chain, code) else { continue };
        let pressed = !k.down.get(&code).copied().unwrap_or(false);
        if pressed {
            if targets.iter().any(|t| t.toggle) {
                if let Some(i) = k.toggled.iter().position(|(c, _)| *c == code) {
                    k.toggled.remove(i);
                    let l = format!("TOGGLE {} off", config::key_name(code));
                    k.log.line(&l);
                } else {
                    k.toggled.push((code, targets.iter().filter(|t| t.toggle).cloned().collect()));
                    let l = format!("TOGGLE {} on", config::key_name(code));
                    k.log.line(&l);
                }
            }
        }
        for t in targets {
            if t.toggle {
                continue;
            }
            let (on, off) = match t.window {
                (0, 0) => (now, now + k.cfg.tap_ms),
                (from, to) => (now + u64::from(from), now + u64::from(to)),
            };
            match (&t.what, t.tap) {
                (What::Action(_, Some(id), v), false) => {
                    *values.entry(*id).or_insert(0.0) += level(*v);
                }
                (What::Action(_, Some(id), v), true) if pressed => k.taps.push((*id, level(*v), on, off)),
                (What::Level(d), _) if pressed => level_step += *d,
                (What::Pad(p), false) => pad(*p, &mut buttons, &mut lt, &mut rt, &mut stick),
                (What::Pad(p), true) if pressed => k.pad_taps.push((*p, on, off)),
                (What::Key(c), false) => virt.push(*c),
                (What::Key(c), true) if pressed => k.key_taps.push((*c, on, off)),
                (What::Weapon(op), _) if pressed => weapon_ops.push(*op),
                // (A mouse button: a key never gets here, closing.rs has it.)
                (What::Close, _) if pressed => close = true,
                _ => {}
            }
        }
    }
    if close {
        k.toggled.clear();
        k.log.line("TOGGLE all off (its closing button)");
    }
    for (_, ts) in &k.toggled {
        for t in ts {
            match &t.what {
                What::Action(_, Some(id), v) => {
                    *values.entry(*id).or_insert(0.0) += level(*v);
                }
                What::Pad(p) => pad(*p, &mut buttons, &mut lt, &mut rt, &mut stick),
                What::Key(c) => virt.push(*c),
                _ => {}
            }
        }
    }
    // The wheel's weapon cycling stays out for half a second after the weapon wheel's key is let
    // go (while it is held, [wheel] has the wheel).
    // (Reads of the wheel's own actions can't tell: the game reads some of them with no wheel up.)
    let wheel_ui = now.saturating_sub(k.wheel_key_ms) < 500;
    for op in weapon_ops {
        if wheel_ui && matches!(op, config::WeaponOp::Next | config::WeaponOp::Prev) {
            if !k.wheel_ui_noted {
                k.wheel_ui_noted = true;
                k.log.line("WEAPON wheel step skipped: the weapon wheel was open a moment ago");
            }
            continue;
        }
        k.wheel_ui_noted = false;
        weapon_press(k, base, op, now);
    }
    if let Some(code) = map_click {
        // The left click on the map, on release (no drag): its [menu] keys as a tap.
        if let Some(targets) = k.cfg.lookup(&chain, code) {
            for t in targets {
                if let What::Key(c) = t.what {
                    k.key_taps.push((c, now, now + k.cfg.tap_ms));
                }
            }
        }
    }
    // `level:` presses step the pressure meter (this tick's value already went out; the next
    // tick has the new level). It stays where it is set.
    if level_step != 0.0 {
        // Whole percents (no f32::round without std): +0.5 and truncate, then 0..100.
        let pct = (((k.throttle + level_step) * 100.0 + 0.5) as i32).clamp(0, 100);
        k.throttle = pct as f32 / 100.0;
        let l = format!("PRESSURE {pct}% (level step)");
        k.log.line(&l);
    }
    let wheel_held = buttons & (1 << 2) != 0 || wheel_key;
    k.taps.retain(|&(_, _, _, until)| now < until);
    k.pad_taps.retain(|&(_, _, until)| now < until);
    k.key_taps.retain(|&(_, _, until)| now < until);
    virt.extend(k.key_taps.iter().filter(|&&(_, on, _)| now >= on).map(|&(c, _, _)| c));
    // Extended keys (arrows, Page Up / Down, Home, End, Insert, Delete) with a native
    // binding: pressed in the game's queue too. Where Windows gives their scan codes
    // without the 0xE0 (Wine's MapVirtualKeyW) the game reads them as numpad keys;
    // elsewhere this is the same key down twice, which changes nothing.
    for &c in &held {
        if matches!(c, 0x21..=0x28 | 0x2D | 0x2E) && k.cfg.keybind.iter().any(|(_, kc)| *kc == c) {
            virt.push(c);
        }
    }
    // Native mouse buttons: the game's keyboard device doesn't see them, so their codes are
    // pressed for it.
    // Not while a layer that is on binds the button itself (the radio menu's clicks don't
    // also shoot or aim).
    // Nor while the weapon wheel is open (and a moment after its key is let go): its clicks
    // pick items, they don't also shoot or aim behind it.
    let wheel_open = wheel_key || now.saturating_sub(k.wheel_key_ms) < 300;
    let layer_binds = |c: u16| layers.iter().any(|n| k.cfg.binds_in(n, c)) || (wheel_open && k.cfg.binds_in("wheel", c));
    // The open pressure meter at zero: a held button that natively presses a pressure action is
    // let go for the game (a real release), and pressed again when the meter comes back up. The
    // same at the bottom of a rep (the meter came down and turns back up), briefly: the way up
    // is a real new press, so the gym's next rep starts without clicking again. Only while the
    // meter is open: the same buttons shoot and aim.
    let (repress, turned) = k.repress.step(k.throttle, now);
    let meter_zero = k.pressure_held && (k.throttle <= hooks::RELEASED_AT || repress);
    // Split (meter.rs): each trigger's button goes by its own level, and there are no reps.
    let split = k.split.levels;
    if turned && k.pressure_held && split.is_none() {
        let pct = (k.throttle * 100.0 + 0.5) as i32;
        k.log.line(&format!("PRESSURE meter turned back up at {pct}%: a new press of the held trigger buttons"));
    }
    let pressure_button = |c: u16| k.cfg.keybind.iter().any(|(a, kc)| *kc == c && k.cfg.pressure_actions.iter().any(|p| p == a));
    // The button of the left (0) / right (1) trigger: a pressure action of that side is on it.
    let trigger_button = |c: u16, side: usize| {
        k.cfg.keybind.iter().any(|(a, kc)| *kc == c && crate::meter::side(a) == Some(side) && k.cfg.pressure_actions.iter().any(|p| p == a))
    };
    let triggers_held = [0, 1].map(|side| held.iter().any(|&c| trigger_button(c, side)));
    let at_zero = |c: u16| match split {
        Some(levels) => k.pressure_held && (0..2).any(|i| levels[i] <= hooks::RELEASED_AT && trigger_button(c, i)),
        None => meter_zero && pressure_button(c),
    };
    let mut let_go = false;
    for &c in &held {
        if config::is_mouse_button(c) && k.cfg.keybind.iter().any(|(_, kc)| *kc == c) && !layer_binds(c)
            && !(phone_here && phone_mouse(c)) {
            if at_zero(c) {
                let_go = true;
                continue;
            }
            virt.push(c);
        }
    }
    if let_go != k.pressure_let_go {
        k.pressure_let_go = let_go;
        k.log.line(if let_go { "PRESSURE trigger buttons let go for the game" } else { "PRESSURE trigger buttons pressed for the game again" });
    }
    virt.sort_unstable();
    virt.dedup();
    if k.kb_dev < 32 {
        // SAFETY: the game's own event queue function, with the attached keyboard's id.
        unsafe {
            for &c in &virt {
                if !k.virt_down.contains(&c) {
                    push_key(base, k.kb_dev, c, true);
                }
            }
            for &c in &k.virt_down {
                if !virt.contains(&c) {
                    push_key(base, k.kb_dev, c, false);
                }
            }
        }
        k.virt_down = virt;
    }
    for &(id, v, on, _) in &k.taps {
        if now >= on {
            *values.entry(id).or_insert(0.0) += v;
        }
    }
    for &(p, on, _) in &k.pad_taps {
        if now >= on {
            pad(p, &mut buttons, &mut lt, &mut rt, &mut stick);
        }
    }

    if let Some((horizontal, vertical)) = fishing_axes {
        use crate::fishing::{REEL_DOWN, REEL_HORIZONTAL, REEL_VERTICAL};
        for (id, value) in [
            (REEL_HORIZONTAL, horizontal),
            (REEL_VERTICAL, vertical),
            (REEL_DOWN, vertical.max(0.0)),
        ] {
            *values.entry(id).or_insert(0.0) += value;
        }
    }

    // The pressure meter: on screen while it is open; its level for the action reads.
    {
        let (level, key) = (k.throttle, k.cfg.pressure_key.map(config::key_name).unwrap_or_default());
        let mut lines: Vec<String> = Vec::new();
        let both = triggers_held == [true; 2];
        let picture = |_: f32, _: f32| match split {
            Some(levels) => crate::meter::spec_split(levels, &key),
            None => crate::meter::spec(level, &key, both),
        };
        k.meter_ui.update(base, now, k.pressure_held, picture, &mut |l| lines.push(String::from(l)));
        for l in &lines {
            k.log.line(l);
        }
    }
    let [left, right] = split.unwrap_or([k.throttle; 2]);
    hooks::set_pressure(if k.pad { [1.0; 3] } else { [left, right, k.throttle] });
    if !k.pad && left.min(right).min(k.throttle) < 1.0 && !k.cfg.pressure_actions.is_empty() && now.saturating_sub(k.pressure_states_ms) >= 250 {
        k.pressure_states_ms = now;
        let mut states: Vec<(usize, usize)> = Vec::new();
        for n in &k.cfg.pressure_actions {
            // SAFETY: as for play_state; reads only.
            if let Some(st) = k.action_id(n).and_then(|id| unsafe { hooks::action_state(base, id) }) {
                states.push((st, crate::meter::side(n).unwrap_or(hooks::SHARED)));
            }
        }
        hooks::set_pressure_states(&states);
    }

    // C3FPV: the keys' pedals go through our gearbox while no pad is played with.
    if crate::pedals::routed() {
        crate::pedals::tick();
        if k.pad {
            crate::pedals::set_states([0; 4]);
        } else if now.saturating_sub(k.pedals_ms) >= 250 {
            k.pedals_ms = now;
            crate::pedals::set_states(crate::pedals::ACTIONS.map(|n| {
                // SAFETY: as for play_state; reads only.
                k.action_id(n).and_then(|id| unsafe { hooks::action_state(base, id) }).unwrap_or(0)
            }));
        }
    }

    // The mouse (only for the game's own window, not in menus that took the pad).
    let wheel_now = wheel_held || k.ids.wheel.is_some_and(|id| values.contains_key(&id));
    let live = focus.is_some() && state != "menu" && !phone_here;
    let menu_blocks_look = k.picker_open || shop_accept;
    let native = k.cfg.mouse.camera == CameraMode::Native && camera::HOOKED.load(Ordering::Relaxed);
    camera::NATIVE_Y_FACTOR.store(k.cfg.mouse.vertical_sensitivity.to_bits(), Ordering::Relaxed);
    camera::NO_COAST.store(k.cfg.mouse.no_coast && !k.pad, Ordering::Relaxed);
    camera::IN_VEHICLE.store(in_vehicle, Ordering::Relaxed);
    // A pad's camera swings back as the title has it.
    camera::AUTO_CENTER_MODE.store(if k.pad { 0 } else { k.cfg.mouse.vehicle_auto_center }, Ordering::Relaxed);
    crate::worldmap::DRAG_INVERT.store(k.cfg.map_drag_invert, Ordering::Relaxed);
    // The pressure meter open (a tap of the pressure key opens / closes it, holding the key
    // opens it while held): the mouse's up / down sets the meter (up = more) and nothing else
    // gets the mouse meanwhile. The meter shows on screen while it is open.
    // Fishing uses Alt for the fast reel rate and owns it while the line is out.
    let pressure_live = live && !k.fishing_active;
    // The safe drill, by what the game reads (meter.rs): watched while the triggers are in use
    // or asked for, and told only once the game has had the time to read everything it does.
    let hint_ms = runtime::trigger_hint_ms();
    let watch = k.pressure_held || k.split.levels.is_some() || triggers_held != [false; 2] || k.rings.watch(now, hint_ms);
    hooks::reads::set_tracking(hooks::reads::PRESSURE_READS, watch);
    if !watch {
        k.drill_watch_ms = 0;
    } else if k.drill_watch_ms == 0 {
        k.drill_watch_ms = now;
    }
    let drill = watch && state == "foot" && now.saturating_sub(k.drill_watch_ms) >= DRILL_WATCH_MS
        && crate::meter::drill(hooks::reads::read_recently);
    // Its gauges come up: the meter opens with them (their pictures say to move the mouse), both
    // triggers let go, and closes with them.
    if k.rings.step(now, pressure_live && state == "foot", drill, hint_ms) {
        if k.rings.up {
            k.split.empty();
            k.pressure_toggle.set(true);
            k.rings_opened = true;
        } else if std::mem::take(&mut k.rings_opened) {
            k.pressure_toggle.set(false);
        }
        k.log.line(if k.rings.up { "DRILL gauges up: meter opened, split, from 0%" } else { "DRILL gauges gone" });
    }
    let pressure_key = pressure_live
        && k.cfg.pressure_key.is_some_and(|p| held.contains(&p) || (focus.is_some() && host::os::async_key_down(i32::from(p))));
    let (pressure_dx, pressure_dy) = if pressure_live && (pressure_key || k.pressure_toggle.latched) {
        camera::NATIVE_ON.store(false, Ordering::Release);
        camera::take()
    } else {
        (0, 0)
    };
    let pressure_down = k.pressure_toggle.step(pressure_key, pressure_live, now, pressure_dy);
    if pressure_down != k.pressure_held {
        k.pressure_held = pressure_down;
        let pct = (k.throttle * 100.0 + 0.5) as i32;
        let how = if k.pressure_toggle.latched { "tapped: open until the next tap" } else { "held" };
        let l = if let Some([left, right]) = k.split.levels {
            let state = if pressure_down { "open" } else { "closed" };
            format!("PRESSURE meter {state} ({how}), split: left {}% right {}%", (left * 100.0 + 0.5) as i32, (right * 100.0 + 0.5) as i32)
        } else if pressure_down {
            format!("PRESSURE meter open ({how}): the mouse sets it ({pct}%)")
        } else {
            format!("PRESSURE meter closed at {pct}%")
        };
        k.log.line(&l);
    }
    let was_split = k.split.levels.is_some();
    let split_input = crate::meter::SplitInput {
        open: pressure_down,
        drill,
        held: triggers_held,
        mouse: (pressure_dx, pressure_dy),
        shared: k.throttle,
        counts: k.cfg.pressure_counts,
        dt_ms: now.saturating_sub(k.split_ms),
    };
    k.split_ms = now;
    if k.split.step(split_input) {
        let pct = (k.throttle * 100.0 + 0.5) as i32;
        k.log.line(&if k.split.levels.is_some() {
            let why = if drill { "the safe drill" } else { "moved sideways" };
            format!("PRESSURE triggers split ({why}): up / down sets the left one, sideways the right one")
        } else {
            format!("PRESSURE triggers joined again at {pct}%")
        });
    }
    if pressure_down {
        camera::NATIVE_ON.store(false, Ordering::Release);
        if pressure_dy != 0 && !was_split {
            k.throttle = (k.throttle - pressure_dy as f32 / k.cfg.pressure_counts).clamp(0.0, 1.0);
        }
        k.cam_pending = false;
    } else if minigame && live {
        camera::NATIVE_ON.store(false, Ordering::Release);
        let (dx, dy) = camera::take();
        let sens = 0.004 * k.cfg.mouse.wheel_sensitivity;
        let (mut x, mut y) = (k.mg_ptr.0 + dx as f32 * sens, k.mg_ptr.1 + dy as f32 * sens);
        let len = sqrt(x * x + y * y);
        if len > 1.0 {
            x /= len;
            y /= len;
        }
        k.mg_ptr = (x, y);
        // Stick axes: right is +, down is + (as the mouse).
        for (i, v) in [(2usize, x), (3, y), (4, x), (5, y)] {
            if let Some(id) = mg_ids[i] {
                if v != 0.0 {
                    *values.entry(id).or_insert(0.0) += v;
                }
            }
        }
        k.cam_pending = false;
    } else if cable && live {
        camera::NATIVE_ON.store(false, Ordering::Release);
        let (dx, _) = camera::take();
        let v = k.cable_stick.step(dx, k.cfg.mouse.wheel_sensitivity, cable_dt);
        if let (Some(id), true) = (k.ids.look_lr, v != 0.0) {
            *values.entry(id).or_insert(0.0) += v;
        }
        k.cam_pending = false;
    } else if native && live && !wheel_now && !menu_blocks_look {
        // The cameras take the counts themselves (camera.rs look_pull), inside their update.
        let m = k.cfg.mouse;
        let mut mult = m.sensitivity;
        if state != "foot" {
            mult *= m.vehicle_sensitivity;
        }
        if aim {
            mult *= m.aim_sensitivity;
        }
        camera::NATIVE_SCALE.store((camera::RADIANS_PER_COUNT * mult).to_bits(), Ordering::Relaxed);
        camera::NATIVE_INVERT.store(m.invert_y, Ordering::Relaxed);
        camera::NATIVE_ON.store(true, Ordering::Release);
        if k.wheel_was_open {
            hooks::set_right_stick(None);
            k.wheel_was_open = false;
        }
        k.cam_pending = false;
    } else {
        camera::NATIVE_ON.store(false, Ordering::Release);
        let (mdx, mdy) = phone_motion.unwrap_or_else(camera::take);
        if menu_here {
            // The Windows cursor where it shows; else our own pointer, moved
            // by the mouse (counts as pixels of a 1920 x 1080 window).
            match focus.and_then(host::os::cursor_in_client) {
                Some((x, y, true)) => k.menu_ptr = (x, y),
                _ => {
                    let s = k.cfg.mouse.menu_pointer_speed;
                    k.menu_ptr = ((k.menu_ptr.0 + mdx as f32 * s / 1920.0).clamp(0.0, 1.0), (k.menu_ptr.1 + mdy as f32 * s / 1080.0).clamp(0.0, 1.0));
                }
            }
            crate::menu::set_pointer(true, k.menu_ptr.0, k.menu_ptr.1);
            CURSOR_WANT.store(k.cfg.mouse.menu_cursor, Ordering::Relaxed);
            if !k.menu_on {
                k.menu_on = true;
                k.log.line("MENU hover on: the item under the mouse gets the focus");
            }
        }
        if on_map && (mdx, mdy) != (0, 0) {
            // The map's cursor follows the mouse (counts as pixels of a 1920 x 1080 screen); past a
            // few counts with the left button held it drags the map point under it along.
            if k.map_button {
                k.map_moved = k.map_moved.saturating_add(mdx.abs() + mdy.abs());
                if k.map_moved > k.cfg.map_click_slop && !k.map_dragging {
                    k.map_dragging = true;
                    k.log.line("MAP drag: the map point under the cursor goes with it");
                }
            }
            // Where the Windows cursor shows on the map, the map's cursor sits under it; else it
            // moves by the counts.
            match focus.and_then(host::os::cursor_in_client) {
                Some((x, y, true)) if !host::os::cursor_pinned() => crate::worldmap::cursor_to(x, y, k.map_dragging),
                _ => {
                    let s = k.cfg.map_cursor_speed;
                    let (dx, dy) = (mdx as f32 * s / 1920.0, mdy as f32 * s / 1080.0);
                    if k.map_dragging {
                        crate::worldmap::drag_cursor(dx, dy);
                    } else {
                        crate::worldmap::move_cursor(dx, dy);
                    }
                }
            }
        }
        if live {
            let mut m = k.cfg.mouse;
            if menu_blocks_look {
                // This in-world menu still reports `foot`. Drain camera deltas
                // while leaving button and scroll-wheel input alone.
                m.camera = CameraMode::Off;
                k.cam_pending = false;
            } else if m.camera == CameraMode::Native {
                // Not hooked: the old way.
                m.camera = CameraMode::Direct;
            }
            mouse(k, m, base, state, aim, wheel_held, mdx, mdy, &mut values);
        } else {
            k.cam_pending = false;
            hooks::set_right_stick(None);
        }
    }
    if !menu_here {
        CURSOR_WANT.store(false, Ordering::Relaxed);
    }
    match rstick.get() {
        Some(rs) => {
            hooks::set_right_stick(Some(rs));
            k.rstick_keys = true;
        }
        _ if k.rstick_keys => {
            hooks::set_right_stick(None);
            k.rstick_keys = false;
        }
        _ => {}
    }
    if !menu_here && k.menu_on {
        k.menu_on = false;
        k.menu_ptr = (0.5, 0.5);
        crate::menu::set_pointer(false, 0.5, 0.5);
    }
    // Publish: every action with a value now or last tick (so "just released" reads right).
    let mut drive = Vec::new();
    let mut unbound: Vec<usize> = Vec::new();
    let mut next_last = BTreeMap::new();
    for (&id, &v) in values.iter() {
        let v = v.clamp(-1.0, 1.0);
        if v != 0.0 {
            next_last.insert(id, v);
        }
    }
    // History per action (value changes on the game's input clock), kept 3 s after the last
    // change to 0 so hold-time and tap checks after a release still see the press.
    // SAFETY: the input clock is a u32 in the mapped image.
    let clock = unsafe { ((base + hooks::INPUT_CLOCK) as *const u32).read_unaligned() };
    let ids: Vec<usize> = next_last.keys().chain(k.last.keys()).chain(k.hist.keys()).copied().collect();
    for &id in &ids {
        let v = next_last.get(&id).copied().unwrap_or(0.0);
        let h = k.hist.entry(id).or_default();
        if h.last().map(|e| e.0) != Some(v) && !(h.is_empty() && v == 0.0) {
            h.push((v, clock));
            if h.len() > hooks::RING {
                h.remove(0);
            }
        }
    }
    k.hist.retain(|_, h| h.last().is_some_and(|&(v, t)| v != 0.0 || clock.wrapping_sub(t) < 3000));
    for id in ids {
        if drive.iter().any(|d: &hooks::Drive| d.id == id) || unbound.contains(&id) {
            continue;
        }
        // SAFETY: as for play_state.
        match unsafe { hooks::action_state(base, id) } {
            Some(state) => drive.push(hooks::Drive {
                state,
                id,
                cur: next_last.get(&id).copied().unwrap_or(0.0),
                prev: k.last.get(&id).copied().unwrap_or(0.0),
                history: k.hist.get(&id).cloned().unwrap_or_default(),
            }),
            None => unbound.push(id),
        }
    }
    hooks::publish(&drive);
    if k.installed.pad {
        hooks::set_pad(buttons, lt, rt, stick);
    }
    k.last = next_last;

    k.down.clear();
    for code in held {
        k.down.insert(code, true);
    }
}

/// A `weapon:` target pressed: equips that slot's item / the next or previous weapon through the
/// game's equip function (weapons.rs). The wheel ones zoom instead while a scope or binoculars
/// are up, and fall back to the game's own weapon cycling when the slots can't be used.
fn weapon_press(k: &mut Controls, base: usize, op: config::WeaponOp, now: u64) {
    use config::WeaponOp;
    let tap = |k: &mut Controls, name: &str| {
        if let Some(id) = k.action_id(name) {
            k.taps.push((id, 1.0, now, now + k.cfg.tap_ms));
        }
    };
    let fallback = |k: &mut Controls| match op {
        WeaponOp::Next => tap(k, "SELECT_NEXT_WEAPON"),
        WeaponOp::Prev => tap(k, "SELECT_PREV_WEAPON"),
        WeaponOp::Slot(_) => {}
    };
    if matches!(op, WeaponOp::Next | WeaponOp::Prev) {
        // The look block's zoom (+0x20: ~1 on foot, lower through a scope or binoculars).
        let block = camera::LAST_BLOCK.load(Ordering::Relaxed);
        let z = if crate::peek::ptr(block) { crate::peek::rf32(block + 0x20) } else { 1.0 };
        if z.is_finite() && z > 0.02 && z < 0.95 {
            // Scopes read the _SECONDARY pair, binoculars the _ONLY pair (#22).
            let (secondary, only) = if op == WeaponOp::Next {
                ("SNIPER_ZOOM_OUT_SECONDARY", "SNIPER_ZOOM_OUT_ONLY")
            } else {
                ("SNIPER_ZOOM_IN_SECONDARY", "SNIPER_ZOOM_IN_ONLY")
            };
            tap(k, secondary);
            tap(k, only);
            return;
        }
    }
    if !k.weapons_ok || base == 0 {
        fallback(k);
        return;
    }
    if k.slots.buckets.iter().all(Vec::is_empty) {
        if let Some(l) = k.slots.sync(base, now) {
            k.log.line(&l);
        }
    }
    k.slots.follow();
    let pick = match op {
        WeaponOp::Slot(n) => k.slots.pick(n),
        WeaponOp::Next => k.slots.step(1),
        WeaponOp::Prev => k.slots.step(-1),
    };
    match pick {
        Some(item) => {
            let r = crate::weapons::equip(base, item);
            let l = match item {
                Some(i) => format!("WEAPON key {} -> {:08x} (equip returned {r:?})", k.slots.active, i.weapon),
                None => format!("WEAPON unarmed (equip returned {r:?})"),
            };
            k.log.line(&l);
        }
        None => {
            let l = match op {
                WeaponOp::Slot(n) => format!("WEAPON key {n}: nothing in that slot"),
                _ => String::from("WEAPON no weapons found in the inventory: the game's own cycling instead"),
            };
            k.log.line(&l);
            fallback(k);
        }
    }
}

/// Reads the action table, installs the hooks and starts the per-frame step. False when the
/// game isn't the supported build (nothing installed).
fn start() -> bool {
    let base = host::hooks::game_base();
    let mut log = Log;
    let mut hashes = Vec::with_capacity(hooks::ACTIONS);
    for id in 0..hooks::ACTIONS {
        // SAFETY: the hash table is static data in the mapped supported image.
        hashes.push(unsafe { ((base + ACTION_HASH_TABLE) as *const u32).add(id).read_unaligned() });
    }
    let l = format!("START keyboard and mouse (truekeys) base={base:#x}");
    log.line(&l);
    if hashes[0x33] != host::joaat("INPUT_ATTACK") {
        crate::problem("the action table is not build 1.0.2.1's (INPUT_ATTACK not at 0x33); no keyboard and mouse");
        return false;
    }
    let mut notes = Vec::new();
    let installed = hooks::install(base, host::hooks::game_size(), &mut notes);
    let l = format!(
        "HOOKS action values {}, pressed bit {}, pad {}",
        if installed.rows { "on" } else { "OFF" },
        if installed.digital { "on" } else { "OFF" },
        if installed.pad { "on" } else { "off" }
    );
    log.line(&l);
    for n in notes {
        crate::problem(&n);
    }
    // SAFETY: the mapped supported image; the site is checked against its stock call first.
    unsafe { crate::sources::install(base) };
    match hooks::install_lookup(base, host::hooks::game_size()) {
        Ok(()) => {
            log.line("WHEELMAP hidden mappings (the wheel's LB, focus mode's L3+R3, the radio menu's D-pad left) are caught as the game walks them and rebound natively");
        }
        Err(e) => {
            let l = format!("WHEELMAP lookups not hooked (the wheel will not stay open on its key): {e}");
            crate::problem(&l);
        }
    }
    let installed_map = match hooks::install_map(base, host::hooks::game_size()) {
        Ok(()) => {
            log.line("MAP W A S D and a left-button drag pan the world map, the wheel zooms it (the map's own camera)");
            true
        }
        Err(e) => {
            let l = format!("MAP not hooked: {e}");
            crate::problem(&l);
            false
        }
    };
    let weapons_ok = if !crate::weapons::functions_match(base, host::hooks::game_size()) {
        crate::problem("WEAPONS the equip function is not the supported build's: weapon: targets off");
        false
    } else {
        // SAFETY: each site is checked byte for byte against its stock `call rel32` first.
        match unsafe { host::hooks::redirect_with_tail_jumps(base, host::hooks::game_size(), &crate::weapons::sites(), &[]) } {
            Ok(_) => {
                crate::weapons::set_base(base);
                log.line("WEAPONS weapon:1-9 / weapon:next / weapon:prev equip through the game's own equip function");
                true
            }
            Err(e) => {
                let l = format!("WEAPONS equip calls not hooked ({e}): weapon: targets off");
                crate::problem(&l);
                false
            }
        }
    };
    let menu_ok = if !crate::menu::functions_match(base, host::hooks::game_size()) {
        crate::problem("MENU the UI functions are not the supported build's: menu hover off");
        false
    } else {
        // SAFETY: both sites are checked byte for byte against their stock `call rel32` first.
        match unsafe { host::hooks::redirect_with_tail_jumps(base, host::hooks::game_size(), &crate::menu::sites(), &[]) } {
            Ok(_) if crate::menu::install_handler(base) => {
                log.line("MENU hover: the menu item under the mouse gets the focus ([mouse] menu_hover)");
                true
            }
            Ok(_) => {
                crate::problem("MENU the UI message handler slot could not be written: menu hover off");
                false
            }
            Err(e) => {
                let l = format!("MENU frame job not hooked ({e}): menu hover off");
                crate::problem(&l);
                false
            }
        }
    };
    match hooks::install_look(base, host::hooks::game_size()) {
        Ok(()) => {
            camera::HOOKED.store(true, Ordering::Release);
            log.line("MOUSE native look: the mouse goes into the cameras' own look input (camera = native)");
        }
        Err(e) => {
            let l = format!("MOUSE native look not hooked ({e}): camera = native falls back to direct");
            crate::problem(&l);
        }
    }
    match hooks::install_auto_center(base, host::hooks::game_size()) {
        Ok(()) => log.line("MOUSE vehicle camera auto-center hooked ([mouse] vehicle_auto_center)"),
        Err(e) => {
            let l = format!("MOUSE vehicle camera auto-center not hooked ({e}): the game's auto-center stays");
            crate::problem(&l);
        }
    }
    let mut state = Controls {
        log,
        hashes,
        cfg: Default::default(),
        cfg_version: 0,
        pad: false,
        prompts_at: 0,
        keys: Vec::new(),
        down: BTreeMap::new(),
        hist: BTreeMap::new(),
        native_warned: std::collections::BTreeSet::new(),
        kb_attached: false,
        keybound: BTreeMap::new(),
        keycombo: BTreeMap::new(),
        axisbound: BTreeMap::new(),
        lbmaps: Vec::new(),
        lookup_seen: Vec::new(),
        lookup_lines: 0,
        keys_logged: false,
        lists: Lists::new(),
        mg_was: false,
        mg_ptr: (0.0, 0.0),
        kb_dev: 0xFF,
        virt_down: Vec::new(),
        picker_confirm: Default::default(),
        picker_open: false,
        picker_scan_at: 0,
        key_taps: Vec::new(),
        shop_hints: (false, false),
        shop_scan_at: 0,
        shop_confirm_until: 0,
        lr_queue: 0,
        lr_next: 0,
        toggled: Vec::new(),
        map_open: false,
        map_pan_run: None,
        map_step_ms: 0,
        map_button: false,
        map_moved: 0,
        map_dragging: false,
        throttle: 1.0,
        pressure_held: false,
        world: false,
        pressure_note: crate::toast::Notice::default(),
        pressure_toggle: crate::meter::Toggle::default(),
        pressure_let_go: false,
        repress: crate::meter::Repress::default(),
        split: crate::meter::Split::default(),
        split_ms: 0,
        rings: crate::meter::Rings::default(),
        rings_opened: false,
        drill_watch_ms: 0,
        cable: false,
        cable_stick: Default::default(),
        cable_ms: 0,
        cable_watch_ms: 0,
        pressure_states_ms: 0,
        pedals_ms: 0,
        meter_ui: crate::ui::Meter::default(),
        map_state: "",
        taps: Vec::new(),
        pad_taps: Vec::new(),
        wheel_until: [0; 2],
        fishing_probe_at: 0,
        fishing_active: false,
        fishing_wheel: crate::fishing::FishingWheel::default(),
        fishing_phase: Default::default(),
        fishing_fast: false,
        wheel_queue: 0,
        wheel_next: 0,
        last: BTreeMap::new(),
        state: "",
        kind: 0,
        installed,
        installed_map,
        cam_ok: false,
        cam_pending: false,
        wheel_ptr: (0.0, 0.0),
        wheel_was_open: false,
        ids: Ids::default(),
        zoom: 1.0,
        frame_driven: false,
        last_frame_step: 0,
        cam_frame: None,
        cam_target: (0.0, 0.0),
        weapons_ok,
        slots: crate::weapons::Slots::new(),
        menu_ok,
        menu_ptr: (0.5, 0.5),
        pause_probe_at: 0,
        menu_confirm: crate::menu_confirm::MenuConfirm::default(),
        menu_on: false,
        phone_on: false,
        phone_scan_at: 0,
        phone_click_down: false,
        phone_accept_until: 0,
        phone_navigation: Default::default(),
        wheel_key_ms: 0,
        wheel_ui_noted: false,
        rstick_keys: false,
    };
    state.cam_ok = camera::check(base);
    if !state.cam_ok {
        crate::problem("the direct camera's functions are not the supported build's: it is off");
    }
    let id = |s: &Controls, n: &str| s.action_id(n);
    state.ids = Ids {
        wheel: id(&state, "OPEN_WHEEL_MENU"),
        look_lr: id(&state, "LOOK_LR"),
        look_ud: id(&state, "LOOK_UD"),
        wheel_x: [id(&state, "HUD_QUICK_SELECT_RIGHT_AXIS_X"), id(&state, "RADIAL_MENU_NAV_LR")],
        wheel_y: [id(&state, "HUD_QUICK_SELECT_RIGHT_AXIS_Y"), id(&state, "RADIAL_MENU_NAV_UD")],
    };
    state.load_config();
    // The per-frame step runs from the game's pad update when that hook is in (a timer
    // tick came only 2-6 times a second, against 15-25 game frames).
    state.frame_driven = state.installed.pad;
    let l = format!(
        "FRAME per-frame step from {}",
        if state.frame_driven { "the game's pad update" } else { "nowhere (pad hooks missing)" }
    );
    state.log.line(&l);
    let driven = state.frame_driven;
    CONTROLS.set(Some(state));
    if driven {
        hooks::set_frame_hook(Some(on_frame));
    }
    true
}

// Started by the runtime; the slow work runs from the per-frame step.
pub mod runtime {
    use super::*;
    use std::sync::atomic::AtomicBool;

    static SHOP_HINTS: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

    pub(crate) fn set_shop_hints(tabs: bool, accept: bool) {
        SHOP_HINTS.store(u8::from(tabs) | (u8::from(accept) << 1), Ordering::Relaxed);
    }

    pub fn shop_hints() -> (bool, bool) {
        let flags = SHOP_HINTS.load(Ordering::Relaxed);
        (flags & 1 != 0, flags & 2 != 0)
    }
    /// When the game last asked for the button of SCRIPT_LT / SCRIPT_RT in a prompt or a gauge.
    static TRIGGER_HINT_MS: AtomicU64 = AtomicU64::new(0);

    pub fn note_trigger_hint() {
        TRIGGER_HINT_MS.store(host::now_ms(), Ordering::Relaxed);
    }

    pub(crate) fn trigger_hint_ms() -> u64 {
        TRIGGER_HINT_MS.load(Ordering::Relaxed)
    }

    /// Runs the slow tick at the next frame.
    pub(super) fn slow_now() {
        SLOW_AT.store(0, Ordering::Relaxed);
    }

    static STARTED: AtomicBool = AtomicBool::new(false);
    static SLOW_AT: AtomicU64 = AtomicU64::new(0);
    static PAUSED_HINT_SCAN: AtomicBool = AtomicBool::new(false);
    pub(crate) fn set_paused_hint_scan(paused: bool) {
        PAUSED_HINT_SCAN.store(paused, Ordering::Relaxed);
    }

    pub fn paused_hint_scan() -> bool {
        PAUSED_HINT_SCAN.load(Ordering::Relaxed)
    }

    pub fn pause_menu_open(base: usize) -> bool {
        crate::menu::pause_menu_open(base)
    }

    // Called from the hint resolver, which can run before the input mappings activate.
    pub fn file_hint_action(base: usize) -> Option<&'static str> {
        crate::menu::file_picker_screen(base).map(|screen| screen.file_hint_action())
    }

    static PICKER_SPACE_HINT: AtomicBool = AtomicBool::new(false);

    pub(crate) fn set_picker_space_hint(open: bool) {
        PICKER_SPACE_HINT.store(open, Ordering::Relaxed);
    }

    pub fn picker_space_hint() -> bool {
        PICKER_SPACE_HINT.load(Ordering::Relaxed)
    }
    /// The `layer:` sections on now, as name hashes (for the keycaps: glyphs.rs).
    static LAYERS: [std::sync::atomic::AtomicU32; 8] = [const { std::sync::atomic::AtomicU32::new(0) }; 8];

    fn name_hash(name: &str) -> u32 {
        name.bytes().fold(0x811C_9DC5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193)) | 1
    }

    pub(crate) fn set_layers(names: &[String]) {
        for (i, slot) in LAYERS.iter().enumerate() {
            slot.store(names.get(i).map_or(0, |n| name_hash(n)), Ordering::Relaxed);
        }
    }

    /// Whether the `layer:` section `name` is on (e.g. "radio": the vehicle / radio menu).
    pub fn layer_on(name: &str) -> bool {
        let h = name_hash(name);
        LAYERS.iter().any(|s| s.load(Ordering::Relaxed) == h)
    }

    /// Starts the controls once (from a game thread, after the game's start-up code ran).
    pub fn start() -> bool {
        if STARTED.swap(true, Ordering::AcqRel) {
            return false;
        }
        super::start()
    }

    pub(super) fn frame(k: &mut Controls) {
        let now = host::now_ms();
        if now >= SLOW_AT.load(Ordering::Relaxed) {
            SLOW_AT.store(now + 250, Ordering::Relaxed);
            slow_tick(host::gameplay_fov(), k);
        }
    }
}
