//! Layout engine behaviour: deterministic, settles, saves and reuses its cache, and
//! relaxes only around an edit.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use vw_core::layout::{LayoutEngine, LayoutFrame, LayoutGraph, LayoutKind, LayoutOptions, PositionCache, Simulation, place, settle};
use vw_core::vault::{Graph, Link, Node, Vault, VaultOptions};

/// A vault of `n` notes in a few tagged clusters with cross links.
fn make_vault(root: &Path, n: usize) {
    for i in 0..n {
        let tag = format!("t{}", i % 5);
        let links: String = (1..4).map(|k| format!("[[N{}]] ", (i * 7 + k * 13) % n)).collect();
        fs::write(root.join(format!("N{i}.md")), format!("#{tag}\n{links}")).unwrap();
    }
}

fn graph_of(root: &Path) -> Graph {
    Vault::scan(root, VaultOptions::default()).graph()
}

fn opts() -> LayoutOptions {
    LayoutOptions { now_ms: 1.8e12, ..LayoutOptions::default() }
}

fn settled_frame(rx: &mpsc::Receiver<LayoutFrame>) -> (LayoutFrame, Duration, usize) {
    let start = Instant::now();
    let mut frames = 0;
    loop {
        let f = rx.recv_timeout(Duration::from_secs(60)).expect("layout frame");
        frames += 1;
        if f.settled {
            return (f, start.elapsed(), frames);
        }
    }
}

fn by_id(f: &LayoutFrame) -> HashMap<String, [f32; 2]> {
    f.ids.iter().cloned().zip(f.positions.iter().copied()).collect()
}

#[test]
fn same_graph_same_layout() {
    let dir = tempfile::tempdir().unwrap();
    make_vault(dir.path(), 200);
    let lg = LayoutGraph::from_graph(&graph_of(dir.path()));
    for kind in [LayoutKind::Force, LayoutKind::Rings, LayoutKind::Timeline, LayoutKind::Galaxy] {
        let o = LayoutOptions { kind, ..opts() };
        let run = || {
            let p = place(&lg, &HashMap::new(), &o);
            let mut sim = Simulation::new(&lg, &o, p.x, p.y, p.vx, p.vy, 1.0);
            settle(&mut sim, 600);
            assert!(sim.is_settled(), "{kind:?} did not settle");
            assert!(sim.x.iter().chain(&sim.y).all(|v| v.is_finite()), "{kind:?} produced NaN");
            (sim.x, sim.y)
        };
        assert_eq!(run(), run(), "{kind:?} is not deterministic");
    }
}

#[test]
fn engine_caches_and_relaxes_locally() {
    let dir = tempfile::tempdir().unwrap();
    let vault = dir.path().join("vault");
    fs::create_dir(&vault).unwrap();
    make_vault(&vault, 400);
    let cache = dir.path().join("layout.json");

    // Cold start: lays out from scratch, then saves the cache.
    let (tx, rx) = mpsc::channel();
    let engine = LayoutEngine::spawn(opts(), Some(cache.clone()), Duration::from_millis(50), move |f| {
        let _ = tx.send(f);
    })
    .expect("spawn layout thread");
    engine.set_graph(graph_of(&vault));
    let (cold, took, frames) = settled_frame(&rx);
    eprintln!("cold layout: {} ms, {frames} frames", took.as_millis());
    assert!(cache.exists(), "cache not written");
    drop(engine);

    // Relaunch on the same vault: the first frame is the cached, settled layout.
    let (tx, rx) = mpsc::channel();
    let engine = LayoutEngine::spawn(opts(), Some(cache.clone()), Duration::from_millis(50), move |f| {
        let _ = tx.send(f);
    })
    .expect("spawn layout thread");
    engine.set_graph(graph_of(&vault));
    let (warm, took, frames) = settled_frame(&rx);
    eprintln!("relaunch: {} ms, {frames} frame(s)", took.as_millis());
    assert_eq!(frames, 1, "relaunch should publish one settled frame and do no work");
    assert_eq!(by_id(&cold), by_id(&warm));

    // An edit: one new note linked to N5. It appears next to N5 and the rest of the
    // graph barely moves.
    fs::write(vault.join("Fresh.md"), "#t1\n[[N5]]").unwrap();
    engine.set_graph(graph_of(&vault));
    let (edited, took, _) = settled_frame(&rx);
    eprintln!("edit relax: {} ms", took.as_millis());
    let before = by_id(&warm);
    let after = by_id(&edited);
    let dist = |a: [f32; 2], b: [f32; 2]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt();
    let mut moved: Vec<f32> = before.iter().map(|(id, p)| dist(*p, after[id])).collect();
    moved.sort_by(f32::total_cmp);
    let median = moved[moved.len() / 2];
    let near = dist(after["Fresh"], after["N5"]);
    eprintln!("median move {median:.2} px, new note {near:.1} px from its link");
    assert!(median < 5.0, "existing notes moved a median {median} px");
    assert!(near < 120.0, "new note landed {near} px from its link");
}

/// `n` tagged notes N0, N1… with three links each, built in memory.
fn notes(n: usize) -> Graph {
    let mut g = Graph::default();
    for i in 0..n {
        g.nodes.push(Node { id: format!("N{i}"), tag: Some(format!("t{}", i % 5)), mtime: Some(1.7e12), ..Default::default() });
        for k in 1..4 {
            let j = (i * 7 + k * 13) % n;
            if i != j {
                g.links.push(Link { source: format!("N{i}"), target: format!("N{j}") });
            }
        }
    }
    g
}

fn add_linked(g: &mut Graph, id: &str, to: &str) {
    g.nodes.push(Node { id: id.into(), ..Default::default() });
    g.links.push(Link { source: to.into(), target: id.into() });
}

fn spawn(o: LayoutOptions, cache: Option<&Path>, every_ms: u64) -> (LayoutEngine, mpsc::Receiver<LayoutFrame>) {
    let (tx, rx) = mpsc::channel();
    let engine = LayoutEngine::spawn(o, cache.map(Path::to_path_buf), Duration::from_millis(every_ms), move |f| {
        let _ = tx.send(f);
    })
    .expect("spawn layout thread");
    (engine, rx)
}

/// The settled frame of the `generation`th graph sent.
fn settled_generation(rx: &mpsc::Receiver<LayoutFrame>, generation: u64) -> LayoutFrame {
    loop {
        let f = settled_frame(rx).0;
        if f.generation == generation {
            return f;
        }
    }
}

/// How far each note in both frames moved, least first.
fn moves(before: &LayoutFrame, after: &LayoutFrame) -> Vec<f32> {
    let after = by_id(after);
    let mut out: Vec<f32> = by_id(before).iter().filter_map(|(id, p)| after.get(id).map(|q| (p[0] - q[0]).hypot(p[1] - q[1]))).collect();
    out.sort_by(f32::total_cmp);
    out
}

/// Root mean square distance from the middle: how far the layout has spread.
fn spread(f: &LayoutFrame) -> f32 {
    (f.positions.iter().map(|p| p[0] * p[0] + p[1] * p[1]).sum::<f32>() / f.positions.len() as f32).sqrt()
}

/// Sends `next` while the first layout of `first` is under way; returns its settled frame.
fn interrupted(first: &Graph, next: Graph, cache: Option<&Path>) -> LayoutFrame {
    let (engine, rx) = spawn(opts(), cache, 0);
    engine.set_graph(first.clone());
    let mut seen = rx.recv_timeout(Duration::from_secs(60)).expect("layout frame");
    while seen.alpha > 0.8 {
        seen = rx.recv_timeout(Duration::from_secs(60)).expect("layout frame");
    }
    assert!(!seen.settled, "the first layout was over before it could be interrupted");
    engine.set_graph(next);
    settled_generation(&rx, 2)
}

#[test]
fn a_save_during_the_first_layout_does_not_stop_it() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("layout.json");
    let g = notes(1500);
    let (engine, rx) = spawn(opts(), None, 0);
    engine.set_graph(g.clone());
    let (whole, ..) = settled_frame(&rx);

    // The same notes and links, one saved again: the layout ends as if nothing happened.
    let mut saved = g.clone();
    saved.nodes[7].mtime = Some(1.75e12);
    let f = interrupted(&g, saved, Some(&cache));
    assert!(whole.positions == f.positions, "a save changed where the first layout ends");
    assert!(cache.exists(), "the finished layout was not saved");

    // A link added: everything keeps moving, not only the two notes it joins.
    let mut linked = g.clone();
    linked.links.push(Link { source: "N3".into(), target: "N900".into() });
    let f = interrupted(&g, linked, None);
    let (want, got) = (spread(&whole), spread(&f));
    assert!((got / want - 1.0).abs() < 0.05, "spread {got} after an interruption, {want} without");
}

#[test]
fn back_to_back_edits_settle_around_the_edits() {
    let mut g = notes(1500);
    let (engine, rx) = spawn(opts(), None, 0);
    engine.set_graph(g.clone());
    let (before, ..) = settled_frame(&rx);
    add_linked(&mut g, "A", "N5");
    engine.set_graph(g.clone());
    add_linked(&mut g, "B", "N9");
    engine.set_graph(g);
    let after = settled_generation(&rx, 3);
    let moved = moves(&before, &after);
    assert_eq!(moved[moved.len() * 9 / 10], 0.0, "notes away from the edits moved");
}

#[test]
fn a_new_file_in_a_big_folder_leaves_the_others_alone() {
    let mut g = Graph::default();
    g.nodes.push(Node { id: "hub".into(), ..Default::default() });
    for i in 0..2000 {
        add_linked(&mut g, &format!("f{i}"), "hub");
    }
    let (engine, rx) = spawn(opts(), None, 50);
    engine.set_graph(g.clone());
    let (before, ..) = settled_frame(&rx);
    add_linked(&mut g, "new", "hub");
    engine.set_graph(g.clone());
    let (added, ..) = settled_frame(&rx);
    // Only the folder itself may shift a little.
    let moved = moves(&before, &added);
    assert_eq!(moved[moved.len() - 2], 0.0, "files already there moved");
    assert!(moved[moved.len() - 1] < 20.0, "the folder moved {} px", moved[moved.len() - 1]);
    let at = by_id(&added);
    let from_hub = |p: [f32; 2]| (p[0] - at["hub"][0]).hypot(p[1] - at["hub"][1]);
    let widest = before.positions.iter().map(|p| from_hub(*p)).fold(0.0, f32::max);
    assert!(from_hub(at["new"]) < widest + 20.0, "the new file landed outside its folder's cloud");

    // Removing one is as quiet.
    g.nodes.retain(|n| n.id != "f10");
    g.links.retain(|l| l.target != "f10");
    engine.set_graph(g);
    let moved = moves(&added, &settled_frame(&rx).0);
    assert_eq!(moved[moved.len() - 2], 0.0, "removing a file moved the others");
}

#[test]
fn files_added_one_at_a_time_do_not_pile_up() {
    let mut g = Graph::default();
    g.nodes.push(Node { id: "hub".into(), ..Default::default() });
    for i in 0..300 {
        add_linked(&mut g, &format!("f{i}"), "hub");
    }
    let (engine, rx) = spawn(opts(), None, 50);
    engine.set_graph(g.clone());
    let mut last = settled_frame(&rx).0;
    for i in 0..40 {
        add_linked(&mut g, &format!("new{i}"), "hub");
        engine.set_graph(g.clone());
        last = settled_frame(&rx).0;
    }
    let p = &last.positions;
    let piled = (0..p.len()).flat_map(|i| (0..i).map(move |j| (i, j))).filter(|&(i, j)| (p[i][0] - p[j][0]).hypot(p[i][1] - p[j][1]) < 4.0).count();
    assert_eq!(piled, 0, "pairs of files on top of each other");
}

#[test]
fn timeline_follows_edits_and_days() {
    const DAY: f64 = 86.4e6;
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("layout.json");
    // Midday, so the few seconds this takes don't reach the next day.
    let now = 20_000.5 * DAY;
    let o = LayoutOptions { kind: LayoutKind::Timeline, now_ms: now, ..opts() };
    let mut g = notes(200);
    for n in &mut g.nodes {
        n.mtime = Some(now - 400.0 * DAY);
    }
    let (engine, rx) = spawn(o.clone(), Some(&cache), 50);
    engine.set_graph(g.clone());
    let from = settled_frame(&rx).0.positions[7][0];
    g.nodes[7].mtime = Some(now);
    engine.set_graph(g.clone());
    let to = settled_frame(&rx).0.positions[7][0];
    assert!(from < -300.0 && to > 300.0, "an old note edited today went from {from} to {to}");
    drop(engine);

    // Relaunched the same day: the saved picture at once. Ten days on: the note has aged.
    let (engine, rx) = spawn(o.clone(), Some(&cache), 50);
    engine.set_graph(g.clone());
    assert_eq!(settled_frame(&rx).2, 1);
    drop(engine);
    let (engine, rx) = spawn(LayoutOptions { now_ms: now + 10.0 * DAY, ..o }, Some(&cache), 50);
    engine.set_graph(g);
    let aged = settled_frame(&rx).0.positions[7][0];
    assert!(aged < to - 100.0, "ten days on the note is at {aged}, was {to}");
}

#[test]
fn changing_node_sizes_makes_room_for_them() {
    let g = notes(400);
    let mut sized = g.clone();
    for (i, n) in sized.nodes.iter_mut().enumerate() {
        n.weight = Some((i % 60) as f64);
    }
    let radius = LayoutGraph::from_graph(&sized).radius;
    let overlaps = |f: &LayoutFrame| {
        let mut n = 0;
        for i in 0..f.positions.len() {
            for j in 0..i {
                let (a, b) = (f.positions[i], f.positions[j]);
                n += usize::from(f64::from((a[0] - b[0]).hypot(a[1] - b[1])) < radius[i] + radius[j]);
            }
        }
        n
    };
    let (engine, rx) = spawn(opts(), None, 50);
    engine.set_graph(g);
    let stale = overlaps(&settled_frame(&rx).0);
    engine.set_graph(sized);
    let switched = overlaps(&settled_frame(&rx).0);
    assert!(switched < stale / 2, "{stale} overlapping pairs before, {switched} after");
}

#[test]
fn a_broken_saved_position_does_not_spread() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("layout.json");
    let g = notes(300);
    let (engine, rx) = spawn(opts(), Some(&cache), 50);
    engine.set_graph(g.clone());
    let (good, ..) = settled_frame(&rx);
    drop(engine);
    let mut saved: serde_json::Value = serde_json::from_slice(&fs::read(&cache).unwrap()).unwrap();
    saved["positions"]["N4"] = serde_json::json!([1e300, 0.0]);
    fs::write(&cache, saved.to_string()).unwrap();
    let (engine, rx) = spawn(opts(), Some(&cache), 50);
    engine.set_graph(g);
    let (f, ..) = settled_frame(&rx);
    assert!(f.positions.iter().all(|p| p[0].abs() < 5000.0 && p[1].abs() < 5000.0));
    let moved = moves(&good, &f);
    assert_eq!(moved[moved.len() / 2], 0.0);
}

#[test]
fn a_dead_layout_thread_is_noticed() {
    let engine = LayoutEngine::spawn(opts(), None, Duration::ZERO, |_| panic!("test: the layout thread dies")).expect("spawn layout thread");
    let start = Instant::now();
    while engine.set_graph(notes(3)) {
        assert!(start.elapsed() < Duration::from_secs(60), "set_graph never reported the dead thread");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Notes added, removed, relinked, retagged and reordered, layouts switched and the app
/// relaunched, mostly before the run in progress is over: it always ends in a finished,
/// usable picture of the last graph, which a relaunch shows at once.
#[test]
fn any_mix_of_edits_ends_in_a_finished_saved_picture() {
    for seed in 1..=8u64 {
        let mut state = seed * 0x9E37_79B9;
        let mut pick = |n: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % n.max(1) as u64) as usize
        };
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("layout.json");
        let mut o = opts();
        let mut g = notes([5, 80, 400][pick(3)]);
        let (mut engine, mut rx) = spawn(o.clone(), Some(&cache), 0);
        let mut sent = 0;
        for step in 0..25 {
            match pick(7) {
                0 | 1 => {
                    let to = g.nodes[pick(g.nodes.len())].id.clone();
                    (0..=pick(12)).for_each(|k| add_linked(&mut g, &format!("n{step}-{k}"), &to));
                }
                2 if g.nodes.len() > 3 => {
                    let gone = g.nodes.remove(pick(g.nodes.len())).id;
                    g.links.retain(|l| l.source != gone && l.target != gone);
                }
                3 => g.nodes.iter_mut().take(20).for_each(|n| {
                    n.tag = Some(format!("t{}", pick(4)));
                    n.weight = Some(pick(500) as f64);
                    n.mtime = [None, Some(0.0), Some(1.9e12), Some(f64::NAN)][pick(4)];
                }),
                4 => {
                    o.kind = [LayoutKind::Force, LayoutKind::Timeline, LayoutKind::Galaxy][pick(3)];
                    engine.set_options(o.clone());
                }
                5 => g.nodes.reverse(),
                _ => {
                    drop(engine);
                    (engine, rx) = spawn(o.clone(), Some(&cache), 0);
                    sent = 0;
                }
            }
            engine.set_graph(g.clone());
            sent += 1;
            std::thread::sleep(Duration::from_millis([0, 1, 10][pick(3)]));
        }
        let mut last = settled_generation(&rx, sent);
        // A layout switched just before the last graph may show it once, then move on.
        while let Ok(f) = rx.recv_timeout(Duration::from_millis(1500)) {
            last = f;
        }
        assert!(last.settled && last.positions.iter().flatten().all(|v| v.abs() < 1e5), "seed {seed}");
        assert_eq!(last.ids.len(), g.nodes.len(), "seed {seed}");
        drop(engine);
        let (engine, rx) = spawn(o, Some(&cache), 0);
        engine.set_graph(g);
        let again = rx.recv_timeout(Duration::from_secs(60)).expect("layout frame");
        assert!(again.settled && by_id(&again) == by_id(&last), "seed {seed}: a relaunch moved the notes");
    }
}

/// Hidden notes must not stay in the saved positions, whatever the engine was doing.
#[test]
fn hidden_notes_leave_the_cache() {
    let dir = tempfile::tempdir().unwrap();
    make_vault(dir.path(), 60);
    let full = graph_of(dir.path());
    let without = |hide: fn(&str) -> bool| Graph {
        nodes: full.nodes.iter().filter(|n| !hide(&n.id)).cloned().collect(),
        links: full.links.iter().filter(|l| !hide(&l.source) && !hide(&l.target)).cloned().collect(),
        ..Graph::default()
    };
    type Hide = fn(&str) -> bool;
    for (name, hide) in [("one", (|id| id == "N7") as Hide), ("a tenth", |id| id.ends_with('3')), ("all", |_| true)] {
        for settle_first in [true, false] {
            let cache = dir.path().join(format!("layout-{name}-{settle_first}.json"));
            let (tx, rx) = mpsc::channel();
            let engine = LayoutEngine::spawn(opts(), Some(cache.clone()), Duration::from_millis(20), move |f| {
                let _ = tx.send(f);
            })
            .unwrap();
            assert!(engine.set_graph(full.clone()));
            if settle_first {
                settled_frame(&rx);
            }
            assert!(engine.set_graph(without(hide)));
            let f = std::iter::from_fn(|| rx.recv_timeout(Duration::from_secs(60)).ok()).find(|f| f.generation == 2 && f.settled);
            assert!(!f.expect("a settled frame").ids.iter().any(|id| hide(id)));
            let saved: serde_json::Value = serde_json::from_slice(&fs::read(&cache).unwrap()).unwrap();
            for part in ["positions", "fingerprints"] {
                let left: Vec<&String> = saved[part].as_object().unwrap().keys().filter(|id| hide(id)).collect();
                assert!(left.is_empty(), "{name}, settled first {settle_first}: {part} still has {left:?}");
            }
        }
    }
}

/// The app deletes the saved positions when something is hidden while the folder is away:
/// a run that settles just then must not write them again.
#[test]
fn a_stopped_engine_saves_nothing_more() {
    let dir = tempfile::tempdir().unwrap();
    make_vault(dir.path(), 60);
    let g = graph_of(dir.path());
    let cache = dir.path().join("layout.json");
    let (tx, rx) = mpsc::channel();
    let start = Instant::now();
    let time = |stop_after: Option<Duration>| {
        let _ = fs::remove_file(&cache);
        let tx = tx.clone();
        let engine = LayoutEngine::spawn(opts(), Some(cache.clone()), Duration::from_secs(9), move |f| {
            let _ = tx.send(f);
        })
        .unwrap();
        engine.set_graph(g.clone());
        let t = start.elapsed();
        match stop_after {
            None => drop(settled_frame(&rx)),
            Some(d) => std::thread::sleep(d),
        }
        let took = start.elapsed() - t;
        engine.stop();
        while rx.try_recv().is_ok() {}
        took
    };
    let run = time(None);
    // Stopped at moments around the end of the run.
    for i in 0..20u32 {
        time(Some(run * (90 + i) / 100));
        let _ = fs::remove_file(&cache);
        std::thread::sleep(Duration::from_millis(3));
        assert!(!cache.exists(), "the stopped engine saved again");
    }
}

/// Note names in the saved positions: gone with the note, before the layout has settled, and
/// readable by this user only.
#[test]
fn saved_positions_forget_and_stay_private() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("layout.json");
    let tmp = path.with_extension("tmp");
    let node = |id: &str| Node { id: id.into(), ..Node::default() };
    let all: Vec<Node> = (0..300).map(|i| node(&format!("note {i}"))).chain([node("Hidden one")]).collect();
    let graph = |nodes: &[Node]| Graph { nodes: nodes.to_vec(), ..Graph::default() };
    let spawn = || {
        let (tx, rx) = std::sync::mpsc::channel();
        let engine = LayoutEngine::spawn(LayoutOptions::default(), Some(path.clone()), Duration::ZERO, move |f| {
            let _ = tx.send(f);
        });
        (engine.unwrap(), rx)
    };
    let text = || std::fs::read_to_string(&path).unwrap_or_default();
    let mode = |p: &std::path::Path| {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(p).unwrap().permissions().mode() & 0o777
    };

    // An older version's files, readable by everyone, and one a crash left.
    std::fs::write(&path, "{}").unwrap();
    std::fs::write(&tmp, "Hidden one").unwrap();
    let (engine, rx) = spawn();
    assert!(engine.set_graph(graph(&all)));
    while !rx.recv_timeout(Duration::from_secs(60)).unwrap().settled {}
    assert!(text().contains("Hidden one") && !tmp.exists());
    assert_eq!(mode(&path), 0o600);

    // Hidden while the app runs.
    assert!(engine.set_graph(graph(&all[..300])));
    let f = rx.recv_timeout(Duration::from_secs(60)).unwrap();
    assert_eq!(f.ids.len(), 300);
    assert!(!text().contains("Hidden one") && text().contains("note 299"));
    engine.stop();

    // Hidden while the app wasn't running, or the last run crashed first. An unchanged file
    // from an older version isn't written again, but isn't left readable by everyone either.
    std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o644)).unwrap();
    let (engine, rx) = spawn();
    assert!(engine.set_graph(graph(&all[..300])));
    rx.recv_timeout(Duration::from_secs(60)).unwrap();
    engine.stop();
    assert_eq!(mode(&path), 0o600);
    let (engine, rx) = spawn();
    assert!(engine.set_graph(graph(&all[..200])));
    rx.recv_timeout(Duration::from_secs(60)).unwrap();
    assert!(!text().contains("note 299") && text().contains("note 199"));
    engine.stop();

    // A file this version can't use is not left lying around.
    std::fs::write(&path, r#"{"version":1,"positions":{"Hidden one":[0,0]}}"#).unwrap();
    std::fs::write(&tmp, "Hidden one").unwrap();
    let (engine, rx) = spawn();
    assert!(engine.set_graph(graph(&all[..200])));
    rx.recv_timeout(Duration::from_secs(60)).unwrap();
    assert!(!text().contains("Hidden one") && !tmp.exists());

    // Stopping waits for a save that is under way: nothing comes back after it.
    engine.stop();
    PositionCache::remove(&path).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert!(!path.exists());
}
