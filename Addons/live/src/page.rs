//! C3LIVE: the page the host and the trainer inside the game share (docs/topics/live.md "The page"): one command and its
//! answer, and what the game says of itself, written at each of the trainer's steps. Both take this file in, so the two
//! cannot differ (`Addons/zrox/game/mods/trainer/src/live.rs` by its path); it names nothing outside `core` for that.

use core::sync::atomic::{fence, AtomicU32, AtomicU64, AtomicU8, Ordering::*};

/// The variable that names the page's address (hexadecimal, `0x` before it) to the trainer.
pub const VARIABLE: &str = "LARP_LIVE_PAGE";
const MAGIC: u64 = 0x3145_5649_4C33_4321;
pub const ASK_MOST: usize = 4096;
pub const ANSWER_MOST: usize = 32768;

/// How a word of the state is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Int,
    Float,
    Hex,
}

macro_rules! fields {
    ($($id:ident $name:literal $kind:ident,)*) => {
        /// A word of the state.
        #[repr(usize)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Field { $($id),* }
        /// Their names and kinds, in the page's order.
        pub const FIELDS: &[(&str, Kind)] = &[$(($name, Kind::$kind)),*];
    };
}

// Metres, metres a second, degrees (heading and yaw: 0 north, 90 west; pitch: up).
fields! {
    Step "step" Int,
    Ms "since_ms" Int,
    X "x" Float,
    Y "y" Float,
    Z "z" Float,
    Heading "heading" Float,
    Vx "vx" Float,
    Vy "vy" Float,
    Vz "vz" Float,
    Speed "speed" Float,
    Health "health" Float,
    Alive "alive" Int,
    InCar "in_car" Int,
    Car "car" Hex,
    CarHealth "car_health" Float,
    CarUp "car_up" Float,
    CamX "cam_x" Float,
    CamY "cam_y" Float,
    CamZ "cam_z" Float,
    CamYaw "cam_yaw" Float,
    CamPitch "cam_pitch" Float,
    CamRoll "cam_roll" Float,
    CamFov "cam_fov" Float,
    OwnCam "own_cam" Int,
    Clock "clock" Int,
    Frozen "frozen" Int,
    WeatherFrom "weather_from" Hex,
    WeatherTo "weather_to" Hex,
    WeatherBlend "weather_blend" Float,
    Slow "slow" Float,
    Wanted "wanted" Int,
    Interior "interior" Hex,
    Teleporting "teleporting" Int,
    Cutscene "cutscene" Int,
    Mission "mission" Int,
    Menu "menu" Int,
    Peds "peds" Int,
    Cars "cars" Int,
    // C3HUNT: the rain where the player is and the ground's wetness (0 to 1); the lightning's kind (0 none), how many struck.
    Rain "rain" Float,
    RainHeavy "rain_heavy" Float,
    Wet "wet" Float,
    Soaked "soaked" Float,
    Lightning "lightning" Int,
    Strikes "strikes" Int,
}

pub const WORDS: usize = FIELDS.len();

#[repr(C)]
pub struct Page {
    magic: AtomicU64,
    /// Odd while the state is being written.
    state_turn: AtomicU32,
    /// The last command's number, the last one read by the trainer, and the last one answered.
    asked: AtomicU32,
    taken: AtomicU32,
    answered: AtomicU32,
    ask_len: AtomicU32,
    answer_len: AtomicU32,
    state: [AtomicU32; WORDS],
    ask: [AtomicU8; ASK_MOST],
    answer: [AtomicU8; ANSWER_MOST],
}

fn store(to: &[AtomicU8], from: &[u8]) -> u32 {
    let n = from.len().min(to.len());
    for (to, from) in to.iter().zip(from) {
        to.store(*from, Relaxed);
    }
    n as u32
}

fn load(from: &[AtomicU8], len: u32, to: &mut [u8]) -> usize {
    let n = (len as usize).min(from.len()).min(to.len());
    for (to, from) in to[..n].iter_mut().zip(from) {
        *to = from.load(Relaxed);
    }
    n
}

// (Each side uses its own half of these.)
#[allow(dead_code)]
impl Page {
    /// The host's, on zeroed memory: said to be a page.
    pub fn made(&self) {
        self.magic.store(MAGIC, Release);
    }

    /// The page at `address`, if one is there.
    ///
    /// # Safety
    /// `address` is 0 or memory of a page's size and alignment that is never freed.
    pub unsafe fn at(address: usize) -> Option<&'static Page> {
        if address == 0 || address % core::mem::align_of::<Page>() != 0 {
            return None;
        }
        // SAFETY: the caller's promise.
        let page = unsafe { &*(address as *const Page) };
        (page.magic.load(Acquire) == MAGIC).then_some(page)
    }

    /// Puts a command there (one asker at a time); its number.
    pub fn ask(&self, text: &str) -> u32 {
        self.ask_len.store(store(&self.ask, text.as_bytes()), Relaxed);
        self.asked.fetch_add(1, Release) + 1
    }

    /// The last command's number.
    pub fn asked(&self) -> u32 {
        self.asked.load(Acquire)
    }

    /// Reads the last command's bytes into `to`; its number and how many. A new one may be put there from then on.
    pub fn take(&self, to: &mut [u8]) -> (u32, usize) {
        let number = self.asked();
        let n = load(&self.ask, self.ask_len.load(Relaxed), to);
        self.taken.store(number, Release);
        (number, n)
    }

    /// The last command the trainer has read.
    pub fn taken(&self) -> u32 {
        self.taken.load(Acquire)
    }

    /// Answers command `number` (one answerer).
    pub fn answer(&self, number: u32, text: &str) {
        self.answer_len.store(store(&self.answer, text.as_bytes()), Relaxed);
        self.answered.store(number, Release);
    }

    /// The last command answered.
    pub fn answered(&self) -> u32 {
        self.answered.load(Acquire)
    }

    /// The last answer's bytes into `to`; how many.
    pub fn answer_text(&self, to: &mut [u8]) -> usize {
        load(&self.answer, self.answer_len.load(Relaxed), to)
    }

    /// Writes the state (one writer).
    pub fn write_state(&self, words: &[u32; WORDS]) {
        let turn = self.state_turn.load(Relaxed);
        self.state_turn.store(turn.wrapping_add(1), Relaxed);
        fence(Release);
        for (to, from) in self.state.iter().zip(words) {
            to.store(*from, Relaxed);
        }
        self.state_turn.store(turn.wrapping_add(2), Release);
    }

    /// The state as a whole; `None`: none was written yet, or it was being written each time.
    pub fn state(&self) -> Option<[u32; WORDS]> {
        for _ in 0..1000 {
            let turn = self.state_turn.load(Acquire);
            if turn == 0 {
                return None;
            }
            let mut words = [0; WORDS];
            for (to, from) in words.iter_mut().zip(&self.state) {
                *to = from.load(Relaxed);
            }
            fence(Acquire);
            if turn % 2 == 0 && self.state_turn.load(Relaxed) == turn {
                return Some(words);
            }
            core::hint::spin_loop();
        }
        None
    }
}
