//! Watching the vault and publishing a fresh [`Graph`] after edits.
//!
//! FSEvents batches changes; [`debounce`](crate::debounce) adds a short quiet window on
//! top so a burst (a save that writes a temp file and renames it, a sync client landing
//! many files) becomes one rebuild.

use std::io;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use super::{Graph, Vault};
use crate::debounce::{self, Batch, Batches, Handle};

/// How long the vault must be quiet before a batch of changes is applied.
pub const DEBOUNCE: Duration = Duration::from_millis(100);

/// What the watcher has to say.
#[derive(Debug)]
pub enum VaultEvent {
    /// The graph after a batch of changes that altered it.
    Graph(Box<Graph>),
    /// The folder itself can't be listed any more (moved, renamed, unmounted). The last
    /// graph sent is the last one read while it was still there.
    Gone(io::Error),
}

/// Keeps the watch alive; dropping it stops watching.
pub struct VaultWatcher {
    _watcher: RecommendedWatcher,
    handle: Handle,
}

impl VaultWatcher {
    /// Has the watcher's thread look whether the folder is still there, which it reports
    /// with [`VaultEvent::Gone`]. For moments when it may have gone without a file event
    /// (a drive unmounted, a parent folder renamed).
    pub fn check_folder(&self) {
        self.handle.poke();
    }
}

/// A folder being watched whose events wait until there is a [`Vault`] to apply them to.
pub struct ArmedWatch {
    watcher: RecommendedWatcher,
    handle: Handle,
    batches: Batches,
}

/// Starts watching the folder at `root`. Do this before scanning it, then hand the scan
/// to [`ArmedWatch::run`]: edits made while the scan ran are then applied, not missed.
pub fn arm(root: &Path) -> notify::Result<ArmedWatch> {
    let (mut watcher, handle, batches) = debounce::watcher("folder", DEBOUNCE, |_| true)?;
    watcher.watch(root, RecursiveMode::Recursive)?;
    Ok(ArmedWatch { watcher, handle, batches })
}

/// [`arm`] and [`run`](ArmedWatch::run) in one, for a vault that was just scanned.
pub fn watch(vault: Vault, on_event: impl Fn(VaultEvent) + Send + 'static) -> notify::Result<VaultWatcher> {
    arm(vault.root())?.run(vault, on_event)
}

impl ArmedWatch {
    /// Keeps `vault` current from here on. `on_event` runs on a background thread.
    pub fn run(self, mut vault: Vault, on_event: impl Fn(VaultEvent) + Send + 'static) -> notify::Result<VaultWatcher> {
        let ArmedWatch { watcher, handle, batches } = self;
        // FSEvents reports real paths (/private/var/... for /var/...), so map event paths
        // back onto the root the vault was opened with.
        let root = vault.root().to_path_buf();
        let real_root = std::fs::canonicalize(&root).unwrap_or_else(|_| root.clone());
        let debug = std::env::var_os("VW_WATCH_DEBUG").is_some();
        let work = move || {
            // The folder went missing: what we hold may be incomplete.
            let mut stale = false;
            while let Some(Batch { paths, rescan }) = batches.next() {
                let paths: Vec<PathBuf> = paths.iter().map(|p| rebase(p, &real_root, &root)).collect();
                if debug {
                    eprintln!("watch batch: rescan {rescan}, {paths:?}");
                }
                // Looked at before, so a folder that is gone doesn't empty the graph, and
                // after, so one that went away half way doesn't leave a partial one.
                let listed = || std::fs::read_dir(&root).map(drop);
                let result = listed().and_then(|()| {
                    let changed = if rescan || stale { vault.rescan() } else { vault.refresh_paths(&paths) };
                    listed().map(|()| changed)
                });
                stale = result.is_err();
                match result {
                    Ok(true) => on_event(VaultEvent::Graph(Box::new(vault.graph()))),
                    Ok(false) => {}
                    Err(e) => on_event(VaultEvent::Gone(e)),
                }
            }
        };
        thread::Builder::new().name("folder-watch".into()).spawn(work).map_err(notify::Error::io)?;
        Ok(VaultWatcher { _watcher: watcher, handle })
    }
}

fn rebase(path: &Path, real_root: &Path, root: &Path) -> PathBuf {
    match path.strip_prefix(real_root) {
        Ok(rest) => root.join(rest),
        Err(_) => path.to_path_buf(),
    }
}
