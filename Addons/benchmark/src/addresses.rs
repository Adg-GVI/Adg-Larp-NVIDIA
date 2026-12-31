//! Where things are in the one build of the game the benchmark knows (`game_scarlett_master.exe`
//! 1.0.2.1): offsets in its image, and in its objects. [`known_build`] says whether a mapped image is
//! that build; nothing here is used on another.
//!
//! The addresses are Z-ROX's findings (`zrox-layout` `game.rs`, GPL-3.0-or-later, by KLVS and the
//! Z-ROX contributors): whoever reuses them credits "KLVS and Z-ROX".

/// The image's link time and size, from its PE header.
const TIMESTAMP: u32 = 0x6AF7_83D4;

/// Whether the image mapped at `base` is the build these addresses are for.
///
/// # Safety
/// `base` is a mapped PE image.
pub unsafe fn known_build(base: usize) -> bool {
    // SAFETY: the headers of a mapped image, by contract.
    unsafe {
        let pe = base + (base as *const u8).add(0x3C).cast::<u32>().read_unaligned() as usize;
        (pe as *const u32).read_unaligned() == u32::from_le_bytes(*b"PE\0\0") && ((pe + 8) as *const u32).read_unaligned() == TIMESTAMP
    }
}

/// The game's handler of its pad cheats, `void()`: a job that runs on its worker threads about 30
/// times a second, in play and before it. The benchmark runs from here.
pub const STEP: u32 = 0x01BA_E8B0;
/// Its first instructions: `push rsi; push rdi; push rbx; sub rsp, 0x30`.
pub const STEP_ENTRY: [u8; 7] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30];

/// Functions and globals.
pub const LOCAL_PLAYER_PED: u32 = 0x0AB5_6E38;
pub const PED_POOL: u32 = 0x0ABB_6918;
pub const VEHICLE_POOL: u32 = 0x0ABB_E8C8;
pub const ENTITY_SET_POSITION: u32 = 0x052A_E150;
pub const VEHICLE_SET_POSITION: u32 = 0x01A5_7430;
pub const SCRIPT_HANDLE_TO_ENTITY: u32 = 0x0035_0170;
pub const ENTITY_TO_SCRIPT_HANDLE: u32 = 0x002A_6520;
pub const ENTITY_SCRIPT_OWNER: u32 = 0x00B8_2E60;
pub const PHYSICS_COMPONENT: u32 = 0x050B_B780;
pub const PHYSICS_GET_VELOCITY: u32 = 0x04E4_0A00;
pub const PHYSICS_SET_VELOCITY: u32 = 0x001E_3B80;
pub const VEHICLE_NONRANDOM_OCCUPANT: u32 = 0x002F_AE00;
pub const VEHICLE_DELETE: u32 = 0x009E_A7E0;
pub const VEHICLE_FROM_ID: u32 = 0x00BC_0170;
pub const PED_CAN_BE_DELETED: u32 = 0x004C_8910;
pub const PED_DELETE: u32 = 0x0124_D700;
pub const PED_DAMAGE_COMPONENT: u32 = 0x04ED_A820;
pub const PED_SET_DAMAGE_MULTIPLIER: u32 = 0x04BE_3640;
pub const PED_INFO_COMPONENT: u32 = 0x04DA_6540;
pub const PED_VEHICLE_COMPONENT: u32 = 0x04DD_7540;
pub const DAMAGE_PROOF_COMPONENT: u32 = 0x003D_DB40;
pub const ENTITY_SET_DAMAGE_PROOF_FLAG: u32 = 0x0157_B6C0;
pub const WANTED_COMPONENT: u32 = 0x00D0_1E10;
pub const WANTED_CLEAR_FOR_PLAYER: u32 = 0x03EB_8530;
pub const WANTED_SET_LEVEL: u32 = 0x0236_7480;
pub const WANTED_SET_MAX_LEVEL: u32 = 0x0582_F080;
pub const WANTED_MAX_LEVEL: u32 = 0x0A02_06CC;
pub const GAME_CLOCK: u32 = 0x0AB5_CDC0;
pub const CLOCK_SET_TIME: u32 = 0x01AB_9B20;
pub const CLOCK_PAUSED: u32 = 0x092E_0031;
pub const WEATHER_COUNT: u32 = 0x0AB4_5E80;
pub const WEATHER_TYPES: u32 = 0x0AB4_5EB8;
pub const WEATHER_PERSIST: u32 = 0x0AB4_61CC;
pub const WEATHER_INDEX: u32 = 0x01CD_5210;
pub const WEATHER_RESET_FORCED: u32 = 0x0237_0E20;
pub const WEATHER_SET_NOW_PERSIST: u32 = 0x0237_1E60;
pub const WEATHER_CLEAR_PERSIST: u32 = 0x0237_0E70;
pub const TIME_WARP_BLOCKED: u32 = 0x098F_8278;
pub const TIME_SCALE_SET: u32 = 0x03E9_57B0;
pub const HEIGHTMAP_HEIGHT: u32 = 0x04E7_8810;
pub const GROUND_Z: u32 = 0x019A_FE80;
pub const FOCUS_SET_POS: u32 = 0x0275_FF60;
pub const FOCUS_STATE: u32 = 0x0AB5_6F20;
pub const COLLISION_REQUEST_AT: u32 = 0x0446_BD00;
pub const CAM_SCRIPT_DIRECTOR: u32 = 0x04EE_7630;
/// `i32 CreateCamera(director, u32 metadata)`, entered past its refusal outside a script's update.
pub const CAM_SCRIPT_CREATE_BODY: u32 = 0x05A7_34C0 + 0x0F;
pub const CAM_SCRIPT_DESTROY: u32 = 0x057F_3240;
/// `Camera* (i32 handle)`: 0 for a handle of none.
pub const CAM_OF_HANDLE: u32 = 0x01B3_A9E0;
/// The camera that had the most weight in the last frame's blend (a pointer).
pub const CAM_LEADING: u32 = 0x098C_1580;
pub const CAM_START_RENDERING: u32 = 0x05B7_EDC0;
pub const CAM_STOP_RENDERING: u32 = 0x018E_DFA0;
pub const ARRAY_I32_U16_REALLOCATE: u32 = 0x01D9_1900;
pub const SCRIPT_LOCK: u32 = 0x0AAD_44E0;
pub const LOCK_ENTER: u32 = 0x0000_4B40;
pub const LOCK_LEAVE: u32 = 0x04D9_DAB0;

/// The population's own switches, a byte each (1 on): what makes people asks the first (0x04ED_5040),
/// the vehicle population's update (0x00A2_ECF0) and every creation of a vehicle (0x0236_3C40) the
/// second. One routine of the game turns both on (0x0264_2B20), its twin both off (0x0264_3280).
pub const PEOPLE_ON: u32 = 0x0926_ABEC;
pub const VEHICLES_ON: u32 = 0x06AB_4CE5;
/// The population's densities, a float each (the game's normal 1): people, moving and parked vehicles'
/// caps, and the settings' factors of the two.
pub const DENSITIES: [u32; 5] = [0x06DD_5880, 0x0A4A_7D1C, 0x0A4A_7D24, 0x0A4A_7D2C, 0x0A4A_7D30];
/// The game's list of people still to be made (a pointer). The number at [`BUDGET_AT`] is the most made
/// of it a step: 0, and nobody is (0x1421f1dc0, which starts 0x143b4aa80 only above 0).
pub const PEOPLE_LIST: u32 = 0x0AAD_3CD0;
pub const BUDGET_AT: usize = 0x80;
/// What the game sets it to at its start (0x1423626c0). Around a step it holds other numbers in passing,
/// so this is what goes back, never one that was read.
pub const PEOPLE_BUDGET: i32 = 4;
/// The stand-ins: the flat far models (`am_veh_batchlod.rpf`) the game draws for a parked vehicle it
/// has not made. A table of [`STAND_IN_STRIDE`] bytes a model, its length, and its lock (the same thread
/// may take it again). A model: what is drawn (+0x00: its batch at +0x38; its instances' real vehicles at
/// +0x10, a pointer each, none 0) and how many instances (+0x0c).
pub const STAND_INS: u32 = 0x08D7_A9F8;
pub const STAND_INS_LEN: u32 = 0x08D7_A9F4;
pub const STAND_INS_LOCK: u32 = 0x07F5_6698;
pub const STAND_IN_STRIDE: usize = 0x40;
/// Hides an instance of a batch for a reason, or no longer: `(batch, reason, instance, hide, 0, 1)`. Nine
/// reasons a bit each, shown only with none set; the game moves them along when its instances move. Its
/// own calls name 0, 1, 2 and 5 to 8.
pub const INSTANCE_HIDE: u32 = 0x001D_DD40;
pub const HIDE_REASONS: usize = 9;
pub const OUR_REASON: u32 = 4;
/// The pool the reasons' bits of a batch come from (a pointer; +0x0c how many, +0x10 how many in use). The
/// game stops dead when it is empty.
pub const HIDE_POOL: u32 = 0x077B_E8C0;
/// The pool of the parked vehicles' records (a pointer). A record's loads (a trailer's container) are
/// instances of batches too, but of those of ordinary objects: a list at [`LOADS`], and a towed
/// vehicle's at [`TOWED_LOADS`] of what [`RECORD_PARTS`] points to. A list: how many (+0x04), and where
/// (+0x08): 16 bytes each, the object's model and the instance (+0x08, -1 for none).
pub const RECORD_POOL: u32 = 0x098D_79A8;
pub const LOADS: usize = 0xD8;
pub const RECORD_PARTS: usize = 0x48;
pub const TOWED_LOADS: usize = 0x118;
/// The lock the game adds and removes them under (the same thread may take it again).
pub const LOADS_LOCK: u32 = 0x0999_E698;
/// What a model has to be drawn in a batch: `(model + 0x10, kind) -> it`, the kind a global. It has the
/// real objects of the instances at +0x18 (a pointer each, none 0) and the batch at +0x40.
pub const MODEL_EXTRA: u32 = 0x04E8_F440;
pub const BATCH_KIND: u32 = 0x0999_E6CC;
/// The pool of the batches (a pointer).
pub const BATCH_POOL: u32 = 0x0A9E_C948;
/// Lists of the game (a pointer each) and where each one's length is: vehicles and people still to be
/// made, the traffic's drivers.
pub const LISTS: [(&str, u32, usize); 3] = [
    ("vehicles waiting", 0x0A92_2F10, 0x1C),
    ("people waiting", 0x0AAD_3CD0, 0x1C),
    ("traffic drivers", 0x0A04_EC10, 0x10),
];

/// The handlers of the script commands the benchmark calls (`command.rs`).
pub mod command {
    pub const DOES_CAM_EXIST: u32 = 0x03CD_0250;
    pub const SET_CAM_COORD: u32 = 0x03CD_6540;
    pub const SET_CAM_ROT: u32 = 0x03CD_67E0;
    pub const SET_CAM_FOV: u32 = 0x03CD_6640;
    pub const SET_CAM_PARAMS: u32 = 0x03CD_6730;
    pub const SET_CAM_ACTIVE: u32 = 0x03CD_64A0;
    pub const SET_CAM_ACTIVE_WITH_INTERP: u32 = 0x03CD_6440;
    pub const IS_CAM_RENDERING: u32 = 0x03CD_3BA0;
    pub const GET_GAMEPLAY_CAM_COORD: u32 = 0x03CD_1E40;
    pub const GET_GAMEPLAY_CAM_ROT: u32 = 0x03CD_1FC0;
    pub const GET_GAMEPLAY_CAM_FOV: u32 = 0x03CD_1EA0;
    pub const GET_FINAL_RENDERED_CAM_COORD: u32 = 0x03CD_2F10;
    pub const GET_FINAL_RENDERED_CAM_ROT: u32 = 0x03CD_3090;
    pub const GET_FINAL_RENDERED_CAM_FOV: u32 = 0x03CD_2FD0;
    pub const START_SHAPE_TEST_LOS_PROBE_SYNC: u32 = 0x0446_2E00;
    pub const GET_SHAPE_TEST_RESULT: u32 = 0x0445_F390;
    pub const SET_CLOCK_DATE: u32 = 0x03CD_68F0;
    pub const GET_CLOCK_DAY_OF_MONTH: u32 = 0x03CD_0D70;
    pub const GET_CLOCK_MONTH: u32 = 0x03CD_0EB0;
    pub const GET_CLOCK_YEAR: u32 = 0x03CD_0F50;
    pub const SET_RANDOM_VEHICLE_DENSITY: u32 = 0x04A8_E170;
    pub const RESET_RANDOM_VEHICLE_DENSITY: u32 = 0x04A7_F920;
    pub const SET_PARKED_VEHICLE_DENSITY: u32 = 0x04A9_0870;
    pub const RESET_PARKED_VEHICLE_DENSITY: u32 = 0x04A7_FB90;
    pub const TASK_STAND_STILL: u32 = 0x044C_84E0;
    pub const CLEAR_PED_TASKS_EX: u32 = 0x044B_D540;
    pub const GET_SCRIPT_TASK_STATUS: u32 = 0x044B_F470;
    pub const GET_INTERIOR_FROM_ENTITY: u32 = 0x03E8_5E00;
    pub const GET_GAME_TIMER: u32 = 0x03E8_5810;
}

/// In an entity (`CEntity`), its archetype and its virtual table.
pub mod entity {
    pub const ARCHETYPE: usize = 0x20;
    pub const RIGHT: usize = 0x40;
    pub const FORWARD: usize = 0x50;
    pub const UP: usize = 0x60;
    /// Three floats, then the x and y cell (i16 each, [`CELL_M`] wide).
    pub const POSITION: usize = 0x70;
    pub const CELL_M: f32 = 32.0;
    pub const ID: usize = 0x9C;
    /// Bits 18-21: the kind of population (1-5 the ambient ones).
    pub const POPULATION: usize = 0xE8;
    pub const MODEL_HASH: usize = 0x60;
    pub const VT_SET_POSITION: usize = 0x178;
    pub const VT_SET_HEADING: usize = 0x180;
}

/// In a pool of entities.
pub mod pool {
    pub const STORAGE: usize = 0x00;
    pub const STRIDE: usize = 0x08;
    pub const CAPACITY: usize = 0x0C;
    pub const FLAGS: usize = 0x28;
    pub const LIVE_MASK: usize = 0x30;
    pub const GENERATION_MASK: u32 = 0x07FE_0000;
}

/// In the player's components.
pub mod ped {
    /// The info component: a pointer to the info, its flags (bit 2: in a vehicle) and vehicle's id.
    pub const INFO: usize = 0x1080;
    pub const INFO_FLAGS: usize = 180;
    pub const INFO_IN_VEHICLE: u8 = 2;
    pub const INFO_VEHICLE_ID: usize = 248;
    /// The vehicle component, set at once by a change of seat.
    pub const VEHICLE_FLAGS: usize = 16;
    pub const VEHICLE_IN: u32 = 0x20;
    pub const VEHICLE: usize = 2200;
    /// The damage component: a pointer to the multipliers, one a kind of damage.
    pub const MULTIPLIERS: usize = 0x110;
    pub const MULTIPLIERS_FIRST: usize = 0xE4;
    pub const MULTIPLIERS_STRIDE: usize = 12;
    pub const DAMAGE_KINDS: usize = 19;
    pub const PROOF_FLAGS: usize = 0x10;
    pub const WANTED_FLAGS: usize = 0x14;
    pub const WANTED_IGNORE_CRIMES: u32 = 0x20;
}

/// In the script cameras' director.
pub mod director {
    pub const RENDER_THREADS: usize = 0x298;
    pub const RENDER_THREADS_COUNT: usize = 0x2A0;
    pub const RENDER_THREADS_CAPACITY: usize = 0x2A2;
    /// 0 blending in, 1 shown, 2 blending out, 3 off.
    pub const RENDER_STATE: usize = 600;
    /// The metadata of the plain scripted camera.
    pub const DEFAULT_SCRIPTED: u32 = 0x0192_86A9;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_build_the_addresses_are_for_is_known() {
        let mut image = vec![0u8; 0x200];
        image[0x3C] = 0x80;
        image[0x80..0x84].copy_from_slice(b"PE\0\0");
        image[0x88..0x8C].copy_from_slice(&TIMESTAMP.to_le_bytes());
        // SAFETY: the buffer holds the headers read.
        assert!(unsafe { known_build(image.as_ptr() as usize) });
        image[0x88] ^= 1;
        // SAFETY: as above.
        assert!(!unsafe { known_build(image.as_ptr() as usize) });
    }
}
