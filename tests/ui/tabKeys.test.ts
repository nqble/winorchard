/** Which tab the arrow keys, Home and End go to. */
import assert from 'node:assert/strict';
import test from 'node:test';
import { tabForKey } from '../../ui/shell/tabKeys.ts';

const TABS = ['updates', 'installed', 'tools'];

test('the arrow keys go to the next tab, and around at the ends', () => {
  assert.equal(tabForKey('ArrowRight', TABS, 'updates'), 'installed');
  assert.equal(tabForKey('ArrowRight', TABS, 'tools'), 'updates');
  assert.equal(tabForKey('ArrowLeft', TABS, 'updates'), 'tools');
});

test('Home and End go to the first and last tab; other keys do nothing', () => {
  assert.equal(tabForKey('Home', TABS, 'installed'), 'updates');
  assert.equal(tabForKey('End', TABS, 'installed'), 'tools');
  assert.equal(tabForKey('Enter', TABS, 'installed'), undefined);
});
