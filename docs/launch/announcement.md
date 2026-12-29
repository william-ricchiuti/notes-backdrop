# Launch announcement (draft, nothing posted)

Notes Backdrop 1.0.0-beta.2 is its first release under this name, so this is written as a launch,
not a rename. The old names get one line at the end. Vault Wallpaper's only beta was withdrawn;
Constellate has been on the Mac App Store since 2026-12-11 as "Constellate: Graph Wallpaper",
and that listing becomes Notes Backdrop with version 1.1, so post after 1.1 is live there.

Every claim here is checked against the README and the live release (2026-12-15). Post where
William shares his work; GitHub needs nothing more (README, release notes and redirects
already cover the rename).

## Short (social, under 280 characters)

> Notes Backdrop turns your notes into your Mac's wallpaper. Every note is a dot, linked notes are
> joined by lines, and it changes when you save. Obsidian, Logseq, Dendron, Markdown or any folder.
> Free, open source, macOS 13+.
> https://github.com/william-ricchiuti/notes-backdrop

## Medium (forum or Reddit post: r/ObsidianMD, the Obsidian forum's Share & Showcase, r/macapps)

**Title:** Notes Backdrop: your notes link graph as a live Mac wallpaper (free, open source)

> I made a small Mac app that draws your notes behind your desktop icons. Every note is a dot,
> linked notes are joined by lines, and the picture changes when you save a note.
>
> - Reads Obsidian vaults directly (wikilinks, tags), so Obsidian doesn't need to be
>   open. Also Logseq, Dendron, Foam, Zettlr, org-roam and plain Markdown, or any folder
>   (every file a dot linked to its folder).
> - Five looks: Default (with presets), Night Sky, Aurora Lite, Ink & Paper and Pulse.
> - Light: it draws only when something changes, and nothing while it's covered. About
>   70 MB of memory at rest with my 2,600 notes, on an M3 Pro.
> - Native Rust + wgpu menu-bar app. No browser, no Node, no local server, no wallpaper host.
> - Optional Obsidian plugin that highlights the note you have open (for now you build it from
>   the source).
>
> macOS 13 or later, Apple Silicon or Intel. Signed and notarized; it updates itself.
>
> Download: https://github.com/william-ricchiuti/notes-backdrop/releases
> Homebrew: `brew trust --cask william-ricchiuti/tap/notes-backdrop`, then
> `brew install --cask william-ricchiuti/tap/notes-backdrop`
>
> On Windows or Linux there's a web version: `npx notes-backdrop-web --vault <path>`
> (https://github.com/william-ricchiuti/notes-backdrop-web).
>
> It's a beta, so feedback and bug reports are very welcome:
> https://github.com/william-ricchiuti/notes-backdrop/issues

Before posting to a subreddit or forum, check its self-promotion rules; r/ObsidianMD and the
Obsidian forum expect the author to say they made it (the text above does).

## Long (blog post or newsletter)

**Notes Backdrop: your notes link graph as a live Mac wallpaper**

My notes have a shape. Obsidian shows it in its graph view, but that's a panel you open on
purpose and close again. I wanted it somewhere I'd see it all day without asking: behind my
desktop icons.

Notes Backdrop does that. Point it at a notes folder and every note becomes a dot, with lines
between the ones that link to each other. Save a new note and it appears on the wallpaper. It reads
Obsidian vaults directly, so Obsidian doesn't have to be running, and it also reads Logseq,
Dendron, Foam, Zettlr, org-roam and plain Markdown. Point it at any other folder and you get a
map of the folder itself.

It started as a web page: a Node server drawing the graph in a browser that a wallpaper app
pinned to the desktop. It worked, but three programs had to run for one picture, and a
browser redrawing all day is more than a wallpaper should cost. So I rewrote it as a small
native Mac app in Rust that draws with the GPU and only when something changes. Covered by
windows, it draws nothing. With my 2,600 notes it sits around 70 MB of memory.

It ships with five looks: Default (with presets like Neon, Blueprint and Synthwave), Night
Sky (notes as stars, tags as constellations), Aurora Lite, Ink & Paper and Pulse. Motion is off until
you turn it on; then saving a note makes the ink bleed, or sends light out along its links. An optional
Obsidian plugin, which you build from the source for now, highlights the note you have open.

Notes Backdrop is free and open source (MIT), for macOS 13 or later on Apple Silicon or
Intel. It's signed, notarized and updates itself.

- Download: https://github.com/william-ricchiuti/notes-backdrop/releases
- Homebrew: `brew trust --cask william-ricchiuti/tap/notes-backdrop`, then
  `brew install --cask william-ricchiuti/tap/notes-backdrop`
- Windows and Linux: the web version, `npx notes-backdrop-web --vault <path>`
- More: https://william-ricchiuti.com/work/notes-backdrop/

It's in beta. If something looks wrong, or your notes app isn't read the way you expect,
open an issue: https://github.com/william-ricchiuti/notes-backdrop/issues

_Notes Backdrop was called Constellate (and Vault Wallpaper before that) while it was being
built; old links redirect._
