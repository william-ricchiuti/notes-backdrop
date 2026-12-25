// Runs the real main.ts against a stub of Obsidian and a real folder. Needs no packages:
//   npm test        (Node 22.15 or newer)
import assert from "node:assert/strict";
import * as fs from "node:fs";
import { registerHooks } from "node:module";
import * as os from "node:os";
import * as path from "node:path";
import { afterEach, beforeEach, mock, test } from "node:test";

registerHooks({
  resolve: (name, context, next) =>
    name === "obsidian" ? { url: new URL("./obsidian-stub.mjs", import.meta.url).href, shortCircuit: true } : next(name, context),
});
globalThis.window = globalThis;
const { FileSystemAdapter, TFile } = await import("./obsidian-stub.mjs");
const { default: NotesBackdropPlugin } = await import("../main.ts");

const DIR = ".obsidian/plugins/notes-backdrop";
const START = 1_762_400_000_000;
let vault, dir, stateFile;

beforeEach(() => {
  mock.timers.enable({ apis: ["setTimeout", "setInterval", "Date"], now: START });
  vault = fs.mkdtempSync(path.join(os.tmpdir(), "nb-plugin-"));
  dir = path.join(vault, DIR);
  stateFile = path.join(dir, "state.json");
  fs.mkdirSync(dir, { recursive: true });
});
afterEach(() => {
  mock.timers.reset();
  fs.rmSync(vault, { recursive: true, force: true });
});

/// An Obsidian with `open` in the active tab, and the plugin loaded in it.
async function start(open, data = null) {
  const handlers = {};
  const on = (event, run) => {
    handlers[event] = run;
  };
  const app = {
    data,
    open: open && new TFile(open),
    vault: { on, adapter: new FileSystemAdapter(vault) },
   
    workspace: {
      on,
      getActiveFile: () => app.open,
      iterateAllLeaves: (run) => app.open && run({ view: { file: app.open } }),
      onLayoutReady: (run) => run(),
    },
  };
  const plugin = new NotesBackdropPlugin(app, { dir: DIR });
  await plugin.onload();
  const fire = (event, ...args) => handlers[event](...args);
  return { app, plugin, fire };
}

/// Lets `ms` pass, then the writes it caused finish.
async function pass(plugin, ms) {
  for (let left = ms; left > 0; left -= 10_000) {
    mock.timers.tick(Math.min(left, 10_000));
    await plugin.queue;
  }
}
const read = () => JSON.parse(fs.readFileSync(stateFile, "utf8"));
const exists = () => fs.existsSync(stateFile);
/// Forgets the file's content, to see whether it's written again.
const mark = () => fs.writeFileSync(stateFile, "{}");
const untouched = () => fs.readFileSync(stateFile, "utf8") === "{}";

test("writes the open note, and nothing about the notes it links to", async () => {
  const { plugin } = await start("Folder/Note.md");
  await pass(plugin, 300);
  assert.deepEqual(read(), {
    version: 1,
    active: "Folder/Note.md",
    saved: null,
    savedAt: null,
    updated: START + 300,
    folderId: String(fs.statSync(dir).ino),
  });
  assert.deepEqual(fs.readdirSync(dir).sort(), [".gitignore", "state.json"]);
});

test("doesn't write again when nothing changed", async () => {
  const { plugin, fire } = await start("A.md");
  await pass(plugin, 300);
  mark();
  fire("file-open");
  fire("active-leaf-change");
  await pass(plugin, 1000);
  assert.ok(untouched());
});

test("the file never gets older than three minutes, whenever it was last written", async () => {
  const { app, plugin, fire } = await start("A.md");
  // Two seconds after a tick: the worst moment for the next one.
  await pass(plugin, 62_000);
  app.open = new TFile("B.md");
  fire("file-open");
  for (let t = 0; t < 900; t += 5) {
    await pass(plugin, 5000);
    assert.ok(Date.now() - read().updated < 180_000, `${(Date.now() - read().updated) / 1000} s old`);
  }
  assert.equal(read().active, "B.md");
});

test("with nothing open the file is left to go stale", async () => {
  const { app, plugin, fire } = await start("A.md");
  await pass(plugin, 300);
  app.open = null;
  fire("file-open");
  await pass(plugin, 300);
  assert.equal(read().active, null);
  mark();
  await pass(plugin, 600_000);
  assert.ok(untouched());
});

test("a save is reported once, and later writes leave it out", async () => {
  const { app, plugin, fire } = await start("A.md");
  await pass(plugin, 300);
  fire("modify", new TFile("Synced in the background.md"));
  await pass(plugin, 300);
  assert.equal(read().saved, null);
  fire("modify", app.open);
  const at = Date.now();
  await pass(plugin, 300);
  assert.equal(read().saved, "A.md");
  assert.equal(read().savedAt, at);
  await pass(plugin, 180_000);
  assert.equal(read().saved, null);
  assert.equal(read().savedAt, null);
});

test("the file names a saved note for half a minute only, also with nothing open", async () => {
  const { app, plugin, fire } = await start("A.md");
  await pass(plugin, 300);
  fire("modify", app.open);
  app.open = null;
  fire("file-open");
  await pass(plugin, 300);
  assert.equal(read().saved, "A.md");
  await pass(plugin, 31_000);
  assert.equal(read().saved, null);
  mark();
  await pass(plugin, 600_000);
  assert.ok(untouched());
});

test("a save doesn't bring the file back after sharing is switched off", async () => {
  const { app, plugin, fire } = await start("A.md");
  fire("modify", app.open);
  await pass(plugin, 300);
  await plugin.setEnabled(false);
  await pass(plugin, 60_000);
  assert.ok(!exists());
});

test("the folder's number is written as the app reads it, unsigned", async (t) => {
  t.mock.method(fs.promises, "stat", async () => ({ ino: -2n }));
  const { plugin } = await start("A.md");
  await pass(plugin, 300);
  assert.equal(read().folderId, "18446744073709551614");
});

test("after a vault is restored, its folder's new number is written at the next start", async () => {
  fs.writeFileSync(stateFile, JSON.stringify({ version: 1, active: "Old.md", updated: START - 1000, folderId: "1" }));
  const { plugin } = await start("A.md");
  await pass(plugin, 300);
  assert.equal(read().folderId, String(fs.statSync(dir).ino));
  // And when sync swaps the folder under a running Obsidian, by the next heartbeat.
  fs.renameSync(dir, `${dir}.old`);
  fs.mkdirSync(dir);
  fs.copyFileSync(path.join(`${dir}.old`, "state.json"), stateFile);
  await pass(plugin, 180_000);
  assert.equal(read().folderId, String(fs.statSync(dir).ino));
});

test("switching sharing off deletes the file and keeps it away", async () => {
  const { app, plugin, fire } = await start("A.md");
  await pass(plugin, 300);
  fire("file-open"); // a write still waiting for its debounce
  await plugin.setEnabled(false);
  assert.ok(!exists());
  fire("modify", app.open);
  await pass(plugin, 600_000);
  assert.ok(!exists());
  await plugin.setEnabled(true);
  await pass(plugin, 300);
  assert.equal(read().active, "A.md");
});

test("disabling the plugin deletes the file, also with a write under way", async () => {
  const { plugin } = await start("A.md");
  mock.timers.tick(250);
  await null; // the write starts
  await null;
  plugin.unload();
  await plugin.queue;
  await pass(plugin, 600_000);
  assert.deepEqual(fs.readdirSync(dir), [".gitignore"]);
});

test("disabling doesn't bring back a folder Obsidian has removed", async () => {
  const { plugin } = await start("A.md");
  await pass(plugin, 300);
  fs.rmSync(dir, { recursive: true });
  plugin.unload();
  await plugin.queue;
  assert.ok(!fs.existsSync(dir));
});

test("quitting Obsidian deletes the file before it closes", async () => {
  const { app, plugin, fire } = await start("A.md");
  await pass(plugin, 300);
  const tasks = [];
  fire("quit", { add: (run) => tasks.push(run()) });
  await Promise.all(tasks);
  assert.ok(!exists());
  // Obsidian saves the note you were typing in on its way out.
  fire("modify", app.open);
  await pass(plugin, 5000);
  assert.ok(!exists());
});

test("a file left by a crash goes when sharing is off", async () => {
  fs.writeFileSync(stateFile, JSON.stringify({ version: 1, active: "Old.md", updated: START - 1e6 }));
  const { plugin } = await start("A.md", { enabled: false });
  await plugin.queue;
  assert.ok(!exists());
});

test("another computer's file isn't deleted", async () => {
  const { plugin } = await start("A.md", { enabled: false });
  await plugin.queue;
  fs.writeFileSync(stateFile, JSON.stringify({ version: 1, active: "There.md", updated: START, folderId: "1" }));
  plugin.unload();
  await plugin.queue;
  assert.equal(read().active, "There.md");
});

test("an old file with another folder's number goes when sharing is off", async () => {
  // Left by a crash, before the vault was restored or copied to this disk.
  fs.writeFileSync(stateFile, JSON.stringify({ version: 1, active: "Old.md", updated: START - 1e6, folderId: "1" }));
  const { plugin } = await start("A.md", { enabled: false });
  await plugin.queue;
  assert.ok(!exists());
});

test("notes in left-out folders are never named", async () => {
  const { app, plugin, fire } = await start("Private/Diary.md", { enabled: true, leaveOut: ["private", "Work/Clients"] });
  for (const p of ["Private/Diary.md", "Old/Private/x.md", "Work/Clients/Acme.md"]) {
    app.open = new TFile(p);
    fire("modify", app.open);
    await pass(plugin, 300);
    assert.equal(read().active, null, p);
    assert.equal(read().saved, null, p);
  }
  app.open = new TFile("Work/Clients list.md");
  fire("file-open");
  await pass(plugin, 300);
  assert.equal(read().active, "Work/Clients list.md");
  await plugin.setLeaveOut(" /Work/ \n\n");
  assert.deepEqual(app.data.leaveOut, ["/Work/"]);
  await pass(plugin, 300);
  assert.equal(read().active, null);
});

// The table of `ignored_however_it_is_written` in crates/core/src/vault/scan.rs.
test("a left-out folder may be written every way the app's Ignored paths allows", async () => {
  const { app, plugin, fire } = await start("Private/Diary.md");
  const active = async (entry, open) => {
    await plugin.setLeaveOut(entry);
    app.open = new TFile(open);
    fire("file-open");
    await pass(plugin, 300);
    return read().active;
  };
  for (const p of [
    ...["Private", "Private/", "/Private", "/Private/", "./Private", "private", "PRIVATE/", "Private/*", "Private/**"],
    ...["**/Private", " Private ", "Private//", `${vault}/Private`, `${vault}/Private/`, `${vault.toUpperCase()}/private`],
    ...["Private/Diary", "Private/Diary.md", "private/diary", "Diary", "Diary.md"],
  ]) {
    assert.equal(await active(p, "Private/Diary.md"), null, p);
    assert.equal(await active(p, "Public/Other.md"), "Public/Other.md", p);
  }
  assert.equal(await active("Private/", "Work/Private/x.md"), null);
  assert.equal(await active("Private/x", "Work/Private/x.md"), "Work/Private/x.md");
  assert.equal(await active("Private", "Private notes/x.md"), "Private notes/x.md");
  assert.equal(await active("Private/Di", "Private/Diary.md"), "Private/Diary.md");
  assert.equal(await active("Caf\u00e9", "Cafe\u0301/x.md"), null);
  assert.equal(await active("Cafe\u0301/", "CAF\u00c9/x.md"), null);
  for (const p of ["", " ", "/", "./", "*", "**", vault, `${vault}/`]) {
    assert.equal(await active(p, "Private/Diary.md"), "Private/Diary.md", JSON.stringify(p));
  }
  const home = os.homedir();
  assert.ok(path.isAbsolute(home));
  assert.equal(await active(`~/${path.relative(home, vault)}/Private`, "Private/Diary.md"), vault.startsWith(`${home}/`) ? null : "Private/Diary.md");
});

test("a write that fails is tried again", async (t) => {
  const errors = t.mock.method(console, "error", () => {});
  fs.rmSync(dir, { recursive: true });
  const { plugin } = await start("A.md");
  await pass(plugin, 300);
  assert.equal(errors.mock.callCount(), 1);
  fs.mkdirSync(dir);
  await pass(plugin, 60_000);
  assert.equal(read().active, "A.md");
});

test("an existing .gitignore is left as it is", async () => {
  fs.writeFileSync(path.join(dir, ".gitignore"), "mine\n");
  const { plugin } = await start("A.md");
  await pass(plugin, 300);
  assert.equal(fs.readFileSync(path.join(dir, ".gitignore"), "utf8"), "mine\n");
});
