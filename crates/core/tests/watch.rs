//! The watcher sees creates, edits, deletes and folder moves, ignores hidden files, and
//! publishes the change quickly. Prints how long each change took to arrive.

use std::fs;
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use vw_core::vault::{Graph, SourceKind, Vault, VaultEvent, VaultOptions, arm, watch};

fn wait_for(rx: &mpsc::Receiver<Graph>, what: &str, pred: impl Fn(&Graph) -> bool) -> Duration {
    let start = Instant::now();
    loop {
        let left = Duration::from_secs(30).saturating_sub(start.elapsed());
        match rx.recv_timeout(left) {
            Ok(g) if pred(&g) => {
                let took = start.elapsed();
                eprintln!("{what}: {} ms", took.as_millis());
                return took;
            }
            Ok(_) => {}
            Err(_) => panic!("timed out waiting for: {what}"),
        }
    }
}

/// Passes the graphs on.
fn graphs(tx: mpsc::Sender<Graph>) -> impl Fn(VaultEvent) + Send + 'static {
    move |e| {
        if let VaultEvent::Graph(g) = e {
            let _ = tx.send(*g);
        }
    }
}

fn has_node(g: &Graph, id: &str) -> bool {
    g.nodes.iter().any(|n| n.id == id && !n.ghost)
}

fn write(root: &Path, rel: &str, content: &str) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, content).unwrap();
}

#[test]
fn watcher_tracks_changes() {
    // tempdir lives under /var, which FSEvents reports as /private/var: this also
    // checks that event paths are mapped back onto the root.
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "A.md", "#start");
    write(root, "folder/C.md", "[[A]]");

    let vault = Vault::scan(root, VaultOptions::default());
    assert_eq!(vault.len(), 2);
    let (tx, rx) = mpsc::channel();
    let _w = watch(vault, graphs(tx)).unwrap();
    // Let FSEvents start before the first change.
    std::thread::sleep(Duration::from_millis(300));

    let mut worst = Duration::ZERO;
    write(root, "B.md", "[[A]]");
    worst = worst.max(wait_for(&rx, "create note", |g| {
        has_node(g, "B") && g.links.iter().any(|l| l.source == "B" && l.target == "A")
    }));

    write(root, "A.md", "#start #added");
    worst = worst.max(wait_for(&rx, "edit tags", |g| {
        g.nodes.iter().any(|n| n.id == "A" && n.tags.as_deref() == Some(&["start".into(), "added".into()][..]))
    }));

    fs::remove_file(root.join("B.md")).unwrap();
    worst = worst.max(wait_for(&rx, "delete note", |g| !has_node(g, "B")));

    fs::rename(root.join("folder"), root.join("moved")).unwrap();
    worst = worst.max(wait_for(&rx, "rename folder", |g| {
        g.nodes.iter().any(|n| n.id == "C" && n.folder.as_deref() == Some("moved"))
    }));

    // Hidden folders never reach the graph.
    write(root, ".obsidian/workspace.md", "[[A]]");
    write(root, "Visible.md", "after the hidden one");
    worst = worst.max(wait_for(&rx, "hidden ignored", |g| {
        has_node(g, "Visible") && !has_node(g, "workspace")
    }));

    eprintln!("slowest change: {} ms", worst.as_millis());
    // Usually about 0.2 s; the slack is for a busy CI Mac.
    assert!(worst < Duration::from_secs(3), "changes took up to {worst:?}");
}

#[test]
fn edits_made_while_the_folder_is_scanned_are_not_missed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "A.md", "#start");
    write(root, "B.md", "");
    // The order the app opens a folder in, with a sync landing before the watch runs.
    let armed = arm(root).unwrap();
    let vault = Vault::scan(root, VaultOptions::default());
    write(root, "A.md", "#start #synced");
    fs::remove_file(root.join("B.md")).unwrap();
    let (tx, rx) = mpsc::channel();
    let _w = armed.run(vault, graphs(tx)).unwrap();
    wait_for(&rx, "edits during the scan", |g| {
        !has_node(g, "B") && g.nodes.iter().any(|n| n.tags.as_ref().is_some_and(|t| t.contains(&"synced".into())))
    });
}

#[test]
fn a_change_to_the_folder_itself_does_not_empty_the_graph() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "A.md", "");
    write(root, "B.md", "");
    let (tx, rx) = mpsc::channel();
    let _w = watch(Vault::scan(root, VaultOptions::default()), graphs(tx)).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    fs::set_permissions(root, fs::Permissions::from_mode(0o750)).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    write(root, "C.md", "");
    wait_for(&rx, "note after the folder changed", |g| {
        assert!(has_node(g, "A") && has_node(g, "B"), "notes lost");
        has_node(g, "C")
    });
}

/// In any-folder mode too, whose graph always has the folder's own dot.
#[test]
fn a_folder_that_goes_away_is_reported_and_no_graph_sent() {
    for kind in [SourceKind::Obsidian, SourceKind::Folder] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("vault");
        write(&root, "A.md", "");
        write(&root, "sub/B.md", "");
        let (tx, rx) = mpsc::channel();
        let vault = Vault::scan(&root, VaultOptions { kind, ..VaultOptions::default() });
        let w = watch(vault, move |e| {
            let _ = tx.send(e);
        })
        .unwrap();
        std::thread::sleep(Duration::from_millis(300));
        w.check_folder();
        assert!(rx.recv_timeout(Duration::from_millis(500)).is_err(), "it is still there");
        fs::rename(&root, dir.path().join("renamed")).unwrap();
        w.check_folder();
        match rx.recv_timeout(Duration::from_secs(30)).expect("a report") {
            VaultEvent::Gone(e) => assert_eq!(e.kind(), std::io::ErrorKind::NotFound),
            VaultEvent::Graph(g) => panic!("a graph of {} nodes", g.nodes.len()),
        }
    }
}
