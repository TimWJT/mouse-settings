import { test } from 'node:test';
import { deepStrictEqual as assertEquals } from 'node:assert/strict';
import sample from '../src/sample-profile.json' with { type: 'json' };
import { ok } from 'node:assert/strict';
import { bindingLabel, summarizeChanges, snapDpi, KEY_USAGE, clone, rgbToHex, hexToRgb, equal, macroBinding, findMacro, macroProblems, maxMacroSteps, partnerStep } from '../src/model.js';

test('sample bindings get readable labels', () => {
  assertEquals(bindingLabel(sample.buttons[0]), 'Left click');
  assertEquals(bindingLabel(sample.buttons[5]), ']');
  assertEquals(bindingLabel(sample.buttons[6]), 'Alt + Tab');
  assertEquals(bindingLabel(sample.buttons[8]), 'Cycle profiles');
  assertEquals(bindingLabel(sample.buttons[11]), 'Does nothing');
  assertEquals(bindingLabel({ kind: 'raw', bytes: [0, 1, 0, 64] }), 'Unknown (00 01 00 40)');
});

test('key map matches HID usage ids', () => {
  assertEquals(KEY_USAGE.KeyA, 0x04);
  assertEquals(KEY_USAGE.KeyZ, 0x1d);
  assertEquals(KEY_USAGE.Digit1, 0x1e);
  assertEquals(KEY_USAGE.Digit0, 0x27);
  assertEquals(KEY_USAGE.Tab, 0x2b);
  assertEquals(KEY_USAGE.F1, 0x3a);
  assertEquals(KEY_USAGE.F12, 0x45);
  assertEquals(KEY_USAGE.F13, 0x68);
  assertEquals(KEY_USAGE.Numpad1, 0x59);
  assertEquals(KEY_USAGE.Numpad9, 0x61);
});

test('change summary lists only what changed', () => {
  assertEquals(summarizeChanges(sample, clone(sample)), []);
  const after = clone(sample);
  after.reportRateHz = 1000;
  after.dpiStages[2] = 1600;
  after.buttons[3] = { kind: 'special', action: 3 };
  after.lighting[0] = { kind: 'off' };
  assertEquals(summarizeChanges(sample, after), [
    'Polling rate: 500 → 1000 Hz',
    'DPI stages: 300, 550, 900 → 300, 550, 1600',
    'Starting DPI: 900 → 1600',
    'Sniper DPI: 900 → 1600',
    'Back button: Back → DPI up',
    'Lighting zone 1: Colour #FF0004 → Off',
  ]);
});

test('change summary reports stage index changes even with equal DPIs', () => {
  const base = clone(sample);
  base.dpiStages = [800, 800, 1600];
  base.defaultStage = 0;
  base.shiftStage = 0;
  const after = clone(base);
  after.defaultStage = 1;
  after.shiftStage = 1;
  assertEquals(summarizeChanges(base, after), [
    'Starting DPI: Stage 1 → Stage 2 (800 DPI)',
    'Sniper DPI: Stage 1 → Stage 2 (800 DPI)',
  ]);
});

test('DPI snaps to the sensor range in 50s', () => {
  assertEquals(snapDpi(1624), 1600);
  assertEquals(snapDpi(1625), 1650);
  assertEquals(snapDpi(5), 100);
  assertEquals(snapDpi(99999), 25600);
  assertEquals(snapDpi('abc'), 100);
});

test('colour hex round trip', () => {
  assertEquals(rgbToHex([255, 0, 4]), '#FF0004');
  assertEquals(hexToRgb('#ff0004'), [255, 0, 4]);
});

test('equal ignores key order', () => {
  ok(equal({ kind: 'macro', sector: 6, offset: 48 }, { offset: 48, kind: 'macro', sector: 6 }));
  ok(!equal({ kind: 'macro', sector: 6, offset: 48 }, { kind: 'macro', sector: 6, offset: 48, id: 6 }));
  ok(equal([{ a: 1, b: [1, 2] }], [{ b: [1, 2], a: 1 }]));
  ok(!equal([1, 2], [2, 1]));
});

test('macro bindings point at the macro sector and are labelled by name', () => {
  const macros = [{ id: 6, offset: 48, name: 'Copy', mode: 'once', steps: [] }];
  assertEquals(macroBinding(macros[0]), { kind: 'macro', sector: 6, offset: 48 });
  assertEquals(bindingLabel({ kind: 'macro', sector: 6, offset: 48 }, macros), 'Macro: Copy');
  assertEquals(bindingLabel({ kind: 'macro', sector: 9, offset: 64 }, macros), "G Hub macro (9:64), can't edit here");
  assertEquals(findMacro({ kind: 'macro', sector: 9, offset: 64 }, macros), undefined);
  const after = clone(sample);
  after.buttons[3] = macroBinding(macros[0]);
  ok(summarizeChanges(sample, after, 11, macros)[0].endsWith('→ Macro: Copy'));
});

test('macro checks match the Rust rules', () => {
  const m = steps => ({ name: 'A', mode: 'once', steps });
  assertEquals(macroProblems(m([{ kind: 'keyDown', code: 6, modifiers: 1 }, { kind: 'keyUp', code: 6, modifiers: 1 }])), []);
  ok(macroProblems(m([{ kind: 'keyDown', code: 6, modifiers: 1 }]))[0].includes('never released'));
  ok(macroProblems(m([{ kind: 'keyUp', code: 6, modifiers: 0 }]))[0].includes('never pressed'));
  ok(macroProblems(m([{ kind: 'keyDown', code: 6, modifiers: 1 }, { kind: 'keyUp', code: 6, modifiers: 0 }]))[0].includes('different modifier'));
  ok(macroProblems(m([{ kind: 'delay', ms: 0 }]))[0].includes('1 to 65535'));
  ok(macroProblems({ ...m([{ kind: 'delay', ms: 1 }]), name: 'é'.repeat(17) })[0].includes('32 bytes'));
  assertEquals(maxMacroSteps('once'), 68);
  assertEquals(maxMacroSteps('hold'), 68);
  ok(macroProblems(m(Array(69).fill({ kind: 'delay', ms: 1 })))[0].includes('At most 68'));
});

test('removing a key step finds its partner', () => {
  const steps = [
    { kind: 'keyDown', code: 6, modifiers: 1 }, { kind: 'delay', ms: 5 }, { kind: 'keyUp', code: 6, modifiers: 1 },
  ];
  assertEquals(partnerStep(steps, 0), 2);
  assertEquals(partnerStep(steps, 2), 0);
  assertEquals(partnerStep(steps, 1), -1);
});

test('modifier keys alone have no key usage', () => {
  for (const code of ['ControlLeft', 'ShiftLeft', 'AltLeft', 'MetaLeft', 'ControlRight']) assertEquals(KEY_USAGE[code], undefined);
});
