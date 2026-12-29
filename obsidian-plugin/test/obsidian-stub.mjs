// The few parts of Obsidian's API that main.ts touches at run time, for the tests.
export class FileSystemAdapter {
  constructor(base) {
    this.base = base;
  }
  getBasePath() {
    return this.base;
  }
}

export class TFile {
  constructor(path) {
    this.path = path;
    this.extension = path.split(".").pop();
  }
}

export class Plugin {
  constructor(app, manifest) {
    this.app = app;
    this.manifest = manifest;
    this.intervals = [];
  }
  async loadData() {
    return this.app.data;
  }
  async saveData(data) {
    this.app.data = structuredClone(data);
  }
  addSettingTab() {}
  registerEvent() {}
  registerInterval(id) {
    this.intervals.push(id);
  }
  /// What Obsidian does when a plugin is disabled.
  unload() {
    this.intervals.forEach(clearInterval);
    this.onunload();
  }
}

export class PluginSettingTab {}
export class Setting {}
