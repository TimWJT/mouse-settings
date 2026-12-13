// Checks every call the page makes to the desktop app against the Rust commands in
// src-tauri/src/main.rs: command name registered, argument names (camelCase, Tauri's rule)
// and the macro payload shapes serde expects. This is what broke macros in Dec 2026.
import { test } from 'node:test';
import { deepStrictEqual as assertEquals, ok } from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { makeLiveApi } from '../src/api-live.js';
import { macroBinding, MACRO_OFFSET } from '../src/model.js';

const mainRs = readFileSync(new URL('../src-tauri/src/main.rs', import.meta.url), 'utf8');
const camel = s => s.replace(/_([a-z])/g, (_, c) => c.toUpperCase());

// name -> { argName: rustType }, from every #[tauri::command] fn.
const commands = {};
for (const [, name, params] of mainRs.matchAll(/#\[tauri::command\]\s*(?:async\s+)?fn\s+(\w+)\s*\(([^)]*)\)/g)) {
  const args = {};
  // Split on commas outside <...> (State<'_, App> has one).
  for (const p of params.split(/,(?![^<]*>)/).map(x => x.trim()).filter(Boolean)) {
    const [arg, type] = p.split(/:\s*/);
    // Tauri fills these in itself; the page doesn't pass them.
    if (type.startsWith('State<') || type === 'AppHandle') continue;
    args[camel(arg)] = type.trim();
  }
  commands[name] = args;
}
const handler = mainRs.match(/generate_handler!\[([^\]]*)\]/)[1].split(',').map(s => s.trim()).filter(Boolean);

const calls = [];
const api = makeLiveApi(async (cmd, args) => { calls.push({ cmd, args: args ?? {} }); return null; });

const macro = {
  id: null, name: 'Copy', mode: 'once', offset: MACRO_OFFSET,
  steps: [{ kind: 'keyDown', modifiers: 1, code: 6 }, { kind: 'delay', ms: 30 }, { kind: 'keyUp', modifiers: 1, code: 6 }],
};
const sampleArgs = {
  listMacros: [3], listBackups: [3], listMacroBackups: [3], backupAllProfiles: [3],
  readProfile: [1, 3], saveProfile: [1, {}, {}, 3], setOnboardMode: [true, 3], setCurrentProfile: [1, 3],
  restoreBackup: ['profile-1-1.bin', 3], saveMacro: [macro, 3], deleteMacro: [6, 3], restoreMacroBackup: ['macro-6-1.bin', 3],
  setSoftwareMode: [true, 3], setProfileCount: [2, 3], setAutostart: [true], allowClose: [true],
};

const jsType = { u8: 'number', u16: 'number', bool: 'boolean', String: 'string', Settings: 'object', Macro: 'object', 'u64': 'number' };

test('main.rs parses into commands', () => {
  ok(Object.keys(commands).length >= 12, Object.keys(commands).join(','));
  assertEquals(commands.save_macro, { macroDef: 'Macro', session: 'u64' });
});

test('every live API call matches a registered Rust command and its arguments', () => {
  for (const [fn, call] of Object.entries(api)) {
    calls.length = 0;
    call(...(sampleArgs[fn] ?? []));
    assertEquals(calls.length, 1, fn);
    const { cmd, args } = calls[0];
    ok(cmd in commands, `${fn}: no #[tauri::command] fn ${cmd}`);
    ok(handler.includes(cmd), `${fn}: ${cmd} isn't in generate_handler!`);
    assertEquals(Object.keys(args).sort(), Object.keys(commands[cmd]).sort(), `${fn} -> ${cmd} argument names`);
    for (const [name, value] of Object.entries(args)) {
      const want = jsType[commands[cmd][name]];
      ok(want, `${cmd}.${name}: add Rust type ${commands[cmd][name]} to jsType`);
      assertEquals(typeof value, want, `${cmd}.${name}`);
    }
  }
});

test('every Rust command is used by the page', () => {
  const used = new Set();
  for (const [fn, call] of Object.entries(api)) { calls.length = 0; call(...(sampleArgs[fn] ?? [])); used.add(calls[0].cmd); }
  assertEquals(handler.filter(c => !used.has(c)), []);
});

test('changes without a known mode run send session: null (rejected by required u64)', () => {
  calls.length = 0;
  api.saveProfile(1, {}, {});
  assertEquals(calls[0].args.session, null);
});

test('macro payloads have the shape serde expects', () => {
  calls.length = 0;
  api.saveMacro(macro);
  const sent = calls[0].args.macroDef;
  ok(sent.id === null || Number.isInteger(sent.id), 'id is a sector number or null, never a string');
  ok(['once', 'hold', 'toggle'].includes(sent.mode));
  for (const st of sent.steps) ok(['keyDown', 'keyUp', 'mouseDown', 'mouseUp', 'delay'].includes(st.kind), st.kind);
  // Same JSON as profile.rs's json_field_names_match_the_page test.
  assertEquals(macroBinding({ ...macro, id: 6 }), { kind: 'macro', sector: 6, offset: 48 });
});
