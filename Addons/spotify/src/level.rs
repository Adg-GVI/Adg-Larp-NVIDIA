//! The music's loudness: Soloist's own volume in Windows' mixer follows what the game does with
//! the station (the music slider, talk over the radio, fades, the way out of the car). The user's
//! Spotify volume stays theirs.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use windows::Win32::Media::Audio::{
    IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eMultimedia, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::core::Interface;

use crate::{player, radio};

/// Music the user started on the phone, away from a radio that plays it.
const PHONE: f32 = 0.6;
const STEP: Duration = Duration::from_millis(25);
/// Looks for the sound's place in the mixer again this often: another output device has another.
const LOOK: u32 = 80;

static PROCESS: AtomicU32 = AtomicU32::new(0);
/// The loudness last set (bits of an `f32`), for the counters.
static SET: AtomicU32 = AtomicU32::new(0);

/// Whose volume it is; 0: nobody's.
pub fn set_process(id: u32) {
    PROCESS.store(id, Ordering::Relaxed);
}

pub fn last() -> f32 {
    f32::from_bits(SET.load(Ordering::Relaxed))
}

pub fn start() {
    let _ = std::thread::Builder::new().name("spotify level".into()).spawn(|| {
        // SAFETY: COM on this thread of ours, for its whole life.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let mut volumes: Vec<ISimpleAudioVolume> = Vec::new();
        let (mut now, mut whose, mut since) = (0.0f32, 0, LOOK);
        loop {
            std::thread::sleep(STEP);
            let process = PROCESS.load(Ordering::Relaxed);
            if process == 0 {
                volumes.clear();
                whose = 0;
                continue;
            }
            since += 1;
            let another = process != whose;
            if another || since >= if volumes.is_empty() { LOOK / 8 } else { LOOK } {
                since = 0;
                whose = process;
                volumes = sessions(process).unwrap_or_default();
            }
            let want = if radio::is_heard() {
                radio::level()
            } else if player::now().playing() && !radio::stops() {
                PHONE
            } else {
                0.0
            };
            // A fade of about 100 ms: no clicks, and no lag behind the game's own.
            let next = if (want - now).abs() < 0.004 { want } else { now + (want - now) * 0.35 };
            if next != now || another || since == 0 {
                now = next;
                SET.store(now.to_bits(), Ordering::Relaxed);
                for v in &volumes {
                    // SAFETY: a live session's volume; a session gone returns an error.
                    if unsafe { v.SetMasterVolume(now, std::ptr::null()) }.is_err() {
                        since = LOOK;
                    }
                }
            }
        }
    });
}

/// The volumes of a process's sounds on the default output.
fn sessions(process: u32) -> windows::core::Result<Vec<ISimpleAudioVolume>> {
    // SAFETY: COM calls on interfaces just obtained, on an initialised thread.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let manager: IAudioSessionManager2 = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
        let list = manager.GetSessionEnumerator()?;
        let mut found = Vec::new();
        for i in 0..list.GetCount()? {
            let session = list.GetSession(i)?;
            if session.cast::<IAudioSessionControl2>()?.GetProcessId().ok() == Some(process) {
                found.push(session.cast()?);
            }
        }
        Ok(found)
    }
}
