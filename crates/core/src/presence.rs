//! What you're doing in Obsidian, from the optional companion plugin.
//!
//! The plugin (`obsidian-plugin/` in this repo) writes a small JSON file inside the
//! vault, [`STATE_PATH`], when the open note changes or a note is saved. Before the
//! rename to Notes Backdrop the plugin id was `constellate`, so [`LEGACY_STATE_PATH`] is
//! still read too; if both exist the newer state wins. The vault
//! reader skips hidden folders by design, so this file is watched on its own. There
//! is no port and no network: the file is the whole protocol.
//!
//! A state older than [`STALE_AFTER`] is ignored (Obsidian quit without saying so,
//! or the plugin was removed), and so is a missing or unreadable file: the wallpaper
//! then behaves exactly as it does without the plugin.

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::thread;
use std::time::Duration;

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use serde::Deserialize;

use crate::debounce::{self, Handle};
use crate::vault::{Graph, obsidian_vault, read_up_to};

/// The plugin's folder, relative to the vault root.
pub const PLUGIN_DIR: &str = ".obsidian/plugins/notes-backdrop";
/// The state file, relative to the vault root.
pub const STATE_PATH: &str = ".obsidian/plugins/notes-backdrop/state.json";
/// The plugin's folder under its old id, `constellate` (before the rename to Notes
/// Backdrop). Still read so an existing install keeps working; drop after a few releases.
pub const LEGACY_PLUGIN_DIR: &str = ".obsidian/plugins/constellate";
/// The state file under the old plugin id.
pub const LEGACY_STATE_PATH: &str = ".obsidian/plugins/constellate/state.json";
/// Every state file the app reads, new id first.
const STATE_PATHS: [&str; 2] = [STATE_PATH, LEGACY_STATE_PATH];
/// Every plugin folder the app watches.
const PLUGIN_DIRS: [&str; 2] = [PLUGIN_DIR, LEGACY_PLUGIN_DIR];
/// The plugin refreshes the state every two minutes while Obsidian is open; older
/// than this means Obsidian is gone.
pub const STALE_AFTER: Duration = Duration::from_secs(5 * 60);
/// How far ahead of this Mac's clock a state may be (clocks differ a little between Macs
/// sharing a vault). Further ahead is a wrong clock or a damaged file: ignored.
const MAX_AHEAD: Duration = Duration::from_secs(5 * 60);
/// The state-file versions this reader understands.
pub const VERSION: u32 = 1;

/// The plugin's state file. Paths are vault-relative with "/" separators, as
/// Obsidian reports them ("Folder/Note.md").
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PresenceState {
    pub version: u32,
    /// The inode of the plugin's folder where this was written. A synced copy on another
    /// Mac sits in a folder with another one (see [`is_foreign`]).
    #[serde(default)]
    pub folder_id: Option<String>,
    /// The note in the active editor, if any.
    #[serde(default)]
    pub active: Option<String>,
    /// Obsidian's resolved outgoing links of the active note.
    #[serde(default)]
    pub links: Vec<String>,
    /// The note last saved while open in Obsidian, and when (ms since the epoch).
    #[serde(default)]
    pub saved: Option<String>,
    #[serde(default)]
    pub saved_at: Option<f64>,
    /// When the plugin wrote this (ms since the epoch).
    pub updated: f64,
    /// Whether the plugin reports the open note and saves at all: false when its switch is
    /// off or it is being unloaded. Absent in files from older plugins.
    #[serde(default = "yes")]
    pub sharing: bool,
}

fn yes() -> bool {
    true
}

impl PresenceState {
    /// Parses the file's text. Unknown fields are ignored; an unknown version is an error.
    pub fn parse(text: &str) -> Result<PresenceState, String> {
        let s: PresenceState = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if s.version != VERSION {
            return Err(format!("unsupported state version {}", s.version));
        }
        if !s.updated.is_finite() {
            return Err("bad timestamp".into());
        }
        Ok(s)
    }

    /// When this state stops counting, in ms since the epoch.
    pub fn fresh_until_ms(&self) -> f64 {
        self.updated + STALE_AFTER.as_secs_f64() * 1000.0
    }

    /// True while the state is recent enough to act on. A timestamp a little in the
    /// future (clock skew) counts as fresh; one far ahead doesn't, or it would hold the
    /// highlight until then.
    pub fn is_fresh(&self, now_ms: f64) -> bool {
        now_ms < self.fresh_until_ms() && self.updated <= now_ms + MAX_AHEAD.as_secs_f64() * 1000.0
    }

    /// How much longer this state counts: zero once stale, and never more than the two
    /// limits together, whatever the file says.
    pub fn fresh_for(&self, now_ms: f64) -> Duration {
        let left = ((self.fresh_until_ms() - now_ms) / 1000.0).clamp(0.0, (STALE_AFTER + MAX_AHEAD).as_secs_f64());
        Duration::from_secs_f64(left)
    }

    /// Whether the plugin is telling us what you do, so its save reports can stand in for
    /// the app's own edit detection. A plugin with sharing off (older ones just write that
    /// nothing is open and nothing was saved) reports no saves, so the app must look itself.
    pub fn reports(&self, now_ms: f64) -> bool {
        self.is_fresh(now_ms) && self.sharing && (self.active.is_some() || self.saved.is_some())
    }

    /// The save as a (path, time) pair, when there is one.
    pub fn save(&self) -> Option<(&str, f64)> {
        Some((self.saved.as_deref()?, self.saved_at?))
    }

    /// This state as seen from the folder `inside` the vault ("Work", "Work/2026"): paths
    /// become relative to it, and notes elsewhere in the vault are dropped.
    fn seen_from(mut self, inside: &Path) -> PresenceState {
        let strip = |p: String| Some(Path::new(&p).strip_prefix(inside).ok()?.to_str()?.to_string());
        self.active = self.active.and_then(strip);
        self.links = self.links.into_iter().filter_map(strip).collect();
        self.saved = self.saved.and_then(strip);
        self
    }
}

/// Now in ms since the epoch.
pub fn now_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0)
}

/// Reads the state file of the vault at `root`: the newer of the plugin's current and
/// legacy files. `None` when both are missing or invalid (or dated far in the future,
/// which must not hide the good one).
pub fn read(root: &Path) -> Option<PresenceState> {
    let latest = now_ms() + MAX_AHEAD.as_secs_f64() * 1000.0;
    STATE_PATHS.iter().filter_map(|rel| read_one(root, rel)).filter(|s| s.updated <= latest).max_by(|a, b| a.updated.total_cmp(&b.updated))
}

/// The state file's bytes. It is a few hundred bytes long; one cut off at the limit is
/// invalid, and so ignored.
fn read_state(root: &Path, rel: &str) -> Option<Vec<u8>> {
    read_up_to(&root.join(rel), 1024 * 1024).ok().map(|(_, bytes)| bytes)
}

fn read_one(root: &Path, rel: &str) -> Option<PresenceState> {
    let text = String::from_utf8(read_state(root, rel)?).ok()?;
    match PresenceState::parse(&text) {
        Ok(s) if is_foreign(&s, root.join(rel).parent()?) => None,
        Ok(s) => Some(s),
        Err(e) => {
            eprintln!("presence: ignoring {rel}: {e}");
            None
        }
    }
}

/// True for a state that says it was written in another folder than `dir`, where it was
/// found: it came with a synced vault and is about the Obsidian on another computer. An
/// older plugin doesn't say; its state counts.
fn is_foreign(state: &PresenceState, dir: &Path) -> bool {
    let Some(id) = &state.folder_id else { return false };
    std::fs::metadata(dir).is_ok_and(|m| m.ino().to_string() != *id)
}

/// The graph node for a vault-relative note path ("Folder/Note.md"), following the
/// reader's id rules: the basename, or for duplicated basenames the path without
/// ".md" ("./Note" at the root). Ghosts never match, and neither does a note of the same
/// name in another top-level folder: the open note may be one the wallpaper hides.
pub fn node_for_path(graph: &Graph, rel: &str) -> Option<usize> {
    let rel = rel.trim_start_matches('/');
    let stem = rel.strip_suffix(".md")?;
    let basename = stem.rsplit('/').next().unwrap_or(stem);
    let qualified = if stem.contains('/') { stem.to_string() } else { format!("./{stem}") };
    let folder = stem.split_once('/').map(|(top, _)| top);
    let find = |id: &str| graph.nodes.iter().position(|n| !n.ghost && n.id == id);
    find(&qualified).or_else(|| find(basename).filter(|&i| graph.nodes[i].folder.as_deref() == folder))
}

/// Keeps the watch alive; dropping it stops watching.
pub struct PresenceWatcher {
    _watcher: Arc<Mutex<RecommendedWatcher>>,
    _handle: Handle,
}

/// How long writes must be quiet before the file is re-read. The plugin writes once
/// per change already, so this only folds the temp-file-and-rename pair together.
const DEBOUNCE: Duration = Duration::from_millis(50);

/// Watches the state file of the vault that `root` is, or is a folder of (the states' paths
/// are then relative to `root`, like the graph's). `on_state` runs on a background
/// thread: once at start with the current state (`None` if there is none), then each
/// time the file's content changes.
///
/// For each plugin folder ([`PLUGIN_DIR`] and [`LEGACY_PLUGIN_DIR`]) one folder is watched,
/// never recursively: the plugin folder, or while it doesn't exist (plugin not installed)
/// its deepest existing parent; when both resolve to the same folder it is watched once.
/// As folders appear or go, the watches move down or up to follow. A recursive watch on
/// the vault would wake for every note saved and, on a big vault, cost a walk of the
/// whole tree to set up.
pub fn watch(root: &Path, on_state: impl Fn(Option<PresenceState>) + Send + 'static) -> notify::Result<PresenceWatcher> {
    let vault = obsidian_vault(root).unwrap_or_else(|| root.to_path_buf());
    let inside = root.strip_prefix(&vault).unwrap_or(Path::new("")).to_path_buf();
    let root = vault;
    let targets: Vec<PathBuf> = PLUGIN_DIRS.iter().map(|d| root.join(d)).collect();
    let (mut watcher, handle, batches) = debounce::watcher("presence", DEBOUNCE, |_| true)?;
    let mut watched = watch_set(&root, &targets);
    for dir in &watched {
        watcher.watch(dir, RecursiveMode::NonRecursive)?;
    }
    let watcher = Arc::new(Mutex::new(watcher));
    // The worker re-arms through a weak handle, so dropping the `PresenceWatcher` stops
    // the watch too.
    let weak: Weak<Mutex<RecommendedWatcher>> = Arc::downgrade(&watcher);

    let work = move || {
        let current = |root: &Path| read(root).map(|s| s.seen_from(&inside));
        let snapshot = || STATE_PATHS.iter().map(|rel| read_state(&root, rel)).collect::<Vec<_>>();
        let mut last = snapshot();
        on_state(current(&root));
        while batches.next().is_some() {
            // Follow the folders: until the watch is on the deepest one that exists (a
            // folder made while the watch moved is caught by looking again).
            loop {
                let want = watch_set(&root, &targets);
                if want == watched {
                    break;
                }
                let Some(d) = weak.upgrade() else { return };
                let mut d = d.lock().unwrap_or_else(|e| e.into_inner());
                for dir in watched.iter().filter(|w| !want.contains(w)) {
                    let _ = d.unwatch(dir);
                }
                for dir in want.iter().filter(|w| !watched.contains(w)) {
                    if let Err(e) = d.watch(dir, RecursiveMode::NonRecursive) {
                        eprintln!("presence: can't watch {}: {e}", dir.display());
                    }
                }
                watched = want;
            }
            let now = snapshot();
            if now != last {
                last = now;
                on_state(current(&root));
            }
        }
    };
    thread::Builder::new().name("presence-watch".into()).spawn(work).map_err(notify::Error::io)?;
    Ok(PresenceWatcher { _watcher: watcher, _handle: handle })
}

/// The folders to watch for `targets`: each one's deepest existing folder, sorted, once each.
fn watch_set(root: &Path, targets: &[PathBuf]) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = targets.iter().map(|t| deepest_existing(root, t)).collect();
    dirs.sort();
    dirs.dedup();
    dirs
}

/// The deepest existing folder between `root` and `target` (`root` itself at worst).
fn deepest_existing(root: &Path, target: &Path) -> PathBuf {
    let mut dir = target.to_path_buf();
    while !dir.is_dir() && dir != root {
        if !dir.pop() {
            return root.to_path_buf();
        }
    }
    dir
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::{Vault, VaultOptions};
    use std::sync::mpsc;

    const T: f64 = 1_762_400_000_000.0;

    fn state(json: &str) -> PresenceState {
        PresenceState::parse(json).unwrap()
    }

    #[test]
    fn parses_the_plugin_format() {
        let s = state(
            r#"{"version":1,"active":"Folder/Note.md","links":["Other.md"],"saved":"Folder/Note.md","savedAt":1762400000500,"updated":1762400000000,"future":true}"#,
        );
        assert_eq!(s.active.as_deref(), Some("Folder/Note.md"));
        assert_eq!(s.links, vec!["Other.md".to_string()]);
        assert_eq!(s.save(), Some(("Folder/Note.md", 1_762_400_000_500.0)));
        assert_eq!(s.updated, T);
    }

    #[test]
    fn nothing_open_and_missing_fields() {
        let s = state(r#"{"version":1,"active":null,"saved":null,"savedAt":null,"updated":1762400000000}"#);
        assert_eq!(s.active, None);
        assert!(s.links.is_empty());
        assert_eq!(s.save(), None);
        let s = state(r#"{"version":1,"updated":1762400000000}"#);
        assert_eq!(s.active, None);
    }

    #[test]
    fn rejects_bad_files() {
        assert!(PresenceState::parse("").is_err());
        assert!(PresenceState::parse("{\"version\":1,").is_err());
        assert!(PresenceState::parse(r#"{"version":2,"updated":1}"#).is_err());
        assert!(PresenceState::parse(r#"{"version":1}"#).is_err());
        assert!(PresenceState::parse(r#"{"version":1,"active":5,"updated":1}"#).is_err());
    }

    #[test]
    fn staleness() {
        let s = state(r#"{"version":1,"active":"A.md","updated":1762400000000}"#);
        assert!(s.is_fresh(T));
        assert!(s.is_fresh(T - 30_000.0), "a clock slightly behind still counts");
        assert!(s.is_fresh(T + 4.0 * 60_000.0));
        assert!(!s.is_fresh(T + 5.0 * 60_000.0));
        assert!(!s.is_fresh(T + 3_600_000.0));
        assert_eq!(s.fresh_until_ms(), T + 300_000.0);
    }

    #[test]
    fn a_state_from_the_future_is_ignored() {
        for updated in ["1e22", "1e300", "1762486400000"] {
            let s = state(&format!(r#"{{"version":1,"active":"A.md","updated":{updated}}}"#));
            assert!(!s.is_fresh(T), "{updated}");
            assert!(s.fresh_for(T) <= Duration::from_secs(600), "{updated}: a wait a timer can hold");
        }
        let s = state(r#"{"version":1,"active":"A.md","updated":1762400000000}"#);
        assert_eq!(s.fresh_for(T + 60_000.0), Duration::from_secs(240));
        assert_eq!(s.fresh_for(T + 3_600_000.0), Duration::ZERO);
        let dir = tempfile::tempdir().unwrap();
        for (rel, updated) in [(STATE_PATH, 1e300), (LEGACY_STATE_PATH, T)] {
            let p = dir.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, format!(r#"{{"version":1,"updated":{updated:e}}}"#)).unwrap();
        }
        assert_eq!(read(dir.path()).map(|s| s.updated), Some(T), "the bad file doesn't hide the good one");
    }

    #[test]
    fn a_plugin_that_shares_nothing_reports_nothing() {
        let open = r#""version":1,"active":"A.md","updated":1762400000000"#;
        assert!(state(&format!("{{{open}}}")).reports(T), "older plugins don't say");
        assert!(state(&format!("{{{open},\"sharing\":true}}")).reports(T));
        assert!(!state(&format!("{{{open},\"sharing\":false}}")).reports(T));
        assert!(!state(&format!("{{{open}}}")).reports(T + 3_600_000.0), "stale");
        let off = r#"{"version":1,"active":null,"links":[],"saved":null,"savedAt":null,"updated":1762400000000}"#;
        assert!(!state(off).reports(T), "what older plugins write when switched off");
    }

    #[test]
    fn maps_paths_to_nodes_like_the_reader() {
        let dir = tempfile::tempdir().unwrap();
        let w = |rel: &str, body: &str| {
            let p = dir.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
        };
        w("Note.md", "[[Missing]]");
        w("a/Note.md", "");
        w("b/Unique.md", "[[Note]]");
        let g = Vault::scan(dir.path(), VaultOptions::default()).graph();
        let id = |rel: &str| node_for_path(&g, rel).map(|i| g.nodes[i].id.as_str());
        assert_eq!(id("Note.md"), Some("./Note"));
        assert_eq!(id("a/Note.md"), Some("a/Note"));
        assert_eq!(id("b/Unique.md"), Some("Unique"));
        assert_eq!(id("Missing.md"), None, "ghosts don't match");
        assert_eq!(id("c/Absent.md"), None);
        assert_eq!(id("b/Unique.canvas"), None);
        // An open note the wallpaper leaves out isn't its namesake elsewhere.
        assert_eq!(id("Templates/Unique.md"), None);
        assert_eq!(id("Unique.md"), None);
        assert_eq!(id("b/deeper/Unique.md"), Some("Unique"), "only the top folder is known");
    }

    #[test]
    fn reads_and_watches_the_state_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        assert_eq!(read(&root), None);
        let (tx, rx) = mpsc::channel();
        // The plugin folder doesn't exist yet: the watch starts on the root.
        let _w = watch(&root, move |s| tx.send(s).unwrap()).unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(30)).unwrap(), None);
        std::thread::sleep(Duration::from_millis(200));
        let plugin = root.join(PLUGIN_DIR);
        std::fs::create_dir_all(&plugin).unwrap();
        std::fs::write(plugin.join("state.json.tmp"), r#"{"version":1,"active":"A.md","updated":1762400000000}"#).unwrap();
        std::fs::rename(plugin.join("state.json.tmp"), plugin.join("state.json")).unwrap();
        let got = rx.recv_timeout(Duration::from_secs(30)).expect("a state after the write");
        assert_eq!(got.and_then(|s| s.active).as_deref(), Some("A.md"));
        assert_eq!(read(&root).and_then(|s| s.active).as_deref(), Some("A.md"));
        std::fs::remove_file(plugin.join("state.json")).unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(30)).expect("a state after the delete"), None);
    }

    #[test]
    fn follows_the_plugin_folder_as_it_appears_one_level_at_a_time() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let (tx, rx) = mpsc::channel();
        let _w = watch(&root, move |s| tx.send(s).unwrap()).unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(30)).unwrap(), None);
        // A note saved in a subfolder: not the plugin's business, no state.
        std::fs::create_dir_all(root.join("notes")).unwrap();
        std::fs::write(root.join("notes/A.md"), "x").unwrap();
        let mut dir = root.clone();
        for part in [".obsidian", "plugins", "notes-backdrop"] {
            std::thread::sleep(Duration::from_millis(300));
            dir.push(part);
            std::fs::create_dir(&dir).unwrap();
        }
        std::thread::sleep(Duration::from_millis(300));
        assert!(rx.try_recv().is_err(), "no state yet");
        std::fs::write(dir.join("state.json"), r#"{"version":1,"active":"B.md","updated":1762400000000}"#).unwrap();
        let got = rx.recv_timeout(Duration::from_secs(30)).expect("a state after the write");
        assert_eq!(got.and_then(|s| s.active).as_deref(), Some("B.md"));
    }

    #[test]
    fn reads_the_old_plugin_folder_and_prefers_the_newer_state() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let put = |rel: &str, json: &str| {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, json).unwrap();
        };
        put(LEGACY_STATE_PATH, r#"{"version":1,"active":"Old.md","updated":1762400000000}"#);
        assert_eq!(read(root).and_then(|s| s.active).as_deref(), Some("Old.md"), "an old install still works");
        put(STATE_PATH, r#"{"version":1,"active":"New.md","updated":1762400001000}"#);
        assert_eq!(read(root).and_then(|s| s.active).as_deref(), Some("New.md"), "the newer state wins");
        put(LEGACY_STATE_PATH, r#"{"version":1,"active":"Old.md","updated":1762400002000}"#);
        assert_eq!(read(root).and_then(|s| s.active).as_deref(), Some("Old.md"));
        put(STATE_PATH, "not json");
        assert_eq!(read(root).and_then(|s| s.active).as_deref(), Some("Old.md"), "a broken file doesn't hide the other");
    }

    #[test]
    fn watches_the_old_plugin_folder_too() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let legacy = root.join(LEGACY_PLUGIN_DIR);
        std::fs::create_dir_all(&legacy).unwrap();
        assert_eq!(watch_set(&root, &[root.join(PLUGIN_DIR), legacy.clone()]), vec![root.join(".obsidian/plugins"), legacy.clone()]);
        let (tx, rx) = mpsc::channel();
        let _w = watch(&root, move |s| tx.send(s).unwrap()).unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(30)).unwrap(), None);
        std::thread::sleep(Duration::from_millis(200));
        std::fs::write(legacy.join("state.json"), r#"{"version":1,"active":"L.md","updated":1762400000000}"#).unwrap();
        let got = rx.recv_timeout(Duration::from_secs(30)).expect("a state from the old folder");
        assert_eq!(got.and_then(|s| s.active).as_deref(), Some("L.md"));
    }

    #[test]
    fn follows_the_vault_around_a_subfolder() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Work");
        std::fs::create_dir_all(&root).unwrap();
        let plugin = dir.path().join(PLUGIN_DIR);
        std::fs::create_dir_all(&plugin).unwrap();
        // As the plugin does it, so that the watcher never finds half a file.
        let put = |json: &str| {
            std::fs::write(plugin.join("state.json.tmp"), json).unwrap();
            std::fs::rename(plugin.join("state.json.tmp"), plugin.join("state.json")).unwrap();
        };
        put(r#"{"version":1,"active":"Work/2026/Plan.md","links":["Work/A.md","B.md"],"updated":1762400000000}"#);
        let (tx, rx) = mpsc::channel();
        let _w = watch(&root, move |s| tx.send(s).unwrap()).unwrap();
        let s = rx.recv_timeout(Duration::from_secs(30)).unwrap().expect("the vault's state");
        assert_eq!(s.active.as_deref(), Some("2026/Plan.md"));
        assert_eq!(s.links, vec!["A.md".to_string()]);
        std::thread::sleep(Duration::from_millis(200));
        // A note outside the shown folder: Obsidian is open, but there's nothing to light up.
        put(r#"{"version":1,"active":"Work plan.md","saved":"B.md","savedAt":1762400001000,"updated":1762400001000}"#);
        let s = rx.recv_timeout(Duration::from_secs(30)).expect("a state after the write").unwrap();
        assert_eq!((s.active, s.saved), (None, None));
    }

    #[test]
    fn ignores_a_state_synced_from_another_computer() {
        let dir = tempfile::tempdir().unwrap();
        let plugin = dir.path().join(PLUGIN_DIR);
        std::fs::create_dir_all(&plugin).unwrap();
        let put = |id: &str| {
            let json = format!(r#"{{"version":1,"active":"A.md","updated":1762400000000,"folderId":"{id}"}}"#);
            std::fs::write(plugin.join("state.json"), json).unwrap();
        };
        let here = std::fs::metadata(&plugin).unwrap().ino();
        put(&here.to_string());
        assert_eq!(read(dir.path()).and_then(|s| s.active).as_deref(), Some("A.md"));
        put(&(here + 1).to_string());
        assert_eq!(read(dir.path()), None);
    }

    #[test]
    fn deepest_existing_stops_at_the_root() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        assert_eq!(deepest_existing(root, &root.join(PLUGIN_DIR)), root);
        std::fs::create_dir_all(root.join(".obsidian/plugins")).unwrap();
        assert_eq!(deepest_existing(root, &root.join(PLUGIN_DIR)), root.join(".obsidian/plugins"));
    }
}
