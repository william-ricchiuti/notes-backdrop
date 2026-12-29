# Parity test

The Rust reader (`crates/core`) must produce the same graph and excerpts as the web
version's `parser.js`. Node and link *order* is ignored; everything else must match,
except for the differences listed below.

```bash
parity/run.sh <notes-backdrop-web checkout> [vault [ignore-path...]]
```

The two halves need different versions of the web app:

- **Graph and excerpts:** a version whose changelog says "Links and tags closer to
  Obsidian" (after v1.3.1). Older ones read code as links, cut tags at the first accent
  and link a name to every note that has it; the native app did the same until December
  2026 and no longer does.
- **Config:** **v1.2.0** (commit `b18445d`). v1.3.0 added `graphSource` and changed
  `idleFps`, so the config cases don't match a newer checkout. Point `CONFIG_WEB` at a
  second checkout: `CONFIG_WEB=../web-1.2.0 parity/run.sh ../notes-backdrop-web`.

Parity covers Obsidian vaults only. `vw-dump` reads a folder as `obsidian` unless you pass
`--kind` (`notes`, `logseq`, `dendron`, `folder`), so `run.sh` checks exactly the reader the
web version has. The other kinds have their own unit tests in `crates/core`.

- Always checks a generated edge-case vault (`make-fixture.js`): duplicate names,
  case-insensitive and path links, aliases, headings, embeds and attachments, every tag
  syntax, code, tables, drawings, CRLF, BOM, Unicode names and spaces, hidden and ignored
  folders and links into them.
- Pass your own vault to check it too, for example
  `parity/run.sh ../notes-backdrop-web ~/Vault .obsidian`.
- `make-big.js <dir> [n]` generates a synthetic vault (35,000 notes by default) for
  speed tests.

Results on 2026-12-25: identical on the fixture (3 variants and 44 excerpts) against the
web version with its parser fixes (not yet released then), and on 300 random vaults. On 2026-11-05, against v1.2.0
and before the reader changed: identical on a real vault (2,806 nodes, 9,043 links,
2,597 excerpts) and a 35,000-note synthetic vault (104,141 links).

Known differences, on purpose:

- **Markdown links** (`[text](note.md)`) in an Obsidian vault: the web version counts them,
  the native app doesn't (`docs/beyond-obsidian.md`).
- **Symlinks:** the web version follows them, the native app doesn't.
- **`ignorePaths`:** the native app also hides a note written without its extension
  (`Private/Diary`) and takes `Private/*`, `~/…` and the full path. It ignores case
  everywhere, the web version only on macOS and Windows.
- **A link to an ignored name** (`[[Private/Not written yet]]`, or `[[Private]]` with `Private`
  on the list) leaves no dot in the native app even when no such note exists.
- **Notes over 16 MB:** the native app reads only the first 16 MB.
- **Code:** a line such as `` ```x``` `` is inline code in the native app and opens a code
  block in the web version. Spans written with two or more backticks can differ too.

- **Embeds of names with a dot** (`![[Meeting 10.30]]`): the web version takes the end for a
  file type and drops them.
- An unresolved `[[/Name]]` is shown as `Name`; the web version keeps the slash.

The fixture avoids all of these; Rust tests cover the native side. It also avoids notes
named `toString` and links like `[[constructor]]`, which crashed `parser.js` v1.2.0.

## Config

`config-js.js <web checkout>` (also run by `run.sh`) feeds configs through `parser.js`'s
`sanitizePersistedConfig` and `sanitizeConfigPatch` and checks `vw_core::config` against
them: every `presets.json` entry (as a patch and as a whole file), `config.example.json`,
every theme id, and about 150 deliberately bad values (wrong types, out-of-range
numbers, `null`s, bad nested `labelStyle`/`safeArea`/`rotate`, UTF-16 length and JS
`trim` edge cases, non-object roots).

- Patches must match exactly: same accept/reject, same cleaned values.
- Whole files differ on purpose: the web version rejects a file with one bad key, the
  native app drops that key and keeps the rest. So Rust must flag a file as clean exactly
  when `parser.js` accepts it, drop exactly the keys `parser.js` refuses, and produce what
  `parser.js` gives for the file without them.
- `port`, `refreshMs`, `fastHash` and `renderer` are checked for accept/reject only;
  the native app never keeps them.
- Not compared: `vaultPath` existence (`parser.js` requires the folder to exist; Rust
  leaves that to the app) and a missing `vaultPath` (required on the web, optional
  natively until the user picks a vault).

Results on 2026-11-05: 414 cases identical (213 files, 201 patches, 34 presets).

## Layout comparison

`layout-js.js <web checkout> <vault> <out.json> [force|rings|timeline|galaxy]` runs the web
version's layout (`layout-core.js` + d3) with the worker's settle rule. Draw it, and the Rust
layout from `cargo run --release --example layout_bench -- <vault> --out rust.json`, with
`cargo run --release --example draw_layout -- <graph.json> <positions.json> <out.png>`.
Layouts are compared by eye: the starting points differ, so positions never match exactly.
