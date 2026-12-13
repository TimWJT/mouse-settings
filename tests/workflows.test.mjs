import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import * as model from '../src/model.js';

// Exercise the real page handlers with no desktop bridge, DOM or persistent user data.
const source = readFileSync(new URL('../src/main.js', import.meta.url), 'utf8')
  .replace(/^import [^;]+;/gm, '')
  .replace('exclusive(loadMouse);', 'const renderPage = render; render = () => {};');
function page(storage = new Map()) {
  const events = {};
  const api = {
    listBackups: async () => [], listMacroBackups: async () => [], listMacros: async () => [],
    softwareStatus: async () => ({ session: 2, enabled: false }),
    autostartStatus: async () => false,
    mouseInfo: async () => ({ slots: [{ address: 1, writable: true, enabled: true }] }),
    readProfile: async () => ({ address: 1, settings: { reportRateHz: 500, dpiStages: [800] } }),
  };
  const mount = { querySelectorAll: () => [] };
  const dom = { addEventListener() {}, getElementById: () => mount,
    documentElement: { style: { setProperty() {} } } };
  const p = runInNewContext(source + '\n({state, renderPage, flushAutoSave, settleAutoSave, closeAfterSaving, openMacroEditor, saveCurrentMacroNow, deleteMacroNow, recoverLostEdit, confirmImport, renderSettingsMain})', {
    ...model, api, listen: (key, handler) => { events[key] = handler; },
    document: dom, window: dom, requestAnimationFrame() {}, isPreview: false, clearTimeout, setTimeout: (f, ms) => ms < 100 ? setTimeout(f, ms) : setTimeout(f, ms).unref(),
    localStorage: { getItem: k => storage.get(k), setItem: (k,v) => storage.set(k,v) },
  });
  const base = { reportRateHz: 500, dpiStages: [800] };
  Object.assign(p.state, { connected: true, loading: false, base, settings: structuredClone(base),
    modeSession: 3, loadedSoftware: true, software: { enabled: true, session: 3 }, soundOn: false });
  return { ...p, api, events, mount };
}

for (const final of [500, 250]) test('slow save followed by ' + final + ' Hz', async () => {
  const p = page();
  const calls = [];
  let release;
  p.api.saveProfile = async (_, base, next) => {
    calls.push(next.reportRateHz);
    if (calls.length === 1) await new Promise(resolve => { release = resolve; });
  };
  p.state.settings.reportRateHz = 1000;
  p.state.saveState = 'saving';
  const first = p.flushAutoSave();
  p.state.settings.reportRateHz = final;
  await p.flushAutoSave();
  assert.equal(p.state.saveState, 'saving');
  release();
  await first;
  await p.settleAutoSave();
  assert.deepEqual(calls, [1000, final]);
  assert.equal(p.state.base.reportRateHz, final);
  assert.equal(p.state.saveState, 'saved');
});

test('failed autosave and dirty macro require a repeat of the same close request', async () => {
  const p = page();
  const closed = [];
  p.api.saveProfile = async () => { throw Error('disk full'); };
  p.api.allowClose = async quit => closed.push(quit);
  p.state.settings.reportRateHz = 125;
  await p.flushAutoSave();
  await p.closeAfterSaving(false);
  assert.deepEqual(closed, []);
  p.openMacroEditor({ id: 6, name: 'Copy', steps: [] });
  p.state.macroStudio.draft.name = 'Changed';
  await p.closeAfterSaving(false);
  await p.closeAfterSaving(true);
  assert.deepEqual(closed, []);
  await p.closeAfterSaving(true);
  assert.deepEqual(closed, [true]);
});

test('tray switch parks the edit in the original mode and recovery survives reopening', async () => {
  const storage = new Map();
  const p = page(storage);
  p.api.saveProfile = async () => { throw Error('stale session'); };
  p.state.settings.reportRateHz = 125;
  p.events['software-status']({ session: 2, enabled: false });
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(p.state.loadedSoftware, false);
  assert.equal(p.state.lostEdits[0].software, true);
  p.state.tab = 'settings';
  p.renderPage();
  assert.match(p.mount.innerHTML, /Software P1/);
  assert.match(p.mount.innerHTML, /data-recover-edit/);
  await p.recoverLostEdit();
  assert.equal(p.state.settings.reportRateHz, 500);
  const q = page(storage);
  q.api.saveProfile = async () => {};
  await q.recoverLostEdit();
  assert.equal(q.state.base.reportRateHz, 125);
  assert.equal(page(storage).state.lostEdits.length, 0);
});

test('a stale studio draft can neither delete nor overwrite a reused macro ID', async () => {
  const p = page();
  const calls = [];
  p.api.deleteMacro = async id => calls.push(id);
  p.api.saveMacro = async m => { calls.push(m.id); return m; };
  p.openMacroEditor({ id: 6, mode: 'once', name: 'Copy', steps: [
    { kind: 'keyDown', modifiers: 1, code: 6 }, { kind: 'keyUp', modifiers: 1, code: 6 },
  ] });
  p.state.modeSession = 4;
  p.state.loadedSoftware = false;
  await p.deleteMacroNow(6);
  await p.saveCurrentMacroNow();
  assert.deepEqual(calls, []);
  assert.equal(p.state.macroStudio.draft.id, null);
});

test('legacy backups require confirmation for that file and mode and never become Restore Previous', () => {
  const p = page();
  const file = 'legacy-profile-1-100.bin';
  p.state.backups = [{ file, address: 1, savedAt: 100 }];
  const html = p.renderSettingsMain();
  assert.match(html, /Unknown mode/);
  assert.doesNotMatch(html, /Restore Previous/);
  assert.equal(p.confirmImport(file), false);
  p.state.modeSession = 4;
  assert.equal(p.confirmImport(file), false);
  assert.equal(p.confirmImport(file), true);
  assert.equal(p.confirmImport(file), false);
});
