# Cask for William's tap, github.com/william-ricchiuti/homebrew-tap (Casks/notes-backdrop.rb).
# This copy is the template. `packaging/homebrew/bump-cask.sh <version> <dmg> <tap-dir>` writes
# it into the tap with the release's version and sha256; CI does the same and opens a PR.
#
# Homebrew 7+ refuses casks from untrusted taps: users run
# `brew trust --cask william-ricchiuti/tap/notes-backdrop` before installing (README).
cask "notes-backdrop" do
  version "1.0.0-beta.1"
  sha256 "0000000000000000000000000000000000000000000000000000000000000000"

  url "https://github.com/william-ricchiuti/notes-backdrop/releases/download/v#{version}/Notes-Backdrop-#{version}.dmg"
  name "Notes Backdrop"
  desc "Notes link graph as a live desktop wallpaper"
  homepage "https://github.com/william-ricchiuti/notes-backdrop"

  # Betas are GitHub pre-releases, which :github_latest skips; :github_releases sees them.
  livecheck do
    url :url
    strategy :github_releases
  end

  # Sparkle updates the app in place, so `brew upgrade` leaves it alone.
  auto_updates true
  # Same as ">= :ventura"; current `brew style` wants the bare symbol (Homebrew/OSDependsOn).
  depends_on macos: :ventura

  app "Notes Backdrop.app"

  # Start at Login registers the app as a login item; remove it with the app.
  uninstall quit:       "com.williamricchiuti.notesbackdrop",
            login_item: "Notes Backdrop"

  # Settings, layout cache and custom presets; WebKit data from the settings window; Sparkle's
  # state lives under Caches and Preferences. Exported PNGs in ~/Pictures are the user's.
  zap trash: [
    "~/Library/Application Support/Notes Backdrop",
    "~/Library/Caches/com.williamricchiuti.notesbackdrop",
    "~/Library/HTTPStorages/com.williamricchiuti.notesbackdrop",
    "~/Library/Preferences/com.williamricchiuti.notesbackdrop.plist",
    "~/Library/Saved Application State/com.williamricchiuti.notesbackdrop.savedState",
    "~/Library/WebKit/com.williamricchiuti.notesbackdrop",
  ]
end
