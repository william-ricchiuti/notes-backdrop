# Homebrew tap after the flip

Today: GitHub's tap has **no cask** (only `Casks/.gitkeep`), its description says "Homebrew tap
for Vault Wallpaper", and its README says Constellate's cask "arrives with its first release".
A local, unpushed commit (c124d93) adds `Casks/constellate.rb`; it should not be pushed. The
release (flip step 5) writes `Casks/notes-backdrop.rb` with `packaging/homebrew/bump-cask.sh`.

## Repo description

> Homebrew casks for William Ricchiuti's apps: Notes Backdrop

## README

```markdown
# william-ricchiuti/homebrew-tap

Homebrew casks for William Ricchiuti's apps.

## Notes Backdrop

Notes Backdrop: your notes link graph as a live Mac wallpaper.

    brew trust --cask william-ricchiuti/tap/notes-backdrop
    brew install --cask william-ricchiuti/tap/notes-backdrop

Homebrew 7 and later ask you to trust a cask from someone else's tap first. The app updates
itself (Sparkle), so `brew upgrade` leaves it alone. Source:
[notes-backdrop](https://github.com/william-ricchiuti/notes-backdrop).

Notes Backdrop was previously called Constellate (and Vault Wallpaper before that). There is
no cask under the old names.
```

## Brew copy, everywhere (site, README, announcement)

Correct once the cask is pushed (flip step 6), and not before:

    brew trust --cask william-ricchiuti/tap/notes-backdrop
    brew install --cask william-ricchiuti/tap/notes-backdrop

The live site still says `…/tap/vault-wallpaper`, a cask that no longer exists; the site
branch `rename/notes-backdrop` fixes it and deploys at step 8, after the cask is up.
