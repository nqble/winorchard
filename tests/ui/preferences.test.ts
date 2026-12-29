/** Regression tests for the list that feeds individual updates and Update all. */
import assert from 'node:assert/strict';
import test from 'node:test';
import {
  DEFAULT_PREFERENCES,
  packageKey,
  readPreferences,
  savePreferences,
  savedShortcuts,
  visibleUpdate,
} from '../../ui/settings/preferences.ts';
import { withTool } from '../../ui/tools/tools.ts';

const pkg = { name: 'Example', id: 'Example.App', source: 'winget', version: '1', available: '2' };

test('a skipped version is hidden until a different version is available', () => {
  const preferences = { ...DEFAULT_PREFERENCES, skipped: { [packageKey(pkg)]: '2' } };
  assert.equal(visibleUpdate(pkg, preferences), false);
  assert.equal(visibleUpdate({ ...pkg, available: '3' }, preferences), true);
});

test('self-updating preferences apply only to the same package and source', () => {
  const preferences = { ...DEFAULT_PREFERENCES, selfUpdating: [packageKey(pkg)] };
  assert.equal(visibleUpdate(pkg, preferences), false);
  assert.equal(visibleUpdate({ ...pkg, source: 'msstore' }, preferences), true);
});

test('a saved language is kept, and a missing or unknown one follows the system', () => {
  let stored = '{}';
  const navigatorBefore = Object.getOwnPropertyDescriptor(globalThis, 'navigator');
  Object.defineProperty(globalThis, 'localStorage', { value: { getItem: () => stored }, configurable: true });
  const setSystem = (tag: string) =>
    Object.defineProperty(globalThis, 'navigator', { value: { language: tag }, configurable: true });
  try {
    setSystem('en-US');
    assert.equal(readPreferences().language, 'en');
    setSystem('zh-Hans-CN');
    assert.equal(readPreferences().language, 'zh-Hans', 'first start follows Windows');
    setSystem('zh-Hant-TW');
    assert.equal(readPreferences().language, 'zh-Hant', 'first start follows Windows');
    stored = JSON.stringify({ language: 'zh-Hant' });
    assert.equal(readPreferences().language, 'zh-Hant');
    stored = JSON.stringify({ language: 'zh-Hans' });
    assert.equal(readPreferences().language, 'zh-Hans');
    setSystem('en-US');
    stored = JSON.stringify({ language: 'zh-CN' });
    assert.equal(readPreferences().language, 'zh-Hans', 'a language saved by 1.1.0 or older');
    stored = JSON.stringify({ language: 'zh-TW' });
    assert.equal(readPreferences().language, 'zh-Hant', 'the unreleased region tag');
    stored = JSON.stringify({ language: 'fr' });
    assert.equal(readPreferences().language, 'en', 'an unknown value falls back to the system');
  } finally {
    if (navigatorBefore) Object.defineProperty(globalThis, 'navigator', navigatorBefore);
    else delete (globalThis as { navigator?: unknown }).navigator;
  }
});

test('developer mode is off unless it was switched on', () => {
  let stored = '{}';
  Object.defineProperty(globalThis, 'localStorage', { value: { getItem: () => stored }, configurable: true });
  assert.equal(readPreferences().developerMode, false, 'settings saved before it existed');
  stored = JSON.stringify({ developerMode: true });
  assert.equal(readPreferences().developerMode, true);
});

test('new apps keep their shortcuts, without a question, unless that was changed', () => {
  let stored = '{}';
  Object.defineProperty(globalThis, 'localStorage', { value: { getItem: () => stored }, configurable: true });
  assert.deepEqual(savedShortcuts(), { desktop: true, startMenu: true });
  assert.equal(readPreferences().askShortcuts, false);
  stored = JSON.stringify({ desktopShortcuts: false, askShortcuts: true });
  assert.deepEqual(savedShortcuts(), { desktop: false, startMenu: true });
  assert.equal(readPreferences().askShortcuts, true);
});

test('the tools "Update all" leaves out are remembered after the window closed', () => {
  let stored = '{}';
  const storage = { getItem: () => stored, setItem: (_key: string, value: string) => (stored = value) };
  Object.defineProperty(globalThis, 'localStorage', { value: storage, configurable: true });
  assert.deepEqual(readPreferences().toolsOff, [], 'settings saved before it existed');
  assert.deepEqual(readPreferences().toolsOn, []);
  const choices = withTool(withTool(readPreferences(), 'scoop', false), 'tailscale', true);
  savePreferences({ ...readPreferences(), ...choices });
  assert.deepEqual(readPreferences().toolsOff, ['scoop']);
  assert.deepEqual(readPreferences().toolsOn, ['tailscale']);
});
