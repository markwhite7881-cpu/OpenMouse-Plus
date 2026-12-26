//! Windows OS mouse pointer speed (`SPI_GETMOUSESPEED` / `SPI_SETMOUSESPEED`).
//!
//! Windows exposes pointer speed on an integer `1..=20` scale (default `10`,
//! corresponding to 6/11 in the classic Control Panel and 10/20 in Windows
//! Settings). Changes are applied to the live session via `SPIF_SENDCHANGE`
//! without persisting to the registry (`SPIF_UPDATEINIFILE` is intentionally
//! omitted), so an unexpected crash or reboot cannot leave the user stuck at a
//! game profile's pointer speed.

pub const MIN: u8 = 1;
pub const MAX: u8 = 20;
pub const DEFAULT: u8 = 10;
pub const SUPPORTED: bool = cfg!(windows);

/// Clamps a raw pointer speed into Windows' valid `1..=20` range.
pub fn clamp(speed: u8) -> u8 {
    speed.clamp(MIN, MAX)
}

/// Reads the current Windows pointer speed (`1..=20`), or `None` on
/// unsupported platforms or if the OS query fails.
#[cfg(windows)]
pub fn get() -> Option<u8> {
    use std::ffi::c_void;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETMOUSESPEED};

    let mut speed: u32 = 0;
    // SAFETY: `SPI_GETMOUSESPEED` writes a `u32` into `pvParam`.
    let ok = unsafe { SystemParametersInfoW(SPI_GETMOUSESPEED, 0, (&mut speed as *mut u32).cast::<c_void>(), 0) };
    if ok != 0 && (u32::from(MIN)..=u32::from(MAX)).contains(&speed) {
        Some(speed as u8)
    } else {
        None
    }
}

#[cfg(not(windows))]
pub fn get() -> Option<u8> {
    None
}

/// Applies a Windows pointer speed (`1..=20`) to the active session.
/// Returns the clamped value that was applied.
#[cfg(windows)]
pub fn set(speed: u8) -> Result<u8, String> {
    use std::ffi::c_void;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPIF_SENDCHANGE, SPI_SETMOUSESPEED,
    };

    let clamped = clamp(speed);
    // Avoid broadcasting WM_SETTINGCHANGE when a sibling profile already
    // selected the requested value.
    if get() == Some(clamped) {
        return Ok(clamped);
    }
    // SAFETY: Per Microsoft docs, `SPI_SETMOUSESPEED` takes the integer speed
    // value itself cast directly to `PVOID` (not a pointer to an integer).
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_SETMOUSESPEED,
            0,
            usize::from(clamped) as *mut c_void,
            SPIF_SENDCHANGE,
        )
    };
    if ok != 0 {
        Ok(clamped)
    } else {
        Err(format!(
            "SystemParametersInfoW(SPI_SETMOUSESPEED, {clamped}) failed: {}",
            std::io::Error::last_os_error()
        ))
    }
}

#[cfg(not(windows))]
pub fn set(_speed: u8) -> Result<u8, String> {
    Err("Windows pointer speed is only supported on Windows.".to_string())
}

/// Restore the single OS-wide value once on normal exit. Keep any device
/// settings in the journal for the next connection. An interrupted session
/// will be reconciled by the profile watcher on startup.
pub fn restore_desktop() {
    if !SUPPORTED {
        return;
    }
    let saved = crate::profiles::restores();
    let Some(value) = saved.values().find_map(|profile| profile.pointer_speed) else {
        return;
    };
    if let Err(error) = set(value) {
        crate::logging::log(&format!("[profiles] Could not restore Windows pointer speed: {error}"));
        return;
    }
    for (device, mut profile) in saved {
        if profile.pointer_speed.take().is_some() {
            crate::profiles::set_restore(&device, profile.is_meaningful().then_some(profile));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_to_windows_valid_range() {
        assert_eq!(clamp(0), MIN);
        assert_eq!(clamp(1), 1);
        assert_eq!(clamp(10), DEFAULT);
        assert_eq!(clamp(20), MAX);
        assert_eq!(clamp(255), MAX);
    }

    #[cfg(windows)]
    #[test]
    fn reads_current_windows_pointer_speed_in_range() {
        let speed = get().expect("SPI_GETMOUSESPEED should succeed on Windows");
        assert!((MIN..=MAX).contains(&speed), "speed out of range: {speed}");
    }
}
