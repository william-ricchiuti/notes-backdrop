//! Random changes on disk: after every batch, a vault kept current by `refresh_paths` must
//! give the graph a fresh scan gives.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::*;

/// xorshift64*: the same numbers on every machine.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 33) as usize % n
    }

    fn pick<'a, T: ?Sized>(&mut self, from: &[&'a T]) -> &'a T {
        from[self.below(from.len())]
    }
}

const DIRS: &[&str] = &["a", "B", "Private", ".trash", "node_modules", "caf\u{e9}", "x.md", "pages", "journals"];
const NAMES: &[&str] = &["one", "Two", "secret", "deep", "Plan", "caf\u{e9}", "x", "2024_01_02"];

fn some_dir(r: &mut Rng) -> PathBuf {
    (0..r.below(4)).map(|_| r.pick(DIRS)).collect()
}

fn some_file(r: &mut Rng) -> PathBuf {
    let name = match r.below(12) {
        0 => ".hidden.md".to_string(),
        1 => format!("{}.txt", r.pick(NAMES)),
        2 => format!("{}.org", r.pick(NAMES)),
        3 => "x".to_string(),
        _ => format!("{}.md", r.pick(NAMES)),
    };
    some_dir(r).join(name)
}

fn text(r: &mut Rng) -> String {
    let mut t = String::from("#tag\n");
    for _ in 0..r.below(5) {
        let name = r.pick(NAMES);
        match r.below(4) {
            0 => t += &format!("[[{}/{name}]]\n", r.pick(DIRS)),
            1 => t += &format!("[m]({name}.md)\n"),
            _ => t += &format!("[[{name}]]\n"),
        }
    }
    t
}

fn below(path: &Path, out: &mut BTreeSet<PathBuf>) {
    out.insert(path.to_path_buf());
    if path.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        fs::read_dir(path).unwrap().flatten().for_each(|e| below(&e.path(), out));
    }
}

/// One change under `root`; the paths an OS would report go into `events`. `terse`: a folder
/// that is moved or removed is reported by its own name only, as FSEvents may.
///
/// `gone`: the folders so reported in this batch. No file takes their name within it: only
/// that file would be reported, and looking for a folder's notes behind every new file isn't
/// worth its cost.
fn change(r: &mut Rng, root: &Path, terse: bool, gone: &mut BTreeSet<PathBuf>, events: &mut BTreeSet<PathBuf>) {
    let (file, dir) = (root.join(some_file(r)), root.join(some_dir(r)));
    // The OS names the real place, not the way there through a link.
    let linked = |p: &Path| p.ancestors().take_while(|p| *p != root).any(Path::is_symlink);
    if linked(&file) || linked(&dir) || gone.contains(&file) {
        return;
    }
    let report = |path: &Path, gone: &mut BTreeSet<PathBuf>, events: &mut BTreeSet<PathBuf>| {
        if terse {
            if path.is_dir() {
                gone.insert(path.to_path_buf());
            }
            events.insert(path.to_path_buf());
        } else {
            below(path, events);
        }
    };
    match r.below(10) {
        0..=4 => {
            // Folders made on the way are reported too.
            let made: Vec<PathBuf> = file.ancestors().skip(1).filter(|p| !p.exists()).map(Path::to_path_buf).collect();
            if fs::create_dir_all(file.parent().unwrap()).is_ok() && fs::write(&file, text(r)).is_ok() {
                events.extend(made);
                events.insert(file);
            }
        }
        5 => {
            if fs::remove_file(&file).is_ok() {
                events.insert(file);
            }
        }
        6 if dir != root && dir.is_dir() => {
            report(&dir, gone, events);
            fs::remove_dir_all(&dir).unwrap();
        }
        7 | 8 => {
            let (from, to) = if r.below(2) == 0 { (file, root.join(some_file(r))) } else { (dir, root.join(some_dir(r))) };
            if from == root || to == root || linked(&to) || gone.contains(&to) {
                return;
            }
            if !from.exists() || to.starts_with(&from) || from.starts_with(&to) || to.exists() || !to.parent().unwrap().is_dir() {
                return;
            }
            // Of a moved folder macOS may name only the new place.
            if terse && from.is_dir() && r.below(2) == 0 {
                gone.insert(from.clone());
            } else {
                report(&from, gone, events);
            }
            fs::rename(&from, &to).unwrap();
            report(&to, gone, events);
        }
        #[cfg(unix)]
        9 if !file.exists() && std::os::unix::fs::symlink(root.join("a"), &file).is_ok() => {
            events.insert(file);
        }
        _ => {}
    }
}

fn run(kind: SourceKind, seed: u64, batches: usize, cap: usize) {
    let mut r = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let ignore: &[&str] = r.pick(&[&[][..], &["Private"][..], &["private/", "secret", "a/x.md/*"][..], &["B/Two", "caf\u{e9}"][..]]);
    let opts = VaultOptions {
        kind,
        ignore_paths: ignore.iter().map(|s| s.to_string()).collect(),
        size_by_file: r.below(2) == 0,
        ..VaultOptions::default()
    };
    let mut guard = Guard::with_cap(cap);
    guard.max_visited = usize::MAX;
    let mut v = Vault::scan_with(root, opts.clone(), guard.clone());
    for batch in 0..batches {
        let before = v.graph();
        let (mut events, mut gone) = (BTreeSet::new(), BTreeSet::new());
        for _ in 0..1 + r.below(8) {
            let terse = r.below(2) == 0;
            change(&mut r, root, terse, &mut gone, &mut events);
        }
        let events: Vec<PathBuf> = events.into_iter().collect();
        let changed = v.refresh_paths(&events);
        let at = format!("{kind:?}, seed {seed}, batch {batch}, ignoring {ignore:?}, events {events:#?}");
        let (now, fresh) = (v.graph(), Vault::scan_with(root, opts.clone(), guard.clone()));
        if cap == usize::MAX / 8 {
            assert!(now == fresh.graph(), "{at}");
            assert!(v.hidden == fresh.hidden, "names {at}");
        } else {
            assert!(v.len() <= cap, "{} notes, {at}", v.len());
            assert!(!v.capped() || fresh.capped() || fresh.len() >= cap * 9 / 10, "capped for no reason, {at}");
            assert!(v.capped() || v.len() == fresh.len(), "{} notes, not {}, {at}", v.len(), fresh.len());
        }
        assert!(changed || now == before, "a change was not reported, {at}");
    }
}

fn seeds() -> u64 {
    std::env::var("VW_FUZZ").ok().and_then(|s| s.parse().ok()).unwrap_or(8)
}

#[test]
fn refreshing_matches_a_fresh_scan() {
    for kind in [SourceKind::Obsidian, SourceKind::Notes, SourceKind::Logseq, SourceKind::Folder] {
        (0..seeds()).into_par_iter().for_each(|seed| run(kind, seed, 40, usize::MAX / 8));
    }
}

#[test]
fn refreshing_keeps_to_the_cap() {
    for kind in [SourceKind::Notes, SourceKind::Folder] {
        (0..seeds()).into_par_iter().for_each(|seed| run(kind, seed, 40, 12));
    }
}
