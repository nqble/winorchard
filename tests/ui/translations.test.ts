/** Every fixed piece of text the window passes to t() has Simplified and Traditional Chinese translations. */
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import test from 'node:test';

const UI_FOLDER = new URL('../../ui/', import.meta.url);
const catalogs: Record<string, Record<string, string>> = {
  'zh-Hans': JSON.parse(readFileSync(new URL('i18n/zh-Hans.json', UI_FOLDER), 'utf8')),
  'zh-Hant': JSON.parse(readFileSync(new URL('i18n/zh-Hant.json', UI_FOLDER), 'utf8')),
};

/** The literal first argument of each t('…') or t("…") call. Text t() gets from a variable (Rust's messages, Topgrade step states) can't be found this way. */
const LITERAL_CALL = /\bt\(\s*(?:'((?:[^'\\]|\\.)*)'|"((?:[^"\\]|\\.)*)")/g;

function sourceFiles(folder: string): string[] {
  return readdirSync(folder, { recursive: true, encoding: 'utf8' })
    .filter((file) => /\.tsx?$/.test(file) && !file.endsWith('bindings.ts'))
    .map((file) => join(folder, file));
}

test('both Chinese catalogs cover the same texts', () => {
  assert.deepEqual(Object.keys(catalogs['zh-Hant']), Object.keys(catalogs['zh-Hans']));
});

test('every literal text in the window has a Chinese translation', () => {
  const missing: Record<string, string[]> = { 'zh-Hans': [], 'zh-Hant': [] };
  for (const file of sourceFiles(fileURLToPath(UI_FOLDER))) {
    for (const match of readFileSync(file, 'utf8').matchAll(LITERAL_CALL)) {
      const text = (match[1] ?? match[2]).replace(/\\(.)/g, '$1');
      for (const [locale, catalog] of Object.entries(catalogs)) {
        if (!(text in catalog)) missing[locale].push(text);
      }
    }
  }
  assert.deepEqual(missing, { 'zh-Hans': [], 'zh-Hant': [] });
});

test('no translation is left behind for a text that is gone', () => {
  const rustFolder = fileURLToPath(new URL('../../src-tauri/src/', import.meta.url));
  const rustFiles = readdirSync(rustFolder, { recursive: true, encoding: 'utf8' })
    .filter((file) => file.endsWith('.rs'))
    .map((file) => join(rustFolder, file));
  const files = [...sourceFiles(fileURLToPath(UI_FOLDER)), ...rustFiles];
  const source = files
    .map((file) => readFileSync(file, 'utf8'))
    .join('\n')
    .replace(/\\(['"])/g, '$1');
  for (const [locale, catalog] of Object.entries(catalogs)) {
    const unused = Object.keys(catalog).filter(
      (text) => !source.includes(`'${text}'`) && !source.includes(`"${text}"`),
    );
    assert.deepEqual(unused, [], locale);
  }
});
