//! The names of the notes `ignorePaths` hides, so that a visible note linking to one
//! doesn't bring its name back as an unresolved link. Only names are read, never the
//! notes themselves.

use std::fs;
use std::path::{Path, PathBuf};

use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};

use super::formats::page_names;
use super::graph::Graph;
use super::guard::Guard;
use super::kind::{SourceKind, note_stem};
use super::names::{join, strip_dots};
use super::scan::{IgnoreList, fold, relative};

/// Every name a link can reach the file `key` (a folded path below the root) by: each
/// ending of its path ("sam", "letters/sam", "private/letters/sam"), folded, with and
/// without the extension.
fn names_of(key: &str, kind: SourceKind) -> HashSet<String> {
    let mut names = HashSet::default();
    if kind == SourceKind::Logseq {
        let file = key.rsplit('/').next().unwrap_or(key);
        names.extend(page_names(note_stem(file)).iter().map(|n| fold(n)));
    }
    // With the extension too: [[Budget.xlsx]] is a link like any other.
    for whole in [note_stem(key), key] {
        names.insert(whole.to_string());
        names.extend(whole.match_indices('/').map(|(i, _)| whole[i + 1..].to_string()));
    }
    names
}

/// The names of the hidden notes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HiddenNames {
    /// The hidden files by folded path below the root, so that two spellings are one file.
    files: HashMap<String, PathBuf>,
    /// How many of them each name leads to.
    names: HashMap<String, u32>,
    /// Names that came or went since the last [`changed`](Self::changed).
    touched: HashSet<String>,
}

impl HiddenNames {
    /// Adds the files at or below `ignored` (paths the walk left out).
    pub fn add(&mut self, root: &Path, ignored: Vec<PathBuf>, kind: SourceKind, guard: &Guard) {
        // Files on their own (folder mode) have no links between them.
        if kind == SourceKind::Folder {
            return;
        }
        let mut stack = ignored;
        let mut visited = 0usize;
        while let Some(path) = stack.pop() {
            visited += 1;
            if kind.guarded() && visited > guard.max_visited {
                break;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };
            if name.starts_with('.') {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(&path) else { continue };
            if meta.is_dir() {
                let skip = (guard.dataless)(&meta)
                    || (kind.guarded() && path.parent().is_some_and(|parent| guard.skip_dir(parent, name, &path)));
                if !skip && let Ok(read) = fs::read_dir(&path) {
                    stack.extend(read.flatten().map(|e| e.path()));
                }
            } else if (meta.is_file() || meta.is_symlink())
                && let Some(rel) = relative(root, &path)
            {
                // A symlink isn't followed, but its name is one a link can use.
                let key = fold(&rel);
                if self.files.insert(key.clone(), path).is_none() {
                    for name in names_of(&key, kind) {
                        let n = self.names.entry(name.clone()).or_default();
                        *n += 1;
                        if *n == 1 {
                            self.toggle(name);
                        }
                    }
                }
            }
        }
    }

    /// Forgets the files at or below any of `stale`, and with `sweep` those whose folder is
    /// gone (a moved folder may be reported by its new name only).
    pub fn forget(&mut self, root: &Path, stale: &std::collections::HashSet<&Path>, sweep: bool, kind: SourceKind) {
        if self.files.is_empty() || (stale.is_empty() && !sweep) {
            return;
        }
        let stale: HashSet<String> = stale.iter().filter_map(|p| relative(root, p)).map(|rel| fold(&rel)).collect();
        let folders: HashSet<&Path> =
            if sweep { self.files.values().filter_map(|p| p.parent()).collect() } else { HashSet::default() };
        let missing: HashSet<PathBuf> = folders.into_iter().filter(|d| !d.is_dir()).map(Path::to_path_buf).collect();
        let gone = |key: &str, path: &Path| {
            stale.contains(key)
                || key.match_indices('/').any(|(i, _)| stale.contains(&key[..i]))
                || path.parent().is_some_and(|d| missing.contains(d))
        };
        let gone: Vec<String> = self.files.iter().filter(|(k, p)| gone(k, p)).map(|(k, _)| k.clone()).collect();
        for key in gone {
            self.files.remove(&key);
            for name in names_of(&key, kind) {
                if let Some(n) = self.names.get_mut(&name) {
                    *n -= 1;
                    if *n == 0 {
                        self.names.remove(&name);
                        self.toggle(name);
                    }
                }
            }
        }
    }

    /// Notes that `name` came or went; back where it was, it is no change.
    fn toggle(&mut self, name: String) {
        if !self.touched.remove(&name) {
            self.touched.insert(name);
        }
    }

    /// Whether the set of names is another one than at the last call.
    pub fn changed(&mut self) -> bool {
        !std::mem::take(&mut self.touched).is_empty()
    }

    /// Whether an unresolved link called `target` names a hidden note.
    fn hides(&self, root: &Path, target: &str, ignore: &IgnoreList) -> bool {
        // "Diary#Monday" or "Diary|label", in a format that doesn't have those, still shows
        // the note's name.
        let name = target.split(['#', '|', '^']).next().unwrap_or(target).trim_end();
        [target, name].into_iter().any(|target| {
            let target = strip_dots(target);
            // "Work/../Private/x" is "Private/x".
            let target = join("", target).unwrap_or_else(|| target.to_string());
            // A path into an ignored folder, or a name on the list, is hidden even when no
            // note is there (yet).
            self.names.contains_key(&fold(&target)) || (!target.is_empty() && ignore.hides(root, &root.join(&target)))
        })
    }

    /// Takes the unresolved links that name a hidden note out of `graph`.
    pub fn remove_from(&self, graph: &mut Graph, root: &Path, ignore: &IgnoreList) {
        if ignore.is_empty() {
            return;
        }
        let hidden: HashSet<String> =
            graph.nodes.iter().filter(|n| n.ghost && self.hides(root, &n.id, ignore)).map(|n| n.id.clone()).collect();
        if !hidden.is_empty() {
            graph.nodes.retain(|n| !(n.ghost && hidden.contains(&n.id)));
            graph.links.retain(|l| !hidden.contains(&l.source) && !hidden.contains(&l.target));
        }
    }
}
