import { api, isPreview, listen, win } from './api.js';
import {
  MOD, KEY_USAGE, USAGE_NAME, RATES, DPI, MACRO_OFFSET,
  bindingLabel, macroBinding, macroProblems, maxMacroSteps, partnerStep,
  rgbToHex, hexToRgb, snapDpi, clone, equal,
} from './model.js';

const ACCENTS = [
  { id: 'cobalt',    name: 'Blue',   c: '#5b9bf8', fg: '#0b1220', soft: 'rgba(91,155,248,0.16)', ring: 'rgba(91,155,248,0.55)' },
  { id: 'vermilion', name: 'Orange', c: '#ee6c45', fg: '#ffffff', soft: 'rgba(238,108,69,0.16)', ring: 'rgba(238,108,69,0.55)' },
  { id: 'amber',     name: 'Amber',  c: '#e8aa42', fg: '#181207', soft: 'rgba(232,170,66,0.16)', ring: 'rgba(232,170,66,0.55)' },
  { id: 'mint',      name: 'Green',  c: '#45cf94', fg: '#091811', soft: 'rgba(69,207,148,0.16)', ring: 'rgba(69,207,148,0.55)' },
  { id: 'violet',    name: 'Purple', c: '#a78bfa', fg: '#120e21', soft: 'rgba(167,139,250,0.16)', ring: 'rgba(167,139,250,0.55)' },
  { id: 'rose',      name: 'Pink',   c: '#f06d8e', fg: '#1c0b10', soft: 'rgba(240,109,142,0.16)', ring: 'rgba(240,109,142,0.55)' },
];

const LIGHT_SWATCHES = ['#5B9BF8', '#FFFFFF', '#EF4444', '#EE6C45', '#E8AA42', '#45CF94', '#A78BFA', '#F06D8E'];
const MACRO_COLORS = [null, '#5b9bf8', '#ef4444', '#e8aa42', '#45cf94', '#a78bfa'];

const SLOT_META = [
  { slot: 'Left Button',  short: 'LMB',    side: 'top',  def: { kind: 'mouse', button: 1 } },
  { slot: 'Right Button', short: 'RMB',    side: 'top',  def: { kind: 'mouse', button: 2 } },
  { slot: 'Wheel Click',  short: 'MMB',    side: 'top',  def: { kind: 'mouse', button: 3 } },
  { slot: 'G4 (Back)',    short: 'G4',     side: 'side', def: { kind: 'mouse', button: 4 } },
  { slot: 'G5 (Forward)', short: 'G5',     side: 'side', def: { kind: 'mouse', button: 5 } },
  { slot: 'Sniper',       short: 'Sniper', side: 'side', def: { kind: 'special', action: 0x07 } },
  { slot: 'G7',           short: 'G7',     side: 'top',  def: { kind: 'special', action: 0x04 } },
  { slot: 'G8',           short: 'G8',     side: 'top',  def: { kind: 'special', action: 0x03 } },
  { slot: 'G9',           short: 'G9',     side: 'top',  def: { kind: 'special', action: 0x0a } },
  { slot: 'Scroll Right', short: 'Tilt R', side: 'top',  def: { kind: 'special', action: 0x02 } },
  { slot: 'Scroll Left',  short: 'Tilt L', side: 'top',  def: { kind: 'special', action: 0x01 } },
];

const SYSTEM_PRESETS = [
  { tag: 'M1',      label: 'Mouse 1 (Left)',        binding: { kind: 'mouse', button: 1 } },
  { tag: 'M2',      label: 'Mouse 2 (Right)',       binding: { kind: 'mouse', button: 2 } },
  { tag: 'M3',      label: 'Mouse 3 (Middle)',      binding: { kind: 'mouse', button: 3 } },
  { tag: 'M4',      label: 'Mouse 4 (Back)',        binding: { kind: 'mouse', button: 4 } },
  { tag: 'M5',      label: 'Mouse 5 (Forward)',     binding: { kind: 'mouse', button: 5 } },
  { tag: 'DPI',     label: 'DPI Up',                binding: { kind: 'special', action: 0x03 } },
  { tag: 'DPI',     label: 'DPI Down',              binding: { kind: 'special', action: 0x04 } },
  { tag: 'DPI',     label: 'Cycle DPI',             binding: { kind: 'special', action: 0x05 } },
  { tag: 'DPI',     label: 'DPI Shift (Hold)',      binding: { kind: 'special', action: 0x07 } },
  { tag: 'DPI',     label: 'Default DPI',           binding: { kind: 'special', action: 0x06 } },
  { tag: 'Scroll',  label: 'Scroll Left',           binding: { kind: 'special', action: 0x01 } },
  { tag: 'Scroll',  label: 'Scroll Right',          binding: { kind: 'special', action: 0x02 } },
  { tag: 'Profile', label: 'Onboard Profile Cycle', binding: { kind: 'special', action: 0x0a } },
  { tag: 'Media',   label: 'Play / Pause',          binding: { kind: 'media', usage: 0xcd } },
  { tag: 'Media',   label: 'Next Track',            binding: { kind: 'media', usage: 0xb5 } },
  { tag: 'Media',   label: 'Previous Track',        binding: { kind: 'media', usage: 0xb6 } },
  { tag: 'Media',   label: 'Volume Up',             binding: { kind: 'media', usage: 0xe9 } },
  { tag: 'Media',   label: 'Volume Down',           binding: { kind: 'media', usage: 0xea } },
  { tag: 'Media',   label: 'Mute',                  binding: { kind: 'media', usage: 0xe2 } },
  { tag: 'Off',     label: 'Disabled',              binding: { kind: 'disabled' } },
];

const KEY_GROUPS = [
  { name: 'Letters', keys: 'ABCDEFGHIJKLMNOPQRSTUVWXYZ'.split('').map(c => ({ label: c, usage: KEY_USAGE[`Key${c}`] })) },
  {
    name: 'Numbers & Symbols',
    keys: [
      ...['0','1','2','3','4','5','6','7','8','9'].map(d => ({ label: d, usage: KEY_USAGE[`Digit${d}`] })),
      { label: '`', usage: KEY_USAGE.Backquote }, { label: '-', usage: KEY_USAGE.Minus },
      { label: '=', usage: KEY_USAGE.Equal }, { label: '[', usage: KEY_USAGE.BracketLeft },
      { label: ']', usage: KEY_USAGE.BracketRight }, { label: '\\', usage: KEY_USAGE.Backslash },
      { label: ';', usage: KEY_USAGE.Semicolon }, { label: "'", usage: KEY_USAGE.Quote },
      { label: ',', usage: KEY_USAGE.Comma }, { label: '.', usage: KEY_USAGE.Period },
      { label: '/', usage: KEY_USAGE.Slash },
    ],
  },
  { name: 'Function (F1–F24)', keys: Array.from({ length: 24 }, (_, i) => ({ label: `F${i + 1}`, usage: KEY_USAGE[`F${i + 1}`] })) },
  {
    name: 'Navigation & Editing',
    keys: [
      { label: 'Esc', usage: KEY_USAGE.Escape }, { label: 'Tab', usage: KEY_USAGE.Tab },
      { label: 'Caps', usage: KEY_USAGE.CapsLock }, { label: 'Space', usage: KEY_USAGE.Space },
      { label: 'Enter', usage: KEY_USAGE.Enter }, { label: 'Bksp', usage: KEY_USAGE.Backspace },
      { label: 'Ins', usage: KEY_USAGE.Insert }, { label: 'Del', usage: KEY_USAGE.Delete },
      { label: 'Home', usage: KEY_USAGE.Home }, { label: 'End', usage: KEY_USAGE.End },
      { label: 'PgUp', usage: KEY_USAGE.PageUp }, { label: 'PgDn', usage: KEY_USAGE.PageDown },
      { label: 'Up', usage: KEY_USAGE.ArrowUp }, { label: 'Down', usage: KEY_USAGE.ArrowDown },
      { label: 'Left', usage: KEY_USAGE.ArrowLeft }, { label: 'Right', usage: KEY_USAGE.ArrowRight },
    ],
  },
  {
    name: 'System',
    keys: [
      { label: 'PrtSc', usage: KEY_USAGE.PrintScreen }, { label: 'ScrLk', usage: KEY_USAGE.ScrollLock },
      { label: 'Pause', usage: KEY_USAGE.Pause }, { label: 'Menu', usage: KEY_USAGE.ContextMenu },
    ],
  },
  {
    name: 'Numpad',
    keys: [
      { label: 'NumLk', usage: KEY_USAGE.NumLock }, { label: 'Num /', usage: KEY_USAGE.NumpadDivide },
      { label: 'Num *', usage: KEY_USAGE.NumpadMultiply }, { label: 'Num -', usage: KEY_USAGE.NumpadSubtract },
      { label: 'Num +', usage: KEY_USAGE.NumpadAdd }, { label: 'Num Ent', usage: KEY_USAGE.NumpadEnter },
      { label: 'Num .', usage: KEY_USAGE.NumpadDecimal },
      ...Array.from({ length: 10 }, (_, i) => ({ label: `Num ${i}`, usage: KEY_USAGE[`Numpad${i}`] })),
    ],
  },
];

const MACRO_TYPES = [
  { id: 'once',     label: 'No Repeat',               icon: '<svg width="26" height="26" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12h14"/><path d="m13 6 6 6-6 6"/></svg>' },
  { id: 'hold',     label: 'While Holding',           icon: '<svg width="26" height="26" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12a9 9 0 1 1-3-6.7"/><path d="M21 3v6h-6"/></svg>' },
  { id: 'toggle',   label: 'Toggle',                  icon: '<svg width="26" height="26" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><rect x="3" y="7" width="18" height="10" rx="5"/><circle cx="16" cy="12" r="3" fill="currentColor"/></svg>' },
  { id: 'sequence', label: 'Sequence (Coming later)', disabled: true, icon: '<svg width="26" height="26" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M4 7h6M14 7h6M4 12h16M4 17h10"/><circle cx="18" cy="17" r="2"/></svg>' },
];

const ICONS = {
  dpi: '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><circle cx="12" cy="12" r="8"/><path d="M12 2v4M12 18v4M2 12h4M18 12h4"/><circle cx="12" cy="12" r="2"/></svg>',
  buttons: '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><rect x="6" y="2" width="12" height="20" rx="6"/><path d="M12 2v8M6 10h12"/></svg>',
  lighting: '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41"/></svg>',
  settings: '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c.26.6.85 1 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1Z"/></svg>',
  trash: '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M3 6h18"/><path d="M8 6V4a1 1 0 0 1 1-1h6a1 1 0 0 1 1 1v2"/><path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6"/><path d="M10 11v6M14 11v6"/></svg>',
};

function loadMacroMeta() {
  try { return JSON.parse(localStorage.getItem('ms_macro_meta') || '{}'); } catch { return {}; }
}
function saveMacroMeta(meta) {
  try { localStorage.setItem('ms_macro_meta', JSON.stringify(meta)); } catch {}
}

const state = {
  connected: false,
  loading: true,
  errorText: '',
  info: null,
  address: 1,
  writableSlots: [1, 2],
  base: null,
  settings: null,
  raw: [],
  macros: [],
  macroMeta: loadMacroMeta(),
  backups: [],
  macroBackups: [],
  accent: localStorage.getItem('ms_accent') || 'cobalt',
  customAccentHex: /^#[0-9a-fA-F]{6}$/.test(localStorage.getItem('ms_accent_hex') || '') ? localStorage.getItem('ms_accent_hex') : '#5B9BF8',
  soundOn: localStorage.getItem('ms_sound') !== '0',
  sfxHover: localStorage.getItem('ms_sfx_hover') === '1',
  sfxClick: localStorage.getItem('ms_sfx_click') !== '0',
  sfxBind: localStorage.getItem('ms_sfx_bind') !== '0',
  soundVol: Math.min(100, Math.max(0, Number(localStorage.getItem('ms_sound_vol') ?? 70) || 0)),
  tab: 'buttons',
  selectedStage: 0,
  selectedSlot: null,
  hoverSlot: null,
  btnTab: 'keys',
  btnSearch: '',
  keyMods: { Ctrl: false, Shift: false, Alt: false, Win: false },
  keyPickUsage: null,
  listeningKey: false,
  heldMods: [],
  selectedZone: 0,
  showRaw: false,
  saveState: 'saved', // 'saved' | 'saving' | 'error'
  // The mode session that loaded this profile. Sent with every change, so the app
  // refuses an edit made before a mode switch instead of saving it to the other mode.
  modeSession: null,
  // Drafts displaced by an external mode or profile switch.
  lostEdits: readLostEdits(),
  loadedSoftware: false,
  toast: '',
  toastErr: false,
  toastUndo: null,
  undo: { bind: null, reset: null, disable: null, dpiRemove: null, syncZones: null },
  history: [],
  future: [],
  initialSettings: null,
  dragPayload: null,
  dropSlot: null,
  macroStudio: null,
  ctxMenu: null,
  copiedBind: null,
  copiedSteps: null,
  showShortcuts: false,
  readOnly: false,
  _delArmTimer: null,
  copyFrom: 1,
  copyTo: 2,
  software: { enabled: false, armed: false, lastError: null, supported: false },
  autostart: false,
};

/* ---- Web Audio API Soft Tactile Sound Effects ---- */
let audioCtx = null;
let lastHoverSfx = 0;
let lastTickSfx = 0;
// A running AudioContext renders silence non-stop (constant CPU while the window is open),
// so it's paused once the sounds have been quiet for a moment and resumed for the next one.
const AUDIO_IDLE_MS = 2000;
let audioIdleTimer = null;
function getAudio() {
  if (!state.soundOn) return null;
  if (!audioCtx) {
    const AC = window.AudioContext || window.webkitAudioContext;
    if (!AC) return null;
    audioCtx = new AC();
  }
  if (audioCtx.state === 'suspended') audioCtx.resume().catch(() => {});
  clearTimeout(audioIdleTimer);
  audioIdleTimer = setTimeout(() => {
    if (audioCtx && audioCtx.state === 'running') audioCtx.suspend().catch(() => {});
  }, AUDIO_IDLE_MS);
  return audioCtx;
}
function playTone(f1, f2, dur, vol, delay = 0, retried = false) {
  const ctx = getAudio();
  if (!ctx) return;
  if (ctx.state !== 'running') {
    // Just resumed from its pause: play once it's running again.
    if (!retried) ctx.resume().then(() => playTone(f1, f2, dur, vol, delay, true)).catch(() => {});
    return;
  }
  const t0 = ctx.currentTime + delay;
  const osc = ctx.createOscillator();
  const gain = ctx.createGain();
  osc.type = 'sine';
  osc.frequency.setValueAtTime(f1, t0);
  if (f2 !== f1) osc.frequency.exponentialRampToValueAtTime(Math.max(40, f2), t0 + dur);
  gain.gain.setValueAtTime(0.0001, t0);
  vol = Math.min(0.6, vol * 7 * (state.soundVol / 100));
  if (vol < 0.0002) return;
  gain.gain.linearRampToValueAtTime(vol, t0 + 0.004);
  gain.gain.exponentialRampToValueAtTime(0.0001, t0 + dur);
  osc.connect(gain);
  gain.connect(ctx.destination);
  osc.start(t0);
  osc.stop(t0 + dur + 0.01);
}
const SFX = {
  hover() {
    const now = performance.now();
    if (now - lastHoverSfx < 65) return;
    lastHoverSfx = now;
    if (state.sfxHover) playTone(300, 235, 0.024, 0.014);
  },
  click() { if (state.sfxClick) playTone(280, 155, 0.028, 0.036); },
  tab() { if (state.sfxClick) playTone(260, 325, 0.036, 0.028); },
  bind() { if (state.sfxBind) playTone(340, 250, 0.045, 0.036); },
  undo() { if (state.sfxClick) { playTone(330, 270, 0.036, 0.028, 0); playTone(250, 210, 0.048, 0.026, 0.03); } },
  del() { if (state.sfxClick) playTone(170, 105, 0.055, 0.04); },
  tick() {
    const now = performance.now();
    if (now - lastTickSfx < 38) return;
    lastTickSfx = now;
    if (state.sfxClick) playTone(410, 310, 0.015, 0.016);
  },
  // Drag and drop: picked up, over a place it can go, let go somewhere it can't.
  pick() { if (state.sfxClick) playTone(240, 330, 0.04, 0.03); },
  over() { if (state.sfxClick) playTone(400, 430, 0.02, 0.018); },
  cancel() { if (state.sfxClick) playTone(300, 190, 0.06, 0.026); },
  rec(on) { if (!state.sfxClick) return; on ? playTone(340, 420, 0.055, 0.034) : playTone(380, 280, 0.055, 0.032); },
};

/* ---- Toast & Serialized Debounced Auto-Save ---- */
let toastTimer, autoSaveTimer;
let saveInFlight = false;
let saveQueued = false;

function showToast(msg, { err = false, undoFn = null } = {}) {
  state.toast = msg;
  state.toastErr = err;
  state.toastUndo = undoFn;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => {
    state.toast = '';
    state.toastErr = false;
    state.toastUndo = null;
    render();
  }, err ? 4500 : undoFn ? 5000 : 1900);
  render();
}

function scheduleAutoSave(toastMsg, undoFn = null) {
  if (toastMsg) showToast(toastMsg, { undoFn });
  if (!state.settings || !state.base) { render(); return; }
  if (state.readOnly) {
    showToast('This mouse has no writable onboard profile, so changes are not saved.', { err: true });
    return;
  }
  state.saveState = 'saving';
  discardArmed = null; // a new edit: a later "do it again to discard" must be asked again
  render();
  armAutoSave();
}

/** (Re)starts the wait before saving; `autoSaveTimer` is null once it has fired. */
function armAutoSave() {
  clearTimeout(autoSaveTimer);
  autoSaveTimer = setTimeout(() => { autoSaveTimer = null; flushAutoSave(); }, autoSaveDelay());
}

/** Software mode saves to a file, so it saves quickly. Onboard mode writes the mouse's
 *  memory each time, so it waits for a longer pause (fewer writes while dragging). */
function autoSaveDelay() {
  return state.software?.enabled ? 450 : 1500;
}

async function flushAutoSave({ fromSettle = false } = {}) {
  if (state.readOnly) return true;
  if (busy && !fromSettle) {
    armAutoSave();
    return false;
  }
  if (!state.settings || !state.base) return true;
  // A write is running: decide after it finishes, against what it saved (checking now
  // against the old base would call an edit that was changed back "saved" too early).
  if (saveInFlight) {
    saveQueued = true;
    return false;
  }
  if (equal(state.settings, state.base)) {
    state.saveState = 'saved';
    render();
    return true;
  }
  saveInFlight = true;
  let ok = false;
  const addr = state.address;
  const session = state.modeSession;
  const baseSnap = clone(state.base);
  const nextSnap = clone(state.settings);
  try {
    const report = await api.saveProfile(addr, baseSnap, nextSnap, session);
    noteReload(report);
    // Another profile may have been loaded while this write ran; its base is not ours to touch.
    if (state.modeSession === session && state.address === addr) {
      state.base = nextSnap;
      if (equal(state.settings, nextSnap)) state.saveState = 'saved';
      // Edited again while this write ran: save that too, now if no wait is pending
      // (a pending wait saves it when it ends, so dragging still writes only at the end).
      else if (!autoSaveTimer) saveQueued = true;
    }
    ok = true;
    api.listBackups(session).then(b => { if (session === state.modeSession) { state.backups = b; render(); } }).catch(() => {});
  } catch (err) {
    if (state.modeSession === session && state.address === addr) state.saveState = 'error';
    showToast(err?.message || String(err), { err: true });
    if (/not found|Lost the connection|stopped answering/i.test(err?.message || String(err))) {
      state.connected = false;
      state.errorText = err?.message || String(err);
    }
  } finally {
    saveInFlight = false;
    render();
    if (saveQueued) {
      saveQueued = false;
      // Carries on this save, so it runs even while another action holds `busy`.
      flushAutoSave({ fromSettle: true });
    }
  }
  return ok;
}

/** A save the mouse took but didn't switch to (it's the profile in use): say so, since the
 *  mouse keeps running the old settings until then. */
function noteReload(report) {
  if (report?.reloadFailed) {
    showToast("Saved to the mouse. Couldn’t confirm it applied the change. Switch profiles or replug to check.", { err: true });
  }
}

/** Cancels any pending debounced edit and waits for an already-running write to finish (before refresh or restoring the active profile). */
async function cancelAutoSave() {
  clearTimeout(autoSaveTimer);
  autoSaveTimer = null;
  saveQueued = false;
  while (saveInFlight) await new Promise(r => setTimeout(r, 25));
}

/** Writes any pending edit now (an earlier failed one gets another try) and waits for every
 *  write to finish. True when nothing is left unsaved. Never discards anything itself. */
async function settleAutoSave() {
  if (state.readOnly) return true;
  clearTimeout(autoSaveTimer);
  autoSaveTimer = null;
  while (saveInFlight || saveQueued) await new Promise(r => setTimeout(r, 25));
  if (state.settings && state.base && !equal(state.settings, state.base)) {
    await flushAutoSave({ fromSettle: true });
  }
  while (saveInFlight || saveQueued) await new Promise(r => setTimeout(r, 25));
  return !state.settings || !state.base || equal(state.settings, state.base);
}

/** For something the user asked for that replaces the page (switch, close, refresh…):
 *  saves pending edits first. If that fails, says `msg` and stops. Only doing the same thing
 *  again, with no new edit in between, goes ahead and discards the edit. */
let discardArmed = null;
let pendingImport = null;
function confirmImport(file, saved = true) {
  if (!file.startsWith('legacy-')) return true;
  const key = JSON.stringify([state.modeSession, file, saved, state.address, state.settings]);
  if (pendingImport?.key === key && Date.now() < pendingImport.until) {
    pendingImport = null;
    return true;
  }
  pendingImport = { key, until: Date.now() + 4500 };
  const mode = state.loadedSoftware ? 'software' : 'onboard';
  const [, kind, id] = file.split('-');
  showToast(`Unknown backup mode. Import again to ${saved ? '' : 'discard unsaved changes and '}replace ${mode} ${kind} ${id}.`, { err: true });
  return false;
}
async function settleOrConfirm(msg, target = '') {
  const key = JSON.stringify([msg, target, state.modeSession, state.address, state.settings]);
  if (await settleAutoSave()) { discardArmed = null; return true; }
  if (discardArmed === key) { discardArmed = null; return true; }
  discardArmed = key;
  showToast(msg, { err: true });
  return false;
}

/** The close button, Alt+F4 and tray Quit: saves first (macro draft included); if that
 *  fails, the window stays open and says so, and closing again discards. */
let closing = false;
async function closeAfterSaving(quit) {
  if (closing) return;
  closing = true;
  try {
    const saved = await settleAutoSave();
    const ms = state.macroStudio;
    const macro = ms && JSON.stringify({ draft: ms.draft, meta: ms.meta });
    const unsaved = [!saved && 'profile', ms && macro !== ms.fullSnapshot && 'macro'].filter(Boolean);
    if (unsaved.length) {
      const key = JSON.stringify(['close', quit, state.modeSession, state.address, state.settings, macro, saved]);
      if (discardArmed !== key) {
        discardArmed = key;
        showToast(`Unsaved ${unsaved.join(' and ')} changes. ${quit ? 'Quit' : 'Close'} again to discard them.`, { err: true });
        return;
      }
    }
    discardArmed = null;
    await api.allowClose(quit);
  } catch (err) {
    showToast(err?.message || String(err), { err: true });
  } finally {
    closing = false;
  }
}

listen('close-requested', payload => {
  api.closeAck().catch(() => {});
  closeAfterSaving(Boolean(payload?.quit));
});

/** Runs one USB action at a time: a second click while one is running does nothing. */
let busy = false;
async function exclusive(fn) {
  if (busy) return;
  busy = true;
  try { return await fn(); } finally { busy = false; runDeferred(); }
}

/** Mouse events (profile switch, software status) can't be dropped like a double click:
 *  if a USB action is running, the latest one of each kind runs right after it. */
const deferred = new Map();
function exclusiveLatest(key, fn) {
  if (busy) { deferred.set(key, fn); return; }
  exclusive(fn);
}
function runDeferred() {
  const next = deferred.entries().next().value;
  if (!next) return;
  deferred.delete(next[0]);
  exclusiveLatest(next[0], next[1]);
}

/** Saves pending edits, then makes `addr` the active profile and loads it. Returns true if switched. */
async function switchProfile(addr) {
  if (!(await settleOrConfirm("Couldn't save your last change, so you're still on this profile. Switch again to discard it.", addr))) return false;
  await api.setCurrentProfile(addr, state.modeSession);
  await loadProfile(addr);
  return true;
}

function profileName(addr) {
  const i = state.writableSlots.indexOf(addr);
  return i >= 0 ? `Profile ${i + 1}` : `Profile ${addr}`;
}

/* ---- Edits lost to a forced reload ---- */
/** Keeps the unsaved edit on screen before a reload the user didn't ask for replaces it
 *  (software mode switched from the tray, or the mouse changed profile, after its save
 *  failed). `recoverLostEdit()` puts it back; `dismissLostEdit()` forgets it. */
function readLostEdits() {
  try {
    const list = JSON.parse(localStorage.getItem('ms_lost_edits') || '[]');
    return list.filter(x => Number.isInteger(x?.address) && typeof x.software === 'boolean' && x.base && x.settings);
  } catch { return []; }
}

function storeLostEdits() {
  try { localStorage.setItem('ms_lost_edits', JSON.stringify(state.lostEdits)); }
  catch { showToast("Couldn't keep the unsaved changes after closing.", { err: true }); }
}

function parkLostEdit() {
  // The incoming status may already describe the other mode. Use the loaded profile.
  const edit = {
    address: state.address, software: state.loadedSoftware,
    base: clone(state.base), settings: clone(state.settings),
  };
  if (!state.lostEdits.some(x => equal(x, edit))) state.lostEdits.unshift(edit);
  storeLostEdits();
}

async function recoverLostEdit() {
  const lost = state.lostEdits[0];
  if (!lost || !state.connected || !state.settings) return;
  if (state.loadedSoftware !== lost.software) {
    showToast(`Switch to ${lost.software ? 'software' : 'onboard'} mode to recover this change.`, { err: true });
    return;
  }
  try {
    if (state.address !== lost.address && !(await switchProfile(lost.address))) return;
    if (state.address !== lost.address || !state.settings) return;
    const draft = clone(state.settings);
    for (const key of Object.keys(draft)) {
      if (equal(lost.settings[key], lost.base[key])) continue;
      if (!equal(draft[key], lost.base[key]) && !equal(draft[key], lost.settings[key])) {
        showToast("This setting has changed again. Recovery stopped to keep your newer edit.", { err: true });
        return;
      }
      // A macro number alone cannot identify a macro after a restart or mode change.
      if (['buttons', 'gshiftButtons'].includes(key) && lost.settings[key].some((b, i) =>
        b.kind === 'macro' && !equal(b, draft[key][i]))) {
        showToast("Check the macro and bind it again. Its number may have been reused.", { err: true });
        return;
      }
      draft[key] = clone(lost.settings[key]);
    }
    pushHistory();
    state.settings = draft;
    scheduleAutoSave();
    if (await settleAutoSave()) dismissLostEdit();
  } catch (err) { showToast(err?.message || String(err), { err: true }); }
}

function dismissLostEdit() {
  state.lostEdits.shift();
  storeLostEdits();
  render();
}

/* ---- History Stack (Ctrl+Z / Ctrl+Y / Revert All) ---- */
function pushHistory() {
  if (!state.settings) return;
  const snap = JSON.stringify(state.settings);
  if (state.history[state.history.length - 1] !== snap) {
    state.history.push(snap);
    if (state.history.length > 40) state.history.shift();
    state.future = [];
  }
}
function performUndo() {
  if (!state.history.length || !state.settings) return;
  SFX.undo();
  state.future.push(JSON.stringify(state.settings));
  state.settings = JSON.parse(state.history.pop());
  clampStage();
  clearOneShotUndo();
  scheduleAutoSave('Undone');
}
function performRedo() {
  if (!state.future.length || !state.settings) return;
  SFX.bind();
  state.history.push(JSON.stringify(state.settings));
  state.settings = JSON.parse(state.future.pop());
  clampStage();
  clearOneShotUndo();
  scheduleAutoSave('Redone');
}
function performRevert() {
  if (!state.settings || !state.initialSettings) return;
  if (equal(state.settings, state.initialSettings)) return;
  SFX.undo();
  pushHistory();
  state.settings = clone(state.initialSettings);
  clampStage();
  clearOneShotUndo();
  scheduleAutoSave('Reverted all changes', () => performUndo());
}
function clampStage() {
  state.selectedStage = Math.max(0, Math.min(state.selectedStage, state.settings.dpiStages.length - 1));
}
function clearOneShotUndo() {
  state.undo = { bind: null, reset: null, disable: null, dpiRemove: null, syncZones: null };
}
/** Changes the selected DPI stage's value; does nothing when the profile has no stages. */
function setSelectedDpi(fn) {
  const st = state.settings;
  if (!st || st.dpiStages[state.selectedStage] === undefined) return false;
  st.dpiStages[state.selectedStage] = snapDpi(fn(st.dpiStages[state.selectedStage]));
  return true;
}

/* ---- Hardware Loading ---- */
async function loadProfile(address) {
  displayProfile(await api.readProfile(address, state.modeSession));
}

function displayProfile(res) {
  state.address = res.address;
  state.base = clone(res.settings);
  state.settings = clone(res.settings);
  state.initialSettings = clone(res.settings);
  state.raw = res.raw || [];
  state.selectedStage = Math.max(0, Math.min(state.settings.defaultStage ?? 0, state.settings.dpiStages.length - 1));
  state.history = [];
  state.future = [];
  clearOneShotUndo();
  state.saveState = 'saved';
  if (res.crcOk === false) {
    showToast("This profile fails its own checksum, so changes to it can't be saved.", { err: true });
  }
}

async function loadMouse() {
  await cancelAutoSave();
  state.loading = true;
  state.errorText = '';
  render();
  try {
    const [swStatus, autostart] = await Promise.all([
      api.softwareStatus(),
      api.autostartStatus().catch(() => false),
    ]);
    state.software = swStatus;
    if (!Number.isSafeInteger(swStatus?.session)) throw new Error("Couldn't confirm the active mode.");
    const session = swStatus.session;
    if (state.modeSession !== session) {
      state.renamingMacro = state.dragPayload = state.copiedBind = state.ctxMenu = null;
      state.toastUndo = null;
      state.backups = [];
      state.macroBackups = [];
      state.macros = [];
      state.settings = state.base = null;
      state.modeSession = session;
      state.loadedSoftware = swStatus.enabled;
    }
    state.autostart = Boolean(autostart);
    const info = await api.mouseInfo();
    state.info = info;
    state.connected = true;
    const writable = (info.slots || []).filter(s => s.writable && s.enabled).map(s => s.address);
    state.readOnly = writable.length === 0;
    state.writableSlots = writable.length ? writable : [info.currentProfile || 1];
    const startAddr = writable.includes(info.currentProfile) ? info.currentProfile : state.writableSlots[0];
    state.copyFrom = state.writableSlots[0];
    state.copyTo = state.writableSlots[1] ?? state.writableSlots[0];
    const [macros, backups, macroBackups, profile] = await Promise.all([
      api.listMacros(session).catch(() => []),
      api.listBackups(session).catch(() => []),
      api.listMacroBackups(session).catch(() => []),
      api.readProfile(startAddr, session),
    ]);
    state.macros = macros;
    state.backups = backups;
    state.macroBackups = macroBackups;
    displayProfile(profile);
  } catch (err) {
    state.connected = false;
    state.errorText = err?.message || String(err);
  } finally {
    state.loading = false;
    render();
  }
}

/* ---- Helpers ---- */
const LOG_MIN = Math.log(DPI.min), LOG_MAX = Math.log(DPI.max);
const dpiPct = v => ((Math.log(Math.max(DPI.min, Math.min(DPI.max, v))) - LOG_MIN) / (LOG_MAX - LOG_MIN)) * 100;
const esc = s => String(s ?? '').replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;').replace(/'/g, '&#39;');

function profileLabel(idx, total) {
  if (total <= 2) return `Profile ${idx}`;
  if (total <= 4) return `P${idx}`;
  return String(idx);
}
function formatRelativeWhen(sec) {
  if (!sec) return '';
  const diff = Math.max(0, Math.floor(Date.now() / 1000) - sec);
  if (diff < 60) return 'Just now';
  if (diff < 3600) return `${Math.floor(diff / 60)} min ago`;
  if (diff < 86400) return `${Math.floor(diff / 3600)}h ago`;
  return new Date(sec * 1000).toLocaleString(undefined, { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' });
}
const X_ICON = '<svg width="11" height="11" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M2.5 2.5 9.5 9.5M9.5 2.5 2.5 9.5"/></svg>';
function formatRawHex(bytes) {
  if (!bytes || !bytes.length) return 'No raw sector bytes available in preview mode.';
  const lines = [];
  for (let row = 0; row < bytes.length; row += 16) {
    const off = row.toString(16).toUpperCase().padStart(2, '0');
    const chunk = bytes.slice(row, row + 16).map(b => b.toString(16).toUpperCase().padStart(2, '0')).join(' ');
    lines.push(`${off}  ${chunk}`);
  }
  return lines.join('\n');
}
function currentModBits() {
  return (state.keyMods.Ctrl ? MOD.ctrl : 0)
    | (state.keyMods.Shift ? MOD.shift : 0)
    | (state.keyMods.Alt ? MOD.alt : 0)
    | (state.keyMods.Win ? MOD.win : 0);
}
function currentKeyBinding() {
  if (state.keyPickUsage == null) return null;
  return { kind: 'key', modifiers: currentModBits(), key: state.keyPickUsage };
}
function currentKeyParts() {
  const mods = Object.entries(state.keyMods).filter(([, v]) => v).map(([k]) => k);
  return state.keyPickUsage != null ? [...mods, USAGE_NAME[state.keyPickUsage] ?? `Key ${state.keyPickUsage}`] : mods;
}
const HEX_COLOR = /^#[0-9a-fA-F]{6}$/;
function macroKey(id) { return (state.loadedSoftware ? 'software:' : 'onboard:') + id; }
function macroMetaFor(id) {
  const m = { color: null, useStdDelay: false, stdDelayMs: 50, showDownUp: true, ...(state.macroMeta[macroKey(id)] || {}) };
  if (!HEX_COLOR.test(m.color || '')) m.color = null; // stored in localStorage, goes into HTML
  m.stdDelayMs = Math.max(1, Math.min(5000, Math.round(Number(m.stdDelayMs)) || 50));
  return m;
}
function setMacroMetaFor(id, patch) {
  state.macroMeta[macroKey(id)] = { ...macroMetaFor(id), ...patch };
  saveMacroMeta(state.macroMeta);
}
function assignBinding(slotIdx, binding, skipHistory = false) {
  if (slotIdx === null || slotIdx === undefined || !state.settings) return;
  if (equal(state.settings.buttons[slotIdx], binding)) return;
  if (!skipHistory) pushHistory();
  state.settings.buttons[slotIdx] = clone(binding);
  state.selectedSlot = slotIdx;
  if (binding.kind === 'disabled') SFX.del();
  else SFX.bind();
  scheduleAutoSave(`${SLOT_META[slotIdx].short} · ${bindingLabel(binding, state.macros)}`);
}

function appendBindingToMacro(binding) {
  if (!state.macroStudio || state.macroStudio.phase !== 'edit') return;
  const m = state.macroStudio.draft;
  if (!m || !binding) return;
  const meta = state.macroStudio.meta;
  const d = meta.stdDelayMs || 50;
  if (m.steps.length > 0) m.steps.push({ kind: 'delay', ms: d });
  const addedStart = m.steps.length;
  if (binding.kind === 'mouse') {
    m.steps.push({ kind: 'mouseDown', button: binding.button }, { kind: 'delay', ms: 35 }, { kind: 'mouseUp', button: binding.button });
  } else if (binding.kind === 'key') {
    m.steps.push(
      { kind: 'keyDown', modifiers: binding.modifiers || 0, code: binding.key },
      { kind: 'delay', ms: 35 },
      { kind: 'keyUp', modifiers: binding.modifiers || 0, code: binding.key },
    );
  } else {
    showToast('Onboard macros only support keyboard keys, mouse clicks (M1–M5), and delays.', { err: true });
    return;
  }
  const added = [];
  for (let i = addedStart; i < m.steps.length; i++) added.push(i);
  const vis = visibleOnly(added);
  state.macroStudio.selectedSteps = vis;
  state.macroStudio.lastSelectedStep = vis.length ? vis[vis.length - 1] : null;
  SFX.bind();
  render();
}

function resolveAccent() {
  if (state.accent === 'custom' && /^#[0-9a-fA-F]{6}$/.test(state.customAccentHex)) {
    const hex = state.customAccentHex;
    const r = parseInt(hex.slice(1, 3), 16);
    const g = parseInt(hex.slice(3, 5), 16);
    const b = parseInt(hex.slice(5, 7), 16);
    const lum = (0.299 * r + 0.587 * g + 0.114 * b) / 255;
    return { c: hex, fg: lum > 0.54 ? '#0b1220' : '#ffffff', soft: `rgba(${r},${g},${b},0.16)`, ring: `rgba(${r},${g},${b},0.55)` };
  }
  return ACCENTS.find(x => x.id === state.accent) || ACCENTS[0];
}

/* ---- Renderers ---- */
function renderLeftLibrary() {
  const s = state;
  const inMacroEdit = Boolean(s.macroStudio && s.macroStudio.phase === 'edit');
  const curBinding = s.selectedSlot !== null && s.settings ? s.settings.buttons[s.selectedSlot] : null;
  const q = s.btnSearch.trim().toLowerCase();
  let body = '';

  if (s.btnTab === 'keys') {
    const kb = currentKeyBinding();
    const parts = currentKeyParts();
    const canUndoBind = Boolean(!inMacroEdit && s.undo.bind && s.undo.bind.slot === s.selectedSlot && kb && equal(s.undo.bind.newBinding, kb) && curBinding && equal(curBinding, kb));

    let visualKeysHtml = '';
    if (s.listeningKey) {
      visualKeysHtml = s.heldMods.length
        ? s.heldMods.map(m => `<span class="live-cap held mono">${m}</span>`).join('<span class="live-plus">+</span>') + '<span class="live-plus">+</span><span class="mono" data-style="font-size:11.5px; color:var(--a);">…</span>'
        : `<span class="mono" data-style="font-size:12.5px; font-weight:600; color:var(--a);">Press any key…</span>`;
    } else if (parts.length) {
      visualKeysHtml = parts.map(p => `<span class="live-cap mono">${esc(p)}</span>`).join('<span class="live-plus">+</span>');
    } else {
      visualKeysHtml = `<span class="mono" data-style="font-size:12.5px; color:var(--t3);">Click &amp; press key…</span>`;
    }

    const groupsHtml = KEY_GROUPS.map(g => {
      const matches = g.keys.filter(k => k.usage && (!q || k.label.toLowerCase().includes(q) || g.name.toLowerCase().includes(q)));
      if (!matches.length) return '';
      return `
        <div class="key-group-title">${g.name}</div>
        <div class="key-grid">
          ${matches.map(k => {
            const b = { kind: 'key', modifiers: currentModBits(), key: k.usage };
            return `<div class="key-tile mono ${s.keyPickUsage === k.usage ? 'active' : ''}" draggable="true" data-drag-binding='${JSON.stringify(b)}' data-pick-usage="${k.usage}" title="Drag or click: ${esc(bindingLabel(b))}">${esc(k.label)}</div>`;
          }).join('')}
        </div>`;
    }).join('');

    body = `
      <input id="btn-search" class="search-box" type="search" value="${esc(s.btnSearch)}" placeholder="Search all keys (F1–F24, Numpad…)" />
      <div class="capture-chip">
        <div class="capture-box ${s.listeningKey ? 'listening' : ''}" data-listen-key draggable="${kb ? 'true' : 'false'}" ${kb ? `data-drag-binding='${JSON.stringify(kb)}'` : ''}>
          <div class="live-keys-row">${visualKeysHtml}</div>
          ${inMacroEdit
            ? `<button class="mini-btn accent" data-macro-add-key ${!kb ? 'disabled' : ''} data-style="padding:4px 9px; flex-shrink:0;">+ Add</button>`
            : canUndoBind
              ? `<button class="mini-btn undo" data-undo="bind" data-style="padding:4px 9px; flex-shrink:0;">↶ Undo</button>`
              : `<button class="mini-btn accent" data-bind-key ${s.selectedSlot === null || !kb ? 'disabled' : ''} data-style="padding:4px 9px; flex-shrink:0;">Bind</button>`}
        </div>
        <div class="mod-row">
          ${['Ctrl','Shift','Alt','Win'].map(m => `
            <button class="mod-btn ${s.keyMods[m] || (s.listeningKey && s.heldMods.includes(m)) ? 'active' : ''}" data-mod="${m}">${m}</button>
          `).join('')}
        </div>
      </div>
      <div class="lib-list">
        ${groupsHtml || `<div data-style="color:var(--t3); font-size:12px; padding:12px 4px;">No matching keys</div>`}
      </div>`;
  } else if (s.btnTab === 'system') {
    const items = SYSTEM_PRESETS.filter(c => !q || c.label.toLowerCase().includes(q) || c.tag.toLowerCase().includes(q));
    body = `
      <input id="btn-search" class="search-box" type="search" value="${esc(s.btnSearch)}" placeholder="Search mouse &amp; system…" />
      <div class="lib-list">
        ${items.map(c => {
          const isAsgn = curBinding && equal(curBinding, c.binding);
          const canAddMacro = inMacroEdit && c.binding.kind === 'mouse';
          return `
            <div class="drag-item ${isAsgn ? 'assigned' : ''}" draggable="true" data-drag-binding='${JSON.stringify(c.binding)}'>
              <div class="item-left"><span class="item-label">${esc(c.label)}</span></div>
              <span class="mono item-meta ${canAddMacro || (!inMacroEdit && s.selectedSlot !== null) ? 'row-meta-hide' : ''}">${esc(c.tag)}</span>
              ${canAddMacro
                ? `<button class="row-bind-btn" data-macro-add-binding='${JSON.stringify(c.binding)}'>+ Add</button>`
                : !inMacroEdit && s.selectedSlot !== null
                  ? `<button class="row-bind-btn" data-row-bind='${JSON.stringify(c.binding)}'>Bind</button>`
                  : ''}
            </div>`;
        }).join('')}
      </div>`;
  } else {
    const items = s.macros;
    body = `
      <button class="create-macro-btn" data-new-macro ${s.macroStudio?.isNew ? 'disabled' : ''}>${s.macroStudio?.isNew ? 'Creating Macro…' : '+ Create New Macro'}</button>
      <div class="lib-list">
        ${items.map(m => {
          const mb = macroBinding(m);
          const meta = macroMetaFor(m.id);
          const isAsgn = curBinding && equal(curBinding, mb);
          const isEd = s.macroStudio && s.macroStudio.draft?.id === m.id;
          const modeLbl = MACRO_TYPES.find(t => t.id === m.mode)?.label || m.mode;
          return `
            <div class="macro-card ${isAsgn || isEd ? 'assigned' : ''}" draggable="${s.renamingMacro?.id === m.id ? 'false' : 'true'}" data-drag-binding='${JSON.stringify(mb)}' data-macro-card="${m.id}">
              <div class="macro-card-main">
                <div data-style="min-width:0;">
                  <div class="item-label" data-style="display:flex; align-items:center; gap:6px;">
                    ${meta.color ? `<span data-style="width:7px; height:7px; border-radius:99px; background:${meta.color}; flex-shrink:0;"></span>` : ''}
                    ${s.renamingMacro?.id === m.id
                      ? `<input class="macro-rename" data-rename-macro="${m.id}" type="text" maxlength="32" value="${esc(s.renamingMacro.value)}" />`
                      : `<span class="macro-name" data-macro-name="${m.id}" title="Click again to rename" data-style="overflow:hidden; text-overflow:ellipsis;">${esc(m.name)}</span>`}
                  </div>
                  <div class="mono item-meta">${esc(modeLbl)} · ${m.steps.length} steps</div>
                </div>
              </div>
              ${!inMacroEdit && s.selectedSlot !== null ? `<button class="row-bind-btn" data-row-bind='${JSON.stringify(mb)}'>Bind</button>` : ''}
              <button class="macro-edit-btn" data-edit-macro="${m.id}">Edit</button>
            </div>`;
        }).join('')}
      </div>`;
  }

  return `
    <section class="lib-panel">
      <div class="lib-tabs">
        ${[['keys','Keys'],['system','System'],['macros','Macros']].map(([id, lbl]) => `
          <button class="lib-tab ${s.btnTab === id ? 'active' : ''}" data-btntab="${id}">${lbl}</button>
        `).join('')}
      </div>
      ${body}
    </section>`;
}

function studioMouseSvg() {
  const s = state;
  const coords = [
    [75, 76], [135, 76], [105, 64],
    [49, 187], [50, 155],
    [38, 145], [55, 100], [57, 70], [105, 144],
    [118, 64], [92, 64],
  ];
  return `
  <svg viewBox="0 0 210 315" data-style="width:200px; height:auto; margin:0 auto; display:block; position:relative; z-index:5;" fill="none">
    <path d="M105 18 C73 18 54 36 50 68 L45 122 C37 132 27 148 27 170 C27 194 37 210 46 224 L50 248 C56 285 77 302 106 302 C138 302 158 282 164 242 L166 160 C166 108 164 72 158 46 C152 26 132 18 105 18 Z"
          fill="#1b1d23" stroke="rgba(255,255,255,0.18)" stroke-width="1.6"/>
    <path d="M102 21 C78 21 62 36 56 64 L53 122 L99 122 L99 21 Z" fill="#23262e" stroke="rgba(255,255,255,0.14)" stroke-width="1.2"/>
    <path d="M108 21 C132 21 150 36 155 64 L158 122 L111 122 L111 21 Z" fill="#23262e" stroke="rgba(255,255,255,0.14)" stroke-width="1.2"/>
    <rect x="97" y="42" width="16" height="44" rx="6" fill="#2d313c" stroke="rgba(255,255,255,0.22)" stroke-width="1.3"/>
    <rect x="100" y="136" width="10" height="16" rx="2.5" fill="#2b2f39" stroke="rgba(255,255,255,0.16)" stroke-width="1.1"/>
    <path d="M53 56 L64 59 L62 82 L51 79 Z" fill="#2b2f39" stroke="rgba(255,255,255,0.16)" stroke-width="1.1"/>
    <path d="M51 87 L62 90 L60 113 L49 110 Z" fill="#2b2f39" stroke="rgba(255,255,255,0.16)" stroke-width="1.1"/>
    <path d="M33 136 L44 127 L44 153 L32 162 Z" fill="#2b2f39" stroke="rgba(255,255,255,0.16)" stroke-width="1.1"/>
    <path d="M46 140 L55 143 L54 169 L45 166 Z" fill="#2b2f39" stroke="rgba(255,255,255,0.16)" stroke-width="1.1"/>
    <path d="M45 173 L54 176 L54 201 L45 198 Z" fill="#2b2f39" stroke="rgba(255,255,255,0.16)" stroke-width="1.1"/>
    <path d="M60 144 L69 140 L70 143 L61 147 Z" fill="rgba(255,255,255,0.12)"/>
    <path d="M59 152 L68 148 L69 151 L60 155 Z" fill="rgba(255,255,255,0.12)"/>
    <path d="M58 160 L67 156 L68 159 L59 163 Z" fill="rgba(255,255,255,0.12)"/>
    <circle cx="106" cy="242" r="15" fill="rgba(255,255,255,0.06)"/>
    ${coords.map(([x, y], i) => {
      const isSel = s.selectedSlot === i;
      const isHov = s.hoverSlot === i;
      const isOver = s.dropSlot === i;
      const isDis = s.settings?.buttons[i]?.kind === 'disabled';
      const lit = isSel || isHov || isOver;
      return `
        <g data-style="cursor:pointer;" data-slot="${i}" data-drop-slot="${i}" data-hover-slot="${i}">
          <circle cx="${x}" cy="${y}" r="${isOver ? 14 : lit ? 10.5 : 7.5}" fill="${lit ? 'var(--a-soft)' : 'rgba(255,255,255,0.07)'}"/>
          <circle data-mouse-dot="${i}" cx="${x}" cy="${y}" r="${lit ? 5 : 3.6}" fill="${isSel ? (isDis ? '#ef4444' : 'var(--a)') : isHov ? '#ffffff' : '#9ea3b2'}"/>
        </g>`;
    }).join('')}
  </svg>`;
}

function updateConnectors() {
  const grid = document.getElementById('studio-grid');
  const svg = document.getElementById('connector-layer');
  if (!grid || !svg) return;
  const gRect = grid.getBoundingClientRect();

  const drawLine = (idx, color, width, opacity) => {
    const card = grid.querySelector(`.slot-card[data-slot="${idx}"]`);
    const dot = grid.querySelector(`[data-mouse-dot="${idx}"]`);
    if (!card || !dot) return '';
    const cRect = card.getBoundingClientRect();
    const dRect = dot.getBoundingClientRect();
    const isLeft = cRect.left < dRect.left;
    const x1 = (isLeft ? cRect.right : cRect.left) - gRect.left;
    const y1 = (cRect.top + cRect.height / 2) - gRect.top;
    const x2 = (dRect.left + dRect.width / 2) - gRect.left;
    const y2 = (dRect.top + dRect.height / 2) - gRect.top;
    const midX = x1 + (x2 - x1) * 0.42;
    return `
      <path d="M ${x1} ${y1} L ${midX} ${y1} L ${x2} ${y2}"
        stroke="${color}" stroke-width="${width}" stroke-opacity="${opacity}"
        stroke-linecap="round" stroke-linejoin="round" fill="none" />
      <circle cx="${x1}" cy="${y1}" r="3.2" fill="${color}" />`;
  };

  let paths = '';
  if (state.hoverSlot !== null && state.hoverSlot !== state.selectedSlot && state.hoverSlot !== state.dropSlot) {
    paths += drawLine(state.hoverSlot, '#c4c9d6', 1.7, 0.9);
  }
  if (state.dropSlot !== null && state.dropSlot !== state.selectedSlot) {
    paths += drawLine(state.dropSlot, 'var(--a)', 2.2, 1);
  }
  if (state.selectedSlot !== null) {
    const selDis = state.settings?.buttons[state.selectedSlot]?.kind === 'disabled';
    paths += drawLine(state.selectedSlot, selDis ? '#ef4444' : 'var(--a)', 2, 1);
  }
  svg.innerHTML = paths;

  grid.querySelectorAll('[data-mouse-dot]').forEach(dot => {
    const i = Number(dot.dataset.mouseDot);
    const isSel = i === state.selectedSlot || i === state.dropSlot;
    const isHov = i === state.hoverSlot && !isSel;
    const isDis = state.settings?.buttons[i]?.kind === 'disabled';
    dot.setAttribute('fill', isSel ? (isDis && i !== state.dropSlot ? '#ef4444' : 'var(--a)') : isHov ? '#ffffff' : '#9ea3b2');
    dot.setAttribute('r', isSel ? '5.2' : isHov ? '4.8' : '3.6');
  });
}

function miniMouseIcon(button) {
  const isRight = button === 2;
  const isMid = button === 3;
  const isM4 = button === 4;
  const isM5 = button === 5;
  const isLeft = !isRight && !isMid && !isM4 && !isM5;
  return `
    <svg width="34" height="50" viewBox="0 0 26 36" fill="none">
      <rect x="4" y="2" width="20" height="32" rx="10" stroke="#e5e7eb" stroke-width="1.35"/>
      ${isLeft ? `<path d="M14 2.7 C8.8 2.7 4.7 6.8 4.7 12 L4.7 16.5 L13.4 16.5 L13.4 2.7 Z" fill="#ffffff"/>` : ''}
      ${isRight ? `<path d="M14 2.7 C19.2 2.7 23.3 6.8 23.3 12 L23.3 16.5 L14.6 16.5 L14.6 2.7 Z" fill="#ffffff"/>` : ''}
      ${isMid ? `<rect x="12.2" y="6" width="3.6" height="8" rx="1.8" fill="#ffffff"/>` : ''}
      ${isM5 ? `<rect x="1" y="13" width="3.4" height="6.5" rx="1.4" fill="#ffffff"/>` : ''}
      ${isM4 ? `<rect x="1" y="21" width="3.4" height="6.5" rx="1.4" fill="#ffffff"/>` : ''}
    </svg>`;
}

function renderMacroStudio() {
  const ms = state.macroStudio;
  const m = ms.draft;
  const meta = ms.meta;
  const selSet = new Set(ms.selectedSteps || []);

  if (ms.phase === 'pick-type') {
    return `
      <div class="macro-studio">
        <div class="page-head" data-style="justify-content:flex-end;">
          <button class="mini-btn danger" data-cancel-macro>Cancel <span class="mono" data-style="opacity:0.65; margin-left:4px; font-size:11px;">Esc</span></button>
        </div>
        <div data-style="flex:1; display:flex; flex-direction:column; align-items:center; justify-content:center; gap:30px;">
          <input id="macro-name" type="text" value="${esc(m.name)}"
            data-style="font-size:24px; font-weight:700; text-align:center; background:transparent; color:var(--t1); border-bottom:2px solid var(--div); padding:6px 14px; width:280px;" />
          <div data-style="font-size:11.5px; font-weight:700; letter-spacing:0.09em; text-transform:uppercase; color:var(--t2);">
            Select a type of macro you want to create
          </div>
          <div class="macro-type-grid">
            ${MACRO_TYPES.map((t, idx) => `
              <button class="macro-type-tile" ${t.disabled ? 'disabled data-style="opacity:0.42; cursor:not-allowed;"' : `data-pick-macro-type="${t.id}"`} title="${esc(t.disabled ? t.label : `${t.label} (Press ${idx + 1})`)}">
                ${t.disabled ? '' : `<span class="tile-kbd mono">${idx + 1}</span>`}
                <span>${t.icon}</span>
                <span class="macro-type-label">${esc(t.label)}</span>
              </button>`).join('')}
          </div>
        </div>
        <div data-style="height:20px;"></div>
      </div>`;
  }

  let displaySteps = [];
  if (meta.showDownUp) {
    displaySteps = m.steps.map((st, idx) => ({ ...st, idx }));
  } else {
    for (let i = 0; i < m.steps.length; i++) {
      const st = m.steps[i];
      if (st.kind === 'keyUp' || st.kind === 'mouseUp') continue;
      displaySteps.push({ ...st, idx: i, collapsed: true });
    }
  }

  const timelineItems = displaySteps.map(st => {
    const isSel = selSet.has(st.idx);
    if (st.kind === 'delay') {
      if (meta.useStdDelay) return '';
      return `
        <div class="ghub-delay-frac mono ${isSel ? 'selected' : ''}" data-select-step="${st.idx}">
          <button class="ghub-event-del" data-del-step="${st.idx}" title="Remove delay">${X_ICON}</button>
          <input class="delay-input mono" type="number" min="1" max="65535" value="${st.ms}" data-step-ms="${st.idx}" />
          <div class="ghub-delay-bar"></div>
          <div class="ghub-delay-unit">ms</div>
        </div>`;
    }
    const isDown = !st.collapsed && st.kind.endsWith('Down');
    const isUp = !st.collapsed && st.kind.endsWith('Up');
    const isMouse = st.kind === 'mouseDown' || st.kind === 'mouseUp';
    const keyLbl = isMouse ? `M${st.button}` : bindingLabel({ kind: 'key', modifiers: st.modifiers || 0, key: st.code });
    const visual = isMouse ? miniMouseIcon(st.button) : `<div class="ghub-keycap mono">${esc(keyLbl)}</div>`;
    return `
      <div class="ghub-event ${isSel ? 'selected' : ''}" data-select-step="${st.idx}" title="${esc(keyLbl)} (${st.kind})">
        <button class="ghub-event-del" data-del-step="${st.idx}" title="Remove step">${X_ICON}</button>
        <div class="ghub-arrow-slot">${isUp ? '▲' : ''}</div>
        ${visual}
        <div class="ghub-arrow-slot">${isDown ? '▼' : ''}</div>
      </div>`;
  }).join('');

  return `
    <div class="macro-studio">
      <div class="ghub-macro-top">
        <div class="ghub-macro-left">
          <div class="macro-title-row">
            <button class="macro-dot-trigger" data-toggle-color-pop title="Macro colour"
              data-style="${meta.color ? `background:${meta.color}; box-shadow:none;` : ''}"></button>
            <input id="macro-name" class="ghub-macro-title" type="text" value="${esc(m.name)}" />
            ${ms.colorPopOpen ? `
              <div class="macro-color-pop">
                ${MACRO_COLORS.map(c => `
                  <button class="macro-swatch ${c ? '' : 'blank'}" data-set-macro-color="${c || ''}" title="${c || 'No colour'}"
                    data-style="${c ? `background:${c};` : ''} ${meta.color === c ? 'outline:2px solid #fff; outline-offset:2px;' : ''}"></button>
                `).join('')}
              </div>
            ` : ''}
          </div>
          <div class="ghub-types-row">
            <span class="ghub-types-label">Types</span>
            <div class="type-seg">
              ${MACRO_TYPES.map(t => `
                <button class="type-icon-btn ${m.mode === t.id ? 'active' : ''}" ${t.disabled ? 'disabled data-style="opacity:0.38; cursor:not-allowed;"' : `data-macro-mode="${t.id}"`} title="${esc(t.label)}">
                  ${t.icon.replace(/width="26" height="26"/g, 'width="20" height="20"')}
                </button>`).join('')}
            </div>
          </div>
        </div>

        <div class="ghub-macro-opts">
          <div class="toggle-row" data-toggle-std-delay>
            <div class="toggle-left">
              <span class="toggle-pill ${meta.useStdDelay ? 'on' : ''}"></span>
              <span>Standard Delays</span>
            </div>
            <div class="std-ms-pill mono" data-style="opacity:${meta.useStdDelay ? 1 : 0.45};">
              <input class="std-ms-input mono" type="number" min="1" max="5000" value="${meta.stdDelayMs}" data-macro-std-ms ${meta.useStdDelay ? '' : 'disabled'} />
              <span>ms</span>
            </div>
          </div>

          <div class="toggle-row" data-toggle-down-up>
            <div class="toggle-left">
              <span class="toggle-pill ${meta.showDownUp ? 'on' : ''}"></span>
              <span>Show Key Down / Up</span>
            </div>
          </div>
        </div>
      </div>

      <div class="ghub-timeline-stage" data-rec-surface data-macro-drop>
        ${selSet.size > 0 ? `
          <div class="ghub-sel-bar">
            <span class="mono" data-style="color:var(--a); font-weight:700;">${selSet.size} selected</span>
            <button class="icon-del-btn sm" data-del-selected-steps title="Delete selected steps">${ICONS.trash.replace(/width="16" height="16"/g, 'width="13" height="13"')}</button>
            <button class="mini-btn" data-clear-step-sel data-style="padding:3px 8px;">Clear</button>
          </div>
        ` : ''}
        <div class="ghub-timeline-flow">
          ${timelineItems}

          ${ms.recording ? `
            <button class="ghub-menu-pill gp-rec recording" data-toggle-rec>
              <span class="pill-ico" data-style="background:#ffffff; color:#e11d48;">
                <svg width="10" height="10" viewBox="0 0 10 10" fill="currentColor"><rect x="1" y="1" width="8" height="8" rx="1.5"/></svg>
              </span>
              <span>Stop Recording (Press keys or click here)</span>
            </button>
          ` : `
            <div class="ghub-add-wrap">
              <button class="ghub-plus-btn" data-toggle-add-menu title="${ms.addMenuOpen ? 'Close' : 'Add action'}">
                ${ms.addMenuOpen
                  ? '<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"><path d="M18 6 6 18M6 6l12 12"/></svg>'
                  : '<svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"><path d="M12 5v14M5 12h14"/></svg>'}
              </button>
              ${ms.addMenuOpen ? `
                <div class="ghub-add-menu">
                  <button class="ghub-menu-pill gp-rec" data-toggle-rec>
                    <span class="pill-ico" data-style="background:#ff1e4d; box-shadow:inset 0 0 0 1.8px #ffffff;"></span>
                    <span>Record Keystrokes</span>
                  </button>
                  <button class="ghub-menu-pill gp-text" data-add-step="text">
                    <span class="pill-ico" data-style="background:#f5c518; color:#181207; font-family:Georgia,serif; font-size:13px; font-weight:800;">T</span>
                    <span>Text &amp; Emojis</span>
                  </button>
                  <button class="ghub-menu-pill gp-delay" data-add-step="delay">
                    <span class="pill-ico" data-style="background:#aeb6cc; color:#181c26;">
                      <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round"><path d="M5 2h14M5 22h14M6 2v4a6 6 0 0 0 6 6 6 6 0 0 0 6-6V2M6 22v-4a6 6 0 0 1 6-6 6 6 0 0 1 6 6v4"/></svg>
                    </span>
                    <span>Delay</span>
                  </button>
                </div>
              ` : ''}
            </div>
          `}
        </div>
      </div>

      <div class="ghub-macro-foot">
        ${!ms.isNew ? (ms.confirmDelete ? `
          <button class="mini-btn" data-confirm-delete-macro="${m.id}" data-style="position:absolute; left:0; background:#dc2626; color:#ffffff; padding:8px 14px; border-radius:99px; font-weight:700;">
            Delete?
          </button>
        ` : `
          <button class="icon-del-btn" data-arm-delete-macro title="Delete macro (Delete)" data-style="position:absolute; left:0;">
            ${ICONS.trash}
          </button>
        `) : ''}
        <button class="ghub-foot-btn ghub-foot-reset" data-cancel-macro>Cancel</button>
        <button class="ghub-foot-btn ghub-foot-save" data-save-macro>Save</button>
        ${(() => {
          // The mouse keeps each macro in one 256-byte memory slot, so length is capped.
          const max = maxMacroSteps(m.mode);
          const n = m.steps.length;
          const level = n > max ? 'over' : n >= max - 12 ? 'near' : '';
          const note = n > max ? `Too long to save: remove ${n - max} step${n - max === 1 ? '' : 's'}`
            : level ? `${max - n} step${max - n === 1 ? '' : 's'} left` : '';
          return `<div class="macro-len ${level}" title="Each key press and release, mouse click and delay is one step. A macro holds at most ${max}.">
            <span class="mono">${n} / ${max} steps</span>${note ? `<span>${note}</span>` : ''}
          </div>`;
        })()}
      </div>
    </div>`;
}

function renderButtonsMain() {
  const s = state;
  if (s.macroStudio) return renderMacroStudio();

  const leftSlots = [0, 7, 6, 5, 4, 3];
  const rightSlots = [1, 2, 10, 9, 8];
  const dragging = Boolean(s.dragPayload);
  const hasSel = s.selectedSlot !== null;
  const selShort = hasSel ? SLOT_META[s.selectedSlot].short : '';
  const isDisabled = hasSel && s.settings.buttons[s.selectedSlot]?.kind === 'disabled';
  const canUndoReset = Boolean(hasSel && s.undo.reset && s.undo.reset.slot === s.selectedSlot);
  const hasChanges = s.settings && s.initialSettings && !equal(s.settings, s.initialSettings);

  const slotCard = idx => {
    const meta = SLOT_META[idx];
    const b = s.settings.buttons[idx];
    const lbl = bindingLabel(b, s.macros);
    const isSel = s.selectedSlot === idx;
    const isHov = s.hoverSlot === idx;
    const isOver = s.dropSlot === idx;
    const isDis = b.kind === 'disabled';
    return `
      <div class="slot-card ${isSel ? 'selected' : ''} ${isDis ? 'is-disabled' : ''} ${isHov ? 'hovered' : ''} ${dragging ? 'drag-ready' : ''} ${isOver ? 'drop-over' : ''} ${idx === 5 ? 'side-start' : ''}"
           draggable="true" data-drag-slot="${idx}" data-slot="${idx}" data-drop-slot="${idx}" data-hover-slot="${idx}">
        <div class="slot-card-top">
          <span class="slot-name">${esc(meta.slot)}</span>
          <span class="mono" data-style="font-size:10px; color:var(--t3);">${meta.side === 'side' ? 'SIDE' : 'TOP'}</span>
        </div>
        <div class="slot-action ${isDis ? 'disabled-act' : ''}">${esc(isDis ? 'Disabled' : lbl)}</div>
      </div>`;
  };

  return `
    <div class="stage-wrap">
      <div class="page-head">
        <h2 class="page-title">Buttons</h2>
        <div data-style="display:flex; align-items:center; gap:7px;">
          ${canUndoReset
            ? `<button class="mini-btn undo" data-undo="reset">↶ Undo</button>`
            : `<button class="mini-btn" data-reset-slot="${hasSel ? s.selectedSlot : ''}" ${hasSel ? '' : 'disabled'}>Reset${hasSel ? ' ' + esc(selShort) : ''}</button>`}
          ${isDisabled
            ? `<button class="mini-btn accent" data-enable-slot="${s.selectedSlot}">Enable</button>`
            : `<button class="mini-btn danger" data-disable-slot="${hasSel ? s.selectedSlot : ''}" ${hasSel ? '' : 'disabled'}>Disable</button>`}
          <span class="hdr-divider"></span>
          <button class="mini-btn mono" data-global-undo ${s.history.length ? '' : 'disabled'} title="Undo (Ctrl+Z)" data-style="min-width:44px; text-align:center;">↶${s.history.length ? ' ' + s.history.length : ''}</button>
          <button class="mini-btn mono" data-global-redo ${s.future.length ? '' : 'disabled'} title="Redo (Ctrl+Y)" data-style="min-width:44px; text-align:center;">↷${s.future.length ? ' ' + s.future.length : ''}</button>
          <button class="mini-btn danger" data-global-revert ${hasChanges ? '' : 'disabled'} title="Revert all changes">Revert All</button>
        </div>
      </div>

      <div class="studio-grid" id="studio-grid">
        <svg class="connector-layer" id="connector-layer"></svg>
        <div class="btn-col">${leftSlots.map(slotCard).join('')}</div>
        <div>${studioMouseSvg()}</div>
        <div class="btn-col">${rightSlots.map(slotCard).join('')}</div>
      </div>
    </div>`;
}

function renderDpiMain() {
  const s = state;
  const st = s.settings;
  const curDpi = st.dpiStages[s.selectedStage] ?? st.dpiStages[0] ?? '';
  const canUndoRemove = Boolean(s.undo.dpiRemove);
  return `
    <div data-style="display:flex; flex-direction:column; gap:16px; height:100%;">
      <div class="page-head"><h2 class="page-title">Sensitivity (DPI)</h2></div>

      <div class="surf dpi-card">
        <div data-style="display:flex; align-items:center; justify-content:space-between; gap:10px;">
          <div data-style="display:flex; align-items:center; gap:12px;">
            <span data-style="font-size:var(--fs-label); font-weight:700; text-transform:uppercase; letter-spacing:0.06em; color:var(--t3);">DPI Speeds</span>
            <button class="mini-btn" data-add-stage ${st.dpiStages.length >= 5 ? 'disabled' : ''}>+ Add</button>
          </div>
          <div data-style="display:flex; align-items:center; gap:16px; font-size:var(--fs-control); color:var(--t2);">
            <span data-style="display:inline-flex; align-items:center; gap:6px;"><i data-style="width:9px; height:9px; border-radius:99px; background:var(--a); display:inline-block;"></i> Default</span>
            <span data-style="display:inline-flex; align-items:center; gap:6px;"><i data-style="width:9px; height:9px; border-radius:2px; transform:rotate(45deg); background:var(--shift); display:inline-block;"></i> DPI Shift</span>
          </div>
        </div>

        <div class="track-wrap" data-track>
          <div class="track-line"></div>
          ${st.dpiStages.map((v, i) => {
            const sel = i === s.selectedStage, isDef = i === st.defaultStage, isShift = i === st.shiftStage;
            return `
              <button class="dpi-pin" data-stage="${i}" data-style="left:${dpiPct(v)}%; z-index:${sel ? 10 : 2};">
                <span class="dpi-pin-val mono" data-style="color:${sel ? 'var(--a)' : 'var(--t2)'}; text-decoration:${isDef ? 'underline' : 'none'}; text-underline-offset:3px;">${v}</span>
                <span class="dpi-pin-dot" data-style="background:${isDef ? 'var(--a)' : isShift ? 'var(--shift)' : 'var(--t1)'}; border-radius:${isShift ? '3px' : '99px'}; transform:${isShift ? 'rotate(45deg)' : 'none'} ${sel ? 'scale(1.22)' : ''}; box-shadow:${sel ? '0 0 0 5px var(--a-soft)' : 'none'};"></span>
              </button>`;
          }).join('')}
        </div>

        <div class="dpi-ticks mono">
          ${[100,400,800,1600,3200,6400,12800,25600].map((t, idx, arr) => `
            <span class="dpi-tick" data-style="left:${dpiPct(t)}%; transform:${idx === 0 ? 'none' : idx === arr.length - 1 ? 'translateX(-100%)' : 'translateX(-50%)'};">${t >= 1000 ? (t / 1000) + 'k' : t}</span>
          `).join('')}
        </div>

        <div class="dpi-controls">
          <div class="nudge-group" data-wheel-dpi>
            <button class="nudge-btn mono" data-nudge="-50">−50</button>
            <div data-style="padding:0 10px; display:flex; align-items:baseline; gap:4px;">
              <input type="number" class="dpi-direct-input mono" data-dpi-input min="100" max="25600" step="50" value="${curDpi}" title="Type exact DPI or scroll wheel" />
              <span class="mono" data-style="font-size:var(--fs-label); color:var(--t3);">DPI</span>
            </div>
            <button class="nudge-btn mono" data-nudge="50">+50</button>
          </div>

          <div data-style="display:flex; align-items:center; gap:8px;">
            <button class="mini-btn" data-set-def data-style="background:${s.selectedStage === st.defaultStage ? 'var(--a)' : 'var(--bg-canvas)'}; color:${s.selectedStage === st.defaultStage ? 'var(--a-fg)' : 'var(--t2)'};">Default</button>
            <button class="mini-btn" data-set-shift data-style="background:${s.selectedStage === st.shiftStage ? 'var(--shift)' : 'var(--bg-canvas)'}; color:${s.selectedStage === st.shiftStage ? '#181207' : 'var(--t2)'};">DPI Shift</button>
            ${canUndoRemove
              ? `<button class="mini-btn undo" data-undo="dpiRemove">↶ Undo</button>`
              : `<button class="icon-del-btn" data-del-stage ${st.dpiStages.length < 2 ? 'disabled' : ''} title="Remove DPI stage" data-style="width:32px; height:32px;">${ICONS.trash.replace(/width="16" height="16"/g, 'width="14" height="14"')}</button>`}
          </div>
        </div>
      </div>

      <div class="surf" data-style="border-radius:16px; padding:16px 24px; display:flex; align-items:center; justify-content:space-between; gap:12px;">
        <span data-style="font-size:var(--fs-section); font-weight:600;">Report Rate</span>
        <div data-style="display:inline-flex; gap:4px; padding:4px; border-radius:11px; background:var(--bg-canvas);">
          ${RATES.map(hz => `
            <button data-rate="${hz}" class="mono" data-style="padding:7px 14px; border-radius:8px; font-size:var(--fs-control); font-weight:600; background:${st.reportRateHz === hz ? 'var(--a)' : 'transparent'}; color:${st.reportRateHz === hz ? 'var(--a-fg)' : 'var(--t2)'};">${hz} Hz</button>
          `).join('')}
        </div>
      </div>
    </div>`;
}

function zoneColorHex(z) {
  return z.color ? rgbToHex(z.color) : '#5B9BF8';
}
function lightingMouseSvg() {
  const z0 = state.settings.lighting[0], z1 = state.settings.lighting[1];
  const ledAttr = (z, idx) => {
    const op = (z.kind === 'breathing' || z.kind === 'cycle') ? Math.max(0.15, (z.brightness ?? 100) / 100) : 1;
    const col = zoneColorHex(z);
    if (z.kind === 'off') return `fill="#252830" data-zone="${idx}" data-style="cursor:pointer;"`;
    if (z.kind === 'fixed') return `fill="${col}" fill-opacity="${op}" data-zone="${idx}" data-style="cursor:pointer;"`;
    if (z.kind === 'breathing') return `fill="${col}" data-zone="${idx}" class="led-breath" data-style="cursor:pointer; --dur:${(z.periodMs || 4000) / 1000}s; --max-op:${op}"`;
    return `fill="#5b9bf8" data-zone="${idx}" class="led-cycle" data-style="cursor:pointer; --dur:${(z.periodMs || 8000) / 1000}s; --max-op:${op}"`;
  };
  return `
  <svg viewBox="0 0 210 310" data-light-preview data-style="width:185px; height:auto;" fill="none">
    <path d="M105 18 C73 18 54 36 50 68 L44 132 C38 142 29 156 29 173 C29 194 40 205 46 218 L50 245 C56 284 77 302 106 302 C138 302 158 282 164 242 L166 160 C166 108 164 72 158 46 C152 26 132 18 105 18 Z"
          fill="#191b20" stroke="rgba(255,255,255,0.16)" stroke-width="1.5"/>
    <path d="M102 21 C78 21 62 36 56 64 L53 122 L99 122 L99 21 Z" fill="#23262d" stroke="rgba(255,255,255,0.14)" stroke-width="1.2"/>
    <path d="M108 21 C132 21 150 36 155 64 L158 122 L111 122 L111 21 Z" fill="#23262d" stroke="rgba(255,255,255,0.14)" stroke-width="1.2"/>
    <rect x="97" y="42" width="16" height="44" rx="6" fill="#2b2f39" stroke="rgba(255,255,255,0.18)" stroke-width="1.2"/>
    <g>
      <path d="M62 142 L74 137 L75 141 L63 146 Z" ${ledAttr(z1, 1)}/>
      <path d="M61 151 L73 146 L74 150 L62 155 Z" ${ledAttr(z1, 1)}/>
      <path d="M60 160 L72 155 L73 159 L61 164 Z" ${ledAttr(z1, 1)}/>
    </g>
    <circle cx="106" cy="244" r="16" ${ledAttr(z0, 0)}/>
  </svg>`;
}

function renderLightingMain() {
  const s = state;
  const z = s.settings.lighting[s.selectedZone];
  const hex = zoneColorHex(z);
  const hasColor = z.kind === 'fixed' || z.kind === 'breathing';
  const hasRate = z.kind === 'breathing' || z.kind === 'cycle';
  const hasBright = z.kind === 'breathing' || z.kind === 'cycle'; // Fixed has no brightness byte
  const bright = z.brightness ?? 100;
  const rate = z.periodMs ?? 5000;
  const canUndoSync = Boolean(s.undo.syncZones);
  return `
    <div data-style="display:flex; flex-direction:column; gap:16px; height:100%; min-height:0;">
      <div class="page-head"><h2 class="page-title">Lighting</h2></div>
      <div data-style="display:grid; grid-template-columns:5fr 7fr; gap:16px; flex:1; min-height:0;">
        <div class="surf" data-style="border-radius:16px; padding:20px; display:flex; flex-direction:column; align-items:center; justify-content:center; gap:16px;">
          ${lightingMouseSvg()}
          <div data-style="display:flex; gap:8px;">
            ${[0, 1].map(i => {
              const zn = s.settings.lighting[i];
              return `
                <button data-zone="${i}" data-style="padding:7px 12px; border-radius:9px; font-size:var(--fs-control); font-weight:600; display:inline-flex; align-items:center; gap:8px; background:${i === s.selectedZone ? 'var(--bg-elev)' : 'var(--bg-canvas)'}; color:${i === s.selectedZone ? 'var(--t1)' : 'var(--t3)'};">
                  <span data-style="width:9px; height:9px; border-radius:99px; background:${zn.kind === 'off' ? '#323640' : zoneColorHex(zn)};"></span>
                  <span>Zone ${i + 1}</span>
                </button>`;
            }).join('')}
          </div>
        </div>

        <div class="surf" data-style="border-radius:16px; padding:22px; display:flex; flex-direction:column; justify-content:space-between;">
          <div data-style="display:flex; flex-direction:column; gap:20px;">
            <div data-style="display:grid; grid-template-columns:1fr 1fr; gap:4px; padding:4px; border-radius:11px; background:var(--bg-canvas);">
              ${[0, 1].map(i => `
                <button data-zone="${i}" data-style="padding:8px 0; border-radius:8px; font-size:var(--fs-control); font-weight:600; background:${i === s.selectedZone ? 'var(--a)' : 'transparent'}; color:${i === s.selectedZone ? 'var(--a-fg)' : 'var(--t2)'};">Zone ${i + 1}</button>
              `).join('')}
            </div>

            <div data-style="display:flex; flex-direction:column; gap:8px;">
              <span data-style="font-size:var(--fs-label); font-weight:700; text-transform:uppercase; letter-spacing:0.06em; color:var(--t3);">Effect</span>
              <div data-style="display:grid; grid-template-columns:repeat(4,1fr); gap:4px; padding:4px; border-radius:11px; background:var(--bg-canvas);">
                ${[['off','Off'],['fixed','Fixed'],['breathing','Breathing'],['cycle','Cycle']].map(([id, lbl]) => `
                  <button data-effect="${id}" data-style="padding:8px 0; border-radius:8px; font-size:var(--fs-control); font-weight:600; background:${z.kind === id ? 'var(--a)' : 'transparent'}; color:${z.kind === id ? 'var(--a-fg)' : 'var(--t2)'};">${lbl}</button>
                `).join('')}
              </div>
            </div>

            <div data-style="display:flex; flex-direction:column; gap:10px; opacity:${hasColor ? 1 : 0.45}; transition:opacity 140ms;">
              <div data-style="display:flex; justify-content:space-between;"><span data-style="font-size:var(--fs-label); font-weight:700; text-transform:uppercase; letter-spacing:0.06em; color:var(--t3);">Colour</span><span class="mono" data-style="font-size:var(--fs-control); color:var(--t2);">${z.kind === 'cycle' ? 'Rainbow Cycle' : z.kind === 'off' ? 'Off' : hex}</span></div>
              <div data-style="display:flex; gap:10px; flex-wrap:wrap; align-items:center;">
                ${LIGHT_SWATCHES.map(c => `<button data-lcolor="${c}" data-style="width:28px; height:28px; border-radius:99px; background:${c}; outline:${hasColor && hex === c.toUpperCase() ? '2px solid var(--a)' : 'none'}; outline-offset:2px;"></button>`).join('')}
                <label title="Custom colour" data-style="width:28px; height:28px; border-radius:99px; background:conic-gradient(#ef4444, #eab308, #22c55e, #3b82f6, #a855f7, #ef4444); display:inline-flex; align-items:center; justify-content:center; cursor:pointer; position:relative; overflow:hidden;">
                  <input type="color" data-lcolor-custom value="${hex}" data-style="opacity:0; position:absolute; inset:0; width:100%; height:100%; cursor:pointer;" />
                </label>
              </div>
            </div>

            <div data-style="display:flex; flex-direction:column; gap:16px;">
              <div data-style="display:flex; flex-direction:column; gap:6px; opacity:${hasBright ? 1 : 0.4}; transition:opacity 140ms;">
                <div data-style="display:flex; justify-content:space-between;"><span data-style="font-size:var(--fs-label); font-weight:700; text-transform:uppercase; letter-spacing:0.06em; color:var(--t3);">Effect Brightness</span><span class="mono" data-style="font-size:var(--fs-control); font-weight:600;">${hasBright ? bright + '%' : '—'}</span></div>
                <input type="range" data-lbright min="1" max="100" step="1" value="${bright}" ${hasBright ? '' : 'disabled'} />
              </div>
              <div data-style="display:flex; flex-direction:column; gap:6px; opacity:${hasRate ? 1 : 0.4}; transition:opacity 140ms;">
                <div data-style="display:flex; justify-content:space-between;"><span data-style="font-size:var(--fs-label); font-weight:700; text-transform:uppercase; letter-spacing:0.06em; color:var(--t3);">Effect Rate</span><span class="mono" data-style="font-size:var(--fs-control); font-weight:600;">${hasRate ? rate + ' ms' : '—'}</span></div>
                <input type="range" data-lrate min="1000" max="20000" step="1000" value="${rate}" ${hasRate ? '' : 'disabled'} />
              </div>
            </div>
          </div>

          ${canUndoSync
            ? `<button data-undo="syncZones" class="mini-btn undo" data-style="width:100%; padding:10px; text-transform:uppercase; letter-spacing:0.06em;">↶ Undo Sync</button>`
            : `<button data-sync-zones class="mini-btn" data-style="width:100%; padding:10px; text-transform:uppercase; letter-spacing:0.06em;">Sync Lighting Zones</button>`}
        </div>
      </div>
    </div>`;
}

function renderSettingsMain() {
  const s = state;
  const curAccentHex = resolveAccent().c.toUpperCase();
  const unifiedBackups = [
    ...s.backups.map(b => ({ kind: 'profile', label: profileName(b.address), savedAt: b.savedAt, file: b.file, address: b.address })),
    ...s.macroBackups.map(b => ({ kind: 'macro', label: `Macro: ${b.name || `Slot ${b.sector}`}`, savedAt: b.savedAt, file: b.file })),
  ].sort((a, b) => (b.savedAt || 0) - (a.savedAt || 0));
  const latestForActive = s.backups.find(b => b.address === s.address && !b.file.startsWith('legacy-'));

  const sw = s.software || { enabled: false, armed: false, lastError: null, supported: false };
  const swStatusText = sw.lastError
    ? sw.lastError
    : sw.enabled && sw.armed
      ? 'Controlling the mouse'
      : sw.enabled
        ? 'Waiting for the mouse…'
        : '';

  return `
    <div data-style="display:flex; flex-direction:column; gap:14px; height:100%; overflow-y:auto; padding-right:4px;">
      <div class="page-head"><h2 class="page-title">Settings</h2></div>

      ${sw.supported ? `
        <div class="surf" data-style="border-radius:16px; padding:16px 20px; display:flex; flex-direction:column; gap:14px;">
          <div data-style="display:flex; align-items:center; justify-content:space-between; gap:12px;">
            <div>
              <div data-style="font-size:var(--fs-section); font-weight:600;">Software mode (the app controls the mouse while it runs)</div>
              ${swStatusText ? `<div data-style="font-size:var(--fs-label); color:${sw.lastError ? '#f87171' : sw.armed ? '#45cf94' : 'var(--t3)'}; margin-top:3px;">${esc(swStatusText)}</div>` : ''}
            </div>
            <button data-toggle-software class="toggle-pill ${sw.enabled ? 'on' : ''}" title="Toggle software mode"></button>
          </div>
          <div data-style="display:flex; align-items:center; justify-content:space-between; gap:12px; padding-top:12px; border-top:1px solid rgba(255,255,255,0.06);">
            <span data-style="font-size:var(--fs-body); font-weight:500; color:var(--t2);">Start with Windows (hidden in the tray)</span>
            <button data-toggle-autostart class="toggle-pill ${s.autostart ? 'on' : ''}" title="Toggle Start with Windows"></button>
          </div>
        </div>
      ` : ''}

      ${sw.enabled ? `
        <div class="surf" data-style="border-radius:16px; padding:16px 20px; display:flex; align-items:center; justify-content:space-between; gap:12px;">
          <span data-style="font-size:var(--fs-section); font-weight:600;">Profiles</span>
          <div data-style="display:inline-flex; gap:4px; padding:4px; border-radius:10px; background:var(--bg-canvas);">
            ${[1, 2, 3, 4, 5].map(n => `
              <button data-profile-count="${n}" class="mono" data-style="padding:5px 12px; border-radius:7px; font-size:var(--fs-control); font-weight:600; background:${s.writableSlots.length === n ? 'var(--a)' : 'transparent'}; color:${s.writableSlots.length === n ? 'var(--a-fg)' : 'var(--t2)'};">${n}</button>
            `).join('')}
          </div>
        </div>
      ` : ''}

      ${s.writableSlots.length > 1 ? `
        <div class="surf" data-style="border-radius:16px; padding:16px 20px; display:flex; flex-wrap:wrap; align-items:center; justify-content:space-between; gap:12px;">
          <span data-style="font-size:var(--fs-section); font-weight:600;">Duplicate Profile</span>
          <div data-style="display:flex; align-items:center; gap:10px; flex-wrap:wrap;">
            <div data-style="display:inline-flex; gap:4px; padding:4px; border-radius:10px; background:var(--bg-canvas);">
              ${s.writableSlots.map((addr, i) => `
                <button data-copy-from-btn="${addr}" class="mono" data-style="padding:5px 10px; border-radius:7px; font-size:var(--fs-control); font-weight:600; background:${s.copyFrom === addr ? 'var(--a)' : 'transparent'}; color:${s.copyFrom === addr ? 'var(--a-fg)' : 'var(--t2)'};">P${i + 1}</button>
              `).join('')}
            </div>
            <span data-style="color:var(--t3); font-weight:700;">→</span>
            <div data-style="display:inline-flex; gap:4px; padding:4px; border-radius:10px; background:var(--bg-canvas);">
              ${s.writableSlots.map((addr, i) => `
                <button data-copy-to-btn="${addr}" class="mono" data-style="padding:5px 10px; border-radius:7px; font-size:var(--fs-control); font-weight:600; background:${s.copyTo === addr ? 'var(--a)' : 'transparent'}; color:${s.copyTo === addr ? 'var(--a-fg)' : 'var(--t2)'};">P${i + 1}</button>
              `).join('')}
            </div>
            <button data-do-copy-profile class="mini-btn accent" ${s.copyFrom === s.copyTo ? 'disabled' : ''}>Copy</button>
          </div>
        </div>
      ` : ''}

      <div class="surf" data-style="border-radius:16px; padding:16px 20px; display:flex; align-items:center; justify-content:space-between; gap:12px;">
        <span data-style="font-size:var(--fs-section); font-weight:600;">Accent Colour</span>
        <div data-style="display:flex; align-items:center; gap:10px;">
          ${ACCENTS.map(x => `<button data-accent="${x.id}" title="${x.name}" data-style="width:24px; height:24px; border-radius:99px; background:${x.c}; outline:${s.accent === x.id ? '2px solid #f0f1f5' : 'none'}; outline-offset:2px;"></button>`).join('')}
          <label title="Custom colour" data-style="width:24px; height:24px; border-radius:99px; background:conic-gradient(#ef4444, #eab308, #22c55e, #3b82f6, #a855f7, #ef4444); outline:${s.accent === 'custom' ? '2px solid #f0f1f5' : 'none'}; outline-offset:2px; cursor:pointer; position:relative; overflow:hidden; flex-shrink:0;">
            <input type="color" data-accent-custom value="${curAccentHex}" data-style="opacity:0; position:absolute; inset:0; width:100%; height:100%; cursor:pointer;" />
          </label>
          <input type="text" data-accent-hex maxlength="7" value="${curAccentHex}"
            class="mono" data-style="width:76px; padding:5px 8px; border-radius:8px; background:var(--bg-canvas); color:var(--t1); font-size:var(--fs-label); font-weight:600; text-align:center;" />
        </div>
      </div>

      <div class="surf" data-style="border-radius:16px; padding:16px 20px; display:flex; flex-direction:column; gap:12px;">
        <div data-style="display:flex; align-items:center; justify-content:space-between;">
          <span data-style="font-size:var(--fs-section); font-weight:600;">Sound Effects</span>
          <button data-toggle-sound class="toggle-pill ${s.soundOn ? 'on' : ''}" title="Turn sound effects on or off"></button>
        </div>
        <div data-style="display:flex; align-items:center; gap:12px; opacity:${s.soundOn ? 1 : 0.4};">
          <span data-style="font-size:var(--fs-label); font-weight:700; text-transform:uppercase; letter-spacing:0.06em; color:var(--t3);">Volume</span>
          <input type="range" data-sound-vol min="0" max="100" step="5" value="${s.soundVol}" ${s.soundOn ? '' : 'disabled'} data-style="flex:1;" />
          <span class="mono" data-style="font-size:var(--fs-control); font-weight:600; width:42px; text-align:right;">${s.soundVol}%</span>
        </div>
        ${[['sfxHover', 'Hover sound', 'When the pointer moves over a button'], ['sfxClick', 'Click sound', 'When you click a button, tab or slider'], ['sfxBind', 'Change sound', 'When a binding or setting is applied']].map(([key, label, hint]) => `
          <div data-style="display:flex; align-items:center; justify-content:space-between; gap:12px; opacity:${s.soundOn ? 1 : 0.4};">
            <div data-style="display:flex; flex-direction:column; gap:2px;">
              <span data-style="font-size:var(--fs-control); font-weight:600;">${label}</span>
              <span data-style="font-size:var(--fs-label); color:var(--t3);">${hint}</span>
            </div>
            <button data-toggle-sfx="${key}" class="toggle-pill ${s[key] ? 'on' : ''}" title="Turn the ${label.toLowerCase()} on or off" ${s.soundOn ? '' : 'disabled'}></button>
          </div>`).join('')}
      </div>

      <div class="surf" data-style="border-radius:16px; padding:16px 20px; display:flex; align-items:center; justify-content:space-between;">
        <span data-style="font-size:var(--fs-section); font-weight:600;">Device Connection</span>
        <button data-refresh class="mini-btn" data-style="padding:7px 14px;">Refresh Mouse</button>
      </div>

      <div class="surf" data-style="border-radius:16px; padding:18px 20px; display:flex; flex-direction:column; gap:10px;">
        <div data-style="display:flex; align-items:center; justify-content:space-between; gap:10px;">
          <div>
            <div data-style="font-size:var(--fs-section); font-weight:600;">Restore Points</div>
            <div data-style="font-size:var(--fs-label); color:var(--t3); margin-top:2px;">${s.loadedSoftware ? 'Saved before restores and up to once every five minutes while editing each profile.' : 'Saved before writes to your mouse.'}</div>
          </div>
          <div data-style="display:flex; align-items:center; gap:8px;">
            <button data-backup-all class="mini-btn">Back up all profiles</button>
            ${latestForActive ? `<button data-restore-backup="${esc(latestForActive.file)}" class="mini-btn accent">Restore Previous</button>` : ''}
          </div>
        </div>
        ${unifiedBackups.length === 0 ? `<div data-style="font-size:var(--fs-control); color:var(--t3);">No restore points yet.</div>` : unifiedBackups.map(bk => `
          <div data-style="padding:10px 14px; border-radius:11px; background:var(--bg-canvas); display:flex; align-items:center; justify-content:space-between;">
            <div data-style="display:flex; align-items:center; gap:10px;">
              <span data-style="font-size:var(--fs-control); font-weight:600;">${esc(bk.label)}${bk.file.startsWith('legacy-') ? ' · Unknown mode' : ''}</span>
              <span class="mono" data-style="font-size:var(--fs-label); color:var(--t3);">${formatRelativeWhen(bk.savedAt)}</span>
            </div>
            <button ${bk.kind === 'profile' ? `data-restore-backup="${esc(bk.file)}"` : `data-restore-macro-backup="${esc(bk.file)}"`} class="mini-btn">${bk.file.startsWith('legacy-') ? 'Import' : 'Restore'}</button>
          </div>`).join('')}
      </div>

      <div class="surf" data-style="border-radius:16px; padding:18px 20px; display:flex; flex-direction:column; gap:10px;">
        <div data-style="display:flex; align-items:center; justify-content:space-between;">
          <span data-style="font-size:var(--fs-section); font-weight:600;">Raw Profile Sector</span>
          <button data-toggle-raw class="mini-btn">${s.showRaw ? 'Hide' : 'Show'}</button>
        </div>
        ${s.showRaw ? `<pre class="mono" data-style="font-size:11px; line-height:1.7; color:var(--t2); background:var(--bg-canvas); padding:14px; border-radius:11px; overflow-x:auto; margin:0;">${esc(formatRawHex(s.raw))}</pre>` : ''}
      </div>
    </div>`;
}

function applyAccent() {
  const a = resolveAccent();
  const r = document.documentElement.style;
  r.setProperty('--a', a.c);
  r.setProperty('--a-fg', a.fg);
  r.setProperty('--a-soft', a.soft);
  r.setProperty('--a-ring', a.ring);
}

// The desktop app's CSP (style-src 'self') drops inline style="" attributes, so templates
// write data-style="" and it is applied here through the CSSOM, which CSP allows.
function applyInlineStyles(root) {
  if (root.dataset?.style !== undefined) root.style.cssText = root.dataset.style;
  root.querySelectorAll('[data-style]').forEach(el => { el.style.cssText = el.dataset.style; });
}

// While a slider is dragged or a colour picker is open, a full render would replace that
// control and end the drag; renders asked for meanwhile run when it is let go.
let holdRenderFor = null;
let renderHeld = false;
let historyPushedForInput = false;
function releaseRenderHold() {
  const was = holdRenderFor;
  holdRenderFor = null;
  historyPushedForInput = false;
  const wasHeld = renderHeld;
  renderHeld = false;
  if (was?.matches?.('[data-lcolor-custom]') && state.settings && state.base && !equal(state.settings, state.base)) {
    scheduleAutoSave();
  } else if (wasHeld) {
    render();
  }
}

function render() {
  if (holdRenderFor && document.contains(holdRenderFor)) { renderHeld = true; return; }
  holdRenderFor = null;
  applyAccent();

  const s = state;
  let mainHtml = '';
  if (s.loading) {
    mainHtml = `<div class="empty-stage"><div data-style="font-size:var(--fs-section); color:var(--t2);">Connecting to mouse…</div></div>`;
  } else if (s.tab === 'settings') {
    mainHtml = renderSettingsMain();
  } else if (!s.connected || !s.settings) {
    mainHtml = `
      <div class="empty-stage">
        <h2 class="page-title">G502 HERO not connected</h2>
        <div data-style="font-size:var(--fs-body); color:var(--t3); max-width:420px;">${esc(s.errorText || 'Plug in your mouse over USB and close Logitech G Hub.')}</div>
        <button data-refresh class="mini-btn accent" data-style="padding:9px 18px;">Refresh Mouse</button>
      </div>`;
  } else if (s.tab === 'dpi') {
    mainHtml = renderDpiMain();
  } else if (s.tab === 'buttons') {
    mainHtml = renderButtonsMain();
  } else if (s.tab === 'lighting') {
    mainHtml = renderLightingMain();
  } else {
    mainHtml = renderSettingsMain();
  }

  const hostBanner = s.connected && s.info?.mode === 'host'
    ? `<div class="banner"><span>G Hub is controlling the mouse, so onboard profiles are inactive.</span><button data-use-onboard class="mini-btn accent">Use Onboard Memory</button></div>`
    : '';

  const mount = document.getElementById('mount');
  mount.innerHTML = `
    <div class="titlebar" data-tauri-drag-region>
      <div class="titlebar-brand">
        <svg width="16" height="16" viewBox="0 0 256 256" aria-hidden="true">
          <!-- Same drawing as the app icon (assets/icon.svg) -->
          <path d="M128 8L174 12Q205 18 209 56L216 118L227 150L216 192Q203 244 128 248Q53 244 40 192L29 150L40 118L47 56Q51 18 82 12Z" fill="#f3f5f9" stroke="#1c1f27" stroke-width="12" stroke-linejoin="round"/>
          <rect x="115" y="40" width="26" height="52" rx="11" fill="#1c1f27"/>
        </svg>
        <span>Mouse Settings</span>
      </div>
      <div class="titlebar-controls">
        <button class="titlebar-btn" data-win-min title="Minimize" aria-label="Minimize">
          <svg width="10" height="10" viewBox="0 0 10 10" fill="none"><path d="M1 5h8" stroke="currentColor" stroke-width="1.2"/></svg>
        </button>
        <button class="titlebar-btn" data-win-max title="Maximize" aria-label="Maximize">
          <svg width="10" height="10" viewBox="0 0 10 10" fill="none"><rect x="1.5" y="1.5" width="7" height="7" rx="1" stroke="currentColor" stroke-width="1.2"/></svg>
        </button>
        <button class="titlebar-btn close" data-win-close title="${s.software?.enabled ? 'Hide to tray' : 'Close'}" aria-label="Close">
          <svg width="10" height="10" viewBox="0 0 10 10" fill="none"><path d="M2 2l6 6M8 2L2 8" stroke="currentColor" stroke-width="1.25" stroke-linecap="round"/></svg>
        </button>
      </div>
    </div>
    <div class="win">
      <aside class="sidebar">
        <div>
          <div class="device-card">
            <div class="device-row">
              <div class="device-name">
                <span class="status-dot ${s.loading ? 'wait' : s.connected ? '' : 'off'}"></span>
                <span>${esc(s.info?.name?.replace(' (sample)', '') || 'G502 HERO')}${isPreview ? ' · Sample' : ''}</span>
              </div>
            </div>
            ${s.connected ? `
              <div class="profile-seg" data-style="grid-template-columns:repeat(${s.writableSlots.length}, 1fr);">
                ${s.writableSlots.map((addr, idx) => `
                  <button class="profile-btn ${s.address === addr ? 'active' : ''}" data-profile="${addr}" title="Profile ${idx + 1} (Alt+${idx + 1})">
                    ${profileLabel(idx + 1, s.writableSlots.length)}
                  </button>
                `).join('')}
              </div>
            ` : ''}
          </div>

          <nav class="nav">
            ${[['dpi','Sensitivity'],['buttons','Buttons'],['lighting','Lighting']].map(([id, label]) => `
              <button class="nav-btn ${s.tab === id ? 'active' : ''}" data-tab="${id}" ${s.connected ? '' : 'disabled'}>
                <span class="nav-icon">${ICONS[id]}</span>
                <span>${label}</span>
              </button>`).join('')}
          </nav>
        </div>

        <div class="sidebar-foot">
          ${s.lostEdits.length ? `<div class="foot-status">
            <div class="foot-line">Unsaved · ${s.lostEdits[0].software ? 'Software' : 'Onboard'} P${s.lostEdits[0].address}</div>
            <div><button class="mini-btn accent" data-recover-edit>Recover</button>
            <button class="mini-btn" data-dismiss-lost-edit>Discard</button></div>
          </div>` : ''}
          ${s.connected ? `
            <div class="foot-status">
              ${s.info?.mode === 'software' ? `<div class="foot-line"><span class="foot-dot"></span>Mouse run by this app</div>` : ''}
              <div class="foot-line save-status" data-style="color:${s.saveState === 'error' ? '#f87171' : s.saveState === 'saving' ? 'var(--a)' : 'var(--t3)'};">${s.saveState === 'saving' ? 'Saving…' : s.saveState === 'error' ? "Couldn't save" : s.loadedSoftware && s.software?.lastError ? 'Saved · Check Settings' : 'All changes saved'}</div>
            </div>
          ` : ''}
          <button class="nav-btn ${s.tab === 'settings' ? 'active' : ''}" data-tab="settings">
            <span class="nav-icon">${ICONS.settings}</span>
            <span>Settings</span>
          </button>
        </div>
      </aside>

      ${s.connected && s.settings && s.tab === 'buttons' ? renderLeftLibrary() : ''}

      <main class="main">
        ${hostBanner}
        ${mainHtml}
        <div class="drop-toast ${s.toast ? 'show' : ''} ${s.toastUndo ? 'has-undo' : ''} ${s.toastErr ? 'err' : ''}">
          <span>${esc(s.toast)}</span>
          ${s.toastUndo ? `<button class="toast-undo-btn" data-toast-undo>Undo</button>` : ''}
        </div>
      </main>

      ${s.ctxMenu ? `
        <div class="ctx-menu" data-style="left:${s.ctxMenu.x}px; top:${s.ctxMenu.y}px;">
          ${s.ctxMenu.type === 'macro' ? `
            <button class="ctx-item" data-ctx-macro="edit">Edit Macro</button>
            <button class="ctx-item" data-ctx-macro="rename">Rename</button>
            <button class="ctx-item" data-ctx-macro="duplicate">Duplicate</button>
            <div class="ctx-sep"></div>
            <button class="ctx-item danger" data-ctx-macro="delete">Delete Macro</button>
          ` : s.ctxMenu.type === 'step' ? `
            <button class="ctx-item" data-ctx-step="copy">Copy</button>
            <button class="ctx-item" data-ctx-step="cut">Cut</button>
            <button class="ctx-item" data-ctx-step="duplicate">Duplicate</button>
            <div class="ctx-sep"></div>
            <button class="ctx-item danger" data-ctx-step="delete">Delete</button>
          ` : s.ctxMenu.type === 'dpi' ? `
            <button class="ctx-item" data-ctx-dpi="default">Set as Default</button>
            <button class="ctx-item" data-ctx-dpi="shift">Set as DPI Shift</button>
            <div class="ctx-sep"></div>
            <button class="ctx-item danger" data-ctx-dpi="remove" ${s.settings.dpiStages.length < 2 ? 'disabled' : ''}>Remove Stage</button>
          ` : s.ctxMenu.type === 'profile' ? `
            <button class="ctx-item" data-ctx-profile="switch">Switch to ${profileName(s.ctxMenu.addr)}</button>
            ${s.ctxMenu.addr !== s.address ? `<button class="ctx-item" data-ctx-profile="overwrite">Copy Current → ${profileName(s.ctxMenu.addr)}</button>` : ''}
          ` : s.ctxMenu.type === 'zone' ? `
            <button class="ctx-item" data-ctx-zone="sync">Sync to Other Zone</button>
            <button class="ctx-item danger" data-ctx-zone="off">Turn Off</button>
          ` : `
            <button class="ctx-item" data-ctx-action="copy"><span>Copy Bind</span><span class="mono" data-style="font-size:11px; color:var(--t3);">${esc(SLOT_META[s.ctxMenu.slot].short)}</span></button>
            <button class="ctx-item" data-ctx-action="paste" ${s.copiedBind ? '' : 'disabled'}><span>Paste Bind</span></button>
            <div class="ctx-sep"></div>
            <button class="ctx-item" data-ctx-action="reset">Reset to Default</button>
            ${s.settings.buttons[s.ctxMenu.slot].kind === 'disabled'
              ? `<button class="ctx-item" data-ctx-action="enable">Enable Button</button>`
              : `<button class="ctx-item danger" data-ctx-action="disable">Disable Button</button>`}
          `}
        </div>
      ` : ''}

      ${s.showShortcuts ? `
        <div class="shortcut-backdrop" data-close-shortcuts>
          <div class="shortcut-card">
            <div data-style="display:flex; align-items:center; justify-content:space-between;">
              <span data-style="font-size:var(--fs-section); font-weight:700;">Keyboard Shortcuts</span>
              <button class="mini-btn" data-close-shortcuts>Esc</button>
            </div>
            <div data-style="display:flex; flex-direction:column; gap:10px;">
              ${[
                ['Cycle Tabs', 'Ctrl + Tab / Ctrl + [ ]'],
                ['Switch Profile', 'Alt + 1 – 5'],
                ['Search Keys / System', 'Alt + D  or  Ctrl + K  or  /'],
                ['New Macro (Macros tab)', 'Ctrl + N'],
                ['Undo / Redo', 'Ctrl + Z  /  Ctrl + Y'],
                ['Nudge DPI (±50 / ±200)', '← / →  (hold Shift)'],
                ['Macro: Rename / Save', 'Ctrl + D (or F2)  /  Ctrl + S'],
                ['Macro: Select All / Copy / Cut / Paste', 'Ctrl + A / C / X / V'],
                ['Delete Selected / Disable Button', 'Delete'],
                ['Deselect / Close Overlay', 'Esc'],
              ].map(([lbl, keys]) => `
                <div class="shortcut-row">
                  <span>${lbl}</span>
                  <span class="kbd-chip mono">${keys}</span>
                </div>`).join('')}
            </div>
          </div>
        </div>
      ` : ''}
    </div>`;
  applyInlineStyles(mount);

  if (state.renamingMacro) focusRenameInput();
  requestAnimationFrame(() => {
    updateConnectors();
    if (state.macroStudio?.recording) {
      const stg = document.querySelector('.ghub-timeline-stage');
      if (stg) stg.scrollTop = stg.scrollHeight;
    }
  });
}

/* ---- Macro Studio Helpers ---- */
/** Drops hidden keyUp/mouseUp indices when Show Key Down / Up is off. */
function visibleOnly(indices) {
  const ms = state.macroStudio;
  if (!ms || ms.meta.showDownUp) return indices;
  return indices.filter(i => {
    const st = ms.draft.steps[i];
    return st && st.kind !== 'keyUp' && st.kind !== 'mouseUp';
  });
}
/** Step indices to act on: with Key Down / Up hidden, each visible step brings its hidden partner. */
function stepsToActOn(indices) {
  const ms = state.macroStudio;
  const out = new Set(indices);
  if (ms && !ms.meta.showDownUp) {
    for (const i of indices) {
      const j = partnerStep(ms.draft.steps, i);
      if (j >= 0) out.add(j);
    }
  }
  return [...out].sort((a, b) => a - b);
}
function deleteSteps(indices, verb = 'Deleted') {
  const ms = state.macroStudio;
  const m = ms.draft;
  const prev = clone(m.steps);
  const del = new Set(stepsToActOn(indices));
  const count = indices.length;
  m.steps = m.steps.filter((_, i) => !del.has(i));
  ms.selectedSteps = [];
  ms.lastSelectedStep = null;
  SFX.del();
  showToast(`${verb} ${count} step${count > 1 ? 's' : ''}`, { undoFn: () => { m.steps = prev; render(); } });
}
/** Closes Macro Studio; unsaved edits can be brought back from the toast. */
function closeMacroStudio() {
  const ms = state.macroStudio;
  if (!ms) return;
  if (ms.recording) stopRecording();
  const changed = ms.isNew ? ms.draft.steps.length > 0 : JSON.stringify({ draft: ms.draft, meta: ms.meta }) !== ms.fullSnapshot;
  state.macroStudio = null;
  if (changed) showToast('Discarded macro edits', { undoFn: () => { state.tab = 'buttons'; state.macroStudio = ms; render(); } });
}
/** Trims a name to the 32 UTF-8 bytes the mouse stores, without splitting a character. */
/* Renaming a macro in the list, without opening its editor */
let lastNameClick = { id: null, at: 0 };
function startRename(m) {
  state.renamingMacro = { id: m.id, value: m.name };
  render();
}
function focusRenameInput() {
  const el = document.querySelector('[data-rename-macro]');
  if (!el || document.activeElement === el) return;
  el.focus();
  // Select the whole name the first time; after a redraw, keep typing at the end.
  if (state.renamingMacro.started) el.setSelectionRange(el.value.length, el.value.length);
  else { el.select(); state.renamingMacro.started = true; }
}
async function finishRename(save) {
  const r = state.renamingMacro;
  if (!r) return;
  state.renamingMacro = null;
  const m = state.macros.find(x => x.id === r.id);
  const name = truncateUtf8((r.value || '').trim());
  if (!save || !m || !name || name === m.name) { render(); return; }
  try {
    await exclusive(async () => {
      const saved = await api.saveMacro({ ...clone(m), name }, state.modeSession);
      state.macros = await api.listMacros(state.modeSession);
      if (state.macroStudio?.draft?.id === saved.id) state.macroStudio.draft.name = saved.name;
      SFX.bind();
      showToast(`Renamed to "${saved.name}"`);
    });
  } catch (err) {
    showToast(err?.message || String(err), { err: true });
  }
  render();
}

function truncateUtf8(str, max = 32) {
  const enc = new TextEncoder();
  let out = '';
  for (const ch of str) {
    if (enc.encode(out + ch).length > max) break;
    out += ch;
  }
  return out;
}
// Characters "Insert text" can type: [usage, needs Shift] (US layout).
const SHIFTED = { '!': 'Digit1', '@': 'Digit2', '#': 'Digit3', $: 'Digit4', '%': 'Digit5', '^': 'Digit6', '&': 'Digit7', '*': 'Digit8', '(': 'Digit9', ')': 'Digit0',
  _: 'Minus', '+': 'Equal', '{': 'BracketLeft', '}': 'BracketRight', '|': 'Backslash', ':': 'Semicolon', '"': 'Quote', '<': 'Comma', '>': 'Period', '?': 'Slash', '~': 'Backquote' };
const PLAIN = { ' ': 'Space', '-': 'Minus', '=': 'Equal', '[': 'BracketLeft', ']': 'BracketRight', '\\': 'Backslash', ';': 'Semicolon', "'": 'Quote', ',': 'Comma', '.': 'Period', '/': 'Slash', '`': 'Backquote', '\n': 'Enter', '\t': 'Tab' };
function charToKey(ch) {
  if (/^[a-z]$/.test(ch)) return [KEY_USAGE[`Key${ch.toUpperCase()}`], false];
  if (/^[A-Z]$/.test(ch)) return [KEY_USAGE[`Key${ch}`], true];
  if (/^[0-9]$/.test(ch)) return [KEY_USAGE[`Digit${ch}`], false];
  if (PLAIN[ch]) return [KEY_USAGE[PLAIN[ch]], false];
  if (SHIFTED[ch]) return [KEY_USAGE[SHIFTED[ch]], true];
  return [undefined, false];
}
function openMacroEditor(m, isNew = false) {
  const draft = clone(m);
  const meta = clone(macroMetaFor(m.id ?? 'new'));
  state.macroStudio = {
    // The mode run it belongs to: saving after a mode switch must not write into the other mode.
    session: state.modeSession,
    phase: isNew ? 'pick-type' : 'edit',
    isNew,
    initialName: draft.name,
    draft,
    meta,
    recording: false,
    addMenuOpen: isNew,
    colorPopOpen: false,
    confirmDelete: false,
    selectedSteps: [],
    lastSelectedStep: null,
    lastRecTime: 0,
    fullSnapshot: JSON.stringify({ draft, meta }),
  };
  render();
  if (isNew) {
    const ni = document.getElementById('macro-name');
    if (ni) { ni.focus(); ni.select(); }
  }
}

function saveCurrentMacro() { return exclusive(saveCurrentMacroNow); }
async function saveCurrentMacroNow() {
  const ms = state.macroStudio;
  if (!ms) return;
  if (ms.recording) stopRecording();
  const m = ms.draft;
  if (!m.name || !m.name.trim()) m.name = ms.initialName || `Macro ${state.macros.length + 1}`;
  else m.name = m.name.trim();

  // If Standard Delays is enabled, normalize delays between events on save
  const toSave = clone(m);
  if (ms.meta.useStdDelay) {
    const std = Math.max(1, Number(ms.meta.stdDelayMs) || 50);
    toSave.steps = toSave.steps.map(st => (st.kind === 'delay' ? { kind: 'delay', ms: std } : st));
  }
  const problems = macroProblems(toSave);
  if (problems.length) {
    showToast(problems[0], { err: true });
    return;
  }
  if (ms.session !== state.modeSession) {
    // Opened before software mode was switched: its number belongs to the other mode, so it
    // could overwrite a different macro. Saving again saves it as a new macro in this mode.
    ms.session = state.modeSession;
    m.id = null;
    ms.isNew = true;
    showToast("Software mode was switched since you opened this macro, so it wasn't saved. Save again to add it as a new macro here.", { err: true });
    return;
  }
  try {
    const saved = await api.saveMacro(toSave, ms.session);
    setMacroMetaFor(saved.id, ms.meta);
    state.macros = await api.listMacros(state.modeSession);
    state.macroBackups = await api.listMacroBackups(state.modeSession).catch(() => state.macroBackups);
    state.macroStudio = null;
    SFX.bind();
    showToast(`Saved macro "${saved.name}"`);
  } catch (err) {
    showToast(err?.message || String(err), { err: true });
  }
}

function deleteMacroById(id) { return exclusive(() => deleteMacroNow(id)); }
async function deleteMacroNow(id) {
  const session = state.modeSession;
  const ms = state.macroStudio;
  if (ms && ms.draft.id === id && ms.session !== session) {
    showToast("This macro belongs to an earlier session. Reopen it before deleting.", { err: true });
    return;
  }
  const target = state.macros.find(x => x.id === id);
  try {
    // The backup file of exactly this erase (null when the sector was already empty).
    const backupFile = await api.deleteMacro(id, state.modeSession);
    state.macros = await api.listMacros(state.modeSession);
    state.macroBackups = await api.listMacroBackups(state.modeSession).catch(() => state.macroBackups);
    if (state.macroStudio?.draft?.id === id) state.macroStudio = null;
    const oldMeta = state.macroMeta[macroKey(id)];
    delete state.macroMeta[macroKey(id)]; // the sector may be reused by a different macro
    saveMacroMeta(state.macroMeta);
    SFX.del();
    showToast(
      target ? `Deleted "${target.name}"` : 'Macro deleted',
      {
        undoFn: typeof backupFile === 'string' ? () => exclusive(async () => {
          try {
            await api.restoreMacroBackup(backupFile, session);
            if (oldMeta) { state.macroMeta[macroKey(id)] = oldMeta; saveMacroMeta(state.macroMeta); }
            state.macros = await api.listMacros(state.modeSession);
            state.macroBackups = await api.listMacroBackups(state.modeSession).catch(() => state.macroBackups);
            showToast(`Restored "${target?.name || 'macro'}"`);
          } catch (e) {
            showToast(e?.message || String(e), { err: true });
          }
        }) : null,
      },
    );
  } catch (err) {
    showToast(err?.message || String(err), { err: true });
  }
}

/* ---- Event Listeners ---- */
let lastHoverEl = null;
document.addEventListener('pointerdown', () => getAudio(), { passive: true });
document.addEventListener('mouseover', e => {
  const interactive = e.target.closest('.nav-btn, .lib-tab, .slot-card, .profile-btn, .mini-btn, .ghub-foot-btn, .macro-type-tile, .ghub-plus-btn, .ghub-menu-pill');
  if (interactive && interactive !== lastHoverEl && !interactive.disabled) {
    lastHoverEl = interactive;
    SFX.hover();
  } else if (!interactive) {
    lastHoverEl = null;
  }

  const h = e.target.closest('[data-hover-slot]');
  const next = h ? Number(h.dataset.hoverSlot) : null;
  if (next !== state.hoverSlot) {
    state.hoverSlot = next;
    document.querySelectorAll('.slot-card').forEach(el => {
      el.classList.toggle('hovered', Number(el.dataset.slot) === next);
    });
    updateConnectors();
  }
});
window.addEventListener('resize', updateConnectors);

/* DPI pin & lighting slider pointer drag */
let draggingDpiIdx = null;
document.addEventListener('pointerdown', e => {
  const live = e.target.closest('input[type="range"], input[type="color"]');
  if (holdRenderFor && live !== holdRenderFor) releaseRenderHold();
  if (live && !live.disabled) holdRenderFor = live;
  const pin = e.target.closest('[data-stage]');
  if (pin && state.settings) {
    pushHistory();
    draggingDpiIdx = Number(pin.dataset.stage);
    state.selectedStage = draggingDpiIdx;
    render();
  }
});
document.addEventListener('pointermove', e => {
  if (draggingDpiIdx === null || !state.settings) return;
  const track = document.querySelector('[data-track]');
  if (!track) return;
  const rect = track.getBoundingClientRect();
  const pct = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
  const dpi = snapDpi(Math.exp(LOG_MIN + pct * (LOG_MAX - LOG_MIN)));
  if (state.settings.dpiStages[draggingDpiIdx] !== dpi) {
    state.settings.dpiStages[draggingDpiIdx] = dpi;
    SFX.tick();
    render();
  }
});
document.addEventListener('pointerup', e => {
  // A colour picker stays open after the pointer is up; it lets go on 'change' instead.
  if (holdRenderFor?.type === 'range') releaseRenderHold();
  if (draggingDpiIdx !== null) {
    draggingDpiIdx = null;
    scheduleAutoSave();
  }
});
document.addEventListener('pointercancel', () => {
  if (holdRenderFor) releaseRenderHold();
});
window.addEventListener('blur', () => {
  if (holdRenderFor?.type === 'range') releaseRenderHold();
  if (state.macroStudio?.recording) releaseHeldRecording();
});
window.addEventListener('focus', () => {
  if (holdRenderFor?.type === 'color') releaseRenderHold();
});

/* HTML5 Drag & Drop */
let lastMacroDropOver = false;
document.addEventListener('dragstart', e => {
  const slotSrc = e.target.closest('[data-drag-slot]');
  if (slotSrc) {
    const fromSlot = Number(slotSrc.dataset.dragSlot);
    state.dragPayload = { swapFrom: fromSlot };
    e.dataTransfer.setData('text/plain', 'swap:' + fromSlot);
    e.dataTransfer.effectAllowed = 'move';
    slotSrc.classList.add('dragging');
    SFX.pick();
    setTimeout(() => document.querySelectorAll('[data-drop-slot]').forEach(el => el.classList.add('drag-ready')), 0);
    return;
  }
  const src = e.target.closest('[data-drag-binding]');
  if (!src) return;
  const binding = JSON.parse(src.dataset.dragBinding);
  state.dragPayload = { binding };
  e.dataTransfer.setData('text/plain', src.dataset.dragBinding);
  e.dataTransfer.effectAllowed = 'copy';
  src.classList.add('dragging');
  SFX.pick();
  setTimeout(() => document.querySelectorAll('[data-drop-slot]').forEach(el => el.classList.add('drag-ready')), 0);
});
document.addEventListener('dragend', () => {
  if (state.dragPayload) SFX.cancel(); // let go without a drop (a drop clears the payload)
  state.dragPayload = null;
  lastMacroDropOver = false;
  state.dropSlot = null;
  document.querySelectorAll('.dragging, .drag-ready, .drop-over').forEach(el => el.classList.remove('dragging', 'drag-ready', 'drop-over'));
  updateConnectors();
});
document.addEventListener('dragover', e => {
  if (!state.dragPayload) return;
  const macroDrop = e.target.closest('[data-macro-drop]');
  if (macroDrop && state.dragPayload.binding) {
    e.preventDefault();
    e.dataTransfer.dropEffect = 'copy';
    macroDrop.classList.add('drop-over');
    if (!lastMacroDropOver) { lastMacroDropOver = true; SFX.over(); }
    return;
  } else {
    lastMacroDropOver = false;
    document.querySelectorAll('[data-macro-drop].drop-over').forEach(el => el.classList.remove('drop-over'));
  }
  const target = e.target.closest('[data-drop-slot]');
  if (target) {
    e.preventDefault();
    e.dataTransfer.dropEffect = state.dragPayload.swapFrom !== undefined ? 'move' : 'copy';
    const idx = Number(target.dataset.dropSlot);
    if (state.dropSlot !== idx) {
      state.dropSlot = idx;
      SFX.over();
      document.querySelectorAll('[data-drop-slot]').forEach(el => el.classList.toggle('drop-over', Number(el.dataset.dropSlot) === idx));
      updateConnectors();
    }
  } else if (state.dropSlot !== null) {
    state.dropSlot = null;
    document.querySelectorAll('.drop-over').forEach(el => el.classList.remove('drop-over'));
    updateConnectors();
  }
});
document.addEventListener('drop', e => {
  const macroDrop = e.target.closest('[data-macro-drop]');
  if (macroDrop && state.dragPayload?.binding) {
    e.preventDefault();
    macroDrop.classList.remove('drop-over');
    const b = state.dragPayload.binding;
    state.dragPayload = null;
    appendBindingToMacro(b);
    return;
  }
  const target = e.target.closest('[data-drop-slot]');
  if (!target || !state.dragPayload || !state.settings) return;
  e.preventDefault();
  const idx = Number(target.dataset.dropSlot);
  const payload = state.dragPayload;
  state.dragPayload = null;
  state.dropSlot = null;
  if (payload.swapFrom !== undefined) {
    const from = payload.swapFrom;
    if (from !== idx) {
      pushHistory();
      const tmp = state.settings.buttons[from];
      state.settings.buttons[from] = state.settings.buttons[idx];
      state.settings.buttons[idx] = tmp;
      state.selectedSlot = idx;
      SFX.bind();
      scheduleAutoSave(`Swapped ${SLOT_META[from].short} ↔ ${SLOT_META[idx].short}`);
    }
    return;
  }
  if (payload.binding) assignBinding(idx, payload.binding);
});

/* Keyboard Capture, Macro Recording & Global Shortcuts */
function readHeldMods(e) {
  const m = [];
  if (e.ctrlKey) m.push('Ctrl');
  if (e.shiftKey) m.push('Shift');
  if (e.altKey) m.push('Alt');
  if (e.metaKey) m.push('Win');
  return m;
}
function eventModBits(e) {
  return (e.ctrlKey ? MOD.ctrl : 0) | (e.shiftKey ? MOD.shift : 0) | (e.altKey ? MOD.alt : 0) | (e.metaKey ? MOD.win : 0);
}

document.addEventListener('keydown', e => {
  if (e.target.matches?.('[data-rename-macro]')) {
    if (e.key === 'Enter') { e.preventDefault(); finishRename(true); }
    else if (e.key === 'Escape') { e.preventDefault(); finishRename(false); }
    e.stopImmediatePropagation();
    return;
  }
  if (holdRenderFor?.type === 'color') releaseRenderHold(); // picker closed without a change
  if (state.macroStudio?.recording) {
    if (e.repeat) return;
    e.preventDefault();
    const usage = KEY_USAGE[e.code];
    if (!usage || recHeld().keys.has(usage)) return;
    const mods = eventModBits(e);
    recHeld().keys.set(usage, mods);
    recordStep({ kind: 'keyDown', modifiers: mods, code: usage });
    return;
  }

  if (state.macroStudio && !state.macroStudio.recording && (e.key === 'Delete' || e.key === 'Backspace')) {
    const tag = document.activeElement?.tagName;
    if (tag !== 'INPUT' && tag !== 'TEXTAREA') {
      const m = state.macroStudio.draft;
      if (state.macroStudio.selectedSteps?.length) {
        e.preventDefault();
        deleteSteps(state.macroStudio.selectedSteps);
        return;
      }
      if (e.key === 'Delete' && !state.macroStudio.isNew) {
        e.preventDefault();
        if (state.macroStudio.confirmDelete) {
          deleteMacroById(m.id);
        } else {
          state.macroStudio.confirmDelete = true;
          SFX.click();
          render();
          clearTimeout(state._delArmTimer);
          state._delArmTimer = setTimeout(() => { if (state.macroStudio?.confirmDelete) { state.macroStudio.confirmDelete = false; render(); } }, 3500);
        }
        return;
      }
    }
  }

  if (state.listeningKey) {
    e.preventDefault();
    state.heldMods = readHeldMods(e);
    if (['Control', 'Shift', 'Alt', 'Meta'].includes(e.key)) { render(); return; }
    const usage = KEY_USAGE[e.code];
    if (!usage) return;
    if (usage === KEY_USAGE.Escape && state.keyPickUsage === KEY_USAGE.Escape && !e.ctrlKey && !e.shiftKey && !e.altKey && !e.metaKey) {
      state.keyPickUsage = null;
      state.keyMods = { Ctrl: false, Shift: false, Alt: false, Win: false };
      state.listeningKey = false;
      state.heldMods = [];
      SFX.del();
      render();
      return;
    }
    state.keyMods = { Ctrl: e.ctrlKey, Shift: e.shiftKey, Alt: e.altKey, Win: e.metaKey };
    state.keyPickUsage = usage;
    state.listeningKey = false;
    state.heldMods = [];
    SFX.click();
    render();
    return;
  }

  if (e.key === 'Enter' && (e.target.matches('[data-dpi-input]') || e.target.id === 'macro-name')) {
    e.preventDefault();
    e.target.blur();
    return;
  }

  const activeTag = document.activeElement?.tagName;
  const inInput = activeTag === 'INPUT' || activeTag === 'TEXTAREA';
  const TABS = ['dpi', 'buttons', 'lighting', 'settings'];

  if (e.key === 'Escape') {
    if (state.showShortcuts) { state.showShortcuts = false; SFX.click(); render(); return; }
    if (state.ctxMenu) { state.ctxMenu = null; render(); return; }
    if (state.macroStudio?.isNew && state.macroStudio.draft.steps.length === 0) {
      state.macroStudio = null; SFX.del(); render(); return;
    }
    if (inInput) { document.activeElement.blur(); return; }
    if (state.macroStudio) {
      if (state.macroStudio.selectedSteps?.length) { state.macroStudio.selectedSteps = []; SFX.click(); render(); return; }
      closeMacroStudio(); SFX.click(); render(); return;
    }
    if (state.selectedSlot !== null) { state.selectedSlot = null; SFX.click(); render(); return; }
    if (state.tab === 'buttons' && state.btnTab === 'keys' && (state.keyPickUsage != null || Object.values(state.keyMods).some(Boolean))) {
      state.keyPickUsage = null;
      state.keyMods = { Ctrl: false, Shift: false, Alt: false, Win: false };
      SFX.del();
      render();
      return;
    }
  }

  if (state.macroStudio && !state.macroStudio.recording) {
    const k = e.key.toLowerCase();
    const mod = e.ctrlKey || e.metaKey;
    const m = state.macroStudio.draft;
    if (state.macroStudio.phase === 'pick-type' && !inInput && !mod && !e.altKey && e.key >= '1' && e.key <= '3') {
      const picked = MACRO_TYPES[Number(e.key) - 1];
      if (!picked || picked.disabled) return;
      e.preventDefault();
      m.mode = picked.id;
      state.macroStudio.phase = 'edit';
      state.macroStudio.addMenuOpen = true;
      SFX.bind();
      render();
      return;
    }
    if (((mod || e.altKey) && (k === 'd' || e.code === 'KeyD')) || e.key === 'F2') {
      e.preventDefault();
      e.stopPropagation();
      const ni = document.getElementById('macro-name');
      if (ni) { ni.focus(); ni.select(); SFX.click(); }
      return;
    }
    if (mod && k === 's') { e.preventDefault(); saveCurrentMacro(); return; }
    if (!inInput) {
      if (mod && k === 'a') {
        e.preventDefault();
        state.macroStudio.selectedSteps = visibleOnly(m.steps.map((_, i) => i));
        SFX.click();
        render();
        return;
      }
      if (mod && (k === 'c' || k === 'x') && state.macroStudio.selectedSteps?.length) {
        e.preventDefault();
        const sorted = stepsToActOn(state.macroStudio.selectedSteps);
        state.copiedSteps = sorted.map(i => clone(m.steps[i]));
        if (k === 'x') {
          deleteSteps(state.macroStudio.selectedSteps, 'Cut');
        } else {
          SFX.click();
          showToast(`Copied ${sorted.length} step${sorted.length > 1 ? 's' : ''}`);
        }
        return;
      }
      if (mod && k === 'v' && state.copiedSteps?.length) {
        e.preventDefault();
        const insertAt = state.macroStudio.selectedSteps?.length ? Math.max(...stepsToActOn(state.macroStudio.selectedSteps)) + 1 : m.steps.length;
        const clones = state.copiedSteps.map(clone);
        m.steps.splice(insertAt, 0, ...clones);
        state.macroStudio.selectedSteps = visibleOnly(clones.map((_, off) => insertAt + off));
        SFX.bind();
        showToast(`Pasted ${clones.length} step${clones.length > 1 ? 's' : ''}`);
        return;
      }
    }
  }

  if (!inInput && e.key === '?') {
    e.preventDefault();
    state.showShortcuts = !state.showShortcuts;
    SFX.click();
    render();
    return;
  }
  if ((e.ctrlKey || e.metaKey) && (e.key === 'Tab' || e.key === '[' || e.key === ']') && state.connected) {
    e.preventDefault();
    const dir = (e.key === '[' || (e.key === 'Tab' && e.shiftKey)) ? -1 : 1;
    state.tab = TABS[(TABS.indexOf(state.tab) + dir + TABS.length) % TABS.length];
    closeMacroStudio();
    SFX.tab();
    render();
    return;
  }
  if (((e.altKey && e.key.toLowerCase() === 'd') || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k')) && state.connected) {
    e.preventDefault();
    if (state.tab !== 'buttons') { state.tab = 'buttons'; closeMacroStudio(); render(); }
    const inp = document.getElementById('btn-search');
    if (inp) { inp.focus(); inp.select(); SFX.click(); }
    return;
  }
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'n' && state.tab === 'buttons' && state.btnTab === 'macros' && !state.macroStudio) {
    e.preventDefault();
    openMacroEditor({ id: null, offset: MACRO_OFFSET, name: `Macro ${state.macros.length + 1}`, mode: 'once', steps: [] }, true);
    SFX.click();
    return;
  }

  if (!inInput) {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z' && !e.shiftKey) {
      e.preventDefault();
      if (state.toastUndo) {
        const fn = state.toastUndo;
        state.toast = ''; state.toastUndo = null; clearTimeout(toastTimer);
        SFX.undo();
        fn();
        return;
      }
      if (!state.macroStudio) performUndo(); // profile history isn't what's on screen in Macro Studio
      return;
    }
    if ((e.ctrlKey || e.metaKey) && (e.key.toLowerCase() === 'y' || (e.key.toLowerCase() === 'z' && e.shiftKey))) {
      e.preventDefault();
      if (!state.macroStudio) performRedo();
      return;
    }
    if (e.altKey && e.key >= '1' && e.key <= '5' && state.connected) {
      const idx = Number(e.key) - 1;
      if (state.writableSlots[idx] !== undefined) {
        e.preventDefault();
        SFX.tab();
        const addr = state.writableSlots[idx];
        exclusive(() => switchProfile(addr).then(switched => { if (switched) { render(); showToast(`Profile ${idx + 1}`); } }))
          .catch(err => showToast(err?.message || String(err), { err: true }));
      }
      return;
    }
    if (e.key === '/' && state.tab === 'buttons' && !state.macroStudio) {
      const inp = document.getElementById('btn-search');
      if (inp) { e.preventDefault(); inp.focus(); inp.select(); SFX.click(); return; }
    }
    if (state.tab === 'dpi' && state.settings && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) {
      e.preventDefault();
      if (state.settings.dpiStages[state.selectedStage] === undefined) return;
      pushHistory();
      const delta = (e.key === 'ArrowRight' ? 1 : -1) * (e.shiftKey ? 200 : 50);
      setSelectedDpi(v => v + delta);
      SFX.tick();
      scheduleAutoSave();
      return;
    }
    if (!state.macroStudio && state.tab === 'buttons' && state.btnTab === 'keys' && e.key === 'Enter' && state.selectedSlot !== null) {
      const kb = currentKeyBinding();
      if (kb) {
        e.preventDefault();
        state.undo.bind = { slot: state.selectedSlot, prevBinding: clone(state.settings.buttons[state.selectedSlot]), newBinding: clone(kb) };
        state.undo.reset = null;
        state.undo.disable = null;
        assignBinding(state.selectedSlot, kb);
        return;
      }
    }
    if (!state.macroStudio && state.tab === 'buttons' && e.key === 'Delete' && state.selectedSlot !== null && state.settings) {
      e.preventDefault();
      const i = state.selectedSlot;
      if (state.settings.buttons[i].kind !== 'disabled') {
        state.undo.disable = { slot: i, prevBinding: clone(state.settings.buttons[i]) };
        state.undo.reset = null;
        assignBinding(i, { kind: 'disabled' });
      }
    }
  }
});

document.addEventListener('keyup', e => {
  if (state.listeningKey) {
    state.heldMods = readHeldMods(e);
    render();
    return;
  }
  if (state.macroStudio?.recording) {
    e.preventDefault();
    const usage = KEY_USAGE[e.code];
    const held = recHeld().keys;
    if (!usage || !held.has(usage)) return; // pressed before recording started
    // The release must carry the press's modifiers (Ctrl may already be up when C is released).
    const mods = held.get(usage);
    held.delete(usage);
    recordStep({ kind: 'keyUp', modifiers: mods, code: usage });
  }
});

/** Keys (usage -> modifiers) and mouse buttons pressed during this recording and not yet released. */
function recHeld() {
  const ms = state.macroStudio;
  if (!ms.recHeld) ms.recHeld = { keys: new Map(), buttons: new Set() };
  return ms.recHeld;
}
function recordStep(step) {
  const ms = state.macroStudio;
  const m = ms.draft;
  const now = performance.now();
  if (m.steps.length > 0) {
    const gap = ms.meta.useStdDelay ? ms.meta.stdDelayMs : Math.max(10, Math.min(65535, Math.round(now - ms.lastRecTime)));
    m.steps.push({ kind: 'delay', ms: gap });
  }
  m.steps.push(step);
  ms.lastRecTime = now;
  render();
}
/** Releases every key and mouse button currently held during recording, keeping recording state unchanged. */
function releaseHeldRecording() {
  const ms = state.macroStudio;
  if (!ms) return;
  const held = recHeld();
  if (!held.keys.size && !held.buttons.size) return;
  const keys = [...held.keys];
  const buttons = [...held.buttons];
  held.keys.clear();
  held.buttons.clear();
  for (const [code, modifiers] of keys) recordStep({ kind: 'keyUp', modifiers, code });
  for (const button of buttons) recordStep({ kind: 'mouseUp', button });
}
/** Ends recording, releasing anything still held so the macro stays balanced. */
function stopRecording() {
  const ms = state.macroStudio;
  if (!ms) return;
  releaseHeldRecording();
  ms.recHeld = null;
  ms.recording = false;
}

function jsButtonToMouseNum(code) {
  if (code === 0) return 1;
  if (code === 2) return 2;
  if (code === 1) return 3;
  if (code === 3) return 4;
  if (code === 4) return 5;
  return 1;
}
document.addEventListener('mousedown', e => {
  if (!state.macroStudio && state.tab === 'buttons' && (e.button === 1 || e.button === 3 || e.button === 4)) {
    e.preventDefault();
    const map = { 1: 2, 3: 3, 4: 4 };
    if (flashSlot(map[e.button])) SFX.tick();
    return;
  }
  if (!state.macroStudio?.recording) return;
  if (!e.target.closest('[data-rec-surface]') || e.target.closest('[data-toggle-rec]')) return;
  e.preventDefault();
  const button = jsButtonToMouseNum(e.button);
  if (recHeld().buttons.has(button)) return;
  recHeld().buttons.add(button);
  recordStep({ kind: 'mouseDown', button });
});
// Listens on window so a release outside the recording area still ends the press.
window.addEventListener('mouseup', e => {
  if (!state.macroStudio?.recording) return;
  const button = jsButtonToMouseNum(e.button);
  if (!recHeld().buttons.has(button)) return;
  e.preventDefault();
  recHeld().buttons.delete(button);
  recordStep({ kind: 'mouseUp', button });
});

document.addEventListener('wheel', e => {
  const dir = e.deltaY < 0 ? 1 : -1;
  if (e.target.closest('[data-wheel-dpi]') && state.settings) {
    e.preventDefault();
    if (state.settings.dpiStages[state.selectedStage] === undefined) return;
    pushHistory();
    const step = e.shiftKey ? 200 : 50;
    setSelectedDpi(v => v + dir * step);
    SFX.tick();
    scheduleAutoSave();
  } else if (e.target.matches('[data-lrate]') && !e.target.disabled && state.settings) {
    e.preventDefault();
    pushHistory();
    const z = state.settings.lighting[state.selectedZone];
    z.periodMs = Math.max(1000, Math.min(20000, (z.periodMs ?? 5000) + dir * 1000));
    SFX.tick();
    scheduleAutoSave();
  } else if (e.target.matches('[data-lbright]') && !e.target.disabled && state.settings) {
    e.preventDefault();
    pushHistory();
    const z = state.settings.lighting[state.selectedZone];
    z.brightness = Math.max(1, Math.min(100, (z.brightness ?? 100) + dir * 5));
    SFX.tick();
    scheduleAutoSave();
  } else if (e.target.matches('[data-step-ms]') && state.macroStudio) {
    e.preventDefault();
    const st = state.macroStudio.draft.steps[Number(e.target.dataset.stepMs)];
    if (st) { st.ms = Math.max(1, Math.min(65535, st.ms + dir * 10)); SFX.tick(); render(); }
  } else if (e.target.matches('[data-macro-std-ms]') && !e.target.disabled && state.macroStudio) {
    e.preventDefault();
    state.macroStudio.meta.stdDelayMs = Math.max(1, Math.min(5000, state.macroStudio.meta.stdDelayMs + dir * 10));
    SFX.tick();
    render();
  }
}, { passive: false });

document.addEventListener('contextmenu', e => {
  if (state.macroStudio?.recording && e.target.closest('[data-rec-surface]')) { e.preventDefault(); return; }
  const openCtx = (menu) => {
    e.preventDefault();
    state.ctxMenu = { ...menu, x: Math.min(e.clientX, window.innerWidth - 200), y: Math.min(e.clientY, window.innerHeight - 175) };
    SFX.click();
    render();
  };
  const stepEl = e.target.closest('[data-select-step]');
  if (stepEl && state.macroStudio) {
    const idx = Number(stepEl.dataset.selectStep);
    if (!state.macroStudio.selectedSteps?.includes(idx)) state.macroStudio.selectedSteps = [idx];
    openCtx({ type: 'step', idx });
    return;
  }
  const mCard = e.target.closest('[data-macro-card]');
  if (mCard) { openCtx({ type: 'macro', macroId: Number(mCard.dataset.macroCard) }); return; }
  const card = e.target.closest('.slot-card[data-slot]');
  if (card && !state.macroStudio && state.tab === 'buttons') {
    const slot = Number(card.dataset.slot);
    state.selectedSlot = slot;
    openCtx({ type: 'slot', slot });
    return;
  }
  const pin = e.target.closest('[data-stage]');
  if (pin && state.settings) {
    const stageIdx = Number(pin.dataset.stage);
    state.selectedStage = stageIdx;
    openCtx({ type: 'dpi', stageIdx });
    return;
  }
  const profBtn = e.target.closest('[data-profile]');
  if (profBtn && state.connected) { openCtx({ type: 'profile', addr: Number(profBtn.dataset.profile) }); return; }
  const zoneEl = e.target.closest('[data-zone]');
  if (zoneEl && state.settings && state.tab === 'lighting') {
    const zoneIdx = Number(zoneEl.dataset.zone);
    state.selectedZone = zoneIdx;
    openCtx({ type: 'zone', zoneIdx });
  }
});

// Clicking elsewhere (the input loses focus) keeps the new name, like File Explorer.
document.addEventListener('focusout', e => {
  // A redraw also removes the input: that isn't the user leaving it.
  const el = e.target;
  if (el.matches?.('[data-rename-macro]') && state.renamingMacro) setTimeout(() => { if (el.isConnected) finishRename(true); }, 0);
});

document.addEventListener('dblclick', e => {
  const track = e.target.closest('[data-track]');
  if (track && !e.target.closest('[data-stage]') && state.settings && state.settings.dpiStages.length < 5) {
    pushHistory();
    const rect = track.getBoundingClientRect();
    const pct = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
    const dpi = snapDpi(Math.exp(LOG_MIN + pct * (LOG_MAX - LOG_MIN)));
    state.settings.dpiStages.push(dpi);
    state.selectedStage = state.settings.dpiStages.length - 1;
    state.undo.dpiRemove = null;
    SFX.bind();
    scheduleAutoSave(`Added ${dpi} DPI`);
  }
});

document.addEventListener('click', async e => {
  const closeShortcuts = e.target.closest('[data-close-shortcuts]');
  if (closeShortcuts && (closeShortcuts.matches('button') || !e.target.closest('.shortcut-card'))) {
    state.showShortcuts = false; SFX.click(); render(); return;
  }
  if (e.target.closest('.shortcut-card')) return;

  const ctxStepBtn = e.target.closest('[data-ctx-step]');
  if (ctxStepBtn && state.ctxMenu?.type === 'step' && state.macroStudio) {
    const act = ctxStepBtn.dataset.ctxStep;
    state.ctxMenu = null;
    const m = state.macroStudio.draft;
    const picked = state.macroStudio.selectedSteps || [];
    const sorted = stepsToActOn(picked);
    if (!sorted.length) { render(); return; }
    if (act === 'copy') { state.copiedSteps = sorted.map(i => clone(m.steps[i])); SFX.click(); showToast(`Copied ${picked.length} step${picked.length > 1 ? 's' : ''}`); }
    else if (act === 'cut') {
      state.copiedSteps = sorted.map(i => clone(m.steps[i]));
      deleteSteps(picked, 'Cut');
    } else if (act === 'duplicate') {
      const insertAt = Math.max(...sorted) + 1;
      const clones = sorted.map(i => clone(m.steps[i]));
      m.steps.splice(insertAt, 0, ...clones);
      state.macroStudio.selectedSteps = visibleOnly(clones.map((_, off) => insertAt + off));
      SFX.bind();
      render();
    } else if (act === 'delete') {
      deleteSteps(picked);
    }
    return;
  }

  const ctxDpiBtn = e.target.closest('[data-ctx-dpi]');
  if (ctxDpiBtn && state.ctxMenu?.type === 'dpi' && state.settings) {
    const act = ctxDpiBtn.dataset.ctxDpi;
    const idx = state.ctxMenu.stageIdx;
    state.ctxMenu = null;
    pushHistory();
    if (act === 'default') { state.settings.defaultStage = idx; SFX.bind(); scheduleAutoSave(); }
    else if (act === 'shift') { state.settings.shiftStage = idx; SFX.bind(); scheduleAutoSave(); }
    else if (act === 'remove' && state.settings.dpiStages.length > 1) {
      state.undo.dpiRemove = { idx, dpi: state.settings.dpiStages[idx], prevDef: state.settings.defaultStage, prevShift: state.settings.shiftStage };
      state.settings.dpiStages.splice(idx, 1);
      state.selectedStage = Math.min(idx, state.settings.dpiStages.length - 1);
      state.settings.defaultStage = Math.min(state.settings.defaultStage, state.settings.dpiStages.length - 1);
      state.settings.shiftStage = Math.min(state.settings.shiftStage, state.settings.dpiStages.length - 1);
      SFX.del();
      scheduleAutoSave('DPI stage removed');
    }
    return;
  }

  const ctxProfBtn = e.target.closest('[data-ctx-profile]');
  if (ctxProfBtn && state.ctxMenu?.type === 'profile') {
    const act = ctxProfBtn.dataset.ctxProfile;
    const addr = state.ctxMenu.addr;
    state.ctxMenu = null;
    if (act === 'switch') {
      try { await exclusive(async () => { if (await switchProfile(addr)) { SFX.tab(); render(); } }); }
      catch (err) { showToast(err?.message || String(err), { err: true }); }
    } else if (act === 'overwrite' && state.settings) {
      try {
        await exclusive(async () => {
          if (!(await settleOrConfirm("Couldn't save your last change before copying. Try again to continue anyway.", addr))) return;
          const dst = await api.readProfile(addr, state.modeSession);
          const report = await api.saveProfile(addr, dst.settings, state.settings, state.modeSession);
          state.backups = await api.listBackups(state.modeSession).catch(() => state.backups);
          SFX.bind();
          showToast(`Copied to ${profileName(addr)}`);
          noteReload(report);
        });
      } catch (err) { showToast(err?.message || String(err), { err: true }); }
    }
    return;
  }

  const ctxZoneBtn = e.target.closest('[data-ctx-zone]');
  if (ctxZoneBtn && state.ctxMenu?.type === 'zone' && state.settings) {
    const act = ctxZoneBtn.dataset.ctxZone;
    const zIdx = state.ctxMenu.zoneIdx;
    state.ctxMenu = null;
    pushHistory();
    if (act === 'sync') {
      const other = zIdx === 0 ? 1 : 0;
      state.undo.syncZones = { targetIdx: other, prevZone: clone(state.settings.lighting[other]) };
      state.settings.lighting[other] = clone(state.settings.lighting[zIdx]);
      SFX.bind();
      scheduleAutoSave('Lighting zones synced');
    } else if (act === 'off') {
      state.settings.lighting[zIdx] = { kind: 'off' };
      SFX.del();
      scheduleAutoSave(`Zone ${zIdx + 1} turned off`);
    }
    return;
  }

  const ctxMacroBtn = e.target.closest('[data-ctx-macro]');
  if (ctxMacroBtn && state.ctxMenu?.type === 'macro') {
    const act = ctxMacroBtn.dataset.ctxMacro;
    const id = state.ctxMenu.macroId;
    state.ctxMenu = null;
    const m = state.macros.find(x => x.id === id);
    if (act === 'edit' && m) { SFX.click(); openMacroEditor(m, false); }
    else if (act === 'rename' && m) { SFX.click(); startRename(m); }
    else if (act === 'duplicate' && m) {
      try {
        await exclusive(async () => {
          const copy = await api.saveMacro({ ...clone(m), id: null, name: truncateUtf8(`${m.name} Copy`) }, state.modeSession);
          if (state.macroMeta[macroKey(m.id)]) setMacroMetaFor(copy.id, state.macroMeta[macroKey(m.id)]);
          state.macros = await api.listMacros(state.modeSession);
          SFX.bind();
          showToast(`Duplicated "${copy.name}"`);
        });
      } catch (err) { showToast(err?.message || String(err), { err: true }); }
    } else if (act === 'delete' && m) {
      deleteMacroById(id);
    }
    return;
  }

  const ctxBtn = e.target.closest('[data-ctx-action]');
  if (ctxBtn && state.ctxMenu?.type === 'slot' && state.settings) {
    const act = ctxBtn.dataset.ctxAction;
    const slot = state.ctxMenu.slot;
    state.ctxMenu = null;
    if (act === 'copy') { state.copiedBind = clone(state.settings.buttons[slot]); SFX.click(); showToast(`Copied ${SLOT_META[slot].short}`); }
    else if (act === 'paste' && state.copiedBind) assignBinding(slot, state.copiedBind);
    else if (act === 'reset') { state.undo.reset = { slot, prevBinding: clone(state.settings.buttons[slot]) }; assignBinding(slot, SLOT_META[slot].def); }
    else if (act === 'disable') { state.undo.disable = { slot, prevBinding: clone(state.settings.buttons[slot]) }; assignBinding(slot, { kind: 'disabled' }); }
    else if (act === 'enable') {
      const restored = (state.undo.disable && state.undo.disable.slot === slot) ? state.undo.disable.prevBinding : SLOT_META[slot].def;
      state.undo.disable = null;
      assignBinding(slot, restored);
    }
    return;
  }
  if (state.ctxMenu && !e.target.closest('.ctx-menu')) { state.ctxMenu = null; render(); return; }

  const stepEl = e.target.closest('[data-select-step]');
  if (stepEl && state.macroStudio && !e.target.closest('[data-del-step]') && !e.target.matches('input')) {
    const idx = Number(stepEl.dataset.selectStep);
    const ms = state.macroStudio;
    const cur = new Set(ms.selectedSteps || []);
    if (e.shiftKey && ms.lastSelectedStep != null) {
      const lo = Math.min(ms.lastSelectedStep, idx), hi = Math.max(ms.lastSelectedStep, idx);
      if (!e.ctrlKey && !e.metaKey) cur.clear();
      for (let i = lo; i <= hi; i++) cur.add(i);
    } else if (e.ctrlKey || e.metaKey) {
      cur.has(idx) ? cur.delete(idx) : cur.add(idx);
      ms.lastSelectedStep = idx;
    } else {
      cur.clear(); cur.add(idx); ms.lastSelectedStep = idx;
    }
    ms.selectedSteps = Array.from(cur);
    render();
    return;
  }

  if (state.macroStudio && e.target.closest('[data-rec-surface]') && !e.target.closest('[data-select-step]') && !e.target.closest('button') && !e.target.closest('input')) {
    if (!e.ctrlKey && !e.metaKey && !e.shiftKey && (state.macroStudio.selectedSteps?.length || state.macroStudio.colorPopOpen)) {
      state.macroStudio.selectedSteps = [];
      state.macroStudio.colorPopOpen = false;
      render();
      return;
    }
  }

  if (e.target.closest('[data-rename-macro]')) return; // typing a new name
  const nameEl = e.target.closest('[data-macro-name]');
  if (nameEl) {
    const id = Number(nameEl.dataset.macroName);
    const again = lastNameClick.id === id && performance.now() - lastNameClick.at < 1500;
    lastNameClick = again ? { id: null, at: 0 } : { id, at: performance.now() };
    const m = state.macros.find(x => x.id === id);
    if (again && m) {
      // The first click opened its editor: close it again if nothing was changed there.
      const ms = state.macroStudio;
      if (ms && ms.draft?.id === id && JSON.stringify({ draft: ms.draft, meta: ms.meta }) === ms.fullSnapshot) state.macroStudio = null;
      SFX.click();
      startRename(m);
      return;
    }
  }
  const macroCardClick = e.target.closest('[data-macro-card]');
  if (macroCardClick && !e.target.closest('button')) {
    const id = Number(macroCardClick.dataset.macroCard);
    if (state.macroStudio && state.macroStudio.draft?.id === id) {
      if (JSON.stringify({ draft: state.macroStudio.draft, meta: state.macroStudio.meta }) === state.macroStudio.fullSnapshot) {
        state.macroStudio = null; SFX.click(); render(); return;
      }
    } else if (state.selectedSlot === null) {
      const m = state.macros.find(x => x.id === id);
      if (m) { SFX.click(); openMacroEditor(m, false); return; }
    }
  }

  const slotEl = e.target.closest('[data-slot]');
  if (slotEl) {
    SFX.click();
    const clicked = Number(slotEl.dataset.slot);
    state.selectedSlot = state.selectedSlot === clicked ? null : clicked;
    state.listeningKey = false;
    state.heldMods = [];
    render();
    return;
  }

  const pickKey = e.target.closest('[data-pick-usage]');
  if (pickKey) {
    SFX.click();
    const u = Number(pickKey.dataset.pickUsage);
    state.keyPickUsage = state.keyPickUsage === u ? null : u;
    render();
    return;
  }

  const listenEl = e.target.closest('[data-listen-key]');
  if (listenEl && !e.target.closest('[data-bind-key]') && !e.target.closest('[data-undo]') && !e.target.closest('[data-macro-add-key]')) {
    SFX.click();
    state.listeningKey = !state.listeningKey;
    state.heldMods = [];
    render();
    return;
  }

  const toggleStd = e.target.closest('[data-toggle-std-delay]');
  if (toggleStd && state.macroStudio && !e.target.matches('input')) {
    SFX.click();
    state.macroStudio.meta.useStdDelay = !state.macroStudio.meta.useStdDelay;
    render();
    return;
  }
  const toggleDownUp = e.target.closest('[data-toggle-down-up]');
  if (toggleDownUp && state.macroStudio) {
    SFX.click();
    state.macroStudio.meta.showDownUp = !state.macroStudio.meta.showDownUp;
    render();
    return;
  }

  const btn = e.target.closest('button, [data-zone]');
  if (!btn) return;

  if (btn.dataset.toggleSfx) {
    const key = btn.dataset.toggleSfx;
    state[key] = !state[key];
    localStorage.setItem({ sfxHover: 'ms_sfx_hover', sfxClick: 'ms_sfx_click', sfxBind: 'ms_sfx_bind' }[key], state[key] ? '1' : '0');
    if (state[key]) (key === 'sfxHover' ? playTone(300, 235, 0.024, 0.014) : key === 'sfxBind' ? SFX.bind() : SFX.click());
    render();
    return;
  }
  if ('toggleSound' in btn.dataset) {
    state.soundOn = !state.soundOn;
    localStorage.setItem('ms_sound', state.soundOn ? '1' : '0');
    if (state.soundOn) SFX.bind();
    render();
    return;
  }
  if (btn.dataset.tab || btn.dataset.btntab || btn.dataset.profile) SFX.tab();
  else if (btn.dataset.undo || 'toastUndo' in btn.dataset) SFX.undo();
  else if ('confirmDeleteMacro' in btn.dataset || 'delSelectedSteps' in btn.dataset || 'delStage' in btn.dataset) SFX.del();
  else if ('toggleRec' in btn.dataset && state.macroStudio) SFX.rec(!state.macroStudio.recording);
  else if (!btn.dataset.globalUndo && !btn.dataset.globalRedo && !btn.dataset.globalRevert && !btn.dataset.rowBind && !btn.dataset.bindKey && !btn.dataset.disableSlot && !btn.dataset.enableSlot) SFX.click();

  if ('globalUndo' in btn.dataset) { performUndo(); return; }
  if ('globalRedo' in btn.dataset) { performRedo(); return; }
  if ('globalRevert' in btn.dataset) { performRevert(); return; }
  if ('macroAddKey' in btn.dataset) { appendBindingToMacro(currentKeyBinding()); return; }
  if (btn.dataset.macroAddBinding) { appendBindingToMacro(JSON.parse(btn.dataset.macroAddBinding)); return; }
  if (btn.dataset.rowBind) { state.undo.reset = null; state.undo.disable = null; assignBinding(state.selectedSlot, JSON.parse(btn.dataset.rowBind)); return; }

  if (btn.dataset.undo) {
    const kind = btn.dataset.undo;
    if (kind === 'bind' && state.undo.bind) { const { slot, prevBinding } = state.undo.bind; state.undo.bind = null; assignBinding(slot, prevBinding); return; }
    if (kind === 'reset' && state.undo.reset) { const { slot, prevBinding } = state.undo.reset; state.undo.reset = null; assignBinding(slot, prevBinding); return; }
    if (kind === 'dpiRemove' && state.undo.dpiRemove && state.settings) {
      pushHistory();
      const { idx, dpi, prevDef, prevShift } = state.undo.dpiRemove;
      state.settings.dpiStages.splice(idx, 0, dpi);
      state.selectedStage = idx;
      state.settings.defaultStage = prevDef;
      state.settings.shiftStage = prevShift;
      state.undo.dpiRemove = null;
      scheduleAutoSave('DPI stage restored');
      return;
    }
    if (kind === 'syncZones' && state.undo.syncZones && state.settings) {
      pushHistory();
      const { targetIdx, prevZone } = state.undo.syncZones;
      state.settings.lighting[targetIdx] = prevZone;
      state.undo.syncZones = null;
      scheduleAutoSave('Zone sync undone');
      return;
    }
  }

  if ('bindKey' in btn.dataset) {
    const kb = currentKeyBinding();
    if (kb && state.selectedSlot !== null) {
      state.undo.bind = { slot: state.selectedSlot, prevBinding: clone(state.settings.buttons[state.selectedSlot]), newBinding: clone(kb) };
      state.undo.reset = null;
      state.undo.disable = null;
      assignBinding(state.selectedSlot, kb);
    }
    return;
  }
  if (btn.dataset.resetSlot !== undefined && btn.dataset.resetSlot !== '') {
    const i = Number(btn.dataset.resetSlot);
    if (!equal(state.settings.buttons[i], SLOT_META[i].def)) {
      state.undo.reset = { slot: i, prevBinding: clone(state.settings.buttons[i]) };
      state.undo.disable = null;
      assignBinding(i, SLOT_META[i].def);
    }
    return;
  }
  if (btn.dataset.disableSlot !== undefined && btn.dataset.disableSlot !== '') {
    const i = Number(btn.dataset.disableSlot);
    if (state.settings.buttons[i].kind !== 'disabled') {
      state.undo.disable = { slot: i, prevBinding: clone(state.settings.buttons[i]) };
      state.undo.reset = null;
      assignBinding(i, { kind: 'disabled' });
    }
    return;
  }
  if (btn.dataset.enableSlot !== undefined) {
    const i = Number(btn.dataset.enableSlot);
    const restored = (state.undo.disable && state.undo.disable.slot === i) ? state.undo.disable.prevBinding : SLOT_META[i].def;
    state.undo.disable = null;
    assignBinding(i, restored);
    return;
  }
  if (btn.dataset.accent) { state.accent = btn.dataset.accent; localStorage.setItem('ms_accent', state.accent); render(); return; }
  if (btn.dataset.tab) { state.tab = btn.dataset.tab; closeMacroStudio(); state.listeningKey = false; state.heldMods = []; render(); return; }
  if (btn.dataset.btntab) { state.btnTab = btn.dataset.btntab; state.btnSearch = ''; state.listeningKey = false; state.heldMods = []; render(); return; }
  if (btn.dataset.mod) { state.keyMods[btn.dataset.mod] = !state.keyMods[btn.dataset.mod]; render(); return; }
  if (btn.dataset.profile) {
    const addr = Number(btn.dataset.profile);
    if (addr === state.address) return;
    try { await exclusive(async () => { if (await switchProfile(addr)) render(); }); }
    catch (err) { showToast(err?.message || String(err), { err: true }); }
    return;
  }
  if ('useOnboard' in btn.dataset) {
    try {
      await exclusive(async () => {
        if (!(await settleOrConfirm("Couldn't save your last change. Switch again to discard it."))) return;
        await api.setOnboardMode(true, state.modeSession);
        await loadMouse();
        showToast('Switched to onboard memory');
      });
    }
    catch (err) { showToast(err?.message || String(err), { err: true }); }
    return;
  }
  if (btn.dataset.copyFromBtn) { state.copyFrom = Number(btn.dataset.copyFromBtn); render(); return; }
  if (btn.dataset.copyToBtn) { state.copyTo = Number(btn.dataset.copyToBtn); render(); return; }
  if ('doCopyProfile' in btn.dataset) {
    if (state.copyFrom === state.copyTo) return;
    try {
      await exclusive(async () => {
        if (!(await settleOrConfirm("Couldn't save your last change before copying. Try again to continue anyway.", [state.copyFrom, state.copyTo]))) return;
        const [src, dst] = await Promise.all([api.readProfile(state.copyFrom, state.modeSession), api.readProfile(state.copyTo, state.modeSession)]);
        const report = await api.saveProfile(state.copyTo, dst.settings, src.settings, state.modeSession);
        if (state.address === state.copyTo) await loadProfile(state.address);
        state.backups = await api.listBackups(state.modeSession).catch(() => state.backups);
        SFX.bind();
        showToast(`Copied ${profileName(state.copyFrom)} → ${profileName(state.copyTo)}`);
        noteReload(report);
      });
    } catch (err) { showToast(err?.message || String(err), { err: true }); }
    return;
  }
  if ('toastUndo' in btn.dataset && state.toastUndo) {
    const fn = state.toastUndo;
    state.toast = ''; state.toastUndo = null; clearTimeout(toastTimer);
    fn();
    return;
  }

  // Macro Studio actions
  if ('newMacro' in btn.dataset) {
    if (state.macroStudio?.isNew) return;
    openMacroEditor({ id: null, offset: MACRO_OFFSET, name: `Macro ${state.macros.length + 1}`, mode: 'once', steps: [] }, true);
    return;
  }
  if (btn.dataset.editMacro) {
    const id = Number(btn.dataset.editMacro);
    const m = state.macros.find(x => x.id === id);
    if (state.macroStudio && state.macroStudio.draft?.id === id && JSON.stringify({ draft: state.macroStudio.draft, meta: state.macroStudio.meta }) === state.macroStudio.fullSnapshot) {
      state.macroStudio = null; render(); return;
    }
    if (m) openMacroEditor(m, false);
    return;
  }
  if (btn.dataset.pickMacroType && state.macroStudio) {
    if (MACRO_TYPES.find(t => t.id === btn.dataset.pickMacroType)?.disabled) return;
    state.macroStudio.draft.mode = btn.dataset.pickMacroType;
    state.macroStudio.phase = 'edit';
    state.macroStudio.addMenuOpen = true;
    render();
    return;
  }
  if (btn.dataset.macroMode && state.macroStudio) { state.macroStudio.draft.mode = btn.dataset.macroMode; render(); return; }
  if ('toggleAddMenu' in btn.dataset && state.macroStudio) { state.macroStudio.addMenuOpen = !state.macroStudio.addMenuOpen; render(); return; }
  if ('toggleColorPop' in btn.dataset && state.macroStudio) { state.macroStudio.colorPopOpen = !state.macroStudio.colorPopOpen; render(); return; }
  if (btn.dataset.setMacroColor !== undefined && state.macroStudio) { state.macroStudio.meta.color = btn.dataset.setMacroColor || null; state.macroStudio.colorPopOpen = false; render(); return; }
  if ('armDeleteMacro' in btn.dataset && state.macroStudio) {
    state.macroStudio.confirmDelete = true;
    render();
    clearTimeout(state._delArmTimer);
    state._delArmTimer = setTimeout(() => { if (state.macroStudio?.confirmDelete) { state.macroStudio.confirmDelete = false; render(); } }, 3500);
    return;
  }
  if (btn.dataset.confirmDeleteMacro) { deleteMacroById(Number(btn.dataset.confirmDeleteMacro)); return; }
  if ('cancelMacro' in btn.dataset && state.macroStudio) {
    closeMacroStudio();
    render();
    return;
  }
  if ('saveMacro' in btn.dataset) { saveCurrentMacro(); return; }
  if ('toggleRec' in btn.dataset && state.macroStudio) {
    if (document.activeElement) document.activeElement.blur();
    if (state.macroStudio.recording) stopRecording();
    else { state.macroStudio.recording = true; state.macroStudio.recHeld = null; }
    state.macroStudio.addMenuOpen = false;
    state.macroStudio.lastRecTime = performance.now();
    render();
    return;
  }
  if (btn.dataset.addStep && state.macroStudio) {
    const m = state.macroStudio.draft;
    const d = state.macroStudio.meta.stdDelayMs || 50;
    if (btn.dataset.addStep === 'text') {
      const txt = prompt('Enter text to type:', 'gg');
      if (txt) {
        const skipped = new Set();
        for (const ch of txt) {
          const [code, shift] = charToKey(ch);
          if (!code) { skipped.add(ch); continue; }
          const modifiers = shift ? MOD.shift : 0;
          if (m.steps.length) m.steps.push({ kind: 'delay', ms: d });
          m.steps.push({ kind: 'keyDown', modifiers, code }, { kind: 'delay', ms: 25 }, { kind: 'keyUp', modifiers, code });
        }
        if (skipped.size) showToast(`Can't type ${[...skipped].join(' ')} on the mouse, so left out`, { err: true });
      }
    } else if (btn.dataset.addStep === 'delay') {
      state.macroStudio.meta.useStdDelay = false;
      m.steps.push({ kind: 'delay', ms: d });
    }
    state.macroStudio.addMenuOpen = false;
    render();
    return;
  }
  if (btn.dataset.delStep !== undefined && state.macroStudio) {
    deleteSteps([Number(btn.dataset.delStep)]);
    return;
  }
  if ('delSelectedSteps' in btn.dataset && state.macroStudio) {
    deleteSteps(state.macroStudio.selectedSteps);
    return;
  }
  if ('clearStepSel' in btn.dataset && state.macroStudio) { state.macroStudio.selectedSteps = []; state.macroStudio.lastSelectedStep = null; render(); return; }

  // DPI actions
  if (btn.dataset.stage !== undefined) { state.selectedStage = Number(btn.dataset.stage); render(); return; }
  if (btn.dataset.nudge && state.settings) {
    if (state.settings.dpiStages[state.selectedStage] === undefined) return;
    pushHistory();
    setSelectedDpi(v => v + Number(btn.dataset.nudge));
    state.undo.dpiRemove = null;
    scheduleAutoSave(); return;
  }
  if (('setDef' in btn.dataset || 'setShift' in btn.dataset) && state.settings && !state.settings.dpiStages.length) return;
  if ('setDef' in btn.dataset && state.settings) { pushHistory(); state.settings.defaultStage = state.selectedStage; scheduleAutoSave(); return; }
  if ('setShift' in btn.dataset && state.settings) { pushHistory(); state.settings.shiftStage = state.selectedStage; scheduleAutoSave(); return; }
  if ('addStage' in btn.dataset && state.settings && state.settings.dpiStages.length < 5) {
    pushHistory();
    const last = state.settings.dpiStages[state.settings.dpiStages.length - 1] || 800;
    state.settings.dpiStages.push(snapDpi(last + 400));
    state.selectedStage = state.settings.dpiStages.length - 1;
    state.undo.dpiRemove = null;
    scheduleAutoSave(); return;
  }
  if ('delStage' in btn.dataset && state.settings && state.settings.dpiStages.length > 1) {
    pushHistory();
    const idx = state.selectedStage;
    state.undo.dpiRemove = { idx, dpi: state.settings.dpiStages[idx], prevDef: state.settings.defaultStage, prevShift: state.settings.shiftStage };
    state.settings.dpiStages.splice(idx, 1);
    state.selectedStage = Math.min(idx, state.settings.dpiStages.length - 1);
    state.settings.defaultStage = Math.min(state.settings.defaultStage, state.settings.dpiStages.length - 1);
    state.settings.shiftStage = Math.min(state.settings.shiftStage, state.settings.dpiStages.length - 1);
    scheduleAutoSave(); return;
  }
  if (btn.dataset.rate && state.settings) { pushHistory(); state.settings.reportRateHz = Number(btn.dataset.rate); scheduleAutoSave(); return; }

  // Lighting & Settings
  if (btn.dataset.zone !== undefined) { state.selectedZone = Number(btn.dataset.zone); render(); return; }
  if (btn.dataset.effect && state.settings) {
    pushHistory();
    const cur = state.settings.lighting[state.selectedZone];
    const kind = btn.dataset.effect;
    const col = cur.color || [91, 155, 248];
    const periodMs = cur.periodMs || 5000;
    const brightness = cur.brightness ?? 100;
    if (kind === 'off') state.settings.lighting[state.selectedZone] = { kind: 'off' };
    else if (kind === 'fixed') state.settings.lighting[state.selectedZone] = { kind: 'fixed', color: col };
    else if (kind === 'breathing') state.settings.lighting[state.selectedZone] = { kind: 'breathing', color: col, periodMs, brightness };
    else state.settings.lighting[state.selectedZone] = { kind: 'cycle', periodMs, brightness };
    state.undo.syncZones = null;
    scheduleAutoSave(); return;
  }
  if (btn.dataset.lcolor && state.settings) {
    pushHistory();
    const z = state.settings.lighting[state.selectedZone];
    const rgb = hexToRgb(btn.dataset.lcolor);
    if (z.kind === 'off' || z.kind === 'cycle') state.settings.lighting[state.selectedZone] = { kind: 'fixed', color: rgb };
    else z.color = rgb;
    state.undo.syncZones = null;
    scheduleAutoSave(); return;
  }
  if ('syncZones' in btn.dataset && state.settings) {
    pushHistory();
    const other = state.selectedZone === 0 ? 1 : 0;
    state.undo.syncZones = { targetIdx: other, prevZone: clone(state.settings.lighting[other]) };
    state.settings.lighting[other] = clone(state.settings.lighting[state.selectedZone]);
    scheduleAutoSave('Lighting zones synced'); return;
  }
  if ('winMin' in btn.dataset) { win.minimize(); return; }
  if ('winMax' in btn.dataset) { win.toggleMaximize(); return; }
  // Save a waiting edit first: in software mode the hidden window is closed soon after.
  if ('winClose' in btn.dataset) { closeAfterSaving(false); return; }
  if ('toggleRaw' in btn.dataset) { state.showRaw = !state.showRaw; render(); return; }
  if ('toggleSoftware' in btn.dataset) {
    const next = !state.software.enabled;
    try {
      await exclusive(async () => {
        if (!(await settleOrConfirm("Couldn't save your last change before switching mode. Switch again to discard it."))) return;
        state.software = await api.setSoftwareMode(next, state.modeSession);
        await loadMouse();
        SFX.click();
      });
    } catch (err) { showToast(err?.message || String(err), { err: true }); }
    return;
  }
  if ('toggleAutostart' in btn.dataset) {
    try {
      state.autostart = Boolean(await api.setAutostart(!state.autostart));
      SFX.click();
      render();
    } catch (err) { showToast(err?.message || String(err), { err: true }); }
    return;
  }
  if (btn.dataset.profileCount) {
    const count = Number(btn.dataset.profileCount);
    if (count === state.writableSlots.length) return;
    try {
      await exclusive(async () => {
        if (!(await settleOrConfirm("Couldn't save your last change before changing profiles. Try again to discard it.", count))) return;
        await api.setProfileCount(count, state.modeSession);
        await loadMouse();
        SFX.bind();
        showToast(`${count} profile${count === 1 ? '' : 's'} active`);
      });
    } catch (err) { showToast(err?.message || String(err), { err: true }); }
    return;
  }
  if ('backupAll' in btn.dataset) {
    try {
      await exclusive(async () => {
        const files = await api.backupAllProfiles(state.modeSession);
        state.backups = await api.listBackups(state.modeSession).catch(() => state.backups);
        SFX.bind();
        showToast(`Backed up ${files.length} profile${files.length === 1 ? '' : 's'}`);
      });
    } catch (err) { showToast(err?.message || String(err), { err: true }); }
    return;
  }
  // Buttons for a parked edit (state.lostEdits); the page shows them while one is kept.
  if ('recoverEdit' in btn.dataset) { exclusive(recoverLostEdit); return; }
  if ('dismissLostEdit' in btn.dataset) { dismissLostEdit(); return; }
  if ('refresh' in btn.dataset) {
    exclusive(async () => {
      if (await settleOrConfirm("Couldn't save your last change. Refresh again to discard it.")) await loadMouse();
    });
    return;
  }
  if (btn.dataset.restoreBackup) {
    const file = btn.dataset.restoreBackup;
    try {
      await exclusive(async () => {
        if (file.startsWith('legacy-')) {
          if (!confirmImport(file, await settleAutoSave())) return;
        } else if (!(await settleOrConfirm("Couldn't save your last change. Restore again to discard it.", file))) return;
        const report = await api.restoreBackup(file, state.modeSession);
        await loadProfile(state.address);
        state.backups = await api.listBackups(state.modeSession).catch(() => state.backups);
        SFX.bind();
        const kept = report?.keptMacroButtons || 0;
        showToast(kept
          ? `Backup restored. ${kept} button${kept === 1 ? '' : 's'} that used a macro kept ${kept === 1 ? 'its' : 'their'} current setting, since that macro may have changed since.`
          : 'Backup restored');
        noteReload(report);
      });
    } catch (err) { showToast(err?.message || String(err), { err: true }); }
    return;
  }
  if (btn.dataset.restoreMacroBackup) {
    const file = btn.dataset.restoreMacroBackup;
    try {
      await exclusive(async () => {
        if (!confirmImport(file)) return;
        await api.restoreMacroBackup(file, state.modeSession);
        state.macros = await api.listMacros(state.modeSession);
        state.macroBackups = await api.listMacroBackups(state.modeSession).catch(() => state.macroBackups);
        SFX.bind();
        showToast('Macro backup restored');
      });
    } catch (err) { showToast(err?.message || String(err), { err: true }); }
  }
});

// Sliders and colour pickers update in place while dragging (a full render would replace the
// control and end the drag or close the picker); the save and full render happen on 'change'.
function refreshLightingPreview() {
  const old = document.querySelector('[data-light-preview]');
  if (!old || !state.settings) return;
  const tpl = document.createElement('template');
  tpl.innerHTML = lightingMouseSvg().trim();
  const next = tpl.content.firstElementChild;
  applyInlineStyles(next);
  old.replaceWith(next);
}
function setReadout(input, text) {
  const out = input.previousElementSibling?.lastElementChild;
  if (out) out.textContent = text;
}
function setCustomAccent(hex) {
  state.accent = 'custom';
  state.customAccentHex = hex.toUpperCase();
  try {
    localStorage.setItem('ms_accent', 'custom');
    localStorage.setItem('ms_accent_hex', state.customAccentHex);
  } catch {}
  applyAccent();
}

document.addEventListener('input', e => {
  if (e.target.matches('[data-rename-macro]') && state.renamingMacro) {
    state.renamingMacro.value = e.target.value;
    return;
  }
  if (e.target.matches('[data-sound-vol]')) {
    state.soundVol = Number(e.target.value);
    localStorage.setItem('ms_sound_vol', String(state.soundVol));
    e.target.nextElementSibling.textContent = `${state.soundVol}%`;
    playTone(280, 155, 0.028, 0.036); // a sample at the new volume, whichever sounds are on
    return;
  }
  if (e.target.matches('[data-lrate]') && state.settings) {
    if (!historyPushedForInput) { pushHistory(); historyPushedForInput = true; }
    SFX.tick();
    state.settings.lighting[state.selectedZone].periodMs = Number(e.target.value);
    state.undo.syncZones = null;
    setReadout(e.target, `${e.target.value} ms`);
    refreshLightingPreview();
  } else if (e.target.matches('[data-lbright]') && state.settings) {
    if (!historyPushedForInput) { pushHistory(); historyPushedForInput = true; }
    SFX.tick();
    state.settings.lighting[state.selectedZone].brightness = Number(e.target.value);
    state.undo.syncZones = null;
    setReadout(e.target, `${e.target.value}%`);
    refreshLightingPreview();
  } else if (e.target.matches('[data-lcolor-custom]') && state.settings) {
    if (!historyPushedForInput) { pushHistory(); historyPushedForInput = true; }
    const z = state.settings.lighting[state.selectedZone];
    const rgb = hexToRgb(e.target.value);
    if (z.kind === 'off' || z.kind === 'cycle') state.settings.lighting[state.selectedZone] = { kind: 'fixed', color: rgb };
    else z.color = rgb;
    state.undo.syncZones = null;
    const out = e.target.closest('label')?.parentElement?.previousElementSibling?.querySelector('.mono');
    if (out) out.textContent = e.target.value.toUpperCase();
    refreshLightingPreview();
  } else if (e.target.matches('[data-accent-custom]')) {
    setCustomAccent(e.target.value);
    const txt = document.querySelector('[data-accent-hex]');
    if (txt) txt.value = state.customAccentHex;
  } else if (e.target.matches('[data-accent-hex]')) {
    const raw = e.target.value.trim();
    const hex = raw.startsWith('#') ? raw : '#' + raw;
    if (/^#[0-9a-fA-F]{6}$/.test(hex)) setCustomAccent(hex);
  } else if (e.target.id === 'btn-search') {
    const caret = [e.target.selectionStart, e.target.selectionEnd];
    state.btnSearch = e.target.value;
    render();
    const inp = document.getElementById('btn-search');
    if (inp) { inp.focus(); inp.setSelectionRange(caret[0], caret[1]); }
  } else if (e.target.id === 'macro-name' && state.macroStudio) {
    state.macroStudio.draft.name = e.target.value;
  } else if (e.target.matches('[data-step-ms]') && state.macroStudio) {
    const st = state.macroStudio.draft.steps[Number(e.target.dataset.stepMs)];
    if (st) st.ms = Math.max(1, Math.min(65535, Math.round(Number(e.target.value)) || 50));
  } else if (e.target.matches('[data-macro-std-ms]') && state.macroStudio) {
    state.macroStudio.meta.stdDelayMs = Math.max(1, Math.min(5000, Math.round(Number(e.target.value)) || 50));
  }
});

document.addEventListener('focusin', e => {
  if (e.target.matches('[data-dpi-input], [data-accent-hex], [data-step-ms], [data-macro-std-ms]')) e.target.select();
});
document.addEventListener('focusout', e => {
  if (e.target.id === 'macro-name' && state.macroStudio && !state.macroStudio.draft.name.trim()) {
    state.macroStudio.draft.name = state.macroStudio.initialName || `Macro ${state.macros.length + 1}`;
    e.target.value = state.macroStudio.draft.name;
    render();
  }
});
document.addEventListener('change', e => {
  historyPushedForInput = false;
  if (e.target === holdRenderFor) releaseRenderHold();
  if (e.target.matches('[data-lrate], [data-lbright], [data-lcolor-custom]') && state.settings) {
    scheduleAutoSave();
    return;
  }
  if (e.target.matches('[data-accent-custom], [data-accent-hex]')) {
    render();
    return;
  }
  if (e.target.matches('[data-step-ms], [data-macro-std-ms]') && state.macroStudio) {
    render(); // shows the clamped value
    return;
  }
  if (e.target.matches('[data-dpi-input]') && state.settings) {
    const snapped = snapDpi(e.target.value);
    if (state.settings.dpiStages[state.selectedStage] === undefined) return;
    pushHistory();
    setSelectedDpi(() => snapped);
    SFX.bind();
    scheduleAutoSave(`${snapped} DPI`);
  }
});

listen('software-status', status => {
  if (!status) return;
  const prev = state.software;
  state.software = status;
  const newRun = state.modeSession != null && (status.session ?? 0) !== state.modeSession;
  if (prev && (newRun || prev.enabled !== status.enabled || (prev.armed !== status.armed && status.armed))) {
    exclusiveLatest('software-status', async () => {
      // Pending edits get saved (an earlier failed one gets one more try) before the
      // reload replaces them; only one that still didn't save is reported as undone.
      await settleAutoSave();
      const lost = state.settings && state.base && !equal(state.settings, state.base);
      if (lost) parkLostEdit();
      await loadMouse();
      if (lost) showToast("Your last change couldn't be saved, so it was kept for recovery.", { err: true });
    });
  } else {
    render();
  }
});

// A problem from the tray (the window was just shown for it).
listen('app-error', payload => {
  if (payload?.message) showToast(String(payload.message), { err: true });
});

/** Flashes a button's card and lights up its dot on the mouse picture. True if the card is on screen. */
function flashSlot(slot) {
  const els = document.querySelectorAll(`.slot-card[data-slot="${slot}"], [data-mouse-dot="${slot}"]`);
  els.forEach(el => { el.classList.remove('flash'); void el.getBoundingClientRect(); el.classList.add('flash'); });
  return els.length > 0;
}

listen('mouse-button-pressed', payload => {
  const slot = payload?.slot;
  if (typeof slot !== 'number' || !SLOT_META[slot]) return;
  flashSlot(slot);
});

listen('dpi-changed', payload => {
  if (!state.settings || !state.settings.dpiStages?.length) return;
  const stage = typeof payload?.stage === 'number'
    ? Math.max(0, Math.min(payload.stage, state.settings.dpiStages.length - 1))
    : state.selectedStage;
  state.selectedStage = stage;
  if (state.tab === 'dpi') render();
});

listen('profile-changed', payload => {
  if (payload?.session != null && payload.session !== state.modeSession) return;
  const addr = payload?.address;
  if (typeof addr !== 'number') return;
  // Back on the profile already shown: a switch still waiting to run is out of date.
  if (addr === state.address) { deferred.delete('profile-changed'); return; }
  exclusiveLatest('profile-changed', async () => {
    if (payload?.session != null && payload.session !== state.modeSession) return;
    // The mouse switched profile: finish saving the last edit to the old one first.
    await settleAutoSave();
    if (addr === state.address) return;
    const lost = state.settings && state.base && !equal(state.settings, state.base);
    const from = state.address;
    if (lost) parkLostEdit();
    await loadProfile(addr);
    if (lost) showToast(`Your last change to ${profileName(from)} couldn't be saved, so it was kept for recovery.`, { err: true });
    render();
  });
});

exclusive(loadMouse);
