//! Draws the settings window's preset and theme pictures with this app's own renderer,
//! from a made-up graph (no real notes):
//!   cargo run --release -p vw-render --example thumbnails -- <out dir>
//! writes presets/<name>.png and themes/<id>.png; `packaging/thumbnails.sh` runs it and
//! puts the JPEGs in crates/app/assets. The web-only presets (their `theme` isn't one
//! the app draws) are skipped.
use std::collections::HashMap;
use std::path::Path;

use vw_core::config::Config;
use vw_core::layout::{LayoutGraph, Simulation, place, settle};
use vw_core::vault::{Graph, Link, Node};
use vw_render::{Framing, FramingOptions, Gpu, LookContext, Theme, derive_look, render_rgba, write_png};

const NOW_MS: f64 = 1.8e12;
const NOTES: usize = 260;
/// Drawn at twice the thumbnail's size, then halved. Fewer points than a real screen,
/// so dots and links still read in a small picture.
const PIXELS_PER_POINT: f32 = 1.7;

/// Small, repeatable random numbers (an LCG), 0..1.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 40) as f64 / (1u64 << 24) as f64
    }
    fn below(&mut self, n: usize) -> usize {
        ((self.next() * n as f64) as usize).min(n - 1)
    }
}

/// Seven topics around a hub note each, a few cross-links, some notes on their own.
fn sample() -> Graph {
    let topics = [("Projects", 56), ("Reading", 48), ("Garden", 40), ("Travel", 34), ("Recipes", 28), ("Music", 22), ("Ideas", 16)];
    let mut rng = Rng(20_261_225);
    let mut g = Graph::default();
    let node = |id: String, topic: Option<&str>, rng: &mut Rng| Node {
        id,
        label: None,
        tag: topic.map(str::to_lowercase),
        tags: None,
        mtime: Some(NOW_MS - rng.next().powi(2) * 3.0e10),
        folder: topic.map(Into::into),
        ghost: false,
        weight: None,
    };
    let link = |a: &Node, b: &Node| Link { source: a.id.clone(), target: b.id.clone() };
    let mut hubs = Vec::new();
    for (topic, count) in topics {
        let first = g.nodes.len();
        hubs.push(first);
        for k in 0..count {
            let id = if k == 0 { topic.to_string() } else { format!("{topic} {k}") };
            g.nodes.push(node(id, Some(topic), &mut rng));
            if k == 0 {
                continue;
            }
            // Half to the hub, the rest to an earlier note of the topic.
            let to = if rng.next() < 0.5 { first } else { first + rng.below(k) };
            g.links.push(link(&g.nodes[first + k], &g.nodes[to]));
            if rng.next() < 0.25 {
                let to = rng.below(first + k);
                g.links.push(link(&g.nodes[first + k], &g.nodes[to]));
            }
        }
    }
    for (a, b) in [(0, 1), (0, 2), (0, 3), (1, 4), (2, 5), (3, 6), (4, 6)] {
        g.links.push(link(&g.nodes[hubs[a]], &g.nodes[hubs[b]]));
    }
    for k in g.nodes.len()..NOTES {
        g.nodes.push(node(format!("Note {k}"), None, &mut rng));
    }
    g
}

fn draw(gpu: &Gpu, graph: &Graph, cfg: &Config, [w, h]: [u32; 2], out: &Path) {
    let layout = LayoutGraph::from_graph(graph);
    let opts = cfg.layout_options();
    let p = place(&layout, &HashMap::new(), &opts);
    let mut sim = Simulation::new(&layout, &opts, p.x, p.y, p.vx, p.vy, 1.0);
    settle(&mut sim, 600);
    let positions: Vec<[f32; 2]> = sim.x.iter().zip(&sim.y).map(|(&x, &y)| [x as f32, y as f32]).collect();
    let big = [w * 2, h * 2];
    let points = big.map(|v| v as f32 / PIXELS_PER_POINT);
    let framing = Framing::fit_graph(&positions, &layout.degree, points[0], points[1], &FramingOptions::from_config(cfg));
    let theme = Theme::from_config(cfg);
    let style = theme.style(cfg, false);
    let look = derive_look(graph, &layout, cfg, &LookContext { now_ms: NOW_MS, light: false });
    let data = theme.build(&layout, &look, &positions, &framing, &style, points);
    let rgba = render_rgba(gpu, big, PIXELS_PER_POINT, &style, &data, 1.0);
    // Halve: the average of each 2 x 2 block.
    let mut small = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h as usize {
        for x in 0..w as usize {
            for k in 0..4 {
                let at = |dx: usize, dy: usize| u32::from(rgba[((y * 2 + dy) * big[0] as usize + x * 2 + dx) * 4 + k]);
                small.push(((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8);
            }
        }
    }
    write_png(out, [w, h], 1.0, &small).expect("write");
    eprintln!("{}", out.display());
}

fn main() {
    let out = std::env::args().nth(1).expect("usage: thumbnails <out dir>");
    let out = Path::new(&out);
    for dir in ["presets", "themes"] {
        std::fs::create_dir_all(out.join(dir)).expect("out dir");
    }
    let gpu = Gpu::headless().expect("gpu");
    let graph = sample();
    let list: serde_json::Value = serde_json::from_str(include_str!("../../app/assets/presets.json")).expect("presets.json");
    for p in list.as_array().expect("a list") {
        let mut cfg = Config::default();
        cfg.apply_patch(&p["config"]).expect("preset applies");
        if cfg.theme != "default" && Theme::from_config(&cfg) == Theme::Default {
            continue;
        }
        let file = p["thumbnail"].as_str().and_then(|t| Path::new(t).file_stem()?.to_str()).expect("thumbnail").to_string();
        draw(&gpu, &graph, &cfg, [640, 360], &out.join("presets").join(file + ".png"));
    }
    for id in ["default", "night-sky", "aurora-lite", "ink-paper", "pulse"] {
        let cfg = Config { theme: id.into(), ..Config::default() };
        draw(&gpu, &graph, &cfg, [640, 415], &out.join("themes").join(format!("{id}.png")));
    }
}
