/** What the Left behind page says about each row, and in which group it is. */
import assert from 'node:assert/strict';
import test from 'node:test';
import type { Leftover } from '../../ui/bindings.ts';
import {
  canRemove,
  describeLeftover,
  failedText,
  findList,
  groupLeftovers,
  isInExplorer,
  removedText,
  sizeText,
  tickedAtFirst,
} from '../../ui/leftovers/leftoverState.ts';

const PLAYER = { name: 'Example', id: 'Example.Player', version: '1', available: null, source: 'winget' };

const item = (given: Partial<Leftover>): Leftover => ({
  number: 1,
  kind: 'folder',
  place: 'C:\\Example',
  reason: 'empty',
  program: null,
  bytes: null,
  problem: null,
  ...given,
});

test('only what is empty or opens nothing is "No longer used"', () => {
  const reasons = ['empty', 'opensNothing', 'installedHere', 'namedAfterApp'] as const;
  const { unused, data } = groupLeftovers(reasons.map((reason) => item({ reason })));
  assert.deepEqual(
    unused.map((one) => one.reason),
    ['empty', 'opensNothing'],
  );
  assert.deepEqual(
    data.map((one) => one.reason),
    ['installedHere', 'namedAfterApp'],
  );
});

test('ticked from the start is only what is no longer used, and the install folder has no box', () => {
  const items = (['empty', 'opensNothing', 'installedHere', 'namedAfterApp'] as const).map((reason, at) =>
    item({ number: at + 1, reason }),
  );
  assert.deepEqual(tickedAtFirst(items), [1, 2]);
  assert.deepEqual(items.map(canRemove), [true, true, false, true]);
});

test('the result says what went where, and what could not be done', () => {
  const key = item({ kind: 'registryKey' });
  assert.equal(removedText([]), '');
  assert.equal(removedText([key]), '1 item removed', 'the registry has no Recycle Bin');
  assert.equal(removedText([key, item({})]), '2 items removed. Files are in the Recycle Bin.');
  assert.equal(removedText([item({ problem: 'notInBin' })]), '1 item removed', 'the row says it is no longer there');
  const list = { number: 1, app: PLAYER, listedAs: 'Example', items: [item({})], removed: [key] };
  assert.equal(failedText(list), '');
  const stuck = item({ problem: 'inUse' });
  assert.equal(failedText({ ...list, items: [stuck, item({})] }), "1 item couldn't be removed.");
  assert.equal(failedText({ ...list, removed: [stuck, stuck] }), "2 items couldn't be put back.");
});

test('a row says what it is, why it is listed and how large', () => {
  assert.equal(describeLeftover(item({})), 'Empty folder');
  const startup = item({ kind: 'startup', reason: 'opensNothing', program: 'C:\\Example\\player.exe' });
  assert.equal(describeLeftover(startup), 'Startup entry · Opens player.exe, which is gone');
  const data = item({ reason: 'namedAfterApp', bytes: 12_400_000 });
  assert.equal(describeLeftover(data), 'Named after the app · 11.8 MB');
});

test('sizes read as in File Explorer', () => {
  assert.equal(sizeText(5), '0.1 KB');
  assert.equal(sizeText(1024 * 830), '830 KB');
  assert.equal(sizeText(3.24 * 1024 ** 3), '3.2 GB');
  assert.equal(sizeText(5000 * 1024 ** 3), '5000 GB');
});

test('only folders and shortcuts can be shown in File Explorer', () => {
  assert.ok(isInExplorer(item({})) && isInExplorer(item({ kind: 'shortcut' })));
  assert.ok(!isInExplorer(item({ kind: 'registryKey' })) && !isInExplorer(item({ kind: 'task' })));
});

test('the list of an app is found whatever the case of its id', () => {
  const lists = [{ number: 1, app: PLAYER, listedAs: 'Example', items: [], removed: [] }];
  assert.equal(findList(lists, 'example.player'), lists[0]);
  assert.equal(findList(lists, 'Example.Editor'), null);
});
