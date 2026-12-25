//! The settings page's backend: `parser.js`'s `createRequestHandler`, answered in-process.
//!
//! Every request from the page arrives here through the `vw://app` custom scheme. Routes,
//! status codes, error bodies and file formats match the web version, so `settings.html`
//! runs almost unchanged:
//!
//! | Request | Answer |
//! |---|---|
//! | `GET /`, `/settings.html` | the page |
//! | `GET /presets.json`, `/presets/<id>.jpg` | the built-in presets this app can draw, and their thumbnails |
//! | `GET /themes/<id>.jpg` | native theme previews |
//! | `GET /api/config` | the config on disk, minus `vaultPath` |
//! | `POST /api/config` | validate a patch (all or nothing), save atomically, return the new config |
//! | `GET /api/problems` | what is wrong in `config.json` and `custom-presets.json`, as lines of text |
//! | `GET /api/defaults` | what "Reset to defaults" sets: a new install's config, minus the folder's own settings |
//! | `GET /api/themes` | `[{ id, name, description, dark, native?, preview? }]` for each of [`config::THEMES`], native themes first |
//! | `GET /api/tags` | `{ tag: noteCount }`, supplied by the app ([`Backend::tags`]) |
//! | `GET /api/folder` | the folder on show: path, detected kind and why, cap ([`FolderInfo`], supplied by the app) |
//! | `GET/POST/DELETE /api/custom-presets` | the `custom-presets.json` sidecar |
//!
//! Not served: `/events` (SSE; the window pushes changes with `evaluate_script` instead),
//! `/api/state`, `/api/note-of-hour`, `/graph.json` and the wallpaper page itself.

use std::borrow::Cow;
use std::cell::RefCell;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use vw_core::config::{self, Config, ConfigError};
use vw_core::vault::{MAX_FILES, SourceKind};
use wry::http::{Method, Request, Response, StatusCode, header};

const SETTINGS_HTML: &[u8] = include_bytes!("../../assets/settings.html");
const PRESETS_JSON: &str = include_str!("../../assets/presets.json");
const THEMES_JSON: &str = include_str!("../../assets/themes.json");

macro_rules! thumbnails {
    ($($id:literal),* $(,)?) => {
        &[$(($id, include_bytes!(concat!("../../assets/presets/", $id, ".jpg")))),*]
    };
}

/// Preset thumbnails, 640x360 JPEG (converted from the web version's PNGs to keep the
/// binary small).
const THUMBNAILS: &[(&str, &[u8])] = thumbnails!(
    "abyss",
    "ambient",
    "aurora",
    "bauhaus",
    "blueprint",
    "botanical",
    "celestial",
    "confetti",
    "constellation",
    "contrast",
    "crystalline",
    "dense",
    "ink",
    "led",
    "library",
    "metro",
    "mist",
    "mycelium",
    "neon",
    "parchment",
    "phosphor",
    "pixel",
    "plain",
    "riso",
    "sketch",
    "stained-glass",
    "stitch",
    "survey",
    "synapse",
    "synthwave",
    "territories",
    "topographic",
    "vapor",
    "wash",
);

/// Native theme previews, 640x416 JPEG: the real-vault renders from
/// `cargo run --release -p vw-render --example render_vault -- <vault> out.png --theme <id> --size 1512 982 1`,
/// downscaled with `sips -Z 640 -s format jpeg -s formatOptions 78`. A theme listed in
/// `themes.json` without an image here gets no `preview`.
const THEME_PREVIEWS: &[(&str, &[u8])] = &[
    ("default", include_bytes!("../../assets/themes/default.jpg")),
    ("night-sky", include_bytes!("../../assets/themes/night-sky.jpg")),
    ("aurora-lite", include_bytes!("../../assets/themes/aurora-lite.jpg")),
    ("ink-paper", include_bytes!("../../assets/themes/ink-paper.jpg")),
    ("pulse", include_bytes!("../../assets/themes/pulse.jpg")),
];

/// What the settings page shows about the folder on the wallpaper. The default is "no
/// folder chosen" (the sample graph).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FolderInfo {
    /// The chosen folder (`~` for the home folder); `None` while the sample graph shows.
    pub path: Option<String>,
    /// What the folder was read as (never `Auto`); `None` until it has been scanned.
    pub kind: Option<SourceKind>,
    /// Why `kind` was chosen ("found logseq/config.edn", "set in settings").
    pub reason: String,
    /// The folder has more files than the cap; the graph holds the first ones.
    pub capped: bool,
    /// Why the folder isn't shown (the menu's status line), if it isn't.
    pub problem: Option<String>,
}

impl FolderInfo {
    /// `GET /api/folder`. `kinds` lists the "Read as" choices so the page's labels come
    /// from [`SourceKind::label`].
    pub fn to_json(&self) -> Value {
        json!({
            "path": self.path,
            "sample": self.path.is_none(),
            "kind": self.kind.map(SourceKind::name),
            "kindLabel": self.kind.map(SourceKind::label),
            "reason": self.reason,
            "capped": self.capped,
            "maxFiles": MAX_FILES,
            "problem": self.problem,
            "kinds": SourceKind::ALL.iter().map(|k| json!({ "id": k.name(), "label": k.label() })).collect::<Vec<_>>(),
        })
    }
}

/// What the handler reads and writes. Shared between the web view's protocol handler and
/// [`SettingsWindow`](super::SettingsWindow).
pub struct Backend {
    pub config_path: PathBuf,
    /// Tag name and note count, from the live graph. Empty until the app supplies them.
    pub tags: Vec<(String, usize)>,
    /// The folder on show, supplied by the app.
    pub folder: FolderInfo,
    /// Text typed on the page and not saved yet, as a config patch.
    pending: Option<Value>,
    /// The config as last read.
    last: RefCell<Option<Config>>,
}

type Reply = Response<Cow<'static, [u8]>>;

impl Backend {
    pub fn new(config_path: PathBuf) -> Self {
        Backend {
            config_path,
            tags: Vec::new(),
            folder: FolderInfo::default(),
            pending: None,
            last: RefCell::default(),
        }
    }

    /// The page's word on what is typed in its text boxes and not saved yet (`{}`: nothing).
    pub fn set_pending(&mut self, patch: &str) {
        self.pending = serde_json::from_str(patch).ok().filter(|v: &Value| v.as_object().is_some_and(|o| !o.is_empty()));
    }

    /// Saves what was typed and never left its box: the window is closing. An ignored folder
    /// typed just before Cmd+W must not stay on the desktop.
    pub fn save_pending(&mut self) {
        let Some(patch) = self.pending.take() else { return };
        let saved = self.read_config().and_then(|mut cfg| {
            let set = cfg.apply_patch(&patch)?;
            config::save_set(&self.config_path, &cfg, &set).map_err(ConfigError::Io)
        });
        if let Err(e) = saved {
            eprintln!("settings: the last text typed wasn't saved: {e}");
        }
    }

    /// `custom-presets.json` next to the config file, as on the web. For the default
    /// config that is `~/Library/Application Support/Notes Backdrop/custom-presets.json`.
    pub fn presets_path(&self) -> PathBuf {
        let dir = self
            .config_path
            .parent()
            .filter(|d| !d.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        dir.join("custom-presets.json")
    }

    pub fn handle(&self, req: &Request<Vec<u8>>) -> Reply {
        let path = req.uri().path();
        let method = req.method();
        if method == Method::OPTIONS {
            return empty(StatusCode::NO_CONTENT);
        }
        match (method, path) {
            (&Method::GET, "/" | "/settings.html") => {
                asset("text/html; charset=utf-8", SETTINGS_HTML)
            }
            (&Method::GET, "/presets.json") => ok_json(&presets()),
            (_, "/favicon.ico") => empty(StatusCode::NO_CONTENT),
            (&Method::GET, "/api/config") => match self.read_config() {
                Ok(c) => ok_json(&safe_config(&c)),
                Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
            },
            (&Method::POST, "/api/config") => self.post_config(req),
            (&Method::GET, "/api/problems") => ok_json(&self.problems()),
            (&Method::GET, "/api/defaults") => ok_json(&defaults()),
            (&Method::GET, "/api/themes") => ok_json(&themes()),
            (&Method::GET, "/api/tags") => ok_json(&self.tags_json()),
            (&Method::GET, "/api/folder") => ok_json(&self.folder.to_json()),
            (_, "/api/custom-presets") => self.custom_presets(req),
            (&Method::GET, p) => {
                let image = |dir: &str, list: &[(&str, &'static [u8])]| {
                    let id = p.strip_prefix(dir)?.strip_suffix(".jpg")?;
                    list.iter().find(|(n, _)| *n == id).map(|(_, b)| *b)
                };
                match image("/presets/", THUMBNAILS).or_else(|| image("/themes/", THEME_PREVIEWS)) {
                    Some(bytes) => asset("image/jpeg", bytes),
                    None => not_found(),
                }
            }
            _ => not_found(),
        }
    }

    fn read_config(&self) -> Result<Config, ConfigError> {
        // Deleted (or being replaced) while the page is open: the app goes on with the
        // settings it has, and so does the page. A save of the defaults would lose the
        // folder and what is hidden in it.
        if let Some(c) = self.last.borrow().as_ref().filter(|_| !self.config_path.exists()) {
            return Ok(c.clone());
        }
        let config = config::load(&self.config_path)?.config;
        *self.last.borrow_mut() = Some(config.clone());
        Ok(config)
    }

    /// What the user should know about their hand edits: they see the page, not stderr.
    fn problems(&self) -> Value {
        let mut out = Vec::new();
        match config::load(&self.config_path) {
            Ok(s) => out.extend(s.issues.iter().map(|i| format!("Not used from config.json: {}", i.message))),
            Err(e) => out.push(format!("config.json can't be read, so changes here can't be saved until it is fixed: {e}")),
        }
        if let Err(e) = config::read_presets(&self.presets_path()) {
            out.push(presets_message(&e));
        }
        json!(out)
    }

    /// Re-reads the file on every save, so a hand edit made while the window is open is
    /// kept rather than overwritten by a stale copy.
    fn post_config(&self, req: &Request<Vec<u8>>) -> Reply {
        let body = match json_body(req) {
            Ok(v) => v,
            Err((status, message)) => return error(status, &message),
        };
        let mut cfg = match self.read_config() {
            Ok(c) => c,
            // Don't replace a file we can't read (e.g. a broken hand edit) with defaults.
            Err(e) => {
                return error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("can't read the config file: {e}"),
                );
            }
        };
        let set = match cfg.apply_patch(&body) {
            Ok(keys) => keys,
            Err(e) => return error(StatusCode::BAD_REQUEST, &patch_message(&e)),
        };
        if let Err(e) = config::save_set(&self.config_path, &cfg, &set) {
            return error(
                StatusCode::INTERNAL_SERVER_ERROR,
                &format!("save failed: {e}"),
            );
        }
        ok_json(&safe_config(&cfg))
    }

    fn tags_json(&self) -> Value {
        // TODO(app): the tag list comes from the live vault graph; the app supplies it
        // with `SettingsWindow::set_tags`. Until then this is `{}` and the page says
        // "No tags found in vault".
        Value::Object(
            self.tags
                .iter()
                .map(|(t, n)| (t.clone(), Value::from(*n)))
                .collect(),
        )
    }

    fn custom_presets(&self, req: &Request<Vec<u8>>) -> Reply {
        let path = self.presets_path();
        // A file that can't be read is left alone: saving would drop the presets in it.
        let mut list = match config::read_presets(&path) {
            Ok(l) => l,
            Err(e) => return error(StatusCode::INTERNAL_SERVER_ERROR, &presets_message(&e)),
        };
        match *req.method() {
            Method::GET => ok_json(&Value::Array(list)),
            Method::POST => {
                let body = match json_body(req) {
                    Ok(v) => v,
                    Err((status, message)) => return error(status, &message),
                };
                let name = match body.get("name") {
                    Some(Value::String(s)) if s.encode_utf16().count() <= 60 => {
                        s.trim().to_string()
                    }
                    _ => {
                        return error(
                            StatusCode::BAD_REQUEST,
                            "name must be a string of at most 60 characters",
                        );
                    }
                };
                if name.is_empty() {
                    return error(StatusCode::BAD_REQUEST, "name is required");
                }
                let patch = match config::sanitize_patch(body.get("config").unwrap_or(&json!({}))) {
                    Ok(p) => p,
                    Err(e) => return error(StatusCode::BAD_REQUEST, &patch_message(&e)),
                };
                let current = self.read_config().unwrap_or_default();
                let pick = |key: &str, fallback: &str| {
                    patch
                        .get(key)
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .unwrap_or(fallback)
                        .to_string()
                };
                let entry = json!({
                    "name": name,
                    "description": "Custom preset",
                    "accent": pick("accent", &current.accent),
                    "background": pick("background", &current.background),
                    "custom": true,
                    "config": Value::Object(patch.clone()),
                });
                list.retain(|p| p.get("name").and_then(Value::as_str) != Some(name.as_str()));
                list.push(entry);
                self.write_presets(&path, list)
            }
            Method::DELETE => {
                let name = query_param(req.uri().query().unwrap_or(""), "name").unwrap_or_default();
                list.retain(|p| p.get("name").and_then(Value::as_str) != Some(name.as_str()));
                self.write_presets(&path, list)
            }
            _ => error(StatusCode::METHOD_NOT_ALLOWED, "method not allowed"),
        }
    }

    fn write_presets(&self, path: &Path, list: Vec<Value>) -> Reply {
        let list = Value::Array(list);
        match config::write_atomic(path, &list) {
            Ok(()) => ok_json(&list),
            Err(e) => error(StatusCode::BAD_REQUEST, &e.to_string()),
        }
    }
}

/// `buildSafeConfig`: everything but `vaultPath` (and `port`, which the native config
/// doesn't have).
fn safe_config(cfg: &Config) -> Value {
    let mut v = serde_json::to_value(cfg).unwrap_or(Value::Object(Map::new()));
    if let Some(o) = v.as_object_mut() {
        o.remove("vaultPath");
        // The file leaves these out at their defaults. The page always gets them, so that
        // a reset or a pasted copy sets them too.
        for (key, default) in [("sourceKind", json!("auto")), ("nodeSize", json!("links"))] {
            o.entry(key).or_insert(default);
        }
        for key in ["hideMenuBarIcon", "showInDock"] {
            o.entry(key).or_insert(json!(false));
        }
    }
    v
}

/// What "Reset to defaults" posts back: a new install's config, without what belongs to the
/// chosen folder. Resetting `ignorePaths` would put hidden folders back on the desktop.
fn defaults() -> Value {
    let mut v = safe_config(&Config::new_install());
    if let Some(o) = v.as_object_mut() {
        o.remove("ignorePaths");
        o.remove("sourceKind");
    }
    v
}

/// The built-in presets this app can draw. `presets.json` also has the web version's other
/// styles, whose pictures show looks that would come out as Breathing Glow here.
fn presets() -> Value {
    let all: Vec<Value> = serde_json::from_str(PRESETS_JSON).unwrap_or_default();
    let themes = themes();
    let native = |id: &str| themes.as_array().is_some_and(|t| t.iter().any(|t| t["id"] == id && t["native"] == true));
    all.into_iter().filter(|p| native(p["config"]["theme"].as_str().unwrap_or("default"))).collect()
}

/// The theme list in `themes.json` order (native themes first, then the web version's,
/// whose names and descriptions come from its `themes/*.js` headers), limited to the ids
/// the native config accepts. Any accepted id missing from the file is appended bare.
/// The page shows the native ones; web ids only render the default look natively.
fn themes() -> Value {
    let all: Vec<Value> = serde_json::from_str(THEMES_JSON).unwrap_or_default();
    let id_of = |t: &Value| t.get("id").and_then(Value::as_str).map(str::to_owned);
    let mut out: Vec<Value> = all
        .into_iter()
        .filter(|t| id_of(t).is_some_and(|id| config::THEMES.contains(&id.as_str())))
        .map(|mut t| {
            let id = id_of(&t).unwrap_or_default();
            if let Some(o) = t.as_object_mut()
                && !THEME_PREVIEWS.iter().any(|(n, _)| *n == id)
            {
                o.remove("preview");
            }
            t
        })
        .collect();
    for id in config::THEMES {
        if !out.iter().any(|t| id_of(t).as_deref() == Some(id)) {
            out.push(json!({ "id": id, "name": id, "description": "", "dark": true }));
        }
    }
    Value::Array(out)
}

/// A JSON request body. Like the web version: 415 unless the header is exactly
/// `application/json`, 400 if the body doesn't parse.
fn json_body(req: &Request<Vec<u8>>) -> Result<Value, (StatusCode, String)> {
    let ct = req
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok());
    if ct != Some("application/json") {
        return Err((
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "Content-Type must be application/json".into(),
        ));
    }
    serde_json::from_slice(req.body())
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("invalid JSON: {e}")))
}

fn presets_message(e: &io::Error) -> String {
    format!("custom-presets.json can't be read, so your saved presets are missing and new ones can't be saved: {e}")
}

fn patch_message(e: &ConfigError) -> String {
    match e {
        ConfigError::NotObject => "request body must be a JSON object".to_string(),
        other => other.to_string(),
    }
}

/// `URLSearchParams.get`: the first `key=value`, percent- and `+`-decoded.
fn query_param(query: &str, key: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        (decode(k) == key).then(|| decode(v))
    })
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                match u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16)
                {
                    Ok(v) => {
                        out.push(v);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn respond(status: StatusCode, content_type: &str, body: Cow<'static, [u8]>) -> Reply {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CACHE_CONTROL, "no-store")
        .header("X-Content-Type-Options", "nosniff")
        .body(body)
        .expect("static headers are valid")
}

fn asset(content_type: &str, bytes: &'static [u8]) -> Reply {
    respond(StatusCode::OK, content_type, Cow::Borrowed(bytes))
}

fn ok_json(v: &Value) -> Reply {
    respond(
        StatusCode::OK,
        "application/json",
        Cow::Owned(serde_json::to_vec(v).unwrap_or_default()),
    )
}

fn error(status: StatusCode, message: &str) -> Reply {
    respond(
        status,
        "application/json",
        Cow::Owned(serde_json::to_vec(&json!({ "error": message })).unwrap_or_default()),
    )
}

fn empty(status: StatusCode) -> Reply {
    respond(status, "text/plain", Cow::Borrowed(&[]))
}

fn not_found() -> Reply {
    respond(
        StatusCode::NOT_FOUND,
        "text/plain",
        Cow::Borrowed(b"Not found"),
    )
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn temp_backend(tag: &str) -> Backend {
        let dir =
            std::env::temp_dir().join(format!("vw-settings-test-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Backend::new(dir.join("config.json"))
    }

    fn req(method: &str, uri: &str, body: Option<Value>) -> Request<Vec<u8>> {
        let mut b = Request::builder().method(method).uri(uri);
        if body.is_some() {
            b = b.header("Content-Type", "application/json");
        }
        b.body(
            body.map(|v| serde_json::to_vec(&v).unwrap())
                .unwrap_or_default(),
        )
        .unwrap()
    }

    fn body(r: &Reply) -> Value {
        serde_json::from_slice(r.body()).unwrap()
    }

    #[test]
    fn serves_page_presets_and_thumbnails() {
        let b = temp_backend("assets");
        assert_eq!(
            b.handle(&req("GET", "vw://app/settings.html", None))
                .status(),
            200
        );
        let presets = body(&b.handle(&req("GET", "vw://app/presets.json", None)));
        for p in presets.as_array().unwrap() {
            let thumb = p["thumbnail"].as_str().unwrap();
            let r = b.handle(&req("GET", &format!("vw://app{thumb}"), None));
            assert_eq!(r.status(), 200, "{thumb}");
        }
        assert_eq!(
            b.handle(&req("GET", "vw://app/presets/nope.jpg", None))
                .status(),
            404
        );
        assert_eq!(
            b.handle(&req("GET", "vw://app/graph.json", None)).status(),
            404
        );
    }

    #[test]
    fn config_round_trip_and_validation() {
        let b = temp_backend("config");
        let cfg = body(&b.handle(&req("GET", "vw://app/api/config", None)));
        assert!(cfg.get("vaultPath").is_none());
        assert_eq!(cfg["accent"], Config::default().accent);

        let r = b.handle(&req(
            "POST",
            "vw://app/api/config",
            Some(json!({ "accent": "#123456", "particles": true })),
        ));
        assert_eq!(r.status(), 200);
        assert_eq!(body(&r)["accent"], "#123456");
        let on_disk = config::load(&b.config_path).unwrap().config;
        assert_eq!(on_disk.accent, "#123456");
        assert!(on_disk.particles);

        let r = b.handle(&req(
            "POST",
            "vw://app/api/config",
            Some(json!({ "accent": "red", "particles": false })),
        ));
        assert_eq!(r.status(), 400);
        assert!(body(&r)["error"].as_str().unwrap().contains("hex"));
        let r = b.handle(&req(
            "POST",
            "vw://app/api/config",
            Some(json!({ "bogus": 1 })),
        ));
        assert_eq!(body(&r)["error"], "unknown config key: bogus");
        assert!(
            config::load(&b.config_path).unwrap().config.particles,
            "rejected patch must not save"
        );

        let mut no_ct = req("POST", "vw://app/api/config", Some(json!({})));
        no_ct.headers_mut().remove("Content-Type");
        assert_eq!(b.handle(&no_ct).status(), 415);
        let _ = fs::remove_dir_all(b.config_path.parent().unwrap());
    }

    #[test]
    fn every_builtin_preset_applies() {
        let b = temp_backend("presets-apply");
        let presets = body(&b.handle(&req("GET", "vw://app/presets.json", None)));
        for p in presets.as_array().unwrap() {
            let mut patch = p["config"].clone();
            patch.as_object_mut().unwrap().remove("tagColors");
            let r = b.handle(&req("POST", "vw://app/api/config", Some(patch)));
            assert_eq!(
                r.status(),
                200,
                "{}: {}",
                p["name"],
                String::from_utf8_lossy(r.body())
            );
        }
        let _ = fs::remove_dir_all(b.config_path.parent().unwrap());
    }

    #[test]
    fn defaults_reset_is_accepted() {
        let b = temp_backend("defaults");
        let defaults = body(&b.handle(&req("GET", "vw://app/api/defaults", None)));
        assert_eq!(defaults["motionMode"], "still", "reset keeps motion off");
        let r = b.handle(&req(
            "POST",
            "vw://app/api/config",
            Some(json!({ "ignorePaths": ["Private"], "hideMenuBarIcon": true, "nodeSize": "fileSize", "sourceKind": "folder" })),
        ));
        assert_eq!(r.status(), 200);
        assert_eq!(
            b.handle(&req("POST", "vw://app/api/config", Some(defaults)))
                .status(),
            200
        );
        let after = config::load(&b.config_path).unwrap().config;
        assert_eq!(after.ignore_paths, ["Private"], "hidden folders stay hidden");
        assert_eq!(after.source_kind, SourceKind::Folder);
        assert!(!after.hide_menu_bar_icon && after.node_size == config::NodeSize::Links);
        let _ = fs::remove_dir_all(b.config_path.parent().unwrap());
    }

    #[test]
    fn builtin_presets_are_ones_the_app_draws() {
        let list = presets();
        let list = list.as_array().unwrap();
        assert_eq!(list.len(), 18);
        let keys = |p: &Value| p["config"].as_object().unwrap().keys().cloned().collect::<Vec<_>>();
        for p in list {
            assert_eq!(p["config"]["theme"], "default", "{}", p["name"]);
            // The same keys in each, or one look's settings stay behind in the next.
            assert_eq!(keys(p), keys(&list[0]), "{}", p["name"]);
        }
    }

    #[test]
    fn text_typed_just_before_closing_is_saved() {
        let mut b = temp_backend("pending");
        config::save(&b.config_path, &Config { zoom: 2.0, ..Config::default() }).unwrap();
        b.set_pending(r#"{"ignorePaths":["Priv"]}"#);
        b.set_pending(r#"{"ignorePaths":["Private"],"focusNote":"Home"}"#);
        b.save_pending();
        let c = config::load(&b.config_path).unwrap().config;
        assert_eq!((c.ignore_paths, c.focus_note.as_str(), c.zoom), (vec!["Private".to_string()], "Home", 2.0));
        // Saved by the page itself: nothing is left to do.
        b.set_pending(r#"{"focusNote":"x"}"#);
        b.set_pending("{}");
        b.save_pending();
        assert_eq!(config::load(&b.config_path).unwrap().config.focus_note, "Home");
        // A file that can't be read is left alone.
        fs::write(&b.config_path, "{ broken").unwrap();
        b.set_pending(r#"{"focusNote":"x"}"#);
        b.save_pending();
        assert_eq!(fs::read_to_string(&b.config_path).unwrap(), "{ broken");
    }

    #[test]
    fn a_config_deleted_under_the_open_page_loses_nothing() {
        let b = temp_backend("deleted");
        let before =
            Config { vault_path: Some("/v".into()), ignore_paths: vec!["Private".into()], ..Config::default() };
        config::save(&b.config_path, &before).unwrap();
        assert_eq!(b.handle(&req("GET", "/api/config", None)).status(), StatusCode::OK);
        fs::remove_file(&b.config_path).unwrap();
        assert_eq!(body(&b.handle(&req("GET", "/api/config", None)))["ignorePaths"], json!(["Private"]));
        assert_eq!(b.handle(&req("POST", "/api/config", Some(json!({ "zoom": 2 })))).status(), StatusCode::OK);
        assert_eq!(config::load(&b.config_path).unwrap().config, Config { zoom: 2.0, ..before });
    }

    #[test]
    fn hand_edit_mistakes_are_reported_and_kept() {
        let b = temp_backend("mistakes");
        fs::create_dir_all(b.config_path.parent().unwrap()).unwrap();
        fs::write(&b.config_path, r##"{"tagColors": {"a": "#112233", "b": "#fff"}, "newKey": 1}"##).unwrap();
        let damaged = r#"[{"name":"A"},]"#;
        fs::write(b.presets_path(), damaged).unwrap();
        let problems = body(&b.handle(&req("GET", "vw://app/api/problems", None)));
        assert_eq!(problems.as_array().unwrap().len(), 2, "{problems}");
        assert_eq!(b.handle(&req("POST", "vw://app/api/config", Some(json!({ "grain": false })))).status(), 200);
        let saved: Value = serde_json::from_str(&fs::read_to_string(&b.config_path).unwrap()).unwrap();
        assert_eq!((&saved["tagColors"]["b"], &saved["newKey"]), (&json!("#fff"), &json!(1)));

        let save = json!({ "name": "B", "config": {} });
        assert_eq!(b.handle(&req("POST", "vw://app/api/custom-presets", Some(save))).status(), 500);
        assert_eq!(b.handle(&req("DELETE", "vw://app/api/custom-presets?name=A", None)).status(), 500);
        assert_eq!(fs::read_to_string(b.presets_path()).unwrap(), damaged);
        let _ = fs::remove_dir_all(b.config_path.parent().unwrap());
    }

    #[test]
    fn custom_presets_crud() {
        let b = temp_backend("custom");
        assert_eq!(
            body(&b.handle(&req("GET", "vw://app/api/custom-presets", None))),
            json!([])
        );
        let r = b.handle(&req(
            "POST",
            "vw://app/api/custom-presets",
            Some(json!({ "name": " My preset ", "config": { "accent": "#abcdef" } })),
        ));
        assert_eq!(r.status(), 200);
        let list = body(&r);
        assert_eq!(list[0]["name"], "My preset");
        assert_eq!(list[0]["accent"], "#abcdef");
        assert_eq!(list[0]["background"], Config::default().background);
        assert_eq!(list[0]["custom"], true);
        let r = b.handle(&req(
            "POST",
            "vw://app/api/custom-presets",
            Some(json!({ "name": "", "config": {} })),
        ));
        assert_eq!(body(&r)["error"], "name is required");
        let r = b.handle(&req(
            "POST",
            "vw://app/api/custom-presets",
            Some(json!({ "name": "x", "config": { "nope": 1 } })),
        ));
        assert_eq!(r.status(), 400);

        let r = b.handle(&req(
            "DELETE",
            "vw://app/api/custom-presets?name=My%20preset",
            None,
        ));
        assert_eq!(body(&r), json!([]));
        assert_eq!(config::read_presets(&b.presets_path()).unwrap(), Vec::<Value>::new());
        let _ = fs::remove_dir_all(b.config_path.parent().unwrap());
    }

    #[test]
    fn themes_cover_the_config_ids() {
        let t = themes();
        let list = t.as_array().unwrap();
        let mut ids: Vec<&str> = list.iter().map(|t| t["id"].as_str().unwrap()).collect();
        // Native first, the default look leading.
        assert_eq!(&ids[..5], ["default", "night-sky", "pulse", "aurora-lite", "ink-paper"]);
        assert!(list[..5].iter().all(|t| t["native"] == true));
        assert!(list[5..].iter().all(|t| t.get("native").is_none()));
        assert!(list.iter().all(|t| t["description"].as_str().is_some_and(|d| !d.is_empty())));
        ids.sort_unstable();
        let mut want = config::THEMES.to_vec();
        want.sort_unstable();
        assert_eq!(ids, want);
    }

    #[test]
    fn theme_previews_are_served() {
        let b = temp_backend("previews");
        for t in themes().as_array().unwrap() {
            match t["preview"].as_str() {
                Some(p) => {
                    let r = b.handle(&req("GET", &format!("vw://app{p}"), None));
                    assert_eq!(r.status(), 200, "{p}");
                    assert_eq!(&r.body()[..2], [0xff, 0xd8], "{p} is a JPEG");
                }
                // Every native theme has a preview.
                None => assert!(t.get("native").is_none(), "{}", t["id"]),
            }
        }
        assert_eq!(
            b.handle(&req("GET", "vw://app/themes/nope.jpg", None)).status(),
            404
        );
    }

    #[test]
    fn tags_and_query_decoding() {
        let mut b = temp_backend("tags");
        assert_eq!(
            body(&b.handle(&req("GET", "vw://app/api/tags", None))),
            json!({})
        );
        b.tags = vec![("work".into(), 3)];
        assert_eq!(
            body(&b.handle(&req("GET", "vw://app/api/tags", None))),
            json!({ "work": 3 })
        );
        assert_eq!(
            query_param("a=1&name=caf%C3%A9+bar", "name").as_deref(),
            Some("café bar")
        );
        assert_eq!(query_param("name=100%", "name").as_deref(), Some("100%"));
    }

    #[test]
    fn folder_info() {
        let mut b = temp_backend("folder");
        let f = body(&b.handle(&req("GET", "vw://app/api/folder", None)));
        assert_eq!(f["sample"], true, "no folder chosen: the sample graph");
        assert_eq!(f["path"], Value::Null);
        assert_eq!(f["kind"], Value::Null);
        assert_eq!(f["maxFiles"], MAX_FILES);
        let kinds: Vec<&str> = f["kinds"].as_array().unwrap().iter().map(|k| k["id"].as_str().unwrap()).collect();
        assert_eq!(kinds, config::SOURCE_KINDS, "the Read as choices are the config's values");
        assert_eq!(f["kinds"][0]["label"], "Detect automatically");

        b.folder = FolderInfo {
            path: Some("~/Notes".into()),
            kind: Some(SourceKind::Logseq),
            reason: "found logseq/config.edn".into(),
            capped: true,
            problem: None,
        };
        let f = body(&b.handle(&req("GET", "vw://app/api/folder", None)));
        assert_eq!(f["sample"], false);
        assert_eq!(f["path"], "~/Notes");
        assert_eq!(f["kind"], "logseq");
        assert_eq!(f["kindLabel"], "Logseq graph");
        assert_eq!(f["reason"], "found logseq/config.edn");
        assert_eq!(f["capped"], true);
    }

    #[test]
    fn source_kind_and_node_size_save() {
        let b = temp_backend("source-kind");
        let r = b.handle(&req(
            "POST",
            "vw://app/api/config",
            Some(json!({ "sourceKind": "folder", "nodeSize": "fileSize" })),
        ));
        assert_eq!(r.status(), 200, "{}", String::from_utf8_lossy(r.body()));
        assert_eq!(body(&r)["sourceKind"], "folder");
        let on_disk = config::load(&b.config_path).unwrap().config;
        assert_eq!(on_disk.source_kind, SourceKind::Folder);
        let r = b.handle(&req("POST", "vw://app/api/config", Some(json!({ "sourceKind": "evernote" }))));
        assert_eq!(r.status(), 400);
        let _ = fs::remove_dir_all(b.config_path.parent().unwrap());
    }
}
