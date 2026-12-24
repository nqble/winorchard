/** A tool's live log never loses or repeats a line. */
import assert from 'node:assert/strict';
import test from 'node:test';
import { addPart } from '../../ui/tools/logParts.ts';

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

test('a log that starts over drops the last run', () => {
  const next = addPart(part(4, 2, 2, ['old', 'lines']), part(5, 0, 0, []));
  assert.deepEqual(next, part(5, 0, 0, []));
});
