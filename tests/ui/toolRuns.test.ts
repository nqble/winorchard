/** Updating the System tab's tools: a live log that never loses or repeats a line, and what a run leaves to read. */
import assert from 'node:assert/strict';
import test from 'node:test';
import type { RunState, ToolRunsView } from '../../ui/bindings';
import { addPart } from '../../ui/system/logParts.ts';
import { newerRuns, progressText, runsNeedAttention, runsStatus } from '../../ui/system/toolRuns.ts';

const part = (revision: number, first: number, from: number, lines: string[]) => ({ revision, first, from, lines });

test('a part replaces the line that was still being written and adds the new ones', () => {
  const log = part(1, 0, 0, ['Updating', 'Downloading 10%']);
  const next = addPart(log, part(2, 0, 1, ['Downloading 100%', 'Done']));
  assert.deepEqual(next?.lines, ['Updating', 'Downloading 100%', 'Done']);
});

test('lines dropped from the start of a long log go here too', () => {
  const next = addPart(part(1, 0, 0, ['a', 'b', 'c']), part(2, 2, 3, ['d']));
  assert.deepEqual(next, part(2, 2, 2, ['c', 'd']));
  const jumped = addPart(part(1, 0, 0, ['a', 'b', 'c']), part(2, 9, 9, ['j', 'k']));
  assert.deepEqual(jumped?.lines, ['j', 'k'], 'more new lines than the log keeps');
});

test('a part that came twice changes nothing, and a missing one is noticed', () => {
  const log = part(3, 0, 0, ['a']);
  assert.equal(addPart(log, part(3, 0, 0, ['a'])), log);
  assert.equal(addPart(log, part(5, 0, 1, ['c'])), null);
});

function runs(running: boolean, ...states: RunState[]): ToolRunsView {
  const items = states.map((state, index) => ({ id: `tool${index}`, name: `Tool ${index}`, state }));
  return { revision: 1, items, running, stopping: false };
}

test('an ended run needs attention only when a tool failed', () => {
  assert.equal(runsNeedAttention(runs(false)), false);
  assert.equal(runsNeedAttention(runs(false, 'done', 'stopped')), false, 'the user stopped it themself');
  assert.equal(runsNeedAttention(runs(false, 'failed', 'done')), true);
  assert.equal(runsNeedAttention(runs(true, 'failed', 'running')), false, 'still running');
});

test('the progress counts tools that ended, however they ended', () => {
  const view = runs(true, 'done', 'failed', 'running', 'waiting');
  assert.equal(progressText(view), '2 of 4 finished');
  assert.equal(runsStatus(view), 'Updating Tool 2 · 2 of 4 finished');
  assert.equal(runsStatus(runs(true, 'running')), 'Updating Tool 0');
});

test('an older picture never replaces a newer one', () => {
  const newest = { ...runs(false, 'done'), revision: 4 };
  assert.equal(newerRuns(newest, { ...runs(true, 'running'), revision: 3 }), newest);
});
