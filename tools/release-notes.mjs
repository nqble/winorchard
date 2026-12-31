// Prints one version's entry from docs/CHANGELOG.md, with its Chinese translations, as GitHub release notes; the release workflow publishes them, and
// the app shows them after the update.
//   node tools/release-notes.mjs 1.0.0
// Fails when the version has no entry or the entry breaks the format (ui/releaseNotes/format.ts, docs/RELEASING.md).
import { readFileSync } from 'node:fs';
import { END_OF_NOTES, noteProblems, translationMark, translationProblems } from '../ui/releaseNotes/format.ts';

const KEPT = 'Your settings and saved lists are kept.';
const download = (version) =>
  `**Download:** \`WinOrchard_${version}_x64-setup.exe\` below, for Windows 10 and 11 (64-bit). You don't need the ` +
  `other files: they are for the app's own updates and for developers.`;

const KEPT_SIMPLIFIED = '您的设置和已保存的列表将保留。';
const downloadSimplified = (version) =>
  `**下载：** 下方的 \`WinOrchard_${version}_x64-setup.exe\`，适用于 Windows 10 和 11（64 位）。您不需要其他文件：它们仅用于应用自身的更新以及供开发者使用。`;

const KEPT_TRADITIONAL = '您的設定與已儲存的清單都會保留。';
const downloadTraditional = (version) =>
  `**下載：** 下方的 \`WinOrchard_${version}_x64-setup.exe\`，適用於 Windows 10 與 11（64 位元）。其他檔案供應用程式自動更新與開發人員使用，無需下載。`;

/** Every entry of the changelog: "## v1.0.0 — title" and what follows it. */
export function entries(changelog) {
  const parts = changelog.replace(/\r/g, '').split(/^## /m).slice(1);
  return parts.map((part) => {
    const [title, ...body] = part.split('\n');
    return { version: /^v(\S+)/.exec(title)?.[1], title: title.trim(), body: body.join('\n').trim() };
  });
}

function entryFor(changelog, version, file) {
  const entry = entries(changelog).find((candidate) => candidate.version === version);
  if (!entry) throw new Error(`docs/${file} has no entry for v${version}. Add one first.`);
  const problems = noteProblems(entry.body);
  if (problems.length > 0) throw new Error(`docs/${file}, v${version}: ${problems.join('; ')}`);
  return entry;
}

/** English first, then the Chinese translations, folded away on GitHub. The app shows the one in its own language. */
export function releaseNotes(changelog, simplifiedChangelog, version, traditionalChangelog) {
  if (!traditionalChangelog) throw new Error('Pass docs/CHANGELOG.zh-Hant.md as the fourth argument.');
  const english = entryFor(changelog, version, 'CHANGELOG.md');
  const simplified = entryFor(simplifiedChangelog, version, 'CHANGELOG.zh-Hans.md');
  const traditional = entryFor(traditionalChangelog, version, 'CHANGELOG.zh-Hant.md');
  for (const [file, translated] of [
    ['CHANGELOG.zh-Hans.md', simplified],
    ['CHANGELOG.zh-Hant.md', traditional],
  ]) {
    const problems = translationProblems(english.body, translated.body);
    if (problems.length > 0) throw new Error(`docs/${file}, v${version}: ${problems.join('; ')}`);
  }
  const parts = [
    ...[`**${english.title}**`, english.body, KEPT, END_OF_NOTES, download(version)],
    ...['<details>\n<summary>简体中文</summary>', translationMark('zh-Hans')],
    ...[
      `**${simplified.title}**`,
      simplified.body,
      KEPT_SIMPLIFIED,
      END_OF_NOTES,
      downloadSimplified(version),
      '</details>',
    ],
    ...['<details>\n<summary>繁體中文</summary>', translationMark('zh-Hant')],
    ...[
      `**${traditional.title}**`,
      traditional.body,
      KEPT_TRADITIONAL,
      END_OF_NOTES,
      downloadTraditional(version),
      '</details>',
    ],
  ];
  return parts.join('\n\n') + '\n';
}

if (import.meta.main) {
  const read = (file) => readFileSync(new URL(`../docs/${file}`, import.meta.url), 'utf8');
  try {
    process.stdout.write(
      releaseNotes(read('CHANGELOG.md'), read('CHANGELOG.zh-Hans.md'), process.argv[2], read('CHANGELOG.zh-Hant.md')),
    );
  } catch (error) {
    console.error(error.message);
    process.exit(1);
  }
}
