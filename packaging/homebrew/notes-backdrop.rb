# Cask for William's tap, github.com/william-ricchiuti/homebrew-tap (Casks/notes-backdrop.rb).
# This copy is the template: `packaging/homebrew/bump-cask.sh <version> <dmg> <tap-dir>` writes
# it into the tap, without this header and with the release's version and sha256, so change the
# cask here and never in the tap. CI does the same and opens a PR.
#
# Current Homebrew refuses casks from untrusted taps: users run
# `brew trust --cask william-ricchiuti/tap/notes-backdrop` before installing (README).
cask "notes-backdrop" do
  version "1.0.0-beta.1"
  sha256 "0000000000000000000000000000000000000000000000000000000000000000"

  url "https://github.com/william-ricchiuti/notes-backdrop/releases/download/v#{version}/Notes-Backdrop-#{version}.dmg"
  name "Notes Backdrop"
  desc "Notes link graph as a live desktop wallpaper"
  homepage "https://github.com/william-ricchiuti/notes-backdrop"

  # Betas are GitHub pre-releases, which Homebrew's own check skips. While there are only betas,
  # look at them; once a stable version is out, look at stable ones alone (bump-cask.sh then
  # leaves betas out of the cask, too).
  livecheck do
    url :url
    regex(/^v(\d+(?:\.\d+)+(?:-[0-9A-Za-z.-]+)?)$/i)
    strategy :github_releases do |json, regex|
      releases = json.reject { |release| release["draft"] }
      stable = releases.reject { |release| release["prerelease"] }
      (stable.empty? ? releases : stable).filter_map { |release| release["tag_name"]&.[](regex, 1) }
    end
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
  # The app was called Vault Wallpaper, then Constellate, and copied those apps' folders on first
  # launch. The old copies hold note names, so remove them too, unless an old app is still there.
  zap trash: [
    "~/Library/Application Support/Notes Backdrop",
    "~/Library/Caches/com.williamricchiuti.notesbackdrop",
    "~/Library/HTTPStorages/com.williamricchiuti.notesbackdrop",
    "~/Library/HTTPStorages/com.williamricchiuti.notesbackdrop.binarycookies",
    "~/Library/Preferences/com.williamricchiuti.notesbackdrop.plist",
    "~/Library/Saved Application State/com.williamricchiuti.notesbackdrop.savedState",
    "~/Library/WebKit/com.williamricchiuti.notesbackdrop",
  ] + (Dir["{,#{Dir.home}}/Applications/{Constellate,Vault Wallpaper}.app"].any? ? [] : [
    "~/Library/Application Support/Constellate",
    "~/Library/Application Support/Vault Wallpaper",
  ])
end
