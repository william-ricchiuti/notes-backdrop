//! Opens just the settings window against a throwaway config, for testing it alone.
//!
//!   cargo run -p notes-backdrop --example settings [-- <config.json>]
//!
//! Without an argument it uses a fresh `config.json` in a temp folder (printed at
//! start). It also runs the config watcher, the way the app does, and prints each change
//! it sees, so you can watch a click in the page reach the file.
//!
//! `VW_SETTINGS_SCRIPT=<file.js>` runs that script in the page three seconds after it
//! opens (for scripted checks: click a tile, apply a preset, read the status line).
//! The page's `window.ipc.postMessage(text)` prints to stderr, so a script can report.
//! Two ready-made checks (run each against a fresh config; they change it):
//!
//!   VW_SETTINGS_SCRIPT=crates/app/examples/settings-checks/controls.js cargo run -p notes-backdrop --example settings
//!   VW_SETTINGS_SCRIPT=crates/app/examples/settings-checks/themes.js cargo run -p notes-backdrop --example settings
//!
//! `controls.js` drives every control type and prints what reached the file; note that its
//! Copy JSON step replaces the clipboard.
//!
//! The Folder section shows a stand-in folder: `VW_SETTINGS_KIND=<kind>` (default
//! `folder`; `sample` for "no folder chosen"), plus `VW_SETTINGS_CAPPED=1` for the cap
//! warning. `folder.js` checks that section (run it with the default kind):
//!
//!   VW_SETTINGS_CAPPED=1 VW_SETTINGS_SCRIPT=crates/app/examples/settings-checks/folder.js cargo run -p notes-backdrop --example settings

#[allow(dead_code)]
#[path = "../src/settings/mod.rs"]
mod settings;

use std::path::PathBuf;

use settings::{FolderInfo, SettingsWindow};
use vw_core::config::{self, ConfigWatcher};
use vw_core::vault::SourceKind;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::window::WindowId;

enum Event {
    ConfigChanged,
    RunScript(String),
}

struct App {
    config_path: PathBuf,
    proxy: EventLoopProxy<Event>,
    settings: Option<SettingsWindow>,
    _watcher: Option<ConfigWatcher>,
}

impl ApplicationHandler<Event> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.settings.is_some() {
            return;
        }
        let current = config::load(&self.config_path)
            .map(|s| s.config)
            .unwrap_or_default();
        let proxy = self.proxy.clone();
        self._watcher = config::watch(&self.config_path, current, move |c| {
            println!(
                "config changed on disk: theme={} accent={} layout={:?}",
                c.theme, c.accent, c.layout
            );
            let _ = proxy.send_event(Event::ConfigChanged);
        })
        .map_err(|e| eprintln!("config watch failed: {e}"))
        .ok();

        let s = SettingsWindow::open(event_loop, self.config_path.clone(), |a| println!("page action: {a:?}"))
            .expect("open settings window");
        // Stand-in tags until the app supplies the live graph's.
        s.set_tags(vec![
            ("project".into(), 42),
            ("journal".into(), 17),
            ("idea".into(), 5),
        ]);
        s.set_folder(stand_in_folder());
        println!("settings window id: {:?}", s.window_id());
        self.settings = Some(s);

        if let Some(path) = std::env::var_os("VW_SETTINGS_SCRIPT") {
            let js = std::fs::read_to_string(path).expect("read VW_SETTINGS_SCRIPT");
            let proxy = self.proxy.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(3));
                let _ = proxy.send_event(Event::RunScript(js));
            });
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: Event) {
        if let Some(s) = &self.settings {
            match event {
                Event::ConfigChanged => s.config_changed(),
                Event::RunScript(js) => s.evaluate_script(&js),
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if let Some(s) = &mut self.settings
            && s.window_id() == id
            && !s.handle_event(&event)
        {
            self.settings = None;
            event_loop.exit();
        }
    }
}

/// The folder the page shows, from `VW_SETTINGS_KIND` and `VW_SETTINGS_CAPPED`.
fn stand_in_folder() -> FolderInfo {
    let kind = std::env::var("VW_SETTINGS_KIND").unwrap_or_else(|_| "folder".into());
    if kind == "sample" {
        return FolderInfo::default();
    }
    let kind = SourceKind::parse(&kind).filter(|k| *k != SourceKind::Auto).unwrap_or(SourceKind::Folder);
    FolderInfo {
        path: Some("~/Documents/Example".into()),
        kind: Some(kind),
        reason: "no notes".into(),
        capped: std::env::var_os("VW_SETTINGS_CAPPED").is_some(),
        problem: None,
    }
}

fn main() {
    let config_path = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let dir =
                std::env::temp_dir().join(format!("vw-settings-example-{}", std::process::id()));
            std::fs::create_dir_all(&dir).expect("create temp dir");
            dir.join("config.json")
        });
    println!("config file: {}", config_path.display());
    let event_loop = EventLoop::<Event>::with_user_event()
        .build()
        .expect("event loop");
    let proxy = event_loop.create_proxy();
    let mut app = App {
        config_path,
        proxy,
        settings: None,
        _watcher: None,
    };
    event_loop.run_app(&mut app).expect("run");
}
