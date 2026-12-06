//! Identify the focused game's executable without reading screen contents.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Candidate {
    pub path: PathBuf,
    pub pid: u32,
    /// Positive evidence for an executable that has no known game profile.
    pub game_evidence: bool,
}

#[cfg(windows)]
pub use platform::{candidate, still_foreground};

#[cfg(not(windows))]
pub fn candidate() -> Option<Candidate> {
    None
}

#[cfg(not(windows))]
pub fn still_foreground(_pid: u32, _path: &Path) -> bool {
    false
}

#[cfg(any(windows, test))]
fn excluded(path: &Path) -> bool {
    let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
        return true;
    };
    let name = stem.to_ascii_lowercase();
    matches!(
        name.as_str(),
        "explorer"
            | "applicationframehost"
            | "systemsettings"
            | "textinputhost"
            | "shellexperiencehost"
            | "searchhost"
            | "startmenuexperiencehost"
            | "taskmgr"
            | "dwm"
            | "lockapp"
            | "gamebar"
            | "gamebarftserver"
            | "chrome"
            | "msedge"
            | "msedgewebview2"
            | "firefox"
            | "brave"
            | "opera"
            | "vivaldi"
            | "browser"
            | "waterfox"
            | "librewolf"
            | "zen"
            | "steam"
            | "steamwebhelper"
            | "goggalaxy"
            | "galaxyclient"
            | "battle.net"
            | "riotclientservices"
            | "riotclientux"
            | "eadesktop"
            | "origin"
            | "upc"
            | "ubisoftconnect"
            | "gamingservicesui"
            | "xboxpcapp"
            | "playnite.desktopapp"
            | "playnite.fullscreenapp"
            | "heroic"
            | "unity"
            | "unity hub"
            | "unrealeditor"
            | "ue4editor"
            | "crashreportclient"
            | "unitycrashhandler64"
            | "cefsharp.browsersubprocess"
    ) || name.ends_with("launcher")
        || name.starts_with("unins")
}

#[cfg(any(windows, test))]
fn file_starts_with(path: &Path, magic: &[u8; 4]) -> bool {
    use std::io::Read;
    let mut bytes = [0; 4];
    std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut bytes))
        .is_ok()
        && &bytes == magic
}

#[cfg(any(windows, test))]
fn godot_pack(exe: &Path) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    if file_starts_with(&exe.with_extension("pck"), b"GDPC") {
        return true;
    }
    // Embedded Godot packs normally end with their length and the same magic.
    let mut tail = [0; 4];
    std::fs::File::open(exe)
        .and_then(|mut f| {
            f.seek(SeekFrom::End(-4))?;
            f.read_exact(&mut tail)
        })
        .is_ok()
        && &tail == b"GDPC"
}

#[cfg(any(windows, test))]
fn read_manifest(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut contents = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(65537)
        .read_to_string(&mut contents)
        .ok()?;
    (contents.len() <= 65536).then_some(contents)
}

#[cfg(any(windows, test))]
fn declared_exe_matches(relative_exe: &Path, declared: &str) -> bool {
    let path = PathBuf::from(declared.replace('\\', "/"));
    path.components()
        .map(|p| p.as_os_str().to_ascii_lowercase())
        .eq(relative_exe
            .components()
            .map(|p| p.as_os_str().to_ascii_lowercase()))
}

#[cfg(any(windows, test))]
fn xbox_executable(root: &Path, relative_exe: &Path) -> bool {
    let Some(xml) = read_manifest(&root.join("MicrosoftGame.config")) else {
        return false;
    };
    let Ok(doc) = roxmltree::Document::parse(&xml) else {
        return false;
    };
    doc.root_element().has_tag_name("Game")
        && doc
            .descendants()
            .filter(|n| n.has_tag_name("Executable"))
            .filter_map(|n| n.attribute("Name"))
            .any(|p| declared_exe_matches(relative_exe, p))
}

#[cfg(windows)]
fn gog_executable(manifest: &Path, relative_exe: &Path) -> bool {
    let Some(json) = read_manifest(manifest) else {
        return false;
    };
    let Ok(doc) = serde_json::from_str::<serde_json::Value>(json.trim_start_matches('\u{feff}'))
    else {
        return false;
    };
    let Some(tasks) = doc["playTasks"].as_array() else {
        return false;
    };
    // GOG File Tasks resolve every path from the install root. workingDir only
    // changes the launched process's current directory (docs.gog.com/bc-file-tasks/).
    tasks.iter().take(128).any(|task| {
        task["isPrimary"].as_bool() == Some(true)
            && task["type"].as_str() == Some("FileTask")
            && (task.get("category").is_none() || task["category"].as_str() == Some("game"))
            && task["path"]
                .as_str()
                .is_some_and(|p| declared_exe_matches(relative_exe, p))
    })
}

#[cfg(any(windows, test))]
fn evidence(path: &Path, class: &str) -> bool {
    let Some(dir) = path.parent() else {
        return false;
    };
    let Some(stem) = path.file_stem() else {
        return false;
    };
    let engine_game = match class {
        "UnityWndClass" => {
            let mut data = stem.to_owned();
            data.push("_Data");
            dir.join(data).join("globalgamemanagers").is_file()
        }
        "UnrealWindow" => {
            // Packaged UE4 and UE5 titles use <Project>/Binaries/Win64.
            dir.parent().is_some_and(|p| {
                p.file_name()
                    .is_some_and(|n| n.eq_ignore_ascii_case("Binaries"))
                    && p.parent()
                        .is_some_and(|project| project.join("Content/Paks").is_dir())
            })
        }
        "Engine" | "Godot" => godot_pack(path),
        "YYGameMakerYY" => file_starts_with(&dir.join("data.win"), b"FORM"),
        _ => false,
    };
    engine_game
        || dir
            .ancestors()
            .take(4)
            .filter(|p| p.parent().is_some())
            .any(|root| {
                let Ok(relative_exe) = path.strip_prefix(root) else {
                    return false;
                };
                #[cfg(windows)]
                if platform::gog_manifest_matches(root, relative_exe) {
                    return true;
                }
                xbox_executable(root, relative_exe)
            })
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::cell::RefCell;
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HWND, INVALID_HANDLE_VALUE},
        Storage::FileSystem::{
            FindClose, FindFirstFileW, FindNextFileW, FILE_ATTRIBUTE_DIRECTORY,
            FILE_ATTRIBUTE_REPARSE_POINT, WIN32_FIND_DATAW,
        },
        System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
        },
        UI::WindowsAndMessaging::{
            GetClassNameW, GetForegroundWindow, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
        },
    };

    pub(super) fn gog_manifest_matches(root: &Path, relative_exe: &Path) -> bool {
        let pattern: Vec<u16> = root
            .join("goggame-*.info")
            .as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect();
        let mut data = WIN32_FIND_DATAW::default();
        // The OS filters names. Only inspect up to eight matches and skip links.
        // SAFETY: pattern is NUL-terminated, data lives throughout enumeration,
        // and FindClose is called for every valid search handle.
        unsafe {
            let search = FindFirstFileW(pattern.as_ptr(), &mut data);
            if search == INVALID_HANDLE_VALUE {
                return false;
            }
            let mut found = false;
            for _ in 0..8 {
                if data.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)
                    == 0
                {
                    let len = data
                        .cFileName
                        .iter()
                        .position(|c| *c == 0)
                        .unwrap_or(data.cFileName.len());
                    let name =
                        String::from_utf16_lossy(&data.cFileName[..len]).to_ascii_lowercase();
                    let id = name
                        .strip_prefix("goggame-")
                        .and_then(|n| n.strip_suffix(".info"));
                    if id.is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
                        && gog_executable(
                            &root.join(OsString::from_wide(&data.cFileName[..len])),
                            relative_exe,
                        )
                    {
                        found = true;
                        break;
                    }
                }
                if FindNextFileW(search, &mut data) == 0 {
                    break;
                }
            }
            FindClose(search);
            found
        }
    }

    fn focused() -> Option<(HWND, u32)> {
        unsafe {
            let window = GetForegroundWindow();
            if window.is_null() || IsWindowVisible(window) == 0 || IsIconic(window) != 0 {
                return None;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(window, &mut pid);
            (pid != 0 && pid != std::process::id()).then_some((window, pid))
        }
    }

    fn process_path(pid: u32) -> Option<PathBuf> {
        let mut path = vec![0u16; 32768];
        let mut len = path.len() as u32;
        // SAFETY: read-only process query, sized buffer, handle closed once.
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return None;
            }
            let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len);
            CloseHandle(process);
            (ok != 0).then(|| OsString::from_wide(&path[..len as usize]).into())
        }
    }

    pub fn still_foreground(pid: u32, path: &Path) -> bool {
        let Some((window, current)) = focused() else {
            return false;
        };
        current == pid
            && process_path(pid).as_deref() == Some(path)
            && focused() == Some((window, pid))
    }

    pub fn candidate() -> Option<Candidate> {
        let (window, pid) = focused()?;
        let path = process_path(pid)?;
        if excluded(&path) {
            return None;
        }
        let mut buf = [0u16; 256];
        let len = unsafe { GetClassNameW(window, buf.as_mut_ptr(), buf.len() as i32) };
        let class = String::from_utf16_lossy(&buf[..len as usize]);
        // Install metadata is stable throughout a running game. Retain only
        // the most recent identity so polling has bounded memory and disk I/O.
        thread_local! {
            static LAST: RefCell<Option<(u32, PathBuf, String, bool)>> = const { RefCell::new(None) };
        }
        let game_evidence = LAST.with_borrow_mut(|last| {
            if let Some((last_pid, last_path, last_class, value)) = last {
                if *last_pid == pid && *last_path == path && *last_class == class {
                    return *value;
                }
            }
            let value = evidence(&path, &class);
            *last = Some((pid, path.clone(), class, value));
            value
        });
        (focused() == Some((window, pid))).then_some(Candidate {
            path,
            pid,
            game_evidence,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct Install(PathBuf);

    impl Install {
        fn new() -> Self {
            use std::sync::atomic::{AtomicUsize, Ordering};
            static SERIAL: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "openmouse-game-evidence-{}-{}",
                std::process::id(),
                SERIAL.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Install {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn game_installation_does_not_identify_every_sibling_tool() {
        let install = Install::new();
        let dir = &install.0;
        let exe = dir.join("Winter.exe");
        assert!(!evidence(&exe, "UnityWndClass"));
        fs::create_dir(dir.join("Winter_Data")).unwrap();
        fs::write(dir.join("Winter_Data/globalgamemanagers"), []).unwrap();
        assert!(evidence(&exe, "UnityWndClass"));
        assert!(!evidence(&exe, "Chrome_WidgetWin_1"));
        assert!(!evidence(&dir.join("Helper.exe"), "UnityWndClass"));
    }

    #[test]
    fn godot_and_gamemaker_require_packaged_data() {
        let install = Install::new();
        let dir = &install.0;
        let exe = dir.join("Meadow.exe");
        fs::write(&exe, b"an ordinary executable").unwrap();
        fs::write(exe.with_extension("pck"), b"INVALID").unwrap();
        assert!(!evidence(&exe, "Engine"));
        fs::write(exe.with_extension("pck"), b"GDPC...").unwrap();
        assert!(evidence(&exe, "Engine"));
        fs::remove_file(exe.with_extension("pck")).unwrap();
        fs::write(&exe, b"an embedded pack...GDPC").unwrap();
        assert!(evidence(&exe, "Engine"));
        fs::write(dir.join("data.win"), b"FORM...").unwrap();
        assert!(evidence(&exe, "YYGameMakerYY"));
    }

    #[test]
    fn unreal_requires_a_packaged_project() {
        let install = Install::new();
        let exe = install.0.join("Binaries/Win64/Snow-Win64-Shipping.exe");
        assert!(!evidence(&exe, "UnrealWindow"));
        fs::create_dir_all(install.0.join("Content/Paks")).unwrap();
        assert!(evidence(&exe, "UnrealWindow"));
        assert!(!evidence(&install.0.join("Tools/Snow.exe"), "UnrealWindow"));
    }

    #[test]
    fn xbox_config_identifies_its_declared_launch_target() {
        let install = Install::new();
        let dir = &install.0;
        fs::create_dir(dir.join("bin")).unwrap();
        fs::write(
            dir.join("MicrosoftGame.config"),
            r#"<Game><ExecutableList><Executable Name="bin\game.exe"/></ExecutableList></Game>"#,
        )
        .unwrap();
        assert!(evidence(&dir.join("bin").join("Game.exe"), "GameWindow"));
        assert!(!evidence(&dir.join("bin/Support.exe"), "GameWindow"));
        fs::write(dir.join("MicrosoftGame.config"), vec![b' '; 65537]).unwrap();
        assert!(!evidence(&dir.join("bin/Game.exe"), "GameWindow"));
    }

    #[cfg(windows)]
    #[test]
    fn gog_matches_the_primary_game_relative_to_its_install_root() {
        let install = Install::new();
        let bin = install.0.join("Bin");
        fs::create_dir(&bin).unwrap();
        let manifest = install.0.join("goggame-12345.info");
        fs::write(&manifest, concat!("\u{feff}", r#"{"playTasks":[
            {"type":"FileTask","category":"game","isPrimary":true,"path":"bin\\Winter.exe","workingDir":"bin"},
            {"type":"FileTask","category":"tool","path":"Bin\\Config.exe"},
            {"type":"FileTask","category":"game","path":"Bin\\Alternate.exe"}
        ]}"#)).unwrap();
        assert!(evidence(&bin.join("WINTER.exe"), "GameWindow"));
        assert!(!evidence(&bin.join("Config.exe"), "GameWindow"));
        assert!(!evidence(&bin.join("Alternate.exe"), "GameWindow"));
        assert!(!evidence(&install.0.join("Winter.exe"), "GameWindow"));
        fs::write(
            manifest,
            r#"{"playTasks":[{"type":"FileTask","isPrimary":true,"path":"old.exe"}]}"#,
        )
        .unwrap();
        assert!(evidence(&install.0.join("old.exe"), "GameWindow"));
    }

    #[cfg(windows)]
    #[test]
    fn gog_ignores_launchers_tools_urls_unrelated_and_oversize_manifests() {
        let install = Install::new();
        let manifest = install.0.join("goggame-12345.info");
        let exe = install.0.join("front.exe");
        fs::write(
            &manifest,
            r#"{"playTasks":[
            {"type":"FileTask","category":"launcher","isPrimary":true,"path":"front.exe"},
            {"type":"URLTask","isPrimary":true,"path":"front.exe"},
            {"type":"FileTask","category":"tool","isPrimary":true,"path":"front.exe"}
        ]}"#,
        )
        .unwrap();
        assert!(!evidence(&exe, "GameWindow"));
        let direct = r#"{"playTasks":[{"type":"FileTask","isPrimary":true,"path":"front.exe"}]}"#;
        fs::write(&manifest, format!("{direct}{}", " ".repeat(65536))).unwrap();
        fs::write(install.0.join("goggame-not-a-game-id.info"), direct).unwrap();
        fs::write(install.0.join("12345.info"), direct).unwrap();
        assert!(!evidence(&exe, "GameWindow"));
    }

    #[test]
    fn browser_shell_and_launcher_processes_are_ineligible() {
        for exe in [
            "CHROME.EXE",
            "explorer.exe",
            "EpicGamesLauncher.exe",
            "GalaxyClient.exe",
            "UnrealEditor.exe",
        ] {
            assert!(excluded(Path::new(exe)));
        }
        assert!(!excluded(Path::new("A new game.exe")));
    }
}
