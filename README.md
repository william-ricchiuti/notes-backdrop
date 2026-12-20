# Notes Backdrop

Notes Backdrop: your notes link graph as a live Mac wallpaper.

Notes Backdrop was previously called Constellate (and Vault Wallpaper before that).

Your notes, or any folder, as your Mac's desktop wallpaper. Point it at an Obsidian vault (or
a Logseq, Dendron, Foam, Zettlr or org-roam folder, or plain Markdown with links): every note
is a point, every link a line, and the picture updates as you write. Point it at any other
folder and every file is a dot linked to its folder. It's a small native app that lives in
the menu bar: no browser, no Node, no local server, no wallpaper host app.

![Four of the five looks: Default, Night Sky, Aurora Lite and Ink & Paper](docs/phase6/all-themes.png)

**Status: 1.0 beta.** macOS 13 Ventura or later, Apple Silicon or Intel.

## Install

### From the DMG

1. Download `Notes-Backdrop-<version>.dmg` from
   [Releases](https://github.com/william-ricchiuti/notes-backdrop/releases).
2. Open it and drag **Notes Backdrop** to **Applications**.
3. Open Notes Backdrop from Applications. A small graph icon (three linked dots) appears in
   the menu bar. The app has no Dock icon unless you turn on **Show in Dock** in Settings.

### With Homebrew

Homebrew 7 and later only load casks from other people's taps once you trust them, so the
first command does that for this one cask:

```bash
brew trust --cask william-ricchiuti/tap/notes-backdrop
brew install --cask william-ricchiuti/tap/notes-backdrop
```

Updates come from the app itself (Check for Updates…), so `brew upgrade` leaves it alone.

### Coming from Constellate

The first time Notes Backdrop opens, it copies Constellate's settings, custom presets and
layout from `~/Library/Application Support/Constellate/` and leaves the originals where they
are. If Constellate is still running it says so: quit it and move `Constellate.app` to the
Bin. Turn **Start at Login** on again if you used it. Pictures you exported stay in
`~/Pictures/Constellate/`.

## First run

The first time it opens, Notes Backdrop asks you to choose a folder: your notes folder (an
Obsidian vault, for example) or any other folder. Until you choose one, the wallpaper shows a
built-in sample graph. It reads the folder, lays out the graph and draws it behind your
desktop icons, on every Space and every display. The layout is cached, so later launches
don't have to lay it out again.

New installs start still: the picture only changes when your notes do. Motion (glow that
breathes, edit effects) is opt-in in Settings.

If the folder isn't there (an unplugged drive, a folder that was moved), the menu's top
line says **Folder not found** and the app looks for it again when a drive is mounted and every
minute until it's back.

## What it reads

The app looks at the folder you choose and picks how to read it:

| Folder | How it's read |
|---|---|
| **Obsidian vault** (has `.obsidian/`, here or in a parent folder) | Notes and `[[wikilinks]]`, tags and folders, exactly as before. |
| **Logseq** (`logseq/config.edn`) | Pages and journals, `[[page]]` and `#tag` links, aliases, namespaces. |
| **Dendron** (`dendron.yml`) | Notes and wikilinks; `a.b.c` hangs under `a.b` and `a`. |
| **Foam, Zettlr, org-roam, plain Markdown with links** | `.md`, `.markdown` and `.org` notes; wikilinks, `[text](note.md)` links, reference links, org `file:` and `id:` links. |
| **Any other folder** | Every file is a dot linked to its folder, coloured by file type. Files are never opened, only listed. |

Settings → Folder shows what was detected and why, and **Read as** overrides it. In
any-folder mode, nodes can also be sized by file size instead of link count.

Big folders are fine: outside Obsidian vaults the graph holds at most 35,000 files (the menu
says so when a folder has more), and folders like `node_modules`, `build`, `dist`, `target`,
`Pods`, caches and `~/Library` are skipped.

**iCloud Drive:** with *Optimize Mac Storage* on, macOS may move files you haven't opened in a
while to iCloud, leaving placeholders. For other notes apps and any folder, placeholders are
skipped and never downloaded. In an Obsidian vault, notes left as `.Note.md.icloud`
placeholders aren't shown until they're downloaded again. To keep the whole folder on your
Mac, right-click it in Finder and choose **Keep Downloaded** (macOS 15 and later), or turn off
*Optimize Mac Storage* in System Settings → Apple Account → iCloud → iCloud Drive.

Used the web version ([notes-backdrop-web](https://github.com/william-ricchiuti/notes-backdrop-web))? Choose **Import Web Version Settings…** in the
menu to bring your old `config.json` and custom presets over. See
[Migrating from the web version](docs/migrating-from-web.md).

## The menu

| Item | What it does |
|---|---|
| Pause Wallpaper | Freezes the picture (no animation) until you untick it. |
| Settings… | Themes, presets, colours, labels, layout and motion. Changes apply as you make them. |
| Choose Folder… | Switch to another notes folder or any folder. |
| Import Web Version Settings… | Read a `config.json` from the web version. |
| Export PNG | Saves the current picture to `~/Pictures/Notes Backdrop/` and shows it in Finder. With several displays, it saves the first display's picture. |
| Open Config File | Opens `config.json` in your text editor; edits apply when you save. |
| Start at Login | Opens Notes Backdrop when you log in. |
| Check for Updates… | Looks for a newer version now (DMG and Homebrew installs; the App Store updates its own copy). |

Settings → App has **Show in Dock** (adds a Dock icon) and **Hide menu-bar icon**. With the
icon hidden, open Notes Backdrop again from Applications or Spotlight (or click its Dock icon)
and Settings opens, where you can turn the icon back on.

## Themes

| Theme | Look |
|---|---|
| **Default** | The classic glowing graph. Presets (Neon, Blueprint, Parchment, Synthwave and more) tune its colours, glow and labels. |
| **Night Sky** | Notes as stars, your busiest notes as the brightest, tags as constellations. |
| **Aurora Lite** | Soft aurora curtains rising over your biggest tag clusters. |
| **Ink & Paper** | A printed plate: ink on warm paper. With motion on, saving a note makes its ink bleed for a moment. |
| **Pulse** | A calm, still graph on dark slate. With motion on, saving a note sends light out along its links, hop by hop, then everything is still again. |

| Night Sky | Aurora Lite | Ink & Paper | Pulse |
|---|---|---|---|
| ![Night Sky](docs/phase6/night-sky.png) | ![Aurora Lite](docs/phase6/aurora-lite.png) | ![Ink & Paper](docs/phase6/ink-paper.png) | ![Pulse](docs/phase6/pulse.png) |

Pick a theme or preset in **Settings…**. You can save your own presets there too.

## Settings

Settings are stored in `~/Library/Application Support/Notes Backdrop/config.json`, in the
same format the web version used, so you can also edit the file by hand. The app watches it
and applies changes when the file is saved. Invalid values are skipped (the rest of the file
still applies) and logged.

Notable settings: accent and background colours, tag colours, which folders to ignore
(`ignorePaths`), whether to show links to notes that don't exist yet
(`showUnresolvedLinks`), label size and source, layout (force, rings, timeline, galaxy),
motion, how the folder is read (`sourceKind`: `auto`, `obsidian`, `notes`, `logseq`,
`dendron` or `folder`) and node size (`nodeSize`: `links` or `fileSize`).

## Privacy

Everything stays on your Mac. Notes Backdrop reads the notes in the folder you choose to find
links and tags (in any-folder mode it only looks at file names, sizes and dates). It does not
modify your notes. The optional [Obsidian plugin](obsidian-plugin/README.md) writes one small
file of its own, `state.json`, in its plugin folder (`.obsidian/plugins/notes-backdrop/`).
No analytics, no crash reports, no account.

The one network request: the DMG and Homebrew versions check for updates once a day, with
[Sparkle](https://sparkle-project.org). That is one small HTTPS request for a short
`appcast.xml` file on GitHub, which sends nothing about you or your notes beyond what any web
request carries (your IP address and the app's version in the user agent). Nothing else runs
in between. An update is downloaded only when there is one, and installed only after its
signature checks out. Turn the daily check off in the update window ("Automatically check
for updates") or with
`defaults write com.williamricchiuti.notesbackdrop SUEnableAutomaticChecks -bool NO`; the
menu's Check for Updates… still works. The Mac App Store version has no updater and makes no
network requests.

Its own files are:

- `~/Library/Application Support/Notes Backdrop/`: `config.json`, `custom-presets.json` and
  the cached layout (`layout.json`).
- `~/Pictures/Notes Backdrop/`: PNGs you export.

## Light on your Mac

It draws only when something changes. With the wallpaper covered by windows, or still, it
draws nothing. Measured on 2026-11-07 (1.0 beta, M3 Pro, 3024×1964 Retina display): about a
52–55 MB memory footprint at idle. A redraw (a note edited, a setting or theme changed)
briefly uses more while the graphics driver works, then the app is back at its idle footprint
within a few seconds.

## Uninstall

Quit it from the menu, untick Start at Login first if you turned it on, and move the app to the
Bin. With Homebrew, `brew uninstall --cask notes-backdrop` does both (`--zap` also removes
everything below).

To remove its settings and caches too, delete:

- `~/Library/Application Support/Notes Backdrop/` (settings, layout cache, custom presets)
- `~/Library/Caches/com.williamricchiuti.notesbackdrop/` (including the updater's downloads)
- `~/Library/Preferences/com.williamricchiuti.notesbackdrop.plist` (update-check preferences)
- `~/Library/HTTPStorages/com.williamricchiuti.notesbackdrop/`,
  `~/Library/WebKit/com.williamricchiuti.notesbackdrop/` and
  `~/Library/Saved Application State/com.williamricchiuti.notesbackdrop.savedState/`, if present

Images you exported in `~/Pictures/Notes Backdrop/` are yours and stay.

Licences of the open-source code inside the app are in
[THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt), also shipped in the app
(`Contents/Resources`) and the DMG.

## Build from source

Needs Rust (rustup) and the Xcode command line tools.

```bash
cargo run --release -p notes-backdrop -- --vault ~/path/to/vault   # run without bundling
packaging/build-app.sh                                              # dist/Notes Backdrop.app (universal)
packaging/make-dmg.sh                                               # dist/Notes-Backdrop-<version>.dmg
cargo test --workspace
```

`--front` shows the graph in a normal window instead of on the desktop. Signing,
notarization and the release steps are in [`packaging/README.md`](packaging/README.md) and
[`docs/release-checklist.md`](docs/release-checklist.md).

Repository layout: `crates/core` (vault reader, layout engine, config), `crates/render` (the
wgpu renderer and themes), `crates/app` (the macOS app: wallpaper windows, menu, settings
window), `packaging/` (bundle, DMG, signing, Homebrew cask draft), `docs/plan.md` (architecture
and roadmap).

## The web version

The original, browser-based version lives on at
[notes-backdrop-web](https://github.com/william-ricchiuti/notes-backdrop-web) and
still runs on Windows and Linux through wallpaper hosts like Lively.

## Licence

MIT. See [LICENSE](LICENSE).
