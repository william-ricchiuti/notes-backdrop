//! `themes.json` tells the settings page which settings each style ignores (it hides
//! them). Checked here against what the styles really draw, so the two can't drift.

use serde_json::{Value, json};
use vw_core::config::Config;
use vw_core::layout::LayoutGraph;
use vw_core::vault::sample_graph;
use vw_render::{Framing, LookContext, Theme, derive_look};

const THEMES: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../app/assets/themes.json"));
const NOW: f64 = 1_800_000_000_000.0;

/// Every setting of a look the page offers, with another value than `base`'s.
fn changes() -> Vec<(&'static str, Value)> {
    vec![
        ("accent", json!({ "accent": "#00ff00" })),
        ("background", json!({ "background": "#223344" })),
        ("palette", json!({ "palette": "riso" })),
        ("nodeColorMode", json!({ "nodeColorMode": "folder" })),
        ("recencyDays", json!({ "nodeColorMode": "recency", "recencyDays": 90 })),
        ("tagColors", json!({ "tagColors": { "todo": "#123456" } })),
        ("nodeGlow", json!({ "nodeGlow": false })),
        ("glowIntensity", json!({ "glowIntensity": 0.3 })),
        ("edgeStyle", json!({ "edgeStyle": "curve" })),
        ("edgeColoring", json!({ "edgeColoring": false })),
        ("linkOpacity", json!({ "linkOpacity": 0.7 })),
        ("clusterHalos", json!({ "clusterHalos": false })),
        ("glowBreathing", json!({ "glowBreathing": false })),
        ("glowBreathingSpeed", json!({ "glowBreathingSpeed": 2.0 })),
        ("glowBreathingDepth", json!({ "glowBreathingDepth": 0.4 })),
        ("chromaticBloom", json!({ "chromaticBloom": false })),
        ("chromaticBloomIntensity", json!({ "chromaticBloomIntensity": 1.0 })),
        ("depthOfField", json!({ "depthOfField": false })),
        ("backgroundGradient", json!({ "backgroundGradient": false })),
        ("grain", json!({ "grain": false })),
        ("vignette", json!({ "vignette": true })),
        ("labelFont", json!({ "labelFont": "mono" })),
        ("labelStyle.mode", json!({ "labelStyle": { "mode": "glow" } })),
        ("labelStyle.backgroundAlpha", json!({ "labelStyle": { "backgroundAlpha": 0.2 } })),
        ("hubLabels", json!({ "hubLabels": false })),
        ("hubLabelCount", json!({ "hubLabelCount": 1 })),
        ("labelSource", json!({ "labelSource": "recent" })),
        ("labelMinImportance", json!({ "labelMinImportance": 0.95 })),
        ("focusNote", json!({ "focusNote": "Inbox" })),
    ]
}

/// All that a style draws for a config.
fn drawn(theme: Theme, cfg: &Config) -> String {
    let graph = sample_graph(NOW);
    let layout = LayoutGraph::from_graph(&graph);
    let look = derive_look(&graph, &layout, cfg, &LookContext { now_ms: NOW, light: false });
    let positions: Vec<[f32; 2]> = (0..layout.len())
        .map(|i| {
            let (a, r) = (i as f32 * 2.4, 30.0 * (i as f32).sqrt());
            [500.0 + r * a.cos(), 400.0 + r * a.sin()]
        })
        .collect();
    let style = theme.style(cfg, false);
    let mut scene = theme.build(&layout, &look, &positions, &Framing::IDENTITY, &style, [1000.0, 800.0]);
    for t in &mut scene.text {
        // A label without a plate still carries its colour, fully transparent.
        if t.accent[3] == 0.0 {
            t.accent = [0.0; 4];
        }
    }
    format!("{style:?}{scene:?}")
}

#[test]
fn themes_json_names_exactly_the_settings_each_style_ignores() {
    let themes: Vec<Value> = serde_json::from_str(THEMES).unwrap();
    let mut base = Config::default();
    base.apply_patch(&json!({ "hubLabels": true, "hubLabelCount": 12, "motionMode": "balanced" })).unwrap();
    for t in themes.iter().filter(|t| t["native"] == true) {
        let theme = Theme::from_id(t["id"].as_str().unwrap());
        let listed: Vec<&str> = t["ignores"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let mut ignored = Vec::new();
        for (key, patch) in changes() {
            let (mut from, mut to) = (base.clone(), base.clone());
            // These two only show with another setting on.
            let with = match key {
                "recencyDays" => json!({ "nodeColorMode": "recency" }),
                "edgeColoring" => json!({ "palette": "riso" }),
                _ => json!({}),
            };
            from.apply_patch(&with).unwrap();
            to.apply_patch(&with).unwrap();
            to.apply_patch(&patch).unwrap();
            if drawn(theme, &from) == drawn(theme, &to) {
                ignored.push(key);
            }
        }
        assert_eq!(ignored, listed, "{}", t["id"]);
    }
}
