// Mouse Settings — G HUB-inspired 3-zone hardware studio UI.
// All device logic lives in Rust; this file renders the workspace and collects edits.

import { api, isPreview } from './api.js';
import {
  SPECIALS, MOUSE_BUTTONS, MEDIA, KEY_USAGE, MOD, RATES, DPI,
  slotName, bindingLabel, lightingLabel, rgbToHex, hexToRgb, equal, clone, snapDpi, summarizeChanges, modifierNames, USAGE_NAME,
} from './model.js';

const $ = id => document.getElementById(id);

const state = {
  info: null,
  address: null,
  original: null,
  edited: null,
  raw: [],
  readOnly: false,
  tab: 'dpi',          // 'dpi' | 'buttons' | 'lighting' | 'raw'
  layer: 'buttons',    // 'buttons' | 'gshiftButtons'
  selectedStage: 0,
  selectedButton: 0,
  selectedZone: 0,
  actionCat: 'all',
  actionQuery: '',
  busy: false,
};

const profileName = addr => (addr >= 0x100 ? `Factory ${addr - 0x100}` : `Profile ${addr}`);
const buttonCount = () => Math.min(state.info?.description?.buttonCount || 11, 16);
const dirty = () => state.edited && !equal(state.original, state.edited);

const TRASH = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 6h18M8 6V4h8v2M19 6l-1 14H6L5 6"/></svg>';
const UNDO = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 14 4 9l5-5"/><path d="M4 9h10.5a5.5 5.5 0 0 1 0 11H11"/></svg>';
const CYCLE_SVG = '<svg viewBox="0 0 28 28" aria-hidden="true"><path d="M14 0A14 14 0 0 1 28 14H14Z" fill="#ef4444"/><path d="M28 14A14 14 0 0 1 14 28V14Z" fill="#22c55e"/><path d="M14 28A14 14 0 0 1 0 14H14Z" fill="#3b82f6"/><path d="M0 14A14 14 0 0 1 14 0V14Z" fill="#eab308"/></svg>';

const QUICK_COLORS = [
  ['Logitech Cyan', '#00B8FC'],
  ['Pure White', '#FFFFFF'],
  ['Crimson', '#EF4444'],
  ['Signal Orange', '#FF5C00'],
  ['Amber', '#F59E0B'],
  ['Emerald', '#22C55E'],
  ['Electric Blue', '#3B82F6'],
  ['Violet', '#A855F7'],
];

// ---------- G502 HERO Top-Down Technical SVG ----------

function g502Svg({ highlightSlot = -1, dpiLit = 0, lighting = null } = {}) {
  const z0 = lighting?.[0];
  const z1 = lighting?.[1];

  const zoneAttrs = (z, idx) => {
    if (!z) return `fill="var(--mouse-detail)"`;
    if (z.kind === 'off') return `fill="#232730" data-zone="${idx}" class="rgb-zone"`;
    if (z.kind === 'fixed') return `fill="${rgbToHex(z.color)}" data-zone="${idx}" class="rgb-zone"`;
    if (z.kind === 'breathing') return `fill="${rgbToHex(z.color)}" data-zone="${idx}" class="rgb-zone breathing"`;
    if (z.kind === 'cycle') return `fill="#00b8fc" data-zone="${idx}" class="rgb-zone cycling"`;
    return `fill="var(--accent)" data-zone="${idx}" class="rgb-zone"`;
  };

  const hi = slot => (highlightSlot === slot ? 'fill="var(--accent-soft)" stroke="var(--accent)"' : 'fill="var(--mouse-shell)" stroke="var(--mouse-stroke)"');
  const dpiBar = n => {
    if (lighting) return zoneAttrs(z1, 1);
    const on = n <= dpiLit;
    return on ? 'fill="var(--accent)"' : 'fill="var(--mouse-detail)"';
  };

  return `
  <svg viewBox="0 0 220 340" fill="none" xmlns="http://www.w3.org/2000/svg" aria-label="Logitech G502 HERO schematic">
    <!-- Cable stub -->
    <path d="M110 4V22" stroke="var(--mouse-stroke)" stroke-width="5" stroke-linecap="round"/>
    <!-- Asymmetric G502 outer silhouette with thumb wing -->
    <path d="M110 20 C76 20 56 38 52 72 L46 138 C40 148 30 162 30 180 C30 202 42 214 48 228 L52 256 C58 298 80 324 112 324 C146 324 168 296 174 252 L176 168 C176 112 174 74 168 48 C162 28 140 20 110 20 Z"
          fill="var(--mouse-body)" stroke="var(--mouse-stroke)" stroke-width="2"/>
    <!-- Left main click (slot 0) -->
    <path d="M108 23 C82 23 64 38 58 68 L55 128 L104 128 L104 23 Z" ${hi(0)} stroke-width="1.5"/>
    <!-- Right main click (slot 1) -->
    <path d="M112 23 C138 23 158 38 164 68 L168 128 L116 128 L116 23 Z" ${hi(1)} stroke-width="1.5"/>
    <!-- Scroll wheel well + wheel (slot 2) -->
    <rect x="102" y="42" width="16" height="46" rx="7" ${hi(2)} stroke-width="1.6"/>
    <path d="M106 52h8M106 60h8M106 68h8M106 76h8" stroke="var(--mouse-stroke)" stroke-width="1.3" stroke-linecap="round"/>
    <!-- Wheel mode toggle + G9 -->
    <rect x="105" y="96" width="10" height="14" rx="3" fill="var(--mouse-detail)" stroke="var(--mouse-stroke)" stroke-width="1.2"/>
    <rect x="106" y="116" width="8" height="10" rx="2" fill="var(--mouse-detail)" stroke="var(--mouse-stroke)" stroke-width="1.2"/>
    <!-- G8 / G7 DPI buttons along left edge of LMB -->
    <path d="M56 62 L66 64 L64 88 L54 86 Z" fill="var(--mouse-detail)" stroke="var(--mouse-stroke)" stroke-width="1.2"/>
    <path d="M54 92 L64 94 L62 118 L52 116 Z" fill="var(--mouse-detail)" stroke="var(--mouse-stroke)" stroke-width="1.2"/>
    <!-- Thumb buttons: Forward (slot 4), Back (slot 3), Sniper -->
    <path d="M48 134 L56 138 L55 162 L46 158 Z" ${hi(4)} stroke-width="1.3"/>
    <path d="M46 166 L55 169 L55 193 L46 190 Z" ${hi(3)} stroke-width="1.3"/>
    <path d="M36 172 L43 175 L43 196 L36 193 Z" fill="var(--mouse-detail)" stroke="var(--mouse-stroke)" stroke-width="1.2"/>
    <!-- Angled palm contour lines (G502 geometric facets) -->
    <path d="M56 132 L104 142 L116 142 L168 132" stroke="var(--mouse-stroke)" stroke-width="1.2" opacity="0.6"/>
    <path d="M62 248 L112 224 L162 248" stroke="var(--mouse-stroke)" stroke-width="1.2" opacity="0.45"/>
    <!-- DPI Indicator LEDs (Lighting Zone 2) -->
    <g>
      <path d="M62 150 L74 145 L75 149 L63 154 Z" ${dpiBar(1)}/>
      <path d="M61 159 L73 154 L74 158 L62 163 Z" ${dpiBar(2)}/>
      <path d="M60 168 L72 163 L73 167 L61 172 Z" ${dpiBar(3)}/>
    </g>
    <!-- Palm G Logo (Lighting Zone 1) -->
    <path d="M112 246 C100 246 92 255 92 267 C92 279 100 288 112 288 C122 288 130 281 130 270 L130 264 L112 264 L112 270 L123 270 C122 277 118 281 112 281 C104 281 99 275 99 267 C99 259 104 253 112 253 C117 253 121 255 123 259 L129 255 C125 249 119 246 112 246 Z"
          ${lighting ? zoneAttrs(z0, 0) : 'fill="var(--mouse-detail)"'}/>
  </svg>`;
}

// ---------- Helpers ----------

let toastTimer;
function toast(message, kind = 'info') {
  const elNode = $('toast');
  elNode.textContent = message;
  elNode.dataset.kind = kind;
  elNode.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { elNode.hidden = true; }, kind === 'error' ? 9000 : 5000);
}

function ask({ title, items = [], note = '', ok }) {
  const dlg = $('confirm');
  $('confirm-h').textContent = title;
  $('confirm-list').replaceChildren(...items.map(t => Object.assign(document.createElement('li'), { textContent: t })));
  $('confirm-list').hidden = items.length === 0;
  $('confirm-note').textContent = note;
  $('confirm-ok').textContent = ok;
  dlg.returnValue = '';
  dlg.showModal();
  return new Promise(resolve => dlg.addEventListener('close', () => resolve(dlg.returnValue === 'ok'), { once: true }));
}

function el(tag, props = {}, ...children) {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children);
  return node;
}

async function busy(fn) {
  if (state.busy) return;
  state.busy = true;
  document.body.setAttribute('aria-busy', 'true');
  const regions = [document.querySelector('.topbar'), $('banners'), $('editor'), $('savebar')];
  for (const r of regions) if (r) r.inert = true;
  try {
    await fn();
  } catch (err) {
    toast(String(err), 'error');
  } finally {
    state.busy = false;
    for (const r of regions) if (r) r.inert = false;
    document.body.removeAttribute('aria-busy');
  }
}

// ---------- Loading ----------

async function refresh() {
  setDevice('wait', 'Looking for the mouse…');
  let info;
  try {
    info = await api.mouseInfo();
  } catch (err) {
    state.info = null;
    state.address = null;
    state.original = null;
    state.edited = null;
    state.raw = [];
    state.readOnly = false;
    $('device-name').textContent = 'G502 HERO';
    $('host-notice').hidden = true;
    setDevice('off', 'Not connected');
    showEmpty('Plug in your G502 HERO', String(err));
    renderTopbar();
    return;
  }
  state.info = info;
  const meta = [info.firmware && `FW ${info.firmware}`, `HID++ ${info.protocol}`].filter(Boolean).join(' · ');
  setDevice('on', meta);
  $('device-name').textContent = info.name || 'G502 HERO';
  $('host-notice').hidden = info.mode !== 'host';

  const readable = info.slots.filter(s => s.enabled);
  const keep = readable.find(s => s.address === state.address);
  const current = readable.find(s => s.address === info.currentProfile);
  const pick = keep || current || readable[0];
  renderTopbar();
  await loadBackups();
  if (!pick) {
    showEmpty('No profiles on the mouse', 'Set the mouse up once in Logitech G Hub so it has a profile to edit.');
    return;
  }
  await loadProfile(pick.address);
}

async function loadProfile(address) {
  const view = await api.readProfile(address);
  const slot = state.info.slots.find(s => s.address === address);
  state.address = address;
  state.original = view.settings;
  state.edited = clone(view.settings);
  state.raw = view.raw || [];
  state.readOnly = !slot?.writable || !view.crcOk;
  state.selectedStage = Math.min(view.settings.defaultStage, Math.max(0, view.settings.dpiStages.length - 1));
  state.selectedButton = Math.min(state.selectedButton, buttonCount() - 1);
  $('readonly-notice').textContent = !slot?.writable
    ? 'This is a factory profile. You can inspect it, but it can’t be changed.'
    : 'This profile fails its checksum on the mouse, so it isn’t safe to edit. Restore a backup or set it up again in G Hub.';
  renderTopbar();
  renderWorkspace();
}

async function loadBackups() {
  const list = await api.listBackups();
  $('backups-empty').hidden = list.length > 0;
  $('backups-count').hidden = list.length === 0;
  $('backups-count').textContent = String(list.length);
  $('backup-list').replaceChildren(...list.slice(0, 20).map(b => {
    const when = new Date(b.savedAt * 1000).toLocaleString(undefined, { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' });
    const btn = el('button', { type: 'button', className: 'btn small', textContent: 'Restore' });
    btn.addEventListener('click', () => { $('backups-dlg').close(); restoreBackup(b); });
    return el(
      'li',
      { className: 'backup-item' },
      el('div', { className: 'backup-meta' }, el('strong', { textContent: profileName(b.address) }), el('span', { textContent: when })),
      btn,
    );
  }));
}

function setDevice(kind, metaText) {
  $('device-dot').dataset.state = kind;
  $('device-meta').textContent = metaText;
}

function showEmpty(title, text) {
  $('empty-h').textContent = title;
  $('empty-p').textContent = text;
  $('empty-state').hidden = false;
  $('editor').hidden = true;
  $('savebar').hidden = true;
  $('readonly-notice').hidden = true;
}

// ---------- Topbar ----------

function renderTopbar() {
  const slots = state.info?.slots ?? [];
  $('profile-list').replaceChildren(...slots.map(s => {
    const isActive = s.enabled && s.address === state.info.currentProfile;
    const tag = !s.enabled ? 'off' : !s.writable ? 'factory' : isActive ? 'active' : '';
    const btn = el('button', { type: 'button', className: 'profile-btn', disabled: !s.enabled },
      el('span', { textContent: profileName(s.address) }), el('small', { textContent: tag }));
    btn.setAttribute('aria-current', String(s.address === state.address));
    btn.dataset.active = String(isActive);
    btn.addEventListener('click', () => switchProfile(s.address));
    return el('li', {}, btn);
  }));
  const canActivate = state.info?.mode === 'onboard' && state.address != null && state.address !== state.info.currentProfile;
  $('btn-activate').hidden = !canActivate;
}

async function switchProfile(address) {
  if (state.busy || address === state.address) return;
  if (dirty() && !(await ask({ title: 'Discard your changes?', note: 'They haven’t been saved to the mouse.', ok: 'Discard changes' }))) return;
  busy(() => loadProfile(address));
}

// ---------- Workspace Router ----------

function renderWorkspace() {
  $('empty-state').hidden = true;
  $('editor').hidden = false;
  $('readonly-notice').hidden = !state.readOnly;
  $('tab-raw').hidden = state.raw.length === 0;
  if (state.tab === 'raw' && state.raw.length === 0) state.tab = 'dpi';

  for (const btn of document.querySelectorAll('.rail-tab')) {
    btn.setAttribute('aria-selected', String(btn.dataset.tab === state.tab));
  }
  for (const name of ['dpi', 'buttons', 'lighting', 'raw']) {
    $(`panel-${name}`).hidden = state.tab !== name;
    $(`view-${name}`).hidden = state.tab !== name;
  }

  if (state.tab === 'dpi') renderDpiView();
  else if (state.tab === 'buttons') renderButtonsView();
  else if (state.tab === 'lighting') renderLightingView();
  else if (state.tab === 'raw') renderRaw();

  renderSaveBar();
}

// ---------- TAB 1: DPI (Sensitivity) ----------

const LOG_MIN = Math.log(DPI.min);
const LOG_MAX = Math.log(DPI.max);
const dpiToPct = dpi => ((Math.log(Math.min(DPI.max, Math.max(DPI.min, dpi))) - LOG_MIN) / (LOG_MAX - LOG_MIN)) * 100;
const pctToDpi = pct => snapDpi(Math.exp(LOG_MIN + (Math.min(100, Math.max(0, pct)) / 100) * (LOG_MAX - LOG_MIN)));

function renderDpiInspector() {
  const s = state.edited;
  if (state.selectedStage >= s.dpiStages.length) state.selectedStage = s.dpiStages.length - 1;
  const idx = state.selectedStage;
  const dpi = s.dpiStages[idx];
  const ro = state.readOnly;

  // Selected stage inspector card
  const del = el('button', { type: 'button', className: 'icon-btn danger', innerHTML: TRASH, disabled: ro || s.dpiStages.length < 2 });
  del.setAttribute('aria-label', `Remove stage ${idx + 1}`);
  del.addEventListener('click', () => removeStage(idx));

  const input = el('input', { type: 'number', className: 'sel-dpi-input', min: DPI.min, max: DPI.max, step: DPI.step, value: dpi, disabled: ro });
  input.setAttribute('aria-label', `Stage ${idx + 1} DPI`);
  input.addEventListener('input', () => {
    if (input.value === '') return;
    s.dpiStages[idx] = snapDpi(input.value);
    renderDpiHeroAndTrack();
    renderSaveBar();
  });
  input.addEventListener('change', () => {
    s.dpiStages[idx] = snapDpi(input.value);
    renderDpiView();
    renderSaveBar();
  });

  const nudges = [-200, -50, 50, 200].map(delta => {
    const b = el('button', {
      type: 'button',
      className: 'nudge-btn',
      textContent: delta > 0 ? `+${delta}` : `${delta}`,
      disabled: ro || (delta < 0 ? dpi <= DPI.min : dpi >= DPI.max),
    });
    b.addEventListener('click', () => { s.dpiStages[idx] = snapDpi(dpi + delta); renderDpiView(); renderSaveBar(); });
    return b;
  });

  const defBtn = el('button', { type: 'button', className: 'role-chip', textContent: 'Default DPI', disabled: ro });
  defBtn.dataset.role = 'default';
  defBtn.setAttribute('aria-pressed', String(idx === s.defaultStage));
  defBtn.addEventListener('click', () => { s.defaultStage = idx; renderDpiView(); renderSaveBar(); });

  const shiftBtn = el('button', { type: 'button', className: 'role-chip', textContent: 'DPI Shift (Sniper)', disabled: ro });
  shiftBtn.dataset.role = 'shift';
  shiftBtn.setAttribute('aria-pressed', String(idx === s.shiftStage));
  shiftBtn.addEventListener('click', () => { s.shiftStage = idx; renderDpiView(); renderSaveBar(); });

  $('selected-stage-card').replaceChildren(
    el('div', { className: 'sel-dpi-top' }, el('span', { textContent: `STAGE ${idx + 1} OF ${s.dpiStages.length}` }), del),
    el('div', { className: 'sel-dpi-row' }, input, el('span', { className: 'sel-dpi-unit', textContent: 'DPI' })),
    el('div', { className: 'nudge-row' }, ...nudges),
    el('div', { className: 'role-row' }, defBtn, shiftBtn),
  );

  // Stage list
  $('btn-add-stage').disabled = ro || s.dpiStages.length >= 5;
  $('stage-list').replaceChildren(...s.dpiStages.map((v, i) => {
    const tags = el('span', { className: 'stage-row-tags' });
    if (i === s.defaultStage) tags.append(el('span', { className: 'mini-tag default', textContent: 'Default' }));
    if (i === s.shiftStage) tags.append(el('span', { className: 'mini-tag shift', textContent: 'Shift' }));
    const row = el(
      'button',
      { type: 'button', className: 'stage-row' },
      el('span', { className: 'stage-row-val', textContent: `${v} DPI` }),
      tags,
    );
    row.setAttribute('aria-current', String(i === idx));
    row.addEventListener('click', () => { state.selectedStage = i; renderDpiView(); });
    return el('li', {}, row);
  }));

  // Polling rate
  $('rate-seg').replaceChildren(...RATES.map(hz => {
    const b = el('button', { type: 'button', className: 'rate-btn', disabled: ro }, el('strong', { textContent: `${hz}` }), el('small', { textContent: `${1000 / hz} ms` }));
    b.setAttribute('role', 'radio');
    b.setAttribute('aria-checked', String(s.reportRateHz === hz));
    b.addEventListener('click', () => { s.reportRateHz = hz; renderDpiView(); renderSaveBar(); });
    return b;
  }));
}

function renderDpiHeroReadout() {
  const s = state.edited;
  const idx = state.selectedStage;
  const dpi = s.dpiStages[idx];
  const litBars = Math.min(3, Math.max(1, Math.ceil(((idx + 1) / s.dpiStages.length) * 3)));
  $('mouse-dpi-figure').innerHTML = g502Svg({ dpiLit: litBars });
  $('hero-dpi-readout').textContent = `${dpi} DPI`;
  const roles = [
    `Stage ${idx + 1}`,
    idx === s.defaultStage && 'Default',
    idx === s.shiftStage && 'DPI Shift',
    s.reportRateHz && `${s.reportRateHz} Hz (${1000 / s.reportRateHz} ms)`,
  ].filter(Boolean);
  $('hero-dpi-meta').textContent = roles.join(' · ');
}

function renderDpiView() {
  renderDpiInspector();
  renderDpiHeroAndTrack();
}

function renderDpiHeroAndTrack() {
  const s = state.edited;
  const idx = state.selectedStage;
  renderDpiHeroReadout();

  const ticks = $('dpi-track-ticks');
  if (!ticks.childElementCount) {
    ticks.replaceChildren(...[100, 400, 800, 1600, 3200, 6400, 12800, 25600].map(v => {
      const t = el('span', { textContent: v.toLocaleString('en-US') });
      t.style.left = `${dpiToPct(v)}%`;
      return t;
    }));
  }

  const track = $('dpi-track');
  track.replaceChildren(...s.dpiStages.map((v, i) => {
    const pin = el(
      'button',
      { type: 'button', className: 'dpi-pin' },
      el('span', { className: 'dpi-pin-label', textContent: String(v) }),
      el('span', { className: 'dpi-pin-diamond' }),
    );
    pin.style.left = `${dpiToPct(v)}%`;
    pin.dataset.default = String(i === s.defaultStage);
    pin.dataset.shift = String(i === s.shiftStage);
    pin.dataset.selected = String(i === idx);
    pin.setAttribute('aria-label', `Stage ${i + 1}: ${v} DPI`);

    // Keyboard: arrows move 50 DPI (Shift: 200), Home/End jump to the ends.
    pin.addEventListener('keydown', e => {
      const step = e.shiftKey ? 200 : DPI.step;
      const moves = { ArrowLeft: -step, ArrowDown: -step, ArrowRight: step, ArrowUp: step };
      let next;
      if (e.key in moves) next = snapDpi(s.dpiStages[i] + moves[e.key]);
      else if (e.key === 'Home') next = DPI.min;
      else if (e.key === 'End') next = DPI.max;
      else return;
      e.preventDefault();
      state.selectedStage = i;
      if (!state.readOnly) s.dpiStages[i] = next;
      renderDpiView();
      renderSaveBar();
      $('dpi-track').children[i]?.focus();
    });
    pin.addEventListener('click', () => {
      if (state.selectedStage === i) return;
      state.selectedStage = i;
      renderDpiView();
      $('dpi-track').children[i]?.focus();
    });

    pin.addEventListener('pointerdown', e => {
      const changedSelection = state.selectedStage !== i;
      state.selectedStage = i;
      if (state.readOnly) { renderDpiView(); return; }
      if (changedSelection) {
        for (const p of track.children) p.dataset.selected = String(p === pin);
        renderDpiInspector();
        renderDpiHeroReadout();
      }
      pin.setPointerCapture(e.pointerId);
      const rect = track.getBoundingClientRect();
      const move = ev => {
        const pct = ((ev.clientX - rect.left) / rect.width) * 100;
        const next = pctToDpi(pct);
        if (next !== s.dpiStages[i]) {
          s.dpiStages[i] = next;
          pin.style.left = `${dpiToPct(next)}%`;
          pin.querySelector('.dpi-pin-label').textContent = String(next);
          $('hero-dpi-readout').textContent = `${next} DPI`;
          const inp = $('selected-stage-card').querySelector('input[type="number"]');
          if (inp) inp.value = String(next);
          renderSaveBar();
        }
      };
      const up = () => {
        pin.removeEventListener('pointermove', move);
        pin.removeEventListener('pointerup', up);
        pin.removeEventListener('pointercancel', up);
        renderDpiView();
      };
      pin.addEventListener('pointermove', move);
      pin.addEventListener('pointerup', up);
      pin.addEventListener('pointercancel', up);
    });
    return pin;
  }));
}

function removeStage(i) {
  const s = state.edited;
  s.dpiStages.splice(i, 1);
  const fix = idx => (idx > i ? idx - 1 : Math.min(idx, s.dpiStages.length - 1));
  s.defaultStage = fix(s.defaultStage);
  s.shiftStage = fix(s.shiftStage);
  state.selectedStage = Math.min(state.selectedStage, s.dpiStages.length - 1);
  renderDpiView();
  renderSaveBar();
}

// ---------- TAB 2: Assignments (Buttons) ----------

const ACTION_GROUPS = [
  ['mouse', 'Mouse', Object.entries(MOUSE_BUTTONS).map(([n, label]) => ({ label, binding: { kind: 'mouse', button: Number(n) } }))],
  ['dpi', 'DPI', [3, 4, 5, 7, 6].map(a => ({ label: SPECIALS[a], binding: { kind: 'special', action: a } }))],
  ['scroll', 'Scroll', [1, 2].map(a => ({ label: SPECIALS[a], binding: { kind: 'special', action: a } }))],
  ['profile', 'Profiles & G-Shift', [8, 9, 10, 11].map(a => ({ label: SPECIALS[a], binding: { kind: 'special', action: a } }))],
  ['media', 'Media', Object.entries(MEDIA).map(([u, label]) => ({ label, binding: { kind: 'media', usage: Number(u) } }))],
];

function renderButtonsView() {
  const list = state.edited[state.layer];
  const orig = state.original[state.layer];
  const count = buttonCount();
  const idx = Math.min(state.selectedButton, count - 1);
  const cur = list[idx];
  const changed = !equal(orig[idx], cur);
  const ro = state.readOnly;

  // Layer tabs
  const normalDiff = state.edited.buttons.slice(0, count).filter((b, i) => !equal(b, state.original.buttons[i])).length;
  const gshiftDiff = state.edited.gshiftButtons.slice(0, count).filter((b, i) => !equal(b, state.original.gshiftButtons[i])).length;
  $('tab-normal').textContent = normalDiff ? `Normal (${normalDiff})` : 'Normal';
  $('tab-gshift').textContent = gshiftDiff ? `G-Shift (${gshiftDiff})` : 'G-Shift';
  $('tab-normal').setAttribute('aria-selected', String(state.layer === 'buttons'));
  $('tab-gshift').setAttribute('aria-selected', String(state.layer === 'gshiftButtons'));

  // Selected button card
  const head = el('div', { className: 'sel-btn-head' }, el('span', { className: 'sel-btn-slot', textContent: `${slotName(idx)} · ${state.layer === 'buttons' ? 'Normal' : 'G-Shift'}` }));
  if (changed && !ro) {
    const rev = el('button', { type: 'button', className: 'icon-btn', innerHTML: UNDO, title: 'Undo this button' });
    rev.addEventListener('click', () => { list[idx] = clone(orig[idx]); renderButtonsView(); renderSaveBar(); });
    head.append(rev);
  }
  $('selected-button-card').replaceChildren(
    head,
    el('div', { className: 'sel-btn-val', textContent: bindingLabel(cur) }),
  );

  $('btn-assign-keys').disabled = ro;
  $('btn-disable-button').disabled = ro || cur.kind === 'disabled';

  // Category pills
  const cats = [['all', 'All'], ...ACTION_GROUPS.map(([id, label]) => [id, label])];
  $('action-cats').replaceChildren(...cats.map(([id, label]) => {
    const b = el('button', { type: 'button', className: 'cat-pill', textContent: label });
    b.setAttribute('role', 'tab');
    b.setAttribute('aria-selected', String(state.actionCat === id));
    b.addEventListener('click', () => { state.actionCat = id; renderButtonsView(); });
    return b;
  }));

  // Filtered action list
  const q = state.actionQuery.trim().toLowerCase();
  const items = [];
  for (const [gid, glabel, actions] of ACTION_GROUPS) {
    if (state.actionCat !== 'all' && state.actionCat !== gid) continue;
    for (const a of actions) {
      if (q && !a.label.toLowerCase().includes(q) && !glabel.toLowerCase().includes(q)) continue;
      const active = equal(cur, a.binding);
      const btn = el(
        'button',
        { type: 'button', className: 'action-item', disabled: ro },
        el('span', { textContent: a.label }),
        el('small', { textContent: glabel }),
      );
      btn.setAttribute('aria-current', String(active));
      btn.addEventListener('click', () => { list[idx] = clone(a.binding); renderButtonsView(); renderSaveBar(); });
      items.push(el('li', {}, btn));
    }
  }
  $('action-list').replaceChildren(...items);

  // Mouse schematic + left/right callout columns
  $('mouse-buttons-figure').innerHTML = g502Svg({ highlightSlot: idx });
  const leftSlots = [0, 3, 4, 5, 6, 7].filter(i => i < count);
  const rightSlots = [1, 2, 8, 9, 10, 11, 12, 13, 14, 15].filter(i => i < count);

  const makeCallout = i => {
    const b = list[i];
    const isChanged = !equal(orig[i], b);
    const btn = el(
      'button',
      { type: 'button', className: 'callout-btn' },
      el('div', {}, el('span', { className: 'callout-slot', textContent: slotName(i) }), el('span', { className: 'callout-action', textContent: bindingLabel(b) })),
      el('span', { className: 'callout-idx', textContent: String(i + 1).padStart(2, '0') }),
    );
    btn.setAttribute('aria-current', String(i === idx));
    btn.dataset.changed = String(isChanged);
    btn.addEventListener('click', () => { state.selectedButton = i; renderButtonsView(); });
    return el('li', {}, btn);
  };

  $('callouts-left').replaceChildren(...leftSlots.map(makeCallout));
  $('callouts-right').replaceChildren(...rightSlots.map(makeCallout));
}

// ---------- TAB 3: LIGHTSYNC (Lighting) ----------

const EFFECTS = [['off', 'Off'], ['fixed', 'Fixed'], ['breathing', 'Breathing'], ['cycle', 'Colour cycle']];

function defaultsFor(kind, prev) {
  const color = prev.color ?? [0, 184, 252];
  if (kind === 'fixed') return { kind, color };
  if (kind === 'breathing') return { kind, color, periodMs: prev.periodMs ?? 4000, brightness: prev.brightness ?? 100 };
  if (kind === 'cycle') return { kind, periodMs: prev.periodMs ?? 10000, brightness: prev.brightness ?? 100 };
  return { kind: 'off' };
}

function renderLightingView() {
  const zones = state.edited.lighting;
  const zIdx = Math.min(state.selectedZone, zones.length - 1);
  const z = zones[zIdx];
  const orig = state.original.lighting[zIdx];
  const ro = state.readOnly;

  $('btn-sync-zones').hidden = ro || zones.length < 2 || equal(zones[0], zones[1]);

  // Zone tabs in inspector
  $('zone-tabs').replaceChildren(...zones.map((zn, i) => {
    const dot = el('span', { className: 'zone-dot' });
    if (zn.kind === 'cycle') dot.innerHTML = CYCLE_SVG;
    else dot.style.background = zn.color ? rgbToHex(zn.color) : 'transparent';
    const b = el(
      'button',
      { type: 'button', className: 'zone-tab' },
      el('div', {}, el('span', { className: 'zone-tab-name', textContent: `Zone ${i + 1}` }), el('span', { className: 'zone-tab-sub', textContent: zn.kind === 'fixed' ? rgbToHex(zn.color) : zn.kind })),
      dot,
    );
    b.setAttribute('role', 'tab');
    b.setAttribute('aria-selected', String(i === zIdx));
    b.addEventListener('click', () => { state.selectedZone = i; renderLightingView(); });
    return b;
  }));

  // Zone controls
  const card = el('div', { className: 'inspector-card' });
  const choices = [...EFFECTS];
  if (orig.kind === 'raw') choices.push(['raw', 'Keep as is']);
  const effGrid = el('div', { className: 'effect-grid', role: 'radiogroup', 'aria-label': `Zone ${zIdx + 1} effect` }, ...choices.map(([kind, label]) => {
    const b = el('button', { type: 'button', className: 'effect-btn', textContent: label, disabled: ro });
    b.setAttribute('role', 'radio');
    b.setAttribute('aria-checked', String(z.kind === kind));
    b.addEventListener('click', () => {
      zones[zIdx] = kind === 'raw' ? clone(orig) : z.kind === kind ? z : defaultsFor(kind, z);
      renderLightingView();
      renderSaveBar();
    });
    return b;
  }));
  card.append(el('h2', { textContent: 'Effect' }), effGrid);

  if (z.kind === 'raw') {
    card.append(el('p', { className: 'hint', textContent: 'An effect this app doesn’t decode. It stays byte-for-byte intact unless you choose another effect.' }));
  }

  if (z.color) {
    const currentHex = rgbToHex(z.color);
    const pick = el('input', { type: 'color', value: currentHex.toLowerCase(), disabled: ro });
    pick.setAttribute('aria-label', `Zone ${zIdx + 1} colour`);
    const hexInput = el('input', { type: 'text', className: 'hex-input', value: currentHex, maxLength: 7, spellcheck: false, disabled: ro });
    hexInput.setAttribute('aria-label', `Zone ${zIdx + 1} hex colour`);

    pick.addEventListener('input', () => {
      z.color = hexToRgb(pick.value);
      hexInput.value = pick.value.toUpperCase();
      renderLightingHero();
      renderSaveBar();
    });
    pick.addEventListener('change', () => { renderLightingView(); renderSaveBar(); });
    hexInput.addEventListener('change', () => {
      const cleaned = hexInput.value.trim().replace(/^#?/, '#');
      if (/^#[0-9A-Fa-f]{6}$/.test(cleaned)) { z.color = hexToRgb(cleaned); renderLightingView(); renderSaveBar(); }
      else hexInput.value = rgbToHex(z.color);
    });

    const palette = el('div', { className: 'palette' }, ...QUICK_COLORS.map(([name, hex]) => {
      const dot = el('button', { type: 'button', className: 'palette-dot', title: `${name} (${hex})`, disabled: ro });
      dot.style.background = hex;
      dot.setAttribute('aria-label', name);
      dot.setAttribute('aria-pressed', String(currentHex === hex));
      dot.addEventListener('click', () => { z.color = hexToRgb(hex); renderLightingView(); renderSaveBar(); });
      return dot;
    }));

    card.append(el('h2', { textContent: 'Colour' }), el('div', { className: 'color-row' }, pick, hexInput), palette);
  }

  if ('brightness' in z) {
    card.append(
      slider('Brightness', 1, 100, 1, z.brightness, v => `${v}%`, v => { z.brightness = v; renderLightingHero(); }, ro),
      slider('Rate (one cycle)', 1, 20, 1, Math.round(z.periodMs / 1000), v => `${v} s`, v => { z.periodMs = v * 1000; renderLightingHero(); }, ro),
    );
  }
  $('zone-controls').replaceChildren(card);
  renderLightingHero();
}

function renderLightingHero() {
  const zones = state.edited.lighting;
  const fig = $('mouse-lighting-figure');
  if (!fig.querySelector('svg')) {
    fig.innerHTML = g502Svg({ lighting: zones });
    for (const node of fig.querySelectorAll('[data-zone]')) {
      node.addEventListener('click', () => {
        state.selectedZone = Number(node.dataset.zone);
        renderLightingView();
      });
    }
  }
  for (const node of fig.querySelectorAll('[data-zone]')) {
    const zn = zones[Number(node.dataset.zone)];
    if (!zn) continue;
    const fill = zn.kind === 'off' ? '#232730'
      : zn.kind === 'fixed' || zn.kind === 'breathing' ? rgbToHex(zn.color)
      : zn.kind === 'cycle' ? '#00b8fc'
      : 'var(--accent)';
    node.setAttribute('fill', fill);
    node.classList.toggle('breathing', zn.kind === 'breathing');
    node.classList.toggle('cycling', zn.kind === 'cycle');
    if (zn.kind === 'breathing') {
      node.style.setProperty('--breath-dur', `${zn.periodMs / 1000}s`);
      node.style.setProperty('--rgb-max', String(Math.max(0.25, zn.brightness / 100)));
      node.style.removeProperty('--cycle-dur');
    } else if (zn.kind === 'cycle') {
      node.style.setProperty('--cycle-dur', `${zn.periodMs / 1000}s`);
      node.style.removeProperty('--breath-dur');
      node.style.removeProperty('--rgb-max');
    } else {
      node.style.removeProperty('--breath-dur');
      node.style.removeProperty('--rgb-max');
      node.style.removeProperty('--cycle-dur');
    }
  }
  $('lighting-legend').replaceChildren(...zones.map((zn, i) => {
    const dot = el('span', { className: 'zone-dot' });
    if (zn.kind === 'cycle') dot.innerHTML = CYCLE_SVG;
    else dot.style.background = zn.color ? rgbToHex(zn.color) : 'transparent';
    const pill = el('button', { type: 'button', className: 'light-pill' }, dot, el('span', { textContent: `Zone ${i + 1}: ${lightingLabel(zn)}` }));
    pill.setAttribute('aria-selected', String(i === state.selectedZone));
    pill.addEventListener('click', () => { state.selectedZone = i; renderLightingView(); });
    return pill;
  }));
}

function slider(label, min, max, step, value, fmt, set, disabled) {
  const out = el('span', { className: 'value', textContent: fmt(value) });
  const input = el('input', { type: 'range', min, max, step, value, disabled });
  input.setAttribute('aria-label', label);
  input.addEventListener('input', () => { set(Number(input.value)); out.textContent = fmt(Number(input.value)); renderSaveBar(); });
  input.addEventListener('change', () => { renderLightingView(); renderSaveBar(); });
  return el('label', { className: 'field' }, el('span', {}, label, out), input);
}

// ---------- TAB 4: Raw Bytes ----------

function renderRaw() {
  const raw = state.raw;
  const lines = [];
  for (let o = 0; o < raw.length; o += 16) {
    const hex = raw.slice(o, o + 16).map(b => b.toString(16).toUpperCase().padStart(2, '0')).join(' ');
    lines.push(`${o.toString(16).toUpperCase().padStart(2, '0')}  ${hex}`);
  }
  $('raw-bytes').textContent = lines.join('\n');
}

// ---------- Keycap Modal ----------

const KEY_CHOICES = Object.entries(USAGE_NAME)
  .map(([usage, label]) => [Number(usage), label])
  .sort((a, b) => a[1].localeCompare(b[1], undefined, { numeric: true }));

function captureKeys() {
  const dlg = $('keycap');
  const preview = $('keycap-preview');
  const ok = $('keycap-ok');
  const keySel = $('keycap-key');
  const modBoxes = [
    [$('keycap-mod-ctrl'), MOD.ctrl],
    [$('keycap-mod-shift'), MOD.shift],
    [$('keycap-mod-alt'), MOD.alt],
    [$('keycap-mod-win'), MOD.win],
  ];
  if (keySel.options.length === 0) {
    keySel.append(
      el('option', { value: '', textContent: 'Choose a key…' }),
      ...KEY_CHOICES.map(([usage, label]) => el('option', { value: String(usage), textContent: label })),
    );
  }
  let picked = null;
  const syncManual = (modifiers, usage) => {
    for (const [box, bit] of modBoxes) box.checked = Boolean(modifiers & bit);
    keySel.value = usage ? String(usage) : '';
  };
  const updatePicked = (modifiers, usage) => {
    if (!usage) {
      picked = null;
      const mods = modifierNames(modifiers);
      preview.textContent = mods.length ? `${mods.join(' + ')} + …` : 'Waiting…';
      ok.disabled = true;
      return;
    }
    picked = { kind: 'key', modifiers, key: usage };
    preview.textContent = [...modifierNames(modifiers), USAGE_NAME[usage]].join(' + ');
    ok.disabled = false;
  };
  const onManual = () => {
    const modifiers = modBoxes.reduce((acc, [box, bit]) => (box.checked ? acc | bit : acc), 0);
    const usage = Number(keySel.value) || 0;
    updatePicked(modifiers, usage);
  };
  syncManual(0, 0);
  updatePicked(0, 0);
  const onKey = e => {
    if (e.target.closest('.keycap-manual')) return;
    if (e.code === 'Escape' && !e.ctrlKey && !e.shiftKey && !e.altKey && !e.metaKey) return;
    e.preventDefault();
    const modifiers = (e.ctrlKey ? MOD.ctrl : 0) | (e.shiftKey ? MOD.shift : 0) | (e.altKey ? MOD.alt : 0) | (e.metaKey ? MOD.win : 0);
    const usage = KEY_USAGE[e.code];
    if (!usage) {
      syncManual(modifiers, 0);
      const mods = modifierNames(modifiers);
      preview.textContent = mods.length ? `${mods.join(' + ')} + …` : 'That key can’t be assigned';
      return;
    }
    syncManual(modifiers, usage);
    updatePicked(modifiers, usage);
  };
  dlg.addEventListener('keydown', onKey);
  keySel.addEventListener('change', onManual);
  for (const [box] of modBoxes) box.addEventListener('change', onManual);
  dlg.returnValue = '';
  dlg.showModal();
  return new Promise(resolve => dlg.addEventListener('close', () => {
    dlg.removeEventListener('keydown', onKey);
    keySel.removeEventListener('change', onManual);
    for (const [box] of modBoxes) box.removeEventListener('change', onManual);
    resolve(dlg.returnValue === 'ok' ? picked : null);
  }, { once: true }));
}

// ---------- Save Bar & Actions ----------

function renderSaveBar() {
  const changes = dirty() ? summarizeChanges(state.original, state.edited, buttonCount()) : [];
  $('savebar').hidden = changes.length === 0 || state.readOnly;
  $('save-summary').textContent = changes.length === 1 ? '1 unsaved change' : `${changes.length} unsaved changes`;
  $('save-detail').textContent = changes.slice(0, 2).join(' · ') + (changes.length > 2 ? ` · +${changes.length - 2} more` : '');
}

async function save() {
  if (state.busy || !state.original || !state.edited) return;
  const changes = summarizeChanges(state.original, state.edited, buttonCount());
  if (!changes.length) return;
  const go = await ask({
    title: `Save to ${profileName(state.address)}?`,
    items: changes,
    note: 'The profile on the mouse is backed up first, so you can undo this from Backups.',
    ok: 'Save to mouse',
  });
  if (!go) return;
  busy(async () => {
    $('btn-save').disabled = true;
    $('btn-save').textContent = 'Saving…';
    try {
      const res = await api.saveProfile(state.address, state.original, state.edited);
      if (res.bytesChanged === 0) toast('Nothing changed on the mouse.');
      else toast(`Saved to ${profileName(state.address)}.${res.reloaded ? ' The mouse is using it now.' : ''} Old copy saved in Backups.`);
      await loadProfile(state.address);
      await loadBackups();
    } finally {
      $('btn-save').disabled = false;
      $('btn-save').textContent = 'Save to mouse';
    }
  });
}

async function restoreBackup(b) {
  if (state.busy) return;
  const when = new Date(b.savedAt * 1000).toLocaleString();
  const go = await ask({
    title: `Restore ${profileName(b.address)} from ${when}?`,
    note: 'What’s on the mouse now is backed up first.',
    ok: 'Restore backup',
  });
  if (!go) return;
  busy(async () => {
    await api.restoreBackup(b.file);
    toast(`Restored ${profileName(b.address)}.`);
    if (!state.info) {
      await refresh();
      return;
    }
    if (b.address === state.address) await loadProfile(b.address);
    await loadBackups();
  });
}

// ---------- Wiring ----------

for (const btn of document.querySelectorAll('.rail-tab')) {
  btn.addEventListener('click', () => { state.tab = btn.dataset.tab; renderWorkspace(); });
}

$('btn-refresh').addEventListener('click', async () => {
  if (dirty() && !(await ask({ title: 'Discard your changes?', note: 'Refresh reads the profile from the mouse again.', ok: 'Discard changes' }))) return;
  busy(refresh);
});
$('btn-backups').addEventListener('click', () => $('backups-dlg').showModal());
$('btn-onboard').addEventListener('click', () => busy(async () => {
  await api.setOnboardMode(true);
  toast('The mouse now uses its own memory.');
  await refresh();
}));
$('btn-activate').addEventListener('click', () => busy(async () => {
  const addr = state.address;
  await api.setCurrentProfile(addr);
  state.info.currentProfile = addr;
  toast(`${profileName(addr)} is now active on the mouse.`);
  renderTopbar();
}));
$('btn-add-stage').addEventListener('click', () => {
  const s = state.edited;
  if (state.readOnly || s.dpiStages.length >= 5) return;
  const last = s.dpiStages[s.dpiStages.length - 1] ?? 800;
  s.dpiStages.push(snapDpi(last >= DPI.max ? last - 400 : last + 400));
  state.selectedStage = s.dpiStages.length - 1;
  renderDpiView();
  renderSaveBar();
});
$('tab-normal').addEventListener('click', () => { state.layer = 'buttons'; renderButtonsView(); });
$('tab-gshift').addEventListener('click', () => { state.layer = 'gshiftButtons'; renderButtonsView(); });
$('action-search').addEventListener('input', e => { state.actionQuery = e.target.value; renderButtonsView(); });
$('btn-assign-keys').addEventListener('click', async () => {
  if (state.readOnly) return;
  const key = await captureKeys();
  if (key) { state.edited[state.layer][state.selectedButton] = key; renderButtonsView(); renderSaveBar(); }
});
$('btn-disable-button').addEventListener('click', () => {
  if (state.readOnly) return;
  state.edited[state.layer][state.selectedButton] = { kind: 'disabled' };
  renderButtonsView();
  renderSaveBar();
});
$('btn-sync-zones').addEventListener('click', () => {
  if (state.readOnly || state.edited.lighting.length < 2) return;
  state.edited.lighting[1] = clone(state.edited.lighting[0]);
  renderLightingView();
  renderSaveBar();
});
$('btn-undo').addEventListener('click', () => { if (state.busy || !state.original) return; state.edited = clone(state.original); renderWorkspace(); });
$('btn-save').addEventListener('click', save);

window.addEventListener('keydown', e => {
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's' && dirty() && !state.readOnly && !$('confirm').open && !$('keycap').open) {
    e.preventDefault();
    save();
  }
});
window.addEventListener('beforeunload', e => { if (dirty()) e.preventDefault(); });

$('preview-badge').hidden = !isPreview;
busy(refresh);
