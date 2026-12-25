/** Which apps the Installed tab lists. */
import assert from 'node:assert/strict';
import test from 'node:test';
import { listInstalled } from '../../ui/installed/installedList.ts';

const app = (name: string, id: string) => ({ name, id, version: '1.0', available: null, source: '' });
const APPS = [
  app('Zebra Notes', 'Zebra.Notes'),
  app('apple Viewer', 'ARP\\User\\X64\\viewer'),
  app('Pear', 'Fruit.Pear'),
];
const names = (typed: string) => listInstalled(APPS, typed).map((pkg) => pkg.name);

test('all apps are listed by name, whatever the case', () => {
  assert.deepEqual(names(''), ['apple Viewer', 'Pear', 'Zebra Notes']);
  assert.deepEqual(names('  '), ['apple Viewer', 'Pear', 'Zebra Notes']);
});

test('typing finds apps by name or winget id', () => {
  assert.deepEqual(names(' PEAR '), ['Pear']);
  assert.deepEqual(names('zebra.n'), ['Zebra Notes']);
  assert.deepEqual(names('nothing'), []);
});
