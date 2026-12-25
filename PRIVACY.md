# Notes Backdrop privacy policy

_Last updated: 25 December 2026_

Notes Backdrop does not collect, store or share any personal data.

- **Your notes stay on your Mac.** The app reads the notes folder you choose, on your Mac, to
  draw your wallpaper. It never changes your notes.
- **Settings stay on your Mac.** Its settings include the folder you chose, the folders you
  told it to ignore, your tag colours and a focus note if you set one. It also saves the
  position of every dot so the picture comes back quickly. That file, `layout.json`, holds the
  names of your notes, or the paths of your files if you chose an ordinary folder. After an
  import, or a mistake in the settings file, an older copy of your settings is kept next to it.
  If you back up your Mac, all of these are in the backup.
- **Folders you tell it to ignore** are left out of the picture and of that file. One exception:
  if a visible note links to a hidden one by a second name (an alias) that only the hidden note
  mentions, the app can't tell, so that name is saved and drawn as a dot without a label. Older
  versions (App Store 1.0, and the download up to 1.0.0-beta.2) do less: they hide a folder only
  if its name or path is typed exactly, without a slash at either end, and they save and draw the
  name in any link from a visible note to a hidden one.
- **The app sends none of this anywhere.** It has no account, no analytics, no advertising and
  no tracking. It contains no third-party code that collects data.
- **One update check a day, outside the App Store.** The download from GitHub and the
  Homebrew version check for updates once a day (with Sparkle): one small HTTPS request for an
  `appcast.xml` file on GitHub. It carries nothing about you or your notes beyond what any web
  request carries: your IP address, the app's name and version, and any cookie GitHub set on an
  earlier check. If you accept an update, the app downloads it from GitHub too. To turn the
  daily check off, run
  `defaults write com.williamricchiuti.notesbackdrop SUEnableAutomaticChecks -bool NO` in
  Terminal, then quit and reopen the app. The Mac App Store version has no updater and makes no
  network connections.
- **Exported pictures** are saved where you can see them, in Pictures > Notes Backdrop.

Apart from the update check, this applies to every version of the app: the Mac App Store
version, the download from GitHub and the Homebrew version.

**If your notes are in iCloud Drive,** macOS may download files it had moved to iCloud when the
app reads an Obsidian vault.

**The optional Obsidian plugin** writes one small file of its own, `state.json`, in its plugin
folder inside your vault, so the app can highlight the note you have open. It holds the path of
that note and, for half a minute, the note you just saved and when. That includes notes in
folders you told the app to ignore, unless you also list them in the plugin's own "Folders to
leave out". The file is deleted when you turn sharing off, disable the plugin or quit Obsidian.
The plugin does not change your notes and sends nothing itself. But if your vault syncs (iCloud
Drive, Dropbox, git), that file can be copied along with the rest of it.

If this policy ever changes, the new version will be published here, with a new date, before
the app changes.

Questions: open an issue at
<https://github.com/william-ricchiuti/notes-backdrop/issues>.
