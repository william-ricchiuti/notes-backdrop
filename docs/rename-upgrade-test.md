# Upgrade test: Constellate → Notes Backdrop

The rename changed the bundle id (`com.williamricchiuti.vaultwallpaper` →
`com.williamricchiuti.notesbackdrop`) and the Application Support folder (`Constellate` →
`Notes Backdrop`). `crates/app/src/migrate.rs` copies the old install on first launch. This is
the by-hand check, on a Mac with a configured Constellate beta. Nothing here deletes data.

## Before

1. Constellate (built from a commit before the rename) is in `/Applications`, configured: a
   folder chosen, a non-default theme, a custom preset saved, Start at Login on.
2. Note what's there:
   `ls -la ~/Library/Application\ Support/Constellate/` and
   `defaults read com.williamricchiuti.vaultwallpaper`.

## New app alongside, old one still running

3. Build this branch: `packaging/build-app.sh` and copy `dist/Notes Backdrop.app` to
   `/Applications`. Leave Constellate running.
4. Open Notes Backdrop. Expect, in this order:
   - "Your Constellate settings were copied" alert.
   - "Constellate is still running" alert.
   - The same folder, theme and custom preset as Constellate.
5. Check the copy: `~/Library/Application Support/Notes Backdrop/` has `config.json`,
   `custom-presets.json`, `layout.json` and `.migrated-from-constellate`. The Constellate
   folder is unchanged (same files, same dates).
   `defaults read com.williamricchiuti.notesbackdrop` shows the old keys.

## Old app quit, login cycle

6. Quit Constellate from its menu. Quit and reopen Notes Backdrop: no alerts this time.
7. Turn on Start at Login in Notes Backdrop. System Settings > General > Login Items lists
   both apps until Constellate is moved to the Bin.
8. Log out and back in. Only Notes Backdrop should draw if Constellate's login item was
   turned off or the app was binned. If both start, the old-app alert appears again (expected).

## Edge cases

9. A second launch after editing Constellate's config changes nothing (the marker stops it).
10. With `~/Library/Application Support/Notes Backdrop/config.json` already there before the
    first launch, nothing is copied and the marker says so.
11. `--config <file>` skips the migration.
12. The App Store build keeps the old bundle id, so it keeps its sandbox container. It copies
    the container's `Constellate` folder to `Notes Backdrop` inside it, says "Constellate is now
    Notes Backdrop", and shows no "still running" alert. Folder access and Start at Login carry
    on. It can't see the DMG version's settings, and the DMG version doesn't copy from it.

## Not migrated, by design

- Exported PNGs stay in `~/Pictures/Constellate/`.
- The settings window's light/dark choice (WebKit storage, keyed by the old bundle id).
- The Start at Login registration (it belongs to the old app).
