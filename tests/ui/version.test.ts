/** The version is written in five files (docs/RELEASING.md); a forgotten one would break a release. */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';

const read = (file: string) => readFileSync(new URL(`../../${file}`, import.meta.url), 'utf8');

test('every file has the same version', () => {
  const { version } = JSON.parse(read('package.json'));
  const lock = JSON.parse(read('package-lock.json'));
  assert.equal(lock.version, version);
  assert.equal(lock.packages[''].version, version);
  assert.equal(JSON.parse(read('src-tauri/tauri.conf.json')).version, version);
  assert.equal(read('src-tauri/Cargo.toml').match(/^version = "(.+)"/m)?.[1], version);
  assert.equal(read('src-tauri/Cargo.lock').match(/name = "winorchard"\r?\nversion = "(.+)"/)?.[1], version);
});
