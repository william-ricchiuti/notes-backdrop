# Public flip checklist

One sitting, in this order. **Each step needs William's explicit OK.** Never create a repo
under an old name in his account afterwards: that breaks GitHub's redirect.

| # | Step | Depends on | Check after |
|---|---|---|---|
| 1 | Official USPTO trademark check for "Notes Backdrop" | nothing | result recorded |
| — | Domains: skipped by William's decision (2026-12-15); buying one is his call | — | — |
| 2 | Rename GitHub repo `constellate` → `notes-backdrop` | 1 | `gh repo view william-ricchiuti/notes-backdrop`; old URL redirects |
| 3 | Update this clone's remote, push local `main` (rename merge b409b8d + 7eb2a6d and the launch kit) | 2 | `git log origin/main..main` is empty |
| 4 | Rename GitHub repo `obsidian-live-wallpaper` → `notes-backdrop-web`; update the remote; push `rename/notes-backdrop-web` and merge it (PR) | 1 | old URL redirects; CI green |
| 5 | Publish the first native release under the new name (`packaging/release.sh 1.0.0-beta.2`, local, signed and notarized). It uploads the DMG and appcast and writes `Casks/notes-backdrop.rb` in the tap | 3 | DMG downloads; `curl -fsSL …/notes-backdrop/releases/download/appcast/appcast.xml` |
| 6 | Tap: drop the unpushed local `constellate` cask commit (c124d93), commit `notes-backdrop.rb`, README and description from [tap.md](tap.md), push | 5 | `brew trust --cask william-ricchiuti/tap/notes-backdrop && brew install --cask william-ricchiuti/tap/notes-backdrop` |
| 7 | npm: publish `notes-backdrop-web` from the merged web repo; `npm deprecate obsidian-live-wallpaper "Renamed to notes-backdrop-web"` | 4 | `npx notes-backdrop-web --help` |
| 8 | Website: merge `rename/notes-backdrop` and deploy | 5, 6 (its brew copy needs the cask) | `/work/notes-backdrop/` loads; `curl -sI …/work/vault-wallpaper/` is a 301 |
| 9 | Point domains, if bought | 8 | — |
| 10 | Verify: Sparkle update check from an installed build, old repo URLs redirect, old site slug redirects | 5–8 | all three |
| 11 | Submit the listing packets in [listings.md](listings.md) (recompute neighbours first) | 10 | PR links recorded |
| 12 | Announce last ([announcement.md](announcement.md)) | 11 | — |

App Store (separate): the existing record "Constellate: Graph Wallpaper" (live since
2026-12-11) gets version 1.1 as Notes Backdrop, keeping its bundle id
`com.williamricchiuti.vaultwallpaper` and SKU `com.williamricchiuti.vaultwallpaper`; rename it in App
Information (fallback "Notes Backdrop: Wallpaper"). See packaging/appstore/README.md.

Before step 5: rename `## [Unreleased]` in `CHANGELOG.md` to `## [1.0.0-beta.2] - <date>`
(release.sh takes the notes from that section) and bump `crates/app/Cargo.toml`.
