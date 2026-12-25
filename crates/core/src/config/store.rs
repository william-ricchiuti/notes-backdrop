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
            Some(old) if let Some(was) = used(&old) => keep_unused(old, &was, &mut out, set),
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
/// when the file is missing or broken. What a broken file still says should be hidden stays
/// hidden. Also returns the copy made of a broken file.
pub fn save_vault(path: &Path, running: &Config, dir: &str) -> io::Result<(Config, Option<PathBuf>)> {
    let mut config = match load(path) {
        Ok(s) if path.exists() => s.config,
        _ => {
            let mut c = running.clone();
            let text = fs::read(path).unwrap_or_default();
            for p in salvage_ignored(&String::from_utf8_lossy(&text)) {
                if !c.ignore_paths.contains(&p) {
                    c.ignore_paths.push(p);
                }
            }
            c
        }
    };
    config.vault_path = Some(dir.to_string());
    let kept = save_set(path, &config, &["vaultPath".to_string()])?;
    Ok((config, kept))
}

/// The names in the `ignorePaths` of a file that isn't valid JSON (a stray comma, a comment)
/// or whose `ignorePaths` has the wrong shape: every string in its value, up to where the
/// list ends or the next setting starts.
fn salvage_ignored(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("\"ignorePaths\"") {
        rest = &rest[at + "\"ignorePaths\"".len()..];
        let Some(mut value) = rest.trim_start().strip_prefix(':') else { continue };
        let mut open = Vec::new();
        loop {
            value = value.trim_start();
            let Some(c) = value.chars().next() else { break };
            if c == '"' {
                let mut strings = serde_json::Deserializer::from_str(value).into_iter::<String>();
                let Some(Ok(name)) = strings.next() else { break };
                value = &value[strings.byte_offset()..];
                // In a list that was never closed, the next setting's name.
                if open.last() != Some(&'{') && value.trim_start().starts_with(':') {
                    break;
                }
                if !name.trim().is_empty() {
                    out.push(name);
                }
            } else {
                match c {
                    '[' | '{' => open.push(c),
                    ']' | '}' => drop(open.pop()),
                    _ => {}
                }
                value = &value[c.len_utf8()..];
            }
            if open.is_empty() {
                break;
            }
        }
    }
    out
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
    parse_text(text).ok()
}

/// The config a file's content gives, as JSON; `None` for one that [`load`] refuses.
fn used(file: &Value) -> Option<Value> {
    serde_json::to_value(validate::sanitize_file(file).ok()?.config).ok()
}

/// A config file's JSON. A name that is there twice counts once, the last one, as in every
/// JSON reader; but two `ignorePaths` lists are joined, or a list pasted in at the end would
/// quietly show what the first one hides.
pub(super) fn parse_text(text: &str) -> serde_json::Result<Value> {
    struct Root;
    impl<'de> serde::de::Visitor<'de> for Root {
        type Value = Map<String, Value>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a JSON object")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut out = Map::new();
            while let Some((key, mut value)) = map.next_entry::<String, Value>()? {
                if key == "ignorePaths"
                    && let Some(first) = out.remove(&key)
                    && first != value
                {
                    let list = |v| if let Value::Array(l) = v { l } else { vec![v] };
                    value = Value::Array(list(first).into_iter().chain(list(value)).collect());
                }
                out.insert(key, value);
            }
            Ok(out)
        }
    }
    // Some editors start the file with a byte order mark.
    let text = text.trim_start_matches('\u{feff}');
    if !text.trim_start().starts_with('{') {
        return serde_json::from_str(text);
    }
    let mut de = serde_json::Deserializer::from_str(text);
    let map = serde::Deserializer::deserialize_map(&mut de, Root)?;
    de.end()?;
    Ok(Value::Object(map))
}

/// Copies into `new` what `old` (the file on disk) has and the config can't hold.
/// `was` is the config that `old` gave.
fn keep_unused(old: Value, was: &Value, new: &mut Map<String, Value>, set: &[String]) {
    let Value::Object(old) = old else { return };
    for (key, raw) in old {
        // Unchanged since it was read: as the user wrote it, usable or not.
        if !validate::keeps(&key) || (was.get(&key) == new.get(&key) && !set.contains(&key)) {
            new.insert(key, raw);
        } else if key == "tagColors"
            && let (Some(raw), Some(colors)) = (raw.as_object(), new.get_mut(&key).and_then(Value::as_object_mut))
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
pub(crate) fn private() -> fs::OpenOptions {
    let mut o = fs::OpenOptions::new();
    o.write(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    o
}

/// Writes `value` as pretty JSON: a temp file in the same folder, synced, then renamed over
/// the old one, so a crash or a reader (the watcher, a text editor) never sees half a file.
/// A link (a config kept with other dotfiles) stays one: the file it leads to is replaced.
pub fn write_atomic(path: &Path, value: &Value) -> io::Result<()> {
    let target = if path.is_symlink() { fs::canonicalize(path).ok() } else { None };
    let path = target.as_deref().unwrap_or(path);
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
