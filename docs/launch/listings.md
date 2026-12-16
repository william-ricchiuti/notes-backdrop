# Listing packets (held: submit only after the flip, with William's OK)

**Status: HELD pending rename execution.** The "prepared listing packets" the rename brief
mentions were not found on this Mac, in the vault, in Google Drive or in Claude artifacts
(searched 2026-12-15), so these are written fresh. Check them against the originals if those
turn up.

## mac-apps (open-source macOS apps list)

Entry line (verbatim from the brief):

```markdown
- [Notes Backdrop](https://github.com/william-ricchiuti/notes-backdrop) - Live desktop wallpaper drawn from your notes folder link graph.
```

Placement: **Screensavers and Wallpapers**, alphabetically in the **N** range. Recompute the
neighbours against the live list at submission time; don't guess them now.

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

Entry line:

```markdown
- [Notes Backdrop](https://github.com/william-ricchiuti/notes-backdrop) - Your vault's link graph as a live macOS desktop wallpaper, updated as you write. Native app, no Obsidian required.
```

Placement: the section for tools / apps that work with Obsidian vaults (check the current
headings at submission time). Mention the web version for Windows/Linux in the PR body only.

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
| mac-apps: Screensavers and Wallpapers | Notes Backdrop | Held, pending rename execution |
| awesome-obsidian | Notes Backdrop | Held, pending rename execution |
