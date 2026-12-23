/**
 * Makes the app's icon files (`src-tauri/icons/`) from its two drawings: `docs/images/logo.svg`, and `logo-small.svg`
 * for small sizes, where the full tree turns to specks. Run it after changing either: `node tools/app-icons.mjs`.
 */
import { execFileSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const ICONS = 'src-tauri/icons';
const TAURI = 'node_modules/@tauri-apps/cli/tauri.js';
/** What Windows asks for at 100% to 250% scaling. */
const SMALL_SIZES = [16, 20, 24, 32, 40];
const LARGE_SIZES = [48, 64, 128, 256];

const ICO_HEADER_BYTES = 6;
const ICO_ENTRY_BYTES = 16;

/** Draws `svg` in each size with Tauri's own tool, and returns the pictures as PNG files' contents. */
function draw(svg, sizes, folder) {
  execFileSync(process.execPath, [TAURI, 'icon', svg, '--output', folder, '--png', sizes.join(',')]);
  return sizes.map((size) => ({ size, png: readFileSync(join(folder, `${size}x${size}.png`)) }));
}

/** An .ico file is a header, one entry per picture that says where it is, and then the pictures. */
function buildIco(pictures) {
  const header = Buffer.alloc(ICO_HEADER_BYTES + ICO_ENTRY_BYTES * pictures.length);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(pictures.length, 4);
  let offset = header.length;
  pictures.forEach(({ size, png }, index) => {
    const entry = ICO_HEADER_BYTES + ICO_ENTRY_BYTES * index;
    // One byte each for width and height, where 0 means 256.
    header.writeUInt8(size % 256, entry);
    header.writeUInt8(size % 256, entry + 1);
    header.writeUInt16LE(1, entry + 4);
    header.writeUInt16LE(32, entry + 6);
    header.writeUInt32LE(png.length, entry + 8);
    header.writeUInt32LE(offset, entry + 12);
    offset += png.length;
  });
  return Buffer.concat([header, ...pictures.map(({ png }) => png)]);
}

/** Tauri's tool also makes icons for phones; only the files the app already has are replaced. */
function replaceIcons(from) {
  for (const name of readdirSync(ICONS)) {
    if (existsSync(join(from, name))) copyFileSync(join(from, name), join(ICONS, name));
  }
}

const work = mkdtempSync(join(tmpdir(), 'winorchard-icons-'));
try {
  const all = join(work, 'all');
  execFileSync(process.execPath, [TAURI, 'icon', 'docs/images/logo.svg', '--output', all]);
  replaceIcons(all);
  const small = draw('docs/images/logo-small.svg', SMALL_SIZES, join(work, 'small'));
  const large = draw('docs/images/logo.svg', LARGE_SIZES, join(work, 'large'));
  writeFileSync(join(ICONS, 'icon.ico'), buildIco([...small, ...large]));
  writeFileSync(join(ICONS, '32x32.png'), small.find(({ size }) => size === 32).png);
} finally {
  rmSync(work, { recursive: true, force: true });
}
