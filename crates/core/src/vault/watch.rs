//! Watching the vault and publishing a fresh [`Graph`] after edits.
//!
//! FSEvents batches changes; [`debounce`](crate::debounce) adds a short quiet window on
//! top so a burst (a save that writes a temp file and renames it, a sync client landing
//! many files) becomes one rebuild.

use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use super::{Graph, Vault};
use crate::debounce::{self, Batch, Handle};

/// How long the vault must be quiet before a batch of changes is applied.
pub const DEBOUNCE: Duration = Duration::from_millis(100);

/// Keeps the watch alive; dropping it stops watching.
pub struct VaultWatcher {
    _watcher: RecommendedWatcher,
    _handle: Handle,
}

/// Starts watching `vault`. `on_graph` runs on a background thread with a new graph
/// each time a batch of changes alters it.
pub fn watch(mut vault: Vault, on_graph: impl Fn(Graph) + Send + 'static) -> notify::Result<VaultWatcher> {
    // FSEvents reports real paths (/private/var/... for /var/...), so map event paths
    // back onto the root the vault was opened with.
    let root = vault.root().to_path_buf();
    let real_root = std::fs::canonicalize(&root).unwrap_or_else(|_| root.clone());
    let (mut watcher, handle, batches) = debounce::watcher("folder", DEBOUNCE, |_| true)?;
    watcher.watch(vault.root(), RecursiveMode::Recursive)?;
    let debug = std::env::var_os("VW_WATCH_DEBUG").is_some();
    let work = move || {
        while let Some(Batch { paths, rescan }) = batches.next() {
            let paths: Vec<PathBuf> = paths.iter().map(|p| rebase(p, &real_root, &root)).collect();
            if debug {
                eprintln!("watch batch: rescan {rescan}, {paths:?}");
            }
            let changed = if rescan { vault.rescan() } else { vault.refresh_paths(&paths) };
            if changed {
                on_graph(vault.graph());
            }
        }
    };
    thread::Builder::new().name("folder-watch".into()).spawn(work).map_err(notify::Error::io)?;
    Ok(VaultWatcher { _watcher: watcher, _handle: handle })
}

fn rebase(path: &Path, real_root: &Path, root: &Path) -> PathBuf {
    match path.strip_prefix(real_root) {
        Ok(rest) => root.join(rest),
        Err(_) => path.to_path_buf(),
    }
}
