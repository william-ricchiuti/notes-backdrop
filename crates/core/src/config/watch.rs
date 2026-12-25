//! Picking up hand edits to `config.json`.
//!
//! Editors and [`save`](super::save) replace the file by rename, which swaps its inode, so
//! the folder is watched rather than the file. Debounced like the vault watcher, so a
//! write-then-rename save is one reload.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use super::{Config, ConfigError, save};
use crate::debounce::{self, Handle};

/// How long the file must be quiet before it is reloaded.
pub const DEBOUNCE: Duration = Duration::from_millis(100);

/// Keeps the watch alive; dropping it stops watching.
pub struct ConfigWatcher {
    path: PathBuf,
    last: Arc<Mutex<Option<Config>>>,
    _watcher: RecommendedWatcher,
    _handle: Handle,
}

impl ConfigWatcher {
    /// Saves `config` without it coming back through the callback as an "edit".
    pub fn save(&self, config: &Config) -> std::io::Result<()> {
        // A panic elsewhere while holding the lock leaves a plain value: keep using it.
        *self.last.lock().unwrap_or_else(|e| e.into_inner()) = Some(config.clone());
        save(&self.path, config)
    }
}

/// Watches the config at `path`, starting from `current`: what the file says now, or `None`
/// when it can't be read, so that any config read from it later is news. `on_change` runs
/// on a background thread with each new config that differs from the last one seen. An edit
/// that isn't valid JSON is logged and ignored, as on the web; invalid keys are dropped.
pub fn watch(
    path: &Path,
    current: impl Into<Option<Config>>,
    on_change: impl Fn(Config) + Send + 'static,
) -> notify::Result<ConfigWatcher> {
    let path = path.to_path_buf();
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new(".")).to_path_buf();
    std::fs::create_dir_all(&dir).map_err(notify::Error::io)?;
    let name: OsString = path.file_name().map(Into::into).unwrap_or_default();
    // The folder also holds the layout cache, which is written far more often.
    // A linked config changes where the link leads.
    let real = if path.is_symlink() { std::fs::canonicalize(&path).ok() } else { None };
    let real_dir = real.as_deref().and_then(Path::parent).map(Path::to_path_buf);
    let (mut watcher, handle, batches) = debounce::watcher("config", DEBOUNCE, move |p| {
        p.file_name() == Some(name.as_os_str()) || Some(p) == real.as_deref()
    })?;
    watcher.watch(&dir, RecursiveMode::NonRecursive)?;
    if let Some(d) = real_dir
        && let Err(e) = watcher.watch(&d, RecursiveMode::NonRecursive)
    {
        eprintln!("{}: not watched: {e}", d.display());
    }

    let last = Arc::new(Mutex::new(current.into()));
    {
        let (path, last) = (path.clone(), last.clone());
        let work = move || {
            while batches.next().is_some() {
                // A deleted file is not an edit back to the defaults.
                let loaded = match std::fs::read_to_string(&path).map_err(ConfigError::Io).and_then(|t| Config::from_json(&t)) {
                    Ok(l) => l,
                    Err(e) if e.is_not_found() => continue,
                    Err(e) => {
                        eprintln!("{}: change ignored: {e}", path.display());
                        continue;
                    }
                };
                for issue in &loaded.issues {
                    eprintln!("{}: {} dropped: {}", path.display(), issue.key, issue.message);
                }
                let mut seen = last.lock().unwrap_or_else(|e| e.into_inner());
                if seen.as_ref() == Some(&loaded.config) {
                    continue; // our own save, or a touch with no change
                }
                *seen = Some(loaded.config.clone());
                drop(seen);
                on_change(loaded.config);
            }
        };
        thread::Builder::new().name("config-watch".into()).spawn(work).map_err(notify::Error::io)?;
    }
    Ok(ConfigWatcher { path, last, _watcher: watcher, _handle: handle })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A panic on another thread while it held the lock must not take saving down.
    #[test]
    fn save_survives_a_poisoned_lock() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        let watcher = watch(&path, Config::default(), |_| {}).unwrap();
        let last = watcher.last.clone();
        let _ = thread::spawn(move || {
            let _held = last.lock().unwrap();
            panic!("poison the lock");
        })
        .join();
        assert!(watcher.last.is_poisoned());

        let changed = Config { vault_path: Some("/somewhere".into()), ..Config::default() };
        watcher.save(&changed).unwrap();
        assert_eq!(*watcher.last.lock().unwrap_or_else(|e| e.into_inner()), Some(changed));
        assert!(std::fs::read_to_string(&path).unwrap().contains("/somewhere"));
    }
}
