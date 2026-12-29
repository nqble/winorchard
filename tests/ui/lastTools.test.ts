/** The last list of tools: kept between windows, never sample tools, and a damaged one is ignored. */
import assert from 'node:assert/strict';
import { beforeEach, test } from 'node:test';
import { readLastTools, saveLastTools } from '../../ui/tools/lastTools.ts';

const TOOLS = [
  { id: 'scoop', name: 'Scoop', status: 'Ready' },
  { id: null, name: 'PowerShell Modules Update', status: 'Needs a terminal' },
];
let saved: string | null;
const dataset: { sampleMode?: string } = {};

beforeEach(() => {
  saved = null;
  delete dataset.sampleMode;
  Object.assign(globalThis, {
    document: { documentElement: { dataset } },
    localStorage: { getItem: () => saved, setItem: (_key: string, value: string) => (saved = value) },
  });
});

test('the list comes back as it was', () => {
  assert.equal(readLastTools(), undefined, 'nothing saved yet');
  saveLastTools(TOOLS);
  assert.deepEqual(readLastTools(), TOOLS);
});

test('sample tools are not kept, and real ones not shown among them', () => {
  saveLastTools(TOOLS);
  dataset.sampleMode = 'true';
  saveLastTools([]);
  assert.equal(readLastTools(), undefined);
  delete dataset.sampleMode;
  assert.deepEqual(readLastTools(), TOOLS);
});

test('a damaged or empty list is ignored', () => {
  for (const text of ['{', '[]', '{}', '[null]', '[{"id":1,"name":"x","status":"Ready"}]', '[{"id":"x"}]']) {
    saved = text;
    assert.equal(readLastTools(), undefined, text);
  }
});
