//! Which note a written link leads to, by Obsidian's rules: one note, never all that
//! share the name.

use std::borrow::Cow;
use std::cell::RefCell;

use rustc_hash::FxHashMap as HashMap;

use super::scan::{fold, nfc};

/// Lookups from names and paths to note indices. Folded (lower case, composed accents)
/// unless said otherwise.
#[derive(Default)]
pub(super) struct NameIndex<'a> {
    /// File names without the extension, exact case, composed accents.
    exact: HashMap<Cow<'a, str>, Vec<u32>>,
    /// The same in any case, and other names given with [`add_name`](Self::add_name).
    pub lower: HashMap<String, Vec<u32>>,
    /// Root-relative, "/"-separated paths without the extension.
    pub path: HashMap<String, u32>,
    /// Each note's own path, by index.
    rels: Vec<String>,
    /// Answers already found for the end of a path, so that many links to one of many
    /// notes with the same name stay cheap.
    ends: RefCell<HashMap<String, Option<u32>>>,
}

impl<'a> NameIndex<'a> {
    pub fn with_capacity(n: usize) -> NameIndex<'a> {
        NameIndex {
            exact: HashMap::with_capacity_and_hasher(n, Default::default()),
            lower: HashMap::with_capacity_and_hasher(n, Default::default()),
            path: HashMap::with_capacity_and_hasher(n, Default::default()),
            rels: Vec::with_capacity(n),
            ends: RefCell::default(),
        }
    }

    /// Adds the next note, by its name and its path without the extension.
    pub fn add(&mut self, name: &'a str, rel: &str) {
        let i = self.rels.len() as u32;
        self.exact.entry(nfc(name)).or_default().push(i);
        self.lower.entry(fold(name)).or_default().push(i);
        let rel = fold(rel);
        self.path.entry(rel.clone()).or_insert(i);
        self.rels.push(rel);
    }

    /// Another name note `i` answers to.
    pub fn add_name(&mut self, name: &str, i: u32) {
        let v = self.lower.entry(fold(name)).or_default();
        if !v.contains(&i) {
            v.push(i);
        }
    }

    /// Puts the note to prefer first among those sharing a name: the shortest path, then
    /// path order, as the web version does (Obsidian's own order for ties isn't documented).
    /// Call once, after the last note.
    pub fn sort(&mut self) {
        let rels = &self.rels;
        let rank = |&i: &u32| (rels[i as usize].chars().count(), i);
        for v in self.exact.values_mut().chain(self.lower.values_mut()).filter(|v| v.len() > 1) {
            v.sort_by_key(rank);
        }
    }

    fn folder(&self, i: u32) -> &str {
        let rel = &self.rels[i as usize];
        rel.rfind('/').map_or("", |at| &rel[..at])
    }

    /// The note called `name` in the same folder as `source`.
    fn beside(&self, name: &str, source: u32) -> Option<u32> {
        self.path.get(&join(self.folder(source), &fold(name))?).copied()
    }

    /// One of `found`, the notes called `name`: the one beside `source`, else the first.
    fn pick(&self, found: &[u32], name: &str, source: u32) -> Option<u32> {
        match found {
            [] => None,
            [only] => Some(*only),
            [first, ..] => self.beside(name, source).or(Some(*first)),
        }
    }

    /// The note `target` leads to when written in note `source`. A target with a folder is
    /// looked up as a path from the root, then from the note's own folder (first, when it
    /// starts with ./ or ../), then as the end of a path: [[A/Note]] finds
    /// Projects/A/Note. Only then, like a bare name, by its last part: as written first,
    /// then in any case.
    pub fn resolve(&self, target: &str, source: u32) -> Option<u32> {
        let target = nfc(target);
        let target = target.as_ref();
        if let Some(v) = self.exact.get(target) {
            return self.pick(v, target, source);
        }
        if let Some((_, last)) = target.rsplit_once('/') {
            let lower = fold(target);
            let from_root = strip_dots(&lower);
            let root = || self.path.get(from_root).copied();
            let own = || self.path.get(&join(self.folder(source), &lower)?).copied();
            let relative = lower.starts_with("./") || lower.starts_with("../");
            let by_path = if relative { own().or_else(root) } else { root().or_else(own) };
            if let Some(i) = by_path.or_else(|| self.by_end(from_root, last, source)) {
                return Some(i);
            }
            if let Some(v) = self.exact.get(last).or_else(|| self.lower.get(&fold(last))) {
                return self.pick(v, last, source);
            }
        }
        self.pick(self.lower.get(&fold(target))?, target, source)
    }

    /// The note whose path ends in `end` (folded), whose last part is `last`.
    fn by_end(&self, end: &str, last: &str, source: u32) -> Option<u32> {
        let ends = |i: u32| self.rels[i as usize].strip_suffix(end).is_some_and(|head| head.ends_with('/'));
        let known = self.ends.borrow().get(end).copied();
        let first = known.unwrap_or_else(|| {
            let found = self.lower.get(&fold(last)).and_then(|v| v.iter().copied().find(|&i| ends(i)));
            self.ends.borrow_mut().insert(end.to_string(), found);
            found
        })?;
        Some(self.beside(last, source).filter(|&i| ends(i)).unwrap_or(first))
    }
}

/// `target` seen from the folder `dir`. `None` when it leaves the root.
pub(super) fn join(dir: &str, target: &str) -> Option<String> {
    let mut parts: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();
    for seg in target.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    Some(parts.join("/"))
}

/// A target without any leading "/", "./" or "../".
pub(super) fn strip_dots(target: &str) -> &str {
    let mut rest = target;
    while let Some(r) = ["/", "./", "../"].iter().find_map(|p| rest.strip_prefix(p)) {
        rest = r;
    }
    rest
}
