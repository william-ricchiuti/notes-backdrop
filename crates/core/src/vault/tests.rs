//! Folder mode and the guardrails, end to end through `Vault`.

use std::fs;
use std::path::Path;

use super::*;

fn write(root: &Path, rel: &str, bytes: usize) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, vec![b'x'; bytes]).unwrap();
}

fn opts(kind: SourceKind) -> VaultOptions {
    VaultOptions { kind, ..VaultOptions::default() }
}

fn ids(g: &Graph) -> Vec<&str> {
    let mut v: Vec<&str> = g.nodes.iter().map(|n| n.id.as_str()).collect();
    v.sort_unstable();
    v
}

/// A small tree with things the guard must skip.
fn tree(root: &Path) {
    write(root, "readme.md", 10);
    write(root, "src/main.rs", 100);
    write(root, "src/lib/util.rs", 100);
    write(root, "photos/a.jpg", 5000);
    write(root, ".git/HEAD", 10);
    write(root, "node_modules/pkg/index.js", 10);
    write(root, "target/debug/app", 10);
    write(root, "src/__pycache__/x.pyc", 10);
    write(root, ".hidden/secret.txt", 10);
}

#[test]
fn folder_mode_reads_every_file_but_skips_build_dirs_and_hidden() {
    let d = tempfile::tempdir().unwrap();
    tree(d.path());
    let v = Vault::scan(d.path(), opts(SourceKind::Folder));
    assert_eq!(v.kind(), SourceKind::Folder);
    assert_eq!(v.len(), 4);
    let g = v.graph();
    assert_eq!(ids(&g), ["/", "photos", "photos/a.jpg", "readme.md", "src", "src/lib", "src/lib/util.rs", "src/main.rs"]);
    // A tree: every node but the root has exactly one parent link.
    assert_eq!(g.links.len(), g.nodes.len() - 1);
    assert!(!g.capped);
    assert!(g.nodes.iter().all(|n| n.weight.is_none()));
}

#[test]
fn auto_detects_a_plain_tree_as_a_folder() {
    let d = tempfile::tempdir().unwrap();
    tree(d.path());
    let v = Vault::scan(d.path(), VaultOptions { kind: SourceKind::Auto, ..VaultOptions::default() });
    assert_eq!(v.kind(), SourceKind::Folder);
    assert_eq!(v.reason(), "notes without links");
}

#[test]
fn obsidian_kind_is_not_guarded() {
    // An Obsidian vault reads exactly as before: notes in a "build" folder still count.
    let d = tempfile::tempdir().unwrap();
    write(d.path(), "build/Note.md", 5);
    write(d.path(), "node_modules/Other.md", 5);
    assert_eq!(Vault::scan(d.path(), VaultOptions::default()).len(), 2);
    assert_eq!(Vault::scan(d.path(), opts(SourceKind::Notes)).len(), 0);
}

#[test]
fn the_cap_stops_the_walk_and_marks_the_graph() {
    let d = tempfile::tempdir().unwrap();
    for i in 0..30 {
        write(d.path(), &format!("d{}/f{i:02}.txt", i % 3), 1);
    }
    let v = Vault::scan_with(d.path(), opts(SourceKind::Folder), Guard::with_cap(10));
    assert_eq!(v.len(), 10);
    assert!(v.capped());
    let g = v.graph();
    assert!(g.capped);
    // Deterministic: the same files every time (breadth first, by name).
    let again = Vault::scan_with(d.path(), opts(SourceKind::Folder), Guard::with_cap(10));
    let mut a: Vec<_> = v.paths().collect();
    let mut b: Vec<_> = again.paths().collect();
    a.sort();
    b.sort();
    assert_eq!(a, b);
    // Under the cap: not capped.
    assert!(!Vault::scan_with(d.path(), opts(SourceKind::Folder), Guard::with_cap(30)).capped());
}

#[test]
fn the_visit_limit_ends_a_walk_with_few_matches() {
    // Many files, none of them notes: the notes walk gives up after max_visited.
    let d = tempfile::tempdir().unwrap();
    for i in 0..50 {
        write(d.path(), &format!("f{i:02}.bin"), 1);
    }
    let v = Vault::scan_with(d.path(), opts(SourceKind::Notes), Guard::with_cap(5));
    assert_eq!(v.len(), 0);
    assert!(v.capped());
}

#[test]
fn refresh_respects_the_cap_and_the_skips() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    for i in 0..3 {
        write(root, &format!("f{i}.txt"), 1);
    }
    let mut v = Vault::scan_with(root, opts(SourceKind::Folder), Guard::with_cap(4));
    assert_eq!(v.len(), 3);
    write(root, "node_modules/x.js", 1);
    assert!(!v.refresh_paths(&[root.join("node_modules/x.js")]));
    assert!(!v.refresh_paths(&[root.join("node_modules")]));
    write(root, "new.txt", 1);
    assert!(v.refresh_paths(&[root.join("new.txt")]));
    assert_eq!(v.len(), 4);
    assert!(!v.capped());
    write(root, "one-too-many.txt", 1);
    assert!(v.refresh_paths(&[root.join("one-too-many.txt")]));
    assert_eq!(v.len(), 4);
    assert!(v.capped() && v.graph().capped);
    // A new folder past the cap is left out too.
    write(root, "more/a.txt", 1);
    v.refresh_paths(&[root.join("more")]);
    assert_eq!(v.len(), 4);
    // Deleting is always seen.
    fs::remove_file(root.join("f0.txt")).unwrap();
    assert!(v.refresh_paths(&[root.join("f0.txt")]));
    assert_eq!(v.len(), 3);
}

#[test]
fn file_size_weights_notes_and_files() {
    let d = tempfile::tempdir().unwrap();
    write(d.path(), "small.md", 10);
    write(d.path(), "big.md", 4 * 1024 * 1024);
    write(d.path(), "small.md.txt", 1);
    let o = VaultOptions { size_by_file: true, ..VaultOptions::default() };
    let g = Vault::scan(d.path(), o).graph();
    let w = |id: &str| g.nodes.iter().find(|n| n.id == id).unwrap().weight.unwrap();
    assert!(w("big") > 25.0 && w("small") < 1.0, "{} {}", w("big"), w("small"));
    // Off by default: Obsidian output is unchanged.
    assert!(Vault::scan(d.path(), VaultOptions::default()).graph().nodes.iter().all(|n| n.weight.is_none()));
    let f = Vault::scan(d.path(), VaultOptions { kind: SourceKind::Folder, size_by_file: true, ..VaultOptions::default() });
    let g = f.graph();
    assert!(g.nodes.iter().all(|n| n.weight.is_some()));
}

#[test]
fn size_weight_curve() {
    assert!(size_weight(0) == 0.0);
    assert!((size_weight(1024 * 1024) - 25.0).abs() < 0.1);
    assert!((size_weight(1 << 30) - 100.0).abs() < 0.1);
}

fn note(root: &Path, rel: &str, text: &str) {
    write(root, rel, 0);
    fs::write(root.join(rel), text).unwrap();
}

fn hiding(kind: SourceKind, pattern: &str) -> VaultOptions {
    VaultOptions { ignore_paths: vec![pattern.to_string()], ..opts(kind) }
}

#[test]
fn links_to_hidden_notes_leave_no_name_behind() {
    let text = "[[Divorce lawyer]] [[private/therapy 2026]] [[Private/Not written yet]] [[/Private/Sub/Deep]] [[Budget.xlsx]] [[Open question]]";
    for kind in [SourceKind::Obsidian, SourceKind::Notes] {
        let d = tempfile::tempdir().unwrap();
        note(d.path(), "Daily.md", text);
        note(d.path(), "Private/Divorce lawyer.md", "x");
        note(d.path(), "Private/Therapy 2026.md", "x");
        note(d.path(), "Private/Sub/Deep.md", "x");
        note(d.path(), "Private/Budget.xlsx", "x");
        let g = Vault::scan(d.path(), hiding(kind, "Private/")).graph();
        assert_eq!(ids(&g), ["Daily", "Open question"], "{kind:?}");
        assert_eq!(g.links.len(), 1);
        // Without the pattern they are ordinary notes.
        assert_eq!(Vault::scan(d.path(), opts(kind)).graph().nodes.len(), 7);
    }
    let d = tempfile::tempdir().unwrap();
    note(d.path(), "pages/Work.md", "- [[Family/Secret]] [[Jan 31st, 2024]] [[Later]]");
    note(d.path(), "pages/Family___Secret.md", "x");
    note(d.path(), "journals/2024_01_31.md", "x");
    let o = VaultOptions { ignore_paths: vec!["journals".into(), "Family___Secret".into()], ..opts(SourceKind::Logseq) };
    assert_eq!(ids(&Vault::scan(d.path(), o).graph()), ["Later", "Work"]);
    let d = tempfile::tempdir().unwrap();
    note(d.path(), "dendron.yml", "");
    note(d.path(), "work.md", "[[secret.plan]] [[later]]");
    note(d.path(), "secret.plan.md", "x");
    let g = Vault::scan(d.path(), hiding(SourceKind::Dendron, "secret.plan.md")).graph();
    assert_eq!(ids(&g), ["later", "work"]);
}

#[test]
fn a_hidden_note_made_after_the_link_is_noticed() {
    let d = tempfile::tempdir().unwrap();
    let r = d.path();
    note(r, "Daily.md", "[[Divorce lawyer]] [[Other]]");
    let mut v = Vault::scan(r, hiding(SourceKind::Obsidian, "Private"));
    assert_eq!(ids(&v.graph()), ["Daily", "Divorce lawyer", "Other"]);
    note(r, "Private/Divorce lawyer.md", "x");
    assert!(v.refresh_paths(&[r.join("Private/Divorce lawyer.md")]));
    assert_eq!(ids(&v.graph()), ["Daily", "Other"]);
    // Editing it again changes nothing on screen.
    assert!(!v.refresh_paths(&[r.join("Private/Divorce lawyer.md")]));
    // The same inside a folder that is moved in.
    note(r, "New/Private/Other.md", "x");
    assert!(v.refresh_paths(&[r.join("New")]));
    assert_eq!(ids(&v.graph()), ["Daily"]);
}

#[test]
fn a_tag_is_one_tag_in_any_case() {
    for kind in [SourceKind::Obsidian, SourceKind::Notes] {
        let d = tempfile::tempdir().unwrap();
        note(d.path(), "a.md", "#Project #x");
        note(d.path(), "b.md", "#project");
        note(d.path(), "c.md", "#other #PROJECT");
        let g = Vault::scan(d.path(), opts(kind)).graph();
        assert_eq!(g.discovered_tags.into_iter().collect::<Vec<_>>(), [("Project".into(), 3), ("other".into(), 1), ("x".into(), 1)]);
        assert_eq!(g.nodes[1].tag.as_deref(), Some("Project"));
        assert_eq!(g.nodes[2].tags.as_deref(), Some(&["other".to_string(), "Project".to_string()][..]));
    }
}

#[test]
fn a_byte_order_mark_does_not_hide_the_properties() {
    for kind in [SourceKind::Obsidian, SourceKind::Notes] {
        let d = tempfile::tempdir().unwrap();
        note(d.path(), "a.md", "\u{feff}---\ntags: [one]\n---\n[[b]]");
        let g = Vault::scan(d.path(), opts(kind)).graph();
        assert_eq!(g.nodes[0].tag.as_deref(), Some("one"), "{kind:?}");
        assert_eq!(ids(&g), ["a", "b"]);
    }
}

#[test]
fn a_drawing_is_linked_when_its_note_exists() {
    for kind in [SourceKind::Obsidian, SourceKind::Notes] {
        let d = tempfile::tempdir().unwrap();
        note(d.path(), "Map.excalidraw.md", "x");
        note(d.path(), "X.md", "![[Map.excalidraw]] [[Gone.excalidraw]]");
        let g = Vault::scan(d.path(), opts(kind)).graph();
        assert_eq!(ids(&g), ["Map.excalidraw", "X"], "{kind:?}");
        assert_eq!(g.links.len(), 1);
    }
}

#[test]
fn accented_names_match_however_they_are_stored() {
    for kind in [SourceKind::Obsidian, SourceKind::Notes] {
        let d = tempfile::tempdir().unwrap();
        note(d.path(), "Cafe\u{301}.md", "x");
        note(d.path(), "E\u{301}te\u{301}/Plan.md", "x");
        note(d.path(), "X.md", "[[Caf\u{e9}]] [[caf\u{e9}]] [[\u{e9}t\u{e9}/plan]] [[Gar\u{e7}on]] [[Garc\u{327}on]]");
        let g = Vault::scan(d.path(), opts(kind)).graph();
        // Names stay as they are stored; a missing note is one dot in either form.
        assert_eq!(ids(&g), ["Cafe\u{301}", "Gar\u{e7}on", "Plan", "X"], "{kind:?}");
        assert_eq!(g.links.len(), 3);
    }
}

#[test]
fn a_link_leads_to_one_note() {
    // The web version's table (test/links.test.js): the link, the note holding it, and the
    // Index it must reach.
    let rows = [
        ("[[Projects/A/Index]]", "X.md", "Projects/A/Index"),
        ("[[A/Index]]", "X.md", "Projects/A/Index"),
        ("[[a/index]]", "X.md", "Projects/A/Index"),
        ("[[/Projects/B/Index]]", "X.md", "Projects/B/Index"),
        ("[[../A/Index]]", "Projects/B/X.md", "Projects/A/Index"),
        ("[[./Index]]", "Projects/B/X.md", "Projects/B/Index"),
        ("[[../../Index]]", "Projects/B/X.md", "./Index"),
        ("[[A/Index]]", "Projects/X.md", "Projects/A/Index"),
        ("[[Index]]", "Projects/B/X.md", "Projects/B/Index"),
        ("[[index]]", "Projects/B/X.md", "Projects/B/Index"),
        ("[[Index]]", "Other/X.md", "./Index"),
        ("[[Nowhere/Index]]", "Other/X.md", "./Index"),
    ];
    for kind in [SourceKind::Obsidian, SourceKind::Notes] {
        for (link, holder, expected) in rows {
            let d = tempfile::tempdir().unwrap();
            for rel in ["Index.md", "Projects/A/Index.md", "Projects/B/Index.md"] {
                note(d.path(), rel, "x");
            }
            note(d.path(), holder, link);
            let g = Vault::scan(d.path(), opts(kind)).graph();
            let to: Vec<_> = g.links.iter().map(|l| (l.source.as_str(), l.target.as_str())).collect();
            assert_eq!(to, [("X", expected)], "{link} in {holder}, {kind:?}");
        }
        let d = tempfile::tempdir().unwrap();
        note(d.path(), "P/X.md", "[[../Missing]] [[Missing]] [[Missing]]");
        let g = Vault::scan(d.path(), opts(kind)).graph();
        assert_eq!(ids(&g), ["Missing", "X"], "an unresolved link is shown by its name only");
        assert_eq!(g.links.len(), 1);
    }
}

#[test]
fn many_notes_of_one_name_stay_cheap() {
    // 3,000 folders with an Index, each linked from a note by name and by path.
    let entry = |rel: String, links: Vec<String>| Entry {
        path: Path::new("/v").join(&rel),
        basename: rel.rsplit('/').next().unwrap().trim_end_matches(".md").to_string(),
        mtime_ms: 1.0,
        tags: Vec::new(),
        wikilinks: links,
        size: 1,
        extra: None,
    };
    let mut entries = Vec::new();
    for i in 0..3000 {
        entries.push(entry(format!("a/p{i}/Index.md"), vec![]));
        entries.push(entry(format!("a/p{i}/n{i}.md"), vec!["Index".into(), "p7/Index".into(), "gone/Index".into()]));
    }
    let started = std::time::Instant::now();
    let g = materialize(&entries, Path::new("/v"), &GraphOptions::default());
    // Its own Index (found twice), and the one in p7.
    assert_eq!(g.links.len(), 2 * 3000 - 1);
    assert!(started.elapsed().as_secs_f64() < 20.0, "{:?}", started.elapsed());
}

#[test]
fn an_event_on_the_root_itself_keeps_the_notes() {
    let d = tempfile::tempdir().unwrap();
    for n in ["a.md", "b.md", "sub/c.md"] {
        write(d.path(), n, 1);
    }
    let root = d.path().to_path_buf();
    for o in [VaultOptions::default(), VaultOptions { ignore_paths: vec!["private".into()], ..VaultOptions::default() }, opts(SourceKind::Folder)] {
        let mut v = Vault::scan(&root, o);
        assert!(!v.refresh_paths(std::slice::from_ref(&root)));
        assert_eq!(v.len(), 3);
        write(&root, "sub/d.md", 1);
        assert!(v.refresh_paths(std::slice::from_ref(&root)), "it is read again");
        assert_eq!(v.len(), 4);
        fs::remove_file(root.join("sub/d.md")).unwrap();
    }
}

#[test]
fn a_rescan_of_a_missing_folder_keeps_the_notes() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("vault");
    write(&root, "a.md", 1);
    let mut v = Vault::scan(&root, VaultOptions::default());
    fs::rename(&root, d.path().join("elsewhere")).unwrap();
    assert!(!v.rescan());
    assert_eq!(v.len(), 1);
}

#[test]
fn a_folder_event_with_nothing_new_changes_nothing() {
    let d = tempfile::tempdir().unwrap();
    write(d.path(), "sub/a.md", 1);
    write(d.path(), "sub/deep/b.md", 1);
    let sub = d.path().join("sub");
    let mut v = Vault::scan(d.path(), VaultOptions::default());
    let batch = [sub.clone(), sub.join("deep"), sub.join("a.md")];
    assert!(!v.refresh_paths(&batch));
    assert_eq!(v.len(), 2);
    write(d.path(), "sub/deep/c.md", 1);
    fs::remove_file(sub.join("a.md")).unwrap();
    assert!(v.refresh_paths(&batch));
    assert_eq!(v.len(), 2);
    // Moved away with only its new name reported.
    fs::rename(&sub, d.path().join("moved")).unwrap();
    assert!(v.refresh_paths(&[d.path().join("moved")]));
    let mut names: Vec<_> = v.paths().map(|p| p.strip_prefix(d.path()).unwrap().to_path_buf()).collect();
    names.sort();
    assert_eq!(names, [Path::new("moved/deep/b.md"), Path::new("moved/deep/c.md")]);
    // Into a hidden folder: gone from the graph.
    fs::create_dir(d.path().join(".trash")).unwrap();
    fs::rename(d.path().join("moved"), d.path().join(".trash/moved")).unwrap();
    assert!(v.refresh_paths(&[d.path().join(".trash/moved")]));
    assert!(v.is_empty());
}

/// Every write of the Obsidian plugin's state file ends in a vanished temp file, and git
/// and editors leave plenty of those too. None of them is worth a look at every note.
#[test]
fn vanished_temp_files_do_not_check_every_note() {
    let d = tempfile::tempdir().unwrap();
    write(d.path(), "a.md", 1);
    write(d.path(), ".obsidian/plugins/notes-backdrop/state.json", 1);
    let plugin = d.path().join(".obsidian/plugins/notes-backdrop");
    let mut v = Vault::scan(d.path(), VaultOptions::default());
    assert!(!v.refresh_paths(&[plugin.join("state.json"), plugin.join("state.json.tmp"), d.path().join("a.md~")]));
    assert_eq!(v.sweeps, 0);
    assert!(!v.refresh_paths(&[plugin]));
    assert_eq!(v.sweeps, 1, "a folder may have been moved there");
}

#[test]
fn mass_deletes_take_one_pass() {
    // Nothing here is on disk, so every path has vanished; the entries are made up.
    let d = tempfile::tempdir().unwrap();
    let mut v = Vault::scan(d.path(), VaultOptions::default());
    write(d.path(), "seed.md", 1);
    let seed = parse_entry(&d.path().join("seed.md")).unwrap();
    for i in 0..20_000 {
        let path = d.path().join(format!("folder{}/note{i}.md", i % 50));
        v.entries.insert(path.clone(), Entry { path, ..seed.clone() });
    }
    let gone: Vec<PathBuf> = (0..5_000).map(|i| d.path().join(format!("folder{}/note{i}.md", i % 50))).collect();
    let start = std::time::Instant::now();
    assert!(v.refresh_paths(&gone));
    let took = start.elapsed();
    assert_eq!(v.len(), 15_000);
    assert_eq!(v.sweeps, 0);
    // One pass per path took 10 s and more here; one pass in all takes milliseconds.
    assert!(took < std::time::Duration::from_secs(5), "{took:?}");
}

#[test]
fn files_left_out_by_the_cap_come_in_when_there_is_room() {
    let d = tempfile::tempdir().unwrap();
    let name = |i: usize| format!("f{i:02}.txt");
    for i in 0..25 {
        write(d.path(), &name(i), 1);
    }
    let mut v = Vault::scan_with(d.path(), opts(SourceKind::Folder), Guard::with_cap(20));
    assert!(v.capped() && v.len() == 20);
    let delete = |v: &mut Vault, range: std::ops::Range<usize>| {
        let paths: Vec<PathBuf> = range.map(|i| d.path().join(name(i))).collect();
        paths.iter().for_each(|p| fs::remove_file(p).unwrap());
        v.refresh_paths(&paths)
    };
    assert!(delete(&mut v, 0..2));
    assert_eq!(v.len(), 18, "not worth a walk yet");
    assert!(delete(&mut v, 2..6));
    assert_eq!(v.len(), 19);
    assert!(!v.capped());
}

#[test]
fn a_note_sent_to_icloud_is_kept_and_not_read() {
    use std::os::unix::fs::PermissionsExt;
    let d = tempfile::tempdir().unwrap();
    // Read-only stands in for "only in iCloud".
    let mut guard = Guard::default();
    guard.dataless = |m| m.permissions().mode() & 0o200 == 0;
    let evict = |p: &Path| fs::set_permissions(p, fs::Permissions::from_mode(0o444)).unwrap();
    write(d.path(), "sub/a.md", 5);
    write(d.path(), "sub/b.md", 5);
    let (a, b, sub) = (d.path().join("sub/a.md"), d.path().join("sub/b.md"), d.path().join("sub"));
    let mut v = Vault::scan_with(d.path(), opts(SourceKind::Notes), guard);
    // Different on disk by now, so a read would show.
    write(d.path(), "sub/a.md", 50);
    evict(&a);
    assert!(!v.refresh_paths(std::slice::from_ref(&a)));
    assert!(!v.refresh_paths(std::slice::from_ref(&sub)), "nor by an event on its folder");
    assert!(!v.rescan(), "nor by a rescan");
    assert_eq!(v.entries[&a].size, 5);
    // One that was never read stays out.
    write(d.path(), "sub/c.md", 5);
    let c = d.path().join("sub/c.md");
    evict(&c);
    assert!(!v.refresh_paths(&[c]));
    // Deleted for real, or back on this Mac: as usual.
    fs::remove_file(&b).unwrap();
    assert!(v.refresh_paths(&[b]));
    fs::set_permissions(&a, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(v.refresh_paths(std::slice::from_ref(&a)));
    assert_eq!((v.len(), v.entries[&a].size), (1, 50));
}

#[test]
fn an_old_spelling_is_one_its_folder_does_not_list() {
    let root = Path::new("/v");
    let list = |dir: &Path| {
        let names: &[&str] = match dir.to_str().unwrap() {
            "/v" => &["Projects", "Note.md"],
            "/v/Projects" | "/v/projects" => &["A.md"],
            _ => return None,
        };
        Some(names.iter().map(OsString::from).collect())
    };
    let paths = ["/v/note.md", "/v/Note.md", "/v/projects/A.md", "/v/Projects/A.md", "/v/Projects/a.md"];
    let gone = unlisted(root, paths.iter().map(Path::new), list);
    assert_eq!(gone, ["/v/note.md", "/v/projects/A.md", "/v/Projects/a.md"].map(PathBuf::from));
    assert!(unlisted(root, [Path::new("/v/away/x.md")].into_iter(), |_| None).is_empty());
}

/// On a disk that tells capitals apart both files are real.
#[cfg(target_os = "linux")]
#[test]
fn notes_that_differ_in_capitals_both_stay() {
    let d = tempfile::tempdir().unwrap();
    write(d.path(), "note.md", 1);
    let mut v = Vault::scan(d.path(), VaultOptions::default());
    write(d.path(), "Note.md", 1);
    assert!(v.refresh_paths(&[d.path().join("Note.md")]));
    assert_eq!(v.len(), 2);
}

/// Needs a Mac's usual disk, which ignores capitals.
#[cfg(target_os = "macos")]
#[test]
fn renaming_only_the_capitals_does_not_double_notes() {
    let d = tempfile::tempdir().unwrap();
    write(d.path(), "ideas/one.md", 1);
    write(d.path(), "todo.md", 1);
    let mut v = Vault::scan(d.path(), VaultOptions::default());
    let at = |n: &str| d.path().join(n);
    fs::rename(at("todo.md"), at("Todo.md")).unwrap();
    fs::rename(at("ideas"), at("Ideas")).unwrap();
    assert!(v.refresh_paths(&[at("todo.md"), at("Todo.md"), at("Ideas")]));
    let mut names: Vec<_> = v.paths().map(Path::to_path_buf).collect();
    names.sort();
    assert_eq!(names, [at("Ideas/one.md"), at("Todo.md")]);
}

#[test]
fn a_hidden_note_that_is_deleted_or_moved_out_no_longer_hides_links() {
    for kind in [SourceKind::Obsidian, SourceKind::Notes, SourceKind::Logseq] {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        note(root, "pages/hub.md", "[[Diary]] [[Plan]]");
        note(root, "pages/Private/Diary.md", "x");
        note(root, "pages/Private/Old/Plan.md", "x");
        note(root, "pages/Private/Older/Plan.md", "x");
        let mut v = Vault::scan(root, hiding(kind, "Private"));
        assert_eq!(ids(&v.graph()), ["hub"], "{kind:?}");
        fs::remove_file(root.join("pages/Private/Diary.md")).unwrap();
        assert!(v.refresh_paths(&[root.join("pages/Private/Diary.md")]));
        assert_eq!(ids(&v.graph()), ["Diary", "hub"], "{kind:?}");
        // The other hidden note of that name still hides it.
        fs::remove_dir_all(root.join("pages/Private/Older")).unwrap();
        v.refresh_paths(&[root.join("pages/Private/Older/Plan.md"), root.join("pages/Private/Older")]);
        assert_eq!(ids(&v.graph()), ["Diary", "hub"], "{kind:?}");
        // Moved out, reported by the new name only.
        fs::rename(root.join("pages/Private/Old"), root.join("pages/Now")).unwrap();
        assert!(v.refresh_paths(&[root.join("pages/Now")]));
        let g = v.graph();
        assert_eq!(ids(&g), ["Diary", "Plan", "hub"], "{kind:?}");
        assert!(g.nodes.iter().any(|n| n.id == "Plan" && !n.ghost), "{kind:?}");
    }
}

#[test]
fn many_edits_at_once_do_not_count_twice_against_the_cap() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    for i in 0..60 {
        note(root, &format!("a/{i}.md"), "x");
    }
    let mut v = Vault::scan_with(root, opts(SourceKind::Notes), Guard::with_cap(100));
    // A sync that touches every note and brings a folder: 70 notes, not 130.
    let mut events: Vec<PathBuf> = (0..60).map(|i| root.join(format!("a/{i}.md"))).collect();
    for i in 0..10 {
        note(root, &format!("b/{i}.md"), "x");
    }
    events.push(root.join("b"));
    v.refresh_paths(&events);
    assert_eq!((v.len(), v.capped()), (70, false));
}

#[test]
fn a_huge_note_does_not_hold_up_the_rest() {
    let tags: String = (0..60_000).map(|i| format!("#t{i} ")).collect();
    let links: String = (0..60_000).map(|i| format!("[[n{i}]] ")).collect();
    let ticks: String = (1..1500).map(|n| "`".repeat(n) + " ").collect();
    for kind in [SourceKind::Obsidian, SourceKind::Logseq] {
        for (text, nodes) in [(&tags, 1), (&links, 60_001), (&ticks, 1)] {
            let d = tempfile::tempdir().unwrap();
            note(d.path(), "pages/n.md", text);
            let start = std::time::Instant::now();
            let g = Vault::scan(d.path(), opts(kind)).graph();
            assert!(g.nodes.len() >= nodes);
            assert!(start.elapsed().as_secs() < 20, "{kind:?}: {:?}", start.elapsed());
        }
    }
}
