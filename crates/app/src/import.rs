//! "Import Web Version Settings…": reads the web version's `config.json` (and the
//! `custom-presets.json` next to it) into this app's config.
//!
//! The web version keeps its config next to wherever it runs: `config.json` in a git
//! checkout, or `notes-backdrop.config.json` (before its rename,
//! `obsidian-live-wallpaper.config.json`) in the folder `npx` ran from. There
//! is no fixed path to look in, so the user picks the file.

use std::fs;
use std::path::{Path, PathBuf};

use rfd::{FileDialog, MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
use serde_json::Value;
use vw_core::config::{self, Config};

/// The settings an import replaced, next to `config.json`. A second import (the first file
/// was the wrong one) must not replace the copy of the settings from before the first.
fn before_import(config_path: &Path) -> PathBuf {
    let copy = |n: usize| match n {
        1 => config_path.with_file_name("config.before-import.json"),
        _ => config_path.with_file_name(format!("config.before-import-{n}.json")),
    };
    (1..).map(copy).find(|p| p.symlink_metadata().is_err()).unwrap_or_else(|| copy(1))
}

/// Asks for the old file, imports it and saves over `config_path`. Returns `true` if
/// the config was written (the config watcher then restyles and rescans).
pub fn run(config_path: &Path, current: &Config) -> bool {
    let Some(file) = FileDialog::new()
        .set_title("Choose the web version's config.json")
        .add_filter("JSON", &["json"])
        .pick_file()
    else {
        return false;
    };
    let imported = match config::import_legacy(&file) {
        Ok(s) => s,
        Err(e) => {
            message(
                MessageLevel::Error,
                "Could not import that file",
                &format!("{}: {e}", file.display()),
            );
            return false;
        }
    };
    let copy = before_import(config_path);
    if config_path.exists() {
        let answer = MessageDialog::new()
            .set_level(MessageLevel::Warning)
            .set_title("Replace your settings?")
            .set_description(format!(
                "Your current settings will be replaced by the ones in {}. A copy of them stays next to config.json as {}.",
                file.display(),
                copy.file_name().unwrap_or_default().to_string_lossy()
            ))
            .set_buttons(MessageButtons::OkCancel)
            .show();
        if answer != MessageDialogResult::Ok {
            return false;
        }
    }
    let (cfg, folder_kept) = merge(imported.config, current);
    if config_path.exists()
        && let Err(e) = fs::copy(config_path, &copy)
    {
        message(MessageLevel::Error, "Could not keep a copy of your current settings", &e.to_string());
        return false;
    }
    if let Err(e) = config::save(config_path, &cfg) {
        message(
            MessageLevel::Error,
            "Could not save the settings",
            &e.to_string(),
        );
        return false;
    }
    let mut presets = import_presets(&file, config_path);
    if presets.is_none()
        && let Some(old) = blocked_presets(&file)
    {
        // In the App Sandbox only the picked file can be read, not the presets next to
        // it: one more pick grants that file too.
        let mut dialog = FileDialog::new()
            .set_title("Also import your custom presets: select custom-presets.json and click Open")
            .add_filter("JSON", &["json"]);
        if let Some(dir) = old.parent() {
            dialog = dialog.set_directory(dir);
        }
        if let Some(picked) = dialog.pick_file() {
            presets = import_presets_file(&picked, config_path);
        }
    }
    let mut notes = Vec::new();
    if let Some(n) = presets.filter(|n| *n > 0) {
        notes.push(format!("{n} custom preset(s) added."));
    }
    if !imported.issues.is_empty() {
        let keys: Vec<&str> = imported.issues.iter().map(|i| i.key.as_str()).collect();
        notes.push(format!(
            "Skipped (not valid): {}.",
            keys.join(", ")
        ));
    }
    if let Err(e) = config::read_presets(&presets_path(config_path)) {
        notes.push(format!("Custom presets were not added: this app's custom-presets.json can't be read ({e})."));
    }
    if folder_kept {
        notes.push("The folder in that file isn't on this Mac, so your current folder stays.".into());
    } else if cfg.vault_path.is_none() {
        notes.push("No folder is chosen yet. Use Choose Folder… to pick one.".into());
    } else if cfg.vault_path.as_deref().is_some_and(|p| !config::vault_dir(p).is_dir()) {
        notes.push(
            "The folder in that file wasn't found; use Choose Folder… to pick it.".into(),
        );
    }
    message(MessageLevel::Info, "Settings imported", &notes.join("\n"));
    true
}

/// The imported config, with what the web version's file can't know from `current`: this
/// app's own settings, and the folder when the file has none or one that isn't on this Mac.
/// While the folder stays the same, what is hidden in it stays hidden.
/// Also returns whether the file's folder was passed over like that.
pub fn merge(mut imported: Config, current: &Config) -> (Config, bool) {
    let missing = imported.vault_path.as_deref().is_some_and(|p| !config::vault_dir(p).is_dir());
    let keep = current.vault_path.is_some() && (missing || imported.vault_path.is_none());
    if keep {
        imported.vault_path = current.vault_path.clone();
    }
    if keep || same_folder(&imported, current) {
        for p in &current.ignore_paths {
            if !imported.ignore_paths.contains(p) {
                imported.ignore_paths.push(p.clone());
            }
        }
        if imported.source_kind == Default::default() {
            imported.source_kind = current.source_kind;
        }
    }
    if imported.node_size == Default::default() {
        imported.node_size = current.node_size;
    }
    imported.hide_menu_bar_icon |= current.hide_menu_bar_icon;
    imported.show_in_dock |= current.show_in_dock;
    (imported, keep && missing)
}

fn same_folder(a: &Config, b: &Config) -> bool {
    let real = |c: &Config| c.vault_path.as_deref().map(config::vault_dir).and_then(|p| p.canonicalize().ok());
    real(a).is_some_and(|p| Some(p) == real(b))
}

/// Adds the old `custom-presets.json` (if any) to ours; a preset whose name we already
/// have keeps our version. Returns how many were added, `None` if there was nothing to read.
fn import_presets(old_config: &Path, config_path: &Path) -> Option<usize> {
    import_presets_file(&old_config.parent()?.join("custom-presets.json"), config_path)
}

/// The web version's `custom-presets.json` next to `old_config`, if it is there but can't
/// be read (the sandbox allows looking at it, not reading it).
fn blocked_presets(old_config: &Path) -> Option<PathBuf> {
    let old = old_config.parent()?.join("custom-presets.json");
    let denied = old.is_file() && fs::File::open(&old).is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied);
    denied.then_some(old)
}

fn import_presets_file(old: &Path, config_path: &Path) -> Option<usize> {
    let ours = presets_path(config_path);
    if old == ours {
        return None;
    }
    let incoming = read_array(old)?;
    // Ours can't be read: adding to it would replace what is in it.
    let mut list = config::read_presets(&ours).ok()?;
    let added = merge_presets(&mut list, incoming);
    if added > 0 {
        config::write_atomic(&ours, &Value::Array(list)).ok()?;
    }
    Some(added)
}

fn presets_path(config_path: &Path) -> PathBuf {
    config_path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .join("custom-presets.json")
}

fn read_array(path: &Path) -> Option<Vec<Value>> {
    config::read_presets(path).ok().filter(|_| path.exists())
}

/// Appends each named preset from `incoming` that `list` doesn't have yet.
pub fn merge_presets(list: &mut Vec<Value>, incoming: Vec<Value>) -> usize {
    let mut added = 0;
    for p in incoming {
        let Some(name) = p.get("name").and_then(Value::as_str).map(str::to_owned) else {
            continue;
        };
        if list
            .iter()
            .any(|q| q.get("name").and_then(Value::as_str) == Some(name.as_str()))
        {
            continue;
        }
        list.push(p);
        added += 1;
    }
    added
}

fn message(level: MessageLevel, title: &str, text: &str) {
    MessageDialog::new()
        .set_level(level)
        .set_title(title)
        .set_description(text)
        .set_buttons(MessageButtons::Ok)
        .show();
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keeps_current_vault_when_import_has_none() {
        let current = Config {
            vault_path: Some("/v".into()),
            ..Config::default()
        };
        let imported = config::Config::from_json(r##"{"theme":"aurora","accent":"#ff0000"}"##)
            .unwrap()
            .config;
        let (cfg, _) = merge(imported, &current);
        assert_eq!(cfg.vault_path.as_deref(), Some("/v"));
        assert_eq!(cfg.theme, "aurora");
    }

    #[test]
    fn a_folder_from_another_computer_doesnt_replace_a_working_one() {
        let current = Config {
            vault_path: Some("/v".into()),
            ignore_paths: vec!["Private".into()],
            hide_menu_bar_icon: true,
            node_size: config::NodeSize::FileSize,
            ..Config::default()
        };
        let imported = Config { vault_path: Some("/not/on/this/mac".into()), ignore_paths: vec!["x".into()], ..Config::default() };
        let (cfg, kept) = merge(imported.clone(), &current);
        assert!(kept);
        assert_eq!(cfg.vault_path.as_deref(), Some("/v"));
        assert_eq!(cfg.ignore_paths, ["x", "Private"], "hidden folders stay hidden");
        assert!(cfg.hide_menu_bar_icon && cfg.node_size == config::NodeSize::FileSize);
        // Nothing to keep: the file's folder may be on a drive that isn't attached.
        let (cfg, kept) = merge(imported, &Config::default());
        assert!(!kept);
        assert_eq!(cfg.vault_path.as_deref(), Some("/not/on/this/mac"));
    }

    #[test]
    fn imported_vault_wins() {
        let current = Config {
            vault_path: Some("/v".into()),
            ..Config::default()
        };
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().to_str().map(str::to_owned);
        let imported = Config { vault_path: old.clone(), ..Config::default() };
        assert_eq!(merge(imported, &current).0.vault_path, old);
    }

    #[test]
    fn importing_for_the_same_folder_keeps_what_is_hidden() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().to_str().unwrap();
        let current =
            Config { vault_path: Some(path.into()), ignore_paths: vec!["Private".into()], ..Config::default() };
        let imported = Config { vault_path: Some(format!("{path}/")), ignore_paths: vec!["x".into()], ..Config::default() };
        let (cfg, kept) = merge(imported, &current);
        assert_eq!((cfg.ignore_paths, kept), (vec!["x".to_string(), "Private".into()], false));
    }

    #[test]
    fn a_second_import_keeps_the_first_copy() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config.json");
        assert_eq!(before_import(&config), dir.path().join("config.before-import.json"));
        fs::write(before_import(&config), "first").unwrap();
        assert_eq!(before_import(&config), dir.path().join("config.before-import-2.json"));
    }

    #[test]
    fn web_only_keys_are_reported_not_fatal() {
        let s =
            config::Config::from_json(r#"{"port":3000,"refreshMs":500,"theme":"riso"}"#).unwrap();
        assert_eq!(s.config.theme, "riso");
    }

    #[test]
    fn presets_merge_by_name() {
        let mut list = vec![json!({"name": "Mine", "accent": "#000000"})];
        let added = merge_presets(
            &mut list,
            vec![
                json!({"name": "Mine", "accent": "#ffffff"}),
                json!({"name": "Old"}),
                json!({"x": 1}),
            ],
        );
        assert_eq!(added, 1);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0]["accent"], "#000000");
    }

    #[test]
    fn import_file_end_to_end() {
        let dir = std::env::temp_dir().join(format!("vw-import-{}", std::process::id()));
        let (old, new) = (dir.join("web"), dir.join("native"));
        fs::create_dir_all(&old).unwrap();
        fs::write(
            old.join("config.json"),
            r#"{"vaultPath":"/notes","theme":"wash","port":3001}"#,
        )
        .unwrap();
        fs::write(
            old.join("custom-presets.json"),
            r#"[{"name":"Dusk","custom":true,"config":{}}]"#,
        )
        .unwrap();
        let s = config::import_legacy(&old.join("config.json")).unwrap();
        let (cfg, _) = merge(s.config, &Config::default());
        config::save(&new.join("config.json"), &cfg).unwrap();
        assert_eq!(
            import_presets(&old.join("config.json"), &new.join("config.json")),
            Some(1)
        );
        // Readable (not sandboxed) or missing: nothing to ask for.
        assert_eq!(blocked_presets(&old.join("config.json")), None);
        assert_eq!(blocked_presets(&dir.join("nowhere/config.json")), None);
        let back = config::load(&new.join("config.json")).unwrap().config;
        assert_eq!(back.vault_path.as_deref(), Some("/notes"));
        assert_eq!(back.theme, "wash");
        assert_eq!(
            read_array(&new.join("custom-presets.json")).unwrap().len(),
            1
        );
        fs::remove_dir_all(&dir).unwrap();
    }
}
