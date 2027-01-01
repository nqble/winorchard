/** The window is see-through (Mica): a backdrop blur only covers the page with a blurred copy, and the sharp text shows through. */
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import test from 'node:test';

const UI_FOLDER = fileURLToPath(new URL('../../ui/', import.meta.url));

test('the page behind a dialog is blurred itself, never through a backdrop', () => {
  const files = readdirSync(UI_FOLDER, { recursive: true, encoding: 'utf8' }).filter((file) =>
    /\.(tsx|css)$/.test(file),
  );
  const found = files.filter((file) => /backdrop-(blur|filter)/.test(readFileSync(join(UI_FOLDER, file), 'utf8')));
  assert.deepEqual(found, []);
});
