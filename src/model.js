// Pure data helpers: action catalogue, key names, labels and change summaries.
// No DOM here, so it can be unit-tested with `node --test`.

export const MOD = { ctrl: 1, shift: 2, alt: 4, win: 8 };

// Special mouse functions (`0x90 <id>` bindings). Names follow libratbag's
// HID++ 2.0 table; not yet confirmed on a G502 HERO, see README.
export const SPECIALS = {
  // libratbag's name for 0x00 isn't known; the real G502 dump has it on button 8.
  0x00: 'No function (00)',
  0x01: 'Scroll left',
  0x02: 'Scroll right',
  0x03: 'DPI up',
  0x04: 'DPI down',
  0x05: 'Cycle DPI',
  0x06: 'Back to starting DPI',
  0x07: 'Sniper (hold for DPI shift)',
  0x08: 'Next profile',
  0x09: 'Previous profile',
  0x0a: 'Cycle profiles',
  0x0b: 'G-Shift (hold)',
};

export const MOUSE_BUTTONS = { 1: 'Left click', 2: 'Right click', 3: 'Wheel click', 4: 'Back', 5: 'Forward' };

export const MEDIA = {
  0xcd: 'Play / pause',
  0xb5: 'Next track',
  0xb6: 'Previous track',
  0xe9: 'Volume up',
  0xea: 'Volume down',
  0xe2: 'Mute',
};

/** Common productivity & editing shortcuts (stored as standard onboard key bindings). */
export const COMMAND_PRESETS = [
  { label: 'Switch Between Apps', binding: { kind: 'key', modifiers: MOD.alt, key: 0x2b } },
  { label: 'Undo',                binding: { kind: 'key', modifiers: MOD.ctrl, key: 0x1d } },
  { label: 'Redo',                binding: { kind: 'key', modifiers: MOD.ctrl, key: 0x1c } },
  { label: 'Copy',                binding: { kind: 'key', modifiers: MOD.ctrl, key: 0x06 } },
  { label: 'Paste',               binding: { kind: 'key', modifiers: MOD.ctrl, key: 0x19 } },
  { label: 'Cut',                 binding: { kind: 'key', modifiers: MOD.ctrl, key: 0x1b } },
  { label: 'Select All',          binding: { kind: 'key', modifiers: MOD.ctrl, key: 0x04 } },
  { label: 'Save',                binding: { kind: 'key', modifiers: MOD.ctrl, key: 0x16 } },
  { label: 'Find',                binding: { kind: 'key', modifiers: MOD.ctrl, key: 0x09 } },
  { label: 'Close Active App',    binding: { kind: 'key', modifiers: MOD.alt, key: 0x3d } },
  { label: 'Task Manager',        binding: { kind: 'key', modifiers: MOD.ctrl | MOD.shift, key: 0x29 } },
  { label: 'Show Desktop',        binding: { kind: 'key', modifiers: MOD.win, key: 0x07 } },
  { label: 'Minimize All',        binding: { kind: 'key', modifiers: MOD.win, key: 0x10 } },
  { label: 'New Tab',             binding: { kind: 'key', modifiers: MOD.ctrl, key: 0x17 } },
  { label: 'Close Tab',           binding: { kind: 'key', modifiers: MOD.ctrl, key: 0x1a } },
];

/** Names of the 11 physical button slots, in profile order. */
export function slotName(i) {
  return ['Left button', 'Right button', 'Wheel click', 'Back button', 'Forward button'][i] ?? `Button ${i + 1}`;
}

// KeyboardEvent.code -> HID keyboard usage id.
export const KEY_USAGE = (() => {
  const m = {};
  for (let i = 0; i < 26; i++) m[`Key${String.fromCharCode(65 + i)}`] = 0x04 + i;
  for (let i = 1; i <= 9; i++) m[`Digit${i}`] = 0x1d + i;
  m.Digit0 = 0x27;
  Object.assign(m, {
    Enter: 0x28, Escape: 0x29, Backspace: 0x2a, Tab: 0x2b, Space: 0x2c, Minus: 0x2d, Equal: 0x2e,
    BracketLeft: 0x2f, BracketRight: 0x30, Backslash: 0x31, Semicolon: 0x33, Quote: 0x34,
    Backquote: 0x35, Comma: 0x36, Period: 0x37, Slash: 0x38, CapsLock: 0x39,
    PrintScreen: 0x46, ScrollLock: 0x47, Pause: 0x48, Insert: 0x49, Home: 0x4a, PageUp: 0x4b,
    Delete: 0x4c, End: 0x4d, PageDown: 0x4e, ArrowRight: 0x4f, ArrowLeft: 0x50, ArrowDown: 0x51,
    ArrowUp: 0x52, NumLock: 0x53, NumpadDivide: 0x54, NumpadMultiply: 0x55, NumpadSubtract: 0x56,
    NumpadAdd: 0x57, NumpadEnter: 0x58, Numpad0: 0x62, NumpadDecimal: 0x63, ContextMenu: 0x65,
  });
  for (let i = 1; i <= 9; i++) m[`Numpad${i}`] = 0x58 + i;
  for (let i = 1; i <= 12; i++) m[`F${i}`] = 0x39 + i;
  for (let i = 13; i <= 24; i++) m[`F${i}`] = 0x68 + (i - 13);
  return m;
})();

const PRETTY = {
  BracketLeft: '[', BracketRight: ']', Backslash: '\\', Semicolon: ';', Quote: "'", Backquote: '`',
  Comma: ',', Period: '.', Slash: '/', Minus: '-', Equal: '=', ArrowRight: '→', ArrowLeft: '←',
  ArrowDown: '↓', ArrowUp: '↑', Escape: 'Esc', Delete: 'Del', PageUp: 'Page Up', PageDown: 'Page Down',
  PrintScreen: 'Print Screen', ScrollLock: 'Scroll Lock', CapsLock: 'Caps Lock', NumLock: 'Num Lock',
  ContextMenu: 'Menu',
};

export const USAGE_NAME = Object.fromEntries(
  Object.entries(KEY_USAGE).map(([code, usage]) => [
    usage,
    PRETTY[code] ?? code.replace(/^Key|^Digit/, '').replace(/^Numpad/, 'Num '),
  ]),
);

export function modifierNames(mods) {
  const names = [];
  // Left and right variants share a name.
  const m = (mods & 0x0f) | (mods >> 4);
  if (m & MOD.ctrl) names.push('Ctrl');
  if (m & MOD.shift) names.push('Shift');
  if (m & MOD.alt) names.push('Alt');
  if (m & MOD.win) names.push('Win');
  return names;
}

const hex = n => n.toString(16).toUpperCase().padStart(2, '0');

export function bindingLabel(b, macros = []) {
  switch (b.kind) {
    case 'mouse': return MOUSE_BUTTONS[b.button] ?? `Mouse button ${b.button}`;
    case 'key': return [...modifierNames(b.modifiers), USAGE_NAME[b.key] ?? `Key ${hex(b.key)}`].join(' + ');
    case 'media': return MEDIA[b.usage] ?? `Media key ${b.usage.toString(16).toUpperCase()}`;
    case 'special': return SPECIALS[b.action] ?? `Unknown function (${hex(b.action)})`;
    case 'macro': {
      const m = findMacro(b, macros);
      return m ? `Macro: ${m.name}` : `G Hub macro (${b.sector}:${b.offset}), can't edit here`;
    }
    case 'disabled': return 'Does nothing';
    case 'raw': return `Unknown (${b.bytes.map(hex).join(' ')})`;
    default: return 'Unknown';
  }
}

export function lightingLabel(l) {
  switch (l.kind) {
    case 'off': return 'Off';
    case 'fixed': return `Colour ${rgbToHex(l.color)}`;
    case 'breathing': return `Breathing ${rgbToHex(l.color)}, ${l.periodMs / 1000}s, ${l.brightness}%`;
    case 'cycle': return `Colour cycle, ${l.periodMs / 1000}s, ${l.brightness}%`;
    default: return 'Unknown effect';
  }
}

export function rgbToHex([r, g, b]) {
  return `#${[r, g, b].map(v => v.toString(16).padStart(2, '0')).join('')}`.toUpperCase();
}

export function hexToRgb(h) {
  const v = parseInt(h.replace('#', ''), 16);
  return [(v >> 16) & 255, (v >> 8) & 255, v & 255];
}

/** Deep equality that ignores key order (objects from serde and from the page differ in order). */
export function equal(a, b) {
  if (a === b) return true;
  if (typeof a !== 'object' || typeof b !== 'object' || a === null || b === null) return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  if (Array.isArray(a)) return a.length === b.length && a.every((v, i) => equal(v, b[i]));
  const ka = Object.keys(a).filter(k => a[k] !== undefined);
  const kb = Object.keys(b).filter(k => b[k] !== undefined);
  return ka.length === kb.length && ka.every(k => equal(a[k], b[k]));
}

export function clone(v) {
  return JSON.parse(JSON.stringify(v));
}

export const RATES = [125, 250, 500, 1000];
export const DPI = { min: 100, max: 25600, step: 50 };

export function snapDpi(v) {
  const n = Math.round(Number(v) / DPI.step) * DPI.step;
  if (!Number.isFinite(n)) return DPI.min;
  return Math.min(DPI.max, Math.max(DPI.min, n));
}

// ---- Onboard macros (see src-tauri/src/macros.rs for the byte layout) ----

/** Where every macro starts in its sector; a macro binding always points here. */
export const MACRO_OFFSET = 48;
export const MACRO_NAME_MAX = 32;

/** The binding that runs macro `m` (its id is the sector it lives in). */
export function macroBinding(m) {
  return { kind: 'macro', sector: m.id, offset: m.offset ?? MACRO_OFFSET };
}

/** The app's own macro a binding runs, or undefined (e.g. a macro made in G Hub). */
export function findMacro(b, macros = []) {
  return b?.kind === 'macro' ? macros.find(x => x.id === b.sector && (x.offset ?? MACRO_OFFSET) === b.offset) : undefined;
}

/** Most steps a macro can have: 206 bytes of 3-byte items, then a repeat item (hold/toggle) and the end marker. */
export function maxMacroSteps(mode) {
  return Math.floor((254 - MACRO_OFFSET - 1 - (mode === 'once' ? 0 : 1)) / 3);
}

const utf8Len = s => new TextEncoder().encode(s).length;

/** Problems that would make the backend refuse `m`, in plain English (same rules as Rust). */
export function macroProblems(m) {
  const out = [];
  const name = (m.name ?? '').trim();
  if (!name) out.push('Give the macro a name.');
  else if (utf8Len(name) > MACRO_NAME_MAX) out.push(`Names can be at most ${MACRO_NAME_MAX} bytes.`);
  if (!m.steps.length) out.push('Add at least one step.');
  const max = maxMacroSteps(m.mode);
  if (m.steps.length > max) out.push(`At most ${max} steps (this has ${m.steps.length}).`);
  const keys = new Map();
  const buttons = new Set();
  const keyName = code => USAGE_NAME[code] ?? `Key ${code}`;
  for (const st of m.steps) {
    if (st.kind === 'delay' && !(st.ms >= 1 && st.ms <= 65535)) out.push('Delays must be 1 to 65535 ms.');
    if (st.kind === 'keyDown') {
      if (keys.has(st.code)) out.push(`${keyName(st.code)} is pressed again before it is released.`);
      keys.set(st.code, st.modifiers || 0);
    } else if (st.kind === 'keyUp') {
      if (!keys.has(st.code)) out.push(`${keyName(st.code)} is released but never pressed.`);
      else if (keys.get(st.code) !== (st.modifiers || 0)) out.push(`${keyName(st.code)} is released with different modifier keys.`);
      keys.delete(st.code);
    } else if (st.kind === 'mouseDown') {
      if (buttons.has(st.button)) out.push(`Mouse button ${st.button} is pressed again before it is released.`);
      buttons.add(st.button);
    } else if (st.kind === 'mouseUp') {
      if (!buttons.has(st.button)) out.push(`Mouse button ${st.button} is released but never pressed.`);
      buttons.delete(st.button);
    }
  }
  for (const code of keys.keys()) out.push(`${keyName(code)} is pressed but never released.`);
  for (const b of buttons) out.push(`Mouse button ${b} is pressed but never released.`);
  return [...new Set(out)];
}

/** Index of the step that pairs with step `i` (a key's up for its down, and so on), or -1. */
export function partnerStep(steps, i) {
  const st = steps[i];
  const same = x => (st.kind.startsWith('key') ? x.code === st.code : x.button === st.button);
  const pairs = { keyDown: 'keyUp', keyUp: 'keyDown', mouseDown: 'mouseUp', mouseUp: 'mouseDown' };
  const other = pairs[st.kind];
  if (!other) return -1;
  if (st.kind.endsWith('Down')) {
    for (let j = i + 1; j < steps.length; j++) if (steps[j].kind === other && same(steps[j])) return j;
  } else {
    for (let j = i - 1; j >= 0; j--) if (steps[j].kind === other && same(steps[j])) return j;
  }
  return -1;
}

/** Plain-English list of what differs between two Settings objects. */
export function summarizeChanges(before, after, buttonCount = 11, macros = []) {
  const out = [];
  if (before.reportRateHz !== after.reportRateHz) {
    out.push(`Polling rate: ${before.reportRateHz ?? '?'} → ${after.reportRateHz} Hz`);
  }
  if (!equal(before.dpiStages, after.dpiStages)) {
    out.push(`DPI stages: ${before.dpiStages.join(', ')} → ${after.dpiStages.join(', ')}`);
  }
  if (before.defaultStage !== after.defaultStage || !equal(before.dpiStages, after.dpiStages)) {
    const was = before.dpiStages[before.defaultStage];
    const now = after.dpiStages[after.defaultStage];
    if (was !== now) out.push(`Starting DPI: ${was} → ${now}`);
    else if (before.defaultStage !== after.defaultStage) {
      out.push(`Starting DPI: Stage ${before.defaultStage + 1} → Stage ${after.defaultStage + 1} (${now} DPI)`);
    }
  }
  if (before.shiftStage !== after.shiftStage || !equal(before.dpiStages, after.dpiStages)) {
    const was = before.dpiStages[before.shiftStage];
    const now = after.dpiStages[after.shiftStage];
    if (was !== now) out.push(`Sniper DPI: ${was} → ${now}`);
    else if (before.shiftStage !== after.shiftStage) {
      out.push(`Sniper DPI: Stage ${before.shiftStage + 1} → Stage ${after.shiftStage + 1} (${now} DPI)`);
    }
  }
  for (const [list, layer] of [['buttons', ''], ['gshiftButtons', ' (G-Shift)']]) {
    for (let i = 0; i < buttonCount; i++) {
      if (!equal(before[list][i], after[list][i])) {
        out.push(`${slotName(i)}${layer}: ${bindingLabel(before[list][i], macros)} → ${bindingLabel(after[list][i], macros)}`);
      }
    }
  }
  after.lighting.forEach((l, z) => {
    if (!equal(before.lighting[z], l)) {
      out.push(`Lighting zone ${z + 1}: ${lightingLabel(before.lighting[z])} → ${lightingLabel(l)}`);
    }
  });
  return out;
}
