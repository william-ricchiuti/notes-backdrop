use std::sync::mpsc;
use std::time::Duration;

use serde_json::{Value, json};

use super::*;

fn file(v: Value) -> Sanitized {
    sanitize_file(&v).unwrap()
}

fn dropped(v: Value) -> Vec<String> {
    file(v).issues.into_iter().map(|i| i.key).collect()
}

fn patch_ok(v: Value) -> bool {
    sanitize_patch(&v).is_ok()
}

#[test]
fn defaults_round_trip_through_json() {
    let text = serde_json::to_string(&Config::default()).unwrap();
    let back = Config::from_json(&text).unwrap();
    assert!(back.issues.is_empty());
    assert_eq!(back.config, Config::default());
}

#[test]
fn every_enum_value_is_accepted_and_typed() {
    for (key, set) in validate::enum_sets() {
        for v in set {
            let mut c = Config::default();
            c.apply_patch(&json!({ key: v })).unwrap_or_else(|e| panic!("{key}={v}: {e}"));
            match serde_json::to_value(&c).unwrap().get(key) {
                Some(got) => assert_eq!(*got, json!(v)),
                // Native reading keys are left out while at their default.
                None => assert!(matches!((key, *v), ("sourceKind", "auto") | ("nodeSize", "links")), "{key}={v} missing"),
            }
        }
        assert!(!patch_ok(json!({ key: "nope" })), "{key}");
    }
}

#[test]
fn reading_keys_are_native_and_omitted_at_default() {
    // An existing config saves exactly as before: neither key appears.
    let text = serde_json::to_value(Config::default()).unwrap();
    assert!(text.get("sourceKind").is_none() && text.get("nodeSize").is_none());

    let mut c = Config::default();
    let keys = c.apply_patch(&json!({ "sourceKind": "logseq", "nodeSize": "fileSize" })).unwrap();
    assert_eq!(keys.len(), 2);
    assert_eq!(c.source_kind, SourceKind::Logseq);
    assert_eq!(c.node_size, NodeSize::FileSize);
    let saved = serde_json::to_value(&c).unwrap();
    assert_eq!(saved["sourceKind"], "logseq");
    assert_eq!(saved["nodeSize"], "fileSize");
    let opts = c.vault_options();
    assert_eq!(opts.kind, SourceKind::Logseq);
    assert!(opts.size_by_file);
    // Default config: auto, sized by links.
    let opts = Config::default().vault_options();
    assert_eq!(opts.kind, SourceKind::Auto);
    assert!(!opts.size_by_file);

    for bad in [json!("Obsidian"), json!("roam"), json!(1), json!(null)] {
        assert!(!patch_ok(json!({ "sourceKind": bad.clone() })));
        assert_eq!(dropped(json!({ "vaultPath": "/x", "sourceKind": bad, "zoom": 2 })), ["sourceKind"]);
    }
    assert!(!patch_ok(json!({ "nodeSize": "filesize" })));
    let s = file(json!({ "vaultPath": "/x", "sourceKind": "folder", "nodeSize": "fileSize" }));
    assert!(s.issues.is_empty());
    assert_eq!(s.config.source_kind, SourceKind::Folder);
}

#[test]
fn whole_file_drops_only_bad_keys() {
    let s = file(json!({
        "vaultPath": "/v", "accent": "#fff", "zoom": 2, "hubLabelCount": 5.0,
        "port": 0, "refreshMs": 5000, "fastHash": false, "renderer": "webgl", "mystery": 1
    }));
    let keys: Vec<_> = s.issues.iter().map(|i| i.key.as_str()).collect();
    assert_eq!(keys, ["accent", "port"]);
    assert_eq!(s.config.accent, "#7c5cff");
    assert_eq!(s.config.zoom, 2.0);
    assert_eq!(s.config.hub_label_count, 5);
    assert_eq!(s.config.vault_path.as_deref(), Some("/v"));
    // Web-only keys never come back out.
    let out = serde_json::to_value(&s.config).unwrap();
    for k in ["port", "refreshMs", "fastHash", "renderer", "mystery"] {
        assert!(out.get(k).is_none(), "{k}");
    }
}

#[test]
fn file_root_and_vault_path() {
    assert!(matches!(sanitize_file(&json!([])), Err(ConfigError::NotObject)));
    assert!(file(json!({})).config.vault_path.is_none());
    // A file without a motion mode is from before new installs started still.
    assert_eq!(file(json!({ "vaultPath": "/v" })).config.motion_mode, MotionMode::Balanced);
    assert_eq!(dropped(json!({ "vaultPath": "  " })), ["vaultPath"]);
    assert_eq!(dropped(json!({ "vaultPath": 3 })), ["vaultPath"]);
}

#[test]
fn patch_is_all_or_nothing() {
    let mut c = Config::default();
    let err = c.apply_patch(&json!({ "zoom": 2, "accent": "red" })).unwrap_err();
    assert!(matches!(err, ConfigError::Invalid { ref key, .. } if key == "accent"));
    assert_eq!(c, Config::default());
    // Not settable from the settings UI, as on the web.
    for k in ["vaultPath", "port", "mystery"] {
        assert!(matches!(sanitize_patch(&json!({ k: 1 })), Err(ConfigError::UnknownKey(_))), "{k}");
    }
    // Web-only keys are validated, then dropped.
    assert!(!patch_ok(json!({ "refreshMs": 10 })));
    let keys = c.apply_patch(&json!({ "refreshMs": 2000, "ignorePaths": ["x"] })).unwrap();
    assert_eq!(keys, ["ignorePaths"]);
    assert_eq!(c.ignore_paths, ["x"]);
}

#[test]
fn scalar_rules_match_the_web() {
    assert!(patch_ok(json!({ "accent": "#7C5CFF" })));
    assert!(!patch_ok(json!({ "accent": "#7c5cffaa" })));
    assert!(!patch_ok(json!({ "accent": "#7c5cf\n" })));
    assert!(!patch_ok(json!({ "linkOpacity": "0.5" })));
    assert!(!patch_ok(json!({ "linkOpacity": 1.01 })));
    assert!(!patch_ok(json!({ "nodeGlow": 1 })));
    assert!(patch_ok(json!({ "maxRenderedNodes": 1e3 })));
    assert!(!patch_ok(json!({ "hubLabelCount": 5.5 })));
    assert!(!patch_ok(json!({ "accent": null })));
}

#[test]
fn nested_rules_match_the_web() {
    let mut c = Config::default();
    c.apply_patch(&json!({ "labelStyle": { "mode": "glow", "glowColor": "node", "extra": 1 } })).unwrap();
    assert_eq!(c.label_style.mode, Some(LabelStyleMode::Glow));
    assert_eq!(serde_json::to_value(&c.label_style).unwrap(), json!({ "mode": "glow", "glowColor": "node" }));
    assert!(!patch_ok(json!({ "labelStyle": { "backgroundAlpha": 0.95 } })));
    assert!(!patch_ok(json!({ "labelStyle": { "mode": null } })));

    c.apply_patch(&json!({ "safeArea": { "top": 24 } })).unwrap();
    assert_eq!(c.safe_area, SafeArea { top: 24, ..SafeArea::default() });
    assert!(!patch_ok(json!({ "safeArea": { "middle": 1 } })));
    assert!(!patch_ok(json!({ "safeArea": { "top": 1001 } })));

    c.apply_patch(&json!({ "rotate": { "themes": ["riso", "wash"] } })).unwrap();
    assert_eq!(c.rotate, Rotate { themes: vec!["riso".into(), "wash".into()], every_minutes: 60 });
    assert!(!patch_ok(json!({ "rotate": { "themes": ["nope"] } })));
    assert!(!patch_ok(json!({ "rotate": { "themes": vec!["default"; 33] } })));
    assert!(!patch_ok(json!({ "rotate": { "everyMinutes": 0 } })));

    assert!(!patch_ok(json!({ "tagColors": { " ": "#ffffff" } })));
    assert!(!patch_ok(json!({ "tagColors": { "a": "red" } })));
    assert!(!patch_ok(json!({ "ignorePaths": ["ok", " "] })));
}

#[test]
fn focus_note_trims_and_counts_like_js() {
    let mut c = Config::default();
    c.apply_patch(&json!({ "focusNote": "\u{feff}  Home \u{85}" })).unwrap();
    assert_eq!(c.focus_note, "Home \u{85}");
    // 150 emoji are 300 UTF-16 units: the limit exactly.
    assert!(patch_ok(json!({ "focusNote": "😀".repeat(150) })));
    assert!(!patch_ok(json!({ "focusNote": "😀".repeat(151) })));
}

#[test]
fn mappings() {
    let mut c = Config::default();
    c.apply_patch(&json!({ "layout": "galaxy", "clusterByTag": false, "ignorePaths": ["t"], "showUnresolvedLinks": false }))
        .unwrap();
    let l = c.layout_options();
    assert_eq!((l.kind, l.cluster_by_tag), (LayoutKind::Galaxy, false));
    let v = c.vault_options();
    assert_eq!(v.ignore_paths, ["t"]);
    assert!(!v.graph.show_unresolved_links);
    assert_eq!(rgb("#7c5cFF"), Some([0x7c, 0x5c, 0xff]));
    assert_eq!(rgb("7c5cff"), None);
}

#[test]
fn load_save_and_import() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested/config.json");
    let first = load(&path).unwrap();
    assert_eq!(first.config, Config::new_install());
    assert!(import_legacy(&path).unwrap_err().is_not_found());

    let mut c = Config { vault_path: Some("/Users/me/Vault".into()), ..Config::default() };
    c.apply_patch(&json!({ "theme": "riso", "tagColors": { "work": "#ff0000" } })).unwrap();
    save(&path, &c).unwrap();
    assert_eq!(load(&path).unwrap().config, c);
    // No temp file left behind.
    assert_eq!(std::fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);

    let legacy = dir.path().join("old.json");
    std::fs::write(&legacy, r#"{"vaultPath":"/v","port":3000,"renderer":"webgl","theme":"gone","grain":false}"#).unwrap();
    let s = import_legacy(&legacy).unwrap();
    assert_eq!(s.issues.iter().map(|i| i.key.as_str()).collect::<Vec<_>>(), ["theme"]);
    assert!(!s.config.grain);
    assert_eq!(s.config.theme, "default");

    std::fs::write(&legacy, r#"{"name":"obsidian-live-wallpaper","version":"1.3.0","port":3000}"#).unwrap();
    assert!(matches!(import_legacy(&legacy), Err(ConfigError::NotSettings)));

    std::fs::write(&path, "{ not json").unwrap();
    assert!(matches!(load(&path), Err(ConfigError::Json(_))));
}

#[test]
fn watcher_reloads_hand_edits_but_not_its_own_saves() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    save(&path, &Config::default()).unwrap();
    let (tx, rx) = mpsc::channel();
    let w = watch(&path, Config::default(), move |c| {
        let _ = tx.send(c);
    })
    .unwrap();
    std::thread::sleep(Duration::from_millis(300));

    std::fs::write(&path, r#"{"zoom": 2, "accent": "bad"}"#).unwrap();
    let got = rx.recv_timeout(Duration::from_secs(30)).expect("hand edit");
    assert_eq!((got.zoom, got.accent.as_str()), (2.0, "#7c5cff"));

    // Broken JSON is ignored; the next good edit still arrives.
    std::fs::write(&path, "{").unwrap();
    std::thread::sleep(Duration::from_millis(400));
    std::fs::write(&path, r#"{"zoom": 3}"#).unwrap();
    assert_eq!(rx.recv_timeout(Duration::from_secs(30)).expect("second edit").zoom, 3.0);

    let ours = Config { grain: false, ..Config::default() };
    w.save(&ours).unwrap();
    assert!(rx.recv_timeout(Duration::from_millis(800)).is_err(), "own save echoed back");
}

/// The app runs on a new install's config while the file is broken, so a fix that says the
/// same is still news.
#[test]
fn watcher_reports_any_fix_of_a_broken_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    std::fs::write(&path, "{").unwrap();
    let (tx, rx) = mpsc::channel();
    let _w = watch(&path, None, move |c| {
        let _ = tx.send(c);
    })
    .unwrap();
    std::thread::sleep(Duration::from_millis(300));
    save(&path, &Config::new_install()).unwrap();
    assert_eq!(rx.recv_timeout(Duration::from_secs(30)).expect("the fix"), Config::new_install());
}

/// Driven by `parity/config-js.js`: reads cases from `VW_CONFIG_CASES`, writes the Rust
/// verdicts to `VW_CONFIG_OUT`.
#[test]
#[ignore = "run by parity/config-js.js"]
fn parity_dump() {
    let cases: Vec<Value> =
        serde_json::from_str(&std::fs::read_to_string(std::env::var("VW_CONFIG_CASES").unwrap()).unwrap()).unwrap();
    let out: Vec<Value> = cases
        .iter()
        .map(|case| {
            let input = &case["input"];
            match case["kind"].as_str().unwrap() {
                "file" => match sanitize_file(input) {
                    Ok(s) => json!({
                        "ok": true,
                        "issues": s.issues.iter().map(|i| &i.key).collect::<Vec<_>>(),
                        "value": s.config,
                    }),
                    Err(e) => json!({ "ok": false, "error": e.to_string() }),
                },
                _ => match sanitize_patch(input) {
                    Ok(p) => json!({ "ok": true, "value": p }),
                    Err(e) => json!({ "ok": false, "error": e.to_string() }),
                },
            }
        })
        .collect();
    std::fs::write(std::env::var("VW_CONFIG_OUT").unwrap(), serde_json::to_string(&out).unwrap()).unwrap();
}

#[test]
fn app_keys_are_native_and_omitted_while_off() {
    let text = serde_json::to_value(Config::default()).unwrap();
    assert!(text.get("hideMenuBarIcon").is_none() && text.get("showInDock").is_none());

    let mut c = Config::default();
    let keys = c.apply_patch(&json!({ "hideMenuBarIcon": true, "showInDock": true })).unwrap();
    assert_eq!(keys.len(), 2);
    assert!(c.hide_menu_bar_icon && c.show_in_dock);
    let saved = serde_json::to_value(&c).unwrap();
    assert_eq!(saved["hideMenuBarIcon"], true);
    assert_eq!(saved["showInDock"], true);
    assert_eq!(Config::from_json(&saved.to_string()).unwrap().config, c);

    assert!(!patch_ok(json!({ "showInDock": "yes" })));
    assert!(!patch_ok(json!({ "hideMenuBarIcon": 1 })));
}

#[test]
fn a_new_install_is_still_whatever_is_saved_first() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    let running = load(&path).unwrap().config;
    assert_eq!(running.motion_mode, MotionMode::Still);
    // Settings or the config file opened before a folder is picked writes the file first.
    save(&path, &running).unwrap();
    let (c, kept) = save_vault(&path, &running, "/Notes").unwrap();
    assert_eq!((c.motion_mode, c.vault_path.as_deref(), kept), (MotionMode::Still, Some("/Notes"), None));
    assert_eq!(load(&path).unwrap().config, c);
}

#[test]
fn picking_a_folder_keeps_a_broken_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    let broken = r##"{"ignorePaths": ["Private"], "accent": "#123456",}"##;
    std::fs::write(&path, broken).unwrap();
    assert!(load(&path).is_err());
    let (c, kept) = save_vault(&path, &Config::new_install(), "/Notes").unwrap();
    let kept = kept.expect("a copy of the broken file");
    assert_eq!(std::fs::read_to_string(&kept).unwrap(), broken);
    assert_eq!(load(&path).unwrap().config, c);
    // A second broken file in the same second doesn't replace the first copy.
    std::fs::write(&path, "{ again").unwrap();
    let (_, second) = save_vault(&path, &c, "/Notes").unwrap();
    assert_ne!(second.as_ref(), Some(&kept));
    assert_eq!(std::fs::read_to_string(&kept).unwrap(), broken);
}

#[test]
fn picking_a_folder_keeps_the_files_other_settings() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    std::fs::write(&path, "\u{feff}{\"zoom\": 2, \"ignorePaths\": [\"Private\"]}").unwrap();
    let (c, _) = save_vault(&path, &Config::new_install(), "/Notes").unwrap();
    assert_eq!((c.zoom, c.ignore_paths), (2.0, vec!["Private".to_string()]));
}

#[test]
fn one_bad_entry_costs_only_itself() {
    let s = file(json!({ "ignorePaths": ["Private", "", 3, "a/b"], "tagColors": { "a": "#112233", "b": "#fff", "c": "#445566" } }));
    assert_eq!(s.config.ignore_paths, ["Private", "3", "a/b"]);
    assert_eq!(s.config.tag_colors.len(), 2);
    assert_eq!(s.issues.iter().map(|i| i.key.as_str()).collect::<Vec<_>>(), ["ignorePaths", "tagColors"]);
    assert!(s.issues[1].message.contains("tagColors.b"), "{}", s.issues[1].message);
    let s = file(json!({ "ignorePaths": "Private" }));
    assert_eq!((s.config.ignore_paths, s.issues.len()), (vec!["Private".to_string()], 1));
    // Whatever names something hides it.
    let s = file(json!({ "ignorePaths": [["Private"], 2024, null] }));
    assert_eq!((s.config.ignore_paths, s.issues.len()), (vec!["Private".to_string(), "2024".to_string()], 1));
    assert!(file(json!({ "ignorePaths": null })).config.ignore_paths.is_empty());
}

#[test]
fn ignored_paths_that_cant_be_understood_stop_the_file() {
    for bad in [json!({ "Private": true }), json!(true), json!(["Work", { "path": "Private" }]), json!([false])] {
        let e = sanitize_file(&json!({ "vaultPath": "/v", "ignorePaths": bad })).unwrap_err();
        assert!(matches!(e, ConfigError::Invalid { ref key, .. } if key == "ignorePaths"), "{bad}");
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    std::fs::write(&path, r#"{"vaultPath": "/v", "ignorePaths": ["Private"]}"#).unwrap();
    let (tx, rx) = mpsc::channel();
    let _w = watch(&path, load(&path).unwrap().config, move |c| tx.send(c).unwrap()).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let text = r#"{"vaultPath": "/v", "zoom": 2, "ignorePaths": {"Private": true}}"#;
    std::fs::write(&path, text).unwrap();
    assert!(rx.recv_timeout(Duration::from_millis(1500)).is_err(), "the wallpaper keeps the list it has");
    // Picking a folder instead keeps the file, and what it hides.
    let (c, kept) = save_vault(&path, &Config::new_install(), "/v").unwrap();
    assert_eq!(c.ignore_paths, ["Private"]);
    assert_eq!(std::fs::read_to_string(kept.unwrap()).unwrap(), text);
}

#[test]
fn a_second_ignore_list_adds_to_the_first() {
    let s = Config::from_json(r#"{"ignorePaths": ["Private"], "zoom": 1, "zoom": 2, "ignorePaths": ["Work"]}"#).unwrap();
    assert_eq!((s.config.ignore_paths, s.config.zoom), (vec!["Private".to_string(), "Work".into()], 2.0));
    let s = Config::from_json(r#"{"ignorePaths": "Private", "ignorePaths": []}"#).unwrap();
    assert_eq!(s.config.ignore_paths, ["Private"]);
    assert!(Config::from_json("{} x").is_err() && Config::from_json("").is_err());
    assert!(matches!(Config::from_json("[]"), Err(ConfigError::NotObject)));
}

#[test]
fn a_misspelled_setting_is_reported() {
    let s = file(json!({ "ignorepaths": ["Private"], "Zoom": 2, "zoom": 1, "_note": "mine" }));
    assert_eq!(s.issues.len(), 1);
    assert!(s.issues[0].message.ends_with("written ignorePaths"), "{}", s.issues[0].message);
}

#[test]
fn a_broken_file_still_says_what_to_hide() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    for (text, want) in [
        (r#"{"ignorePaths": ["Private", "a \"b\" ]",], "zoom": 2,}"#, vec!["Private", "a \"b\" ]"]),
        ("{\n // mine\n \"ignorePaths\" : [ // two\n \"Private\", \"Work\" ]}", vec!["Private", "Work"]),
        (r##"{"ignorePaths": ["Private", "accent": "#112233"}"##, vec!["Private"]),
        (r#"{"ignorePaths": "Private" "zoom": 2}"#, vec!["Private"]),
        (r#"{"ignorePaths": ["Private", "Wo"#, vec!["Private"]),
        (r#"{"zoom": 2,}"#, vec![]),
    ] {
        std::fs::write(&path, text).unwrap();
        let (c, kept) = save_vault(&path, &Config::new_install(), "/v").unwrap();
        assert_eq!(c.ignore_paths, want, "{text}");
        assert!(kept.is_some());
    }
}

#[cfg(unix)]
#[test]
fn a_linked_config_stays_a_link() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("dotfiles")).unwrap();
    let (real, path) = (dir.path().join("dotfiles/nb.json"), dir.path().join("config.json"));
    std::fs::write(&real, r#"{"zoom": 2}"#).unwrap();
    std::os::unix::fs::symlink(&real, &path).unwrap();
    let (tx, rx) = mpsc::channel();
    let _w = watch(&path, load(&path).unwrap().config, move |c| tx.send(c).unwrap()).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    save(&path, &Config { zoom: 3.0, ..Config::default() }).unwrap();
    assert!(path.is_symlink());
    assert_eq!(rx.recv_timeout(Duration::from_secs(30)).expect("the change is noticed").zoom, 3.0);
    assert_eq!(load(&real).unwrap().config.zoom, 3.0);
}

#[test]
fn saving_keeps_what_the_config_cant_hold() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    let on_disk = || serde_json::from_str::<Value>(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let raw = json!({
        "vaultPath": "/v", "accent": "purple", "grain": true, "futureKey": { "x": 1 }, "refreshMs": 2000,
        "sourceKind": "folder", "ignorePaths": ["Private", 3], "tagColors": { "a": "#112233", "b": "#fff" }
    });
    std::fs::write(&path, raw.to_string()).unwrap();

    let mut c = load(&path).unwrap().config;
    let set = c.apply_patch(&json!({ "grain": false })).unwrap();
    save_set(&path, &c, &set).unwrap();
    let now = on_disk();
    assert_eq!(now["grain"], false);
    for k in ["accent", "futureKey", "refreshMs", "sourceKind", "ignorePaths", "tagColors"] {
        assert_eq!(now[k], raw[k], "{k}");
    }

    // Setting them replaces them; a bad tag colour stays until its own tag is set.
    let set = c
        .apply_patch(&json!({ "accent": "#7c5cff", "sourceKind": "auto", "ignorePaths": [], "tagColors": { "c": "#000000" } }))
        .unwrap();
    save_set(&path, &c, &set).unwrap();
    let now = on_disk();
    assert_eq!((&now["accent"], &now["ignorePaths"]), (&json!("#7c5cff"), &json!([])));
    assert!(now.get("sourceKind").is_none());
    assert_eq!(now["tagColors"], json!({ "b": "#fff", "c": "#000000" }));
    assert_eq!(load(&path).unwrap().config, c);
}

#[test]
fn damaged_presets_are_an_error_not_an_empty_list() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("custom-presets.json");
    assert!(read_presets(&path).unwrap().is_empty());
    std::fs::write(&path, r#"[{"name":"A"},]"#).unwrap();
    assert!(read_presets(&path).is_err());
    std::fs::write(&path, r#"{"name":"A"}"#).unwrap();
    assert!(read_presets(&path).is_err());
    std::fs::write(&path, r#"[null, {"name":"A"}, 3]"#).unwrap();
    assert_eq!(read_presets(&path).unwrap(), [json!({ "name": "A" })]);
}

#[test]
fn home_in_a_typed_path() {
    let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap());
    assert_eq!(vault_dir("~/Notes"), home.join("Notes"));
    assert_eq!(vault_dir("~"), home);
    assert_eq!(vault_dir("~other/x"), std::path::Path::new("~other/x"));
    assert_eq!(vault_dir("/v/~"), std::path::Path::new("/v/~"));
}
