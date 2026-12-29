//! First launch after the rename: Notes Backdrop was called Constellate, with the bundle id
//! `com.williamricchiuti.vaultwallpaper`. This copies that install's settings to the new
//! places once. It only ever copies: the old folder and the old preferences are left exactly
//! as they were, so going back to the old app loses nothing.
//!
//! - `~/Library/Application Support/Constellate/` → `~/Library/Application Support/Notes Backdrop/`
//!   (config, custom presets, layout cache), only while the new folder has no `config.json`.
//! - The old preferences domain (Sparkle's update-check choices) → the new one, only while
//!   the new one is empty.
//!
//! The App Store build keeps the old bundle id: its store record ("Constellate: Graph Wallpaper",
//! live since 2026-12-11) can't change it. So it is the same app to macOS, with the same sandbox
//! container, preferences and login item; only the folder name inside the container changed.
//! For it this copies the container's `Constellate` folder to `Notes Backdrop` (and does nothing
//! else: there is no other domain to copy and no other app to warn about).
//!
//! Not migrated: exported PNGs stay in `~/Pictures/Constellate/` (they're the user's files);
//! Start at Login belongs to the old app and has to be turned on again; the settings window's
//! light/dark choice lives in WebKit storage keyed by the old bundle id.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use objc2_app_kit::NSRunningApplication;
use objc2_foundation::{NSBundle, NSString, NSUserDefaults};

/// The old app's bundle id (Constellate, and Vault Wallpaper before it).
pub const OLD_BUNDLE_ID: &str = "com.williamricchiuti.vaultwallpaper";
/// The old app's folder in `~/Library/Application Support`.
pub const OLD_APP_DIR: &str = "Constellate";
/// Its name before that (Vault Wallpaper builds, including early App Store builds). Used only
/// when there is no `Constellate` folder.
pub const OLDER_APP_DIR: &str = "Vault Wallpaper";
/// The old app's name, for the messages.
const OLD_NAME: &str = "Constellate";
/// Written into the new folder once everything is copied, so it runs only once.
pub const MARKER: &str = ".migrated-from-constellate";
/// In the new folder while a copy isn't complete: the next launch copies what is missing,
/// although there is a `config.json` by then.
pub const UNFINISHED: &str = ".migrating-from-constellate";

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// No old folder: nothing to do (and no marker written, so a later old install still counts).
    NoOldData,
    /// The marker is there: done on an earlier launch.
    AlreadyDone,
    /// The new folder already had a config, so nothing was copied; the marker is written.
    NewConfigExists,
    /// These files were copied (paths relative to the folder).
    Copied(Vec<PathBuf>),
    /// Some couldn't be: `first` is the first launch that tried. Tried again next launch.
    Incomplete { copied: Vec<PathBuf>, failed: Vec<(PathBuf, String)>, first: bool },
}

/// Copies everything in `old` that `new` doesn't have yet into `new`, once. Never removes or
/// changes anything in `old`, and never overwrites a file in `new`. A linked file (settings
/// kept with other dotfiles) is copied as a file; links to folders are skipped.
pub fn copy_support(old: &Path, new: &Path) -> io::Result<Outcome> {
    if new.join(MARKER).exists() {
        return Ok(Outcome::AlreadyDone);
    }
    if !old.is_dir() {
        return Ok(Outcome::NoOldData);
    }
    fs::create_dir_all(new)?;
    let unfinished = new.join(UNFINISHED);
    let first = !unfinished.exists();
    let outcome = if first && new.join("config.json").exists() {
        Outcome::NewConfigExists
    } else {
        // Written before the copy, so a crash or a full disk half way is noticed too.
        fs::write(&unfinished, "")?;
        let (mut copied, mut failed) = (Vec::new(), Vec::new());
        copy_tree(old, new, Path::new(""), &mut copied, &mut failed);
        if !failed.is_empty() {
            return Ok(Outcome::Incomplete { copied, failed, first });
        }
        Outcome::Copied(copied)
    };
    let note = match &outcome {
        Outcome::Copied(files) => format!("copied from {} on first launch: {}\n", old.display(), files.len()),
        _ => format!("not copied from {}: this folder already had a config.json\n", old.display()),
    };
    fs::write(new.join(MARKER), note)?;
    let _ = fs::remove_file(unfinished);
    Ok(outcome)
}

/// One file that can't be copied doesn't stop the others.
fn copy_tree(old_root: &Path, new_root: &Path, rel: &Path, copied: &mut Vec<PathBuf>, failed: &mut Vec<(PathBuf, String)>) {
    let entries = fs::read_dir(old_root.join(rel)).and_then(|d| d.collect::<Result<Vec<_>, _>>());
    let mut entries = match entries {
        Ok(e) => e,
        Err(e) => return failed.push((rel.to_path_buf(), e.to_string())),
    };
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let rel = rel.join(entry.file_name());
        let target = new_root.join(&rel);
        let done = entry.file_type().and_then(|kind| {
            if kind.is_dir() {
                fs::create_dir_all(&target)?;
                copy_tree(old_root, new_root, &rel, copied, failed);
            } else if (kind.is_file() || kind.is_symlink() && entry.path().is_file()) && !target.exists() {
                // Copy to a temporary name first, so a half-written file is never taken as real.
                let tmp = target.with_extension("migrating.tmp");
                let moved = fs::copy(entry.path(), &tmp).and_then(|_| fs::rename(&tmp, &target));
                if moved.is_err() {
                    let _ = fs::remove_file(&tmp);
                }
                moved?;
                copied.push(rel.clone());
            }
            Ok(())
        });
        if let Err(e) = done {
            failed.push((rel, e.to_string()));
        }
    }
}

/// Copies the old preferences domain into this app's, if this app's is still empty.
/// Returns whether it copied. Does nothing when not running from a bundle (cargo run).
fn copy_preferences() -> bool {
    let Some(new_id) = NSBundle::mainBundle().bundleIdentifier() else { return false };
    if new_id.to_string() == OLD_BUNDLE_ID {
        return false;
    }
    let defaults = NSUserDefaults::standardUserDefaults();
    if defaults.persistentDomainForName(&new_id).is_some_and(|d| d.count() > 0) {
        return false;
    }
    match defaults.persistentDomainForName(&NSString::from_str(OLD_BUNDLE_ID)) {
        Some(old) if old.count() > 0 => {
            // SAFETY: the dictionary came from persistentDomainForName, so its types are right.
            unsafe { defaults.setPersistentDomain_forName(&old, &new_id) };
            true
        }
        _ => false,
    }
}

/// The app with the old bundle id that is running right now, if any: its name as macOS shows
/// it, and its file name. Constellate, or the App Store's Notes Backdrop, which kept the id.
fn old_app_running() -> Option<(Option<String>, Option<String>)> {
    let app = NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(OLD_BUNDLE_ID)).firstObject()?;
    let file = app.bundleURL().and_then(|u| u.lastPathComponent()).map(|n| n.to_string());
    Some((app.localizedName().map(|n| n.to_string()), file))
}

/// Runs the one-time migration for the default config location `new_dir`, then warns if the
/// old app is still running. Call it before the config is loaded.
/// The old app's folder in `parent` (Application Support): `Constellate`, else `Vault Wallpaper`,
/// else `Constellate` (which doesn't exist, so there is nothing to copy).
fn old_dir_in(parent: &Path) -> PathBuf {
    [OLD_APP_DIR, OLDER_APP_DIR]
        .iter()
        .map(|d| parent.join(d))
        .find(|d| d.is_dir())
        .unwrap_or_else(|| parent.join(OLD_APP_DIR))
}

/// Whether this build still has the old bundle id (the App Store build).
fn same_app_as_old() -> bool {
    NSBundle::mainBundle().bundleIdentifier().is_some_and(|id| id.to_string() == OLD_BUNDLE_ID)
}

pub fn run(new_dir: &Path) {
    let Some(new_parent) = new_dir.parent() else { return };
    let old_dir = old_dir_in(new_parent);
    let same_app = same_app_as_old();
    let first = !new_dir.join(MARKER).exists() && !new_dir.join(UNFINISHED).exists();
    let outcome = copy_support(&old_dir, new_dir);
    let prefs = !same_app
        && first
        && matches!(outcome, Ok(Outcome::Copied(_) | Outcome::NewConfigExists | Outcome::Incomplete { .. }))
        && copy_preferences();
    match &outcome {
        Ok(Outcome::Copied(files)) if same_app => {
            eprintln!("migrate: copied {} file(s) from {} (same app)", files.len(), old_dir.display());
            crate::desktop::notice(
                &format!("{OLD_NAME} is now Notes Backdrop"),
                "Same app, new name. Your settings, presets, folder and Start at Login carry on as before.",
            );
        }
        Ok(Outcome::Copied(files)) => {
            eprintln!("migrate: copied {} file(s) from {} (prefs: {prefs})", files.len(), old_dir.display());
            crate::desktop::notice(
                &format!("Your {OLD_NAME} settings were copied"),
                &format!(
                    "{OLD_NAME} is now called Notes Backdrop. Your settings, presets and layout were copied \
                     from {OLD_NAME}; its own files were left where they were. If you used Start at Login, \
                     turn it on again from the menu-bar icon."
                ),
            );
        }
        Ok(Outcome::Incomplete { copied, failed, first }) => {
            eprintln!("migrate: copied {} file(s) from {}, not {failed:?}", copied.len(), old_dir.display());
            if *first {
                let names: Vec<String> = failed.iter().map(|(p, e)| format!("{} ({e})", p.display())).collect();
                crate::desktop::notice(
                    &format!("Some {OLD_NAME} settings weren't copied"),
                    &format!(
                        "Not copied: {}. They are still in {}, and Notes Backdrop tries again each time it starts.",
                        names.join(", "),
                        old_dir.display()
                    ),
                );
            }
        }
        Ok(_) => {}
        Err(e) => eprintln!("migrate: could not copy {}: {e}", old_dir.display()),
    }
    if !same_app && let Some((name, file)) = old_app_running() {
        let (title, text) = vw_core::rules::other_app_notice(name.as_deref(), file.as_deref());
        crate::desktop::notice(&title, &text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(p: &Path, text: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    #[test]
    fn copies_everything_once_and_leaves_the_old_folder_alone() {
        let t = tempfile::tempdir().unwrap();
        let (old, new) = (t.path().join(OLD_APP_DIR), t.path().join("Notes Backdrop"));
        write(&old.join("config.json"), r#"{"vaultPath":"/v"}"#);
        write(&old.join("custom-presets.json"), "[]");
        write(&old.join("sub/x.bin"), "x");

        let got = copy_support(&old, &new).unwrap();
        assert_eq!(
            got,
            Outcome::Copied(vec!["config.json".into(), "custom-presets.json".into(), PathBuf::from("sub/x.bin")])
        );
        assert_eq!(fs::read_to_string(new.join("config.json")).unwrap(), r#"{"vaultPath":"/v"}"#);
        assert!(new.join(MARKER).exists());
        // The old files are all still there, unchanged.
        assert_eq!(fs::read_to_string(old.join("config.json")).unwrap(), r#"{"vaultPath":"/v"}"#);
        assert!(old.join("custom-presets.json").exists() && old.join("sub/x.bin").exists());
        assert!(!old.join(MARKER).exists());

        // Second launch: nothing more, even if the old config changed since.
        write(&old.join("config.json"), r#"{"vaultPath":"/other"}"#);
        assert_eq!(copy_support(&old, &new).unwrap(), Outcome::AlreadyDone);
        assert_eq!(fs::read_to_string(new.join("config.json")).unwrap(), r#"{"vaultPath":"/v"}"#);
    }

    #[test]
    fn a_file_that_fails_is_copied_on_a_later_launch() {
        let t = tempfile::tempdir().unwrap();
        let (old, new) = (t.path().join(OLD_APP_DIR), t.path().join("Notes Backdrop"));
        write(&old.join("config.json"), "{}");
        write(&old.join("custom-presets.json"), "[]");
        write(&old.join("sub/x.bin"), "x");
        // In the way of the presets' temporary copy: that one file can't be written.
        fs::create_dir_all(new.join("custom-presets.migrating.tmp")).unwrap();
        match copy_support(&old, &new).unwrap() {
            Outcome::Incomplete { copied, failed, first: true } => {
                assert_eq!(copied, [PathBuf::from("config.json"), PathBuf::from("sub/x.bin")]);
                assert_eq!(failed[0].0, PathBuf::from("custom-presets.json"));
            }
            other => panic!("{other:?}"),
        }
        assert!(!new.join(MARKER).exists());
        assert!(matches!(copy_support(&old, &new).unwrap(), Outcome::Incomplete { first: false, .. }));

        fs::remove_dir(new.join("custom-presets.migrating.tmp")).unwrap();
        write(&new.join("config.json"), "changed since");
        assert_eq!(copy_support(&old, &new).unwrap(), Outcome::Copied(vec!["custom-presets.json".into()]));
        assert_eq!(fs::read_to_string(new.join("config.json")).unwrap(), "changed since");
        assert!(new.join(MARKER).exists() && !new.join(UNFINISHED).exists());
    }

    #[test]
    fn copies_a_linked_config() {
        let t = tempfile::tempdir().unwrap();
        let (old, new) = (t.path().join(OLD_APP_DIR), t.path().join("Notes Backdrop"));
        write(&t.path().join("dotfiles/config.json"), r#"{"vaultPath":"/v"}"#);
        fs::create_dir_all(&old).unwrap();
        let link = |to: &str, at: &str| std::os::unix::fs::symlink(t.path().join(to), old.join(at)).unwrap();
        link("dotfiles/config.json", "config.json");
        link("dotfiles", "folder");
        link("nowhere", "dangling");
        assert_eq!(copy_support(&old, &new).unwrap(), Outcome::Copied(vec!["config.json".into()]));
        assert_eq!(fs::read_to_string(new.join("config.json")).unwrap(), r#"{"vaultPath":"/v"}"#);
        assert!(!new.join("config.json").is_symlink());
    }

    #[test]
    fn never_overwrites_an_existing_new_config() {
        let t = tempfile::tempdir().unwrap();
        let (old, new) = (t.path().join(OLD_APP_DIR), t.path().join("Notes Backdrop"));
        write(&old.join("config.json"), "old");
        write(&new.join("config.json"), "new");
        assert_eq!(copy_support(&old, &new).unwrap(), Outcome::NewConfigExists);
        assert_eq!(fs::read_to_string(new.join("config.json")).unwrap(), "new");
        assert!(new.join(MARKER).exists());
        assert_eq!(fs::read_to_string(old.join("config.json")).unwrap(), "old");
    }

    #[test]
    fn prefers_constellate_then_vault_wallpaper() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(old_dir_in(t.path()), t.path().join("Constellate"), "neither exists");
        fs::create_dir(t.path().join("Vault Wallpaper")).unwrap();
        assert_eq!(old_dir_in(t.path()), t.path().join("Vault Wallpaper"));
        fs::create_dir(t.path().join("Constellate")).unwrap();
        assert_eq!(old_dir_in(t.path()), t.path().join("Constellate"), "the newer name wins");
    }

    #[test]
    fn nothing_to_do_without_an_old_folder() {
        let t = tempfile::tempdir().unwrap();
        let new = t.path().join("Notes Backdrop");
        assert_eq!(copy_support(&t.path().join(OLD_APP_DIR), &new).unwrap(), Outcome::NoOldData);
        assert!(!new.exists(), "no folder or marker is made when there's nothing to copy");
    }

    #[test]
    fn keeps_a_file_the_new_folder_already_has() {
        let t = tempfile::tempdir().unwrap();
        let (old, new) = (t.path().join(OLD_APP_DIR), t.path().join("Notes Backdrop"));
        write(&old.join("config.json"), "old config");
        write(&old.join("layout.json"), "old layout");
        write(&new.join("layout.json"), "new layout");
        assert_eq!(copy_support(&old, &new).unwrap(), Outcome::Copied(vec!["config.json".into()]));
        assert_eq!(fs::read_to_string(new.join("layout.json")).unwrap(), "new layout");
    }
}
