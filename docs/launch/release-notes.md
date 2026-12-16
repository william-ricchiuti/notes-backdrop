# Release notes: first release as Notes Backdrop

Suggested version **1.0.0-beta.2**: 1.0.0-beta.1 was published once as Vault Wallpaper
(2026-11-09) and withdrawn, so reusing its number would be confusing. release.sh uses the
`CHANGELOG.md` section for the version, so put this text there (rename `[Unreleased]`).

---

**Notes Backdrop: your notes link graph as a live Mac wallpaper.**

Notes Backdrop was previously called Constellate (and Vault Wallpaper before that). Same app,
new name, and it now reads more than Obsidian.

**New**
- Other notes apps: Logseq, Dendron, Foam, Zettlr, org-roam, or plain Markdown and org notes.
- Any folder: every file is a dot linked to its folder, coloured by type.
- Automatic detection of what kind of folder you chose, with a **Read as** override.
- Show in Dock and Hide menu-bar icon settings.

**Coming from Constellate or Vault Wallpaper**
- The first launch copies your settings, presets and layout. Nothing old is moved or deleted.
- If the old app is still running, Notes Backdrop says so: quit it and move it to the Bin.
- Turn Start at Login on again if you used it.
- The Obsidian companion plugin's id is now `notes-backdrop`; the old `constellate` plugin
  folder keeps working.

**Install**: download `Notes-Backdrop-1.0.0-beta.2.dmg` below, or
`brew trust --cask william-ricchiuti/tap/notes-backdrop && brew install --cask william-ricchiuti/tap/notes-backdrop`.
macOS 13 or later, Apple Silicon or Intel.

The web version for Windows and Linux is now
[notes-backdrop-web](https://github.com/william-ricchiuti/notes-backdrop-web).
