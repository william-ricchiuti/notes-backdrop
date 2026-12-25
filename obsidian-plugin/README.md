# Notes Backdrop for Obsidian

An optional companion plugin. It tells the Notes Backdrop app which note you have
open, and when you save it, so the wallpaper can show it. What you see depends on the
theme:

| Theme | The open note | When you save it (motion on) |
|---|---|---|
| Breathing Glow, and its presets | Grows and gets a label, its direct neighbours brighten, the rest dims a little | Nothing extra |
| Pulse | Gets a label | Light runs out along its links |
| Ink & Paper | Gets a label | Ink bleeds from its dot |
| Night Sky, Aurora Lite | Gets a label | Nothing extra |

Pulse and Ink & Paper animate edits without the plugin too. With it, only notes you have
open in Obsidian count, so a background sync doesn't set them off.

The plugin opens no port and uses no network. It writes one small file inside your vault:

```
<vault>/.obsidian/plugins/notes-backdrop/state.json
```

and the app watches it. If your vault is synced or in git, read
[Synced vaults and git](#synced-vaults-and-git). Without the plugin, with sharing switched
off, or when Obsidian is closed, the wallpaper works as it does without the plugin.

## Build

Needs Node 18 or newer. Dev dependencies only, pinned in `package-lock.json`.

```bash
cd obsidian-plugin
npm ci
npm run build
```

This produces `main.js` next to `manifest.json`. `npm test` runs the plugin against a stub
of Obsidian; it needs Node 22.15 or newer and no packages.

## Install (manual)

This plugin is not in the Obsidian community store. Copy it into the vault yourself:

1. Make the folder `<vault>/.obsidian/plugins/notes-backdrop/`. The folder name
   must be exactly `notes-backdrop` (the plugin id): the app looks for the state file there.
2. Copy `main.js` and `manifest.json` into it.
3. In Obsidian: Settings → Community plugins. Turn off Restricted mode if it is on,
   then enable **Notes Backdrop** (use the refresh button if it doesn't show up).
4. Open a note. `state.json` appears in the plugin folder, and the wallpaper app
   (pointed at the same vault) highlights the note within a fraction of a second.

**Installed it before the rename?** Its folder is `.obsidian/plugins/constellate/`. The app
still reads the state file there, so it keeps working. To move to the new id, make the
`notes-backdrop` folder as above, copy in the new `main.js` and `manifest.json`, enable it,
then turn off and remove the old `constellate` plugin in Obsidian.

To try it without touching your real vault, copy the vault first and point both
Obsidian (Open folder as vault) and the app (`--vault <copy>`, or Choose Folder… in the menu) at
the copy.

To remove it, disable the plugin and delete its folder. Disabling it deletes
`state.json`, so the highlight goes away at once.

## Settings

- **Share the open note with the wallpaper.** Off deletes `state.json` and writes nothing
  more. Disabling the plugin does the same.
- **Folders to leave out.** Notes in these folders are never written to `state.json`: one
  folder name (at any depth) or path in the vault per line, written in any way the app's
  "Ignored paths" accepts. The plugin can't see that list, so copy a folder you hide there to
  here as well.

## Synced vaults and git

`state.json` names the note you have open. The plugin sends it nowhere, but it sits inside
the vault folder, so whatever copies that folder can copy it too:

- **git:** the plugin puts a `.gitignore` next to the file, so new repositories never pick it
  up. If yours already tracks it, run this once in the vault and commit:
  `git rm --cached .obsidian/plugins/notes-backdrop/state.json`. Earlier commits still hold
  the names of notes you had open.
- **Syncthing:** add `state.json*` under `.obsidian/plugins/notes-backdrop/` to `.stignore`.
- **iCloud Drive, Dropbox and others:** the file is uploaded with the rest of the vault. Leave
  out folders whose names shouldn't be in it, or switch sharing off.

If you use the same vault on two Macs, the app ignores a file the other Mac wrote. While
Obsidian is open on both at once they take turns writing the file, so the highlight can come
and go.

## The state file

```json
{
  "version": 1,
  "active": "Projects/Wallpaper.md",
  "saved": "Projects/Wallpaper.md",
  "savedAt": 1762400000500,
  "updated": 1762400000750,
  "folderId": "48213377"
}
```

- `active`: the note in the active editor, vault-relative (`null` when none, or when it's in
  a left-out folder).
- `saved` / `savedAt`: the last note modified while open in an Obsidian tab, and when (ms
  since the epoch). Changes from sync clients to notes you don't have open don't count.
  Half a minute after the save the file is written again without them.
- `updated`: when the file was written, in ms since the epoch.
- `folderId`: the number your disk gives the plugin's folder (its inode). It differs on
  another computer, which is how the app there knows the file isn't about its own Obsidian.

Behaviour:

- Written atomically (a temp file, then a rename), debounced by 250 ms, and only when
  something in it changed.
- A heartbeat rewrites `updated` about every two minutes while a note is open. The app
  ignores a state older than five minutes, so if Obsidian crashes, the highlight goes away
  on its own.
- Deleted when sharing is switched off, the plugin is disabled or Obsidian quits.
- While a fresh state names a note, the app starts edit bursts from the plugin's save
  reports instead of from file events, so background syncs don't animate.

## Limits

- Desktop only (it writes with Node's `fs`).
- The app expects the default config folder `.obsidian`. If you changed Obsidian's
  config folder (Settings → Files and links → Override config folder), the app won't
  find the state file.
- If the wallpaper shows a folder inside the vault, only notes in that folder are
  highlighted. The Mac App Store version can't look outside the folder you chose, so there
  you need to choose the vault itself.
