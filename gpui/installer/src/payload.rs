//! The main app's already-built `.exe` and sibling `.pdb`, deflate-compressed
//! and embedded at build time (see `build.rs`). Shipping the `.pdb` alongside
//! the `.exe` lets Windows crash reports resolve function names and file/line
//! locations while keeping the installer download small.

use flate2::read::DeflateDecoder;
use std::io::Read as _;

pub const APP_EXE_NAME: &str = "OpenMouse Studio.exe";
const APP_EXE_DEFLATE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/openmouse-gpui.exe.deflate"));

pub const APP_PDB_NAME: &str = "openmouse_gpui.pdb";
const APP_PDB_DEFLATE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/openmouse_gpui.pdb.deflate"));

pub fn uncompressed_bytes() -> u64 {
    env!("OPENMOUSE_APP_UNCOMPRESSED_BYTES").parse().unwrap_or(0)
}

fn decompress(compressed: &[u8], name: &str) -> Result<Vec<u8>, String> {
    let mut decoder = DeflateDecoder::new(compressed);
    let mut out = Vec::new();
    decoder
        .read_to_end(&mut out)
        .map_err(|e| format!("{} {name}: {e}", crate::language::text("Could not unpack", "Не удалось распаковать")))?;
    Ok(out)
}

pub fn app_exe() -> Result<Vec<u8>, String> {
    decompress(APP_EXE_DEFLATE, APP_EXE_NAME)
}

pub fn app_pdb() -> Result<Vec<u8>, String> {
    decompress(APP_PDB_DEFLATE, APP_PDB_NAME)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_payloads_decompress_cleanly() {
        let exe = app_exe().expect("app_exe should decompress");
        let pdb = app_pdb().expect("app_pdb should decompress");
        assert!(!exe.is_empty());
        assert!(!pdb.is_empty());
        if let Some(path) = std::env::var_os("OPENMOUSE_GPUI_EXE") {
            let path = std::path::PathBuf::from(path);
            assert!(exe == std::fs::read(&path).unwrap(), "installer contains a different application executable");
            let symbols = std::env::var_os("OPENMOUSE_GPUI_PDB").map(std::path::PathBuf::from)
                .unwrap_or_else(|| path.with_file_name("openmouse_gpui.pdb"));
            assert!(pdb == std::fs::read(symbols).unwrap(), "installer contains different program symbols");
        }
    }
}
