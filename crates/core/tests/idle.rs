//! With nothing changing, the three watchers' threads stay asleep. Alone in its file:
//! it looks at every watcher thread in the process. Reads Linux's `/proc`.
#![cfg(target_os = "linux")]

use std::fs;
use std::time::Duration;

use vw_core::config::{self, Config};
use vw_core::vault::{Vault, VaultOptions, watch};

/// How many watcher threads there are, and how often they have gone to sleep.
fn watchers() -> (usize, u64) {
    let (mut threads, mut sleeps) = (0, 0);
    for task in fs::read_dir("/proc/self/task").unwrap().flatten() {
        let read = |f: &str| fs::read_to_string(task.path().join(f)).unwrap_or_default();
        let name = read("comm");
        if name.contains("-watch") || name.contains("notify") {
            threads += 1;
            let status = read("status");
            let count = status.lines().find_map(|l| l.strip_prefix("voluntary_ctxt_switches:"));
            sleeps += count.and_then(|n| n.trim().parse::<u64>().ok()).unwrap_or(0);
        }
    }
    (threads, sleeps)
}

#[test]
fn idle_watchers_never_wake() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("vault");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("A.md"), "x").unwrap();
    let vault = watch(Vault::scan(&root, VaultOptions::default()), |_| {}).unwrap();
    let config = config::watch(&dir.path().join("config.json"), Config::default(), |_| {}).unwrap();
    let presence = vw_core::presence::watch(&root, |_| {}).unwrap();
    std::thread::sleep(Duration::from_millis(1500));

    let (threads, before) = watchers();
    assert!(threads >= 6, "found {threads} watcher threads");
    std::thread::sleep(Duration::from_secs(2));
    let (_, after) = watchers();
    // A 25 ms poll in one of them alone would make 80.
    assert!(after - before <= 2, "woke {} times in 2 s", after - before);

    // And dropping them ends the threads.
    drop((vault, config, presence));
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while watchers().0 > 0 {
        assert!(std::time::Instant::now() < deadline, "watcher threads still running");
        std::thread::sleep(Duration::from_millis(50));
    }
}
