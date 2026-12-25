//! Things in a folder that aren't ordinary files, or are far too big: the scan ends, stays
//! inside the folder and reads the rest.
#![cfg(unix)]

use std::ffi::CString;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::sync::mpsc::channel;
use std::time::Duration;

use vw_core::vault::{SourceKind, Vault, VaultOptions};

fn fifo(path: &Path) {
    let c = CString::new(path.as_os_str().as_bytes()).unwrap();
    // SAFETY: a valid C string.
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
}

/// `work`, or a failure if it hangs.
fn in_time<T: Send + 'static>(what: String, work: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = channel();
    std::thread::spawn(move || tx.send(work()));
    rx.recv_timeout(Duration::from_secs(60)).unwrap_or_else(|_| panic!("{what} hangs"))
}

const KINDS: [SourceKind; 6] =
    [SourceKind::Auto, SourceKind::Obsidian, SourceKind::Notes, SourceKind::Logseq, SourceKind::Dendron, SourceKind::Folder];

#[test]
fn pipes_sockets_devices_and_links_out() {
    let d = tempfile::tempdir().unwrap();
    let (root, out) = (d.path().join("vault"), d.path().join("outside"));
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::create_dir_all(&out).unwrap();
    fs::write(out.join("secret.md"), "[[a]]").unwrap();
    fs::write(root.join("a.md"), "[[b]]").unwrap();
    fs::write(root.join("pages/a.md"), "[[b]]").unwrap();
    for dir in [root.clone(), root.join("pages")] {
        fifo(&dir.join("pipe.md"));
        let _socket = UnixListener::bind(dir.join("socket.md")).unwrap();
        symlink("/dev/zero", dir.join("zero.md")).unwrap();
        symlink(&out, dir.join("out")).unwrap();
        symlink(out.join("secret.md"), dir.join("link.md")).unwrap();
        fs::create_dir(dir.join("folder.md")).unwrap();
        fs::create_dir(dir.join("locked")).unwrap();
        fs::set_permissions(dir.join("locked"), fs::Permissions::from_mode(0o000)).unwrap();
    }
    fifo(&root.join("dendron.yml"));
    for kind in KINDS {
        let r = root.clone();
        let json = in_time(format!("{kind:?}"), move || {
            let mut vault = Vault::scan(&r, VaultOptions { kind, ..VaultOptions::default() });
            let odd = ["pipe.md", "socket.md", "zero.md", "link.md", "out", "out/secret.md", "dendron.yml"];
            vault.refresh_paths(&odd.map(|n| r.join(n)));
            serde_json::to_string(&vault.graph()).unwrap()
        });
        assert!(json.contains("\"a") || kind == SourceKind::Logseq, "{kind:?}: {json}");
        for odd in ["pipe", "socket", "zero", "secret", "link.md"] {
            assert!(!json.contains(odd), "{kind:?} {odd}: {json}");
        }
    }
}

#[test]
fn a_pipe_as_the_plugins_state() {
    let d = tempfile::tempdir().unwrap();
    let state = d.path().join(vw_core::presence::STATE_PATH);
    fs::create_dir_all(state.parent().unwrap()).unwrap();
    fifo(&state);
    let root = d.path().to_path_buf();
    assert_eq!(in_time("presence".into(), move || vw_core::presence::read(&root)), None);
}

#[test]
fn huge_files() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().to_path_buf();
    fs::write(root.join("a.md"), "[[big]]").unwrap();
    for name in ["big.md", "dendron.yml", "film.mp4"] {
        fs::write(root.join(name), "[[a]] #tag ").unwrap();
        // Sparse: takes no room on disk.
        fs::OpenOptions::new().write(true).open(root.join(name)).unwrap().set_len(4 << 30).unwrap();
    }
    for kind in KINDS {
        let r = root.clone();
        let g = in_time(format!("{kind:?}"), move || Vault::scan(&r, VaultOptions { kind, ..VaultOptions::default() }).graph());
        if kind == SourceKind::Obsidian {
            assert_eq!(g.links.len(), 2, "what the start of the file links to counts");
            assert_eq!(g.discovered_tags.len(), 1);
        }
    }
}
