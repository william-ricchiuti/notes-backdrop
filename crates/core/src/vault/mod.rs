//! The vault reader: scans a folder (an Obsidian vault, other notes, or any folder) into
//! a [`Graph`] and keeps it current. See `docs/beyond-obsidian.md`.

mod detect;
mod folder;
mod formats;
mod graph;
mod guard;
mod hidden;
mod kind;
mod names;
mod parse;
mod sample;
mod scan;
mod watch;

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs::Metadata;
use std::path::{Path, PathBuf};

use rayon::prelude::*;

pub(crate) use detect::obsidian_vault;
pub use detect::{Detection, detect};
pub use folder::file_type;
pub use formats::NoteExtra;
pub use graph::{Graph, GraphOptions, Link, Node, materialize, size_weight};
pub use guard::{Guard, MAX_FILES, real_home};
pub use kind::SourceKind;
pub use parse::{extract_tags, extract_wikilinks, note_excerpt};
pub use sample::sample_graph;
pub use scan::{Entry, has_hidden_segment, is_ignored, is_markdown, parse_entry};
pub use watch::{ArmedWatch, VaultEvent, VaultWatcher, arm, watch};
pub(crate) use scan::read_up_to;
use scan::relative;

#[derive(Debug, Clone)]
pub struct VaultOptions {
    /// Folder names or vault-relative paths to leave out (`ignorePaths`).
    pub ignore_paths: Vec<String>,
    pub graph: GraphOptions,
    /// How to read the folder. `Auto` is resolved by [`detect`] when scanning.
    pub kind: SourceKind,
    /// Size nodes by bytes on disk instead of link count (`nodeSize: "fileSize"`).
    pub size_by_file: bool,
}

impl Default for VaultOptions {
    /// Obsidian, as the web version reads: what `vw-dump` and the parity test use.
    fn default() -> Self {
        VaultOptions {
            ignore_paths: Vec::new(),
            graph: GraphOptions::default(),
            kind: SourceKind::Obsidian,
            size_by_file: false,
        }
    }
}

/// Every note (or file) in the folder, keyed by path.
pub struct Vault {
    root: PathBuf,
    /// `opts.kind` is always resolved (never `Auto`).
    opts: VaultOptions,
    /// `opts.ignore_paths`, ready to compare: a batch may ask about every file.
    ignore: scan::IgnoreList,
    /// Why `opts.kind` was chosen: "set in settings" or what detection found.
    reason: String,
    guard: Guard,
    entries: HashMap<PathBuf, Entry>,
    /// Names of the notes `ignorePaths` leaves out.
    hidden: hidden::HiddenNames,
    /// The last walk stopped at the file cap.
    capped: bool,
    /// How many files were held when the cap was reached.
    capped_at: usize,
    /// How often `prune_missing` ran.
    #[cfg(test)]
    sweeps: usize,
}

impl Vault {
    /// Full scan of the folder, parsing notes in parallel. `Auto` is detected first.
    pub fn scan(root: impl Into<PathBuf>, opts: VaultOptions) -> Vault {
        Vault::scan_with(root, opts, Guard::default())
    }

    /// [`scan`](Self::scan) with a given guard (a smaller cap, in tests).
    pub fn scan_with(root: impl Into<PathBuf>, mut opts: VaultOptions, guard: Guard) -> Vault {
        let root = root.into();
        let reason = if opts.kind == SourceKind::Auto {
            let d = detect(&root);
            opts.kind = d.kind;
            d.reason
        } else {
            "set in settings".to_string()
        };
        let walk = scan::collect_files(&root, &root, &opts.ignore_paths, opts.kind, &guard, 0);
        if walk.capped {
            eprintln!("note: more than {} files in {}; showing the first ones", guard.max_files, root.display());
        }
        let entries: HashMap<PathBuf, Entry> =
            parse_all(opts.kind, &root, &walk.files).into_iter().map(|e| (e.path.clone(), e)).collect();
        let mut hidden = hidden::HiddenNames::default();
        hidden.add(&root, walk.ignored, opts.kind, &guard);
        hidden.changed();
        Vault {
            ignore: scan::IgnoreList::new(&root, &opts.ignore_paths),
            root,
            opts,
            reason,
            guard,
            capped_at: entries.len(),
            entries,
            hidden,
            capped: walk.capped,
            #[cfg(test)]
            sweeps: 0,
        }
    }

    /// The kind the folder is read as (never `Auto`).
    pub fn kind(&self) -> SourceKind {
        self.opts.kind
    }

    /// Why [`kind`](Self::kind) was chosen.
    pub fn reason(&self) -> &str {
        &self.reason
    }

    /// The folder holds more files than the cap.
    pub fn capped(&self) -> bool {
        self.capped
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Paths of every note currently in the vault.
    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        self.entries.keys().map(PathBuf::as_path)
    }

    pub fn graph(&self) -> Graph {
        let mut graph = match self.opts.kind {
            SourceKind::Obsidian | SourceKind::Auto => materialize(self.entries.values(), &self.root, &self.opts.graph),
            SourceKind::Folder => folder::materialize(self.entries.values(), &self.root, self.opts.size_by_file),
            kind => {
                let ignore = scan::IgnoreList::new(&self.root, &self.opts.ignore_paths);
                let hidden = |path: &Path| ignore.hides(&self.root, path);
                formats::materialize(kind, self.entries.values(), &self.root, &self.opts.graph, hidden)
            }
        };
        if self.opts.size_by_file && self.opts.kind != SourceKind::Folder {
            apply_size_weights(&mut graph, self.entries.values());
        }
        self.hidden.remove_from(&mut graph, &self.root, &self.ignore);
        graph.capped = self.capped;
        graph
    }

    fn wanted(&self, path: &Path) -> bool {
        let kind = self.opts.kind;
        let wanted_name = match kind {
            SourceKind::Obsidian | SourceKind::Auto => is_markdown(path),
            _ => path.file_name().and_then(|n| n.to_str()).is_some_and(|n| kind.wants_name(n)),
        };
        wanted_name
            && !has_hidden_segment(&self.root, path)
            && !self.ignore.hides(&self.root, path)
            && (!kind.guarded() || !scan::guard_skips(&self.root, path, &self.guard))
    }

    /// Room for `n` more files under the cap (always, for Obsidian).
    fn room(&self) -> bool {
        !self.opts.kind.guarded() || self.entries.len() < self.guard.max_files
    }

    /// Whether nothing in the folder `dir` below the root is ever held.
    fn left_out(&self, dir: &Path) -> bool {
        has_hidden_segment(&self.root, dir)
            || self.ignore.hides(&self.root, dir)
            || (self.opts.kind.guarded() && scan::guard_skips(&self.root, dir, &self.guard))
    }

    /// Whether the file or folder's contents are only in iCloud, for the kinds that
    /// never download anything. (An Obsidian vault is read whole.)
    fn evicted(&self, meta: &Metadata) -> bool {
        self.opts.kind.guarded() && (self.guard.dataless)(meta)
    }

    /// Brings the entries for these paths up to date with the disk, whatever happened
    /// to them (created, edited, deleted, renamed, or a folder moved). Returns true when
    /// anything that affects the graph changed.
    pub fn refresh_paths(&mut self, paths: &[PathBuf]) -> bool {
        // Something about the root itself (its attributes, a tag, a replaced folder).
        if paths.contains(&self.root) {
            return self.rescan();
        }
        let mut changed = false;
        let mut reparse: Vec<PathBuf> = Vec::new();
        // Folders and vanished paths: everything held at or under them is dropped, then
        // the folders are read again.
        let mut stale: HashSet<&Path> = HashSet::new();
        let mut dirs: Vec<&Path> = Vec::new();
        // macOS reports a moved folder by its new name only, so a folder event means
        // some notes we hold may be gone without their own event.
        let mut folder_event = false;
        let mut symlinks: HashMap<&Path, bool> = HashMap::new();
        for path in paths {
            // A symlinked folder isn't entered by the walk, nor through an event inside it.
            if path.strip_prefix(&self.root).is_err() || behind_symlink(&self.root, path, &mut symlinks) {
                continue;
            }
            match std::fs::symlink_metadata(path) {
                // Sent to iCloud: keep what we know. Reading it would bring it back.
                Ok(meta) if self.evicted(&meta) => {}
                Ok(meta) if meta.is_dir() => {
                    folder_event = true;
                    stale.insert(path);
                    if !self.left_out(path) {
                        dirs.push(path.as_path());
                    }
                }
                Ok(meta) if meta.is_file() => {
                    if self.wanted(path) {
                        reparse.push(path.clone());
                    }
                }
                // Gone (or a symlink, which is never followed). Nothing is held under a
                // hidden name, and those come and go all the time (`.git`, temp files).
                _ => {
                    if !has_hidden_segment(&self.root, path) {
                        stale.insert(path);
                    }
                }
            }
        }

        let mut dropped: HashMap<PathBuf, Entry> = HashMap::new();
        if !stale.is_empty() {
            // One pass however many paths there are: deleting a big folder names every file.
            dropped = self.entries.extract_if(|p, _| p.ancestors().any(|a| stale.contains(a))).collect();
        }
        if folder_event {
            dropped.extend(self.prune_missing());
        }
        self.hidden.forget(&self.root, &stale, folder_event, self.opts.kind);
        self.note_hidden(paths);

        let mut full = false;
        // The outermost folders: a walk covers the ones inside, and the files there.
        dirs.retain(|d| !d.ancestors().skip(1).any(|a| stale.contains(a)));
        let walked: HashSet<&Path> = dirs.iter().copied().collect();
        reparse.retain(|p| !p.ancestors().any(|a| walked.contains(a)));
        // Files we hold already don't count twice against the cap.
        let mut held = self.entries.len() + reparse.iter().filter(|p| !self.entries.contains_key(*p)).count();
        for dir in dirs {
            let already = held;
            let walk = scan::collect_files(&self.root, dir, &self.opts.ignore_paths, self.opts.kind, &self.guard, already);
            full |= walk.capped;
            self.hidden.add(&self.root, walk.ignored, self.opts.kind, &self.guard);
            held += walk.files.len();
            reparse.extend(walk.files);
        }
        changed |= self.hidden.changed();
        reparse.sort_unstable();
        reparse.dedup();

        let mut fresh = parse_all(self.opts.kind, &self.root, &reparse);
        for path in self.old_spellings(&fresh, &dropped) {
            fresh.retain(|e| e.path != path);
            changed |= self.entries.remove(&path).is_some();
        }
        for entry in fresh {
            // A file past the cap: left out, as the full walk would.
            if !self.entries.contains_key(&entry.path) && !self.room() {
                full = true;
                continue;
            }
            let was = dropped.remove(&entry.path);
            changed |= was.as_ref().or_else(|| self.entries.get(&entry.path)).is_none_or(|prev| *prev != entry);
            self.entries.insert(entry.path.clone(), entry);
        }
        self.keep_evicted(&mut dropped);
        changed |= !dropped.is_empty();

        if full && !self.capped {
            self.capped = true;
            self.capped_at = self.entries.len();
            changed = true;
        }
        // Clearly below the cap again: there is room for files that were left out.
        if self.capped && self.entries.len() < self.capped_at * 9 / 10 {
            changed |= self.rescan();
        }
        changed
    }

    /// Full rescan, for when the OS says events were dropped.
    pub fn rescan(&mut self) -> bool {
        // Same kind as before: detection runs once per open, not on every rescan.
        let mut fresh = Vault::scan_with(self.root.clone(), self.opts.clone(), self.guard.clone());
        let mut old = std::mem::take(&mut self.entries);
        // The folder went away: an empty or partial scan says nothing about the notes.
        if std::fs::read_dir(&self.root).is_err() {
            self.entries = old;
            return false;
        }
        let mut changed = fresh.capped != self.capped || fresh.hidden != self.hidden;
        for (path, entry) in &fresh.entries {
            changed |= old.remove(path).is_none_or(|prev| prev != *entry);
        }
        self.entries = std::mem::take(&mut fresh.entries);
        self.hidden = std::mem::take(&mut fresh.hidden);
        self.capped = fresh.capped;
        self.keep_evicted(&mut old);
        self.capped_at = self.entries.len();
        changed || !old.is_empty()
    }

    /// Learns the names of ignored notes among `paths`: a note made in a hidden folder may
    /// be what an unresolved link on screen points at.
    fn note_hidden(&mut self, paths: &[PathBuf]) {
        if self.ignore.is_empty() {
            return;
        }
        let kind = self.opts.kind;
        let ignored = paths
            .iter()
            .filter(|p| relative(&self.root, p).is_some() && !has_hidden_segment(&self.root, p) && self.ignore.hides(&self.root, p))
            .filter(|p| !kind.guarded() || !scan::guard_skips(&self.root, p, &self.guard))
            .cloned()
            .collect();
        self.hidden.add(&self.root, ignored, kind, &self.guard);
    }

    /// Takes back those of `dropped` that are still there but only in iCloud: a walk
    /// passes them by, but a note the user has isn't gone because its download is.
    fn keep_evicted(&mut self, dropped: &mut HashMap<PathBuf, Entry>) {
        if !self.opts.kind.guarded() {
            return;
        }
        for (path, entry) in std::mem::take(dropped) {
            let kept = std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && self.evicted(&m));
            if kept && self.wanted(&path) && self.room() {
                self.entries.insert(path, entry);
            } else {
                dropped.insert(path, entry);
            }
        }
    }

    /// Takes out the entries whose folder no longer exists.
    fn prune_missing(&mut self) -> Vec<(PathBuf, Entry)> {
        #[cfg(test)]
        {
            self.sweeps += 1;
        }
        let folders: HashSet<&Path> = self.entries.keys().filter_map(|p| p.parent()).collect();
        let missing: HashSet<PathBuf> =
            folders.into_par_iter().filter(|d| !d.is_dir()).map(Path::to_path_buf).collect();
        if missing.is_empty() {
            return Vec::new();
        }
        self.entries.extract_if(|p, _| p.parent().is_some_and(|d| missing.contains(d))).collect()
    }

    /// Paths that are only an old spelling of another one. Most Macs ignore capitals in
    /// file names, so after `note.md` is renamed to `Note.md` both still open the file;
    /// the folder's own listing has just the real name.
    fn old_spellings(&self, fresh: &[Entry], dropped: &HashMap<PathBuf, Entry>) -> Vec<PathBuf> {
        let new = |p: &Path| !self.entries.contains_key(p) && !dropped.contains_key(p);
        let fold = |p: &Path| p.to_string_lossy().to_lowercase();
        let mut groups: HashMap<String, HashSet<&Path>> = HashMap::new();
        for e in fresh.iter().filter(|e| new(&e.path)) {
            groups.entry(fold(&e.path)).or_default().insert(&e.path);
        }
        if groups.is_empty() {
            return Vec::new();
        }
        for path in self.entries.keys().chain(fresh.iter().map(|e| &e.path)) {
            if let Some(group) = groups.get_mut(&fold(path)) {
                group.insert(path);
            }
        }
        let twice = groups.into_values().filter(|g| g.len() > 1).flatten();
        unlisted(&self.root, twice, |dir| {
            Some(std::fs::read_dir(dir).ok()?.flatten().map(|e| e.file_name()).collect())
        })
    }
}

/// Whether a folder on the way down from `root` to `path` is a symlink. `seen` keeps the
/// answers for the next path.
fn behind_symlink<'a>(root: &Path, path: &'a Path, seen: &mut HashMap<&'a Path, bool>) -> bool {
    path.ancestors().skip(1).take_while(|dir| *dir != root).any(|dir| {
        *seen.entry(dir).or_insert_with(|| std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_symlink()))
    })
}

/// Those of `paths` with a name on the way down from `root` that its folder doesn't
/// list. A folder that can't be listed settles nothing.
fn unlisted<'a>(
    root: &Path,
    paths: impl Iterator<Item = &'a Path>,
    list: impl Fn(&Path) -> Option<HashSet<OsString>>,
) -> Vec<PathBuf> {
    let mut seen: HashMap<PathBuf, Option<HashSet<OsString>>> = HashMap::new();
    let mut listed = |path: &Path| {
        path.ancestors().take_while(|p| *p != root).all(|p| {
            let (Some(dir), Some(name)) = (p.parent(), p.file_name()) else { return true };
            let names = seen.entry(dir.to_path_buf()).or_insert_with(|| list(dir));
            names.as_ref().is_none_or(|n| n.contains(name))
        })
    };
    paths.filter(|p| !listed(p)).map(Path::to_path_buf).collect()
}

/// Reads many files of `kind` in parallel, dropping any that fail.
fn parse_all(kind: SourceKind, root: &Path, paths: &[PathBuf]) -> Vec<Entry> {
    match kind {
        SourceKind::Obsidian | SourceKind::Auto => scan::parse_entries(paths),
        SourceKind::Folder => paths.par_iter().filter_map(|p| folder::stat_entry(p)).collect(),
        kind => paths.par_iter().filter_map(|p| formats::parse(kind, root, p)).collect(),
    }
}

/// Sets each note's size weight from its file size. Relies on every reader putting the
/// notes first, in path order, before any ghost.
fn apply_size_weights<'a>(graph: &mut Graph, entries: impl IntoIterator<Item = &'a Entry>) {
    let mut sorted: Vec<&Entry> = entries.into_iter().collect();
    sorted.sort_unstable_by(|a, b| a.path.as_os_str().cmp(b.path.as_os_str()));
    for (node, e) in graph.nodes.iter_mut().zip(sorted) {
        if !node.ghost {
            node.weight = Some(size_weight(e.size));
        }
    }
}

#[cfg(test)]
mod fuzz;
#[cfg(test)]
mod tests;
