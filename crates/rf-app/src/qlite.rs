//! qlite as the Space previewer instead of DirectLook: Settings › DirectLook › "Space opens qlite". qlite
//! (github.com/davidmoffatt-web/qlite) is a small previewer that, like QuickLook, watches Explorer's windows only, so rustyfiles
//! hands it the file itself.
//!
//! qlite has a command line for this: `qlite.exe --toggle <path>` opens a preview of the file, or closes the preview when it already
//! shows that file. It needs no qlite already running (the preview is its own process). Unlike QuickLook's pipe there is no message
//! that moves an open preview to another file, so the preview does not follow the selection.
//!
//! qlite has no installer: it is unzipped to a folder of the user's choosing (its README suggests `%LOCALAPPDATA%\qlite`, its guide
//! for shared hosts `%ProgramFiles%\qlite`), so it is looked for in those folders, then where its "start with Windows" entry says it
//! is, then on the search path.
//!
//! Everything here blocks (file system, registry, process start): the callers run it on a worker thread.

use std::path::PathBuf;
use std::sync::OnceLock;

const EXE: &str = "qlite.exe";
/// The name of the value qlite writes under `...\CurrentVersion\Run` (per user from its tray menu, per machine in its shared-host
/// guide): `"<folder>\qlite.exe" --helper`.
const RUN_VALUE: &str = "qlite";

/// The program in a `Run` entry's command line: the first word, quoted or not, when it is a `qlite.exe`.
fn exe_in_command(command: &str) -> Option<PathBuf> {
    let command = command.trim();
    let first = match command.strip_prefix('"') {
        Some(rest) => rest.split('"').next()?,
        None => command.split(' ').next()?,
    };
    let p = PathBuf::from(first);
    p.file_name().is_some_and(|f| f.eq_ignore_ascii_case(EXE)).then_some(p)
}

/// qlite.exe, if it is on this PC: in the usual folders, then in its "start with Windows" entry (current user first), then on the
/// search path.
fn exe() -> Option<PathBuf> {
    let mut places = Vec::new();
    if let Some(d) = std::env::var_os("LOCALAPPDATA") {
        places.push(PathBuf::from(d).join("qlite").join(EXE));
    }
    if let Some(d) = std::env::var_os("ProgramFiles") {
        places.push(PathBuf::from(d).join("qlite").join(EXE));
    }
    for root in [windows_registry::CURRENT_USER, windows_registry::LOCAL_MACHINE] {
        if let Some(p) = root.open(r"Software\Microsoft\Windows\CurrentVersion\Run").and_then(|k| k.get_string(RUN_VALUE)).ok().and_then(|c| exe_in_command(&c)) {
            places.push(p);
        }
    }
    places.extend(rf_win::runcmd::search_dirs().into_iter().map(|d| d.join(EXE)));
    places.into_iter().find(|p| p.is_file())
}

/// Space in the list with qlite chosen: on a worker, as finding and starting it blocks.
pub fn space(path: PathBuf) {
    std::thread::spawn(move || {
        let Some(exe) = exe() else {
            log::warn!("qlite: Space on {}, but qlite.exe was not found", path.display());
            return;
        };
        match std::process::Command::new(&exe).arg("--toggle").arg(&path).spawn() {
            Ok(_) => log::info!("qlite: Space on {} -> {}", path.display(), exe.display()),
            Err(e) => log::warn!("qlite: could not start {}: {e}", exe.display()),
        }
    });
}

/// Whether qlite is on this PC (for the setting's description).
pub fn installed() -> bool {
    static FOUND: OnceLock<bool> = OnceLock::new();
    *FOUND.get_or_init(|| exe().is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_run_entry_gives_the_program() {
        assert_eq!(exe_in_command(r#""C:\Program Files\qlite\qlite.exe" --helper"#), Some(PathBuf::from(r"C:\Program Files\qlite\qlite.exe")));
        assert_eq!(exe_in_command(r"C:\Tools\qlite.exe --helper"), Some(PathBuf::from(r"C:\Tools\qlite.exe")));
        assert_eq!(exe_in_command(r#"  "D:\q\QLITE.EXE""#), Some(PathBuf::from(r"D:\q\QLITE.EXE")));
    }

    #[test]
    fn a_run_entry_of_another_program_is_not_taken() {
        // (the value name is all that ties the entry to qlite: a program of another name under it is not started for Space)
        assert_eq!(exe_in_command(r#""C:\Other\other.exe" --helper"#), None);
        assert_eq!(exe_in_command(""), None);
    }

    #[test]
    fn looking_for_qlite_does_not_fail() {
        // (maybe not on a build machine: only that the looking answers)
        let _ = exe();
    }
}
