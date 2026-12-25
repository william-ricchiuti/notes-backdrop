//! The layout thread. Owns the simulation, takes new graphs and options, and
//! publishes positions. It runs at utility priority (efficiency cores on Apple
//! Silicon), works as fast as it can while the layout moves, and sleeps otherwise.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use super::{HUB_LINKS, LayoutGraph, LayoutKind, LayoutOptions, PositionCache, Simulation, place, usable};
use crate::vault::Graph;

/// Positions published by the engine.
#[derive(Debug, Clone)]
pub struct LayoutFrame {
    /// Increases each time the node set changes, so the receiver knows `ids` changed.
    pub generation: u64,
    pub ids: Arc<[String]>,
    /// [x, y] per id, in layout pixels around (0, 0).
    pub positions: Vec<[f32; 2]>,
    pub alpha: f64,
    /// True for the final frame of a run (nothing will move until the next change).
    pub settled: bool,
}

enum Cmd {
    Graph(Box<Graph>),
    Options(LayoutOptions),
}

pub struct LayoutEngine {
    tx: Sender<Cmd>,
    thread: thread::JoinHandle<()>,
}

/// Alpha for a run: a full layout for a new graph, a gentle relax when most notes
/// kept their place (the web version's thresholds).
const COLD_ALPHA: f64 = 1.0;
const WARM_ALPHA: f64 = 0.25;
const OPTIONS_ALPHA: f64 = 0.8;
const MAX_TICKS: u64 = 600;
const DAY_MS: f64 = 86_400_000.0;

impl LayoutEngine {
    /// Starts the layout thread. `publish_every` limits how often moving frames are
    /// sent (the settled frame is always sent). `cache` is where positions are saved.
    /// Fails only if the OS won't start a thread.
    pub fn spawn(
        opts: LayoutOptions,
        cache: Option<PathBuf>,
        publish_every: Duration,
        on_frame: impl Fn(LayoutFrame) + Send + 'static,
    ) -> std::io::Result<Self> {
        let (tx, rx) = mpsc::channel();
        let thread = thread::Builder::new().name("vw-layout".into()).spawn(move || {
            lower_priority();
            Worker::new(opts, cache, publish_every, Box::new(on_frame)).run(rx);
        })?;
        Ok(LayoutEngine { tx, thread })
    }

    /// Lays out `graph`. False when the layout thread has died (a panic): nothing will
    /// come back, now or later, so start a new engine.
    pub fn set_graph(&self, graph: Graph) -> bool {
        self.tx.send(Cmd::Graph(Box::new(graph))).is_ok()
    }

    pub fn set_options(&self, opts: LayoutOptions) {
        let _ = self.tx.send(Cmd::Options(opts));
    }

    /// Ends the layout thread and waits for it, so that it saves nothing after this. Takes
    /// as long as the batch of ticks it is in.
    pub fn stop(self) {
        drop(self.tx);
        // An error is a panic there: it has ended just the same.
        let _ = self.thread.join();
    }
}

struct Worker {
    opts: LayoutOptions,
    /// The options' "now", and when they arrived: together they tell the time later.
    clock: (f64, SystemTime),
    cache_path: Option<PathBuf>,
    /// Read at the start, while the folder is still being scanned; given up once used.
    cache: Option<PositionCache>,
    publish_every: Duration,
    on_frame: Box<dyn Fn(LayoutFrame) + Send>,
    graph: LayoutGraph,
    /// Fingerprints of `graph`, in its order.
    fingerprints: Vec<u64>,
    ids: Arc<[String]>,
    sim: Option<Simulation>,
    generation: u64,
    running: bool,
    last_publish: Instant,
}

impl Worker {
    fn new(opts: LayoutOptions, cache_path: Option<PathBuf>, publish_every: Duration, on_frame: Box<dyn Fn(LayoutFrame) + Send>) -> Self {
        let cache = cache_path.as_deref().and_then(PositionCache::load);
        if cache.is_some() && let Some(path) = &cache_path {
            // Versions up to 1.0.0-beta.2 made it readable by every user of the Mac.
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
        Worker {
            clock: (opts.now_ms, SystemTime::now()),
            opts,
            cache_path,
            cache,
            publish_every,
            on_frame,
            graph: LayoutGraph::default(),
            fingerprints: Vec::new(),
            ids: Arc::from(Vec::new()),
            sim: None,
            generation: 0,
            running: false,
            last_publish: Instant::now(),
        }
    }

    fn run(mut self, rx: Receiver<Cmd>) {
        loop {
            // Idle: block until there is something to do. Running: take commands
            // without waiting, between batches of ticks.
            let cmd = if self.running {
                match rx.try_recv() {
                    Ok(c) => Some(c),
                    Err(mpsc::TryRecvError::Empty) => None,
                    Err(mpsc::TryRecvError::Disconnected) => return,
                }
            } else {
                match rx.recv_timeout(Duration::from_secs(3600)) {
                    Ok(c) => Some(c),
                    Err(RecvTimeoutError::Timeout) => {
                        self.new_day();
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            };
            match cmd {
                Some(Cmd::Graph(g)) => self.load_graph(&g),
                Some(Cmd::Options(o)) => self.set_options(o),
                None => self.step(),
            }
        }
    }

    /// Current positions and velocities by id, from the running simulation.
    fn current(&self) -> HashMap<String, [f64; 4]> {
        let Some(sim) = &self.sim else { return HashMap::new() };
        self.graph
            .id
            .iter()
            .enumerate()
            .map(|(i, id)| (id.clone(), [sim.x[i], sim.y[i], sim.vx[i], sim.vy[i]]))
            .filter(|(_, p)| usable(p))
            .collect()
    }

    /// Start of the current day (UTC). The timeline measures ages from here, so notes
    /// drift left once a day, not a little on every save.
    fn today(&self) -> f64 {
        let passed = self.clock.1.elapsed().map_or(0.0, |d| d.as_secs_f64() * 1000.0);
        ((self.clock.0 + passed) / DAY_MS).floor() * DAY_MS
    }

    /// Checked now and then while idle: a new day shifts every note on the timeline.
    fn new_day(&mut self) {
        if self.opts.kind == LayoutKind::Timeline && !self.graph.is_empty() && self.today() != self.opts.now_ms {
            // The same graph, so the generation stays.
            self.show(self.graph.clone());
        }
    }

    fn load_graph(&mut self, g: &Graph) {
        self.generation += 1;
        self.show(LayoutGraph::from_graph(g));
    }

    /// Makes `graph` the current one and starts the run it needs, if any.
    fn show(&mut self, graph: LayoutGraph) {
        self.opts.now_ms = self.today();
        let fingerprints = graph.fingerprints(&self.opts);
        let mut previous = self.current();
        let present: HashSet<&str> = graph.id.iter().map(String::as_str).collect();
        self.forget_gone(&present);
        let cache = if previous.is_empty() {
            let on_disk = || self.cache_path.as_deref().and_then(PositionCache::load);
            self.cache.take().or_else(on_disk).filter(|c| self.cache_matches(c))
        } else {
            None
        };
        self.cache = None;
        let previous_prints: HashMap<&str, u64> = match &cache {
            Some(c) => {
                previous = c
                    .positions
                    .iter()
                    .map(|(id, &[x, y])| (id.clone(), [f64::from(x), f64::from(y), 0.0, 0.0]))
                    .filter(|(_, p)| usable(p))
                    .collect();
                c.fingerprints.iter().map(|(id, &fp)| (id.as_str(), fp)).collect()
            }
            None => self.graph.id.iter().map(String::as_str).zip(self.fingerprints.iter().copied()).collect(),
        };
        // Notes whose links, tag or existence changed since the positions we have.
        let changed: Vec<bool> = graph
            .id
            .iter()
            .zip(&fingerprints)
            .map(|(id, fp)| !previous.contains_key(id) || previous_prints.get(id.as_str()) != Some(fp))
            .collect();
        let n_changed = changed.iter().filter(|c| **c).count();
        let same = n_changed == 0 && previous.keys().all(|id| present.contains(id.as_str()));

        if !(same && cache.is_none() && self.sim.is_some() && graph.id == self.graph.id && graph.links == self.graph.links) {
            // A run this interrupts isn't a finished layout: carry on from where it got
            // to, with at least the notes it was moving.
            let unfinished = self.sim.as_ref().filter(|_| self.running && cache.is_none());
            let left = unfinished.map_or(0.0, Simulation::alpha);
            let was_mobile: Option<HashSet<&str>> = unfinished
                .and_then(Simulation::mobile)
                .map(|m| self.graph.id.iter().zip(m).filter(|(_, m)| **m).map(|(id, _)| id.as_str()).collect());
            let all_were_mobile = unfinished.is_some() && was_mobile.is_none();

            let p = place(&graph, &previous, &self.opts);
            let mut mobile = None;
            let (alpha, running) = if p.kept == 0 {
                (COLD_ALPHA, true)
            } else if same && unfinished.is_none() {
                // Same graph as the positions we hold: show them, no work.
                (0.0, false)
            } else {
                // Let the changed notes and their direct neighbours settle; pin the rest so
                // the wallpaper doesn't shift on every save. A big change relaxes everything.
                let mut moves = changed.clone();
                for (i, ns) in graph.neighbours().iter().enumerate() {
                    if changed[i] && ns.len() <= HUB_LINKS {
                        for &j in ns {
                            moves[j as usize] = true;
                        }
                    }
                }
                if let Some(was) = &was_mobile {
                    for (m, id) in moves.iter_mut().zip(&graph.id) {
                        *m |= was.contains(id.as_str());
                    }
                }
                let n_mobile = moves.iter().filter(|m| **m).count();
                let warm = if same { left } else { left.max(WARM_ALPHA) };
                if !all_were_mobile && n_mobile * 5 <= graph.len() {
                    mobile = Some(moves);
                    (warm, true)
                } else if p.kept * 5 < graph.len() * 4 {
                    (COLD_ALPHA, true)
                } else {
                    (warm, true)
                }
            };
            let mut sim = Simulation::new(&graph, &self.opts, p.x, p.y, p.vx, p.vy, alpha);
            if let Some(m) = mobile {
                sim.set_mobile(m);
            }
            self.ids = Arc::from(graph.id.clone());
            self.sim = Some(sim);
            self.running = running;
        }
        self.graph = graph;
        self.fingerprints = fingerprints;
        self.publish(!self.running);
    }

    /// Takes notes that are gone (or were just hidden) out of the saved positions.
    fn forget_gone(&self, present: &HashSet<&str>) {
        let Some(path) = &self.cache_path else { return };
        let gone = match &self.cache {
            // The first graph: the file is what an earlier run left.
            Some(c) => c.positions.keys().chain(c.fingerprints.keys()).any(|id| !present.contains(id.as_str())),
            None => self.generation <= 1 || self.graph.id.iter().any(|id| !present.contains(id.as_str())),
        };
        if gone && let Err(e) = PositionCache::keep_only(path, present) {
            eprintln!("layout cache: could not update {} ({e})", path.display());
        }
    }

    fn cache_matches(&self, c: &PositionCache) -> bool {
        c.layout == self.opts.kind.name() && c.cluster_by_tag == self.opts.cluster_by_tag
    }

    fn set_options(&mut self, opts: LayoutOptions) {
        let layout_changed = opts.kind != self.opts.kind || opts.cluster_by_tag != self.opts.cluster_by_tag;
        self.clock = (opts.now_ms, SystemTime::now());
        self.opts = opts;
        self.opts.now_ms = self.today();
        if !layout_changed || self.graph.is_empty() {
            return;
        }
        let previous = self.current();
        let placement = place(&self.graph, &previous, &self.opts);
        let left = self.sim.as_ref().filter(|_| self.running).map_or(0.0, Simulation::alpha);
        let alpha = OPTIONS_ALPHA.max(left);
        self.sim = Some(Simulation::new(&self.graph, &self.opts, placement.x, placement.y, placement.vx, placement.vy, alpha));
        self.fingerprints = self.graph.fingerprints(&self.opts);
        self.running = true;
    }

    /// A batch of ticks (about 8 ms of work), then publish if due.
    fn step(&mut self) {
        let Some(sim) = &mut self.sim else {
            self.running = false;
            return;
        };
        let start = Instant::now();
        while !sim.is_settled() && sim.ticks() < MAX_TICKS && start.elapsed() < Duration::from_millis(8) {
            sim.tick();
        }
        if sim.is_settled() || sim.ticks() >= MAX_TICKS {
            self.running = false;
            // Save first, so whoever reacts to the settled frame finds the cache on disk.
            self.save_cache();
            self.publish(true);
        } else if self.last_publish.elapsed() >= self.publish_every {
            self.publish(false);
        }
    }

    fn publish(&mut self, settled: bool) {
        let Some(sim) = &self.sim else { return };
        let positions = sim.x.iter().zip(&sim.y).map(|(&x, &y)| [x as f32, y as f32]).collect();
        self.last_publish = Instant::now();
        (self.on_frame)(LayoutFrame {
            generation: self.generation,
            ids: self.ids.clone(),
            positions,
            alpha: sim.alpha(),
            settled,
        });
    }

    fn save_cache(&self) {
        let (Some(path), Some(sim)) = (&self.cache_path, &self.sim) else { return };
        let cache = PositionCache {
            version: 0,
            layout: self.opts.kind.name().to_string(),
            cluster_by_tag: self.opts.cluster_by_tag,
            positions: self.graph.id.iter().enumerate().map(|(i, id)| (id.clone(), [sim.x[i] as f32, sim.y[i] as f32])).collect(),
            fingerprints: self.graph.id.iter().cloned().zip(self.fingerprints.iter().copied()).collect(),
        };
        if let Err(e) = cache.save(path) {
            eprintln!("layout cache: could not save {} ({e})", path.display());
        }
    }
}

/// Utility QoS: macOS schedules the thread on efficiency cores where it can and below
/// anything the user is interacting with.
fn lower_priority() {
    #[cfg(target_os = "macos")]
    // SAFETY: plain libc call on the current thread with a valid QoS class.
    unsafe {
        libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_UTILITY, 0);
    }
}
