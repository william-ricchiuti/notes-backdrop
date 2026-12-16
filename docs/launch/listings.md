# Listing packets

**Status: SUBMITTED 2026-12-15** (flip step 11, approved by William).

| Listing | PR | Placement | Status |
|---|---|---|---|
| [jeffreyjackson/mac-apps](https://github.com/jeffreyjackson/mac-apps): Screensavers and Wallpapers | [#193](https://github.com/jeffreyjackson/mac-apps/pull/193) | alphabetical, between Frostline and Octosaver | Open, awaiting review; its link check needs a maintainer to approve workflows for a first-time contributor |
| [kmaasrud/awesome-obsidian](https://github.com/kmaasrud/awesome-obsidian): External Tools → Other | [#174](https://github.com/kmaasrud/awesome-obsidian/pull/174) | table row appended to the end of the section (its rule: maintainers order entries) | Open; the list looks dormant (no merge since 2023-11, ~80 open PRs) |

Forks: `william-ricchiuti/mac-apps` and `william-ricchiuti/awesome-obsidian`, branch `add-notes-backdrop`.

The "prepared listing packets" the rename brief mentions were never found (searched 2026-12-15),
so the text below was written fresh and is what was submitted.

## mac-apps (open-source macOS apps list)

Entry line (verbatim from the brief):

```markdown
- [Notes Backdrop](https://github.com/william-ricchiuti/notes-backdrop) - Live desktop wallpaper drawn from your notes folder link graph.
```

Placement: **Screensavers and Wallpapers**, alphabetically between Frostline and Octosaver
(checked against the live list at submission).

PR title: `Add Notes Backdrop`

PR body:

```markdown
Adds [Notes Backdrop](https://github.com/william-ricchiuti/notes-backdrop) to Screensavers and Wallpapers.

Notes Backdrop: your notes link graph as a live Mac wallpaper. A native Rust + wgpu
menu-bar app (macOS 13+, Apple Silicon and Intel) that draws an Obsidian vault, a Logseq /
Dendron / Foam / Zettlr / org-roam folder, plain Markdown or any folder as the desktop
wallpaper, and redraws only when notes change.

- License: MIT
- Signed and notarized DMG, Homebrew cask, Sparkle updates
- Previously called Constellate (and Vault Wallpaper)

Placed alphabetically; I followed the contributing guidelines.
```

icons in the entry.)

## awesome-obsidian

Entry (the list uses a Name | Description | Credits table in External Tools → Other):

```markdown
| [Notes Backdrop](https://github.com/william-ricchiuti/notes-backdrop) | Your vault's link graph as a live macOS desktop wallpaper that updates as you write. Native app; Obsidian doesn't need to be running. | [William Ricchiuti](https://github.com/william-ricchiuti) |
```

Placement: appended to the end of External Tools → Other, as its CONTRIBUTING asks. The web
version for Windows/Linux is mentioned in the PR body only.

PR title: `Add Notes Backdrop (vault graph as desktop wallpaper)`

PR body:

```markdown
Adds [Notes Backdrop](https://github.com/william-ricchiuti/notes-backdrop): your vault's link
graph as a live macOS desktop wallpaper. It reads the vault directly (wikilinks, aliases,
tags), redraws when notes change, and has an optional companion plugin that highlights the
note you have open. Open source (MIT), macOS 13+.

A web version for Windows and Linux: [notes-backdrop-web](https://github.com/william-ricchiuti/notes-backdrop-web).
```

## Tracker rows

| Listing | Entry | Status |
|---|---|---|
| mac-apps: Screensavers and Wallpapers | Notes Backdrop | Submitted 2026-12-15, PR #193 |
| awesome-obsidian: External Tools → Other | Notes Backdrop | Submitted 2026-12-15, PR #174 |
