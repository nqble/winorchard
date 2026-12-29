/** The release notes: reading them, checking the changelog's format, and showing them once after an update. */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { entries, releaseNotes } from '../../tools/release-notes.mjs';
import { noteProblems, parseNotes, pieces, translationProblems } from '../../ui/releaseNotes/format.ts';
import { wasUpdated } from '../../ui/releaseNotes/seen.ts';

const read = (file: string) => readFileSync(new URL(`../../docs/${file}`, import.meta.url), 'utf8');
const changelog = read('CHANGELOG.md');
const simplifiedChangelog = read('CHANGELOG.zh-Hans.md');
const traditionalChangelog = read('CHANGELOG.zh-Hant.md');

test('every entry of the changelog follows the format and is translated', () => {
  const all = entries(changelog);
  const simplified = entries(simplifiedChangelog);
  const traditional = entries(traditionalChangelog);
  assert.ok(all.length > 0);
  for (const translated of [simplified, traditional]) {
    assert.deepEqual(
      translated.map((entry) => entry.version),
      all.map((entry) => entry.version),
    );
  }
  for (const [index, { version, body }] of all.entries()) {
    assert.deepEqual(noteProblems(body), [], version);
    assert.deepEqual(noteProblems(simplified[index].body), [], version);
    assert.deepEqual(noteProblems(traditional[index].body), [], version);
    assert.deepEqual(translationProblems(body, simplified[index].body), [], version);
    assert.deepEqual(translationProblems(body, traditional[index].body), [], version);
  }
});

test('the check names unknown, misplaced, repeated and missing sections', () => {
  assert.deepEqual(noteProblems('### 🐛 Fixed\n- a\n### ✨ New\n- b'), ['"New" must come before "Fixed"']);
  assert.deepEqual(noteProblems('### ✨ New\n### ✨ New'), ['"New" appears twice']);
  assert.deepEqual(noteProblems('### ✨ New\n### 🚀 Shiny'), ['unknown section "🚀 Shiny"']);
  assert.deepEqual(noteProblems('## ✨ New'), ['write "✨ New" as ### ✨ New']);
  assert.deepEqual(noteProblems('Just text'), ['it has no sections']);
});

const ENGLISH = '## v1.1.0 — logos\n\nHello.\n\n### ✨ New\n\n- **One** thing\n- Two\n';
const SIMPLIFIED = '## v1.1.0 — 图标\n\n你好。\n\n### ✨ 新增\n\n- 一\n- 二\n';
const TRADITIONAL = '## v1.1.0 — 圖示\n\n你好。\n\n### ✨ 新增\n\n- 一\n- 二\n';

test('the window reads what the release tool writes, without the download part', () => {
  const written = releaseNotes(ENGLISH, SIMPLIFIED, '1.1.0', TRADITIONAL);
  const notes = parseNotes(written.replaceAll('\n', '\r\n'), 'en');
  assert.equal(notes.title, 'v1.1.0 — logos');
  assert.deepEqual(notes.intro, ['Hello.']);
  assert.deepEqual(
    notes.sections.map((section) => [section.kind, section.items]),
    [['new', ['**One** thing', 'Two']]],
  );
  assert.ok(written.includes('WinOrchard_1.1.0_x64-setup.exe'));
});

test('the window shows the notes in its own language, or English without a translation', () => {
  const written = releaseNotes(ENGLISH, SIMPLIFIED, '1.1.0', TRADITIONAL);
  const simplified = parseNotes(written, 'zh-Hans');
  assert.equal(simplified.title, 'v1.1.0 — 图标');
  assert.deepEqual(simplified.intro, ['你好。']);
  assert.deepEqual(simplified.sections[0].items, ['一', '二']);
  const traditional = parseNotes(written, 'zh-Hant');
  assert.equal(traditional.title, 'v1.1.0 — 圖示');
  assert.deepEqual(traditional.intro, ['你好。']);
  assert.deepEqual(traditional.sections[0].items, ['一', '二']);
  assert.equal(parseNotes('**English**\n### ✨ New\n- a', 'zh-Hans').title, 'English');
  assert.equal(parseNotes('**English**\n### ✨ New\n- a', 'zh-Hant').title, 'English');
});

test('Traditional Chinese section headings are recognized', () => {
  const all = parseNotes('### ✨ 新增\n- a\n### 🛠 改進\n- b\n### 🐛 修復\n- c\n### ⚡ 效能\n- d\n### 🧰 內部改動\n- e');
  assert.deepEqual(
    all.sections.map((section) => section.kind),
    ['new', 'improved', 'fixed', 'performance', 'hood'],
  );
});

test('a translation that misses an item stops the release', () => {
  assert.throws(() => releaseNotes(ENGLISH, SIMPLIFIED.replace('- 二\n', ''), '1.1.0', TRADITIONAL), /other items/);
  assert.throws(() => releaseNotes(ENGLISH, SIMPLIFIED, '1.1.0', TRADITIONAL.replace('- 二\n', '')), /other items/);
});

test('the Traditional Chinese changelog is required', () => {
  assert.throws(() => releaseNotes(ENGLISH, SIMPLIFIED, '1.1.0'), /CHANGELOG\.zh-Hant\.md/);
});

test('a performance heading may carry a note, and unknown sections are left out', () => {
  const { sections, intro } = parseNotes('### ⚡ Performance — v1.1.0 vs v1.0.0\n- a\n### Other\n- hidden\ntext');
  assert.equal(sections.length, 1);
  assert.equal(sections[0].note, 'v1.1.0 vs v1.0.0');
  assert.deepEqual(intro, []);
});

test('a version without an entry stops the release', () => {
  assert.throws(
    () => releaseNotes(changelog, simplifiedChangelog, '0.0.0', traditionalChangelog),
    /no entry for v0\.0\.0/,
  );
});

test('lines are split at bold, code and https links only', () => {
  assert.deepEqual(pieces('**A** b `c` [d](https://x.dev/e).'), [
    { text: 'A', style: 'bold' },
    { text: ' b ' },
    { text: 'c', style: 'code' },
    { text: ' ' },
    { text: 'd', url: 'https://x.dev/e' },
    { text: '.' },
  ]);
  assert.deepEqual(pieces('[x](file:///c:/a)'), [{ text: '[x](file:///c:/a)' }]);
});

test('notes open after an update, not on a first start', () => {
  assert.equal(wasUpdated('1.0.0', '1.1.0', true), true);
  assert.equal(wasUpdated('1.1.0', '1.1.0', true), false);
  assert.equal(wasUpdated(null, '1.0.0', false), false);
  assert.equal(wasUpdated(null, '1.0.0', true), true, 'coming from a version that stored no number');
});
