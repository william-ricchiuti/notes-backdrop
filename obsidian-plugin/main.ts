// Notes Backdrop companion: tells the wallpaper app which note you have open.
//
// It writes one small JSON file inside the vault,
//   <vault>/.obsidian/plugins/notes-backdrop/state.json
// which the app watches. The plugin opens no port and uses no network. The file is part
// of the vault folder though, so whatever syncs or backs up that folder may copy it (see
// "Synced vaults and git" in the README); it therefore names as little as it can.
//
// The file is written atomically (temp file + rename), debounced, and only when its
// content changes, plus a heartbeat every couple of minutes while a note is open, so the
// app can tell Obsidian still is (it ignores a state older than five minutes). It is deleted
// when sharing is off, the plugin is disabled or Obsidian quits.

import { type App, FileSystemAdapter, Plugin, PluginSettingTab, Setting, type TAbstractFile, TFile } from "obsidian";
import { promises as fs } from "fs";
import * as os from "os";
import * as path from "path";

/// Bumped when the file's meaning changes; the app ignores versions it doesn't know.
const VERSION = 1;
/// Coalesces a burst of events (switching notes fires several) into one write.
const DEBOUNCE_MS = 250;
/// How often the heartbeat looks, and how old the file must be for it to be rewritten.
/// Together they keep the file under 3 minutes old, well inside the app's limit of 5.
const TICK_MS = 60 * 1000;
const REFRESH_AFTER_MS = 110 * 1000;
/// A save is news for a moment only (the app animates one at most 10 seconds old), so
/// after this the file is written again without it.
const SAVE_SHOWN_MS = 30 * 1000;
/// The app ignores a state older than this.
const STALE_MS = 5 * 60 * 1000;
/// Keeps the state file out of a vault's git history, and itself with it.
const GITIGNORE = "# Written by the Notes Backdrop plugin. Which note is open doesn't belong in a repository.\nstate.json*\n.gitignore\n";

interface Settings {
  enabled: boolean;
  /// Folders (names or vault-relative paths) whose notes are never written to the file.
  leaveOut: string[];
}

/// What the app reads. Paths are vault-relative with "/" separators, as Obsidian
/// reports them ("Folder/Note.md").
interface State {
  version: number;
  /// The note in the active editor, or null when none (or it is in a left-out folder).
  active: string | null;
  /// The note saved in the last few seconds while open in Obsidian, and when (ms since epoch).
  saved: string | null;
  savedAt: number | null;
  /// When this state was written (ms since epoch).
  updated: number;
}

/// The form names are compared in: composed accents, no case.
const fold = (s: string) => s.normalize("NFC").toLowerCase();

/// A `leaveOut` entry in the form paths are compared in, however the folder was written:
/// "Private/", "/Private", "./Private", "Private/*", "~/Vault/Private" or the full path.
/// Empty when nothing is left to compare. The app's rule for "Ignored paths" (`ignore_pattern`
/// in crates/core/src/vault/scan.rs), so that the same line means the same in both.
function leaveOutPattern(vault: string, entry: string): string {
  const full = fold(entry.trim().replace(/^~(?=\/)/, os.homedir()));
  const root = fold(vault).replace(/\/+$/, "");
  const rest = full === root || full.startsWith(`${root}/`) ? full.slice(root.length) : full;
  const segs = rest.split("/").filter((s) => s !== "" && s !== ".");
  while (/^\*\*?$/.test(segs[segs.length - 1] ?? "")) segs.pop();
  while (segs[0] === "**") segs.shift();
  return segs.join("/");
}

/// True when the note `file` (a path in the vault) is left out: an entry is a folder's or
/// note's name, at any depth, or its path. ".md" may be missing.
function isLeftOut(vault: string, file: string, leaveOut: string[]): boolean {
  const rel = fold(file);
  const stem = rel.replace(/\.md$/, "");
  return leaveOut.some((entry) => {
    const p = leaveOutPattern(vault, entry);
    if (p === "") return false;
    if (rel === p || stem === p || rel.startsWith(`${p}/`)) return true;
    return !p.includes("/") && (rel.split("/").includes(p) || stem.split("/").pop() === p);
  });
}

/// The number the disk gives the plugin's folder. A synced copy of the state file on
/// another computer sits in a folder with another number, which is how the app there knows
/// that the open note isn't its own. Unlike the computer's name, it tells nobody anything.
async function folderId(dir: string): Promise<string> {
  // Node gives a signed number, the app reads an unsigned one: they differ on network and
  // other drives that use all 64 bits.
  return BigInt.asUintN(64, (await fs.stat(dir, { bigint: true })).ino).toString();
}

export default class NotesBackdropPlugin extends Plugin {
  settings: Settings = { enabled: true, leaveOut: [] };
  private saved: string | null = null;
  private savedAt: number | null = null;
  /// The last content written, without `updated`, to skip writes that change nothing.
  private lastKey = "";
  private lastWrite = 0;
  private timer: number | null = null;
  /// Rewrites the file once the save it names is old news.
  private forget: number | null = null;
  /// Set on unload: nothing is written after it.
  private closed = false;
  /// Nothing is written before this time: while quitting, Obsidian saves the note you were
  /// typing in, which would bring the file back.
  private quietUntil = 0;
  /// Writes and the final delete, one after the other.
  private queue: Promise<void> = Promise.resolve();

  async onload() {
    this.settings = Object.assign({ enabled: true, leaveOut: [] }, await this.loadData());
    this.addSettingTab(new NotesBackdropSettingTab(this.app, this));

    this.registerEvent(this.app.workspace.on("file-open", () => this.schedule()));
    this.registerEvent(this.app.workspace.on("active-leaf-change", () => this.schedule()));
    this.registerEvent(this.app.vault.on("modify", (f) => this.onModify(f)));
    this.registerEvent(this.app.vault.on("rename", () => this.schedule()));
    // Quitting doesn't unload plugins; Obsidian waits for the tasks added here.
    this.registerEvent(this.app.workspace.on("quit", (tasks) => tasks.add(() => this.quit())));
    this.registerInterval(window.setInterval(() => this.heartbeat(), TICK_MS));
    // A file left behind by a crash goes, if sharing has since been turned off.
    if (!this.settings.enabled) void this.remove();
    this.app.workspace.onLayoutReady(() => this.schedule());
  }

  onunload() {
    this.closed = true;
    void this.remove();
  }

  private quit(): Promise<void> {
    this.quietUntil = Date.now() + 10 * 1000;
    return this.remove();
  }

  async setEnabled(on: boolean) {
    this.settings.enabled = on;
    await this.saveData(this.settings);
    if (on) this.schedule();
    else await this.remove();
  }

  /// One folder per line, kept as typed.
  async setLeaveOut(text: string) {
    this.settings.leaveOut = text
      .split("\n")
      .map((l) => l.trim())
      .filter((l) => l !== "");
    await this.saveData(this.settings);
    this.schedule();
  }

  /// A save counts only for notes open in Obsidian, so a sync client landing files in
  /// the background doesn't look like you editing.
  private onModify(f: TAbstractFile) {
    if (!(f instanceof TFile) || f.extension !== "md" || !this.isOpen(f)) return;
    this.saved = f.path;
    this.savedAt = Date.now();
    this.schedule();
  }

  private isOpen(f: TFile): boolean {
    let open = false;
    this.app.workspace.iterateAllLeaves((leaf) => {
      const file = (leaf.view as { file?: TFile | null }).file;
      if (file && file.path === f.path) open = true;
    });
    return open;
  }

  /// Only an open note needs keeping fresh; "nothing open" may as well go stale.
  private heartbeat() {
    if (Date.now() - this.lastWrite >= REFRESH_AFTER_MS && this.state().active !== null) void this.write(true);
  }

  private schedule() {
    if (this.timer !== null) window.clearTimeout(this.timer);
    this.timer = window.setTimeout(() => {
      this.timer = null;
      void this.write(false);
    }, DEBOUNCE_MS);
  }

  private state(): State {
    const now = Date.now();
    const vault = this.basePath() ?? "";
    const shown = (p: string | null) => (p !== null && !isLeftOut(vault, p, this.settings.leaveOut) ? p : null);
    const file = this.app.workspace.getActiveFile();
    const recent = this.savedAt !== null && now - this.savedAt < SAVE_SHOWN_MS;
    const saved = recent ? shown(this.saved) : null;
    return {
      version: VERSION,
      active: file && file.extension === "md" ? shown(file.path) : null,
      saved,
      savedAt: saved === null ? null : this.savedAt,
      updated: now,
    };
  }

  /// The vault's folder on disk.
  private basePath(): string | null {
    const adapter = this.app.vault.adapter;
    return adapter instanceof FileSystemAdapter ? adapter.getBasePath() : null;
  }

  /// The plugin's own folder on disk.
  private dir(): string | null {
    const base = this.basePath();
    return base !== null && this.manifest.dir ? path.join(base, this.manifest.dir) : null;
  }

  private enqueue(job: (dir: string) => Promise<void>): Promise<void> {
    const dir = this.dir();
    if (dir === null) return this.queue;
    this.queue = this.queue.then(() => job(dir)).catch((e) => console.error("notes-backdrop: state.json", e));
    return this.queue;
  }

  /// Writes atomically: a temp file in the same folder, then a rename over the old one,
  /// so the app never reads half a file. Without `force`, only if something changed since
  /// the last write that worked.
  private write(force: boolean): Promise<void> {
    return this.enqueue(async (dir) => {
      if (this.closed || !this.settings.enabled || Date.now() < this.quietUntil) return;
      const state = this.state();
      const { updated, ...rest } = state;
      const key = JSON.stringify(rest);
      if (!force && key === this.lastKey) return;
      // Before the first state file, so git never sees one. An existing file is left alone.
      await fs.writeFile(path.join(dir, ".gitignore"), GITIGNORE, { flag: "wx" }).catch(() => {});
      const target = path.join(dir, "state.json");
      const body = JSON.stringify({ ...state, folderId: await folderId(dir) }, null, 2) + "\n";
      await fs.writeFile(`${target}.tmp`, body, "utf8");
      await fs.rename(`${target}.tmp`, target);
      this.lastKey = key;
      this.lastWrite = updated;
      if (this.forget !== null) window.clearTimeout(this.forget);
      this.forget = state.saved !== null && !this.closed ? window.setTimeout(() => this.schedule(), SAVE_SHOWN_MS) : null;
    });
  }

  /// Deletes the state file: to the app that is the same as no plugin, so the highlight
  /// goes and it watches for edits itself again. Runs after any write still under way.
  /// Another computer's file (the vault is synced) is left to that computer, unless it is
  /// too old to be in use: then it may be from this one, before the vault was moved or restored.
  private remove(): Promise<void> {
    if (this.timer !== null) window.clearTimeout(this.timer);
    this.timer = null;
    return this.enqueue(async (dir) => {
      if (this.forget !== null) window.clearTimeout(this.forget);
      this.forget = null;
      const target = path.join(dir, "state.json");
      this.lastKey = "";
      await fs.rm(`${target}.tmp`, { force: true });
      const text = await fs.readFile(target, "utf8").catch(() => null);
      if (text === null) return;
      if (await isForeign(text, dir)) return;
      await fs.rm(target, { force: true });
    });
  }
}

/// True when `text` is a state another computer wrote, recent enough to be in use there.
async function isForeign(text: string, dir: string): Promise<boolean> {
  try {
    const { folderId: id, updated } = JSON.parse(text) as { folderId?: unknown; updated?: unknown };
    const inUse = typeof updated === "number" && Date.now() - updated < STALE_MS;
    return inUse && typeof id === "string" && id !== (await folderId(dir));
  } catch {
    return false;
  }
}

class NotesBackdropSettingTab extends PluginSettingTab {
  private plugin: NotesBackdropPlugin;

  constructor(app: App, plugin: NotesBackdropPlugin) {
    super(app, plugin);
    this.plugin = plugin;
  }

  display(): void {
    this.containerEl.empty();
    new Setting(this.containerEl)
      .setName("Share the open note with the wallpaper")
      .setDesc(
        "Writes the open note's path to state.json in this plugin's folder. The plugin sends nothing anywhere, " +
          "but if your vault is synced or in git, that file can be copied along with it.",
      )
      .addToggle((t) => t.setValue(this.plugin.settings.enabled).onChange((v) => this.plugin.setEnabled(v)));
    new Setting(this.containerEl)
      .setName("Folders to leave out")
      .setDesc(
        "Notes in these folders are never written to state.json. One folder name or path per line. " +
          "The plugin can't see which folders you ignore in Notes Backdrop, so list them here too.",
      )
      .addTextArea((t) => t.setValue(this.plugin.settings.leaveOut.join("\n")).onChange((v) => this.plugin.setLeaveOut(v)));
  }
}
