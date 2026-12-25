//! Reading and writing `config.json`.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::{Config, ConfigError, Sanitized, validate};

/// The app's folder name in `~/Library/Application Support` and `~/Pictures`.
pub const APP_DIR: &str = "Notes Backdrop";

/// `~/Library/Application Support/Notes Backdrop/config.json`, or `None` without `$HOME`.
/// In the App Store build `$HOME` is the sandbox container's `Data` folder.
pub fn default_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").filter(|h| !h.is_empty())?;
    Some(PathBuf::from(home).join("Library/Application Support").join(APP_DIR).join("config.json"))
}

/// Loads the config at `path`. A missing file is a first run and gives
/// [`Config::new_install`]; anything else that stops the file being read is an error.
pub fn load(path: &Path) -> Result<Sanitized, ConfigError> {
    match fs::read_to_string(path) {
        Ok(text) => Config::from_json(&text),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            Ok(Sanitized { config: Config::new_install(), issues: Vec::new() })
        },
        Err(e) => Err(ConfigError::Io(e)),
    }
}

/// Reads an old web-version `config.json`. Its web-only keys are dropped, and so is any
/// key that has since become invalid, so one stale value doesn't block the import.
/// A file with none of our keys (a `package.json` next to it) is refused.
pub fn import_legacy(path: &Path) -> Result<Sanitized, ConfigError> {
    let text = fs::read_to_string(path).map_err(ConfigError::Io)?;
    let loaded = Config::from_json(&text)?;
    match parse(&text) {
        Some(Value::Object(o)) if o.keys().any(|k| validate::known(k)) => Ok(loaded),
        _ => Err(ConfigError::NotSettings),
    }
}

/// Writes `config` atomically. What is in the file and not in `config` stays there: keys
/// this version doesn't know, and values it couldn't use (see [`sanitize_file`]
/// (super::sanitize_file)). A file that can't be parsed is copied aside first.
pub fn save(path: &Path, config: &Config) -> io::Result<()> {
    save_set(path, config, &[]).map(drop)
}

/// [`save`], where the keys in `set` were just set by the user, so they replace whatever
/// the file has for them. Returns the copy made of a file that couldn't be parsed.
pub fn save_set(path: &Path, config: &Config, set: &[String]) -> io::Result<Option<PathBuf>> {
    let Value::Object(mut out) = serde_json::to_value(config).map_err(io::Error::other)? else {
        unreachable!("Config serializes to an object")
    };
    let mut kept = None;
    match fs::read(path) {
        Ok(bytes) => match std::str::from_utf8(&bytes).ok().and_then(parse) {
            Some(Value::Object(old)) => keep_unused(&old, &mut out, set),
            _ if bytes.iter().all(u8::is_ascii_whitespace) => {}
            _ => kept = Some(copy_aside(path, &bytes)?),
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        // It is there and can't be read, so it can't be copied aside either.
        Err(e) => return Err(e),
    }
    write_atomic(path, &Value::Object(out))?;
    Ok(kept)
}

/// The config with `dir` as its folder, saved. Starts from the file, or from `running`
/// when the file is missing or broken. Also returns the copy made of a broken file.
pub fn save_vault(path: &Path, running: &Config, dir: &str) -> io::Result<(Config, Option<PathBuf>)> {
    let mut config = match load(path) {
        Ok(s) if path.exists() => s.config,
        _ => running.clone(),
    };
    config.vault_path = Some(dir.to_string());
    let kept = save_set(path, &config, &["vaultPath".to_string()])?;
    Ok((config, kept))
}

/// `vaultPath` as a folder: a hand-typed `~/Notes` means the home folder's.
pub fn vault_dir(vault_path: &str) -> PathBuf {
    let home = std::env::var_os("HOME").filter(|h| !h.is_empty());
    match (vault_path.strip_prefix('~'), home) {
        (Some(""), Some(home)) => home.into(),
        (Some(rest), Some(home)) if rest.starts_with('/') => PathBuf::from(home).join(rest.trim_start_matches('/')),
        _ => vault_path.into(),
    }
}

/// Reads `custom-presets.json`. No file is no presets; a file that can't be read or isn't
/// a list is an error, so that nothing saves over it.
pub fn read_presets(path: &Path) -> io::Result<Vec<Value>> {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    match serde_json::from_str(text.trim_start_matches('\u{feff}'))? {
        // Anything but an object holds no preset, and the page can't draw it.
        Value::Array(list) => Ok(list.into_iter().filter(Value::is_object).collect()),
        _ => Err(io::Error::new(io::ErrorKind::InvalidData, "not a list of presets")),
    }
}

fn parse(text: &str) -> Option<Value> {
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

/// Copies into `new` what `old` (the file on disk) has and the config can't hold.
fn keep_unused(old: &Map<String, Value>, new: &mut Map<String, Value>, set: &[String]) {
    let was = validate::sanitize_file(&Value::Object(old.clone()))
        .ok()
        .and_then(|s| serde_json::to_value(s.config).ok())
        .unwrap_or_default();
    for (key, raw) in old {
        // Unchanged since it was read: as the user wrote it, usable or not.
        if !validate::keeps(key) || (was.get(key) == new.get(key) && !set.contains(key)) {
            new.insert(key.clone(), raw.clone());
        } else if key == "tagColors"
            && let (Some(raw), Some(colors)) = (raw.as_object(), new.get_mut(key).and_then(Value::as_object_mut))
        {
            for (tag, color) in raw {
                if was["tagColors"].get(tag).is_none() && !colors.contains_key(tag) {
                    colors.insert(tag.clone(), color.clone());
                }
            }
        }
    }
}

/// `config.json` → `config.broken-<unix time>.json`, next to it.
fn copy_aside(path: &Path, bytes: &[u8]) -> io::Result<PathBuf> {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let mut n = secs;
    loop {
        let copy = path.with_file_name(format!("{stem}.broken-{n}.json"));
        match private().create_new(true).open(&copy) {
            Ok(mut f) => {
                f.write_all(bytes)?;
                f.sync_all()?;
                return Ok(copy);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => n += 1,
            Err(e) => return Err(e),
        }
    }
}

/// For writing a file only this user can read: settings hold folder and tag names.
fn private() -> fs::OpenOptions {
    let mut o = fs::OpenOptions::new();
    o.write(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    o
}

/// Writes `value` as pretty JSON: a temp file in the same folder, synced, then renamed over
/// the old one, so a crash or a reader (the watcher, a text editor) never sees half a file.
pub fn write_atomic(path: &Path, value: &Value) -> io::Result<()> {
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let name = path.file_name().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
    let tmp = dir.join(format!(".{}.tmp-{}", name.to_string_lossy(), std::process::id()));
    let mut text = serde_json::to_string_pretty(value).map_err(io::Error::other)?;
    text.push('\n');
    let written = (|| {
        let mut f = private().create(true).truncate(true).open(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        fs::rename(&tmp, path)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_path_is_in_the_app_folder() {
        if let Some(p) = default_path() {
            assert!(p.ends_with("Library/Application Support/Notes Backdrop/config.json"));
        }
    }
}
