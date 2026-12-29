/** The text shown while WinOrchard downloads its own update. */
import assert from 'node:assert/strict';
import test from 'node:test';
import { setLanguage } from '../../ui/i18n/language.ts';
import { downloadText, looksSame } from '../../ui/settings/downloadSize.ts';

const MB = 1024 * 1024;

test('shows how much of the whole file has arrived', () => {
  assert.equal(downloadText({ received: 0, total: 2.5 * MB }), 'Downloading… 0.0 / 2.5 MB');
  assert.equal(downloadText({ received: 1.2 * MB, total: 2.5 * MB }), 'Downloading… 1.2 / 2.5 MB');
  assert.equal(downloadText({ received: 2 * MB, total: 12 * MB }), 'Downloading… 2.0 / 12.0 MB');
});

test('shows only what arrived when the size is unknown, and no number before anything did', () => {
  assert.equal(downloadText({ received: 1.2 * MB, total: 0 }), 'Downloading… 1.2 MB');
  assert.equal(downloadText({ received: 0, total: 0 }), 'Downloading…');
});

test('only a new number counts as a change', () => {
  const size = { received: 1.2 * MB, total: 2.5 * MB };
  assert.equal(looksSame(size, { ...size, received: size.received + 1000 }), true);
  assert.equal(looksSame(size, { ...size, received: 1.3 * MB }), false);
  assert.equal(looksSame({ received: 0, total: 0 }, { received: 0, total: size.total }), false);
});

test('is translated', () => {
  setLanguage('zh-Hans');
  try {
    assert.equal(downloadText({ received: 1.2 * MB, total: 2.5 * MB }), '正在下载… 1.2 / 2.5 MB');
    setLanguage('zh-Hant');
    assert.equal(downloadText({ received: 1.2 * MB, total: 2.5 * MB }), '正在下載… 1.2 / 2.5 MB');
  } finally {
    setLanguage('en');
  }
});
