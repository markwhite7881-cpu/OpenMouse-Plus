pub mod colors;
pub mod devices;
pub mod language;
pub mod paths;
pub mod payload;
pub mod registry;
pub mod shortcuts;
use language::text;

/// Passed to the copy of this binary left in the install directory, so the
/// Add/Remove Programs `UninstallString` can run the exact same .exe in its
/// other mode instead of needing a second embedded binary.
pub const UNINSTALL_ARG: &str = "--uninstall";

/// Passed by the running app's in-app updater: installs silently over the
/// existing copy (waiting for / closing the running app if needed) and
/// relaunches OpenMouse Studio.
pub const UPDATE_ARG: &str = "--update";

/// One step of the install, reported back to the UI as it runs.
#[derive(Debug, Clone)]
pub struct StepUpdate {
    pub label: &'static str,
    pub done: usize,
    pub total: usize,
}

/// Copies the embedded app payload and this running .exe (as the
/// uninstaller) into the install directory, then writes the Start Menu
/// shortcut, the optional Desktop shortcut, and the Add/Remove Programs
/// registry entry. `report` is called after each step for progress UI.
pub fn install(desktop_shortcut: bool, mut report: impl FnMut(StepUpdate)) -> Result<(), String> {
    let total = if desktop_shortcut { 5 } else { 4 };
    let mut done = 0;
    let mut step = |label: &'static str, result: Result<(), String>, report: &mut dyn FnMut(StepUpdate)| {
        done += 1;
        report(StepUpdate { label, done, total });
        result
    };

    let dir = paths::install_dir();
    step(
        text("Creating install folder", "Создаём папку программы"),
        std::fs::create_dir_all(&dir).map_err(|e| format!("{} {}: {e}", text("Could not create folder", "Не удалось создать папку"), dir.display())),
        &mut report,
    )?;

    step(
        text("Installing OpenMouse Studio", "Устанавливаем OpenMouse Studio"),
        payload::app_exe()
            .and_then(|bytes| write_with_retry(&paths::app_exe_path(), &bytes))
            .and_then(|()| payload::app_pdb())
            .and_then(|bytes| write_with_retry(&paths::app_pdb_path(), &bytes)),
        &mut report,
    )?;

    step(
        text("Installing the uninstaller", "Добавляем программу удаления"),
        std::env::current_exe()
            .map_err(|e| e.to_string())
            .and_then(|self_exe| std::fs::copy(self_exe, paths::uninstaller_exe_path()).map_err(|e| e.to_string()).map(|_| ())),
        &mut report,
    )?;

    step(text("Adding Start Menu shortcut", "Добавляем ярлык в меню «Пуск»"), shortcuts::create_start_menu(), &mut report)?;

    if desktop_shortcut {
        step(text("Adding Desktop shortcut", "Добавляем ярлык на рабочий стол"), shortcuts::create_desktop(), &mut report)?;
    }

    // Registry last: if anything above failed, Add/Remove Programs never
    // learns about a half-written install.
    registry::write()
}

/// Removes everything `install` created except the running uninstaller binary
/// and its containing directory, which the caller must remove via
/// [`spawn_self_delete`] right as this process exits.
pub fn uninstall() -> Result<(), String> {
    // Release any working-directory handle on the install folder so the
    // self-delete helper can remove it cleanly once we exit.
    let _ = std::env::set_current_dir(std::env::temp_dir());

    stop_running_app();
    remove_file_with_retry(&paths::app_exe_path())?;
    let _ = remove_file_with_retry(&paths::app_pdb_path());

    shortcuts::remove_start_menu();
    shortcuts::remove_desktop();
    registry::remove()
}

/// Remove downloaded Studio updates when explicitly requested on uninstall.
pub fn delete_data() -> Result<(), String> {
    let failed: Vec<String> = paths::data_dirs()
        .into_iter()
        .filter_map(|dir| match std::fs::remove_dir_all(&dir) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Some(format!("{}: {e}", dir.display())),
            _ => None,
        })
        .collect();
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!("{} {}", text("Studio was removed, but some downloads could not be removed.", "Studio удалена. Не удалось очистить некоторые загрузки."), failed.join(", ")))
    }
}

/// Windows won't let a running .exe delete its own containing directory.
/// Spawns a detached helper from `%TEMP%` that retries removing the install
/// directory until this process has exited and released its file lock.
#[cfg(windows)]
pub fn spawn_self_delete(install_dir: &std::path::Path) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    if !install_dir.is_absolute() || !install_dir.file_name().is_some_and(|name| name.eq_ignore_ascii_case(paths::APP_DISPLAY_NAME)) {
        return;
    }
    // Delete the uninstaller once Windows releases the executable. A
    // non-recursive directory removal preserves files added by the user.
    let _ = std::process::Command::new("powershell.exe")
        .current_dir(std::env::temp_dir())
        .env("OPENMOUSE_STUDIO_UNINSTALLER", install_dir.join(paths::UNINSTALL_EXE_NAME))
        .env("OPENMOUSE_STUDIO_DIRECTORY", install_dir)
        .args(["-NoProfile", "-NonInteractive", "-Command",
            r#"for ($attempt=0; $attempt -lt 30; $attempt++) { try { [IO.File]::Delete($env:OPENMOUSE_STUDIO_UNINSTALLER); break } catch { Start-Sleep -Seconds 1 } }; try { [IO.Directory]::Delete($env:OPENMOUSE_STUDIO_DIRECTORY, $false) } catch {}"#])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

#[cfg(not(windows))]
pub fn spawn_self_delete(_install_dir: &std::path::Path) {}

fn remove_file_with_retry(path: &std::path::Path) -> Result<(), String> {
    let mut last_err = String::new();
    for attempt in 0..12 {
        match std::fs::remove_file(path) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => {
                last_err = e.to_string();
                if attempt == 2 {
                    stop_running_app();
                }
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        }
    }
    Err(format!("{} {}: {last_err}", text("Could not remove", "Не удалось удалить"), path.display()))
}

/// Stage each file beside the destination. A full disk or failed transfer
/// leaves the previous executable available for the next launch.
fn write_with_retry(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let temporary = path.with_extension(format!("{}.installing", std::process::id()));
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true)
        .open(&temporary).map_err(|e| format!("{} {}: {e}", text("Could not create", "Не удалось создать"), temporary.display()))?;
    let ready = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if let Err(e) = ready {
        let _ = std::fs::remove_file(&temporary);
        return Err(format!("{} {}: {e}", text("Could not prepare", "Не удалось подготовить"), path.display()));
    }
    let mut killed = false;
    let mut last_err = String::new();
    for attempt in 0..12 {
        match std::fs::rename(&temporary, path) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = e.to_string();
                if attempt >= 2 && !killed {
                    stop_running_app();
                    killed = true;
                }
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        }
    }
    let _ = std::fs::remove_file(temporary);
    Err(format!("{} {}: {last_err}", text("Could not write", "Не удалось записать"), path.display()))
}

#[cfg(windows)]
fn stop_running_app() {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let _ = std::process::Command::new("powershell.exe")
        .env("OPENMOUSE_STUDIO_EXECUTABLE", paths::app_exe_path())
        .args(["-NoProfile", "-NonInteractive", "-Command",
            r#"Get-Process -Name 'OpenMouse Studio' -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $env:OPENMOUSE_STUDIO_EXECUTABLE } | Stop-Process -Force"#])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
}

#[cfg(not(windows))]
fn stop_running_app() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updates_replace_the_installed_file_only_after_staging_succeeds() {
        let root = std::env::temp_dir().join(format!("openmouse-studio-upgrade-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join(payload::APP_EXE_NAME);
        write_with_retry(&file, b"first release").unwrap();
        let stage = file.with_extension(format!("{}.installing", std::process::id()));
        std::fs::write(&stage, b"occupied").unwrap();
        assert!(write_with_retry(&file, b"invalid").is_err());
        assert_eq!(std::fs::read(&file).unwrap(), b"first release");
        std::fs::remove_file(stage).unwrap();
        write_with_retry(&file, b"next release").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"next release");
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
}
