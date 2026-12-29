# Changelog

All notable changes to Notes Backdrop (called Constellate, and Vault Wallpaper, before
1.0 beta). The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

## [1.0.0-beta.3] - 2026-12-28

### Fixed: privacy

- A folder under **Ignored paths** is hidden however you type it: `Private/`, `/Private`,
  `private`, `Private/*` or its full path. Before, several of these did nothing and nothing
  said so. A note's name without `.md` works too. Check your list after updating: an entry that
  did nothing before may hide notes now.
- A folder you hide leaves the desktop and the saved layout at once, also while the wallpaper is
  paused or the drive with your notes is unplugged.
- Links to hidden notes no longer leave a dot on the wallpaper or a name in `layout.json`, which
  now only you can read. In Logseq, a page can be hidden by the name it shows (`a/b`).
- **Reset to defaults** and pasted settings no longer clear your ignored folders.
- An `ignorePaths` the app can't understand counts as a mistake in `config.json`, so the wallpaper
  doesn't go on without it. Two `ignorePaths` lists in one file are joined.
- Text typed in Settings (ignored paths, the focus note) is saved when you close the window or quit.
- The App Store version skips `~/Library` too.

### Fixed: settings

- A mistake in `config.json` no longer costs you your settings. The app says what is wrong and on
  which line, and leaves the file alone. If you choose a folder instead, the old file is kept as
  `config.broken-<time>.json`, and the folders it ignored stay ignored.
- One bad entry in `ignorePaths` or `tagColors` no longer drops the whole list. Values the app
  can't use stay in the file and are listed at the top of Settings, and so is a setting's name
  spelled another way (`ignorepaths`).
- A `config.json` that is a link stays one, and the file it leads to is watched.
- Motion stays off on a new install until you turn it on, and presets no longer turn it on.
- A damaged `custom-presets.json` is no longer replaced by the next preset you save.
- Importing refuses a file with no settings in it, keeps your folder if the file's folder isn't on
  this Mac, and keeps your old settings as `config.before-import.json` (`-2` for a second import).
- Copying Constellate's settings carries on past a file that fails, and tries it again next time.

### Fixed: reading notes

- The picture of an existing vault will change after the update: fewer false dots, tags and lines,
  and some notes change colour.
- Obsidian vaults: code blocks and inline code are no longer read as links and tags.
- A link to a name that several notes share goes to one note, not to all of them.
- Tags work in every language and in every way Obsidian lets you list them. `#Project` and
  `#project` count as one tag.
- Links inside tables, links to Excalidraw drawings, and links to names with dots, brackets or
  accents are found.
- Outside Obsidian vaults, a link ending in an emoji no longer crashes the app, a code block in a
  numbered list no longer hides the rest of the note, and **Remove Download** in iCloud Drive
  sticks: the app used to download the note again.
- Tagging the notes folder in Finder no longer empties the wallpaper.
- Changes made while the app is starting are no longer missed.
- In any-folder mode, a folder that was moved or deleted shows "Folder not found" and keeps the
  last picture, instead of one dot.
- Renaming only the capitals of a note or folder no longer shows it twice.
- After you delete files from a folder over the 35,000-file limit, the ones left out come in.

### Fixed: the picture

- Large vaults are no longer one solid shape in the default look: dots shrink so the gaps and
  links show.
- Folders with only a few notes get bigger dots in Night Sky, Aurora Lite, Ink & Paper and Pulse.
- Changing a note's tag, date or file size updates its colour and size straight away.
- Saving a note while the layout is still settling no longer freezes it half finished.
- One new file in a big folder no longer moves everything.
- The Timeline layout moves an edited note to today, and older notes back as days pass. It
  settles once from its old places after the update.
- With dots sized by file size, big ones get room instead of covering their neighbours. This
  picture settles once after the update too.
- No more rings in dark gradients, coloured fog on light backgrounds, or palette colours too dark
  to see.
- Labels stay readable under a strong glow, and Chinese, Japanese and Korean labels no longer
  overlap.
- **Focus note** hides the glow of the other notes too.
- Displays more than 8,192 pixels wide should no longer crash the app (not tried on one yet), and
  a display that disconnects and reconnects quickly gets its wallpaper back.
- Exported PNGs carry their colour space and Retina size. The files are larger than before.

### Fixed: everything else

- With nothing changing, the app no longer wakes the processor about 160 times a second.
- Saving a note no longer redraws the wallpaper when the picture stays the same.
- Export PNG, Settings and Start at Login say what went wrong instead of doing nothing.
- The first run no longer opens the folder panel twice. The App Store version no longer opens it at
  login when the drive with your notes is unplugged.
- Running next to the App Store version no longer asks you to delete Constellate.
- The menu says so when macOS won't let the app watch the folder.
- Motion stays off behind the lock screen, and a drawing that fails after waking is tried again.
- Obsidian plugin: edit effects work with sharing off, the highlight goes when Obsidian quits, and
  a vault synced between Macs no longer highlights the note open on the other one. A damaged
  plugin file no longer crashes the app.
- Homebrew: `brew uninstall --zap` also removes the update check's cookies, and the settings
  folders of the app's old names (Constellate, Vault Wallpaper).

### Changed

- Settings shows only what the Mac app can do: the web version's controls and the 16 presets it
  can't draw are gone, and settings a look ignores are hidden with a line saying so.
- Settings has Choose Folder and Quit, asks before deleting or replacing a preset, and closes with
  Cmd+W. **Copy JSON** leaves out ignored folders, tag colours and the focus note.
- Aurora Lite is brighter and wider, and Pulse is clearer in large vaults.
- Motion also stops while the Mac is running hot.
- The preset and theme pictures in Settings show what the Mac app draws.
- The update window shows what's new.
- Obsidian plugin: `state.json` no longer lists the notes the open note links to, names a saved
  note for half a minute only, and is deleted when not in use. New setting: **Folders to leave
  out**.
- The README, the privacy policy and the App Store text were corrected in several places,
  including how to turn off the daily update check and how much memory large vaults use.

## [1.0.0-beta.2] - 2026-12-15

Notes Backdrop: your notes link graph as a live Mac wallpaper. Notes Backdrop was previously
called Constellate (and Vault Wallpaper before that). Same app, new name, and it now reads
more than Obsidian.

### Added

- Other notes apps: Logseq (pages, journals, tags, aliases, namespaces), Dendron (dotted
  hierarchies, multi-vault), and Foam, Zettlr, org-roam or plain Markdown and org notes
  (wikilinks, Markdown links, reference links, org `file:` and `id:` links).
- Any folder: every file is a dot linked to its folder, coloured by file type, optionally
  sized by file size (`nodeSize: "fileSize"`). Files are listed, never opened.
- Detection: the app works out what kind of folder it was given (`.obsidian/`,
  `logseq/config.edn`, `dendron.yml`, `.foam/`, else a small sample of the files) and shows
  the result and the reason in Settings → Folder, where **Read as** overrides it
  (`sourceKind`).
- Guardrails outside Obsidian vaults: at most 35,000 files in the graph (the menu says when a
  folder has more), `node_modules`, build folders, caches and `~/Library` skipped, and iCloud
  placeholders skipped without being downloaded.
- A built-in sample graph shows while no folder is chosen.
- Settings → App: **Show in Dock** and **Hide menu-bar icon**. Opening the app again while
  it runs (Finder, Spotlight, the Dock) opens Settings, so a hidden icon is never a dead end.

### Changed

- The app is now called **Notes Backdrop** (`Notes Backdrop.app`,
  `Notes-Backdrop-<version>.dmg`, Homebrew cask `notes-backdrop`, bundle id
  `com.williamricchiuti.notesbackdrop`), with a new icon. It was called Constellate during
  development, and Vault Wallpaper before that. 1.0.0-beta.1 was published briefly as Vault
  Wallpaper (2026-11-09) and then withdrawn. On the Mac App Store it shipped as
  "Constellate: Graph Wallpaper" (1.0, 2026-12-11); that listing becomes Notes Backdrop with its
  next update and keeps its bundle id, `com.williamricchiuti.vaultwallpaper`, so App Store users
  keep their settings.
- The Obsidian companion plugin's id is now `notes-backdrop` (folder
  `.obsidian/plugins/notes-backdrop/`). The app still reads the old `constellate` folder, so
  an existing install keeps working; if both are present the newer state wins.
- The settings window's light/dark choice starts at its default once (its storage key and
  the new bundle id both changed).
- Unchanged on purpose: the `VW_` environment variables (`VW_VAULT`, `VW_SPAN`,
  `VW_NO_ALERT` and the build and release scripts' `VW_*` settings) keep their names, so
  scripts that set them need no change. The internal crates keep their names (`vw-core`,
  `vw-render`, `vw-dump`).
- First launch copies an existing Constellate install's settings, presets, layout and
  update preferences to the new places (copied, never moved or deleted), and says so if
  Constellate is still running.
- **Choose Vault…** is now **Choose Folder…**, and the Open panel asks for "a notes folder or
  any folder".
- Obsidian vaults are read exactly as before; existing configs and layouts are unchanged.

## [1.0.0-beta.1] - 2026-11-09 (withdrawn)

The first beta of the native macOS app, a rewrite of the web version
([obsidian-live-wallpaper](https://github.com/william-ricchiuti/obsidian-live-wallpaper), now
[notes-backdrop-web](https://github.com/william-ricchiuti/notes-backdrop-web)).

### Added

- Your Obsidian vault's graph drawn behind the desktop icons, on every Space and display,
  by the GPU (wgpu on Metal). No Node, local server or wallpaper host.
- Vault reader with the web version's rules (wikilinks, tags, ignored paths),
  checked against `parser.js` by parity tests. It watches the vault and updates the picture
  when notes change.
- Layout engine on a background thread (force, rings, timeline, galaxy), with positions
  cached to disk.
- Themes: Default (the web renderer and its presets), Night Sky, Aurora Lite and
  Ink & Paper, with Ink & Paper's ink bleed when a note is saved (motion on).
- Menu-bar app (no Dock icon): Pause, Settings, Choose Vault, Import Web Version Settings,
  Export PNG, Open Config File, Start at Login.
- First run asks for the vault; new installs start with motion off.
- Settings window with the web version's settings page: themes, presets, custom presets,
  colours, labels, layout and motion. Changes apply live.
- Import of the web version's `config.json` and `custom-presets.json`.
- Config at `~/Library/Application Support/Constellate/config.json`, in the web format,
  reloaded when edited.
- Draws nothing while covered or still; glow breathing runs in the window server.
- Universal (Apple Silicon and Intel) app bundle for macOS 13+ and app icon, as a signed and
  notarized DMG and a Homebrew cask.
- Automatic updates for the DMG and Homebrew versions (Sparkle 2): one small HTTPS check a
  day, and Check for Updates… in the menu. The Mac App Store build has no updater.

### Not yet

- Native versions of most web themes (they draw with Default for now).

[Unreleased]: https://github.com/william-ricchiuti/notes-backdrop/compare/v1.0.0-beta.3...HEAD
[1.0.0-beta.3]: https://github.com/william-ricchiuti/notes-backdrop/releases/tag/v1.0.0-beta.3
[1.0.0-beta.2]: https://github.com/william-ricchiuti/notes-backdrop/releases/tag/v1.0.0-beta.2
