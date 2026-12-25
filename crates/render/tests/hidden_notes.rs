//! A hidden note must not surface anywhere: folder -> graph -> layout engine with its saved
//! positions -> labels. Everything hidden here has "zz" in its name; nothing visible does.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use vw_core::config::{Config, LabelSource};
use vw_core::layout::{LayoutEngine, LayoutFrame, LayoutGraph, LayoutOptions};
use vw_core::vault::{Graph, SourceKind, Vault, VaultOptions};
use vw_render::{LookContext, derive_look};

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Dir {
        let d = std::env::temp_dir().join(format!("nb-hidden-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("vault")).unwrap();
        Dir(d)
    }
    fn root(&self) -> PathBuf {
        self.0.join("vault")
    }
    fn cache(&self) -> PathBuf {
        self.0.join("layout.json")
    }
    fn write(&self, rel: &str, text: &str) {
        let p = self.root().join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn scan(root: &Path, kind: SourceKind, ignore: &[&str]) -> Vault {
    let ignore_paths = ignore.iter().map(|s| s.to_string()).collect();
    Vault::scan(root, VaultOptions { ignore_paths, kind, ..VaultOptions::default() })
}

fn engine(cache: &Path) -> (LayoutEngine, Receiver<LayoutFrame>) {
    let (tx, rx) = channel();
    let e = LayoutEngine::spawn(LayoutOptions::default(), Some(cache.to_path_buf()), Duration::from_millis(5), move |f| {
        let _ = tx.send(f);
    });
    (e.unwrap(), rx)
}

fn settle(rx: &Receiver<LayoutFrame>) -> LayoutFrame {
    loop {
        let f = rx.recv_timeout(Duration::from_secs(60)).unwrap();
        if f.settled {
            return f;
        }
    }
}

/// What the picture shows and what goes to the settings page.
fn on_screen(g: &Graph, focus: &str) -> String {
    let layout = LayoutGraph::from_graph(g);
    let mut out = format!("{:?}", g.discovered_tags);
    for label_source in [LabelSource::Hubs, LabelSource::Recent] {
        let cfg = Config {
            hub_labels: true,
            hub_label_count: 100,
            label_min_importance: 0.0,
            auto_scale_large_vaults: false,
            focus_note: focus.into(),
            label_source,
            ..Config::default()
        };
        let look = derive_look(g, &layout, &cfg, &LookContext { now_ms: 1.8e12, light: false });
        out += &look.labels.iter().map(|l| l.text.clone()).collect::<Vec<_>>().join("\n");
    }
    out
}

fn check(what: &str, text: &str) {
    let lower = text.to_lowercase();
    let at: Vec<&str> = lower.match_indices("zz").map(|(i, _)| &lower[lower[..i].rfind('"').unwrap_or(0)..(i + 12).min(lower.len())]).collect();
    assert!(at.is_empty(), "{what}: {at:?}");
}

fn run(name: &str, kind: SourceKind, files: &[(&str, &str)], ignore: &[&str]) {
    let d = Dir::new(name);
    for (rel, text) in files {
        d.write(rel, text);
    }
    // The state an older version leaves: everything on screen and in the saved positions.
    let before = scan(&d.root(), kind, &[]).graph();
    let (e, rx) = engine(&d.cache());
    e.set_graph(before);
    settle(&rx);
    drop(e);
    assert!(fs::read_to_string(d.cache()).unwrap().to_lowercase().contains("zz"), "{name}: the test hides something");

    let g = scan(&d.root(), kind, ignore).graph();
    assert!(g.nodes.iter().any(|n| !n.ghost), "{name}: something is left");
    check(&format!("{name}: graph"), &serde_json::to_string(&g).unwrap());
    for focus in ["", "Zz Diary", "Private/Zz Diary"] {
        check(&format!("{name}: screen"), &on_screen(&g, focus));
    }
    let (e, rx) = engine(&d.cache());
    e.set_graph(g);
    // By the first frame, not only once the layout has settled.
    let first = rx.recv_timeout(Duration::from_secs(60)).unwrap();
    check(&format!("{name}: frame"), &first.ids.join("\""));
    check(&format!("{name}: saved positions at the first frame"), &fs::read_to_string(d.cache()).unwrap());
    if !first.settled {
        settle(&rx);
    }
    check(&format!("{name}: saved positions"), &fs::read_to_string(d.cache()).unwrap());
    let left: Vec<_> = fs::read_dir(&d.0).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(left.len(), 2, "{name}: only the folder and layout.json: {left:?}");
}

#[test]
fn obsidian() {
    run(
        "obsidian",
        SourceKind::Obsidian,
        &[
            (
                "Daily.md",
                "[[Zz Diary]] [[zz diary|x]] [[Private/Zz Diary]] [[Private/Zz Diary.md#Part]] ![[Zz Budget.xlsx]] ![[Zz pic.png]] \
                 [[Private/Zz not there yet]] [[/Private/Zz Diary]] [[./Private/Zz Diary]] [[Sub/../Private/Zz gone]] \
                 [[Zz Alone]] [[Zz Later]] [[PRIVATE/sub/Zz Deep^b1]] [[sub/Zz Deep]] [[Other]] #ok",
            ),
            ("Other.md", "[[Daily]]"),
            ("Work/Plan.md", "[[../Private/Zz Diary]] [[../Private/Zz gone]] [[Daily]]"),
            ("Private/Zz Diary.md", "---\ntags: [zztag]\naliases: [other]\n---\n[[Daily]] #zzonly"),
            ("Private/sub/Zz Deep.md", ""),
            ("Private/Zz Budget.xlsx", ""),
            ("Private/Zz pic.png", ""),
            ("Zz Alone.md", ""),
            ("Zz Folder/Daily.md", "a visible note's name again, in a hidden folder"),
        ],
        &["Private/", "zz alone", "Zz Folder", "Zz Later"],
    );
}

#[test]
fn a_shortcut_in_a_hidden_folder() {
    let d = Dir::new("symlink");
    d.write("Daily.md", "[[Zz Linked]]");
    d.write("Private/x.md", "");
    std::os::unix::fs::symlink(d.root().join("Private/x.md"), d.root().join("Private/Zz Linked.md")).unwrap();
    check("symlink", &serde_json::to_string(&scan(&d.root(), SourceKind::Obsidian, &["Private"]).graph()).unwrap());
}

#[test]
fn notes() {
    run(
        "notes",
        SourceKind::Notes,
        &[
            (
                "daily.md",
                "[[Zz Diary]] [x](Private/Zz%20Diary.md) [x](./Private/Zz%20Gone.md) [x](Private/Zz-org.org) [[Private/Zz-org]] [o](other.md)",
            ),
            ("other.md", "[[daily]]"),
            ("work/plan.org", "[[file:../Private/Zz-org.org][x]] [[file:../Private/Zz-gone.org]] [[Zz Diary#Monday]] [[Zz Diary|x]] [[id:zz-id]] [[roam:Zz-org]] [[id:o]]"),
            ("Private/Zz Diary.md", "[[daily]]"),
            ("Private/Zz-org.org", ":PROPERTIES:\n:ID: zz-id\n:END:\n#+title: Zz title\n#+filetags: :zztag:\n"),
        ],
        &["Private"],
    );
}

#[test]
fn logseq() {
    run(
        "logseq",
        SourceKind::Logseq,
        &[
            ("pages/home.md", "- [[Zz/Diary]] #zz [[zz/diary/deep]] #[[Zz Plan]] [[Jan 31st, 2024]]\n- ((6512a3b0-1111-2222-3333-444455556666))"),
            ("pages/open.md", "- [[home]]"),
            ("pages/Zz___Diary.md", "- id:: 6512a3b0-1111-2222-3333-444455556666"),
            ("pages/Zz___Diary___deep.md", "- x"),
            ("pages/Zz.md", "- x"),
            ("pages/Zz Plan.md", "tags:: zztag\n\n- x"),
        ],
        &["Zz/Diary", "Zz___Diary___deep.md", "pages/zz", "Zz Plan"],
    );
}

#[test]
fn dendron() {
    run(
        "dendron",
        SourceKind::Dendron,
        &[
            ("dendron.yml", "version: 5\nvaults:\n  - fsPath: notes\n  - fsPath: private\n"),
            ("notes/root.md", ""),
            ("notes/work.plan.md", "[[zz.diary.day]] [[x|zz.diary]] [[dendron://private/zz.sub]] [[work]] ![[zz.diary.day#a]]"),
            ("notes/zz.diary.day.md", "---\ntitle: Zz\n---"),
            ("private/zz.sub.md", ""),
            ("private/root.md", ""),
        ],
        &["zz.diary.day", "private", "zz.diary"],
    );
}

#[test]
fn any_folder() {
    run(
        "folder",
        SourceKind::Folder,
        &[("a/b.txt", ""), ("a/Private/Zz.pdf", ""), ("Zz only/x/y.jpg", ""), ("c.png", ""), ("Zz.doc", "")],
        &["private", "Zz only/*", "Zz.doc"],
    );
}
