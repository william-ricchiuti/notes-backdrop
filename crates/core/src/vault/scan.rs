//! Finding and reading the vault's markdown files.
//!
//! Same rules as the web version's `collectMarkdownFiles` / `parseMarkdownEntry`: names
//! starting with "." are skipped at every level, `ignorePaths` entries match a whole
//! relative path, a path prefix, or any single folder name (in any case, and however the
//! slashes are written), only files ending in exactly ".md" count, and symlinks are not followed (Node's `Dirent` reports them as neither
//! file nor directory).

use std::borrow::Cow;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use rayon::prelude::*;
use unicode_normalization::{UnicodeNormalization, is_nfc};

use super::formats::{NoteExtra, page_name};
use super::formats::markdown::blank_code;
use super::guard::{Guard, real_home};
use super::kind::{SourceKind, note_stem};
use super::parse::{extract_tags, extract_wikilinks};

/// One parsed note.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub path: PathBuf,
    /// File name without the ".md" suffix.
    pub basename: String,
    /// Modification time in milliseconds since the epoch, like Node's `stat.mtimeMs`.
    pub mtime_ms: f64,
    pub tags: Vec<String>,
    pub wikilinks: Vec<String>,
    /// Bytes on disk, for `nodeSize: "fileSize"`.
    pub size: u64,
    /// What the other notes formats know beyond tags and wikilinks. `None` for Obsidian.
    pub extra: Option<Box<NoteExtra>>,
}

/// The path relative to the vault root, as a string with the platform separator,
/// or `None` when it is the root itself or outside it.
pub(crate) fn relative(root: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(root).ok()?;
    let rel = rel.to_str()?;
    if rel.is_empty() { None } else { Some(rel.to_string()) }
}

/// Composed accents, so that a typed "é" equals the "e" plus accent of a file name.
pub fn nfc(s: &str) -> Cow<'_, str> {
    if is_nfc(s) { Cow::Borrowed(s) } else { Cow::Owned(s.nfc().collect()) }
}

/// The form names are compared in: composed accents, lower case. macOS may store "é" as
/// "e" plus an accent while a typed one is a single character, and its disks ignore case.
/// Letter by letter, so that a name folds the same alone as inside a path:
/// `str::to_lowercase` writes a Greek capital sigma by what follows it.
pub fn fold(s: &str) -> String {
    if s.is_ascii() {
        return s.to_ascii_lowercase();
    }
    nfc(s).chars().flat_map(char::to_lowercase).map(|c| if c == '\u{3c2}' { '\u{3c3}' } else { c }).collect()
}

/// An `ignorePaths` entry in the form paths are compared in, however the folder was
/// written: "Private/", "/Private", "./Private", "Private/*", another case, or the full
/// path. Empty when nothing is left to compare.
fn ignore_pattern(root: &str, p: &str) -> String {
    // "~/Notes/Private": the full path as people shorten it.
    let p = match p.strip_prefix("~/").zip(real_home()) {
        Some((rest, home)) => fold(&home.join(rest).to_string_lossy()),
        None => fold(p),
    };
    let root = fold(root.trim_end_matches('/'));
    let p = match p.strip_prefix(&root) {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => rest,
        _ => &p,
    };
    let mut segs: Vec<&str> = p.split('/').filter(|s| !matches!(*s, "" | ".")).collect();
    while matches!(segs.last(), Some(&("*" | "**"))) {
        segs.pop();
    }
    while segs.first() == Some(&"**") {
        segs.remove(0);
    }
    segs.join("/")
}

/// `ignorePaths` for one vault, ready to compare: a walk asks about every file.
pub(crate) struct IgnoreList(Vec<String>);

impl IgnoreList {
    pub fn new(root: &Path, patterns: &[String]) -> IgnoreList {
        let root = root.to_str().unwrap_or("");
        // As typed too: a folder's name may really end in a space.
        let mut list: Vec<String> =
            patterns.iter().flat_map(|p| [p.trim(), p.as_str()]).map(|p| ignore_pattern(root, p)).collect();
        list.retain(|p| !p.trim().is_empty());
        list.sort_unstable();
        list.dedup();
        IgnoreList(list)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// True when a pattern equals the relative path, is a prefix folder of it, or equals
    /// any one of its segments; a note also answers to its name without the extension.
    /// Paths outside the vault count as ignored.
    pub fn hides(&self, root: &Path, path: &Path) -> bool {
        if self.0.is_empty() {
            return false;
        }
        let Some(rel) = relative(root, path) else { return true };
        let rel = fold(&rel);
        let stem = note_stem(&rel);
        // Logseq keeps the page a/b in the file a___b.md; the wallpaper and Logseq show a/b.
        let page = stem.rsplit('/').next().filter(|n| n.contains("___") || n.contains('%')).map(|n| fold(&page_name(n)));
        self.0.iter().any(|p| {
            rel == *p
                || page.as_ref() == Some(p)
                || stem == p
                || rel.strip_prefix(p).is_some_and(|rest| rest.starts_with('/'))
                || (!p.contains('/') && (rel.split('/').any(|seg| seg == p) || stem.rsplit('/').next() == Some(p.as_str())))
        })
    }
}

/// Whether `ignorePaths` leaves out this path; [`IgnoreList`] for a single question.
pub fn is_ignored(root: &Path, path: &Path, patterns: &[String]) -> bool {
    !patterns.is_empty() && IgnoreList::new(root, patterns).hides(root, path)
}

/// True when any segment of the path below the root starts with ".". The root itself
/// isn't hidden, whatever it is called.
pub fn has_hidden_segment(root: &Path, path: &Path) -> bool {
    match relative(root, path) {
        None => path != root,
        Some(rel) => rel.split(std::path::MAIN_SEPARATOR).any(|seg| seg.starts_with('.')),
    }
}

pub fn is_markdown(path: &Path) -> bool {
    path.to_str().is_some_and(|p| p.ends_with(".md"))
}

/// All markdown files under `dir` (which is the root or a folder inside it).
fn collect_markdown_files(root: &Path, dir: &Path, patterns: &[String]) -> Walk {
    let mut walk = Walk::default();
    let ignore = IgnoreList::new(root, patterns);
    let mut stack = vec![dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(read) = fs::read_dir(&dir) else { continue };
        for entry in read.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if name.starts_with('.') {
                continue;
            }
            let path = entry.path();
            if ignore.hides(root, &path) {
                walk.ignored.push(path);
                continue;
            }
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                stack.push(path);
            } else if kind.is_file() && name.ends_with(".md") {
                walk.files.push(path);
            }
        }
    }
    walk
}

/// A note's text, without the byte order mark some editors put first: it would hide the
/// `---` that starts the properties.
pub(crate) fn decode(bytes: &[u8]) -> Cow<'_, str> {
    String::from_utf8_lossy(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes))
}

/// Notes in an Obsidian vault are read only up to this size: far more than any note, but a
/// runaway file named .md must not fill the memory.
const MAX_OBSIDIAN_BYTES: u64 = 16 * 1024 * 1024;

/// Up to `max` bytes of a file. An error for anything else: reading a pipe never ends.
pub(crate) fn read_up_to(path: &Path, max: u64) -> io::Result<(fs::Metadata, Vec<u8>)> {
    let meta = fs::metadata(path)?;
    if !meta.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a file"));
    }
    let mut bytes = Vec::with_capacity(meta.len().min(max) as usize);
    fs::File::open(path)?.take(max).read_to_end(&mut bytes)?;
    Ok((meta, bytes))
}

/// [`read_up_to`] for a note, saying why one is left out.
pub(crate) fn read_note_bytes(path: &Path, max: u64) -> Option<(fs::Metadata, Vec<u8>)> {
    read_up_to(path, max)
        .inspect_err(|e| {
            if e.kind() != io::ErrorKind::NotFound {
                eprintln!("note: skipped {} ({e})", path.display());
            }
        })
        .ok()
}

/// Reads and parses one note. `None` when it vanished or can't be read.
pub fn parse_entry(path: &Path) -> Option<Entry> {
    let (meta, bytes) = read_note_bytes(path, MAX_OBSIDIAN_BYTES)?;
    let content = decode(&bytes);
    let content = blank_code(&content);
    let name = path.file_name()?.to_str()?;
    let mtime_ms = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0.0, |d| d.as_secs() as f64 * 1000.0 + f64::from(d.subsec_nanos()) / 1e6);
    Some(Entry {
        path: path.to_path_buf(),
        basename: name.strip_suffix(".md").unwrap_or(name).to_string(),
        mtime_ms,
        tags: extract_tags(&content),
        wikilinks: extract_wikilinks(&content),
        size: meta.len(),
        extra: None,
    })
}

/// Parses many files in parallel, dropping any that fail.
pub fn parse_entries(paths: &[PathBuf]) -> Vec<Entry> {
    paths.par_iter().filter_map(|p| parse_entry(p)).collect()
}

/// The files a walk found.
#[derive(Debug, Default)]
pub struct Walk {
    pub files: Vec<PathBuf>,
    /// The walk stopped at the guard's cap; there are more files than `files`.
    pub capped: bool,
    /// Files and folders left out because of `ignorePaths`. Folders are not entered.
    pub ignored: Vec<PathBuf>,
}

/// The files of `kind` under `dir` (the root or a folder inside it). Obsidian walks
/// exactly as [`collect_markdown_files`]. Every other kind walks breadth first, in
/// name order (so a capped walk keeps the same files every time), with the guard's
/// skips, without entering or reading iCloud placeholders, and stops at the cap.
/// `already` is how many files the vault holds outside `dir`, counted against the cap.
pub fn collect_files(root: &Path, dir: &Path, patterns: &[String], kind: SourceKind, guard: &Guard, already: usize) -> Walk {
    if !kind.guarded() {
        return collect_markdown_files(root, dir, patterns);
    }
    let mut walk = Walk::default();
    let ignore = IgnoreList::new(root, patterns);
    let mut visited = 0usize;
    let mut queue = std::collections::VecDeque::from([dir.to_path_buf()]);
    while let Some(dir) = queue.pop_front() {
        let Ok(read) = fs::read_dir(&dir) else { continue };
        let mut names: Vec<(String, PathBuf)> = read
            .flatten()
            .filter_map(|e| Some((e.file_name().to_str()?.to_string(), e.path())))
            .collect();
        names.sort_unstable();
        for (name, path) in names {
            visited += 1;
            if visited > guard.max_visited {
                walk.capped = true;
                return walk;
            }
            if name.starts_with('.') {
                continue;
            }
            if ignore.hides(root, &path) {
                walk.ignored.push(path);
                continue;
            }
            // lstat: symlinks are never followed, and nothing is downloaded.
            let Ok(meta) = fs::symlink_metadata(&path) else { continue };
            if (guard.dataless)(&meta) {
                continue;
            }
            if meta.is_dir() {
                if !guard.skip_dir(&dir, &name, &path) {
                    queue.push_back(path);
                }
            } else if meta.is_file() && kind.wants_name(&name) {
                if already + walk.files.len() >= guard.max_files {
                    walk.capped = true;
                    return walk;
                }
                walk.files.push(path);
            }
        }
    }
    walk
}

/// Whether a path inside a guarded vault is skipped by the guard: any folder on the
/// way down that the walk would not enter.
pub fn guard_skips(root: &Path, path: &Path, guard: &Guard) -> bool {
    let Ok(rel) = path.strip_prefix(root) else { return true };
    let mut parent = root.to_path_buf();
    let mut comps = rel.components().peekable();
    while let Some(c) = comps.next() {
        let here = parent.join(c);
        // The last component is the file itself (or the folder an event named).
        let is_last = comps.peek().is_none();
        if let Some(name) = c.as_os_str().to_str()
            && (!is_last || here.is_dir())
            && guard.skip_dir(&parent, name, &here)
        {
            return true;
        }
        parent = here;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignored_however_it_is_written() {
        let root = Path::new("/v/My Vault");
        let hides = |pattern: &str, rel: &str| is_ignored(root, &root.join(rel), &[pattern.to_string()]);
        for p in [
            "Private", "Private/", "/Private", "/Private/", "./Private", "private", "PRIVATE/", "Private/*", "Private/**",
            "**/Private", " Private ", "Private//", "/v/My Vault/Private", "/v/My Vault/Private/", "/V/my vault/private",
            "Private/Diary", "Private/Diary.md", "private/diary", "Diary", "Diary.md",
        ] {
            assert!(hides(p, "Private/Diary.md"), "{p}");
            assert!(!hides(p, "Public/Other.md"), "{p}");
        }
        // A folder name counts at any depth, a path only from the root.
        assert!(hides("Private/", "Work/Private/x.md"));
        assert!(!hides("Private/x", "Work/Private/x.md"));
        // Part of a name is not the name.
        assert!(!hides("Private", "Private notes/x.md") && !hides("Private/Di", "Private/Diary.md"));
        // Composed or decomposed accents.
        assert!(hides("Caf\u{e9}", "Cafe\u{301}/x.md") && hides("Cafe\u{301}/", "CAF\u{c9}/x.md"));
        // A name that ends in a space, typed or pasted with it.
        assert!(hides("Private ", "Private /x.md") && hides("/v/My Vault/Private ", "Private /x.md"));
        // Greek capitals, whose last sigma has a small letter of its own.
        for p in ["\u{39f}\u{394}\u{39f}\u{3a3}", "\u{3bf}\u{3b4}\u{3bf}\u{3c2}"] {
            for rel in ["\u{39f}\u{394}\u{39f}\u{3a3}.md", "\u{39f}\u{394}\u{39f}\u{3a3}/x.md", "a/\u{3bf}\u{3b4}\u{3bf}\u{3c2}.md"] {
                assert!(hides(p, rel), "{p} {rel}");
            }
        }
        // A Logseq page by the name it shows.
        assert!(hides("Private/Diary", "pages/Private___Diary.md") && hides("private/diary/", "pages/Private%2FDiary.md"));
        assert!(!hides("Private/Diary", "pages/Private___Diary___x.md"));
        // Nothing left to compare hides nothing.
        for p in ["", " ", "/", "./", "*", "**", "/v/My Vault", "/v/My Vault/"] {
            assert!(!hides(p, "Private/Diary.md"), "{p:?}");
        }
        let vault = real_home().unwrap().join("Notes");
        assert!(is_ignored(&vault, &vault.join("Private/x.md"), &["~/Notes/Private".to_string()]));
        assert!(is_ignored(root, Path::new("/elsewhere/x.md"), &["Private".to_string()]));
        assert!(!is_ignored(root, Path::new("/elsewhere/x.md"), &[]));
    }

    fn parse(text: &str) -> Entry {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("n.md"), text).unwrap();
        parse_entry(&d.path().join("n.md")).unwrap()
    }

    #[test]
    fn code_is_neither_links_nor_tags() {
        let e = parse(
            "#first `[[wikilinks]] #no`\n```bash\n[[ -f x ]]\n #define A\n```\n- ```c\n  #include <x>\n  ```\n[[After]] #last",
        );
        assert_eq!(e.wikilinks, ["After"]);
        assert_eq!(e.tags, ["first", "last"]);
    }

    #[test]
    fn hidden_segments() {
        let root = Path::new("/v");
        assert!(has_hidden_segment(root, Path::new("/v/.git/x.md")) && has_hidden_segment(root, Path::new("/v/a/.x.md")));
        assert!(!has_hidden_segment(root, Path::new("/v/a/x.y.md")));
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_are_not_followed() {
        let d = tempfile::tempdir().unwrap();
        let (root, outside) = (d.path().join("vault"), d.path().join("outside"));
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(root.join("a.md"), "x").unwrap();
        fs::write(outside.join("b.md"), "x").unwrap();
        std::os::unix::fs::symlink(&outside, root.join("folder")).unwrap();
        std::os::unix::fs::symlink(outside.join("b.md"), root.join("b.md")).unwrap();
        std::os::unix::fs::symlink(&root, root.join("loop")).unwrap();
        for kind in [SourceKind::Obsidian, SourceKind::Notes] {
            let walk = collect_files(&root, &root, &[], kind, &Guard::default(), 0);
            assert_eq!(walk.files, [root.join("a.md")], "{kind:?}");
        }
    }
}
