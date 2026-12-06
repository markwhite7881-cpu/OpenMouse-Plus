//! Start Menu + optional Desktop `.lnk` creation via `mslnk` - a pure-Rust
//! `.lnk` writer, deliberately chosen over `windows-rs`'s `IShellLink` COM
//! API to match the repo's existing "no windows crate" stance (see
//! `gpui/src/native_window/win.rs`).

#[cfg(windows)]
mod imp {
    use crate::{language::text, paths};
    use std::path::Path;

    fn write_lnk(target: &Path, link: &Path) -> Result<(), String> {
        if let Some(dir) = link.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let shell_link = mslnk::ShellLink::new(target).map_err(|e| e.to_string())?;
        shell_link.create_lnk(link).map_err(|e| e.to_string())
    }

    // Only remove a shortcut from a preceding install if it still points at our executable.
    fn remove_previous_link(link: &Path) {
        use std::os::windows::process::CommandExt;
        if crate::registry::installed_location().as_deref() != Some(paths::install_dir().as_path()) {
            return;
        }
        let old = link.with_file_name(format!("{}.lnk", paths::PREVIOUS_DISPLAY_NAME));
        if !old.is_file() { return; }
        let _ = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command",
                r#"$link=(New-Object -ComObject WScript.Shell).CreateShortcut($env:OPENMOUSE_OLD_LINK); if ($link.TargetPath -eq $env:OPENMOUSE_OWN_EXE) { Remove-Item -LiteralPath $env:OPENMOUSE_OLD_LINK }"#])
            .env("OPENMOUSE_OLD_LINK", old)
            .env("OPENMOUSE_OWN_EXE", paths::app_exe_path())
            .creation_flags(0x0800_0000)
            .status();
    }

    pub fn create_start_menu() -> Result<(), String> {
        let link = paths::start_menu_shortcut_path().ok_or(text("Start menu folder not found.", "Папка меню «Пуск» не найдена."))?;
        write_lnk(&paths::app_exe_path(), &link)?;
        remove_previous_link(&link);
        Ok(())
    }

    pub fn create_desktop() -> Result<(), String> {
        let link = paths::desktop_shortcut_path().ok_or(text("Desktop folder not found.", "Папка рабочего стола не найдена."))?;
        write_lnk(&paths::app_exe_path(), &link)?;
        remove_previous_link(&link);
        Ok(())
    }

    pub fn remove_start_menu() {
        if let Some(link) = paths::start_menu_shortcut_path() {
            let _ = std::fs::remove_file(link);
        }
    }

    pub fn remove_desktop() {
        if let Some(link) = paths::desktop_shortcut_path() {
            let _ = std::fs::remove_file(link);
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn create_start_menu() -> Result<(), String> {
        Ok(())
    }
    pub fn create_desktop() -> Result<(), String> {
        Ok(())
    }
    pub fn remove_start_menu() {}
    pub fn remove_desktop() {}
}

pub use imp::{create_desktop, create_start_menu, remove_desktop, remove_start_menu};
