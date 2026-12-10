//! Chromium's profile folder (`root_cache_path`), one per running app so two Rubric windows never
//! fight over Chromium's profile lock: `$XDG_RUNTIME_DIR/rubric/cef-<pid>`, removed on exit, and
//! any left by an app that is gone removed at the next start.

use std::path::{Path, PathBuf};

/// The folder that holds every app's profile: `<runtime>/rubric`.
pub fn parent(runtime_dir: &Path) -> PathBuf {
    runtime_dir.join("rubric")
}

/// This app's profile folder, for process `pid`.
pub fn folder(runtime_dir: &Path, pid: u32) -> PathBuf {
    parent(runtime_dir).join(format!("cef-{pid}"))
}

/// The runtime folder: `XDG_RUNTIME_DIR`, else the system's temporary folder.
pub fn runtime_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(std::env::temp_dir)
}

/// Removes the profile folders under `runtime_dir` whose process `alive` says is gone, and
/// answers them. Other folders and files are left alone.
pub fn sweep(runtime_dir: &Path, alive: impl Fn(u32) -> bool) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(parent(runtime_dir)) else { return Vec::new() };
    let mut gone = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid) = name.to_str().and_then(|n| n.strip_prefix("cef-")).and_then(|p| p.parse::<u32>().ok()) else { continue };
        if !entry.file_type().is_ok_and(|t| t.is_dir()) || alive(pid) {
            continue;
        }
        if std::fs::remove_dir_all(entry.path()).is_ok() {
            gone.push(entry.path());
        }
    }
    gone
}

/// Whether process `pid` runs (or runs as someone else).
pub fn alive(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else { return false };
    // SAFETY: signal 0 only checks that the process exists.
    unsafe { libc::kill(pid, 0) == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> PathBuf {
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("rubric-profile-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn each_process_has_its_own_folder() {
        let run = Path::new("/run/user/1000");
        assert_eq!(folder(run, 42), PathBuf::from("/run/user/1000/rubric/cef-42"));
        assert_ne!(folder(run, 42), folder(run, 43));
    }

    #[test]
    fn sweeping_removes_only_the_folders_of_processes_that_are_gone() {
        let run = temp();
        for name in ["cef-100", "cef-200", "cef-x", "other"] {
            std::fs::create_dir_all(parent(&run).join(name).join("Default")).unwrap();
        }
        std::fs::write(parent(&run).join("cef-300"), "a file, not a profile").unwrap();
        let gone = sweep(&run, |pid| pid == 200);
        assert_eq!(gone, vec![parent(&run).join("cef-100")]);
        assert!(parent(&run).join("cef-200").is_dir(), "a live process keeps its folder");
        assert!(parent(&run).join("cef-x").is_dir() && parent(&run).join("other").is_dir());
        assert!(parent(&run).join("cef-300").is_file());
        assert!(sweep(&run.join("missing"), |_| false).is_empty());
        std::fs::remove_dir_all(&run).unwrap();
    }

    #[test]
    fn this_process_is_alive() {
        assert!(alive(std::process::id()));
    }
}
