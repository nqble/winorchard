/** What the queue's card says and when it may go by itself. */
import assert from 'node:assert/strict';
import test from 'node:test';
import type { QueueItem, QueueView } from '../../ui/bindings.ts';
import {
  canAdd,
  describe,
  EMPTY_QUEUE,
  endedWell,
  findItem,
  groupItems,
  newer,
  queueNeedsAttention,
  settledAndGone,
  stateText,
} from '../../ui/queue/queueState.ts';

function item(name: string, state: QueueItem['state'], action: QueueItem['action'] = 'update'): QueueItem {
  const pkg = { name, id: `Example.${name}`, version: '1', available: '2', source: 'winget' };
  return {
    pkg,
    action,
    state,
    message: state === 'failed' ? 'Blocked' : '',
    shortcuts: { desktop: true, startMenu: true },
  };
}

function queue(running: boolean, ...items: QueueItem[]): QueueView {
  return { ...EMPTY_QUEUE, running, items };
}

test('while it runs, the card names the app and counts the finished ones', () => {
  const running = queue(true, item('Git', 'running'), item('OBS', 'waiting'), item('VLC', 'waiting', 'install'));
  assert.deepEqual(describe(running), { title: 'Updating Git', subtitle: '0 of 3 finished' });
  const later = queue(true, item('Go', 'done'), item('Zed', 'failed'), item('Git', 'running'));
  assert.equal(describe(later).subtitle, '2 of 3 finished');
  assert.equal(describe(queue(true, item('Git', 'running'))).subtitle, '', 'nothing to count with one app');
  assert.equal(describe(queue(true, item('VLC', 'running', 'install'))).title, 'Installing VLC');
  assert.equal(describe({ ...running, askingForAdmin: true }).title, 'Waiting for permission…');
});

test('a queue that ended well may go by itself; a failure or a restart stays', () => {
  assert.equal(endedWell(queue(false, item('Git', 'done'))), true);
  assert.equal(endedWell(queue(true, item('Git', 'done'))), false);
  for (const state of ['failed', 'restart'] as const) {
    const ended = queue(false, item('Git', 'done'), item('OBS', state));
    assert.equal(endedWell(ended), false);
    assert.equal(queueNeedsAttention(ended), true);
  }
  assert.equal(queueNeedsAttention(EMPTY_QUEUE), false);
  assert.equal(queueNeedsAttention(queue(true, item('OBS', 'failed'))), false);
});

test('the end is told in one line', () => {
  const title = (...items: QueueItem[]) => describe(queue(false, ...items)).title;
  assert.equal(title(item('Git', 'done')), 'Git is updated');
  assert.equal(title(item('VLC', 'done', 'install')), 'VLC is installed');
  assert.equal(title(item('Git', 'done'), item('OBS', 'done')), '2 apps are ready');
  assert.equal(title(item('Git', 'failed')), 'Git failed');
  assert.equal(title(item('Git', 'done'), item('OBS', 'failed')), '1 done · 1 failed');
});

test('an app is found whatever the case of its id, but only in its own source', () => {
  const view = queue(true, item('Git', 'running'));
  assert.equal(findItem(view, { id: 'example.git', source: 'winget' })?.state, 'running');
  assert.equal(findItem(view, { id: 'Example.Git', source: 'msstore' }), undefined);
});

test('only an app that is not in the queue, or failed there, can be added', () => {
  assert.equal(canAdd(undefined), true);
  assert.equal(canAdd(item('Git', 'failed')), true);
  for (const state of ['waiting', 'running', 'done', 'restart'] as const) {
    assert.equal(canAdd(item('Git', state)), false, state);
  }
});

test('updated apps that leave the queue are found, so they are not offered again', () => {
  const before = queue(false, item('Git', 'done'), item('OBS', 'failed'), item('VLC', 'done', 'install'));
  const names = (now: QueueView) => settledAndGone(before, now).map((pkg) => pkg.name);
  assert.deepEqual(names(EMPTY_QUEUE), ['Git']);
  assert.deepEqual(names(before), []);
  assert.deepEqual(names(queue(true, item('Git', 'waiting'))), [], 'added again: still in the queue');
});

test('an older picture of the queue never replaces a newer one', () => {
  const current = { ...EMPTY_QUEUE, revision: 5 };
  assert.equal(newer(current, { ...EMPTY_QUEUE, revision: 4 }), current);
  assert.equal(newer(current, { ...EMPTY_QUEUE, revision: 6 }).revision, 6);
});

test('an uninstalled app is never called updated or ready', () => {
  const gone = item('VLC', 'done', 'uninstall');
  assert.equal(describe(queue(true, item('VLC', 'running', 'uninstall'))).title, 'Uninstalling VLC');
  assert.equal(describe(queue(false, gone)).title, 'VLC is uninstalled');
  assert.equal(describe(queue(false, item('Git', 'done'), gone)).title, '2 done');
});

test('an uninstalled app that left the queue leaves the list of updates too', () => {
  const gone = item('VLC', 'done', 'uninstall');
  assert.deepEqual(settledAndGone(queue(true, gone), queue(false)), [gone.pkg]);
  assert.deepEqual(settledAndGone(queue(true, item('Git', 'done', 'install')), queue(false)), []);
});

test('failures come first in the open card, then restarts; the running app is only in the title', () => {
  const states = ['done', 'restart', 'failed', 'running', 'waiting', 'waiting'] as const;
  const groups = groupItems(queue(true, ...states.map((state, i) => item(`App${i}`, state))));
  const names = (items: QueueItem[]) => items.map((entry) => entry.pkg.name);
  assert.deepEqual(names(groups.attention), ['App2', 'App1']);
  assert.deepEqual(names(groups.waiting), ['App4', 'App5']);
  assert.deepEqual(names(groups.done), ['App0']);
});

test('tools count along with apps in the card', () => {
  const tool = (name: string, state: QueueItem['state']) => {
    const app = item(name, state);
    return { ...app, pkg: { ...app.pkg, source: 'topgrade' } };
  };
  const view = (...items: QueueItem[]): QueueView => ({ ...EMPTY_QUEUE, items });
  assert.equal(describe(view(item('Git', 'done'), tool('Scoop', 'done'))).title, '2 done');
  assert.equal(describe(view(tool('Scoop', 'done'))).title, 'Scoop is updated');
  assert.equal(describe(view(tool('Scoop', 'failed'), tool('npm', 'failed'))).title, '2 failed');
});

test('a list says what happens to the app, not always that it is updated', () => {
  assert.equal(stateText(item('Git', 'running')), 'Updating…');
  assert.equal(stateText(item('Git', 'running', 'uninstall')), 'Uninstalling…');
  assert.equal(stateText(item('Git', 'done', 'uninstall')), 'Uninstalled');
  assert.equal(stateText(item('Git', 'done', 'install')), 'Installed');
  assert.equal(stateText(item('Git', 'waiting', 'uninstall')), 'Waiting');
  assert.equal(stateText(item('Git', 'restart')), 'Restart needed');
  assert.equal(stateText(item('Git', 'failed')), 'Failed');
});
