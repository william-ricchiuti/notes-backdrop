# Notes Backdrop

Notes Backdrop turns your notes into your Mac's desktop wallpaper. Every note is a dot, every
link between two notes is a line, and the picture changes when you save a note.

![The Night Sky look: about 2,800 notes drawn as stars, with thin lines for the links between them](packaging/appstore/screenshots/1-night-sky.jpg)

It reads Obsidian vaults, Logseq, Dendron, Foam, Zettlr and org-roam folders, and any folder
of linked Markdown. Point it at an ordinary folder instead and every file becomes a dot. It
runs from the menu bar, it's free and open source, and it needs macOS 13 or later on an Apple
Silicon or Intel Mac.

## Install

Install one version, not two. Each keeps its own settings, and both would draw a wallpaper.

- **Mac App Store:** [get it free](https://apps.apple.com/us/app/constellate-graph-wallpaper/id6833131874).
  It's listed there under its old name, "Constellate: Graph Wallpaper", until its next update.
- **Download (1.0 beta):** get `Notes-Backdrop-<version>.dmg` from
  [Releases](https://github.com/william-ricchiuti/notes-backdrop/releases), open it and drag
  **Notes Backdrop** to **Applications**.
- **Homebrew (the same beta):**

  ```bash
  brew trust --cask william-ricchiuti/tap/notes-backdrop
  brew install --cask william-ricchiuti/tap/notes-backdrop
  ```

  The first command tells Homebrew you trust this one cask, which Homebrew 7 and later ask for.

Open the app and choose a folder. After that, look for an icon of three linked dots in the menu
bar: Settings and everything else are there. If you can't see it, open the app again and
Settings opens.

## Common questions

**Does it change my notes?** No. It only reads them.

**Does anything leave my Mac?** Not your notes. The download and Homebrew versions ask GitHub
once a day whether there's an update. The App Store version makes no network connections. More
under [Privacy](#privacy).

**Will it slow my Mac down?** It draws only when something changes, and not at all while
windows cover it. Memory depends on how many notes you have: about 70 MB for 2,600 notes. See
[Memory](#memory).

**Does Obsidian need to be open?** No.

**Windows or Linux?** Use the [web version](https://github.com/william-ricchiuti/notes-backdrop-web).

**Was it called something else?** Constellate, and Vault Wallpaper before that. See
[Coming from Constellate](#coming-from-constellate).

## First run

The first time it opens, Notes Backdrop asks you to choose a folder: your notes folder (an
Obsidian vault, for example) or any other folder. Until you choose one, the wallpaper shows a
built-in sample. Then it draws your notes behind your desktop icons, on every Space and every
display. It remembers where each dot goes, so later launches are quicker.

Motion is off at first: the picture changes only when your notes do. Turn it on with **Motion
mode** in Settings for a glow that breathes or a short effect when you save a note. Nothing
moves in Low Power Mode or while the Mac is running hot, or on battery unless the mode is
Showcase.

If the folder isn't there (an unplugged drive, a folder that was moved), the menu's top
line says **Folder not found** and the app looks for it again when a drive is mounted and every
minute until it's back.

### Coming from Constellate

**From the download or Homebrew:** the first time Notes Backdrop opens, it copies
Constellate's settings, custom presets and layout from
`~/Library/Application Support/Constellate/` and leaves the originals where they are. If
Constellate is still running it says so: quit it and move `Constellate.app` to the Bin. Turn
**Start at Login** on again if you used it. Pictures you exported stay in
`~/Pictures/Constellate/`.

**From the App Store:** wait for the update there, which keeps your settings. The download
can't read the App Store version's settings.

## What it reads

The app looks at the folder you choose and picks how to read it:

| Folder | How it's read |
|---|---|
| **Obsidian vault** (has `.obsidian/`, here or in a parent folder) | `.md` notes, `[[wikilinks]]`, tags and folders. Links written as `[text](note.md)` are not drawn. |
| **Logseq** (`logseq/config.edn`) | Pages and journals, `[[page]]` and `#tag` links, aliases, namespaces. |
| **Dendron** (`dendron.yml`) | Notes and wikilinks; `a.b.c` hangs under `a.b` and `a`. |
| **Foam, Zettlr, org-roam, plain Markdown with links** | `.md`, `.markdown` and `.org` notes; wikilinks, `[text](note.md)` links, reference links, org `file:` and `id:` links. |
| **Any other folder** | Every file is a dot linked to its folder, coloured by file type. Only names, sizes and dates are used. |

Settings → Folder shows what was detected and why, and **Read as** overrides it. To tell a
notes folder from any other folder, the app opens up to 200 of its Markdown or org files and
looks for links. Set **Read as** to **Any folder** and it opens none. In any-folder mode, dots can
also be sized by file size instead of link count.

Outside Obsidian vaults the graph holds at most 35,000 files (the menu says so when a folder
has more), and folders like `node_modules`, `build`, `dist`, `target`, `Pods`, caches and
`~/Library` are skipped. The App Store version 1.0 doesn't skip `~/Library`, so don't choose your
whole home folder there. Obsidian vaults have no limit and nothing is skipped except
hidden folders and the ones you list in **Ignored paths**.

**Ignored paths** (in Settings) hides folders and notes. Type a name, such as `Private`, to hide
every folder and note called that, or a path, such as `Journal/2024`. Capitals and slashes at the
ends don't matter.

**iCloud Drive:** with *Optimize Mac Storage* on, macOS moves files you haven't opened in a
while to iCloud.

- **In an Obsidian vault the app reads every note, so macOS may download the ones it had moved
  to iCloud.** On a large vault that can mean a lot of files the first time. Notes left as
  `.Note.md.icloud` placeholders are not shown until they're downloaded again.
- In any other folder those files are skipped and never downloaded. Files already on the
  wallpaper stay there when macOS moves them to iCloud, until you reopen the app.

To keep the whole folder on your Mac, right-click it in Finder and choose **Keep Downloaded**
(macOS 15 and later), or turn off *Optimize Mac Storage* in System Settings → Apple Account →
iCloud → iCloud Drive.

Used the [web version](https://github.com/william-ricchiuti/notes-backdrop-web)? Choose
**Import Web Version Settings…** in the menu to bring your old `config.json` and custom presets
over. See [Migrating from the web version](docs/migrating-from-web.md).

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
| **Default** (Breathing Glow in Settings) | The classic glowing graph. Presets (Neon, Blueprint, Parchment, Synthwave and more) tune its colours, glow and labels. |
| **Night Sky** | Notes as stars, your busiest notes as the brightest, tags as constellations. |
| **Aurora Lite** | Soft curtains of light rising over your biggest groups of tags. |
| **Ink & Paper** | A printed plate: ink on warm paper. With motion on, saving a note makes its ink bleed for a moment. |
| **Pulse** | A calm, still graph on dark slate. With motion on, saving a note sends light out along its links, hop by hop, then it is still again. |

| Night Sky | Aurora Lite | Ink & Paper | Pulse |
|---|---|---|---|
| ![Night Sky](docs/phase6/night-sky.png) | ![Aurora Lite](docs/phase6/aurora-lite.png) | ![Ink & Paper](docs/phase6/ink-paper.png) | ![Pulse](docs/phase6/pulse.png) |

The big picture at the top and these four come from a real vault of about 2,800 notes. A
smaller vault shows fewer dots and clearer lines.

Pick a theme or preset in **Settings…**. You can save your own presets there too.

## Settings

Settings are stored in `~/Library/Application Support/Notes Backdrop/config.json`, in the
same format the web version used, so you can also edit the file by hand. The app watches it
and applies changes when the file is saved. If a value can't be used, the rest still applies:
Settings lists what was skipped, and it stays in the file. If the file isn't valid JSON, or its
`ignorePaths` isn't a list of names, the app says what is wrong and leaves it alone until it's fixed. If you choose a folder instead,
the broken file is kept as `config.broken-<time>.json`.

Notable settings: accent and background colours and tag colours (for Default and its presets),
which folders to ignore (`ignorePaths`, for example `["Private"]`), whether to show links to
notes that don't exist yet (`showUnresolvedLinks`), label size and source, layout (force, rings, timeline, galaxy),
motion, how the folder is read (`sourceKind`: `auto`, `obsidian`, `notes`, `logseq`,
`dendron` or `folder`) and node size (`nodeSize`: `links` or `fileSize`).

## Privacy

Your notes stay on your Mac. Notes Backdrop reads the folder you choose to find links and tags,
and never changes anything in it. There are no analytics, no crash reports and no account.

**The one network request.** The download and Homebrew versions check for updates once a day
with [Sparkle](https://sparkle-project.org): a small HTTPS request for an `appcast.xml` file on
GitHub. It carries nothing about you or your notes beyond what any web request carries (your IP
address, the app's name and version, and any cookie GitHub set on an earlier check). If you
accept an update, the app downloads it from GitHub and installs it only after its signature
checks out. The App Store version has no updater and makes no network connections.

To turn the daily check off, run this in Terminal, then quit and reopen the app:

```bash
defaults write com.williamricchiuti.notesbackdrop SUEnableAutomaticChecks -bool NO
```

**Check for Updates…** in the menu still works after that. The checkbox in the update window is
a different setting: it installs updates without asking, and doesn't stop the checks.

**Files it keeps,** in `~/Library/Application Support/Notes Backdrop/`:

- `config.json`: your settings, including the folder you chose, the folders you ignore and
  your tag colours.
- `config.broken-<time>.json` and `config.before-import.json`, if they're there: older copies of
  your settings, kept after a mistake in the file or an import.
- `custom-presets.json`: presets you saved.
- `layout.json`: where each dot goes. It holds the names of your notes, or the paths of your
  files in any-folder mode.

A folder you add to **Ignored paths** leaves the wallpaper and `layout.json` at once. If you add
one while the drive with your notes is unplugged, the whole picture is cleared until the drive
is back.

Pictures you export go to `~/Pictures/Notes Backdrop/`.

**The optional [Obsidian plugin](obsidian-plugin/README.md)** writes a file of its own,
`state.json`, in `.obsidian/plugins/notes-backdrop/` inside your vault. It holds the path of the
note you have open and, for half a minute, the note you just saved and when. It's deleted when
you turn sharing off, disable the plugin or quit Obsidian. The plugin sends it nowhere, but if
your vault syncs, the file can go along with it. See
[Synced vaults and git](obsidian-plugin/README.md#synced-vaults-and-git).

## Memory

It draws only when something changes. Covered by windows, or with nothing new to show, it draws
nothing.

Memory grows with the number of notes. Measured in November 2026 on an M3 Pro with one
3024×1964 display (single runs):

| Folder | Highest while opening | 40 seconds after opening |
|---|---|---|
| A vault of 2,617 notes | 273 to 337 MB | 67 to 71 MB |
| 35,000 notes (a generated test vault) | 294 to 612 MB | 170 to 283 MB |

The higher figure in each pair is the first time a folder is opened, when the layout has to be
worked out. After that the layout is saved. A very small test vault settled at 52 to 55 MB.
Saving a note or changing a setting took that one up to about 220 MB for one to three seconds,
because of how the graphics driver sets memory aside. Bigger displays, and more of them, add to
all of these.

## Uninstall

Untick **Start at Login** if you turned it on, quit the app from the menu and move it to the Bin.
With Homebrew, `brew uninstall --cask notes-backdrop` does all of that, and adding `--zap` also
removes the settings and caches below.

To remove the settings and caches yourself, delete these. Some may not be there.

- `~/Library/Application Support/Notes Backdrop/` (settings, presets, layout)
- `~/Library/Caches/com.williamricchiuti.notesbackdrop/` (including downloaded updates)
- `~/Library/Preferences/com.williamricchiuti.notesbackdrop.plist`
- `~/Library/HTTPStorages/com.williamricchiuti.notesbackdrop/` and
  `~/Library/HTTPStorages/com.williamricchiuti.notesbackdrop.binarycookies`
- `~/Library/WebKit/com.williamricchiuti.notesbackdrop/`
- `~/Library/Saved Application State/com.williamricchiuti.notesbackdrop.savedState/`

If you had it as Constellate or Vault Wallpaper, these may still hold your old settings and note
names. Delete them once the old app is gone:

- `~/Library/Application Support/Constellate/`
- `~/Library/Application Support/Vault Wallpaper/`
- `~/Library/Preferences/com.williamricchiuti.vaultwallpaper.plist`

The App Store version keeps everything in
`~/Library/Containers/com.williamricchiuti.vaultwallpaper/`.

Pictures you exported to `~/Pictures/Notes Backdrop/` are yours and stay.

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

`--front` draws in front of the desktop, in a borderless window the size of the screen. Signing,
notarization and the release steps are in [`packaging/README.md`](packaging/README.md) and
[`docs/release-checklist.md`](docs/release-checklist.md).

Repository layout: `crates/core` (vault reader, layout engine, config), `crates/render` (the
wgpu renderer and themes), `crates/app` (the macOS app: wallpaper windows, menu, settings
window), `packaging/` (bundle, DMG, signing, Homebrew cask draft), `docs/plan.md` (architecture
and roadmap).

## Licence

MIT. See [LICENSE](LICENSE).
