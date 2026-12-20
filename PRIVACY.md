# Notes Backdrop privacy policy

_Last updated: 15 December 2026_

Notes Backdrop does not collect, store or share any personal data.

- **Your notes stay on your Mac.** The app reads the notes folder you choose, on your Mac, to
  draw your wallpaper. It never changes your notes.
- **Settings stay on your Mac.** It keeps its settings and a cache of the graph's layout on
  your Mac.
- **Nothing is sent anywhere.** The app has no account, no analytics, no advertising and no
  tracking. It contains no third-party code that collects data.
- **One update check a day, outside the App Store.** The download from GitHub and the
  Homebrew version check for updates once a day (with Sparkle): one small HTTPS request for an
  `appcast.xml` file on GitHub, which carries nothing about you or your notes beyond what any
  web request carries (your IP address and the app's version). You can turn it off in the
  update window or with
  `defaults write com.williamricchiuti.notesbackdrop SUEnableAutomaticChecks -bool NO`.
  The Mac App Store version has no updater and makes no network connections.
- **Exported pictures** are saved where you can see them, in Pictures > Notes Backdrop.

Apart from the update check, this applies to every version of the app: the Mac App Store
version, the download from GitHub and the Homebrew version. The optional companion Obsidian plugin writes one small file
of its own, `state.json`, in its plugin folder inside your vault, to tell the app which note
is open. It does not modify your notes and sends nothing anywhere either.

If this policy ever changes, the new version will be published here, with a new date, before
the app changes.

Questions: open an issue at
<https://github.com/william-ricchiuti/notes-backdrop/issues>.
