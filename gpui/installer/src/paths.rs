//! Per-user install location and shortcut paths - no admin rights needed
//! anywhere in this crate.

use crate::language::text;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const APP_DISPLAY_NAME: &str = "OpenMouse+";
pub const PREVIOUS_DISPLAY_NAME: &str = "OpenMouse Studio";
const PREVIOUS_EXE_NAME: &str = "OpenMouse Studio.exe";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const UNINSTALL_EXE_NAME: &str = "openmouse-studio-uninstaller.exe";

/// `%LOCALAPPDATA%\Programs\OpenMouse+` on Windows.
pub fn default_install_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("Programs")
        .join(APP_DISPLAY_NAME)
}

/// Settled on first use and kept for the whole run: uninstalling removes the
/// registry entry it is read from, and the self-delete afterwards still has
/// to find the same folder.
static INSTALL_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Where the app goes: the folder picked on the welcome screen, else where an
/// earlier install went (so updates and the uninstaller follow it), else the
/// default.
pub fn install_dir() -> PathBuf {
    let mut dir = INSTALL_DIR.lock().unwrap_or_else(|e| e.into_inner());
    dir.get_or_insert_with(|| crate::registry::installed_location().unwrap_or_else(default_install_dir)).clone()
}

/// Installs into a dedicated child of the selected folder.
pub fn choose_install_dir(parent: &Path) -> Result<PathBuf, String> {
    let dir = own_folder(parent);
    holds_only_our_files(&dir).map_err(|why| format!("{why} {}", text("Pick another folder.", "Выбери другую папку.")))?;
    *INSTALL_DIR.lock().unwrap_or_else(|e| e.into_inner()) = Some(dir.clone());
    Ok(dir)
}

/// Accept a new or empty folder, or a previous installation of Studio.
fn holds_only_our_files(dir: &Path) -> Result<(), String> {
    let ours = [PREVIOUS_EXE_NAME, crate::payload::APP_EXE_NAME, crate::payload::APP_PDB_NAME, UNINSTALL_EXE_NAME];
    let unreadable = |e: std::io::Error| format!("{} {}: {e}", text("Could not read folder", "Не удалось прочитать папку"), dir.display());
    let entries = match std::fs::read_dir(dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        other => other.map_err(unreadable)?,
    };
    for entry in entries {
        let entry = entry.map_err(unreadable)?;
        let is_file = entry.file_type().map_err(unreadable)?.is_file();
        let name = entry.file_name();
        if !is_file || !ours.iter().any(|ours| name.to_string_lossy().eq_ignore_ascii_case(ours)) {
            return Err(format!("{} {}", text("This folder already contains other files:", "В этой папке уже есть другие файлы:"), dir.display()));
        }
    }
    Ok(())
}

pub fn is_install_folder(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name.eq_ignore_ascii_case(APP_DISPLAY_NAME) || name.eq_ignore_ascii_case(PREVIOUS_DISPLAY_NAME))
}

fn own_folder(parent: &Path) -> PathBuf {
    if is_install_folder(parent) {
        parent.to_path_buf()
    } else {
        parent.join(APP_DISPLAY_NAME)
    }
}

pub fn app_exe_path() -> PathBuf {
    app_path_in(&install_dir())
}

// Windows pins and existing shortcuts on a previous installation still refer to this filename.
fn app_path_in(dir: &Path) -> PathBuf {
    let current = dir.join(crate::payload::APP_EXE_NAME);
    let previous = dir.join(PREVIOUS_EXE_NAME);
    if !current.exists() && previous.is_file() { previous } else { current }
}

pub fn app_pdb_path() -> PathBuf {
    install_dir().join(crate::payload::APP_PDB_NAME)
}

pub fn uninstaller_exe_path() -> PathBuf {
    install_dir().join(UNINSTALL_EXE_NAME)
}

/// Only downloaded OpenMouse+ updates are disposable. Both editions use the
/// same profile and device settings directories.
pub fn data_dirs() -> Vec<PathBuf> {
    dirs::data_local_dir().into_iter().map(|dir| dir.join("openmouse-studio/updates")).collect()
}

/// The per-user Start Menu shortcut.
pub fn start_menu_shortcut_path() -> Option<PathBuf> {
    dirs::data_dir().map(|appdata| {
        appdata
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join(format!("{APP_DISPLAY_NAME}.lnk"))
    })
}

pub fn desktop_shortcut_path() -> Option<PathBuf> {
    dirs::desktop_dir().map(|dir| dir.join(format!("{APP_DISPLAY_NAME}.lnk")))
}

pub fn has_desktop_shortcut() -> bool {
    desktop_shortcut_path().is_some_and(|path| {
        path.is_file() || path.with_file_name(format!("{PREVIOUS_DISPLAY_NAME}.lnk")).is_file()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picked_folder_gets_its_own_subfolder() {
        assert_eq!(own_folder(Path::new("D:/Apps")), Path::new("D:/Apps").join(APP_DISPLAY_NAME));
        assert_eq!(own_folder(Path::new("D:/Apps/openmouse studio")), Path::new("D:/Apps/openmouse studio"));
        // A drive root too: never the root itself.
        assert_eq!(own_folder(Path::new("D:/")), Path::new("D:/").join(APP_DISPLAY_NAME));
    }

    #[test]
    fn setup_and_uninstall_keep_studio_separate_from_upstream() {
        assert_eq!(crate::payload::APP_EXE_NAME, "OpenMouse+.exe");
        assert_eq!(own_folder(Path::new("D:/Apps/OpenMouse Desktop")),
                   Path::new("D:/Apps/OpenMouse Desktop/OpenMouse+"));
        for dir in data_dirs() {
            assert!(dir.ends_with("openmouse-studio/updates"));
        }
    }

    #[test]
    fn upgrade_preserves_the_executable_referenced_by_existing_pins() {
        let dir = std::env::temp_dir().join(format!("openmouse-upgrade-path-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(app_path_in(&dir), dir.join("OpenMouse+.exe"));
        let legacy = dir.join(PREVIOUS_EXE_NAME);
        std::fs::write(&legacy, []).unwrap();
        assert_eq!(app_path_in(&dir), legacy);
        assert!(holds_only_our_files(&dir).is_ok());
        std::fs::remove_file(legacy).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn only_new_empty_or_earlier_install_folders_are_taken() {
        let root = std::env::temp_dir().join(format!("openmouse-installer-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        assert!(holds_only_our_files(&root.join("missing")).is_ok());
        std::fs::create_dir_all(&root).unwrap();
        assert!(holds_only_our_files(&root).is_ok());
        std::fs::write(root.join(crate::payload::APP_EXE_NAME), b"").unwrap();
        std::fs::write(root.join(UNINSTALL_EXE_NAME), b"").unwrap();
        assert!(holds_only_our_files(&root).is_ok());
        std::fs::write(root.join("backup.zip"), b"").unwrap();
        assert!(holds_only_our_files(&root).is_err());
        std::fs::remove_file(root.join("backup.zip")).unwrap();
        std::fs::create_dir(root.join("sub")).unwrap();
        assert!(holds_only_our_files(&root).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
