//! The button prompts: keycaps while the keyboard and mouse are used, the pad's own buttons
//! (Xbox, or the DualShock 4's) while a pad is.
//!
//! - **The icon library.** Every UI movie loads `input_icons.gfx` by name through the UI file
//!   lookup (`0x141A30100`, called at `0x141A300B0`). The lookup is answered with a
//!   `memory:$<address>,<length>` path to our library (library.rs): the title's own icons under
//!   their own numbers, and ours beside them. Which one shows is decided by number, each time a
//!   prompt is drawn.
//! - **The button icons.** The prompt builder hands each prompt's icon numbers to `0x142A52D80`
//!   (called at `0x141BE3FC7`). For the call, each Xbox button's number is swapped for the keycap
//!   of the key bound to it in the player's state, or for the DualShock's button ([`shown`]), then
//!   put back.
//! - **Natively bound actions.** A keyboard source has no icon in this build, so three more
//!   places get the keycap of the key the player presses for the action:
//!   the token resolver `0x145B6C900` (called at `0x141BE3E06` / `0x141BE4755`), the icon source
//!   the hint widget's size query asks directly (vtable `0x1462F3370` slot 0 = `0x141D87150`),
//!   and the hint widget's update (`0x140591980` at `0x1458C95A6`), where a hint with an input
//!   token and no icons is marked for re-measure and rebuild (`0x14076C100`: 0x400, then 0x200)
//!   at most once a second.
//! - **A change of device** (or of the bindings) has the title make every widget again, its own way
//!   ([`make_prompts_again`]): bit 4 of an interface's byte at +0x1348 has that interface's next
//!   update (`0x14530D380`, which first takes the bits in `0x14530D8D0`) call slot +0xC0 of each
//!   widget in it. A text drops its icons there and an icon element is measured anew. The elements'
//!   own updates are no place for it: one that stands still is not updated at all.
//!
//! The player's state and the bindings are refreshed from inside those hooks at most every 250 ms.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use larp_formats::keyglyphs::{self as kg, Extra, Library};

use crate::config::Config;
use crate::host::hooks::{self, CallSite, TailJumpSite, game_base};
use crate::host::now_ms;
use crate::{bindings, boxes, icons};

const UI_FIND: u32 = 0x01A3_0100;
const UI_FIND_CALL: u32 = 0x01A3_00B0;
const ICON_LIST: u32 = 0x02A5_2D80;
const ICON_LIST_CALL: u32 = 0x01BE_3FC7;
const ICON_RESOLVE: u32 = 0x05B6_C900;
const ICON_RESOLVE_CALLS: [u32; 2] = [0x01BE_3E06, 0x01BE_4755];
const ICON_SOURCE: u32 = 0x01D8_7150;
const ICON_SOURCE_SLOT: u32 = 0x062F_3370;
const HINT_PRE_UPDATE: u32 = 0x0059_1980;
const HINT_PRE_UPDATE_CALL: u32 = 0x058C_95A6;
const UI_MARK_DIRTY: u32 = 0x0076_C100;
/// Takes an interface's refresh bits ([`UI_REFRESH`], `rcx` the interface) and walks its widgets for
/// them; called first in each interface's update.
const UI_TAKE_REFRESH: u32 = 0x0530_D8D0;
const UI_TAKE_REFRESH_CALL: u32 = 0x0530_D3A4;
/// The interface's refresh bits, a byte changed by exchange. The title sets [`UI_REFRESH_ALL`] in
/// every interface itself (`0x1456FBAF0`).
const UI_REFRESH: usize = 0x1348;
const UI_REFRESH_ALL: u8 = 4;
/// The game's "controller input -> button icon" (0x141B4E7C0: input id in ecx, two flags in dl / r8b;
/// the icon number from the table at 0x14619D150, or -1). Its only callers are the two calls in
/// the icon-list builder 0x141B4E590, which appends that icon to a prompt's list; some prompts
/// (a hold ring) are drawn from that list with no other icon hook in between.
const BUTTON_ICON: u32 = 0x01B4_E7C0;
const BUTTON_ICON_CALLS: [u32; 2] = [0x01B4_E61F, 0x01B4_E791];
/// Sets the icon number of one gauge (0x145727260: gauges in rcx, slot 0 / 1 in dl, icon in r8d) of
/// the minigames' two ring gauges (the safe drill's). Its caller 0x145727160 looks the number up
/// for the action each slot holds, past every other hook here, and passes 0 (an empty ring) for
/// an action that is on a key.
const GAUGE_ICON: u32 = 0x0572_7260;
const GAUGE_ICON_CALL: u32 = 0x0572_7186;
const GAUGE_ICON_JUMP: u32 = 0x0572_71AA;

/// Prompt tokens that aren't one action (input groups), with the library icon they get when the
/// game finds none:
/// - `INPUTHC_0x11e33690`: the weapon wheel's item style switch (D-pad up / down; the scroll
///   wheel in [wheel]) -> the scroll wheel.
/// - `INPUTHC_0x7f725989`: the phone photos' "next image" (D-pad left / right: the arrow keys,
///   natively) -> Left / Right.
const GROUP_ICONS: &[(&str, u32)] = &[("INPUTHC_0x11e33690", SCROLL_ICON), ("INPUTHC_0x7f725989", ARROWS_LR_ICON)];
/// The scroll wheel picture.
const SCROLL_ICON: u32 = Extra::Scroll.number();
/// The right button held + the wheel.
const RIGHT_SCROLL_ICON: u32 = Extra::RightScroll.number();
/// W held + the wheel: the throttle level's key.
const W_SCROLL_ICON: u32 = Extra::WScroll.number();
/// The Left and Right arrow keycaps side by side.
const ARROWS_LR_ICON: u32 = Extra::ArrowsLeftRight.number();
/// Both mouse buttons on one mouse: a prompt asking for two actions that are the
/// left and the right button (the gym's lift: LT + RT).
const BOTH_BUTTONS_ICON: u32 = Extra::BothButtons.number();
/// One mouse with the button to hold lit and arrows for the way to move it: a
/// trigger whose level the split pressure meter sets.
const RIGHT_UP_DOWN_ICON: u32 = Extra::RightUpDown.number();
const LEFT_SIDEWAYS_ICON: u32 = Extra::LeftSideways.number();
const LEFT_UP_DOWN_ICON: u32 = Extra::LeftUpDown.number();
const RIGHT_SIDEWAYS_ICON: u32 = Extra::RightSideways.number();
/// (action a prompt asks for, the action the defaults bind for that input in a layer).
const SAME_INPUT: &[(&str, &str)] = &[("GAME_MENU_RIGHT_AXIS_Y", "HUD_QUICK_SELECT_RIGHT_AXIS_Y")];

/// The icon for a group token, if it has one.
fn group_icon(text: &str) -> Option<u32> {
    let name = text.trim_start_matches('~');
    let name = &name[..name.find(['~', '|', ',']).unwrap_or(name.len())];
    GROUP_ICONS.iter().find(|(t, _)| t.eq_ignore_ascii_case(name)).map(|&(_, i)| i)
}

// The player's state (the same reads the controls make).
const PAD_ONE: usize = 0x0AB7_78D0;
const LOCAL_PLAYER: usize = 0x0AB5_6E38;
const VEHICLE_OF_PED: usize = 0x04DD_7510;
const DRIVER_OF_VEHICLE: usize = 0x04EB_3750;
const GAMEPLAY_PAD_OF_PED: usize = 0x0507_18B0;

struct State {
    cfg: Arc<Config>,
    /// [`bindings::version`] of `cfg`.
    version: u64,
    menu_space_alias: bool,
    state: &'static str,
    keycaps: Vec<u16>,
    /// (Xbox icon number, keycap icon number) for `state`.
    map: Vec<(u32, u32)>,
    /// The icon numbers of our library; none while the title's own is used.
    numbers: HashSet<u32>,
    logged_states: Vec<&'static str>,
    /// (action, state) -> keycap icon, for the icon source (asked often).
    caps: std::collections::BTreeMap<(String, &'static str), Option<u32>>,
    /// Tokens logged once.
    logged_tokens: Vec<String>,
}

/// What the title's lookup of its icon movie is answered with (`memory:` path, null-terminated).
static URL: OnceLock<&'static [u8]> = OnceLock::new();
static STATE: Mutex<Option<State>> = Mutex::new(None);
static NEXT_REFRESH: AtomicU64 = AtomicU64::new(0);
/// A pad's buttons are the DualShock 4's (else the title's own, the Xbox pad's).
static DS4: AtomicBool = AtomicBool::new(false);
/// Told once, when the title asks for its icons: it is about to draw its interface.
static ICONS_ASKED: OnceLock<fn()> = OnceLock::new();
/// Hint widgets marked for rebuild: (widget, token fingerprint, last marked ms).
static HINTS: Mutex<Vec<(usize, u64, u64)>> = Mutex::new(Vec::new());

static CONFIRM_HINTS: Mutex<Vec<(usize, u64)>> = Mutex::new(Vec::new());
static CONFIRM_HINTS_LAST_ACTIVE: AtomicU64 = AtomicU64::new(0);

/// How often the prompts were to be made again, and up to which time each interface has been.
static AGAIN: AtomicU32 = AtomicU32::new(0);
static MADE: Mutex<Option<HashMap<usize, u32>>> = Mutex::new(None);
/// The change the interfaces are being made again for, and how many were.
static COUNTED: Mutex<(u32, u32)> = Mutex::new((0, 0));

/// Has every prompt on screen made again: the device in use or the bindings changed.
pub fn make_prompts_again() {
    AGAIN.fetch_add(1, Ordering::Release);
}

/// Which pad's buttons the prompts show while a pad is used.
pub fn set_ds4(ds4: bool) {
    if DS4.swap(ds4, Ordering::Relaxed) != ds4 && crate::pad_in_use() {
        make_prompts_again();
    }
}

/// Whether a pad's buttons are the DualShock 4's ([`set_ds4`]).
pub fn ds4() -> bool {
    DS4.load(Ordering::Relaxed)
}

/// Called once, at the title's first lookup of its icon movie.
pub fn on_icons_asked(f: fn()) {
    let _ = ICONS_ASKED.set(f);
}

/// Whether the interface `root` has yet to be made again for the last [`make_prompts_again`]; it
/// counts as made from here on.
fn due(made: &mut HashMap<usize, u32>, root: usize, now: u32) -> bool {
    // Interfaces come and go; a few dozen are there at once.
    if made.len() >= 1024 && !made.contains_key(&root) {
        made.clear();
    }
    made.insert(root, now).unwrap_or(0) != now
}

/// An interface's update begins: after a change of device or binding, all of it is made again.
unsafe extern "system" fn take_refresh(root: usize) -> u64 {
    let now = AGAIN.load(Ordering::Acquire);
    if now != 0 && root != 0 && MADE.try_lock().is_ok_and(|mut m| due(m.get_or_insert_default(), root, now)) {
        AtomicU8::from_ptr((root + UI_REFRESH) as *mut u8).fetch_or(UI_REFRESH_ALL, Ordering::AcqRel);
        if let Ok(mut c) = COUNTED.lock() {
            if c.0 != now {
                if c.0 != 0 {
                    tracing::info!(change = c.0, interfaces = c.1, "prompts: made again");
                }
                *c = (now, 0);
            }
            c.1 += 1;
        }
    }
    let orig: unsafe extern "system" fn(usize) -> u64 = std::mem::transmute(game_base() + UI_TAKE_REFRESH as usize);
    orig(root)
}

/// Has the title measure a widget and make its icons again.
unsafe fn mark_dirty(base: usize, widget: usize) {
    let mark: unsafe extern "system" fn(usize, u32) = std::mem::transmute(base + UI_MARK_DIRTY as usize);
    mark(widget, 0x400);
    mark(widget, 0x200);
}

/// The state, unless another thread has it (the title draws its interface on more than one).
fn state() -> Option<MutexGuard<'static, Option<State>>> {
    STATE.try_lock().ok()
}

/// The keycap of `key`, if there is one.
fn cap_of(st: &State, key: u16) -> Option<u32> {
    st.keycaps.iter().position(|&c| c == key).map(|i| icons::KEYCAP_BASE + i as u32)
}

/// The number of the icon drawn in place of the title's icon `n` now.
fn shown(st: &State, n: u32) -> u32 {
    // One of ours kept in a list made before the device changed.
    let n = match n {
        kg::DS4.. if n - kg::DS4 < 100 => n - kg::DS4,
        kg::KEYS.. if n - kg::KEYS < 100 => n - kg::KEYS,
        _ => n,
    };
    let ours = if crate::pad_in_use() {
        DS4.load(Ordering::Relaxed).then_some(kg::DS4 + n)
    } else if let Some(&(_, to)) = st.map.iter().find(|(from, _)| *from == n) {
        Some(to)
    } else {
        kg::is_group(n).then_some(kg::KEYS + n)
    };
    ours.filter(|o| st.numbers.contains(o)).unwrap_or(n)
}

/// [`shown`] for a prompt's whole list.
fn shown_list(st: &State, ids: &[u32]) -> [u32; 6] {
    let confirm_hint = ids.len() == 1
        && !crate::pad_in_use()
        && (crate::engine::runtime::picker_space_hint() || crate::engine::runtime::shop_hints().1);
    let mut out = [0; 6];
    for (o, &id) in out.iter_mut().zip(ids) {
        let confirm = if confirm_hint { icons::picker_accept_keycap(&st.cfg, &st.keycaps, id) } else { None };
        *o = confirm.unwrap_or_else(|| shown(st, id));
    }
    out
}

/// The numbers that will be drawn for a prompt's list (the list as it is without our library).
pub(crate) fn drawn(ids: &[u32]) -> [u32; 6] {
    if let Some(guard) = state() {
        if let Some(st) = guard.as_ref().filter(|st| !st.numbers.is_empty()) {
            return shown_list(st, ids);
        }
    }
    let mut out = [0; 6];
    for (o, &id) in out.iter_mut().zip(ids) {
        *o = id;
    }
    out
}

unsafe fn player_state(base: usize, cfg: &Config) -> &'static str {
    let player = ((base + LOCAL_PLAYER) as *const *const u8).read();
    if player.is_null() {
        return "menu";
    }
    let gameplay_pad: unsafe extern "system" fn(*const u8, u8) -> *const u8 = std::mem::transmute(base + GAMEPLAY_PAD_OF_PED);
    if gameplay_pad(player, 1) as usize != base + PAD_ONE {
        return "menu";
    }
    let vehicle_of: unsafe extern "system" fn(u32) -> *const u8 = std::mem::transmute(base + VEHICLE_OF_PED);
    let vehicle = vehicle_of(player.add(0x9C).cast::<u32>().read_unaligned());
    if vehicle.is_null() {
        return "foot";
    }
    let driver_of: unsafe extern "system" fn(u32) -> *const u8 = std::mem::transmute(base + DRIVER_OF_VEHICLE);
    if driver_of(vehicle.add(0x9C).cast::<u32>().read_unaligned()) != player {
        return "passenger";
    }
    match cfg.kind_section(vehicle.add(0xFA).read()) {
        Some("car") => "car",
        Some("motorbike") => "motorbike",
        Some("bicycle") => "bicycle",
        Some("boat") => "boat",
        Some("heli") => "heli",
        Some("plane") => "plane",
        _ => "vehicle",
    }
}

/// Takes the bindings when they changed and works out the state (at most every 250 ms).
fn refresh(st: &mut State) {
    let now = now_ms();
    if now < NEXT_REFRESH.load(Ordering::Relaxed) {
        return;
    }
    NEXT_REFRESH.store(now + 250, Ordering::Relaxed);
    let version = bindings::version();
    let changed = version != st.version;
    if changed {
        st.version = version;
        st.cfg = bindings::current();
        st.menu_space_alias = icons::menu_space_alias(&st.cfg);
        st.caps.clear();
        make_prompts_again();
    }
    // SAFETY: the supported image; the reads the controls make every frame.
    let state = unsafe { player_state(game_base(), &st.cfg) };
    if state != st.state || changed {
        st.state = state;
        st.map = icons::icon_map(&st.cfg, state, &st.keycaps);
        if !st.logged_states.contains(&state) {
            st.logged_states.push(state);
            let mut line = String::new();
            for &(from, to) in &st.map {
                let btn = icons::BUTTONS.iter().find(|b| b.0 == from).map_or("?", |b| b.2);
                let key = st.keycaps.get((to - icons::KEYCAP_BASE) as usize).map(|&c| crate::config::key_name(c)).unwrap_or_default();
                let _ = std::fmt::Write::write_fmt(&mut line, format_args!(" {btn}={key}"));
            }
            tracing::debug!("prompts: the keys in state {state}:{line}");
        }
    }
}

unsafe extern "system" fn ui_find(registry: usize, name: *const u8) -> *const u8 {
    let base = game_base();
    let original: unsafe extern "system" fn(usize, *const u8) -> *const u8 = std::mem::transmute(base + UI_FIND as usize);
    let r = original(registry, name);
    if r.is_null() || name.is_null() {
        return r;
    }
    let mut len = 0;
    while len < 120 && *name.add(len) != 0 {
        len += 1;
    }
    let n = std::slice::from_raw_parts(name, len);
    // The first lookup comes after the game's start-up code: the controls start here.
    crate::engine::runtime::start();
    if n != b"input_icons.gfx" {
        return r;
    }
    static FIRST: AtomicBool = AtomicBool::new(true);
    if FIRST.swap(false, Ordering::Relaxed) {
        tracing::info!(ours = URL.get().is_some(), "prompts: the title asked for its button icons");
        if let Some(f) = ICONS_ASKED.get() {
            f();
        }
    }
    URL.get().map_or(r, |u| u.as_ptr())
}

#[allow(clippy::too_many_arguments)]
unsafe extern "system" fn icon_list(a: usize, list: *mut u32, c: usize, d: usize, e: usize, f: usize, g: usize, h: usize, i: usize, j: usize, k: usize) -> usize {
    let base = game_base();
    let original: unsafe extern "system" fn(usize, *mut u32, usize, usize, usize, usize, usize, usize, usize, usize, usize) -> usize =
        std::mem::transmute(base + ICON_LIST as usize);
    let mut saved = [0u32; 6];
    let mut n = 0usize;
    if !list.is_null() {
        if let Some(mut guard) = state() {
            if let Some(st) = guard.as_mut().filter(|st| !st.numbers.is_empty()) {
                refresh(st);
                n = (list.cast::<u8>().add(0x18).cast::<u32>().read() as usize).min(6);
                for (idx, s) in saved.iter_mut().enumerate().take(n) {
                    *s = list.add(idx).read();
                }
                for (idx, to) in shown_list(st, &saved[..n]).into_iter().enumerate().take(n) {
                    list.add(idx).write(to);
                }
            }
        }
    }
    let r = original(a, list, c, d, e, f, g, h, i, j, k);
    if n > 0 {
        boxes::widen(list as usize, j);
    }
    for idx in 0..n {
        list.add(idx).write(saved[idx]);
    }
    r
}

/// Puts the hooks in (before the title runs), with our library if there is one. Without it only
/// the lookup is hooked: the controls start from there, and the title shows its own icons.
pub unsafe fn install(base: usize, library: Option<Library>) {
    hooks::redirect(base, UI_FIND_CALL, UI_FIND, ui_find as *const () as usize, "the UI file lookup: no keyboard and mouse");
    let Some(library) = library else { return };
    let bytes: &'static [u8] = Box::leak(library.bytes.into_boxed_slice());
    let url = format!("memory:${:016X},{},0:truekeys_input_icons\0", bytes.as_ptr() as usize, bytes.len());
    let _ = URL.set(Box::leak(url.into_bytes().into_boxed_slice()));
    boxes::install(base, &library.widths);
    let cfg = bindings::current();
    let mut st = State {
        version: bindings::version(),
        menu_space_alias: icons::menu_space_alias(&cfg),
        state: "menu",
        keycaps: crate::caps::all().into_iter().map(|(k, _)| k).collect(),
        map: Vec::new(),
        numbers: library.numbers.iter().copied().collect(),
        logged_states: Vec::new(),
        caps: std::collections::BTreeMap::new(),
        logged_tokens: Vec::new(),
        cfg,
    };
    st.map = icons::icon_map(&st.cfg, st.state, &st.keycaps);
    if let Ok(mut s) = STATE.lock() {
        *s = Some(st);
    }
    let redirect = |at, target, to: *const (), what: &str| hooks::redirect(base, at, target, to as usize, what);
    redirect(ICON_LIST_CALL, ICON_LIST, icon_list as *const (), "the prompts' icons");
    for at in ICON_RESOLVE_CALLS {
        redirect(at, ICON_RESOLVE, icon_resolve as *const (), "the prompts' tokens");
    }
    redirect(HINT_PRE_UPDATE_CALL, HINT_PRE_UPDATE, hint_pre_update as *const (), "the hints' update");
    for at in BUTTON_ICON_CALLS {
        redirect(at, BUTTON_ICON, button_icon as *const (), "the button icons");
    }
    hooks::swap_slot(base, ICON_SOURCE_SLOT, ICON_SOURCE, icon_source as *const () as usize, "the hints' icon source");
    redirect(UI_TAKE_REFRESH_CALL, UI_TAKE_REFRESH, take_refresh as *const (), "the interfaces' refresh");
    let gauge = gauge_icon as *const std::ffi::c_void;
    if let Err(why) = hooks::redirect_with_tail_jumps(
        base,
        hooks::game_size(),
        &[CallSite { call_rva: GAUGE_ICON_CALL, original_rva: GAUGE_ICON, replacement: gauge }],
        &[TailJumpSite { jump_rva: GAUGE_ICON_JUMP, original_rva: GAUGE_ICON, replacement: gauge }],
    ) {
        crate::problem(&format!("the ring gauges' icons are not hooked: {why}"));
    }
}

/// A C string (at most `max` bytes).
unsafe fn c_text(p: *const u8, max: usize) -> String {
    let mut n = 0;
    while n < max && *p.add(n) != 0 {
        n += 1;
    }
    String::from_utf8_lossy(std::slice::from_raw_parts(p, n)).into_owned()
}

/// The action with this name hash: its name without INPUT_, or `ID_<index>` (as the
/// bindings name an action with no known name).
fn action_by_hash(hash: u32) -> Option<String> {
    let id = crate::actions::by_hash(hash)?;
    Some(crate::actions::name(id).map_or_else(|| format!("ID_{id:03X}"), String::from))
}

/// The name hash of the action with this id.
fn action_hash(id: usize) -> Option<u32> {
    crate::actions::ACTIONS.get(id).map(|a| a.0)
}

/// The action of a prompt token (`INPUT_X`, `INPUTHC_0x<hash>`, with `~` and `|...` around).
fn token_action(text: &str) -> Option<String> {
    let name = text.trim_start_matches('~');
    let name = &name[..name.find(['~', '|', ',']).unwrap_or(name.len())];
    if let Some(h) = name.strip_prefix("INPUTHC_0x") {
        return u32::from_str_radix(h, 16).ok().and_then(action_by_hash);
    }
    name.strip_prefix("INPUT_").filter(|n| !n.is_empty()).map(String::from)
}

/// Logs a token the runtime has no keycap rule for, once (`site`: which hook saw it; `found`: what
/// the game itself found).
fn log_unknown(token: &str, site: &str, found: impl std::fmt::Display) {
    let Some(mut guard) = state() else { return };
    let Some(st) = guard.as_mut() else { return };
    if st.logged_tokens.len() < 300 && !st.logged_tokens.iter().any(|t| t == token) {
        st.logged_tokens.push(String::from(token));
        tracing::debug!("keycaps: token {token} ({site}): no keycap rule; the game found {found}");
    }
}

/// For confirmation tokens, use the UI's current scope as the hint is built.
fn confirm_uses_space(st: &State, action: &str) -> bool {
    use crate::engine::runtime;
    if icons::is_menu_accept(action) {
        (st.menu_space_alias && (st.state == "menu" || runtime::pause_menu_open(game_base())))
            || (action == "FRONTEND_ACCEPT"
                && runtime::file_hint_action(game_base()) == Some(action))
    } else {
        action == "FEED_MESSAGE_ACCEPT" && runtime::file_hint_action(game_base()) == Some(action)
    }
}

/// The key the player presses for `action` now (in this state, else in any).
fn key_now(st: &State, action: &str) -> Option<u16> {
    icons::key_for_action(&st.cfg, st.state, action).or_else(|| icons::key_for_action_anywhere(&st.cfg, action))
}

/// A picture for a token naming several actions (`INPUTHC_0x..,INPUTHC_0x..`) pressed together,
/// when their keys have one: the left + right mouse buttons -> both buttons lit.
fn combined_icon(st: &mut State, token: &str) -> Option<u32> {
    let body = token.trim_start_matches('~');
    let body = &body[..body.find(['~', '|']).unwrap_or(body.len())];
    if !body.contains(',') {
        return None;
    }
    let mut keys: Vec<u16> = body.split(',').filter_map(token_action).filter_map(|a| key_now(st, &a)).collect();
    keys.sort_unstable();
    keys.dedup();
    let (left, right) = (crate::config::key_code("Mouse1")?, crate::config::key_code("Mouse2")?);
    let icon = (keys.len() == 2 && keys.contains(&left) && keys.contains(&right)).then_some(BOTH_BUTTONS_ICON)?;
    if st.logged_tokens.len() < 300 && !st.logged_tokens.iter().any(|t| t == token) {
        st.logged_tokens.push(String::from(token));
        tracing::debug!("keycaps: token {token} in {} -> both mouse buttons, icon {icon}", st.state);
    }
    Some(icon)
}

/// The keycap icon for `action` in the current state (None: no key, or no keycap for it).
fn keycap_for(st: &mut State, action: &str, token: &str) -> Option<u32> {
    if icons::fishing_reel_hint(token) {
        log_once("fishing reel hint", format_args!("keycaps: fishing reel {token} -> scroll icon {SCROLL_ICON}"));
        return Some(SCROLL_ICON);
    }
    if (action == "GAME_MENU_ACCEPT" && crate::engine::runtime::picker_space_hint())
        || confirm_uses_space(st, action)
    {
        return icons::space_keycap(&st.cfg, &st.keycaps);
    }
    let state = st.state;
    // A `layer:` section that is on (the radio menu's [radio]) decides first; a wheel notch there
    // shows the scroll wheel picture. Not cached: layers come and go.
    let layers: Vec<&str> = st.cfg.sections.iter().map(|s| s.name.as_str()).filter(|n| crate::engine::runtime::layer_on(n)).collect();
    if !layers.is_empty() {
        // A prompt asking for another name of the same input (the radio menu's rail asks for
        // the menu-wide right stick; the defaults bind the quick-select one).
        let same = SAME_INPUT.iter().find(|(asked, _)| *asked == action).map_or(action, |&(_, bound)| bound);
        if let Some((held, key)) = icons::nested_layer_key_for_action(&st.cfg, &layers, same) {
            if held == 0x02 && (key == crate::config::WHEEL_UP || key == crate::config::WHEEL_DOWN) {
                return Some(RIGHT_SCROLL_ICON);
            }
        }
    }
    if let Some(key) = icons::layer_key_for_action(&st.cfg, &layers, action) {
        return if key == crate::config::WHEEL_UP || key == crate::config::WHEEL_DOWN {
            Some(SCROLL_ICON)
        } else {
            cap_of(st, key)
        };
    }
    if let Some(icon) = combined_icon(st, token) {
        return Some(icon);
    }
    let (tabs, accept) = crate::engine::runtime::shop_hints();
    if let Some(key) = icons::shop_hint_key(&st.cfg, action, tabs, accept) {
        return cap_of(st, key);
    }
    if let Some(&c) = st.caps.get(&(String::from(action), state)) {
        return c;
    }
    // A key for the action in this state; else in any state (a minigame can take the player's
    // controls while its prompt is up: the rev ring asks for the car's accelerate in "foot").
    let key = icons::key_for_action(&st.cfg, state, action).or_else(|| icons::key_for_action_anywhere(&st.cfg, action));
    let cap = key.and_then(|k| cap_of(st, k));
    if st.caps.len() > 2000 {
        st.caps.clear();
    }
    st.caps.insert((String::from(action), state), cap);
    if st.logged_tokens.len() < 300 && !st.logged_tokens.iter().any(|t| t == token) {
        st.logged_tokens.push(String::from(token));
        let shown = key.map(crate::config::key_name).unwrap_or_else(|| String::from("-"));
        tracing::debug!("keycaps: token {token} ({action}) in {state} -> key {shown}, icon {cap:?}");
    }
    cap
}

unsafe extern "system" fn icon_resolve(this: usize, token: *const u8, list: *mut u32) -> u8 {
    let base = game_base();
    let orig: unsafe extern "system" fn(usize, *const u8, *mut u32) -> u8 = std::mem::transmute(base + ICON_RESOLVE as usize);
    let r = orig(this, token, list);
    if token.is_null() || list.is_null() || crate::pad_in_use() {
        return r;
    }
    let text = c_text(token, 96);
    let Some(action) = token_action(&text) else {
        let count = (list.cast::<u8>().add(0x18).cast::<u32>().read() as usize).min(6);
        if let Some(id) = group_icon(&text) {
            if r == 0 || count == 0 {
                list.write(id);
                list.cast::<u8>().add(0x18).cast::<u32>().write(1);
                list.cast::<u8>().add(0x1C).cast::<u32>().write(5);
                log_unknown(&text, "resolver", format!("{r}; given group icon {id}"));
                return 1;
            }
        }
        let ids: Vec<u32> = (0..count).map(|i| list.add(i).read()).collect();
        log_unknown(&text, "resolver", format!("{r}, icons {ids:?}"));
        return r;
    };
    if icons::is_script_trigger(&action) {
        crate::engine::runtime::note_trigger_hint();
    }
    let count_at = list.cast::<u8>().add(0x18).cast::<u32>();
    let kind_at = list.cast::<u8>().add(0x1C).cast::<u32>();
    let count = (count_at.read() as usize).min(6);
    let cap = {
        let Some(mut guard) = state() else { return r };
        let Some(st) = guard.as_mut() else { return r };
        refresh(st);
        keycap_for(st, &action, &text)
    };
    match cap {
        Some(id) if r == 0 || count == 0 || (id == SCROLL_ICON && icons::fishing_reel_hint(&text)) => {
            list.write(id);
            count_at.write(1);
            kind_at.write(5);
            1
        }
        Some(id) if count == 1 => {
            list.write(id);
            r
        }
        // Several icons that are all the same button (a hold prompt's ring draws them): each one
        // becomes the keycap. Different buttons (a combo) stay as the game has them.
        Some(id) if count > 1 => {
            let ids: Vec<u32> = (0..count).map(|i| list.add(i).read()).collect();
            let same = ids.iter().all(|&i| i == ids[0]);
            log_once(&format!("resolver {text} {count}"), format_args!("keycaps: token {text} ({action}): {count} icons {ids:?}{}", if same { format!(" -> {id} each") } else { String::from(", different buttons: left as they are") }));
            if same {
                for i in 0..count {
                    list.add(i).write(id);
                }
            }
            r
        }
        _ => r,
    }
}

/// The builder's "controller input -> button icon": the game's icon, then the keycap the current
/// state's map gives that button (as the prompt lists get), so a list built here shows keys too.
unsafe extern "system" fn button_icon(input: u32, a: u8, b: u8) -> i32 {
    let base = game_base();
    let orig: unsafe extern "system" fn(u32, u8, u8) -> i32 = std::mem::transmute(base + BUTTON_ICON as usize);
    let id = orig(input, a, b);
    if id < 0 {
        return id;
    }
    let Some(guard) = state() else { return id };
    let Some(st) = guard.as_ref() else { return id };
    if id == 30 && !crate::pad_in_use() && crate::engine::runtime::picker_space_hint() {
        if let Some(keycap) = icons::picker_accept_keycap(&st.cfg, &st.keycaps, id as u32) {
            return keycap as i32;
        }
    }
    let to = shown(st, id as u32);
    // The throttle key (W, whose wheel sets the level): "W + wheel" on the prompts built here (the
    // revving ring).
    let key = to.checked_sub(icons::KEYCAP_BASE).and_then(|i| st.keycaps.get(i as usize).copied());
    if key == Some(0x57) && icons::wheel_level_key(&st.cfg, st.state) == Some(0x57) {
        return W_SCROLL_ICON as i32;
    }
    to as i32
}

/// The prompt token for the action(s) gauge `slot` shows, from its record in the component
/// (`0x1A8 + 0x30 * slot`: +0 a fixed icon, +4 the actions' binding slots, +0x1C how many,
/// +0x20 an action's hash, +0x24 a group's, +0x28 an action's id, +0x2C which of them it is).
/// None for a fixed icon.
unsafe fn gauge_token(base: usize, component: usize, slot: usize) -> Option<String> {
    /// The player's control: each action's binding slot (number, scheme), by action id.
    const BINDINGS: usize = 0x2A50;
    const ACTIONS: usize = 0x35A;
    let at = component + 0x1A8 + 0x30 * slot;
    let word = |off: usize| ((at + off) as *const u32).read_unaligned();
    let hashes: Vec<u32> = match word(0x2C) {
        1 => (0..(word(0x1C) as usize).min(6))
            .filter_map(|i| {
                // (u16 number, u8 scheme); the byte after is padding in both.
                let want = word(4 + 4 * i) & 0x00FF_FFFF;
                let id = (0..ACTIONS).find(|id| want & 0xFFFF != 0 && ((base + PAD_ONE + BINDINGS + 4 * id) as *const u32).read_unaligned() & 0x00FF_FFFF == want)?;
                action_hash(id)
            })
            .collect(),
        2 => vec![word(0x20)],
        3 => vec![word(0x24)],
        4 => action_hash(word(0x28) as usize).into_iter().collect(),
        _ => return None,
    };
    let mut token = String::new();
    for h in hashes {
        if !token.is_empty() {
            token.push(',');
        }
        let _ = std::fmt::Write::write_fmt(&mut token, format_args!("INPUTHC_0x{h:08x}"));
    }
    Some(token)
}

/// The icon the gauge of `action` gets when the other gauge has the other trigger: the mouse button
/// it is on with the way the split pressure meter moves it (the left trigger up / down, the right
/// one sideways). `key` is the action's key.
fn trigger_pair_icon(action: &str, other: &str, key: Option<u16>) -> Option<u32> {
    let left = match (action, other) {
        ("SCRIPT_LT", "SCRIPT_RT") => true,
        ("SCRIPT_RT", "SCRIPT_LT") => false,
        _ => return None,
    };
    match (key?, left) {
        (0x02, true) => Some(RIGHT_UP_DOWN_ICON),
        (0x01, false) => Some(LEFT_SIDEWAYS_ICON),
        (0x01, true) => Some(LEFT_UP_DOWN_ICON),
        (0x02, false) => Some(RIGHT_SIDEWAYS_ICON),
        _ => None,
    }
}

/// A ring gauge's icon: the key the player presses for its action, in the game's own ring.
unsafe extern "system" fn gauge_icon(gauges: usize, slot: u8, icon: u32) {
    let base = game_base();
    let orig: unsafe extern "system" fn(usize, u8, u32) = std::mem::transmute(base + GAUGE_ICON as usize);
    let to = if gauges == 0 || slot > 1 {
        None
    } else if crate::pad_in_use() {
        state().and_then(|st| st.as_ref().map(|st| shown(st, icon)))
    } else {
        gauge_key(base, gauges - 8, slot as usize, icon)
    };
    orig(gauges, slot, to.unwrap_or(icon));
}

unsafe fn gauge_key(base: usize, component: usize, slot: usize, icon: u32) -> Option<u32> {
    let token = gauge_token(base, component, slot)?;
    let other = gauge_token(base, component, 1 - slot).and_then(|t| token_action(&t)).unwrap_or_default();
    let action = token_action(&token);
    if action.as_deref().is_some_and(icons::is_script_trigger) {
        crate::engine::runtime::note_trigger_hint();
    }
    let shown = {
        let mut guard = STATE.lock().ok()?;
        let st = guard.as_mut()?;
        refresh(st);
        match &action {
            Some(a) => {
                let meter = st.cfg.pressure_key.is_some() && st.cfg.pressure_actions.iter().any(|p| p == a);
                let pair = if meter { trigger_pair_icon(a, &other, key_now(st, a)) } else { None };
                pair.or_else(|| keycap_for(st, a, &token))
            }
            None => group_icon(&token),
        }
    };
    log_once(&format!("gauge {slot} {token} {shown:?}"), format_args!("keycaps: gauge {slot} asks for {token:?} ({}): the game's icon {icon} -> {shown:?}", action.as_deref().unwrap_or("-")));
    shown
}

/// Logs a line once per `key` (a handful of rare cases).
fn log_once(key: &str, line: std::fmt::Arguments) {
    static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let Ok(mut seen) = SEEN.try_lock() else { return };
    if seen.len() < 200 && !seen.iter().any(|k| k == key) {
        seen.push(String::from(key));
        tracing::debug!("{line}");
    }
}

type IconSource = unsafe extern "system" fn(usize, *const u8, usize, *mut u32, usize, usize, usize, usize, usize, usize, usize) -> i32;

#[allow(clippy::too_many_arguments)]
unsafe extern "system" fn icon_source(this: usize, name: *const u8, len: usize, list: *mut u32, a: usize, b: usize, c: usize, d: usize, e: usize, f: usize, g: usize) -> i32 {
    let base = game_base();
    let orig: IconSource = std::mem::transmute(base + ICON_SOURCE as usize);
    let n = orig(this, name, len, list, a, b, c, d, e, f, g);
    if name.is_null() || list.is_null() || crate::pad_in_use() {
        return n;
    }
    let text = c_text(name, 96);
    let Some(action) = token_action(&text) else {
        if n > 0 {
            return n;
        }
        if let Some(id) = group_icon(&text) {
            list.write(id);
            list.cast::<u8>().add(0x18).cast::<u32>().write(1);
            list.cast::<u8>().add(0x1C).cast::<u32>().write(5);
            log_unknown(&text, "icon source", format!("{n} icons; given group icon {id}"));
            return 1;
        }
        log_unknown(&text, "icon source", format!("{n} icons"));
        return n;
    };
    let cap = {
        let Some(mut guard) = state() else { return n };
        let Some(st) = guard.as_mut() else { return n };
        refresh(st);
        keycap_for(st, &action, &text)
    };
    let Some(id) = cap else { return n };
    // The game found its own icons (a controller button): the keycap instead. Before, only an
    // empty result was filled, so a hold prompt's ring kept the controller's button.
    if n > 0 {
        let ids: Vec<u32> = (0..(n as usize).min(6)).map(|i| list.add(i).read()).collect();
        log_once(&format!("source {text}"), format_args!("keycaps: icon source {text} ({action}): the game's icons {ids:?} -> {id}"));
    }
    list.write(id);
    list.cast::<u8>().add(0x18).cast::<u32>().write(1);
    list.cast::<u8>().add(0x1C).cast::<u32>().write(5);
    1
}

fn refresh_confirmation_hint(widget: usize, token: &str, fingerprint: u64, now: u64) -> bool {
    let name = token.trim_start_matches('~');
    let name = &name[..name.find(['~', '|', ',']).unwrap_or(name.len())];
    let action = match name {
        "INPUT_FRONTEND_ACCEPT" | "INPUTHC_0xc7b5340a" => Some("FRONTEND_ACCEPT"),
        "INPUT_FRONTEND_RDOWN" | "INPUTHC_0x5734a944" => Some("FRONTEND_RDOWN"),
        "INPUT_GAME_MENU_ACCEPT" | "INPUTHC_0x43dbf61f" => Some("GAME_MENU_ACCEPT"),
        "INPUT_MAP_MENU_ACCEPT" | "INPUTHC_0x8dddc16e" => Some("MAP_MENU_ACCEPT"),
        "INPUT_FEED_MESSAGE_ACCEPT" | "INPUTHC_0x79767699" => Some("FEED_MESSAGE_ACCEPT"),
        _ => None,
    };
    let use_space = if let Some(action) = action {
        let Some(st) = state() else { return false };
        st.as_ref().is_some_and(|st| confirm_uses_space(st, action))
    } else {
        false
    };
    let Ok(mut seen) = CONFIRM_HINTS.try_lock() else { return false };
    let last = CONFIRM_HINTS_LAST_ACTIVE.load(Ordering::Relaxed);
    if now.saturating_sub(last) >= 1_000 {
        seen.clear();
    }
    if use_space {
        CONFIRM_HINTS_LAST_ACTIVE.store(now, Ordering::Relaxed);
    }
    let prior = seen.iter().position(|&(w, _)| w == widget);
    match (prior, use_space) {
        (Some(i), true) if seen[i].1 == fingerprint => return false,
        (Some(i), true) => seen[i].1 = fingerprint,
        (Some(i), false) => { seen.swap_remove(i); }
        (None, false) => return false,
        (None, true) => {
            if seen.len() >= 32 {
                seen.clear();
            }
            seen.push((widget, fingerprint));
        }
    }
    if seen.is_empty() {
        CONFIRM_HINTS_LAST_ACTIVE.store(0, Ordering::Relaxed);
    }
    true
}

unsafe extern "system" fn hint_pre_update(w: usize, b: usize) -> u64 {
    let base = game_base();
    let orig: unsafe extern "system" fn(usize, usize) -> u64 = std::mem::transmute(base + HINT_PRE_UPDATE as usize);
    let r = orig(w, b);
    if w == 0 {
        return r;
    }
    if crate::pad_in_use() {
        return r;
    }
    // Widget: token C string at +0x160, flags +0x14C, icon count +0x1C8.
    let flags = (w as *const u8).add(0x14C).cast::<u32>().read_unaligned();
    let count = (w as *const u8).add(0x1C8).cast::<i32>().read_unaligned();
    let now = now_ms();
    let last = CONFIRM_HINTS_LAST_ACTIVE.load(Ordering::Relaxed);
    let check_confirm = crate::engine::runtime::paused_hint_scan()
        || (last != 0 && now.saturating_sub(last) < 1_000);
    if flags & 0x600 != 0 || (!check_confirm && (count != 0 || flags & 2 != 0)) {
        return r;
    }
    let tok_p = (w as *const u8).add(0x160).cast::<usize>().read_unaligned();
    if tok_p < 0x10000 || crate::peek::copy(tok_p, 1).is_none() {
        return r;
    }
    let tok = c_text(tok_p as *const u8, 96);
    let th = tok.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, c| (h ^ c as u64).wrapping_mul(0x100_0000_01b3));
    let confirm_refresh = check_confirm && refresh_confirmation_hint(w, &tok, th, now);
    let nudge = confirm_refresh || count == 0 && flags & 2 == 0 && tok.trim_start_matches('~').starts_with("INPUT") && {
        let Ok(mut seen) = HINTS.try_lock() else { return r };
        if seen.len() > 256 {
            seen.clear();
        }
        let i = match seen.iter().position(|e| e.0 == w) {
            Some(i) => i,
            None => {
                seen.push((w, th, 0));
                seen.len() - 1
            }
        };
        let e = &mut seen[i];
        if e.1 != th {
            *e = (w, th, 0);
        }
        let go = now.wrapping_sub(e.2) >= 1000;
        if go {
            e.2 = now;
        }
        go
    };
    if nudge {
        mark_dirty(base, w);
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gauge_icons_for_the_drills_triggers() {
        // The default keys: LT on the right button (up / down), RT on the left one (sideways).
        assert_eq!(trigger_pair_icon("SCRIPT_LT", "SCRIPT_RT", Some(0x02)), Some(RIGHT_UP_DOWN_ICON));
        assert_eq!(trigger_pair_icon("SCRIPT_RT", "SCRIPT_LT", Some(0x01)), Some(LEFT_SIDEWAYS_ICON));
        // The buttons swapped, another key, a gauge alone.
        assert_eq!(trigger_pair_icon("SCRIPT_LT", "SCRIPT_RT", Some(0x01)), Some(LEFT_UP_DOWN_ICON));
        assert_eq!(trigger_pair_icon("SCRIPT_LT", "SCRIPT_RT", Some(0x45)), None);
        assert_eq!(trigger_pair_icon("SCRIPT_RT", "", Some(0x01)), None);
        assert_eq!(trigger_pair_icon("CONTEXT_LT", "CONTEXT_RT", Some(0x02)), None);
    }

    #[test]
    fn an_interface_is_made_again_once_a_change() {
        let mut made = HashMap::new();
        assert!(due(&mut made, 0x1000, 1));
        assert!(!due(&mut made, 0x1000, 1));
        assert!(due(&mut made, 0x2000, 1), "each interface by itself");
        assert!(due(&mut made, 0x1000, 2), "the next change");
        assert!(!due(&mut made, 0x1000, 2));
    }

    #[test]
    fn action_ids_and_hashes() {
        assert_eq!(action_hash(0x2C3), Some(0x2b31_4a1e));
        assert_eq!(action_by_hash(action_hash(0x2C4).unwrap()).as_deref(), Some("SCRIPT_RT"));
        assert_eq!(action_hash(0x9999), None);
        assert_eq!(token_action("~INPUTHC_0x2b314a1e|Hold~").as_deref(), Some("SCRIPT_LT"));
    }

    /// One library, the icon by the device in use: keys, the DualShock's buttons, the title's own.
    #[test]
    fn the_icons_follow_the_device() {
        let cfg = Arc::new(Config::layered(&[bindings::DEFAULT]).0);
        let keycaps: Vec<u16> = crate::caps::all().into_iter().map(|(k, _)| k).collect();
        let a = 30;
        let stick = (4..60).find(|&n| kg::is_group(n)).unwrap();
        let mut st = State {
            version: 1,
            menu_space_alias: false,
            state: "foot",
            map: icons::icon_map(&cfg, "foot", &keycaps),
            numbers: HashSet::new(),
            logged_states: Vec::new(),
            caps: std::collections::BTreeMap::new(),
            logged_tokens: Vec::new(),
            keycaps,
            cfg,
        };
        st.numbers.extend(st.map.iter().map(|m| m.1).chain([kg::DS4 + a, kg::DS4 + stick, kg::KEYS + stick, a, stick]));
        let cap = st.map.iter().find(|m| m.0 == a).unwrap().1;
        let see = |ids: &[u32]| shown_list(&st, ids)[..ids.len()].to_vec();

        assert_eq!(see(&[a, stick]), [cap, kg::KEYS + stick]);
        assert_eq!(see(&[kg::DS4 + a]), [cap], "a list made while the pad was used");
        crate::set_pad_in_use(true);
        set_ds4(true);
        assert_eq!(see(&[a, stick]), [kg::DS4 + a, kg::DS4 + stick]);
        assert_eq!(see(&[kg::KEYS + stick]), [kg::DS4 + stick]);
        set_ds4(false);
        assert_eq!(see(&[a, stick]), [a, stick]);
        assert_eq!(see(&[kg::DS4 + a]), [a]);
        assert_eq!(see(&[77]), [77], "a number the library lacks");
        crate::set_pad_in_use(false);
    }
}
