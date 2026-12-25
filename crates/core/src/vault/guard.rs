//! Guardrails for reading folders that aren't Obsidian vaults: default skips, iCloud
//! placeholders and a file cap. See `docs/beyond-obsidian.md#guardrails`.
//!
//! Obsidian vaults never go through these: their reading stays exactly as it was.

use std::fs::Metadata;
use std::path::{Path, PathBuf};

/// At most this many files go into a graph.
pub const MAX_FILES: usize = 35_000;
/// The walk also stops after looking at this many directory entries, so a huge folder
/// with few matching files (a home folder read as notes) still ends quickly.
pub const MAX_VISITED: usize = MAX_FILES * 4;

/// Folder names skipped at any depth: dependencies, build output and caches. None of
/// them hold notes, and they are where most of a big tree's files are.
pub const SKIP_DIRS: &[&str] = &[
    "node_modules",
    "bower_components",
    "target",
    "build",
    "dist",
    "out",
    "DerivedData",
    "Pods",
    "__pycache__",
    "venv",
    "Caches",
    "cache",
];

/// Files whose presence next to a `vendor` folder marks it as dependencies.
const VENDOR_MARKERS: &[&str] = &["go.mod", "composer.json", "Gemfile"];

/// `SF_DATALESS` from `<sys/stat.h>`: the file's contents (or a folder's listing) live in
/// the cloud; reading it would start a download.
const SF_DATALESS: u32 = 0x4000_0000;

/// The user's home folder as the system knows it. `$HOME` is not enough: in the App Store
/// build it points at the app's own container. It is only the fallback.
pub fn real_home() -> Option<PathBuf> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let mut buf = vec![0 as libc::c_char; 16 * 1024];
        // SAFETY: a zeroed passwd is valid to pass in, every pointer outlives the call, and
        // pw_dir is only read when the call reports an entry, while buf is still alive.
        let dir = unsafe {
            let mut entry: libc::passwd = std::mem::zeroed();
            let mut found: *mut libc::passwd = std::ptr::null_mut();
            let err = libc::getpwuid_r(libc::getuid(), &mut entry, buf.as_mut_ptr(), buf.len(), &mut found);
            (err == 0 && !found.is_null() && !entry.pw_dir.is_null()).then(|| {
                PathBuf::from(std::ffi::OsStr::from_bytes(std::ffi::CStr::from_ptr(entry.pw_dir).to_bytes()))
            })
        };
        if let Some(dir) = dir.filter(|d| d.is_absolute()) {
            return Some(dir);
        }
    }
    std::env::var_os("HOME").filter(|h| !h.is_empty()).map(PathBuf::from)
}

#[derive(Debug, Clone)]
pub struct Guard {
    /// The user's home folder, to skip `~/Library`.
    library: Option<PathBuf>,
    pub max_files: usize,
    pub max_visited: usize,
    /// [`is_dataless`], or a stand-in for it in tests.
    pub(crate) dataless: fn(&Metadata) -> bool,
}

impl Default for Guard {
    fn default() -> Self {
        let library = real_home().map(|h| h.join("Library"));
        Guard { library, max_files: MAX_FILES, max_visited: MAX_VISITED, dataless: is_dataless }
    }
}

impl Guard {
    /// A guard with a smaller cap, for tests.
    pub fn with_cap(max_files: usize) -> Guard {
        Guard { max_files, max_visited: max_files * 4, ..Guard::default() }
    }

    /// Whether to leave out the folder `path` (named `name`, inside `parent`).
    pub fn skip_dir(&self, parent: &Path, name: &str, path: &Path) -> bool {
        if SKIP_DIRS.contains(&name) {
            return true;
        }
        if name == "vendor" && VENDOR_MARKERS.iter().any(|m| parent.join(m).is_file()) {
            return true;
        }
        self.library.as_deref() == Some(path)
    }
}

/// True when the entry is an iCloud placeholder whose contents aren't on this Mac.
/// Uses the metadata already fetched (`lstat`), which never triggers a download.
pub fn is_dataless(meta: &Metadata) -> bool {
    #[cfg(target_os = "macos")]
    {
        use std::os::macos::fs::MetadataExt;
        meta.st_flags() & SF_DATALESS != 0
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (meta, SF_DATALESS);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_build_dirs_library_and_go_vendor() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let g = Guard { library: Some(root.join("Library")), ..Guard::default() };
        assert!(g.skip_dir(root, "node_modules", &root.join("node_modules")));
        assert!(g.skip_dir(root, "target", &root.join("target")));
        assert!(g.skip_dir(root, "Library", &root.join("Library")));
        // Only ~/Library, not any folder called Library.
        assert!(!g.skip_dir(&root.join("x"), "Library", &root.join("x/Library")));
        assert!(!g.skip_dir(root, "notes", &root.join("notes")));
        assert!(!g.skip_dir(root, "vendor", &root.join("vendor")));
        std::fs::write(root.join("go.mod"), "module x").unwrap();
        assert!(g.skip_dir(root, "vendor", &root.join("vendor")));
    }

    #[test]
    fn library_is_in_the_real_home() {
        let home = real_home().unwrap();
        assert!(home.is_absolute());
        let g = Guard::default();
        assert!(g.skip_dir(&home, "Library", &home.join("Library")));
        // The sandbox changes HOME, not the answer (checked without touching this process).
        let me = std::env::current_exe().unwrap();
        if std::env::var_os("VW_TEST_HOME").is_some() {
            assert_ne!(Some(home), std::env::var_os("HOME").map(PathBuf::from));
            return;
        }
        let status = std::process::Command::new(me)
            .args(["--exact", "vault::guard::tests::library_is_in_the_real_home"])
            .env("VW_TEST_HOME", "1")
            .env("HOME", "/container/Data")
            .stdout(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
    }

    #[test]
    fn plain_files_are_not_dataless() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("a.md");
        std::fs::write(&f, "x").unwrap();
        assert!(!is_dataless(&std::fs::symlink_metadata(&f).unwrap()));
    }
}
