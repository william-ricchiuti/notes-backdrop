//! Saved positions, so a relaunch opens on the settled graph instead of laying it
//! out again.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::store::private;

const VERSION: u32 = 2;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PositionCache {
    pub version: u32,
    /// Layout kind and clustering the positions were computed with.
    pub layout: String,
    pub cluster_by_tag: bool,
    /// Node id -> [x, y].
    pub positions: HashMap<String, [f32; 2]>,
    /// Node id -> `LayoutGraph::fingerprints` entry, to tell what changed while the
    /// app was closed.
    pub fingerprints: HashMap<String, u64>,
}

impl PositionCache {
    /// Reads a cache file. A missing, unreadable or old-format file yields `None`.
    pub fn load(path: &Path) -> Option<Self> {
        let bytes = fs::read(path).ok()?;
        let cache: PositionCache = serde_json::from_slice(&bytes).ok()?;
        (cache.version == VERSION).then_some(cache)
    }

    /// Takes every note not in `present` out of the file, now. The next save comes only once
    /// the layout has settled, and a note the user just hid must not wait for that.
    pub fn keep_only(path: &Path, present: &HashSet<&str>) -> std::io::Result<()> {
        // Left by a crash while saving.
        let _ = fs::remove_file(tmp_file(path));
        let Some(mut cache) = Self::load(path) else {
            // Damaged or from an old version: of no use, but it may hold names.
            return Self::remove(path);
        };
        let before = cache.positions.len() + cache.fingerprints.len();
        cache.positions.retain(|id, _| present.contains(id.as_str()));
        cache.fingerprints.retain(|id, _| present.contains(id.as_str()));
        if cache.positions.len() + cache.fingerprints.len() == before { Ok(()) } else { cache.save(path) }
    }

    /// Deletes the file, and what a crash while saving left of one.
    pub fn remove(path: &Path) -> std::io::Result<()> {
        for file in [tmp_file(path), path.to_path_buf()] {
            match fs::remove_file(file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        Ok(())
    }

    /// Writes atomically (temp file + rename) so a crash never leaves half a file. Only this
    /// user can read it: it holds note names.
    pub fn save(mut self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = tmp_file(path);
        self.version = VERSION;
        let bytes = serde_json::to_vec(&self).map_err(std::io::Error::other)?;
        // Made anew: an old one keeps the permissions it had.
        let _ = fs::remove_file(&tmp);
        let written = private()
            .create_new(true)
            .open(&tmp)
            .and_then(|mut f| f.write_all(&bytes))
            .and_then(|()| fs::rename(&tmp, path));
        if written.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        written
    }
}

fn tmp_file(path: &Path) -> PathBuf {
    path.with_extension("tmp")
}
