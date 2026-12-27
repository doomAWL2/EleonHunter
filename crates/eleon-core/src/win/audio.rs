//! In-memory sound playback with the Windows PlaySound API.

use windows::core::PCWSTR;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT, SND_SYNC};

/// Play a WAV file asynchronously. The buffer is kept alive for the system.
pub fn play_async(wav: Vec<u8>) {
    // The sound device reads this memory while it plays, so it must not be
    // freed early. It is a few hundred kilobytes and only happens when a
    // target is found, so it is kept for the lifetime of the process.
    let leaked: &'static [u8] = Box::leak(wav.into_boxed_slice());
    unsafe {
        let _ = PlaySoundW(
            PCWSTR(leaked.as_ptr() as *const u16),
            None,
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        );
    }
}

/// Play a WAV file and wait until it is finished.
pub fn play_sync(wav: &[u8]) {
    unsafe {
        let _ = PlaySoundW(
            PCWSTR(wav.as_ptr() as *const u16),
            None,
            SND_MEMORY | SND_SYNC | SND_NODEFAULT,
        );
    }
}
