//! Off-screen render of a tiny graph: background, a link and two notes land where and
//! in the colour they should.

use vw_core::config::Config;
use vw_core::layout::LayoutGraph;
use vw_render::{Framing, Gpu, Look, SceneData, SceneStyle, Theme, build_scene, render_rgba, tag_color};

fn px(rgba: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * w + x) * 4) as usize;
    [rgba[i], rgba[i + 1], rgba[i + 2]]
}

fn close(a: [u8; 3], b: [f32; 3], tol: i32) -> bool {
    a.iter().zip(b).all(|(&a, b)| (i32::from(a) - (b * 255.0).round() as i32).abs() <= tol)
}

#[test]
fn draws_notes_links_and_background() {
    let Some(gpu) = Gpu::headless() else {
        eprintln!("no GPU adapter; skipping");
        return;
    };
    let graph = LayoutGraph {
        id: vec!["a".into(), "b".into()],
        tag: vec![Some("work".into()), None],
        ghost: vec![false, false],
        mtime: vec![0.0, 0.0],
        links: vec![(0, 1)],
        degree: vec![1, 1],
        radius: vec![4.0, 4.0],
    };
    let positions = [[25.0, 30.0], [75.0, 30.0]];
    let style = SceneStyle { background_glow: [0.0; 4], glow: 0.0, vignette: 0.0, grain: 0.0, halos: false, depth_of_field: false, ..SceneStyle::default() };
    let [tr, tg, tb] = tag_color("work");
    let [ar, ag, ab] = style.accent;
    let look = Look {
        node_color: vec![[tr, tg, tb, 0.95], [ar, ag, ab, 0.95]],
        node_radius: vec![6.0, 6.0],
        // Importance 1 makes links full width (1 pt) and full alpha.
        node_importance: vec![1.0, 1.0],
        edge_color: vec![[ar, ag, ab, 1.0]],
        ..Look::default()
    };
    let (w, h) = (200, 120);
    let data = build_scene(&graph, &look, &positions, &Framing::IDENTITY, &style, [w as f32 / 2.0, h as f32 / 2.0]);
    let rgba = render_rgba(&gpu, [w, h], 2.0, &style, &data, 1.0);
    assert!(close(px(&rgba, w, 5, 5), style.background, 2), "background {:?}", px(&rgba, w, 5, 5));
    assert!(close(px(&rgba, w, 50, 60), tag_color("work"), 16), "tagged note {:?}", px(&rgba, w, 50, 60));
    assert!(close(px(&rgba, w, 150, 60), style.accent, 16), "untagged note {:?}", px(&rgba, w, 150, 60));
    assert!(close(px(&rgba, w, 100, 60), style.accent, 6), "link {:?}", px(&rgba, w, 100, 60));
    assert!(close(px(&rgba, w, 100, 90), style.background, 2), "empty space {:?}", px(&rgba, w, 100, 90));
}

/// Longest run of identical pixels in row `y`.
fn longest_run(rgba: &[u8], w: u32, y: u32) -> usize {
    let (mut best, mut run, mut last) = (0, 0, None);
    for x in 0..w {
        let p = Some(px(rgba, w, x, y));
        run = if p == last { run + 1 } else { 1 };
        last = p;
        best = best.max(run);
    }
    best
}

#[test]
fn dark_gradients_do_not_band() {
    let Some(gpu) = Gpu::headless() else { return };
    let (w, h) = (1400, 900);
    for theme in [Theme::NightSky, Theme::AuroraLite, Theme::Pulse, Theme::Default] {
        let style = SceneStyle { grain: 0.0, ..theme.style(&Config::default(), false) };
        let rgba = render_rgba(&gpu, [w, h], 1.0, &style, &SceneData::default(), 1.0);
        // Undithered, one colour step is 50-150 px wide here.
        let runs: Vec<usize> = (0..h).step_by(90).map(|y| longest_run(&rgba, w, y)).collect();
        assert!(runs.iter().all(|&r| r < 40), "{theme:?}: runs {runs:?}");
    }
    // Black stays black: no speckle on an OLED or a deliberately black wallpaper.
    let black = SceneStyle { background: [0.0; 3], background_glow: [0.0; 4], ..SceneStyle::default() };
    let rgba = render_rgba(&gpu, [200, 100], 1.0, &SceneStyle { grain: 0.0, ..black }, &SceneData::default(), 1.0);
    assert!(rgba.chunks(4).all(|p| p[..3] == [0, 0, 0]));
}

#[test]
fn a_black_background_keeps_its_gradient() {
    let Some(gpu) = Gpu::headless() else { return };
    let (w, h) = (300, 200);
    let cfg = Config { background: "#000000".into(), background_gradient: true, vignette: false, grain: false, ..Config::default() };
    let rgba = render_rgba(&gpu, [w, h], 1.0, &Theme::Default.style(&cfg, false), &SceneData::default(), 1.0);
    let centre = px(&rgba, w, 150, 100);
    assert!(centre[2] > 25 && centre[0] > 8, "centre {centre:?}");
    assert_eq!(px(&rgba, w, 2, 2), [0, 0, 0]);
}
