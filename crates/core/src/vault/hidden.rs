//! The names of the notes `ignorePaths` hides, so that a visible note linking to one
//! doesn't bring its name back as an unresolved link. Only names are read, never the
//! notes themselves.

use std::fs;
use std::path::{Path, PathBuf};

use rustc_hash::FxHashSet as HashSet;

use super::formats::page_names;
use super::graph::Graph;
use super::guard::{Guard, is_dataless};
use super::kind::{SourceKind, note_stem};
use super::scan::{IgnoreList, fold, relative};

/// Every name a link can reach a hidden note by: each ending of its path ("sam",
/// "letters/sam", "private/letters/sam"), folded, with and without the extension.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HiddenNames {
    endings: HashSet<String>,
}

impl HiddenNames {
    /// Adds the files at or below `ignored` (paths the walk left out). Returns true when
    /// a name is new.
    pub fn add(&mut self, root: &Path, ignored: Vec<PathBuf>, kind: SourceKind, guard: &Guard) -> bool {
        let before = self.endings.len();
        // Files on their own (folder mode) have no links between them.
        if kind == SourceKind::Folder {
            return false;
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
                let skip = is_dataless(&meta)
                    || (kind.guarded() && path.parent().is_some_and(|parent| guard.skip_dir(parent, name, &path)));
                if !skip && let Ok(read) = fs::read_dir(&path) {
                    stack.extend(read.flatten().map(|e| e.path()));
                }
            } else if meta.is_file() {
                self.add_file(root, &path, name, kind);
            }
        }
        self.endings.len() != before
    }

    fn add_file(&mut self, root: &Path, path: &Path, name: &str, kind: SourceKind) {
        if kind == SourceKind::Logseq {
            self.endings.extend(page_names(note_stem(name)).iter().map(|n| fold(n)));
        }
        let Some(rel) = relative(root, path) else { return };
        let key = fold(&rel);
        // With the extension too: [[Budget.xlsx]] is a link like any other.
        for mut rest in [note_stem(&key), key.as_str()] {
            while self.endings.insert(rest.to_string())
                && let Some((_, tail)) = rest.split_once('/')
            {
                rest = tail;
            }
        }
    }

    /// Whether an unresolved link called `target` names a hidden note.
    fn hides(&self, root: &Path, target: &str, ignore: &IgnoreList) -> bool {
        let target = target.trim_start_matches(['.', '/']);
        // A path into an ignored folder names something hidden even when no note is there.
        self.endings.contains(&fold(target)) || (target.contains('/') && ignore.hides(root, &root.join(target)))
    }

    /// Takes the unresolved links that name a hidden note out of `graph`.
    pub fn remove_from(&self, graph: &mut Graph, root: &Path, patterns: &[String]) {
        if patterns.is_empty() {
            return;
        }
        let ignore = IgnoreList::new(root, patterns);
        let hidden: HashSet<String> =
            graph.nodes.iter().filter(|n| n.ghost && self.hides(root, &n.id, &ignore)).map(|n| n.id.clone()).collect();
        if !hidden.is_empty() {
            graph.nodes.retain(|n| !(n.ghost && hidden.contains(&n.id)));
            graph.links.retain(|l| !hidden.contains(&l.source) && !hidden.contains(&l.target));
        }
    }
}
