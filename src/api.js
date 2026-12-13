// Talks to the Rust backend inside the desktop app, or to a sample mouse in a plain browser
// (so the page can be previewed and tested without hardware).

import sample from './sample-profile.json';
import { clone, equal, macroProblems, MACRO_OFFSET } from './model.js';
import { makeLiveApi } from './api-live.js';

const tauri = typeof window !== 'undefined' && window.__TAURI_INTERNALS__;

export const isPreview = !tauri;

function invoke(cmd, args) {
  return tauri.invoke(cmd, args);
}

const live = tauri ? makeLiveApi(invoke) : null;

/**
 * Listens for an event from the desktop app; returns a function that stops listening.
 * Events (software mode): `mouse-button-pressed` `{ slot }` (0-based button, as in the
 * button list), `dpi-changed` `{ dpi, stage }`, `profile-changed` `{ address }`,
 * `software-status` `{ enabled, armed, lastError, supported, session }`. Does nothing in preview.
 */
export function listen(event, handler) {
  if (!tauri) return () => {};
  const id = tauri.transformCallback(e => handler(e.payload));
  const ready = invoke('plugin:event|listen', { event, target: { kind: 'Any' }, handler: id });
  return () => {
    ready.then(eventId => invoke('plugin:event|unlisten', { event, eventId })).catch(() => {});
    tauri.unregisterCallback?.(id);
  };
}

export const win = {
  minimize: () => tauri ? invoke('plugin:window|minimize', { label: 'main' }).catch(() => {}) : Promise.resolve(),
  toggleMaximize: () => tauri ? invoke('plugin:window|toggle_maximize', { label: 'main' }).catch(() => {}) : Promise.resolve(),
  close: () => tauri ? invoke('plugin:window|close', { label: 'main' }).catch(() => {}) : Promise.resolve(),
};

// ---- Preview: an in-memory mouse seeded with a real G502 HERO profile ----

const store = { 1: clone(sample), 2: clone(sample), 257: clone(sample) };
let mode = 'onboard';
let currentProfile = 1;
const backups = [];
// Macro sectors: above the 5 profile slots, below sector 16.
const MACRO_SECTORS = [6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
let macros = [
  {
    id: 6, offset: MACRO_OFFSET, name: 'Quick Burst', mode: 'hold',
    steps: [
      { kind: 'mouseDown', button: 1 },
      { kind: 'delay', ms: 35 },
      { kind: 'mouseUp', button: 1 },
      { kind: 'delay', ms: 45 },
    ],
  },
  {
    id: 7, offset: MACRO_OFFSET, name: 'Copy & Switch', mode: 'once',
    steps: [
      { kind: 'keyDown', modifiers: 1, code: 0x06 },
      { kind: 'keyUp', modifiers: 1, code: 0x06 },
      { kind: 'delay', ms: 60 },
      { kind: 'keyDown', modifiers: 4, code: 0x2b },
      { kind: 'keyUp', modifiers: 4, code: 0x2b },
    ],
  },
];
const macroBackups = [];
function backupMacro(sector, old) {
  let stamp = Math.floor(Date.now() / 1000);
  while (macroBackups.some(x => x.file === `macro-${sector}-${stamp}.bin`)) stamp += 1;
  macroBackups.unshift({ file: `macro-${sector}-${stamp}.bin`, sector, savedAt: stamp, name: old?.name ?? null, data: old ? clone(old) : null });
  return `macro-${sector}-${stamp}.bin`;
}
const wait = ms => new Promise(r => setTimeout(r, ms));

const preview = {
  async mouseInfo() {
    await wait(120);
    return {
      name: 'G502 HERO (sample)',
      firmware: 'U1 27.03.B0016',
      protocol: '4.2',
      mode,
      description: { profileCount: 5, buttonCount: 11, sectorCount: 16, sectorSize: 256 },
      slots: [
        { address: 1, enabled: true, writable: true },
        { address: 2, enabled: true, writable: true },
        { address: 257, enabled: true, writable: false },
      ],
      currentProfile,
    };
  },
  async readProfile(address) {
    await wait(90);
    return { address, settings: clone(store[address]), crcOk: true, raw: [] };
  },
  async saveProfile(address, base, settings) {
    await wait(350);
    if (!equal(store[address], base)) throw new Error('Nothing was written: the profile on the mouse changed since it was loaded.');
    if (equal(store[address], settings)) return { backupFile: null, bytesChanged: 0, reloaded: false };
    let stamp = Math.floor(Date.now() / 1000);
    while (backups.some(x => x.file === `profile-${address}-${stamp}.bin`)) stamp += 1;
    const file = `profile-${address}-${stamp}.bin`;
    backups.unshift({ file, address, savedAt: stamp, data: clone(store[address]) });
    store[address] = clone(settings);
    return { backupFile: file, bytesChanged: 4, reloaded: true };
  },
  async setOnboardMode(onboard) {
    await wait(80);
    mode = onboard ? 'onboard' : 'host';
  },
  async setCurrentProfile(address) {
    await wait(80);
    currentProfile = address;
  },
  async listBackups() {
    return backups.map(({ data, ...rest }) => rest);
  },
  async restoreBackup(file) {
    const b = backups.find(x => x.file === file);
    if (!b) throw new Error(`${file} isn't a backup file`);
    return preview.saveProfile(b.address, store[b.address], b.data);
  },
  async listMacros() {
    await wait(60);
    return clone(macros);
  },
  async saveMacro(m) {
    await wait(150);
    const problems = macroProblems(m);
    if (problems.length) throw new Error(problems[0]);
    let id = m.id;
    if (id == null) {
      id = MACRO_SECTORS.find(s => !macros.some(x => x.id === s));
      if (id == null) throw new Error('Nothing was written: the mouse has no free space for another macro');
    } else if (!macros.some(x => x.id === id)) {
      throw new Error('Nothing was written: that macro is no longer on the mouse');
    }
    const saved = { ...clone(m), id, name: m.name.trim(), offset: MACRO_OFFSET };
    const old = macros.find(x => x.id === id);
    if (old && equal(old, saved)) return saved;
    backupMacro(id, old);
    macros = [...macros.filter(x => x.id !== id), saved].sort((a, b) => a.id - b.id);
    return clone(saved);
  },
  async deleteMacro(id) {
    await wait(120);
    const old = macros.find(x => x.id === id);
    if (!old) return null;
    for (const [addr, p] of Object.entries(store)) {
      for (const list of ['buttons', 'gshiftButtons']) {
        const i = p[list].findIndex(b => b.kind === 'macro' && b.sector === id);
        if (i >= 0 && Number(addr) < 0x100) {
          throw new Error(`Nothing was written: profile ${addr}'s ${list === 'buttons' ? '' : 'G-Shift '}button ${i + 1} still runs this macro. Change that button first`);
        }
      }
    }
    const file = backupMacro(id, old);
    macros = macros.filter(x => x.id !== id);
    return file;
  },
  async listMacroBackups() {
    return macroBackups.map(({ data, ...rest }) => rest);
  },
  async softwareStatus() {
    return { enabled: false, armed: false, lastError: null, supported: false, session: 0 };
  },
  async setSoftwareMode() {
    throw new Error('Software mode needs the desktop app.');
  },
  async setProfileCount() {
    throw new Error('Changing the number of profiles needs software mode in the desktop app.');
  },
  async backupAllProfiles() {
    await wait(120);
    const files = [];
    for (const address of [1, 2]) {
      let stamp = Math.floor(Date.now() / 1000);
      while (backups.some(x => x.file === `profile-${address}-${stamp}.bin`)) stamp += 1;
      const file = `profile-${address}-${stamp}.bin`;
      backups.unshift({ file, address, savedAt: stamp, data: clone(store[address]) });
      files.push(file);
    }
    return files;
  },
  async autostartStatus() {
    return false;
  },
  async setAutostart() {
    throw new Error('Start with Windows needs the desktop app.');
  },
  async checkForUpdate() {
    return { current: 'preview', latest: 'preview', available: false };
  },
  async installUpdate() {
    throw new Error('Updates need the desktop app.');
  },
  async closeAck() {},
  async allowClose() {
    return win.close();
  },
  async restoreMacroBackup(file) {
    const b = macroBackups.find(x => x.file === file);
    if (!b) throw new Error(`${file} isn't a macro backup`);
    if (b.data) {
      const cur = macros.find(x => x.id === b.sector);
      backupMacro(b.sector, cur);
      macros = [...macros.filter(x => x.id !== b.sector), clone(b.data)].sort((a, c) => a.id - c.id);
    } else {
      await preview.deleteMacro(b.sector);
    }
  },
};

export const api = live ?? preview;
