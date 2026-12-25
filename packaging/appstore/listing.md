# App Store listing draft

Paste into App Store Connect > the existing record (Apple ID 6833131874) > macOS App > **1.1**.
This is a metadata change plus a new build on the record that is live as "Constellate: Graph
Wallpaper" 1.0. Limits are Apple's; counts are for this text. Everything marked **TODO** needs
William.

## Submission checklist (1.1 rename)

Version **1.1** (`marketing-version`; must be higher than the live 1.0). Build number: the
commit count, set by the build scripts. Nothing here has been submitted.

**New build or metadata only?** It needs a new build. The name under the icon in Finder, the
menu bar and Login Items, and the app icon itself, come from the binary, and the 1.0 binary
says Constellate. Apple also expects the store name and the app's own name to match
(guideline 2.3.8). The name can only change alongside an editable version anyway. The one
thing that can change without a build or review is the promotional text.

Only William can do the steps marked **[W]**: they need his Apple Developer account, his
signing identity or his contact details.

1. **[W] Push first.** `packaging/build-number.sh` refuses to build a commit that isn't on
   `origin/main`. The review notes link to `demo-vault.zip` on `main`, so the rebuilt zip has to
   be there before you submit.
2. **[W] Build and upload** 1.1: Xcode Archive > Validate > Distribute, or `build.sh` +
   Transporter (`README.md` sections 4 and 5). Wait for "has completed processing".
3. **[W] App Store Connect > the app > macOS App > + > version `1.1`.**
4. **[W] App Information** (left sidebar), in this order:
   1. Name: `Notes Backdrop`. Save. If it's refused as taken, `Notes Backdrop: Wallpaper`.
   2. Subtitle: `Notes or any folder as a graph`
   3. Categories: Productivity, then Utilities (unchanged; check only)
   4. Privacy Policy URL:
      `https://github.com/william-ricchiuti/notes-backdrop/blob/main/PRIVACY.md`
5. **[W] The 1.1 version page**, top to bottom:
   1. Screenshots: drag in `screenshots/1-night-sky.jpg` to `5-default.jpg`, in order
      (replace the 1.0 set only if they differ)
   2. Promotional Text: from "Promotional text" below
   3. Description: from "Description" below
   4. Keywords: from "Keywords" below
   5. Support URL: `https://github.com/william-ricchiuti/notes-backdrop/issues`
   6. Marketing URL: `https://github.com/william-ricchiuti/notes-backdrop`
   7. What's New in This Version: from "What's New" below
   8. Build: + > the 1.1 build from step 2
   9. Copyright: `2026 William Ricchiuti`
   10. App Review Information: sign-in not required; his name, phone and email; the notes
       from "App Review information" below
   11. Version Release: **Manually release this version**
6. **[W] App Privacy**: still "Data Not Collected"; nothing to change unless Apple asks.
7. **[W] Add for Review > Submit.** After approval, release it by hand.

## App information

| Field | Value |
|---|---|
| Name (30) | **Notes Backdrop** (14). Fallback **Notes Backdrop: Wallpaper** (25). The app is called Notes Backdrop on the Mac either way. See "Name availability" below |
| Subtitle (30) | **Notes or any folder as a graph** (30). Fallback, notes only: "Your notes, as a living graph" (29) |
| Bundle ID | `com.williamricchiuti.vaultwallpaper` (the existing record's; it can't change) |
| SKU | `com.williamricchiuti.vaultwallpaper` (existing record, Apple ID 6833131874) |
| Primary category | Productivity |
| Secondary category | Utilities |
| Price | Free |
| Age rating | 4+ (every question answered None/No) |
| Copyright | 2026 William Ricchiuti |
| Support URL | `https://github.com/william-ricchiuti/notes-backdrop/issues` |
| Marketing URL (optional) | `https://github.com/william-ricchiuti/notes-backdrop`. This is what the store shows as the developer website (the "seller URL"); the live 1.0 still points at `https://github.com/william-ricchiuti/constellate` |
| Privacy policy URL (required) | `https://github.com/william-ricchiuti/notes-backdrop/blob/main/PRIVACY.md` (the text below, in [`PRIVACY.md`](../../PRIVACY.md)) |

Don't use "Obsidian" (or Logseq, Dendron, Foam, Zettlr, org-roam) in the name, subtitle or
keywords: they're other people's trademarks (guideline 5.2.1; 2.3.7 for keywords). Saying the
app works with their folders in the description is fine.

### Name availability

Checked 2026-12-20 with Apple's public search API (`itunes.apple.com/search`, Mac and iOS
apps, US and UK storefronts) and `itunes.apple.com/lookup?id=6833131874`:

- No live app is named "Notes Backdrop" or "Notes Backdrop: Wallpaper". The closest names are
  "Backdrop" (Apps From Outer Space) and "BackdropInk" (Nyphex) on the Mac, and "Backdrops -
  Wallpapers" on iOS. None is the same name.
- The record itself is live as "Constellate: Graph Wallpaper" 1.0, seller URL
  `https://github.com/william-ricchiuti/constellate`.

Limits: the public API only sees apps that are on sale in the storefronts searched. A name
reserved by another developer's unreleased record, or one live only in other countries, does
not show. **Only App Store Connect can confirm it:** William types the name in App
Information and saves; if it's taken, App Store Connect says so on save, and the fallback is
**Notes Backdrop: Wallpaper**.

## Promotional text (170)

> Turn your notes, or any folder, into your desktop wallpaper. Every note or file is a dot, links
> are lines, and the picture changes when you save.

(145 characters. Promotional text can be changed at any time without a review.)

## Description (4000)

> Notes Backdrop turns your notes, or any folder, into your Mac's desktop wallpaper. Every note is
> a dot, linked notes are joined by lines, and the picture changes when you save a note.
>
> WHAT IT READS
> • Obsidian vaults: notes, wikilinks, tags and folders.
> • Logseq, Dendron, Foam, Zettlr and org-roam folders, and plain Markdown or org notes with
>   links: wikilinks, Markdown links and org links.
> • Any other folder: every file is a dot linked to its folder. Dots can be coloured by file type
>   and sized by file size. Only names, sizes and dates are used.
> The app detects what kind of folder you chose. To do that it may open some Markdown or org
> files in it and look for links. Settings shows what it found and lets you change it with
> "Read as". Until you choose a folder, a built-in sample graph shows.
> Outside Obsidian vaults the graph holds up to 35,000 files; build folders, package folders,
> caches and files that macOS has moved to iCloud are skipped. In an Obsidian vault, macOS may
> download notes it had moved to iCloud so their links can be read.
>
> MADE TO BE LEFT ON
> • Still when you start. With nothing new to show, it draws nothing at all.
> • Motion is up to you: a glow that breathes slowly, or a short effect when you save a note.
> • Motion stops in Low Power Mode, when the Mac runs hot, and on battery unless you choose
>   Showcase. Everything stops while the screen is covered, asleep or locked.
> • It remembers the graph's shape, so it doesn't have to work it out again after a restart.
>
> LOOKS
> • Night Sky: your notes as a field of stars. The most linked ones shine brightest, and links
>   between notes with the same tag become constellations.
> • Aurora Lite: soft curtains of light rising over your biggest groups of tags.
> • Ink & Paper: ink on warm paper. With motion on, saving a note bleeds a little ink.
> • Pulse: a still graph on dark slate. With motion on, light travels along the links from
>   the note you just saved.
> • Breathing Glow: glowing dots joined by faint lines, in one colour or coloured by tag, folder
>   or age.
> Colours, sizes, labels, clustering by tag and which folders to leave out are all in
> Settings, with presets to start from.
>
> PRIVATE BY DESIGN
> • Your notes never leave your Mac. The app has no account, no analytics and makes no
>   network connections.
> • It reads the folder you choose and does not modify your notes.
>
> FITS IN
> • Lives in the menu bar, with no Dock icon unless you want one.
> • Every display, every Space, behind your icons; clicks go straight through to the
>   desktop.
> • Export the current picture as a PNG.
> • Start at Login, if you like.
>
> Constellate is now Notes Backdrop: same app, new name.
>
> Notes Backdrop is free and has no in-app purchases.
>
> Obsidian is a trademark of Dynalist Inc. Notes Backdrop is an independent app, not
> affiliated with or endorsed by the makers of any app named here.

(2,833 characters.) The companion Obsidian plugin bullet is left out: the plugin isn't
released yet (no download on GitHub Releases, not in Obsidian's community store; it has to be
built from source). Once it ships, add back, after "Export the current picture as a PNG.":

> • Optional companion Obsidian plugin: highlight the note you have open and react the moment
>   you save. The plugin writes only its own small state file in its plugin folder.

**Check before submitting:** the trademark owner's name on obsidian.md (the live 1.0 listing
says Dynalist Inc.).

## Keywords (100)

```
wallpaper,graph,markdown,folder,files,desktop,knowledge,zettelkasten,links,second brain,backlinks
```

(97 characters, 11 keywords. Commas without spaces. Words from the name are already indexed,
so "notes" and "backdrop" are left out. "wallpaper" is not in the name "Notes Backdrop", so it
is in. To fit it, "notes" came out and so did "org", the weakest term: org-roam users are few
and "org" on its own matches unrelated searches.)

## What's New

Version 1.1, the first App Store update. 1.0 shipped as "Constellate: Graph Wallpaper" on
2026-12-11 from commit b49cac7, which already had the other notes apps, any-folder mode,
Choose Folder…, the sample graph and Show in Dock; so for App Store users 1.1 is the rename,
the new icon (commit c548a49) and the fixes in `CHANGELOG.md` under Unreleased. Leave the FIXED
part out if 1.1 is built from a commit without them:

> Constellate is now Notes Backdrop. Same app, new name, and a new icon to match.
> Your settings, chosen folder and presets carry over, so there is nothing to set up again.
> Pictures you exported before stay in Pictures > Constellate; new ones go to
> Pictures > Notes Backdrop.
>
> FIXED
> • Ignored folders are hidden however you type their name, and links to notes in them leave no
>   dot behind.
> • Code inside notes is no longer read as links and tags, and tags work in every language.
> • A link to a note whose name is used more than once goes to one note, not all of them.
> • Large vaults show their dots and links in the Breathing Glow look instead of one solid shape.
> • The app rests completely while nothing changes.
> • A mistake in the settings file no longer costs you your settings.

(Per `crates/app/src/migrate.rs`: the container's whole `Constellate` folder, bookmark
included, is copied once; old exports are not moved. Start at Login is the same login item
for the App Store build, since the bundle ID is unchanged.)

The plugin folder change ("constellate" to "notes-backdrop") is left out while the plugin is
unreleased. Once it ships, add: "If you use the companion Obsidian plugin, it now lives in
the folder notes-backdrop. A copy installed as constellate keeps working."

## Screenshots

Mac screenshots must be 16:10 at 1280×800, 1440×900, 2560×1600 or 2880×1800; 1 to 10 of them.
These five are 2880×1800 JPEGs in `screenshots/`, rendered with `render_vault` from William's
real vault (2,825 notes, read only), in this order:

1. `1-night-sky.jpg`: Night Sky
2. `2-aurora-lite.jpg`: Aurora Lite
3. `3-ink-paper.jpg`: Ink & Paper
4. `4-pulse-burst.jpg`: Pulse, mid-way through the light that runs out from a saved note
5. `5-default.jpg`: the default look

**Check before 1.1 (needs the real vault):** 2, 4 and 5 were made before Aurora Lite, Pulse and the
default look were redrawn, and 5 is one solid purple shape. Render all five again from the commit
1.1 is built from, so the store shows what the app draws. In Night Sky only links between notes
with the same tag are drawn.

They show the wallpaper alone. No note names are drawn (labels are off by default), so
nothing private is in them. Regenerate:

```bash
cargo build --release -p vw-render --example render_vault
target/release/examples/render_vault /path/to/vault out.png --theme night-sky --size 2880 1800 2
# --burst 0.45 adds Pulse's edit burst; then convert:
sips -s format jpeg -s formatOptions 92 out.png --out 1-night-sky.jpg
```

Stronger later (follow-up): the same pictures on a real desktop, with the menu bar, a few
icons and the open menu, plus one of the Settings window. Those need a screen capture on
William's Mac.

## App privacy ("nutrition label")

App Store Connect > App Privacy > Get Started:

- "Do you or your third-party partners collect data from this app?" **No, we do not collect
  data from this app.** → the page shows **Data Not Collected**.
- No tracking; the app links no third-party SDKs that collect anything.

This matches `PrivacyInfo.xcprivacy` (no tracking, no collected data types).

## Privacy policy text

> **Notes Backdrop privacy policy**
>
> Notes Backdrop does not collect, store or share any personal data. It reads the notes
> folder you choose, on your Mac, to draw your wallpaper. Its settings and the saved layout,
> which holds the names of your notes, stay on your Mac. Nothing is sent anywhere: the app has
> no account, no analytics, no advertising and makes no network connections. Exported pictures are saved
> where you can see them, in Pictures > Notes Backdrop.
>
> Questions: open an issue at https://github.com/william-ricchiuti/notes-backdrop/issues.

The full policy is [`PRIVACY.md`](../../PRIVACY.md); keep the two in step.

## App Review information

- Sign-in required: **No**.
- Contact: type the name, phone and email into App Store Connect only. This file is public.
- Attachment (optional): a short screen recording of the first run helps; **TODO** if wanted.
- Notes (4000):

> Notes Backdrop turns a folder of notes (for example an Obsidian vault), or any folder, into
> the desktop wallpaper: each note or file is a dot and each link a line, drawn with Metal.
>
> HOW TO TEST
> 1. Open the app. It has no Dock icon and no main window; it lives in the menu bar (an icon of
>    three linked dots). A built-in sample graph shows until a folder is chosen; on first
>    launch an Open panel asks for one (menu: Choose Folder…).
> 2. Pick any folder: a folder of .md notes, or any other folder, such as Documents, where
>    every file becomes a dot linked to its folder. A small demo vault of stargazing notes
>    (91 linked notes; unzip it and pick the folder inside):
>    https://github.com/william-ricchiuti/notes-backdrop/raw/main/packaging/appstore/demo-vault.zip
>    The graph appears behind the desktop icons within a few seconds.
> 3. Menu bar icon > Settings… changes the look (try the theme tiles); the wallpaper updates
>    live. Export PNG saves a picture to Pictures > Notes Backdrop.
> 4. Edit and save a note in the folder: the wallpaper updates.
> 5. Settings > App has two switches: Show in Dock, and Hide menu-bar icon. With the icon
>    hidden, open Notes Backdrop again (Finder, Spotlight or Launchpad) and Settings opens, where
>    the icon can be turned back on.
>
> WHY IT DRAWS BEHIND THE DESKTOP
> It is a live wallpaper. Its windows sit at the desktop window level (below the icons), on
> every Space, ignore mouse clicks so the desktop works normally, and stay out of Mission
> Control. It draws nothing when nothing changes and stops when the screen is covered or
> asleep.
>
> ENTITLEMENTS
> • User-selected files, read-only: to read the notes folder the user picks (and, optionally,
>   an old settings file to import). The app never writes to it.
> • App-scoped bookmarks: to keep access to that folder after a restart.
> • Pictures folder: Export PNG saves into Pictures > Notes Backdrop.
> • Outgoing network connections: required by WKWebView in the sandbox to display the Settings
>   window, whose page is bundled in the app and served in-process. The app itself makes no
>   network connections.
>
> The app is free, has no account, collects no data and contains no in-app purchases.
